use egui::{Area, Id, Order, Rect, Sense, pos2, vec2};
use kiln_core::instance::Instance;

use crate::App;
use crate::backend;
use crate::editor::open_editor;
use crate::kit::{self, DIM, ERR, LINE, LINE_2, MUTED, SURFACE_2, SURFACE_3, TEXT, st};
use crate::modals::Modal;
use crate::toast::Kind;

type Run = Box<dyn FnOnce(&mut App)>;

pub enum Item {
    Label(String),
    Sep,
    Entry { icon: &'static str, pic: Option<egui::TextureId>, text: String, sub: String, danger: bool, run: Option<Run> },
}

impl Item {
    pub fn entry(icon: &'static str, text: &str, sub: &str, run: impl FnOnce(&mut App) + 'static) -> Item {
        Item::Entry { icon, pic: None, text: text.to_string(), sub: sub.to_string(), danger: false, run: Some(Box::new(run)) }
    }

    pub fn with_pic(mut self, tex: egui::TextureId) -> Item {
        if let Item::Entry { pic, .. } = &mut self {
            *pic = Some(tex);
        }

        self
    }

    pub fn danger(icon: &'static str, text: &str, run: impl FnOnce(&mut App) + 'static) -> Item {
        Item::Entry { icon, pic: None, text: text.to_string(), sub: String::new(), danger: true, run: Some(Box::new(run)) }
    }

    fn height(&self) -> f32 {
        match self {
            Item::Label(_) => 9.0 + st(11.0, 600, DIM).line(),
            Item::Sep => 9.0,
            Item::Entry { .. } => 14.0 + st(13.0, 400, TEXT).line(),
        }
    }

