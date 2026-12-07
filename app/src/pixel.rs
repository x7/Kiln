pub struct Rng(u32);

impl Rng {
    pub fn new(seed: &str) -> Self {
        Rng(hash(seed))
    }

    pub fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6d2b79f5);
        let mut t = self.0;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));

        (t ^ (t >> 14)) as f64 / 4294967296.0
    }

    pub fn below(&mut self, n: usize) -> usize {
        ((self.next() * n as f64).floor() as usize).min(n.saturating_sub(1))
    }
}

pub fn hash(s: &str) -> u32 {
    let mut x: u32 = 2166136261;
    for unit in s.encode_utf16() {
        x = (x ^ unit as u32).wrapping_mul(16777619);
    }

    x
}

fn shade(c: [f64; 3], amt: f64) -> [u8; 3] {
    c.map(|v| (v + amt).round().clamp(0.0, 255.0) as u8)
}

pub fn hsl(h: f64, s: f64, l: f64) -> [u8; 3] {
    let a = s * l.min(1.0 - l);
    let f = |n: f64| {
        let k = (n + h / 30.0) % 12.0;

        l - a * (k - 3.0).min(9.0 - k).min(1.0).max(-1.0)
    };

    [f(0.0), f(8.0), f(4.0)].map(|v| (v * 255.0).round() as u8)
}

const SKIN: [[f64; 3]; 5] = [[247.0, 205.0, 170.0], [224.0, 172.0, 132.0], [190.0, 130.0, 94.0], [141.0, 92.0, 64.0], [96.0, 62.0, 44.0]];
const HAIR: [[f64; 3]; 6] = [
    [40.0, 28.0, 22.0],
    [92.0, 56.0, 30.0],
    [200.0, 150.0, 80.0],
    [160.0, 60.0, 40.0],
    [30.0, 30.0, 36.0],
    [230.0, 220.0, 200.0],
];

fn face_px(y: usize, x: usize, rand: &mut Rng, skin: [f64; 3], hair: [f64; 3]) -> [u8; 3] {
    if y < 2 {
        return shade(hair, rand.next() * 16.0 - 8.0);
    }

    if y == 2 && (x == 0 || x == 7) {
        return shade(hair, -6.0);
    }

    shade(skin, rand.next() * 10.0 - 5.0)
}

pub fn avatar(name: &str) -> egui::ColorImage {
    let mut px = vec![255u8; 8 * 8 * 4];
    let mut rand = Rng::new(&format!("avatar-{name}"));
    let skin = SKIN[rand.below(SKIN.len())];
    let hair = HAIR[rand.below(HAIR.len())];
    let mut put = |x: usize, y: usize, c: [u8; 3]| {
        let i = (y * 8 + x) * 4;
        px[i..i + 3].copy_from_slice(&c);
    };

    for y in 0..8 {
        for x in 0..8 {
            put(x, y, face_px(y, x, &mut rand, skin, hair));
        }
    }

    let eye = hsl((rand.next() * 360.0).floor(), 0.5, 0.45);
    put(1, 4, [255, 255, 255]);
    put(2, 4, eye);
    put(5, 4, eye);
    put(6, 4, [255, 255, 255]);
    put(3, 6, shade(skin, -45.0));
    put(4, 6, shade(skin, -45.0));

    egui::ColorImage::from_rgba_unmultiplied([8, 8], &px)
}

const FRONT: [u32; 4] = [8, 8, 40, 8];

fn region(img: &image::RgbaImage, at: [u32; 4]) -> egui::ColorImage {
    let px: Vec<u8> = (0..8u32)
        .flat_map(|y| (0..8u32).map(move |x| (x, y)))
        .flat_map(|(x, y)| {
            let base = img.get_pixel(at[0] + x, at[1] + y).0;
            let hat = img.get_pixel(at[2] + x, at[3] + y).0;
            let top = match hat[3] > 0 {
                true => hat,
                false => base,
            };

            [top[0], top[1], top[2], 255]
        })
        .collect();

    egui::ColorImage::from_rgba_unmultiplied([8, 8], &px)
}

fn skin_image(path: &std::path::Path) -> Option<image::RgbaImage> {
    let img = image::open(path).ok()?.into_rgba8();

    Some(img).filter(|i| i.width() >= 64 && i.height() >= 16)
}

pub fn face_of(path: &std::path::Path, acc: &kiln_core::account::Account) -> egui::ColorImage {
    let img = match acc.skin.is_empty() {
        true => None,
        false => skin_image(path),
    };

    match img {
        Some(i) => region(&i, FRONT),
        None => avatar(&acc.name),
    }
}
