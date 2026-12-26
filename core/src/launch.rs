use std::collections::HashMap;
use std::path::Path;
use std::process::Stdio;

use anyhow::{Context, Result};
use tokio::process::Command;

use crate::account::Account;
use crate::install::{self, CLASSPATH_SEP, Prepared};
use crate::instance::{self, Instance, Loader};
use crate::settings::Settings;
use crate::{Launcher, ProgressFn, loaders, mods};

const G1_FLAGS: &[&str] = &[
    "-XX:+UseG1GC",
    "-XX:+ParallelRefProcEnabled",
    "-XX:MaxGCPauseMillis=40",
    "-XX:+UnlockExperimentalVMOptions",
    "-XX:+DisableExplicitGC",
    "-XX:G1NewSizePercent=30",
    "-XX:G1MaxNewSizePercent=40",
    "-XX:G1HeapRegionSize=8M",
    "-XX:G1ReservePercent=20",
    "-XX:G1HeapWastePercent=5",
    "-XX:G1MixedGCCountTarget=4",
    "-XX:InitiatingHeapOccupancyPercent=15",
    "-XX:G1MixedGCLiveThresholdPercent=90",
    "-XX:G1RSetUpdatingPauseTimePercent=5",
    "-XX:SurvivorRatio=32",
    "-XX:+PerfDisableSharedMem",
    "-XX:MaxTenuringThreshold=1",
];

#[derive(Clone, Debug)]
pub enum QuickPlay {
    World(String),
    Server(String),
}

async fn has_quick_play(l: &Launcher, game_version: &str) -> bool {
    let json = tokio::fs::read_to_string(l.paths.version_json(game_version)).await.unwrap_or_default();

    json.contains("quickPlaySingleplayer")
}

pub async fn quick_args(l: &Launcher, inst: &Instance, quick: Option<&QuickPlay>) -> Vec<String> {
    let q = match quick {
        Some(q) => q,
        None => return Vec::new(),
    };

    let modern = has_quick_play(l, &inst.game_version).await;
    let (flag, value) = match (q, modern) {
        (QuickPlay::World(w), true) => ("--quickPlaySingleplayer", w.clone()),
        (QuickPlay::Server(s), true) => ("--quickPlayMultiplayer", s.clone()),
        (QuickPlay::Server(s), false) => return legacy_server(s),
        (QuickPlay::World(_), false) => return Vec::new(),
    };

    vec![flag.to_string(), value]
}

fn legacy_server(addr: &str) -> Vec<String> {
    let (host, port) = match addr.rsplit_once(':') {
        Some((h, p)) if p.parse::<u16>().is_ok() => (h, p),
        _ => (addr, "25565"),
    };

    ["--server", host, "--port", port].iter().map(|s| s.to_string()).collect()
}

pub struct LaunchPlan {
    pub command: Command,
    pub summary: String,
}

pub async fn prepare_instance(l: &Launcher, inst: &mut Instance, progress: &ProgressFn) -> Result<String> {
    if inst.loader != Loader::Vanilla && inst.loader_version.is_none() {
        progress(crate::Progress::new("Loader info", 0, 1));
        inst.loader_version = Some(loaders::recommended(l, inst.loader, &inst.game_version).await?);
    }

    let loader = inst.loader_version.clone().unwrap_or_default();
    let id = loaders::install(l, inst.loader, &inst.game_version, &loader, progress).await?;
    mods::sync_boost(l, inst, progress).await?;
    instance::edit(&l.paths, &inst.id, |now| {
        if now.same_game(inst) && now.loader_version.is_none() {
            now.loader_version = inst.loader_version.clone();
        }
    })
    .await?;

    Ok(id)
}

pub async fn install_all(
    l: &Launcher,
    inst: &mut Instance,
    java_path: &str,
    progress: &ProgressFn,
) -> Result<String> {
    let id = prepare_instance(l, inst, progress).await?;
    let game_dir = l.paths.game_dir(&inst.id);
    tokio::fs::create_dir_all(&game_dir).await?;
    install::prepare(l, &id, &game_dir, java_path, progress).await?;
    mark_installed(l, inst, &id).await?;

    Ok(id)
}

pub async fn mark_installed(l: &Launcher, inst: &mut Instance, version_id: &str) -> Result<()> {
    inst.installed = Some(version_id.to_string());
    instance::edit(&l.paths, &inst.id, |now| {
        if now.same_game(inst) && now.loader_version == inst.loader_version {
            now.installed = inst.installed.clone();
        }
    })
    .await?;

    Ok(())
}

