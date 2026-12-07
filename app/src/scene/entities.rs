use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use tokio::sync::OnceCell;

use super::bitmap::Bitmap;
use super::mat::{Mat, apply, chain, identity, multiply, rot_x, rot_y, rot_z, translation};
use super::models::{Cuboid, model};
use super::textures::{fetch_files, wanted};

pub const ENTITY_STRIDE: usize = 13;

struct EntTex {
    key: &'static str,
    names: &'static [&'static str],
    aspect: f64,
}

const fn tex(key: &'static str, names: &'static [&'static str], w: f64, h: f64) -> EntTex {
    EntTex { key, names, aspect: w / h }
}

static ENTITY_TEX: &[EntTex] = &[
    tex("sheep", &["entity/sheep/sheep"], 64.0, 32.0),
    tex("sheep_wool", &["entity/sheep/sheep_wool", "entity/sheep/sheep_fur"], 64.0, 32.0),
    tex("cow", &["entity/cow/cow_temperate", "entity/cow/temperate_cow"], 64.0, 64.0),
    tex("cow_warm", &["entity/cow/cow_warm", "entity/cow/warm_cow"], 64.0, 64.0),
    tex("mooshroom", &["entity/cow/mooshroom_red", "entity/cow/red_mooshroom"], 64.0, 64.0),
    tex("pig", &["entity/pig/pig_temperate", "entity/pig/temperate_pig"], 64.0, 64.0),
    tex("chicken", &["entity/chicken/chicken_temperate", "entity/chicken/temperate_chicken", "entity/chicken"], 64.0, 32.0),
    tex("chicken_warm", &["entity/chicken/chicken_warm", "entity/chicken/warm_chicken"], 64.0, 32.0),
    tex("bee", &["entity/bee/bee"], 64.0, 64.0),
    tex("villager", &["entity/villager/villager"], 64.0, 64.0),
    tex("type_plains", &["entity/villager/type/plains"], 64.0, 64.0),
    tex("type_desert", &["entity/villager/type/desert"], 64.0, 64.0),
    tex("type_taiga", &["entity/villager/type/taiga"], 64.0, 64.0),
    tex("type_snow", &["entity/villager/type/snow"], 64.0, 64.0),
    tex("type_jungle", &["entity/villager/type/jungle"], 64.0, 64.0),
    tex("profession_farmer", &["entity/villager/profession/farmer"], 64.0, 64.0),
    tex("profession_librarian", &["entity/villager/profession/librarian"], 64.0, 64.0),
    tex("profession_cleric", &["entity/villager/profession/cleric"], 64.0, 64.0),
    tex("profession_fisherman", &["entity/villager/profession/fisherman"], 64.0, 64.0),
    tex("profession_shepherd", &["entity/villager/profession/shepherd"], 64.0, 64.0),
    tex("profession_armorer", &["entity/villager/profession/armorer"], 64.0, 64.0),
    tex("profession_toolsmith", &["entity/villager/profession/toolsmith"], 64.0, 64.0),
    tex("profession_cartographer", &["entity/villager/profession/cartographer"], 64.0, 64.0),
    tex("zombie", &["entity/zombie/zombie"], 64.0, 64.0),
    tex("skeleton", &["entity/skeleton/skeleton"], 64.0, 32.0),
    tex("piglin", &["entity/piglin/piglin"], 64.0, 64.0),
    tex("enderman", &["entity/enderman/enderman"], 64.0, 32.0),
    tex("enderman_eyes", &["entity/enderman/enderman_eyes"], 64.0, 32.0),
    tex("iron_golem", &["entity/iron_golem/iron_golem"], 128.0, 128.0),
    tex("snow_golem", &["entity/snow_golem/snow_golem", "entity/snowman"], 64.0, 64.0),
    tex("polar_bear", &["entity/bear/polarbear"], 128.0, 64.0),
    tex("panda", &["entity/panda/panda"], 64.0, 64.0),
    tex("slime", &["entity/slime/slime"], 64.0, 32.0),
    tex("allay", &["entity/allay/allay"], 32.0, 32.0),
    tex("warden", &["entity/warden/warden"], 128.0, 128.0),
    tex("warden_glow", &["entity/warden/warden_bioluminescent_layer"], 128.0, 128.0),
    tex("warden_heart", &["entity/warden/warden_heart"], 128.0, 128.0),
    tex("ghast", &["entity/ghast/ghast"], 64.0, 32.0),
    tex("happy_ghast", &["entity/ghast/happy_ghast"], 64.0, 64.0),
    tex("strider", &["entity/strider/strider"], 64.0, 128.0),
    tex("shulker", &["entity/shulker/shulker_purple", "entity/shulker/shulker"], 64.0, 64.0),
    tex("bat", &["entity/bat/bat", "entity/bat"], 64.0, 64.0),
    tex("parrot_red_blue", &["entity/parrot/parrot_red_blue"], 32.0, 32.0),
    tex("parrot_blue", &["entity/parrot/parrot_blue"], 32.0, 32.0),
    tex("parrot_green", &["entity/parrot/parrot_green"], 32.0, 32.0),
    tex("parrot_yellow_blue", &["entity/parrot/parrot_yellow_blue"], 32.0, 32.0),
    tex("parrot_grey", &["entity/parrot/parrot_grey"], 32.0, 32.0),
];

const ATLAS_W: f64 = 512.0;
const PAD: f64 = 2.0;

#[derive(Clone, Copy)]
pub struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

pub type Quad = [[f64; 5]; 4];

pub struct GeoPart {
    pub name: String,
    pub parent: Option<&'static str>,
    pub pivot: [f64; 3],
    pub rot: [f64; 3],
    pub quads: Vec<Quad>,
}

pub type Geo = Arc<Vec<GeoPart>>;

pub struct Kit {
    pub id: String,
    pub atlas: Bitmap,
    rects: HashMap<String, Rect>,
    geo: Mutex<HashMap<String, Geo>>,
}

type KitCell = Arc<OnceCell<Arc<Kit>>>;

static KITS: Mutex<Option<HashMap<String, KitCell>>> = Mutex::new(None);

fn shadow_blob() -> Bitmap {
    let mut img = Bitmap::new(32, 32);
    let stops = [(0.0, 0.75), (0.6, 0.45), (1.0, 0.0)];

    for y in 0..32 {
        for x in 0..32 {
            let d = ((x as f64 + 0.5 - 16.0).hypot(y as f64 + 0.5 - 16.0) / 16.0).min(1.0);
            let alpha = ramp(&stops, d);
            img.put(x, y, [0, 0, 0, (alpha * 255.0).round() as u8]);
        }
    }

    img
}

fn ramp(stops: &[(f64, f64)], t: f64) -> f64 {
    let pair = stops.windows(2).find(|w| t <= w[1].0);
    let w = match pair {
        Some(w) => w,
        None => return stops[stops.len() - 1].1,
    };

    let k = (t - w[0].0) / (w[1].0 - w[0].0);

    w[0].1 + (w[1].1 - w[0].1) * k
}

fn pack(images: &[(String, Bitmap)]) -> (HashMap<String, Rect>, f64) {
    let mut list: Vec<&(String, Bitmap)> = images.iter().collect();
    list.sort_by(|a, b| b.1.h.cmp(&a.1.h));
    let mut rects = HashMap::new();
    let (mut x, mut y, mut row) = (0.0, 0.0, 0.0f64);

    for (key, img) in list {
        let (w, h) = (img.w as f64, img.h as f64);
        if x + w > ATLAS_W {
            x = 0.0;
            y += row + PAD;
            row = 0.0;
        }

        rects.insert(key.clone(), Rect { x, y, w, h });
        x += w + PAD;
        row = row.max(h);
    }

    (rects, ((y + row) / 4.0).ceil() * 4.0)
}

async fn fetch_images(game: &str, download: bool) -> Vec<(String, Bitmap)> {
    let want = wanted(ENTITY_TEX.iter().map(|t| (t.key, t.names)));
    let files = fetch_files(game, want, download).await.map(|d| d.files).unwrap_or_default();
    let mut ret = Vec::new();

    for t in ENTITY_TEX {
        let img = files.get(t.key).and_then(|b| Bitmap::decode(b));
        let fits = img.as_ref().is_some_and(|i| (i.w as f64 / i.h as f64 - t.aspect).abs() < 0.01);
        if let (true, Some(img)) = (fits, img) {
            ret.push((t.key.to_string(), img));
        }
    }

    ret
}

async fn build_kit(game: String, download: bool) -> Arc<Kit> {
    let mut images = fetch_images(&game, download).await;
    images.push(("shadow".to_string(), shadow_blob()));

    let (rects, height) = pack(&images);
    let mut atlas = Bitmap::new(ATLAS_W as u32, height as u32);
    for (key, img) in &images {
        let r = rects[key];
        atlas.draw(img, r.x as i32, r.y as i32);
    }

    Arc::new(Kit { id: format!("entities|{game}|{download}"), atlas, rects, geo: Mutex::new(HashMap::new()) })
}

pub async fn entity_kit(game: &str, download: bool) -> Arc<Kit> {
    let key = format!("{game}|{download}");
    let cell = {
        let mut kits = KITS.lock().unwrap();
        kits.get_or_insert_with(HashMap::new).entry(key).or_default().clone()
    };

    cell.get_or_init(|| build_kit(game.to_string(), download)).await.clone()
}

pub fn has_tex(kit: &Kit, key: &str) -> bool {
    kit.rects.contains_key(key)
}

pub fn tex_width(kit: &Kit, key: &str) -> f64 {
    kit.rects.get(key).map(|r| r.w).unwrap_or(0.0)
}

fn map_uv(kit: &Kit, r: Rect, tw: f64, u: f64, v: f64) -> [f64; 2] {
    let th = tw * r.h / r.w;
    let ah = kit.atlas.h as f64;

    [(r.x + (u / tw) * r.w) / ATLAS_W, (r.y + (v / th) * r.h) / ah]
}

fn sign(v: f64) -> f64 {
    match v {
        v if v > 0.0 => 1.0,
        v if v < 0.0 => -1.0,
        _ => 0.0,
    }
}

fn inset(uvs: [[f64; 2]; 4]) -> [[f64; 2]; 4] {
    let cu = (uvs[0][0] + uvs[2][0]) / 2.0;
    let cv = (uvs[0][1] + uvs[2][1]) / 2.0;

    uvs.map(|[u, v]| [u + sign(cu - u) * 0.01, v + sign(cv - v) * 0.01])
}

fn box_quads(c: &Cuboid, map: &dyn Fn(f64, f64) -> [f64; 2]) -> Vec<Quad> {
    let (u, v, g) = (c.u, c.v, c.inflate);
    let [w, h, d] = c.size;
    let [x, y, z] = c.from;
    let (x0, x1) = match c.mirror {
        true => (x + w + g, x - g),
        false => (x - g, x + w + g),
    };
    let (y0, y1, z0, z1) = (y - g, y + h + g, z - g, z + d + g);
    let p = [[0.0; 3], [x0, y0, z0], [x1, y0, z0], [x1, y1, z0], [x0, y1, z0], [x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]];
    let faces: [([usize; 4], f64, f64, f64, f64, f64); 6] = [
        ([6, 5, 1, 2], u + d, v, u + d + w, v + d, w * d),
        ([3, 4, 8, 7], u + d + w, v + d, u + d + w + w, v, w * d),
        ([1, 5, 8, 4], u, v + d, u + d, v + d + h, d * h),
        ([2, 1, 4, 3], u + d, v + d, u + d + w, v + d + h, w * h),
        ([6, 2, 3, 7], u + d + w, v + d, u + d + w + d, v + d + h, d * h),
        ([5, 6, 7, 8], u + d + w + d, v + d, u + d + w + d + w, v + d + h, w * h),
    ];

    faces
        .iter()
        .filter(|f| f.5 > 0.0)
        .map(|(ids, u1, v1, u2, v2, _)| {
            let uvs = inset([[*u2, *v1], [*u1, *v1], [*u1, *v2], [*u2, *v2]]);

            [0, 1, 2, 3].map(|i| {
                let pt = p[ids[i]];
                let uv = map(uvs[i][0], uvs[i][1]);

                [pt[0] / 16.0, pt[1] / 16.0, pt[2] / 16.0, uv[0], uv[1]]
            })
        })
        .collect()
}

pub fn geometry(kit: &Kit, model_name: &str, tex_key: &str) -> Geo {
    let id = format!("{model_name}|{tex_key}");
    if let Some(g) = kit.geo.lock().unwrap().get(&id) {
        return g.clone();
    }

    let m = model(model_name).expect("model");
    let r = kit.rects[tex_key];
    let map = |u: f64, v: f64| map_uv(kit, r, m.tw, u, v);
    let parts: Vec<GeoPart> = m
        .parts
        .iter()
        .map(|p| GeoPart {
            name: p.name.clone(),
            parent: p.parent,
            pivot: p.pivot,
            rot: p.rot,
            quads: p.boxes.iter().flat_map(|b| box_quads(b, &map)).collect(),
        })
        .collect();
    let geo = Arc::new(parts);
    kit.geo.lock().unwrap().insert(id, geo.clone());

    geo
}

#[derive(Clone, Copy, Default)]
pub struct Pose {
    pub rot: [f64; 3],
    pub off: [f64; 3],
}

pub type Poses = Vec<(&'static str, Pose)>;

fn normal(a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> [f64; 3] {
    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    let len = match len == 0.0 {
        true => 1.0,
        false => len,
    };

    n.map(|x| x / len)
}

const ORDER: [usize; 6] = [0, 1, 2, 0, 2, 3];

fn emit_quad(buf: &mut Vec<f32>, m: &Mat, q: &Quad, look: &[f64; 5]) {
    let p = q.map(|v| apply(m, [v[0], v[1], v[2]]));
    let n = normal(p[0], p[1], p[3]);
    for i in ORDER {
        let vals = [p[i][0], p[i][1], p[i][2], q[i][3], q[i][4], n[0], n[1], n[2], look[0], look[1], look[2], look[3], look[4]];
        buf.extend(vals.iter().map(|v| *v as f32));
    }
}

fn local_matrix(part: &GeoPart, pose: Option<&Pose>) -> Mat {
    let pose = pose.copied().unwrap_or_default();
    let pivot = [0, 1, 2].map(|i| (part.pivot[i] + pose.off[i]) / 16.0);
    let [rx, ry, rz] = [0, 1, 2].map(|i| part.rot[i] + pose.rot[i]);

    chain(&[translation(pivot[0], pivot[1], pivot[2]), rot_z(rz), rot_y(ry), rot_x(rx)])
}

pub fn emit_skin(buf: &mut Vec<f32>, parts: &[GeoPart], pose: &Poses, root: &Mat, look: &[f64; 5]) {
    let mut mats: Vec<(&str, Mat)> = Vec::with_capacity(parts.len());
    for part in parts {
        let parent = part.parent.and_then(|name| mats.iter().find(|(n, _)| *n == name)).map(|(_, m)| *m).unwrap_or(*root);
        let p = pose.iter().find(|(n, _)| *n == part.name).map(|(_, p)| p);
        let m = multiply(&parent, &local_matrix(part, p));
        mats.push((part.name.as_str(), m));

        for q in &part.quads {
            emit_quad(buf, &m, q, look);
        }
    }
}

pub fn emit_shadow(buf: &mut Vec<f32>, kit: &Kit, at: [f64; 3], radius: f64, alpha: f64) {
    let r = kit.rects["shadow"];
    let ah = kit.atlas.h as f64;
    let (u0, v0, u1, v1) = (r.x / ATLAS_W, r.y / ah, (r.x + r.w) / ATLAS_W, (r.y + r.h) / ah);
    let [x, y, z] = at;
    let q = [
        [x - radius, y, z - radius, u0, v0],
        [x + radius, y, z - radius, u1, v0],
        [x + radius, y, z + radius, u1, v1],
        [x - radius, y, z + radius, u0, v1],
    ];

    emit_quad(buf, &identity(), &q, &[1.0, 1.0, 1.0, 1.0, alpha]);
}
