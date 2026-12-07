use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use egui::epaint::{CornerRadius, Shadow};
use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{Color32, CursorIcon, FontFamily, FontId, Galley, Id, Mesh, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, Vec2, pos2, vec2};

pub const BG: Color32 = Color32::from_rgb(0x12, 0x11, 0x10);
pub const SURFACE: Color32 = Color32::from_rgb(0x18, 0x17, 0x16);
pub const SURFACE_2: Color32 = Color32::from_rgb(0x1f, 0x1d, 0x1c);
pub const SURFACE_3: Color32 = Color32::from_rgb(0x28, 0x25, 0x23);
pub const LINE: Color32 = Color32::from_rgb(0x2a, 0x27, 0x25);
pub const LINE_2: Color32 = Color32::from_rgb(0x36, 0x32, 0x30);
pub const TEXT: Color32 = Color32::from_rgb(0xeb, 0xe6, 0xe1);
pub const MUTED: Color32 = Color32::from_rgb(0x9b, 0x93, 0x8c);
pub const DIM: Color32 = Color32::from_rgb(0x6d, 0x66, 0x61);
pub const ACCENT: Color32 = Color32::from_rgb(0xe2, 0x67, 0x2e);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(0xec, 0x74, 0x38);
pub const OK: Color32 = Color32::from_rgb(0x6c, 0xc4, 0x89);
pub const WARN: Color32 = Color32::from_rgb(0xe3, 0xb2, 0x5a);
pub const ERR: Color32 = Color32::from_rgb(0xe5, 0x60, 0x5c);
pub const WHITE: Color32 = Color32::WHITE;

pub const R_SM: u8 = 5;
pub const R: u8 = 7;
pub const R_LG: u8 = 9;

pub const BASE: f32 = 13.5;
pub const LH: f32 = 1.45;

pub fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, (a * 255.0).round() as u8)
}

pub fn accent_soft() -> Color32 {
    rgba(226, 103, 46, 0.12)
}

pub fn accent_line() -> Color32 {
    rgba(226, 103, 46, 0.4)
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    a.lerp_to_gamma(b, t.clamp(0.0, 1.0))
}

pub fn fade(c: Color32, k: f32) -> Color32 {
    c.gamma_multiply(k)
}

#[derive(Clone, Copy)]
pub struct Style {
    pub size: f32,
    pub weight: u16,
    pub color: Color32,
    pub spacing: f32,
    pub mono: bool,
    pub lh: f32,
}

pub const fn st(size: f32, weight: u16, color: Color32) -> Style {
    Style { size, weight, color, spacing: 0.0, mono: false, lh: LH }
}

impl Style {
    pub const fn ls(self, em: f32) -> Style {
        Style { spacing: em, ..self }
    }

    pub const fn mono(self) -> Style {
        Style { mono: true, ..self }
    }

    pub const fn lh(self, lh: f32) -> Style {
        Style { lh, ..self }
    }

    pub const fn color(self, color: Color32) -> Style {
        Style { color, ..self }
    }

    pub fn line(&self) -> f32 {
        lu(self.size * self.lh)
    }

    pub fn font(&self) -> FontId {
        FontId::new(self.size, FontFamily::Name(family(self).into()))
    }
}

fn family(s: &Style) -> &'static str {
    if s.mono {
        return "mono";
    }

    match (s.weight, s.size) {
        (700, z) if z >= 30.0 => "w700o32",
        (700, z) if z >= 24.0 => "w700o26",
        (700, _) => "w700",
        (650, z) if z >= 20.0 => "w650o22",
        (650, z) if z >= 16.5 => "w650o17",
        (650, _) => "w650",
        (600, z) if z >= 15.5 => "w600o16",
        (600, _) => "w600",
        (550, _) => "w550",
        (500, _) => "w500",
        _ => "w400",
    }
}

const FONTS: &[(&str, &[u8])] = &[
    ("w400", include_bytes!("../assets/fonts/inter-400-14.ttf")),
    ("w500", include_bytes!("../assets/fonts/inter-500-14.ttf")),
    ("w550", include_bytes!("../assets/fonts/inter-550-14.ttf")),
    ("w600", include_bytes!("../assets/fonts/inter-600-14.ttf")),
    ("w650", include_bytes!("../assets/fonts/inter-650-14.ttf")),
    ("w700", include_bytes!("../assets/fonts/inter-700-14.ttf")),
    ("w600o16", include_bytes!("../assets/fonts/inter-600-16.ttf")),
    ("w650o17", include_bytes!("../assets/fonts/inter-650-17.ttf")),
    ("w650o22", include_bytes!("../assets/fonts/inter-650-22.ttf")),
    ("w700o26", include_bytes!("../assets/fonts/inter-700-26.ttf")),
    ("w700o32", include_bytes!("../assets/fonts/inter-700-32.ttf")),
    ("mono", include_bytes!("../assets/fonts/mono.ttf")),
];

