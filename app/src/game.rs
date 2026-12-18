use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use anyhow::{Context, Result};
use kiln_core::account::{self, Account};
use kiln_core::logparse::LogParser;
use kiln_core::settings::{self, Settings};
use kiln_core::launch::QuickPlay;
use kiln_core::{Launcher, ProgressFn, content, instance, launch};
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::sync::oneshot;

use crate::backend::{self, LogEvent, Msg, Progress, StateEvent, launcher};
use crate::ingame;

#[derive(Default)]
pub struct Games {
    inner: Mutex<HashMap<String, Option<oneshot::Sender<()>>>>,
}

impl Games {
    pub fn claim(&self, id: &str) -> bool {
        let mut map = self.inner.lock().unwrap();
        if map.contains_key(id) {
            return false;
        }

        map.insert(id.to_string(), None);

        true
    }

    fn arm(&self, id: &str, tx: oneshot::Sender<()>) {
        self.inner.lock().unwrap().insert(id.to_string(), Some(tx));
    }

    fn release(&self, id: &str) {
        self.inner.lock().unwrap().remove(id);
    }

    pub fn kill(&self, id: &str) -> bool {
        let tx = self.inner.lock().unwrap().get_mut(id).and_then(|t| t.take());

        tx.map(|t| t.send(()).is_ok()).unwrap_or(false)
    }

    pub fn is_running(&self, id: &str) -> bool {
        self.inner.lock().unwrap().contains_key(id)
    }

    pub fn running(&self) -> Vec<String> {
        self.inner.lock().unwrap().keys().cloned().collect()
    }
}

fn emit_state(id: &str, state: &str, message: Option<String>) {
    backend::send(Msg::State(StateEvent { instance: id.to_string(), state: state.to_string(), message }));
}

fn emit_log(id: &str, level: &str, thread: &str, text: &str) {
    let ev = LogEvent { instance: id.to_string(), level: level.to_string(), thread: thread.to_string(), text: text.to_string() };
    backend::send(Msg::Log(ev));
}

fn progress_fn(id: &str) -> ProgressFn {
    let id = id.to_string();

    Arc::new(move |p| {
        let ev = Progress { instance: id.clone(), stage: p.stage, done: p.done as f64, total: p.total as f64 };
        backend::send(Msg::Progress(ev));
    })
}

fn report(id: &str, res: Result<String>, ok: &str) {
    match res {
        Ok(msg) => emit_state(id, ok, Some(msg)),
        Err(e) => {
            let msg = format!("{e:#}");
            emit_log(id, "ERROR", "Kiln", &msg);
            emit_state(id, "error", Some(msg));
        }
    }
}

pub async fn install(id: String) {
    emit_state(&id, "installing", None);

    let res = install_instance(&launcher(), &id).await;
    backend::games().release(&id);
    report(&id, res, "installed");
}

async fn install_instance(l: &Arc<Launcher>, id: &str) -> Result<String> {
    let settings = settings::load(&l.paths).await;
    let progress = progress_fn(id);
    let mut inst = instance::get(&l.paths, id).await?;
    let version_id = launch::install_all(l, &mut inst, &settings.java_path, &progress).await?;
    emit_log(id, "INFO", "Kiln", &format!("Installed {version_id}"));

    Ok(version_id)
}

pub async fn run(id: String, quick: Option<QuickPlay>) {
    emit_state(&id, "preparing", None);

    let res = run_game(&launcher(), &id, quick).await;
    backend::games().release(&id);
    show_window();
    report(&id, res, "exited");
}

async fn ingame_bridge(l: &Arc<Launcher>, inst: &instance::Instance, version_id: &str, account: &Account) -> Option<ingame::Bridge> {
    match ingame::attach(l, inst, version_id, account).await {
        Ok(b) => b,
        Err(e) => {
            emit_log(&inst.id, "WARN", "Kiln", &format!("In-game menu unavailable: {e:#}"));
            None
        }
    }
}

