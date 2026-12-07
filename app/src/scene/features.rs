use super::world::{Col, Emitter, World, round_half_up, square};
use crate::pixel::Rng;

type Ty = &'static str;

fn column(w: &mut World, x: i32, y: i32, z: i32, height: i32, ty: Ty) -> i32 {
    for i in 1..=height {
        w.set(x, y + i, z, ty);
    }

    y + height
}

fn disc(w: &mut World, rand: &mut Rng, c: [i32; 3], r: i32, ty: impl Fn(&mut Rng) -> Ty, test: impl Fn(i32, i32, &mut Rng) -> bool) {
    for (dx, dz) in square(r) {
        if test(dx, dz, rand) {
            let t = ty(rand);
            w.fill(c[0] + dx, c[1], c[2] + dz, t);
        }
    }
}

fn plain(ty: Ty) -> impl Fn(&mut Rng) -> Ty {
    move |_| ty
}

fn all(_: i32, _: i32, _: &mut Rng) -> bool {
    true
}

fn plus(dx: i32, dz: i32, _: &mut Rng) -> bool {
    dx == 0 || dz == 0
}

fn hyp(dx: i32, dz: i32) -> f64 {
    (dx as f64).hypot(dz as f64)
}

fn upto(rand: &mut Rng, n: f64) -> i32 {
    (rand.next() * n).floor() as i32
}

fn coin(rand: &mut Rng) -> i32 {
    match rand.next() < 0.5 {
        true => 1,
        false => -1,
    }
}

fn ragged_corner(r: i32) -> impl Fn(i32, i32, &mut Rng) -> bool {
    move |dx, dz, rand| !(dx.abs() == r && dz.abs() == r && rand.next() < 0.6)
}

fn tree(w: &mut World, col: &Col, rand: &mut Rng, log: Ty, leaves: Ty, extra: i32) {
    let height = 4 + upto(rand, 2.0) + extra;
    let top = column(w, col.x, col.top, col.z, height, log);

    disc(w, rand, [col.x, top - 2, col.z], 2, plain(leaves), ragged_corner(2));
    disc(w, rand, [col.x, top - 1, col.z], 2, plain(leaves), ragged_corner(2));
    disc(w, rand, [col.x, top, col.z], 1, plain(leaves), ragged_corner(1));
    disc(w, rand, [col.x, top + 1, col.z], 1, plain(leaves), plus);
}

pub fn oak(w: &mut World, col: &Col, rand: &mut Rng) {
    tree(w, col, rand, "oak_log", "oak_leaves", 0);
}

pub fn birch(w: &mut World, col: &Col, rand: &mut Rng) {
    tree(w, col, rand, "birch_log", "birch_leaves", 1);
}

const SPRUCE_RINGS: [i32; 8] = [0, 1, 1, 2, 1, 2, 3, 2];

pub fn spruce(w: &mut World, col: &Col, rand: &mut Rng) {
    let height = 6 + upto(rand, 3.0);
    let top = column(w, col.x, col.top, col.z, height, "spruce_log");
    w.set(col.x, top + 1, col.z, "spruce_leaves");

    let rings = (SPRUCE_RINGS.len() as i32).min(height - 1);
    for i in 0..rings {
        let r = SPRUCE_RINGS[i as usize];
        let reach = match r > 1 {
            true => r,
            false => r + 1,
        };
        disc(w, rand, [col.x, top - i, col.z], r, plain("spruce_leaves"), move |dx, dz, _| dx.abs() + dz.abs() <= reach);
    }
}

fn droop(w: &mut World, x: i32, y: i32, z: i32, rand: &mut Rng) {
    let len = match rand.next() < 0.5 {
        true => 1,
        false => 2,
    };
    for i in 1..=len {
        w.fill(x, y - i, z, "cherry_leaves");
    }
}

pub fn cherry(w: &mut World, col: &Col, rand: &mut Rng) {
    let trunk = 4 + upto(rand, 2.0);
    let top = column(w, col.x, col.top, col.z, trunk, "cherry_log");
    let dir = coin(rand);
    w.set(col.x + dir, top + 1, col.z, "cherry_log");
    w.set(col.x + dir * 2, top + 2, col.z, "cherry_log");

    let cx = col.x + dir;
    let cy = top + 2;
    for dy in -1..=1 {
        let r = match dy {
            1 => 2,
            _ => 3,
        };
        let reach = r as f64 + 0.4;
        disc(w, rand, [cx, cy + dy, col.z], r, plain("cherry_leaves"), move |dx, dz, rand| hyp(dx, dz) <= reach - rand.next() * 0.5);
    }

    for (dx, dz) in square(3) {
        let edge = hyp(dx, dz) > 2.2 && w.is(cx + dx, cy - 1, col.z + dz, "cherry_leaves");
        if edge && rand.next() < 0.4 {
            droop(w, cx + dx, cy - 1, col.z + dz, rand);
        }
    }
}

