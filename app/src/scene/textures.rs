use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use kiln_core::textures::Textures;
use tokio::sync::OnceCell;

use super::bitmap::{Bitmap, hex};
use crate::pixel::Rng;

pub const SIZE: u32 = 16;

const GRASS: &str = "#8fbf5a";
const FOLIAGE: &str = "#5ea33a";
const WATER: &str = "#3f76e4";
const MAX_FRAMES: u32 = 32;

struct Tex {
    key: &'static str,
    names: &'static [&'static str],
    color: &'static str,
    tint: Option<&'static str>,
    atlas: Option<u32>,
    sparse: bool,
}

const fn t(key: &'static str, names: &'static [&'static str], color: &'static str) -> Tex {
    Tex { key, names, color, tint: None, atlas: None, sparse: false }
}

const fn at(key: &'static str, names: &'static [&'static str], color: &'static str, atlas: u32) -> Tex {
    Tex { atlas: Some(atlas), ..t(key, names, color) }
}

const fn sp(key: &'static str, names: &'static [&'static str], color: &'static str) -> Tex {
    Tex { sparse: true, ..t(key, names, color) }
}

const fn tinted(tex: Tex, tint: &'static str) -> Tex {
    Tex { tint: Some(tint), ..tex }
}

const fn sparse(tex: Tex) -> Tex {
    Tex { sparse: true, ..tex }
}

static TEXTURES: &[Tex] = &[
    tinted(at("grass_top", &["block/grass_block_top", "blocks/grass_top"], "#6a9e43", 0), GRASS),
    at("grass_side", &["block/grass_block_side", "blocks/grass_side"], "#7a5a3c", 3),
    at("dirt", &["block/dirt", "blocks/dirt"], "#7a5a3c", 2),
    t("coarse_dirt", &["block/coarse_dirt", "blocks/coarse_dirt"], "#6f5038"),
    t("rooted_dirt", &["block/rooted_dirt"], "#8a6448"),
    at("gravel", &["block/gravel", "blocks/gravel"], "#857b7b", 19),
    at("stone", &["block/stone", "blocks/stone"], "#7b7b7b", 1),
    at("cobblestone", &["block/cobblestone", "blocks/cobblestone"], "#7a7a7a", 16),
    at("mossy_cobblestone", &["block/mossy_cobblestone", "blocks/cobblestone_mossy"], "#6a7a5a", 36),
    at("coal_ore", &["block/coal_ore", "blocks/coal_ore"], "#5a5a5a", 34),
    at("iron_ore", &["block/iron_ore", "blocks/iron_ore"], "#8a7a6a", 33),
    t("copper_ore", &["block/copper_ore"], "#7d8a6a"),
    at("gold_ore", &["block/gold_ore", "blocks/gold_ore"], "#8f8a5a", 32),
    at("diamond_ore", &["block/diamond_ore", "blocks/diamond_ore"], "#6a8f8f", 50),
    at("redstone_ore", &["block/redstone_ore", "blocks/redstone_ore"], "#8a5a5a", 51),
    at("lapis_ore", &["block/lapis_ore", "blocks/lapis_ore"], "#5a6a8f", 160),
    t("deepslate", &["block/deepslate"], "#4d4d52"),
    t("deepslate_top", &["block/deepslate_top"], "#55555a"),
    t("deepslate_iron_ore", &["block/deepslate_iron_ore"], "#5a5550"),
    t("deepslate_diamond_ore", &["block/deepslate_diamond_ore"], "#4d5a5a"),
    t("deepslate_redstone_ore", &["block/deepslate_redstone_ore"], "#5a4848"),
    t("deepslate_tiles", &["block/deepslate_tiles"], "#3a3a3e"),
    t("reinforced_deepslate_side", &["block/reinforced_deepslate_side"], "#4a5250"),
    t("reinforced_deepslate_top", &["block/reinforced_deepslate_top"], "#5a6260"),
    at("sand", &["block/sand", "blocks/sand"], "#d8cb8f", 18),
    t("red_sand", &["block/red_sand", "blocks/red_sand"], "#b8662a"),
    at("sandstone", &["block/sandstone", "blocks/sandstone_normal"], "#d4c58c", 192),
    at("sandstone_top", &["block/sandstone_top", "blocks/sandstone_top"], "#dccf98", 176),
    t("terracotta", &["block/terracotta", "blocks/hardened_clay"], "#985e43"),
    t("orange_terracotta", &["block/orange_terracotta", "blocks/hardened_clay_stained_orange"], "#a15325"),
    t("yellow_terracotta", &["block/yellow_terracotta", "blocks/hardened_clay_stained_yellow"], "#ba8523"),
    t("white_terracotta", &["block/white_terracotta", "blocks/hardened_clay_stained_white"], "#d1b2a1"),
    t("red_terracotta", &["block/red_terracotta", "blocks/hardened_clay_stained_red"], "#8f3d2e"),
    t("brown_terracotta", &["block/brown_terracotta", "blocks/hardened_clay_stained_brown"], "#4d3324"),
    t("light_gray_terracotta", &["block/light_gray_terracotta", "blocks/hardened_clay_stained_silver"], "#876b62"),
    at("cactus_side", &["block/cactus_side", "blocks/cactus_side"], "#4f7d2a", 70),
    at("cactus_top", &["block/cactus_top", "blocks/cactus_top"], "#6c9a3c", 69),
    sparse(at("dead_bush", &["block/dead_bush", "blocks/deadbush"], "#7a5a2c", 55)),
    at("oak_log", &["block/oak_log", "blocks/log_oak", "blocks/tree_side"], "#6b5233", 20),
    at("oak_log_top", &["block/oak_log_top", "blocks/log_oak_top", "blocks/tree_top"], "#a2834f", 21),
    sparse(tinted(at("oak_leaves", &["block/oak_leaves", "blocks/leaves_oak", "blocks/leaves"], "#3f7d2a", 52), FOLIAGE)),
    at("oak_planks", &["block/oak_planks", "blocks/planks_oak", "blocks/wood"], "#a2834f", 4),
    at("birch_log", &["block/birch_log", "blocks/log_birch"], "#d8d4c8", 117),
    at("birch_log_top", &["block/birch_log_top", "blocks/log_birch_top"], "#c7b685", 21),
    sparse(tinted(at("birch_leaves", &["block/birch_leaves", "blocks/leaves_birch"], "#6e9a46", 52), "#80a755")),
    at("spruce_log", &["block/spruce_log", "blocks/log_spruce"], "#3b2a17", 116),
    at("spruce_log_top", &["block/spruce_log_top", "blocks/log_spruce_top"], "#6e5432", 21),
    sparse(tinted(at("spruce_leaves", &["block/spruce_leaves", "blocks/leaves_spruce"], "#3d5e3a", 132), "#619961")),
    t("jungle_log", &["block/jungle_log", "blocks/log_jungle"], "#56431f"),
    t("jungle_log_top", &["block/jungle_log_top", "blocks/log_jungle_top"], "#a07c4b"),
    tinted(sp("jungle_leaves", &["block/jungle_leaves", "blocks/leaves_jungle"], "#2f8a12"), "#30bb0b"),
    t("mangrove_log", &["block/mangrove_log"], "#54342a"),
    t("mangrove_log_top", &["block/mangrove_log_top"], "#7a3b30"),
    tinted(sp("mangrove_leaves", &["block/mangrove_leaves"], "#5f8a2a"), "#8db127"),
    sp("mangrove_roots", &["block/mangrove_roots_side"], "#4a3a2a"),
    sp("mangrove_roots_top", &["block/mangrove_roots_top"], "#4a3a2a"),
    t("cherry_log", &["block/cherry_log"], "#3d2128"),
    t("cherry_log_top", &["block/cherry_log_top"], "#c88a8a"),
    sp("cherry_leaves", &["block/cherry_leaves"], "#eba4c7"),
    sp("pink_petals", &["block/pink_petals"], "#f2b2cf"),
    t("pale_oak_log", &["block/pale_oak_log"], "#6a625c"),
    t("pale_oak_log_top", &["block/pale_oak_log_top"], "#c7bdb8"),
    sp("pale_oak_leaves", &["block/pale_oak_leaves"], "#7d847b"),
    t("pale_moss_block", &["block/pale_moss_block"], "#a1a69c"),
    sp("pale_hanging_moss", &["block/pale_hanging_moss", "block/pale_hanging_moss_tip"], "#a1a69c"),
    sp("open_eyeblossom", &["block/open_eyeblossom"], "#f08a2a"),
    t("creaking_heart", &["block/creaking_heart_awake", "block/creaking_heart"], "#e07a2a"),
    sp("azalea_leaves", &["block/azalea_leaves"], "#5e8a2a"),
    sp("flowering_azalea_leaves", &["block/flowering_azalea_leaves"], "#7a8a4a"),
    t("moss_block", &["block/moss_block"], "#5a7a2a"),
    sp("cave_vines", &["block/cave_vines_lit", "block/cave_vines_plant_lit"], "#e8b03a"),
    sp("spore_blossom", &["block/spore_blossom"], "#e070b0"),
    sp("hanging_roots", &["block/hanging_roots"], "#a57a5a"),
    sp("pointed_dripstone", &["block/pointed_dripstone_down_tip"], "#8a6a5a"),
    tinted(sp("vine", &["block/vine", "blocks/vine"], "#3f7d2a"), FOLIAGE),
    tinted(sp("lily_pad", &["block/lily_pad", "blocks/waterlily"], "#208030"), "#208030"),
    t("bamboo", &["block/bamboo_stalk"], "#5d9a2a"),
    sp("bamboo_leaves", &["block/bamboo_large_leaves"], "#5d9a2a"),
    t("melon_side", &["block/melon_side", "blocks/melon_side"], "#6a9a2a"),
    t("melon_top", &["block/melon_top", "blocks/melon_top"], "#7aa63a"),
    sp("sweet_berry_bush", &["block/sweet_berry_bush_stage3"], "#3d6a2a"),
    t("mud", &["block/mud"], "#3c3837"),
    t("ochre_froglight", &["block/ochre_froglight_side"], "#f2d68a"),
    at("snow", &["block/snow", "blocks/snow"], "#f2f7f7", 66),
    at("snow_side", &["block/grass_block_snow", "blocks/grass_side_snowed"], "#b8b4ae", 68),
    at("ice", &["block/ice", "blocks/ice"], "#9cc0f5", 67),
    t("packed_ice", &["block/packed_ice", "blocks/ice_packed"], "#8fb5ec"),
    t("blue_ice", &["block/blue_ice"], "#74a8f2"),
    sparse(tinted(at("fern", &["block/fern", "blocks/fern"], "#5c8f3a", 56), GRASS)),
    tinted(at("water", &["block/water_still", "blocks/water_still", "blocks/water"], "#3f76e4", 205), WATER),
    tinted(at("water_flow", &["block/water_flow", "blocks/water_flow"], "#4a80e8", 206), WATER),
    at("lava", &["block/lava_still", "blocks/lava_still", "blocks/lava"], "#e8621a", 237),
    at("lava_flow", &["block/lava_flow", "blocks/lava_flow"], "#e8621a", 238),
    sp("fire", &["block/campfire_fire", "block/fire_0", "blocks/fire_layer_0"], "#f0a030"),
    sp("soul_fire", &["block/soul_fire_0"], "#40d8e8"),
    t("hay_top", &["block/hay_block_top", "blocks/hay_block_top"], "#c8a23a"),
    t("hay_side", &["block/hay_block_side", "blocks/hay_block_side"], "#b8922a"),
    sp("lantern", &["block/lantern"], "#f0b050"),
    sp("soul_lantern", &["block/soul_lantern"], "#60d0e0"),
    sparse(at("torch", &["block/torch", "blocks/torch_on"], "#f0c060", 80)),
    at("bedrock", &["block/bedrock", "blocks/bedrock"], "#3a3a3a", 17),
    at("netherrack", &["block/netherrack", "blocks/netherrack"], "#6f2f2f", 103),
    at("glowstone", &["block/glowstone", "blocks/glowstone"], "#e6c27a", 105),
    t("magma", &["block/magma", "blocks/magma"], "#8a3a12"),
    t("crimson_nylium", &["block/crimson_nylium"], "#8f1f1f"),
    t("crimson_nylium_side", &["block/crimson_nylium_side"], "#6a2626"),
    t("crimson_stem", &["block/crimson_stem"], "#5c2a3b"),
    t("nether_wart_block", &["block/nether_wart_block", "blocks/nether_wart_block"], "#7b0b0b"),
    t("shroomlight", &["block/shroomlight"], "#f0a050"),
    sp("crimson_roots", &["block/crimson_roots"], "#a8262f"),
    sp("crimson_fungus", &["block/crimson_fungus"], "#a8262f"),
    sp("weeping_vines", &["block/weeping_vines_plant", "block/weeping_vines"], "#8a1a1a"),
    t("warped_nylium", &["block/warped_nylium"], "#2b7265"),
    t("warped_nylium_side", &["block/warped_nylium_side"], "#4a3a3a"),
    t("warped_stem", &["block/warped_stem"], "#3a6a6a"),
    t("warped_wart_block", &["block/warped_wart_block"], "#167e86"),
    sp("warped_roots", &["block/warped_roots"], "#16a08a"),
    sp("warped_fungus", &["block/warped_fungus"], "#16a08a"),
    sp("twisting_vines", &["block/twisting_vines_plant", "block/twisting_vines"], "#14b48a"),
    t("crying_obsidian", &["block/crying_obsidian"], "#2a0a4a"),
    at("soul_sand", &["block/soul_sand", "blocks/soul_sand"], "#51402f", 104),
    t("soul_soil", &["block/soul_soil"], "#4b3a2c"),
    t("basalt_side", &["block/basalt_side"], "#4a4a50"),
    t("basalt_top", &["block/basalt_top"], "#5a5a60"),
    t("bone_side", &["block/bone_block_side", "blocks/bone_block_side"], "#e1dcc4"),
    t("bone_top", &["block/bone_block_top", "blocks/bone_block_top"], "#d1ccb4"),
    at("obsidian", &["block/obsidian", "blocks/obsidian"], "#1b1428", 37),
    t("end_stone", &["block/end_stone", "blocks/end_stone"], "#dcdc9e"),
    t("end_stone_bricks", &["block/end_stone_bricks", "blocks/end_bricks"], "#dadc9e"),
    t("purpur", &["block/purpur_block", "blocks/purpur_block"], "#a67ba6"),
    t("purpur_pillar", &["block/purpur_pillar_side", "block/purpur_pillar", "blocks/purpur_pillar"], "#ab81ab"),
    t("purpur_pillar_top", &["block/purpur_pillar_top", "blocks/purpur_pillar_top"], "#ab81ab"),
    sp("end_rod", &["block/end_rod", "blocks/end_rod"], "#f4eee6"),
    t("chorus_plant", &["block/chorus_plant", "blocks/chorus_plant"], "#5d3e5d"),
    t("chorus_flower", &["block/chorus_flower", "blocks/chorus_flower"], "#9a7a9a"),
    t("sculk", &["block/sculk"], "#0d1e24"),
    sp("sculk_vein", &["block/sculk_vein"], "#0d3a44"),
    t("sculk_sensor_top", &["block/sculk_sensor_top"], "#0d3a44"),
    t("sculk_sensor_side", &["block/sculk_sensor_side"], "#0d3a44"),
    t("sculk_catalyst_top", &["block/sculk_catalyst_top"], "#2a4a4a"),
    t("sculk_catalyst_side", &["block/sculk_catalyst_side"], "#2a3a3a"),
    t("mycelium_top", &["block/mycelium_top", "blocks/mycelium_top"], "#6f6265"),
    t("mycelium_side", &["block/mycelium_side", "blocks/mycelium_side"], "#76615b"),
    t("mushroom_stem", &["block/mushroom_stem", "blocks/mushroom_block_skin_stem"], "#d4cbbd"),
    t("red_mushroom_block", &["block/red_mushroom_block", "blocks/mushroom_block_skin_red"], "#b52d2a"),
    t("brown_mushroom_block", &["block/brown_mushroom_block", "blocks/mushroom_block_skin_brown"], "#8f6a4f"),
    sparse(at("red_mushroom", &["block/red_mushroom", "blocks/mushroom_red"], "#c43a30", 28)),
    sparse(at("brown_mushroom", &["block/brown_mushroom", "blocks/mushroom_brown"], "#8f6a4f", 29)),
    sparse(tinted(at("short_grass", &["block/short_grass", "block/grass", "blocks/tallgrass"], "#6a9e43", 39), GRASS)),
    sparse(at("poppy", &["block/poppy", "blocks/flower_rose", "blocks/rose"], "#c83a2e", 12)),
    sparse(at("dandelion", &["block/dandelion", "blocks/flower_dandelion", "blocks/flower"], "#e8cf3a", 13)),
    sp("cornflower", &["block/cornflower"], "#4a6fe0"),
    sp("oxeye", &["block/oxeye_daisy", "blocks/flower_oxeye_daisy"], "#ecece4"),
    sp("allium", &["block/allium", "blocks/flower_allium"], "#b278e0"),
];

pub struct TexSet {
    pub id: String,
    pub layers: Vec<Bitmap>,
    pub index: HashMap<&'static str, (u32, u32)>,
}

type SetCell = Arc<OnceCell<Arc<TexSet>>>;

static SETS: Mutex<Option<HashMap<String, SetCell>>> = Mutex::new(None);

struct Stats {
    sat: f64,
    coverage: f64,
}

fn stats(img: &Bitmap) -> Stats {
    let mut sat = 0.0;
    let mut seen = 0.0;

    for px in img.px.chunks_exact(4) {
        let max = px[0].max(px[1]).max(px[2]) as f64;
        if px[3] < 8 || max == 0.0 {
            continue;
        }

        let min = px[0].min(px[1]).min(px[2]) as f64;
        sat += (max - min) / max;
        seen += 1.0;
    }

    let total = (img.px.len() / 4).max(1) as f64;
    let sat = match seen > 0.0 {
        true => sat / seen,
        false => 0.0,
    };

    Stats { sat, coverage: seen / total }
}

fn tint(src: &Bitmap, color: &str) -> Bitmap {
    let c = hex(color).map(|v| v as f64);
    let mut out = src.clone();

    for px in out.px.chunks_exact_mut(4) {
        let a = px[3] as f64 / 255.0;
        for i in 0..3 {
            let base = px[i] as f64 / 255.0;
            px[i] = (c[i] * ((1.0 - a) + a * base)).round().clamp(0.0, 255.0) as u8;
        }
    }

    out
}

fn fallback(def: &Tex) -> Vec<Bitmap> {
    let mut img = Bitmap::new(SIZE, SIZE);
    let base = hex(def.color).map(|v| v as f64);
    let mut rand = Rng::new(&format!("tex-{}", def.key));

    for i in 0..SIZE * SIZE {
        let hole = def.sparse && rand.next() < 0.45;
        let v = (rand.next() * 40.0).floor() - 20.0;
        if hole {
            continue;
        }

        let shade = match v > 0.0 {
            true => 255.0,
            false => 0.0,
        };
        let a = v.abs() / 150.0;
        let [r, g, b] = base.map(|c| (c * (1.0 - a) + shade * a).round() as u8);
        img.put(i % SIZE, i / SIZE, [r, g, b, 255]);
    }

    vec![img]
}

fn split(src: &Bitmap) -> Vec<Bitmap> {
    let w = src.w;
    let tall = src.h > w && src.h % w == 0;
    let count = match tall {
        true => src.h / w,
        false => 1,
    };

    (0..count.min(MAX_FRAMES)).map(|i| src.scaled(0, i * w, w, SIZE)).collect()
}

fn atlas_tile(atlas: &Bitmap, idx: u32) -> Bitmap {
    let size = atlas.w / 16;

    atlas.crop((idx % 16) * size, (idx / 16) * size, size, size)
}

struct Raw {
    files: HashMap<String, Bitmap>,
    atlas: Option<Bitmap>,
}

fn source(def: &Tex, raw: &Raw) -> Option<Bitmap> {
    if let (Some(atlas), Some(idx)) = (&raw.atlas, def.atlas) {
        return Some(atlas_tile(atlas, idx));
    }

    raw.files.get(def.key).cloned()
}

fn frames_for(def: &Tex, raw: &Raw) -> Vec<Bitmap> {
    let src = match source(def, raw) {
        Some(s) => s,
        None => return fallback(def),
    };

    let frames = split(&src);
    let info = stats(&frames[0]);
    if info.coverage < 0.05 {
        return fallback(def);
    }

    match def.tint {
        Some(color) if info.sat < 0.15 => frames.iter().map(|f| tint(f, color)).collect(),
        _ => frames,
    }
}

pub fn wanted<'a>(list: impl Iterator<Item = (&'a str, &'a [&'a str])>) -> HashMap<String, Vec<String>> {
    list.map(|(k, names)| (k.to_string(), names.iter().map(|n| n.to_string()).collect())).collect()
}

