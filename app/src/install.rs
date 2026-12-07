use std::collections::HashMap;

use egui::{Color32, Id, Rect, Ui, pos2, vec2};
use kiln_core::instance::{Instance, Loader};

use crate::App;
use crate::backend::{Progress, StateEvent};
use crate::common::{fmt_count, picture, sky};
use crate::kit::{self, ACCENT, Btn, DIM, ERR, MUTED, OK, SURFACE_3, TEXT, st};
use crate::modals::{Buttons, Modal, foot_buttons, foot_h, foot_line, foot_rect};
use crate::scene::{Kind, shot_for};
use crate::toast::Kind as Toast;

struct Step {
    id: &'static str,
    label: fn(&Instance) -> String,
    stages: &'static [&'static str],
    when: fn(&Instance) -> bool,
}

fn modded(i: &Instance) -> bool {
    i.loader != Loader::Vanilla
}

fn patched(i: &Instance) -> bool {
    matches!(i.loader, Loader::Forge | Loader::NeoForge)
}

fn boosted(i: &Instance) -> bool {
    i.fps_boost && i.loader == Loader::Fabric
}

fn always(_: &Instance) -> bool {
    true
}

const STEPS: &[Step] = &[
    Step {
        id: "loader",
        label: |i| format!("{} loader", i.loader.label()),
        stages: &["Loader info", "Loader profile", "Downloading installer", "Reading installer", "Loader libraries"],
        when: modded,
    },
    Step { id: "patch", label: |_| "Patching Minecraft".to_string(), stages: &["Downloading Minecraft", "Patching Minecraft"], when: patched },
    Step { id: "mods", label: |_| "FPS Boost mods".to_string(), stages: &["Picking performance mods", "Performance mods"], when: boosted },
    Step { id: "libs", label: |_| "Game libraries".to_string(), stages: &["Reading version", "Libraries"], when: always },
    Step { id: "assets", label: |_| "Assets".to_string(), stages: &["Assets"], when: always },
    Step { id: "java", label: |_| "Java runtime".to_string(), stages: &["Finding Java", "Java runtime"], when: always },
    Step { id: "natives", label: |_| "Finishing up".to_string(), stages: &["Unpacking natives"], when: always },
];

#[derive(Clone, Copy, PartialEq)]
pub enum Mark {
    Pending,
    Active,
    Done,
    Error,
}

#[derive(Clone, Copy, PartialEq)]
enum Status {
    Running,
    Done,
    Error,
}

struct Run {
    steps: Vec<&'static Step>,
    state: HashMap<&'static str, Mark>,
    detail: HashMap<&'static str, Progress>,
    status: Status,
    message: String,
    play: bool,
}

#[derive(Default)]
pub struct Installs {
    runs: HashMap<String, Run>,
}

impl Installs {
    pub fn percent(&self, id: &str) -> u32 {
        self.runs.get(id).map(overall).unwrap_or(0)
    }
}

fn new_run(inst: &Instance) -> Run {
    let steps: Vec<&'static Step> = STEPS.iter().filter(|s| (s.when)(inst)).collect();

    Run {
        state: steps.iter().map(|s| (s.id, Mark::Pending)).collect(),
        steps,
        detail: HashMap::new(),
        status: Status::Running,
        message: String::new(),
        play: false,
    }
}

fn advance(run: &mut Run, p: Progress) {
    let step = match run.steps.iter().find(|s| s.stages.contains(&p.stage.as_str())) {
        Some(s) => s.id,
        None => return,
    };

    for s in &run.steps {
        if s.id != step && run.state[s.id] == Mark::Active {
            run.state.insert(s.id, Mark::Done);
        }
    }

    run.state.insert(step, Mark::Active);
    run.detail.insert(step, p);
}

fn finish(run: &mut Run, ok: bool, message: Option<String>) {
    let end = match ok {
        true => Mark::Done,
        false => Mark::Error,
    };
    for s in &run.steps {
        if ok || run.state[s.id] == Mark::Active {
            run.state.insert(s.id, end);
        }
    }

    run.status = match ok {
        true => Status::Done,
        false => Status::Error,
    };
    run.message = message.unwrap_or_default();
}

fn fraction(p: Option<&Progress>) -> f64 {
    match p {
        Some(p) if p.total > 1.0 => p.done / p.total,
        _ => 0.0,
    }
}

fn overall(run: &Run) -> u32 {
    let mut sum = 0.0;
    for s in &run.steps {
        sum += match run.state[s.id] {
            Mark::Done => 1.0,
            Mark::Active => fraction(run.detail.get(s.id)),
            _ => 0.0,
        };
    }

    (sum / run.steps.len() as f64 * 100.0).round() as u32
}

fn shown_id(app: &App) -> Option<&str> {
    match app.overlay.modal.as_ref() {
        Some(Modal::Install(i)) if app.modal_shown() => Some(i.id.as_str()),
        _ => None,
    }
}

impl App {
    fn begin_install(&mut self, inst: &Instance) {
        let busy = self.store.status(&inst.id) == Some("installing");
        if busy && self.installs.runs.contains_key(&inst.id) {
            return;
        }

        self.installs.runs.insert(inst.id.clone(), new_run(inst));
        self.install(inst);
    }

