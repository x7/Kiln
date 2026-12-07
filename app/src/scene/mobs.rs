use std::f64::consts::PI;
use std::sync::Arc;

use indexmap::IndexMap;

use super::biomes::MobSpec;
use super::entities::{Geo, Kit, Pose, Poses, emit_shadow, emit_skin, geometry, has_tex, tex_width};
use super::mat::{Mat, chain, multiply, rot_y, scaling, translation};
use super::mesh::{Def, Shape, def};
use super::renderer::rgb;
use super::world::{Col, World, pick};
use crate::pixel::Rng;

const WOOL: [&str; 8] = ["#f9fffe", "#f9fffe", "#f9fffe", "#f9fffe", "#9d9d97", "#3a3a40", "#835432", "#f38baa"];
const PROFESSIONS: [&str; 8] = ["farmer", "librarian", "cleric", "fisherman", "shepherd", "armorer", "toolsmith", "cartographer"];
const FLOWERS: [&str; 10] = ["poppy", "dandelion", "oxeye", "cornflower", "allium", "petals", "tulip", "blossom", "berry", "eyeblossom"];
const FLOWER_TOPS: [&str; 2] = ["cherry_leaves", "flowering_azalea_leaves"];

#[derive(Clone, Copy, PartialEq)]
enum Rig {
    None,
    Quad,
    Chicken,
    Biped,
    Ender,
    Zombie,
    Villager,
    Golem,
    Snow,
    Bee,
    Allay,
    Ghast,
    Strider,
    Warden,
    Shulker,
    Parrot,
    Bat,
}

#[derive(Clone, Copy, PartialEq)]
enum Move {
    Walk,
    Lava,
    Blink,
    Hop,
    Fly,
    Circle,
    Still,
}

struct SkinDef {
    model: &'static str,
    tex: &'static str,
    wool: bool,
    glow: bool,
    trans: bool,
    pulse: f64,
}

const fn skin(model: &'static str, tex: &'static str) -> SkinDef {
    SkinDef { model, tex, wool: false, glow: false, trans: false, pulse: 0.0 }
}

const fn glowing(model: &'static str, tex: &'static str, pulse: f64) -> SkinDef {
    SkinDef { glow: true, trans: true, pulse, ..skin(model, tex) }
}

struct Kind {
    skins: &'static [SkinDef],
    villager: bool,
    rig: Rig,
    mv: Move,
    speed: f64,
    graze: f64,
    peck: bool,
    shadow: f64,
    scale: f64,
    lift: Option<[f64; 2]>,
    low: bool,
    pick_one: bool,
    flock: bool,
    jitter: f64,
}

const KIND: Kind = Kind {
    skins: &[],
    villager: false,
    rig: Rig::None,
    mv: Move::Walk,
    speed: 0.0,
    graze: 0.0,
    peck: false,
    shadow: 0.0,
    scale: 1.0,
    lift: None,
    low: false,
    pick_one: false,
    flock: false,
    jitter: 0.0,
};

const PARROTS: [SkinDef; 5] = [
    skin("parrot", "parrot_red_blue"),
    skin("parrot", "parrot_blue"),
    skin("parrot", "parrot_green"),
    skin("parrot", "parrot_yellow_blue"),
    skin("parrot", "parrot_grey"),
];

const fn quad(skins: &'static [SkinDef], speed: f64, graze: f64, shadow: f64) -> Kind {
    Kind { skins, rig: Rig::Quad, speed, graze, shadow, ..KIND }
}

const fn chicken(skins: &'static [SkinDef]) -> Kind {
    Kind { skins, rig: Rig::Chicken, speed: 2.4, peck: true, shadow: 0.3, ..KIND }
}

const fn walker(skins: &'static [SkinDef], rig: Rig, speed: f64, shadow: f64) -> Kind {
    Kind { skins, rig, speed, shadow, ..KIND }
}

