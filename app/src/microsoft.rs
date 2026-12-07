use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use egui::{Color32, Id, Rect, Ui, pos2, vec2};
use kiln_core::account::Account;
use kiln_core::msa::{self, BrowserLogin, DeviceCode, Step};

use crate::App;
use crate::backend::{self, Msg, MsaWait, Res};
use crate::install::{Mark, mark};
use crate::kit::{self, BASE, Btn, DIM, ERR, LINE_2, MUTED, SURFACE_2, SURFACE_3, TEXT, btn_spec, st};
use crate::modals::{Buttons, Head, Modal, foot_buttons, foot_h, foot_line, foot_rect, head, wrap};
use crate::toast::Kind as Toast;

static RUN: AtomicU64 = AtomicU64::new(0);

const LINK_STEPS: [(&str, Option<Step>); 4] =
    [("Microsoft account", None), ("Xbox Live", Some(Step::Xbox)), ("Minecraft", Some(Step::Minecraft)), ("Profile and skin", Some(Step::Profile))];

const LOGO: [Color32; 4] =
    [Color32::from_rgb(0xf2, 0x50, 0x22), Color32::from_rgb(0x7f, 0xba, 0x00), Color32::from_rgb(0x00, 0xa4, 0xef), Color32::from_rgb(0xff, 0xb9, 0x00)];

enum Stage {
    Starting,
    Browser(String),
    Code(DeviceCode),
    Linking(Step),
    Failed(String),
}

pub struct MsaFlow {
    stage: Stage,
    since: f64,
    cancel: Arc<AtomicBool>,
    run: u64,
    copied: f64,
    browser: bool,
    popup: Option<Child>,
}

impl Drop for MsaFlow {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        close_popup(self);
    }
}

fn signin_exe() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let path = exe.with_file_name(format!("kiln-signin{}", std::env::consts::EXE_SUFFIX));

    path.exists().then_some(path)
}

fn open_popup(url: &str) -> Option<Child> {
    let child = signin_exe().and_then(|p| Command::new(p).arg(url).spawn().ok());
    if child.is_none() {
        backend::open_url(url.to_string());
    }

    child
}

fn close_popup(flow: &mut MsaFlow) {
    if let Some(mut c) = flow.popup.take() {
        let _ = c.kill();
        let _ = c.wait();
    }
}

fn poll_popup(flow: &mut MsaFlow) {
    if !matches!(flow.stage, Stage::Browser(_)) {
        return close_popup(flow);
    }

    let status = match flow.popup.as_mut().map(|c| c.try_wait()) {
        Some(Ok(Some(s))) => s,
        _ => return,
    };

    flow.popup = None;
    if let (false, Stage::Browser(url)) = (status.success(), &flow.stage) {
        backend::open_url(url.clone());
    }
}

pub fn logo(p: &egui::Painter, at: egui::Pos2, cell: f32, alpha: f32) {
    for (i, c) in LOGO.iter().enumerate() {
        let pos = pos2(at.x + (i % 2) as f32 * (cell + 1.0), at.y + (i / 2) as f32 * (cell + 1.0));
        p.rect_filled(Rect::from_min_size(pos, vec2(cell, cell)), 0, kit::fade(*c, alpha));
    }
}

pub fn available() -> bool {
    msa::client_id().is_some()
}

pub fn open(app: &mut App) {
    let client = match msa::client_id() {
        Some(c) => c.to_string(),
        None => return,
    };

    let mut flow = MsaFlow { stage: Stage::Starting, since: 0.0, cancel: Arc::new(AtomicBool::new(false)), run: 0, copied: -10.0, browser: true, popup: None };
    begin(&mut flow, client, true);
    app.open_modal(Modal::Microsoft(Box::new(flow)));
}

fn begin(flow: &mut MsaFlow, client: String, browser: bool) {
    flow.cancel.store(true, Ordering::Relaxed);
    flow.cancel = Arc::new(AtomicBool::new(false));
    flow.run = RUN.fetch_add(1, Ordering::Relaxed) + 1;
    flow.stage = Stage::Starting;
    flow.browser = browser;

    let run = flow.run;
    let cancel = flow.cancel.clone();
    if browser {
        backend::call(backend::msa_browser(client.clone()), move |app, res| got_browser(app, run, client, cancel, res));
        return;
    }

    backend::call(backend::msa_code(client.clone()), move |app, res| got_code(app, run, client, cancel, res));
}

