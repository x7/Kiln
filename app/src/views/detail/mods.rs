use std::sync::Arc;

use egui::{Id, Rect, Ui, pos2, vec2};
use kiln_core::instance::{Instance, Loader};
use kiln_core::modfiles::{self, ModFile};
use kiln_core::mods::{self, Hit};

use super::{Pic, ROW_H, Src, empty, list_gap, loading, panel, pic, row};
use crate::App;
use crate::backend::{self, Res};
use crate::common::fmt_count;
use crate::editor::open_editor;
use crate::kit::{self, Btn, btn_spec};
use crate::modals::Modal;
use crate::toast::Kind;

const MODES: &[(&str, &str)] = &[("installed", "Installed"), ("browse", "Browse Modrinth")];

pub fn draw(app: &mut App, ui: &mut Ui, left: f32, right: f32, top: f32, inst: &Instance) -> f32 {
    if inst.loader == Loader::Vanilla {
        return panel(ui, left, right, top, |inner| vanilla(app, ui, inner, inst));
    }

    let bar = toolbar(app, ui, left, right, top, inst);
    let y = top + bar + 14.0;
    let h = match app.detail.browse {
        true => panel(ui, left, right, y, |inner| results(app, ui, inner, inst)),
        false => panel(ui, left, right, y, |inner| installed(app, ui, inner, inst)),
    };

    bar + 14.0 + h
}

fn vanilla(app: &mut App, ui: &Ui, inner: Rect, inst: &Instance) -> f32 {
    let h = empty(ui, inner, "layers", "Vanilla can't load mods", "Switch this instance to Fabric, Quilt, Forge or NeoForge to add mods.");
    let spec = btn_spec(Btn::Ghost, "Edit instance").small().icon("edit");
    let w = spec.w(ui.ctx());
    let (resp, r) = kit::btn(ui, Id::new("modsVanillaEdit"), pos2(inner.center().x - w / 2.0, inner.top() + h - 26.0), &spec);
    if resp.clicked() {
        open_editor(app, Some(inst.clone()), None);
    }

    r.bottom() + 28.0 - inner.top()
}

fn toolbar(app: &mut App, ui: &mut Ui, left: f32, right: f32, top: f32, inst: &Instance) -> f32 {
    let on = match app.detail.browse {
        true => "browse",
        false => "installed",
    };
    let chips = kit::Chips { items: MODES, on, size: 12.5, height: 26.0, pad: 10.0 };
    let (picked, cr) = kit::chips(ui, Id::new("modsMode"), pos2(left, top), &chips);
    if let Some(m) = picked {
        app.detail.browse = m == "browse";
    }

    let folder = btn_spec(Btn::Ghost, "Open folder").small().icon("folder");
    let (resp, fr) = kit::btn_right(ui, Id::new("modsFolder"), right, cr.center().y, &folder);
    if resp.clicked() {
        backend::open_path(backend::launcher().paths.game_dir(&inst.id).join("mods"));
    }

    if app.detail.browse {
        search_box(app, ui, Rect::from_min_max(pos2(cr.right() + 10.0, top), pos2(fr.left() - 10.0, top + cr.height())), inst);
    }

    cr.height()
}

fn search_box(app: &mut App, ui: &mut Ui, r: Rect, inst: &Instance) {
    let r = Rect::from_min_size(r.min, vec2(r.width().min(320.0), r.height()));
    let field = kit::Field { pad_left: 31.0, ..kit::field(&mut app.detail.query, "Search mods") };
    let resp = kit::input(ui, Id::new("modsSearch"), r, field);
    kit::icon(ui.painter(), "search", pos2(r.left() + 17.0, r.center().y), 14.0, kit::DIM);

    let now = ui.input(|i| i.time);
    if resp.changed() {
        app.detail.typed_at = now;
    }

    let q = app.detail.query.trim().to_string();
    let due = now - app.detail.typed_at > 0.35;
    if app.detail.sent.as_deref() != Some(q.as_str()) && due {
        search(app, q, inst.clone());
    }

    if app.detail.sent.as_deref() != Some(app.detail.query.trim()) {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(120));
    }
}

