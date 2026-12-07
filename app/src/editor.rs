use std::collections::{HashMap, HashSet};

use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, Id, Rect, Ui, pos2, vec2};
use kiln_core::instance::{Instance, InstanceDraft, Loader};
use kiln_core::loaders::LoaderVersion;
use kiln_core::manifest::ManifestEntry;

use crate::App;
use crate::backend;
use crate::common::{LOADERS, fmt_date, fmt_mem, picture, sky};
use crate::kit::{self, BASE, Btn, DIM, LINE, LINE_2, MUTED, SURFACE, SURFACE_2, SURFACE_3, TEXT, st};
use crate::menu::Item;
use crate::modals::{Buttons, Head, Modal, foot_buttons, foot_h, foot_line, foot_rect, head};
use crate::scene::{Kind, SCENES, Shot, scene_of};
use crate::scroll;
use crate::toast::Kind as Toast;

const KINDS: &[(&str, &str)] = &[("release", "Releases"), ("snapshot", "Snapshots"), ("old", "Beta & Alpha")];
const LABEL: kit::Style = st(12.0, 550, MUTED);
fn row_h() -> f32 {
    kit::line_of(13.0) + 12.0
}
const LIST_H: f32 = 300.0;

type Support = HashMap<Loader, Vec<LoaderVersion>>;

pub struct Preset {
    pub game_version: String,
}

#[derive(Default)]
pub struct LoaderCache {
    ready: HashMap<String, Support>,
    pending: HashSet<String>,
    games: HashMap<Loader, HashSet<String>>,
    asked: bool,
}

impl LoaderCache {
    fn allows(&self, loader: Loader, game: &str) -> bool {
        match (loader, self.games.get(&loader)) {
            (Loader::Vanilla, _) | (_, None) => true,
            (_, Some(set)) => set.contains(game),
        }
    }
}

struct Draft {
    id: String,
    name: String,
    game_version: String,
    loader: Loader,
    loader_version: Option<String>,
    fps_boost: bool,
    memory_mb: Option<u32>,
    jvm_args: String,
    scene: &'static str,
}

pub struct Editor {
    inst: Option<Instance>,
    draft: Draft,
    kind: String,
    search: String,
    support: Option<Support>,
    fresh: bool,
    saving: bool,
}

fn kind_ok(kind: &str, v: &ManifestEntry) -> bool {
    match kind {
        "snapshot" => v.kind == "snapshot",
        "old" => v.kind == "old_beta" || v.kind == "old_alpha",
        _ => v.kind == "release",
    }
}

fn modded() -> impl Iterator<Item = Loader> {
    LOADERS.iter().map(|(l, _, _)| *l).filter(|l| *l != Loader::Vanilla)
}

impl Editor {
    fn support_for(&self, loader: Loader) -> &[LoaderVersion] {
        self.support.as_ref().and_then(|s| s.get(&loader)).map(|v| v.as_slice()).unwrap_or(&[])
    }

    fn pick_loader_version(&mut self) {
        let list = self.support_for(self.draft.loader).to_vec();
        if list.iter().any(|v| Some(&v.id) == self.draft.loader_version.as_ref()) {
            return;
        }

        let pick = list.iter().find(|v| v.recommended).or(list.first());
        self.draft.loader_version = pick.map(|v| v.id.clone());
    }

    fn set_loader(&mut self, loader: Loader) {
        self.draft.loader = loader;
        if loader != Loader::Fabric {
            self.draft.fps_boost = false;
        }

        self.pick_loader_version();
    }

    fn apply_support(&mut self, support: Support) {
        self.support = Some(support);
        let keep = self.draft.loader == Loader::Vanilla || !self.support_for(self.draft.loader).is_empty();
        let next = match keep {
            true => self.draft.loader,
            false => Loader::Vanilla,
        };
        self.set_loader(next);
    }

    fn summary(&self) -> String {
        let d = &self.draft;
        let ver = match (d.loader, d.loader_version.as_deref()) {
            (Loader::Vanilla, _) | (_, None | Some("")) => String::new(),
            (_, Some(v)) => format!(" {v}"),
        };
        let boost = match d.fps_boost {
            true => " · FPS Boost",
            false => "",
        };

        format!("{} · {}{ver}{boost}", d.game_version, d.loader.label())
    }

