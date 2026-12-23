use std::ffi::OsString;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::assets::{self, AssetInfo};
use crate::net::Download;
use crate::version::{self, LibFile, VersionJson};
use crate::{Launcher, Progress, ProgressFn, java};

const NATIVE_EXTS: &[&str] = &[".so", ".dll", ".dylib", ".jnilib"];

#[cfg(windows)]
pub const CLASSPATH_SEP: &str = ";";
#[cfg(not(windows))]
pub const CLASSPATH_SEP: &str = ":";

pub struct Prepared {
    pub version: VersionJson,
    pub java: PathBuf,
    pub natives: PathBuf,
    pub classpath: Vec<PathBuf>,
    pub assets: AssetInfo,
    pub log_config: Option<PathBuf>,
}

pub async fn prepare(
    l: &Launcher,
    version_id: &str,
    game_dir: &Path,
    java_path: &str,
    progress: &ProgressFn,
) -> Result<Prepared> {
    progress(Progress::new("Reading version", 0, 1));
    let version = version::load(l, version_id).await?;
    let libs = version.library_files(&l.paths.libraries());

    let mut list: Vec<Download> = libs.iter().map(|f| f.download.clone()).collect();
    list.extend(client_download(l, &version));

    let log_config = log_config_download(l, &version);
    list.extend(log_config.clone());
    l.http.fetch_all(list, "Libraries", progress).await?;
    let jar = own_jar(l, &version).await?;

    let assets = assets::install(l, &version, game_dir, progress).await?;
    let java = java::resolve(l, &version, java_path, progress).await?;

    progress(Progress::new("Unpacking natives", 0, 1));
    let natives = l.paths.natives(&version.id);
    extract_natives(&libs, &natives).await?;

    let mut classpath: Vec<PathBuf> = libs
        .iter()
        .filter(|f| f.classpath)
        .map(|f| f.download.path.clone())
        .collect();
    classpath.push(jar);

    Ok(Prepared {
        version,
        java,
        natives,
        classpath,
        assets,
        log_config: log_config.map(|d| d.path),
    })
}

fn client_download(l: &Launcher, version: &VersionJson) -> Option<Download> {
    let art = version.downloads.as_ref()?.client.as_ref()?;
    let jar = l.paths.version_jar(version.jar_id());

    Some(Download::new(art.url.clone(), jar).sha1(art.sha1.clone()).size(art.size))
}

pub async fn client_jar(l: &Launcher, version: &VersionJson) -> Result<PathBuf> {
    let dl = client_download(l, version).context("version has no client jar")?;
    l.http.fetch(&dl).await?;

    Ok(dl.path)
}

async fn own_jar(l: &Launcher, version: &VersionJson) -> Result<PathBuf> {
    let base = l.paths.version_jar(version.jar_id());
    if version.jar_id() == version.id {
        return Ok(base);
    }

    let own = l.paths.version_jar(&version.id);
    let stale = match (tokio::fs::metadata(&own).await, tokio::fs::metadata(&base).await) {
        (Ok(a), Ok(b)) => a.len() != b.len(),
        _ => true,
    };

    if stale {
        tokio::fs::copy(&base, &own).await.with_context(|| format!("copying {}", base.display()))?;
    }

    Ok(own)
}

fn log_config_download(l: &Launcher, version: &VersionJson) -> Option<Download> {
    let client = version.logging.as_ref()?.client.as_ref()?;
    let path = l.paths.assets().join("log_configs").join(&client.file.id);
    let dl = Download::new(client.file.url.clone(), path)
        .sha1(client.file.sha1.clone())
        .size(client.file.size);

    Some(dl)
}

async fn extract_natives(libs: &[LibFile], dest: &Path) -> Result<()> {
    let jars: Vec<(PathBuf, Vec<String>)> = libs
        .iter()
        .filter(|f| f.native)
        .map(|f| (f.download.path.clone(), f.exclude.clone()))
        .collect();
    let dest = dest.to_path_buf();

    tokio::task::spawn_blocking(move || extract_all(&jars, &dest))
        .await
        .context("natives task panicked")?
}

fn extract_all(jars: &[(PathBuf, Vec<String>)], dest: &Path) -> Result<()> {
    std::fs::create_dir_all(dest)?;
    for (jar, exclude) in jars {
        extract_jar(jar, exclude, dest).with_context(|| format!("unpacking {}", jar.display()))?;
    }

    Ok(())
}

fn extract_jar(jar: &Path, exclude: &[String], dest: &Path) -> Result<()> {
    let mut zip = zip::ZipArchive::new(File::open(jar)?)?;

    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        let name = entry.name().to_string();
        if !wanted_native(&name, exclude) {
            continue;
        }

        let file_name = name.rsplit('/').next().unwrap_or(&name);
        let mut buf = Vec::new();
        entry.read_to_end(&mut buf)?;
        write_native(&dest.join(file_name), &buf)?;
    }

    Ok(())
}

fn write_native(path: &Path, buf: &[u8]) -> Result<()> {
    let same_size = std::fs::metadata(path).is_ok_and(|m| m.len() == buf.len() as u64);
    if same_size && std::fs::read(path).is_ok_and(|old| old == buf) {
        return Ok(());
    }

    let mut tmp = OsString::from(path.as_os_str());
    tmp.push(".part");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, buf)?;
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.into());
    }

    Ok(())
}

fn wanted_native(name: &str, exclude: &[String]) -> bool {
    if name.ends_with('/') || exclude.iter().any(|e| name.starts_with(e.as_str())) {
        return false;
    }

    NATIVE_EXTS.iter().any(|ext| name.ends_with(ext))
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::time::{Duration, SystemTime};

    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kiln-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        dir
    }

    fn jar_with(path: &Path, files: &[(&str, &[u8])]) {
        let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
        for (name, body) in files {
            let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
            zip.start_file(*name, opts).unwrap();
            zip.write_all(body).unwrap();
        }
        zip.finish().unwrap();
    }

    #[test]
    fn natives_in_use_are_left_alone() {
        let dir = scratch("natives");
        let jar = dir.join("natives.jar");
        jar_with(&jar, &[("linux/x64/libgame.so", b"new"), ("META-INF/libgame.so", b"skip")]);
        let dest = dir.join("natives");
        std::fs::create_dir_all(&dest).unwrap();

        let same = dest.join("libgame.so");
        std::fs::write(&same, b"new").unwrap();
        let old_time = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
        File::options().write(true).open(&same).unwrap().set_modified(old_time).unwrap();
        extract_jar(&jar, &["META-INF/".to_string()], &dest).unwrap();
        assert_eq!(std::fs::metadata(&same).unwrap().modified().unwrap(), old_time);
        assert_eq!(std::fs::read(&same).unwrap(), b"new");

        std::fs::write(&same, b"old").unwrap();
        let held = dir.join("held.so");
        std::fs::hard_link(&same, &held).unwrap();
        extract_jar(&jar, &["META-INF/".to_string()], &dest).unwrap();
        assert_eq!(std::fs::read(&same).unwrap(), b"new");
        assert_eq!(std::fs::read(&held).unwrap(), b"old");
        assert!(!dest.join("libgame.so.part").exists());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
