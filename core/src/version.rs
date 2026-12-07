use std::collections::{HashMap, HashSet};
use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::Launcher;
use crate::net::Download;
use crate::rules::{self, Rule};
use crate::store;

const MOJANG_LIBS: &str = "https://libraries.minecraft.net/";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionJson {
    pub id: String,
    #[serde(default)]
    pub inherits_from: Option<String>,
    #[serde(default)]
    pub main_class: Option<String>,
    #[serde(default)]
    pub minecraft_arguments: Option<String>,
    #[serde(default)]
    pub arguments: Option<Arguments>,
    #[serde(default)]
    pub libraries: Vec<Library>,
    #[serde(default)]
    pub asset_index: Option<AssetIndexRef>,
    #[serde(default)]
    pub assets: Option<String>,
    #[serde(default)]
    pub downloads: Option<Downloads>,
    #[serde(default)]
    pub java_version: Option<JavaVersion>,
    #[serde(default, rename = "type")]
    pub kind: Option<String>,
    #[serde(default)]
    pub logging: Option<Logging>,
    #[serde(skip)]
    pub jar: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Arguments {
    #[serde(default)]
    pub game: Vec<Arg>,
    #[serde(default)]
    pub jvm: Vec<Arg>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Arg {
    Plain(String),
    Ruled { rules: Vec<Rule>, value: ArgValue },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ArgValue {
    One(String),
    Many(Vec<String>),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Library {
    pub name: String,
    #[serde(default)]
    pub downloads: Option<LibDownloads>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub rules: Option<Vec<Rule>>,
    #[serde(default)]
    pub natives: Option<HashMap<String, String>>,
    #[serde(default)]
    pub extract: Option<Extract>,
    #[serde(default)]
    pub sha1: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LibDownloads {
    #[serde(default)]
    pub artifact: Option<Artifact>,
    #[serde(default)]
    pub classifiers: Option<HashMap<String, Artifact>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Artifact {
    #[serde(default)]
    pub path: Option<String>,
    pub url: String,
    #[serde(default)]
    pub sha1: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Extract {
    #[serde(default)]
    pub exclude: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetIndexRef {
    pub id: String,
    pub url: String,
    #[serde(default)]
    pub sha1: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Downloads {
    #[serde(default)]
    pub client: Option<Artifact>,
    #[serde(default)]
    pub client_mappings: Option<Artifact>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JavaVersion {
    pub component: String,
    pub major_version: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Logging {
    #[serde(default)]
    pub client: Option<LoggingClient>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LoggingClient {
    pub argument: String,
    pub file: LogFile,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LogFile {
    pub id: String,
    pub url: String,
    #[serde(default)]
    pub sha1: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
}

#[derive(Clone, Debug)]
pub struct LibFile {
    pub download: Download,
    pub classpath: bool,
    pub native: bool,
    pub exclude: Vec<String>,
}

impl Arg {
    pub fn values(&self) -> Vec<String> {
        match self {
            Arg::Plain(s) => vec![s.clone()],
            Arg::Ruled { rules, value } if rules::allowed(Some(rules)) => value.to_vec(),
            Arg::Ruled { .. } => Vec::new(),
        }
    }
}

impl ArgValue {
    fn to_vec(&self) -> Vec<String> {
        match self {
            ArgValue::One(s) => vec![s.clone()],
            ArgValue::Many(v) => v.clone(),
        }
    }
}

impl Library {
    fn parts(&self) -> Vec<&str> {
        self.name.split('@').next().unwrap_or("").split(':').collect()
    }

    fn classifier(&self) -> Option<&str> {
        self.parts().get(3).copied()
    }

    fn key(&self) -> String {
        let parts = self.parts();
        let mut key = parts.iter().take(2).copied().collect::<Vec<_>>().join(":");
        if let Some(c) = parts.get(3) {
            key.push(':');
            key.push_str(c);
        }

        key
    }

    pub fn artifact(&self, root: &Path) -> Option<Download> {
        let downloads = match &self.downloads {
            Some(d) => d,
            None => return self.maven_artifact(root),
        };

        let art = downloads.artifact.as_ref()?;
        let rel = art.path.clone().unwrap_or_else(|| maven_path(&self.name));

        Some(artifact_download(art, root.join(rel)))
    }

    fn maven_artifact(&self, root: &Path) -> Option<Download> {
        let rel = maven_path(&self.name);
        let base = self.url.as_deref().unwrap_or(MOJANG_LIBS);
        let url = format!("{}/{}", base.trim_end_matches('/'), rel);

        Some(Download::new(url, root.join(rel)).sha1(self.sha1.clone()).size(self.size))
    }

    fn native_artifact(&self, root: &Path) -> Option<Download> {
        let classifier = self.natives.as_ref()?.get(rules::os_name())?.replace("${arch}", "64");
        let art = self.downloads.as_ref()?.classifiers.as_ref()?.get(&classifier)?;
        let rel = art.path.clone().unwrap_or_else(|| maven_path(&format!("{}:{}", self.name, classifier)));

        Some(artifact_download(art, root.join(rel)))
    }

    fn files(&self, root: &Path) -> Vec<LibFile> {
        let mut ret = Vec::new();
        let exclude = self.extract.as_ref().map(|e| e.exclude.clone()).unwrap_or_default();

        if let Some(dl) = self.artifact(root) {
            let native = self
                .classifier()
                .is_some_and(|c| c.starts_with("natives") && rules::native_arch_ok(c));
            ret.push(LibFile {
                download: dl,
                classpath: true,
                native,
                exclude: exclude.clone(),
            });
        }

        if let Some(dl) = self.native_artifact(root) {
            ret.push(LibFile {
                download: dl,
                classpath: false,
                native: true,
                exclude,
            });
        }

        ret
    }
}

fn artifact_download(art: &Artifact, path: std::path::PathBuf) -> Download {
    Download::new(art.url.clone(), path).sha1(art.sha1.clone()).size(art.size)
}

pub fn maven_path(name: &str) -> String {
    let (coords, ext) = name.split_once('@').unwrap_or((name, "jar"));
    let parts: Vec<&str> = coords.split(':').collect();
    let group = parts.first().copied().unwrap_or("").replace('.', "/");
    let artifact = parts.get(1).copied().unwrap_or("");
    let version = parts.get(2).copied().unwrap_or("");

    let mut file = format!("{artifact}-{version}");
    if let Some(classifier) = parts.get(3) {
        file.push('-');
        file.push_str(classifier);
    }

    format!("{group}/{artifact}/{version}/{file}.{ext}")
}

impl VersionJson {
    pub fn jar_id(&self) -> &str {
        self.jar.as_deref().unwrap_or(&self.id)
    }

    pub fn java_major(&self) -> u32 {
        self.java_version.as_ref().map(|j| j.major_version).unwrap_or(8)
    }

    pub fn library_files(&self, root: &Path) -> Vec<LibFile> {
        let mut seen = HashSet::new();
        let mut ret = Vec::new();

        for lib in &self.libraries {
            if !rules::allowed(lib.rules.as_deref()) {
                continue;
            }

            let fresh = seen.insert(lib.key());
            ret.extend(lib.files(root).into_iter().filter(|f| fresh || !f.classpath));
        }

        ret
    }

    fn merge(self, parent: VersionJson) -> VersionJson {
        let parent_jar = parent.jar_id().to_string();
        let mut libraries = self.libraries;
        libraries.extend(parent.libraries);

        let arguments = match (parent.arguments, self.arguments) {
            (Some(mut p), Some(c)) => {
                p.game.extend(c.game);
                p.jvm.extend(c.jvm);
                Some(p)
            }
            (p, c) => c.or(p),
        };

        let jar = match self.downloads {
            Some(_) => self.jar,
            None => Some(parent_jar),
        };

        VersionJson {
            id: self.id,
            inherits_from: parent.inherits_from,
            main_class: self.main_class.or(parent.main_class),
            minecraft_arguments: self.minecraft_arguments.or(parent.minecraft_arguments),
            arguments,
            libraries,
            asset_index: self.asset_index.or(parent.asset_index),
            assets: self.assets.or(parent.assets),
            downloads: self.downloads.or(parent.downloads),
            java_version: self.java_version.or(parent.java_version),
            kind: self.kind.or(parent.kind),
            logging: self.logging.or(parent.logging),
            jar,
        }
    }
}

pub async fn load(l: &Launcher, id: &str) -> Result<VersionJson> {
    let mut version = load_raw(l, id).await?;
    let mut depth = 0;

    while let Some(parent_id) = version.inherits_from.clone() {
        depth += 1;
        anyhow::ensure!(depth < 8, "version inheritance too deep for {id}");

        let parent = load_raw(l, &parent_id).await?;
        version = version.merge(parent);
    }

    Ok(version)
}

async fn load_raw(l: &Launcher, id: &str) -> Result<VersionJson> {
    let path = l.paths.version_json(id);
    if !path.exists() {
        let manifest = l.manifest(false).await?;
        let entry = manifest.find(id).with_context(|| format!("unknown version {id}"))?;
        let dl = Download::new(entry.url.clone(), path.clone()).sha1(entry.sha1.clone());
        l.http.fetch(&dl).await?;
    }

    store::read_json(&path).await
}
