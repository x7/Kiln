use super::features as f;
use super::world::{Col, Layers, Roll, World, cascade, dangle, drape, island, pond, scatter, spread};
use crate::pixel::Rng;
use std::f64::consts::TAU;

const ORES: Roll = &[("coal_ore", 0.05), ("iron_ore", 0.035), ("copper_ore", 0.025), ("gold_ore", 0.01), ("redstone_ore", 0.01), ("lapis_ore", 0.008)];
const DEEP_ORES: Roll = &[("deepslate_iron_ore", 0.03), ("deepslate_diamond_ore", 0.015), ("deepslate_redstone_ore", 0.02)];
const ROOTS: Roll = &[("hanging_roots", 0.2), ("pointed_dripstone", 0.05)];
const BADLANDS: &[&str] = &[
    "terracotta", "orange_terracotta", "orange_terracotta", "yellow_terracotta", "terracotta", "white_terracotta",
    "red_terracotta", "brown_terracotta", "orange_terracotta", "light_gray_terracotta", "terracotta", "red_terracotta",
];

const LAYERS: Layers = Layers {
    top: "grass",
    sub: "dirt",
    core: "stone",
    sub_depth: 3,
    deep: None,
    deep_at: -6,
    speckle: &[],
    deep_speckle: &[],
    patches: &[],
    strata: None,
};
const STONE: Layers = Layers { deep: Some("deepslate"), speckle: ORES, deep_speckle: DEEP_ORES, ..LAYERS };

pub struct Sky {
    pub top: &'static str,
    pub horizon: &'static str,
    pub below: &'static str,
    pub cloud: &'static str,
    pub sun: &'static str,
    pub light: &'static str,
    pub ambient: &'static str,
    pub fog: &'static str,
    pub sun_dir: [f64; 3],
    pub sun_size: f64,
    pub cloud_alpha: f64,
    pub fog_density: f64,
    pub stars: f64,
    pub aurora: f64,
    pub moon: bool,
}

const SKY: Sky = Sky {
    top: "",
    horizon: "",
    below: "",
    cloud: "",
    sun: "",
    light: "",
    ambient: "",
    fog: "",
    sun_dir: [0.0, -1.0, 0.0],
    sun_size: 0.06,
    cloud_alpha: 0.9,
    fog_density: 0.0055,
    stars: 0.0,
    aurora: 0.0,
    moon: false,
};

pub struct Particles {
    pub mode: &'static str,
    pub count: i32,
    pub colors: [&'static str; 2],
    pub size: f64,
    pub speed: f64,
    pub sway: f64,
    pub additive: bool,
}

const PARTS: Particles = Particles { mode: "float", count: 0, colors: ["", ""], size: 0.1, speed: 0.1, sway: 0.0, additive: false };

#[derive(Clone, Copy, Default)]
pub struct Camera {
    pub sweep: Option<f64>,
    pub spin: Option<f64>,
    pub pitch: Option<f64>,
    pub dist: Option<f64>,
}

const CAM: Camera = Camera { sweep: None, spin: None, pitch: None, dist: None };

#[derive(Clone, Copy)]
pub struct MobSpec {
    pub kind: &'static str,
    pub count: i32,
    pub baby: bool,
    pub tint: Option<&'static str>,
    pub vtype: Option<&'static str>,
    pub height: Option<f64>,
    pub omega: Option<f64>,
    pub radius: Option<f64>,
}

const MOB: MobSpec = MobSpec { kind: "", count: 1, baby: false, tint: None, vtype: None, height: None, omega: None, radius: None };

const fn mob(kind: &'static str, count: i32) -> MobSpec {
    MobSpec { kind, count, ..MOB }
}

const fn baby(kind: &'static str) -> MobSpec {
    MobSpec { kind, baby: true, ..MOB }
}

const fn flier(kind: &'static str, count: i32, radius: f64, height: f64, omega: f64) -> MobSpec {
    MobSpec { kind, count, radius: Some(radius), height: Some(height), omega: Some(omega), ..MOB }
}

const BIRDS: [MobSpec; 2] = [flier("parrot", 5, 13.0, 10.0, -0.3), flier("parrot", 4, 10.0, 14.0, 0.34)];
const BATS: [MobSpec; 1] = [flier("bat", 7, 13.0, 7.0, -0.42)];

pub fn flock_specs(flock: Flock) -> &'static [MobSpec] {
    match flock {
        Flock::Quiet => &[],
        Flock::Birds => &BIRDS,
        Flock::Bats => &BATS,
    }
}

