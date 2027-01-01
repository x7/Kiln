use anyhow::{Result, ensure};
use md5::{Digest, Md5};
use serde::{Deserialize, Serialize};

use crate::paths::Paths;
use crate::{settings, store};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub id: String,
    pub name: String,
    pub uuid: String,
    pub kind: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub token: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub refresh: String,
    #[serde(default)]
    pub expires: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub skin: String,
}

impl Account {
    pub fn is_offline(&self) -> bool {
        self.kind == "offline"
    }
}

pub fn offline(name: &str) -> Result<Account> {
    let name = name.trim();
    let valid = name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    ensure!((3..=16).contains(&name.len()), "Username must be 3-16 characters");
    ensure!(valid, "Only letters, numbers and _ are allowed");

    let uuid = offline_uuid(name);

    Ok(Account {
        id: uuid.clone(),
        name: name.to_string(),
        uuid,
        kind: "offline".to_string(),
        ..Default::default()
    })
}

fn offline_uuid(name: &str) -> String {
    let mut hash: [u8; 16] = Md5::digest(format!("OfflinePlayer:{name}").as_bytes()).into();
    hash[6] = (hash[6] & 0x0f) | 0x30;
    hash[8] = (hash[8] & 0x3f) | 0x80;

    uuid::Uuid::from_bytes(hash).simple().to_string()
}

pub async fn load(paths: &Paths) -> Vec<Account> {
    store::read_json(&paths.accounts_file()).await.unwrap_or_default()
}

pub async fn save(paths: &Paths, list: &[Account]) -> Result<()> {
    store::write_json(&paths.accounts_file(), &list).await
}

pub async fn upsert(paths: &Paths, acc: Account) -> Result<()> {
    let mut list = load(paths).await;
    match list.iter_mut().find(|a| a.id == acc.id) {
        Some(slot) => *slot = acc,
        None => list.push(acc),
    }

    save(paths, &list).await
}

pub async fn remove(paths: &Paths, id: &str) -> Result<()> {
    let mut list = load(paths).await;
    list.retain(|a| a.id != id);
    save(paths, &list).await?;

    let mut s = settings::load(paths).await;
    if list.iter().any(|a| Some(&a.id) == s.selected_account.as_ref()) {
        return Ok(());
    }

    s.selected_account = list.first().map(|a| a.id.clone());

    settings::save(paths, &s).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn removing_an_account_keeps_the_one_in_use() {
        let root = std::env::temp_dir().join(format!("kiln-test-accounts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let paths = Paths { root: root.clone() };
        let names = ["First", "Second", "Third"];
        let all: Vec<Account> = names.iter().map(|n| offline(n).unwrap()).collect();

        let cases = [
            ("Second", "Third", "Second"),
            ("Second", "First", "Second"),
            ("Third", "First", "Third"),
            ("Third", "Second", "Third"),
            ("First", "Third", "First"),
            ("Second", "Second", "First"),
            ("First", "First", "Second"),
        ];
        let mut wrong = Vec::new();
        for (used, removed, want) in cases {
            let id = |name: &str| all.iter().find(|a| a.name == name).unwrap().id.clone();
            save(&paths, &all).await.unwrap();
            let s = settings::Settings { selected_account: Some(id(used)), ..Default::default() };
            settings::save(&paths, &s).await.unwrap();

            remove(&paths, &id(removed)).await.unwrap();
            let left = load(&paths).await;
            assert_eq!(left.len(), 2);
            assert!(left.iter().all(|a| a.name != removed));
            let now = settings::load(&paths).await.selected_account;
            if now != Some(id(want)) {
                wrong.push((used, removed));
            }
        }
        assert!(wrong.is_empty(), "{} of {} wrong: {wrong:?}", wrong.len(), cases.len());

        remove(&paths, &all[0].id).await.unwrap();
        remove(&paths, &all[2].id).await.unwrap();
        remove(&paths, &all[1].id).await.unwrap();
        assert_eq!(settings::load(&paths).await.selected_account, None);

        let _ = std::fs::remove_dir_all(&root);
    }
}