    fn hint(&self) -> String {
        let d = &self.draft;
        if self.support.is_none() {
            return "Checking loaders…".to_string();
        }

        let missing = modded().filter(|l| self.support_for(*l).is_empty()).count();
        if d.loader == Loader::Vanilla && missing == modded().count() {
            return format!("No mod loaders for {}", d.game_version);
        }

        if d.loader == Loader::Vanilla {
            return "Plain Minecraft, no mods".to_string();
        }

        let count = self.support_for(d.loader).len();
        let unit = match count {
            1 => "build",
            _ => "builds",
        };

        format!("{count} {unit} for {}", d.game_version)
    }

    fn payload(&self) -> InstanceDraft {
        let d = &self.draft;
        let loader_version = match d.loader {
            Loader::Vanilla => None,
            _ => d.loader_version.clone(),
        };

        InstanceDraft {
            name: d.name.trim().to_string(),
            game_version: d.game_version.clone(),
            loader: d.loader,
            loader_version,
            fps_boost: d.fps_boost,
            memory_mb: d.memory_mb,
            jvm_args: d.jvm_args.trim().to_string(),
            scene: Some(d.scene.to_string()),
        }
    }
}

fn initial_draft(app: &App, inst: Option<&Instance>, preset: Option<Preset>) -> Draft {
    if let Some(i) = inst {
        return Draft {
            id: i.id.clone(),
            name: i.name.clone(),
            game_version: i.game_version.clone(),
            loader: i.loader,
            loader_version: i.loader_version.clone(),
            fps_boost: i.fps_boost,
            memory_mb: i.memory_mb,
            jvm_args: i.jvm_args.clone(),
            scene: scene_of(&i.id, i.scene.as_deref()),
        };
    }

    let latest = app.store.manifest.as_ref().map(|m| m.latest.release.clone()).unwrap_or_default();
    let now = chrono::Utc::now().timestamp_millis();

    Draft {
        id: format!("new-{now}"),
        name: String::new(),
        game_version: preset.map(|p| p.game_version).filter(|v| !v.is_empty()).unwrap_or(latest),
        loader: Loader::Fabric,
        loader_version: None,
        fps_boost: true,
        memory_mb: None,
        jvm_args: String::new(),
        scene: SCENES[fastrand::usize(..SCENES.len())].id,
    }
}

fn kind_of(app: &App, version: &str) -> String {
    let hit = app.store.manifest.as_ref().and_then(|m| m.versions.iter().find(|x| x.id == version).cloned());
    let v = match hit {
        Some(v) => v,
        None => return "release".to_string(),
    };

    KINDS.iter().map(|(k, _)| *k).find(|k| kind_ok(k, &v)).unwrap_or("release").to_string()
}

pub fn open_editor(app: &mut App, inst: Option<Instance>, preset: Option<Preset>) {
    if app.store.manifest.is_none() {
        backend::call(backend::list_versions(false), move |app, res| {
            if let Ok(m) = res {
                app.store.manifest = Some(m);
            }

            show(app, inst, preset);
        });

        return;
    }

    show(app, inst, preset);
}

fn show(app: &mut App, inst: Option<Instance>, preset: Option<Preset>) {
    let draft = initial_draft(app, inst.as_ref(), preset);
    let kind = kind_of(app, &draft.game_version);
    let first = draft.game_version.clone();
    let ed = Editor { inst, draft, kind, search: String::new(), support: None, fresh: true, saving: false };
    app.open_modal(Modal::Editor(Box::new(ed)));
    let ctx = backend::ctx();
    scroll::reset(&ctx, Id::new("edVersions"));
    scroll::reset(&ctx, Id::new("ed-body"));
    replace_list(&ctx);
    pick_version(app, None, &first);
    fetch_games(app);
}

fn replace_list(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove::<bool>(Id::new("edVersions").with("placed")));
}

fn fetch_games(app: &mut App) {
    if app.loaders.asked {
        return;
    }

    app.loaders.asked = true;
    let fut = async move {
        let jobs = modded().map(backend::loader_games);

        join_all(jobs.collect()).await
    };
    backend::call(fut, |app, lists| {
        let lists: Vec<_> = modded().zip(lists).collect();
        app.loaders.asked = lists.iter().all(|(_, set)| set.is_some());
        let found = lists.into_iter().filter_map(|(loader, set)| set.map(|s| (loader, s)));
        app.loaders.games.extend(found);

        replace_list(&backend::ctx());
    });
}

