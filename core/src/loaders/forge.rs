use std::collections::HashMap;
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use serde_json::Value;
use sha1::{Digest, Sha1};
use tokio::process::Command;
use tokio::sync::Mutex;

use super::{LoaderVersion, compare};
use crate::net::Download;
use crate::version::{self, Library, maven_path};
use crate::{Launcher, Progress, ProgressFn, install, java, store};

const MARKER: &str = ".kiln-loader";
const PROMOS: &str = "https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json";

type Jar = zip::ZipArchive<File>;

pub struct Flavor {
    name: &'static str,
    label: &'static str,
    maven: &'static str,
}

pub const FORGE: Flavor = Flavor {
    name: "forge",
    label: "Forge",
    maven: "https://maven.minecraftforge.net",
};

pub const NEOFORGE: Flavor = Flavor {
    name: "neoforge",
    label: "NeoForge",
    maven: "https://maven.neoforged.net/releases",
};

struct Coords {
    dir: &'static str,
    artifact: &'static str,
    full: String,
}

#[derive(Deserialize)]
struct Processor {
    jar: String,
    #[serde(default)]
    classpath: Vec<String>,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default)]
    outputs: HashMap<String, String>,
    #[serde(default)]
    sides: Option<Vec<String>>,
}

impl Processor {
    fn client(&self) -> bool {
        self.sides.as_ref().is_none_or(|s| s.iter().any(|x| x == "client"))
    }
}

struct Unpacked {
    version: Value,
    libraries: Vec<Library>,
    processors: Vec<Processor>,
    data: HashMap<String, String>,
}

static METADATA: OnceLock<Mutex<HashMap<String, Arc<Vec<String>>>>> = OnceLock::new();

async fn metadata(l: &Launcher, url: String) -> Result<Arc<Vec<String>>> {
    let mut cache = METADATA.get_or_init(Default::default).lock().await;
    if let Some(list) = cache.get(&url) {
        return Ok(list.clone());
    }

    let xml = String::from_utf8_lossy(&l.http.bytes(&url).await?).into_owned();
    let list = Arc::new(parse_versions(&xml));
    cache.insert(url, list.clone());

    Ok(list)
}

fn parse_versions(xml: &str) -> Vec<String> {
    xml.split("<version>")
        .skip(1)
        .filter_map(|s| s.split_once("</version>"))
        .map(|(v, _)| v.trim().to_string())
        .collect()
}

fn neo_game(v: &str) -> Option<String> {
    let core = v.split('-').next()?;
    let p: Vec<u32> = core.split('.').map(|x| x.parse().ok()).collect::<Option<_>>()?;

    match p.as_slice() {
        [a, b, 0, _] if *a >= 25 => Some(format!("{a}.{b}")),
        [a, b, c, _] if *a >= 25 => Some(format!("{a}.{b}.{c}")),
        [a, 0, _] if *a >= 20 => Some(format!("1.{a}")),
        [a, b, _] if *a >= 20 => Some(format!("1.{a}.{b}")),
        _ => None,
    }
}

async fn promoted(l: &Launcher, game: &str) -> Option<String> {
    let promos: Value = l.http.json(PROMOS).await.ok()?;
    let pick = ["recommended", "latest"]
        .iter()
        .find_map(|kind| promos["promos"][format!("{game}-{kind}")].as_str());

    pick.map(String::from)
}

impl Flavor {
    fn coords(&self, game: &str, ver: &str) -> Coords {
        if self.name == "forge" {
            return Coords { dir: "net/minecraftforge/forge", artifact: "forge", full: format!("{game}-{ver}") };
        }

        if game == "1.20.1" {
            return Coords { dir: "net/neoforged/forge", artifact: "forge", full: format!("{game}-{ver}") };
        }

        Coords { dir: "net/neoforged/neoforge", artifact: "neoforge", full: ver.to_string() }
    }

    fn metadata_url(&self, game: &str) -> String {
        let probe = self.coords(game, "");

        format!("{}/{}/maven-metadata.xml", self.maven, probe.dir)
    }