pub async fn fetch_files(game: &str, want: HashMap<String, Vec<String>>, download: bool) -> Option<Textures> {
    let l = crate::backend::launcher();

    kiln_core::textures::load(&l, game, want, download).await.ok()
}

async fn fetch_raw(game: &str, download: bool) -> Raw {
    let want = wanted(TEXTURES.iter().map(|d| (d.key, d.names)));
    let data = match fetch_files(game, want, download).await {
        Some(d) => d,
        None => return Raw { files: HashMap::new(), atlas: None },
    };

    let files = data.files.iter().filter_map(|(k, b)| Bitmap::decode(b).map(|img| (k.clone(), img))).collect();

    Raw { files, atlas: data.atlas.as_deref().and_then(Bitmap::decode) }
}

async fn build(game: String, download: bool) -> Arc<TexSet> {
    let raw = fetch_raw(&game, download).await;
    let mut layers = Vec::new();
    let mut index = HashMap::new();

    for def in TEXTURES {
        let frames = frames_for(def, &raw);
        index.insert(def.key, (layers.len() as u32, frames.len() as u32));
        layers.extend(frames);
    }

    Arc::new(TexSet { id: format!("{game}|{download}"), layers, index })
}

pub async fn texture_set(game: &str, download: bool) -> Arc<TexSet> {
    let key = format!("{game}|{download}");
    let cell = {
        let mut sets = SETS.lock().unwrap();
        sets.get_or_insert_with(HashMap::new).entry(key).or_default().clone()
    };

    cell.get_or_init(|| build(game.to_string(), download)).await.clone()
}
