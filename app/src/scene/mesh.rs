use std::collections::HashMap;

use super::world::World;

pub const WAVE: u32 = 1;
pub const SCROLL: u32 = 2;
pub const GLOW: u32 = 4;
pub const RUSTLE: u32 = 8;
pub const SWAY: u32 = 16;
pub const HANG: u32 = 32;
pub const STRIDE: usize = 12;

#[derive(Clone, Copy, PartialEq)]
pub enum Shape {
    Cube,
    Box,
    Cross,
    Carpet,
    Liquid,
    Fall,
    Multi,
    Empty,
}

pub struct Def {
    pub shape: Shape,
    pub top: &'static str,
    pub side: &'static str,
    pub bottom: &'static str,
    pub cutout: bool,
    pub translucent: bool,
    pub flags: u32,
    pub halo: Option<(&'static str, f64)>,
    pub from: [f64; 3],
    pub to: [f64; 3],
    pub uv_side: Option<[f64; 4]>,
    pub uv_top: Option<[f64; 4]>,
    pub hanging: bool,
    pub parts: &'static [&'static str],
}

const DEF: Def = Def {
    shape: Shape::Cube,
    top: "",
    side: "",
    bottom: "",
    cutout: false,
    translucent: false,
    flags: 0,
    halo: None,
    from: [0.0; 3],
    to: [1.0; 3],
    uv_side: None,
    uv_top: None,
    hanging: false,
    parts: &[],
};

const fn cube(top: &'static str, side: &'static str, bottom: &'static str) -> Def {
    Def { top, side, bottom, ..DEF }
}

const fn same(tex: &'static str) -> Def {
    cube(tex, tex, tex)
}

const fn glow(tex: &'static str, halo: Option<(&'static str, f64)>) -> Def {
    Def { flags: GLOW, halo, ..same(tex) }
}

const fn leaves(tex: &'static str) -> Def {
    Def { cutout: true, flags: RUSTLE, ..same(tex) }
}

const fn log(top: &'static str, side: &'static str) -> Def {
    cube(top, side, top)
}

const fn cross(tex: &'static str) -> Def {
    Def { shape: Shape::Cross, top: tex, flags: SWAY, ..DEF }
}

const fn lit_cross(tex: &'static str, flags: u32, halo: (&'static str, f64)) -> Def {
    Def { flags, halo: Some(halo), ..cross(tex) }
}

const fn hang(tex: &'static str) -> Def {
    Def { shape: Shape::Cross, top: tex, flags: HANG, hanging: true, ..DEF }
}

const fn carpet(tex: &'static str) -> Def {
    Def { shape: Shape::Carpet, top: tex, ..DEF }
}

const fn px3(v: [f64; 3]) -> [f64; 3] {
    [v[0] / 16.0, v[1] / 16.0, v[2] / 16.0]
}

const fn boxed(from: [f64; 3], to: [f64; 3], top: &'static str, side: &'static str) -> Def {
    Def { shape: Shape::Box, from: px3(from), to: px3(to), top, side, bottom: top, ..DEF }
}

const fn lamp(tex: &'static str, halo: (&'static str, f64)) -> Def {
    Def { uv_top: Some([0.0, 9.0, 6.0, 15.0]), uv_side: Some([0.0, 2.0, 6.0, 9.0]), flags: GLOW, halo: Some(halo), ..boxed([5.0, 0.0, 5.0], [11.0, 7.0, 11.0], tex, tex) }
}

