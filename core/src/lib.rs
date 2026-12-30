pub mod account;
pub mod assets;
pub mod content;
pub mod install;
pub mod instance;
pub mod java;
pub mod launch;
pub mod loaders;
pub mod logparse;
pub mod manifest;
pub mod mappings;
pub mod modfiles;
pub mod mods;
pub mod msa;
pub mod nbt;
pub mod net;
pub mod paths;
pub mod ping;
pub mod rules;
pub mod settings;
pub mod skins;
pub mod store;
pub mod textures;
pub mod version;

use std::sync::Arc;

use serde::Serialize;
use tokio::sync::Mutex;

pub use anyhow::Result;

use crate::manifest::Manifest;
use crate::net::Http;
use crate::paths::Paths;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug, Serialize)]
pub struct Progress {
    pub stage: String,
    pub done: u64,
    pub total: u64,
}

impl Progress {
    pub fn new(stage: &str, done: u64, total: u64) -> Self {
        Self {
            stage: stage.to_string(),
            done,
            total,
        }
    }
}

pub type ProgressFn = Arc<dyn Fn(Progress) + Send + Sync>;

pub struct Launcher {
    pub paths: Paths,
    pub http: Http,
    pub modrinth: String,
    manifest: Mutex<Option<Arc<Manifest>>>,
}

impl Launcher {
    pub fn new() -> Self {
        Self {
            paths: Paths::new(),
            http: Http::new(),
            modrinth: mods::MODRINTH.to_string(),
            manifest: Mutex::new(None),
        }
    }

    pub async fn manifest(&self, refresh: bool) -> Result<Arc<Manifest>> {
        let mut guard = self.manifest.lock().await;
        if let Some(m) = guard.as_ref().filter(|_| !refresh) {
            return Ok(m.clone());
        }

        let fresh = Arc::new(manifest::fetch(&self.http, &self.paths).await?);
        *guard = Some(fresh.clone());

        Ok(fresh)
    }
}

impl Default for Launcher {
    fn default() -> Self {
        Self::new()
    }
}

pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