pub async fn plan(
    l: &Launcher,
    inst: &Instance,
    version_id: &str,
    account: &Account,
    settings: &Settings,
    extra_jvm: &[String],
    progress: &ProgressFn,
) -> Result<LaunchPlan> {
    let game_dir = l.paths.game_dir(&inst.id);
    tokio::fs::create_dir_all(&game_dir).await?;

    let prep = install::prepare(l, version_id, &game_dir, &settings.java_path, progress).await?;
    let vars = variables(l, &prep, &game_dir, account);
    let memory = inst.memory_mb.unwrap_or(settings.memory_mb).max(512);

    let mut args = vec![format!("-Xmx{memory}M"), format!("-Xms{}M", (memory / 2).min(2048))];
    args.extend(preset_flags(&settings.jvm_preset, prep.version.java_major()));
    args.extend(logging_arg(&prep));
    args.extend(jvm_args(&prep).iter().map(|a| fill(a, &vars)));
    args.extend(inst.jvm_args.split_whitespace().map(String::from));
    args.extend(extra_jvm.iter().cloned());

    let main = prep.version.main_class.clone().context("version has no main class")?;
    args.push(main.clone());
    args.extend(game_args(&prep).iter().map(|a| fill(a, &vars)));

    let mut command = Command::new(&prep.java);
    command
        .args(&args)
        .current_dir(&game_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(false);

    let summary = format!(
        "Java {} | {} | {memory} MB | {}",
        prep.version.java_major(),
        prep.java.display(),
        main
    );

    Ok(LaunchPlan { command, summary })
}

fn variables(l: &Launcher, prep: &Prepared, game_dir: &Path, account: &Account) -> HashMap<&'static str, String> {
    let sep = CLASSPATH_SEP;
    let classpath: Vec<String> = prep.classpath.iter().map(|p| p.display().to_string()).collect();
    let token = match account.token.is_empty() {
        true => "0".to_string(),
        false => account.token.clone(),
    };
    let user_type = match account.is_offline() {
        true => "legacy",
        false => "msa",
    };

    let mut vars = HashMap::new();
    vars.insert("auth_player_name", account.name.clone());
    vars.insert("auth_uuid", account.uuid.clone());
    vars.insert("auth_session", format!("token:{token}:{}", account.uuid));
    vars.insert("auth_access_token", token);
    vars.insert("auth_xuid", String::new());
    vars.insert("clientid", String::new());
    vars.insert("user_type", user_type.to_string());
    vars.insert("user_properties", "{}".to_string());
    vars.insert("version_name", prep.version.id.clone());
    vars.insert("version_type", "Kiln".to_string());
    vars.insert("game_directory", game_dir.display().to_string());
    vars.insert("assets_root", prep.assets.root.display().to_string());
    vars.insert("game_assets", prep.assets.game_assets.display().to_string());
    vars.insert("assets_index_name", prep.assets.index_name.clone());
    vars.insert("natives_directory", prep.natives.display().to_string());
    vars.insert("library_directory", l.paths.libraries().display().to_string());
    vars.insert("classpath_separator", sep.to_string());
    vars.insert("classpath", classpath.join(sep));
    vars.insert("launcher_name", "kiln".to_string());
    vars.insert("launcher_version", crate::VERSION.to_string());

    vars
}

fn fill(arg: &str, vars: &HashMap<&'static str, String>) -> String {
    let mut out = arg.to_string();
    for (key, value) in vars {
        out = out.replace(&format!("${{{key}}}"), value);
    }

    out
}

fn jvm_args(prep: &Prepared) -> Vec<String> {
    match &prep.version.arguments {
        Some(a) if !a.jvm.is_empty() => a.jvm.iter().flat_map(|x| x.values()).collect(),
        _ => vec![
            "-Djava.library.path=${natives_directory}".to_string(),
            "-cp".to_string(),
            "${classpath}".to_string(),
        ],
    }
}

fn game_args(prep: &Prepared) -> Vec<String> {
    if let Some(legacy) = &prep.version.minecraft_arguments {
        return legacy.split_whitespace().map(String::from).collect();
    }

    prep.version
        .arguments
        .as_ref()
        .map(|a| a.game.iter().flat_map(|x| x.values()).collect())
        .unwrap_or_default()
}

fn logging_arg(prep: &Prepared) -> Option<String> {
    let client = prep.version.logging.as_ref()?.client.as_ref()?;
    let path = prep.log_config.as_ref()?;

    Some(client.argument.replace("${path}", &path.display().to_string()))
}

fn preset_flags(preset: &str, java: u32) -> Vec<String> {
    let flags: Vec<&str> = match preset {
        "performance" => G1_FLAGS.to_vec(),
        "zgc" if java >= 21 && java < 24 => vec!["-XX:+UseZGC", "-XX:+ZGenerational"],
        "zgc" if java >= 17 => vec!["-XX:+UseZGC"],
        "zgc" => G1_FLAGS.to_vec(),
        _ => Vec::new(),
    };

    flags.into_iter().map(String::from).collect()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::instance::InstanceDraft;
    use crate::paths::Paths;

    fn draft(name: &str, game_version: &str, memory_mb: Option<u32>) -> InstanceDraft {
        InstanceDraft {
            name: name.to_string(),
            game_version: game_version.to_string(),
            loader: Loader::Vanilla,
            loader_version: None,
            fps_boost: false,
            memory_mb,
            jvm_args: String::new(),
            scene: None,
        }
    }

    #[tokio::test]
    async fn edits_during_an_install_are_kept() {
        let root = std::env::temp_dir().join(format!("kiln-test-edits-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let l = Launcher { paths: Paths { root: root.clone() }, ..Launcher::new() };
        let quiet: ProgressFn = Arc::new(|_| {});

        let mut inst = instance::create(&l.paths, draft("Old", "1.21.1", None)).await.unwrap();
        instance::update(&l.paths, &inst.id, draft("New", "1.21.1", Some(4096))).await.unwrap();
        let id = prepare_instance(&l, &mut inst, &quiet).await.unwrap();
        mark_installed(&l, &mut inst, &id).await.unwrap();
        let now = instance::get(&l.paths, &inst.id).await.unwrap();
        assert_eq!((now.name.as_str(), now.memory_mb), ("New", Some(4096)));
        assert_eq!(now.installed.as_deref(), Some("1.21.1"));

        instance::update(&l.paths, &inst.id, draft("New", "1.20.1", Some(4096))).await.unwrap();
        mark_installed(&l, &mut inst, &id).await.unwrap();
        let now = instance::get(&l.paths, &inst.id).await.unwrap();
        assert_eq!(now.game_version, "1.20.1");
        assert_eq!(now.installed, None);

        let _ = std::fs::remove_dir_all(&root);
    }
}