static BLOCKS: &[(&str, Def)] = &[
    ("grass", cube("grass_top", "grass_side", "dirt")),
    ("snowy", cube("snow", "snow_side", "dirt")),
    ("snow", same("snow")),
    ("nylium", cube("crimson_nylium", "crimson_nylium_side", "netherrack")),
    ("warped_nylium", cube("warped_nylium", "warped_nylium_side", "netherrack")),
    ("mycelium", cube("mycelium_top", "mycelium_side", "dirt")),
    ("dirt", same("dirt")),
    ("coarse_dirt", same("coarse_dirt")),
    ("rooted_dirt", same("rooted_dirt")),
    ("gravel", same("gravel")),
    ("stone", same("stone")),
    ("cobblestone", same("cobblestone")),
    ("mossy_cobblestone", same("mossy_cobblestone")),
    ("coal_ore", same("coal_ore")),
    ("iron_ore", same("iron_ore")),
    ("copper_ore", same("copper_ore")),
    ("gold_ore", same("gold_ore")),
    ("diamond_ore", same("diamond_ore")),
    ("redstone_ore", same("redstone_ore")),
    ("lapis_ore", same("lapis_ore")),
    ("deepslate", log("deepslate_top", "deepslate")),
    ("deepslate_iron_ore", same("deepslate_iron_ore")),
    ("deepslate_diamond_ore", same("deepslate_diamond_ore")),
    ("deepslate_redstone_ore", same("deepslate_redstone_ore")),
    ("deepslate_tiles", same("deepslate_tiles")),
    ("reinforced_deepslate", log("reinforced_deepslate_top", "reinforced_deepslate_side")),
    ("sand", same("sand")),
    ("red_sand", same("red_sand")),
    ("sandstone", log("sandstone_top", "sandstone")),
    ("terracotta", same("terracotta")),
    ("orange_terracotta", same("orange_terracotta")),
    ("yellow_terracotta", same("yellow_terracotta")),
    ("white_terracotta", same("white_terracotta")),
    ("red_terracotta", same("red_terracotta")),
    ("brown_terracotta", same("brown_terracotta")),
    ("light_gray_terracotta", same("light_gray_terracotta")),
    ("netherrack", same("netherrack")),
    ("soul_sand", same("soul_sand")),
    ("soul_soil", same("soul_soil")),
    ("basalt", log("basalt_top", "basalt_side")),
    ("bone_block", log("bone_top", "bone_side")),
    ("end_stone", same("end_stone")),
    ("end_stone_bricks", same("end_stone_bricks")),
    ("obsidian", same("obsidian")),
    ("crying_obsidian", glow("crying_obsidian", Some(("#a040ff", 2.2)))),
    ("bedrock", same("bedrock")),
    ("purpur", same("purpur")),
    ("purpur_pillar", log("purpur_pillar_top", "purpur_pillar")),
    ("glowstone", glow("glowstone", Some(("#ffd27a", 3.2)))),
    ("magma", glow("magma", None)),
    ("shroomlight", glow("shroomlight", Some(("#ffae5a", 3.0)))),
    ("ochre_froglight", glow("ochre_froglight", Some(("#ffe08a", 3.2)))),
    ("creaking_heart", Def { flags: GLOW, halo: Some(("#ff8a2a", 3.0)), ..cube("pale_oak_log_top", "creaking_heart", "pale_oak_log_top") }),
    ("sculk", same("sculk")),
    ("sculk_catalyst", log("sculk_catalyst_top", "sculk_catalyst_side")),
    ("moss_block", same("moss_block")),
    ("pale_moss_block", same("pale_moss_block")),
    ("mud", same("mud")),
    ("hay", log("hay_top", "hay_side")),
    ("melon", log("melon_top", "melon_side")),
    ("oak_planks", same("oak_planks")),
    ("oak_log", log("oak_log_top", "oak_log")),
    ("birch_log", log("birch_log_top", "birch_log")),
    ("spruce_log", log("spruce_log_top", "spruce_log")),
    ("jungle_log", log("jungle_log_top", "jungle_log")),
    ("mangrove_log", log("mangrove_log_top", "mangrove_log")),
    ("cherry_log", log("cherry_log_top", "cherry_log")),
    ("pale_oak_log", log("pale_oak_log_top", "pale_oak_log")),
    ("crimson_stem", same("crimson_stem")),
    ("warped_stem", same("warped_stem")),
    ("mushroom_stem", same("mushroom_stem")),
    ("nether_wart_block", same("nether_wart_block")),
    ("warped_wart_block", same("warped_wart_block")),
    ("red_mushroom_block", same("red_mushroom_block")),
    ("brown_mushroom_block", same("brown_mushroom_block")),
    ("oak_leaves", leaves("oak_leaves")),
    ("birch_leaves", leaves("birch_leaves")),
    ("spruce_leaves", leaves("spruce_leaves")),
    ("jungle_leaves", leaves("jungle_leaves")),
    ("mangrove_leaves", leaves("mangrove_leaves")),
    ("cherry_leaves", leaves("cherry_leaves")),
    ("pale_oak_leaves", leaves("pale_oak_leaves")),
    ("azalea_leaves", leaves("azalea_leaves")),
    ("flowering_azalea_leaves", leaves("flowering_azalea_leaves")),
    ("mangrove_roots", Def { cutout: true, ..log("mangrove_roots_top", "mangrove_roots") }),
    ("ice", Def { translucent: true, ..same("ice") }),
    ("packed_ice", same("packed_ice")),
    ("blue_ice", same("blue_ice")),
    ("cactus", boxed([1.0, 0.0, 1.0], [15.0, 16.0, 15.0], "cactus_top", "cactus_side")),
    ("chorus_plant", boxed([2.0, 0.0, 2.0], [14.0, 16.0, 14.0], "chorus_plant", "chorus_plant")),
    ("chorus_flower", same("chorus_flower")),
    ("bamboo", Def { uv_side: Some([0.0, 0.0, 3.0, 16.0]), uv_top: Some([13.0, 0.0, 16.0, 3.0]), ..boxed([6.5, 0.0, 6.5], [9.5, 16.0, 9.5], "bamboo", "bamboo") }),
    ("post", boxed([6.0, 0.0, 6.0], [10.0, 16.0, 10.0], "oak_planks", "oak_planks")),
    ("deepslate_post", boxed([5.0, 0.0, 5.0], [11.0, 16.0, 11.0], "deepslate_tiles", "deepslate_tiles")),
    ("campfire_logs", boxed([1.0, 0.0, 1.0], [15.0, 5.0, 15.0], "oak_log_top", "oak_log")),
    ("campfire", Def { shape: Shape::Multi, parts: &["campfire_logs", "fire"], halo: Some(("#ff9a3a", 4.5)), ..DEF }),
    ("soul_campfire", Def { shape: Shape::Multi, parts: &["campfire_logs", "soul_fire"], halo: Some(("#4ae0ff", 4.0)), ..DEF }),
    ("end_crystal", Def { shape: Shape::Empty, halo: Some(("#ff7ae8", 7.0)), ..DEF }),
    ("moss_carpet", carpet("moss_block")),
    ("lantern", lamp("lantern", ("#ffbe5c", 3.4))),
    ("soul_lantern", lamp("soul_lantern", ("#5ee8ff", 3.4))),
    (
        "end_rod",
        Def {
            uv_side: Some([0.0, 0.0, 2.0, 15.0]),
            uv_top: Some([2.0, 2.0, 4.0, 4.0]),
            flags: GLOW,
            halo: Some(("#fff4e8", 2.4)),
            ..boxed([7.0, 0.0, 7.0], [9.0, 15.0, 9.0], "end_rod", "end_rod")
        },
    ),
    (
        "sculk_sensor",
        Def {
            uv_side: Some([0.0, 8.0, 16.0, 16.0]),
            halo: Some(("#2ad4e0", 2.2)),
            ..boxed([0.0, 0.0, 0.0], [16.0, 8.0, 16.0], "sculk_sensor_top", "sculk_sensor_side")
        },
    ),
    ("water", Def { shape: Shape::Liquid, top: "water", translucent: true, flags: WAVE, ..DEF }),
    ("lava", Def { shape: Shape::Liquid, top: "lava", flags: WAVE | GLOW, ..DEF }),
    ("waterfall", Def { shape: Shape::Fall, top: "water_flow", translucent: true, flags: SCROLL, ..DEF }),
    ("lavafall", Def { shape: Shape::Fall, top: "lava_flow", flags: SCROLL | GLOW, ..DEF }),
    ("pink_petals", carpet("pink_petals")),
    ("lily_pad", carpet("lily_pad")),
    ("sculk_vein", carpet("sculk_vein")),
    ("pale_moss_carpet", carpet("pale_moss_block")),
    ("fire", lit_cross("fire", GLOW, ("#ff9a3a", 4.0))),
    ("soul_fire", lit_cross("soul_fire", GLOW, ("#4ae0ff", 3.6))),
    ("torch", lit_cross("torch", GLOW, ("#ffc06a", 2.6))),
    ("short_grass", cross("short_grass")),
    ("fern", cross("fern")),
    ("poppy", cross("poppy")),
    ("dandelion", cross("dandelion")),
    ("cornflower", cross("cornflower")),
    ("oxeye", cross("oxeye")),
    ("allium", cross("allium")),
    ("dead_bush", cross("dead_bush")),
    ("sweet_berry_bush", cross("sweet_berry_bush")),
    ("red_mushroom", cross("red_mushroom")),
    ("brown_mushroom", cross("brown_mushroom")),
    ("crimson_roots", cross("crimson_roots")),
    ("crimson_fungus", cross("crimson_fungus")),
    ("warped_roots", cross("warped_roots")),
    ("warped_fungus", cross("warped_fungus")),
    ("twisting_vines", cross("twisting_vines")),
    ("bamboo_leaves", cross("bamboo_leaves")),
    ("open_eyeblossom", lit_cross("open_eyeblossom", SWAY | GLOW, ("#ff9a3a", 1.8))),
    ("hanging_roots", hang("hanging_roots")),
    ("pointed_dripstone", Def { flags: 0, ..hang("pointed_dripstone") }),
    ("vine", hang("vine")),
    ("weeping_vines", hang("weeping_vines")),
    ("pale_hanging_moss", hang("pale_hanging_moss")),
    ("cave_vines", Def { flags: HANG | GLOW, halo: Some(("#ffb84a", 2.0)), ..hang("cave_vines") }),
    ("spore_blossom", Def { halo: Some(("#ff7ac8", 2.4)), ..hang("spore_blossom") }),
];

