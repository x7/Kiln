use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use tokio::fs;
use tokio::sync::Mutex;

use crate::paths::Paths;
use crate::store;

static EDITING: Mutex<()> = Mutex::const_new(());

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Loader {
    Vanilla,
    Fabric,
    Quilt,
    Forge,
    NeoForge,
}

impl Loader {
    pub fn label(self) -> &'static str {
        match self {
            Loader::Vanilla => "Vanilla",
            Loader::Fabric => "Fabric",
            Loader::Quilt => "Quilt",
            Loader::Forge => "Forge",
            Loader::NeoForge => "NeoForge",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Instance {
    pub id: String,
    pub name: String,
    pub game_version: String,
    pub loader: Loader,
    #[serde(default)]
    pub loader_version: Option<String>,
    #[serde(default)]
    pub fps_boost: bool,
    #[serde(default)]
    pub memory_mb: Option<u32>,
    #[serde(default)]
    pub jvm_args: String,
    #[serde(default)]
    pub scene: Option<String>,
    #[serde(default)]
    pub created: u64,
    #[serde(default)]
    pub last_played: Option<u64>,
    #[serde(default)]
    pub playtime: u64,
    #[serde(default)]
    pub managed_mods: Vec<String>,
    #[serde(default)]
    pub own_mods: Vec<String>,
    #[serde(default)]
    pub boost_pack: Vec<PackFile>,
    #[serde(default)]
    pub boost_synced: Option<String>,
    #[serde(default)]
    pub installed: Option<String>,
    #[serde(default)]
    pub joined: Vec<Joined>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PackFile {
    pub project: String,
    pub file: String,
    pub url: String,
    #[serde(default)]
    pub sha1: Option<String>,
    pub size: u64,
    #[serde(default)]
    pub needs: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Joined {
    pub ip: String,
    pub at: u64,
}

impl Instance {
    pub fn record_join(&mut self, ip: &str, at: u64) {
        self.joined.retain(|j| j.ip != ip);
        self.joined.insert(0, Joined { ip: ip.to_string(), at });
        self.joined.truncate(6);
    }

    pub fn same_game(&self, other: &Instance) -> bool {
        self.game_version == other.game_version && self.loader == other.loader
    }

    pub fn claim_mods(&mut self, files: &[String]) -> bool {
        let (own, managed): (Vec<_>, Vec<_>) = self.managed_mods.drain(..).partition(|m| files.contains(m));
        let claimed = !own.is_empty();
        self.managed_mods = managed;
        self.own_mods.extend(own);

        claimed
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstanceDraft {
    pub name: String,
    pub game_version: String,
    pub loader: Loader,
    #[serde(default)]
    pub loader_version: Option<String>,
    #[serde(default)]
    pub fps_boost: bool,
    #[serde(default)]
    pub memory_mb: Option<u32>,
    #[serde(default)]
    pub jvm_args: String,
    #[serde(default)]
    pub scene: Option<String>,
}

impl Instance {
    fn apply(&mut self, draft: InstanceDraft) {
        let changed = self.game_version != draft.game_version || self.loader != draft.loader;
        let bumped = draft.loader_version.is_some() && draft.loader_version != self.loader_version;
        if changed {
            self.loader_version = None;
            self.boost_synced = None;
        }

        if draft.loader_version.is_some() {
            self.loader_version = draft.loader_version.clone();
        }

        if changed || bumped {
            self.installed = None;
        }

        let name = draft.name.trim();
        self.name = match name.is_empty() {
            true => draft.game_version.clone(),
            false => name.to_string(),
        };
        self.game_version = draft.game_version;
        self.loader = draft.loader;
        self.fps_boost = draft.fps_boost;
        self.memory_mb = draft.memory_mb;
        self.jvm_args = draft.jvm_args;
        if draft.scene.is_some() {
            self.scene = draft.scene;
        }
    }
}

fn file(paths: &Paths, id: &str) -> std::path::PathBuf {
    paths.instance_dir(id).join("instance.json")
}

pub async fn list(paths: &Paths) -> Result<Vec<Instance>> {
    let dir = paths.instances();
    let mut ret = Vec::new();
    let mut rd = match fs::read_dir(&dir).await {
        Ok(rd) => rd,
        Err(_) => return Ok(ret),
    };

    while let Some(entry) = rd.next_entry().await? {
        let path = entry.path().join("instance.json");
        if let Ok(inst) = store::read_json::<Instance>(&path).await {
            ret.push(inst);
        }
    }

    ret.sort_by_key(|i| std::cmp::Reverse((i.last_played.unwrap_or(0), i.created)));

    Ok(ret)
}

pub async fn get(paths: &Paths, id: &str) -> Result<Instance> {
    store::read_json(&file(paths, id))
        .await
        .with_context(|| format!("instance {id} not found"))
}

pub async fn save(paths: &Paths, inst: &Instance) -> Result<()> {
    store::write_json(&file(paths, &inst.id), inst).await
}

pub async fn edit(paths: &Paths, id: &str, change: impl FnOnce(&mut Instance)) -> Result<Instance> {
    let _guard = EDITING.lock().await;
    let mut inst = get(paths, id).await?;
    change(&mut inst);
    save(paths, &inst).await?;

    Ok(inst)
}

pub async fn create(paths: &Paths, draft: InstanceDraft) -> Result<Instance> {
    let id = uuid::Uuid::new_v4().simple().to_string()[..10].to_string();

    let mut inst = Instance {
        id,
        name: String::new(),
        game_version: draft.game_version.clone(),
        loader: draft.loader,
        loader_version: None,
        fps_boost: false,
        memory_mb: None,
        jvm_args: String::new(),
        scene: None,
        created: crate::now(),
        last_played: None,
        playtime: 0,
        managed_mods: Vec::new(),
        own_mods: Vec::new(),
        boost_pack: Vec::new(),
        boost_synced: None,
        installed: None,
        joined: Vec::new(),
    };
    inst.apply(draft);
    fs::create_dir_all(paths.game_dir(&inst.id)).await?;
    save(paths, &inst).await?;

    Ok(inst)
}

pub async fn update(paths: &Paths, id: &str, draft: InstanceDraft) -> Result<Instance> {
    edit(paths, id, |inst| inst.apply(draft)).await
}

pub async fn delete(paths: &Paths, id: &str) -> Result<()> {
    let valid = !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric());
    anyhow::ensure!(valid, "bad instance id");
    fs::remove_dir_all(paths.instance_dir(id)).await?;

    Ok(())
}
