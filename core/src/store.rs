use std::ffi::OsString;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Serialize;
use serde::de::DeserializeOwned;
use tokio::fs;

pub async fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let buf = fs::read(path)
        .await
        .with_context(|| format!("reading {}", path.display()))?;

    serde_json::from_slice(&buf).with_context(|| format!("parsing {}", path.display()))
}

pub async fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let buf = serde_json::to_vec_pretty(value)?;
    write_atomic(path, &buf).await
}

pub async fn write_atomic(path: &Path, buf: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).await?;
    }

    let tmp = part_path(path);
    fs::write(&tmp, buf).await?;
    fs::rename(&tmp, path).await?;

    Ok(())
}

fn part_path(path: &Path) -> PathBuf {
    let mut name = OsString::from(path.as_os_str());
    name.push(".part");

    PathBuf::from(name)
}
