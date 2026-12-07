use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::net::Http;
use crate::paths::Paths;
use crate::store;

const MANIFEST_URL: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Manifest {
    pub latest: Latest,
    pub versions: Vec<ManifestEntry>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Latest {
    pub release: String,
    pub snapshot: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManifestEntry {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub url: String,
    pub release_time: String,
    #[serde(default)]
    pub sha1: Option<String>,
}

impl Manifest {
    pub fn find(&self, id: &str) -> Option<&ManifestEntry> {
        self.versions.iter().find(|v| v.id == id)
    }
}

pub async fn fetch(http: &Http, paths: &Paths) -> Result<Manifest> {
    let cache = paths.manifest_cache();

    match http.json::<Manifest>(MANIFEST_URL).await {
        Ok(m) => {
            store::write_json(&cache, &m).await?;
            Ok(m)
        }
        Err(e) => store::read_json(&cache).await.map_err(|_| e),
    }
}
