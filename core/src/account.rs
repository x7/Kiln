use anyhow::{Result, ensure};
use md5::{Digest, Md5};
use serde::{Deserialize, Serialize};

use crate::paths::Paths;
use crate::store;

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
