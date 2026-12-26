use std::collections::HashSet;
use std::path::Path;

use anyhow::{Context, Result, bail};
use reqwest::StatusCode;
use serde::Deserialize;
use tokio::fs;

use crate::instance::{self, Instance, Loader};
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
        inst.own_mods.clear();
        inst.boost_synced = None;

        return save_boost(l, inst).await;
    }

    let synced = inst.boost_synced.as_deref() == Some(inst.game_version.as_str());
    if synced && all_present(&mods_dir, &[inst.managed_mods.as_slice(), &inst.own_mods].concat()) {
        return Ok(());
    }

    progress(Progress::new("Picking performance mods", 0, 1));
    let roots = BOOST_MODS.iter().map(|m| m.0.to_string()).collect();
    let files = match resolve(l, roots, &inst.game_version, &["fabric"]).await {
        Ok(f) => f,
        Err(_) if synced => return Ok(()),
        Err(e) => return Err(e),
    };

    apply_boost(l, inst, &files, progress).await
}

async fn apply_boost(l: &Launcher, inst: &mut Instance, files: &[MrFile], progress: &ProgressFn) -> Result<()> {
    let mods_dir = l.paths.game_dir(&inst.id).join("mods");
    let names: Vec<String> = files.iter().map(|f| f.filename.clone()).collect();

    let stale: Vec<String> = inst
        .managed_mods
        .iter()
        .filter(|m| !names.contains(m))
        .cloned()
        .collect();
    remove_files(&mods_dir, &stale).await;

    let (own, managed) = names
        .into_iter()
        .partition(|n| !inst.managed_mods.contains(n) && mods_dir.join(n).exists());
    inst.own_mods = own;
    inst.managed_mods = managed;
    save_boost(l, inst).await?;

    let list = files
        .iter()
        .map(|f| {
            Download::new(f.url.clone(), mods_dir.join(&f.filename))
                .sha1(f.hashes.sha1.clone())
                .size(Some(f.size))
        })
        .collect();
    l.http.fetch_all(list, "Performance mods", progress).await?;

    inst.boost_synced = Some(inst.game_version.clone());
    instance::edit(&l.paths, &inst.id, |now| now.boost_synced = inst.boost_synced.clone()).await?;

    Ok(())
}

async fn save_boost(l: &Launcher, inst: &Instance) -> Result<()> {
    instance::edit(&l.paths, &inst.id, |now| {
        now.managed_mods = inst.managed_mods.clone();
        now.own_mods = inst.own_mods.clone();
        now.boost_synced = inst.boost_synced.clone();
    })
    .await?;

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

    let names: Vec<String> = files.into_iter().map(|f| f.filename).collect();
    instance::edit(&l.paths, &inst.id, |now| {
        now.claim_mods(&names);
    })
    .await?;

    Ok(names)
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

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::instance::InstanceDraft;
    use crate::paths::Paths;

    fn boost_file(name: &str) -> MrFile {
        MrFile {
            url: String::new(),
            filename: name.to_string(),
            primary: true,
            hashes: MrHashes { sha1: None },
            size: 3,
        }
    }

    #[tokio::test]
    async fn boost_off_keeps_your_own_mods() {
        let root = std::env::temp_dir().join(format!("kiln-test-boost-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let l = Launcher { paths: Paths { root: root.clone() }, ..Launcher::new() };
        let quiet: ProgressFn = Arc::new(|_| {});
        let draft = InstanceDraft {
            name: "Boost".to_string(),
            game_version: "1.21.1".to_string(),
            loader: Loader::Fabric,
            loader_version: None,
            fps_boost: true,
            memory_mb: None,
            jvm_args: String::new(),
            scene: None,
        };
        let mut inst = instance::create(&l.paths, draft).await.unwrap();
        let dir = l.paths.game_dir(&inst.id).join("mods");
        std::fs::create_dir_all(&dir).unwrap();

        inst.managed_mods = vec!["lithium.jar".to_string(), "sodium.jar".to_string()];
        for name in ["lithium.jar", "sodium.jar", "entityculling.jar"] {
            std::fs::write(dir.join(name), b"jar").unwrap();
        }

        let files = [boost_file("lithium.jar"), boost_file("sodium.jar"), boost_file("entityculling.jar")];
        apply_boost(&l, &mut inst, &files, &quiet).await.unwrap();
        assert_eq!(inst.managed_mods, ["lithium.jar", "sodium.jar"]);

        assert!(inst.claim_mods(&["iris.jar".to_string(), "sodium.jar".to_string()]));
        sync_boost(&l, &mut inst, &quiet).await.unwrap();
        assert_eq!(inst.managed_mods, ["lithium.jar"]);

        inst.fps_boost = false;
        sync_boost(&l, &mut inst, &quiet).await.unwrap();
        assert!(!dir.join("lithium.jar").exists());
        assert!(dir.join("sodium.jar").exists());
        assert!(dir.join("entityculling.jar").exists());

        let _ = std::fs::remove_dir_all(&root);
    }
}