    fn installer_url(&self, c: &Coords) -> String {
        format!("{}/{}/{}/{}-{}-installer.jar", self.maven, c.dir, c.full, c.artifact, c.full)
    }

    pub async fn versions(&self, l: &Launcher, game: &str) -> Result<Vec<LoaderVersion>> {
        if compare(game, "1.6") == std::cmp::Ordering::Less {
            return Ok(Vec::new());
        }

        let all = metadata(l, self.metadata_url(game)).await?;
        let prefix = format!("{game}-");
        let split = self.name == "forge" || game == "1.20.1";
        let ids: Vec<String> = match split {
            true => all.iter().filter_map(|v| v.strip_prefix(&prefix)).map(String::from).collect(),
            false => all.iter().filter(|v| neo_game(v).as_deref() == Some(game)).cloned().collect(),
        };

        let promo = match self.name {
            "forge" => promoted(l, game).await,
            _ => None,
        };
        let promo = promo.unwrap_or_default();

        Ok(ids
            .into_iter()
            .map(|id| {
                let mut v = LoaderVersion::new(id);
                v.recommended = !promo.is_empty() && (v.id == promo || v.id.starts_with(&format!("{promo}-")));

                v
            })
            .collect())
    }

    pub async fn games(&self, l: &Launcher) -> Result<Vec<String>> {
        let all = metadata(l, self.metadata_url("")).await?;
        if self.name == "forge" {
            let games = all.iter().filter_map(|v| v.split_once('-')).map(|(g, _)| g.to_string());

            return Ok(games.filter(|g| compare(g, "1.6") != std::cmp::Ordering::Less).collect());
        }

        let mut ret: Vec<String> = all.iter().filter_map(|v| neo_game(v)).collect();
        let legacy = metadata(l, self.metadata_url("1.20.1")).await?;
        if legacy.iter().any(|v| v.starts_with("1.20.1-")) {
            ret.push("1.20.1".to_string());
        }

        Ok(ret)
    }

    pub async fn install(&self, l: &Launcher, game: &str, ver: &str, progress: &ProgressFn) -> Result<String> {
        let coords = self.coords(game, ver);
        let id = format!("{}-{}", self.name, coords.full);
        let json_path = l.paths.version_json(&id);
        let marker = l.paths.versions().join(&id).join(MARKER);
        if marker.exists() && json_path.exists() {
            return Ok(id);
        }

        progress(Progress::new("Downloading installer", 0, 1));
        let cache = l.paths.root.join("cache");
        let installer = cache.join(format!("{id}-installer.jar"));
        let dl = Download::new(self.installer_url(&coords), installer.clone());
        l.http
            .fetch(&dl)
            .await
            .with_context(|| format!("{} {ver} has no installer for Minecraft {game}", self.label))?;

        progress(Progress::new("Reading installer", 0, 1));
        let (jar, libs, work) = (installer.clone(), l.paths.libraries(), cache.join(&id));
        let unpacked = tokio::task::spawn_blocking(move || unpack(&jar, &libs, &work))
            .await
            .context("installer task panicked")??;

        let mut json = unpacked.version.clone();
        json["id"] = Value::String(id.clone());
        if json.get("inheritsFrom").is_none() {
            json["inheritsFrom"] = Value::String(game.to_string());
        }

        store::write_atomic(&json_path, &serde_json::to_vec_pretty(&json)?).await?;

        let root = l.paths.libraries();
        let list: Vec<Download> = unpacked.libraries.iter().filter_map(|lib| lib.artifact(&root)).collect();
        l.http.fetch_all(list, "Loader libraries", progress).await?;
        run_processors(l, game, &installer, &unpacked, progress).await?;
        tokio::fs::write(&marker, ver).await?;

        Ok(id)
    }
}

fn read_entry(zip: &mut Jar, name: &str) -> Option<Vec<u8>> {
    let mut entry = zip.by_name(name).ok()?;
    let mut buf = Vec::new();
    io::Read::read_to_end(&mut entry, &mut buf).ok()?;

    Some(buf)
}

