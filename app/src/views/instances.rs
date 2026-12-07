use egui::{Id, Rect, Shape, Stroke, StrokeKind, Ui, pos2, vec2};
use kiln_core::instance::{Instance, Loader};

use super::{head, page};
use crate::App;
use crate::common::{art, playtime};
use crate::editor::open_editor;
use crate::kit::{self, ACCENT, Btn, LINE, LINE_2, MUTED, SURFACE, SURFACE_3, TEXT, btn_spec, st};
use crate::menu;
use crate::scene::Kind;
use crate::scroll::Area;

const LOADERS: [Loader; 5] = [Loader::Vanilla, Loader::Fabric, Loader::Quilt, Loader::Forge, Loader::NeoForge];
const CARD_MIN: f32 = 230.0;
const ART_H: f32 = 104.0;

pub struct Filters {
    pub text: String,
    pub kind: String,
}

impl Default for Filters {
    fn default() -> Self {
        Filters { text: String::new(), kind: "all".to_string() }
    }
}

fn kinds(all: &[Instance]) -> Vec<(&'static str, &'static str)> {
    let used = LOADERS.into_iter().filter(|l| all.iter().any(|i| i.loader == *l));

    std::iter::once(("all", "All")).chain(used.map(|l| (l.label(), l.label()))).collect()
}

fn kind_ok(kind: &str, i: &Instance) -> bool {
    kind == "all" || i.loader.label() == kind
}

fn card_h() -> f32 {
    let body = (kit::line_of(14.0) + 1.0 + kit::line_of(12.0)).max(34.0);

    ART_H + 11.0 + body + 12.0 + 2.0
}

pub fn draw(app: &mut App, ui: &mut Ui, main: Rect, area: &Area) -> f32 {
    let pg = page(main, area.width);
    let top = main.top() - area.offset + 28.0;
    let all: Vec<Instance> = app.store.instances().to_vec();
    let plural = match all.len() {
        1 => "",
        _ => "s",
    };
    let sub = format!("{} instance{plural}", all.len());
    let head_h = head(ui, &pg, top, "Instances", &sub);

    let spec = btn_spec(Btn::Accent, "New instance").icon("plus");
    let (resp, _) = kit::btn_right(ui, Id::new("instNew"), pg.right, top + head_h - 17.0, &spec);
    if resp.clicked() {
        open_editor(app, None, None);
    }

    let bar_top = top + head_h + 20.0;
    toolbar(app, ui, pg.left, bar_top, &kinds(&all));

    let text = app.filters.text.trim().to_lowercase();
    let kind = app.filters.kind.clone();
    let list: Vec<&Instance> = all
        .iter()
        .filter(|i| kind_ok(&kind, i))
        .filter(|i| text.is_empty() || format!("{} {}", i.name, i.game_version).to_lowercase().contains(&text))
        .collect();

    let grid_top = bar_top + 34.0 + 16.0;
    let grid_h = grid(app, ui, pg.left, pg.right, grid_top, &list);

    grid_top + grid_h + 36.0 - (main.top() - area.offset)
}

fn toolbar(app: &mut App, ui: &mut Ui, left: f32, top: f32, kinds: &[(&str, &str)]) {
    if !kinds.iter().any(|(k, _)| *k == app.filters.kind) {
        app.filters.kind = "all".to_string();
    }

    let search = Rect::from_min_size(pos2(left, top), vec2(260.0, 34.0));
    let field = kit::Field { pad_left: 31.0, ..kit::field(&mut app.filters.text, "Search instances") };
    kit::input(ui, Id::new("instSearch"), search, field);
    kit::icon(ui.painter(), "search", pos2(search.left() + 17.0, search.center().y), 14.0, kit::DIM);

    let chips = kit::Chips { items: kinds, on: &app.filters.kind, size: 12.5, height: 26.0, pad: 10.0 };
    let (picked, _) = kit::chips(ui, Id::new("instKinds"), pos2(search.right() + 10.0, top + 1.0), &chips);
    if let Some(k) = picked {
        app.filters.kind = k;
    }
}

fn grid(app: &mut App, ui: &Ui, left: f32, right: f32, top: f32, list: &[&Instance]) -> f32 {
    let width = right - left;
    let cols = ((width + 12.0) / (CARD_MIN + 12.0)).floor().max(1.0) as usize;
    let cw = (width - 12.0 * (cols as f32 - 1.0)) / cols as f32;
    let selected = app.store.selected().map(|i| i.id);
    let count = list.len() + 1;
    let rows = count.div_ceil(cols);
    let ch = card_h();

    for (i, inst) in list.iter().enumerate() {
        let r = Rect::from_min_size(pos2(left + (i % cols) as f32 * (cw + 12.0), top + (i / cols) as f32 * (ch + 12.0)), vec2(cw, ch));
        card(app, ui, r, inst, selected.as_deref() == Some(inst.id.as_str()));
    }

    let i = list.len();
    let r = Rect::from_min_size(pos2(left + (i % cols) as f32 * (cw + 12.0), top + (i / cols) as f32 * (ch + 12.0)), vec2(cw, ch));
    new_card(app, ui, r);

    rows as f32 * ch + (rows as f32 - 1.0) * 12.0
}

