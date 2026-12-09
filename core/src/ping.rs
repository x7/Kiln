use std::net::IpAddr;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use hickory_resolver::Resolver;
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

#[derive(Clone, Debug)]
pub struct Status {
    pub online: u32,
    pub max: u32,
    pub motd: String,
    pub latency_ms: u32,
}

fn varint(mut v: u32, out: &mut Vec<u8>) {
    loop {
        let byte = (v & 0x7f) as u8;
        v >>= 7;
        if v == 0 {
            out.push(byte);
            return;
        }

        out.push(byte | 0x80);
    }
}

fn packet(id: u8, body: &[u8]) -> Vec<u8> {
    let mut inner = vec![id];
    inner.extend_from_slice(body);
    let mut out = Vec::new();
    varint(inner.len() as u32, &mut out);
    out.extend(inner);

    out
}

async fn read_varint(s: &mut TcpStream) -> Result<u32> {
    let mut ret = 0u32;
    for i in 0..5 {
        let b = s.read_u8().await?;
        ret |= ((b & 0x7f) as u32) << (7 * i);
        if b & 0x80 == 0 {
            return Ok(ret);
        }
    }

    bail!("varint too long")
}

fn split_addr(addr: &str) -> (String, u16) {
    match addr.rsplit_once(':') {
        Some((h, p)) if p.parse::<u16>().is_ok() && !h.contains(':') => (h.to_string(), p.parse().unwrap_or(25565)),
        _ => (addr.to_string(), 25565),
    }
}

async fn srv_target(host: &str) -> Option<(String, u16)> {
    let resolver = Resolver::builder_tokio().ok()?.build();
    let records = resolver.srv_lookup(format!("_minecraft._tcp.{host}")).await.ok()?;
    let best = records.iter().min_by_key(|r| r.priority())?;
    let target = best.target().to_utf8().trim_end_matches('.').to_string();

    Some((target, best.port()))
}

async fn connect_target(host: &str, port: u16) -> (String, u16) {
    if port != 25565 || host.parse::<IpAddr>().is_ok() {
        return (host.to_string(), port);
    }

    srv_target(host).await.unwrap_or_else(|| (host.to_string(), port))
}

fn flatten(v: &Value, out: &mut String) {
    match v {
        Value::String(s) => out.push_str(s),
        Value::Array(items) => items.iter().for_each(|i| flatten(i, out)),
        Value::Object(o) => {
            flatten(o.get("text").unwrap_or(&Value::Null), out);
            flatten(o.get("extra").unwrap_or(&Value::Null), out);
        }
        _ => {}
    }
}

fn strip_codes(s: &str) -> String {
    let mut ret = String::new();
    let mut skip = false;
    for c in s.chars() {
        if skip {
            skip = false;
            continue;
        }

        if c == '§' {
            skip = true;
            continue;
        }

        ret.push(c);
    }

    ret.split_whitespace().collect::<Vec<_>>().join(" ")
}

async fn query(addr: &str) -> Result<Status> {
    let (host, port) = split_addr(addr);
    let (target, target_port) = connect_target(&host, port).await;
    let started = Instant::now();
    let mut s = TcpStream::connect((target.as_str(), target_port)).await.context("server offline")?;
    let latency_ms = started.elapsed().as_millis() as u32;

    let mut hs = Vec::new();
    varint(767, &mut hs);
    varint(host.len() as u32, &mut hs);
    hs.extend_from_slice(host.as_bytes());
    hs.extend_from_slice(&port.to_be_bytes());
    varint(1, &mut hs);
    s.write_all(&packet(0, &hs)).await?;
    s.write_all(&packet(0, &[])).await?;

    read_varint(&mut s).await?;
    read_varint(&mut s).await?;
    let len = read_varint(&mut s).await? as usize;
    if len > 1 << 21 {
        bail!("status too large");
    }

    let mut buf = vec![0u8; len];
    s.read_exact(&mut buf).await?;
    let json: Value = serde_json::from_slice(&buf)?;

    let mut motd = String::new();
    flatten(&json["description"], &mut motd);

    Ok(Status {
        online: json["players"]["online"].as_u64().unwrap_or(0) as u32,
        max: json["players"]["max"].as_u64().unwrap_or(0) as u32,
        motd: strip_codes(&motd),
        latency_ms,
    })
}

pub async fn ping(addr: &str) -> Result<Status> {
    tokio::time::timeout(Duration::from_secs(4), query(addr)).await.context("server didn't answer")?
}
