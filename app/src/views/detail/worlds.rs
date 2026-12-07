use egui::{Id, Rect, Ui, pos2, vec2};
use kiln_core::content::{self, Server, World};
use kiln_core::instance::Instance;
use kiln_core::launch::QuickPlay;
use kiln_core::ping;

use super::{Pic, ROW_H, Src, empty, list_gap, loading, panel, pic, row};
use crate::App;
use crate::backend;
use crate::common::{fmt_count, time_ago};
use crate::kit::{self, Btn, DIM, MUTED, btn_spec, st};
use crate::menu::Item;
use crate::modals::Modal;
use crate::toast::Kind;

const QUICK_PLAY_SINCE: &str = "2023-04-05";

pub fn quick_play_ok(app: &App, game_version: &str) -> bool {
    let m = match app.store.manifest.as_ref() {
        Some(m) => m,
        None => return true,
    };

    m.versions.iter().find(|v| v.id == game_version).is_none_or(|v| v.release_time.as_str() >= QUICK_PLAY_SINCE)
}

pub fn draw_worlds(app: &mut App, ui: &mut Ui, left: f32, right: f32, top: f32, inst: &Instance) -> f32 {
    panel(ui, left, right, top, |inner| worlds(app, ui, inner, inst))
}

pub fn draw_servers(app: &mut App, ui: &mut Ui, left: f32, right: f32, top: f32, inst: &Instance) -> f32 {
    panel(ui, left, right, top, |inner| servers(app, ui, inner, inst))
}

fn worlds(app: &mut App, ui: &Ui, inner: Rect, inst: &Instance) -> f32 {
    let list = match app.detail.worlds.clone() {
        Some(l) => l,
        None => return loading(ui, inner),
    };

    if list.is_empty() {
        return empty(ui, inner, "cube", "No worlds yet", "Create a world in Minecraft and it shows up here, ready to jump straight into.");
    }

    let quick = quick_play_ok(app, &inst.game_version);
    let mut y = inner.top();
    if !quick {
        let s = st(12.0, 400, DIM);
        kit::text(ui.painter(), pos2(inner.left() + 10.0, y + 6.0), "Opening a world directly needs Minecraft 1.20 or newer.", &s);
        y += s.line() + 14.0;
    }

    for (i, w) in list.iter().enumerate() {
        if i > 0 {
            list_gap(ui.painter(), inner, y);
        }

        world_row(app, ui, Rect::from_min_size(pos2(inner.left(), y), vec2(inner.width(), ROW_H)), w, inst, quick);
        y += ROW_H;
    }

    y - inner.top()
}

fn world_sub(w: &World) -> String {
    let mut parts = vec![w.mode.to_string(), format!("Played {}", time_ago(Some(w.last_played)).to_lowercase())];
    if !w.version.is_empty() {
        parts.push(w.version.clone());
    }

    parts.join(" · ")
}

pub fn world_pic(app: &mut App, inst_id: &str, w: &World) -> Pic {
    let key = format!("world:{inst_id}:{}", w.folder);
    let icon = w.icon.clone();
    match pic(app, &key, 128, move || icon.map(Src::File)) {
        Some((t, s)) => Pic::Tex(t, s),
        None => Pic::Glyph("cube"),
    }
}

fn world_row(app: &mut App, ui: &Ui, r: Rect, w: &World, inst: &Instance, quick: bool) {
    let id = Id::new("worldRow").with(&w.folder);
    let pic_of = world_pic(app, &inst.id, w);
    row(ui, id, r, pic_of, &w.name, &world_sub(w), 150.0);

    let mid = r.center().y;
    let more = Rect::from_min_size(pos2(r.right() - 10.0 - 30.0, mid - 15.0), vec2(30.0, 30.0));
    if kit::icon_btn(ui, id.with("more"), more, "more", 15.0).clicked() {
        world_menu(app, more, inst, w);
    }

    if !quick {
        return;
    }

    let spec = btn_spec(Btn::Accent, "Play").small().icon("play");
    let (resp, _) = kit::btn_right(ui, id.with("play"), more.left() - 8.0, mid, &spec);
    if resp.clicked() {
        app.play_with(inst.clone(), Some(QuickPlay::World(w.folder.clone())));
    }
}

