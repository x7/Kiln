use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use serde_json::Value;

use crate::instance;
use crate::paths::Paths;

pub(crate) const OFF: &str = ".disabled";

#[derive(Clone, Debug, Default)]
pub struct ModFile {
    pub file: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub enabled: bool,
    pub icon: Option<Vec<u8>>,
}

type Jar = zip::ZipArchive<File>;

fn entry(jar: &mut Jar, name: &str) -> Option<Vec<u8>> {
    let mut f = jar.by_name(name.trim_start_matches('/')).ok()?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf).ok()?;

    Some(buf)
}

fn text(jar: &mut Jar, name: &str) -> Option<String> {
    entry(jar, name).map(|b| String::from_utf8_lossy(&b).into_owned())
}

fn icon_path(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Object(sizes) => sizes.iter().max_by_key(|(k, _)| k.parse::<u32>().unwrap_or(0)).and_then(|(_, p)| p.as_str()).map(String::from),
        _ => None,
    }
}

fn from_fabric(jar: &mut Jar, m: &mut ModFile) -> bool {
    let json: Value = match text(jar, "fabric.mod.json").and_then(|t| serde_json::from_str(&t).ok()) {
        Some(j) => j,
        None => return false,
    };

    m.name = json["name"].as_str().unwrap_or(&m.name).to_string();
    m.version = json["version"].as_str().unwrap_or_default().to_string();
    m.description = json["description"].as_str().unwrap_or_default().to_string();
    m.icon = icon_path(&json["icon"]).and_then(|p| entry(jar, &p));

    true
}

fn from_quilt(jar: &mut Jar, m: &mut ModFile) -> bool {
    let json: Value = match text(jar, "quilt.mod.json").and_then(|t| serde_json::from_str(&t).ok()) {
        Some(j) => j,
        None => return false,
    };

    let ql = &json["quilt_loader"];
    let meta = &ql["metadata"];
    m.name = meta["name"].as_str().unwrap_or(&m.name).to_string();
    m.version = ql["version"].as_str().unwrap_or_default().to_string();
    m.description = meta["description"].as_str().unwrap_or_default().to_string();
    m.icon = icon_path(&meta["icon"]).and_then(|p| entry(jar, &p));

    true
}

fn toml_value(src: &str, key: &str) -> Option<String> {
    let mut at = 0;
    for line in src.split_inclusive('\n') {
        let start = at;
        at += line.len();
        let k = match line.split_once('=') {
            Some((k, _)) if k.trim() == key => k,
            _ => continue,
        };

        return toml_string(src[start + k.len() + 1..].trim_start_matches([' ', '\t']));
    }

    None
}

fn toml_string(raw: &str) -> Option<String> {
    for delim in ["'''", "\"\"\""] {
        if let Some(rest) = raw.strip_prefix(delim) {
            let body = &rest[..rest.find(delim)?];

            return Some(body.trim().lines().next().unwrap_or_default().to_string());
        }
    }

    if let Some(rest) = raw.strip_prefix('\'') {
        let line = rest.lines().next().unwrap_or_default();

        return Some(line[..line.find('\'')?].to_string());
    }

    let mut out = String::new();
    let mut chars = raw.strip_prefix('"')?.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out.lines().next().unwrap_or_default().to_string()),
            '\\' => out.push(match chars.next()? {
                'n' => '\n',
                't' => '\t',
                other => other,
            }),
            '\n' => return None,
            _ => out.push(c),
        }
    }

    None
}

fn manifest_version(jar: &mut Jar) -> String {
    let mf = text(jar, "META-INF/MANIFEST.MF").unwrap_or_default();
    let line = mf.lines().find(|l| l.starts_with("Implementation-Version:"));

    line.map(|l| l["Implementation-Version:".len()..].trim().to_string()).unwrap_or_default()
}

