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

#[cfg(target_os = "linux")]
fn memory_bytes() -> Option<u64> {
    let info = std::fs::read_to_string("/proc/meminfo").ok()?;
    let line = info.lines().find(|l| l.starts_with("MemTotal:"))?;
    let kb: u64 = line.split_whitespace().nth(1)?.parse().ok()?;

    Some(kb * 1024)
}

#[cfg(windows)]
fn memory_bytes() -> Option<u64> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

    let mut status: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    status.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    let ok = unsafe { GlobalMemoryStatusEx(&mut status) };

    (ok != 0).then_some(status.ullTotalPhys)
}

#[cfg(not(any(target_os = "linux", windows)))]
fn memory_bytes() -> Option<u64> {
    let out = std::process::Command::new("/usr/sbin/sysctl").args(["-n", "hw.memsize"]).output().ok()?;

    String::from_utf8_lossy(&out.stdout).trim().parse().ok()
}

pub fn total_memory_mb() -> u32 {
    memory_bytes().map(|b| (b / 1024 / 1024) as u32).unwrap_or(16384)
}