fn search(app: &mut App, q: String, inst: Instance) {
    app.detail.sent = Some(q.clone());
    app.detail.hits = None;

    let fut = async move { mods::search(&backend::launcher(), &q, &inst).await.map_err(|e| format!("{e:#}")) };
    let sent = app.detail.sent.clone();
    backend::call(fut, move |app, res| {
        if app.detail.sent == sent {
            app.detail.hits = Some(res);
        }
    });
}

fn installed(app: &mut App, ui: &Ui, inner: Rect, inst: &Instance) -> f32 {
    let list = match app.detail.mods.clone() {
        Some(l) => l,
        None => return loading(ui, inner),
    };

    if list.is_empty() {
        return empty(ui, inner, "layers", "No mods yet", "Browse Modrinth to add mods, or drop .jar files into the mods folder.");
    }

    let mut y = inner.top();
    for (i, m) in list.iter().enumerate() {
        if i > 0 {
            list_gap(ui.painter(), inner, y);
        }

        mod_row(app, ui, Rect::from_min_size(pos2(inner.left(), y), vec2(inner.width(), ROW_H)), m, inst);
        y += ROW_H;
    }

    y - inner.top()
}

fn mod_sub(m: &ModFile) -> String {
    let parts: Vec<&str> = [m.version.as_str(), m.description.as_str()].into_iter().filter(|s| !s.is_empty()).collect();
    let ret = parts.join(" · ");
    if ret.is_empty() {
        return m.file.clone();
    }

    ret
}

fn mod_row(app: &mut App, ui: &Ui, r: Rect, m: &ModFile, inst: &Instance) {
    let key = format!("mod:{}:{}", inst.id, m.file.trim_end_matches(".disabled"));
    let icon = m.icon.clone();
    let pic_of = match pic(app, &key, 96, move || icon.map(Src::Bytes)) {
        Some((t, s)) => Pic::Tex(t, s),
        None => Pic::Glyph("cube"),
    };

    let id = Id::new("modRow").with(&m.file);
    let managed = inst.managed_mods.iter().any(|f| f == &m.file);
    row(ui, id, r, pic_of, &m.name, &mod_sub(m), 110.0);
    if !m.enabled {
        ui.painter().rect_filled(r, kit::R, kit::rgba(18, 17, 16, 0.45));
    }

    let mid = r.center().y;
    if managed {
        let tw = kit::tag_w(ui.ctx(), "FPS Boost");
        kit::tag(ui.painter(), pos2(r.right() - 14.0 - tw, mid - 10.0), "FPS Boost", true);
        return;
    }

    let trash = Rect::from_min_size(pos2(r.right() - 10.0 - 30.0, mid - 15.0), vec2(30.0, 30.0));
    if kit::icon_btn(ui, id.with("del"), trash, "trash", 15.0).clicked() {
        confirm_delete(app, inst, m);
    }

    let sw = kit::toggle(ui, id.with("on"), pos2(trash.left() - 12.0 - 34.0, mid - 10.0), m.enabled);
    if kit::hit(ui, id.with("onHit"), sw).clicked() {
        let (iid, file, on) = (inst.id.clone(), m.file.clone(), !m.enabled);
        changed(async move { modfiles::set_enabled(&backend::launcher().paths, &iid, &file, on).await });
    }
}

fn changed(fut: impl Future<Output = anyhow::Result<()>> + Send + 'static) {
    backend::call(fut, |app, res| {
        if let Err(e) = res {
            app.toast(&format!("{e:#}"), Kind::Err, 4000);
        }

        app.detail.forget("mods");
        app.refresh();
    });
}

