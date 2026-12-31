use std::collections::HashSet;
use std::path::Path;

use anyhow::{Context, Result, bail};
use reqwest::StatusCode;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use tokio::fs;

use crate::instance::{self, Instance, Loader, PackFile};
use crate::modfiles::OFF;
use crate::net::Download;
use crate::{Launcher, Progress, ProgressFn};

pub const MODRINTH: &str = "https://api.modrinth.com/v2";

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
    id: String,
    project_id: String,
    #[serde(default)]
    version_type: String,
    #[serde(default)]
    date_published: String,
    #[serde(default)]
    game_versions: Vec<String>,
    #[serde(default)]
    loaders: Vec<String>,
    files: Vec<MrFile>,
    #[serde(default)]
    dependencies: Vec<MrDep>,
}

#[derive(Deserialize)]
struct MrFile {
    url: String,
    filename: String,
    #[serde(default)]
    primary: bool,
    hashes: MrHashes,
    size: u64,
}

#[derive(Deserialize)]
struct MrHashes {
    sha1: Option<String>,
}

#[derive(Clone, Deserialize)]
struct MrDep {
    project_id: Option<String>,
    #[serde(default)]
    version_id: Option<String>,
    dependency_type: String,
}

struct Pick {
    ver: MrVersion,
    exact: bool,
}

impl MrVersion {
    fn primary_file(&self, needs: Vec<String>) -> Option<PackFile> {
        let f = self.files.iter().find(|f| f.primary).or(self.files.first())?;

        Some(PackFile {
            project: self.project_id.clone(),
            file: f.filename.clone(),
            url: f.url.clone(),
            sha1: f.hashes.sha1.clone(),
            size: f.size,
            needs,
        })
    }

    fn required(&self) -> impl Iterator<Item = &MrDep> {
        self.dependencies.iter().filter(|d| d.dependency_type == "required")
    }

    fn unfinished(&self) -> u8 {
        match self.version_type.as_str() {
            "alpha" => 2,
            "beta" => 1,
            _ => 0,
        }
    }

    fn fits(&self, game: &str, loaders: &[&str]) -> bool {
        self.game_versions.iter().any(|v| v == game) && self.loaders.iter().any(|x| loaders.contains(&x.as_str()))
    }
}

