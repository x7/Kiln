use egui::{CursorIcon, Id, Pos2, Rect, ResizeDirection, Sense, Ui, ViewportCommand, pos2, vec2};
use kiln_core::instance::Instance;

use crate::App;
use crate::common::{art, playtime, progress_pct};
use crate::editor::open_editor;
use crate::kit::{self, DIM, LINE, MUTED, SURFACE, SURFACE_2, SURFACE_3, TEXT, st};
use crate::scene::Kind;
use crate::scroll;
use crate::views::{self, View};

pub const TITLE_H: f32 = 38.0;
pub const SIDE_W: f32 = 236.0;
const EDGE: f32 = 5.0;

const NAV: &[(View, &str, &str)] = &[
    (View::Home, "Home", "home"),
    (View::Instances, "Instances", "grid"),
    (View::Console, "Console", "terminal"),
    (View::Settings, "Settings", "sliders"),
];

pub fn draw(app: &mut App, ui: &mut Ui) {
    let full = ui.max_rect();
    titlebar(app, ui, Rect::from_min_size(full.min, vec2(full.width(), TITLE_H)));
    sidebar(app, ui, Rect::from_min_max(pos2(full.left(), TITLE_H), pos2(SIDE_W, full.bottom())));

    let main = Rect::from_min_max(pos2(SIDE_W, TITLE_H), full.max);
    views::draw(app, ui, main);
}

fn status_pill(app: &App) -> Option<(String, bool)> {
    let store = &app.store;
    let installing = store.status.iter().find(|(_, st)| *st == "installing");
    if let Some((id, _)) = installing {
        return Some((format!("Installing {} · {}%", store.name_of(id), app.installs.percent(id)), true));
    }

    let preparing = store.status.iter().find(|(_, st)| *st == "preparing");
    if let Some((id, _)) = preparing {
        let p = store.progress.get(id);
        let pct = match p.is_some_and(|p| p.total > 1.0) {
            true => format!(" · {}%", progress_pct(p)),
            false => String::new(),
        };
        let stage = p.map(|p| p.stage.clone()).unwrap_or_else(|| "Preparing".to_string());

        return Some((format!("{} · {stage}{pct}", store.name_of(id)), true));
    }

    let running = store.running();
    let label = match running.len() {
        0 => return None,
        1 => format!("{} is running", store.name_of(&running[0])),
        n => format!("{n} games running"),
    };

    Some((label, false))
}

