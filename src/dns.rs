//! Encrypted DNS for the pages: the servers to pick from, and WebView2's own setting for it.

use serde_json::{Value, json};
use std::path::Path;
use std::time::{Duration, Instant};

pub const CHOICES: &[(&str, &str)] = &[
    ("auto", "Same as Windows"),
    ("cloudflare", "Cloudflare"),
    ("quad9", "Quad9"),
    ("google", "Google"),
    ("adguard", "AdGuard"),
    ("opendns", "OpenDNS"),
    ("custom", "My own server"),
];

/// How long a start may wait for the last run's browser to let go of its files.
pub const START_WAIT: Duration = Duration::from_secs(3);

const KEY: &str = "dns_over_https";

/// The server's address, or None to leave it to Windows. A custom address that is not a plain
/// https one counts as none: in secure mode a bad server means no page opens at all.
pub fn server(choice: &str, own: &str) -> Option<String> {
    let url = match choice {
        "cloudflare" => "https://cloudflare-dns.com/dns-query",
        "quad9" => "https://dns.quad9.net/dns-query",
        "google" => "https://dns.google/dns-query",
        "adguard" => "https://dns.adguard-dns.com/dns-query",
        "opendns" => "https://doh.opendns.com/dns-query",
        "custom" => own.trim(),
        _ => return None,
    };
    usable(url).then(|| url.to_string())
}

pub fn usable(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else { return false };
    let host = rest.split(['/', '?', '{']).next().unwrap_or("");
    !host.is_empty() && url.len() <= 300 && !url.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// WebView2 reads this from "Local State" when its browser process starts, so it is written before
/// that. The same file holds the key to the saved passwords: one that cannot be read or parsed is
/// left alone, and so is one a running browser still has.
pub fn write(root: &Path, server: Option<&str>, wait: Duration) -> bool {
    let file = root.join("Local State");
    let Some(old) = read(&file) else { return false };
    if same(&old, server) {
        return true;
    }
    let end = Instant::now() + wait;
    while root.join("lockfile").exists() {
        if Instant::now() >= end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    // Read again: a browser that just closed writes its last state on the way out.
    let Some(mut all) = read(&file) else { return false };
    let Some(map) = all.as_object_mut() else { return false };
    match server {
        Some(url) => map.insert(KEY.into(), json!({"mode": "secure", "templates": url})),
        None => map.remove(KEY),
    };
    let tmp = root.join("Local State.lumen");
    std::fs::create_dir_all(root).is_ok() && std::fs::write(&tmp, all.to_string()).is_ok() && std::fs::rename(&tmp, &file).is_ok()
}

fn read(file: &Path) -> Option<Value> {
    match std::fs::read(file) {
        Ok(b) => serde_json::from_slice::<Value>(&b).ok().filter(Value::is_object),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(json!({})),
        Err(_) => None,
    }
}

fn same(all: &Value, server: Option<&str>) -> bool {
    let now = &all[KEY];
    match server {
        Some(url) => now["mode"] == "secure" && now["templates"] == url,
        None => now["mode"] != "secure",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("lumen-dns-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).expect("temp folder");
        d
    }

    fn state(d: &Path) -> Value {
        read(&d.join("Local State")).expect("json")
    }

    #[test]
    fn every_choice_but_two_has_a_server() {
        for (k, _) in CHOICES {
            assert_eq!(server(k, "").is_some(), !matches!(*k, "auto" | "custom"), "{k}");
        }
        assert_eq!(server("custom", " https://dns.example/q{?dns} ").as_deref(), Some("https://dns.example/q{?dns}"));
        for bad in ["", "dns.example", "http://dns.example/q", "https://", "https:///q", "https://a b/q"] {
            assert_eq!(server("custom", bad), None, "{bad}");
        }
    }

    #[test]
    fn the_rest_of_local_state_is_kept() {
        let d = folder("keep");
        std::fs::write(d.join("Local State"), r#"{"os_crypt":{"encrypted_key":"abc"},"n":13412345678901234}"#).expect("write");
        assert!(write(&d, Some("https://dns.example/q"), Duration::ZERO));
        let v = state(&d);
        assert_eq!(v["os_crypt"]["encrypted_key"], "abc");
        assert_eq!(v["n"], 13412345678901234u64);
        assert_eq!(v[KEY], json!({"mode": "secure", "templates": "https://dns.example/q"}));
        assert!(write(&d, None, Duration::ZERO));
        assert!(state(&d).get(KEY).is_none());
        assert_eq!(state(&d)["os_crypt"]["encrypted_key"], "abc");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_file_it_cannot_read_is_left_alone() {
        let d = folder("broken");
        std::fs::write(d.join("Local State"), "{half").expect("write");
        assert!(!write(&d, Some("https://dns.example/q"), Duration::ZERO));
        assert_eq!(std::fs::read_to_string(d.join("Local State")).expect("read"), "{half");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_running_browser_keeps_its_file() {
        let d = folder("busy");
        std::fs::write(d.join("lockfile"), "").expect("write");
        assert!(!write(&d, Some("https://dns.example/q"), Duration::ZERO));
        assert!(!d.join("Local State").exists());
        assert!(write(&d, None, Duration::ZERO), "nothing to change is not a failure");
        let _ = std::fs::remove_dir_all(d);
    }
}
