//! Where the person stopped in a long video or recording, kept on this PC, so it can be picked up again.

use crate::speeddial::host_of;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

const KEEP: usize = 200;
/// Songs and clips start over; stories, talks and films pick up.
const LONG: f64 = 300.0;
const LONG_MUSIC: f64 = 1200.0;
/// A page always starts at zero, and says so before it can be moved.
const START: f64 = 15.0;
const REWIND: f64 = 3.0;
const SAVE_EVERY: Duration = Duration::from_secs(60);
const FILE: &str = "progress.json";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Spot {
    pub key: String,
    pub url: String,
    pub title: String,
    pub pos: f64,
    pub len: f64,
    pub at: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Said {
    Loaded,
    Playing,
    Stopped,
    Ended,
}

#[derive(Default)]
pub struct Progress {
    spots: Vec<Spot>,
    dirty: bool,
    saved: Option<Instant>,
}

impl Progress {
    pub fn load() -> Self {
        Self { spots: crate::store::load(FILE), ..Self::default() }
    }

    pub fn note(&mut self, url: &str, title: &str, pos: f64, len: f64, now: u64) {
        let Some((key, clean)) = place(url) else { return };
        if !long_enough(&key, len) || !pos.is_finite() || pos < START || crate::forget::url(url) {
            return;
        }
        if len - pos <= tail(len) {
            self.forget(&key);
            return;
        }
        let was = self.spots.iter().position(|s| s.key == key).map(|i| self.spots.remove(i));
        let title = clean_title(title);
        let title = if title.is_empty() { was.map(|s| s.title).unwrap_or_default() } else { title };
        self.spots.insert(0, Spot { key, url: clean, title, pos, len, at: now });
        self.spots.truncate(KEEP);
        self.dirty = true;
    }

    /// A tab put to sleep for good comes back to the same second, however short the clip.
    pub fn same_place(was: &(String, f64, f64), url: &str, len: f64) -> Option<f64> {
        ((was.2 - len).abs() < 3.0 && place(&was.0)?.0 == place(url)?.0).then_some(was.1)
    }

    /// Where to go in a page that just loaded something this long. An address that names its own
    /// time is left alone.
    pub fn resume(&self, url: &str, len: f64) -> Option<f64> {
        if names_a_time(url) {
            return None;
        }
        let (key, _) = place(url)?;
        let s = self.spots.iter().find(|s| s.key == key)?;
        ((s.len - len).abs() < 3.0).then(|| (s.pos - REWIND).max(0.0))
    }

    pub fn ended(&mut self, url: &str) {
        if let Some((key, _)) = place(url) {
            self.forget(&key);
        }
    }

    pub fn forget(&mut self, key: &str) {
        let n = self.spots.len();
        self.spots.retain(|s| s.key != key);
        self.dirty |= n != self.spots.len();
    }

    pub fn forget_site(&mut self, site: &str) {
        let n = self.spots.len();
        self.spots.retain(|s| !crate::forget::url_of(site, &s.url));
        self.dirty |= n != self.spots.len();
        self.save(true);
    }

    /// None: everything. Else what was watched since then.
    pub fn clear(&mut self, since: Option<u64>) {
        let n = self.spots.len();
        self.spots.retain(|s| since.is_some_and(|t| s.at < t));
        self.dirty |= n != self.spots.len();
        self.save(true);
    }

    pub fn latest(&self, n: usize) -> Vec<Spot> {
        self.spots.iter().take(n).cloned().collect()
    }

    /// Now, or while something plays, once a minute.
    pub fn save(&mut self, now: bool) {
        if !self.dirty || (!now && self.saved.is_some_and(|t| t.elapsed() < SAVE_EVERY)) {
            return;
        }
        crate::store::save(FILE, &self.spots);
        self.dirty = false;
        self.saved = Some(Instant::now());
    }
}

pub fn said(k: &str) -> Option<Said> {
    Some(match k {
        "new" => Said::Loaded,
        "at" => Said::Playing,
        "stop" => Said::Stopped,
        "end" => Said::Ended,
        _ => return None,
    })
}

fn long_enough(key: &str, len: f64) -> bool {
    len.is_finite() && len >= if key.starts_with("music:") { LONG_MUSIC } else { LONG }
}

/// This close to the end counts as finished.
fn tail(len: f64) -> f64 {
    (len * 0.02).clamp(10.0, 60.0)
}

fn names_a_time(url: &str) -> bool {
    query(url).any(|(k, _)| is_time(k))
}

fn is_time(k: &str) -> bool {
    matches!(k, "t" | "start" | "time_continue")
}

fn query(url: &str) -> impl Iterator<Item = (&str, &str)> {
    let q = url.split('#').next().unwrap_or("").split_once('?').map_or("", |(_, q)| q);
    q.split('&').filter(|p| !p.is_empty()).map(|p| p.split_once('=').unwrap_or((p, "")))
}

/// What makes this the same video next time, and the address to open it at.
fn place(url: &str) -> Option<(String, String)> {
    if !url.starts_with("http") {
        return None;
    }
    let host = host_of(url);
    if host == "youtube.com" || host.ends_with(".youtube.com") {
        let id = query(url).find(|(k, _)| *k == "v").map(|(_, v)| v).filter(|v| !v.is_empty())?;
        let (kind, at) = if host == "music.youtube.com" { ("music", host.as_str()) } else { ("yt", "www.youtube.com") };
        let list = query(url).find(|(k, _)| *k == "list").map(|(_, v)| format!("&list={v}")).unwrap_or_default();
        return Some((format!("{kind}:{id}"), format!("https://{at}/watch?v={id}{list}")));
    }
    let clean = without_time(url);
    Some((clean.clone(), clean))
}

fn without_time(url: &str) -> String {
    let base = url.split(['?', '#']).next().unwrap_or(url);
    let rest: Vec<String> = query(url)
        .filter(|(k, _)| !is_time(k))
        .map(|(k, v)| if v.is_empty() { k.to_string() } else { format!("{k}={v}") })
        .collect();
    if rest.is_empty() { base.to_string() } else { format!("{base}?{}", rest.join("&")) }
}

/// "(3) A story - YouTube" is "A story".
fn clean_title(t: &str) -> String {
    let t = t.trim();
    let t = match t.strip_prefix('(').and_then(|r| r.split_once(") ")) {
        Some((n, rest)) if n.chars().all(|c| c.is_ascii_digit() || c == '+') => rest,
        _ => t,
    };
    let t = t.strip_suffix(" - YouTube").or_else(|| t.strip_suffix(" | YouTube Music")).unwrap_or(t);
    if t == "YouTube" { String::new() } else { t.chars().take(200).collect() }
}

pub fn clock(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    let (h, m, s) = (s / 3600, s % 3600 / 60, s % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

/// Moves the page there, unless it already is there or further (YouTube may remember by itself).
pub fn seek_js(pos: f64, len: f64) -> String {
    format!(
        "(()=>{{for(const v of document.querySelectorAll('video,audio'))if(Math.abs(v.duration-{len})<3){{if(v.currentTime<{pos}-2)v.currentTime={pos};return}}}})()"
    )
}

/// The address is only trusted once it matches what is playing: a site that changes pages without
/// loading shows the new address while the old video still runs.
pub const JS: &str = r#"(()=>{if(window!==window.top)return;const W=window.chrome&&window.chrome.webview;if(!W)return;
let last=0,cur=null;const of=new WeakMap(),odd=new WeakMap();
const id=()=>new URLSearchParams(location.search).get('v')||location.pathname;
const ad=()=>!!document.querySelector('.ad-showing,.ad-interrupting');
const long=v=>v instanceof HTMLMediaElement&&isFinite(v.duration)&&v.duration>=30;
const say=(v,k)=>{if(!long(v)||(k!=='new'&&ad()))return;
 if(k==='new'||!of.has(v)){of.set(v,id());odd.delete(v)}
 else if(of.get(v)!==id()){const t=odd.get(v)||Date.now();odd.set(v,t);if(Date.now()-t<20000)return;of.set(v,id());odd.delete(v)}
 cur=v;last=Date.now();try{W.postMessage({lumen:'spot',k,p:v.currentTime,d:v.duration})}catch(_){}};
const on=(n,f)=>document.addEventListener(n,e=>f(e.target),true);
on('loadedmetadata',v=>say(v,'new'));on('pause',v=>{if(!v.ended)say(v,'stop')});on('seeked',v=>say(v,'at'));on('ended',v=>say(v,'end'));
on('timeupdate',v=>{if(Date.now()-last>15000)say(v,'at')});
addEventListener('pagehide',()=>{if(cur&&!cur.ended)say(cur,'stop')});
})();"#;

#[cfg(test)]
mod tests {
    use super::*;

    const YT: &str = "https://www.youtube.com/watch?v=abc123";

    #[test]
    fn a_paused_story_is_picked_up_where_it_stopped() {
        let mut p = Progress::default();
        p.note(YT, "(2) A long story - YouTube", 1390.0, 3482.0, 1);
        assert_eq!(p.resume(YT, 3482.4), Some(1387.0));
        assert_eq!(p.resume("https://m.youtube.com/watch?app=x&v=abc123&list=PL1", 3482.0), Some(1387.0));
        assert_eq!(p.resume(YT, 600.0), None, "another length is another video");
        assert_eq!(p.resume("https://www.youtube.com/watch?v=abc123&t=60s", 3482.0), None, "the address names a time");
        assert_eq!(p.latest(9)[0].title, "A long story");
        p.note("https://m.youtube.com/watch?app=x&v=abc123&list=PL1&t=5s", "", 1400.0, 3482.0, 2);
        let s = &p.latest(9)[0];
        assert_eq!((s.url.as_str(), s.title.as_str()), ("https://www.youtube.com/watch?v=abc123&list=PL1", "A long story"));
    }

    #[test]
    fn a_page_that_starts_over_does_not_wipe_the_spot() {
        let mut p = Progress::default();
        p.note(YT, "x", 1390.0, 3482.0, 1);
        p.note(YT, "x", 0.4, 3482.0, 2);
        assert_eq!(p.resume(YT, 3482.0), Some(1387.0));
        p.note(YT, "x", 40.0, 3482.0, 3);
        assert_eq!(p.resume(YT, 3482.0), Some(37.0), "but going back on purpose counts");
    }

    #[test]
    fn finished_short_and_endless_things_are_not_kept() {
        let mut p = Progress::default();
        p.note(YT, "x", 1390.0, 3482.0, 1);
        p.note(YT, "x", 3440.0, 3482.0, 2);
        assert!(p.latest(9).is_empty(), "the last minute is the end");
        p.note(YT, "x", 100.0, 200.0, 3);
        p.note(YT, "x", 100.0, f64::INFINITY, 3);
        p.note(YT, "x", f64::NAN, 3482.0, 3);
        p.note("https://music.youtube.com/watch?v=song", "x", 100.0, 400.0, 3);
        p.note("https://www.youtube.com/", "x", 100.0, 3482.0, 3);
        p.note("about:blank", "x", 100.0, 3482.0, 3);
        assert!(p.latest(9).is_empty());
    }

    #[test]
    fn a_sleeping_tab_comes_back_to_the_second() {
        let was = ("https://pod.example/a".to_string(), 42.0, 120.0);
        assert_eq!(Progress::same_place(&was, "https://pod.example/a#x", 120.0), Some(42.0));
        assert_eq!(Progress::same_place(&was, "https://pod.example/b", 120.0), None);
        assert_eq!(Progress::same_place(&was, "https://pod.example/a", 90.0), None);
    }

    #[test]
    fn newest_first_one_each_and_cleared_like_history() {
        let mut p = Progress::default();
        for (n, at) in [("a", 10), ("b", 20), ("a", 30)] {
            p.note(&format!("https://pod.example/{n}?t=9&x=1#z"), n, 100.0, 900.0, at);
        }
        let got: Vec<(String, u64)> = p.latest(9).into_iter().map(|s| (s.url, s.at)).collect();
        assert_eq!(got, [("https://pod.example/a?x=1".into(), 30), ("https://pod.example/b?x=1".into(), 20)]);
        p.spots.retain(|s| s.at < 25);
        assert_eq!(p.latest(9).len(), 1);
    }

    #[test]
    fn clocks_read_like_a_player() {
        assert_eq!([clock(5.0), clock(1390.9), clock(3723.0)], ["0:05", "23:10", "1:02:03"]);
    }
}
