use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::net::Download;
use crate::{Launcher, version};

const PREFIXES: &[&str] = &["assets/minecraft/textures/", "textures/"];

type Jar = zip::ZipArchive<File>;

#[derive(Clone, Debug, Default)]
pub struct Textures {
    pub atlas: Option<Vec<u8>>,
    pub files: HashMap<String, Vec<u8>>,
}

pub async fn load(l: &Launcher, game_version: &str, wanted: HashMap<String, Vec<String>>, download: bool) -> Result<Textures> {
    let jar = find_jar(l, game_version, download).await?;
    let backup = biggest_jar(l).ok().filter(|b| *b != jar);

    tokio::task::spawn_blocking(move || {
        let mut ret = read_jar(&jar, &wanted)?;
        if let Some(path) = backup {
            fill_missing(&path, &wanted, &mut ret)?;
        }

        Ok(ret)
    })
    .await
    .context("texture task panicked")?
}

async fn find_jar(l: &Launcher, game_version: &str, download: bool) -> Result<PathBuf> {
    let jar = l.paths.version_jar(game_version);
    if jar.exists() {
        return Ok(jar);
    }

    if !download {
        return biggest_jar(l);
    }

    let v = version::load(l, game_version).await?;
    let art = v
        .downloads
        .as_ref()
        .and_then(|d| d.client.as_ref())
        .context("version has no client jar")?;
    let dl = Download::new(art.url.clone(), jar.clone()).sha1(art.sha1.clone()).size(art.size);
    l.http.fetch(&dl).await?;

    Ok(jar)
}

fn biggest_jar(l: &Launcher) -> Result<PathBuf> {
    let dirs = std::fs::read_dir(l.paths.versions())?.flatten();
    let jars = dirs
        .map(|e| l.paths.version_jar(&e.file_name().to_string_lossy()))
        .filter(|p| p.exists());

    jars.max_by_key(|p| p.metadata().map(|m| m.len()).unwrap_or(0))
        .context("no installed versions")
}

fn fill_missing(jar: &Path, wanted: &HashMap<String, Vec<String>>, ret: &mut Textures) -> Result<()> {
    let mut zip = zip::ZipArchive::new(File::open(jar)?)?;
    let missing: Vec<_> = wanted.iter().filter(|(k, _)| !ret.files.contains_key(*k)).collect();

    for (key, names) in missing {
        if let Some(buf) = find_texture(&mut zip, names) {
            ret.files.insert(key.clone(), buf);
        }
    }

    Ok(())
}

fn read_jar(jar: &Path, wanted: &HashMap<String, Vec<String>>) -> Result<Textures> {
    let mut zip = zip::ZipArchive::new(File::open(jar)?)?;
    let mut ret = Textures::default();

    for (key, names) in wanted {
        if let Some(buf) = find_texture(&mut zip, names) {
            ret.files.insert(key.clone(), buf);
        }
    }

    ret.atlas = read_entry(&mut zip, "terrain.png");

    Ok(ret)
}

fn find_texture(zip: &mut Jar, names: &[String]) -> Option<Vec<u8>> {
    let safe = names.iter().filter(|n| !n.contains("..") && n.len() < 80);
    let candidates = safe.flat_map(|n| PREFIXES.iter().map(move |p| format!("{p}{n}.png")));

    for path in candidates {
        if let Some(buf) = read_entry(zip, &path) {
            return Some(buf);
        }
    }

    None
}

fn read_entry(zip: &mut Jar, name: &str) -> Option<Vec<u8>> {
    let mut entry = zip.by_name(name).ok()?;
    let mut buf = Vec::new();
    entry.read_to_end(&mut buf).ok()?;

    Some(buf)
}