fn retry(flow: &mut MsaFlow, browser: bool) {
    if let Some(client) = msa::client_id() {
        begin(flow, client.to_string(), browser);
    }
}

fn flow_mut(app: &mut App, run: u64) -> Option<&mut MsaFlow> {
    match app.overlay.modal.as_mut() {
        Some(Modal::Microsoft(f)) if f.run == run => Some(f.as_mut()),
        _ => None,
    }
}

fn got_code(app: &mut App, run: u64, client: String, cancel: Arc<AtomicBool>, res: Res<DeviceCode>) {
    let res = res.map(|code| (Stage::Code(code.clone()), MsaWait::Code(code)));
    waiting(app, run, client, cancel, res);
}

fn got_browser(app: &mut App, run: u64, client: String, cancel: Arc<AtomicBool>, res: Res<BrowserLogin>) {
    let res = res.map(|login| (Stage::Browser(login.url.clone()), MsaWait::Browser(login)));
    waiting(app, run, client, cancel, res);
}

fn waiting(app: &mut App, run: u64, client: String, cancel: Arc<AtomicBool>, res: Res<(Stage, MsaWait)>) {
    let now = backend::ctx().input(|i| i.time);
    let flow = match flow_mut(app, run) {
        Some(f) => f,
        None => return,
    };

    let (stage, wait) = match res {
        Ok(v) => v,
        Err(e) => {
            flow.stage = Stage::Failed(e);
            return;
        }
    };

    if let Stage::Browser(url) = &stage {
        flow.popup = open_popup(url);
    }

    flow.stage = stage;
    flow.since = now;
    let step = move |s: Step| backend::send(Msg::Job(Box::new(move |app: &mut App| set_stage(app, run, Stage::Linking(s)))));
    backend::call(backend::msa_finish(client, wait, cancel, step), move |app, res| finished(app, run, res));
}

fn set_stage(app: &mut App, run: u64, stage: Stage) {
    if let Some(f) = flow_mut(app, run) {
        f.stage = stage;
    }
}

fn finished(app: &mut App, run: u64, res: Res<Account>) {
    let acc = match res {
        Ok(a) => a,
        Err(e) => return set_stage(app, run, Stage::Failed(e)),
    };

    app.refresh();
    app.toast(&format!("Signed in as {}", acc.name), Toast::Ok, 3800);
    if flow_mut(app, run).is_some() {
        app.close_modal();
    }
}

fn sign_in_url(code: &DeviceCode) -> String {
    format!("{}?otc={}", code.verification_uri, code.user_code)
}

fn badge(p: &egui::Painter, center: egui::Pos2, n: usize) {
    p.circle_filled(center, 10.0, SURFACE_3);
    kit::text_center(p, center, &n.to_string(), &st(11.5, 600, MUTED));
}

fn numbered(ui: &Ui, pos: egui::Pos2, n: usize, label: &str, sub: &str) -> f32 {
    let p = ui.painter();
    let s = st(BASE, 550, TEXT);
    let mid = pos.y + s.line() / 2.0;
    badge(p, pos2(pos.x + 10.0, mid), n);
    let w = kit::text(p, pos2(pos.x + 32.0, pos.y), label, &s);
    if !sub.is_empty() {
        let small = st(12.5, 400, kit::ACCENT);
        kit::text(p, pos2(pos.x + 32.0 + w + 6.0, pos.y + kit::inline_shift(BASE, 12.5)), sub, &small);
    }

    s.line()
}

