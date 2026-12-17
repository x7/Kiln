use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Deserialize;
use tokio::fs;

use crate::net::Download;
use crate::version::VersionJson;
use crate::{Launcher, Progress, ProgressFn};

const RUNTIME_INDEX: &str =
    "https://launchermeta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json";
const MARKER: &str = ".kiln-ok";

#[derive(Deserialize)]
struct RuntimeManifest {
    files: HashMap<String, RuntimeFile>,
}

#[derive(Deserialize)]
struct RuntimeFile {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    executable: bool,
    #[serde(default)]
    downloads: Option<RuntimeDownloads>,
    #[serde(default)]
    target: Option<String>,
}

#[derive(Deserialize)]
struct RuntimeDownloads {
    raw: RawFile,
}

#[derive(Deserialize)]
struct RawFile {
    url: String,
    sha1: Option<String>,
    size: Option<u64>,
}

impl RuntimeFile {
    fn download(&self, target: PathBuf) -> Option<Download> {
        let raw = &self.downloads.as_ref()?.raw;
        let dl = Download::new(raw.url.clone(), target)
            .sha1(raw.sha1.clone())
            .size(raw.size)
            .executable(self.executable);

        Some(dl)
    }
}

pub async fn resolve(l: &Launcher, version: &VersionJson, custom: &str, progress: &ProgressFn) -> Result<PathBuf> {
    if !custom.trim().is_empty() {
        return Ok(PathBuf::from(custom.trim()));
    }

    let component = version
        .java_version
        .as_ref()
        .map(|j| j.component.clone())
        .unwrap_or_else(|| "jre-legacy".to_string());

    let platform = platform_key(has_arm_natives(version));
    match install_runtime(l, &component, platform, progress).await {
        Ok(java) => Ok(java),
        Err(e) if platform.is_none() => {
            eprintln!("falling back to system java: {e:#}");
            Ok(PathBuf::from("java"))
        }
        Err(e) => Err(e),
    }
}

fn has_arm_natives(version: &VersionJson) -> bool {
    version.libraries.iter().any(|lib| lib.name.ends_with("natives-macos-arm64"))
}

async fn install_runtime(l: &Launcher, component: &str, platform: Option<&str>, progress: &ProgressFn) -> Result<PathBuf> {
    let platform = platform.context("Mojang has no Java runtime for this platform")?;
    let dir = match (platform, std::env::consts::ARCH) {
        ("mac-os", "aarch64") => l.paths.runtimes().join(format!("{component}-x64")),
        _ => l.paths.runtimes().join(component),
    };
    let java = java_bin(&dir);
    if dir.join(MARKER).exists() && java.exists() {
        return Ok(java);
    }

    progress(Progress::new("Finding Java", 0, 1));
    let index: serde_json::Value = l.http.json(RUNTIME_INDEX).await?;
    let url = index[platform][component][0]["manifest"]["url"]
        .as_str()
        .with_context(|| format!("no {component} runtime for {platform}"))?;
    let manifest: RuntimeManifest = l.http.json(url).await?;

    let mut list = Vec::new();
    let mut links = Vec::new();
    for (name, file) in &manifest.files {
        let target = dir.join(name);
        match file.kind.as_str() {
            "directory" => fs::create_dir_all(&target).await?,
            "file" => list.extend(file.download(target)),
            "link" => links.push((target, file.target.clone().unwrap_or_default())),
            _ => {}
        }
    }

    l.http.fetch_all(list, "Java runtime", progress).await?;
    make_links(&links).await?;
    fs::write(dir.join(MARKER), component).await?;

    Ok(java)
}

fn platform_key(arm_natives: bool) -> Option<&'static str> {
    let key = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => "linux",
        ("linux", "x86") => "linux-i386",
        ("macos", "x86_64") => "mac-os",
        ("macos", "aarch64") if arm_natives => "mac-os-arm64",
        ("macos", "aarch64") => "mac-os",
        ("windows", "x86_64") => "windows-x64",
        ("windows", "x86") => "windows-x86",
        ("windows", "aarch64") => "windows-arm64",
        _ => return None,
    };

    Some(key)
}

fn java_bin(dir: &Path) -> PathBuf {
    match std::env::consts::OS {
        "windows" => dir.join("bin").join("javaw.exe"),
        "macos" => dir.join("jre.bundle/Contents/Home/bin/java"),
        _ => dir.join("bin").join("java"),
    }
}

#[cfg(unix)]
async fn make_links(links: &[(PathBuf, String)]) -> Result<()> {
    for (path, target) in links {
        let _ = fs::remove_file(path).await;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).await?;
        }

        fs::symlink(target, path).await?;
    }

    Ok(())
}

#[cfg(not(unix))]
async fn make_links(_links: &[(PathBuf, String)]) -> Result<()> {
    Ok(())
}

#[derive(Clone, Debug)]
pub struct Found {
    pub path: PathBuf,
    pub version: String,
    pub bundled: bool,
}

fn system_bin(home: &Path) -> PathBuf {
    let exe = match cfg!(windows) {
        true => "java.exe",
        false => "java",
    };

    home.join("bin").join(exe)
}

async fn homes_in(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut rd = match fs::read_dir(dir).await {
        Ok(rd) => rd,
        Err(_) => return out,
    };
    while let Ok(Some(e)) = rd.next_entry().await {
        out.push(e.path());
    }

    out
}

async fn version_of(home: &Path) -> Option<String> {
    let text = fs::read_to_string(home.join("release")).await.ok()?;
    let line = text.lines().find(|l| l.starts_with("JAVA_VERSION="))?;

    Some(line["JAVA_VERSION=".len()..].trim_matches('"').to_string())
}

pub async fn detect(l: &Launcher) -> Vec<Found> {
    let mut homes: Vec<(PathBuf, bool)> = Vec::new();
    for runtime in homes_in(&l.paths.runtimes()).await {
        homes.push((runtime, true));
    }

    let system = ["/usr/lib/jvm", "/usr/java", "/opt/java", "/Library/Java/JavaVirtualMachines", "C:\\Program Files\\Java", "C:\\Program Files\\Eclipse Adoptium"];
    for dir in system {
        for home in homes_in(Path::new(dir)).await {
            homes.push((home.join("Contents/Home"), false));
            homes.push((home, false));
        }
    }

    if let Ok(home) = std::env::var("JAVA_HOME") {
        homes.push((PathBuf::from(home), false));
    }

    let mut seen = Vec::new();
    let mut out = Vec::new();
    for (home, bundled) in homes {
        let bin = match bundled {
            true => java_bin(&home),
            false => system_bin(&home),
        };
        let real = match fs::canonicalize(&bin).await {
            Ok(p) => p,
            Err(_) => continue,
        };
        if seen.contains(&real) {
            continue;
        }

        seen.push(real);
        let java_home = bin.parent().and_then(Path::parent).unwrap_or(&home);
        let version = version_of(java_home).await.unwrap_or_else(|| "unknown".to_string());
        out.push(Found { path: bin, version, bundled });
    }

    out.sort_by_key(|f| std::cmp::Reverse(major(&f.version)));

    out
}

pub fn major(version: &str) -> u32 {
    let mut parts = version.split(['.', '_', '-']);
    let first = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    if first == 1 {
        return parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    }

    first
}
