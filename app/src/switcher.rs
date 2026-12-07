use egui::{Id, Key, Modifiers, Rect, Ui, pos2, vec2};
use kiln_core::instance::Instance;

use crate::App;
use crate::common::art;
use crate::editor::open_editor;
use crate::kit::{self, DIM, LINE, MUTED, TEXT, st};
use crate::modals::Modal;
use crate::scene::Kind;
use crate::views::{self, View};

const ROW: f32 = 48.0;
const MAX_ROWS: usize = 8;

#[derive(Default)]
pub struct Switcher {
    query: String,
    sel: usize,
    focused: bool,
}

pub fn shortcuts(app: &mut App, ctx: &egui::Context) {
    let switcher_open = matches!(app.overlay.modal, Some(Modal::Switcher(_))) && app.modal_shown();
    if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::K)) {
        match switcher_open {
            true => app.close_modal(),
            false => app.open_modal(Modal::Switcher(Switcher::default())),
        }
        return;
    }

    let free = !app.modal_shown() && app.menu.is_none() && ctx.memory(|m| m.focused().is_none());
    if !free {
        return;
    }

    if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::N)) {
        open_editor(app, None, None);
        return;
    }

    let enter = app.view == View::Home && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
    if let Some(inst) = app.store.selected().filter(|_| enter) {
        app.play(inst);
    }
}

fn matches(app: &App, query: &str) -> Vec<Instance> {
    let q = query.trim().to_lowercase();
    let mut list: Vec<Instance> = app
        .store
        .instances()
        .iter()
        .filter(|i| q.is_empty() || i.name.to_lowercase().contains(&q) || i.game_version.contains(&q) || i.loader.label().to_lowercase().contains(&q))
        .cloned()
        .collect();
    list.sort_by(|a, b| b.last_played.cmp(&a.last_played));
    list.truncate(MAX_ROWS);

    list
}

fn keys(ui: &Ui, s: &mut Switcher, len: usize) -> bool {
    let (up, down, enter) = ui.input_mut(|i| {
        (i.consume_key(Modifiers::NONE, Key::ArrowUp), i.consume_key(Modifiers::NONE, Key::ArrowDown), i.consume_key(Modifiers::NONE, Key::Enter))
    });
    if len == 0 {
        return false;
    }

    if up {
        s.sel = (s.sel + len - 1) % len;
    }

    if down {
        s.sel = (s.sel + 1) % len;
    }

    enter
}

fn pick(app: &mut App, ctx: &egui::Context, inst: &Instance) {
    app.close_modal();
    app.select_instance(&inst.id);
    views::go(app, ctx, View::Home);
}

pub fn draw(app: &mut App, ui: &mut Ui, r: Rect, s: &mut Switcher) -> f32 {
    let id = Id::new("switcherQuery");
    let before = s.query.clone();
    let field = kit::Field { pad_left: 36.0, bg: kit::SURFACE, ..kit::field(&mut s.query, "Jump to an instance…") };
    let input_r = Rect::from_min_size(r.min + vec2(12.0, 12.0), vec2(r.width() - 24.0, 40.0));
    let resp = kit::input(ui, id, input_r, field);
    kit::icon(ui.painter(), "search", pos2(input_r.left() + 18.0, input_r.center().y), 16.0, DIM);
    if !s.focused {
        resp.request_focus();
        s.focused = true;
    }

    if s.query != before {
        s.sel = 0;
    }

    let list = matches(app, &s.query);
    let go = keys(ui, s, list.len());
    let mut y = input_r.bottom() + 10.0;
    ui.painter().hline(r.x_range(), y, egui::Stroke::new(1.0, LINE));
    y += 6.0;

    if list.is_empty() {
        kit::text_center(ui.painter(), pos2(r.center().x, y + 14.0), "No instances match", &st(13.0, 400, MUTED));
        return y + 50.0 - r.top();
    }

    for (idx, inst) in list.iter().enumerate() {
        let row = Rect::from_min_size(pos2(r.left() + 6.0, y), vec2(r.width() - 12.0, ROW));
        let hit = kit::hit(ui, Id::new("switcherRow").with(&inst.id), row);
        if hit.hovered() && ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO) {
            s.sel = idx;
        }

        row_body(app, ui, row, inst, idx == s.sel);
        if hit.clicked() || (go && idx == s.sel) {
            pick(app, ui.ctx(), inst);
        }

        y += ROW;
    }

    y + 6.0 - r.top()
}

fn row_body(app: &mut App, ui: &Ui, row: Rect, inst: &Instance, on: bool) {
    let p = ui.painter().clone();
    if on {
        kit::round_rect(&p, row, kit::R, kit::SURFACE_3, None);
    }

    let pic = Rect::from_min_size(pos2(row.left() + 8.0, row.center().y - 15.0), vec2(30.0, 30.0));
    art(app, &p, pic, kit::R_SM.into(), inst, Kind::Thumb);
    let name = st(13.5, 550, TEXT);
    let sub = st(11.5, 400, DIM);
    let top = row.center().y - (name.line() + sub.line()) / 2.0;
    kit::text(&p, pos2(pic.right() + 12.0, top), &inst.name, &name);
    kit::text(&p, pos2(pic.right() + 12.0, top + name.line()), &format!("{} · {}", inst.game_version, inst.loader.label()), &sub);
    if on {
        kit::text_right(&p, row.right() - 12.0, row.center().y - sub.line() / 2.0, "Enter ↵", &sub);
    }
}