fn fungus(w: &mut World, col: &Col, rand: &mut Rng, stem: Ty, wart: Ty) {
    let height = 5 + upto(rand, 3.0);
    let top = column(w, col.x, col.top, col.z, height, stem);
    let cap = move |rand: &mut Rng| match rand.next() < 0.12 {
        true => "shroomlight",
        false => wart,
    };

    for dy in -2..=1 {
        let r = match dy {
            1 => 1,
            d if d < 0 => 3,
            _ => 2,
        };
        let shell = move |dx: i32, dz: i32, _: &mut Rng| {
            let inside = dx.abs() < r && dz.abs() < r && dy < 0;

            !inside && !(dx.abs() == r && dz.abs() == r)
        };

        disc(w, rand, [col.x, top + dy, col.z], r, cap, shell);
    }

    for _ in 0..6 {
        let x = col.x + round_half_up((rand.next() - 0.5) * 6.0) as i32;
        let z = col.z + round_half_up((rand.next() - 0.5) * 6.0) as i32;
        if w.is(x, top - 2, z, wart) {
            w.fill(x, top - 3, z, wart);
        }
    }
}

pub fn crimson(w: &mut World, col: &Col, rand: &mut Rng) {
    fungus(w, col, rand, "crimson_stem", "nether_wart_block");
}

pub fn warped(w: &mut World, col: &Col, rand: &mut Rng) {
    fungus(w, col, rand, "warped_stem", "warped_wart_block");
}

pub fn red_mushroom(w: &mut World, col: &Col, rand: &mut Rng) {
    let height = 4 + upto(rand, 2.0);
    let top = column(w, col.x, col.top, col.z, height, "mushroom_stem");
    disc(w, rand, [col.x, top + 1, col.z], 1, plain("red_mushroom_block"), all);

    for dy in -2..=0 {
        disc(w, rand, [col.x, top + dy, col.z], 2, plain("red_mushroom_block"), |dx, dz, _| {
            let ring = dx.abs() == 2 || dz.abs() == 2;

            ring && !(dx.abs() == 2 && dz.abs() == 2)
        });
    }
}

pub fn brown_mushroom(w: &mut World, col: &Col, rand: &mut Rng) {
    let height = 4 + upto(rand, 2.0);
    let top = column(w, col.x, col.top, col.z, height, "mushroom_stem");
    disc(w, rand, [col.x, top + 1, col.z], 3, plain("brown_mushroom_block"), |dx, dz, _| !(dx.abs() == 3 && dz.abs() == 3));
}

pub fn cactus(w: &mut World, col: &Col, rand: &mut Rng) {
    let height = 1 + upto(rand, 3.0);
    column(w, col.x, col.top, col.z, height, "cactus");
}

const DIRS: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

fn chorus_arm(w: &mut World, pos: [i32; 3], rand: &mut Rng, depth: i32) {
    let [x, y, z] = pos;
    let height = 1 + upto(rand, 3.0);
    let top = column(w, x, y, z, height, "chorus_plant");
    let branch = depth < 2 && rand.next() < 0.75;
    if !branch {
        w.set(x, top + 1, z, "chorus_flower");
        return;
    }

    let mut dirs: Vec<(i32, i32)> = DIRS.iter().copied().filter(|_| rand.next() < 0.5).collect();
    if dirs.is_empty() {
        dirs.push((1, 0));
    }

    for (dx, dz) in dirs {
        w.fill(x + dx, top, z + dz, "chorus_plant");
        chorus_arm(w, [x + dx, top, z + dz], rand, depth + 1);
    }
}

pub fn chorus(w: &mut World, col: &Col, rand: &mut Rng) {
    chorus_arm(w, [col.x, col.top, col.z], rand, 0);
}

pub fn pillar(w: &mut World, col: &Col, rand: &mut Rng) {
    let height = 4 + upto(rand, 3.0);
    for (dx, dz) in square(1) {
        column(w, col.x + dx, col.top - 3, col.z + dz, height + 3, "obsidian");
    }

    let top = col.top + height;
    w.set(col.x, top + 1, col.z, "bedrock");
    w.set(col.x, top + 2, col.z, "fire");
    w.set(col.x, top + 3, col.z, "end_crystal");
}

