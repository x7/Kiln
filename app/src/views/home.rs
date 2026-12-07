use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, Id, Painter, Pos2, Rect, Shape, Ui, pos2, vec2};
use kiln_core::instance::Instance;

use super::{Page, View, detail, go, narrow, page};
use crate::App;
use crate::common::{art, fmt_count, loader_icon, playtime, progress_pct, time_ago};
use crate::editor::open_editor;
use crate::kit::{self, ACCENT, BASE, Btn, DIM, LINE, LINE_2, MUTED, SURFACE_2, SURFACE_3, TEXT, WHITE, btn_spec, rgba, st};
use crate::menu::{self, Item};
use crate::scene::{Kind, shot_for};
use crate::scroll::Area;

const ACTIONS_H: f32 = 42.0;

fn banner_height(ctx: &egui::Context) -> f32 {
    kit::lu(ctx.screen_rect().height() * 0.44).clamp(280.0, 420.0)
}

fn subtitle(inst: &Instance) -> String {
    let mut parts = vec![format!("Minecraft {}", inst.game_version), inst.loader.label().to_string()];
    if inst.fps_boost {
        parts.push("FPS Boost".to_string());
    }

    parts.join(" · ")
}

pub fn draw(app: &mut App, ui: &mut Ui, main: Rect, area: &Area) -> f32 {
    let inst = match app.store.selected() {
        Some(i) => i,
        None => return welcome(app, ui, main, area),
    };

    let top = main.top() - area.offset;
    let bh = banner_height(ui.ctx());
    let banner_rect = Rect::from_min_size(pos2(main.left(), top), vec2(area.width, bh));
    let pg = page(main, area.width);
    banner(app, ui, banner_rect, &pg, &inst);

    let tabs_top = banner_rect.bottom() + 20.0;
    let th = detail::tabs(app, ui, pg.left, tabs_top);
    let body_top = tabs_top + th + 16.0;
    let body = match app.detail.tab() {
        "overview" => grid(app, ui, &pg, body_top, &inst),
        _ => detail::draw(app, ui, pg.left, pg.right, body_top, &inst),
    };

    bh + 20.0 + th + 16.0 + body + 36.0
}

fn banner(app: &mut App, ui: &mut Ui, r: Rect, pg: &Page, inst: &Instance) {
    let p = ui.painter().clone();
    let art_rect = Rect::from_min_max(r.min, pos2(r.right(), r.bottom() - 1.0));
    let scene = crate::scene::scene_of(&inst.id, inst.scene.as_deref());
    crate::common::sky(&p, art_rect, 0.into(), scene);

    let ppp = ui.ctx().pixels_per_point().min(1.5);
    let size = [(art_rect.width() * ppp).round() as u32, (art_rect.height() * ppp).round() as u32];
    let shot = shot_for(&inst.id, &inst.game_version, inst.scene.as_deref(), Kind::Banner);
    if let Some(live) = app.scenes.live(shot, size) {
        let tint = Color32::from_white_alpha((live.opacity * 255.0) as u8);
        let uv = Rect::from_min_max(pos2(0.0, 1.0), pos2(1.0, 0.0));
        p.image(live.texture, art_rect, uv, tint);
        if live.opacity < 1.0 {
            ui.ctx().request_repaint();
        }
    }

    let bg = |a: f32| rgba(18, 17, 16, a);
    kit::hgrad(&p, art_rect, &[(0.0, bg(0.75)), (0.45, bg(0.25)), (0.65, bg(0.0)), (1.0, bg(0.0))]);
    kit::vgrad(&p, art_rect, &[(0.0, bg(0.0)), (0.45, bg(0.0)), (0.7, bg(0.35)), (1.0, kit::BG)]);
    kit::spacer_line(&p, r.bottom() - 1.0, r.left(), r.right(), LINE);

    content(app, ui, art_rect, pg, inst);
}