fn confirm_delete(app: &mut App, inst: &Instance, m: &ModFile) {
    let (iid, file) = (inst.id.clone(), m.file.clone());
    let body = format!("{} will be removed from {}.", m.file, inst.name);
    app.open_modal(Modal::confirm(&format!("Delete {}?", m.name), &body, "Delete", move |_: &mut App| {
        changed(async move { modfiles::delete(&backend::launcher().paths, &iid, &file).await });
    }));
}

fn results(app: &mut App, ui: &Ui, inner: Rect, inst: &Instance) -> f32 {
    let hits = match app.detail.hits.clone() {
        Some(Ok(h)) => h,
        Some(Err(e)) => return empty(ui, inner, "alert", "Couldn't reach Modrinth", &e),
        None => return loading(ui, inner),
    };

    if hits.is_empty() {
        return empty(ui, inner, "search", "Nothing found", &format!("No {} mods for {} match that.", inst.loader.label(), inst.game_version));
    }

    let have: Vec<(String, String)> = app.detail.mods.iter().flatten().map(|m| (squash(&m.name), m.file.to_lowercase())).collect();
    let mut y = inner.top();
    for (i, h) in hits.iter().enumerate() {
        if i > 0 {
            list_gap(ui.painter(), inner, y);
        }

        let got = app.detail.busy.contains(&format!("done:{}", h.project_id)) || installed_already(&have, h);
        hit_row(app, ui, Rect::from_min_size(pos2(inner.left(), y), vec2(inner.width(), ROW_H)), h, inst, got);
        y += ROW_H;
    }

    y - inner.top()
}

fn squash(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase()
}

fn installed_already(have: &[(String, String)], h: &Hit) -> bool {
    let name = squash(&h.title);
    let prefix = format!("{}-", h.slug.to_lowercase());

    have.iter().any(|(n, file)| *n == name || file.starts_with(&prefix))
}

fn hit_row(app: &mut App, ui: &Ui, r: Rect, h: &Hit, inst: &Instance, have: bool) {
    let url = h.icon_url.clone().filter(|u| !u.is_empty());
    let key = format!("mr:{}", h.project_id);
    let pic_of = match pic(app, &key, 96, move || url.map(Src::Url)) {
        Some((t, s)) => Pic::Tex(t, s),
        None => Pic::Glyph("cube"),
    };

    let sub = format!("by {} · {} downloads · {}", h.author, fmt_count(h.downloads as f64), h.description);
    let id = Id::new("hitRow").with(&h.project_id);
    row(ui, id, r, pic_of, &h.title, &sub, 120.0);

    let mid = r.center().y;
    if app.detail.busy.contains(&h.project_id) {
        kit::spin(ui.painter(), pos2(r.right() - 30.0, mid), 16.0, kit::ACCENT);
        return;
    }

    if have {
        let tw = kit::tag_w(ui.ctx(), "Installed");
        kit::tag(ui.painter(), pos2(r.right() - 14.0 - tw, mid - 10.0), "Installed", false);
        return;
    }

    let spec = btn_spec(Btn::Accent, "Install").small().icon("plus");
    let (resp, _) = kit::btn_right(ui, id.with("go"), r.right() - 12.0, mid, &spec);
    if resp.clicked() {
        install(app, inst.clone(), h.project_id.clone(), h.title.clone());
    }
}

fn install(app: &mut App, inst: Instance, project: String, title: String) {
    app.detail.busy.insert(project.clone());
    let pid = project.clone();
    let fut = async move {
        let quiet: kiln_core::ProgressFn = Arc::new(|_| {});
        mods::install(&backend::launcher(), &inst, &project, &quiet).await.map_err(|e| format!("{e:#}"))
    };

    backend::call(fut, move |app, res: Res<Vec<String>>| {
        app.detail.busy.remove(&pid);
        app.detail.forget("mods");
        if res.is_ok() {
            app.detail.busy.insert(format!("done:{pid}"));
            app.refresh();
        }

        match res {
            Ok(_) => app.toast(&format!("Installed {title}"), Kind::Ok, 3000),
            Err(e) => app.toast(&e, Kind::Err, 5000),
        }
    });
}