thread_local! {
    static INDEX: HashMap<&'static str, &'static Def> = BLOCKS.iter().map(|(k, d)| (*k, d)).collect();
}

pub fn def(name: &str) -> Option<&'static Def> {
    INDEX.with(|i| i.get(name).copied())
}

struct Face {
    n: [f64; 3],
    slot: u8,
    c: [[f64; 3]; 4],
}

const TOP: u8 = 0;
const BOTTOM: u8 = 1;
const SIDE: u8 = 2;

const FACES: [Face; 6] = [
    Face { n: [0.0, 1.0, 0.0], slot: TOP, c: [[0.0, 1.0, 0.0], [1.0, 1.0, 0.0], [1.0, 1.0, 1.0], [0.0, 1.0, 1.0]] },
    Face { n: [0.0, -1.0, 0.0], slot: BOTTOM, c: [[0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 0.0, 0.0]] },
    Face { n: [1.0, 0.0, 0.0], slot: SIDE, c: [[1.0, 1.0, 1.0], [1.0, 1.0, 0.0], [1.0, 0.0, 0.0], [1.0, 0.0, 1.0]] },
    Face { n: [-1.0, 0.0, 0.0], slot: SIDE, c: [[0.0, 1.0, 0.0], [0.0, 1.0, 1.0], [0.0, 0.0, 1.0], [0.0, 0.0, 0.0]] },
    Face { n: [0.0, 0.0, 1.0], slot: SIDE, c: [[0.0, 1.0, 1.0], [1.0, 1.0, 1.0], [1.0, 0.0, 1.0], [0.0, 0.0, 1.0]] },
    Face { n: [0.0, 0.0, -1.0], slot: SIDE, c: [[1.0, 1.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 0.0], [1.0, 0.0, 0.0]] },
];
const UV: [[f64; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
const AO: [f64; 4] = [0.45, 0.65, 0.83, 1.0];
const UP: [f64; 3] = [0.0, 1.0, 0.0];
const FLAT: [f64; 4] = [1.0; 4];

fn slot_tex(b: &Def, slot: u8) -> &'static str {
    match slot {
        TOP => b.top,
        BOTTOM => b.bottom,
        _ => b.side,
    }
}

fn ipos(p: [i32; 3], n: [f64; 3]) -> [i32; 3] {
    [p[0] + n[0] as i32, p[1] + n[1] as i32, p[2] + n[2] as i32]
}

fn is_opaque(w: &World, p: [i32; 3]) -> bool {
    let b = w.get(p[0], p[1], p[2]).and_then(def);

    b.is_some_and(|b| b.shape == Shape::Cube && !b.cutout && !b.translucent)
}

fn hidden(w: &World, name: &str, b: &Def, pos: [i32; 3], n: [f64; 3]) -> bool {
    let at = ipos(pos, n);
    if is_opaque(w, at) {
        return true;
    }

    let same = w.get(at[0], at[1], at[2]) == Some(name);

    same && (b.translucent || b.shape == Shape::Liquid || b.shape == Shape::Fall)
}

fn corner_ao(w: &World, pos: [i32; 3], face: &Face, corner: [f64; 3]) -> f64 {
    let axes: Vec<usize> = (0..3).filter(|i| face.n[*i] == 0.0).collect();
    let base = ipos(pos, face.n);
    let mut d1 = [0; 3];
    let mut d2 = [0; 3];
    d1[axes[0]] = if_one(corner[axes[0]]);
    d2[axes[1]] = if_one(corner[axes[1]]);

    let at = |d: [i32; 3]| is_opaque(w, [base[0] + d[0], base[1] + d[1], base[2] + d[2]]) as usize;
    let s1 = at(d1);
    let s2 = at(d2);
    if s1 == 1 && s2 == 1 {
        return AO[0];
    }

    AO[3 - s1 - s2 - at([d1[0] + d2[0], d1[1] + d2[1], d1[2] + d2[2]])]
}

fn if_one(v: f64) -> i32 {
    match v != 0.0 {
        true => 1,
        false => -1,
    }
}

#[derive(Default)]
struct Quad {
    n: [f64; 3],
    ao: Option<[f64; 4]>,
    uv: Option<[[f64; 2]; 4]>,
    mask: u32,
}

pub struct Halo {
    pub pos: [f64; 3],
    pub color: &'static str,
    pub size: f64,
}

pub struct Mesh {
    pub solid: Vec<f32>,
    pub trans: Vec<f32>,
    pub halos: Vec<Halo>,
}

struct Builder<'a> {
    index: &'a HashMap<&'static str, (u32, u32)>,
    solid: Vec<f32>,
    trans: Vec<f32>,
}