fn content(app: &mut App, ui: &mut Ui, art_rect: Rect, pg: &Page, inst: &Instance) {
    let left = pg.left;
    let right = pg.right;
    let bottom = art_rect.bottom() - 26.0;
    let width = right - left;

    let title = st(38.0, 700, TEXT).ls(-0.025).lh(1.1);
    let tg = kit::galley_wrap(ui.ctx(), &inst.name, &title, width);
    let title_h = tg.rows.len() as f32 * title.line();
    let sub = st(14.0, 400, Color32::from_rgb(0xcf, 0xc6, 0xbf));
    let status = app.store.status(&inst.id).map(str::to_string);
    let progress = match status.as_deref() {
        Some("preparing") => 16.0 + kit::line_of(12.0) + 6.0 + 4.0,
        _ => 0.0,
    };

    let total = title_h + 6.0 + sub.line() + 20.0 + ACTIONS_H + progress;
    let top = bottom - total;
    let p = ui.painter().clone();
    kit::draw_galley(&p, pos2(left, top), tg, &title);
    kit::text(&p, pos2(left, top + title_h + 6.0), &subtitle(inst), &sub);

    let row = Rect::from_min_size(pos2(left, top + title_h + 6.0 + sub.line() + 20.0), vec2(width, ACTIONS_H));
    actions(app, ui, row, inst, status.as_deref());

    if progress > 0.0 {
        progress_block(app, &p, pos2(left, row.bottom() + 16.0), width.min(380.0), inst);
    }
}

fn play_parts(app: &App, status: Option<&str>, id: &str) -> (String, &'static str) {
    match status {
        Some("installing") => (format!("Installing {}%", app.installs.percent(id)), "spinner"),
        Some("preparing") => ("Launching".to_string(), "spinner"),
        Some("running") => ("Stop".to_string(), "stop"),
        _ => ("Play".to_string(), "play"),
    }
}

fn play_button(app: &mut App, ui: &Ui, pos: Pos2, inst: &Instance, status: Option<&str>) -> f32 {
    let (label, glyph) = play_parts(app, status, &inst.id);
    let s = st(14.5, 600, WHITE);
    let icon_w = match glyph {
        "spinner" => 15.0,
        _ => 14.0,
    };
    let inner = icon_w + 9.0 + kit::width(ui.ctx(), &label, &s);
    let w = (inner + 40.0).max(132.0);
    let r = Rect::from_min_size(pos, vec2(w, ACTIONS_H));
    let id = Id::new("playBtn");
    let busy = matches!(status, Some("installing") | Some("preparing"));
    let running = status == Some("running");
    let resp = match busy {
        true => ui.interact(r, id, egui::Sense::hover()),
        false => kit::hit(ui, id, r),
    };
    let t = kit::hover_t(ui, id, resp.hovered() && !running);
    let p = ui.painter();
    let alpha = match busy {
        true => 0.8,
        false => 1.0,
    };

    let (fill, border, fg) = match running {
        true => (SURFACE_3, Some(LINE_2), TEXT),
        false => (kit::mix(ACCENT, kit::ACCENT_HOVER, t), None, WHITE),
    };
    kit::round_rect(p, r, kit::R, kit::fade(fill, alpha), border);

    let x = r.left() + 18.0 + (w - 40.0 - inner) / 2.0;
    let mid = r.center().y;
    let fg = kit::fade(fg, alpha);
    match glyph {
        "spinner" => kit::spin(p, pos2(x + 7.5, mid), 15.0, fg),
        "stop" => kit::icon(p, "stop", pos2(x + 7.0, mid), 14.0, kit::ERR),
        _ => kit::icon(p, "play", pos2(x + 7.0, mid), 14.0, fg),
    }

    kit::text_mid(p, x + icon_w + 9.0, mid, &label, &s.color(fg));
    if resp.clicked() && !busy {
        app.play(inst.clone());
    }

    w
}

fn ghost_icon(ui: &Ui, id: Id, r: Rect, name: &'static str) -> egui::Response {
    let resp = kit::hit(ui, id, r);
    let p = ui.painter();
    kit::round_rect(p, r, kit::R, rgba(31, 29, 28, 0.8), Some(LINE_2));
    let color = match resp.hovered() {
        true => TEXT,
        false => MUTED,
    };
    kit::icon(p, name, r.center(), 15.0, color);

    resp
}