fn code_box(app: &mut App, ui: &Ui, r: Rect, code: &DeviceCode, flow: &mut MsaFlow) {
    let now = ui.input(|i| i.time);
    let box_hit = kit::hit(ui, Id::new("msa-code"), r);
    let border = match box_hit.hovered() {
        true => kit::fade(kit::ACCENT, 0.6),
        false => LINE_2,
    };
    kit::round_rect(ui.painter(), r, kit::R, SURFACE_2, Some(border));

    let copied = now - flow.copied < 1.6;
    let (label, icon) = match copied {
        true => ("Copied", "check"),
        false => ("Copy", "copy"),
    };
    let spec = btn_spec(Btn::Ghost, label).small().icon(icon);
    let (btn, br) = kit::btn_right(ui, Id::new("msa-copy"), r.right() - 14.0, r.center().y, &spec);

    let big = st(26.0, 400, TEXT).mono().ls(0.14);
    let center = pos2(r.left() + (br.left() - r.left()) / 2.0, r.center().y);
    kit::text_center(ui.painter(), center, &code.user_code, &big);
    if btn.clicked() || box_hit.clicked() {
        ui.ctx().copy_text(code.user_code.clone());
        flow.copied = now;
        app.toast("Code copied", Toast::Info, 1800);
    }

    if copied {
        ui.ctx().request_repaint();
    }
}

fn countdown(flow: &MsaFlow, code: &DeviceCode, now: f64) -> String {
    let left = (code.expires_in as f64 - (now - flow.since)).max(0.0) as u64;

    format!("Code expires in {}:{:02}", left / 60, left % 60)
}

fn code_body(app: &mut App, ui: &Ui, pos: egui::Pos2, w: f32, flow: &mut MsaFlow, code: &DeviceCode) -> f32 {
    let mut y = pos.y;
    y += numbered(ui, pos2(pos.x, y), 1, "Open", "microsoft.com/link") + 12.0;
    y += numbered(ui, pos2(pos.x, y), 2, "Enter this code", "") + 10.0;

    let r = Rect::from_min_size(pos2(pos.x, y), vec2(w, 66.0));
    code_box(app, ui, r, code, flow);
    y += 66.0 + 12.0;
    y += numbered(ui, pos2(pos.x, y), 3, "Sign in with the account that owns Minecraft", "") + 20.0;

    let now = ui.input(|i| i.time);
    let h = waiting_row(ui, pos2(pos.x, y), w, "Waiting for you to sign in…", &countdown(flow, code, now));

    y + h - pos.y
}

fn waiting_row(ui: &Ui, pos: egui::Pos2, w: f32, label: &str, right: &str) -> f32 {
    let p = ui.painter();
    let s = st(12.5, 400, MUTED);
    let mid = pos.y + s.line() / 2.0;
    kit::spin(p, pos2(pos.x + 7.0, mid), 14.0, kit::ACCENT);
    kit::text_mid(p, pos.x + 22.0, mid, label, &s);
    if !right.is_empty() {
        kit::text_right(p, pos.x + w, pos.y, right, &st(12.5, 400, DIM));
    }

    s.line()
}

fn browser_body(ui: &Ui, pos: egui::Pos2, w: f32, popup: bool) -> f32 {
    let (intro, last, wait) = match popup {
        true => ("Sign in in the window that just opened.", "The window closes itself when you're done", "Waiting for you to sign in…"),
        false => ("Microsoft's sign-in page is open in your browser.", "Come back here, Kiln does the rest", "Waiting for your browser…"),
    };
    let mut y = pos.y + wrap(ui, pos, w, intro, &st(BASE, 400, MUTED)) + 16.0;
    y += numbered(ui, pos2(pos.x, y), 1, "Pick the account that owns Minecraft", "") + 12.0;
    y += numbered(ui, pos2(pos.x, y), 2, "Click Accept to let Kiln sign in", "") + 12.0;
    y += numbered(ui, pos2(pos.x, y), 3, last, "") + 20.0;
    let h = waiting_row(ui, pos2(pos.x, y), w, wait, "");

    y + h - pos.y
}

fn starting_body(ui: &Ui, pos: egui::Pos2, w: f32, browser: bool) -> f32 {
    let label = match browser {
        true => "Opening sign-in…",
        false => "Getting a sign-in code…",
    };
    let p = ui.painter();
    let mid = pos.x + w / 2.0;
    kit::spin(p, pos2(mid, pos.y + 24.0), 22.0, kit::ACCENT);
    let s = st(BASE, 400, MUTED);
    kit::text_center(p, pos2(mid, pos.y + 54.0 + s.line() / 2.0), label, &s);

    54.0 + s.line() + 8.0
}