type Decorate = fn(&mut World, &mut Vec<Col>, &mut Rng);

#[derive(Clone, Copy)]
pub enum Flock {
    Quiet,
    Birds,
    Bats,
}

pub struct Back {
    pub islands: i32,
    pub flock: Flock,
    pub far: Option<Grow>,
}

const BACK: Back = Back {
    islands: 11,
    flock: Flock::Quiet,
    far: None,
};

pub struct Biome {
    pub id: &'static str,
    pub name: &'static str,
    pub mobs: &'static [MobSpec],
    pub camera: Camera,
    pub layers: Layers,
    pub hills: f64,
    pub sky: Sky,
    pub particles: Particles,
    pub plants: Roll,
    pub dangle: Roll,
    pub dangle_max: i32,
    pub decorate: Decorate,
    pub back: Back,
}

type Grow = fn(&mut World, &Col, &mut Rng);

fn roomy(c: &Col) -> bool {
    c.d < 0.65 && !c.used
}

fn place_with(w: &mut World, cols: &mut [Col], rand: &mut Rng, count: usize, gap: f64, test: fn(&Col) -> bool, grow: Grow) {
    let spots = spread(cols, rand, test, count, gap);
    for i in spots {
        let col = cols[i];
        grow(w, &col, rand);
        cols[i].used = true;
    }
}

fn place(w: &mut World, cols: &mut [Col], rand: &mut Rng, count: usize, gap: f64, grow: Grow) {
    place_with(w, cols, rand, count, gap, roomy, grow);
}

fn waterfall(w: &mut World, cols: &mut [Col], rand: &mut Rng) {
    cascade(w, cols, rand, "water", "waterfall", 14);
}

fn lavafall(w: &mut World, cols: &mut [Col], rand: &mut Rng) {
    cascade(w, cols, rand, "lava", "lavafall", 14);
}

fn lilies(w: &mut World, rand: &mut Rng, chance: f64) {
    let water: Vec<(i32, i32, i32)> = w
        .blocks
        .values()
        .filter(|b| b.ty == "water" && w.get(b.x, b.y + 1, b.z).is_none())
        .map(|b| (b.x, b.y, b.z))
        .collect();
    for (x, y, z) in water {
        if rand.next() < chance {
            w.set(x, y + 1, z, "lily_pad");
        }
    }
}

fn inner40(c: &Col) -> bool {
    c.d < 0.4
}

fn inner45(c: &Col) -> bool {
    c.d < 0.45
}

fn inner50(c: &Col) -> bool {
    c.d < 0.5
}

fn open_center(c: &Col) -> bool {
    c.d < 0.55 && !c.used
}

fn meadow(w: &mut World, cols: &mut Vec<Col>, rand: &mut Rng) {
    pond(w, cols, rand, "water", "sand", 2.0);
    waterfall(w, cols, rand);
    place(w, cols, rand, 2, 4.0, f::oak);
    place(w, cols, rand, 1, 4.0, f::birch);
    place(w, cols, rand, 1, 3.0, f::campfire);
    place(w, cols, rand, 1, 3.0, f::lantern_post);
    place(w, cols, rand, 1, 3.0, f::hay);
}

fn cherry(w: &mut World, cols: &mut Vec<Col>, rand: &mut Rng) {
    pond(w, cols, rand, "water", "dirt", 2.0);
    lilies(w, rand, 0.35);
    waterfall(w, cols, rand);
    place(w, cols, rand, 2, 5.0, f::cherry);
    place(w, cols, rand, 2, 4.0, f::lantern_post);
}

fn desert(w: &mut World, cols: &mut Vec<Col>, rand: &mut Rng) {
    place_with(w, cols, rand, 1, 4.0, inner40, f::well);
    place(w, cols, rand, 5, 2.5, f::cactus);
    place(w, cols, rand, 1, 3.0, f::fossil);
}

fn taiga(w: &mut World, cols: &mut Vec<Col>, rand: &mut Rng) {
    place_with(w, cols, rand, 1, 4.0, inner50, f::igloo);
    pond(w, cols, rand, "ice", "dirt", 1.8);
    place(w, cols, rand, 3, 3.5, f::spruce);
    place(w, cols, rand, 1, 3.0, f::campfire);
}

fn ice_spikes(w: &mut World, cols: &mut Vec<Col>, rand: &mut Rng) {
    place(w, cols, rand, 5, 2.8, f::ice_spike);
}