static KINDS: &[(&str, Kind)] = &[
    (
        "sheep",
        quad(&[skin("sheep", "sheep"), SkinDef { wool: true, ..skin("sheep_wool", "sheep_wool") }], 2.3, 6.0, 0.55),
    ),
    ("cow", quad(&[skin("cow", "cow")], 1.8, 6.0, 0.7)),
    ("cow_warm", quad(&[skin("cow", "cow_warm")], 1.8, 6.0, 0.7)),
    ("mooshroom", quad(&[skin("cow", "mooshroom")], 1.8, 6.0, 0.7)),
    ("pig", quad(&[skin("pig", "pig")], 2.6, 3.0, 0.55)),
    ("polar_bear", quad(&[skin("polar_bear", "polar_bear")], 2.2, 0.0, 0.85)),
    ("panda", quad(&[skin("panda", "panda")], 1.1, 3.0, 0.95)),
    ("chicken", chicken(&[skin("chicken", "chicken")])),
    ("chicken_warm", chicken(&[skin("chicken", "chicken_warm")])),
    ("bee", Kind { skins: &[skin("bee", "bee")], rig: Rig::Bee, mv: Move::Fly, speed: 3.5, lift: Some([0.4, 2.2]), ..KIND }),
    ("allay", Kind { skins: &[skin("allay", "allay")], rig: Rig::Allay, mv: Move::Fly, speed: 2.6, lift: Some([0.6, 2.2]), low: true, ..KIND }),
    ("villager", Kind { villager: true, ..walker(&[], Rig::Villager, 1.6, 0.45) }),
    ("iron_golem", walker(&[skin("iron_golem", "iron_golem")], Rig::Golem, 1.0, 0.9)),
    ("snow_golem", walker(&[skin("snow_golem", "snow_golem")], Rig::Snow, 1.7, 0.5)),
    ("zombie", walker(&[skin("zombie", "zombie")], Rig::Zombie, 2.0, 0.45)),
    ("skeleton", walker(&[skin("skeleton", "skeleton")], Rig::Biped, 2.4, 0.4)),
    ("piglin", walker(&[skin("piglin", "piglin")], Rig::Biped, 2.0, 0.45)),
    (
        "enderman",
        Kind { mv: Move::Blink, ..walker(&[skin("enderman", "enderman"), glowing("enderman", "enderman_eyes", 0.0)], Rig::Ender, 2.8, 0.45) },
    ),
    (
        "slime",
        Kind { skins: &[skin("slime", "slime"), SkinDef { trans: true, ..skin("slime_outer", "slime") }], mv: Move::Hop, scale: 2.0, shadow: 0.6, ..KIND },
    ),
    (
        "warden",
        walker(
            &[skin("warden", "warden"), glowing("warden", "warden_glow", 1.3), glowing("warden", "warden_heart", 3.2)],
            Rig::Warden,
            1.2,
            1.0,
        ),
    ),
    ("ghast", Kind { skins: &[skin("ghast", "ghast")], rig: Rig::Ghast, mv: Move::Circle, scale: 4.5, ..KIND }),
    ("happy_ghast", Kind { skins: &[skin("ghast", "happy_ghast")], rig: Rig::Ghast, mv: Move::Circle, scale: 4.0, ..KIND }),
    ("strider", Kind { mv: Move::Lava, ..walker(&[skin("strider", "strider")], Rig::Strider, 1.3, 0.7) }),
    ("shulker", Kind { skins: &[skin("shulker", "shulker")], rig: Rig::Shulker, mv: Move::Still, shadow: 0.6, ..KIND }),
    ("parrot", Kind { skins: &PARROTS, pick_one: true, flock: true, rig: Rig::Parrot, mv: Move::Circle, scale: 1.6, ..KIND }),
    ("bat", Kind { skins: &[skin("bat", "bat")], flock: true, jitter: 1.6, rig: Rig::Bat, mv: Move::Circle, scale: 2.0, ..KIND }),
];

fn kind_of(name: &str) -> Option<&'static Kind> {
    KINDS.iter().find(|(k, _)| *k == name).map(|(_, k)| k)
}

#[derive(Clone, Copy)]
pub struct Spot {
    pub x: i32,
    pub z: i32,
    pub y: f64,
}

pub type Grid = IndexMap<(i32, i32), Spot>;

#[derive(Default)]
pub struct Terrain {
    pub ground: Arc<Grid>,
    pub lava: Arc<Grid>,
    pub flowers: Vec<Spot>,
    pub canopy: Vec<Spot>,
    pub tops: Vec<Spot>,
}

fn lerp(a: f64, b: f64, k: f64) -> f64 {
    a + (b - a) * k
}

fn solid(b: Option<&Def>) -> bool {
    b.is_some_and(|b| b.shape == Shape::Cube && !b.cutout && !b.translucent)
}

fn passable(ty: &str) -> bool {
    def(ty).is_some_and(|d| d.shape == Shape::Cross || d.shape == Shape::Carpet)
}

fn top_block(w: &World, col: &Col) -> Option<(&'static str, i32)> {
    let mut y = col.top + 12;
    while y >= col.bottom {
        if let Some(ty) = w.get(col.x, y, col.z).filter(|t| !passable(t)) {
            return Some((ty, y));
        }

        y -= 1;
    }

    None
}

struct Survey {
    ground: Grid,
    lava: Grid,
    flowers: Vec<Spot>,
    canopy: Vec<Spot>,
    tops: Vec<Spot>,
}

fn classify(ret: &mut Survey, w: &World, col: &Col, ty: &str, y: i32) {
    let spot = Spot { x: col.x, z: col.z, y: (y + 1) as f64 };
    if ty == "lava" {
        ret.lava.insert((col.x, col.z), Spot { y: y as f64 + 0.45, ..spot });
        return;
    }

    if FLOWER_TOPS.iter().any(|f| ty.contains(f)) {
        ret.canopy.push(spot);
    }

    if !solid(def(ty)) {
        return;
    }

    ret.tops.push(spot);
    if y > col.top + 1 {
        return;
    }

    ret.ground.insert((col.x, col.z), spot);
    let plant = w.get(col.x, y + 1, col.z);
    if plant.is_some_and(|p| FLOWERS.iter().any(|f| p.contains(f))) {
        ret.flowers.push(spot);
    }
}

