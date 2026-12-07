use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, anyhow, bail};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use crate::Launcher;
use crate::account::{self, Account};

const AUTHORITY: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0";
const SCOPE: &str = "XboxLive.signin offline_access";
const XBL: &str = "https://user.auth.xboxlive.com/user/authenticate";
const XSTS: &str = "https://xsts.auth.xboxlive.com/xsts/authorize";
const MC_LOGIN: &str = "https://api.minecraftservices.com/authentication/login_with_xbox";
const MC_PROFILE: &str = "https://api.minecraftservices.com/minecraft/profile";
const DEVICE_GRANT: &str = "urn:ietf:params:oauth:grant-type:device_code";
const REDIRECT_PATH: &str = "/";
const BROWSER_TIMEOUT: Duration = Duration::from_secs(600);

const CLIENT_ID: &str = "97cd3694-1736-4706-b4c5-b1e5eeb9f74c";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Xbox,
    Minecraft,
    Profile,
}

#[derive(Clone, Debug, Deserialize)]
pub struct DeviceCode {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
}

#[derive(Deserialize)]
pub struct Tokens {
    access_token: String,
    #[serde(default)]
    refresh_token: String,
}

#[derive(Deserialize)]
struct XboxRes {
    #[serde(rename = "Token")]
    token: String,
    #[serde(rename = "DisplayClaims")]
    claims: Value,
}

#[derive(Deserialize)]
struct McRes {
    access_token: String,
    expires_in: u64,
}

#[derive(Deserialize)]
struct Skin {
    url: String,
    state: String,
}

#[derive(Deserialize)]
struct Profile {
    id: String,
    name: String,
    #[serde(default)]
    skins: Vec<Skin>,
}

pub fn client_id() -> Option<&'static str> {
    let id = option_env!("KILN_MSA_CLIENT_ID").unwrap_or(CLIENT_ID).trim();
    if id.is_empty() {
        return None;
    }

    Some(id)
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

const SETUP_ERRORS: &[(&str, &str)] = &[
    ("AADSTS700016", "app ID not found in Azure"),
    ("AADSTS7000218", "turn on \"Allow public client flows\" for the app in Azure"),
    ("AADSTS70002", "turn on \"Allow public client flows\" for the app in Azure"),
    ("AADSTS9002331", "the app has to allow personal Microsoft accounts"),
    ("AADSTS50020", "the app has to allow personal Microsoft accounts"),
];

fn setup_error(detail: &str) -> anyhow::Error {
    eprintln!("kiln: microsoft sign-in setup: {detail}");
    anyhow!("Microsoft sign-in isn't available right now. Try again later")
}

fn oauth_error(body: &Value) -> anyhow::Error {
    let detail = body["error_description"].as_str().unwrap_or("");
    if let Some((_, hint)) = SETUP_ERRORS.iter().find(|(code, _)| detail.contains(code)) {
        return setup_error(hint);
    }

    let msg = match body["error"].as_str().unwrap_or("") {
        "invalid_client" | "unauthorized_client" => return setup_error(detail),
        "invalid_grant" => "Your Microsoft sign-in expired. Sign in again",
        "authorization_declined" | "access_denied" => "Sign-in was declined",
        "expired_token" => "The code expired before you signed in",
        _ => detail.lines().next().unwrap_or("Microsoft sign-in failed"),
    };

    anyhow!(msg.to_string())
}

async fn post_form(l: &Launcher, url: &str, form: &[(&str, &str)]) -> Result<(bool, Value)> {
    let res = l.http.client().post(url).form(form).send().await.context("couldn't reach Microsoft")?;
    let ok = res.status().is_success();
    let body = res.json().await.unwrap_or(Value::Null);

    Ok((ok, body))
}

pub async fn device_code(l: &Launcher, client: &str) -> Result<DeviceCode> {
    let (ok, body) = post_form(l, &format!("{AUTHORITY}/devicecode"), &[("client_id", client), ("scope", SCOPE)]).await?;
    if !ok {
        return Err(oauth_error(&body));
    }

    Ok(serde_json::from_value(body)?)
}