impl Builder<'_> {
    fn quad(&mut self, b: &Def, key: &str, pts: [[f64; 3]; 4], opts: Quad) {
        let (layer, frames) = self.index.get(key).copied().unwrap_or((0, 1));
        let ao = opts.ao.unwrap_or(FLAT);
        let order = match ao[0] + ao[2] < ao[1] + ao[3] {
            true => [1, 2, 3, 1, 3, 0],
            false => [0, 1, 2, 0, 2, 3],
        };
        let flags = b.flags & !opts.mask;
        let out = match b.translucent {
            true => &mut self.trans,
            false => &mut self.solid,
        };

        for i in order {
            let p = pts[i];
            let uv = opts.uv.map(|u| u[i]).unwrap_or(UV[i]);
            let vals = [p[0], p[1], p[2], uv[0], uv[1], layer as f64, frames as f64, flags as f64, opts.n[0], opts.n[1], opts.n[2], ao[i]];
            out.extend(vals.iter().map(|v| *v as f32));
        }
    }
}

fn at(pos: [f64; 3], c: [f64; 3]) -> [f64; 3] {
    [pos[0] + c[0], pos[1] + c[1], pos[2] + c[2]]
}

fn fpos(p: [i32; 3]) -> [f64; 3] {
    p.map(|v| v as f64)
}