async fn run_game(l: &Arc<Launcher>, id: &str, quick: Option<QuickPlay>) -> Result<String> {
    let settings = settings::load(&l.paths).await;
    let account = pick_account(l, &settings).await?;
    let account = kiln_core::msa::ensure_fresh(l, account).await?;
    let progress = progress_fn(id);

    let mut inst = instance::get(&l.paths, id).await?;
    let version_id = launch::prepare_instance(l, &mut inst, &progress).await?;
    let bridge = match settings.ingame_menu {
        true => ingame_bridge(l, &inst, &version_id, &account).await,
        false => None,
    };
    let jvm = bridge.as_ref().map(|b| b.jvm.clone()).unwrap_or_default();
    let plan = launch::plan(l, &inst, &version_id, &account, &settings, &jvm, &progress).await?;
    launch::mark_installed(l, &mut inst, &version_id).await?;
    emit_log(id, "INFO", "Kiln", &format!("Launching {} as {}", version_id, account.name));
    emit_log(id, "INFO", "Kiln", &plan.summary);

    let mut command = plan.command;
    command.args(launch::quick_args(l, &inst, quick.as_ref()).await);
    let mut child = command.spawn().context("couldn't start Java")?;
    pipe_output(id, child.stdout.take(), false);
    pipe_output(id, child.stderr.take(), true);

    let (tx, rx) = oneshot::channel();
    backend::games().arm(id, tx);
    emit_state(id, "running", None);
    if settings.hide_on_launch {
        hide_window();
    }

    let started = Instant::now();
    let since = kiln_core::now();
    let finished = tokio::select! {
        status = child.wait() => Some(status),
        _ = rx => None,
    };

    let stopped = finished.is_none();
    let status = match finished {
        Some(s) => s?,
        None => {
            let _ = child.kill().await;
            child.wait().await?
        }
    };

    record_playtime(l, id, started.elapsed().as_secs()).await;

    if stopped {
        return Ok("Game was stopped".to_string());
    }

    let code = match status.code() {
        Some(c) => c,
        None => return Ok(crashed(l, id, signal_reason(&status), since).await),
    };

    if code == 0 {
        return Ok("Game exited with code 0".to_string());
    }

    Ok(crashed(l, id, format!("Exit code {code}"), since).await)
}

#[cfg(unix)]
fn signal_reason(status: &std::process::ExitStatus) -> String {
    use std::os::unix::process::ExitStatusExt;

    let signal = status.signal().unwrap_or(0);
    let name = match signal {
        6 => " (SIGABRT)",
        9 => " (SIGKILL)",
        11 => " (SIGSEGV)",
        _ => "",
    };

    format!("Killed by signal {signal}{name}")
}

#[cfg(not(unix))]
fn signal_reason(_status: &std::process::ExitStatus) -> String {
    "Unknown exit".to_string()
}

async fn crashed(l: &Launcher, id: &str, reason: String, since: u64) -> String {
    let crash = match content::crash_since(&l.paths, id, since).await {
        Some(c) => c,
        None => return format!("Crashed: {reason}"),
    };

    emit_log(id, "ERROR", "Kiln", &format!("Minecraft crashed: {}", crash.description));
    emit_log(id, "ERROR", "Kiln", &crash.cause);
    emit_log(id, "ERROR", "Kiln", &format!("Crash report: {}", crash.path.display()));
    let cause = crash.cause.split(':').next().unwrap_or_default().rsplit('.').next().unwrap_or_default().to_string();

    format!("Crashed: {}", [crash.description, cause].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · "))
}

async fn pick_account(l: &Launcher, settings: &Settings) -> Result<Account> {
    let list = account::load(&l.paths).await;
    let chosen = settings
        .selected_account
        .as_ref()
        .and_then(|sel| list.iter().find(|a| &a.id == sel))
        .or(list.first());

    chosen.cloned().context("Add an account before playing")
}

async fn record_playtime(l: &Launcher, id: &str, secs: u64) {
    let mut inst = match instance::get(&l.paths, id).await {
        Ok(i) => i,
        Err(_) => return,
    };

    inst.playtime += secs;
    inst.last_played = Some(kiln_core::now());
    let _ = instance::save(&l.paths, &inst).await;
}

async fn record_join(id: String, ip: String) {
    let l = launcher();
    let mut inst = match instance::get(&l.paths, &id).await {
        Ok(i) => i,
        Err(_) => return,
    };

    inst.record_join(&ip, kiln_core::now());
    let _ = instance::save(&l.paths, &inst).await;
}

fn pipe_output<R: AsyncRead + Unpin + Send + 'static>(id: &str, reader: Option<R>, stderr: bool) {
    let reader = match reader {
        Some(r) => r,
        None => return,
    };

    backend::spawn(read_log(id.to_string(), reader, stderr));
}

async fn read_log<R: AsyncRead + Unpin>(id: String, reader: R, stderr: bool) {
    let mut reader = BufReader::new(reader);
    let mut parser = LogParser::default();
    let mut buf = Vec::new();

    while reader.read_until(b'\n', &mut buf).await.unwrap_or(0) > 0 {
        let line = String::from_utf8_lossy(&buf).trim_end().to_string();
        buf.clear();
        let out = match parser.feed(&line, stderr) {
            Some(o) => o,
            None => continue,
        };

        if let Some(ip) = content::join_line(&out.text) {
            backend::spawn(record_join(id.clone(), ip));
        }

        emit_log(&id, &out.level, &out.thread, &out.text);
    }
}

fn hide_window() {
    backend::ctx().send_viewport_cmd(egui::ViewportCommand::Visible(false));
}

fn show_window() {
    let ctx = backend::ctx();
    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
}
