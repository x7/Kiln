use egui::{Color32, ColorImage, Mesh, Painter, Pos2, Rect, Shape, TextureId, TextureOptions, pos2};
use kiln_core::account::Account;

use crate::App;
use crate::backend;
use crate::pixel::{self, Rng};

type V3 = [f32; 3];

const SIZE: usize = 64;

struct Part {
    min: V3,
    max: V3,
    uv: [f32; 2],
    layer: [f32; 2],
    grow: f32,
    swing: f32,
}

struct Face {
    pts: [V3; 4],
    normal: V3,
    tex: [f32; 4],
}

pub struct View {
    pub yaw: f32,
    pub pitch: f32,
    pub head: bool,
    pub swing: f32,
    pub flat: bool,
}

#[derive(Clone)]
pub struct Skin {
    pub tex: TextureId,
    pub slim: bool,
}

fn rot_y(p: V3, a: f32) -> V3 {
    let (s, c) = a.sin_cos();

    [p[0] * c + p[2] * s, p[1], -p[0] * s + p[2] * c]
}

fn rot_x(p: V3, a: f32) -> V3 {
    let (s, c) = a.sin_cos();

    [p[0], p[1] * c - p[2] * s, p[1] * s + p[2] * c]
}

fn swing_at(p: V3, pivot: f32, a: f32) -> V3 {
    let r = rot_x([p[0], p[1] - pivot, p[2]], a);

    [r[0], r[1] + pivot, r[2]]
}

fn faces(min: V3, max: V3, u: f32, v: f32, size: V3) -> [Face; 6] {
    let [x0, y0, z0] = min;
    let [x1, y1, z1] = max;
    let [w, h, d] = size;

    [
        Face { pts: [[x0, y1, z1], [x1, y1, z1], [x1, y0, z1], [x0, y0, z1]], normal: [0.0, 0.0, 1.0], tex: [u + d, v + d, w, h] },
        Face { pts: [[x1, y1, z0], [x0, y1, z0], [x0, y0, z0], [x1, y0, z0]], normal: [0.0, 0.0, -1.0], tex: [u + 2.0 * d + w, v + d, w, h] },
        Face { pts: [[x0, y1, z0], [x0, y1, z1], [x0, y0, z1], [x0, y0, z0]], normal: [-1.0, 0.0, 0.0], tex: [u, v + d, d, h] },
        Face { pts: [[x1, y1, z1], [x1, y1, z0], [x1, y0, z0], [x1, y0, z1]], normal: [1.0, 0.0, 0.0], tex: [u + d + w, v + d, d, h] },
        Face { pts: [[x0, y1, z0], [x1, y1, z0], [x1, y1, z1], [x0, y1, z1]], normal: [0.0, 1.0, 0.0], tex: [u + d, v, w, d] },
        Face { pts: [[x0, y0, z1], [x1, y0, z1], [x1, y0, z0], [x0, y0, z0]], normal: [0.0, -1.0, 0.0], tex: [u + d + w, v, w, d] },
    ]
}

fn parts(slim: bool, head_only: bool) -> Vec<Part> {
    let head = Part { min: [-4.0, 24.0, -4.0], max: [4.0, 32.0, 4.0], uv: [0.0, 0.0], layer: [32.0, 0.0], grow: 0.5, swing: 0.0 };
    if head_only {
        return vec![head];
    }

    let aw = match slim {
        true => 3.0,
        false => 4.0,
    };
    let part = |min: V3, max: V3, uv: [f32; 2], layer: [f32; 2], swing: f32| Part { min, max, uv, layer, grow: 0.25, swing };

    vec![
        head,
        part([-4.0, 12.0, -2.0], [4.0, 24.0, 2.0], [16.0, 16.0], [16.0, 32.0], 0.0),
        part([-4.0 - aw, 12.0, -2.0], [-4.0, 24.0, 2.0], [40.0, 16.0], [40.0, 32.0], 1.0),
        part([4.0, 12.0, -2.0], [4.0 + aw, 24.0, 2.0], [32.0, 48.0], [48.0, 48.0], -1.0),
        part([-4.0, 0.0, -2.0], [0.0, 12.0, 2.0], [0.0, 16.0], [0.0, 32.0], -0.6),
        part([0.0, 0.0, -2.0], [4.0, 12.0, 2.0], [16.0, 48.0], [0.0, 48.0], 0.6),
    ]
}

struct Cam {
    center: V3,
    origin: Pos2,
    scale: f32,
    dist: f32,
    yaw: f32,
    pitch: f32,
}