fn flatten(w: &mut World, col: &Col, r: i32, ground: Ty) {
    for (dx, dz) in square(r) {
        let x = col.x + dx;
        let z = col.z + dz;
        for y in col.top + 1..=col.top + 3 {
            w.del(x, y, z);
        }

        column(w, x, col.top - 4, z, 4, ground);
    }
}

fn fire_pit(w: &mut World, col: &Col, soul: bool) {
    let ty = match soul {
        true => "soul_campfire",
        false => "campfire",
    };
    w.set(col.x, col.top + 1, col.z, ty);
    w.emitters.push(Emitter { at: [col.x as f64 + 0.5, col.top as f64 + 1.6, col.z as f64 + 0.5], soul });
}

pub fn campfire(w: &mut World, col: &Col, _: &mut Rng) {
    fire_pit(w, col, false);
}

pub fn soul_campfire(w: &mut World, col: &Col, _: &mut Rng) {
    fire_pit(w, col, true);
}

fn lamp_post(w: &mut World, col: &Col, rand: &mut Rng, post: Ty, lamp: Ty) {
    let height = 2 + upto(rand, 2.0);
    let top = column(w, col.x, col.top, col.z, height, post);
    w.set(col.x, top + 1, col.z, lamp);
}

pub fn lantern_post(w: &mut World, col: &Col, rand: &mut Rng) {
    lamp_post(w, col, rand, "post", "lantern");
}

pub fn soul_post(w: &mut World, col: &Col, rand: &mut Rng) {
    lamp_post(w, col, rand, "deepslate_post", "soul_lantern");
}

pub fn warped_post(w: &mut World, col: &Col, rand: &mut Rng) {
    lamp_post(w, col, rand, "warped_stem", "shroomlight");
}

pub fn hay(w: &mut World, col: &Col, rand: &mut Rng) {
    w.set(col.x, col.top + 1, col.z, "hay");
    w.fill(col.x + 1, col.top + 1, col.z, "hay");
    if rand.next() < 0.6 {
        w.set(col.x, col.top + 2, col.z, "hay");
    }
}

pub fn well(w: &mut World, col: &Col, rand: &mut Rng) {
    flatten(w, col, 2, "sandstone");
    disc(w, rand, [col.x, col.top + 1, col.z], 2, plain("sandstone"), |dx, dz, _| dx.abs() == 2 || dz.abs() == 2);
    w.set(col.x, col.top + 1, col.z, "water");
    disc(w, rand, [col.x, col.top + 1, col.z], 1, plain("sandstone"), |dx, dz, _| dx != 0 || dz != 0);

    for (dx, dz) in [(-1, -1), (1, -1), (-1, 1), (1, 1)] {
        column(w, col.x + dx, col.top + 1, col.z + dz, 2, "sandstone");
    }

    disc(w, rand, [col.x, col.top + 4, col.z], 1, plain("sandstone"), all);
}

pub fn igloo(w: &mut World, col: &Col, rand: &mut Rng) {
    flatten(w, col, 2, "snowy");
    let ring = |r: i32| move |dx: i32, dz: i32, _: &mut Rng| dx.abs().max(dz.abs()) == r && !(dx.abs() == r && dz.abs() == r);

    disc(w, rand, [col.x, col.top + 1, col.z], 2, plain("snow"), ring(2));
    disc(w, rand, [col.x, col.top + 2, col.z], 2, plain("snow"), ring(2));
    disc(w, rand, [col.x, col.top + 3, col.z], 1, plain("snow"), all);
    w.del(col.x + 2, col.top + 1, col.z);
    w.set(col.x + 1, col.top + 1, col.z, "torch");
}

pub fn ice_spike(w: &mut World, col: &Col, rand: &mut Rng) {
    let height = 5 + upto(rand, 10.0);
    for i in 0..=height {
        let r = round_half_up(1.6 * (1.0 - i as f64 / height as f64).powf(1.4)) as i32;
        let ice = |rand: &mut Rng| match rand.next() < 0.12 {
            true => "blue_ice",
            false => "packed_ice",
        };
        disc(w, rand, [col.x, col.top + 1 + i, col.z], r, ice, move |dx, dz, _| dx.abs() + dz.abs() <= r);
    }
}

