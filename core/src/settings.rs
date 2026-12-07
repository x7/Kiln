use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::paths::Paths;
use crate::store;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub memory_mb: u32,
    pub jvm_preset: String,
    pub java_path: String,
    pub hide_on_launch: bool,
    pub ingame_menu: bool,
    pub skin_3d: bool,
    pub selected_instance: Option<String>,
    pub selected_account: Option<String>,
    pub seeded: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            memory_mb: 4096.min(total_memory_mb() / 2).max(1024),
            jvm_preset: "performance".to_string(),
            java_path: String::new(),
            hide_on_launch: false,
            ingame_menu: true,
            skin_3d: true,
            selected_instance: None,
            selected_account: None,
            seeded: false,
        }
    }
}

pub async fn load(paths: &Paths) -> Settings {
    store::read_json(&paths.settings_file()).await.unwrap_or_default()
}

pub async fn save(paths: &Paths, settings: &Settings) -> Result<()> {
    store::write_json(&paths.settings_file(), settings).await
}

pub fn total_memory_mb() -> u32 {
    let info = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let kb = info
        .lines()
        .find(|l| l.starts_with("MemTotal:"))
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|v| v.parse::<u64>().ok());

    // TODO: real detection on windows/mac
    kb.map(|k| (k / 1024) as u32).unwrap_or(16384)
}
