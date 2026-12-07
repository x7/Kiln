mod biomes;
mod bitmap;
mod clouds;
mod entities;
mod features;
mod mat;
mod mesh;
mod mobs;
mod models;
mod renderer;
mod shaders;
mod textures;
mod world;

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Instant;

use egui::{Color32, ColorImage, TextureHandle, TextureId, TextureOptions};

use crate::pixel::{Rng, hash};
use biomes::{BIOMES, Biome, Camera, MobSpec, biome, flock_specs, generate};
use entities::{Kit, entity_kit};
use mesh::{Mesh, build_mesh};
use mobs::{Herd, Terrain, empty_herd, spawn_herd, step_herd, survey};
use renderer::{Readback, Renderer, Target, View, f3, rgb};
use textures::{TexSet, texture_set};
use world::World;

pub use biomes::BIOMES as SCENES;

pub struct SkyU {
    top: [f32; 3],
    horizon: [f32; 3],
    below: [f32; 3],
    cloud: [f32; 3],
    sun: [f32; 3],
    light: [f32; 3],
    ambient: [f32; 3],
    fog: [f32; 3],
    sun_dir: [f32; 3],
    light_dir: [f32; 3],
    sun_size: f64,
    cloud_alpha: f64,
    fog_density: f64,
    stars: f64,
    aurora: f64,
    moon: f64,
}

pub struct Particle {
    mode: f64,
    count: i32,
    size: f64,
    speed: f64,
    sway: f64,
    span: f64,
    height: f64,
    grow: f64,
    opacity: f64,
    origin: [f32; 3],
    color_a: [f32; 3],
    color_b: [f32; 3],
    additive: bool,
}

pub struct Scene {
    key: String,
    textures: Arc<TexSet>,
    mesh: Mesh,
    sky: SkyU,
    particles: Vec<Particle>,
    floor: f64,
    terrain: Terrain,
    mobs: Vec<MobSpec>,
    camera: Camera,
    kit: Arc<Kit>,
}

const SHOT_TIME: f64 = 24.0;
const WARMUP: f64 = 6.0;
const MAX_EMITTERS: usize = 3;
const SHOTS_PER_FRAME: usize = 2;
const FADE: f32 = 0.5;
const BUSY_FRAME: std::time::Duration = std::time::Duration::from_millis(66);

struct ViewDef {
    fov: f64,
    pitch: f64,
    dist: f64,
    shift: f64,
    look_y: f64,
    spin: f64,
    w: u32,
    h: u32,
    preview: bool,
}

const THUMB: ViewDef = ViewDef { fov: 0.62, pitch: 0.2, dist: 40.0, shift: 0.0, look_y: -1.0, spin: 0.0, w: 520, h: 200, preview: false };
const BANNER: ViewDef = ViewDef { fov: 0.66, pitch: 0.3, dist: 30.0, shift: 0.42, look_y: 1.5, spin: 0.035, w: 0, h: 0, preview: false };
const BACKDROP: ViewDef = ViewDef { shift: 0.0, ..BANNER };

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Banner,
    Backdrop,
    Thumb,
    Tile,
    Preview,
}

impl Kind {
    fn label(self) -> &'static str {
        match self {
            Kind::Banner => "banner",
            Kind::Backdrop => "backdrop",
            Kind::Thumb => "thumb",
            Kind::Tile => "tile",
            Kind::Preview => "preview",
        }
    }

    fn view(self) -> ViewDef {
        match self {
            Kind::Banner => BANNER,
            Kind::Backdrop => BACKDROP,
            Kind::Tile => ViewDef { dist: 34.0, w: 240, h: 150, preview: true, ..THUMB },
            Kind::Preview => ViewDef { preview: true, spin: 0.22, dist: 36.0, ..THUMB },
            Kind::Thumb => THUMB,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Shot {
    pub seed: String,
    pub game: String,
    pub scene: String,
    pub kind: Kind,
}

impl Shot {
    pub fn new(seed: &str, game: &str, scene: &str, kind: Kind) -> Shot {
        Shot { seed: seed.to_string(), game: game.to_string(), scene: scene.to_string(), kind }
    }

    fn build_key(&self) -> String {
        let download = !self.kind.view().preview;

        format!("{}|{}|{}|{download}", self.seed, self.game, self.scene)
    }
}

fn biome_or_first(id: &str) -> &'static Biome {
    biome(id).unwrap_or(&BIOMES[0])
}

pub fn scene_of(id: &str, scene: Option<&str>) -> &'static str {
    if let Some(b) = scene.and_then(biome) {
        return b.id;
    }

    BIOMES[hash(id) as usize % BIOMES.len()].id
}