fn newest_for(app: &App, loader: Loader, kind: &str) -> Option<String> {
    let m = app.store.manifest.as_ref()?;
    let ok: Vec<&ManifestEntry> = m.versions.iter().filter(|v| app.loaders.allows(loader, &v.id)).collect();
    let pick = ok.iter().find(|v| kind_ok(kind, v)).or(ok.first());

    pick.map(|v| v.id.clone())
}

fn choose_loader(app: &mut App, ed: &mut Editor, loader: Loader) {
    replace_list(&backend::ctx());
    if app.loaders.allows(loader, &ed.draft.game_version) {
        ed.set_loader(loader);
        return;
    }

    let next = match newest_for(app, loader, &ed.kind) {
        Some(v) => v,
        None => return,
    };
    ed.kind = kind_of(app, &next);
    ed.set_loader(loader);
    pick_version(app, Some(ed), &next);
}

fn loader_off(app: &App, ed: &Editor, loader: Loader) -> bool {
    match (loader, app.loaders.games.get(&loader)) {
        (Loader::Vanilla, _) => false,
        (_, Some(set)) => set.is_empty(),
        (_, None) => ed.support_for(loader).is_empty(),
    }
}

fn editor_mut(app: &mut App) -> Option<&mut Editor> {
    match app.overlay.modal.as_mut() {
        Some(Modal::Editor(ed)) => Some(ed.as_mut()),
        _ => None,
    }
}

fn pick_version(app: &mut App, ed: Option<&mut Editor>, id: &str) {
    let cached = app.loaders.ready.get(id).cloned();
    let ed = match ed {
        Some(e) => Some(e),
        None => editor_mut(app),
    };
    if let Some(ed) = ed {
        ed.draft.game_version = id.to_string();
        ed.support = None;
        if let Some(s) = cached.clone() {
            ed.apply_support(s);
        }
    }

    if cached.is_some() || !app.loaders.pending.insert(id.to_string()) {
        return;
    }

    let game = id.to_string();
    let fut = async move {
        let jobs = modded().map(|l| backend::loader_versions(l, game.clone()));
        let lists = join_all(jobs.collect()).await;
        let mut ret: Support = modded().zip(lists).collect();
        ret.insert(Loader::Vanilla, Vec::new());

        (game, ret)
    };
    backend::call(fut, |app, (game, support)| {
        app.loaders.pending.remove(&game);
        app.loaders.ready.insert(game.clone(), support.clone());
        let ed = editor_mut(app).filter(|e| e.draft.game_version == game);
        if let Some(ed) = ed {
            ed.apply_support(support);
        }
    });
}

async fn join_all<T: Default + Send + 'static, F: std::future::Future<Output = T> + Send + 'static>(jobs: Vec<F>) -> Vec<T> {
    let handles: Vec<_> = jobs.into_iter().map(tokio::spawn).collect();
    let mut ret = Vec::new();
    for h in handles {
        ret.push(h.await.unwrap_or_default());
    }

    ret
}

fn save(app: &mut App, ed: &mut Editor) {
    let body = ed.payload();
    if body.game_version.is_empty() {
        app.toast("Pick a Minecraft version first", Toast::Err, 3800);
        return;
    }

    if ed.saving {
        return;
    }

    ed.saving = true;
    let fut = match ed.inst.clone() {
        Some(i) => Box::pin(backend::update_instance(i.id, body)) as std::pin::Pin<Box<dyn std::future::Future<Output = backend::Res<Instance>> + Send>>,
        None => Box::pin(backend::create_instance(body)),
    };
    backend::call(fut, saved);
}

fn saved(app: &mut App, res: backend::Res<Instance>) {
    if let Some(ed) = editor_mut(app) {
        ed.saving = false;
    }

    let inst = match res {
        Ok(i) => i,
        Err(e) => return app.toast(&e, Toast::Err, 3800),
    };

    app.refresh();
    if inst.installed.is_some() || app.store.status(&inst.id).is_some() {
        app.toast("Saved", Toast::Ok, 3800);
        app.close_modal();

        return;
    }

    app.open_install(inst, false);
}