pub fn install_fonts(ctx: &egui::Context) {
    let mut defs = egui::FontDefinitions::default();
    let fallback: Vec<String> = defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();

    for (name, bytes) in FONTS {
        defs.font_data.insert(name.to_string(), Arc::new(egui::FontData::from_static(bytes)));
        let mut chain = vec![name.to_string()];
        chain.extend(fallback.iter().cloned());
        defs.families.insert(FontFamily::Name((*name).into()), chain);
    }

    defs.families.get_mut(&FontFamily::Proportional).map(|f| f.insert(0, "w400".to_string()));
    defs.families.get_mut(&FontFamily::Monospace).map(|f| f.insert(0, "mono".to_string()));
    ctx.set_fonts(defs);
}

fn job(text: &str, s: &Style, wrap: f32, rows: usize) -> LayoutJob {
    let mut job = LayoutJob::default();
    let format = TextFormat {
        font_id: s.font(),
        color: s.color,
        extra_letter_spacing: s.spacing * s.size,
        line_height: Some(s.line()),
        ..Default::default()
    };
    job.append(text, 0.0, format);
    job.wrap = TextWrapping { max_width: wrap, max_rows: rows, break_anywhere: rows == 1, overflow_character: Some('…') };

    job
}

pub fn galley(ctx: &egui::Context, text: &str, s: &Style) -> Arc<Galley> {
    ctx.fonts(|f| f.layout_job(job(text, s, f32::INFINITY, usize::MAX)))
}

pub fn galley_clip(ctx: &egui::Context, text: &str, s: &Style, width: f32) -> Arc<Galley> {
    ctx.fonts(|f| f.layout_job(job(text, s, width.max(1.0), 1)))
}

pub fn galley_wrap(ctx: &egui::Context, text: &str, s: &Style, width: f32) -> Arc<Galley> {
    ctx.fonts(|f| f.layout_job(job(text, s, width.max(1.0), usize::MAX)))
}

pub fn width(ctx: &egui::Context, text: &str, s: &Style) -> f32 {
    galley(ctx, text, s).size().x
}

fn metrics(s: &Style) -> (f32, f32) {
    match s.mono {
        true => (1.02, 0.3),
        false => (0.968_75, 0.241_211),
    }
}

pub fn lu(v: f32) -> f32 {
    (v * 64.0).floor() / 64.0
}

pub fn line_of(size: f32) -> f32 {
    lu(size * LH)
}

pub fn baseline(s: &Style) -> f32 {
    let (a, d) = metrics(s);
    let (ra, rd) = ((a * s.size).round(), (d * s.size).round());

    ((s.line() - ra - rd) / 2.0).floor() + ra
}

fn galley_base(s: &Style) -> f32 {
    let (a, d) = metrics(s);

    (s.size * (LH + a - d) / 2.0 * 32.0).round() / 32.0
}

fn place_y(p: &Painter, top: f32, layout: &Style, base: f32) -> f32 {
    let ppp = p.ctx().pixels_per_point();
    let snap = |v: f32| (v * ppp).round() / ppp;
    let line = layout.line();

    snap(top + base) - snap(galley_base(layout) + snap(line) - line)
}

pub fn inline_shift(parent: f32, size: f32) -> f32 {
    baseline(&st(parent, 400, TEXT)) - baseline(&st(size, 400, TEXT))
}

fn draw_rows(p: &Painter, top_left: Pos2, g: Arc<Galley>, s: &Style, base: f32) {
    for (i, row) in g.rows.iter().enumerate() {
        let txt: String = row.glyphs.iter().map(|gl| gl.chr).collect();
        let rg = galley(p.ctx(), txt.trim_end(), s);
        let y = place_y(p, top_left.y + i as f32 * s.line(), s, base);
        p.galley(pos2(top_left.x + row.pos.x, y), rg, s.color);
    }
}

pub fn draw_galley(p: &Painter, top_left: Pos2, g: Arc<Galley>, s: &Style) {
    let base = baseline(s);
    if g.rows.len() > 1 && g.job.sections.len() == 1 {
        return draw_rows(p, top_left, g, s, base);
    }

    p.galley(pos2(top_left.x, place_y(p, top_left.y, s, base)), g, s.color);
}