fn jungle(w: &mut World, cols: &mut Vec<Col>, rand: &mut Rng) {
    pond(w, cols, rand, "water", "dirt", 1.6);
    waterfall(w, cols, rand);
    place(w, cols, rand, 2, 5.0, f::jungle_tree);
    place(w, cols, rand, 4, 1.5, f::bamboo);
    place(w, cols, rand, 1, 3.0, f::ruin);
    drape(w, rand, "jungle_leaves", "vine", 0.35, 4);
}

fn badlands(w: &mut World, cols: &mut Vec<Col>, rand: &mut Rng) {
    place_with(w, cols, rand, 1, 4.0, inner50, f::mineshaft);
    place(w, cols, rand, 3, 2.5, f::cactus);
}

fn mangrove(w: &mut World, cols: &mut Vec<Col>, rand: &mut Rng) {
    pond(w, cols, rand, "water", "mud", 2.6);
    lilies(w, rand, 0.3);
    place(w, cols, rand, 2, 5.0, f::mangrove_tree);
    place(w, cols, rand, 2, 3.0, f::froglight);
    drape(w, rand, "mangrove_leaves", "vine", 0.18, 3);
}

fn lush(w: &mut World, cols: &mut Vec<Col>, rand: &mut Rng) {
    pond(w, cols, rand, "water", "moss_block", 1.6);
    place(w, cols, rand, 2, 4.0, f::azalea);
}

fn deep_dark(w: &mut World, cols: &mut Vec<Col>, rand: &mut Rng) {
    place_with(w, cols, rand, 1, 4.0, inner45, f::ancient_frame);
    place(w, cols, rand, 3, 3.0, f::sensor);
    place(w, cols, rand, 2, 4.0, f::soul_post);
    place(w, cols, rand, 1, 3.0, f::catalyst);
}

fn mushroom(w: &mut World, cols: &mut Vec<Col>, rand: &mut Rng) {
    place(w, cols, rand, 1, 5.0, f::red_mushroom);
    place(w, cols, rand, 1, 5.0, f::brown_mushroom);
}

fn nether(w: &mut World, cols: &mut Vec<Col>, rand: &mut Rng) {
    pond(w, cols, rand, "lava", "netherrack", 2.0);
    lavafall(w, cols, rand);
    place(w, cols, rand, 2, 5.0, f::crimson);
    place_with(w, cols, rand, 1, 4.0, open_center, f::ruined_portal);
    drape(w, rand, "nether_wart_block", "weeping_vines", 0.25, 3);
}

fn warped(w: &mut World, cols: &mut Vec<Col>, rand: &mut Rng) {
    place(w, cols, rand, 2, 5.0, f::warped);
    place(w, cols, rand, 1, 3.0, f::warped_post);
}

fn soul_valley(w: &mut World, cols: &mut Vec<Col>, rand: &mut Rng) {
    place(w, cols, rand, 3, 3.0, f::basalt_pillar);
    place(w, cols, rand, 1, 3.0, f::fossil);
    place(w, cols, rand, 1, 3.0, f::soul_campfire);
}

fn the_end(w: &mut World, cols: &mut Vec<Col>, rand: &mut Rng) {
    place(w, cols, rand, 1, 4.0, f::pillar);
    place_with(w, cols, rand, 1, 4.0, open_center, f::end_tower);
    place(w, cols, rand, 3, 3.0, f::chorus);
}

fn pale_garden(w: &mut World, cols: &mut Vec<Col>, rand: &mut Rng) {
    place(w, cols, rand, 2, 5.0, f::pale_oak);
    drape(w, rand, "pale_oak_leaves", "pale_hanging_moss", 0.35, 3);
}

