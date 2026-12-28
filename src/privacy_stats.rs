//! What Lumen blocked, and what that saved.

use std::{
    collections::BTreeMap,
    fs,
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

const KEEP_DAYS: i64 = 365;
const MAX_SITES: usize = 30;
const MAX_DOMAINS: usize = 500;
const PER_REQUEST_MS: u64 = 5;
const FLUSH_AFTER: Duration = Duration::from_secs(60);
const FILE: &str = "privacy_stats.json";
const VERSION: u32 = 1;

const KINDS: [&str; 6] = ["script", "image", "xhr", "media", "font", "other"];
const SEED_AVG: [f64; 6] = [80_000.0, 120_000.0, 30_000.0, 1_500_000.0, 40_000.0, 40_000.0];
const SEED_SPEED: f64 = 4.0 * 1024.0 * 1024.0;
const EMA: f64 = 0.1;
const MIN_SPEED_BYTES: u64 = 64 * 1024;
const MIN_SPEED_SECS: f64 = 0.2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cat {
    Ads,
    Trackers,
    Other,
}

#[derive(Clone, Copy, Debug)]
pub struct Who {
    pub tab: u64,
    pub private: bool,
    pub agent: bool,
}

impl Who {
    pub fn new(tab: u64, private: bool, agent: bool) -> Self {
        Who { tab, private, agent }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Counts {
    #[serde(skip_serializing_if = "is_zero")]
    pub ads: u64,
    #[serde(skip_serializing_if = "is_zero")]
    pub trackers: u64,
    #[serde(skip_serializing_if = "is_zero")]
    pub other: u64,
    #[serde(skip_serializing_if = "is_zero")]
    pub cosmetic: u64,
    #[serde(skip_serializing_if = "is_zero")]
    pub cookies: u64,
    #[serde(skip_serializing_if = "is_zero")]
    pub removeparam: u64,
    #[serde(skip_serializing_if = "is_zero")]
    pub scriptlets: u64,
    #[serde(skip_serializing_if = "is_zero")]
    pub sponsor: u64,
    #[serde(skip_serializing_if = "is_zero")]
    pub popups: u64,
    #[serde(skip_serializing_if = "is_zero")]
    pub redirects: u64,
    #[serde(skip_serializing_if = "is_zero")]
    pub webrtc: u64,
    #[serde(skip_serializing_if = "is_zero")]
    pub signals: u64,
    #[serde(skip_serializing_if = "is_zero")]
    pub wrong_password: u64,
    #[serde(skip_serializing_if = "is_zero")]
    pub malicious: u64,
    #[serde(skip_serializing_if = "is_zero")]
    pub danger: u64,
    #[serde(skip_serializing_if = "is_zero")]
    pub https_up: u64,
    #[serde(skip_serializing_if = "is_zero")]
    pub bytes: u64,
    #[serde(skip_serializing_if = "is_zero")]
    pub ms: u64,
}

fn is_zero(v: &u64) -> bool {
    *v == 0
}

impl Counts {
    pub fn blocked(&self) -> u64 {
        self.ads + self.trackers + self.other
    }

    fn add(&mut self, o: &Counts) {
        self.ads += o.ads;
        self.trackers += o.trackers;
        self.other += o.other;
        self.cosmetic += o.cosmetic;
        self.cookies += o.cookies;
        self.removeparam += o.removeparam;
        self.scriptlets += o.scriptlets;
        self.sponsor += o.sponsor;
        self.popups += o.popups;
        self.redirects += o.redirects;
        self.webrtc += o.webrtc;
        self.signals += o.signals;
        self.wrong_password += o.wrong_password;
        self.malicious += o.malicious;
        self.danger += o.danger;
        self.https_up += o.https_up;
        self.bytes += o.bytes;
        self.ms += o.ms;
    }
}

#[derive(Clone, Debug)]
pub struct Bar {
    pub day: String,
    pub blocked: u64,
    #[allow(dead_code)]
    pub bytes: u64,
}

#[derive(Clone, Debug)]
pub struct SiteRow {
    pub host: String,
    pub counts: Counts,
    pub share: f32,
    pub last: String,
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    #[allow(dead_code)]
    pub today: Counts,
    #[allow(dead_code)]
    pub week: Counts,
    #[allow(dead_code)]
    pub month: Counts,
    pub all: Counts,
    pub agent: Counts,
    pub range: String,
    pub totals: Counts,
    pub prev: Counts,
    pub bars: Vec<Bar>,
    pub sites: Vec<SiteRow>,
    pub domains: Vec<(String, u64)>,
    pub site: Option<SiteRow>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
struct Day {
    counts: Counts,
    sites: BTreeMap<String, Counts>,
}

impl Default for Day {
    fn default() -> Self {
        Day { counts: Counts::default(), sites: BTreeMap::new() }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
struct File {
    v: u32,
    days: BTreeMap<String, Day>,
    domains: BTreeMap<String, u64>,
    agent: Counts,
    avg: [f64; KINDS.len()],
    speed: f64,
}

impl Default for File {
    fn default() -> Self {
        File { v: VERSION, days: BTreeMap::new(), domains: BTreeMap::new(), agent: Counts::default(), avg: SEED_AVG, speed: 0.0 }
    }
}

struct Stats {
    file: File,
    dir: PathBuf,
    dirty: bool,
    last_save: Instant,
    tab: BTreeMap<u64, u64>,
}

impl Stats {
    fn open(dir: PathBuf) -> Stats {
        let mut file = fs::read_to_string(dir.join(FILE))
            .ok()
            .and_then(|text| serde_json::from_str::<File>(&text).ok())
            .filter(|f| f.v == VERSION)
            .unwrap_or_default();
        prune(&mut file);
        Stats { file, dir, dirty: false, last_save: Instant::now(), tab: BTreeMap::new() }
    }

    fn save(&mut self) {
        if !self.dirty {
            return;
        }
        let Ok(text) = serde_json::to_string(&self.file) else {
            return;
        };
        let tmp = self.dir.join(format!("{FILE}.tmp"));
        if fs::write(&tmp, text).is_err() {
            return;
        }
        if fs::rename(&tmp, self.dir.join(FILE)).is_ok() {
            self.dirty = false;
            self.last_save = Instant::now();
        }
    }

    fn flush_if_due(&mut self) {
        if self.dirty && self.last_save.elapsed() >= FLUSH_AFTER {
            self.save();
        }
    }

    fn put(&mut self, day: &str, site: &str, who: Who, chip: bool, edit: impl Fn(&mut Counts)) {
        self.dirty = true;
        if chip {
            *self.tab.entry(who.tab).or_insert(0) += 1;
            if self.tab.len() > 4096 {
                self.tab.clear();
            }
        }
        if who.agent {
            edit(&mut self.file.agent);
            return;
        }
        let d = self.file.days.entry(day.to_string()).or_default();
        edit(&mut d.counts);
        if !who.private && !site.is_empty() && !crate::forget::host(site) {
            edit(&mut d.sites.entry(site.to_string()).or_default());
            evict(&mut d.sites, MAX_SITES, |c| c.blocked());
        }
    }

    fn block(&mut self, day: &str, site: &str, domain: &str, cat: Cat, kind: &str, who: Who) {
        let (bytes, ms) = self.estimate(kind);
        let domain = if who.private || who.agent || crate::forget::host(site) { "" } else { domain };
        self.put(day, site, who, true, |c| {
            match cat {
                Cat::Ads => c.ads += 1,
                Cat::Trackers => c.trackers += 1,
                Cat::Other => c.other += 1,
            }
            c.bytes += bytes;
            c.ms += ms;
        });
        if !domain.is_empty() {
            *self.file.domains.entry(domain.to_string()).or_default() += 1;
            evict(&mut self.file.domains, MAX_DOMAINS, |n| *n);
            self.dirty = true;
        }
    }

    fn malicious(&mut self, day: &str, site: &str, domain: &str, who: Who) {
        let domain = if who.private || who.agent || crate::forget::host(site) { "" } else { domain };
        self.put(day, site, who, true, |c| c.malicious += 1);
        if !domain.is_empty() {
            *self.file.domains.entry(domain.to_string()).or_default() += 1;
            evict(&mut self.file.domains, MAX_DOMAINS, |n| *n);
            self.dirty = true;
        }
    }

    fn estimate(&self, kind: &str) -> (u64, u64) {
        let speed = if self.file.speed > 0.0 { self.file.speed } else { SEED_SPEED };
        let bytes = self.file.avg[kind_index(kind)].round().max(1.0) as u64;
        let ms = (bytes as f64 / speed * 1000.0).round() as u64 + PER_REQUEST_MS;
        (bytes, ms)
    }

    fn note(&mut self, kind: &str, bytes: u64) {
        if bytes == 0 {
            return;
        }
        let i = kind_index(kind);
        let avg = &mut self.file.avg[i];
        *avg = if *avg <= 0.0 { bytes as f64 } else { *avg * (1.0 - EMA) + bytes as f64 * EMA };
        self.dirty = true;
    }

    fn nav_sample(&mut self, bytes: u64, secs: f64) {
        if bytes < MIN_SPEED_BYTES || secs < MIN_SPEED_SECS {
            return;
        }
        let now = (bytes as f64 / secs).clamp(100_000.0, 100_000_000.0);
        let before = if self.file.speed > 0.0 { self.file.speed } else { now };
        self.file.speed = before * 0.7 + now * 0.3;
        self.dirty = true;
    }

    fn snapshot(&self, range: &str, site: Option<&str>) -> Snapshot {
        let today = local_date(now_secs());
        let today_n = day_of(&today).unwrap_or(0);
        let in_range = |d: i64| match range {
            "today" => d == today_n,
            "7" => d > today_n - 7,
            "30" => d > today_n - 30,
            _ => true,
        };
        let mut totals = Counts::default();
        let mut sites: BTreeMap<String, (Counts, String)> = BTreeMap::new();
        let mut detail: Option<Counts> = None;
        let mut last = String::new();
        for (day, d) in &self.file.days {
            let Some(n) = day_of(day) else { continue };
            if !in_range(n) {
                continue;
            }
            totals.add(&d.counts);
            for (host, c) in &d.sites {
                let e = sites.entry(host.clone()).or_insert_with(|| (Counts::default(), String::new()));
                e.0.add(c);
                if day > &e.1 {
                    e.1 = day.clone();
                }
                if site == Some(host.as_str()) {
                    detail.get_or_insert_with(Counts::default).add(c);
                    if day > &last {
                        last = day.clone();
                    }
                }
            }
        }
        let mut rows: Vec<SiteRow> = sites
            .into_iter()
            .map(|(host, (counts, last))| SiteRow { share: 0.0, host, counts, last })
            .collect();
        rows.sort_by(|a, b| b.counts.blocked().cmp(&a.counts.blocked()).then_with(|| a.host.cmp(&b.host)));
        let blocked_total = totals.blocked().max(1);
        for r in rows.iter_mut().take(10) {
            r.share = r.counts.blocked() as f32 / blocked_total as f32;
        }
        rows.truncate(10);
        let mut domains: Vec<(String, u64)> = self.file.domains.iter().map(|(k, v)| (k.clone(), *v)).collect();
        domains.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        domains.truncate(10);
        let site = match (site, detail) {
            (Some(host), Some(counts)) => Some(SiteRow {
                share: counts.blocked() as f32 / blocked_total as f32,
                host: host.to_string(),
                counts,
                last,
            }),
            _ => None,
        };
        let prev = match range {
            "today" => self.sum(|d| d == today_n - 1),
            "7" => self.sum(|d| d > today_n - 14 && d <= today_n - 7),
            "30" => self.sum(|d| d > today_n - 60 && d <= today_n - 30),
            _ => Counts::default(),
        };
        Snapshot { today: self.sum(|d| d == today_n), week: self.sum(|d| d > today_n - 7), month: self.sum(|d| d > today_n - 30), all: self.sum(|_| true), agent: self.file.agent, range: range.to_string(), totals, prev, bars: bars(&self.file, today_n, range), sites: rows, domains, site }
    }

    fn sum(&self, take: impl Fn(i64) -> bool) -> Counts {
        let mut out = Counts::default();
        for (day, d) in &self.file.days {
            if day_of(day).is_some_and(|n| take(n)) {
                out.add(&d.counts);
            }
        }
        out
    }
}

fn bars(file: &File, today_n: i64, range: &str) -> Vec<Bar> {
    let span = match range {
        "today" => 1,
        "7" => 7,
        "30" => 30,
        _ => 366,
    };
    let n = span.clamp(7, 30);
    let mut out = Vec::with_capacity(n as usize);
    for i in (0..n).rev() {
        let key = day_name(today_n - i);
        let (blocked, bytes) = match file.days.get(&key) {
            Some(d) => (d.counts.blocked(), d.counts.bytes),
            None => (0, 0),
        };
        out.push(Bar { day: key, blocked, bytes });
    }
    out
}

fn evict<V>(map: &mut BTreeMap<String, V>, cap: usize, key: impl Fn(&V) -> u64) {
    while map.len() > cap {
        let Some(low) = map.iter().min_by_key(|(_, v)| key(v)).map(|(k, _)| k.clone()) else { break };
        map.remove(&low);
    }
}

fn prune(file: &mut File) {
    let today = day_of(&local_date(now_secs())).unwrap_or(0);
    file.days.retain(|day, _| day_of(day).is_some_and(|n| today - n < KEEP_DAYS));
}

fn kind_index(kind: &str) -> usize {
    match kind {
        "script" => 0,
        "image" => 1,
        "xmlhttprequest" | "fetch" | "xhr" => 2,
        "media" => 3,
        "font" => 4,
        _ => 5,
    }
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn local_date(secs: u64) -> String {
    use windows::Win32::{
        Foundation::{FILETIME, SYSTEMTIME},
        System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime},
    };
    let ft100 = (secs + 11_644_473_600) * 10_000_000;
    let ft = FILETIME { dwLowDateTime: ft100 as u32, dwHighDateTime: (ft100 >> 32) as u32 };
    let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        let _ = FileTimeToSystemTime(&ft, &mut utc);
        let _ = SystemTimeToTzSpecificLocalTime(None, &utc, &mut local);
    }
    format!("{:04}-{:02}-{:02}", local.wYear, local.wMonth, local.wDay)
}

fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u32;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe as i64 * 365 + (yoe / 4) as i64 - (yoe / 100) as i64 + doy as i64;
    era as i64 * 146_097 + doe - 719_468
}

fn day_name(z: i64) -> String {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{:02}-{:02}", y + if m <= 2 { 1 } else { 0 }, m, d)
}

fn day_of(name: &str) -> Option<i64> {
    let (y, rest) = name.split_once('-')?;
    let (m, d) = rest.split_once('-')?;
    let (y, m, d): (i32, u32, u32) = (y.parse().ok()?, m.parse().ok()?, d.parse().ok()?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    Some(days_from_civil(y, m, d))
}

pub fn host(url: &str) -> String {
    crate::journal::host_only(url)
}

pub fn registrable(host: &str) -> String {
    const SECOND_LEVEL: &[&str] = &[
        "co.uk", "org.uk", "ac.uk", "gov.uk", "com.au", "net.au", "org.au", "co.jp", "ne.jp", "or.jp", "com.br", "com.cn", "com.tw", "co.in", "co.nz", "co.za", "com.mx", "com.ar", "com.tr", "com.sg", "com.hk", "com.my", "com.cn",
    ];
    let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() || host.parse::<std::net::Ipv4Addr>().is_ok() {
        return host;
    }
    let labels: Vec<&str> = host.split('.').collect();
    if labels.len() <= 2 {
        return host;
    }
    let tail2 = format!("{}.{}", labels[labels.len() - 2], labels[labels.len() - 1]);
    if SECOND_LEVEL.contains(&tail2.as_str()) && labels.len() >= 3 {
        return format!("{}.{}", labels[labels.len() - 3], tail2);
    }
    tail2
}

static STATE: Mutex<Option<Stats>> = Mutex::new(None);
static ENABLED: AtomicBool = AtomicBool::new(false);

fn with(work: impl FnOnce(&mut Stats)) {
    if !ENABLED.load(Ordering::Relaxed) {
        return;
    }
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(stats) = guard.as_mut() {
        work(stats);
    }
}

pub fn set_enabled(on: bool) {
    if on {
        let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
        if guard.is_none() {
            *guard = Some(Stats::open(crate::store::data_dir()));
        }
        ENABLED.store(true, Ordering::Relaxed);
        return;
    }
    with(|stats| stats.save());
    ENABLED.store(false, Ordering::Relaxed);
}

pub fn flush_if_due() {
    with(|stats| stats.flush_if_due());
}

pub fn flush() {
    with(|stats| stats.save());
}

pub fn blocked(site: &str, domain: &str, cat: Cat, kind: &str, who: Who) {
    let day = local_date(now_secs());
    with(|s| s.block(&day, site, domain, cat, kind, who));
}

pub fn hides(site: &str, n: u64, who: Who) {
    if n == 0 {
        return;
    }
    let day = local_date(now_secs());
    with(|s| s.put(&day, site, who, true, |c| c.cosmetic += n));
}

pub fn cookie_hides(site: &str, n: u64, who: Who) {
    if n == 0 {
        return;
    }
    let day = local_date(now_secs());
    with(|s| s.put(&day, site, who, false, |c| c.cookies += n));
}

pub fn removeparam(site: &str, who: Who) {
    let day = local_date(now_secs());
    with(|s| s.put(&day, site, who, false, |c| c.removeparam += 1));
}

pub fn scriptlet(site: &str, who: Who) {
    let day = local_date(now_secs());
    with(|s| s.put(&day, site, who, false, |c| c.scriptlets += 1));
}

pub fn sponsor(site: &str, n: u64, who: Who) {
    if n == 0 {
        return;
    }
    let day = local_date(now_secs());
    with(|s| s.put(&day, site, who, false, |c| c.sponsor += n));
}

pub fn popup(site: &str, who: Who) {
    let day = local_date(now_secs());
    with(|s| s.put(&day, site, who, true, |c| c.popups += 1));
}

pub fn redirect(site: &str, who: Who) {
    let day = local_date(now_secs());
    with(|s| s.put(&day, site, who, true, |c| c.redirects += 1));
}

pub fn rtc(site: &str, who: Who) {
    let day = local_date(now_secs());
    with(|s| s.put(&day, site, who, false, |c| c.webrtc += 1));
}

pub fn signal(site: &str, who: Who) {
    let day = local_date(now_secs());
    with(|s| s.put(&day, site, who, false, |c| c.signals += 1));
}

pub fn wrong_password() {
    let day = local_date(now_secs());
    with(|s| s.put(&day, "", Who::new(0, false, false), false, |c| c.wrong_password += 1));
}

pub fn danger(site: &str, who: Who) {
    let day = local_date(now_secs());
    with(|s| s.put(&day, site, who, false, |c| c.danger += 1));
}

pub fn malicious_block(site: &str, domain: &str, who: Who) {
    let day = local_date(now_secs());
    with(|s| s.malicious(&day, site, domain, who));
}

pub fn https_upgrade(site: &str, who: Who) {
    let day = local_date(now_secs());
    with(|s| s.put(&day, site, who, false, |c| c.https_up += 1));
}

pub fn note_response(kind: &str, bytes: u64) {
    with(|s| s.note(kind, bytes));
}

pub fn nav_sample(bytes: u64, secs: f64) {
    with(|s| s.nav_sample(bytes, secs));
}

pub fn nav_start(tab: u64) {
    with(|s| {
        s.tab.insert(tab, 0);
        if s.tab.len() > 4096 {
            s.tab.clear();
        }
    });
}

pub fn tab_blocked(tab: u64) -> u64 {
    if !ENABLED.load(Ordering::Relaxed) {
        return 0;
    }
    STATE.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|s| s.tab.get(&tab)).copied().unwrap_or(0)
}

pub fn snapshot(range: &str, site: Option<&str>) -> Snapshot {
    if !ENABLED.load(Ordering::Relaxed) {
        return Snapshot { range: range.to_string(), ..Default::default() };
    }
    STATE.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|s| s.snapshot(range, site)).unwrap_or_default()
}

pub fn today() -> Counts {
    let day = local_date(now_secs());
    let mut now = Counts::default();
    with(|s| {
        if let Some(d) = s.file.days.get(&day) {
            now = d.counts;
        }
    });
    now
}

pub fn forget_site(site: &str) {
    with(|s| {
        s.file.days.values_mut().for_each(|d| d.sites.retain(|h, _| !crate::forget::of(site, h)));
        s.file.domains.retain(|h, _| !crate::forget::of(site, h));
        s.dirty = true;
        s.save();
    });
}

pub fn reset() {
    with(|s| {
        s.file.days.clear();
        s.file.domains.clear();
        s.file.agent = Counts::default();
        s.tab.clear();
        s.dirty = true;
        s.save();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lumen-stats-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn day(n: i64) -> String {
        day_name(n)
    }

    #[test]
    fn counts_go_where_the_tab_allows_them() {
        let mut s = Stats::open(tmp("who"));
        let d = day(20_000);
        let me = Who::new(1, false, false);
        let secret = Who::new(2, true, false);
        let agent = Who::new(3, false, true);
        s.block(&d, "news.example", "doubleclick.net", Cat::Ads, "script", me);
        s.block(&d, "secret.example", "evil.example", Cat::Trackers, "image", secret);
        s.block(&d, "agent.example", "ads.example", Cat::Ads, "script", agent);
        s.put(&d, "news.example", me, true, |c| c.cosmetic += 4);
        s.put(&d, "agent.example", agent, false, |c| c.cosmetic += 9);

        let day_file = &s.file.days[&d];
        assert_eq!(day_file.counts.blocked(), 2, "the private tab counts in the totals");
        assert_eq!(day_file.counts.ads, 1);
        assert_eq!(day_file.counts.trackers, 1);
        assert_eq!(day_file.counts.cosmetic, 4, "private cosmetic hides land in the totals too");
        assert!(day_file.sites.contains_key("news.example"));
        assert!(!day_file.sites.contains_key("secret.example"), "a private tab leaves no site");
        assert!(!day_file.sites.contains_key("agent.example"), "an agent tab leaves no site either");
        assert_eq!(s.file.agent.ads, 1, "agent tabs have their own bucket");
        assert_eq!(s.file.agent.cosmetic, 9);
        assert_eq!(s.file.agent.blocked(), 1, "and nothing of theirs leaks into the days");
        assert_eq!(s.file.domains.get("doubleclick.net"), Some(&1));
        assert!(!s.file.domains.contains_key("evil.example"));
        assert!(!s.file.domains.contains_key("ads.example"));
        assert_eq!(s.tab[&1], 2);
        assert_eq!(s.tab[&2], 1);
        assert_eq!(s.tab[&3], 1);
    }

    #[test]
    fn the_day_rolls_over_underneath_the_counts() {
        let mut s = Stats::open(tmp("roll"));
        let before = day(20_000);
        let after = day(20_001);
        s.block(&before, "news.example", "a.example", Cat::Ads, "script", Who::new(1, false, false));
        s.block(&after, "news.example", "a.example", Cat::Ads, "script", Who::new(1, false, false));
        assert_eq!(s.file.days.len(), 2, "a new day is a new line, not a running total");
        assert_eq!(s.file.days[&before].counts.blocked(), 1);
        assert_eq!(s.file.days[&after].counts.blocked(), 1);
        assert_eq!(s.file.days[&after].sites["news.example"].ads, 1);
        let today = local_date(now_secs());
        let today_n = day_of(&today).unwrap();
        let bars = bars(&s.file, today_n, "today");
        assert_eq!(bars.len(), 7, "one day is not a chart, so a week is drawn");
        assert_eq!(bars.last().unwrap().day, today);
        assert!(bars.iter().all(|b| b.day <= today));
        let day_after = day_name(today_n + 1);
        assert_eq!(day_of(&day_after), Some(today_n + 1));
        assert_eq!(day_name(today_n), today, "the chart's names are the same dates it finds");
    }

    #[test]
    fn the_estimate_is_averages_over_speed_plus_a_fixed_cost() {
        let mut s = Stats::open(tmp("estimate"));
        s.file.avg[kind_index("script")] = 100_000.0;
        s.file.speed = 1_000_000.0;
        let (bytes, ms) = s.estimate("script");
        assert_eq!(bytes, 100_000);
        assert_eq!(ms, 100 + PER_REQUEST_MS, "100 KB over 1 MB/s is 100 ms, plus 5");
        assert!(s.estimate("websocket").0 > 0);

        s.note("script", 200_000);
        assert_eq!(s.file.avg[kind_index("script")], 100_000.0 * 0.9 + 200_000.0 * 0.1);
        s.note("script", 0);
        assert_eq!(s.file.avg[kind_index("script")], 100_000.0 * 0.9 + 200_000.0 * 0.1, "a response with no size teaches nothing");

        s.nav_sample(4 * 1024 * 1024, 1.0);
        assert!((s.file.speed - (1_000_000.0 * 0.7 + 4_194_304.0 * 0.3)).abs() < 1.0, "moved 30% towards the new sample: {}", s.file.speed);
        let seen = s.file.speed;
        s.nav_sample(1024, 0.01);
        assert_eq!(s.file.speed, seen, "too small and too quick to say anything");
        let mut fresh = Stats::open(tmp("estimate2"));
        fresh.file.avg[kind_index("image")] = 50_000.0;
        let (bytes, ms) = fresh.estimate("image");
        assert_eq!(bytes, 50_000);
        assert_eq!(ms, (50_000.0 / SEED_SPEED * 1000.0).round() as u64 + PER_REQUEST_MS);
    }

    #[test]
    fn old_days_go_and_the_new_one_stays() {
        let dir = tmp("prune");
        let today = day_of(&local_date(now_secs())).unwrap();
        let mut file = File::default();
        for ago in [0, 1, 364, 365, 400] {
            file.days.insert(day_name(today - ago), Day { counts: Counts { ads: 1, ..Default::default() }, sites: BTreeMap::new() });
        }
        fs::write(dir.join(FILE), serde_json::to_string(&file).unwrap()).unwrap();

        prune(&mut file);
        assert!(!file.days.contains_key(&day_name(today - 365)), "365 days back is out");
        assert!(!file.days.contains_key(&day_name(today - 400)));
        assert!(file.days.contains_key(&day_name(today - 364)), "364 days back is still in");
        assert!(file.days.contains_key(&day_name(today)));
        assert_eq!(file.days.len(), 3);

        let s = Stats::open(dir);
        assert_eq!(s.file.days.len(), 3, "the old days went on the way in");
    }

    #[test]
    fn the_file_round_trips_and_stays_small() {
        let dir = tmp("round");
        let mut s = Stats::open(dir.clone());
        let site = |n: usize| format!("site{n}.example");
        let dom = |n: usize| format!("track{n}.example");
        let today_n = day_of(&local_date(now_secs())).unwrap();
        let heavy = day_name(today_n);
        for n in 0..30 {
            for k in 0..8 {
                s.block(&heavy, &site(n), &dom(k * 10 + n % 10), Cat::Ads, "script", Who::new(1, false, false));
            }
            s.put(&heavy, &site(n), Who::new(1, false, false), true, |c| c.cosmetic += 5);
        }
        for ago in 1..365u64 {
            let d = day_name(today_n - ago as i64);
            for n in 0..12 {
                s.block(&d, &site(n), &dom(n), Cat::Trackers, "image", Who::new(1, false, false));
            }
        }
        s.dirty = true;
        s.save();
        let bytes = fs::metadata(dir.join(FILE)).unwrap().len();
        assert!(bytes < 1_000_000, "a year of counting is {bytes} bytes, wanted under 1 MB");
        let one_day = serde_json::to_string(&s.file.days[&heavy]).unwrap().len();
        assert!(one_day < 6 * 1024, "a heavy day is {one_day} bytes, wanted a few KB");

        let r = Stats::open(dir.clone());
        let want = s.file.days.values().fold(Counts::default(), |mut a, d| {
            a.add(&d.counts);
            a
        });
        let got = r.file.days.values().fold(Counts::default(), |mut a, d| {
            a.add(&d.counts);
            a
        });
        assert_eq!(want, got, "the round trip lost nothing");
        assert_eq!(r.file.days[&heavy].sites.len(), MAX_SITES, "the cap held on the heavy day");
        assert!(s.file.domains.len() <= MAX_DOMAINS);
        fs::write(dir.join(FILE), "not json at all").unwrap();
        let junk = Stats::open(dir);
        assert!(junk.file.days.is_empty(), "junk starts empty instead of failing");
    }

    #[test]
    fn the_chip_counts_a_page_and_starts_over() {
        let mut s = Stats::open(tmp("chip"));
        s.put(&day(20_000), "news.example", Who::new(7, false, false), true, |c| c.ads += 1);
        s.put(&day(20_000), "news.example", Who::new(7, false, false), true, |c| c.cosmetic += 3);
        s.put(&day(20_000), "elsewhere.example", Who::new(8, false, false), false, |c| c.removeparam += 1);
        assert_eq!(s.tab[&7], 2, "the chip counts blocks on this page");
        assert_eq!(s.tab.get(&8).copied().unwrap_or(0), 0, "a tracking parameter is not an element on the page");
        s.put(&day(20_000), "x.example", Who::new(7, false, false), true, |c| c.ads += 1);
        s.tab.insert(7, 0);
        assert_eq!(s.tab[&7], 0, "the next page starts at zero");
    }

    #[test]
    fn hosts_become_the_company_that_runs_them() {
        assert_eq!(registrable("log.a.doubleclick.net"), "doubleclick.net");
        assert_eq!(registrable("doubleclick.net"), "doubleclick.net");
        assert_eq!(registrable("ads.pubmatic.co.uk"), "pubmatic.co.uk");
        assert_eq!(registrable("sub.example.co.uk"), "example.co.uk", "a second-level ending keeps three labels");
        assert_eq!(registrable("127.0.0.1"), "127.0.0.1");
        assert_eq!(registrable("localhost"), "localhost");
        assert_eq!(registrable(""), "");
        assert_eq!(host("https://en.wikipedia.org/wiki/A?x=1"), "en.wikipedia.org");
    }

    #[test]
    fn a_snapshot_sums_the_ranges_and_picks_the_site() {
        let mut s = Stats::open(tmp("snap"));
        let today = local_date(now_secs());
        let today_n = day_of(&today).unwrap();
        let yday = day_name(today_n - 1);
        let old = day_name(today_n - 10);
        s.block(&today, "news.example", "a.example", Cat::Ads, "script", Who::new(1, false, false));
        s.block(&yday, "news.example", "b.example", Cat::Trackers, "image", Who::new(1, false, false));
        s.block(&old, "other.example", "c.example", Cat::Ads, "script", Who::new(1, false, false));
        s.put(&today, "news.example", Who::new(1, false, false), false, |c| c.cosmetic += 7);
        s.file.agent.ads = 3;
        s.file.speed = 1.0;

        let snap = s.snapshot("7", Some("news.example"));
        assert_eq!(snap.today.blocked(), 1);
        assert_eq!(snap.week.blocked(), 2, "yesterday is in the last 7 days, ten days ago is not");
        assert_eq!(snap.month.blocked(), 3);
        assert_eq!(snap.all.blocked(), 3);
        assert_eq!(snap.agent.ads, 3, "the agent bucket rides along, separate");
        assert_eq!(snap.totals.blocked(), 2, "the selected range's own totals");
        assert_eq!(snap.bars.len(), 7);
        assert_eq!(snap.bars.last().unwrap().blocked, 1);
        assert_eq!(snap.sites.len(), 1, "news.example is in the last 7 days, other.example is not");
        assert_eq!(snap.sites[0].host, "news.example");
        assert!((snap.sites[0].share - 1.0).abs() < 0.01, "it is the only site of the range");
        assert_eq!(s.snapshot("all", None).sites.len(), 2, "a month back both are there");
        let detail = snap.site.expect("the clicked site is answered");
        assert_eq!(detail.counts.blocked(), 2, "both of its days added up");
        assert_eq!(detail.counts.cosmetic, 7);
        assert_eq!(detail.last, today, "last seen today");
        assert!(s.snapshot("7", Some("gone.example")).site.is_none());
        assert_eq!(snap.domains[0].0, "a.example");
    }

    #[test]
    fn the_new_counters_go_where_the_tab_allows_them() {
        let mut s = Stats::open(tmp("new"));
        let d = day(20_000);
        let me = Who::new(1, false, false);
        let secret = Who::new(2, true, false);
        let agent = Who::new(3, false, true);
        s.put(&d, "news.example", me, true, |c| c.popups += 1);
        s.put(&d, "news.example", me, true, |c| c.redirects += 1);
        s.put(&d, "news.example", me, false, |c| c.webrtc += 2);
        s.put(&d, "news.example", me, false, |c| c.signals += 3);
        s.put(&d, "news.example", me, false, |c| c.wrong_password += 1);
        s.put(&d, "evil.example", secret, false, |c| c.danger += 1);
        s.put(&d, "agent.example", agent, false, |c| c.https_up += 4);
        s.malicious(&d, "news.example", "bad.example", me);
        s.malicious(&d, "secret.example", "evil.example", secret);
        s.malicious(&d, "agent.example", "bad.example", agent);

        let day_file = &s.file.days[&d];
        assert_eq!(day_file.counts.popups, 1);
        assert_eq!(day_file.counts.redirects, 1);
        assert_eq!(day_file.counts.webrtc, 2);
        assert_eq!(day_file.counts.signals, 3);
        assert_eq!(day_file.counts.wrong_password, 1);
        assert_eq!(day_file.counts.danger, 1, "a private tab's warning counts in the totals");
        assert_eq!(day_file.counts.malicious, 2, "the private one counts in the totals too");
        assert_eq!(s.file.agent.https_up, 4);
        assert_eq!(s.file.agent.malicious, 1);
        assert_eq!(day_file.counts.https_up, 0, "the agent never touched the day's https_up");
        assert_eq!(day_file.counts.malicious, 2, "only the two non-agent ones landed on the day");
        assert_eq!(day_file.sites["news.example"].popups, 1);
        assert_eq!(day_file.sites["news.example"].redirects, 1);
        assert_eq!(day_file.sites["news.example"].malicious, 1);
        assert!(!day_file.sites.contains_key("evil.example"));
        assert!(!day_file.sites.contains_key("agent.example"));
        assert_eq!(s.file.domains.get("bad.example"), Some(&1), "only the person's hit is recorded");
        assert!(!s.file.domains.contains_key("evil.example"));
        assert_eq!(s.tab[&1], 3, "the popup, the redirect and the malicious block on this page");
        assert_eq!(s.tab[&2], 1, "the private tab's malicious block counts in its own chip");
    }

    #[test]
    fn the_prev_period_is_the_one_immediately_before() {
        let mut s = Stats::open(tmp("prev"));
        let today_n = day_of(&local_date(now_secs())).unwrap();
        let put = |s: &mut Stats, ago: i64| {
            let d = day_name(today_n - ago);
            s.block(&d, "news.example", "a.example", Cat::Ads, "script", Who::new(1, false, false));
        };
        put(&mut s, 0);
        put(&mut s, 1);
        put(&mut s, 8);
        put(&mut s, 9);
        put(&mut s, 31);
        put(&mut s, 40);

        let snap = s.snapshot("today", None);
        assert_eq!(snap.totals.blocked(), 1);
        assert_eq!(snap.prev.blocked(), 1, "yesterday is the previous day");

        let snap = s.snapshot("7", None);
        assert_eq!(snap.totals.blocked(), 2, "today and yesterday are both in the last 7");
        assert_eq!(snap.prev.blocked(), 2, "the two days in the block before the 7");

        let snap = s.snapshot("30", None);
        assert_eq!(snap.totals.blocked(), 4, "today, yesterday and the two inside 30");
        assert_eq!(snap.prev.blocked(), 2, "the two in the block before the 30");

        let snap = s.snapshot("all", None);
        assert_eq!(snap.totals.blocked(), 6);
        assert_eq!(snap.prev.blocked(), 0, "all has no previous period");
    }

    #[test]
    fn an_older_file_loads_with_the_new_fields_zero() {
        let dir = tmp("old");
        let old = r#"{"v":1,"days":{"2026-10-15":{"counts":{"ads":5,"trackers":3,"bytes":1000,"ms":50},"sites":{"a.example":{"ads":5}}}},"domains":{"x.example":5},"agent":{},"avg":[80000,120000,30000,1500000,40000,40000],"speed":0}"#;
        fs::write(dir.join(FILE), old).unwrap();
        let s = Stats::open(dir);
        let d = &s.file.days["2026-10-15"];
        assert_eq!(d.counts.ads, 5);
        assert_eq!(d.counts.trackers, 3);
        assert_eq!(d.counts.popups, 0, "new fields default to zero");
        assert_eq!(d.counts.redirects, 0);
        assert_eq!(d.counts.webrtc, 0);
        assert_eq!(d.counts.danger, 0);
        assert_eq!(d.counts.malicious, 0);
        assert_eq!(s.file.agent.https_up, 0);
    }
}
