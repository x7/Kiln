use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::Result;
use kiln_core::Launcher;
use kiln_core::account::{self, Account};
use kiln_core::instance::Instance;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;

use crate::backend::{self, Msg};
use crate::{feed, microsoft, pixel, raster};

const AGENT: &[u8] = include_bytes!("../assets/kiln-agent.jar");
const ASM: &[u8] = include_bytes!("../assets/asm.jar");
const MAX_LINE: u64 = 512;

pub struct Bridge {
    pub jvm: Vec<String>,
    _stop: oneshot::Sender<()>,
}

fn fnv(bytes: &[u8]) -> u32 {
    bytes.iter().fold(2166136261u32, |h, b| (h ^ *b as u32).wrapping_mul(16777619))
}

async fn unpack(dir: &Path, name: &str, bytes: &[u8]) -> Result<PathBuf> {
    let path = dir.join(format!("{name}-{:08x}.jar", fnv(bytes)));
    let same = tokio::fs::metadata(&path).await.is_ok_and(|m| m.len() == bytes.len() as u64);
    if !same {
        kiln_core::store::write_atomic(&path, bytes).await?;
    }

    Ok(path)
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n").replace('\r', "")
}

fn hex(px: impl Iterator<Item = [u8; 4]>) -> String {
    px.map(|[r, g, b, a]| format!("{a:02x}{r:02x}{g:02x}{b:02x}")).collect()
}

fn head(l: &Launcher, a: &Account) -> String {
    let face = pixel::face_of(&kiln_core::msa::skin_path(l, &a.uuid), a);

    hex(face.pixels.iter().map(|c| c.to_srgba_unmultiplied()))
}

fn icon(bytes: Option<&Vec<u8>>) -> String {
    bytes.map(|b| b.iter().map(|x| format!("{x:02x}")).collect()).unwrap_or_default()
}

fn record(l: &Launcher, a: &Account) -> String {
    format!("{}\t{}\t{}\t{}", a.id, a.name, a.kind, head(l, a))
}

fn props(l: &Launcher, inst: &Instance, current: &Account, accounts: &[Account], asm: &Path, port: u16, secret: &str) -> String {
    let mut lines = vec![
        format!("asm={}", esc(&asm.display().to_string())),
        format!("version={}", esc(&inst.game_version)),
        format!("instance={}", esc(&inst.name)),
        format!("loader={}", inst.loader.label()),
        format!("name={}", esc(&current.name)),
        format!("port={port}"),
        format!("secret={secret}"),
        format!("current={}", esc(&current.id)),
        format!("msa={}", microsoft::available() as u8),
        format!("accounts={}", accounts.len()),
    ];
    for (idx, a) in accounts.iter().enumerate() {
        lines.push(format!("account.{idx}={}", esc(&record(l, a))));
    }

    lines.join("\n") + "\n"
}

pub async fn attach(l: &Arc<Launcher>, inst: &Instance, version_id: &str, current: &Account) -> Result<Option<Bridge>> {
    let syms = kiln_core::mappings::symbols(l, &inst.game_version, inst.loader, version_id).await?;
    if !syms.contains(".render=") {
        return Ok(None);
    }

    let dir = l.paths.root.join("agent");
    tokio::fs::create_dir_all(&dir).await?;
    let jar = unpack(&dir, "kiln-agent", AGENT).await?;
    let asm = unpack(&dir, "asm", ASM).await?;

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    let secret: String = (0..32).map(|_| fastrand::alphanumeric()).collect();
    let accounts = account::load(&l.paths).await;
    let file = l.paths.instance_dir(&inst.id).join("kiln-agent.properties");
    let text = props(l, inst, current, &accounts, &asm, port, &secret) + &syms;
    kiln_core::store::write_atomic(&file, text.as_bytes()).await?;

    let (stop, stopped) = oneshot::channel();
    tokio::spawn(serve(l.clone(), listener, secret, inst.id.clone(), stopped));
    let jvm = vec![format!("-javaagent:{}={}", jar.display(), file.display())];

    Ok(Some(Bridge { jvm, _stop: stop }))
}

async fn serve(l: Arc<Launcher>, listener: TcpListener, secret: String, id: String, mut stopped: oneshot::Receiver<()>) {
    loop {
        let conn = tokio::select! {
            c = listener.accept() => c,
            _ = &mut stopped => return,
        };
        let stream = match conn {
            Ok((stream, _)) => stream,
            Err(_) => continue,
        };

        tokio::spawn(answer(l.clone(), stream, secret.clone(), id.clone()));
    }
}