pub fn survey(w: &World, cols: &[Col]) -> Terrain {
    let mut ret = Survey { ground: Grid::new(), lava: Grid::new(), flowers: Vec::new(), canopy: Vec::new(), tops: Vec::new() };
    for col in cols {
        if let Some((ty, y)) = top_block(w, col) {
            classify(&mut ret, w, col, ty, y);
        }
    }

    Terrain { ground: Arc::new(ret.ground), lava: Arc::new(ret.lava), flowers: ret.flowers, canopy: ret.canopy, tops: ret.tops }
}

struct Skin {
    parts: Geo,
    scale: f64,
    trans: bool,
    glow: bool,
    pulse: f64,
    tint: [f64; 3],
}

struct Jump {
    from: (f64, f64),
    to: (f64, f64),
    t: f64,
    dur: f64,
    height: f64,
}

pub struct Mob {
    kind: &'static Kind,
    grid: Arc<Grid>,
    cells: Vec<Spot>,
    seed: f64,
    scale: f64,
    x: f64,
    y: f64,
    z: f64,
    ground: f64,
    yaw: f64,
    stride: f64,
    amp: f64,
    busy_amt: f64,
    look: f64,
    look_goal: f64,
    wait: f64,
    hover: f64,
    vel: [f64; 3],
    land: f64,
    air: f64,
    blink: f64,
    angle: f64,
    radius: f64,
    omega: f64,
    busy: bool,
    moving: bool,
    goal: Option<[f64; 3]>,
    jump: Option<Jump>,
    skins: Vec<Skin>,
}

pub struct Herd {
    mobs: Vec<Mob>,
    rand: Rng,
}

type Others = Vec<(f64, f64, f64)>;

fn crowded(others: &Others, x: f64, z: f64) -> bool {
    others.iter().any(|(ox, oz, s)| (ox - x).hypot(oz - z) < 1.1 * s.max(1.0))
}

fn heading(dx: f64, dz: f64) -> f64 {
    (-dx).atan2(-dz)
}

fn turn(from: f64, to: f64, k: f64) -> f64 {
    let diff = to - from;
    let diff = diff.sin().atan2(diff.cos());

    from + diff * k.min(1.0)
}

fn cell(grid: &Grid, x: f64, z: f64) -> Option<&Spot> {
    grid.get(&(x.floor() as i32, z.floor() as i32))
}

fn clear_path(grid: &Grid, from: (f64, f64), to: (f64, f64)) -> bool {
    let dist = (to.0 - from.0).hypot(to.1 - from.1);
    let steps = (dist / 0.3).ceil() as i32;
    let mut prev = cell(grid, from.0, from.1).map(|c| c.y);

    for i in 1..=steps {
        let k = i as f64 / steps as f64;
        let c = match cell(grid, lerp(from.0, to.0, k), lerp(from.1, to.1, k)) {
            Some(c) => c,
            None => return false,
        };

        if prev.is_some_and(|p| (c.y - p).abs() > 1.0) {
            return false;
        }

        prev = Some(c.y);
    }

    true
}

fn goal_for(mob: &Mob, others: &Others, rand: &mut Rng, range: [f64; 2]) -> Option<(f64, f64)> {
    for _ in 0..14 {
        let c = pick(&mob.cells, rand);
        let x = c.x as f64 + 0.5 + (rand.next() - 0.5) * 0.5;
        let z = c.z as f64 + 0.5 + (rand.next() - 0.5) * 0.5;
        let d = (x - mob.x).hypot(z - mob.z);
        let fits = d > range[0] && d < range[1] && !crowded(others, x, z);
        if fits && clear_path(&mob.grid, (mob.x, mob.z), (x, z)) {
            return Some((x, z));
        }
    }

    None
}

fn rest(mob: &mut Mob, rand: &mut Rng) {
    mob.wait = 1.5 + rand.next() * 4.5;
    mob.busy = (mob.kind.graze > 0.0 || mob.kind.peck) && rand.next() < 0.6;
    mob.look_goal = (rand.next() - 0.5) * 1.6;
}

fn walk(mob: &mut Mob, others: &Others, rand: &mut Rng, dt: f64) {
    if mob.wait > 0.0 {
        mob.wait -= dt;
        mob.moving = false;

        return;
    }

    mob.busy = false;
    if mob.goal.is_none() {
        mob.goal = goal_for(mob, others, rand, [1.2, 5.0]).map(|(x, z)| [x, 0.0, z]);
    }

    let [gx, _, gz] = match mob.goal {
        Some(g) => g,
        None => {
            mob.wait = 0.8;
            return;
        }
    };

    let dx = gx - mob.x;
    let dz = gz - mob.z;
    let dist = dx.hypot(dz);
    if dist < 0.12 {
        mob.goal = None;
        rest(mob, rand);

        return;
    }

    let want = heading(dx, dz);
    mob.yaw = turn(mob.yaw, want, dt * 5.0);
    let facing = (want - mob.yaw).cos();
    let step = dist.min(mob.kind.speed * dt * facing.max(0.0));
    mob.x += dx / dist * step;
    mob.z += dz / dist * step;
    mob.stride += step;
    mob.moving = step > 0.0;
    mob.look_goal = 0.0;
}