impl Cam {
    fn to_view(&self, p: V3) -> V3 {
        let c = [p[0] - self.center[0], p[1] - self.center[1], p[2] - self.center[2]];

        rot_x(rot_y(c, self.yaw), self.pitch)
    }

    fn screen(&self, v: V3) -> Pos2 {
        let k = self.scale * self.dist / (self.dist - v[2]);

        pos2(self.origin.x + v[0] * k, self.origin.y - v[1] * k)
    }
}

fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn quads(view: &View, slim: bool) -> Vec<(Face, f32)> {
    let mut out = Vec::new();
    for part in parts(slim, view.head) {
        let size = [part.max[0] - part.min[0], part.max[1] - part.min[1], part.max[2] - part.min[2]];
        let g = part.grow;
        let outer = faces(part.min.map(|v| v - g), part.max.map(|v| v + g), part.layer[0], part.layer[1], size);
        let inner = faces(part.min, part.max, part.uv[0], part.uv[1], size);
        let pivot = part.max[1] - 2.0;
        let a = part.swing * view.swing;
        for f in inner.into_iter().chain(outer) {
            let pts = f.pts.map(|p| swing_at(p, pivot, a));
            out.push((Face { pts, normal: rot_x(f.normal, a), tex: f.tex }, 0.0));
        }
    }

    out
}