fn write_entry(zip: &mut Jar, name: &str, target: &Path) -> Result<bool> {
    let mut entry = match zip.by_name(name) {
        Ok(e) => e,
        Err(_) => return Ok(false),
    };

    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let mut out = File::create(target)?;
    io::copy(&mut entry, &mut out)?;

    Ok(true)
}

fn json_entry(zip: &mut Jar, name: &str) -> Result<Value> {
    let buf = read_entry(zip, name).with_context(|| format!("installer has no {name}"))?;

    Ok(serde_json::from_slice(&buf)?)
}

fn unpack(installer: &Path, libs: &Path, work: &Path) -> Result<Unpacked> {
    let mut zip = zip::ZipArchive::new(File::open(installer)?)?;
    let profile = json_entry(&mut zip, "install_profile.json")?;
    if profile.get("versionInfo").is_some() {
        return unpack_legacy(&mut zip, &profile, libs);
    }

    let name = profile["json"].as_str().unwrap_or("/version.json").trim_start_matches('/');
    let version = json_entry(&mut zip, name)?;
    let libraries: Vec<Library> = serde_json::from_value(profile["libraries"].clone()).unwrap_or_default();
    let processors: Vec<Processor> = serde_json::from_value(profile["processors"].clone()).unwrap_or_default();
    let own: Vec<Library> = serde_json::from_value(version["libraries"].clone()).unwrap_or_default();

    extract_local(&mut zip, libraries.iter().chain(&own), libs)?;
    let data = client_data(&mut zip, &profile["data"], work)?;

    Ok(Unpacked { version, libraries, processors, data })
}

fn unpack_legacy(zip: &mut Jar, profile: &Value, libs: &Path) -> Result<Unpacked> {
    let install = &profile["install"];
    let coords = install["path"].as_str().context("installer profile has no path")?;
    let file = install["filePath"].as_str().context("installer profile has no filePath")?;
    write_entry(zip, file, &libs.join(maven_path(coords)))?;

    Ok(Unpacked {
        version: profile["versionInfo"].clone(),
        libraries: Vec::new(),
        processors: Vec::new(),
        data: HashMap::new(),
    })
}

fn extract_local<'a>(zip: &mut Jar, list: impl Iterator<Item = &'a Library>, libs: &Path) -> Result<()> {
    for lib in list {
        let art = lib.downloads.as_ref().and_then(|d| d.artifact.as_ref());
        let art = match art.filter(|a| a.url.is_empty()) {
            Some(a) => a,
            None => continue,
        };
        let rel = art.path.clone().unwrap_or_else(|| maven_path(&lib.name));
        write_entry(zip, &format!("maven/{rel}"), &libs.join(&rel))?;
    }

    Ok(())
}

fn client_data(zip: &mut Jar, data: &Value, work: &Path) -> Result<HashMap<String, String>> {
    let mut ret = HashMap::new();
    let map = match data.as_object() {
        Some(m) => m,
        None => return Ok(ret),
    };

    for (key, sides) in map {
        let value = sides["client"].as_str().unwrap_or_default();
        let inner = match value.strip_prefix('/') {
            Some(i) => i,
            None => {
                ret.insert(key.clone(), value.to_string());
                continue;
            }
        };
        let target = work.join(inner);
        write_entry(zip, inner, &target)?;
        ret.insert(key.clone(), target.display().to_string());
    }

    Ok(ret)
}

fn resolve(value: &str, libs: &Path) -> String {
    if let Some(coords) = value.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
        return libs.join(maven_path(coords)).display().to_string();
    }

    if let Some(text) = value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')) {
        return text.to_string();
    }

    value.to_string()
}

fn fill(arg: &str, vars: &HashMap<String, String>, libs: &Path) -> String {
    let mut out = arg.to_string();
    for (key, value) in vars {
        out = out.replace(&format!("{{{key}}}"), value);
    }

    resolve(&out, libs)
}