pub async fn wait_for_user(l: &Launcher, client: &str, code: &DeviceCode, cancel: &AtomicBool) -> Result<Tokens> {
    let deadline = Instant::now() + Duration::from_secs(code.expires_in);
    let mut interval = code.interval.max(1);
    let url = format!("{AUTHORITY}/token");
    let form = [("grant_type", DEVICE_GRANT), ("client_id", client), ("device_code", code.device_code.as_str())];

    loop {
        tokio::time::sleep(Duration::from_secs(interval)).await;
        if cancel.load(Ordering::Relaxed) {
            bail!("Sign-in cancelled");
        }

        if Instant::now() > deadline {
            bail!("The code expired before you signed in");
        }

        let (ok, body) = post_form(l, &url, &form).await?;
        if ok {
            return Ok(serde_json::from_value(body)?);
        }

        match body["error"].as_str() {
            Some("authorization_pending") => {}
            Some("slow_down") => interval += 5,
            _ => return Err(oauth_error(&body)),
        }
    }
}

async fn token_request(l: &Launcher, form: &[(&str, &str)]) -> Result<Tokens> {
    let (ok, body) = post_form(l, &format!("{AUTHORITY}/token"), form).await?;
    if !ok {
        return Err(oauth_error(&body));
    }

    Ok(serde_json::from_value(body)?)
}

async fn refresh_tokens(l: &Launcher, client: &str, refresh: &str) -> Result<Tokens> {
    token_request(l, &[("grant_type", "refresh_token"), ("client_id", client), ("refresh_token", refresh), ("scope", SCOPE)]).await
}

pub struct BrowserLogin {
    pub url: String,
    redirect: String,
    verifier: String,
    state: String,
    v4: TcpListener,
    v6: Option<TcpListener>,
}

enum Callback {
    Code(String),
    Refused(Value),
    Other,
}

fn random_token() -> String {
    format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple())
}

pub async fn browser_start(client: &str) -> Result<BrowserLogin> {
    let v4 = TcpListener::bind("127.0.0.1:0").await.context("couldn't start the sign-in listener")?;
    let port = v4.local_addr()?.port();
    let v6 = TcpListener::bind(("::1", port)).await.ok();

    let redirect = format!("http://localhost:{port}");
    let verifier = random_token();
    let state = random_token();
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let params = [
        ("client_id", client),
        ("response_type", "code"),
        ("redirect_uri", redirect.as_str()),
        ("scope", SCOPE),
        ("prompt", "select_account"),
        ("state", state.as_str()),
        ("code_challenge", challenge.as_str()),
        ("code_challenge_method", "S256"),
    ];
    let url = reqwest::Url::parse_with_params(&format!("{AUTHORITY}/authorize"), &params)?.to_string();

    Ok(BrowserLogin { url, redirect, verifier, state, v4, v6 })
}

async fn accept(login: &BrowserLogin) -> std::io::Result<TcpStream> {
    let v6 = match &login.v6 {
        Some(l) => l,
        None => return login.v4.accept().await.map(|(s, _)| s),
    };

    tokio::select! {
        r = login.v4.accept() => r.map(|(s, _)| s),
        r = v6.accept() => r.map(|(s, _)| s),
    }
}

fn parse_callback(request: &str, state: &str) -> Callback {
    let path = request.split_whitespace().nth(1).unwrap_or("/");
    let url = match reqwest::Url::parse(&format!("http://localhost{path}")) {
        Ok(u) => u,
        Err(_) => return Callback::Other,
    };

    let q: HashMap<String, String> = url.query_pairs().into_owned().collect();
    if url.path() != REDIRECT_PATH || q.get("state").map(String::as_str) != Some(state) {
        return Callback::Other;
    }

    if q.contains_key("error") {
        return Callback::Refused(json!(q));
    }

    match q.get("code") {
        Some(code) => Callback::Code(code.clone()),
        None => Callback::Other,
    }
}