fn label(ui: &Ui, pos: egui::Pos2, text: &str) -> f32 {
    kit::text(ui.painter(), pos, text, &LABEL);

    LABEL.line() + 6.0
}

pub fn draw(app: &mut App, ui: &mut Ui, r: Rect, ed: &mut Editor, max_h: f32) -> f32 {
    let title = match ed.inst {
        Some(_) => "Edit instance",
        None => "New instance",
    };
    let (top, close) = head(ui, r, &Head { title, close: true });
    if close {
        app.close_modal();
    }

    let body_h = ui.ctx().data(|d| d.get_temp::<f32>(Id::new("ed-body-h"))).unwrap_or(600.0);
    let room = (max_h - top - foot_h()).max(100.0);
    let view = Rect::from_min_size(pos2(r.left(), r.top() + top), vec2(r.width(), body_h.min(room)));
    let mut measured = body_h;
    scroll::area(ui, Id::new("ed-body"), view, |ui, area| {
        let x = view.left() + 18.0;
        let w = area.width - 36.0;
        let y = view.top() + 16.0 - area.offset;
        measured = body(app, ui, ed, pos2(x, y), w) + 32.0;

        measured
    });
    ui.ctx().data_mut(|d| d.insert_temp(Id::new("ed-body-h"), measured));

    let h = top + view.height() + foot_h();
    let foot = foot_rect(r, r.top() + h);
    foot_line(ui, foot);
    let s = st(12.0, 400, DIM);
    kit::text_mid(ui.painter(), foot.left() + 18.0, foot.center().y + 0.5, &ed.summary(), &s);

    let main = match ed.inst {
        Some(_) => "Save",
        None => "Create",
    };
    let (no, yes) = foot_buttons(ui, foot, &Buttons { ghost: "Cancel", main, kind: Btn::Accent, icon: None });
    if no {
        app.close_modal();
    }

    if yes {
        save(app, ed);
    }

    h
}

fn body(app: &mut App, ui: &mut Ui, ed: &mut Editor, pos: egui::Pos2, w: f32) -> f32 {
    let top_h = ident(app, ui, ed, pos, w);
    let y = pos.y + top_h + 16.0;
    let unit = (w - 20.0) / 2.05;
    let left_w = unit * 1.05;
    let a = versions(app, ui, ed, pos2(pos.x, y), left_w);
    let b = options(app, ui, ed, pos2(pos.x + left_w + 20.0, y), unit);

    top_h + 16.0 + a.max(b)
}

fn ident(app: &mut App, ui: &mut Ui, ed: &mut Editor, pos: egui::Pos2, w: f32) -> f32 {
    let x = pos.x + 250.0 + 16.0;
    let iw = w - 250.0 - 16.0;
    let mut y = pos.y + label(ui, pos2(x, pos.y), "Name");
    let f = kit::Field { max_len: Some(40), ..kit::field(&mut ed.draft.name, "Instance name") };
    let resp = kit::input(ui, Id::new("edName"), Rect::from_min_size(pos2(x, y), vec2(iw, 34.0)), f);
    if ed.fresh {
        resp.request_focus();
        ed.fresh = false;
    }

    y += 34.0 + 14.0;
    y += label(ui, pos2(x, y), "Scene");
    y += scene_picker(app, ui, ed, pos2(x, y), iw);

    let h = y - pos.y;
    let art = Rect::from_min_size(pos, vec2(250.0, h));
    preview(app, ui, ed, art, ed.draft.scene);

    h
}

fn preview(app: &mut App, ui: &Ui, ed: &Editor, art: Rect, scene: &'static str) {
    let p = ui.painter().clone();
    sky(&p, art, kit::R.into(), scene);
    let shot = Shot::new(&ed.draft.id, &ed.draft.game_version, scene, Kind::Preview);
    if let Some(tex) = app.scenes.thumb(shot.clone()) {
        picture(&p, art, kit::R.into(), tex, [520, 200], Color32::WHITE);
    }

    let ppp = ui.ctx().pixels_per_point().min(1.5);
    let size = [(art.width() * ppp).round() as u32, (art.height() * ppp).round() as u32];
    let live = match app.scenes.live(shot, size) {
        Some(l) => l,
        None => return,
    };

    let tint = Color32::from_white_alpha((live.opacity * 255.0) as u8);
    let uv = Rect::from_min_max(pos2(0.0, 1.0), pos2(1.0, 0.0));
    p.add(egui::epaint::RectShape::filled(art, kit::R, tint).with_texture(live.texture, uv));
    if live.opacity < 1.0 {
        ui.ctx().request_repaint();
    }
}