fn cube_faces(m: &mut Builder, w: &World, name: &str, b: &Def, pos: [i32; 3]) {
    for face in &FACES {
        if hidden(w, name, b, pos, face.n) {
            continue;
        }

        let ao = face.c.map(|c| corner_ao(w, pos, face, c));
        let pts = face.c.map(|c| at(fpos(pos), c));
        m.quad(b, slot_tex(b, face.slot), pts, Quad { n: face.n, ao: Some(ao), ..Default::default() });
    }
}

fn rect_uv(rect: [f64; 4]) -> [[f64; 2]; 4] {
    let r = rect.map(|v| v / 16.0);

    UV.map(|[u, v]| [r[0] + u * (r[2] - r[0]), r[1] + v * (r[3] - r[1])])
}

fn box_uv(b: &Def, face: &Face, local: &[[f64; 3]; 4]) -> [[f64; 2]; 4] {
    let rect = match face.slot {
        SIDE => b.uv_side,
        _ => b.uv_top,
    };
    if let Some(r) = rect {
        return rect_uv(r);
    }

    if face.slot != SIDE {
        return local.map(|c| [c[0], c[2]]);
    }

    local.map(|c| match face.n[0] != 0.0 {
        true => [c[2], 1.0 - c[1]],
        false => [c[0], 1.0 - c[1]],
    })
}

