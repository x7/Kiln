pub mod jump;
pub mod mods;
pub mod shots;
pub mod worlds;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use egui::{ColorImage, Id, Rect, Shape, TextureHandle, TextureId, TextureOptions, Ui, pos2, vec2};
use kiln_core::content::{Server, Shot, World};
use kiln_core::instance::Instance;
use kiln_core::mods::Hit;
use kiln_core::modfiles::ModFile;
use kiln_core::ping::Status;

use crate::App;
use crate::backend::{self, Res};
use crate::kit::{self, BASE, DIM, LINE, MUTED, SURFACE_2, SURFACE_3, TEXT, st};

pub const TABS: &[(&str, &str)] = &[("overview", "Overview"), ("mods", "Mods"), ("worlds", "Worlds"), ("servers", "Servers"), ("shots", "Screenshots")];
pub const ROW_H: f32 = 58.0;

pub enum Src {
    Bytes(Vec<u8>),
    File(PathBuf),
    Url(String),
}

#[derive(Default)]
pub struct Pics {
    map: HashMap<String, Option<TextureHandle>>,
}

#[derive(Default)]
pub struct Detail {
    pub tab: String,
    inst: String,
    pub mods: Option<Vec<ModFile>>,
    pub worlds: Option<Vec<World>>,
    pub servers: Option<Vec<Server>>,
    pub shots: Option<Vec<Shot>>,
    pub pings: HashMap<String, Option<Res<Status>>>,
    pub browse: bool,
    pub query: String,
    pub typed_at: f64,
    pub sent: Option<String>,
    pub hits: Option<Res<Vec<Hit>>>,
    pub busy: HashSet<String>,
    pub viewer: Option<usize>,
    pub jump: Option<Vec<jump::Item>>,
    pub pics: Pics,
    loading: HashSet<&'static str>,
}

impl Detail {
    pub fn tab(&self) -> &str {
        match self.tab.as_str() {
            "" => "overview",
            t => t,
        }
    }

    pub fn shows(&self, id: &str) -> bool {
        self.inst == id
    }

    pub fn forget(&mut self, what: &str) {
        match what {
            "mods" => self.mods = None,
            "worlds" => self.worlds = None,
            "servers" => self.servers = None,
            "shots" => self.shots = None,
            _ => self.jump = None,
        }
    }

    fn reset(&mut self, id: &str) {
        let keep = std::mem::take(&mut self.pics);
        let tab = std::mem::take(&mut self.tab);
        *self = Detail { tab, pics: keep, inst: id.to_string(), ..Default::default() };
    }
}

fn decode(bytes: &[u8], max: u32) -> Option<ColorImage> {
    let img = image::load_from_memory(bytes).ok()?;
    let img = match img.width() > max || img.height() > max {
        true => img.thumbnail(max, max),
        false => img,
    };
    let rgba = img.into_rgba8();

    Some(ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw()))
}

async fn load(src: Src, max: u32) -> Option<ColorImage> {
    let bytes = match src {
        Src::Bytes(b) => b,
        Src::File(p) => tokio::fs::read(p).await.ok()?,
        Src::Url(u) => backend::launcher().http.bytes(&u).await.ok()?,
    };

    tokio::task::spawn_blocking(move || decode(&bytes, max)).await.ok()?
}

pub fn pic(app: &mut App, key: &str, max: u32, src: impl FnOnce() -> Option<Src>) -> Option<(TextureId, [u32; 2])> {
    if let Some(slot) = app.detail.pics.map.get(key) {
        return slot.as_ref().map(|t| (t.id(), [t.size()[0] as u32, t.size()[1] as u32]));
    }

    app.detail.pics.map.insert(key.to_string(), None);
    let src = src()?;
    let key = key.to_string();
    backend::call(load(src, max), move |app, img| {
        let filter = match img.as_ref().is_some_and(|i| i.size[0] <= 64) {
            true => TextureOptions::NEAREST,
            false => TextureOptions::LINEAR,
        };
        let tex = img.map(|i| backend::ctx().load_texture(&key, i, filter));
        app.detail.pics.map.insert(key, tex);
    });

    None
}

fn fetch<T: Send + 'static>(app: &mut App, what: &'static str, fut: impl Future<Output = T> + Send + 'static, set: fn(&mut Detail, T)) {
    if !app.detail.loading.insert(what) {
        return;
    }

    let inst = app.detail.inst.clone();
    backend::call(fut, move |app, value| {
        app.detail.loading.remove(what);
        if app.detail.inst == inst {
            set(&mut app.detail, value);
        }
    });
}

