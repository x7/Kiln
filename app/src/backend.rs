use std::collections::HashSet;
use std::future::Future;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, OnceLock};

use kiln_core::account::{self, Account};
use kiln_core::msa::{self, BrowserLogin, DeviceCode, Step};
use kiln_core::instance::{self, Instance, InstanceDraft, Loader};
use kiln_core::loaders::{self, LoaderVersion};
use kiln_core::manifest::Manifest;
use kiln_core::settings::{self, Settings};
use kiln_core::{Launcher, mods};
use tokio::runtime::Runtime;

use crate::App;
use crate::game::{self, Games};

pub type Job = Box<dyn FnOnce(&mut App) + Send>;

pub struct StateEvent {
    pub instance: String,
    pub state: String,
    pub message: Option<String>,
}

#[derive(Clone, Default)]
pub struct Progress {
    pub instance: String,
    pub stage: String,
    pub done: f64,
    pub total: f64,
}

pub struct LogEvent {
    pub instance: String,
    pub level: String,
    pub thread: String,
    pub text: String,
}

pub enum Msg {
    Job(Job),
    State(StateEvent),
    Progress(Progress),
    Log(LogEvent),
}

#[derive(Clone)]
pub struct BoostMod {
    pub name: &'static str,
    pub blurb: &'static str,
}

#[derive(Clone)]
pub struct Snapshot {
    pub settings: Settings,
    pub accounts: Vec<Account>,
    pub instances: Vec<Instance>,
    pub running: Vec<String>,
    pub boost_mods: Vec<BoostMod>,
    pub total_memory_mb: u32,
    pub data_dir: String,
    pub version: &'static str,
}

struct Shared {
    runtime: Runtime,
    launcher: Arc<Launcher>,
    games: Games,
    tx: Mutex<Sender<Msg>>,
    ctx: egui::Context,
}

static SHARED: OnceLock<Shared> = OnceLock::new();

fn shared() -> &'static Shared {
    SHARED.get().expect("backend not started")
}

pub fn start(ctx: egui::Context) -> Receiver<Msg> {
    let (tx, rx) = channel();
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("tokio runtime");
    let state = Shared { runtime, launcher: Arc::new(Launcher::new()), games: Games::default(), tx: Mutex::new(tx), ctx };
    let _ = SHARED.set(state);

    rx
}

pub fn launcher() -> Arc<Launcher> {
    shared().launcher.clone()
}

pub fn games() -> &'static Games {
    &shared().games
}

pub fn ctx() -> egui::Context {
    shared().ctx.clone()
}

pub fn send(msg: Msg) {
    let s = shared();
    let _ = s.tx.lock().unwrap().send(msg);
    s.ctx.request_repaint();
}

pub fn spawn(fut: impl Future<Output = ()> + Send + 'static) {
    shared().runtime.spawn(fut);
}

pub fn call<T: Send + 'static>(fut: impl Future<Output = T> + Send + 'static, done: impl FnOnce(&mut App, T) + Send + 'static) {
    spawn(async move {
        let out = fut.await;
        send(Msg::Job(Box::new(move |app| done(app, out))));
    });
}

fn err(e: anyhow::Error) -> String {
    format!("{e:#}")
}

pub type Res<T> = Result<T, String>;

pub async fn get_state() -> Res<Snapshot> {
    let l = launcher();
    let mut settings = settings::load(&l.paths).await;
    if !settings.seeded {
        seed_defaults(&l, &mut settings).await;
    }

    let boost_mods = mods::BOOST_MODS.iter().map(|(_, name, blurb)| BoostMod { name, blurb }).collect();

    Ok(Snapshot {
        settings,
        accounts: account::load(&l.paths).await,
        instances: instance::list(&l.paths).await.map_err(err)?,
        running: games().running(),
        boost_mods,
        total_memory_mb: settings::total_memory_mb(),
        data_dir: l.paths.root.display().to_string(),
        version: kiln_core::VERSION,
    })
}

async fn seed_defaults(l: &Launcher, settings: &mut Settings) {
    let existing = instance::list(&l.paths).await.unwrap_or_default();
    let manifest = match l.manifest(false).await {
        Ok(m) => m,
        Err(_) => return,
    };

    if existing.is_empty() {
        let latest = manifest.latest.release.clone();
        let boosted = draft("Kiln Boost", &latest, Loader::Fabric, true, "cherry");
        let vanilla = draft("Vanilla", &latest, Loader::Vanilla, false, "meadow");
        let first = instance::create(&l.paths, boosted).await.ok();
        let _ = instance::create(&l.paths, vanilla).await;
        settings.selected_instance = first.map(|i| i.id);
    }

    settings.seeded = true;
    let _ = settings::save(&l.paths, settings).await;
}

fn draft(name: &str, version: &str, loader: Loader, boost: bool, scene: &str) -> InstanceDraft {
    InstanceDraft {
        name: name.to_string(),
        game_version: version.to_string(),
        loader,
        loader_version: None,
        fps_boost: boost,
        memory_mb: None,
        jvm_args: String::new(),
        scene: Some(scene.to_string()),
    }
}

pub async fn list_versions(refresh: bool) -> Res<Arc<Manifest>> {
    launcher().manifest(refresh).await.map_err(err)
}

pub async fn loader_versions(loader: Loader, game: String) -> Vec<LoaderVersion> {
    loaders::versions(&launcher(), loader, &game).await.unwrap_or_default()
}

pub async fn loader_games(loader: Loader) -> Option<HashSet<String>> {
    loaders::games(&launcher(), loader).await.ok()
}