fn box_faces(m: &mut Builder, w: &World, name: &str, b: &Def, pos: [i32; 3]) {
    for face in &FACES {
        let flush = (0..3).any(|i| (face.n[i] > 0.0 && b.to[i] == 1.0) || (face.n[i] < 0.0 && b.from[i] == 0.0));
        if flush && hidden(w, name, b, pos, face.n) {
            continue;
        }

        let local = face.c.map(|c| [0, 1, 2].map(|i| if_pick(c[i], b.to[i], b.from[i])));
        let uv = box_uv(b, face, &local);
        m.quad(b, slot_tex(b, face.slot), local.map(|c| at(fpos(pos), c)), Quad { n: face.n, uv: Some(uv), ..Default::default() });
    }
}

fn if_pick(v: f64, hi: f64, lo: f64) -> f64 {
    match v != 0.0 {
        true => hi,
        false => lo,
    }
}

fn liquid_faces(m: &mut Builder, w: &World, name: &str, b: &Def, pos: [i32; 3]) {
    let above = w.get(pos[0], pos[1] + 1, pos[2]);
    let h = match above == Some(name) {
        true => 1.0,
        false => 0.875,
    };
    let lower = |c: [f64; 3]| at(fpos(pos), [c[0], c[1] * h, c[2]]);

    if h < 1.0 {
        m.quad(b, b.top, FACES[0].c.map(lower), Quad { n: UP, ..Default::default() });
    }

    for face in &FACES[2..] {
        if !hidden(w, name, b, pos, face.n) {
            m.quad(b, b.top, face.c.map(lower), Quad { n: face.n, mask: WAVE, ..Default::default() });
        }
    }
}

