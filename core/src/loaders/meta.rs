use anyhow::Result;
use serde::Deserialize;

use super::LoaderVersion;
use crate::{Launcher, Progress, ProgressFn, store};

pub struct Meta {
    base: &'static str,
    prefix: &'static str,
}

pub const FABRIC: Meta = Meta {
    base: "https://meta.fabricmc.net/v2",
    prefix: "fabric-loader",
};

pub const QUILT: Meta = Meta {
    base: "https://meta.quiltmc.org/v3",
    prefix: "quilt-loader",
};

#[derive(Deserialize)]
struct Entry {
    loader: Info,
}

#[derive(Deserialize)]
struct Info {
    version: String,
    #[serde(default)]
    stable: Option<bool>,
}

#[derive(Deserialize)]
struct Game {
    version: String,
}

fn encode(game: &str) -> String {
    game.replace(' ', "%20")
}

impl Meta {
    pub async fn versions(&self, l: &Launcher, game: &str) -> Result<Vec<LoaderVersion>> {
        let url = format!("{}/versions/loader/{}", self.base, encode(game));
        let list: Vec<Entry> = l.http.json(&url).await?;

        Ok(list
            .into_iter()
            .map(|e| {
                let mut v = LoaderVersion::new(e.loader.version);
                v.recommended = e.loader.stable == Some(true);

                v
            })
            .collect())
    }

    pub async fn games(&self, l: &Launcher) -> Result<Vec<String>> {
        let url = format!("{}/versions/game", self.base);
        let list: Vec<Game> = l.http.json(&url).await?;

        Ok(list.into_iter().map(|g| g.version).collect())
    }

    pub async fn install(&self, l: &Launcher, game: &str, loader: &str, progress: &ProgressFn) -> Result<String> {
        let id = format!("{}-{loader}-{game}", self.prefix);
        let path = l.paths.version_json(&id);
        if path.exists() {
            return Ok(id);
        }

        progress(Progress::new("Loader profile", 0, 1));
        let url = format!("{}/versions/loader/{}/{loader}/profile/json", self.base, encode(game));
        let buf = l.http.bytes(&url).await?;
        store::write_atomic(&path, &buf).await?;

        Ok(id)
    }
}