fn scene_picker(app: &mut App, ui: &Ui, ed: &mut Editor, pos: egui::Pos2, w: f32) -> f32 {
    let cw = (w - 6.0 * 7.0) / 8.0;
    let name = st(11.0, 400, MUTED);
    let ch = 34.0 + 5.0 + name.line();
    let rows = SCENES.len().div_ceil(8);

    for (i, b) in SCENES.iter().enumerate() {
        let r = Rect::from_min_size(pos2(pos.x + (i % 8) as f32 * (cw + 6.0), pos.y + (i / 8) as f32 * (ch + 8.0)), vec2(cw, ch));
        let resp = kit::hit(ui, Id::new("scene-opt").with(b.id), r);
        let on = ed.draft.scene == b.id;
        let p = ui.painter().clone();
        let art = Rect::from_min_size(r.min, vec2(cw, 34.0));
        let t = ui.ctx().animate_bool_with_time(Id::new("scene-ring").with(b.id), on, 0.12);
        if t > 0.0 {
            p.rect_stroke(art.expand(2.0), 7, egui::Stroke::new(2.0, kit::fade(kit::ACCENT, t)), egui::StrokeKind::Inside);
        }

        sky(&p, art, kit::R_SM.into(), b.id);
        let shot = Shot::new(&ed.draft.id, &ed.draft.game_version, b.id, Kind::Tile);
        if let Some(tex) = app.scenes.thumb(shot) {
            picture(&p, art, kit::R_SM.into(), tex, [240, 150], Color32::WHITE);
        }

        app.scenes.thumb(Shot::new(&ed.draft.id, &ed.draft.game_version, b.id, Kind::Preview));

        let color = match on || resp.hovered() {
            true => TEXT,
            false => MUTED,
        };
        let g = kit::galley_clip(ui.ctx(), b.name, &name, cw);
        let gx = r.center().x - g.size().x / 2.0;
        kit::draw_galley(&p, pos2(gx, art.bottom() + 5.0), g, &name.color(color));
        if resp.clicked() {
            ed.draft.scene = b.id;
        }
    }

    rows as f32 * ch + (rows as f32 - 1.0) * 8.0
}

fn versions(app: &mut App, ui: &mut Ui, ed: &mut Editor, pos: egui::Pos2, w: f32) -> f32 {
    let y = pos.y + label(ui, pos, "Version");
    let tools_h = 8.0 + 30.0 + 8.0 + 32.0 + 8.0;
    let total = tools_h + 1.0 + LIST_H + 2.0;
    let frame = Rect::from_min_size(pos2(pos.x, y), vec2(w, total));
    let p = ui.painter().clone();
    kit::round_rect(&p, frame, kit::R, kit::BG, Some(LINE_2));

    let search = Rect::from_min_size(pos2(frame.left() + 9.0, y + 9.0), vec2(w - 18.0, 30.0));
    let f = kit::Field { pad_left: 31.0, bg: SURFACE, ..kit::field(&mut ed.search, "Search") };
    kit::input(ui, Id::new("edSearch"), search, f);
    kit::icon(&p, "search", pos2(search.left() + 17.0, search.center().y), 14.0, DIM);

    let chips = kit::Chips { items: KINDS, on: &ed.kind, size: 12.5, height: 26.0, pad: 10.0 };
    let (picked, _) = kit::chips(ui, Id::new("edKinds"), pos2(search.left(), search.bottom() + 8.0), &chips);
    if let Some(k) = picked {
        ed.kind = k;
        scroll::reset(ui.ctx(), Id::new("edVersions"));
    }

    let line_y = y + 1.0 + tools_h;
    kit::spacer_line(&p, line_y, frame.left() + 1.0, frame.right() - 1.0, LINE);
    let list = Rect::from_min_max(pos2(frame.left() + 1.0, line_y + 1.0), pos2(frame.right() - 1.0, frame.bottom() - 1.0));
    version_list(app, ui, ed, list);

    y + total - pos.y
}

