use kiln_core::instance::Instance;
use egui::{Area, Id, Order, Rect, Sense, Ui, pos2, vec2};

use crate::App;
use crate::accounts::{self, AccountForm};
use crate::editor::{self, Editor};
use crate::install;
use crate::microsoft::{self, MsaFlow};
use crate::switcher::{self, Switcher};
use crate::kit::{self, BASE, Btn, LINE, LINE_2, MUTED, SURFACE, TEXT, btn_spec, st};

type Yes = Box<dyn FnOnce(&mut App)>;

pub struct Confirm {
    title: String,
    body: String,
    ok: String,
    yes: Option<Yes>,
}

pub enum Modal {
    Editor(Box<Editor>),
    Install(Instance),
    Account(AccountForm),
    Confirm(Confirm),
    Microsoft(Box<MsaFlow>),
    Switcher(Switcher),
}

impl Modal {
    pub fn confirm(title: &str, body: &str, ok: &str, yes: impl FnOnce(&mut App) + 'static) -> Modal {
        Modal::Confirm(Confirm { title: title.to_string(), body: body.to_string(), ok: ok.to_string(), yes: Some(Box::new(yes)) })
    }

    pub fn account(reason: &str) -> Modal {
        Modal::Account(AccountForm::new(reason))
    }

    fn width(&self) -> f32 {
        match self {
            Modal::Editor(_) => 860.0,
            Modal::Install(_) => 520.0,
            Modal::Microsoft(_) => 460.0,
            Modal::Switcher(_) => 480.0,
            _ => 420.0,
        }
    }
}

#[derive(Default)]
pub struct Overlay {
    pub modal: Option<Modal>,
    generation: u64,
    open: bool,
    height: f32,
}

impl App {
    pub fn open_modal(&mut self, m: Modal) {
        self.overlay.modal = Some(m);
        self.overlay.generation += 1;
        self.overlay.open = true;
        self.overlay.height = 0.0;
        self.menu = None;
    }

    pub fn close_modal(&mut self) {
        self.overlay.open = false;
        self.overlay.generation += 1;
    }

    pub fn modal_shown(&self) -> bool {
        self.overlay.open && self.overlay.modal.is_some()
    }
}

pub struct Head<'a> {
    pub title: &'a str,
    pub close: bool,
}

pub fn head(ui: &Ui, r: Rect, h: &Head) -> (f32, bool) {
    let s = st(16.0, 600, TEXT);
    let line = match h.close {
        true => s.line().max(30.0),
        false => s.line(),
    };
    let mid = r.top() + 16.0 + line / 2.0;
    kit::text_mid(ui.painter(), r.left() + 18.0, mid, h.title, &s);

    if !h.close {
        return (16.0 + line, false);
    }

    let btn = Rect::from_center_size(pos2(r.right() - 18.0 - 15.0, mid), vec2(30.0, 30.0));
    let hit = kit::icon_btn(ui, Id::new("modal-x"), btn, "x", 15.0);

    (16.0 + line, hit.clicked())
}

pub fn foot_rect(r: Rect, bottom: f32) -> Rect {
    Rect::from_min_max(pos2(r.left(), bottom - foot_h()), pos2(r.right(), bottom))
}

pub fn foot_h() -> f32 {
    12.0 + 34.0 + 12.0 + 1.0
}

pub fn foot_line(ui: &Ui, r: Rect) {
    kit::spacer_line(ui.painter(), r.top(), r.left(), r.right(), LINE);
}

pub struct Buttons<'a> {
    pub ghost: &'a str,
    pub main: &'a str,
    pub kind: Btn,
    pub icon: Option<&'static str>,
}

pub fn foot_buttons(ui: &Ui, r: Rect, b: &Buttons) -> (bool, bool) {
    let mid = r.top() + 1.0 + 12.0 + 17.0;
    let ghost = btn_spec(Btn::Ghost, b.ghost);
    if b.main.is_empty() {
        let (no, _) = kit::btn_right(ui, Id::new("modal-ghost"), r.right() - 18.0, mid, &ghost);

        return (no.clicked(), false);
    }

    let mut spec = btn_spec(b.kind, b.main);
    if let Some(i) = b.icon {
        spec = spec.icon(i);
    }

    let (main, mr) = kit::btn_right(ui, Id::new("modal-main"), r.right() - 18.0, mid, &spec);
    let (no, _) = kit::btn_right(ui, Id::new("modal-ghost"), mr.left() - 8.0, mid, &ghost);

    (no.clicked(), main.clicked())
}

