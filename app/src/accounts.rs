use egui::{Color32, Id, Rect, Ui, pos2, vec2};
use kiln_core::account::Account;

use crate::App;
use crate::backend;
use crate::kit::{self, BASE, Btn, DIM, LINE_2, MUTED, SURFACE_2, TEXT, btn_spec, st};
use crate::menu::Item;
use crate::modals::{Head, head, wrap};
use crate::toast::Kind;
use crate::views::{self, View};

pub struct AccountForm {
    reason: String,
    name: String,
    fresh: bool,
}

impl AccountForm {
    pub fn new(reason: &str) -> AccountForm {
        AccountForm { reason: reason.to_string(), name: String::new(), fresh: true }
    }
}

fn kind_label(acc: &Account) -> &'static str {
    match acc.kind.as_str() {
        "offline" => "Offline account",
        _ => "Microsoft account",
    }
}

fn refresh_after(fut: impl std::future::Future<Output = backend::Res<()>> + Send + 'static) {
    backend::call(fut, |app, _| app.refresh());
}

pub fn select(id: &str) {
    refresh_after(backend::select_account(id.to_string()));
}

fn row_h() -> f32 {
    kit::line_of(BASE) + kit::line_of(12.0) + 14.0 + 2.0
}

pub fn rows(app: &mut App, ui: &Ui, pos: egui::Pos2, width: f32) -> f32 {
    let list: Vec<Account> = app.store.accounts().to_vec();
    if list.is_empty() {
        let s = st(12.0, 400, DIM);
        let h = wrap(ui, pos, width, "No accounts yet. Add one to start playing.", &s);

        return h + 12.0;
    }

    let current = app.store.account().map(|a| a.id);
    let mut y = pos.y;
    for acc in &list {
        let r = Rect::from_min_size(pos2(pos.x, y), vec2(width, row_h()));
        row(app, ui, r, acc, current.as_deref() == Some(acc.id.as_str()));
        y += row_h() + 4.0;
    }

    y - 4.0 + 12.0 - pos.y
}

fn row(app: &mut App, ui: &Ui, r: Rect, acc: &Account, on: bool) {
    let id = Id::new("acc-row").with(&acc.id);
    let resp = kit::hit(ui, id, r);
    let p = ui.painter().clone();
    let border = match on {
        true => Some(LINE_2),
        false => None,
    };
    if on || resp.hovered() {
        kit::round_rect(&p, r, kit::R, SURFACE_2, border);
    }

    let mid = r.center().y;
    let pic = Rect::from_min_size(pos2(r.left() + 9.0, mid - 15.0), vec2(30.0, 30.0));
    let tex = app.avatar_of(ui.ctx(), acc);
    crate::common::picture(&p, pic, 4.into(), tex, [8, 8], Color32::WHITE);

    let x = pic.right() + 11.0;
    let top = mid - (kit::line_of(BASE) + kit::line_of(12.0)) / 2.0;
    kit::text(&p, pos2(x, top), &acc.name, &st(BASE, 550, TEXT));
    kit::text(&p, pos2(x, top + kit::line_of(BASE)), kind_label(acc), &st(12.0, 400, DIM));

    let x_btn = Rect::from_min_size(pos2(r.right() - 9.0 - 30.0, mid - 15.0), vec2(30.0, 30.0));
    if kit::icon_btn(ui, id.with("x"), x_btn, "x", 15.0).clicked() {
        refresh_after(backend::remove_account(acc.id.clone()));
        return;
    }

    if resp.clicked() {
        select(&acc.id);
    }
}

pub fn form(ui: &mut Ui, id: Id, pos: egui::Pos2, width: f32, name: &mut String, focus: bool) -> (f32, bool, bool) {
    let spec = btn_spec(Btn::Accent, "Add").icon("plus");
    let bw = spec.w(ui.ctx());
    let field = Rect::from_min_size(pos, vec2(width - bw - 8.0, 34.0));
    let f = kit::Field { max_len: Some(16), ..kit::field(name, "Username") };
    let resp = kit::input(ui, id, field, f);
    if focus {
        resp.request_focus();
    }

    let entered = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    let (add, _) = kit::btn(ui, id.with("add"), pos2(field.right() + 8.0, pos.y), &spec);

    let ms = Rect::from_min_size(pos2(pos.x, pos.y + 34.0 + 8.0), vec2(width, 34.0));
    let microsoft = ms_button(ui, id.with("ms"), ms);

    (34.0 + 8.0 + 34.0, entered || add.clicked(), microsoft)
}