pub static BIOMES: &[Biome] = &[
    Biome {
        id: "meadow",
        name: "Meadow",
        mobs: &[
            mob("sheep", 3),
            baby("sheep"),
            mob("cow", 2),
            mob("chicken", 2),
            mob("bee", 2),
            MobSpec { kind: "happy_ghast", height: Some(6.0), omega: Some(-0.05), ..MOB },
        ],
        camera: CAM,
        layers: Layers { top: "grass", ..STONE },
        hills: 1.0,
        sky: Sky {
            top: "#3d78c9",
            horizon: "#f5cf9b",
            below: "#7d90b8",
            cloud: "#fff4e4",
            sun: "#ffe2a8",
            sun_dir: [-0.55, 0.22, -0.8],
            light: "#fff0d6",
            ambient: "#93a3c4",
            fog: "#c8c3b8",
            ..SKY
        },
        particles: Particles { mode: "float", count: 90, colors: ["#fff6c0", "#ffd66e"], size: 0.13, speed: 0.12, additive: true, ..PARTS },
        plants: &[("short_grass", 0.2), ("poppy", 0.035), ("dandelion", 0.035), ("oxeye", 0.025), ("cornflower", 0.025), ("allium", 0.015)],
        dangle: ROOTS,
        dangle_max: 1,
        decorate: meadow,
        back: Back { flock: Flock::Birds, far: Some(f::oak), ..BACK },
    },
    Biome {
        id: "cherry",
        name: "Cherry Grove",
        mobs: &[mob("bee", 4), MobSpec { kind: "sheep", tint: Some("#f38baa"), count: 2, ..MOB }, mob("pig", 1), baby("pig")],
        camera: Camera { sweep: Some(0.9), spin: Some(0.1), ..CAM },
        layers: Layers { top: "grass", ..STONE },
        hills: 1.0,
        sky: Sky {
            top: "#3a2d63",
            horizon: "#ff9f86",
            below: "#7d5a86",
            cloud: "#ffd9d2",
            sun_size: 0.075,
            sun: "#ffc08a",
            sun_dir: [0.7, 0.12, -0.6],
            light: "#ffcfae",
            ambient: "#9a86b0",
            fog: "#c99aa4",
            ..SKY
        },
        particles: Particles { mode: "fall", count: 260, colors: ["#ffc4dc", "#f59cc4"], size: 0.15, speed: 0.55, sway: 1.4, ..PARTS },
        plants: &[("pink_petals", 0.32), ("short_grass", 0.08)],
        dangle: ROOTS,
        dangle_max: 1,
        decorate: cherry,
        back: Back { flock: Flock::Birds, far: Some(f::birch), ..BACK },
    },
    Biome {
        id: "desert",
        name: "Desert",
        mobs: &[MobSpec { kind: "villager", vtype: Some("desert"), count: 2, ..MOB }, mob("iron_golem", 1)],
        camera: Camera { spin: Some(0.025), pitch: Some(0.12), ..CAM },
        layers: Layers { top: "sand", sub: "sand", core: "sandstone", sub_depth: 3, deep: Some("stone"), deep_at: -7, deep_speckle: ORES, ..LAYERS },
        hills: 0.6,
        sky: Sky {
            top: "#232a5a",
            horizon: "#f08a4b",
            below: "#6b4a5e",
            cloud: "#ffcfa8",
            cloud_alpha: 0.7,
            sun_size: 0.09,
            sun: "#ffb070",
            sun_dir: [0.3, 0.07, 0.95],
            light: "#ffc28a",
            ambient: "#8a7aa0",
            fog: "#c08a6e",
            ..SKY
        },
        particles: Particles { mode: "drift", count: 160, colors: ["#e8d3a0", "#f2c48a"], size: 0.08, speed: 1.6, ..PARTS },
        plants: &[("dead_bush", 0.06)],
        dangle: &[("pointed_dripstone", 0.08)],
        dangle_max: 1,
        decorate: desert,
        back: Back { islands: 9, far: Some(f::cactus), ..BACK },
    },
    Biome {
        id: "taiga",
        name: "Snowy Taiga",
        mobs: &[mob("snow_golem", 2), MobSpec { kind: "villager", vtype: Some("snow"), ..MOB }],
        camera: Camera { sweep: Some(0.8), spin: Some(0.08), ..CAM },
        layers: Layers { top: "snowy", ..STONE },
        hills: 1.0,
        sky: Sky {
            top: "#050a1c",
            horizon: "#1c3555",
            below: "#0a1426",
            cloud: "#5b6d8c",
            cloud_alpha: 0.55,
            sun_size: 0.045,
            moon: true,
            sun: "#dfe8ff",
            sun_dir: [-0.4, 0.45, 0.8],
            light: "#9fb4dc",
            ambient: "#5a6c94",
            fog: "#1d2c45",
            stars: 1.0,
            aurora: 1.0,
            ..SKY
        },
        particles: Particles { mode: "fall", count: 520, colors: ["#ffffff", "#dce8ff"], size: 0.09, speed: 0.9, sway: 0.5, ..PARTS },
        plants: &[("fern", 0.12), ("sweet_berry_bush", 0.04)],
        dangle: ROOTS,
        dangle_max: 1,
        decorate: taiga,
        back: Back { far: Some(f::spruce), ..BACK },
    },
    Biome {
        id: "ice_spikes",
        name: "Ice Spikes",
        mobs: &[mob("polar_bear", 1), baby("polar_bear")],
        camera: Camera { spin: Some(0.05), ..CAM },
        layers: Layers {
            top: "snowy",
            sub: "snow",
            core: "packed_ice",
            sub_depth: 2,
            speckle: &[("blue_ice", 0.08)],
            deep: Some("stone"),
            deep_at: -5,
            deep_speckle: ORES,
            patches: &[("packed_ice", 0.06)],
            ..LAYERS
        },
        hills: 0.5,
        sky: Sky {
            top: "#3f78c8",
            horizon: "#d6ecf8",
            below: "#8fa9c9",
            cloud: "#ffffff",
            sun_size: 0.05,
            sun: "#ffffff",
            sun_dir: [0.5, 0.35, -0.7],
            light: "#f4f8ff",
            ambient: "#a8bcd8",
            fog: "#c8dcec",
            ..SKY
        },
        particles: Particles { mode: "drift", count: 420, colors: ["#ffffff", "#e4f0ff"], size: 0.08, speed: 5.0, ..PARTS },
        plants: &[],
        dangle: &[("pointed_dripstone", 0.06)],
        dangle_max: 1,
        decorate: ice_spikes,
        back: Back { far: Some(f::ice_spike), ..BACK },
    },
    Biome {
        id: "jungle",
        name: "Jungle",
        mobs: &[mob("panda", 2), baby("panda")],
        camera: Camera { sweep: Some(0.7), spin: Some(0.09), dist: Some(39.0), ..CAM },
        layers: Layers { top: "grass", patches: &[("coarse_dirt", 0.05), ("moss_block", 0.06)], ..STONE },
        hills: 1.0,
        sky: Sky {
            top: "#4f6f70",
            horizon: "#b9d0c0",
            below: "#5d7468",
            cloud: "#e4ece4",
            sun_size: 0.0,
            sun: "#ffffff",
            sun_dir: [0.3, 0.7, 0.4],
            light: "#e2ecd8",
            ambient: "#9fb4a6",
            fog: "#9fb4a4",
            fog_density: 0.008,
            ..SKY
        },
        particles: Particles { mode: "fall", count: 700, colors: ["#c8dce8", "#a8c0d0"], size: 0.06, speed: 9.0, sway: 0.1, ..PARTS },
        plants: &[("short_grass", 0.3), ("fern", 0.16), ("melon", 0.02)],
        dangle: &[("vine", 0.3), ("hanging_roots", 0.1)],
        dangle_max: 4,
        decorate: jungle,
        back: Back { islands: 12, flock: Flock::Birds, far: Some(f::bamboo), ..BACK },
    },
    Biome {
        id: "badlands",
        name: "Badlands",
        mobs: &[mob("cow_warm", 2), mob("chicken_warm", 2)],
        camera: CAM,
        layers: Layers { top: "red_sand", sub: "red_sand", sub_depth: 1, strata: Some(BADLANDS), ..LAYERS },
        hills: 0.7,
        sky: Sky {
            top: "#3a7bd5",
            horizon: "#f6d9a8",
            below: "#c58a5a",
            cloud: "#ffffff",
            cloud_alpha: 0.6,
            sun_size: 0.07,
            sun: "#fff0c8",
            sun_dir: [0.4, 0.5, 0.75],
            light: "#fff0d0",
            ambient: "#b09a8a",
            fog: "#e0b48a",
            ..SKY
        },
        particles: Particles { mode: "drift", count: 140, colors: ["#e0a060", "#c87a40"], size: 0.08, speed: 1.4, ..PARTS },
        plants: &[("dead_bush", 0.06)],
        dangle: &[("pointed_dripstone", 0.1)],
        dangle_max: 1,
        decorate: badlands,
        back: Back { islands: 9, far: Some(f::cactus), ..BACK },
    },
    Biome {
        id: "mangrove",
        name: "Mangrove Swamp",
        mobs: &[mob("slime", 3)],
        camera: Camera { sweep: Some(0.8), spin: Some(0.07), ..CAM },
        layers: Layers { top: "grass", sub: "mud", patches: &[("mud", 0.4)], ..STONE },
        hills: 0.4,
        sky: Sky {
            top: "#26333a",
            horizon: "#9aa36a",
            below: "#3d4a3a",
            cloud: "#a7ad8a",
            cloud_alpha: 0.6,
            sun_size: 0.07,
            sun: "#e8d88a",
            sun_dir: [-0.6, 0.1, 0.7],
            light: "#e0d8a8",
            ambient: "#7a8a6a",
            fog: "#59644a",
            fog_density: 0.008,
            ..SKY
        },
        particles: Particles { mode: "float", count: 150, colors: ["#e8ff8a", "#a8f060"], size: 0.12, speed: 0.15, additive: true, ..PARTS },
        plants: &[("short_grass", 0.15), ("fern", 0.06)],
        dangle: &[("hanging_roots", 0.25)],
        dangle_max: 2,
        decorate: mangrove,
        back: Back { flock: Flock::Birds, far: Some(f::mangrove_tree), ..BACK },
    },
    Biome {
        id: "lush",
        name: "Lush Caves",
        mobs: &[mob("allay", 3)],
        camera: CAM,
        layers: Layers { top: "moss_block", sub: "rooted_dirt", patches: &[("grass", 0.15)], ..STONE },
        hills: 1.0,
        sky: Sky {
            top: "#0e1b2e",
            horizon: "#2f6e6a",
            below: "#0d2026",
            cloud: "#3a6b6a",
            cloud_alpha: 0.5,
            sun_size: 0.04,
            moon: true,
            sun: "#e0fff0",
            sun_dir: [0.5, 0.4, -0.7],
            light: "#a8d8c8",
            ambient: "#4a7a78",
            fog: "#183c3c",
            stars: 0.6,
            ..SKY
        },
        particles: Particles { mode: "float", count: 160, colors: ["#c8ff8a", "#8ae0a0"], size: 0.1, speed: 0.15, additive: true, ..PARTS },
        plants: &[("moss_carpet", 0.18), ("short_grass", 0.12)],
        dangle: &[("cave_vines", 0.35), ("hanging_roots", 0.1), ("spore_blossom", 0.03)],
        dangle_max: 4,
        decorate: lush,
        back: Back { flock: Flock::Bats, far: Some(f::azalea), ..BACK },
    },
    Biome {
        id: "deep_dark",
        name: "Deep Dark",
        mobs: &[mob("warden", 1)],
        camera: Camera { spin: Some(0.02), pitch: Some(0.1), dist: Some(40.0), ..CAM },
        layers: Layers {
            top: "sculk",
            sub: "deepslate",
            core: "deepslate",
            sub_depth: 1,
            speckle: DEEP_ORES,
            patches: &[("deepslate", 0.25)],
            ..LAYERS
        },
        hills: 0.5,
        sky: Sky {
            top: "#020408",
            horizon: "#0b1a24",
            below: "#03070b",
            cloud: "#0e2630",
            cloud_alpha: 0.4,
            sun_size: 0.0,
            sun: "#ffffff",
            sun_dir: [0.0, -1.0, 0.0],
            light: "#86a8b8",
            ambient: "#4a6274",
            fog: "#071018",
            stars: 0.3,
            ..SKY
        },
        particles: Particles { mode: "rise", count: 120, colors: ["#7ef0ff", "#2ac8d8"], size: 0.1, speed: 0.3, sway: 0.6, additive: true },
        plants: &[("sculk_vein", 0.15)],
        dangle: &[("pointed_dripstone", 0.12)],
        dangle_max: 1,
        decorate: deep_dark,
        back: Back { flock: Flock::Bats, far: Some(f::sensor), ..BACK },
    },
    Biome {
        id: "mushroom",
        name: "Mushroom Fields",
        mobs: &[mob("mooshroom", 3), baby("mooshroom")],
        camera: CAM,
        layers: Layers { top: "mycelium", ..STONE },
        hills: 1.0,
        sky: Sky {
            top: "#1d1a45",
            horizon: "#8a6fae",
            below: "#3a3260",
            cloud: "#cdbbe6",
            cloud_alpha: 0.75,
            sun_size: 0.05,
            moon: true,
            sun: "#f3e4ff",
            sun_dir: [0.6, 0.3, 0.7],
            light: "#d8c8f0",
            ambient: "#7a6c9c",
            fog: "#4a3f6c",
            stars: 0.5,
            ..SKY
        },
        particles: Particles { mode: "rise", count: 180, colors: ["#e6dcff", "#b8a8d8"], size: 0.07, speed: 0.18, sway: 0.8, ..PARTS },
        plants: &[("red_mushroom", 0.05), ("brown_mushroom", 0.06)],
        dangle: ROOTS,
        dangle_max: 1,
        decorate: mushroom,
        back: Back { far: Some(f::red_mushroom), ..BACK },
    },
    Biome {
        id: "nether",
        name: "Crimson Forest",
        mobs: &[mob("strider", 2), mob("piglin", 2), MobSpec { kind: "ghast", height: Some(5.0), ..MOB }],
        camera: Camera { sweep: Some(1.0), spin: Some(0.07), ..CAM },
        layers: Layers {
            top: "nylium",
            sub: "netherrack",
            core: "netherrack",
            sub_depth: 2,
            speckle: &[("glowstone", 0.02), ("magma", 0.03)],
            ..LAYERS
        },
        hills: 1.0,
        sky: Sky {
            top: "#1a0505",
            horizon: "#6e1a10",
            below: "#3a0a06",
            cloud: "#a8361b",
            cloud_alpha: 0.5,
            sun_size: 0.0,
            sun: "#ff7a3a",
            sun_dir: [0.0, -1.0, 0.0],
            light: "#ff9a6a",
            ambient: "#8a3a32",
            fog: "#4a120c",
            fog_density: 0.007,
            ..SKY
        },
        particles: Particles { mode: "rise", count: 260, colors: ["#ffb347", "#ff5a1f"], size: 0.1, speed: 0.6, sway: 0.4, additive: true },
        plants: &[("crimson_roots", 0.14), ("crimson_fungus", 0.04)],
        dangle: &[("weeping_vines", 0.25), ("glowstone", 0.04)],
        dangle_max: 3,
        decorate: nether,
        back: Back { far: Some(f::crimson), ..BACK },
    },
    Biome {
        id: "warped",
        name: "Warped Forest",
        mobs: &[mob("enderman", 3)],
        camera: CAM,
        layers: Layers { top: "warped_nylium", sub: "netherrack", core: "netherrack", sub_depth: 2, speckle: &[("glowstone", 0.02)], ..LAYERS },
        hills: 1.0,
        sky: Sky {
            top: "#050d14",
            horizon: "#0f4a4a",
            below: "#061a1c",
            cloud: "#1d6a68",
            cloud_alpha: 0.45,
            sun_size: 0.0,
            sun: "#ffffff",
            sun_dir: [0.0, -1.0, 0.0],
            light: "#7ad8c8",
            ambient: "#3a6a68",
            fog: "#0c2a2c",
            fog_density: 0.007,
            ..SKY
        },
        particles: Particles { mode: "float", count: 220, colors: ["#5effe0", "#b07aff"], size: 0.09, speed: 0.2, additive: true, ..PARTS },
        plants: &[("warped_roots", 0.14), ("warped_fungus", 0.04), ("twisting_vines", 0.06)],
        dangle: &[("glowstone", 0.04), ("pointed_dripstone", 0.05)],
        dangle_max: 1,
        decorate: warped,
        back: Back { far: Some(f::warped), ..BACK },
    },
    Biome {
        id: "soul_valley",
        name: "Soul Sand Valley",
        mobs: &[
            mob("skeleton", 3),
            MobSpec { kind: "ghast", height: Some(4.0), ..MOB },
            MobSpec { kind: "ghast", radius: Some(17.0), height: Some(-8.0), omega: Some(-0.04), ..MOB },
        ],
        camera: CAM,
        layers: Layers {
            top: "soul_soil",
            sub: "soul_soil",
            core: "netherrack",
            sub_depth: 2,
            patches: &[("soul_sand", 0.4)],
            speckle: &[("basalt", 0.04)],
            ..LAYERS
        },
        hills: 0.6,
        sky: Sky {
            top: "#07101a",
            horizon: "#2a5a6a",
            below: "#0a1820",
            cloud: "#3a7080",
            cloud_alpha: 0.4,
            sun_size: 0.0,
            sun: "#ffffff",
            sun_dir: [0.0, -1.0, 0.0],
            light: "#8adcff",
            ambient: "#3a5a68",
            fog: "#16303a",
            fog_density: 0.007,
            ..SKY
        },
        particles: Particles { mode: "rise", count: 180, colors: ["#9ef6ff", "#4ad0e8"], size: 0.09, speed: 0.35, sway: 0.7, additive: true },
        plants: &[("soul_fire", 0.04)],
        dangle: &[("pointed_dripstone", 0.06)],
        dangle_max: 1,
        decorate: soul_valley,
        back: Back { far: Some(f::basalt_pillar), ..BACK },
    },
    Biome {
        id: "end",
        name: "The End",
        mobs: &[mob("enderman", 3), mob("shulker", 2)],
        camera: Camera { spin: Some(0.03), pitch: Some(0.2), ..CAM },
        layers: Layers {
            top: "end_stone",
            sub: "end_stone",
            core: "end_stone",
            sub_depth: 1,
            patches: &[("end_stone_bricks", 0.03)],
            ..LAYERS
        },
        hills: 0.5,
        sky: Sky {
            top: "#07040f",
            horizon: "#2a1a46",
            below: "#0b0716",
            cloud: "#3c2a5c",
            cloud_alpha: 0.0,
            sun_size: 0.0,
            sun: "#ffffff",
            sun_dir: [0.0, -1.0, 0.0],
            light: "#c9b8e8",
            ambient: "#6a5a8c",
            fog: "#140c22",
            stars: 1.6,
            ..SKY
        },
        particles: Particles { mode: "float", count: 220, colors: ["#c77dff", "#7b3fe4"], size: 0.11, speed: 0.2, additive: true, ..PARTS },
        plants: &[],
        dangle: &[],
        dangle_max: 1,
        decorate: the_end,
        back: Back { islands: 12, far: Some(f::chorus), ..BACK },
    },
    Biome {
        id: "pale_garden",
        name: "Pale Garden",
        mobs: &[mob("zombie", 1), mob("skeleton", 1)],
        camera: Camera { sweep: Some(0.6), spin: Some(0.06), ..CAM },
        layers: Layers { top: "pale_moss_block", ..STONE },
        hills: 1.0,
        sky: Sky {
            top: "#15171a",
            horizon: "#5d6366",
            below: "#2a2d30",
            cloud: "#8a8f92",
            cloud_alpha: 0.6,
            sun_size: 0.04,
            moon: true,
            sun: "#e8ecee",
            sun_dir: [-0.5, 0.35, -0.6],
            light: "#dfe6ea",
            ambient: "#8a9094",
            fog: "#4a4f52",
            fog_density: 0.0075,
            stars: 0.3,
            ..SKY
        },
        particles: Particles { mode: "float", count: 160, colors: ["#e0e4e0", "#b8bcb8"], size: 0.07, speed: 0.1, ..PARTS },
        plants: &[("pale_moss_carpet", 0.2), ("open_eyeblossom", 0.05), ("short_grass", 0.05)],
        dangle: &[("pale_hanging_moss", 0.2), ("hanging_roots", 0.1)],
        dangle_max: 3,
        decorate: pale_garden,
        back: Back { far: Some(f::pale_oak), ..BACK },
    },
];