pub fn backdrop(scene: &str) -> [Color32; 3] {
    let sky = &biome_or_first(scene).sky;

    [sky.top, sky.horizon, sky.below].map(|hex| {
        let [r, g, b] = bitmap::hex(hex);

        Color32::from_rgb(r, g, b)
    })
}

fn col3(hex: &str) -> [f32; 3] {
    f3(rgb(hex))
}

fn sky_uniforms(b: &Biome) -> SkyU {
    let s = &b.sky;
    let [x, y, z] = match s.sun_dir[1] > 0.0 {
        true => s.sun_dir,
        false => [0.4, 0.0, 0.3],
    };
    let moon = match s.moon {
        true => 1.0,
        false => 0.0,
    };

    SkyU {
        top: col3(s.top),
        horizon: col3(s.horizon),
        below: col3(s.below),
        cloud: col3(s.cloud),
        sun: col3(s.sun),
        light: col3(s.light),
        ambient: col3(s.ambient),
        fog: col3(s.fog),
        sun_dir: f3(s.sun_dir),
        light_dir: f3([x, y.max(0.9), z]),
        sun_size: s.sun_size,
        cloud_alpha: s.cloud_alpha,
        fog_density: s.fog_density,
        stars: s.stars,
        aurora: s.aurora,
        moon,
    }
}

fn mode_id(mode: &str) -> f64 {
    match mode {
        "rise" => 0.0,
        "fall" => 1.0,
        "float" => 2.0,
        _ => 3.0,
    }
}

fn particle_list(b: &Biome, w: &World) -> Vec<Particle> {
    let p = &b.particles;
    let ambient = Particle {
        mode: mode_id(p.mode),
        count: p.count,
        size: p.size,
        speed: p.speed,
        sway: p.sway,
        span: 18.0,
        height: 30.0,
        grow: 0.0,
        opacity: 1.0,
        origin: [0.0, -14.0, 0.0],
        color_a: col3(p.colors[0]),
        color_b: col3(p.colors[1]),
        additive: p.additive,
    };
    let smoke = w.emitters.iter().take(MAX_EMITTERS).map(|e| {
        let colors = match e.soul {
            true => ["#9adce8", "#5a8a98"],
            false => ["#d8d8d8", "#8a8a8a"],
        };

        Particle {
            mode: 0.0,
            count: 40,
            size: 0.5,
            speed: 0.6,
            sway: 0.2,
            span: 0.12,
            height: 7.0,
            grow: 2.2,
            opacity: 0.4,
            origin: f3(e.at),
            color_a: col3(colors[0]),
            color_b: col3(colors[1]),
            additive: false,
        }
    });

    std::iter::once(ambient).chain(smoke).collect()
}

fn assemble(seed: &str, id: &str, textures: Arc<TexSet>, kit: Arc<Kit>) -> Scene {
    let b = biome_or_first(id);
    let mut w = World::default();
    let mut rand = Rng::new(&format!("{seed}-{id}"));
    let cols = generate(&mut w, b, &mut rand, 7);
    let floor = cols.iter().map(|c| c.bottom).min().unwrap_or(0) as f64;

    Scene {
        key: [seed, &textures.id, id].join("|"),
        mesh: build_mesh(&w, &textures.index),
        sky: sky_uniforms(b),
        particles: particle_list(b, &w),
        floor,
        terrain: survey(&w, &cols),
        mobs: b.mobs.iter().chain(flock_specs(b.back.flock)).copied().collect(),
        camera: b.camera,
        textures,
        kit,
    }
}

