use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use futures::{StreamExt, stream};
use serde::de::DeserializeOwned;
use sha1::{Digest, Sha1};

use crate::store::write_atomic;
use crate::{Progress, ProgressFn};

const PARALLEL: usize = 24;
const RETRIES: usize = 3;
const STALL: Duration = if cfg!(test) { Duration::from_secs(1) } else { Duration::from_secs(30) };
const UPLOAD_LIMIT: Duration = Duration::from_secs(300);

#[derive(Clone, Debug)]
pub struct Download {
    pub url: String,
    pub path: PathBuf,
    pub sha1: Option<String>,
    pub size: Option<u64>,
    pub executable: bool,
}

impl Download {
    pub fn new(url: impl Into<String>, path: PathBuf) -> Self {
        Self {
            url: url.into(),
            path,
            sha1: None,
            size: None,
            executable: false,
        }
    }

    pub fn sha1(mut self, sha1: Option<String>) -> Self {
        self.sha1 = sha1;
        self
    }

    pub fn size(mut self, size: Option<u64>) -> Self {
        self.size = size;
        self
    }

    pub fn executable(mut self, executable: bool) -> Self {
        self.executable = executable;
        self
    }
}

struct Counter<'a> {
    done: AtomicU64,
    stalled: AtomicBool,
    total: u64,
    step: u64,
    stage: &'a str,
    progress: &'a ProgressFn,
}

impl Counter<'_> {
    fn tick(&self) {
        let n = self.done.fetch_add(1, Ordering::Relaxed) + 1;
        if n % self.step == 0 || n == self.total {
            (self.progress)(Progress::new(self.stage, n, self.total));
        }
    }
}

#[derive(Clone)]
pub struct Http {
    client: reqwest::Client,
    uploads: reqwest::Client,
}

impl Http {
    pub fn new() -> Self {
        let builder = || {
            reqwest::Client::builder()
                .user_agent(format!("kiln-launcher/{}", crate::VERSION))
                .connect_timeout(Duration::from_secs(15))
        };
        let client = builder().read_timeout(STALL).build().expect("failed to build http client");
        let uploads = builder().timeout(UPLOAD_LIMIT).build().expect("failed to build http client");

        Self { client, uploads }
    }

    pub fn client(&self) -> &reqwest::Client {
        &self.client
    }

    pub fn uploads(&self) -> &reqwest::Client {
        &self.uploads
    }

    pub async fn json<T: DeserializeOwned>(&self, url: &str) -> Result<T> {
        let res = self.client.get(url).send().await?.error_for_status()?;

        res.json()
            .await
            .with_context(|| format!("bad json from {url}"))
    }

    pub async fn bytes(&self, url: &str) -> Result<Vec<u8>> {
        let res = self.client.get(url).send().await?.error_for_status()?;

        Ok(res.bytes().await?.to_vec())
    }

    pub async fn fetch(&self, dl: &Download) -> Result<()> {
        if is_present(dl).await {
            return Ok(());
        }

        if dl.url.is_empty() {
            bail!("{} is missing and has no download", dl.path.display());
        }

        let mut last = anyhow!("no attempts made");
        for _ in 0..RETRIES {
            match self.try_fetch(dl).await {
                Ok(()) => return Ok(()),
                Err(e) => last = e,
            }
        }

        Err(last).with_context(|| format!("download failed: {}", dl.url))
    }

    async fn try_fetch(&self, dl: &Download) -> Result<()> {
        let buf = self.bytes(&dl.url).await?;
        if let Some(expected) = &dl.sha1 {
            check_hash(&buf, expected)?;
        }

        write_atomic(&dl.path, &buf).await?;
        if dl.executable {
            mark_executable(&dl.path).await?;
        }

        Ok(())
    }

    pub async fn fetch_all(&self, list: Vec<Download>, stage: &str, progress: &ProgressFn) -> Result<()> {
        let list = dedupe(list);
        let total = list.len() as u64;
        let counter = Counter {
            done: AtomicU64::new(0),
            stalled: AtomicBool::new(false),
            total,
            step: (total / 150).max(1),
            stage,
            progress,
        };
        progress(Progress::new(stage, 0, total));

        let futs: Vec<_> = list.iter().map(|dl| self.fetch_counted(dl, &counter)).collect();
        let results: Vec<Result<()>> = stream::iter(futs)
            .buffer_unordered(PARALLEL)
            .collect()
            .await;

        results.into_iter().collect()
    }