fn teleport(mob: &mut Mob, rand: &mut Rng) {
    let c = pick(&mob.cells, rand);
    mob.x = c.x as f64 + 0.5;
    mob.z = c.z as f64 + 0.5;
    mob.y = c.y;
    mob.goal = None;
    mob.wait = 1.5;
    mob.blink = 7.0 + rand.next() * 9.0;
}

fn blink(mob: &mut Mob, others: &Others, rand: &mut Rng, dt: f64) {
    mob.blink -= dt;
    if mob.blink > 0.0 {
        walk(mob, others, rand, dt);
        return;
    }

    teleport(mob, rand);
}

fn hop_air(mob: &mut Mob, rand: &mut Rng, dt: f64) {
    let j = match mob.jump.as_mut() {
        Some(j) => j,
        None => return,
    };

    j.t = (j.t + dt / j.dur).min(1.0);
    mob.x = lerp(j.from.0, j.to.0, j.t);
    mob.z = lerp(j.from.1, j.to.1, j.t);
    mob.air = (PI * j.t).sin() * j.height;
    if j.t >= 1.0 {
        mob.jump = None;
        mob.air = 0.0;
        mob.land = 0.0;
        mob.wait = 0.5 + rand.next() * 1.6;
    }
}

fn hop(mob: &mut Mob, others: &Others, rand: &mut Rng, dt: f64) {
    mob.land += dt;
    if mob.jump.is_some() {
        hop_air(mob, rand, dt);
        return;
    }

    mob.wait -= dt;
    if mob.wait > 0.0 {
        return;
    }

    let to = match goal_for(mob, others, rand, [0.8, 2.6]) {
        Some(t) => t,
        None => {
            mob.wait = 0.6;
            return;
        }
    };

    mob.yaw = heading(to.0 - mob.x, to.1 - mob.z);
    let height = 0.9 + rand.next() * 0.5;
    mob.jump = Some(Jump { from: (mob.x, mob.z), to, t: 0.0, dur: 0.6, height });
}

fn fly_goal(mob: &Mob, terrain: &Terrain, rand: &mut Rng) -> [f64; 3] {
    let pool: Vec<&Vec<Spot>> = match mob.kind.low {
        true => vec![&mob.cells],
        false => vec![&terrain.flowers, &terrain.canopy, &mob.cells],
    };
    let spots = pool.into_iter().find(|l| !l.is_empty()).unwrap_or(&mob.cells);
    let c = pick(spots, rand);
    let [lo, hi] = mob.kind.lift.unwrap_or([0.0, 0.0]);

    [c.x as f64 + 0.5, c.y + lo + rand.next() * (hi - lo), c.z as f64 + 0.5]
}

fn fly(mob: &mut Mob, terrain: &Terrain, rand: &mut Rng, dt: f64) {
    let g = match mob.goal {
        Some(g) => g,
        None => fly_goal(mob, terrain, rand),
    };
    mob.goal = Some(g);

    let d = [g[0] - mob.x, g[1] - mob.y, g[2] - mob.z];
    let dist = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if dist < 0.3 {
        mob.hover -= dt;
    }

    if mob.hover <= 0.0 {
        mob.goal = None;
        mob.hover = 0.6 + rand.next() * 2.4;

        return;
    }

    let speed = mob.kind.speed * dist.min(1.0);
    let k = (dt * 2.5).min(1.0);
    let div = match dist == 0.0 {
        true => 1.0,
        false => dist,
    };
    mob.vel = [0, 1, 2].map(|i| lerp(mob.vel[i], d[i] / div * speed, k));
    mob.x += mob.vel[0] * dt;
    mob.y += mob.vel[1] * dt;
    mob.z += mob.vel[2] * dt;
    if mob.vel[0].hypot(mob.vel[2]) > 0.15 {
        mob.yaw = turn(mob.yaw, heading(mob.vel[0], mob.vel[2]), dt * 6.0);
    }

    mob.moving = speed > 0.2;
}

fn circle(mob: &mut Mob, dt: f64) {
    mob.angle += dt * mob.omega;
    let r = mob.radius + (mob.angle * 9.0 + mob.seed).sin() * mob.kind.jitter;
    mob.x = mob.angle.cos() * r;
    mob.z = mob.angle.sin() * r;
    mob.yaw = heading(-mob.angle.sin() * mob.omega, mob.angle.cos() * mob.omega);
}

