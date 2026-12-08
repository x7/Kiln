use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use chrono::{DateTime, Local};
use indexmap::IndexMap;
use kiln_core::account::Account;
use kiln_core::instance::Instance;
use kiln_core::launch::QuickPlay;
use kiln_core::manifest::Manifest;
use kiln_core::settings::Settings;

use crate::App;
use crate::backend::{self, LogEvent, Progress, Snapshot, StateEvent};
use crate::modals::Modal;
use crate::toast::Kind;

const MAX_LOGS: usize = 5000;
const BUSY: &[&str] = &["installing", "preparing", "running"];

#[derive(Clone)]
pub struct LogItem {
    pub instance: String,
    pub level: String,
    pub thread: String,
    pub text: String,
    pub time: DateTime<Local>,
}

#[derive(Default)]
pub struct Store {
    pub snap: Option<Snapshot>,
    pub manifest: Option<Arc<Manifest>>,
    pub status: IndexMap<String, String>,
    pub progress: HashMap<String, Progress>,
    pub started: HashMap<String, f64>,
    pub logs: VecDeque<LogItem>,
}

impl Store {
    pub fn settings(&self) -> Settings {
        self.snap.as_ref().map(|s| s.settings.clone()).unwrap_or_default()
    }

    pub fn instances(&self) -> &[Instance] {
        self.snap.as_ref().map(|s| s.instances.as_slice()).unwrap_or(&[])
    }

    pub fn find(&self, id: &str) -> Option<Instance> {
        self.instances().iter().find(|i| i.id == id).cloned()
    }

    pub fn name_of(&self, id: &str) -> String {
        self.find(id).map(|i| i.name).unwrap_or_else(|| "Game".to_string())
    }

    pub fn selected(&self) -> Option<Instance> {
        let snap = self.snap.as_ref()?;
        let id = snap.settings.selected_instance.as_deref();
        let hit = snap.instances.iter().find(|i| Some(i.id.as_str()) == id);

        hit.or(snap.instances.first()).cloned()
    }

    pub fn accounts(&self) -> &[Account] {
        self.snap.as_ref().map(|s| s.accounts.as_slice()).unwrap_or(&[])
    }

    pub fn account(&self) -> Option<Account> {
        let snap = self.snap.as_ref()?;
        let id = snap.settings.selected_account.as_deref();
        let hit = snap.accounts.iter().find(|a| Some(a.id.as_str()) == id);

        hit.or(snap.accounts.first()).cloned()
    }

    pub fn memory_ceiling(&self) -> u32 {
        let total = self.snap.as_ref().map(|s| s.total_memory_mb).filter(|t| *t > 0).unwrap_or(16384) as f64;

        (((total * 0.85) / 512.0).floor() * 512.0).max(2048.0) as u32
    }

    pub fn status(&self, id: &str) -> Option<&str> {
        self.status.get(id).map(|s| s.as_str())
    }

    pub fn any_status(&self, state: &str) -> bool {
        self.status.values().any(|v| v == state)
    }

    pub fn running(&self) -> Vec<String> {
        self.status.iter().filter(|(_, st)| *st == "running").map(|(id, _)| id.clone()).collect()
    }

    fn mark_installed(&mut self, id: &str, version: &str) {
        let inst = self.snap.as_mut().and_then(|s| s.instances.iter_mut().find(|i| i.id == id));
        if let Some(inst) = inst {
            inst.installed = Some(version.to_string());
        }
    }
}

impl App {
    pub fn refresh(&mut self) {
        backend::call(backend::get_state(), |app, res| match res {
            Ok(snap) => app.apply(snap),
            Err(e) => app.toast(&format!("Couldn't load Kiln data: {e}"), Kind::Err, 10000),
        });
    }

    fn apply(&mut self, snap: Snapshot) {
        for id in &snap.running {
            self.store.status.entry(id.clone()).or_insert_with(|| "running".to_string());
        }

        self.store.snap = Some(snap);
    }

    pub fn boot(&mut self) {
        backend::call(backend::get_state(), |app, res| {
            match res {
                Ok(snap) => app.apply(snap),
                Err(e) => app.toast(&format!("Couldn't load Kiln data: {e}"), Kind::Err, 10000),
            }

            app.load_versions(false, true);
        });

        backend::call(backend::default_skins(), |app, fresh| {
            if fresh {
                app.avatars.clear();
                app.skins.clear();
            }
        });
    }

    pub fn load_versions(&mut self, force: bool, report: bool) {
        if self.store.manifest.is_some() && !force {
            return;
        }

        backend::call(backend::list_versions(force), move |app, res| match res {
            Ok(m) => app.store.manifest = Some(m),
            Err(_) if report => app.toast("Couldn't reach Mojang, showing cached versions", Kind::Info, 3800),
            Err(_) => {}
        });
    }