async fn build_scene(seed: String, game: String, id: String, download: bool) -> Option<Arc<Scene>> {
    let (textures, kit) = tokio::join!(texture_set(&game, download), entity_kit(&game, download));
    let job = tokio::task::spawn_blocking(move || assemble(&seed, &id, textures, kit));

    job.await.ok().map(Arc::new)
}

fn warm_herd(scene: &Scene, seed: &str, secs: f64) -> Herd {
    let mut herd = spawn_herd(&scene.mobs, &scene.terrain, &scene.kit, seed);
    let mut t = 0.0;
    while t < secs {
        step_herd(&mut herd, &scene.terrain, 0.1);
        t += 0.1;
    }

    herd
}

fn yaw_for(seed: &str) -> f64 {
    0.5 + (hash(seed) % 628) as f64 / 100.0
}

fn make_view(d: &ViewDef, cam: Camera, w: u32, h: u32, yaw: f64) -> View {
    View {
        fov: d.fov,
        pitch: cam.pitch.unwrap_or(d.pitch),
        dist: cam.dist.unwrap_or(d.dist),
        shift: d.shift,
        look_y: d.look_y,
        w,
        h,
        yaw,
    }
}

fn live_camera(kind: Kind, cam: &Camera, base: f64, t: f64) -> (Camera, f64) {
    match kind {
        Kind::Banner | Kind::Backdrop => (*cam, banner_yaw(cam, base, t)),
        _ => (Camera::default(), base + t * kind.view().spin),
    }
}

fn banner_yaw(cam: &Camera, base: f64, t: f64) -> f64 {
    let spin = cam.spin.unwrap_or(BANNER.spin);
    if let Some(sweep) = cam.sweep {
        return base + (t * spin).sin() * sweep;
    }

    base + t * spin
}

enum Build {
    Pending,
    Ready(Arc<Scene>),
    Failed,
}

struct Live {
    shot: Shot,
    scene: Option<Arc<Scene>>,
    herd: Herd,
    yaw: f64,
    start: Instant,
    last: f64,
    shown: Option<Instant>,
    drawn: bool,
}

pub struct LiveFrame {
    pub texture: TextureId,
    pub opacity: f32,
    pub size: [u32; 2],
}

pub struct Scenes {
    renderer: Option<Renderer>,
    shot_target: Option<Target>,
    live_target: Option<Target>,
    live_texture: Option<TextureId>,
    builds: HashMap<String, Build>,
    done_tx: Sender<(String, Option<Arc<Scene>>)>,
    done_rx: Receiver<(String, Option<Arc<Scene>>)>,
    shots: HashMap<Shot, TextureHandle>,
    queue: VecDeque<Shot>,
    queued: HashSet<Shot>,
    live: Option<Live>,
    wanted_live: Option<(Shot, [u32; 2])>,
    stream: Option<Live>,
    stream_target: Option<Target>,
    stream_read: Option<Readback>,
    pub paused: bool,
    last_live: Option<Instant>,
}

impl Scenes {
    pub fn new(gl: Option<Arc<glow::Context>>) -> Scenes {
        let renderer = gl.and_then(|gl| match Renderer::new(gl) {
            Ok(r) => Some(r),
            Err(e) => {
                eprintln!("3D scenes disabled: {e}");
                None
            }
        });
        let (done_tx, done_rx) = channel();

        Scenes {
            renderer,
            shot_target: None,
            live_target: None,
            live_texture: None,
            builds: HashMap::new(),
            done_tx,
            done_rx,
            shots: HashMap::new(),
            queue: VecDeque::new(),
            queued: HashSet::new(),
            live: None,
            wanted_live: None,
            stream: None,
            stream_target: None,
            stream_read: None,
            paused: false,
            last_live: None,
        }
    }

    pub fn thumb(&mut self, shot: Shot) -> Option<TextureId> {
        if let Some(t) = self.shots.get(&shot) {
            return Some(t.id());
        }

        if self.renderer.is_some() && self.queued.insert(shot.clone()) {
            self.queue.push_back(shot);
        }

        None
    }

