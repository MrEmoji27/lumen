//! What a person set up, as one flat list of named things: for the backup file and for the sync between their PCs.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use zeroize::Zeroize;

use crate::{
    hide::Hidden,
    library::Library,
    logins::{Secret, Store},
    sites::Zooms,
    store::{SavedTab, Settings, Shortcut, Workspace},
};

/// In the file and in the sync.
const TRAVELS: &[&str] = &[
    "palette", "accent", "backdrop", "theme", "look", "frames", "clock_light", "tab_marks", "wall", "light", "tall_tabs", "edges", "language", "layout", "bm_bar", "bg_color", "side_color", "surface_color", "text_color", "dim_color",
    "sidebar_side", "compact", "hide_sidebar", "tab_row_h", "show_favicons", "close_btn", "footer_btns", "ws_row", "gap", "radius", "density", "page_border",
    "animations", "motion", "motion_speed", "motion_system", "search", "tracking", "adblock", "sponsorblock", "show_credit", "check_updates", "cosmetic",
    "privacy_stats", "block_popups", "block_redirects", "private_tabs", "page_chip", "show_memory", "speed_dial", "burn_after_min", "keep_place",
    "float_video", "wait_click", "wait_embeds", "check_downloads", "archive_after", "save_passwords", "fill_passwords", "remember_text", "dark_pages", "translate_to", "ui_font",
    "display_font", "mono_font", "title_weight", "clock", "clock_24h", "clock_seconds", "date_format", "clock_font", "clock_size", "greeting", "dial_cols",
    "dial_tile", "ntp_search", "https_first", "gpc",
];

/// In the file only: they fit this screen, this machine or this line.
const FILE_ONLY: &[&str] = &[
    "recent_colors", "sidebar_width", "sleep_after_min", "discard_after_min", "battery_saver", "video_buffer_mb", "share_processes", "accelerate_downloads",
    "ask_download", "download_limit_kbps", "keep_seeding", "torrent_note", "font_scale", "ui_size", "ntp_bg", "wallpaper_blur", "wallpaper_dim", "ram_limit",
    "ram_limit_mb", "cpu_limit", "cpu_limit_pct", "net_limit", "net_limit_kbps", "default_zoom", "clear_on_exit", "userscripts", "servo_sites", "journal",
    "trim_watched",
];

/// Lists of sites: each site is a thing of its own, so two PCs that both added one keep both.
const SITES: &[&str] = &["never_remember", "popup_sites", "redirect_sites", "adblock_off_sites", "dark_skip"];
#[cfg(test)]
const TILES: &str = "shortcuts";

/// Never leave this PC, and never come from a file: they start programs, open doors, or name a place on this disk.
#[cfg(test)]
const STAYS: &[&str] = &[
    "version", "first_run_done", "seen_version", "wallpaper", "gpu_in_process", "lock_app", "fill_hello", "dns", "dns_url", "download_dir", "bt_port", "upnp",
    "agent", "agent_port", "agent_shared_profile", "agent_strict_isolation", "agent_upload", "agent_upload_dir", "drive_cmd", "perm_defaults", "http_ok",
    "webview_history", "webview_forms", "webview_smartscreen", "webview_config", "webview_crashes",
];

const MAX_FILE: u64 = 64 << 20;

/// One thing or its end: `None` is "this is gone".
pub type Changes = BTreeMap<String, Option<Value>>;

#[derive(Clone, Default, PartialEq)]
pub struct Items {
    pub list: BTreeMap<String, Value>,
    /// The kinds that could be read. A kind that is not here says nothing about what is gone.
    pub kinds: BTreeSet<&'static str>,
}

impl Drop for Items {
    fn drop(&mut self) {
        wipe(self.list.iter_mut());
    }
}