    pub fn select_instance(&mut self, id: &str) {
        if let Some(snap) = self.store.snap.as_mut() {
            snap.settings.selected_instance = Some(id.to_string());
        }

        let id = id.to_string();
        backend::spawn(async move {
            let _ = backend::select_instance(id).await;
        });
    }

    pub fn save_settings(&mut self, patch: impl FnOnce(&mut Settings)) {
        let snap = match self.store.snap.as_mut() {
            Some(s) => s,
            None => return,
        };

        patch(&mut snap.settings);
        let next = snap.settings.clone();
        backend::spawn(async move {
            let _ = backend::save_settings(next).await;
        });
    }

    pub fn push_log(&mut self, ev: LogEvent) {
        let item = LogItem { instance: ev.instance, level: ev.level, thread: ev.thread, text: ev.text, time: Local::now() };
        self.store.logs.push_back(item.clone());
        while self.store.logs.len() > MAX_LOGS {
            self.store.logs.pop_front();
        }

        self.console.on_log(&item);
    }

    pub fn on_state(&mut self, ev: StateEvent) {
        let name = self.store.name_of(&ev.instance);
        let message = ev.message.clone().unwrap_or_default();
        if ev.state == "installed" {
            self.store.mark_installed(&ev.instance, &message);
        }

        if ev.state == "running" {
            let now = backend::ctx().input(|i| i.time);
            self.store.started.entry(ev.instance.clone()).or_insert(now);
        }

        if BUSY.contains(&ev.state.as_str()) {
            self.store.status.insert(ev.instance.clone(), ev.state.clone());
            return;
        }

        self.store.progress.remove(&ev.instance);
        self.store.started.remove(&ev.instance);
        let was = self.store.status.shift_remove(&ev.instance);
        self.install_state(&ev);

        if ev.state == "error" && was.as_deref() != Some("installing") {
            self.toast(&format!("{name}: {message}"), Kind::Err, 7000);
        }

        if ev.state == "exited" && self.detail.shows(&ev.instance) {
            for what in ["worlds", "servers", "shots", "mods"] {
                self.detail.forget(what);
            }
        }

        self.detail.forget("jump");
        if ev.state == "exited" && message.starts_with("Crashed") {
            let id = ev.instance.clone();
            let detail = message.trim_start_matches("Crashed").trim_start_matches(':').trim();
            self.toast_with(&format!("{name} crashed. {detail}"), Kind::Err, 12000, "View log", move |app| app.show_log(&id));
        }

        if ev.state == "exited" && !message.starts_with("Crashed") {
            self.toast(&format!("{name} closed — {message}"), Kind::Info, 3800);
        }

        self.refresh();
    }

    pub fn on_progress(&mut self, p: Progress) {
        let id = p.instance.clone();
        self.store.progress.insert(id.clone(), p);
        self.install_progress(&id);
    }

    fn set_status(&mut self, id: &str, state: Option<&str>) {
        match state {
            Some(st) => self.store.status.insert(id.to_string(), st.to_string()),
            None => self.store.status.shift_remove(id),
        };
    }

    fn start(&mut self, id: &str, state: &str, launch: Option<Option<QuickPlay>>) {
        self.set_status(id, Some(state));

        let res = match launch {
            Some(quick) => backend::launch(id, quick),
            None => backend::install_instance(id),
        };
        if let Err(e) = res {
            self.set_status(id, None);
            self.toast(&e, Kind::Err, 3800);
        }
    }

    pub fn install(&mut self, inst: &Instance) {
        if self.store.status(&inst.id).is_some() {
            return;
        }

        self.start(&inst.id, "installing", None);
    }

    pub fn play(&mut self, inst: Instance) {
        self.play_with(inst, None);
    }

    pub fn play_with(&mut self, inst: Instance, quick: Option<QuickPlay>) {
        if self.store.account().is_none() {
            self.open_modal(Modal::account("Pick a username to play with. You can add more accounts later in Settings."));
            return;
        }

        let st = self.store.status(&inst.id).map(str::to_string);
        if st.as_deref() == Some("running") && quick.is_some() {
            self.toast(&format!("{} is already running", inst.name), Kind::Info, 3000);
            return;
        }

        if st.as_deref() == Some("running") {
            backend::kill(&inst.id);
            return;
        }

        let fresh = st.is_none() && inst.installed.is_none();
        if st.as_deref() == Some("installing") || fresh {
            self.open_install(inst, true);
            return;
        }

        if st.is_some() {
            return;
        }

        self.select_instance(&inst.id);
        self.start(&inst.id, "preparing", Some(quick));
    }

    pub fn clear_logs(&mut self) {
        self.store.logs.clear();
        self.console.stick = true;
    }
}