fn titlebar(app: &mut App, ui: &mut Ui, r: Rect) {
    let p = ui.painter().clone();
    p.rect_filled(r, 0, SURFACE);
    kit::spacer_line(&p, r.bottom() - 1.0, r.left(), r.right(), LINE);

    let mid = r.top() + 18.5;
    let controls = Rect::from_min_max(pos2(r.right() - 138.0, r.top()), pos2(r.right(), r.bottom() - 1.0));
    let drag = ui.interact(Rect::from_min_max(r.min, pos2(controls.left(), r.bottom())), Id::new("titlebar"), Sense::click_and_drag());
    if drag.drag_started() {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }

    if drag.double_clicked() {
        toggle_max(ui.ctx());
    }

    let logo = Rect::from_center_size(pos2(r.left() + 23.0, mid), vec2(18.0, 18.0));
    p.image(app.logo.id(), logo, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), egui::Color32::WHITE);
    let name_w = kit::text_mid(&p, r.left() + 40.0, mid, "Kiln", &st(13.0, 600, TEXT));
    let version = app.store.snap.as_ref().map(|s| format!("v{}", s.version)).unwrap_or_default();
    kit::text_mid(&p, r.left() + 48.0 + name_w, mid, &version, &st(11.5, 400, DIM));

    if let Some((label, busy)) = status_pill(app) {
        let s = st(12.0, 400, MUTED);
        let w = 14.0 + kit::width(ui.ctx(), &label, &s);
        let center = (r.left() + 252.0 + controls.left() - 16.0) / 2.0;
        let left = center - w / 2.0;
        let dot = match busy {
            true => kit::ACCENT,
            false => kit::OK,
        };
        p.circle_filled(pos2(left + 3.0, mid), 3.0, dot);
        kit::text_mid(&p, left + 14.0, mid, &label, &s);
    }

    let buttons: [(&str, &'static str); 3] = [("minimize", "tb-min"), ("maximize", "tb-max"), ("close", "tb-close")];
    for (i, (action, name)) in buttons.iter().enumerate() {
        let b = Rect::from_min_size(pos2(controls.left() + i as f32 * 46.0, controls.top()), vec2(46.0, controls.height()));
        let id = Id::new("tb").with(action);
        let resp = ui.interact(b, id, Sense::click());
        let close = *action == "close";
        let (bg, fg) = match (resp.hovered(), close) {
            (true, true) => (egui::Color32::from_rgb(0xc4, 0x2b, 0x1c), kit::WHITE),
            (true, false) => (SURFACE_3, TEXT),
            _ => (egui::Color32::TRANSPARENT, MUTED),
        };
        p.rect_filled(b, 0, bg);
        kit::icon(&p, name, b.center(), 11.0, fg);
        if resp.clicked() {
            window_action(ui.ctx(), action);
        }
    }
}

fn toggle_max(ctx: &egui::Context) {
    let max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    ctx.send_viewport_cmd(ViewportCommand::Maximized(!max));
}

fn window_action(ctx: &egui::Context, action: &str) {
    match action {
        "minimize" => ctx.send_viewport_cmd(ViewportCommand::Minimized(true)),
        "maximize" => toggle_max(ctx),
        _ => ctx.send_viewport_cmd(ViewportCommand::Close),
    }
}

fn nav_item(app: &mut App, ui: &Ui, r: Rect, view: View, label: &str, icon: &'static str) {
    let id = Id::new("nav").with(label);
    let resp = kit::hit(ui, id, r);
    let p = ui.painter();
    let active = app.view == view;
    let bg = match (active, resp.hovered()) {
        (true, _) => Some(SURFACE_3),
        (false, true) => Some(SURFACE_2),
        _ => None,
    };
    if let Some(bg) = bg {
        kit::round_rect(p, r, kit::R, bg, None);
    }

    if active {
        let bar = Rect::from_min_size(pos2(r.left() - 10.0, r.top() + 9.0), vec2(3.0, r.height() - 18.0));
        p.rect_filled(bar, kit::radius(0, 3, 0, 3), kit::ACCENT);
    }

    let color = match active || resp.hovered() {
        true => TEXT,
        false => MUTED,
    };
    let mid = r.center().y;
    kit::icon(p, icon, pos2(r.left() + 18.5, mid), 17.0, color);
    kit::text_mid(p, r.left() + 38.0, mid, label, &st(13.0, 500, color));

    if view == View::Console && app.store.any_status("running") {
        p.circle_filled(pos2(r.right() - 13.5, mid), 3.5, kit::OK);
    }

    if view == View::Instances {
        let count = app.store.instances().len().to_string();
        kit::text_right(p, r.right() - 10.0, mid - st(11.5, 400, DIM).line() / 2.0, &count, &st(11.5, 400, DIM));
    }

    if resp.clicked() {
        views::go(app, ui.ctx(), view);
    }
}

fn side_state(app: &App, p: &egui::Painter, right: f32, mid: f32, id: &str) -> f32 {
    match app.store.status(id) {
        Some("installing") => {
            let label = format!("{}%", app.installs.percent(id));
            let s = st(11.5, 600, kit::ACCENT);

            kit::text_right(p, right, mid - s.line() / 2.0, &label, &s)
        }
        Some("preparing") => {
            kit::spin(p, pos2(right - 6.5, mid), 13.0, kit::ACCENT);
            13.0
        }
        Some("running") => {
            p.circle_filled(pos2(right - 3.5, mid), 3.5, kit::OK);
            7.0
        }
        _ => 0.0,
    }
}

fn side_sub(app: &App, inst: &Instance) -> (String, egui::Color32) {
    let started = match app.store.started.get(&inst.id) {
        Some(t) if app.store.status(&inst.id) == Some("running") => *t,
        _ => return (format!("{} · {}", inst.game_version, inst.loader.label()), DIM),
    };

    let ctx = crate::backend::ctx();
    let secs = (ctx.input(|i| i.time) - started).max(0.0) as u64;
    ctx.request_repaint_after(std::time::Duration::from_secs(1));

    (format!("Playing · {}", playtime(secs.max(60))), kit::OK)
}

fn side_instance(app: &mut App, ui: &Ui, r: Rect, inst: &Instance, selected: bool) {
    let id = Id::new("side-inst").with(&inst.id);
    let resp = kit::hit(ui, id, r);
    let p = ui.painter().clone();
    let bg = match (selected, resp.hovered()) {
        (true, _) => Some(SURFACE_3),
        (false, true) => Some(SURFACE_2),
        _ => None,
    };
    if let Some(bg) = bg {
        kit::round_rect(&p, r, kit::R, bg, None);
    }

    let mid = r.center().y;
    let pic = Rect::from_min_size(pos2(r.left() + 5.0, mid - 16.0), vec2(32.0, 32.0));
    art(app, &p, pic, kit::R_SM.into(), inst, Kind::Thumb);

    let state_w = side_state(app, &p, r.right() - 8.0, mid, &inst.id);
    let left = pic.right() + 10.0;
    let max = r.right() - 8.0 - state_w - 10.0 - left;
    let top = r.top() + 5.0;
    kit::text_clip(&p, pos2(left, top), &inst.name, &st(13.0, 550, TEXT), max);
    let (sub, color) = side_sub(app, inst);
    kit::text_clip(&p, pos2(left, top + kit::line_of(13.0)), &sub, &st(11.5, 400, color), max);

    if resp.clicked() {
        app.select_instance(&inst.id);
        views::go(app, ui.ctx(), View::Home);
    }
}

fn side_item_h() -> f32 {
    kit::line_of(13.0) + kit::line_of(11.5) + 10.0
}

fn account_h() -> f32 {
    kit::line_of(13.0) + kit::line_of(11.5) + 18.0
}

fn instance_list(app: &mut App, ui: &mut Ui, view: Rect) {
    let list: Vec<Instance> = app.store.instances().to_vec();
    let sel = app.store.selected().map(|i| i.id);

    scroll::area(ui, Id::new("side-list"), view, |ui, area| {
        if list.is_empty() {
            let s = st(12.5, 400, DIM);
            kit::text(ui.painter(), pos2(view.left() + 10.0, view.top() + 8.0 - area.offset), "Nothing here yet", &s);

            return s.line() + 16.0;
        }

        let mut y = view.top() - area.offset;
        for inst in &list {
            let r = Rect::from_min_size(pos2(view.left(), y), vec2(area.width, side_item_h()));
            if r.bottom() >= view.top() && r.top() <= view.bottom() {
                side_instance(app, ui, r, inst, sel.as_deref() == Some(inst.id.as_str()));
            }

            y += side_item_h() + 1.0;
        }

        list.len() as f32 * (side_item_h() + 1.0) - 1.0
    });
}

fn account_card(app: &mut App, ui: &Ui, r: Rect) {
    let id = Id::new("side-account");
    let resp = kit::hit(ui, id, r);
    let p = ui.painter().clone();
    let (bg, border) = match resp.hovered() {
        true => (SURFACE_3, kit::LINE_2),
        false => (SURFACE_2, LINE),
    };
    kit::round_rect(&p, r, kit::R, bg, Some(border));

    let acc = app.store.account();
    let mid = r.center().y;
    let pic = Rect::from_min_size(pos2(r.left() + 9.0, mid - 15.0), vec2(30.0, 30.0));
    p.rect_filled(pic, kit::R_SM, SURFACE_3);
    match &acc {
        Some(a) => crate::skin::head(app, &p, pic, a),
        None => kit::icon(&p, "user", pic.center(), 16.0, MUTED),
    }

    let (name, sub) = match &acc {
        Some(a) => {
            let kind = match a.kind.as_str() {
                "microsoft" => "Microsoft",
                _ => "Offline",
            };

            (a.name.clone(), format!("{kind} account"))
        }
        None => ("No account".to_string(), "Add one to play".to_string()),
    };
    let left = pic.right() + 10.0;
    let max = r.right() - 9.0 - 16.0 - 10.0 - left;
    let top = mid - (kit::line_of(13.0) + kit::line_of(11.5)) / 2.0;
    kit::text_clip(&p, pos2(left, top), &name, &st(13.0, 550, TEXT), max);
    kit::text_clip(&p, pos2(left, top + kit::line_of(13.0)), &sub, &st(11.5, 400, DIM), max);
    kit::icon(&p, "more", pos2(r.right() - 17.0, mid), 16.0, DIM);

    if resp.clicked() {
        crate::accounts::account_menu(app, r);
    }
}

fn sidebar(app: &mut App, ui: &mut Ui, r: Rect) {
    let p = ui.painter().clone();
    p.rect_filled(r, 0, SURFACE);
    p.rect_filled(Rect::from_min_max(pos2(r.right() - 1.0, r.top()), r.max), 0, LINE);

    let left = r.left() + 10.0;
    let right = r.right() - 11.0;
    let mut y = r.top() + 10.0;
    for (view, label, icon) in NAV {
        nav_item(app, ui, Rect::from_min_max(pos2(left, y), pos2(right, y + 34.0)), *view, label, icon);
        y += 35.0;
    }

    let head = Rect::from_min_max(pos2(left, y - 1.0 + 18.0), pos2(right, y - 1.0 + 40.0));
    let s = st(11.0, 600, DIM).ls(0.06);
    kit::text_mid(&p, head.left() + 10.0, head.center().y, "INSTANCES", &s);
    let add = Rect::from_min_size(pos2(head.right() - 4.0 - 22.0, head.top()), vec2(22.0, 22.0));
    let resp = kit::hit(ui, Id::new("side-add"), add);
    if resp.hovered() {
        kit::round_rect(&p, add, kit::R_SM, SURFACE_3, None);
    }

    let color = match resp.hovered() {
        true => TEXT,
        false => MUTED,
    };
    kit::icon(&p, "plus", add.center(), 14.0, color);
    if resp.clicked() {
        open_editor(app, None, None);
    }

    let card = Rect::from_min_max(pos2(left, r.bottom() - 10.0 - account_h()), pos2(right, r.bottom() - 10.0));
    let list = Rect::from_min_max(pos2(left, head.bottom() + 6.0), pos2(right, card.top() - 8.0));
    instance_list(app, ui, list);
    account_card(app, ui, card);
}

pub fn resize_edges(ctx: &egui::Context) {
    let max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    let screen = ctx.screen_rect();
    let pos = match ctx.pointer_hover_pos() {
        Some(p) if !max => p,
        _ => return,
    };

    let dir = edge_dir(screen, pos);
    let dir = match dir {
        Some(d) => d,
        None => return,
    };

    ctx.set_cursor_icon(cursor_for(dir));
    if ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
    }
}