pub fn paint(p: &Painter, r: Rect, skin: &Skin, view: &View) {
    let (center, span, dist) = match view.head {
        true => ([0.0, 28.0, 0.0], 13.0, 40.0),
        false => ([0.0, 16.3, 0.0], 36.0, 70.0),
    };
    let dist = match view.flat {
        true => 100_000.0,
        false => dist,
    };
    let cam = Cam { center, origin: r.center(), scale: r.height().min(r.width() * 2.0) / span, dist, yaw: view.yaw, pitch: view.pitch };

    let mut list = quads(view, skin.slim);
    list.retain_mut(|(f, depth)| {
        let pts = f.pts.map(|q| cam.to_view(q));
        let mid = [0, 1, 2].map(|k| pts.iter().map(|q| q[k]).sum::<f32>() / 4.0);
        let n = rot_x(rot_y(f.normal, cam.yaw), cam.pitch);
        let eye = [-mid[0], -mid[1], cam.dist - mid[2]];
        f.pts = pts;
        *depth = cam.dist - mid[2];

        dot(n, eye) > 0.0
    });
    list.sort_by(|a, b| b.1.total_cmp(&a.1));

    let mut mesh = Mesh::with_texture(skin.tex);
    for (f, _) in &list {
        let [u, v, w, h] = f.tex.map(|t| t / SIZE as f32);
        let uvs = [pos2(u, v), pos2(u + w, v), pos2(u + w, v + h), pos2(u, v + h)];
        let base = mesh.vertices.len() as u32;
        for (q, uv) in f.pts.iter().zip(uvs) {
            mesh.vertices.push(egui::epaint::Vertex { pos: cam.screen(*q), uv, color: Color32::WHITE });
        }
        mesh.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    p.add(Shape::mesh(mesh));
}

fn put(px: &mut [u8], x: usize, y: usize, c: [u8; 3]) {
    let i = (y * SIZE + x) * 4;
    px[i..i + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
}

fn fill(px: &mut [u8], rand: &mut Rng, r: [usize; 4], c: [u8; 3], noise: f64) {
    for y in r[1]..r[1] + r[3] {
        for x in r[0]..r[0] + r[2] {
            let n = rand.next() * noise - noise / 2.0;
            put(px, x, y, c.map(|v| (v as f64 + n).clamp(0.0, 255.0) as u8));
        }
    }
}

fn limb(px: &mut [u8], rand: &mut Rng, u: usize, v: usize, top: [u8; 3], rest: [u8; 3], split: usize) {
    fill(px, rand, [u + 4, v, 4, 4], top, 8.0);
    fill(px, rand, [u + 8, v, 4, 4], rest, 8.0);
    fill(px, rand, [u, v + 4, 16, split], top, 8.0);
    fill(px, rand, [u, v + 4 + split, 16, 12 - split], rest, 8.0);
}

pub fn generated(name: &str) -> ColorImage {
    let mut px = vec![0u8; SIZE * SIZE * 4];
    let mut rand = Rng::new(&format!("skin-{name}"));
    let face = pixel::avatar(name);
    let skin = face.pixels[8 * 5].to_array();
    let hair = face.pixels[0].to_array();
    let (skin, hair) = ([skin[0], skin[1], skin[2]], [hair[0], hair[1], hair[2]]);
    let shirt = pixel::hsl((rand.next() * 360.0).floor(), 0.45, 0.42);
    let pants = pixel::hsl((rand.next() * 360.0).floor(), 0.3, 0.26);
    let shoes = [44, 40, 38];

    fill(&mut px, &mut rand, [8, 0, 8, 8], hair, 14.0);
    fill(&mut px, &mut rand, [16, 0, 8, 8], skin, 8.0);
    fill(&mut px, &mut rand, [0, 8, 32, 8], skin, 8.0);
    fill(&mut px, &mut rand, [0, 8, 8, 3], hair, 14.0);
    fill(&mut px, &mut rand, [16, 8, 8, 3], hair, 14.0);
    fill(&mut px, &mut rand, [24, 8, 8, 6], hair, 14.0);
    for (idx, c) in face.pixels.iter().enumerate() {
        let c = c.to_array();
        put(&mut px, 8 + idx % 8, 8 + idx / 8, [c[0], c[1], c[2]]);
    }

    fill(&mut px, &mut rand, [16, 16, 24, 16], shirt, 10.0);
    limb(&mut px, &mut rand, 40, 16, shirt, skin, 4);
    limb(&mut px, &mut rand, 32, 48, shirt, skin, 4);
    limb(&mut px, &mut rand, 0, 16, pants, shoes, 10);
    limb(&mut px, &mut rand, 16, 48, pants, shoes, 10);

    ColorImage::from_rgba_unmultiplied([SIZE, SIZE], &px)
}

fn copy(img: &mut image::RgbaImage, from: [u32; 2], to: [u32; 2]) {
    for y in 0..16 {
        for x in 0..16 {
            let c = *img.get_pixel(from[0] + x, from[1] + y);
            img.put_pixel(to[0] + x, to[1] + y, c);
        }
    }
}

fn from_file(path: &std::path::Path) -> Option<(ColorImage, bool)> {
    let img = image::open(path).ok()?.into_rgba8();
    if img.width() != 64 || (img.height() != 64 && img.height() != 32) {
        return None;
    }

    let mut full = image::RgbaImage::new(64, 64);
    image::imageops::replace(&mut full, &img, 0, 0);
    if img.height() == 32 {
        copy(&mut full, [0, 16], [16, 48]);
        copy(&mut full, [40, 16], [32, 48]);
    }

    let slim = full.get_pixel(54, 20).0[3] == 0;
    let out = ColorImage::from_rgba_unmultiplied([64, 64], full.as_raw());

    Some((out, slim))
}

impl App {
    pub fn skin_of(&mut self, ctx: &egui::Context, acc: &Account) -> Skin {
        let key = format!("body-{}-{}", acc.uuid, acc.skin);
        if let Some((t, slim)) = self.skins.get(&key) {
            return Skin { tex: t.id(), slim: *slim };
        }

        let loaded = match acc.skin.is_empty() {
            true => None,
            false => from_file(&backend::skin_file(&acc.uuid)),
        };
        let (img, slim) = loaded.unwrap_or_else(|| (generated(&acc.name), false));
        let tex = ctx.load_texture(key.clone(), img, TextureOptions::NEAREST);
        let skin = Skin { tex: tex.id(), slim };
        self.skins.insert(key, (tex, slim));

        skin
    }

    pub fn skin_clock(&self, ctx: &egui::Context) -> f32 {
        if self.scenes.paused {
            return 0.0;
        }

        ctx.request_repaint_after(std::time::Duration::from_millis(30));

        ctx.input(|i| i.time) as f32
    }
}

fn flat(head: bool) -> View {
    View { yaw: 0.0, pitch: 0.0, head, swing: 0.0, flat: true }
}

pub fn head(app: &mut App, p: &Painter, r: Rect, acc: &Account) {
    if !app.store.settings().skin_3d {
        let tex = app.avatar_of(p.ctx(), acc);
        crate::common::picture(p, r, crate::kit::R_SM.into(), tex, [8, 8], Color32::WHITE);
        return;
    }

    let skin = app.skin_of(p.ctx(), acc);
    let t = app.skin_clock(p.ctx());
    let view = View { yaw: 0.45 + (t * 0.7).sin() * 0.35, pitch: 0.22, head: true, swing: 0.0, flat: false };
    paint(p, r, &skin, &view);
}

pub fn body(app: &mut App, p: &Painter, r: Rect, acc: &Account, drag: f32) {
    let skin = app.skin_of(p.ctx(), acc);
    if !app.store.settings().skin_3d {
        paint(p, r, &skin, &flat(false));
        return;
    }

    let t = app.skin_clock(p.ctx());
    let view = View { yaw: 0.5 + t * 0.6 + drag, pitch: 0.12, head: false, swing: (t * 2.2).sin() * 0.12, flat: false };
    paint(p, r, &skin, &view);
}