    pub fn open_install(&mut self, inst: Instance, play: bool) {
        self.begin_install(&inst);
        if let Some(run) = self.installs.runs.get_mut(&inst.id) {
            run.play = run.play || play;
        }

        self.open_modal(Modal::Install(inst));
    }

    pub fn install_progress(&mut self, id: &str) {
        if self.store.status(id) != Some("installing") {
            return;
        }

        let p = match self.store.progress.get(id) {
            Some(p) => p.clone(),
            None => return,
        };

        if let Some(run) = self.installs.runs.get_mut(id) {
            advance(run, p);
        }
    }

    pub fn install_state(&mut self, ev: &StateEvent) {
        let end = ev.state == "installed" || ev.state == "error";
        let ok = ev.state == "installed";
        let run = match self.installs.runs.get_mut(&ev.instance) {
            Some(run) if run.status == Status::Running && end => run,
            _ => return,
        };

        finish(run, ok, ev.message.clone());
        self.install_done(&ev.instance, ok);
    }

    fn install_done(&mut self, id: &str, ok: bool) {
        let visible = shown_id(self) == Some(id);
        let inst = self.store.find(id);
        let (play, message) = self.installs.runs.get(id).map(|r| (r.play, r.message.clone())).unwrap_or_default();
        if !ok && !visible {
            let name = inst.as_ref().map(|i| i.name.clone()).unwrap_or_else(|| "Install".to_string());
            self.toast(&format!("{name}: {message}"), Toast::Err, 7000);

            return;
        }

        let inst = match inst.filter(|_| ok) {
            Some(i) => i,
            None => return,
        };

        if play {
            if visible {
                self.close_modal();
            }

            self.play(inst);

            return;
        }

        if !visible {
            self.toast(&format!("{} is ready to play", inst.name), Toast::Ok, 3800);
        }
    }
}

fn subtitle(inst: &Instance) -> String {
    let mut parts = vec![format!("Minecraft {}", inst.game_version)];
    if modded(inst) {
        let ver = inst.loader_version.clone().unwrap_or_default();
        parts.insert(0, format!("{} {ver}", inst.loader.label()).trim().to_string());
    }

    parts.join(" · ")
}

fn headline(inst: &Instance, status: Status) -> String {
    match status {
        Status::Running => format!("Setting up {}", inst.name),
        Status::Done => format!("{} is ready", inst.name),
        Status::Error => format!("Couldn't set up {}", inst.name),
    }
}

fn hero(app: &mut App, ui: &Ui, r: Rect, inst: &Instance, run: &Run) {
    let p = ui.painter().clone();
    let scene = crate::scene::scene_of(&inst.id, inst.scene.as_deref());
    let radius = kit::radius(9, 9, 0, 0);
    sky(&p, r, radius, scene);
    let shot = shot_for(&inst.id, &inst.game_version, inst.scene.as_deref(), Kind::Preview);
    if let Some(tex) = app.scenes.thumb(shot) {
        picture(&p, r, radius, tex, [520, 200], Color32::WHITE);
    }

    let shade = |a: f32| kit::rgba(14, 13, 12, a);
    kit::vgrad(&p, r, &[(0.0, shade(0.0)), (0.3, shade(0.0)), (1.0, shade(0.85))]);

    let title = st(17.0, 650, TEXT).ls(-0.01);
    let sub = st(12.5, 400, kit::rgba(235, 230, 225, 0.75));
    let bottom = r.bottom() - 14.0;
    let max = r.width() - 18.0 - 80.0;
    let top = bottom - sub.line() - 1.0 - title.line();
    kit::text_clip(&p, pos2(r.left() + 18.0, top), &headline(inst, run.status), &title, max);
    kit::text_clip(&p, pos2(r.left() + 18.0, top + title.line() + 1.0), &subtitle(inst), &sub, max);

    if run.status == Status::Error {
        return;
    }

    let pct = st(22.0, 650, TEXT);
    kit::text_right(&p, r.right() - 18.0, bottom - pct.line(), &format!("{}%", percent(run)), &pct);
}

fn percent(run: &Run) -> u32 {
    match run.status {
        Status::Done => 100,
        _ => overall(run),
    }
}

pub fn mark(p: &egui::Painter, c: egui::Pos2, m: Mark) {
    match m {
        Mark::Pending => {
            p.circle_stroke(c, 2.75, egui::Stroke::new(1.5, kit::LINE_2));
        }
        Mark::Active => kit::spin(p, c, 14.0, ACCENT),
        Mark::Done => kit::icon_w(p, "check", c, 15.0, OK, 2.4),
        Mark::Error => kit::icon_w(p, "x", c, 15.0, ERR, 2.4),
    }
}