pub fn jungle_tree(w: &mut World, col: &Col, rand: &mut Rng) {
    let height = 8 + upto(rand, 4.0);
    let top = column(w, col.x, col.top, col.z, height, "jungle_log");
    for (y, r) in [(top - 1, 3), (top, 3), (top + 1, 2)] {
        let reach = r as f64 + 0.3;
        disc(w, rand, [col.x, y, col.z], r, plain("jungle_leaves"), move |dx, dz, rand| hyp(dx, dz) <= reach - rand.next() * 0.4);
    }

    let side = coin(rand);
    w.set(col.x + side, top - 4, col.z, "jungle_log");
    disc(w, rand, [col.x + side * 2, top - 4, col.z], 1, plain("jungle_leaves"), all);
    disc(w, rand, [col.x + side * 2, top - 3, col.z], 1, plain("jungle_leaves"), plus);
}

pub fn bamboo(w: &mut World, col: &Col, rand: &mut Rng) {
    let height = 5 + upto(rand, 5.0);
    let top = column(w, col.x, col.top, col.z, height, "bamboo");
    w.set(col.x, top + 1, col.z, "bamboo_leaves");
}

pub fn ruin(w: &mut World, col: &Col, rand: &mut Rng) {
    let along = match rand.next() < 0.5 {
        true => (1, 0),
        false => (0, 1),
    };
    for i in -2..=2 {
        let height = 1 + upto(rand, 3.0);
        for y in 1..=height {
            let block = match rand.next() < 0.55 {
                true => "mossy_cobblestone",
                false => "cobblestone",
            };
            w.fill(col.x + along.0 * i, col.top + y, col.z + along.1 * i, block);
        }
    }
}

pub fn mineshaft(w: &mut World, col: &Col, _: &mut Rng) {
    flatten(w, col, 1, "red_sand");
    column(w, col.x - 1, col.top, col.z, 3, "oak_log");
    column(w, col.x + 1, col.top, col.z, 3, "oak_log");
    for dx in -1..=1 {
        w.set(col.x + dx, col.top + 4, col.z, "oak_planks");
    }

    w.set(col.x, col.top + 5, col.z, "lantern");
}

fn ragged_disc(w: &mut World, rand: &mut Rng, c: [i32; 3], r: i32, ty: Ty, reach: f64, noise: f64, off: f64) {
    disc(w, rand, c, r, plain(ty), move |dx, dz, rand| (dx as f64 - off).hypot(dz as f64 - off) <= reach - rand.next() * noise);
}

pub fn mangrove_tree(w: &mut World, col: &Col, rand: &mut Rng) {
    for (dx, dz) in DIRS_ROOTS {
        let height = 1 + upto(rand, 2.0);
        column(w, col.x + dx, col.top, col.z + dz, height, "mangrove_roots");
    }

    let height = 6 + upto(rand, 2.0);
    let top = column(w, col.x, col.top, col.z, height, "mangrove_log");

    ragged_disc(w, rand, [col.x, top - 1, col.z], 3, "mangrove_leaves", 3.4, 0.6, 0.0);
    ragged_disc(w, rand, [col.x, top, col.z], 3, "mangrove_leaves", 3.0, 0.6, 0.0);
    ragged_disc(w, rand, [col.x, top + 1, col.z], 2, "mangrove_leaves", 2.0, 0.6, 0.0);
}

const DIRS_ROOTS: [(i32, i32); 4] = [(-1, 0), (1, 0), (0, -1), (0, 1)];

pub fn azalea(w: &mut World, col: &Col, rand: &mut Rng) {
    w.set(col.x, col.top, col.z, "rooted_dirt");
    let height = 3 + upto(rand, 2.0);
    let top = column(w, col.x, col.top, col.z, height, "oak_log");
    let leaf = |rand: &mut Rng| match rand.next() < 0.4 {
        true => "flowering_azalea_leaves",
        false => "azalea_leaves",
    };

    disc(w, rand, [col.x, top, col.z], 2, leaf, |dx, dz, rand| hyp(dx, dz) <= 2.4 - rand.next() * 0.5);
    disc(w, rand, [col.x, top + 1, col.z], 2, leaf, |dx, dz, rand| hyp(dx, dz) <= 1.8 - rand.next() * 0.4);
    disc(w, rand, [col.x, top - 1, col.z], 1, leaf, |_, _, rand| rand.next() < 0.6);
}