fn version_list(app: &mut App, ui: &mut Ui, ed: &mut Editor, view: Rect) {
    let needle = ed.search.trim().to_lowercase();
    let all = app.store.manifest.clone();
    let rows: Vec<&ManifestEntry> = all
        .iter()
        .flat_map(|m| m.versions.iter())
        .filter(|v| kind_ok(&ed.kind, v))
        .filter(|v| app.loaders.allows(ed.draft.loader, &v.id))
        .filter(|v| needle.is_empty() || v.id.to_lowercase().contains(&needle))
        .collect();

    if rows.is_empty() {
        let s = st(BASE, 400, MUTED);
        kit::text_center(ui.painter(), pos2(view.center().x, view.top() + 40.0 + s.line() / 2.0), &empty_note(ed, &needle), &s);

        return;
    }

    let id = Id::new("edVersions");
    let sel = rows.iter().position(|v| v.id == ed.draft.game_version);
    let first = !ui.ctx().data(|d| d.get_temp::<bool>(id.with("placed")).unwrap_or(false));
    if let (true, Some(idx)) = (first, sel) {
        let at = 4.0 + idx as f32 * row_h() - view.height() / 2.0 + row_h() / 2.0;
        scroll::set_offset(ui.ctx(), id, at.max(0.0));
    }

    ui.ctx().data_mut(|d| d.insert_temp(id.with("placed"), true));
    let mut picked = None;
    scroll::area(ui, id, view, |ui, area| {
        let start = ((area.offset - 4.0) / row_h()).floor().max(0.0) as usize;
        let count = (view.height() / row_h()).ceil() as usize + 2;
        for (idx, v) in rows.iter().enumerate().skip(start).take(count) {
            let r = Rect::from_min_size(pos2(view.left() + 4.0, view.top() + 4.0 + idx as f32 * row_h() - area.offset), vec2(area.width - 8.0, row_h()));
            if version_row(ui, r, v, v.id == ed.draft.game_version) {
                picked = Some(v.id.clone());
            }
        }

        rows.len() as f32 * row_h() + 8.0
    });

    if let Some(v) = picked {
        pick_version(app, Some(ed), &v);
    }
}

fn empty_note(ed: &Editor, needle: &str) -> String {
    let kind = KINDS.iter().find(|(k, _)| *k == ed.kind).map(|(_, l)| l.to_lowercase()).unwrap_or_default();
    if !needle.is_empty() || ed.draft.loader == Loader::Vanilla {
        return "No versions match".to_string();
    }

    format!("No {kind} for {}", ed.draft.loader.label())
}

fn version_row(ui: &Ui, r: Rect, v: &ManifestEntry, on: bool) -> bool {
    let resp = kit::hit(ui, Id::new("ver").with(&v.id), r);
    let p = ui.painter();
    let fill = match (on, resp.hovered()) {
        (true, _) => Some(kit::accent_soft()),
        (false, true) => Some(SURFACE_2),
        _ => None,
    };
    if let Some(f) = fill {
        kit::round_rect(p, r, 5, f, None);
    }

    let color = match on {
        true => Color32::from_rgb(0xf3, 0xb3, 0x94),
        false => TEXT,
    };
    let mid = r.center().y;
    let b = st(13.0, 550, color);
    let bw = kit::width(ui.ctx(), &v.id, &b).max(96.0);
    kit::text_mid(p, r.left() + 9.0, mid, &v.id, &b);
    let small = st(12.0, 400, DIM);
    kit::text_mid(p, r.left() + 9.0 + bw + 10.0, mid, &v.kind.replace("old_", ""), &small);
    kit::text_right(p, r.right() - 9.0, mid - small.line() / 2.0, &fmt_date(&v.release_time), &small);

    resp.clicked()
}

fn options(app: &mut App, ui: &mut Ui, ed: &mut Editor, pos: egui::Pos2, w: f32) -> f32 {
    let mut y = pos.y;
    y += loader_field(app, ui, ed, pos2(pos.x, y), w) + 16.0;
    y += boost_row(app, ui, ed, pos2(pos.x, y), w) + 16.0;
    y += memory_field(app, ui, ed, pos2(pos.x, y), w) + 16.0;
    y += label(ui, pos2(pos.x, y), "JVM arguments");
    let f = kit::Field { mono: true, ..kit::field(&mut ed.draft.jvm_args, "Optional") };
    kit::input(ui, Id::new("edJvm"), Rect::from_min_size(pos2(pos.x, y), vec2(w, 34.0)), f);

    y + 34.0 - pos.y
}

