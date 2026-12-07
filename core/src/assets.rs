use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Deserialize;
use tokio::fs;

use crate::net::Download;
use crate::version::VersionJson;
use crate::{Launcher, ProgressFn, store};

const RESOURCES: &str = "https://resources.download.minecraft.net";

#[derive(Deserialize)]
struct AssetIndex {
    objects: HashMap<String, AssetObject>,
    #[serde(default, rename = "virtual")]
    is_virtual: bool,
    #[serde(default)]
    map_to_resources: bool,
}

#[derive(Deserialize)]
struct AssetObject {
    hash: String,
    size: u64,
}

impl AssetObject {
    fn rel(&self) -> String {
        format!("{}/{}", &self.hash[..2], self.hash)
    }
}

pub struct AssetInfo {
    pub root: PathBuf,
    pub game_assets: PathBuf,
    pub index_name: String,
}

pub async fn install(l: &Launcher, version: &VersionJson, game_dir: &Path, progress: &ProgressFn) -> Result<AssetInfo> {
    let idx_ref = version.asset_index.as_ref().context("version has no asset index")?;
    let root = l.paths.assets();
    let idx_path = root.join("indexes").join(format!("{}.json", idx_ref.id));

    let dl = Download::new(idx_ref.url.clone(), idx_path.clone()).sha1(idx_ref.sha1.clone());
    l.http.fetch(&dl).await?;
    let index: AssetIndex = store::read_json(&idx_path).await?;

    let objects = root.join("objects");
    let list = index
        .objects
        .values()
        .map(|o| {
            Download::new(format!("{RESOURCES}/{}", o.rel()), objects.join(o.rel()))
                .sha1(Some(o.hash.clone()))
                .size(Some(o.size))
        })
        .collect();
    l.http.fetch_all(list, "Assets", progress).await?;

    let mut game_assets = root.clone();
    if index.is_virtual {
        game_assets = root.join("virtual").join(&idx_ref.id);
        copy_objects(&index, &objects, &game_assets).await?;
    }

    if index.map_to_resources {
        game_assets = game_dir.join("resources");
        copy_objects(&index, &objects, &game_assets).await?;
    }

    Ok(AssetInfo {
        root,
        game_assets,
        index_name: idx_ref.id.clone(),
    })
}

async fn copy_objects(index: &AssetIndex, objects: &Path, dest: &Path) -> Result<()> {
    for (name, obj) in &index.objects {
        let target = dest.join(name);
        if target.exists() {
            continue;
        }

        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).await?;
        }

        fs::copy(objects.join(obj.rel()), &target).await?;
    }

    Ok(())
}
