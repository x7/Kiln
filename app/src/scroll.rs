use egui::{Color32, CursorIcon, Id, Pos2, Rect, Sense, Ui, UiBuilder, pos2, vec2};

const BAR: f32 = 10.0;
const MIN_THUMB: f32 = 18.0;

#[derive(Clone, Copy, Default)]
struct State {
    offset: f32,
    content: f32,
    grab: Option<f32>,
    active: f64,
}

const LINGER: f64 = 1.0;
const FADE: f64 = 0.3;

pub struct Area {
    pub offset: f32,
    pub width: f32,
}

#[derive(Clone, Copy)]
struct Hit {
    id: Id,
    view: Rect,
    up: bool,
    down: bool,
}

#[derive(Clone, Default)]
struct Hits {
    pass: u64,
    now: Vec<Hit>,
    last: Vec<Hit>,
}

fn hits_id() -> Id {
    Id::new("scroll-hits")
}

fn record(ui: &Ui, hit: Hit) {
    let pass = ui.ctx().cumulative_pass_nr();
    ui.ctx().data_mut(|d| {
        let h = d.get_temp_mut_or_default::<Hits>(hits_id());
        if h.pass != pass {
            h.last = std::mem::take(&mut h.now);
            h.pass = pass;
        }

        h.now.push(hit);
    });
}

fn inner_takes(ui: &Ui, id: Id, view: Rect, at: Pos2, delta: f32) -> bool {
    let hits = ui.ctx().data(|d| d.get_temp::<Hits>(hits_id())).unwrap_or_default();
    let prev = match hits.pass == ui.ctx().cumulative_pass_nr() {
        true => hits.last,
        false => hits.now,
    };
    let can = |h: &Hit| match delta > 0.0 {
        true => h.up,
        false => h.down,
    };

    prev.iter().any(|h| h.id != id && h.view.contains(at) && h.view.area() < view.area() && can(h))
}

fn load(ui: &Ui, id: Id) -> State {
    ui.ctx().data(|d| d.get_temp::<State>(id)).unwrap_or_default()
}

fn store(ui: &Ui, id: Id, s: State) {
    ui.ctx().data_mut(|d| d.insert_temp(id, s));
}

pub fn reset(ctx: &egui::Context, id: Id) {
    ctx.data_mut(|d| d.remove::<State>(id));
}

pub fn to_bottom(ctx: &egui::Context, id: Id) {
    ctx.data_mut(|d| {
        let s = d.get_temp_mut_or_default::<State>(id);
        s.offset = f32::MAX;
    });
}

pub fn at_bottom(ctx: &egui::Context, id: Id, view_h: f32, slack: f32) -> bool {
    let s = ctx.data(|d| d.get_temp::<State>(id)).unwrap_or_default();

    s.content - s.offset - view_h < slack
}

pub fn set_offset(ctx: &egui::Context, id: Id, offset: f32) {
    ctx.data_mut(|d| d.get_temp_mut_or_default::<State>(id).offset = offset);
}

fn wheel(ui: &Ui, id: Id, view: Rect) -> f32 {
    let at = match ui.ctx().pointer_hover_pos().filter(|p| view.contains(*p)) {
        Some(p) => p,
        None => return 0.0,
    };

    if ui.ctx().layer_id_at(at) != Some(ui.layer_id()) {
        return 0.0;
    }

    let delta = ui.ctx().input(|i| i.smooth_scroll_delta.y);
    if delta == 0.0 || inner_takes(ui, id, view, at, delta) {
        return 0.0;
    }

    delta
}

fn thumb_rect(view: Rect, s: &State) -> Rect {
    let len = (view.height() * view.height() / s.content).max(MIN_THUMB);
    let travel = view.height() - len;
    let max = (s.content - view.height()).max(1.0);
    let top = view.top() + travel * (s.offset / max);

    Rect::from_min_size(pos2(view.right() - BAR + 3.0, top + 3.0), vec2(BAR - 6.0, len - 6.0))
}

fn visibility(ui: &Ui, view: Rect, s: &mut State) -> f32 {
    let now = ui.input(|i| i.time);
    let moved = ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO) && ui.rect_contains_pointer(view);
    if moved || s.grab.is_some() {
        s.active = now;
    }

    let idle = now - s.active - LINGER;
    if idle < FADE {
        ui.ctx().request_repaint();
    }

    (1.0 - idle / FADE).clamp(0.0, 1.0) as f32
}

fn bar(ui: &Ui, id: Id, view: Rect, s: &mut State) {
    let alpha = visibility(ui, view, s);
    if alpha <= 0.0 {
        return;
    }

    let track = Rect::from_min_max(pos2(view.right() - BAR, view.top()), view.max);
    let resp = ui.interact(track, id.with("bar"), Sense::click_and_drag());
    let thumb = thumb_rect(view, s);
    let max = (s.content - view.height()).max(0.0);
    let travel = view.height() - thumb.height() - 6.0;

    if resp.drag_started() {
        let at = resp.interact_pointer_pos().map(|p| p.y).unwrap_or(thumb.center().y);
        s.grab = Some(match thumb.expand(3.0).y_range().contains(at) {
            true => at - thumb.top(),
            false => thumb.height() / 2.0,
        });
    }

    if let (Some(grab), Some(at)) = (s.grab.filter(|_| resp.dragged()), resp.interact_pointer_pos()) {
        let k = ((at.y - grab - view.top() - 3.0) / travel.max(1.0)).clamp(0.0, 1.0);
        s.offset = k * max;
    }

    if resp.drag_stopped() {
        s.grab = None;
    }

    let hot = resp.hovered() && thumb.expand(3.0).contains(resp.hover_pos().unwrap_or_default()) || s.grab.is_some();
    let color = match hot {
        true => Color32::from_rgb(0x3a, 0x36, 0x33),
        false => Color32::from_rgb(0x2e, 0x2a, 0x28),
    };
    let thumb = thumb_rect(view, s);
    ui.painter().rect_filled(thumb, 2, color.gamma_multiply(alpha));
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::Default);
    }
}

pub fn area(ui: &mut Ui, id: Id, view: Rect, body: impl FnOnce(&mut Ui, &Area) -> f32) {
    let mut s = load(ui, id);
    let max = (s.content - view.height()).max(0.0);
    let delta = wheel(ui, id, view);
    s.offset = (s.offset - delta).clamp(0.0, max);
    if delta != 0.0 {
        s.active = ui.input(|i| i.time);
    }

    let width = view.width();
    let inner = view;
    let mut child = ui.new_child(UiBuilder::new().max_rect(inner).id_salt(id));
    child.set_clip_rect(inner.intersect(ui.clip_rect()));
    let area = Area { offset: s.offset, width };
    let content = body(&mut child, &area);

    let first = s.content == 0.0;
    s.content = content;
    s.offset = s.offset.clamp(0.0, (content - view.height()).max(0.0));
    if content > view.height() + 0.5 {
        bar(ui, id, view, &mut s);
    }

    if first {
        ui.ctx().request_repaint();
    }

    let max = (content - view.height()).max(0.0);
    record(ui, Hit { id, view: view.intersect(ui.clip_rect()), up: s.offset > 0.0, down: s.offset < max - 0.5 });
    store(ui, id, s);
}