    pub fn live(&mut self, shot: Shot, size: [u32; 2]) -> Option<LiveFrame> {
        self.wanted_live = Some((shot.clone(), size));
        let live = self.live.as_ref().filter(|l| l.shot == shot && l.drawn)?;
        let shown = live.shown?;
        let opacity = (shown.elapsed().as_secs_f32() / FADE).min(1.0);
        let target = self.live_target.as_ref()?;

        Some(LiveFrame { texture: self.live_texture?, opacity, size: [target.w, target.h] })
    }

    fn scene(&mut self, ctx: &egui::Context, shot: &Shot) -> Option<Arc<Scene>> {
        let key = shot.build_key();
        match self.builds.get(&key) {
            Some(Build::Ready(s)) => return Some(s.clone()),
            Some(_) => return None,
            None => {}
        }

        self.builds.insert(key.clone(), Build::Pending);
        let tx = self.done_tx.clone();
        let ctx = ctx.clone();
        let (seed, game, id, download) = (shot.seed.clone(), shot.game.clone(), shot.scene.clone(), !shot.kind.view().preview);
        crate::backend::spawn(async move {
            let scene = build_scene(seed, game, id, download).await;
            let _ = tx.send((key, scene));
            ctx.request_repaint();
        });

        None
    }

    fn collect(&mut self) {
        while let Ok((key, scene)) = self.done_rx.try_recv() {
            let state = match scene {
                Some(s) => Build::Ready(s),
                None => Build::Failed,
            };
            self.builds.insert(key, state);
        }
    }

    fn shoot(&mut self, ctx: &egui::Context, shot: &Shot, scene: &Scene) {
        let d = shot.kind.view();
        let view = make_view(&d, Camera::default(), d.w, d.h, yaw_for(&shot.seed));
        let herd = warm_herd(scene, &shot.seed, SHOT_TIME);
        let r = match self.renderer.as_mut() {
            Some(r) => r,
            None => return,
        };

        let gl = r.gl().clone();
        if self.shot_target.is_none() {
            self.shot_target = Target::new(&gl, d.w, d.h).ok();
        }

        let target = match self.shot_target.as_mut() {
            Some(t) => t,
            None => return,
        };

        target.resize(&gl, d.w, d.h);
        r.draw(target, scene, &view, SHOT_TIME, Some(&herd));
        let px = target.read(&gl);
        let img = ColorImage::from_rgba_unmultiplied([d.w as usize, d.h as usize], &px);
        let name = format!("shot-{}-{}-{}-{}", shot.seed, shot.game, shot.scene, shot.kind.label());
        let tex = ctx.load_texture(name, img, TextureOptions::NEAREST);
        self.shots.insert(shot.clone(), tex);
    }

    fn run_queue(&mut self, ctx: &egui::Context) {
        let mut done = 0;
        let mut waiting = VecDeque::new();

        while let Some(shot) = self.queue.pop_front() {
            if done >= SHOTS_PER_FRAME {
                waiting.push_back(shot);
                continue;
            }

            let key = shot.build_key();
            if matches!(self.builds.get(&key), Some(Build::Failed)) {
                continue;
            }

            let scene = match self.scene(ctx, &shot) {
                Some(s) => s,
                None => {
                    waiting.push_back(shot);
                    continue;
                }
            };

            self.shoot(ctx, &shot, &scene);
            done += 1;
        }

        self.queue = waiting;
        if !self.queue.is_empty() {
            ctx.request_repaint();
        }
    }

    fn switch_live(&mut self, ctx: &egui::Context, shot: &Shot) {
        let mut slot = self.live.take();
        self.attach(ctx, &mut slot, shot);
        self.live = slot;
    }