fn grounded(mv: Move) -> bool {
    !matches!(mv, Move::Fly | Move::Circle)
}

fn settle(mob: &mut Mob, dt: f64) {
    if !grounded(mob.kind.mv) {
        return;
    }

    if let Some(c) = cell(&mob.grid, mob.x, mob.z) {
        mob.ground = lerp(mob.ground, c.y, (dt * 10.0).min(1.0));
    }

    mob.y = mob.ground + mob.air;
}

fn flag(on: bool) -> f64 {
    match on {
        true => 1.0,
        false => 0.0,
    }
}

fn ease(mob: &mut Mob, dt: f64) {
    let k = (dt * 4.0).min(1.0);
    mob.amp = lerp(mob.amp, flag(mob.moving), k);
    mob.busy_amt = lerp(mob.busy_amt, flag(mob.busy), (dt * 3.0).min(1.0));
    mob.look = lerp(mob.look, mob.look_goal, (dt * 1.5).min(1.0));
}

fn others(mobs: &[Mob], skip: usize) -> Others {
    mobs.iter().enumerate().filter(|(i, _)| *i != skip).map(|(_, o)| (o.x, o.z, o.scale)).collect()
}

fn step_mob(mob: &mut Mob, near: &Others, terrain: &Terrain, rand: &mut Rng, dt: f64) {
    match mob.kind.mv {
        Move::Walk | Move::Lava => walk(mob, near, rand, dt),
        Move::Blink => blink(mob, near, rand, dt),
        Move::Hop => hop(mob, near, rand, dt),
        Move::Fly => fly(mob, terrain, rand, dt),
        Move::Circle => circle(mob, dt),
        Move::Still => {}
    }

    settle(mob, dt);
    ease(mob, dt);
}

pub fn step_herd(herd: &mut Herd, terrain: &Terrain, dt: f64) {
    for i in 0..herd.mobs.len() {
        let near = others(&herd.mobs, i);
        step_mob(&mut herd.mobs[i], &near, terrain, &mut herd.rand, dt);
    }
}

fn rx(x: f64) -> Pose {
    Pose { rot: [x, 0.0, 0.0], off: [0.0; 3] }
}

fn rot(r: [f64; 3]) -> Pose {
    Pose { rot: r, off: [0.0; 3] }
}

fn head_pose(mob: &Mob, t: f64, drop: f64) -> Pose {
    let g = mob.busy_amt;
    let chew = (t * 9.0).sin() * 0.08 * g;
    let peck = match mob.kind.peck {
        true => (t * 7.0 + mob.seed).sin().max(0.0) * g,
        false => 0.0,
    };

    Pose { rot: [g * 0.85 + chew + peck * 0.9, mob.look * (1.0 - g), 0.0], off: [0.0, g * drop + peck * 2.0, 0.0] }
}

fn swing(mob: &Mob, k: f64) -> f64 {
    (mob.stride * 2.66).sin() * k * mob.amp
}

fn legs(mob: &Mob, k: f64) -> (Poses, f64) {
    let s = swing(mob, k);

    (vec![("rleg", rx(s)), ("lleg", rx(-s))], s)
}

fn with(mut base: Poses, more: Poses) -> Poses {
    base.extend(more);

    base
}

const TENTACLES: [&str; 9] = ["t0", "t1", "t2", "t3", "t4", "t5", "t6", "t7", "t8"];

fn pose_simple(mob: &Mob, t: f64) -> Poses {
    match mob.kind.rig {
        Rig::Quad => {
            let s = swing(mob, 0.9);

            vec![("rh", rx(s)), ("lh", rx(-s)), ("rf", rx(-s)), ("lf", rx(s)), ("head", head_pose(mob, t, mob.kind.graze))]
        }
        Rig::Chicken => {
            let (l, _) = legs(mob, 1.1);
            let flap = ((t * 0.7 + mob.seed).sin() - 0.85).max(0.0) * 8.0 * (0.5 + 0.5 * (t * 30.0).sin());

            with(l, vec![("head", head_pose(mob, t, 0.0)), ("rwing", rot([0.0, 0.0, flap])), ("lwing", rot([0.0, 0.0, -flap]))])
        }
        Rig::Bee => {
            let flap = (t * 55.0 + mob.seed).cos() * 0.5;

            vec![
                ("rwing", rot([0.0, 0.0, flap])),
                ("lwing", rot([0.0, 0.0, -flap])),
                ("legs", rx(0.8)),
                ("bone", rx((t * 2.0 + mob.seed).sin() * 0.08)),
            ]
        }
        Rig::Ghast => TENTACLES.iter().enumerate().map(|(i, n)| (*n, rx(0.25 * (t * 2.2 + i as f64 * 1.3).sin() + 0.35))).collect(),
        Rig::Shulker => {
            let open = ((t * 0.45 + mob.seed).sin() * 2.2 - 0.6).clamp(0.0, 1.0);

            vec![("lid", Pose { rot: [0.0, open * 0.6, 0.0], off: [0.0, -open * 7.0, 0.0] }), ("head", rot([0.0, mob.look, 0.0]))]
        }
        _ => pose_biped(mob, t),
    }
}

