use indexmap::IndexMap;

use crate::pixel::Rng;

const OFF: i32 = 128;

pub type Roll = &'static [(&'static str, f64)];

#[derive(Clone, Copy)]
pub struct Block {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub ty: &'static str,
}

pub struct Emitter {
    pub at: [f64; 3],
    pub soul: bool,
}

#[derive(Default)]
pub struct World {
    pub blocks: IndexMap<i32, Block>,
    pub emitters: Vec<Emitter>,
}

#[derive(Clone, Copy)]
pub struct Col {
    pub x: i32,
    pub z: i32,
    pub top: i32,
    pub bottom: i32,
    pub d: f64,
    pub cx: i32,
    pub cz: i32,
    pub surface: Option<&'static str>,
    pub used: bool,
}

#[derive(Clone, Copy)]
pub struct Layers {
    pub top: &'static str,
    pub sub: &'static str,
    pub core: &'static str,
    pub sub_depth: i32,
    pub deep: Option<&'static str>,
    pub deep_at: i32,
    pub speckle: Roll,
    pub deep_speckle: Roll,
    pub patches: Roll,
    pub strata: Option<&'static [&'static str]>,
}

pub fn round_half_up(v: f64) -> f64 {
    (v + 0.5).floor()
}

impl World {
    fn key(x: i32, y: i32, z: i32) -> i32 {
        ((x + OFF) * 256 + (y + OFF)) * 256 + (z + OFF)
    }

    pub fn set(&mut self, x: i32, y: i32, z: i32, ty: &'static str) {
        self.blocks.insert(Self::key(x, y, z), Block { x, y, z, ty });
    }

    pub fn get(&self, x: i32, y: i32, z: i32) -> Option<&'static str> {
        self.blocks.get(&Self::key(x, y, z)).map(|b| b.ty)
    }

    pub fn is(&self, x: i32, y: i32, z: i32, ty: &str) -> bool {
        self.get(x, y, z) == Some(ty)
    }

    pub fn del(&mut self, x: i32, y: i32, z: i32) {
        self.blocks.shift_remove(&Self::key(x, y, z));
    }

    pub fn fill(&mut self, x: i32, y: i32, z: i32, ty: &'static str) {
        if self.get(x, y, z).is_none() {
            self.set(x, y, z, ty);
        }
    }
}

pub fn square(r: i32) -> Vec<(i32, i32)> {
    let mut ret = Vec::new();
    for dx in -r..=r {
        for dz in -r..=r {
            ret.push((dx, dz));
        }
    }

    ret
}

pub fn roll(list: Roll, rand: &mut Rng) -> Option<&'static str> {
    let mut r = rand.next();
    for (ty, chance) in list {
        r -= chance;
        if r < 0.0 {
            return Some(ty);
        }
    }

    None
}

pub fn pick<T: Copy>(list: &[T], rand: &mut Rng) -> T {
    list[rand.below(list.len())]
}

pub fn shuffle<T>(list: Vec<T>, rand: &mut Rng) -> Vec<T> {
    let mut keyed: Vec<(f64, T)> = list.into_iter().map(|v| (rand.next(), v)).collect();
    keyed.sort_by(|a, b| a.0.total_cmp(&b.0));

    keyed.into_iter().map(|p| p.1).collect()
}

struct Shape {
    r: f64,
    hills: f64,
    waves: [f64; 3],
}

fn column(x: i32, z: i32, shape: &Shape, rand: &mut Rng) -> Option<(i32, i32, f64)> {
    let (fx, fz) = (x as f64, z as f64);
    let d = fx.hypot(fz) / shape.r + (rand.next() - 0.5) * 0.2;
    if d > 0.95 {
        return None;
    }

    let w = shape.waves;
    let hill = (fx * 0.5 + w[0]).sin() * (fz * 0.45 + w[1]).cos() + ((fx + fz) * 0.28 + w[2]).sin() * 0.7;
    let top = round_half_up(hill * shape.hills + (1.0 - d) * 1.5) as i32;
    let bottom = -round_half_up(2.0 + (1.0 - d).powf(1.5) * shape.r * 1.3 + rand.next() * 2.5) as i32;

    Some((top, bottom, d))
}

fn core_at(y: i32, layers: &Layers, rand: &mut Rng) -> &'static str {
    if let Some(strata) = layers.strata {
        return strata[y.rem_euclid(strata.len() as i32) as usize];
    }

    let deep = layers.deep.is_some() && y < layers.deep_at;
    let list = match deep {
        true => layers.deep_speckle,
        false => layers.speckle,
    };
    let ore = roll(list, rand);
    let base = match deep {
        true => layers.deep.unwrap_or(layers.core),
        false => layers.core,
    };

    ore.unwrap_or(base)
}

fn layer_at(depth: i32, y: i32, layers: &Layers, rand: &mut Rng) -> &'static str {
    if depth == 0 {
        return roll(layers.patches, rand).unwrap_or(layers.top);
    }

    let extra = match rand.next() < 0.4 {
        true => 1,
        false => 0,
    };
    if depth < layers.sub_depth + extra {
        return layers.sub;
    }

    core_at(y, layers, rand)
}