pub fn wrap(ui: &Ui, pos: egui::Pos2, width: f32, text: &str, s: &kit::Style) -> f32 {
    let g = kit::galley_wrap(ui.ctx(), text, s, width);
    let h = g.rows.len() as f32 * s.line();
    kit::draw_galley(ui.painter(), pos, g, s);

    h
}

fn confirm(app: &mut App, ui: &mut Ui, r: Rect, c: &mut Confirm) -> f32 {
    let (top, _) = head(ui, r, &Head { title: &c.title, close: false });
    let body = wrap(ui, pos2(r.left() + 18.0, r.top() + top + 16.0), r.width() - 36.0, &c.body, &st(BASE, 400, MUTED));
    let h = top + 16.0 + body + 16.0 + foot_h();
    let foot = foot_rect(r, r.top() + h);
    foot_line(ui, foot);

    let b = Buttons { ghost: "Cancel", main: &c.ok, kind: Btn::Danger, icon: None };
    let (no, yes) = foot_buttons(ui, foot, &b);
    if no {
        app.close_modal();
    }

    if yes {
        app.close_modal();
        if let Some(f) = c.yes.take() {
            f(app);
        }
    }

    h
}

fn content(app: &mut App, ui: &mut Ui, r: Rect, m: &mut Modal, max_h: f32) -> f32 {
    match m {
        Modal::Editor(ed) => editor::draw(app, ui, r, ed, max_h),
        Modal::Install(inst) => install::draw(app, ui, r, inst),
        Modal::Account(f) => accounts::modal(app, ui, r, f),
        Modal::Confirm(c) => confirm(app, ui, r, c),
        Modal::Microsoft(f) => microsoft::draw(app, ui, r, f),
        Modal::Switcher(s) => switcher::draw(app, ui, r, s),
    }
}

pub fn draw(app: &mut App, ctx: &egui::Context) {
    let t = ctx.animate_bool_with_time(Id::new("overlay-open"), app.overlay.open, 0.12);
    if t == 0.0 && !app.overlay.open {
        app.overlay.modal = None;
        return;
    }

    let mut m = match app.overlay.modal.take() {
        Some(m) => m,
        None => return,
    };

    let generation = app.overlay.generation;
    let screen = ctx.screen_rect();
    let shade = Rect::from_min_max(pos2(0.0, crate::shell::TITLE_H), screen.max);
    let w = m.width().min(screen.width() - 80.0);
    let max_h = screen.height() - 100.0;
    let h = app.overlay.height.min(max_h);
    let top = shade.center().y - h / 2.0;
    let r = Rect::from_min_size(pos2(shade.center().x - w / 2.0, top), vec2(w, h.max(1.0)));
    let closing = !app.overlay.open;

    Area::new(Id::new("overlay")).order(Order::Foreground).fixed_pos(shade.min).show(ctx, |ui| {
        ui.set_opacity(t);
        ui.set_min_size(shade.size());
        let p = ui.painter().clone();
        p.rect_filled(shade, 0, kit::rgba(0, 0, 0, 0.55));
        let bg = ui.interact(shade, Id::new("overlay-bg"), Sense::click());
        kit::shadow(&p, r, 10, 20, 60, 0.5);
        p.rect(r, 10, SURFACE, egui::Stroke::new(1.0, LINE_2), egui::StrokeKind::Inside);
        ui.interact(r, Id::new("modal-bg"), Sense::click());

        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r));
        child.set_clip_rect(r.shrink(1.0));
        let inner = Rect::from_min_size(r.min + vec2(1.0, 1.0), vec2(w - 2.0, (h - 2.0).max(0.0)));
        let full = content(app, &mut child, inner, &mut m, max_h - 2.0) + 2.0;
        p.rect_stroke(r, 10, egui::Stroke::new(1.0, LINE_2), egui::StrokeKind::Inside);
        if (full - app.overlay.height).abs() > 0.5 {
            app.overlay.height = full;
            ctx.request_repaint();
        }

        let pressed_out = bg.is_pointer_button_down_on() && ctx.input(|i| i.pointer.any_pressed());
        let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if !closing && (pressed_out || escape) {
            app.close_modal();
        }

        if closing {
            ui.interact(screen, Id::new("overlay-block"), Sense::click_and_drag());
        }
    });

    let replaced = app.overlay.generation != generation && app.overlay.open;
    if !replaced {
        app.overlay.modal = Some(m);
    }
}