async fn answer(l: Arc<Launcher>, stream: TcpStream, secret: String, id: String) {
    let (read, mut write) = stream.into_split();
    let mut line = String::new();
    if BufReader::new(read.take(MAX_LINE)).read_line(&mut line).await.is_err() {
        return;
    }

    let reply = match request(&l, line.trim(), &secret, &id).await {
        Ok(r) => r,
        Err(e) => format!("err\t{}", esc(&format!("{e:#}"))),
    };
    let _ = write.write_all(format!("{reply}\n").as_bytes()).await;
}

async fn servers(l: &Launcher, inst: &str) -> String {
    let list = kiln_core::content::servers(&l.paths, inst).await;
    let cells: Vec<String> = list.iter().flat_map(|s| [esc(&s.name), esc(&s.ip), icon(s.icon.as_ref())]).collect();

    format!("ok\t{}", cells.join("\t"))
}

const MAX_SCENE_W: u32 = 2560;
const SCENE_TTL: Duration = Duration::from_secs(3);

static WANT: Mutex<Option<(String, [u32; 2], Instant)>> = Mutex::new(None);

fn scene_size(rest: &str) -> [u32; 2] {
    let mut p = rest.split(' ').map(|v| v.parse::<u32>().unwrap_or(1).max(1));
    let (w, h) = (p.next().unwrap_or(1), p.next().unwrap_or(1));
    let k = (MAX_SCENE_W as f32 / w as f32).min(1.0);

    [((w as f32 * k) as u32).max(1), ((h as f32 * k) as u32).max(1)]
}

fn want_scene(inst: &str, rest: &str) -> String {
    let size = scene_size(rest);
    *WANT.lock().unwrap() = Some((inst.to_string(), size, Instant::now()));
    crate::backend::ctx().request_repaint();

    format!("ok\t{}", feed::path_for(inst, size).display())
}

pub fn wanted_scene() -> Option<(String, [u32; 2])> {
    let want = WANT.lock().unwrap().clone()?;

    (want.2.elapsed() < SCENE_TTL).then_some((want.0, want.1))
}

fn draw(verb: &str, rest: &str) -> Option<String> {
    let mut p = rest.split(' ');
    let made = match verb {
        "icon" => Some(raster::icon(p.next()?, p.next()?.parse().ok()?)),
        "logo" => raster::logo(p.next()?.parse().ok()?),
        _ => return None,
    };

    Some(made.map(|r| r.encode()).unwrap_or_else(|| "err\tcan't draw that".to_string()))
}

async fn accounts(l: &Launcher) -> String {
    let list = account::load(&l.paths).await;

    std::iter::once("ok".to_string()).chain(list.iter().map(|a| record(l, a))).collect::<Vec<_>>().join("\t")
}

async fn add_offline(l: &Launcher, name: &str) -> Result<String> {
    let acc = account::offline(name)?;
    account::upsert(&l.paths, acc.clone()).await?;
    backend::send(Msg::Job(Box::new(|app| app.refresh())));

    Ok(format!("ok\t{}", record(l, &acc)))
}

fn sign_in() -> Result<String> {
    anyhow::ensure!(microsoft::available(), "Microsoft sign-in isn't set up in this build of Kiln");
    backend::send(Msg::Job(Box::new(|app| {
        let ctx = backend::ctx();
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        microsoft::open(app);
    })));

    Ok("ok".to_string())
}

async fn request(l: &Launcher, line: &str, secret: &str, inst: &str) -> Result<String> {
    let mut parts = line.splitn(3, ' ');
    if parts.next() != Some(secret) {
        anyhow::bail!("bad secret");
    }

    let (verb, id) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
    if verb == "servers" {
        return Ok(servers(l, inst).await);
    }

    if let Some(reply) = draw(verb, id) {
        return Ok(reply);
    }

    if verb == "scene" {
        return Ok(want_scene(inst, id));
    }

    match verb {
        "accounts" => return Ok(accounts(l).await),
        "add" => return add_offline(l, id).await,
        "signin" => return sign_in(),
        _ => {}
    }

    if verb != "token" {
        anyhow::bail!("unknown request");
    }

    let acc = account::load(&l.paths).await.into_iter().find(|a| a.id == id);
    let acc = acc.ok_or_else(|| anyhow::anyhow!("That account was removed from Kiln"))?;
    let acc = kiln_core::msa::ensure_fresh(l, acc).await?;
    let token = match acc.token.is_empty() {
        true => "0".to_string(),
        false => acc.token.clone(),
    };

    Ok(format!("ok\t{}\t{}\t{}\t{}", acc.name, acc.uuid, token, acc.kind))
}