pub fn text(p: &Painter, top_left: Pos2, txt: &str, s: &Style) -> f32 {
    let g = galley(p.ctx(), txt, s);
    let w = g.size().x;
    draw_galley(p, top_left, g, s);

    w
}

pub fn text_mid(p: &Painter, left: f32, mid_y: f32, txt: &str, s: &Style) -> f32 {
    text(p, pos2(left, mid_y - s.line() / 2.0), txt, s)
}

pub fn text_clip(p: &Painter, top_left: Pos2, txt: &str, s: &Style, max: f32) -> f32 {
    let g = galley_clip(p.ctx(), txt, s, max);
    let w = g.size().x;
    draw_galley(p, top_left, g, s);

    w
}

pub fn text_center(p: &Painter, center: Pos2, txt: &str, s: &Style) {
    let g = galley(p.ctx(), txt, s);
    let at = pos2(center.x - g.size().x / 2.0, center.y - s.line() / 2.0);
    draw_galley(p, at, g, s);
}

pub fn text_right(p: &Painter, right: f32, top: f32, txt: &str, s: &Style) -> f32 {
    let g = galley(p.ctx(), txt, s);
    let w = g.size().x;
    draw_galley(p, pos2(right - w, top), g, s);

    w
}

const PATHS: &[(&str, &str)] = &[
    ("home", r#"<path d="M3 10.5 12 3l9 7.5"/><path d="M5 9.5V20a1 1 0 0 0 1 1h4v-6h4v6h4a1 1 0 0 0 1-1V9.5"/>"#),
    (
        "grid",
        r#"<rect x="3" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="3" width="7" height="7" rx="1.5"/><rect x="3" y="14" width="7" height="7" rx="1.5"/><rect x="14" y="14" width="7" height="7" rx="1.5"/>"#,
    ),
    ("terminal", r#"<rect x="2.5" y="4" width="19" height="16" rx="2.5"/><path d="m7 10 3 2.5L7 15"/><path d="M13 15h4"/>"#),
    (
        "sliders",
        r#"<path d="M4 6h9M17 6h3M4 12h3M11 12h9M4 18h11M19 18h1"/><circle cx="15" cy="6" r="2"/><circle cx="9" cy="12" r="2"/><circle cx="17" cy="18" r="2"/>"#,
    ),
    ("play", r#"<path d="M7 4.8v14.4a1 1 0 0 0 1.53.85l11.4-7.2a1 1 0 0 0 0-1.7L8.53 3.95A1 1 0 0 0 7 4.8z"/>"#),
    ("stop", r#"<rect x="6" y="6" width="12" height="12" rx="2.5"/>"#),
    ("folder", r#"<path d="M3 7.5A2.5 2.5 0 0 1 5.5 5H9l2 2h7.5A2.5 2.5 0 0 1 21 9.5v8a2.5 2.5 0 0 1-2.5 2.5h-13A2.5 2.5 0 0 1 3 17.5z"/>"#),
    ("trash", r#"<path d="M4 7h16M10 11v6M14 11v6M6 7l1 12a2 2 0 0 0 2 2h6a2 2 0 0 0 2-2l1-12M9 7V4h6v3"/>"#),
    ("edit", r#"<path d="M12 20h9"/><path d="M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4z"/>"#),
    ("plus", r#"<path d="M12 5v14M5 12h14"/>"#),
    ("x", r#"<path d="M18 6 6 18M6 6l12 12"/>"#),
    ("user", r#"<circle cx="12" cy="8" r="4"/><path d="M4 21a8 8 0 0 1 16 0"/>"#),
    ("check", r#"<path d="m5 12 5 5 9-10"/>"#),
    ("search", r#"<circle cx="11" cy="11" r="7"/><path d="m20 20-4-4"/>"#),
    ("down", r#"<path d="m6 9 6 6 6-6"/>"#),
    ("up", r#"<path d="m6 15 6-6 6 6"/>"#),
    ("more", r#"<circle cx="5" cy="12" r="1.6"/><circle cx="12" cy="12" r="1.6"/><circle cx="19" cy="12" r="1.6"/>"#),
    (
        "copy",
        r#"<rect x="8" y="8" width="13" height="13" rx="2"/><path d="M16 8V5a2 2 0 0 0-2-2H5a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h3"/>"#,
    ),
    ("external", r#"<path d="M14 4h6v6"/><path d="M20 4 11 13"/><path d="M19 14v4.5a1.5 1.5 0 0 1-1.5 1.5h-12A1.5 1.5 0 0 1 4 18.5v-12A1.5 1.5 0 0 1 5.5 5H10"/>"#),
    ("server", r#"<rect x="3.5" y="4" width="17" height="7" rx="2"/><rect x="3.5" y="13" width="17" height="7" rx="2"/><path d="M7.5 7.5h.01M7.5 16.5h.01"/>"#),
    ("image", r#"<rect x="3" y="4" width="18" height="16" rx="2.5"/><circle cx="9" cy="10" r="1.8"/><path d="m21 16-5-5-9 9"/>"#),
    ("cube", r#"<path d="M21 8 12 3 3 8v8l9 5 9-5z"/><path d="m3 8 9 5 9-5M12 13v8"/>"#),
    ("layers", r#"<path d="m12 3 9 5-9 5-9-5z"/><path d="m3 13 9 5 9-5"/>"#),
    ("info", r#"<circle cx="12" cy="12" r="9"/><path d="M12 11v5M12 8h.01"/>"#),
    ("alert", r#"<path d="M12 3 2 20h20z"/><path d="M12 10v4M12 17h.01"/>"#),
    ("globe", r#"<circle cx="12" cy="12" r="9"/><path d="M3 12h18"/><path d="M12 3a14 14 0 0 1 0 18a14 14 0 0 1 0-18z"/>"#),
    ("users", r#"<circle cx="9" cy="8" r="3.5"/><path d="M3 20a6 6 0 0 1 12 0"/><path d="M16 4.5a3.5 3.5 0 0 1 0 7"/><path d="M18 14.5a6 6 0 0 1 3 5.5"/>"#),
    ("person", r#"<circle cx="12" cy="4.5" r="1.8"/><path d="M5 8.5l7 1.5 7-1.5M12 10v4.5M9 21l3-6.5 3 6.5"/>"#),
    ("power", r#"<path d="M12 3v9"/><path d="M6.4 6.6a8 8 0 1 0 11.2 0"/>"#),
    ("cloud", r#"<path d="M7 18a4.5 4.5 0 0 1-.6-8.96A6 6 0 0 1 18 9.5a4.25 4.25 0 0 1-.5 8.5z"/>"#),
    ("tb-min", r#"<path d="M2 6h8"/>"#),
    ("tb-max", r#"<rect x="2.5" y="2.5" width="7" height="7" rx="1"/>"#),
    ("tb-close", r#"<path d="M3 3l6 6M9 3l-6 6"/>"#),
];

const FILLED: &[&str] = &["play", "stop", "more"];

#[derive(Clone, PartialEq, Eq, Hash)]
struct IconKey {
    name: &'static str,
    px: u32,
    stroke: u32,
}

static ICONS: Mutex<Option<HashMap<IconKey, TextureHandle>>> = Mutex::new(None);

fn svg_for(name: &str, px: u32, stroke: f32) -> String {
    let path = PATHS.iter().find(|(n, _)| *n == name).map(|(_, p)| *p).unwrap_or("");
    let view = match name.starts_with("tb-") {
        true => 12,
        false => 24,
    };
    let paint = match FILLED.contains(&name) {
        true => r##"fill="#fff" stroke="none""##.to_string(),
        false => format!(r##"fill="none" stroke="#fff" stroke-width="{stroke}" stroke-linecap="round" stroke-linejoin="round""##),
    };

    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{px}" height="{px}" viewBox="0 0 {view} {view}" {paint}>{path}</svg>"#)
}

pub fn rasterize(name: &str, px: u32, stroke: f32) -> egui::ColorImage {
    let blank = egui::ColorImage::new([px as usize, px as usize], vec![Color32::TRANSPARENT; (px * px) as usize]);
    let tree = match resvg::usvg::Tree::from_str(&svg_for(name, px, stroke), &resvg::usvg::Options::default()) {
        Ok(t) => t,
        Err(_) => return blank,
    };

    let mut pixmap = match resvg::tiny_skia::Pixmap::new(px, px) {
        Some(p) => p,
        None => return blank,
    };

    resvg::render(&tree, resvg::tiny_skia::Transform::identity(), &mut pixmap.as_mut());

    egui::ColorImage::from_rgba_premultiplied([px as usize, px as usize], pixmap.data())
}

fn icon_texture(ctx: &egui::Context, name: &'static str, px: u32, stroke: f32) -> TextureHandle {
    let key = IconKey { name, px, stroke: (stroke * 100.0) as u32 };
    let mut cache = ICONS.lock().unwrap();
    let map = cache.get_or_insert_with(HashMap::new);
    if let Some(t) = map.get(&key) {
        return t.clone();
    }

    let tex = ctx.load_texture(format!("icon-{name}-{px}-{}", key.stroke), rasterize(name, px, stroke), TextureOptions::LINEAR);
    map.insert(key, tex.clone());

    tex
}

pub fn icon_w(p: &Painter, name: &'static str, center: Pos2, size: f32, color: Color32, stroke: f32) {
    let ppp = p.ctx().pixels_per_point();
    let px = (size * ppp).round().max(1.0) as u32;
    let tex = icon_texture(p.ctx(), name, px, stroke);
    let side = px as f32 / ppp;
    let min = pos2((center.x - side / 2.0) * ppp, (center.y - side / 2.0) * ppp).round() / ppp;
    let rect = Rect::from_min_size(min, vec2(side, side));
    p.image(tex.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), color);
}

pub fn icon(p: &Painter, name: &'static str, center: Pos2, size: f32, color: Color32) {
    let stroke = match name.starts_with("tb-") {
        true => 1.3,
        false => 1.7,
    };
    icon_w(p, name, center, size, color, stroke);
}

pub fn spinner(p: &Painter, center: Pos2, size: f32, color: Color32, ring: Color32) {
    let t = p.ctx().input(|i| i.time) as f32;
    let r = size / 2.0 - 1.0;
    p.circle_stroke(center, r, Stroke::new(2.0, ring));

    let start = (t / 0.8).fract() * std::f32::consts::TAU - std::f32::consts::FRAC_PI_4 * 3.0;
    let pts: Vec<Pos2> = (0..=16)
        .map(|i| {
            let a = start + i as f32 / 16.0 * std::f32::consts::FRAC_PI_2;

            center + vec2(a.cos(), a.sin()) * r
        })
        .collect();
    p.add(Shape::line(pts, Stroke::new(2.0, color)));
    p.ctx().request_repaint();
}

pub fn spin(p: &Painter, center: Pos2, size: f32, color: Color32) {
    spinner(p, center, size, color, rgba(255, 255, 255, 0.25));
}

pub fn round_rect(p: &Painter, r: Rect, radius: u8, fill: Color32, border: Option<Color32>) {
    let stroke = match border {
        Some(c) => Stroke::new(1.0, c),
        None => Stroke::NONE,
    };
    p.rect(r, radius, fill, stroke, StrokeKind::Inside);
}

pub fn radius(nw: u8, ne: u8, sw: u8, se: u8) -> CornerRadius {
    CornerRadius { nw, ne, sw, se }
}

pub fn shadow(p: &Painter, r: Rect, radius: u8, dy: i8, blur: u8, alpha: f32) {
    let s = Shadow { offset: [0, dy], blur, spread: 0, color: rgba(0, 0, 0, alpha) };
    p.add(s.as_shape(r, radius));
}

pub fn vgrad(p: &Painter, r: Rect, stops: &[(f32, Color32)]) {
    let mut mesh = Mesh::default();
    for (i, (t, c)) in stops.iter().enumerate() {
        let y = r.top() + r.height() * t;
        mesh.colored_vertex(pos2(r.left(), y), *c);
        mesh.colored_vertex(pos2(r.right(), y), *c);
        if i > 0 {
            let k = (i * 2) as u32;
            mesh.add_triangle(k - 2, k - 1, k);
            mesh.add_triangle(k - 1, k, k + 1);
        }
    }

    p.add(Shape::mesh(mesh));
}

pub fn hgrad(p: &Painter, r: Rect, stops: &[(f32, Color32)]) {
    let mut mesh = Mesh::default();
    for (i, (t, c)) in stops.iter().enumerate() {
        let x = r.left() + r.width() * t;
        mesh.colored_vertex(pos2(x, r.top()), *c);
        mesh.colored_vertex(pos2(x, r.bottom()), *c);
        if i > 0 {
            let k = (i * 2) as u32;
            mesh.add_triangle(k - 2, k - 1, k);
            mesh.add_triangle(k - 1, k, k + 1);
        }
    }

    p.add(Shape::mesh(mesh));
}

pub fn cover_uv(size: [u32; 2], target: Vec2) -> Rect {
    let (iw, ih) = (size[0] as f32, size[1] as f32);
    let scale = (target.x / iw).max(target.y / ih);
    let (vw, vh) = (target.x / scale / iw, target.y / scale / ih);

    Rect::from_min_max(pos2((1.0 - vw) / 2.0, (1.0 - vh) / 2.0), pos2((1.0 + vw) / 2.0, (1.0 + vh) / 2.0))
}

pub fn hit(ui: &Ui, id: Id, r: Rect) -> Response {
    let resp = ui.interact(r, id, Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    resp
}

pub fn hover_t(ui: &Ui, id: Id, hovered: bool) -> f32 {
    ui.ctx().animate_bool_with_time(id.with("hover"), hovered, 0.12)
}

#[derive(Clone, Copy, PartialEq)]
pub enum Btn {
    Accent,
    Ghost,
    Danger,
}

pub struct BtnSpec<'a> {
    pub kind: Btn,
    pub label: &'a str,
    pub icon: Option<&'static str>,
    pub small: bool,
    pub height: Option<f32>,
    pub disabled: bool,
}

pub fn btn_spec(kind: Btn, label: &str) -> BtnSpec<'_> {
    BtnSpec { kind, label, icon: None, small: false, height: None, disabled: false }
}

impl<'a> BtnSpec<'a> {
    pub fn icon(self, name: &'static str) -> Self {
        BtnSpec { icon: Some(name), ..self }
    }

    pub fn small(self) -> Self {
        BtnSpec { small: true, ..self }
    }

    pub fn disabled(self, off: bool) -> Self {
        BtnSpec { disabled: off, ..self }
    }

    fn style(&self) -> Style {
        let size = match self.small {
            true => 12.0,
            false => 13.0,
        };
        let color = match self.kind {
            Btn::Ghost => TEXT,
            _ => WHITE,
        };

        st(size, 550, color)
    }

    fn pad(&self) -> f32 {
        match self.small {
            true => 10.0,
            false => 14.0,
        }
    }

    pub fn h(&self) -> f32 {
        match (self.height, self.small) {
            (Some(h), _) => h,
            (None, true) => 28.0,
            (None, false) => 34.0,
        }
    }

    pub fn w(&self, ctx: &egui::Context) -> f32 {
        let icon = match self.icon {
            Some(_) => 15.0 + 7.0,
            None => 0.0,
        };
        let label = match self.label.is_empty() {
            true => 0.0,
            false => width(ctx, self.label, &self.style()),
        };

        let border = match self.kind {
            Btn::Ghost => 2.0,
            _ => 0.0,
        };

        self.pad() * 2.0 + icon + label + border
    }
}

fn btn_fill(kind: Btn, t: f32) -> (Color32, Option<Color32>) {
    match kind {
        Btn::Accent => (mix(ACCENT, ACCENT_HOVER, t), None),
        Btn::Ghost => (mix(SURFACE_2, SURFACE_3, t), Some(LINE_2)),
        Btn::Danger => (mix(Color32::from_rgb(0xb8, 0x43, 0x3f), Color32::from_rgb(0xc9, 0x4c, 0x47), t), None),
    }
}

pub fn btn_at(ui: &Ui, id: Id, r: Rect, spec: &BtnSpec) -> Response {
    let p = ui.painter();
    let resp = match spec.disabled {
        true => ui.interact(r, id, Sense::hover()),
        false => hit(ui, id, r),
    };
    let t = hover_t(ui, id, resp.hovered());
    let (fill, border) = btn_fill(spec.kind, t);
    let alpha = match spec.disabled {
        true => 0.45,
        false => 1.0,
    };
    round_rect(p, r, R, fade(fill, alpha), border.map(|b| fade(b, alpha)));

    let s = spec.style();
    let s = s.color(fade(s.color, alpha));
    let inner = spec.w(ui.ctx()) - spec.pad() * 2.0;
    let mut x = r.center().x - inner / 2.0;
    if let Some(name) = spec.icon {
        icon(p, name, pos2(x + 7.5, r.center().y), 15.0, s.color);
        x += 22.0;
    }

    if !spec.label.is_empty() {
        text_mid(p, x, r.center().y, spec.label, &s);
    }

    resp
}

pub fn btn(ui: &Ui, id: Id, pos: Pos2, spec: &BtnSpec) -> (Response, Rect) {
    let r = Rect::from_min_size(pos, vec2(spec.w(ui.ctx()), spec.h()));

    (btn_at(ui, id, r, spec), r)
}

pub fn btn_right(ui: &Ui, id: Id, right: f32, mid_y: f32, spec: &BtnSpec) -> (Response, Rect) {
    let w = spec.w(ui.ctx());
    let r = Rect::from_min_size(pos2(right - w, mid_y - spec.h() / 2.0), vec2(w, spec.h()));

    (btn_at(ui, id, r, spec), r)
}

pub fn icon_btn(ui: &Ui, id: Id, r: Rect, name: &'static str, size: f32) -> Response {
    let resp = hit(ui, id, r);
    let t = hover_t(ui, id, resp.hovered());
    let p = ui.painter();
    if t > 0.0 {
        round_rect(p, r, R, fade(SURFACE_3, t), None);
    }

    icon(p, name, r.center(), size, mix(MUTED, TEXT, t));

    resp
}

pub fn tag(p: &Painter, pos: Pos2, label: &str, accent: bool) -> f32 {
    let s = match accent {
        true => st(11.0, 550, Color32::from_rgb(0xf0, 0xa2, 0x7c)),
        false => st(11.0, 550, MUTED),
    };
    let bg = match accent {
        true => accent_soft(),
        false => SURFACE_3,
    };
    let w = width(p.ctx(), label, &s) + 12.0;
    let r = Rect::from_min_size(pos, vec2(w, 20.0));
    round_rect(p, r, 4, bg, None);
    text_mid(p, r.left() + 6.0, r.center().y, label, &s);

    w
}

pub fn tag_w(ctx: &egui::Context, label: &str) -> f32 {
    width(ctx, label, &st(11.0, 550, MUTED)) + 12.0
}

pub struct Chips<'a> {
    pub items: &'a [(&'a str, &'a str)],
    pub on: &'a str,
    pub size: f32,
    pub height: f32,
    pub pad: f32,
}

pub fn chips_w(ctx: &egui::Context, c: &Chips) -> f32 {
    let s = st(c.size, 400, MUTED);
    let inner: f32 = c.items.iter().map(|(_, label)| width(ctx, label, &s) + c.pad * 2.0).sum();

    inner + (c.items.len() as f32 - 1.0) * 2.0 + 4.0 + 2.0
}

pub fn chips(ui: &Ui, id: Id, pos: Pos2, c: &Chips) -> (Option<String>, Rect) {
    let ctx = ui.ctx();
    let total = chips_w(ctx, c);
    let outer = Rect::from_min_size(pos, vec2(total, c.height + 6.0));
    let p = ui.painter();
    round_rect(p, outer, R, SURFACE_2, Some(LINE));

    let mut x = outer.left() + 3.0;
    let mut clicked = None;
    for (key, label) in c.items {
        let s = st(c.size, 400, MUTED);
        let w = width(ctx, label, &s) + c.pad * 2.0;
        let r = Rect::from_min_size(pos2(x, outer.top() + 3.0), vec2(w, c.height));
        let cid = id.with(key);
        let resp = hit(ui, cid, r);
        let on = *key == c.on;
        if on {
            round_rect(p, r, 5, SURFACE_3, None);
        }

        let color = match on || resp.hovered() {
            true => TEXT,
            false => MUTED,
        };
        text_mid(p, r.left() + c.pad, r.center().y, label, &s.color(color));
        if resp.clicked() {
            clicked = Some(key.to_string());
        }

        x += w + 2.0;
    }

    (clicked, outer)
}

pub fn toggle(ui: &Ui, id: Id, pos: Pos2, on: bool) -> Rect {
    let r = Rect::from_min_size(pos, vec2(34.0, 20.0));
    let t = ui.ctx().animate_bool_with_time(id.with("toggle"), on, 0.15);
    let p = ui.painter();
    let fill = mix(SURFACE_3, ACCENT, t);
    let border = mix(LINE_2, ACCENT, t);
    p.rect(r, 10, fill, Stroke::new(1.0, border), StrokeKind::Inside);
    let knob = mix(Color32::from_rgb(0xcf, 0xc8, 0xc2), WHITE, t);
    p.circle_filled(pos2(r.left() + 10.0 + 14.0 * t, r.center().y), 7.0, knob);

    r
}

pub fn range(ui: &Ui, id: Id, r: Rect, value: f32, min: f32, max: f32, step: f32, enabled: bool) -> Option<f32> {
    let resp = match enabled {
        true => ui.interact(r.expand2(vec2(0.0, 6.0)), id, Sense::click_and_drag()),
        false => ui.interact(r, id, Sense::hover()),
    };
    let p = ui.painter();
    let pct = ((value - min) / (max - min)).clamp(0.0, 1.0);
    let track = Rect::from_min_size(pos2(r.left(), r.center().y - 2.0), vec2(r.width(), 4.0));
    let alpha = match enabled {
        true => 1.0,
        false => 0.4,
    };
    let split = track.left() + track.width() * pct;
    p.rect_filled(track, 2, fade(SURFACE_3, alpha));
    p.rect_filled(Rect::from_min_max(track.min, pos2(split, track.bottom())), radius(2, 0, 2, 0), fade(ACCENT, alpha));

    let cx = r.left() + 7.0 + (r.width() - 14.0) * pct;
    p.circle_filled(pos2(cx, r.center().y), 7.0, fade(WHITE, alpha));
    p.circle_stroke(pos2(cx, r.center().y), 6.5, Stroke::new(1.0, rgba(0, 0, 0, 0.3 * alpha)));
    if resp.hovered() && enabled {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let at = resp.interact_pointer_pos().filter(|_| resp.dragged() || resp.clicked() || resp.is_pointer_button_down_on())?;
    let k = ((at.x - r.left() - 7.0) / (r.width() - 14.0)).clamp(0.0, 1.0);
    let raw = min + k * (max - min);
    let snapped = ((raw - min) / step).round() * step + min;

    Some(snapped.clamp(min, max))
}

pub fn panel_title(p: &Painter, pos: Pos2, label: &str) {
    text(p, pos, &label.to_uppercase(), &st(12.0, 600, MUTED).ls(0.04));
}

pub fn input_frame(p: &Painter, r: Rect, focused: bool, bg: Color32) {
    let border = match focused {
        true => accent_line(),
        false => LINE_2,
    };
    round_rect(p, r, R, bg, Some(border));
}

pub struct Field<'a> {
    pub value: &'a mut String,
    pub hint: &'a str,
    pub mono: bool,
    pub pad_left: f32,
    pub bg: Color32,
    pub max_len: Option<usize>,
}

pub fn field<'a>(value: &'a mut String, hint: &'a str) -> Field<'a> {
    Field { value, hint, mono: false, pad_left: 11.0, bg: BG, max_len: None }
}

pub fn input(ui: &mut Ui, id: Id, r: Rect, f: Field) -> Response {
    let s = match f.mono {
        true => st(BASE, 400, TEXT).mono(),
        false => st(BASE, 400, TEXT),
    };
    let focused = ui.memory(|m| m.has_focus(id));
    input_frame(ui.painter(), r, focused, f.bg);

    let top = place_y(ui.painter(), r.center().y - s.line() / 2.0, &s.lh(LH), baseline(&s));
    let inner = Rect::from_min_max(pos2(r.left() + f.pad_left, top), pos2(r.right() - 11.0, top + s.line()));
    let hint = egui::RichText::new(f.hint).color(DIM).font(s.font());
    let mut edit = egui::TextEdit::singleline(f.value)
        .id(id)
        .font(s.font())
        .text_color(TEXT)
        .hint_text(hint)
        .frame(false)
        .margin(egui::Margin::ZERO)
        .desired_width(inner.width());
    if let Some(n) = f.max_len {
        edit = edit.char_limit(n);
    }

    let resp = ui.put(inner, edit);
    if ui.rect_contains_pointer(r) {
        ui.ctx().set_cursor_icon(CursorIcon::Text);
    }

    let pressed = ui.interact(r, id.with("frame"), Sense::click());
    if pressed.clicked() && !resp.has_focus() {
        resp.request_focus();
    }

    resp
}

pub fn progress_track(p: &Painter, r: Rect, pct: f32, color: Color32) {
    p.rect_filled(r, radius_for(r), SURFACE_3);
    if pct <= 0.0 {
        return;
    }

    let fill = Rect::from_min_size(r.min, vec2(r.width() * pct.min(1.0), r.height()));
    p.with_clip_rect(r).rect_filled(fill, radius_for(r), color);
}

fn radius_for(r: Rect) -> u8 {
    (r.height() / 2.0).round() as u8
}

pub fn select_box(ui: &Ui, id: Id, r: Rect, label: &str, s: &Style) -> Response {
    let resp = hit(ui, id, r);
    let p = ui.painter();
    round_rect(p, r, R, SURFACE_2, Some(LINE_2));
    text_clip(p, pos2(r.left() + 10.0, r.center().y - s.line() / 2.0), label, s, r.width() - 38.0);
    icon_w(p, "down", pos2(r.right() - 14.0, r.center().y), 12.0, MUTED, 2.2);

    resp
}

pub fn spacer_line(p: &Painter, y: f32, x0: f32, x1: f32, color: Color32) {
    p.rect_filled(Rect::from_min_max(pos2(x0, y), pos2(x1, y + 1.0)), 0, color);
}