fn step_row(ui: &Ui, pos: egui::Pos2, w: f32, run: &Run, inst: &Instance, s: &Step) -> f32 {
    let p = ui.painter();
    let m = run.state[s.id];
    let detail = run.detail.get(s.id).filter(|_| m == Mark::Active);
    let label = (s.label)(inst);
    let (weight, color) = match m {
        Mark::Pending => (500, DIM),
        Mark::Done => (500, MUTED),
        Mark::Error => (550, ERR),
        Mark::Active => (550, TEXT),
    };
    let b = st(13.0, weight, color);
    let small = st(12.0, 400, DIM);
    let top = pos.y + 7.0;
    mark(p, pos2(pos.x + 9.0, top + 1.0 + 9.0), m);

    let x = pos.x + 18.0 + 12.0;
    let right = pos.x + w;
    let bw = kit::text(p, pos2(x, top), &label, &b);
    let known = detail.filter(|d| d.total > 1.0);
    let count = known.map(|d| format!("{} / {}", fmt_count(d.done), fmt_count(d.total))).unwrap_or_default();
    let em = st(12.0, 400, MUTED);
    let ew = kit::text_right(p, right, top + kit::inline_shift(13.0, 12.0), &count, &em);

    let sub = detail.map(|d| d.stage.clone()).filter(|st| *st != label).unwrap_or_default();
    let room = right - ew - 8.0 - (x + bw + 8.0);
    kit::text_clip(p, pos2(x + bw + 8.0, top + kit::inline_shift(13.0, 12.0)), &sub, &small, room.max(0.0));

    let line = b.line();
    let d = match known {
        Some(d) => d,
        None => return line + 14.0,
    };

    let bar = Rect::from_min_size(pos2(x, top + line + 7.0), vec2(right - x, 3.0));
    kit::progress_track(p, bar, fraction(Some(d)) as f32, ACCENT);

    line + 7.0 + 3.0 + 14.0
}

pub fn draw(app: &mut App, ui: &mut Ui, r: Rect, inst: &mut Instance) -> f32 {
    if let Some(fresh) = app.store.find(&inst.id) {
        *inst = fresh;
    }

    let run = match app.installs.runs.remove(&inst.id) {
        Some(run) => run,
        None => return 0.0,
    };

    let h = body(app, ui, r, inst, &run);
    if !app.installs.runs.contains_key(&inst.id) {
        app.installs.runs.insert(inst.id.clone(), run);
    }

    h
}

fn body(app: &mut App, ui: &mut Ui, r: Rect, inst: &Instance, run: &Run) -> f32 {
    let hero_r = Rect::from_min_size(r.min, vec2(r.width(), 150.0));
    hero(app, ui, hero_r, inst, run);

    let track = Rect::from_min_size(pos2(r.left(), hero_r.bottom()), vec2(r.width(), 3.0));
    let p = ui.painter().clone();
    p.rect_filled(track, 0, SURFACE_3);
    let target = percent(run) as f32 / 100.0;
    let shown = ui.ctx().animate_value_with_time(Id::new("ins-fill").with(&inst.id), target, 0.25);
    let fill = match run.status {
        Status::Error => ERR,
        _ => ACCENT,
    };
    p.rect_filled(Rect::from_min_size(track.min, vec2(r.width() * shown, 3.0)), 0, fill);

    let mut y = track.bottom() + 10.0;
    for s in &run.steps {
        y += step_row(ui, pos2(r.left() + 18.0, y), r.width() - 36.0, run, inst, s);
    }

    y += 14.0;
    let total = y + foot_h() - r.top();
    let foot = foot_rect(r, r.top() + total);
    foot_line(ui, foot);
    footer(app, ui, foot, inst, run);

    total
}

fn footer(app: &mut App, ui: &Ui, foot: Rect, inst: &Instance, run: &Run) {
    let hint = st(12.0, 400, DIM);
    let mid = foot.center().y + 0.5;
    let (text, color) = match run.status {
        Status::Done => ("Everything's downloaded.".to_string(), DIM),
        Status::Error => (run.message.clone(), ERR),
        Status::Running => ("This keeps going if you close the window.".to_string(), DIM),
    };

    if run.status == Status::Running {
        kit::text_mid(ui.painter(), foot.left() + 18.0, mid, &text, &hint);
        let spec = kit::btn_spec(Btn::Ghost, "Hide");
        let (hide, _) = kit::btn_right(ui, Id::new("ins-hide"), foot.right() - 18.0, mid, &spec);
        if hide.clicked() {
            app.close_modal();
        }

        return;
    }

    let (main, icon) = match run.status {
        Status::Done => ("Play", Some("play")),
        _ => ("Retry", None),
    };
    let b = Buttons { ghost: "Close", main, kind: Btn::Accent, icon };
    let room = foot.width() - 36.0 - 200.0;
    kit::text_clip(ui.painter(), pos2(foot.left() + 18.0, mid - hint.line() / 2.0), &text, &hint.color(color), room);
    let (close, go) = foot_buttons(ui, foot, &b);
    if close {
        app.close_modal();
    }

    if go && run.status == Status::Done {
        app.close_modal();
        app.play(inst.clone());
    }

    if go && run.status == Status::Error {
        app.installs.runs.insert(inst.id.clone(), new_run(inst));
        app.install(inst);
    }
}