fn pose_biped(mob: &Mob, t: f64) -> Poses {
    match mob.kind.rig {
        Rig::Biped => {
            let (l, s) = legs(mob, 0.8);
            let idle = (t * 1.1 + mob.seed).sin() * 0.05;

            with(l, vec![("rarm", rot([-s, 0.0, idle + 0.05])), ("larm", rot([s, 0.0, -idle - 0.05])), ("head", head_pose(mob, t, 0.0))])
        }
        Rig::Ender => {
            let (l, s) = legs(mob, 0.4);

            with(l, vec![("rarm", rx(-s * 0.6)), ("larm", rx(s * 0.6)), ("head", head_pose(mob, t, 0.0))])
        }
        Rig::Zombie => {
            let (l, _) = legs(mob, 0.8);
            let sway = (t * 1.3 + mob.seed).sin() * 0.06;

            with(l, vec![("rarm", rot([-1.45 + sway, -0.1, 0.0])), ("larm", rot([-1.45 - sway, 0.1, 0.0])), ("head", head_pose(mob, t, 0.0))])
        }
        Rig::Villager => {
            let (l, _) = legs(mob, 0.7);
            let nod = (t * 0.9 + mob.seed).sin() * 0.08;

            with(l, vec![("head", rot([nod, mob.look, 0.0]))])
        }
        Rig::Golem => {
            let (l, s) = legs(mob, 0.6);

            with(l, vec![("rarm", rx(-s * 1.2)), ("larm", rx(s * 1.2)), ("head", head_pose(mob, t, 0.0))])
        }
        _ => pose_rest(mob, t),
    }
}

fn pose_rest(mob: &Mob, t: f64) -> Poses {
    match mob.kind.rig {
        Rig::Snow => {
            let bob = (mob.stride * 2.0).sin().abs() * mob.amp;
            let wave = (t * 2.0 + mob.seed).sin() * 0.15;

            vec![
                ("head", Pose { rot: [0.0, mob.look, 0.0], off: [0.0, -bob, 0.0] }),
                ("body", Pose { rot: [0.0, mob.look * 0.3, 0.0], off: [0.0, -bob * 0.6, 0.0] }),
                ("larm", rot([0.0, 0.0, wave])),
                ("rarm", rot([0.0, 0.0, -wave])),
            ]
        }
        Rig::Allay => {
            let flap = 0.5 + (t * 16.0 + mob.seed).sin() * 0.45;
            let tilt = mob.vel[0].hypot(mob.vel[2]) * 0.3;
            let arm = (t * 3.0).sin() * 0.2;

            vec![
                ("rwing", rot([0.0, -flap, 0.0])),
                ("lwing", rot([0.0, flap, 0.0])),
                ("body", rx(tilt)),
                ("rarm", rot([-0.3 + arm, 0.0, 0.2])),
                ("larm", rot([-0.3 - arm, 0.0, -0.2])),
            ]
        }
        Rig::Strider => {
            let s = swing(mob, 1.0);
            let wave = (t * 3.0 + mob.seed).sin() * 0.12;

            vec![
                ("rleg", rx(s)),
                ("lleg", rx(-s)),
                ("body", Pose { rot: [0.0, 0.0, s * 0.12], off: [0.0, -s.abs() * 1.5, 0.0] }),
                ("rb1", rot([0.0, 0.0, -wave])),
                ("rb2", rot([0.0, 0.0, -wave])),
                ("rb3", rot([0.0, 0.0, -wave])),
                ("lb1", rot([0.0, 0.0, wave])),
                ("lb2", rot([0.0, 0.0, wave])),
                ("lb3", rot([0.0, 0.0, wave])),
            ]
        }
        Rig::Warden => {
            let (l, s) = legs(mob, 0.5);
            let tendril = (t * 5.0 + mob.seed).sin() * 0.25;

            with(
                l,
                vec![
                    ("body", rot([0.08, 0.0, s * 0.12])),
                    ("head", rot([0.0, mob.look, -s * 0.12])),
                    ("rarm", rx(-s * 0.9)),
                    ("larm", rx(s * 0.9)),
                    ("rtendril", rot([0.0, -tendril, 0.0])),
                    ("ltendril", rot([0.0, tendril, 0.0])),
                ],
            )
        }
        Rig::Parrot => {
            let f = ((t * 14.0 + mob.seed).sin() + 1.0) * 0.55;

            vec![("rwing", rot([0.0, 0.0, 0.0873 + f])), ("lwing", rot([0.0, 0.0, -0.0873 - f])), ("rleg", rx(0.6981)), ("lleg", rx(0.6981))]
        }
        Rig::Bat => {
            let f = (t * 18.0 + mob.seed).cos() * PI * 0.25;

            vec![
                ("body", rx(0.3 + (t * 1.5 + mob.seed).cos() * 0.1)),
                ("rwing", rot([0.0, f, 0.0])),
                ("lwing", rot([0.0, -f, 0.0])),
                ("rtip", rot([0.0, f * 0.5, 0.0])),
                ("ltip", rot([0.0, -f * 0.5, 0.0])),
            ]
        }
        _ => Vec::new(),
    }
}