fn switch_button(app: &mut App, ui: &Ui, pos: Pos2) -> f32 {
    let s = st(13.0, 550, TEXT);
    let w = 30.0 + kit::width(ui.ctx(), "Switch", &s) + 7.0 + 15.0;
    let r = Rect::from_min_size(pos, vec2(w, ACTIONS_H));
    let id = Id::new("playSwitch");
    let resp = kit::hit(ui, id, r);
    let t = kit::hover_t(ui, id, resp.hovered());
    let p = ui.painter();
    kit::round_rect(p, r, kit::R, kit::mix(SURFACE_2, SURFACE_3, t), Some(LINE_2));
    let tw = kit::text_mid(p, r.left() + 15.0, r.center().y, "Switch", &s);
    kit::icon(p, "down", pos2(r.left() + 15.0 + tw + 7.0 + 7.5, r.center().y), 15.0, TEXT);

    if resp.clicked() {
        switch_menu(app, r);
    }

    w
}

fn actions(app: &mut App, ui: &Ui, row: Rect, inst: &Instance, status: Option<&str>) {
    let mut x = row.left();
    x += play_button(app, ui, row.min, inst, status) + 8.0;
    x += switch_button(app, ui, pos2(x, row.top())) + 8.0;

    let folder = Rect::from_min_size(pos2(x, row.top()), vec2(42.0, 42.0));
    if ghost_icon(ui, Id::new("homeFolder"), folder, "folder").clicked() {
        crate::backend::open_folder(&inst.id);
    }

    let more = Rect::from_min_size(pos2(folder.right() + 8.0, row.top()), vec2(42.0, 42.0));
    if ghost_icon(ui, Id::new("homeMore"), more, "more").clicked() {
        menu::instance_menu(app, more, inst.clone());
    }

    if !narrow(ui.ctx()) {
        stats(app, ui.painter(), row, inst);
    }
}

fn stats(app: &App, p: &Painter, row: Rect, inst: &Instance) {
    let account = app.store.account().map(|a| a.name).unwrap_or_else(|| "None".to_string());
    let items = [("Last played", time_ago(inst.last_played)), ("Playtime", playtime(inst.playtime)), ("Account", account)];
    let label = st(11.5, 400, DIM);
    let value = st(BASE, 550, TEXT);
    let widths: Vec<f32> = items.iter().map(|(k, v)| kit::width(p.ctx(), k, &label).max(kit::width(p.ctx(), v, &value))).collect();
    let total: f32 = widths.iter().sum::<f32>() + 28.0 * (items.len() as f32 - 1.0);
    let top = row.bottom() - label.line() - value.line();
    let mut x = row.right() - total;

    for ((k, v), w) in items.iter().zip(widths) {
        kit::text(p, pos2(x, top), k, &label);
        kit::text(p, pos2(x, top + label.line()), v, &value);
        x += w + 28.0;
    }
}

fn count_text(done: f64, total: f64) -> String {
    match total > 1.0 {
        true => format!("{} / {}", fmt_count(done), fmt_count(total)),
        false => String::new(),
    }
}

fn progress_block(app: &App, p: &Painter, pos: Pos2, width: f32, inst: &Instance) {
    let prog = app.store.progress.get(&inst.id);
    let known = prog.is_some_and(|x| x.total > 1.0);
    let stage = prog.map(|x| x.stage.clone()).unwrap_or_else(|| "Preparing".to_string());
    let count = prog.map(|x| count_text(x.done, x.total)).unwrap_or_default();
    let s = st(12.0, 550, TEXT);
    kit::text(p, pos, &stage, &s);
    kit::text_right(p, pos.x + width, pos.y, &count, &st(12.0, 400, MUTED));

    let track = Rect::from_min_size(pos2(pos.x, pos.y + s.line() + 6.0), vec2(width, 4.0));
    if known {
        kit::progress_track(p, track, progress_pct(prog) as f32 / 100.0, ACCENT);
        return;
    }

    p.rect_filled(track, 2, SURFACE_3);
    let t = p.ctx().input(|i| i.time) as f32;
    let k = (t / 1.1).fract();
    let eased = 0.5 - (k * std::f32::consts::PI).cos() / 2.0;
    let w = width * 0.3;
    let x = pos.x - w + eased * w * 4.4;
    let bar = Rect::from_min_size(pos2(x, track.top()), vec2(w, 4.0)).intersect(track);
    if bar.width() > 0.0 {
        p.rect_filled(bar, 0, ACCENT);
    }

    p.ctx().request_repaint();
}