pub fn island(w: &mut World, rand: &mut Rng, at: [i32; 3], r: i32, hills: f64, layers: &Layers) -> Vec<Col> {
    let waves = [rand.next(), rand.next(), rand.next()].map(|v| v * std::f64::consts::PI * 2.0);
    let shape = Shape { r: r as f64, hills, waves };
    let mut cols = Vec::new();

    for (x, z) in square(r) {
        if let Some((top, bottom, d)) = column(x, z, &shape, rand) {
            cols.push(Col { x: x + at[0], z: z + at[2], top: top + at[1], bottom: bottom + at[1], d, cx: at[0], cz: at[2], surface: None, used: false });
        }
    }

    for col in cols.iter_mut() {
        for y in col.bottom..=col.top {
            let ty = layer_at(col.top - y, y, layers, rand);
            w.set(col.x, y, col.z, ty);
        }

        col.surface = w.get(col.x, col.top, col.z);
    }

    cols
}

pub fn dangle(w: &mut World, cols: &[Col], rand: &mut Rng, types: Roll, max: i32) {
    for col in cols {
        let ty = roll(types, rand);
        let len = 1 + (rand.next() * max as f64).floor() as i32;
        let ty = match ty {
            Some(t) => t,
            None => continue,
        };

        for i in 1..=len {
            w.fill(col.x, col.bottom - i, col.z, ty);
        }
    }
}

pub fn drape(w: &mut World, rand: &mut Rng, from: &str, ty: &'static str, chance: f64, max: i32) {
    let anchors: Vec<Block> = w.blocks.values().filter(|b| b.ty == from && w.get(b.x, b.y - 1, b.z).is_none()).copied().collect();

    for b in anchors {
        let len = 1 + (rand.next() * max as f64).floor() as i32;
        let mut i = 1;
        while rand.next() < chance && i <= len {
            w.fill(b.x, b.y - i, b.z, ty);
            i += 1;
        }
    }
}

pub fn spread(cols: &[Col], rand: &mut Rng, test: fn(&Col) -> bool, count: usize, gap: f64) -> Vec<usize> {
    let ids: Vec<usize> = (0..cols.len()).filter(|i| test(&cols[*i])).collect();
    let pool = shuffle(ids, rand);
    let mut picked: Vec<usize> = Vec::new();

    for i in pool {
        let c = &cols[i];
        let crowded = picked.iter().any(|p| ((cols[*p].x - c.x) as f64).hypot((cols[*p].z - c.z) as f64) < gap);
        if picked.len() < count && !crowded {
            picked.push(i);
        }
    }

    picked
}

pub fn pond(w: &mut World, cols: &mut [Col], rand: &mut Rng, liquid: &'static str, bed: &'static str, radius: f64) {
    let spots: Vec<usize> = (0..cols.len()).filter(|i| cols[*i].d < 0.45 && !cols[*i].used).collect();
    if spots.is_empty() {
        return;
    }

    let center = cols[pick(&spots, rand)];
    let near: Vec<usize> = (0..cols.len())
        .filter(|i| ((cols[*i].x - center.x) as f64).hypot((cols[*i].z - center.z) as f64) < radius)
        .collect();
    let level = near.iter().map(|i| cols[*i].top).min().unwrap_or(0) - 1;

    for i in near {
        let col = &mut cols[i];
        for y in level..=col.top + 1 {
            w.del(col.x, y, col.z);
        }

        w.set(col.x, level, col.z, liquid);
        w.set(col.x, level - 1, col.z, bed);
        col.used = true;
        col.top = level;
    }
}

fn outward(col: &Col) -> (i32, i32) {
    let dx = col.x - col.cx;
    let dz = col.z - col.cz;
    if dx.abs() > dz.abs() {
        return (dx.signum(), 0);
    }

    match dz.signum() {
        0 => (0, 1),
        s => (0, s),
    }
}

pub fn cascade(w: &mut World, cols: &mut [Col], rand: &mut Rng, source: &'static str, fall: &'static str, drop: i32) {
    let ids: Vec<usize> = (0..cols.len()).filter(|i| cols[*i].d > 0.7 && !cols[*i].used).collect();
    let edges = shuffle(ids, rand);

    for i in edges {
        let col = &mut cols[i];
        let (sx, sz) = outward(col);
        let fx = col.x + sx;
        let fz = col.z + sz;
        let blocked = w.get(fx, col.top, fz).is_some() || w.get(fx, col.top - 1, fz).is_some();
        if blocked {
            continue;
        }

        w.set(col.x, col.top, col.z, source);
        let mut y = col.top;
        while y > col.bottom - drop {
            w.set(fx, y, fz, fall);
            y -= 1;
        }

        col.used = true;
        return;
    }
}

pub fn scatter(w: &mut World, cols: &[Col], rand: &mut Rng, plants: Roll) {
    for col in cols {
        let free = !col.used && w.get(col.x, col.top + 1, col.z).is_none();
        let hit = roll(plants, rand);
        let fits = free && col.surface == w.get(col.x, col.top, col.z);
        if let (true, Some(p)) = (fits, hit) {
            w.set(col.x, col.top + 1, col.z, p);
        }
    }
}