    fn width(&self, ctx: &egui::Context) -> f32 {
        match self {
            Item::Label(l) => 18.0 + kit::width(ctx, l, &st(11.0, 600, DIM)),
            Item::Sep => 0.0,
            Item::Entry { text, sub, .. } => {
                let sub_w = match sub.is_empty() {
                    true => 0.0,
                    false => 9.0 + kit::width(ctx, sub, &st(11.5, 400, DIM)),
                };

                18.0 + 14.0 + 9.0 + kit::width(ctx, text, &st(13.0, 400, TEXT)) + sub_w
            }
        }
    }
}

pub struct Menu {
    anchor: Rect,
    items: Vec<Item>,
    right: bool,
    born: f64,
}

impl App {
    pub fn open_menu(&mut self, anchor: Rect, items: Vec<Item>, right: bool) {
        let born = backend::ctx().input(|i| i.time);
        self.menu = Some(Menu { anchor, items, right, born });
    }
}

fn place(ctx: &egui::Context, m: &Menu, size: egui::Vec2) -> Rect {
    let screen = ctx.screen_rect();
    let left = match m.right {
        true => m.anchor.right() - size.x,
        false => m.anchor.left(),
    };
    let mut top = m.anchor.bottom() + 6.0;
    if top + size.y > screen.bottom() - 10.0 {
        top = m.anchor.top() - size.y - 6.0;
    }

    let left = left.min(screen.right() - size.x - 10.0).max(10.0);

    Rect::from_min_size(pos2(left, top), size)
}

fn entry(ui: &egui::Ui, r: Rect, idx: usize, item: &Item) -> bool {
    let (icon, pic, text, sub, danger) = match item {
        Item::Entry { icon, pic, text, sub, danger, .. } => (*icon, *pic, text, sub, *danger),
        _ => return false,
    };

    let resp = ui.interact(r, Id::new("menu-item").with(idx), Sense::click());
    let p = ui.painter();
    if resp.hovered() {
        kit::round_rect(p, r, 5, SURFACE_3, None);
    }

    let (fg, ic) = match danger {
        true => (ERR, ERR),
        false => (TEXT, MUTED),
    };
    let mid = r.center().y;
    let at = pos2(r.left() + 9.0 + 7.0, mid);
    match pic {
        Some(tex) => crate::common::picture(p, Rect::from_center_size(at, vec2(16.0, 16.0)), egui::CornerRadius::same(3), tex, [8, 8], egui::Color32::WHITE),
        None => kit::icon(p, icon, at, 14.0, ic),
    }
    kit::text_mid(p, r.left() + 32.0, mid, text, &st(13.0, 400, fg));
    if !sub.is_empty() {
        let s = st(11.5, 400, DIM);
        kit::text_right(p, r.right() - 9.0, mid - s.line() / 2.0, sub, &s);
    }

    resp.clicked()
}

pub fn draw(app: &mut App, ctx: &egui::Context) {
    let m = match app.menu.as_mut() {
        Some(m) => m,
        None => return,
    };

    let inner_w = m.items.iter().map(|i| i.width(ctx)).fold(190.0 - 10.0, f32::max);
    let inner_h: f32 = m.items.iter().map(|i| i.height()).sum();
    let rect = place(ctx, m, vec2(inner_w + 10.0, inner_h + 10.0));
    let age = ctx.input(|i| i.time) - m.born;
    let mut picked = None;

    Area::new(Id::new("menu")).order(Order::Tooltip).fixed_pos(rect.min).show(ctx, |ui| {
        ui.set_opacity((age / 0.1).min(1.0) as f32);
        ui.set_min_size(rect.size());
        let p = ui.painter();
        kit::shadow(p, rect, kit::R_LG, 10, 30, 0.45);
        kit::round_rect(p, rect, kit::R_LG, SURFACE_2, Some(LINE_2));
        ui.interact(rect, Id::new("menu-bg"), Sense::click());

        let mut y = rect.top() + 5.0;
        for (idx, item) in m.items.iter().enumerate() {
            let h = item.height();
            let r = Rect::from_min_size(pos2(rect.left() + 5.0, y), vec2(inner_w, h));
            y += h;
            if let Item::Label(l) = item {
                kit::text(p, pos2(r.left() + 9.0, r.top() + 6.0), l, &st(11.0, 600, DIM));
            }

            if let Item::Sep = item {
                kit::spacer_line(p, r.top() + 4.0, r.left() + 2.0, r.right() - 2.0, LINE);
            }

            if entry(ui, r, idx, item) {
                picked = Some(idx);
            }
        }
    });

    if age < 0.1 {
        ctx.request_repaint();
    }

    if let Some(idx) = picked {
        let run = match app.menu.take().map(|mut m| m.items.swap_remove(idx)) {
            Some(Item::Entry { run, .. }) => run,
            _ => None,
        };
        if let Some(run) = run {
            run(app);
        }

        return;
    }

    let pressed = ctx.input(|i| i.pointer.any_pressed());
    let outside = ctx.input(|i| i.pointer.interact_pos()).is_some_and(|pos| !rect.contains(pos));
    let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    if (pressed && outside && age > 0.0) || escape {
        app.menu = None;
    }
}

pub fn instance_menu(app: &mut App, anchor: Rect, inst: Instance) {
    let edit = inst.clone();
    let folder = inst.id.clone();
    let items = vec![
        Item::entry("edit", "Edit instance", "", move |app: &mut App| open_editor(app, Some(edit), None)),
        Item::entry("folder", "Open folder", "", move |_: &mut App| backend::open_folder(&folder)),
        Item::Sep,
        Item::danger("trash", "Delete", move |app: &mut App| ask_delete(app, inst)),
    ];

    app.open_menu(anchor, items, true);
}

fn ask_delete(app: &mut App, inst: Instance) {
    let title = format!("Delete {}?", inst.name);
    let body = "This removes the instance folder including worlds, screenshots and mods. Shared game files stay cached.";
    let yes = move |_: &mut App| {
        let name = inst.name.clone();
        backend::call(backend::delete_instance(inst.id.clone()), move |app, res| match res {
            Ok(()) => {
                app.toast(&format!("Deleted {name}"), Kind::Ok, 3800);
                app.refresh();
            }
            Err(e) => app.toast(&e, Kind::Err, 3800),
        });
    };

    app.open_modal(Modal::confirm(&title, body, "Delete", yes));
}
