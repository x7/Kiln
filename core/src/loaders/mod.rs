mod forge;
mod meta;

use std::cmp::Ordering;
use std::collections::HashSet;

use anyhow::{Context, Result};
use serde::Serialize;

use crate::instance::Loader;
use crate::{Launcher, ProgressFn};

#[derive(Clone, Debug, Serialize)]
pub struct LoaderVersion {
    pub id: String,
    pub stable: bool,
    pub recommended: bool,
}

impl LoaderVersion {
    fn new(id: impl Into<String>) -> Self {
        let id = id.into();

        Self {
            stable: !parts(&id).1,
            id,
            recommended: false,
        }
    }
}

pub async fn versions(l: &Launcher, loader: Loader, game: &str) -> Result<Vec<LoaderVersion>> {
    let mut list = match loader {
        Loader::Vanilla => return Ok(Vec::new()),
        Loader::Fabric => meta::FABRIC.versions(l, game).await?,
        Loader::Quilt => meta::QUILT.versions(l, game).await?,
        Loader::Forge => forge::FORGE.versions(l, game).await?,
        Loader::NeoForge => forge::NEOFORGE.versions(l, game).await?,
    };

    list.sort_by(|a, b| compare(&b.id, &a.id));
    let pick = list
        .iter()
        .position(|v| v.recommended)
        .or_else(|| list.iter().position(|v| v.stable))
        .unwrap_or(0);
    for (i, v) in list.iter_mut().enumerate() {
        v.recommended = i == pick;
    }

    Ok(list)
}

pub async fn games(l: &Launcher, loader: Loader) -> Result<HashSet<String>> {
    let list = match loader {
        Loader::Vanilla => return Ok(HashSet::new()),
        Loader::Fabric => meta::FABRIC.games(l).await?,
        Loader::Quilt => meta::QUILT.games(l).await?,
        Loader::Forge => forge::FORGE.games(l).await?,
        Loader::NeoForge => forge::NEOFORGE.games(l).await?,
    };

    Ok(list.into_iter().collect())
}

pub async fn recommended(l: &Launcher, loader: Loader, game: &str) -> Result<String> {
    let list = versions(l, loader, game).await?;
    let pick = list.iter().find(|v| v.recommended).or(list.first());

    pick.map(|v| v.id.clone())
        .with_context(|| format!("{} doesn't support Minecraft {game} yet", loader.label()))
}

pub async fn install(l: &Launcher, loader: Loader, game: &str, version: &str, progress: &ProgressFn) -> Result<String> {
    match loader {
        Loader::Vanilla => Ok(game.to_string()),
        Loader::Fabric => meta::FABRIC.install(l, game, version, progress).await,
        Loader::Quilt => meta::QUILT.install(l, game, version, progress).await,
        Loader::Forge => forge::FORGE.install(l, game, version, progress).await,
        Loader::NeoForge => forge::NEOFORGE.install(l, game, version, progress).await,
    }
}

fn parts(v: &str) -> (Vec<u64>, bool) {
    let (core, pre) = match v.split_once('-') {
        Some((c, p)) => (c, !p.chars().next().is_some_and(|c| c.is_ascii_digit())),
        None => (v, false),
    };
    let nums = core.split(['.', '+']).map(|p| p.parse().unwrap_or(0)).collect();

    (nums, pre)
}

pub fn compare(a: &str, b: &str) -> Ordering {
    let (na, pa) = parts(a);
    let (nb, pb) = parts(b);

    na.cmp(&nb).then(pb.cmp(&pa)).then_with(|| a.cmp(b))
}