    async fn fetch_counted(&self, dl: &Download, counter: &Counter<'_>) -> Result<()> {
        if counter.stalled.load(Ordering::Relaxed) {
            return Ok(());
        }

        let res = self.fetch(dl).await;
        if res.as_ref().is_err_and(timed_out) {
            counter.stalled.store(true, Ordering::Relaxed);
        }
        counter.tick();

        res
    }
}

impl Default for Http {
    fn default() -> Self {
        Self::new()
    }
}

fn timed_out(e: &anyhow::Error) -> bool {
    e.chain().filter_map(|e| e.downcast_ref::<reqwest::Error>()).any(|e| e.is_timeout())
}

fn dedupe(list: Vec<Download>) -> Vec<Download> {
    let mut seen = HashSet::new();

    list.into_iter()
        .filter(|dl| seen.insert(dl.path.clone()))
        .collect()
}

fn check_hash(buf: &[u8], expected: &str) -> Result<()> {
    let got = hex::encode(Sha1::digest(buf));
    if !got.eq_ignore_ascii_case(expected) {
        bail!("hash mismatch (expected {expected}, got {got})");
    }

    Ok(())
}

async fn is_present(dl: &Download) -> bool {
    let meta = match tokio::fs::metadata(&dl.path).await {
        Ok(m) => m,
        Err(_) => return false,
    };

    match dl.size {
        Some(size) => meta.len() == size,
        None => meta.len() > 0,
    }
}

#[cfg(unix)]
async fn mark_executable(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;

    let perms = std::fs::Permissions::from_mode(0o755);
    tokio::fs::set_permissions(path, perms).await?;

    Ok(())
}

#[cfg(not(unix))]
async fn mark_executable(_path: &Path) -> Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::sync::Arc;
    use std::sync::atomic::AtomicUsize;

    use super::*;

    fn host(serve: fn(usize, &mut std::net::TcpStream)) -> (String, Arc<AtomicUsize>) {
        let host = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = host.local_addr().unwrap();
        let hits = Arc::new(AtomicUsize::new(0));
        let count = hits.clone();
        std::thread::spawn(move || {
            for mut s in host.incoming().flatten() {
                let n = count.fetch_add(1, Ordering::Relaxed);
                std::thread::spawn(move || {
                    let _ = s.read(&mut [0; 4096]);
                    let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 8\r\nConnection: close\r\n\r\n");
                    serve(n, &mut s);
                });
            }
        });

        (format!("http://{addr}"), hits)
    }

    fn stall(s: &mut std::net::TcpStream) {
        let _ = s.write_all(b"half");
        std::thread::sleep(Duration::from_secs(60));
    }

    async fn download(name: &str, url: &str, count: usize) -> (Result<()>, usize) {
        let dir = std::env::temp_dir().join(format!("kiln-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let list = (0..count).map(|n| Download::new(url, dir.join(n.to_string())).size(Some(8))).collect();
        let quiet: ProgressFn = Arc::new(|_| {});
        let res = tokio::time::timeout(Duration::from_secs(20), Http::new().fetch_all(list, "Libraries", &quiet)).await;
        let saved = std::fs::read_dir(&dir).map(|d| d.count()).unwrap_or(0);
        let _ = std::fs::remove_dir_all(&dir);

        (res.expect("still waiting on a stalled download"), saved)
    }

    #[tokio::test]
    async fn stalled_download_is_retried() {
        let (url, hits) = host(|n, s| match n {
            0 => stall(s),
            _ => s.write_all(b"complete").unwrap(),
        });

        let (res, saved) = download("stall-once", &url, 1).await;
        res.unwrap();
        assert_eq!((saved, hits.load(Ordering::Relaxed)), (1, 2));
    }

    #[tokio::test]
    async fn dead_connection_fails_the_install() {
        let (url, hits) = host(|_, s| stall(s));

        let (res, saved) = download("stall-all", &url, 500).await;
        assert!(timed_out(&res.unwrap_err()));
        assert_eq!(saved, 0);
        assert!(hits.load(Ordering::Relaxed) <= PARALLEL * RETRIES * 2);
    }

    #[tokio::test]
    async fn slow_download_is_left_alone() {
        let (url, hits) = host(|_, s| {
            for b in b"complete" {
                std::thread::sleep(Duration::from_millis(300));
                let _ = s.write_all(&[*b]);
            }
        });

        let (res, saved) = download("slow", &url, 1).await;
        res.unwrap();
        assert_eq!((saved, hits.load(Ordering::Relaxed)), (1, 1));
    }
}
