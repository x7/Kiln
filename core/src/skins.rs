use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::Launcher;
use crate::account::Account;
use crate::msa;

const NAMES: [&str; 9] = ["alex", "ari", "efe", "kai", "makena", "noor", "steve", "sunny", "zuri"];
const MODELS: [&str; 2] = ["slim", "wide"];

fn dir(l: &Launcher) -> PathBuf {
    l.paths.root.join("skins").join("default")
}

fn entry(model: &str, name: &str) -> String {
    format!("{model}/{name}.png")
}

fn all() -> impl Iterator<Item = String> {
    MODELS.iter().flat_map(|m| NAMES.iter().map(move |n| entry(m, n)))
}

fn java_hash(uuid: &str) -> i32 {
    let bits = u128::from_str_radix(&uuid.replace('-', ""), 16).unwrap_or(0);
    let hilo = (bits >> 64) as u64 ^ bits as u64;

    ((hilo >> 32) as u32 ^ hilo as u32) as i32
}

pub fn default_for(l: &Launcher, uuid: &str) -> PathBuf {
    let idx = java_hash(uuid).rem_euclid(18) as usize;

    dir(l).join(entry(MODELS[idx / 9], NAMES[idx % 9]))
}

pub fn file_for(l: &Launcher, acc: &Account) -> PathBuf {
    match acc.skin.is_empty() {
        true => default_for(l, &acc.uuid),
        false => msa::skin_path(l, &acc.uuid),
    }
}

pub fn extract_defaults(l: &Launcher) -> bool {
    if all().all(|e| dir(l).join(e).exists()) {
        return false;
    }

    let jars = std::fs::read_dir(l.paths.versions()).into_iter().flatten().flatten();
    let mut jars = jars.map(|e| l.paths.version_jar(&e.file_name().to_string_lossy())).filter(|p| p.exists());

    jars.any(|jar| copy_from(l, &jar).is_some())
}

fn copy_from(l: &Launcher, jar: &Path) -> Option<()> {
    let mut zip = zip::ZipArchive::new(File::open(jar).ok()?).ok()?;
    let mut files = Vec::new();
    for e in all() {
        let mut buf = Vec::new();
        zip.by_name(&format!("assets/minecraft/textures/entity/player/{e}")).ok()?.read_to_end(&mut buf).ok()?;
        files.push((dir(l).join(e), buf));
    }

    for (path, buf) in files {
        std::fs::create_dir_all(path.parent()?).ok()?;
        std::fs::write(path, buf).ok()?;
    }

    Some(())
}
