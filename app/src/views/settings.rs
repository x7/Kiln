use egui::{Id, Rect, Ui, pos2, vec2};

use super::{Page, head, narrow, page};
use crate::App;
use crate::accounts;
use crate::backend;
use crate::common::fmt_mem;
use crate::kit::{self, BASE, Btn, DIM, LINE, MUTED, TEXT, btn_spec, st};
use crate::modals::wrap;
use crate::scroll::Area;
use kiln_core::java;

const PRESETS: &[(&str, &str, &str, &str)] = &[
    ("performance", "Tuned G1", "G1 collector with shorter pauses", "Default"),
    ("zgc", "ZGC", "Low-pause collector, Java 17 and newer", ""),
    ("none", "None", "No extra flags, same as the vanilla launcher", ""),
];

const PAD_X: f32 = 18.0;
const PAD_Y: f32 = 16.0;

#[derive(Default)]
pub struct SettingsState {
    pub account_name: String,
    pub java: Option<String>,
    mem_drag: Option<u32>,
    spin: f32,
    javas: Option<Vec<java::Found>>,
    usage: Option<Vec<(&'static str, u64)>>,
    asked: bool,
}

type Section = fn(&mut App, &mut Ui, egui::Pos2, f32) -> f32;

const LEFT: &[Section] = &[accounts_panel, java_panel, launcher_panel];
const RIGHT: &[Section] = &[memory_panel, preset_panel, storage_panel];

pub fn draw(app: &mut App, ui: &mut Ui, main: Rect, area: &Area) -> f32 {
    let pg = page(main, area.width);
    let top = main.top() - area.offset + 28.0;
    let head_h = head(ui, &pg, top, "Settings", "Defaults for all instances. Each instance can override memory and JVM arguments.");
    let grid_top = top + head_h + 20.0;
    scan(app);
    if app.store.snap.is_none() {
        return grid_top + 36.0 - (main.top() - area.offset);
    }

    let h = match narrow(ui.ctx()) {
        true => column(app, ui, &pg, grid_top, pg.right - pg.left, &[LEFT, RIGHT].concat()),
        false => columns(app, ui, &pg, grid_top),
    };

    grid_top + h + 36.0 - (main.top() - area.offset)
}

fn columns(app: &mut App, ui: &mut Ui, pg: &Page, top: f32) -> f32 {
    let w = (pg.right - pg.left - 14.0) / 2.0;
    let a = column(app, ui, pg, top, w, LEFT);
    let shifted = Page { left: pg.left + w + 14.0, right: pg.right };
    let b = column(app, ui, &shifted, top, w, RIGHT);

    a.max(b)
}

fn column(app: &mut App, ui: &mut Ui, pg: &Page, top: f32, width: f32, list: &[Section]) -> f32 {
    let mut y = top;
    for f in list {
        let slot = ui.painter().add(egui::Shape::Noop);
        let inner = f(app, ui, pos2(pg.left + 1.0 + PAD_X, y + 1.0 + PAD_Y), width - 2.0 - PAD_X * 2.0);
        let r = Rect::from_min_size(pos2(pg.left, y), vec2(width, inner + PAD_Y * 2.0 + 2.0));
        let shape = egui::epaint::RectShape::new(r, kit::R_LG, kit::SURFACE, egui::Stroke::new(1.0, LINE), egui::StrokeKind::Inside);
        ui.painter().set(slot, shape);
        y = r.bottom() + 14.0;
    }

    y - 14.0 - top
}

fn title(ui: &Ui, pos: egui::Pos2, label: &str) -> f32 {
    kit::panel_title(ui.painter(), pos, label);

    st(12.0, 600, MUTED).line() + 12.0
}

fn accounts_panel(app: &mut App, ui: &mut Ui, pos: egui::Pos2, w: f32) -> f32 {
    let mut y = pos.y + title(ui, pos, "Accounts");
    y += skin_stage(app, ui, pos2(pos.x, y), w);
    y += accounts::rows(app, ui, pos2(pos.x, y), w);

    let (h, go, microsoft) = accounts::form(ui, Id::new("set-acc-name"), pos2(pos.x, y), w, &mut app.settings_ui.account_name, false);
    if go {
        accounts::submit(app.settings_ui.account_name.clone(), false);
    }

    if microsoft {
        crate::microsoft::open(app);
    }

    y + h - pos.y
}

fn skin_stage(app: &mut App, ui: &Ui, pos: egui::Pos2, w: f32) -> f32 {
    let acc = match app.store.account() {
        Some(a) => a,
        None => return 0.0,
    };

    let r = Rect::from_min_size(pos, vec2(w, 220.0));
    let three_d = app.store.settings().skin_3d;
    let resp = ui.interact(r, Id::new("skinStage"), egui::Sense::drag());
    if resp.dragged() && three_d {
        app.settings_ui.spin += resp.drag_delta().x * 0.012;
    }

    if resp.hovered() && three_d {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
    }

    let p = ui.painter();
    kit::round_rect(p, r, kit::R, kit::BG, Some(LINE));
    let floor = egui::Pos2::new(r.center().x, r.bottom() - 22.0);
    p.add(egui::Shape::ellipse_filled(floor, vec2(38.0, 7.0), kit::rgba(0, 0, 0, 0.45)));
    let model = Rect::from_center_size(egui::Pos2::new(r.center().x, r.center().y - 4.0), vec2(w, 190.0));
    crate::skin::body(app, p, model, &acc, app.settings_ui.spin);
    skin_mode(app, ui, r, three_d);

    r.height() + 12.0
}

const SKIN_MODES: &[(&str, &str)] = &[("2d", "2D"), ("3d", "3D")];

fn skin_mode(app: &mut App, ui: &Ui, stage: Rect, three_d: bool) {
    let on = match three_d {
        true => "3d",
        false => "2d",
    };
    let chips = kit::Chips { items: SKIN_MODES, on, size: 12.0, height: 22.0, pad: 9.0 };
    let w = kit::chips_w(ui.ctx(), &chips);
    let (picked, _) = kit::chips(ui, Id::new("skinMode"), pos2(stage.right() - 10.0 - w, stage.top() + 10.0), &chips);
    if picked.is_some_and(|k| k != on) {
        app.save_settings(|s| s.skin_3d = !s.skin_3d);
    }
}

fn java_panel(app: &mut App, ui: &mut Ui, pos: egui::Pos2, w: f32) -> f32 {
    let y = pos.y + title(ui, pos, "Java");
    let id = Id::new("setJava");
    let saved = app.store.settings().java_path;
    let mut value = app.settings_ui.java.clone().unwrap_or(saved.clone());
    let f = kit::Field { mono: true, ..kit::field(&mut value, "Automatic (recommended)") };
    let resp = kit::input(ui, id, Rect::from_min_size(pos2(pos.x, y), vec2(w, 34.0)), f);

    app.settings_ui.java = match resp.has_focus() {
        true => Some(value.clone()),
        false => None,
    };
    if resp.lost_focus() && value.trim() != saved {
        let path = value.trim().to_string();
        app.save_settings(|s| s.java_path = path);
    }

    let hint = "Leave empty to let Kiln download the Java version each Minecraft release needs.";
    let h = wrap(ui, pos2(pos.x, y + 34.0 + 6.0), w, hint, &st(12.0, 400, DIM));
    let mut y = y + 40.0 + h;

    let found = app.settings_ui.javas.clone().unwrap_or_default();
    if found.is_empty() {
        return y - pos.y;
    }

    y += 10.0;
    for f in &found {
        y += java_row(app, ui, pos2(pos.x, y), w, f, &saved);
    }

    y - pos.y
}

const JAVA_ROW: f32 = 46.0;

fn java_row(app: &mut App, ui: &Ui, pos: egui::Pos2, w: f32, f: &java::Found, saved: &str) -> f32 {
    let path = f.path.display().to_string();
    let r = Rect::from_min_size(pos, vec2(w, JAVA_ROW));
    let resp = kit::hit(ui, Id::new("setJavaRow").with(&path), r);
    let p = ui.painter();
    let using = saved == path;
    if resp.hovered() || using {
        kit::round_rect(p, r.expand2(vec2(6.0, 0.0)), kit::R, kit::SURFACE_2, None);
    }

    let b = st(13.0, 550, TEXT);
    let mono = st(11.5, 400, DIM).mono();
    let label = match java::major(&f.version) {
        0 => "Java".to_string(),
        n => format!("Java {n}"),
    };
    let tag = match (using, f.bundled) {
        (true, _) => "In use",
        (false, true) => "Kiln",
        _ => "",
    };
    let tw = match tag.is_empty() {
        true => 0.0,
        false => kit::tag_w(ui.ctx(), tag) + 8.0,
    };
    let top = r.top() + (JAVA_ROW - b.line() - mono.line()) / 2.0;
    kit::text(p, pos2(r.left(), top), &format!("{label}  ·  {}", f.version), &b);
    kit::text_clip(p, pos2(r.left(), top + b.line()), &path, &mono, w - tw);
    if !tag.is_empty() {
        kit::tag(p, pos2(r.right() - tw + 8.0, r.center().y - 10.0), tag, using);
    }

    if resp.clicked() {
        let next = match using {
            true => String::new(),
            false => path,
        };
        app.save_settings(|s| s.java_path = next);
    }

    JAVA_ROW
}

fn scan(app: &mut App) {
    if app.settings_ui.asked {
        return;
    }

    app.settings_ui.asked = true;
    let l = backend::launcher();
    backend::call(async move { java::detect(&l).await }, |app, found| app.settings_ui.javas = Some(found));
    let l = backend::launcher();
    backend::call(async move { l.paths.usage().await }, |app, usage| app.settings_ui.usage = Some(usage));
}

fn toggle_row(ui: &Ui, pos: egui::Pos2, w: f32, row: (&str, &str, &str, bool), y: &mut f32) -> bool {
    let (id, label, sub, on) = row;
    let b = st(BASE, 550, TEXT);
    let small = st(12.5, 400, DIM);
    let p = ui.painter();
    let top = pos.y + 11.0;
    kit::text(p, pos2(pos.x, top), label, &b);
    let sub_h = wrap(ui, pos2(pos.x, top + b.line()), w - 34.0 - 16.0, sub, &small);
    let h = b.line() + sub_h;
    let tid = Id::new(id);
    let tr = kit::toggle(ui, tid, pos2(pos.x + w - 34.0, top + h / 2.0 - 10.0), on);
    let line_y = top + h + 11.0;
    kit::spacer_line(p, line_y, pos.x, pos.x + w, LINE);
    *y = line_y + 1.0;

    kit::hit(ui, tid.with("hit"), tr).clicked()
}

fn launcher_panel(app: &mut App, ui: &mut Ui, pos: egui::Pos2, w: f32) -> f32 {
    let mut y = pos.y + title(ui, pos, "Launcher");
    let b = st(BASE, 550, TEXT);
    let p = ui.painter().clone();
    let set = app.store.settings();

    let hide = ("setHide", "Hide Kiln while playing", "Kiln reappears when the game closes", set.hide_on_launch);
    if toggle_row(ui, pos2(pos.x, y), w, hide, &mut y) {
        app.save_settings(|s| s.hide_on_launch = !s.hide_on_launch);
    }

    let menu = ("setMenu", "Kiln menu in Minecraft", "Kiln title screen with your scene, account switcher and quick join. Works on every version.", set.ingame_menu);
    if toggle_row(ui, pos2(pos.x, y), w, menu, &mut y) {
        app.save_settings(|s| s.ingame_menu = !s.ingame_menu);
    }

    y += 11.0;

    let spec = btn_spec(Btn::Ghost, "Open").small().icon("folder");
    let bw = spec.w(ui.ctx());
    let text_w = w - bw - 16.0;
    let mono = st(12.0, 400, MUTED).mono();
    let row2 = b.line() + 4.0 + mono.line() + 14.0;
    kit::text(&p, pos2(pos.x, y), "Data folder", &b);
    let path_box = Rect::from_min_size(pos2(pos.x, y + b.line() + 4.0), vec2(text_w, mono.line() + 14.0));
    kit::round_rect(&p, path_box, kit::R_SM, kit::BG, Some(LINE));
    let dir = app.store.snap.as_ref().map(|s| s.data_dir.clone()).unwrap_or_default();
    kit::text_clip(&p, pos2(path_box.left() + 10.0, path_box.top() + 7.0), &dir, &mono, text_w - 20.0);

    let (open, _) = kit::btn_right(ui, Id::new("setOpenData"), pos.x + w, y + row2 / 2.0, &spec);
    if open.clicked() {
        backend::open_folder("data");
    }

    y + row2 - pos.y
}

fn memory_panel(app: &mut App, ui: &mut Ui, pos: egui::Pos2, w: f32) -> f32 {
    let saved = app.store.settings().memory_mb;
    let mb = app.settings_ui.mem_drag.unwrap_or(saved);
    let val = st(BASE, 600, TEXT);
    let line = val.line();
    let p = ui.painter().clone();
    let head_s = st(12.0, 600, MUTED).ls(0.04);
    kit::text_mid(&p, pos.x, pos.y + line / 2.0, "MEMORY", &head_s);
    kit::text_right(&p, pos.x + w, pos.y, &fmt_mem(mb), &val);

    let max = app.store.memory_ceiling();
    let y = pos.y + line + 12.0;
    let base = kit::baseline(&st(BASE, 400, TEXT));
    let track = Rect::from_min_size(pos2(pos.x, y + base - 4.0), vec2(w, 4.0));
    let moved = kit::range(ui, Id::new("setMem"), track, mb as f32, 1024.0, max as f32, 512.0, true);
    if let Some(v) = moved {
        app.settings_ui.mem_drag = Some(v as u32);
    }

    let released = moved.is_none() && app.settings_ui.mem_drag.is_some();
    if released {
        let v = app.settings_ui.mem_drag.take().unwrap_or(saved);
        app.save_settings(|s| s.memory_mb = v);
    }

    let ticks = st(11.0, 400, DIM);
    let mid = ((max as f64 / 2.0 / 512.0).round() * 512.0) as u32;
    let ty = y + kit::line_of(BASE) + 6.0;
    kit::text(&p, pos2(pos.x, ty), &fmt_mem(1024), &ticks);
    let mw = kit::width(ui.ctx(), &fmt_mem(mid), &ticks);
    let lw = kit::width(ui.ctx(), &fmt_mem(1024), &ticks);
    let rw = kit::width(ui.ctx(), &fmt_mem(max), &ticks);
    let gap = (w - lw - mw - rw) / 2.0;
    kit::text(&p, pos2(pos.x + lw + gap, ty), &fmt_mem(mid), &ticks);
    kit::text_right(&p, pos.x + w, ty, &fmt_mem(max), &ticks);

    let hint = "4 to 6 GB is enough for most packs. Giving more doesn't raise FPS and can make GC pauses longer.";
    let hy = ty + ticks.line() + 12.0;
    let h = wrap(ui, pos2(pos.x, hy), w, hint, &st(12.0, 400, DIM));

    hy + h - pos.y
}

fn preset_panel(app: &mut App, ui: &mut Ui, pos: egui::Pos2, w: f32) -> f32 {
    let mut y = pos.y + title(ui, pos, "JVM preset");
    let current = app.store.settings().jvm_preset;
    let b = st(BASE, 550, TEXT);
    let small = st(12.0, 400, DIM);
    let h = b.line() + 1.0 + small.line() + 22.0;

    for (idx, (id, name, desc, tag)) in PRESETS.iter().enumerate() {
        if idx > 0 {
            y += 6.0;
        }

        let r = Rect::from_min_size(pos2(pos.x, y), vec2(w, h));
        let resp = kit::hit(ui, Id::new("preset").with(id), r);
        let on = current == *id;
        let p = ui.painter();
        let bg = match resp.hovered() {
            true => kit::SURFACE_2,
            false => egui::Color32::TRANSPARENT,
        };
        let border = match on {
            true => kit::accent_line(),
            false => LINE,
        };
        kit::round_rect(p, r, kit::R, bg, Some(border));
        radio(p, pos2(r.left() + 13.0 + 7.0, r.center().y), on);

        let x = r.left() + 13.0 + 14.0 + 11.0;
        let top = r.top() + 11.0;
        kit::text(p, pos2(x, top), name, &b);
        kit::text(p, pos2(x, top + b.line() + 1.0), desc, &small);
        if !tag.is_empty() {
            let tw = kit::tag_w(ui.ctx(), tag);
            kit::tag(p, pos2(r.right() - 13.0 - tw, r.center().y - 10.0), tag, true);
        }

        if resp.clicked() {
            let next = id.to_string();
            app.save_settings(|s| s.jvm_preset = next);
        }

        y += h;
    }

    y - pos.y
}

fn radio(p: &egui::Painter, c: egui::Pos2, on: bool) {
    if on {
        p.circle_stroke(c, 5.0, egui::Stroke::new(4.0, kit::ACCENT));
        return;
    }

    p.circle_stroke(c, 6.25, egui::Stroke::new(1.5, kit::LINE_2));
}

fn fmt_bytes(n: u64) -> String {
    let mb = n as f64 / 1024.0 / 1024.0;
    if mb < 1024.0 {
        return format!("{mb:.0} MB");
    }

    format!("{:.1} GB", mb / 1024.0)
}

fn storage_panel(app: &mut App, ui: &mut Ui, pos: egui::Pos2, w: f32) -> f32 {
    let mut y = pos.y + title(ui, pos, "Storage");
    let p = ui.painter().clone();
    let b = st(BASE, 400, TEXT);
    let val = st(BASE, 550, MUTED);
    let usage = match &app.settings_ui.usage {
        Some(u) => u.clone(),
        None => {
            kit::spin(&p, pos2(pos.x + 8.0, y + 10.0), 14.0, kit::ACCENT);
            return y + 24.0 - pos.y;
        }
    };

    for (name, bytes) in &usage {
        kit::text(&p, pos2(pos.x, y), name, &b);
        kit::text_right(&p, pos.x + w, y, &fmt_bytes(*bytes), &val);
        y += b.line() + 8.0;
    }

    kit::spacer_line(&p, y, pos.x, pos.x + w, LINE);
    y += 9.0;
    let total: u64 = usage.iter().map(|(_, n)| n).sum();
    let bold = st(BASE, 600, TEXT);
    kit::text(&p, pos2(pos.x, y), "Total", &bold);
    kit::text_right(&p, pos.x + w, y, &fmt_bytes(total), &bold);
    y += bold.line() + 14.0;

    let version = app.store.snap.as_ref().map(|s| s.version).unwrap_or_default();
    let small = st(12.0, 400, DIM);
    let img = Rect::from_min_size(pos2(pos.x, y), vec2(16.0, 16.0));
    p.image(app.logo.id(), img, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), egui::Color32::WHITE);
    kit::text_mid(&p, img.right() + 8.0, img.center().y, &format!("Kiln {version}"), &small);

    y + 16.0 - pos.y
}