pub fn biome(id: &str) -> Option<&'static Biome> {
    BIOMES.iter().find(|b| b.id == id)
}

const FAR: [([i32; 3], i32); 6] = [([30, -15, -12], 4), ([-28, -19, 20], 3), ([-6, -5, -48], 3), ([36, 5, 28], 3), ([-42, -26, -34], 5), ([18, 14, -46], 2)];

fn small_island(w: &mut World, biome: &Biome, rand: &mut Rng, at: [i32; 3], r: i32) {
    let mut small = island(w, rand, at, r, biome.hills, &biome.layers);
    if let Some(grow) = biome.back.far {
        place(w, &mut small, rand, 1, 3.0, grow);
    }

    scatter(w, &small, rand, biome.plants);
    dangle(w, &small, rand, biome.dangle, biome.dangle_max);
}

fn distant_ring(w: &mut World, biome: &Biome, rand: &mut Rng) {
    let count = biome.back.islands.max(1);

    for i in 0..count {
        let a = (i as f64 + rand.next() * 0.6) / count as f64 * TAU;
        let dist = 72.0 + rand.next() * 36.0;
        let y = -4 - rand.below(18) as i32;
        let r = 3 + rand.below(4) as i32;
        let at = [(a.cos() * dist).round() as i32, y, (a.sin() * dist).round() as i32];
        small_island(w, biome, rand, at, r);
    }
}

pub fn generate(w: &mut World, biome: &Biome, rand: &mut Rng, r: i32) -> Vec<Col> {
    let mut cols = island(w, rand, [0, 0, 0], r, biome.hills, &biome.layers);
    (biome.decorate)(w, &mut cols, rand);
    scatter(w, &cols, rand, biome.plants);
    dangle(w, &cols, rand, biome.dangle, biome.dangle_max);

    for (at, r) in FAR {
        small_island(w, biome, rand, at, r);
    }

    distant_ring(w, biome, rand);

    cols
}