fn fall_faces(m: &mut Builder, w: &World, name: &str, b: &Def, pos: [i32; 3]) {
    for face in &FACES[2..] {
        if !hidden(w, name, b, pos, face.n) {
            m.quad(b, b.top, face.c.map(|c| at(fpos(pos), c)), Quad { n: face.n, ..Default::default() });
        }
    }
}

fn jitter(pos: [i32; 3]) -> (f64, f64) {
    let p = fpos(pos);
    let h = (p[0] * 12.9898 + p[1] * 4.1414 + p[2] * 78.233).sin() * 43758.5453;
    let f = h - h.floor();

    ((f - 0.5) * 0.3, (((f * 7.0) % 1.0) - 0.5) * 0.3)
}

const DIAG: [[[f64; 3]; 4]; 2] = [
    [[0.15, 1.0, 0.15], [0.85, 1.0, 0.85], [0.85, 0.0, 0.85], [0.15, 0.0, 0.15]],
    [[0.85, 1.0, 0.15], [0.15, 1.0, 0.85], [0.15, 0.0, 0.85], [0.85, 0.0, 0.15]],
];

fn cross_faces(m: &mut Builder, b: &Def, pos: [i32; 3]) {
    let (jx, jz) = match b.hanging {
        true => (0.0, 0.0),
        false => jitter(pos),
    };
    let p = [pos[0] as f64 + jx, pos[1] as f64, pos[2] as f64 + jz];
    let ao = match b.hanging {
        true => FLAT,
        false => [1.0, 1.0, 0.7, 0.7],
    };

    for corners in DIAG {
        m.quad(b, b.top, corners.map(|c| at(p, c)), Quad { n: UP, ao: Some(ao), ..Default::default() });
    }
}

fn carpet_faces(m: &mut Builder, w: &World, b: &Def, pos: [i32; 3]) {
    let pts = FACES[0].c.map(|c| at(fpos(pos), [c[0], 0.06, c[2]]));
    let below = [pos[0], pos[1] - 1, pos[2]];
    let ao = FACES[0].c.map(|c| corner_ao(w, below, &FACES[0], c));
    m.quad(b, b.top, pts, Quad { n: UP, ao: Some(ao), ..Default::default() });
}

fn shape_faces(m: &mut Builder, w: &World, name: &str, b: &Def, pos: [i32; 3]) {
    match b.shape {
        Shape::Cube => cube_faces(m, w, name, b, pos),
        Shape::Box => box_faces(m, w, name, b, pos),
        Shape::Liquid => liquid_faces(m, w, name, b, pos),
        Shape::Fall => fall_faces(m, w, name, b, pos),
        Shape::Cross => cross_faces(m, b, pos),
        Shape::Carpet => carpet_faces(m, w, b, pos),
        Shape::Multi => multi_faces(m, w, b, pos),
        Shape::Empty => {}
    }
}

fn multi_faces(m: &mut Builder, w: &World, b: &Def, pos: [i32; 3]) {
    for part in b.parts {
        if let Some(pb) = def(part) {
            shape_faces(m, w, part, pb, pos);
        }
    }
}

fn halos(w: &World) -> Vec<Halo> {
    w.blocks
        .values()
        .filter_map(|blk| {
            let (color, size) = def(blk.ty)?.halo?;

            Some(Halo { pos: [blk.x as f64 + 0.5, blk.y as f64 + 0.5, blk.z as f64 + 0.5], color, size })
        })
        .collect()
}

pub fn build_mesh(w: &World, index: &HashMap<&'static str, (u32, u32)>) -> Mesh {
    let mut m = Builder { index, solid: Vec::new(), trans: Vec::new() };
    for blk in w.blocks.values() {
        if let Some(b) = def(blk.ty) {
            shape_faces(&mut m, w, blk.ty, b, [blk.x, blk.y, blk.z]);
        }
    }

    Mesh { solid: m.solid, trans: m.trans, halos: halos(w) }
}
