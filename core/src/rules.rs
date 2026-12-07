use std::collections::HashMap;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Rule {
    pub action: String,
    #[serde(default)]
    pub os: Option<OsRule>,
    #[serde(default)]
    pub features: Option<HashMap<String, bool>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OsRule {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub arch: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
}

pub fn os_name() -> &'static str {
    match std::env::consts::OS {
        "windows" => "windows",
        "macos" => "osx",
        _ => "linux",
    }
}

pub fn allowed(rules: Option<&[Rule]>) -> bool {
    let rules = match rules {
        Some(r) if !r.is_empty() => r,
        _ => return true,
    };

    let mut ok = false;
    for rule in rules {
        if rule.matches() {
            ok = rule.action == "allow";
        }
    }

    ok
}

impl Rule {
    fn matches(&self) -> bool {
        if let Some(os) = &self.os {
            if !os.matches() {
                return false;
            }
        }

        if let Some(features) = &self.features {
            return !features.values().any(|v| *v);
        }

        true
    }
}

impl OsRule {
    fn matches(&self) -> bool {
        if self.name.as_deref().is_some_and(|n| n != os_name()) {
            return false;
        }

        if self.arch.as_deref() == Some("x86") && std::env::consts::ARCH != "x86" {
            return false;
        }

        self.version.is_none()
    }
}

pub fn native_arch_ok(classifier: &str) -> bool {
    let arm = classifier.contains("arm64") || classifier.contains("aarch");
    let x86 = classifier.ends_with("-x86");

    match std::env::consts::ARCH {
        "aarch64" => arm,
        "x86" => x86,
        _ => !arm && !x86,
    }
}
