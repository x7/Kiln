use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct Paths {
    pub root: PathBuf,
}

impl Paths {
    pub fn new() -> Self {
        if let Some(custom) = std::env::var_os("KILN_HOME") {
            return Self {
                root: PathBuf::from(custom),
            };
        }

        let base = dirs::data_dir().unwrap_or_else(|| PathBuf::from("."));

        Self {
            root: base.join("kiln"),
        }
    }

    pub fn versions(&self) -> PathBuf {
        self.root.join("versions")
    }

    pub fn version_json(&self, id: &str) -> PathBuf {
        self.versions().join(id).join(format!("{id}.json"))
    }

    pub fn version_jar(&self, id: &str) -> PathBuf {
        self.versions().join(id).join(format!("{id}.jar"))
    }

    pub fn natives(&self, id: &str) -> PathBuf {
        self.versions().join(id).join("natives")
    }

    pub fn libraries(&self) -> PathBuf {
        self.root.join("libraries")
    }

    pub fn assets(&self) -> PathBuf {
        self.root.join("assets")
    }

    pub fn runtimes(&self) -> PathBuf {
        self.root.join("runtimes")
    }

    pub fn instances(&self) -> PathBuf {
        self.root.join("instances")
    }

    pub fn instance_dir(&self, id: &str) -> PathBuf {
        self.instances().join(id)
    }

    pub fn game_dir(&self, id: &str) -> PathBuf {
        self.instance_dir(id).join("game")
    }

    pub fn settings_file(&self) -> PathBuf {
        self.root.join("settings.json")
    }

    pub fn accounts_file(&self) -> PathBuf {
        self.root.join("accounts.json")
    }

    pub fn manifest_cache(&self) -> PathBuf {
        self.versions().join("version_manifest_v2.json")
    }
}

impl Default for Paths {
    fn default() -> Self {
        Self::new()
    }
}

fn dir_size(root: &std::path::Path) -> u64 {
    let mut total = 0;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            let Ok(meta) = std::fs::symlink_metadata(e.path()) else {
                continue;
            };
            if meta.is_dir() {
                stack.push(e.path());
            }

            total += meta.is_file() as u64 * meta.len();
        }
    }

    total
}

impl Paths {
    pub async fn usage(&self) -> Vec<(&'static str, u64)> {
        let groups: Vec<(&'static str, Vec<PathBuf>)> = vec![
            ("Instances", vec![self.instances()]),
            ("Game files", vec![self.versions(), self.libraries(), self.assets()]),
            ("Java runtimes", vec![self.runtimes()]),
            ("Cache", vec![self.root.join("cache")]),
        ];

        tokio::task::spawn_blocking(move || groups.into_iter().map(|(name, dirs)| (name, dirs.iter().map(|d| dir_size(d)).sum())).collect())
            .await
            .unwrap_or_default()
    }
}