fn variables(l: &Launcher, game: &str, installer: &Path, client: &Path, data: &HashMap<String, String>) -> HashMap<String, String> {
    let libs = l.paths.libraries();
    let mut vars: HashMap<String, String> = data.iter().map(|(k, v)| (k.clone(), resolve(v, &libs))).collect();
    let path = |p: &Path| p.display().to_string();

    vars.insert("SIDE".into(), "client".into());
    vars.insert("MINECRAFT_JAR".into(), path(client));
    vars.insert("MINECRAFT_VERSION".into(), game.to_string());
    vars.insert("ROOT".into(), path(&l.paths.root));
    vars.insert("INSTALLER".into(), path(installer));
    vars.insert("LIBRARY_DIR".into(), path(&libs));

    vars
}

async fn run_processors(l: &Launcher, game: &str, installer: &Path, unpacked: &Unpacked, progress: &ProgressFn) -> Result<()> {
    let list: Vec<&Processor> = unpacked.processors.iter().filter(|p| p.client()).collect();
    if list.is_empty() {
        return Ok(());
    }

    progress(Progress::new("Downloading Minecraft", 0, 1));
    let vanilla = version::load(l, game).await?;
    let client = install::client_jar(l, &vanilla).await?;
    let java = java::resolve(l, &vanilla, "", progress).await?;
    let vars = variables(l, game, installer, &client, &unpacked.data);
    let libs = l.paths.libraries();
    let total = list.len() as u64;

    for (i, p) in list.iter().enumerate() {
        progress(Progress::new("Patching Minecraft", i as u64, total));
        if !outputs_ready(p, &vars, &libs).await {
            run(&java, &libs, p, &vars).await?;
        }
    }

    progress(Progress::new("Patching Minecraft", total, total));

    Ok(())
}

async fn outputs_ready(p: &Processor, vars: &HashMap<String, String>, libs: &Path) -> bool {
    if p.outputs.is_empty() {
        return false;
    }

    for (file, sha) in &p.outputs {
        let want = fill(sha, vars, libs);
        let got = match tokio::fs::read(fill(file, vars, libs)).await {
            Ok(buf) => hex::encode(Sha1::digest(&buf)),
            Err(_) => return false,
        };

        if !got.eq_ignore_ascii_case(&want) {
            return false;
        }
    }

    true
}

async fn main_class(jar: PathBuf) -> Result<String> {
    let name = jar.display().to_string();
    let manifest = tokio::task::spawn_blocking(move || -> Result<String> {
        let mut zip = zip::ZipArchive::new(File::open(&jar)?)?;
        let buf = read_entry(&mut zip, "META-INF/MANIFEST.MF").context("no manifest")?;

        Ok(String::from_utf8_lossy(&buf).into_owned())
    })
    .await??;

    manifest
        .lines()
        .find_map(|line| line.strip_prefix("Main-Class:"))
        .map(|c| c.trim().to_string())
        .with_context(|| format!("{name} has no Main-Class"))
}

async fn run(java: &Path, libs: &Path, p: &Processor, vars: &HashMap<String, String>) -> Result<()> {
    let jar = libs.join(maven_path(&p.jar));
    let main = main_class(jar.clone()).await?;
    let mut cp = vec![jar];
    cp.extend(p.classpath.iter().map(|c| libs.join(maven_path(c))));
    let cp: Vec<String> = cp.iter().map(|c| c.display().to_string()).collect();
    let args: Vec<String> = p.args.iter().map(|a| fill(a, vars, libs)).collect();

    let out = Command::new(java)
        .arg("-cp")
        .arg(cp.join(install::CLASSPATH_SEP))
        .arg(&main)
        .args(&args)
        .output()
        .await
        .context("couldn't start Java for the loader installer")?;
    if out.status.success() {
        return Ok(());
    }

    let log = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let lines: Vec<&str> = log.lines().collect();
    let tail = lines[lines.len().saturating_sub(12)..].join("\n");
    let tool = p.jar.split(':').nth(1).unwrap_or(&p.jar);

    bail!("{tool} failed while patching Minecraft:\n{tail}")
}