/// Passwords leave nothing in memory when the list goes.
pub fn wipe<'a>(list: impl Iterator<Item = (&'a String, &'a mut Value)>) {
    for (k, v) in list {
        if k.starts_with("pass/")
            && let Some(Value::String(s)) = v.get_mut("pass")
        {
            s.zeroize();
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum To {
    File,
    Sync { settings: bool, passwords: bool },
}

pub struct Stores<'a> {
    pub settings: &'a Settings,
    pub library: &'a Library,
    pub zooms: &'a Zooms,
    pub hidden: &'a Hidden,
    pub spaces: &'a [Workspace],
    pub every: &'a [SavedTab],
    pub logins: Option<&'a Store>,
}

pub fn kind(key: &str) -> &str {
    key.split('/').next().unwrap_or("")
}

fn pair(rest: &str) -> Option<(&str, &str)> {
    rest.split_once('\n')
}

pub fn pack(s: &Stores, to: To) -> Items {
    let mut out = Items::default();
    let (file, settings) = (to == To::File, !matches!(to, To::Sync { settings: false, .. }));
    let mut put = |k: String, v: Value| {
        out.list.insert(k, v);
    };
    if settings && let Ok(Value::Object(mut all)) = serde_json::to_value(s.settings) {
        for k in TRAVELS.iter().chain(FILE_ONLY.iter().filter(|_| file)) {
            if let Some(v) = all.remove(*k) {
                put(format!("set/{k}"), v);
            }
        }
        for k in SITES {
            for site in all[*k].as_array().into_iter().flatten().filter_map(Value::as_str) {
                put(format!("site/{k}\n{site}"), json!(true));
            }
        }
        for t in &s.settings.shortcuts {
            put(format!("tile/{}", t.url), json!(t.title));
        }
        put("tiles/".into(), json!(s.settings.shortcuts.iter().map(|t| &t.url).collect::<Vec<_>>()));
    }
    let marks = s.library.bookmarks();
    for f in s.library.folders().into_iter().chain([String::new()]) {
        put(format!("fold/{f}"), json!(marks.iter().filter(|m| m.folder == f).map(|m| &m.url).collect::<Vec<_>>()));
    }
    for m in marks {
        put(format!("mark/{}", m.url), json!({"title": m.title, "folder": m.folder, "added": m.added}));
    }
    for (site, rules) in s.hidden {
        put(format!("hide/{site}"), json!(rules));
    }
    for e in s.every {
        put(format!("every/{}", e.url), json!(e.title));
    }
    for (n, w) in s.spaces.iter().enumerate() {
        if file {
            let tabs: Vec<Value> = w.tabs.iter().filter(|t| !t.url.is_empty()).map(|t| json!({"url": t.url, "title": t.title, "pinned": t.pinned, "pin_url": t.pin_url, "locked": t.locked, "folder": t.folder, "folder_shut": t.folder_shut})).collect();
            put(format!("tabs/{}", w.name), json!({"n": n, "colour": w.colour, "tabs": tabs}));
        } else {
            put(format!("space/{}", w.name), json!(w.colour));
            for t in w.tabs.iter().filter(|t| t.pinned && !t.url.is_empty()) {
                put(format!("pin/{}\n{}", w.name, home(t)), json!(true));
            }
        }
    }
    if file {
        for (host, pct) in s.zooms {
            put(format!("zoom/{host}"), json!(pct));
        }
    }
    if let (To::Sync { passwords: true, .. }, Some(store)) = (to, s.logins) {
        for l in store.all() {
            put(format!("pass/{}\n{}", l.site, l.user), json!({"pass": l.pass.show(), "changed": l.changed}));
        }
        for site in store.never() {
            put(format!("nopass/{site}"), json!(true));
        }
        out.kinds.extend(["pass", "nopass"]);
    }
    out.kinds.extend(["mark", "fold", "hide", "every", "space", "pin"]);
    if settings {
        out.kinds.extend(["set", "site", "tile", "tiles"]);
    }
    out
}

/// A pin's own address, not where it wandered off to.
pub fn home(t: &SavedTab) -> &str {
    if t.pin_url.is_empty() { &t.url } else { &t.pin_url }
}

/// The settings with the changes in them. A value that does not fit is left out, the rest still counts.
pub fn settings_in(now: &Settings, changes: &Changes, file: bool) -> Settings {
    let mut s = now.clone();
    let Ok(Value::Object(mut all)) = serde_json::to_value(&s) else { return s };
    for (k, v) in changes {
        let Some(v) = v else { continue };
        let Some(name) = k.strip_prefix("set/").filter(|n| TRAVELS.contains(n) || (file && FILE_ONLY.contains(n))) else { continue };
        let old = all.insert(name.to_string(), v.clone());
        match serde_json::from_value::<Settings>(Value::Object(all.clone())) {
            Ok(new) => s = new,
            Err(_) => {
                old.map(|o| all.insert(name.to_string(), o));
            }
        }
    }
    for (k, v) in changes {
        let Some((name, site)) = k.strip_prefix("site/").and_then(pair) else { continue };
        let list = match name {
            "never_remember" => &mut s.never_remember,
            "popup_sites" => &mut s.popup_sites,
            "redirect_sites" => &mut s.redirect_sites,
            "adblock_off_sites" => &mut s.adblock_off_sites,
            "dark_skip" => &mut s.dark_skip,
            _ => continue,
        };
        match v {
            Some(_) if !list.iter().any(|l| l == site) && !site.is_empty() => list.push(site.to_string()),
            None => list.retain(|l| l != site),
            _ => {}
        }
    }
    for (k, v) in changes {
        let Some(url) = k.strip_prefix("tile/") else { continue };
        match v {
            Some(title) => {
                let title = title.as_str().unwrap_or_default().to_string();
                match s.shortcuts.iter_mut().find(|t| t.url == url) {
                    Some(t) => t.title = title,
                    None if web(url) => s.shortcuts.push(Shortcut { title, url: url.to_string() }),
                    None => {}
                }
            }
            None => s.shortcuts.retain(|t| t.url != url),
        }
    }
    if let Some(Some(order)) = changes.get("tiles/") {
        let at = places(order);
        s.shortcuts.sort_by_key(|t| at.get(t.url.as_str()).copied().unwrap_or(usize::MAX));
    }
    s.clamp();
    s
}

pub fn web(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

pub fn places(order: &Value) -> BTreeMap<&str, usize> {
    order.as_array().into_iter().flatten().filter_map(Value::as_str).enumerate().map(|(n, u)| (u, n)).collect()
}

pub fn hidden_in(now: &mut Hidden, changes: &Changes) -> bool {
    let before = now.clone();
    for (k, v) in changes {
        let Some(site) = k.strip_prefix("hide/") else { continue };
        now.remove(site);
        for rule in v.iter().flat_map(|v| serde_json::from_value::<Vec<crate::hide::Rule>>(v.clone()).unwrap_or_default()) {
            crate::hide::add(now, site, rule);
        }
    }
    *now != before
}

pub fn zooms_in(now: &mut Zooms, changes: &Changes) -> bool {
    let before = now.clone();
    for (k, v) in changes {
        if let (Some(host), Some(pct)) = (k.strip_prefix("zoom/"), v.as_ref().and_then(Value::as_u64)) {
            now.insert(host.to_string(), crate::sites::clamp_pct(pct.min(u32::MAX as u64) as u32));
        }
    }
    *now != before
}

pub fn logins_in(store: &mut Store, changes: &Changes) -> bool {
    let mut any = false;
    for (k, v) in changes {
        if let Some((site, user)) = k.strip_prefix("pass/").and_then(pair) {
            let have = store.all().iter().find(|l| l.site == site && l.user == user).map(|l| l.id);
            let pass = v.as_ref().and_then(|v| Some((Secret::new(v["pass"].as_str()?), v["changed"].as_u64().unwrap_or(0))));
            any = true;
            match (have, pass, v) {
                (Some(id), Some((pass, at)), _) => drop(store.set_pass(id, pass, at)),
                (None, Some((pass, at)), _) if crate::logins::site(site).as_deref() == Some(site) && !pass.is_empty() => drop(store.add(site, user, pass, at)),
                (Some(id), None, None) => store.delete(id),
                _ => {}
            }
        } else if let Some(site) = k.strip_prefix("nopass/") {
            any = true;
            store.set_never(site, v.is_some());
        }
    }
    any
}

/// Changes to the pins of the workspaces: (workspace, address, there or gone).
pub fn pins(changes: &Changes) -> Vec<(String, String, bool)> {
    let one = |(k, v): (&String, &Option<Value>)| {
        let (space, url) = k.strip_prefix("pin/").and_then(pair)?;
        web(url).then(|| (space.to_string(), url.to_string(), v.is_some()))
    };
    changes.iter().filter_map(one).collect()
}

#[derive(Serialize, Deserialize)]
struct Written {
    #[serde(rename = "lumen backup")]
    version: u32,
    made: String,
    items: BTreeMap<String, Value>,
}

pub struct Backup {
    pub made: String,
    pub changes: Changes,
}

impl Backup {
    pub fn count(&self, kind: &str) -> usize {
        self.changes.keys().filter(|k| self::kind(k) == kind).count()
    }

    /// The workspaces, in their order.
    pub fn spaces(&self) -> Vec<Workspace> {
        let one = |(k, v): (&String, &Option<Value>)| {
            let (name, v) = (k.strip_prefix("tabs/").filter(|n| !n.trim().is_empty())?, v.as_ref()?);
            let mut tabs: Vec<SavedTab> = serde_json::from_value(v["tabs"].clone()).unwrap_or_default();
            tabs.retain(|t| web(&t.url));
            Some((v["n"].as_u64().unwrap_or(u64::MAX), Workspace { name: name.to_string(), tabs, active: 0, colour: v["colour"].as_str().unwrap_or_default().to_string() }))
        };
        let mut list: Vec<_> = self.changes.iter().filter_map(one).collect();
        list.sort_by_key(|(n, _)| *n);
        list.into_iter().map(|(_, w)| w).collect()
    }
}

pub fn write(path: &std::path::Path, mut items: Items, made: &str) -> bool {
    let w = Written { version: 1, made: made.to_string(), items: std::mem::take(&mut items.list) };
    let tmp = path.with_extension("tmp");
    serde_json::to_string_pretty(&w).is_ok_and(|s| std::fs::write(&tmp, s).is_ok()) && crate::store::put(&tmp, path)
}

pub fn read(path: &std::path::Path) -> Option<Backup> {
    if std::fs::metadata(path).ok()?.len() > MAX_FILE {
        return None;
    }
    let w: Written = serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
    // A file is written by hand as easily as by Lumen: passwords have their own way in.
    let changes = w.items.into_iter().filter(|(k, _)| !matches!(kind(k), "pass" | "nopass")).map(|(k, v)| (k, Some(v))).collect();
    Some(Backup { made: w.made, changes })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_setting_has_a_place() {
        let Value::Object(all) = serde_json::to_value(Settings::default()).unwrap() else { panic!() };
        let lists: Vec<&str> = [TRAVELS, FILE_ONLY, SITES, STAYS, &[TILES]].concat();
        for k in all.keys() {
            assert_eq!(lists.iter().filter(|l| *l == k).count(), 1, "{k}: say in bundle.rs whether it travels");
        }
        assert_eq!(all.len(), lists.len());
    }

    fn change(k: &str, v: Value) -> Changes {
        Changes::from([(k.to_string(), Some(v))])
    }

    #[test]
    fn what_runs_programs_or_opens_doors_never_comes_in() {
        let now = Settings::default();
        for k in STAYS {
            for v in [json!("evil.exe {task}"), json!(true), json!(4444), json!("\\\\evil\\share")] {
                assert_eq!(serde_json::to_value(settings_in(&now, &change(&format!("set/{k}"), v), true)).unwrap(), serde_json::to_value(&now).unwrap(), "{k}");
            }
        }
    }

    #[test]
    fn a_value_that_does_not_fit_is_left_out_and_the_rest_counts() {
        let mut c = change("set/gap", json!("wide"));
        c.extend(change("set/theme", json!("light")));
        c.extend(change("set/radius", json!(7)));
        let s = settings_in(&Settings::default(), &c, false);
        assert_eq!((s.gap, s.theme.as_str(), s.radius), (Settings::default().gap, "light", 7));
        assert_eq!(settings_in(&Settings::default(), &change("set/font_scale", json!(120)), false).font_scale, Settings::default().font_scale);
        assert_eq!(settings_in(&Settings::default(), &change("set/font_scale", json!(120)), true).font_scale, 120);
    }

    #[test]
    fn site_lists_and_tiles_go_in_one_by_one() {
        let mut s = Settings { never_remember: vec!["bank.example".into()], shortcuts: Vec::new(), ..Default::default() };
        s = settings_in(&s, &change("site/never_remember\nmail.example", json!(true)), false);
        assert_eq!(s.never_remember, ["bank.example", "mail.example"]);
        s = settings_in(&s, &Changes::from([("site/never_remember\nbank.example".into(), None)]), false);
        assert_eq!(s.never_remember, ["mail.example"]);
        let mut c = change("tile/https://a.example/", json!("A"));
        c.extend(change("tile/https://b.example/", json!("B")));
        c.extend(change("tile/javascript:alert(1)", json!("no")));
        c.extend(change("tiles/", json!(["https://b.example/", "https://a.example/"])));
        s = settings_in(&s, &c, false);
        assert_eq!(s.shortcuts.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["B", "A"]);
    }

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("lumen-bundle-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_backup_brings_everything_to_an_empty_lumen() {
        let d = dir("out");
        let mut lib = Library::load(&d.join("a"));
        for (u, t) in [("https://one.example/", "One"), ("https://two.example/", "Two"), ("https://three.example/", "Three")] {
            lib.bookmark(u, t);
        }
        lib.add_folder("Empty");
        let two = lib.mark_for_url("https://two.example/").unwrap().id;
        lib.move_bookmark(two, "Work / home");
        let settings = Settings { theme: "light".into(), drive_cmd: "mine {task}".into(), never_remember: vec!["bank.example".into()], ..Default::default() };
        let mut hidden = Hidden::new();
        crate::hide::add(&mut hidden, "news.example", crate::hide::Rule { css: ".ad".into(), path: None });
        let zooms = Zooms::from([("one.example".to_string(), 120)]);
        let tab = |url: &str, pinned| SavedTab { url: url.into(), title: "T".into(), pinned, ..Default::default() };
        let spaces = [
            Workspace { name: "Main".into(), tabs: vec![tab("https://pin.example/", true), tab("https://open.example/", false), tab("", false)], active: 1, colour: "1".into() },
            Workspace { name: "Art".into(), tabs: vec![tab("https://art.example/", false)], active: 0, colour: "2".into() },
        ];
        let every = [tab("https://every.example/", false)];
        let s = Stores { settings: &settings, library: &lib, zooms: &zooms, hidden: &hidden, spaces: &spaces, every: &every, logins: None };
        let path = d.join("b.json");
        assert!(write(&path, pack(&s, To::File), "2026-12-28"));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("drive_cmd") && !text.contains("mine {task}"));
        let b = read(&path).unwrap();
        assert_eq!((b.made.as_str(), b.count("mark"), b.count("tabs")), ("2026-12-28", 3, 2));

        let mut new = Library::load(&d.join("b"));
        assert!(new.take(&b.changes));
        let flat = |l: &Library| l.bookmarks().into_iter().map(|m| (m.url, m.title, m.folder, m.added)).collect::<Vec<_>>();
        assert_eq!(flat(&new).iter().filter(|m| m.2.is_empty()).collect::<Vec<_>>(), flat(&lib).iter().filter(|m| m.2.is_empty()).collect::<Vec<_>>());
        assert_eq!((new.folders().len(), new.mark_for_url("https://two.example/").unwrap().folder.as_str()), (2, "Work / home"));
        let (mut h, mut z) = (Hidden::new(), Zooms::new());
        assert!(hidden_in(&mut h, &b.changes) && zooms_in(&mut z, &b.changes));
        assert_eq!((h, z), (hidden, zooms));
        let got = settings_in(&Settings::default(), &b.changes, true);
        assert_eq!((got.theme.as_str(), got.never_remember.len(), got.drive_cmd == Settings::default().drive_cmd), ("light", 1, true));
        let w = b.spaces();
        assert_eq!(w.iter().map(|w| (w.name.as_str(), w.tabs.len())).collect::<Vec<_>>(), [("Main", 2), ("Art", 1)]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_strange_file_is_no_backup_and_brings_no_passwords() {
        let d = dir("odd");
        for (n, text) in ["", "{}", "[1,2]", r#"{"lumen backup": 1}"#].iter().enumerate() {
            let p = d.join(format!("{n}.json"));
            std::fs::write(&p, text).unwrap();
            assert!(read(&p).is_none());
        }
        let p = d.join("p.json");
        std::fs::write(&p, r#"{"lumen backup": 1, "made": "x", "items": {"pass/https://a.example/\nann": {"pass": "x", "changed": 1}, "set/theme": "light"}}"#).unwrap();
        assert_eq!(read(&p).unwrap().changes.len(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// It runs on the UI thread once a minute while the sync is on. 21 ms in a debug build.
    #[test]
    #[ignore]
    fn packing_five_thousand_bookmarks_is_quick() {
        let d = dir("many");
        let mut lib = Library::load(&d);
        let list: Vec<_> = (0..5000).map(|n| crate::library::Incoming { url: format!("https://site{n}.example/a/page?id={n}"), title: format!("A page with number {n} in it"), folder: format!("F{}", n % 20) }).collect();
        lib.import(&list);
        let (settings, zooms, hidden) = (Settings::default(), Zooms::new(), Hidden::new());
        let s = Stores { settings: &settings, library: &lib, zooms: &zooms, hidden: &hidden, spaces: &[], every: &[], logins: None };
        let t = std::time::Instant::now();
        let items = pack(&s, To::Sync { settings: true, passwords: false });
        println!("{} things in {:?}", items.list.len(), t.elapsed());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_sync_takes_pins_and_leaves_open_tabs() {
        let d = dir("sync");
        let lib = Library::load(&d);
        let tab = |url: &str, home: &str, pinned| SavedTab { url: url.into(), pin_url: home.into(), pinned, ..Default::default() };
        let spaces = [Workspace { name: "Main".into(), tabs: vec![tab("https://pin.example/deep", "https://pin.example/", true), tab("https://open.example/", "", false)], active: 0, colour: "3".into() }];
        let (settings, zooms, hidden) = (Settings::default(), Zooms::from([("a".to_string(), 90)]), Hidden::new());
        let s = Stores { settings: &settings, library: &lib, zooms: &zooms, hidden: &hidden, spaces: &spaces, every: &[], logins: None };
        let all = pack(&s, To::Sync { settings: false, passwords: true });
        assert_eq!(all.list.keys().map(String::as_str).collect::<Vec<_>>(), ["fold/", "pin/Main\nhttps://pin.example/", "space/Main"]);
        assert!(!all.kinds.contains("pass") && !all.kinds.contains("set"), "what could not be read is not gone");
        let _ = std::fs::remove_dir_all(&d);
    }
}
