//! Is there a newer Lumen: one question to GitHub a day, and the setup file when the person asks for it.

use std::{
    fs,
    io::{Read, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const LATEST: &str = "https://api.github.com/repos/MrEmoji27/lumen/releases/latest";
const FILES: &str = "https://github.com/MrEmoji27/lumen/releases/download/";
pub const PAGE: &str = "https://github.com/MrEmoji27/lumen/releases/latest";
const FILE: &str = "update.json";
const EVERY: u64 = 24 * 60 * 60;
const RETRY: u64 = 60 * 60;
const MAX_ANSWER: u64 = 1 << 20;
const MAX_SETUP: u64 = 64 << 20;
const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Release {
    pub version: String,
    pub url: String,
    pub sha256: String,
    pub size: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Known {
    pub checked_at: u64,
    pub latest: Option<Release>,
    pub hidden: String,
    #[serde(skip)]
    pub tried_at: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Step {
    #[default]
    Idle,
    Asking,
    NoAnswer,
    Getting(u8),
    Failed(&'static str),
}

#[derive(Clone, Debug)]
pub enum News {
    Latest(Option<Release>),
    Got(u8),
    Ready(PathBuf),
    Failed(&'static str),
}

#[derive(Clone, Debug, Default)]
pub struct View {
    pub newer: Option<Release>,
    pub hidden: bool,
    pub step: Step,
    pub checked: Option<(String, String)>,
    pub can_install: bool,
}

impl Known {
    pub fn load() -> Known {
        fs::read_to_string(crate::store::data_dir().join(FILE)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    pub fn save(&self) {
        let Ok(text) = serde_json::to_string_pretty(self) else { return };
        let path = crate::store::data_dir().join(FILE);
        let tmp = path.with_extension("tmp");
        if fs::write(&tmp, text).is_ok() {
            let _ = fs::rename(&tmp, &path);
        }
    }

    pub fn due(&self, now: u64) -> bool {
        let past = |at: u64, wait: u64| now < at || now - at >= wait;
        past(self.checked_at, EVERY) && past(self.tried_at, RETRY)
    }

    pub fn newer(&self) -> Option<&Release> {
        self.latest.as_ref().filter(|r| is_newer(&r.version, env!("LUMEN_VERSION")))
    }
}

fn numbers(version: &str) -> Option<Vec<u32>> {
    let n: Option<Vec<u32>> = version.split('.').map(|p| p.parse().ok().filter(|_| p.bytes().all(|b| b.is_ascii_digit()))).collect();
    n.filter(|n| (2..=4).contains(&n.len()))
}

fn is_newer(version: &str, than: &str) -> bool {
    let (Some(mut a), Some(mut b)) = (numbers(version), numbers(than)) else { return false };
    a.resize(4, 0);
    b.resize(4, 0);
    a > b
}

// Debug builds only: "http://127.0.0.1:8000" stands in for GitHub.
fn test_host() -> Option<String> {
    if cfg!(debug_assertions) { std::env::var("LUMEN_TEST_UPDATE").ok().filter(|h| h.starts_with("http://127.0.0.1:")) } else { None }
}

pub fn may_ask() -> bool {
    !crate::headless() || test_host().is_some()
}

fn agent(limit: Duration) -> ureq::Agent {
    ureq::Agent::new_with_config(
        ureq::config::Config::builder().timeout_global(Some(limit)).https_only(test_host().is_none()).build(),
    )
}

pub fn ask() -> Option<Release> {
    let host = test_host();
    let url = host.as_ref().map_or(LATEST.to_string(), |h| format!("{h}/latest"));
    let mut reply = agent(Duration::from_secs(20)).get(&url).header("Accept", "application/vnd.github+json").call().ok()?;
    let body = reply.body_mut().with_config().limit(MAX_ANSWER).read_to_string().ok()?;
    parse(&body, &host.map_or(FILES.to_string(), |h| format!("{h}/")))
}

// The address is built here, from the version: nothing in the answer says where the file comes from.
fn parse(body: &str, files: &str) -> Option<Release> {
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    let version = v["tag_name"].as_str()?.strip_prefix('v')?.to_string();
    numbers(&version)?;
    let name = format!("lumen-{version}-setup.exe");
    let file = v["assets"].as_array()?.iter().find(|a| a["name"] == name.as_str())?;
    let sha256 = file["digest"].as_str()?.strip_prefix("sha256:")?.to_ascii_lowercase();
    let size = file["size"].as_u64()?;
    if sha256.len() != 64 || !sha256.bytes().all(|b| b.is_ascii_hexdigit()) || size == 0 || size > MAX_SETUP {
        return None;
    }
    Some(Release { url: format!("{files}v{version}/{name}"), version, sha256, size })
}

fn dir() -> PathBuf {
    crate::store::data_dir().join("updates")
}

pub fn sweep() {
    let _ = fs::remove_dir_all(dir());
}

pub fn fetch(r: &Release, stop: &AtomicBool, mut told: impl FnMut(u8)) -> Result<PathBuf, &'static str> {
    const DISK: &str = "The file could not be written";
    const NET: &str = "The download broke off";
    numbers(&r.version).ok_or(NET)?;
    fs::create_dir_all(dir()).map_err(|_| DISK)?;
    let to = dir().join(format!("lumen-{}-setup.exe", r.version));
    if whole(&to, &r.sha256) {
        return Ok(to);
    }
    let part = to.with_extension("part");
    let reply = agent(Duration::from_secs(900)).get(&r.url).call().map_err(|_| NET)?;
    let mut body = reply.into_body().into_with_config().limit(MAX_SETUP).reader();
    let mut out = fs::File::create(&part).map_err(|_| DISK)?;
    let mut sha = Sha256::new();
    let mut buf = vec![0u8; 128 << 10];
    let (mut got, mut said) = (0u64, 0u8);
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err("Stopped");
        }
        let n = body.read(&mut buf).map_err(|_| NET)?;
        if n == 0 {
            break;
        }
        sha.update(&buf[..n]);
        out.write_all(&buf[..n]).map_err(|_| DISK)?;
        got += n as u64;
        let pct = (got * 100 / r.size.max(1)).min(100) as u8;
        if pct >= said + 5 {
            said = pct;
            told(pct);
        }
    }
    drop(out);
    let sum: String = sha.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if sum != r.sha256 {
        let _ = fs::remove_file(&part);
        return Err("The file was not the one GitHub named, so it was thrown away");
    }
    fs::rename(&part, &to).map_err(|_| DISK)?;
    Ok(to)
}

fn whole(file: &Path, sha256: &str) -> bool {
    crate::aria::sha_of_file(file).as_deref() == Some(sha256)
}

fn home() -> Option<PathBuf> {
    std::env::current_exe().ok()?.parent().map(Path::to_path_buf)
}

// The uninstaller lies next to lumen.exe only when the setup file put it there.
pub fn can_install() -> bool {
    static YES: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *YES.get_or_init(|| home().is_some_and(|d| d.join("unins000.exe").exists()))
}

pub fn run_setup(setup: &Path, sha256: &str, job: Option<&crate::monitor::Job>) -> bool {
    let Some(home) = home().filter(|_| whole(setup, sha256)) else { return false };
    let quiet = if crate::headless() { "/VERYSILENT" } else { "/SILENT" };
    let start = |flags: u32| {
        Command::new(setup)
            .args([quiet, "/SUPPRESSMSGBOXES", "/NORESTART", "/reopen=1"])
            .arg(format!("/waitpid={}", std::process::id()))
            .arg(format!("/DIR={}", home.display()))
            .creation_flags(flags)
            .spawn()
            .is_ok()
    };
    let Some(job) = job else { return start(0) };
    job.let_out(true);
    if start(CREATE_BREAKAWAY_FROM_JOB) {
        return true;
    }
    job.let_out(false);
    start(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(tag: &str, name: &str, digest: &str) -> String {
        serde_json::json!({"tag_name": tag, "assets": [
            {"name": "lumen-0.9.0-win64.zip", "size": 5, "digest": "sha256:00"},
            {"name": name, "size": 7_701_957u64, "digest": digest, "browser_download_url": "https://evil.example/x.exe"},
        ]})
        .to_string()
    }

    #[test]
    fn newer_goes_by_number_not_by_letter() {
        assert!(is_newer("0.8.10", "0.8.9"));
        assert!(is_newer("0.9.0", "0.8.12"));
        assert!(is_newer("1.0", "0.9.9.9"));
        assert!(is_newer("0.6.7.8", "0.6.7"));
        for (a, b) in [("0.8.3", "0.8.3"), ("0.8.2", "0.8.3"), ("0.8", "0.8.0"), ("0.9.0-beta", "0.8.3"), ("", "0.8.3"), ("9", "0.8.3"), ("+1.0.0", "0.8.3")] {
            assert!(!is_newer(a, b), "{a} is not newer than {b}");
        }
    }

    #[test]
    fn the_answer_names_the_setup_file_and_never_the_address() {
        let sha = "AB".repeat(32);
        let r = parse(&answer("v0.9.0", "lumen-0.9.0-setup.exe", &format!("sha256:{sha}")), FILES).unwrap();
        assert_eq!(r.version, "0.9.0");
        assert_eq!(r.url, "https://github.com/MrEmoji27/lumen/releases/download/v0.9.0/lumen-0.9.0-setup.exe");
        assert_eq!(r.sha256, "ab".repeat(32));
        assert_eq!(r.size, 7_701_957);
    }

    #[test]
    fn an_answer_that_is_not_right_is_no_answer() {
        let good = format!("sha256:{}", "ab".repeat(32));
        assert!(parse(&answer("v0.9.0", "lumen-0.8.9-setup.exe", &good), FILES).is_none());
        assert!(parse(&answer("v../../x", "lumen-../../x-setup.exe", &good), FILES).is_none());
        assert!(parse(&answer("v0.9.0", "lumen-0.9.0-setup.exe", "sha256:ab"), FILES).is_none());
        assert!(parse(&answer("v0.9.0", "lumen-0.9.0-setup.exe", ""), FILES).is_none());
        assert!(parse("{}", FILES).is_none());
        assert!(parse("<html>", FILES).is_none());
    }

    #[test]
    #[ignore = "asks the real GitHub and downloads the newest setup file"]
    fn the_real_release_arrives_whole() {
        let r = ask().expect("GitHub answered");
        let mut last = 0;
        let file = fetch(&r, &AtomicBool::new(false), |p| last = p).expect("the setup file came");
        assert!(whole(&file, &r.sha256) && last == 100);
        assert_eq!(fs::metadata(&file).unwrap().len(), r.size);
        assert_eq!(fetch(&r, &AtomicBool::new(true), |_| {}), Ok(file));
        sweep();
        assert_eq!(fetch(&r, &AtomicBool::new(true), |_| {}), Err("Stopped"));
        sweep();
        println!("{} {}", r.version, r.url);
    }

    #[test]
    fn it_asks_once_a_day_and_once_an_hour_when_nobody_answered() {
        let now = 2_000_000_000;
        let k = |checked_at, tried_at| Known { checked_at, tried_at, ..Default::default() };
        assert!(k(0, 0).due(now));
        assert!(!k(now - 60, 0).due(now));
        assert!(!k(0, now - 60).due(now));
        assert!(k(now - EVERY, now - RETRY).due(now));
        assert!(k(now + 90_000, 0).due(now));
    }
}