fn edge_dir(screen: Rect, pos: Pos2) -> Option<ResizeDirection> {
    let left = pos.x - screen.left() < EDGE;
    let right = screen.right() - pos.x < EDGE;
    let top = pos.y - screen.top() < EDGE;
    let bottom = screen.bottom() - pos.y < EDGE;

    match (left, right, top, bottom) {
        (true, _, true, _) => Some(ResizeDirection::NorthWest),
        (_, true, true, _) => Some(ResizeDirection::NorthEast),
        (true, _, _, true) => Some(ResizeDirection::SouthWest),
        (_, true, _, true) => Some(ResizeDirection::SouthEast),
        (true, _, _, _) => Some(ResizeDirection::West),
        (_, true, _, _) => Some(ResizeDirection::East),
        (_, _, true, _) => Some(ResizeDirection::North),
        (_, _, _, true) => Some(ResizeDirection::South),
        _ => None,
    }
}

fn cursor_for(dir: ResizeDirection) -> CursorIcon {
    match dir {
        ResizeDirection::NorthWest => CursorIcon::ResizeNorthWest,
        ResizeDirection::NorthEast => CursorIcon::ResizeNorthEast,
        ResizeDirection::SouthWest => CursorIcon::ResizeSouthWest,
        ResizeDirection::SouthEast => CursorIcon::ResizeSouthEast,
        ResizeDirection::West => CursorIcon::ResizeWest,
        ResizeDirection::East => CursorIcon::ResizeEast,
        ResizeDirection::North => CursorIcon::ResizeNorth,
        ResizeDirection::South => CursorIcon::ResizeSouth,
    }
}