fn card(app: &mut App, ui: &Ui, r: Rect, inst: &Instance, selected: bool) {
    let id = Id::new("card").with(&inst.id);
    let resp = ui.interact(r, id, egui::Sense::click());
    let p = ui.painter().clone();
    let hovered = resp.hovered() || ui.rect_contains_pointer(r);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    let border = match (selected, hovered) {
        (true, _) => kit::accent_line(),
        (false, true) => LINE_2,
        _ => LINE,
    };
    kit::round_rect(&p, r, kit::R_LG, SURFACE, None);
    let pic = Rect::from_min_max(r.min + vec2(1.0, 1.0), pos2(r.right() - 1.0, r.top() + 1.0 + ART_H));
    art(app, &p, pic, kit::radius(8, 8, 0, 0), inst, Kind::Thumb);
    p.add(Shape::Rect(egui::epaint::RectShape::stroke(r, kit::R_LG, Stroke::new(1.0, border), StrokeKind::Inside)));

    let status = app.store.status(&inst.id).map(str::to_string);
    let live = status.as_deref() == Some("running");
    if live {
        live_dot(&p, pos2(pic.left() + 9.0, pic.top() + 9.0));
    }

    let more = Rect::from_min_size(pos2(pic.right() - 6.0 - 30.0, pic.top() + 6.0), vec2(30.0, 30.0));
    let mut handled = false;
    if hovered {
        kit::round_rect(&p, more, kit::R, kit::rgba(18, 17, 16, 0.7), None);
        if kit::icon_btn(ui, id.with("more"), more, "more", 15.0).clicked() {
            menu::instance_menu(app, more, inst.clone());
            handled = true;
        }
    }

    let body_top = pic.bottom() + 11.0;
    let play = Rect::from_min_size(pos2(r.right() - 1.0 - 12.0 - 34.0, body_top + (card_h() - ART_H - 25.0 - 34.0) / 2.0), vec2(34.0, 34.0));
    handled |= play_button(app, ui, play, inst, status.as_deref());

    let left = r.left() + 13.0;
    let max = play.left() - 10.0 - left;
    let info_h = kit::line_of(14.0) + 1.0 + kit::line_of(12.0);
    let info_top = play.center().y - info_h / 2.0;
    kit::text_clip(&p, pos2(left, info_top), &inst.name, &st(14.0, 600, TEXT), max);
    let played = match inst.last_played {
        Some(_) => playtime(inst.playtime),
        None => "Never played".to_string(),
    };
    let sub = format!("{} · {} · {played}", inst.game_version, inst.loader.label());
    kit::text_clip(&p, pos2(left, info_top + kit::line_of(14.0) + 1.0), &sub, &st(12.0, 400, MUTED), max);

    if handled {
        return;
    }

    if resp.double_clicked() {
        app.play(inst.clone());
        return;
    }

    if resp.clicked() {
        app.select_instance(&inst.id);
    }
}

fn live_dot(p: &egui::Painter, pos: egui::Pos2) {
    let s = st(11.0, 400, TEXT);
    let w = kit::width(p.ctx(), "Running", &s) + 14.0 + 12.0;
    let r = Rect::from_min_size(pos, vec2(w, s.line() + 4.0));
    kit::round_rect(p, r, 4, kit::rgba(18, 17, 16, 0.8), None);
    p.circle_filled(pos2(r.left() + 10.0, r.center().y), 3.0, kit::OK);
    kit::text_mid(p, r.left() + 19.0, r.center().y, "Running", &s);
}

fn play_button(app: &mut App, ui: &Ui, r: Rect, inst: &Instance, status: Option<&str>) -> bool {
    let id = Id::new("cardPlay").with(&inst.id);
    let resp = kit::hit(ui, id, r);
    let p = ui.painter();
    let live = status == Some("running");
    let busy = status.is_some();
    let fill = match (busy, resp.hovered()) {
        (true, _) => SURFACE_3,
        (false, true) => kit::ACCENT_HOVER,
        _ => ACCENT,
    };
    kit::round_rect(p, r, kit::R, fill, None);

    match (live, busy) {
        (true, _) => kit::icon(p, "stop", r.center(), 13.0, kit::ERR),
        (false, true) => kit::spin(p, r.center(), 15.0, kit::ERR),
        _ => kit::icon(p, "play", r.center(), 13.0, kit::WHITE),
    }

    if resp.clicked() {
        app.play(inst.clone());
    }

    resp.clicked()
}

fn new_card(app: &mut App, ui: &Ui, r: Rect) {
    let id = Id::new("instNewCard");
    let resp = kit::hit(ui, id, r);
    let p = ui.painter();
    let (border, color) = match resp.hovered() {
        true => (MUTED, TEXT),
        false => (LINE_2, MUTED),
    };
    dashed(p, r, border);

    let s = st(kit::BASE, 400, color);
    let w = 20.0 + 8.0 + kit::width(ui.ctx(), "New instance", &s);
    let x = r.center().x - w / 2.0;
    kit::icon(p, "plus", pos2(x + 10.0, r.center().y), 20.0, color);
    kit::text_mid(p, x + 28.0, r.center().y, "New instance", &s);

    if resp.clicked() {
        open_editor(app, None, None);
    }
}

fn dashed(p: &egui::Painter, r: Rect, color: egui::Color32) {
    let r = r.shrink(0.5);
    let rad = kit::R_LG as f32 - 0.5;
    let mut pts = Vec::new();
    let corners = [(r.right() - rad, r.top() + rad, -90.0f32), (r.right() - rad, r.bottom() - rad, 0.0), (r.left() + rad, r.bottom() - rad, 90.0), (r.left() + rad, r.top() + rad, 180.0)];
    for (cx, cy, start) in corners {
        for k in 0..=6 {
            let a = (start + k as f32 * 15.0).to_radians();
            pts.push(pos2(cx + a.cos() * rad, cy + a.sin() * rad));
        }
    }

    pts.push(pts[0]);
    let stroke = Stroke::new(1.0, color);
    for seg in Shape::dashed_line(&pts, stroke, 3.0, 3.0) {
        p.add(seg);
    }
}