const PAGE: &str = r#"<!doctype html><meta charset="utf-8"><title>Kiln</title>
<style>body{margin:0;height:100vh;display:grid;place-items:center;background:#121110;color:#ebe6e1;font:15px Inter,system-ui,sans-serif}
div{text-align:center}h1{font-size:20px;font-weight:650;margin:0 0 8px}p{margin:0;color:#9b938c}</style>
<div><h1>{title}</h1><p>{body}</p></div>"#;

fn page(signed_in: bool) -> String {
    let (title, body) = match signed_in {
        true => ("You're signed in", "Go back to Kiln to finish. You can close this tab."),
        false => ("Sign-in didn't finish", "Go back to Kiln to try again."),
    };

    PAGE.replace("{title}", title).replace("{body}", body)
}

async fn read_callback(stream: &mut TcpStream, state: &str) -> Callback {
    let mut buf = vec![0u8; 8192];
    let n = match tokio::time::timeout(Duration::from_secs(5), stream.read(&mut buf)).await {
        Ok(Ok(n)) => n,
        _ => return Callback::Other,
    };

    parse_callback(&String::from_utf8_lossy(&buf[..n]), state)
}

async fn respond(stream: &mut TcpStream, signed_in: Option<bool>) {
    let (status, body) = match signed_in {
        Some(ok) => ("200 OK", page(ok)),
        None => ("404 Not Found", String::new()),
    };
    let head = format!("HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
    let _ = stream.write_all(format!("{head}{body}").as_bytes()).await;
}

async fn exchange(l: &Launcher, client: &str, login: &BrowserLogin, code: &str, mut stream: TcpStream) -> Result<Tokens> {
    let res = redeem(l, client, login, code).await;
    respond(&mut stream, Some(res.is_ok())).await;

    res
}

pub async fn browser_wait(l: &Launcher, client: &str, login: BrowserLogin, cancel: &AtomicBool) -> Result<Tokens> {
    let deadline = Instant::now() + BROWSER_TIMEOUT;
    loop {
        if cancel.load(Ordering::Relaxed) {
            bail!("Sign-in cancelled");
        }

        if Instant::now() > deadline {
            bail!("Sign-in timed out. Try again");
        }

        let mut stream = match tokio::time::timeout(Duration::from_millis(300), accept(&login)).await {
            Ok(r) => r?,
            Err(_) => continue,
        };

        match read_callback(&mut stream, &login.state).await {
            Callback::Code(code) => return exchange(l, client, &login, &code, stream).await,
            Callback::Refused(body) => {
                respond(&mut stream, Some(false)).await;
                return Err(oauth_error(&body));
            }
            Callback::Other => respond(&mut stream, None).await,
        }
    }
}

async fn redeem(l: &Launcher, client: &str, login: &BrowserLogin, code: &str) -> Result<Tokens> {
    let form = [
        ("grant_type", "authorization_code"),
        ("client_id", client),
        ("code", code),
        ("redirect_uri", login.redirect.as_str()),
        ("code_verifier", login.verifier.as_str()),
        ("scope", SCOPE),
    ];

    token_request(l, &form).await
}

async fn post_json(l: &Launcher, url: &str, body: Value) -> Result<(u16, Value)> {
    let res = l.http.client().post(url).header("Accept", "application/json").json(&body).send().await?;
    let status = res.status().as_u16();
    let body = res.json().await.unwrap_or(Value::Null);

    Ok((status, body))
}

async fn xbox(l: &Launcher, ms_token: &str) -> Result<(String, String)> {
    let body = json!({
        "Properties": { "AuthMethod": "RPS", "SiteName": "user.auth.xboxlive.com", "RpsTicket": format!("d={ms_token}") },
        "RelyingParty": "http://auth.xboxlive.com",
        "TokenType": "JWT",
    });
    let (status, res) = post_json(l, XBL, body).await.context("couldn't reach Xbox Live")?;
    if status != 200 {
        bail!("Xbox Live rejected the sign-in ({status})");
    }

    let res: XboxRes = serde_json::from_value(res)?;
    let uhs = res.claims["xui"][0]["uhs"].as_str().context("Xbox Live sent no user hash")?.to_string();

    Ok((res.token, uhs))
}

fn xsts_message(code: u64) -> &'static str {
    match code {
        2148916233 => "This Microsoft account has no Xbox profile yet. Sign in once at xbox.com, then try again",
        2148916235 => "Xbox Live isn't available in your country",
        2148916236 | 2148916237 => "This account needs adult verification on xbox.com",
        2148916238 => "This is a child account. An adult has to add it to a Microsoft family first",
        _ => "Xbox Live refused the sign-in",
    }
}

async fn xsts(l: &Launcher, xbl: &str) -> Result<String> {
    let body = json!({
        "Properties": { "SandboxId": "RETAIL", "UserTokens": [xbl] },
        "RelyingParty": "rp://api.minecraftservices.com/",
        "TokenType": "JWT",
    });
    let (status, res) = post_json(l, XSTS, body).await.context("couldn't reach Xbox Live")?;
    if status == 401 {
        bail!(xsts_message(res["XErr"].as_u64().unwrap_or(0)));
    }

    if status != 200 {
        bail!("Xbox Live refused the sign-in ({status})");
    }

    Ok(serde_json::from_value::<XboxRes>(res)?.token)
}

async fn minecraft(l: &Launcher, uhs: &str, xsts: &str) -> Result<McRes> {
    let body = json!({ "identityToken": format!("XBL3.0 x={uhs};{xsts}") });
    let (status, res) = post_json(l, MC_LOGIN, body).await.context("couldn't reach Minecraft services")?;
    if status == 403 {
        return Err(setup_error("Mojang hasn't approved the app ID for the Minecraft API yet"));
    }

    if status != 200 {
        bail!("Minecraft services refused the sign-in ({status})");
    }

    Ok(serde_json::from_value(res)?)
}

async fn profile(l: &Launcher, token: &str) -> Result<Profile> {
    let res = l.http.client().get(MC_PROFILE).bearer_auth(token).send().await.context("couldn't reach Minecraft services")?;
    if res.status().as_u16() == 404 {
        bail!("This Microsoft account doesn't own Minecraft: Java Edition");
    }

    Ok(res.error_for_status()?.json().await?)
}

pub fn skin_path(l: &Launcher, uuid: &str) -> PathBuf {
    l.paths.root.join("skins").join(format!("{uuid}.png"))
}

async fn save_skin(l: &Launcher, uuid: &str, url: &str) {
    let bytes = match l.http.bytes(url).await {
        Ok(b) => b,
        Err(_) => return,
    };

    let path = skin_path(l, uuid);
    if let Some(dir) = path.parent() {
        let _ = tokio::fs::create_dir_all(dir).await;
    }

    let _ = tokio::fs::write(path, bytes).await;
}

pub async fn link(l: &Launcher, tokens: Tokens, step: &(dyn Fn(Step) + Send + Sync)) -> Result<Account> {
    step(Step::Xbox);
    let (xbl, uhs) = xbox(l, &tokens.access_token).await?;
    let xsts = xsts(l, &xbl).await?;

    step(Step::Minecraft);
    let mc = minecraft(l, &uhs, &xsts).await?;

    step(Step::Profile);
    let p = profile(l, &mc.access_token).await?;
    let skin = p.skins.iter().find(|s| s.state == "ACTIVE").or(p.skins.first()).map(|s| s.url.clone()).unwrap_or_default();
    if !skin.is_empty() {
        save_skin(l, &p.id, &skin).await;
    }

    Ok(Account {
        id: p.id.clone(),
        name: p.name,
        uuid: p.id,
        kind: "microsoft".to_string(),
        token: mc.access_token,
        refresh: tokens.refresh_token,
        expires: now() + mc.expires_in,
        skin,
    })
}

pub async fn refresh(l: &Launcher, client: &str, acc: &Account) -> Result<Account> {
    let tokens = refresh_tokens(l, client, &acc.refresh).await?;

    link(l, tokens, &|_| {}).await
}

pub async fn ensure_fresh(l: &Launcher, acc: Account) -> Result<Account> {
    if acc.is_offline() || acc.expires > now() + 300 {
        return Ok(acc);
    }

    let client = client_id().context("Microsoft sign-in isn't available in this version of Kiln")?;
    let fresh = refresh(l, client, &acc).await.context("Couldn't refresh your Microsoft sign-in. Sign in again from Accounts")?;
    account::upsert(&l.paths, fresh.clone()).await?;

    Ok(fresh)
}
