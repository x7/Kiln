use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use anyhow::Result;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use tokio::fs;

use crate::nbt::{self, Nbt};
use crate::paths::Paths;

#[derive(Clone, Debug)]
pub struct World {
    pub folder: String,
    pub name: String,
    pub last_played: u64,
    pub mode: &'static str,
    pub version: String,
    pub icon: Option<PathBuf>,
}

#[derive(Clone, Debug)]
pub struct Server {
    pub name: String,
    pub ip: String,
    pub icon: Option<Vec<u8>>,
}

#[derive(Clone, Debug)]
pub struct Shot {
    pub path: PathBuf,
    pub taken: u64,
}

const MODES: [&str; 4] = ["Survival", "Creative", "Adventure", "Spectator"];

fn mode_of(data: &Nbt) -> &'static str {
    if data.num("hardcore").unwrap_or(0.0) > 0.0 {
        return "Hardcore";
    }

    let idx = data.num("GameType").unwrap_or(0.0) as usize;

    MODES.get(idx).copied().unwrap_or("Survival")
}

async fn read_world(dir: &Path) -> Option<World> {
    let bytes = fs::read(dir.join("level.dat")).await.ok()?;
    let root = nbt::parse(&bytes).ok()?;
    let data = root.get("Data")?;
    let folder = dir.file_name()?.to_string_lossy().into_owned();
    let icon = dir.join("icon.png");

    Some(World {
        name: data.str("LevelName").filter(|s| !s.is_empty()).unwrap_or(&folder).to_string(),
        last_played: data.num("LastPlayed").unwrap_or(0.0) as u64 / 1000,
        mode: mode_of(data),
        version: data.get("Version").and_then(|v| v.str("Name")).unwrap_or_default().to_string(),
        icon: icon.exists().then_some(icon),
        folder,
    })
}

async fn subdirs(dir: &Path) -> Vec<PathBuf> {
    let mut ret = Vec::new();
    let mut rd = match fs::read_dir(dir).await {
        Ok(r) => r,
        Err(_) => return ret,
    };

    while let Ok(Some(e)) = rd.next_entry().await {
        ret.push(e.path());
    }

    ret
}

pub async fn worlds(paths: &Paths, id: &str) -> Vec<World> {
    let mut ret = Vec::new();
    for dir in subdirs(&paths.game_dir(id).join("saves")).await {
        ret.extend(read_world(&dir).await);
    }

    ret.sort_by(|a, b| b.last_played.cmp(&a.last_played));

    ret
}

fn server_of(entry: &Nbt) -> Option<Server> {
    let ip = entry.str("ip")?.trim().to_string();
    let icon = entry.str("icon").and_then(|b| STANDARD.decode(b).ok());
    let name = entry.str("name").filter(|n| !n.is_empty()).unwrap_or(&ip).to_string();

    Some(Server { name, ip, icon })
}

pub async fn servers(paths: &Paths, id: &str) -> Vec<Server> {
    let bytes = match fs::read(paths.game_dir(id).join("servers.dat")).await {
        Ok(b) => b,
        Err(_) => return Vec::new(),
    };

    let root = match nbt::parse(&bytes) {
        Ok(r) => r,
        Err(_) => return Vec::new(),
    };

    root.list("servers").iter().filter_map(server_of).collect()
}

async fn taken(path: &Path) -> u64 {
    let meta = match fs::metadata(path).await {
        Ok(m) => m,
        Err(_) => return 0,
    };

    meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0)
}

pub async fn screenshots(paths: &Paths, id: &str) -> Vec<Shot> {
    let mut ret = Vec::new();
    for path in subdirs(&paths.game_dir(id).join("screenshots")).await {
        if path.extension().is_none_or(|e| e != "png") {
            continue;
        }

        let at = taken(&path).await;
        ret.push(Shot { path, taken: at });
    }

    ret.sort_by(|a, b| b.taken.cmp(&a.taken));

    ret
}

pub struct Crash {
    pub path: PathBuf,
    pub description: String,
    pub cause: String,
}

fn crash_of(path: PathBuf, text: &str) -> Crash {
    let lines: Vec<&str> = text.lines().collect();
    let at = lines.iter().position(|l| l.starts_with("Description:"));
    let description = at.map(|i| lines[i]["Description:".len()..].trim().to_string()).unwrap_or_default();
    let cause = at
        .and_then(|i| lines[i + 1..].iter().find(|l| !l.trim().is_empty()))
        .map(|l| l.trim().to_string())
        .unwrap_or_default();

    Crash { path, description, cause }
}

pub async fn crash_since(paths: &Paths, id: &str, since: u64) -> Option<Crash> {
    let mut newest: Option<(u64, PathBuf)> = None;
    for path in subdirs(&paths.game_dir(id).join("crash-reports")).await {
        let at = taken(&path).await;
        if at + 2 >= since && newest.as_ref().is_none_or(|(t, _)| at > *t) {
            newest = Some((at, path));
        }
    }

    let (_, path) = newest?;
    let text = fs::read_to_string(&path).await.ok()?;

    Some(crash_of(path, &text))
}

pub fn join_line(line: &str) -> Option<String> {
    let rest = line.split("Connecting to ").nth(1)?;
    let (host, port) = rest.trim().split_once(", ")?;
    let port: u16 = port.trim().parse().ok()?;
    if port == 25565 {
        return Some(host.to_string());
    }

    Some(format!("{host}:{port}"))
}

pub async fn delete_world(paths: &Paths, id: &str, folder: &str) -> Result<()> {
    let dir = paths.game_dir(id).join("saves").join(folder);
    if folder.is_empty() || folder.contains(['/', '\\']) || folder.starts_with('.') {
        anyhow::bail!("bad world folder");
    }

    fs::remove_dir_all(dir).await?;

    Ok(())
}