fn squash(mob: &Mob) -> (f64, f64) {
    if mob.kind.mv != Move::Hop {
        return (1.0, 1.0);
    }

    if mob.jump.is_some() {
        return (0.92, 1.15);
    }

    let land = (1.0 - mob.land / 0.25).max(0.0);
    let crouch = (1.0 - mob.wait / 0.3).max(0.0);
    let k = land.max(crouch) * 0.3;

    (1.0 + k * 0.6, 1.0 - k)
}

fn root_for(mob: &Mob, t: f64) -> Mat {
    let bob = match mob.kind.mv {
        Move::Fly => (t * 4.0 + mob.seed).sin() * 0.06,
        _ => 0.0,
    };
    let hover = match mob.kind.mv {
        Move::Circle => (t * 0.6 + mob.seed).sin() * 1.2 + (t * 2.3 + mob.seed).sin() * mob.kind.jitter * 0.6,
        _ => 0.0,
    };
    let (sxz, sy) = squash(mob);
    let s = mob.scale;

    chain(&[
        translation(mob.x, mob.y + bob + hover, mob.z),
        rot_y(mob.yaw),
        scaling(-s * sxz, -s * sy, s * sxz),
        translation(0.0, -1.5, 0.0),
    ])
}

fn look(sk: &Skin, mob: &Mob, t: f64) -> [f64; 5] {
    let pulse = match sk.pulse > 0.0 {
        true => 0.35 + 0.65 * (0.5 + 0.5 * (t * sk.pulse + mob.seed).sin()).powi(2),
        false => 1.0,
    };

    [sk.tint[0], sk.tint[1], sk.tint[2], flag(sk.glow), pulse]
}

pub struct Buffers {
    pub solid: Vec<f32>,
    pub trans: Vec<f32>,
}

pub fn herd_mesh(herd: &Herd, kit: &Kit, t: f64, bufs: &mut Buffers) {
    bufs.solid.clear();
    bufs.trans.clear();

    for mob in &herd.mobs {
        let pose = pose_simple(mob, t);
        let root = root_for(mob, t);
        for sk in &mob.skins {
            let buf = match sk.trans {
                true => &mut bufs.trans,
                false => &mut bufs.solid,
            };
            let root = multiply(&root, &scaling(sk.scale, sk.scale, sk.scale));
            emit_skin(buf, &sk.parts, &pose, &root, &look(sk, mob, t));
        }

        if mob.kind.shadow > 0.0 {
            let fade = 0.55 / (1.0 + mob.air * 1.5);
            emit_shadow(&mut bufs.trans, kit, [mob.x, mob.ground + 0.03, mob.z], mob.kind.shadow * mob.scale, fade);
        }
    }
}

struct SkinReq {
    model: &'static str,
    tex: String,
    wool: bool,
    glow: bool,
    trans: bool,
    pulse: f64,
}

fn skin_list(kind: &Kind, spec: &MobSpec, rand: &mut Rng) -> Vec<SkinReq> {
    let req = |model, tex: String| SkinReq { model, tex, wool: false, glow: false, trans: false, pulse: 0.0 };
    if kind.villager {
        let job = pick(&PROFESSIONS, rand);

        return vec![
            req("villager", "villager".to_string()),
            req("villager", format!("type_{}", spec.vtype.unwrap_or("plains"))),
            req("villager", format!("profession_{job}")),
        ];
    }

    if kind.pick_one {
        return vec![req_of(&kind.skins[rand.below(kind.skins.len())])];
    }

    kind.skins.iter().map(req_of).collect()
}

fn req_of(s: &SkinDef) -> SkinReq {
    SkinReq { model: s.model, tex: s.tex.to_string(), wool: s.wool, glow: s.glow, trans: s.trans, pulse: s.pulse }
}

fn model_for(kit: &Kit, model: &'static str, tex: &str) -> (&'static str, f64) {
    if model == "bat" && tex_width(kit, tex) > 32.0 {
        return ("bat_old", 0.35);
    }

    (model, 1.0)
}

fn resolve_skins(kind: &Kind, spec: &MobSpec, rand: &mut Rng, kit: &Kit) -> Option<Vec<Skin>> {
    let list = skin_list(kind, spec, rand);
    if !has_tex(kit, &list[0].tex) {
        return None;
    }

    let tint = rgb(spec.tint.unwrap_or_else(|| pick(&WOOL, rand)));

    Some(list.iter().filter(|s| has_tex(kit, &s.tex)).map(|s| make_skin(kit, s, tint)).collect())
}

