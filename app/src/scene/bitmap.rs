#[derive(Clone)]
pub struct Bitmap {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
}

impl Bitmap {
    pub fn new(w: u32, h: u32) -> Bitmap {
        Bitmap { w, h, px: vec![0; (w * h * 4) as usize] }
    }

    pub fn decode(bytes: &[u8]) -> Option<Bitmap> {
        let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Png).ok()?.into_rgba8();
        let (w, h) = img.dimensions();

        Some(Bitmap { w, h, px: img.into_raw() })
    }

    fn idx(&self, x: u32, y: u32) -> usize {
        ((y * self.w + x) * 4) as usize
    }

    pub fn get(&self, x: u32, y: u32) -> [u8; 4] {
        let i = self.idx(x, y);

        [self.px[i], self.px[i + 1], self.px[i + 2], self.px[i + 3]]
    }

    pub fn put(&mut self, x: u32, y: u32, c: [u8; 4]) {
        let i = self.idx(x, y);
        self.px[i..i + 4].copy_from_slice(&c);
    }

    pub fn draw(&mut self, src: &Bitmap, dx: i32, dy: i32) {
        for y in 0..src.h {
            let ty = dy + y as i32;
            if ty < 0 || ty >= self.h as i32 {
                continue;
            }

            let x0 = (-dx).max(0) as u32;
            let x1 = (self.w as i32 - dx).clamp(0, src.w as i32) as u32;
            for x in x0..x1 {
                self.put((dx + x as i32) as u32, ty as u32, src.get(x, y));
            }
        }
    }

    pub fn crop(&self, sx: u32, sy: u32, w: u32, h: u32) -> Bitmap {
        let mut out = Bitmap::new(w, h);
        for y in 0..h.min(self.h.saturating_sub(sy)) {
            for x in 0..w.min(self.w.saturating_sub(sx)) {
                out.put(x, y, self.get(sx + x, sy + y));
            }
        }

        out
    }

    pub fn scaled(&self, sx: u32, sy: u32, size: u32, out: u32) -> Bitmap {
        let mut ret = Bitmap::new(out, out);
        let step = size as f64 / out as f64;
        let pick = |i: u32, from: u32| from + ((i as f64 + 0.5) * step).floor() as u32;
        let cells = (0..out).flat_map(|y| (0..out).map(move |x| (x, y)));
        for (x, y) in cells {
            let (px, py) = (pick(x, sx), pick(y, sy));
            if px < self.w && py < self.h {
                ret.put(x, y, self.get(px, py));
            }
        }

        ret
    }
}

pub fn hex(color: &str) -> [u8; 3] {
    let n = u32::from_str_radix(color.trim_start_matches('#'), 16).unwrap_or(0);

    [(n >> 16) as u8, (n >> 8) as u8, n as u8]
}
