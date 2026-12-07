pub const CLOUD_STRIDE: usize = 8;
pub const SPAN: i32 = 30;

const THICK: f64 = 0.5;

pub struct Layer {
    pub height: f64,
    pub scale: f64,
    pub drift: f64,
    pub alpha: f64,
    pub seed: f64,
}

pub const LAYERS: [Layer; 2] = [
    Layer { height: 46.0, scale: 6.0, drift: 0.9, alpha: 0.5, seed: 0.0 },
    Layer { height: -52.0, scale: 5.0, drift: 0.6, alpha: 0.55, seed: 71.0 },
];

fn hash2(x: f64, y: f64) -> f64 {
    let v = (x * 127.1 + y * 311.7).sin() * 43758.5453;

    v - v.floor()
}

fn noise(x: f64, y: f64) -> f64 {
    let (ix, iy) = (x.floor(), y.floor());
    let (fx, fy) = (x - ix, y - iy);
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let a = hash2(ix, iy) + (hash2(ix + 1.0, iy) - hash2(ix, iy)) * sx;
    let b = hash2(ix, iy + 1.0) + (hash2(ix + 1.0, iy + 1.0) - hash2(ix, iy + 1.0)) * sx;

    a + (b - a) * sy
}

fn filled(seed: f64, x: i32, z: i32) -> bool {
    let wrapped = (x + SPAN).rem_euclid(SPAN * 2) - SPAN;
    let (cx, cz) = (wrapped as f64 + seed, z as f64 + seed * 0.37);
    let n = noise(cx * 0.21, cz * 0.21) * 0.7 + noise(cx * 0.53, cz * 0.53) * 0.3;

    n >= 0.56
}

const FACES: [([f64; 3], [[f64; 3]; 4]); 6] = [
    ([0.0, 1.0, 0.0], [[-0.5, 1.0, -0.5], [-0.5, 1.0, 0.5], [0.5, 1.0, 0.5], [0.5, 1.0, -0.5]]),
    ([0.0, -1.0, 0.0], [[-0.5, 0.0, -0.5], [0.5, 0.0, -0.5], [0.5, 0.0, 0.5], [-0.5, 0.0, 0.5]]),
    ([1.0, 0.0, 0.0], [[0.5, 0.0, -0.5], [0.5, 1.0, -0.5], [0.5, 1.0, 0.5], [0.5, 0.0, 0.5]]),
    ([-1.0, 0.0, 0.0], [[-0.5, 0.0, -0.5], [-0.5, 0.0, 0.5], [-0.5, 1.0, 0.5], [-0.5, 1.0, -0.5]]),
    ([0.0, 0.0, 1.0], [[-0.5, 0.0, 0.5], [0.5, 0.0, 0.5], [0.5, 1.0, 0.5], [-0.5, 1.0, 0.5]]),
    ([0.0, 0.0, -1.0], [[-0.5, 0.0, -0.5], [-0.5, 1.0, -0.5], [0.5, 1.0, -0.5], [0.5, 0.0, -0.5]]),
];

fn open_side(seed: f64, x: i32, z: i32, normal: [f64; 3]) -> bool {
    if normal[1] != 0.0 {
        return true;
    }

    !filled(seed, x + normal[0] as i32, z + normal[2] as i32)
}

fn emit_cell(buf: &mut Vec<f32>, seed: f64, x: i32, z: i32) {
    for (normal, corners) in FACES.iter().filter(|(n, _)| open_side(seed, x, z, *n)) {
        for i in [0, 1, 2, 0, 2, 3] {
            let c = corners[i];
            let vals = [c[0], c[1] * THICK, c[2], x as f64, z as f64, normal[0], normal[1], normal[2]];
            buf.extend(vals.iter().map(|v| *v as f32));
        }
    }
}

pub fn mesh(layer: &Layer) -> Vec<f32> {
    let cells = (-SPAN..SPAN).flat_map(|x| (-SPAN..SPAN).map(move |z| (x, z)));
    let mut buf = Vec::new();

    for (x, z) in cells.filter(|(x, z)| filled(layer.seed, *x, *z)) {
        emit_cell(&mut buf, layer.seed, x, z);
    }

    buf
}