fn from_forge(jar: &mut Jar, m: &mut ModFile) -> bool {
    let src = match text(jar, "META-INF/neoforge.mods.toml").or_else(|| text(jar, "META-INF/mods.toml")) {
        Some(s) => s,
        None => return false,
    };

    m.name = toml_value(&src, "displayName").unwrap_or(m.name.clone());
    m.description = toml_value(&src, "description").unwrap_or_default();
    m.version = toml_value(&src, "version").unwrap_or_default();
    if m.version.contains("${") {
        m.version = manifest_version(jar);
    }

    m.icon = toml_value(&src, "logoFile").and_then(|p| entry(jar, &p));

    true
}

fn read_mod(path: &Path) -> Option<ModFile> {
    let file = path.file_name()?.to_string_lossy().into_owned();
    let enabled = !file.ends_with(OFF);
    let base = file.trim_end_matches(OFF);
    if !base.ends_with(".jar") {
        return None;
    }

    let mut m = ModFile { name: base.trim_end_matches(".jar").to_string(), file, enabled, ..Default::default() };
    let mut jar = match File::open(path).ok().and_then(|f| zip::ZipArchive::new(f).ok()) {
        Some(j) => j,
        None => return Some(m),
    };

    let _ = from_fabric(&mut jar, &mut m) || from_quilt(&mut jar, &mut m) || from_forge(&mut jar, &mut m);

    Some(m)
}

fn mods_dir(paths: &Paths, id: &str) -> PathBuf {
    paths.game_dir(id).join("mods")
}

pub async fn list(paths: &Paths, id: &str) -> Vec<ModFile> {
    let dir = mods_dir(paths, id);
    let job = tokio::task::spawn_blocking(move || {
        let rd = match std::fs::read_dir(&dir) {
            Ok(r) => r,
            Err(_) => return Vec::new(),
        };

        let mut ret: Vec<ModFile> = rd.flatten().filter_map(|e| read_mod(&e.path())).collect();
        ret.sort_by_key(|m| m.name.to_lowercase());

        ret
    });

    job.await.unwrap_or_default()
}

fn checked(paths: &Paths, id: &str, file: &str) -> Result<PathBuf> {
    if file.is_empty() || file.contains(['/', '\\']) || file.starts_with('.') {
        bail!("bad mod file name");
    }

    Ok(mods_dir(paths, id).join(file))
}

pub async fn set_enabled(paths: &Paths, id: &str, file: &str, on: bool) -> Result<()> {
    let from = checked(paths, id, file)?;
    let base = file.trim_end_matches(OFF);
    let to = match on {
        true => base.to_string(),
        false => format!("{base}{OFF}"),
    };

    tokio::fs::rename(from, checked(paths, id, &to)?).await?;
    if on {
        instance::edit(paths, id, |now| {
            now.claim_mods(&[to]);
        })
        .await?;
    }

    Ok(())
}

pub async fn delete(paths: &Paths, id: &str, file: &str) -> Result<()> {
    tokio::fs::remove_file(checked(paths, id, file)?).await?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::toml_value;

    #[test]
    fn toml_strings() {
        let src = "modLoader=\"javafml\"\n[[mods]]\nmodId=\"delight\"\nversion = \"1.2.3\"\ndisplayName=\"The \\\"Best\\\" Mod\"\nlogoFile='logo.png'\ndescription='''Farmer's Delight adds new crops'''\n";
        assert_eq!(toml_value(src, "version").as_deref(), Some("1.2.3"));
        assert_eq!(toml_value(src, "displayName").as_deref(), Some("The \"Best\" Mod"));
        assert_eq!(toml_value(src, "logoFile").as_deref(), Some("logo.png"));
        assert_eq!(toml_value(src, "description").as_deref(), Some("Farmer's Delight adds new crops"));
        assert_eq!(toml_value(src, "missing"), None);

        let block = "description = '''\r\n  Cooks food.\r\n  More lines.\r\n'''\r\n";
        assert_eq!(toml_value(block, "description").as_deref(), Some("Cooks food."));
    }
}