fn want(app: &mut App, inst: &Instance) {
    if app.detail.inst != inst.id {
        app.detail.reset(&inst.id);
    }

    let id = inst.id.clone();
    let paths = || backend::launcher().paths.clone();
    match app.detail.tab() {
        "mods" if app.detail.mods.is_none() => fetch(app, "mods", async move { kiln_core::modfiles::list(&paths(), &id).await }, |d, v| d.mods = Some(v)),
        "worlds" if app.detail.worlds.is_none() => fetch(app, "worlds", async move { kiln_core::content::worlds(&paths(), &id).await }, |d, v| d.worlds = Some(v)),
        "servers" if app.detail.servers.is_none() => fetch(app, "servers", async move { kiln_core::content::servers(&paths(), &id).await }, |d, v| d.servers = Some(v)),
        "shots" if app.detail.shots.is_none() => fetch(app, "shots", async move { kiln_core::content::screenshots(&paths(), &id).await }, |d, v| d.shots = Some(v)),
        _ => {}
    }
}

pub fn tabs(app: &mut App, ui: &Ui, left: f32, top: f32) -> f32 {
    let on = app.detail.tab().to_string();
    let chips = kit::Chips { items: TABS, on: &on, size: 13.0, height: 28.0, pad: 13.0 };
    let (picked, r) = kit::chips(ui, Id::new("detailTabs"), pos2(left, top), &chips);
    if let Some(t) = picked {
        app.detail.forget(&t);
        app.detail.tab = t;
        app.detail.viewer = None;
    }

    r.height()
}

pub fn draw(app: &mut App, ui: &mut Ui, left: f32, right: f32, top: f32, inst: &Instance) -> f32 {
    want(app, inst);
    match app.detail.tab() {
        "mods" => mods::draw(app, ui, left, right, top, inst),
        "worlds" => worlds::draw_worlds(app, ui, left, right, top, inst),
        "servers" => worlds::draw_servers(app, ui, left, right, top, inst),
        _ => shots::draw(app, ui, left, right, top, inst),
    }
}

pub fn panel(ui: &Ui, left: f32, right: f32, top: f32, body: impl FnOnce(Rect) -> f32) -> f32 {
    let slot = ui.painter().add(Shape::Noop);
    let inner = Rect::from_min_max(pos2(left + 8.0, top + 8.0), pos2(right - 8.0, top + 8.0));
    let h = body(inner) + 16.0;
    let rect = Rect::from_min_max(pos2(left, top), pos2(right, top + h));
    ui.painter().set(slot, egui::epaint::RectShape::new(rect, kit::R_LG, kit::SURFACE, egui::Stroke::new(1.0, LINE), egui::StrokeKind::Inside));

    h
}

pub fn empty(ui: &Ui, inner: Rect, icon: &'static str, title: &str, body: &str) -> f32 {
    let p = ui.painter();
    let mid = inner.center().x;
    kit::icon(p, icon, pos2(mid, inner.top() + 44.0), 22.0, DIM);
    let t = st(14.0, 600, TEXT);
    kit::text_center(p, pos2(mid, inner.top() + 74.0 + t.line() / 2.0), title, &t);
    let s = st(12.5, 400, MUTED);
    let g = kit::galley_wrap(ui.ctx(), body, &s, (inner.width() - 40.0).min(420.0));
    let h = g.rows.len() as f32 * s.line();
    let at = pos2(mid - g.size().x / 2.0, inner.top() + 74.0 + t.line() + 6.0);
    kit::draw_galley(p, at, g, &s);

    74.0 + t.line() + 6.0 + h + 40.0
}

pub fn loading(ui: &Ui, inner: Rect) -> f32 {
    kit::spin(ui.painter(), pos2(inner.center().x, inner.top() + 50.0), 20.0, kit::ACCENT);

    100.0
}

pub enum Pic {
    Tex(TextureId, [u32; 2]),
    Glyph(&'static str),
}

pub fn row(ui: &Ui, id: Id, r: Rect, pic: Pic, title: &str, sub: &str, right_w: f32) -> egui::Response {
    let resp = ui.interact(r, id, egui::Sense::click());
    let p = ui.painter();
    if resp.hovered() || ui.rect_contains_pointer(r) {
        kit::round_rect(p, r, kit::R, SURFACE_2, None);
    }

    let box_r = Rect::from_min_size(pos2(r.left() + 10.0, r.center().y - 19.0), vec2(38.0, 38.0));
    match pic {
        Pic::Tex(tex, size) => crate::common::picture(p, box_r, 6.into(), tex, size, egui::Color32::WHITE),
        Pic::Glyph(name) => {
            kit::round_rect(p, box_r, 6, SURFACE_3, None);
            kit::icon(p, name, box_r.center(), 17.0, MUTED);
        }
    }

    let x = box_r.right() + 12.0;
    let max = r.right() - right_w - 12.0 - x;
    let t = st(BASE, 550, TEXT);
    let s = st(12.0, 400, DIM);
    let top = r.center().y - (t.line() + s.line()) / 2.0;
    kit::text_clip(p, pos2(x, top), title, &t, max);
    kit::text_clip(p, pos2(x, top + t.line()), sub, &s, max);

    resp
}

pub fn list_gap(p: &egui::Painter, inner: Rect, y: f32) {
    kit::spacer_line(p, y, inner.left() + 10.0, inner.right() - 10.0, LINE);
}