fn step_mark(current: Step, step: Option<Step>) -> Mark {
    let order = |s: Option<Step>| LINK_STEPS.iter().position(|(_, x)| *x == s).unwrap_or(0);
    let (at, me) = (order(Some(current)), order(step));
    if me < at {
        return Mark::Done;
    }

    match me == at {
        true => Mark::Active,
        false => Mark::Pending,
    }
}

fn linking_body(ui: &Ui, pos: egui::Pos2, current: Step) -> f32 {
    let p = ui.painter();
    let mut y = pos.y;
    for (label, step) in LINK_STEPS {
        let m = step_mark(current, step);
        let color = match m {
            Mark::Active => TEXT,
            Mark::Pending => DIM,
            _ => MUTED,
        };
        let s = st(13.0, 500, color);
        mark(p, pos2(pos.x + 9.0, y + s.line() / 2.0), m);
        kit::text(p, pos2(pos.x + 30.0, y), label, &s);
        y += s.line() + 14.0;
    }

    y - 14.0 - pos.y
}

fn failed_body(ui: &Ui, pos: egui::Pos2, w: f32, message: &str) -> f32 {
    let p = ui.painter();
    let head = st(14.0, 600, TEXT);
    let mid = pos.y + head.line() / 2.0;
    kit::icon_w(p, "alert", pos2(pos.x + 9.0, mid), 17.0, ERR, 2.0);
    kit::text(p, pos2(pos.x + 28.0, pos.y), "Couldn't sign in", &head);
    let body = wrap(ui, pos2(pos.x + 28.0, pos.y + head.line() + 6.0), w - 28.0, message, &st(BASE, 400, MUTED));

    head.line() + 6.0 + body
}

fn body(app: &mut App, ui: &mut Ui, pos: egui::Pos2, w: f32, flow: &mut MsaFlow) -> f32 {
    match &flow.stage {
        Stage::Starting => starting_body(ui, pos, w, flow.browser),
        Stage::Browser(_) => browser_body(ui, pos, w, flow.popup.is_some()),
        Stage::Code(c) => {
            let code = c.clone();
            code_body(app, ui, pos, w, flow, &code)
        }
        Stage::Linking(s) => linking_body(ui, pos, *s),
        Stage::Failed(e) => {
            let msg = e.clone();
            failed_body(ui, pos, w, &msg)
        }
    }
}

fn buttons(flow: &MsaFlow) -> Buttons<'static> {
    let (ghost, main, icon) = match &flow.stage {
        Stage::Browser(_) => ("Use a code instead", "Open in browser", Some("external")),
        Stage::Code(_) => ("Cancel", "Open sign-in page", Some("external")),
        Stage::Failed(_) => ("Close", "Try again", None),
        _ => ("Cancel", "", None),
    };

    Buttons { ghost, main, kind: Btn::Accent, icon }
}

fn primary(flow: &mut MsaFlow) {
    if let Stage::Browser(url) = &flow.stage {
        backend::open_url(url.clone());
        close_popup(flow);
        return;
    }

    if let Stage::Code(code) = &flow.stage {
        let ctx = backend::ctx();
        ctx.copy_text(code.user_code.clone());
        flow.copied = ctx.input(|i| i.time);
        backend::open_url(sign_in_url(code));
        return;
    }

    retry(flow, flow.browser);
}

fn secondary(app: &mut App, flow: &mut MsaFlow) {
    if !matches!(flow.stage, Stage::Browser(_)) {
        app.close_modal();
        return;
    }

    retry(flow, false);
}

pub fn draw(app: &mut App, ui: &mut Ui, r: Rect, flow: &mut MsaFlow) -> f32 {
    poll_popup(flow);
    let (top, close) = head(ui, r, &Head { title: "Sign in with Microsoft", close: true });
    if close {
        app.close_modal();
    }

    let left = r.left() + 18.0;
    let w = r.width() - 36.0;
    let h = body(app, ui, pos2(left, r.top() + top + 18.0), w, flow);

    let bottom = r.top() + top + 18.0 + h + 20.0 + foot_h();
    let foot = foot_rect(r, bottom);
    foot_line(ui, foot);
    let (no, yes) = foot_buttons(ui, foot, &buttons(flow));
    if no {
        secondary(app, flow);
    }

    if yes {
        primary(flow);
    }

    bottom - r.top()
}
