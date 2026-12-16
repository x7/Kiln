use std::collections::HashSet;
use std::path::Path;

use anyhow::{Context, Result, bail};
use reqwest::StatusCode;
use serde::Deserialize;
use tokio::fs;

use crate::instance::{Instance, Loader};
use crate::net::Download;
use crate::{Launcher, Progress, ProgressFn};

const MODRINTH: &str = "https://api.modrinth.com/v2";

pub const BOOST_MODS: &[(&str, &str, &str)] = &[
    ("sodium", "Sodium", "Modern rendering engine"),
    ("lithium", "Lithium", "Game logic & tick optimizations"),
    ("ferrite-core", "FerriteCore", "Lower memory usage"),
    ("entityculling", "EntityCulling", "Skips hidden entities"),
    ("immediatelyfast", "ImmediatelyFast", "Faster HUD & text rendering"),
    ("modernfix", "ModernFix", "Faster startup, fewer stutters"),
    ("dynamic-fps", "Dynamic FPS", "Throttles when tabbed out"),
];

#[derive(Deserialize)]
struct MrVersion {
    project_id: String,
    files: Vec<MrFile>,
    #[serde(default)]
    dependencies: Vec<MrDep>,
}

#[derive(Clone, Deserialize)]
struct MrFile {
    url: String,
    filename: String,
    #[serde(default)]
    primary: bool,
    hashes: MrHashes,
    size: u64,
}

#[derive(Clone, Deserialize)]
struct MrHashes {
    sha1: Option<String>,
}

#[derive(Deserialize)]
struct MrDep {
    project_id: Option<String>,
    dependency_type: String,
}

impl MrVersion {
    fn primary_file(&self) -> Option<MrFile> {
        self.files.iter().find(|f| f.primary).or(self.files.first()).cloned()
    }

    fn required(&self) -> impl Iterator<Item = String> + '_ {
        self.dependencies
            .iter()
            .filter(|d| d.dependency_type == "required")
            .filter_map(|d| d.project_id.clone())
    }
}

pub async fn sync_boost(l: &Launcher, inst: &mut Instance, progress: &ProgressFn) -> Result<()> {
    let mods_dir = l.paths.game_dir(&inst.id).join("mods");
    let wanted = inst.fps_boost && inst.loader == Loader::Fabric;
    if !wanted {
        remove_files(&mods_dir, &inst.managed_mods).await;
        inst.managed_mods.clear();
        inst.boost_synced = None;

        return Ok(());
    }

    let synced = inst.boost_synced.as_deref() == Some(inst.game_version.as_str());
    if synced && all_present(&mods_dir, &inst.managed_mods) {
        return Ok(());
    }

    progress(Progress::new("Picking performance mods", 0, 1));
    let roots = BOOST_MODS.iter().map(|m| m.0.to_string()).collect();
    let files = match resolve(l, roots, &inst.game_version, &["fabric"]).await {
        Ok(f) => f,
        Err(_) if synced => return Ok(()),
        Err(e) => return Err(e),
    };
    let names: Vec<String> = files.iter().map(|f| f.filename.clone()).collect();

    let stale: Vec<String> = inst
        .managed_mods
        .iter()
        .filter(|m| !names.contains(m))
        .cloned()
        .collect();
    remove_files(&mods_dir, &stale).await;

    let list = files
        .iter()
        .map(|f| {
            Download::new(f.url.clone(), mods_dir.join(&f.filename))
                .sha1(f.hashes.sha1.clone())
                .size(Some(f.size))
        })
        .collect();
    l.http.fetch_all(list, "Performance mods", progress).await?;

    inst.managed_mods = names;
    inst.boost_synced = Some(inst.game_version.clone());

    Ok(())
}

