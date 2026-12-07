pub mod console;
pub mod detail;
pub mod home;
pub mod instances;
pub mod settings;

use egui::{Id, Rect, Ui};

use crate::App;
use crate::kit;
use crate::scroll;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum View {
    Home,
    Instances,
    Console,
    Settings,
}

pub const PAGE_MAX: f32 = 1240.0;

pub fn go(app: &mut App, ctx: &egui::Context, view: View) {
    if app.view != view {
        app.view_at = ctx.input(|i| i.time);
    }

    app.view = view;
    if view == View::Home {
        app.detail.forget("jump");
    }

    if view == View::Console {
        app.console.stick = true;
        scroll::to_bottom(ctx, console::LOG_ID.into());
    }
}

pub fn narrow(ctx: &egui::Context) -> bool {
    ctx.screen_rect().width() <= 1100.0
}

pub struct Page {
    pub left: f32,
    pub right: f32,
}

pub fn page(r: Rect, width: f32) -> Page {
    let w = width.min(PAGE_MAX);
    let left = r.left() + (width - w) / 2.0 + 32.0;

    Page { left, right: left + w - 64.0 }
}

pub fn head(ui: &Ui, pg: &Page, top: f32, title: &str, sub: &str) -> f32 {
    let p = ui.painter();
    let t = kit::st(22.0, 650, kit::TEXT).ls(-0.015);
    kit::text(p, egui::pos2(pg.left, top), title, &t);
    let s = kit::st(kit::BASE, 400, kit::MUTED);
    let g = kit::galley_wrap(ui.ctx(), sub, &s, pg.right - pg.left);
    let h = g.rows.len() as f32 * s.line();
    kit::draw_galley(p, egui::pos2(pg.left, top + t.line() + 2.0), g, &s);

    t.line() + 2.0 + h
}

pub fn draw(app: &mut App, ui: &mut Ui, main: Rect) {
    let since = (ui.input(|i| i.time) - app.view_at) as f32;
    let alpha = (since / 0.15).clamp(0.0, 1.0);
    let eased = 1.0 - (1.0 - alpha).powi(2);
    if alpha < 1.0 {
        ui.ctx().request_repaint();
    }

    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(main));
    child.set_clip_rect(main);
    child.multiply_opacity(eased);
    let id = Id::new("view").with(app.view);
    match app.view {
        View::Console => console::draw(app, &mut child, main),
        _ => scroll::area(&mut child, id, main, |ui, area| match app.view {
            View::Home => home::draw(app, ui, main, area),
            View::Instances => instances::draw(app, ui, main, area),
            _ => settings::draw(app, ui, main, area),
        }),
    }
}
