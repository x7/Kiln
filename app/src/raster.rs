use crate::kit;

pub const LOGO: &[u8] = include_bytes!("../assets/logo.png");

const ICON_STROKE: f32 = 1.7;

pub struct Raster {
    pub w: u32,
    pub h: u32,
    pub bpp: u8,
    pub data: Vec<u8>,
}

impl Raster {
    pub fn encode(&self) -> String {
        let hex: String = self.data.iter().map(|b| format!("{b:02x}")).collect();

        format!("ok\t{}\t{}\t{}\t{hex}", self.w, self.h, self.bpp)
    }
}

pub fn icon(name: &str, px: u32) -> Raster {
    let img = kit::rasterize(name, px.max(1), ICON_STROKE);
    let data = img.pixels.iter().map(|c| c.a()).collect();

    Raster { w: img.size[0] as u32, h: img.size[1] as u32, bpp: 1, data }
}

pub fn logo(px: u32) -> Option<Raster> {
    let img = image::load_from_memory(LOGO).ok()?;
    let small = img.resize_exact(px.max(1), px.max(1), image::imageops::FilterType::Lanczos3).into_rgba8();

    Some(Raster { w: small.width(), h: small.height(), bpp: 4, data: small.into_raw() })
}