fn world_menu(app: &mut App, anchor: Rect, inst: &Instance, w: &World) {
    let dir = backend::launcher().paths.game_dir(&inst.id).join("saves").join(&w.folder);
    let (iid, folder, name) = (inst.id.clone(), w.folder.clone(), w.name.clone());
    let items = vec![
        Item::entry("folder", "Open folder", "", move |_: &mut App| backend::open_path(dir)),
        Item::Sep,
        Item::danger("trash", "Delete world", move |app: &mut App| confirm_delete(app, iid, folder, name)),
    ];
    app.open_menu(anchor, items, false);
}

fn confirm_delete(app: &mut App, iid: String, folder: String, name: String) {
    let body = format!("{name} and everything in it will be deleted for good.");
    app.open_modal(Modal::confirm(&format!("Delete {name}?"), &body, "Delete", move |_: &mut App| {
        let fut = async move { content::delete_world(&backend::launcher().paths, &iid, &folder).await };
        backend::call(fut, |app, res| {
            if let Err(e) = res {
                app.toast(&format!("{e:#}"), Kind::Err, 4000);
            }

            app.detail.forget("worlds");
            app.detail.forget("jump");
        });
    }));
}

fn servers(app: &mut App, ui: &Ui, inner: Rect, inst: &Instance) -> f32 {
    let list = match app.detail.servers.clone() {
        Some(l) => l,
        None => return loading(ui, inner),
    };

    if list.is_empty() {
        return empty(ui, inner, "server", "No servers yet", "Add servers in Minecraft's Multiplayer menu and they show up here with one-click join.");
    }

    let mut y = inner.top();
    for (i, s) in list.iter().enumerate() {
        if i > 0 {
            list_gap(ui.painter(), inner, y);
        }

        server_row(app, ui, Rect::from_min_size(pos2(inner.left(), y), vec2(inner.width(), ROW_H)), s, inst);
        y += ROW_H;
    }

    y - inner.top()
}

fn start_ping(app: &mut App, ip: &str) {
    if app.detail.pings.contains_key(ip) {
        return;
    }

    app.detail.pings.insert(ip.to_string(), None);
    let addr = ip.to_string();
    let fut = async move { ping::ping(&addr).await.map_err(|e| format!("{e:#}")) };
    let key = ip.to_string();
    backend::call(fut, move |app, res| {
        app.detail.pings.insert(key, Some(res));
    });
}

fn status_text(app: &App, ip: &str) -> (String, egui::Color32) {
    match app.detail.pings.get(ip) {
        Some(Some(Ok(s))) => (format!("{} / {} online · {} ms", fmt_count(s.online as f64), fmt_count(s.max as f64), s.latency_ms), kit::OK),
        Some(Some(Err(_))) => ("Offline".to_string(), DIM),
        _ => ("Pinging…".to_string(), DIM),
    }
}

fn server_sub(app: &App, s: &Server) -> String {
    match app.detail.pings.get(&s.ip) {
        Some(Some(Ok(st))) if !st.motd.is_empty() => st.motd.clone(),
        _ => s.ip.clone(),
    }
}

fn server_row(app: &mut App, ui: &Ui, r: Rect, s: &Server, inst: &Instance) {
    start_ping(app, &s.ip);
    let key = format!("srv:{}", s.ip);
    let icon = s.icon.clone();
    let pic_of = match pic(app, &key, 64, move || icon.map(Src::Bytes)) {
        Some((t, sz)) => Pic::Tex(t, sz),
        None => Pic::Glyph("server"),
    };

    let id = Id::new("srvRow").with(&s.ip);
    let (status, color) = status_text(app, &s.ip);
    let small = st(12.0, 400, MUTED);
    let sw = kit::width(ui.ctx(), &status, &small);
    let spec = btn_spec(Btn::Accent, "Join").small().icon("play");
    let bw = spec.w(ui.ctx());
    row(ui, id, r, pic_of, &s.name, &server_sub(app, s), bw + sw + 44.0);

    let mid = r.center().y;
    let (resp, br) = kit::btn_right(ui, id.with("join"), r.right() - 12.0, mid, &spec);
    let dot = pos2(br.left() - 14.0 - sw - 10.0, mid);
    ui.painter().circle_filled(dot, 3.5, color);
    kit::text_mid(ui.painter(), dot.x + 9.0, mid, &status, &small);
    if resp.clicked() {
        app.play_with(inst.clone(), Some(QuickPlay::Server(s.ip.clone())));
    }
}
