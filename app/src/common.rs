use std::collections::HashMap;
use std::sync::Mutex;

use chrono::{DateTime, Local, TimeZone};
use egui::epaint::RectShape;
use egui::{Color32, ColorImage, CornerRadius, Painter, Rect, TextureHandle, TextureOptions, pos2};
use kiln_core::instance::{Instance, Loader};

use crate::App;
use crate::backend::Progress;
use crate::kit;
use crate::scene::{Kind, backdrop, scene_of, shot_for};

pub const LOADERS: &[(Loader, &str, &str)] = &[
    (Loader::Vanilla, "vanilla", "Vanilla"),
    (Loader::Fabric, "fabric", "Fabric"),
    (Loader::Quilt, "quilt", "Quilt"),
    (Loader::Forge, "forge", "Forge"),
    (Loader::NeoForge, "neoforge", "NeoForge"),
];

pub fn loader_icon(inst: &Instance) -> &'static str {
    match inst.loader {
        Loader::Vanilla => "cube",
        _ => "layers",
    }
}

pub fn progress_pct(p: Option<&Progress>) -> f64 {
    let p = match p {
        Some(p) if p.total > 0.0 => p,
        _ => return 0.0,
    };

    (p.done / p.total * 100.0).round()
}

pub fn fmt_count(n: f64) -> String {
    let digits = format!("{}", n as u64);
    let mut out = String::new();
    for (idx, c) in digits.chars().enumerate() {
        if idx > 0 && (digits.len() - idx) % 3 == 0 {
            out.push(',');
        }

        out.push(c);
    }

    out
}

fn local(secs: i64) -> Option<DateTime<Local>> {
    Local.timestamp_opt(secs, 0).single()
}

pub fn time_ago(secs: Option<u64>) -> String {
    let secs = match secs {
        Some(s) if s > 0 => s as f64,
        _ => return "Never played".to_string(),
    };

    let diff = kiln_core::now() as f64 - secs;
    let steps: [(f64, &str, f64); 4] = [(60.0, "just now", 0.0), (3600.0, "m ago", 60.0), (86400.0, "h ago", 3600.0), (604800.0, "d ago", 86400.0)];
    for (limit, label, div) in steps {
        if diff >= limit {
            continue;
        }

        if div == 0.0 {
            return label.to_string();
        }

        return format!("{}{label}", (diff / div).floor());
    }

    local(secs as i64).map(|d| d.format("%b %-d").to_string()).unwrap_or_default()
}

pub fn playtime(secs: u64) -> String {
    if secs == 0 {
        return "0m".to_string();
    }

    let hrs = secs / 3600;
    let mins = (secs % 3600) / 60;
    if hrs == 0 {
        return format!("{}m", mins.max(1));
    }

    format!("{hrs}h {mins}m")
}

pub fn fmt_date(iso: &str) -> String {
    let parsed = DateTime::parse_from_rfc3339(iso).map(|d| d.with_timezone(&Local));

    parsed.map(|d| d.format("%b %-d, %Y").to_string()).unwrap_or_else(|_| "Invalid Date".to_string())
}

pub fn fmt_mem(mb: u32) -> String {
    if mb < 1024 {
        return format!("{mb} MB");
    }

    let gb = mb as f64 / 1024.0;
    if gb.fract() == 0.0 {
        return format!("{gb} GB");
    }

    format!("{gb:.1} GB")
}

static GRADIENTS: Mutex<Option<HashMap<&'static str, TextureHandle>>> = Mutex::new(None);

fn gradient(ctx: &egui::Context, scene: &'static str) -> TextureHandle {
    let mut cache = GRADIENTS.lock().unwrap();
    let map = cache.get_or_insert_with(HashMap::new);
    if let Some(t) = map.get(scene) {
        return t.clone();
    }

    let [top, mid, low] = backdrop(scene);
    let rows = 256;
    let px: Vec<Color32> = (0..rows)
        .map(|i| {
            let t = (i as f32 + 0.5) / rows as f32;
            match t < 0.7 {
                true => kit::mix(top, mid, t / 0.7),
                false => kit::mix(mid, low, (t - 0.7) / 0.3),
            }
        })
        .collect();
    let tex = ctx.load_texture(format!("sky-{scene}"), ColorImage::new([1, rows], px), TextureOptions::LINEAR);
    map.insert(scene, tex.clone());

    tex
}

pub fn sky(p: &Painter, r: Rect, radius: CornerRadius, scene: &'static str) {
    let tex = gradient(p.ctx(), scene);
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    p.add(RectShape::filled(r, radius, Color32::WHITE).with_texture(tex.id(), uv));
}

pub fn picture(p: &Painter, r: Rect, radius: CornerRadius, tex: egui::TextureId, size: [u32; 2], tint: Color32) {
    let uv = kit::cover_uv(size, r.size());
    p.add(RectShape::filled(r, radius, tint).with_texture(tex, uv));
}

pub fn art(app: &mut App, p: &Painter, r: Rect, radius: CornerRadius, inst: &Instance, kind: Kind) {
    let scene = scene_of(&inst.id, inst.scene.as_deref());
    sky(p, r, radius, scene);

    let shot = shot_for(&inst.id, &inst.game_version, inst.scene.as_deref(), kind);
    if let Some(tex) = app.scenes.thumb(shot) {
        picture(p, r, radius, tex, kind_size(kind), Color32::WHITE);
    }
}

pub fn kind_size(kind: Kind) -> [u32; 2] {
    match kind {
        Kind::Tile => [240, 150],
        _ => [520, 200],
    }
}