pub async fn create_instance(draft: InstanceDraft) -> Res<Instance> {
    let l = launcher();
    let inst = instance::create(&l.paths, draft).await.map_err(err)?;
    remember_instance(&l, &inst.id).await?;

    Ok(inst)
}

pub async fn update_instance(id: String, draft: InstanceDraft) -> Res<Instance> {
    instance::update(&launcher().paths, &id, draft).await.map_err(err)
}

pub async fn delete_instance(id: String) -> Res<()> {
    if games().is_running(&id) {
        return Err("Stop the game before deleting this instance".into());
    }

    instance::delete(&launcher().paths, &id).await.map_err(err)
}

pub async fn select_instance(id: String) -> Res<()> {
    remember_instance(&launcher(), &id).await
}

async fn remember_instance(l: &Launcher, id: &str) -> Res<()> {
    let mut s = settings::load(&l.paths).await;
    s.selected_instance = Some(id.to_string());

    settings::save(&l.paths, &s).await.map_err(err)
}

pub async fn save_settings(settings: Settings) -> Res<()> {
    settings::save(&launcher().paths, &settings).await.map_err(err)
}

pub async fn add_offline_account(name: String) -> Res<Account> {
    let l = launcher();
    let acc = account::offline(&name).map_err(err)?;

    let mut list = account::load(&l.paths).await;
    list.retain(|a| a.id != acc.id);
    list.push(acc.clone());
    account::save(&l.paths, &list).await.map_err(err)?;
    set_account(&l, Some(acc.id.clone())).await?;

    Ok(acc)
}

pub async fn select_account(id: String) -> Res<()> {
    set_account(&launcher(), Some(id)).await
}

pub async fn remove_account(id: String) -> Res<()> {
    let l = launcher();
    let mut list = account::load(&l.paths).await;
    list.retain(|a| a.id != id);
    account::save(&l.paths, &list).await.map_err(err)?;

    set_account(&l, list.first().map(|a| a.id.clone())).await
}

async fn set_account(l: &Launcher, id: Option<String>) -> Res<()> {
    let mut s = settings::load(&l.paths).await;
    s.selected_account = id;

    settings::save(&l.paths, &s).await.map_err(err)
}

pub fn open_folder(target: &str) {
    let paths = &launcher().paths;
    let dir = match target {
        "data" => paths.root.clone(),
        id => paths.game_dir(id),
    };

    open_path(dir);
}

pub fn open_path(dir: std::path::PathBuf) {
    std::thread::spawn(move || {
        let _ = std::fs::create_dir_all(&dir);
        let _ = open::that_detached(&dir);
    });
}

const MCLOGS: &str = "https://api.mclo.gs/1/log";
const MCLOGS_MAX_LINES: usize = 25000;

pub async fn share_log(text: String) -> Res<String> {
    let lines: Vec<&str> = text.lines().collect();
    let body = lines[lines.len().saturating_sub(MCLOGS_MAX_LINES)..].join("\n");
    let res = launcher().http.uploads().post(MCLOGS).form(&[("content", body)]).send().await.map_err(|e| format!("Couldn't reach mclo.gs: {e}"))?;
    let json: serde_json::Value = res.json().await.map_err(|e| format!("mclo.gs sent a bad reply: {e}"))?;
    match json["url"].as_str() {
        Some(u) => Ok(u.to_string()),
        None => Err(json["error"].as_str().unwrap_or("mclo.gs refused the log").to_string()),
    }
}

pub fn open_url(url: String) {
    std::thread::spawn(move || {
        let _ = open::that_detached(url);
    });
}

pub async fn msa_code(client: String) -> Res<DeviceCode> {
    msa::device_code(&launcher(), &client).await.map_err(err)
}

pub async fn msa_browser(client: String) -> Res<BrowserLogin> {
    msa::browser_start(&client).await.map_err(err)
}

pub enum MsaWait {
    Code(DeviceCode),
    Browser(BrowserLogin),
}

pub async fn msa_finish(client: String, wait: MsaWait, cancel: Arc<AtomicBool>, step: impl Fn(Step) + Send + Sync + 'static) -> Res<Account> {
    let l = launcher();
    let tokens = match wait {
        MsaWait::Code(code) => msa::wait_for_user(&l, &client, &code, &cancel).await,
        MsaWait::Browser(login) => msa::browser_wait(&l, &client, login, &cancel).await,
    };
    let tokens = tokens.map_err(err)?;
    let acc = msa::link(&l, tokens, &step).await.map_err(err)?;
    account::upsert(&l.paths, acc.clone()).await.map_err(err)?;
    set_account(&l, Some(acc.id.clone())).await?;

    Ok(acc)
}

pub fn skin_file(acc: &Account) -> std::path::PathBuf {
    kiln_core::skins::file_for(&launcher(), acc)
}

pub async fn default_skins() -> bool {
    tokio::task::spawn_blocking(|| kiln_core::skins::extract_defaults(&launcher())).await.unwrap_or(false)
}

pub fn install_instance(id: &str) -> Res<()> {
    if !games().claim(id) {
        return Err("This instance is busy".into());
    }

    spawn(game::install(id.to_string()));

    Ok(())
}

pub fn launch(id: &str, quick: Option<kiln_core::launch::QuickPlay>) -> Res<()> {
    if !games().claim(id) {
        return Err("This instance is busy".into());
    }

    spawn(game::run(id.to_string(), quick));

    Ok(())
}

pub fn kill(id: &str) -> bool {
    games().kill(id)
}