fn switch_menu(app: &mut App, anchor: Rect) {
    let current = app.store.selected().map(|i| i.id);
    let mut items = vec![Item::Label("Instances".to_string())];

    for i in app.store.instances() {
        let sub = match current.as_deref() == Some(i.id.as_str()) {
            true => "Selected".to_string(),
            false => i.game_version.clone(),
        };
        let id = i.id.clone();
        items.push(Item::entry(loader_icon(i), &i.name, &sub, move |app: &mut App| app.select_instance(&id)));
    }

    items.push(Item::Sep);
    items.push(Item::entry("plus", "New instance", "", |app: &mut App| open_editor(app, None, None)));
    app.open_menu(anchor, items, false);
}

fn longest_word(ctx: &egui::Context, text: &str, s: &kit::Style) -> f32 {
    text.split_whitespace().map(|w| kit::width(ctx, w, s)).fold(0.0, f32::max)
}

fn recent_min(app: &App, ctx: &egui::Context) -> f32 {
    let head = st(12.0, 600, MUTED).ls(0.04);
    let btn = btn_spec(Btn::Ghost, "All instances").small().w(ctx);
    let mut ret = kit::width(ctx, "RECENT", &head) + 8.0 + btn;
    for inst in app.store.instances().iter().take(4) {
        let sub = format!("{} · {} · {}", inst.game_version, inst.loader.label(), time_ago(inst.last_played));
        let main = kit::width(ctx, &inst.name, &st(BASE, 550, TEXT)).max(longest_word(ctx, &sub, &st(12.0, 400, DIM)));
        ret = ret.max(44.0 + 11.0 + main + 11.0 + 30.0);
    }

    ret
}

fn boost_min(app: &App, ctx: &egui::Context, inst: &Instance) -> f32 {
    let head = st(12.0, 600, MUTED).ls(0.04);
    let label = match inst.fps_boost {
        true => "On",
        false => "Off",
    };
    let mut ret = kit::width(ctx, "FPS BOOST", &head) + 8.0 + kit::tag_w(ctx, label);
    let mods = app.store.snap.as_ref().map(|s| s.boost_mods.clone()).unwrap_or_default();
    for m in &mods {
        let row = 13.0 + 10.0 + kit::width(ctx, m.name, &st(13.0, 400, TEXT)) + 10.0 + kit::width(ctx, m.blurb, &st(12.0, 400, DIM));
        ret = ret.max(row);
    }

    ret
}

fn flex_tracks(avail: f32, fr: &[f32], mins: &[f32]) -> Vec<f32> {
    let mut fixed = vec![false; fr.len()];
    loop {
        let used: f32 = mins.iter().zip(&fixed).filter(|(_, f)| **f).map(|(m, _)| m).sum();
        let flex: f32 = fr.iter().zip(&fixed).filter(|(_, f)| !**f).map(|(f, _)| f).sum();
        let unit = (avail - used) / flex.max(0.001);
        let grow: Vec<usize> = (0..fr.len()).filter(|i| !fixed[*i] && fr[*i] * unit < mins[*i]).collect();
        if grow.is_empty() {
            return (0..fr.len()).map(|i| (fr[i] * unit).max(mins[i])).collect();
        }

        for i in grow {
            fixed[i] = true;
        }
    }
}

fn columns(app: &App, ctx: &egui::Context, pg: &Page, inst: &Instance) -> Vec<(f32, f32)> {
    let fr: &[f32] = match narrow(ctx) {
        true => &[1.0, 1.0],
        false => &[1.25, 1.0, 1.0],
    };
    let mins: Vec<f32> = [recent_min(app, ctx), boost_min(app, ctx, inst), detail::jump::min_width(ctx)].iter().take(fr.len()).map(|m| m + 38.0).collect();
    let gaps = 14.0 * (fr.len() as f32 - 1.0);
    let widths = flex_tracks(pg.right - pg.left - gaps, fr, &mins);
    let mut x = pg.left;

    widths
        .iter()
        .map(|w| {
            let col = (x, x + w);
            x += w + 14.0;
            col
        })
        .collect()
}