fn loader_field(app: &mut App, ui: &Ui, ed: &mut Editor, pos: egui::Pos2, w: f32) -> f32 {
    let y = pos.y + label(ui, pos, "Loader");
    let seg = Rect::from_min_size(pos2(pos.x, y), vec2(w, 34.0));
    let p = ui.painter().clone();
    kit::round_rect(&p, seg, kit::R, SURFACE_2, Some(LINE));

    let bw = (w - 2.0 - 4.0 - 2.0 * 4.0) / 5.0;
    for (i, (loader, key, name)) in LOADERS.iter().enumerate() {
        let r = Rect::from_min_size(pos2(seg.left() + 3.0 + i as f32 * (bw + 2.0), seg.top() + 3.0), vec2(bw, 28.0));
        let off = loader_off(app, ed, *loader);
        let id = Id::new("edLoader").with(key);
        let resp = match off {
            true => ui.interact(r, id, egui::Sense::hover()),
            false => kit::hit(ui, id, r),
        };
        let on = ed.draft.loader == *loader;
        if on {
            kit::round_rect(&p, r, 5, SURFACE_3, None);
        }

        let color = match on || resp.hovered() {
            true => TEXT,
            false => MUTED,
        };
        let alpha = match off {
            true => 0.35,
            false => 1.0,
        };
        kit::text_center(&p, r.center(), name, &st(13.0, 400, kit::fade(color, alpha)));
        if resp.clicked() {
            choose_loader(app, ed, *loader);
        }
    }

    let row_y = seg.bottom() + 6.0 + 8.0;
    let mut x = pos.x;
    let opts = ed.support_for(ed.draft.loader).to_vec();
    if ed.draft.loader != Loader::Vanilla && !opts.is_empty() {
        let r = Rect::from_min_size(pos2(x, row_y), vec2(210.0, 30.0));
        let current = ed.draft.loader_version.clone().unwrap_or_default();
        let s = st(12.5, 400, TEXT);
        if kit::select_box(ui, Id::new("edLoaderVer"), r, &option_label(&opts, &current), &s).clicked() {
            loader_menu(app, r, &opts);
        }

        x = r.right() + 12.0;
    }

    let hint = st(12.0, 400, DIM);
    kit::text_mid(&p, x, row_y + 15.0, &ed.hint(), &hint);

    row_y + 30.0 - pos.y
}

fn option_label(opts: &[LoaderVersion], id: &str) -> String {
    let v = match opts.iter().find(|v| v.id == id) {
        Some(v) => v,
        None => return id.to_string(),
    };

    let tag = match (v.recommended, v.stable) {
        (true, _) => " (recommended)",
        (false, false) => " (beta)",
        _ => "",
    };

    format!("{}{tag}", v.id)
}

fn set_loader_version(app: &mut App, id: String) {
    if let Some(ed) = editor_mut(app) {
        ed.draft.loader_version = Some(id);
    }
}

fn loader_menu(app: &mut App, anchor: Rect, opts: &[LoaderVersion]) {
    let items = opts
        .iter()
        .map(|v| {
            let id = v.id.clone();
            Item::entry("", &option_label(opts, &v.id), "", move |app: &mut App| set_loader_version(app, id))
        })
        .collect();

    app.open_menu(anchor, items, false);
}