fn make_skin(kit: &Kit, s: &SkinReq, tint: [f64; 3]) -> Skin {
    let (model, scale) = model_for(kit, s.model, &s.tex);
    let tint = match s.wool {
        true => tint,
        false => [1.0; 3],
    };

    Skin { parts: geometry(kit, model, &s.tex), scale, trans: s.trans, glow: s.glow, pulse: s.pulse, tint }
}

fn home_cells(kind: &Kind, terrain: &Terrain) -> (Arc<Grid>, Vec<Spot>) {
    if kind.mv == Move::Lava && terrain.lava.len() >= 3 {
        return (terrain.lava.clone(), terrain.lava.values().copied().collect());
    }

    if kind.mv == Move::Still {
        let mut high = terrain.tops.clone();
        high.sort_by(|a, b| b.y.total_cmp(&a.y));
        high.truncate(6);
        let grid: Grid = high.iter().map(|c| ((c.x, c.z), *c)).collect();

        return (Arc::new(grid), high);
    }

    (terrain.ground.clone(), terrain.ground.values().copied().collect())
}

fn place(mob: &mut Mob, herd: &[Mob], rand: &mut Rng) {
    let near = others(herd, usize::MAX);
    let pool: Vec<Spot> = mob.cells.iter().copied().filter(|c| !crowded(&near, c.x as f64 + 0.5, c.z as f64 + 0.5)).collect();
    let from = match pool.is_empty() {
        true => &mob.cells,
        false => &pool,
    };
    let c = pick(from, rand);
    mob.x = c.x as f64 + 0.5;
    mob.z = c.z as f64 + 0.5;
    mob.ground = c.y;
    mob.y = c.y + mob.kind.lift.map(|l| l[0] + 0.5).unwrap_or(0.0);
}

fn spawn(spec: &MobSpec, terrain: &Terrain, kit: &Kit, rand: &mut Rng, herd: &[Mob]) -> Option<Mob> {
    let kind = kind_of(spec.kind)?;
    let (grid, cells) = home_cells(kind, terrain);
    if cells.is_empty() {
        return None;
    }

    let seed = rand.next() * 100.0;
    let yaw = rand.next() * PI * 2.0;
    let wait = rand.next() * 2.0;
    let blink = 4.0 + rand.next() * 8.0;
    let angle = rand.next() * PI * 2.0;
    let baby = match spec.baby {
        true => 0.55,
        false => 1.0,
    };
    let skins = resolve_skins(kind, spec, rand, kit)?;
    let mut mob = Mob {
        kind,
        grid,
        cells,
        seed,
        scale: baby * kind.scale,
        x: 0.0,
        y: 0.0,
        z: 0.0,
        ground: 0.0,
        yaw,
        stride: 0.0,
        amp: 0.0,
        busy_amt: 0.0,
        look: 0.0,
        look_goal: 0.0,
        wait,
        hover: 1.0,
        vel: [0.0; 3],
        land: 1.0,
        air: 0.0,
        blink,
        angle,
        radius: spec.radius.unwrap_or(14.0),
        omega: spec.omega.unwrap_or(-0.07),
        busy: false,
        moving: false,
        goal: None,
        jump: None,
        skins,
    };

    place(&mut mob, herd, rand);
    if kind.mv == Move::Circle {
        mob.y = spec.height.unwrap_or(10.0);
        circle(&mut mob, 0.0);
    }

    Some(mob)
}

fn line_up(group: &mut [Mob], rand: &mut Rng) {
    if group.first().is_none_or(|m| !m.kind.flock) {
        return;
    }

    let base = rand.next() * PI * 2.0;
    for (i, mob) in group.iter_mut().enumerate() {
        let rank = ((i + 1) / 2) as f64;
        let side = match i % 2 {
            0 => 1.0,
            _ => -1.0,
        };
        let loose = mob.kind.jitter;
        mob.angle = base - rank * 0.07 * mob.omega.signum() + (rand.next() - 0.5) * 0.25 * loose;
        mob.radius += side * rank * 1.4 + (rand.next() - 0.5) * 3.0 * loose;
        mob.y += rank * 0.3 + (rand.next() - 0.5) * 2.0 * loose;
        circle(mob, 0.0);
    }
}

pub fn spawn_herd(specs: &[MobSpec], terrain: &Terrain, kit: &Kit, seed: &str) -> Herd {
    let mut rand = Rng::new(&format!("{seed}-mobs"));
    let mut mobs: Vec<Mob> = Vec::new();

    for spec in specs {
        let start = mobs.len();
        for _ in 0..spec.count.max(1) {
            if let Some(mob) = spawn(spec, terrain, kit, &mut rand, &mobs) {
                mobs.push(mob);
            }
        }

        line_up(&mut mobs[start..], &mut rand);
    }

    Herd { mobs, rand }
}

pub fn empty_herd() -> Herd {
    Herd { mobs: Vec::new(), rand: Rng::new("") }
}

pub fn has_mobs(herd: &Herd) -> bool {
    !herd.mobs.is_empty()
}