fn grid(app: &mut App, ui: &mut Ui, pg: &Page, top: f32, inst: &Instance) -> f32 {
    let cols = columns(app, ui.ctx(), pg, inst);
    let p = ui.painter().clone();
    let slots: Vec<_> = cols.iter().map(|_| p.add(Shape::Noop)).collect();
    let mut heights = Vec::new();

    for (i, (l, r)) in cols.iter().enumerate() {
        let inner = Rect::from_min_max(pos2(l + 19.0, top + 17.0), pos2(r - 19.0, top + 17.0));
        let h = match i {
            0 => recent(app, ui, inner),
            1 => boost(app, ui, inner, inst),
            _ => detail::jump::draw(app, ui, inner),
        };
        heights.push(h + 34.0);
    }

    let row = heights.iter().cloned().fold(0.0, f32::max);
    for ((l, r), slot) in cols.iter().zip(slots) {
        let rect = Rect::from_min_max(pos2(*l, top), pos2(*r, top + row));
        p.set(slot, egui::epaint::RectShape::new(rect, kit::R_LG, kit::SURFACE, egui::Stroke::new(1.0, LINE), egui::StrokeKind::Inside));
    }

    row
}

fn panel_head(ui: &Ui, inner: Rect, title: &str, height: f32) {
    let s = st(12.0, 600, MUTED).ls(0.04);
    kit::text_mid(ui.painter(), inner.left(), inner.top() + height / 2.0, &title.to_uppercase(), &s);
}

fn recent(app: &mut App, ui: &Ui, inner: Rect) -> f32 {
    panel_head(ui, inner, "Recent", 28.0);
    let spec = btn_spec(Btn::Ghost, "All instances").small();
    let (resp, _) = kit::btn_right(ui, Id::new("allInstances"), inner.right(), inner.top() + 14.0, &spec);
    if resp.clicked() {
        go(app, ui.ctx(), View::Instances);
    }

    let row_h = kit::line_of(BASE) * 2.0 + 14.0;
    let mut y = inner.top() + 28.0 + 12.0;
    let list: Vec<Instance> = app.store.instances().iter().take(4).cloned().collect();
    for inst in &list {
        let r = Rect::from_min_max(pos2(inner.left() - 8.0, y), pos2(inner.right() + 8.0, y + row_h));
        recent_row(app, ui, r, inst);
        y += row_h;
    }

    y - inner.top()
}

fn recent_row(app: &mut App, ui: &Ui, r: Rect, inst: &Instance) {
    let id = Id::new("recent").with(&inst.id);
    let quick = Rect::from_min_size(pos2(r.right() - 8.0 - 30.0, r.center().y - 15.0), vec2(30.0, 30.0));
    let resp = kit::hit(ui, id, r);
    let p = ui.painter().clone();
    if resp.hovered() {
        kit::round_rect(&p, r, kit::R, SURFACE_2, None);
    }

    let pic = Rect::from_min_size(pos2(r.left() + 8.0, r.center().y - 15.0), vec2(44.0, 30.0));
    art(app, &p, pic, 4.into(), inst, Kind::Thumb);

    let left = pic.right() + 11.0;
    let max = quick.left() - 11.0 - left;
    let line = kit::line_of(BASE);
    kit::text_clip(&p, pos2(left, r.top() + 7.0), &inst.name, &st(BASE, 550, TEXT), max);
    let sub = format!("{} · {} · {}", inst.game_version, inst.loader.label(), time_ago(inst.last_played));
    let small = st(12.0, 400, DIM);
    kit::text_clip(&p, pos2(left, r.top() + 7.0 + line + kit::inline_shift(BASE, 12.0)), &sub, &small, max);

    let mut played = false;
    if resp.hovered() || ui.rect_contains_pointer(quick) {
        played = kit::icon_btn(ui, id.with("quick"), quick, "play", 15.0).clicked();
    }

    if played {
        app.play(inst.clone());
        return;
    }

    if resp.clicked() {
        app.select_instance(&inst.id);
    }
}