fn boost_row(app: &mut App, ui: &mut Ui, ed: &mut Editor, pos: egui::Pos2, w: f32) -> f32 {
    let off = ed.support_for(Loader::Fabric).is_empty();
    let text_w = w - 24.0 - 2.0 - 12.0 - 34.0;
    let b = st(BASE, 600, TEXT);
    let desc = st(12.5, 400, MUTED);
    let mods = st(12.0, 400, DIM);
    let names: Vec<&str> = app.store.snap.as_ref().map(|s| s.boost_mods.iter().map(|m| m.name).collect()).unwrap_or_default();
    let blurb = "Installs a set of performance mods for this version and keeps them updated. Requires Fabric.";
    let dg = kit::galley_wrap(ui.ctx(), blurb, &desc, text_w);
    let mg = kit::galley_wrap(ui.ctx(), &names.join(", "), &mods, text_w);
    let dh = dg.rows.len() as f32 * desc.line();
    let mh = mg.rows.len() as f32 * mods.line();
    let h = 12.0 + b.line() + 2.0 + dh + 8.0 + mh + 12.0 + 2.0;
    let r = Rect::from_min_size(pos, vec2(w, h));

    let id = Id::new("edBoost");
    let resp = kit::hit(ui, id, r);
    let mut p = ui.painter().clone();
    if off {
        p.set_opacity(0.5);
    }

    let bg = match resp.hovered() {
        true => SURFACE_2,
        false => Color32::TRANSPARENT,
    };
    kit::round_rect(&p, r, kit::R, bg, Some(LINE_2));
    let x = r.left() + 13.0;
    let mut y = r.top() + 13.0;
    kit::text(&p, pos2(x, y), "FPS Boost", &b);
    y += b.line() + 2.0;
    kit::draw_galley(&p, pos2(x, y), dg, &desc);
    y += dh + 8.0;
    kit::draw_galley(&p, pos2(x, y), mg, &mods);

    let mut sub = ui.new_child(egui::UiBuilder::new().max_rect(r));
    if off {
        sub.set_opacity(0.5);
    }

    kit::toggle(&sub, id, pos2(r.right() - 13.0 - 34.0, r.top() + 13.0), ed.draft.fps_boost);

    if resp.clicked() {
        toggle_boost(app, ed, off);
    }

    h
}

fn toggle_boost(app: &mut App, ed: &mut Editor, off: bool) {
    if off {
        app.toast("Fabric isn't available for this version yet", Toast::Info, 3800);
        return;
    }

    ed.draft.fps_boost = !ed.draft.fps_boost;
    if ed.draft.fps_boost {
        ed.set_loader(Loader::Fabric);
    }
}

fn memory_field(app: &mut App, ui: &Ui, ed: &mut Editor, pos: egui::Pos2, w: f32) -> f32 {
    let use_default = ed.draft.memory_mb.is_none();
    let default = app.store.settings().memory_mb;
    let mb = ed.draft.memory_mb.unwrap_or(default);
    let p = ui.painter().clone();

    let val = st(BASE, 600, TEXT);
    let small = st(12.0, 400, DIM);
    let tag = match use_default {
        true => "default",
        false => "custom",
    };
    let mut job = LayoutJob::default();
    let fmt = |s: &kit::Style| TextFormat { font_id: s.font(), color: s.color, valign: egui::Align::BOTTOM, line_height: Some(val.line()), ..Default::default() };
    job.append(&fmt_mem(mb), 0.0, fmt(&val));
    job.append(tag, 4.0, fmt(&small));
    let g = ui.ctx().fonts(|f| f.layout_job(job));
    let head_h = val.line();
    p.galley(pos2(pos.x + w - g.size().x, pos.y), g, TEXT);
    kit::text(&p, pos2(pos.x, pos.y + (head_h - LABEL.line()) / 2.0 + 1.0), "Memory", &LABEL);

    let mut y = pos.y + head_h + 6.0;
    let check = st(13.0, 400, MUTED);
    let row = Rect::from_min_size(pos2(pos.x, y), vec2(34.0 + 9.0 + kit::width(ui.ctx(), "Use default from settings", &check), check.line().max(20.0)));
    let tid = Id::new("edMemDefault");
    kit::toggle(ui, tid, pos2(row.left(), row.center().y - 10.0), use_default);
    kit::text_mid(&p, row.left() + 43.0, row.center().y, "Use default from settings", &check);
    if kit::hit(ui, tid.with("row"), row).clicked() {
        ed.draft.memory_mb = match ed.draft.memory_mb {
            None => Some(default),
            Some(_) => None,
        };
    }

    y = row.bottom() + 6.0;
    let track = Rect::from_min_size(pos2(pos.x, y + 2.0), vec2(w, 4.0));
    let max = app.store.memory_ceiling() as f32;
    if let Some(v) = kit::range(ui, Id::new("edMem"), track, mb as f32, 1024.0, max, 512.0, !use_default) {
        ed.draft.memory_mb = Some(v as u32);
    }

    y + 8.0 - pos.y
}
