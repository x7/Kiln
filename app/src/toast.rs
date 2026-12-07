use egui::{Area, Id, Order, Rect, pos2, vec2};

use crate::App;
use crate::kit::{self, LINE_2, SURFACE_2, TEXT, st};

const WIDTH: f32 = 360.0;
const FADE_IN: f64 = 0.15;
const FADE_OUT: f64 = 0.2;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Ok,
    Err,
    Info,
}

type Action = Box<dyn FnOnce(&mut App)>;

pub struct Toast {
    id: u64,
    msg: String,
    kind: Kind,
    born: f64,
    life: f64,
    action: Option<(String, Option<Action>)>,
}

impl Kind {
    fn look(self) -> (&'static str, egui::Color32) {
        match self {
            Kind::Ok => ("check", kit::OK),
            Kind::Err => ("alert", kit::ERR),
            Kind::Info => ("info", kit::MUTED),
        }
    }
}

impl App {
    pub fn toast(&mut self, msg: &str, kind: Kind, ms: u32) {
        let now = crate::backend::ctx().input(|i| i.time);
        let id = self.toasts.last().map(|t| t.id + 1).unwrap_or(0);
        self.toasts.push(Toast { id, msg: msg.to_string(), kind, born: now, life: ms as f64 / 1000.0, action: None });
    }

    pub fn toast_with(&mut self, msg: &str, kind: Kind, ms: u32, label: &str, run: impl FnOnce(&mut App) + 'static) {
        self.toast(msg, kind, ms);
        if let Some(t) = self.toasts.last_mut() {
            t.action = Some((label.to_string(), Some(Box::new(run))));
        }
    }
}

fn run_action(app: &mut App, id: u64) {
    let t = match app.toasts.iter_mut().find(|t| t.id == id) {
        Some(t) => t,
        None => return,
    };

    t.life = 0.0;
    let run = t.action.as_mut().and_then(|(_, r)| r.take());
    if let Some(run) = run {
        run(app);
    }
}

fn opacity(t: &Toast, now: f64) -> f32 {
    let age = now - t.born;
    let fade_in = (age / FADE_IN).min(1.0);
    let fade_out = 1.0 - ((age - t.life) / FADE_OUT).clamp(0.0, 1.0);

    (fade_in.min(fade_out)) as f32
}

pub fn draw(app: &mut App, ctx: &egui::Context) {
    let now = ctx.input(|i| i.time);
    app.toasts.retain(|t| now - t.born < t.life + FADE_OUT);
    if app.toasts.is_empty() {
        return;
    }

    let screen = ctx.screen_rect();
    let s = st(13.0, 400, TEXT);
    let link = st(13.0, 600, kit::ACCENT);
    let mut bottom = screen.bottom() - 16.0;
    let mut fired = None;

    for t in app.toasts.iter().rev() {
        let label = t.action.as_ref().map(|(l, _)| l.clone()).unwrap_or_default();
        let aw = match label.is_empty() {
            true => 0.0,
            false => kit::width(ctx, &label, &link) + 16.0,
        };
        let g = kit::galley_wrap(ctx, &t.msg, &s, WIDTH - 24.0 - 26.0 - aw);
        let text_w = g.size().x;
        let h = g.rows.len() as f32 * s.line() + 20.0 + 2.0;
        let w = text_w + 24.0 + 26.0 + 2.0 + aw;
        let r = Rect::from_min_size(pos2(screen.right() - 16.0 - w, bottom - h), vec2(w, h));
        bottom -= h + 8.0;

        let alpha = opacity(t, now);
        Area::new(Id::new("toast").with(t.id)).order(Order::Debug).fixed_pos(r.min).interactable(aw > 0.0).show(ctx, |ui| {
            ui.set_opacity(alpha);
            let p = ui.painter();
            kit::shadow(p, r, kit::R_LG, 8, 24, 0.4);
            kit::round_rect(p, r, kit::R_LG, SURFACE_2, Some(LINE_2));
            let (name, color) = t.kind.look();
            kit::icon(p, name, pos2(r.left() + 13.0 + 8.0, r.top() + 11.0 + 1.0 + 8.0), 16.0, color);
            kit::draw_galley(p, pos2(r.left() + 13.0 + 26.0, r.top() + 11.0), g, &s);
            if aw == 0.0 {
                return;
            }

            let hit = Rect::from_min_max(pos2(r.right() - aw - 4.0, r.top()), r.max);
            let resp = kit::hit(ui, Id::new("toastAct").with(t.id), hit);
            let color = match resp.hovered() {
                true => kit::ACCENT_HOVER,
                false => kit::ACCENT,
            };
            kit::text_mid(ui.painter(), hit.left() + 6.0, r.top() + 11.0 + s.line() / 2.0, &label, &link.color(color));
            if resp.clicked() {
                fired = Some(t.id);
            }
        });
    }

    if let Some(id) = fired {
        run_action(app, id);
    }

    ctx.request_repaint();
}