fn boost(app: &mut App, ui: &Ui, inner: Rect, inst: &Instance) -> f32 {
    let p = ui.painter().clone();
    panel_head(ui, inner, "FPS Boost", 20.0);
    let (label, accent) = match inst.fps_boost {
        true => ("On", true),
        false => ("Off", false),
    };
    let tw = kit::tag_w(ui.ctx(), label);
    kit::tag(&p, pos2(inner.right() - tw, inner.top()), label, accent);

    let mods = app.store.snap.as_ref().map(|s| s.boost_mods.clone()).unwrap_or_default();
    let name = st(13.0, 400, TEXT);
    let small = st(12.0, 400, DIM);
    let check = match inst.fps_boost {
        true => kit::OK,
        false => DIM,
    };
    let mut y = inner.top() + 20.0 + 12.0;
    for (i, m) in mods.iter().enumerate() {
        if i > 0 {
            y += 7.0;
        }

        let mid = y + name.line() / 2.0;
        kit::icon(&p, "check", pos2(inner.left() + 6.5, mid), 13.0, check);
        let nw = kit::text(&p, pos2(inner.left() + 23.0, y), m.name, &name);
        let room = inner.right() - (inner.left() + 23.0 + nw + 10.0);
        let g = kit::galley_clip(ui.ctx(), m.blurb, &small, room);
        let at = pos2(inner.right() - g.size().x, y + kit::inline_shift(13.0, 12.0));
        kit::draw_galley(&p, at, g, &small);
        y += name.line();
    }

    y += 12.0;
    let note_h = boost_note(app, ui, pos2(inner.left(), y), inner.width(), inst);

    y + note_h - inner.top()
}

fn boost_note(app: &mut App, ui: &Ui, pos: Pos2, width: f32, inst: &Instance) -> f32 {
    let s = st(12.0, 400, DIM);
    if inst.fps_boost {
        let g = kit::galley_wrap(ui.ctx(), "Installed and kept up to date for this version.", &s, width);
        let h = g.rows.len() as f32 * s.line();
        kit::draw_galley(ui.painter(), pos, g, &s);

        return h;
    }

    let mut job = LayoutJob::default();
    let fmt = |color: Color32| TextFormat { font_id: s.font(), color, line_height: Some(s.line()), ..Default::default() };
    job.append(&format!("Off for {}. ", inst.name), 0.0, fmt(DIM));
    job.append("Turn on", 0.0, fmt(ACCENT));
    job.wrap.max_width = width;
    let g = ui.ctx().fonts(|f| f.layout_job(job));

    let start = format!("Off for {}. ", inst.name).chars().count();
    let from = g.pos_from_cursor(egui::text::CCursor::new(start));
    let to = g.pos_from_cursor(egui::text::CCursor::new(start + "Turn on".len()));
    let link = from.union(to).translate(pos.to_vec2());

    let h = g.rows.len() as f32 * s.line();
    let resp = kit::hit(ui, Id::new("boostTurnOn"), link);
    kit::draw_galley(ui.painter(), pos, g, &s);
    if resp.hovered() {
        ui.painter().line_segment([pos2(link.left(), link.bottom() - 3.0), pos2(link.right(), link.bottom() - 3.0)], egui::Stroke::new(1.0, ACCENT));
    }

    if resp.clicked() {
        open_editor(app, Some(inst.clone()), None);
    }

    h
}

fn welcome(app: &mut App, ui: &Ui, main: Rect, area: &Area) -> f32 {
    let p = ui.painter().clone();
    let left = main.left() + 32.0;
    let width = (area.width - 64.0).min(560.0 - 64.0);
    let mut y = main.top() - area.offset + 80.0;
    let h1 = st(26.0, 700, TEXT).ls(-0.02);
    kit::text(&p, pos2(left, y), "No instances yet", &h1);
    y += h1.line() + 8.0;

    let body = st(BASE, 400, MUTED);
    let copy = "An instance is one Minecraft install with its own worlds, mods and settings. Pick any version to get started.";
    let g = kit::galley_wrap(ui.ctx(), copy, &body, width);
    let h = g.rows.len() as f32 * body.line();
    kit::draw_galley(&p, pos2(left, y), g, &body);
    y += h + 20.0;

    let spec = btn_spec(Btn::Accent, "New instance").icon("plus");
    let (resp, r) = kit::btn(ui, Id::new("welcomeNew"), pos2(left, y), &spec);
    if resp.clicked() {
        open_editor(app, None, None);
    }

    r.bottom() + 80.0 - (main.top() - area.offset)
}