fn ms_button(ui: &Ui, id: Id, r: Rect) -> bool {
    let on = crate::microsoft::available();
    let alpha = match on {
        true => 1.0,
        false => 0.45,
    };
    let resp = kit::btn_at(ui, id, r, &btn_spec(Btn::Ghost, "").disabled(!on));
    let p = ui.painter();
    let x = r.left() + 14.0;
    crate::microsoft::logo(p, pos2(x, r.center().y - 6.5), 6.0, alpha);
    kit::text_mid(p, x + 13.0 + 9.0, r.center().y, "Sign in with Microsoft", &st(13.0, 550, kit::fade(TEXT, alpha)));
    if on {
        kit::icon(p, "external", pos2(r.right() - 14.0 - 7.0, r.center().y), 14.0, DIM);

        return resp.clicked();
    }

    let tw = kit::tag_w(ui.ctx(), "Soon");
    let mut sub = p.clone();
    sub.set_opacity(alpha);
    kit::tag(&sub, pos2(r.right() - 14.0 - tw, r.center().y - 10.0), "Soon", false);

    false
}

pub fn submit(name: String, from_modal: bool) {
    backend::call(backend::add_offline_account(name), move |app, res| {
        let acc = match res {
            Ok(a) => a,
            Err(e) => return app.toast(&e, Kind::Err, 3800),
        };

        app.toast(&format!("Signed in as {}", acc.name), Kind::Ok, 3800);
        app.settings_ui.account_name.clear();
        app.refresh();
        if from_modal {
            app.close_modal();
        }
    });
}

pub fn modal(app: &mut App, ui: &mut Ui, r: Rect, f: &mut AccountForm) -> f32 {
    let (top, close) = head(ui, r, &Head { title: "Add an account", close: true });
    if close {
        app.close_modal();
    }

    let left = r.left() + 18.0;
    let width = r.width() - 36.0;
    let mut y = r.top() + top + 16.0;
    if !f.reason.is_empty() {
        y += wrap(ui, pos2(left, y), width, &f.reason, &st(BASE, 400, MUTED)) + 16.0;
    }

    let (h, go, microsoft) = form(ui, Id::new("acc-modal-name"), pos2(left, y), width, &mut f.name, f.fresh);
    f.fresh = false;
    if go {
        submit(f.name.clone(), true);
    }

    if microsoft {
        crate::microsoft::open(app);
    }

    y += h + 16.0;
    y += wrap(ui, pos2(left, y), width, "Offline accounts work in singleplayer and on servers with online-mode off.", &st(12.0, 400, DIM));

    y + 16.0 - r.top()
}

pub fn account_menu(app: &mut App, anchor: Rect) {
    let current = app.store.account().map(|a| a.id);
    let mut items = vec![Item::Label("Accounts".to_string())];

    let ctx = backend::ctx();
    for a in app.store.accounts().to_vec() {
        let tick = match current.as_deref() == Some(a.id.as_str()) {
            true => "Active",
            false => "",
        };
        let face = app.avatar_of(&ctx, &a);
        let id = a.id.clone();
        items.push(Item::entry("user", &a.name, tick, move |_: &mut App| select(&id)).with_pic(face));
    }

    items.push(Item::Sep);
    items.push(Item::entry("plus", "Add account", "", |app: &mut App| app.open_modal(crate::modals::Modal::account(""))));
    if crate::microsoft::available() {
        items.push(Item::entry("external", "Sign in with Microsoft", "", crate::microsoft::open));
    }

    items.push(Item::entry("sliders", "Manage accounts", "", |app: &mut App| {
        views::go(app, &backend::ctx(), View::Settings);
    }));

    app.open_menu(anchor, items, false);
}