pub fn pale_oak(w: &mut World, col: &Col, rand: &mut Rng) {
    let height = 6 + upto(rand, 2.0);
    let mut top = col.top;
    for (dx, dz) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
        top = column(w, col.x + dx, col.top, col.z + dz, height, "pale_oak_log");
    }

    w.set(col.x, col.top + 3, col.z, "creaking_heart");
    ragged_disc(w, rand, [col.x, top - 1, col.z], 4, "pale_oak_leaves", 4.0, 0.6, 0.5);
    ragged_disc(w, rand, [col.x, top, col.z], 4, "pale_oak_leaves", 3.4, 0.6, 0.5);
    ragged_disc(w, rand, [col.x, top + 1, col.z], 3, "pale_oak_leaves", 2.2, 0.6, 0.5);
}

pub fn ancient_frame(w: &mut World, col: &Col, _: &mut Rng) {
    flatten(w, col, 3, "deepslate");
    for dx in -3..=3 {
        w.set(col.x + dx, col.top + 1, col.z, "deepslate_tiles");
        w.set(col.x + dx, col.top + 7, col.z, "reinforced_deepslate");
    }

    column(w, col.x - 3, col.top + 1, col.z, 5, "reinforced_deepslate");
    column(w, col.x + 3, col.top + 1, col.z, 5, "reinforced_deepslate");
    w.set(col.x - 2, col.top + 2, col.z, "sculk_sensor");
    w.set(col.x + 2, col.top + 2, col.z, "soul_fire");
}

pub fn sensor(w: &mut World, col: &Col, _: &mut Rng) {
    w.set(col.x, col.top + 1, col.z, "sculk_sensor");
}

pub fn catalyst(w: &mut World, col: &Col, _: &mut Rng) {
    w.set(col.x, col.top, col.z, "sculk_catalyst");
}

pub fn froglight(w: &mut World, col: &Col, _: &mut Rng) {
    w.set(col.x, col.top + 1, col.z, "ochre_froglight");
}

pub fn basalt_pillar(w: &mut World, col: &Col, rand: &mut Rng) {
    let height = 3 + upto(rand, 6.0);
    column(w, col.x, col.top, col.z, height, "basalt");
    if rand.next() < 0.6 {
        let height = 1 + upto(rand, 3.0);
        column(w, col.x + 1, col.top, col.z, height, "basalt");
    }
}

pub fn fossil(w: &mut World, col: &Col, _: &mut Rng) {
    for i in -2..=2 {
        w.set(col.x + i, col.top + 3, col.z, "bone_block");
        if i % 2 == 0 {
            column(w, col.x + i, col.top, col.z - 1, 2, "bone_block");
            column(w, col.x + i, col.top, col.z + 1, 2, "bone_block");
        }
    }
}

pub fn ruined_portal(w: &mut World, col: &Col, rand: &mut Rng) {
    flatten(w, col, 2, "netherrack");
    let mut frame = Vec::new();
    for i in 0..=4 {
        frame.push((-1, i));
        frame.push((2, i));
    }

    frame.extend([(0, 0), (1, 0), (0, 4), (1, 4)]);
    for (dx, dy) in frame {
        let block = match rand.next() < 0.3 {
            true => "crying_obsidian",
            false => "obsidian",
        };
        if rand.next() > 0.15 {
            w.set(col.x + dx, col.top + 1 + dy, col.z, block);
        }
    }
}

fn tower_wall(w: &mut World, col: &Col, dx: i32, dz: i32, height: i32) {
    let corner = dx != 0 && dz != 0;
    if dx == 0 && dz == 0 {
        return;
    }

    for y in 1..=height {
        let block = match (corner, y == 3) {
            (true, _) => "purpur_pillar",
            (false, true) => "end_stone_bricks",
            _ => "purpur",
        };
        w.set(col.x + dx, col.top + y, col.z + dz, block);
    }
}

pub fn end_tower(w: &mut World, col: &Col, rand: &mut Rng) {
    flatten(w, col, 1, "end_stone");
    let height = 5 + upto(rand, 3.0);
    for (dx, dz) in square(1) {
        tower_wall(w, col, dx, dz, height);
    }

    let roof = col.top + height + 1;
    disc(w, rand, [col.x, roof, col.z], 2, plain("purpur"), |dx, dz, _| !(dx.abs() == 2 && dz.abs() == 2));
    for (dx, dz) in [(-2, -1), (2, 1), (-1, 2), (1, -2)] {
        w.set(col.x + dx, roof + 1, col.z + dz, "end_rod");
    }
}