async fn resolve(l: &Launcher, mut queue: Vec<String>, game: &str, loaders: &[&str]) -> Result<Vec<MrFile>> {
    let mut seen = HashSet::new();
    let mut ret = Vec::new();

    while let Some(project) = queue.pop() {
        if !seen.insert(project.clone()) {
            continue;
        }

        let ver = match latest_version(l, &project, game, loaders).await? {
            Some(v) => v,
            None => continue,
        };

        if !seen.insert(ver.project_id.clone()) && ver.project_id != project {
            continue;
        }

        queue.extend(ver.required());
        ret.extend(ver.primary_file().filter(|f| safe_name(&f.filename)));
    }

    Ok(ret)
}

fn json_list(items: &[&str]) -> String {
    serde_json::to_string(items).unwrap_or_default()
}

async fn latest_version(l: &Launcher, project: &str, game: &str, loaders: &[&str]) -> Result<Option<MrVersion>> {
    let params = [("loaders", json_list(loaders)), ("game_versions", json_list(&[game]))];
    let url = reqwest::Url::parse_with_params(&format!("{MODRINTH}/project/{project}/version"), &params)?;
    let list: Vec<MrVersion> = match l.http.json(url.as_str()).await {
        Ok(v) => v,
        Err(e) if is_missing(&e) => return Ok(None),
        Err(e) => return Err(e).context("Couldn't get mods from Modrinth"),
    };

    Ok(list.into_iter().next())
}

fn is_missing(e: &anyhow::Error) -> bool {
    e.downcast_ref::<reqwest::Error>().and_then(|e| e.status()) == Some(StatusCode::NOT_FOUND)
}

pub fn loaders_for(loader: Loader) -> &'static [&'static str] {
    match loader {
        Loader::Fabric => &["fabric"],
        Loader::Quilt => &["quilt", "fabric"],
        Loader::Forge => &["forge"],
        Loader::NeoForge => &["neoforge"],
        Loader::Vanilla => &[],
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Hit {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub author: String,
    pub downloads: u64,
    #[serde(default)]
    pub icon_url: Option<String>,
}

#[derive(Deserialize)]
struct SearchRes {
    hits: Vec<Hit>,
}

pub async fn search(l: &Launcher, query: &str, inst: &Instance) -> Result<Vec<Hit>> {
    let cats: Vec<String> = loaders_for(inst.loader).iter().map(|x| format!("categories:{x}")).collect();
    let facets = serde_json::json!([cats, [format!("versions:{}", inst.game_version)], ["project_type:mod"]]).to_string();
    let index = match query.trim().is_empty() {
        true => "downloads",
        false => "relevance",
    };
    let params = [("query", query.trim()), ("facets", facets.as_str()), ("limit", "30"), ("index", index)];
    let url = reqwest::Url::parse_with_params(&format!("{MODRINTH}/search"), &params)?;
    let res: SearchRes = l.http.json(url.as_str()).await?;

    Ok(res.hits)
}

pub async fn install(l: &Launcher, inst: &Instance, project: &str, progress: &ProgressFn) -> Result<Vec<String>> {
    let loaders = loaders_for(inst.loader);
    if loaders.is_empty() {
        bail!("Vanilla instances can't load mods");
    }

    let files = resolve(l, vec![project.to_string()], &inst.game_version, loaders).await?;
    if files.is_empty() {
        bail!("No version of this mod for {} {}", inst.loader.label(), inst.game_version);
    }

    let dir = l.paths.game_dir(&inst.id).join("mods");
    let list = files
        .iter()
        .map(|f| Download::new(f.url.clone(), dir.join(&f.filename)).sha1(f.hashes.sha1.clone()).size(Some(f.size)))
        .collect();
    l.http.fetch_all(list, "Downloading mod", progress).await?;

    Ok(files.into_iter().map(|f| f.filename).collect())
}

fn safe_name(name: &str) -> bool {
    !name.is_empty() && !name.contains(['/', '\\']) && !name.starts_with('.')
}

fn all_present(dir: &Path, names: &[String]) -> bool {
    !names.is_empty() && names.iter().all(|n| dir.join(n).exists())
}

async fn remove_files(dir: &Path, names: &[String]) {
    for name in names {
        let _ = fs::remove_file(dir.join(name)).await;
    }
}