    fn attach(&mut self, ctx: &egui::Context, slot: &mut Option<Live>, shot: &Shot) {
        let same = slot.as_ref().is_some_and(|l| l.shot == *shot);
        if !same {
            *slot = Some(Live {
                shot: shot.clone(),
                scene: None,
                herd: empty_herd(),
                yaw: yaw_for(&shot.seed),
                start: Instant::now(),
                last: 0.0,
                shown: None,
                drawn: false,
            });
        }

        let waiting = slot.as_ref().is_some_and(|l| l.scene.is_none());
        if !waiting {
            return;
        }

        let scene = match self.scene(ctx, shot) {
            Some(s) => s,
            None => return,
        };

        let herd = warm_herd(&scene, &shot.seed, WARMUP);
        if let Some(live) = slot.as_mut() {
            live.scene = Some(scene);
            live.herd = herd;
            live.start = Instant::now();
            live.last = 0.0;
        }
    }

    fn draw_live(&mut self, frame: &mut eframe::Frame, size: [u32; 2]) {
        let (r, live) = match (self.renderer.as_mut(), self.live.as_mut()) {
            (Some(r), Some(l)) => (r, l),
            _ => return,
        };

        let gl = r.gl().clone();
        if self.live_target.is_none() {
            self.live_target = Target::new(&gl, size[0], size[1]).ok();
        }

        let target = match self.live_target.as_mut() {
            Some(t) => t,
            None => return,
        };

        if self.live_texture.is_none() {
            self.live_texture = Some(frame.register_native_glow_texture(target.texture));
        }

        draw_into(r, live, target, size);
    }

    pub fn stream_frame(&mut self, ctx: &egui::Context, shot: &Shot, size: [u32; 2], sink: &mut dyn FnMut([u32; 2], &[u8])) {
        let mut slot = self.stream.take();
        self.attach(ctx, &mut slot, shot);
        self.render_stream(slot.as_mut(), size, sink);
        self.stream = slot;
    }

    fn render_stream(&mut self, live: Option<&mut Live>, size: [u32; 2], sink: &mut dyn FnMut([u32; 2], &[u8])) -> Option<()> {
        let r = self.renderer.as_mut()?;
        let live = live?;
        let gl = r.gl().clone();
        if self.stream_target.is_none() {
            self.stream_target = Target::new(&gl, size[0], size[1]).ok();
            self.stream_read = Readback::new(&gl).ok();
        }

        let target = self.stream_target.as_mut()?;
        if !draw_into(r, live, target, size) {
            return None;
        }

        let dims = [target.w, target.h];
        self.stream_read.as_mut()?.read(&gl, target, &mut |px| sink(dims, px));

        Some(())
    }

    pub fn frame(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.collect();
        self.run_queue(ctx);

        let wanted = self.wanted_live.take();
        let (shot, size) = match wanted {
            Some(w) => w,
            None => return,
        };

        self.switch_live(ctx, &shot);
        if !self.paused {
            self.draw_live(frame, size);
            ctx.request_repaint();
            return;
        }

        let due = self.last_live.is_none_or(|t| t.elapsed() >= BUSY_FRAME);
        if due {
            self.draw_live(frame, size);
            self.last_live = Some(Instant::now());
        }

        ctx.request_repaint_after(BUSY_FRAME);
    }
}

fn draw_into(r: &mut Renderer, live: &mut Live, target: &mut Target, size: [u32; 2]) -> bool {
    let scene = match live.scene.clone() {
        Some(s) => s,
        None => return false,
    };

    let t = live.start.elapsed().as_secs_f64();
    let dt = (t - live.last).min(0.1);
    live.last = t;
    step_herd(&mut live.herd, &scene.terrain, dt);

    let gl = r.gl().clone();
    target.resize(&gl, size[0], size[1]);
    let kind = live.shot.kind;
    let (cam, yaw) = live_camera(kind, &scene.camera, live.yaw, t);
    let view = make_view(&kind.view(), cam, target.w, target.h, yaw);
    r.draw(target, &scene, &view, t, Some(&live.herd));
    live.drawn = true;
    if live.shown.is_none() {
        live.shown = Some(Instant::now());
    }

    true
}

pub fn shot_for(id: &str, game: &str, scene: Option<&str>, kind: Kind) -> Shot {
    Shot::new(id, game, scene_of(id, scene), kind)
}
