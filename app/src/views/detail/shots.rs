use egui::{Area, Color32, Id, Key, Order, Rect, Ui, pos2, vec2};
use kiln_core::content::Shot;
use kiln_core::instance::Instance;

use super::{Src, empty, loading, panel, pic};
use crate::App;
use crate::backend;
use crate::common::{picture, time_ago};
use crate::kit::{self, SURFACE_2, TEXT, st};

const THUMB_MIN: f32 = 210.0;
const GAP: f32 = 10.0;

pub fn draw(app: &mut App, ui: &mut Ui, left: f32, right: f32, top: f32, inst: &Instance) -> f32 {
    let list = match app.detail.shots.clone() {
        Some(l) => l,
        None => return panel(ui, left, right, top, |inner| loading(ui, inner)),
    };

    if list.is_empty() {
        let body = "Press F2 in game to take a screenshot. They show up here.";
        return panel(ui, left, right, top, |inner| empty(ui, inner, "image", "No screenshots yet", body));
    }

    let width = right - left;
    let cols = ((width + GAP) / (THUMB_MIN + GAP)).floor().max(1.0) as usize;
    let tw = (width - GAP * (cols as f32 - 1.0)) / cols as f32;
    let th = (tw * 9.0 / 16.0).round();
    for (i, s) in list.iter().enumerate() {
        let at = pos2(left + (i % cols) as f32 * (tw + GAP), top + (i / cols) as f32 * (th + GAP));
        thumb(app, ui, Rect::from_min_size(at, vec2(tw, th)), s, i);
    }

    if app.detail.viewer.is_some() {
        viewer(app, ui.ctx(), &list, inst);
    }

    let rows = list.len().div_ceil(cols) as f32;

    rows * th + (rows - 1.0) * GAP
}

fn thumb(app: &mut App, ui: &Ui, r: Rect, s: &Shot, idx: usize) {
    let key = format!("thumb:{}", s.path.display());
    let path = s.path.clone();
    let tex = pic(app, &key, 480, move || Some(Src::File(path)));
    let p = ui.painter();
    kit::round_rect(p, r, kit::R, SURFACE_2, None);
    if let Some((t, size)) = tex {
        picture(p, r, kit::R.into(), t, size, Color32::WHITE);
    }

    let resp = kit::hit(ui, Id::new("shot").with(idx), r);
    if resp.hovered() {
        p.rect_stroke(r, kit::R, egui::Stroke::new(1.5, kit::ACCENT), egui::StrokeKind::Inside);
    }

    if resp.clicked() {
        app.detail.viewer = Some(idx);
    }
}

fn step(app: &mut App, ctx: &egui::Context, len: usize) {
    let idx = app.detail.viewer.unwrap_or(0);
    let (left, right, esc) = ctx.input(|i| (i.key_pressed(Key::ArrowLeft), i.key_pressed(Key::ArrowRight), i.key_pressed(Key::Escape)));
    if esc {
        app.detail.viewer = None;
        return;
    }

    if left && idx > 0 {
        app.detail.viewer = Some(idx - 1);
    }

    if right && idx + 1 < len {
        app.detail.viewer = Some(idx + 1);
    }
}

fn fit(size: [u32; 2], area: Rect) -> Rect {
    let (w, h) = (size[0] as f32, size[1] as f32);
    let k = (area.width() / w).min(area.height() / h).min(1.0);

    Rect::from_center_size(area.center(), vec2(w * k, h * k))
}

fn viewer(app: &mut App, ctx: &egui::Context, list: &[Shot], inst: &Instance) {
    step(app, ctx, list.len());
    let idx = match app.detail.viewer {
        Some(i) if i < list.len() => i,
        _ => return,
    };

    let shot = &list[idx];
    let key = format!("full:{}", shot.path.display());
    let path = shot.path.clone();
    let tex = pic(app, &key, 2560, move || Some(Src::File(path)));
    let screen = ctx.screen_rect();

    Area::new(Id::new("shotViewer")).order(Order::Foreground).fixed_pos(screen.min).show(ctx, |ui| {
        ui.set_min_size(screen.size());
        let bg = ui.interact(screen, Id::new("shotViewerBg"), egui::Sense::click());
        let p = ui.painter();
        p.rect_filled(screen, 0, kit::rgba(10, 9, 8, 0.94));

        let area = screen.shrink2(vec2(72.0, 70.0));
        match tex {
            Some((t, size)) => picture(p, fit(size, area), 6.into(), t, size, Color32::WHITE),
            None => kit::spin(p, area.center(), 24.0, kit::ACCENT),
        }

        let name = shot.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let s = st(13.0, 550, TEXT);
        kit::text(p, pos2(screen.left() + 24.0, screen.bottom() - 40.0), &name, &s);
        let meta = format!("{} of {} · {} · Esc to close, arrows to browse", idx + 1, list.len(), time_ago(Some(shot.taken)));
        kit::text(p, pos2(screen.left() + 24.0, screen.bottom() - 40.0 + s.line()), &meta, &st(12.0, 400, kit::MUTED));

        let close = Rect::from_min_size(pos2(screen.right() - 52.0, screen.top() + 20.0), vec2(32.0, 32.0));
        let folder = Rect::from_min_size(pos2(close.left() - 40.0, close.top()), vec2(32.0, 32.0));
        if kit::icon_btn(ui, Id::new("shotFolder"), folder, "folder", 16.0).clicked() {
            backend::open_path(backend::launcher().paths.game_dir(&inst.id).join("screenshots"));
        }

        let closed = kit::icon_btn(ui, Id::new("shotClose"), close, "x", 16.0).clicked();
        if closed || bg.clicked() {
            app.detail.viewer = None;
        }
    });
}