pub async fn sync_boost(l: &Launcher, inst: &mut Instance, progress: &ProgressFn) -> Result<()> {
    let mods_dir = l.paths.game_dir(&inst.id).join("mods");
    let wanted = inst.fps_boost && inst.loader == Loader::Fabric;
    if !wanted {
        remove_files(&mods_dir, &inst.managed_mods).await;
        inst.managed_mods.clear();
        inst.own_mods.clear();
        inst.boost_pack.clear();
        inst.boost_synced = None;

        return save_boost(l, inst).await;
    }

    let synced = inst.boost_synced.as_deref() == Some(inst.game_version.as_str());
    if synced && boost_settled(&mods_dir, inst) {
        return Ok(());
    }

    let pack = inst.boost_pack.clone();
    if synced && !pack.is_empty() && apply_boost(l, inst, &pack, progress).await.is_ok() {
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

fn boost_settled(dir: &Path, inst: &Instance) -> bool {
    if inst.boost_pack.is_empty() {
        let brought_back = inst.managed_mods.iter().any(|n| is_off(dir, n));

        return !brought_back && all_present(dir, &[inst.managed_mods.as_slice(), &inst.own_mods].concat());
    }

    let (managed, own) = split_boost(dir, inst, &inst.boost_pack);

    managed == inst.managed_mods && own == inst.own_mods && managed.iter().all(|n| dir.join(n).exists())
}

fn split_boost(dir: &Path, inst: &Instance, pack: &[PackFile]) -> (Vec<String>, Vec<String>) {
    let declined = |f: &PackFile| match inst.managed_mods.contains(&f.file) {
        true => is_off(dir, &f.file),
        false => !dir.join(&f.file).exists() && (is_off(dir, &f.file) || inst.own_mods.contains(&f.file)),
    };

    let (mut off, mut on): (Vec<&PackFile>, Vec<&PackFile>) = pack.iter().partition(|f| declined(f));
    while let Some(i) = off.iter().position(|f| on.iter().any(|o| o.needs.contains(&f.project))) {
        on.push(off.remove(i));
    }

    let yours = |f: &PackFile| !inst.managed_mods.contains(&f.file) && dir.join(&f.file).exists();
    let (managed, own): (Vec<&PackFile>, Vec<_>) = pack.iter().partition(|f| on.iter().any(|o| o.file == f.file) && !yours(f));
    let names = |list: Vec<&PackFile>| list.into_iter().map(|f| f.file.clone()).collect();

    (names(managed), names(own))
}

fn carry_off(dir: &Path, inst: &mut Instance, pack: &[PackFile]) {
    let off_own = inst.own_mods.iter().filter(|n| !dir.join(n).exists());
    let off_managed = inst.managed_mods.iter().filter(|n| is_off(dir, n));
    let off: Vec<&str> = off_own.chain(off_managed).map(|n| stem(n)).filter(|s| !s.is_empty()).collect();
    let newer = pack.iter().map(|f| &f.file).filter(|n| off.contains(&stem(n)) && !inst.own_mods.contains(n));
    let newer: Vec<String> = newer.cloned().collect();
    inst.own_mods.extend(newer);
}

fn stem(name: &str) -> &str {
    name.split(|c: char| c.is_ascii_digit()).next().unwrap_or_default()
}

async fn apply_boost(l: &Launcher, inst: &mut Instance, files: &[PackFile], progress: &ProgressFn) -> Result<()> {
    let mods_dir = l.paths.game_dir(&inst.id).join("mods");
    carry_off(&mods_dir, inst, files);
    let (managed, own) = split_boost(&mods_dir, inst, files);
    let stale: Vec<String> = inst.managed_mods.iter().filter(|m| !managed.contains(m)).cloned().collect();
    remove_files(&mods_dir, &stale).await;

    let list = files.iter().filter(|f| managed.contains(&f.file)).map(|f| download(f, &mods_dir)).collect();
    inst.own_mods = own;
    inst.managed_mods = managed;
    inst.boost_pack = files.to_vec();
    save_boost(l, inst).await?;
    l.http.fetch_all(list, "Performance mods", progress).await?;

    inst.boost_synced = Some(inst.game_version.clone());
    instance::edit(&l.paths, &inst.id, |now| now.boost_synced = inst.boost_synced.clone()).await?;

    Ok(())
}

fn download(f: &PackFile, dir: &Path) -> Download {
    Download::new(f.url.clone(), dir.join(&f.file)).sha1(f.sha1.clone()).size(Some(f.size))
}

async fn save_boost(l: &Launcher, inst: &Instance) -> Result<()> {
    instance::edit(&l.paths, &inst.id, |now| {
        now.managed_mods = inst.managed_mods.clone();
        now.own_mods = inst.own_mods.clone();
        now.boost_pack = inst.boost_pack.clone();
        now.boost_synced = inst.boost_synced.clone();
    })
    .await?;

    Ok(())
}

async fn resolve(l: &Launcher, roots: Vec<String>, game: &str, loaders: &[&str]) -> Result<Vec<PackFile>> {
    let root = |project| MrDep { project_id: Some(project), version_id: None, dependency_type: String::new() };
    let mut queue: Vec<MrDep> = roots.into_iter().map(root).collect();
    let mut seen = HashSet::new();
    let mut picks: Vec<Pick> = Vec::new();

    while let Some(dep) = queue.pop() {
        if !seen.insert((dep.project_id.clone(), dep.version_id.clone())) {
            continue;
        }

        let Some(pick) = pick_version(l, &dep, game, loaders, &picks).await? else {
            continue;
        };

        let old = picks.iter().position(|p| p.ver.project_id == pick.ver.project_id);
        if let Some(i) = old {
            let newer = pick.ver.date_published > picks[i].ver.date_published;
            if !pick.exact || (picks[i].exact && !newer) {
                continue;
            }

            picks.remove(i);
        }

        queue.extend(pick.ver.required().cloned());
        picks.push(pick);
    }

    let project_of = |dep: &MrDep| {
        let exact = picks.iter().find(|p| dep.version_id.as_ref() == Some(&p.ver.id));
        dep.project_id.clone().or(exact.map(|p| p.ver.project_id.clone()))
    };
    let files = picks.iter().filter_map(|p| p.ver.primary_file(p.ver.required().filter_map(project_of).collect()));

    Ok(files.filter(|f| safe_name(&f.file)).collect())
}

async fn pick_version(l: &Launcher, dep: &MrDep, game: &str, loaders: &[&str], picks: &[Pick]) -> Result<Option<Pick>> {
    if let Some(id) = &dep.version_id {
        let ver = modrinth::<MrVersion>(l, &format!("{}/version/{id}", l.modrinth)).await?;
        if let Some(ver) = ver.filter(|v| v.fits(game, loaders)) {
            return Ok(Some(Pick { ver, exact: true }));
        }
    }

    let project = match &dep.project_id {
        Some(p) if picks.iter().all(|k| k.ver.project_id != *p) => p,
        _ => return Ok(None),
    };
    let ver = latest_version(l, project, game, loaders).await?;

    Ok(ver.map(|ver| Pick { ver, exact: false }))
}

fn json_list(items: &[&str]) -> String {
    serde_json::to_string(items).unwrap_or_default()
}

async fn latest_version(l: &Launcher, project: &str, game: &str, loaders: &[&str]) -> Result<Option<MrVersion>> {
    let params = [("loaders", json_list(loaders)), ("game_versions", json_list(&[game]))];
    let url = reqwest::Url::parse_with_params(&format!("{}/project/{project}/version", l.modrinth), &params)?;
    let list: Option<Vec<MrVersion>> = modrinth(l, url.as_str()).await?;

    Ok(list.and_then(|v| v.into_iter().min_by_key(MrVersion::unfinished)))
}

async fn modrinth<T: DeserializeOwned>(l: &Launcher, url: &str) -> Result<Option<T>> {
    match l.http.json(url).await {
        Ok(v) => Ok(Some(v)),
        Err(e) if is_missing(&e) => Ok(None),
        Err(e) => Err(e).context("Couldn't get mods from Modrinth"),
    }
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
    let url = reqwest::Url::parse_with_params(&format!("{}/search", l.modrinth), &params)?;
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
    let list = files.iter().map(|f| download(f, &dir)).collect();
    l.http.fetch_all(list, "Downloading mod", progress).await?;

    let names: Vec<String> = files.into_iter().map(|f| f.file).collect();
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

fn is_off(dir: &Path, name: &str) -> bool {
    dir.join(format!("{name}{OFF}")).exists()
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
    use crate::modfiles;
    use crate::paths::Paths;

    fn boost_file(name: &str, url: &str) -> PackFile {
        PackFile {
            project: name.trim_end_matches(".jar").to_string(),
            file: name.to_string(),
            url: url.to_string(),
            sha1: None,
            size: 3,
            needs: Vec::new(),
        }
    }

    fn boosted() -> InstanceDraft {
        InstanceDraft {
            name: "Boost".to_string(),
            game_version: "1.21.1".to_string(),
            loader: Loader::Fabric,
            loader_version: None,
            fps_boost: true,
            memory_mb: None,
            jvm_args: String::new(),
            scene: None,
        }
    }

    #[tokio::test]
    async fn boost_off_keeps_your_own_mods() {
        let root = std::env::temp_dir().join(format!("kiln-test-boost-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let l = Launcher { paths: Paths { root: root.clone() }, ..Launcher::new() };
        let quiet: ProgressFn = Arc::new(|_| {});
        let mut inst = instance::create(&l.paths, boosted()).await.unwrap();
        let dir = l.paths.game_dir(&inst.id).join("mods");
        std::fs::create_dir_all(&dir).unwrap();

        inst.managed_mods = vec!["lithium.jar".to_string(), "sodium.jar".to_string()];
        for name in ["lithium.jar", "sodium.jar", "entityculling.jar"] {
            std::fs::write(dir.join(name), b"jar").unwrap();
        }

        let files = [boost_file("lithium.jar", ""), boost_file("sodium.jar", ""), boost_file("entityculling.jar", "")];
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

    fn jar_host() -> String {
        let host = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = host.local_addr().unwrap();
        std::thread::spawn(move || {
            for mut s in host.incoming().flatten() {
                let _ = std::io::Read::read(&mut s, &mut [0; 4096]);
                let _ = std::io::Write::write_all(&mut s, b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\nConnection: close\r\n\r\njar");
            }
        });

        format!("http://{addr}/mod.jar")
    }

    fn fake_modrinth(answers: fn(&str) -> Option<serde_json::Value>) -> String {
        let host = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = host.local_addr().unwrap();
        std::thread::spawn(move || {
            for mut s in host.incoming().flatten() {
                let mut buf = [0; 4096];
                let n = std::io::Read::read(&mut s, &mut buf).unwrap_or(0);
                let head = String::from_utf8_lossy(&buf[..n]).into_owned();
                let path = head.split([' ', '?']).nth(1).unwrap_or_default();
                let (status, body) = match answers(path) {
                    _ if path.ends_with(".jar") => ("200 OK", "jar".to_string()),
                    Some(v) => ("200 OK", v.to_string().replace("HOST", &format!("http://{addr}"))),
                    None => ("404 Not Found", String::new()),
                };
                let head = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = std::io::Write::write_all(&mut s, (head + &body).as_bytes());
            }
        });

        format!("http://{addr}")
    }

    fn release(project: &str, number: &str, date: &str, needs: &[(Option<&str>, Option<&str>)]) -> serde_json::Value {
        let file = format!("{project}-{number}.jar");
        let needs = needs.iter().map(|(p, v)| serde_json::json!({"project_id": p, "version_id": v, "dependency_type": "required"}));

        serde_json::json!({
            "id": format!("{project}-{number}"),
            "project_id": project,
            "date_published": date,
            "game_versions": [if number.starts_with("0.4") { "1.20.1" } else { "1.21.1" }],
            "loaders": ["fabric"],
            "files": [{"url": format!("HOST/{file}"), "filename": file, "primary": true, "hashes": {}, "size": 3}],
            "dependencies": needs.collect::<Vec<_>>(),
        })
    }

    fn channels(project: &str, newest_first: &[&str]) -> Option<serde_json::Value> {
        let count = newest_first.len();
        let list = newest_first.iter().enumerate().map(|(i, channel)| {
            let n = count - i;
            let mut v = release(project, &format!("{n}-{channel}"), &format!("2026-01-0{n}"), &[]);
            v["version_type"] = serde_json::json!(channel);

            v
        });

        Some(list.collect())
    }

    fn catalog(path: &str) -> Option<serde_json::Value> {
        let sodium = |n: &str, date: &str| release("sodium", n, date, &[]);
        let one = |v: serde_json::Value| Some(serde_json::json!([v]));

        match path {
            "/project/sodium/version" => Some(serde_json::json!([sodium("0.8.15", "2026-12-13"), sodium("0.6.13", "2025-04-01")])),
            "/version/sodium-0.6.13" => Some(sodium("0.6.13", "2025-04-01")),
            "/version/sodium-0.6.0" => Some(sodium("0.6.0", "2024-11-01")),
            "/version/sodium-0.4.0" => Some(sodium("0.4.0", "2023-01-01")),
            "/project/iris/version" => one(release("iris", "1.8", "2025-05-01", &[(Some("sodium"), Some("sodium-0.6.13"))])),
            "/project/unnamed/version" => one(release("unnamed", "1", "2025-05-01", &[(None, Some("sodium-0.6.13"))])),
            "/project/addon/version" => one(release("addon", "1", "2025-06-01", &[(Some("iris"), None), (Some("sodium"), None)])),
            "/project/addon2/version" => one(release("addon2", "1", "2025-06-01", &[(Some("sodium"), None), (Some("iris"), None)])),
            "/project/older/version" => one(release("older", "1", "2025-06-01", &[(Some("iris"), None), (Some("sodium"), Some("sodium-0.6.0"))])),
            "/project/wrong-game/version" => one(release("wrong-game", "1", "2025-06-01", &[(Some("sodium"), Some("sodium-0.4.0"))])),
            "/project/gone/version" => one(release("gone", "1", "2025-06-01", &[(Some("sodium"), Some("sodium-9"))])),
            "/project/plain/version" => one(release("plain", "1", "2025-06-01", &[(Some("sodium"), None)])),
            "/project/finished/version" => channels("finished", &["alpha", "beta", "release", "release"]),
            "/project/untested/version" => channels("untested", &["alpha", "beta", "beta"]),
            "/project/early/version" => channels("early", &["alpha", "alpha"]),
            "/project/needs-finished/version" => one(release("needs-finished", "1", "2025-06-01", &[(Some("finished"), None)])),
            "/project/wants-beta/version" => one(release("wants-beta", "1", "2025-06-01", &[(Some("finished"), Some("finished-3-beta"))])),
            "/version/finished-3-beta" => Some(release("finished", "3-beta", "2026-01-03", &[])),
            _ => None,
        }
    }

    #[tokio::test]
    async fn mods_get_the_versions_they_ask_for() {
        let root = std::env::temp_dir().join(format!("kiln-test-pins-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let l = Launcher { paths: Paths { root: root.clone() }, modrinth: fake_modrinth(catalog), ..Launcher::new() };
        let quiet: ProgressFn = Arc::new(|_| {});
        let cases: [(&str, &[&str]); 13] = [
            ("iris", &["iris-1.8.jar", "sodium-0.6.13.jar"]),
            ("unnamed", &["sodium-0.6.13.jar", "unnamed-1.jar"]),
            ("addon", &["addon-1.jar", "iris-1.8.jar", "sodium-0.6.13.jar"]),
            ("addon2", &["addon2-1.jar", "iris-1.8.jar", "sodium-0.6.13.jar"]),
            ("older", &["iris-1.8.jar", "older-1.jar", "sodium-0.6.13.jar"]),
            ("wrong-game", &["sodium-0.8.15.jar", "wrong-game-1.jar"]),
            ("gone", &["gone-1.jar", "sodium-0.8.15.jar"]),
            ("plain", &["plain-1.jar", "sodium-0.8.15.jar"]),
            ("finished", &["finished-2-release.jar"]),
            ("untested", &["untested-2-beta.jar"]),
            ("early", &["early-2-alpha.jar"]),
            ("needs-finished", &["finished-2-release.jar", "needs-finished-1.jar"]),
            ("wants-beta", &["finished-3-beta.jar", "wants-beta-1.jar"]),
        ];

        let mut wrong = Vec::new();
        for (project, want) in cases {
            let inst = instance::create(&l.paths, boosted()).await.unwrap();
            install(&l, &inst, project, &quiet).await.unwrap();
            let dir = std::fs::read_dir(l.paths.game_dir(&inst.id).join("mods")).unwrap();
            let mut got: Vec<String> = dir.map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
            got.sort();
            if got != want {
                wrong.push(format!("{project}: {got:?}"));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn mods_you_turned_off_stay_off() {
        let root = std::env::temp_dir().join(format!("kiln-test-boost-off-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let l = Launcher { paths: Paths { root: root.clone() }, ..Launcher::new() };
        let quiet: ProgressFn = Arc::new(|_| {});
        let mut inst = instance::create(&l.paths, boosted()).await.unwrap();
        let id = inst.id.clone();
        let dir = l.paths.game_dir(&id).join("mods");
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["sodium.jar", "modernfix.jar", "fabric-api-1.jar"] {
            std::fs::write(dir.join(name), b"jar").unwrap();
        }

        let url = jar_host();
        let mut files = ["sodium.jar", "modernfix.jar", "fabric-api-1.jar", "lithium.jar"].map(|n| boost_file(n, &url));
        apply_boost(&l, &mut inst, &files, &quiet).await.unwrap();
        assert!(dir.join("lithium.jar").exists());

        modfiles::set_enabled(&l.paths, &id, "sodium.jar", false).await.unwrap();
        modfiles::delete(&l.paths, &id, "modernfix.jar").await.unwrap();
        sync_boost(&l, &mut inst, &quiet).await.unwrap();
        assert!(!dir.join("sodium.jar").exists());
        assert!(!dir.join("modernfix.jar").exists());
        assert!(dir.join("lithium.jar").exists());

        modfiles::set_enabled(&l.paths, &id, "sodium.jar.disabled", true).await.unwrap();
        sync_boost(&l, &mut inst, &quiet).await.unwrap();
        assert_eq!(inst.managed_mods, ["lithium.jar"]);

        modfiles::set_enabled(&l.paths, &id, "fabric-api-1.jar", false).await.unwrap();
        files[2] = boost_file("fabric-api-2.jar", &url);
        apply_boost(&l, &mut inst, &files, &quiet).await.unwrap();
        assert!(!dir.join("fabric-api-2.jar").exists());

        files[3].needs = vec![files[2].project.clone()];
        apply_boost(&l, &mut inst, &files, &quiet).await.unwrap();
        assert!(dir.join("fabric-api-2.jar").exists());

        std::fs::write(dir.join("lithium.jar.disabled"), b"jar").unwrap();
        sync_boost(&l, &mut inst, &quiet).await.unwrap();
        assert!(!dir.join("lithium.jar").exists());

        let _ = std::fs::remove_dir_all(&root);
    }
}
