//! Ads and trackers die at the door.

use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    fs,
    io::{BufRead, BufReader, Read, Write},
    os::windows::fs::FileExt,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Mutex,
        mpsc::{Receiver, Sender, channel},
    },
    thread,
    time::{Duration, Instant, SystemTime},
};

use crate::privacy_stats::{self, Cat, Who};
use webview2_com::{
    AddScriptToExecuteOnDocumentCreatedCompletedHandler, ExecuteScriptCompletedHandler, NavigationCompletedEventHandler, NavigationStartingEventHandler, Microsoft::Web::WebView2::Win32::*, WebMessageReceivedEventHandler,
    WebResourceRequestedEventHandler, WebResourceResponseReceivedEventHandler,
};
use windows::{
    Win32::System::Com::CoTaskMemFree,
    core::{HSTRING, Interface, PWSTR},
};
use wry::{WebView, WebViewExtWindows};

const LISTS: &[(&str, &str)] = &[
    ("easylist.txt", "https://easylist.to/easylist/easylist.txt"),
    ("easyprivacy.txt", "https://easylist.to/easylist/easyprivacy.txt"),
    ("pgl.txt", "https://pgl.yoyo.org/adservers/serverlist.php?hostformat=adblockplus&showintro=0&mimetype=plaintext"),
    ("ublock.txt", "https://ublockorigin.github.io/uAssets/filters/filters.txt"),
    ("cookies-easylist.txt", "https://secure.fanboy.co.nz/fanboy-cookiemonster.txt"),
    ("cookies-ublock.txt", "https://ublockorigin.github.io/uAssets/filters/annoyances-cookies.txt"),
    ("privacy-ublock.txt", "https://ublockorigin.github.io/uAssets/filters/privacy.txt"),
    ("quick-fixes.txt", "https://ublockorigin.github.io/uAssets/filters/quick-fixes.txt"),
    ("unbreak.txt", "https://ublockorigin.github.io/uAssets/filters/unbreak.txt"),
];

const TRUSTED: &[&str] = &["ublock.txt", "cookies-ublock.txt", "privacy-ublock.txt", "quick-fixes.txt", "unbreak.txt"];
const TRUST: u8 = 1;

const MALICIOUS: &[(&str, &str)] = &[
    ("danger-urlhaus.bin", "https://malware-filter.gitlab.io/malware-filter/urlhaus-filter-ag-online.txt"),
    ("danger-phishing.bin", "https://malware-filter.gitlab.io/malware-filter/phishing-filter-ag.txt"),
];
const MALICIOUS_MAX_AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const MALICIOUS_MIN: usize = 500;
const MALICIOUS_MAX_BODY: u64 = 128 << 20;

static POPUP_HOSTS: Mutex<Option<HashSet<String>>> = Mutex::new(None);
static DANGER: Mutex<Danger> = Mutex::new(Danger { hosts: Vec::new(), link_hosts: Vec::new(), links: Vec::new() });
static DANGER_PASS: Mutex<Option<HashSet<String>>> = Mutex::new(None);

const SCRIPTLETS: &str = include_str!("../assets/ublock/scriptlets.json");

pub const COSMETIC_JS: &str = r#"(()=>{if(window!==window.top)return;const W=window.chrome&&window.chrome.webview;if(!W)return;
let st=null;const put=t=>{try{if(!st)st=document.createElement('style');if(!st.isConnected)(document.head||document.documentElement).appendChild(st);st.textContent+=t}catch(e){}};
try{Object.defineProperty(window,'__lumenCos',{value:put})}catch(e){return}
const sc=new Set(),si=new Set();let qc=[],qi=[],tm=0;
const add=el=>{if(el.nodeType!==1)return;const id=el.id;if(id&&typeof id==='string'&&!si.has(id)){si.add(id);qi.push(id)}const cl=el.classList;if(cl)for(const c of cl)if(!sc.has(c)){sc.add(c);qc.push(c)}};
const flush=()=>{tm=0;if(!qc.length&&!qi.length)return;W.postMessage({lumen:'cos',c:qc.splice(0,3000),i:qi.splice(0,3000)});if(qc.length||qi.length)tm=setTimeout(flush,50)};
W.postMessage({lumen:'cos',first:1,c:[],i:[]});
const scan=()=>{for(const el of document.querySelectorAll('[id],[class]'))add(el);flush();
new MutationObserver(ms=>{for(const m of ms){if(m.type==='attributes'){add(m.target);continue}for(const n of m.addedNodes){if(n.nodeType!==1)continue;add(n);for(const e of n.querySelectorAll('[id],[class]'))add(e)}}if(!tm)tm=setTimeout(flush,300)}).observe(document.documentElement,{childList:true,subtree:true,attributes:true,attributeFilter:['class','id']})};
if(document.readyState==='loading')document.addEventListener('DOMContentLoaded',scan,{once:true});else scan()})();"#;

#[derive(Default)]
struct PageCos {
    exceptions: HashSet<String>,
    generichide: bool,
}
const ENGINE_FILE: &str = "engine4.dat";
const TRACKERS_FILE: &str = "trackers4.bin";
const OLD_FILES: &[&str] = &["engine.dat", "engine2.dat", "engine3.dat", "engine3.sources", "malicious-urlhaus.txt", "malicious-urlhaus.sha256", "malicious-phishing.txt", "malicious-phishing.sha256"];
const COOKIE_FILE: &str = "cookie_selectors.txt";
const MAX_AGE: Duration = Duration::from_secs(4 * 24 * 60 * 60);
const MIN_AGE: Duration = Duration::from_secs(6 * 60 * 60);
const CHECK_EVERY: Duration = Duration::from_secs(60 * 60);
const NET_TIMEOUT: Duration = Duration::from_secs(30);
const WAIT_FIRST: Duration = Duration::from_millis(1500);

struct Built {
    bytes: Vec<u8>,
    trackers: Vec<u64>,
}

pub fn site_key(host: &str) -> String {
    let h = host.trim().trim_end_matches('.').to_ascii_lowercase();
    let h = h.rsplit('@').next().unwrap_or(&h);
    let h = if let Some(in_brackets) = h.strip_prefix('[') {
        in_brackets.split(']').next().unwrap_or(in_brackets)
    } else if h.matches(':').count() == 1 {
        h.split(':').next().unwrap_or(h)
    } else {
        h
    };
    h.strip_prefix("www.").unwrap_or(h).to_string()
}

pub fn site_off(list: &[String], host: &str) -> bool {
    let h = site_key(host);
    !h.is_empty() && list.iter().any(|e| under(&h, e) || under(e, &h))
}

fn under(host: &str, site: &str) -> bool {
    host == site || (host.len() > site.len() && host.ends_with(site) && host.as_bytes()[host.len() - site.len() - 1] == b'.')
}

pub struct Blocker {
    dir: PathBuf,
    on: Cell<bool>,
    cosmetic: Cell<bool>,
    gpc: Cell<bool>,
    off: RefCell<Vec<String>>,
    blocked: Cell<u64>,
    engine: RefCell<Option<adblock::Engine>>,
    rx: RefCell<Receiver<Built>>,
    trackers: RefCell<Vec<u64>>,
    cookies: RefCell<Option<Rc<HashSet<String>>>>,
    next_check: Cell<std::time::Instant>,
    waited: Cell<bool>,
}

#[allow(dead_code)]
impl Blocker {
    pub fn start(data_dir: PathBuf) -> Rc<Blocker> {
        let rx = Self::spawn_build(&data_dir);
        Rc::new(Blocker {
            dir: data_dir,
            on: Cell::new(true),
            cosmetic: Cell::new(true),
            gpc: Cell::new(false),
            off: RefCell::new(Vec::new()),
            blocked: Cell::new(0),
            engine: RefCell::new(None),
            rx: RefCell::new(rx),
            trackers: RefCell::new(Vec::new()),
            cookies: RefCell::new(None),
            next_check: Cell::new(std::time::Instant::now() + CHECK_EVERY),
            waited: Cell::new(false),
        })
    }

    pub fn refresh_if_due(&self, now: std::time::Instant) {
        if now < self.next_check.get() {
            return;
        }
        self.next_check.set(now + CHECK_EVERY);
        let dir = self.dir.join("filters");
        if stale_lists(&dir, SystemTime::now()).is_empty() {
            return;
        }
        let (tx, rx) = channel();
        let data = self.dir.clone();
        if thread::Builder::new().name("lumen-blocker".into()).spawn(move || build_engine_with(&data, tx, false, false)).is_ok() {
            *self.rx.borrow_mut() = rx;
        }
    }

    pub fn set_enabled(&self, on: bool) {
        self.on.set(on);
    }

    pub fn set_cosmetic(&self, on: bool) {
        self.cosmetic.set(on);
    }

    pub fn set_gpc(&self, on: bool) {
        self.gpc.set(on);
    }

    pub fn set_off_sites(&self, sites: &[String]) {
        let mut keyed: Vec<String> = sites.iter().map(|h| site_key(h)).filter(|h| !h.is_empty()).collect();
        keyed.sort();
        keyed.dedup();
        *self.off.borrow_mut() = keyed;
    }

    fn off_site(&self, url: &str) -> bool {
        let off = self.off.borrow();
        !off.is_empty() && site_off(&off, &privacy_stats::host(url))
    }

    pub fn rewrite(&self, url: &str, who: Who) -> Option<String> {
        if !self.on.get() || !url.starts_with("http") || !url.contains('?') {
            return None;
        }
        self.pump();
        let slot = self.engine.borrow();
        let engine = slot.as_ref()?;
        let req = adblock::request::Request::new(url, url, "document", "GET").ok()?;
        let clean = engine.check_network_request(&req).rewritten_url.filter(|u| u != url)?;
        privacy_stats::removeparam(&privacy_stats::host(url), who);
        Some(clean)
    }

    pub fn scriptlets(&self, url: &str) -> String {
        if !self.on.get() || !url.starts_with("http") || self.off_site(url) {
            return String::new();
        }
        self.pump();
        let slot = self.engine.borrow();
        let Some(engine) = slot.as_ref() else { return String::new() };
        engine.url_cosmetic_resources(url).injected_script
    }

    pub fn wait_ready(&self) {
        if !self.on.get() || self.waited.replace(true) || self.engine.borrow().is_some() {
            return;
        }
        if !self.dir.join("filters").join(ENGINE_FILE).exists() {
            return;
        }
        let got = self.rx.borrow().recv_timeout(WAIT_FIRST);
        if let Ok(built) = got {
            self.install(built);
        }
        self.pump();
    }

    fn cosmetic_css(&self, url: &str, st: &mut PageCos, first: bool, classes: &[String], ids: &[String]) -> (String, u64, u64) {
        if !self.on.get() || !self.cosmetic.get() || !url.starts_with("http") || self.off_site(url) {
            return (String::new(), 0, 0);
        }
        self.pump();
        let slot = self.engine.borrow();
        let Some(engine) = slot.as_ref() else { return (String::new(), 0, 0) };
        let mut css = String::new();
        let hide = |sel: &str, css: &mut String| {
            css.push_str(sel);
            css.push_str("{display:none!important}\n");
        };
        if first {
            let res = engine.url_cosmetic_resources(url);
            for sel in &res.hide_selectors {
                hide(sel, &mut css);
            }
            for action in &res.procedural_actions {
                if let Ok(f) = serde_json::from_str::<adblock::cosmetic_filter_cache::ProceduralOrActionFilter>(action)
                    && let Some((sel, style)) = f.as_css()
                {
                    css.push_str(&format!("{sel}{{{style}}}\n"));
                }
            }
            *st = PageCos { exceptions: res.exceptions, generichide: res.generichide };
        }
        if !st.generichide && (!classes.is_empty() || !ids.is_empty()) {
            for sel in engine.hidden_class_id_selectors(classes, ids, &st.exceptions) {
                hide(&sel, &mut css);
            }
        }
        let cookies = self.cookie_set();
        let (mut hides, mut cookie_n) = (0u64, 0u64);
        for line in css.lines() {
            if !line.ends_with("{display:none!important}") {
                continue;
            }
            hides += 1;
            if cookies.contains(line.split('{').next().unwrap_or("")) {
                cookie_n += 1;
            }
        }
        (css, hides, cookie_n)
    }

    fn cookie_set(&self) -> Rc<HashSet<String>> {
        if let Some(set) = self.cookies.borrow().clone() {
            return set;
        }
        let set: HashSet<String> = fs::read_to_string(self.dir.join("filters").join(COOKIE_FILE))
            .map(|t| t.lines().filter(|l| !l.is_empty()).map(str::to_string).collect())
            .unwrap_or_default();
        let set = Rc::new(set);
        *self.cookies.borrow_mut() = Some(set.clone());
        set
    }

    pub fn blocked(&self) -> u64 {
        self.blocked.get()
    }

    pub fn attach(self: &Rc<Self>, wv: &WebView, who: Who) {
        let core = wv.webview();
        let environment = wv.environment();
        let weak = Rc::downgrade(self);
        let nav_bytes = Rc::new(Cell::new(0u64));
        let nav_at = Rc::new(Cell::new(None::<Instant>));
        unsafe {
            let star = HSTRING::from("*");
            let hooked = match core.cast::<ICoreWebView2_22>() {
                Ok(c22) => c22
                    .AddWebResourceRequestedFilterWithRequestSourceKinds(
                        &star,
                        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                        COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL,
                    )
                    .is_ok(),
                Err(_) => core
                    .AddWebResourceRequestedFilter(&star, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)
                    .is_ok(),
            };
            if !hooked {
                return;
            }
            let w3 = Rc::downgrade(self);
            let current: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
            let generation = Rc::new(Cell::new(0u64));
            let (nav_load, nav_time) = (nav_bytes.clone(), nav_at.clone());
            let mut token = 0i64;
            let _ = core.add_NavigationStarting(
                &NavigationStartingEventHandler::create(Box::new(move |sender, args| {
                    let (Some(b), Some(args), Some(core)) = (w3.upgrade(), args, sender) else { return Ok(()) };
                    let my = generation.get() + 1;
                    generation.set(my);
                    if let Some(old) = current.borrow_mut().take() {
                        let _ = core.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(old));
                    }
                    let mut u = PWSTR::null();
                    args.Uri(&mut u)?;
                    let url = take(u);
                    privacy_stats::nav_start(who.tab);
                    if let Some(t0) = nav_time.get() {
                        privacy_stats::nav_sample(nav_load.get(), t0.elapsed().as_secs_f64());
                    }
                    nav_time.set(Some(Instant::now()));
                    nav_load.set(0);
                    b.wait_ready();
                    let js = b.scriptlets(&url);
                    if js.is_empty() {
                        return Ok(());
                    }
                    privacy_stats::scriptlet(&privacy_stats::host(&url), who);
                    let host = url.split("://").nth(1).and_then(|r| r.split(['/', '?', '#', ':']).next()).unwrap_or("");
                    let wrapped = format!(
                        "(()=>{{if(window!==window.top||location.hostname!=={})return;\nconst scriptletGlobals={{}};\n{js}\n}})();",
                        serde_json::to_string(host).unwrap_or_default()
                    );
                    let (gen2, cur2, c2) = (generation.clone(), current.clone(), core.clone());
                    let _ = core.AddScriptToExecuteOnDocumentCreated(
                        &HSTRING::from(wrapped),
                        &AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |hr, id| {
                            if hr.is_ok() {
                                if gen2.get() == my {
                                    *cur2.borrow_mut() = Some(id);
                                } else {
                                    let _ = c2.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(id));
                                }
                            }
                            Ok(())
                        })),
                    );
                    Ok(())
                })),
                &mut token,
            );
            let (c_bytes, c_time) = (nav_bytes.clone(), nav_at.clone());
            let _ = core.add_NavigationCompleted(
                &NavigationCompletedEventHandler::create(Box::new(move |_, _| {
                    if let Some(t0) = c_time.get() {
                        privacy_stats::nav_sample(c_bytes.get(), t0.elapsed().as_secs_f64());
                    }
                    c_time.set(Some(Instant::now()));
                    c_bytes.set(0);
                    Ok(())
                })),
                &mut token,
            );
            let w2 = Rc::downgrade(self);
            let state = Rc::new(RefCell::new(PageCos::default()));
            let _ = core.add_WebMessageReceived(
                &WebMessageReceivedEventHandler::create(Box::new(move |sender, args| {
                    let (Some(b), Some(args), Some(sender)) = (w2.upgrade(), args, sender) else { return Ok(()) };
                    let mut p = PWSTR::null();
                    if args.WebMessageAsJson(&mut p).is_err() {
                        return Ok(());
                    }
                    let Ok(msg) = serde_json::from_str::<serde_json::Value>(&take(p)) else { return Ok(()) };
                    if msg["lumen"] != "cos" {
                        return Ok(());
                    }
                    let mut src = PWSTR::null();
                    args.Source(&mut src)?;
                    let src = take(src);
                    let list = |k: &str| -> Vec<String> {
                        msg[k].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).take(3000).collect()).unwrap_or_default()
                    };
                    let (css, hides, cookie_n) = b.cosmetic_css(&src, &mut state.borrow_mut(), msg["first"] == 1, &list("c"), &list("i"));
                    if hides > 0 {
                        let site = privacy_stats::host(&src);
                        privacy_stats::hides(&site, hides, who);
                        privacy_stats::cookie_hides(&site, cookie_n, who);
                    }
                    if !css.is_empty() {
                        let js = format!("window.__lumenCos&&window.__lumenCos({})", serde_json::to_string(&css).unwrap_or_default());
                        let _ = sender.ExecuteScript(&HSTRING::from(js), &ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(()))));
                    }
                    Ok(())
                })),
                &mut token,
            );
            let page = core.clone();
            let _ = core.add_WebResourceRequested(
                &WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                    let Some(b) = weak.upgrade() else { return Ok(()) };
                    let Some(args) = args else { return Ok(()) };
                    on_request(&b, &environment, &page, &args, who)
                })),
                &mut token,
            );
            let carried = nav_bytes.clone();
            if let Ok(c2) = core.cast::<ICoreWebView2_2>() {
                let _ = c2.add_WebResourceResponseReceived(
                    &WebResourceResponseReceivedEventHandler::create(Box::new(move |_, args| {
                        let Some(args) = args else { return Ok(()) };
                        let Ok(resp) = args.Response() else { return Ok(()) };
                        let Ok(headers) = resp.Headers() else { return Ok(()) };
                        let mut p = PWSTR::null();
                        if headers.GetHeader(&HSTRING::from("Content-Length"), &mut p).is_err() {
                            return Ok(());
                        }
                        let len = take(p).trim().parse::<u64>().unwrap_or(0);
                        if len == 0 {
                            return Ok(());
                        }
                        carried.set(carried.get().saturating_add(len));
                        let kind = kind_of_content_type(&response_header(&headers, "Content-Type"));
                        if kind != "other" {
                            privacy_stats::note_response(kind, len);
                        }
                        Ok(())
                    })),
                    &mut token,
                );
            }
        }
    }

    fn spawn_build(data_dir: &Path) -> Receiver<Built> {
        let (tx, rx) = channel();
        let dir = data_dir.to_path_buf();
        let _ = thread::Builder::new()
            .name("lumen-blocker".into())
            .spawn(move || build_engine(&dir, tx, false));
        rx
    }

    fn pump(&self) {
        let mut latest = None;
        while let Ok(built) = self.rx.borrow().try_recv() {
            latest = Some(built);
        }
        let Some(built) = latest else { return };
        self.install(built);
    }

    fn install(&self, built: Built) {
        let mut engine = adblock::Engine::new_with_filter_set(adblock::FilterSet::new(false));
        if engine.deserialize(&built.bytes).is_ok() {
            engine.use_resources(scriptlet_resources());
            *self.engine.borrow_mut() = Some(engine);
            *self.trackers.borrow_mut() = built.trackers;
            *self.cookies.borrow_mut() = None;
            return;
        }
        if self.engine.borrow().is_some() {
            return;
        }
        eprintln!("lumen: blocker: cached matcher is junk, rebuilding from text");
        let _ = fs::remove_file(self.dir.join("filters").join(ENGINE_FILE));
        let (tx, rx) = channel();
        let _ = thread::Builder::new()
            .name("lumen-blocker".into())
            .spawn({
                let dir = self.dir.clone();
                move || build_engine(&dir, tx, true)
            });
        *self.rx.borrow_mut() = rx;
    }

    fn check(&self, url: &str, source: &str, kind: &str) -> Option<Cat> {
        if !self.on.get() || url.is_empty() || source.is_empty() || self.off_site(source) {
            return None;
        }
        self.pump();
        let slot = self.engine.borrow();
        let engine = slot.as_ref()?;
        let res = match adblock::request::Request::new(url, source, kind, "GET") {
            Ok(req) => engine.check_network_request(&req),
            Err(_) => return None,
        };
        if !res.should_block() {
            return None;
        }
        Some(classify(url, &self.trackers.borrow()))
    }
}

fn on_request(
    b: &Blocker,
    environment: &ICoreWebView2Environment,
    page: &ICoreWebView2,
    args: &ICoreWebView2WebResourceRequestedEventArgs,
    who: Who,
) -> windows::core::Result<()> {
    unsafe {
        let mut ctx = COREWEBVIEW2_WEB_RESOURCE_CONTEXT::default();
        args.ResourceContext(&mut ctx)?;
        let request = args.Request()?;
        if b.gpc.get()
            && let Ok(h) = request.Headers()
        {
            let _ = h.SetHeader(&HSTRING::from("Sec-GPC"), &HSTRING::from("1"));
            let _ = h.SetHeader(&HSTRING::from("DNT"), &HSTRING::from("1"));
        }
        let Some(kind) = map_context(ctx) else {
            return Ok(());
        };
        let mut uri = PWSTR::null();
        request.Uri(&mut uri)?;
        let url = take(uri);
        let mut top = PWSTR::null();
        if page.Source(&mut top).is_err() {
            return Ok(());
        }
        let source = take(top);
        let site = privacy_stats::host(&source);
        if danger_host(&url) {
            let reason = HSTRING::from("Blocked");
            let headers = HSTRING::new();
            if let Ok(reply) = environment.CreateWebResourceResponse(None, 403, &reason, &headers) {
                let _ = args.SetResponse(&reply);
                b.blocked.set(b.blocked.get() + 1);
                let domain = privacy_stats::registrable(&privacy_stats::host(&url));
                privacy_stats::malicious_block(&site, &domain, who);
                return Ok(());
            }
        }
        if b.gpc.get() && privacy_stats::registrable(&privacy_stats::host(&url)) != privacy_stats::registrable(&site) {
            privacy_stats::signal(&site, who);
        }
        let Some(cat) = b.check(&url, &source, kind) else {
            return Ok(());
        };
        let reason = HSTRING::from("Blocked");
        let headers = HSTRING::new();
        let Ok(reply) = environment.CreateWebResourceResponse(None, 403, &reason, &headers) else {
            return Ok(());
        };
        let _ = args.SetResponse(&reply);
        b.blocked.set(b.blocked.get() + 1);
        let domain = privacy_stats::registrable(&privacy_stats::host(&url));
        privacy_stats::blocked(&site, &domain, cat, kind, who);
        Ok(())
    }
}

fn take(p: PWSTR) -> String {
    if p.is_null() {
        return String::new();
    }
    let s = unsafe { p.to_string() }.unwrap_or_default();
    unsafe { CoTaskMemFree(Some(p.0 as *const _)) };
    s
}

fn response_header(headers: &ICoreWebView2HttpResponseHeaders, name: &str) -> String {
    let mut p = PWSTR::null();
    if unsafe { headers.GetHeader(&HSTRING::from(name), &mut p) }.is_err() {
        return String::new();
    }
    take(p)
}

fn kind_of_content_type(content_type: &str) -> &'static str {
    let ct = content_type.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    if ct.contains("javascript") || ct.contains("ecmascript") {
        "script"
    } else if ct.starts_with("image/") {
        "image"
    } else if ct.starts_with("font/") || ct.contains("font") {
        "font"
    } else if ct.starts_with("video/") || ct.starts_with("audio/") {
        "media"
    } else if ct == "application/json" || ct.ends_with("+json") {
        "xmlhttprequest"
    } else {
        "other"
    }
}

fn map_context(ctx: COREWEBVIEW2_WEB_RESOURCE_CONTEXT) -> Option<&'static str> {
    if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT {
        return None;
    }
    Some(if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT {
        "script"
    } else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE {
        "image"
    } else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET {
        "stylesheet"
    } else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST
        || ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH
    {
        "xmlhttprequest"
    } else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT {
        "font"
    } else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA {
        "media"
    } else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET {
        "websocket"
    } else if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING {
        "ping"
    } else {
        "other"
    })
}

fn serialize_engine(lists: &[(String, bool)]) -> Vec<u8> {
    let mut set = adblock::FilterSet::new(false);
    for (text, trusted) in lists {
        let permissions = adblock::resources::PermissionMask::from_bits(if *trusted { TRUST } else { 0 });
        set.add_filter_list(text.clone(), adblock::lists::ParseOptions { permissions, ..Default::default() });
    }
    adblock::Engine::new_with_filter_set(set).serialize()
}

fn list_cat(name: &str) -> Cat {
    match name {
        "easylist.txt" | "pgl.txt" | "ublock.txt" | "quick-fixes.txt" => Cat::Ads,
        "easyprivacy.txt" | "privacy-ublock.txt" | "cookies-easylist.txt" | "cookies-ublock.txt" => Cat::Trackers,
        _ => Cat::Other,
    }
}

fn host_hash(host: &str) -> u64 {
    host.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

fn tracker_hosts(lists: &[(&str, &str)]) -> Vec<u64> {
    let mut out = Vec::new();
    for (name, text) in lists {
        if list_cat(name) != Cat::Trackers {
            continue;
        }
        for line in text.lines() {
            let Some(rest) = line.trim().strip_prefix("||") else { continue };
            let Some(end) = rest.find('^') else { continue };
            let host = &rest[..end];
            if !host.is_empty() && host.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-') {
                out.push(host_hash(&host.to_ascii_lowercase()));
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

fn classify(url: &str, trackers: &[u64]) -> Cat {
    if trackers.is_empty() {
        return Cat::Other;
    }
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = host.rsplit('@').next().unwrap_or(host);
    let host = host.split(':').next().unwrap_or(host).to_ascii_lowercase();
    let mut h = host.as_str();
    loop {
        if trackers.binary_search(&host_hash(h)).is_ok() {
            return Cat::Trackers;
        }
        match h.split_once('.') {
            Some((_, up)) if up.contains('.') => h = up,
            _ => return Cat::Ads,
        }
    }
}

fn read_trackers(path: &Path) -> Vec<u64> {
    let Ok(bytes) = fs::read(path) else { return Vec::new() };
    bytes.chunks_exact(8).map(|c| u64::from_le_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]])).collect()
}

fn write_trackers(path: &Path, hashes: &[u64]) {
    let bytes: Vec<u8> = hashes.iter().flat_map(|h| h.to_le_bytes()).collect();
    let tmp = path.with_extension("part");
    if fs::write(&tmp, bytes).is_ok() {
        let _ = fs::rename(&tmp, path);
    }
}

fn cookie_selectors(dir: &Path) -> String {
    let mut out = String::new();
    for (name, _) in LISTS {
        if !name.starts_with("cookies-") {
            continue;
        }
        let Ok(text) = fs::read_to_string(dir.join(name)) else { continue };
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('!') {
                continue;
            }
            let Some(pos) = line.find("##") else { continue };
            let sel = line[pos + 2..].trim();
            if sel.is_empty() || sel.starts_with("##") {
                continue;
            }
            out.push_str(sel);
            out.push('\n');
        }
    }
    out
}

fn ensure_cookie_file(dir: &Path) {
    if dir.join(COOKIE_FILE).exists() {
        return;
    }
    let _ = fs::write(dir.join(COOKIE_FILE), cookie_selectors(dir));
}

fn scriptlet_resources() -> Vec<adblock::resources::Resource> {
    serde_json::from_str(SCRIPTLETS).unwrap_or_default()
}

fn build_engine(data_dir: &Path, tx: Sender<Built>, force: bool) {
    build_engine_with(data_dir, tx, force, true)
}

fn build_engine_with(data_dir: &Path, tx: Sender<Built>, force: bool, send_cached: bool) {
    let dir = data_dir.join("filters");
    if fs::create_dir_all(&dir).is_err() {
        eprintln!("lumen: blocker: no filter dir at {}", dir.display());
    }
    ensure_cookie_file(&dir);
    for old in OLD_FILES {
        let _ = fs::remove_file(dir.join(old));
    }
    load_danger(&dir);
    let mut sent = false;
    if send_cached && let Ok(bytes) = fs::read(dir.join(ENGINE_FILE)) && !bytes.is_empty() && !force {
        let trackers = read_trackers(&dir.join(TRACKERS_FILE));
        sent = tx.send(Built { bytes, trackers }).is_ok();
    }
    // The first page waits for the matcher: nothing from the network may come before this line.
    load_popup_hosts(&dir);
    refresh_danger(&dir);
    let stale = stale_lists(&dir, SystemTime::now());
    if !force && stale.is_empty() && (sent || !send_cached) {
        return;
    }
    for (name, url) in LISTS {
        let path = dir.join(name);
        let cached = fs::read_to_string(&path).unwrap_or_default();
        if !force && !cached.is_empty() && !stale.contains(name) {
            continue;
        }
        if !fetch_to(url, &path) {
            eprintln!("lumen: blocker: {name} did not download");
        }
    }
    let mut names: Vec<&str> = Vec::new();
    let mut lists: Vec<(String, bool)> = Vec::new();
    for (name, _) in LISTS {
        let Ok(text) = fs::read_to_string(dir.join(name)) else { continue };
        lists.push((text, TRUSTED.contains(name)));
        names.push(name);
    }
    if lists.is_empty() {
        eprintln!("lumen: blocker: no lists at all, nothing gets blocked");
    }
    let bytes = serialize_engine(&lists);
    let named: Vec<(&str, &str)> = names.iter().copied().zip(lists.iter().map(|(t, _)| t.as_str())).collect();
    let trackers = tracker_hosts(&named);
    let _ = fs::write(dir.join(ENGINE_FILE), &bytes);
    write_trackers(&dir.join(TRACKERS_FILE), &trackers);
    let _ = fs::write(dir.join(COOKIE_FILE), cookie_selectors(&dir));
    let _ = tx.send(Built { bytes, trackers });
}

fn fetch_to(url: &str, path: &Path) -> bool {
    let config = ureq::config::Config::builder()
        .timeout_global(Some(NET_TIMEOUT))
        .build();
    let agent = ureq::Agent::new_with_config(config);
    let Ok(mut reply) = agent.get(url).call() else {
        return false;
    };
    let body = match reply.body_mut().read_to_string() {
        Ok(body) if !body.is_empty() => body,
        _ => return false,
    };
    let tmp = path.with_extension("part");
    if fs::write(&tmp, body.as_bytes()).is_err() {
        return false;
    }
    fs::rename(&tmp, path).is_ok()
}

fn cache_is_fresh(stamps: &[Option<SystemTime>], now: SystemTime, max_age: Duration) -> bool {
    if stamps.is_empty() {
        return false;
    }
    stamps.iter().all(|s| {
        s.as_ref()
            .and_then(|t| now.duration_since(*t).ok())
            .is_some_and(|age| age <= max_age)
    })
}

fn list_max_age(text: &str) -> Duration {
    let said = text.lines().take(40).find_map(|l| {
        let rest = l.trim_start_matches(['!', '#', ' ']).strip_prefix("Expires:")?.trim();
        let mut words = rest.split_whitespace();
        let n: u64 = words.next()?.parse().ok()?;
        let unit = words.next().unwrap_or("days").to_ascii_lowercase();
        Some(if unit.starts_with("hour") { n * 3600 } else if unit.starts_with("day") { n * 86_400 } else { return None })
    });
    said.map(Duration::from_secs).unwrap_or(MAX_AGE).clamp(MIN_AGE, MAX_AGE)
}

pub fn list_state(dir: &Path, now: SystemTime) -> (usize, usize, usize) {
    let present = LISTS.iter().filter(|(name, _)| dir.join(name).is_file()).count();
    (present, LISTS.len(), stale_lists(dir, now).len())
}

fn stale_lists(dir: &Path, now: SystemTime) -> Vec<&'static str> {
    LISTS
        .iter()
        .filter(|(name, _)| {
            let path = dir.join(name);
            let stamp = fs::metadata(&path).and_then(|m| m.modified()).ok();
            let head: String = fs::read_to_string(&path).map(|t| t.chars().take(4000).collect()).unwrap_or_default();
            !cache_is_fresh(&[stamp], now, list_max_age(&head))
        })
        .map(|(name, _)| *name)
        .collect()
}

fn scan_popup_hosts(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if !line.contains("$popup") || line.starts_with('!') || line.starts_with("@@") {
            continue;
        }
        let Some(rest) = line.strip_prefix("||") else { continue };
        let host = rest.split(['^', '$']).next().unwrap_or("").split('/').next().unwrap_or("").trim().to_ascii_lowercase();
        if !host.is_empty() {
            out.push(host);
        }
    }
    out
}

fn load_popup_hosts(dir: &Path) {
    let mut set = HashSet::new();
    for (name, _) in LISTS {
        if let Ok(text) = fs::read_to_string(dir.join(name)) {
            set.extend(scan_popup_hosts(&text));
        }
    }
    *POPUP_HOSTS.lock().unwrap_or_else(|e| e.into_inner()) = Some(set);
}

pub fn popup_rule(url: &str) -> bool {
    let host = privacy_stats::host(url);
    if host.is_empty() {
        return false;
    }
    let guard = POPUP_HOSTS.lock().unwrap_or_else(|e| e.into_inner());
    guard.as_ref().is_some_and(|set| host_matches(&host, set))
}

/// One danger list as sorted hashes: whole hosts, single links, and the hosts those links are on.
#[derive(Default)]
struct DangerList {
    hosts: Vec<u64>,
    link_hosts: Vec<u64>,
    links: Vec<u64>,
}

impl DangerList {
    fn read(from: impl BufRead) -> Option<Self> {
        let mut out = Self::default();
        for line in from.split(b'\n') {
            out.add(&String::from_utf8_lossy(&line.ok()?));
        }
        for v in [&mut out.hosts, &mut out.link_hosts, &mut out.links] {
            v.sort_unstable();
            v.dedup();
        }
        Some(out)
    }

    fn add(&mut self, line: &str) {
        let Some(rest) = line.trim().strip_prefix("||") else { return };
        let rule = rest.split('$').next().unwrap_or("").trim_end_matches('^');
        let (host, path) = match rule.find(['/', '?']) {
            Some(at) => (&rule[..at], &rule[at..]),
            None => (rule, ""),
        };
        let host = host.trim().to_ascii_lowercase();
        if host.is_empty() || (!host.contains('.') && host.parse::<std::net::IpAddr>().is_err()) {
            return;
        }
        if path.is_empty() || path == "/" {
            self.hosts.push(host_hash(&host));
            return;
        }
        let key = url_key(&format!("{host}{path}"));
        if let Some((bare, _)) = key.split_once('?') {
            self.links.push(host_hash(bare.trim_end_matches('/')));
        }
        self.links.push(host_hash(&key));
        self.link_hosts.push(host_hash(&privacy_stats::host(&format!("http://{host}"))));
    }

    fn is_whole(&self) -> bool {
        self.hosts.len() + self.links.len() >= MALICIOUS_MIN
    }

    fn save(&self, path: &Path) -> std::io::Result<()> {
        let tmp = path.with_extension("part");
        let mut f = std::io::BufWriter::new(fs::File::create(&tmp)?);
        f.write_all(&(self.hosts.len() as u64).to_le_bytes())?;
        f.write_all(&(self.link_hosts.len() as u64).to_le_bytes())?;
        for h in self.hosts.iter().chain(&self.link_hosts).chain(&self.links) {
            f.write_all(&h.to_le_bytes())?;
        }
        f.into_inner().map_err(|e| e.into_error())?;
        fs::rename(&tmp, path)
    }
}

// The links stay on disk: one list alone has 330,000 of them, 2.7 MB.
struct Links {
    file: fs::File,
    at: u64,
    n: u64,
}

impl Links {
    fn has(&self, hash: u64) -> bool {
        let (mut lo, mut hi) = (0, self.n);
        let mut b = [0u8; 8];
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if self.file.seek_read(&mut b, self.at + mid * 8).ok() != Some(8) {
                return false;
            }
            match u64::from_le_bytes(b).cmp(&hash) {
                std::cmp::Ordering::Equal => return true,
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
            }
        }
        false
    }
}

struct Danger {
    hosts: Vec<u64>,
    link_hosts: Vec<u64>,
    links: Vec<Links>,
}

impl Danger {
    fn open(paths: impl Iterator<Item = PathBuf>) -> Self {
        let mut d = Danger { hosts: Vec::new(), link_hosts: Vec::new(), links: Vec::new() };
        for p in paths {
            let _ = d.add(&p);
        }
        for v in [&mut d.hosts, &mut d.link_hosts] {
            v.sort_unstable();
            v.dedup();
            v.shrink_to_fit();
        }
        d
    }

    fn add(&mut self, path: &Path) -> std::io::Result<()> {
        let mut file = fs::File::open(path)?;
        let words = file.metadata()?.len() / 8;
        let mut head = [0u8; 16];
        file.read_exact(&mut head)?;
        let (h, l) = (u64::from_le_bytes(head[..8].try_into().unwrap_or_default()), u64::from_le_bytes(head[8..].try_into().unwrap_or_default()));
        let at = h.checked_add(l).and_then(|n| n.checked_add(2)).filter(|n| *n <= words).ok_or(std::io::ErrorKind::InvalidData)?;
        let mut held = vec![0u8; ((h + l) * 8) as usize];
        file.read_exact(&mut held)?;
        let mut held = held.as_chunks::<8>().0.iter().map(|c| u64::from_le_bytes(*c));
        self.hosts.extend(held.by_ref().take(h as usize));
        self.link_hosts.extend(held);
        self.links.push(Links { file, at: at * 8, n: words - at });
        Ok(())
    }

    fn lists(&self, url: &str, host: &str) -> bool {
        if host_matches_hashed(host, &self.hosts) {
            return true;
        }
        if self.link_hosts.binary_search(&host_hash(host)).is_err() {
            return false;
        }
        let key = url_key(url);
        let bare = key.split('?').next().unwrap_or(&key).trim_end_matches('/');
        self.links.iter().any(|l| l.has(host_hash(&key)) || l.has(host_hash(bare)))
    }
}

fn url_key(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let rest = rest.split('#').next().unwrap_or(rest);
    rest.trim_end_matches('/').to_ascii_lowercase()
}

fn fetch_danger(url: &str) -> Option<DangerList> {
    let config = ureq::config::Config::builder().timeout_global(Some(NET_TIMEOUT)).build();
    let mut reply = ureq::Agent::new_with_config(config).get(url).call().ok()?;
    let list = DangerList::read(BufReader::new(reply.body_mut().with_config().limit(MALICIOUS_MAX_BODY).reader()))?;
    list.is_whole().then_some(list)
}

pub fn danger_host(url: &str) -> bool {
    let host = privacy_stats::host(url);
    if host.is_empty() {
        return false;
    }
    if DANGER_PASS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|s| s.contains(&host)) {
        return false;
    }
    DANGER.lock().unwrap_or_else(|e| e.into_inner()).lists(url, &host)
}

pub fn danger_pass(url: &str) {
    let host = privacy_stats::host(url);
    if !host.is_empty() {
        DANGER_PASS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashSet::new).insert(host);
    }
}

fn host_matches(host: &str, set: &HashSet<String>) -> bool {
    let host = host.trim_end_matches('.');
    if set.contains(host) {
        return true;
    }
    let mut rest = host;
    while let Some((_, tail)) = rest.split_once('.') {
        if tail.is_empty() {
            break;
        }
        if set.contains(tail) {
            return true;
        }
        rest = tail;
    }
    false
}

fn host_matches_hashed(host: &str, hashes: &[u64]) -> bool {
    let mut rest = host.trim_end_matches('.');
    loop {
        if rest.is_empty() {
            return false;
        }
        if hashes.binary_search(&host_hash(rest)).is_ok() {
            return true;
        }
        match rest.split_once('.') {
            Some((_, tail)) => rest = tail,
            None => return false,
        }
    }
}

fn load_danger(dir: &Path) {
    let d = Danger::open(MALICIOUS.iter().map(|(name, _)| dir.join(name)));
    *DANGER.lock().unwrap_or_else(|e| e.into_inner()) = d;
}

fn refresh_danger(dir: &Path) {
    let mut new = false;
    for (name, url) in MALICIOUS {
        let path = dir.join(name);
        let stamp = fs::metadata(&path).and_then(|m| m.modified()).ok();
        if !cache_is_fresh(&[stamp], SystemTime::now(), MALICIOUS_MAX_AGE) {
            let saved = fetch_danger(url).is_some_and(|l| l.save(&path).is_ok());
            if !saved {
                eprintln!("lumen: blocker: {name} did not download");
            }
            new |= saved;
        }
    }
    if new {
        load_danger(dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine(rules: &[&str]) -> adblock::Engine {
        let mut set = adblock::FilterSet::new(false);
        for rule in rules {
            set.add_filter_list((*rule).to_string(), adblock::lists::ParseOptions::default());
        }
        adblock::Engine::new_with_filter_set(set)
    }

    fn blocks(e: &adblock::Engine, url: &str, source: &str, kind: &str) -> bool {
        let Ok(req) = adblock::request::Request::new(url, source, kind, "GET") else {
            return false;
        };
        e.check_network_request(&req).should_block()
    }

    #[test]
    fn three_rules_block_ads_and_not_the_page() {
        let e = engine(&[
            "||ads.example.com^",
            "@@||ads.example.com^$domain=example.org",
            "@@||site.com^",
        ]);
        assert!(blocks(&e, "https://ads.example.com/x.js", "https://site.com", "script"));
        assert!(!blocks(&e, "https://site.com/app.js", "https://site.com", "script"));
        assert!(!blocks(&e, "https://ads.example.com/x.js", "https://example.org", "script"));
    }

    #[test]
    fn contexts_map_to_request_types() {
        assert_eq!(map_context(COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT), Some("script"));
        assert_eq!(map_context(COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE), Some("image"));
        assert_eq!(map_context(COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET), Some("stylesheet"));
        assert_eq!(map_context(COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST), Some("xmlhttprequest"));
        assert_eq!(map_context(COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH), Some("xmlhttprequest"));
        assert_eq!(map_context(COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT), Some("font"));
        assert_eq!(map_context(COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA), Some("media"));
        assert_eq!(map_context(COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET), Some("websocket"));
        assert_eq!(map_context(COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING), Some("ping"));
        assert_eq!(map_context(COREWEBVIEW2_WEB_RESOURCE_CONTEXT_OTHER), Some("other"));
        assert_eq!(map_context(COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT), None);
    }

    #[test]
    fn a_list_keeps_as_long_as_it_says_within_bounds() {
        assert_eq!(list_max_age("! Title: x\n! Expires: 8 hours\n"), Duration::from_secs(8 * 3600));
        assert_eq!(list_max_age("! Expires: 5 days\n"), MAX_AGE, "never longer than four days");
        assert_eq!(list_max_age("! Expires: 4 days (update frequency)\n"), MAX_AGE);
        assert_eq!(list_max_age("! Expires: 1 hours\n"), MIN_AGE, "never shorter than six hours");
        assert_eq!(list_max_age("[Adblock Plus 2.0]\n! nothing said\n"), MAX_AGE);
    }

    #[test]
    fn stale_lists_say_so() {
        let now = std::time::UNIX_EPOCH + Duration::from_secs(1_000_000);
        let stamps = [Some(now)];
        assert!(cache_is_fresh(&stamps, now, MAX_AGE));
        assert!(cache_is_fresh(&stamps, now + MAX_AGE, MAX_AGE));
        assert!(!cache_is_fresh(&stamps, now + MAX_AGE + Duration::from_secs(1), MAX_AGE));
        assert!(!cache_is_fresh(&stamps, now - Duration::from_secs(1), MAX_AGE));
        assert!(!cache_is_fresh(&[None], now, MAX_AGE));
        assert!(!cache_is_fresh(&[Some(now), None], now, MAX_AGE));
        assert!(!cache_is_fresh(&[], now, MAX_AGE));
    }

    #[test]
    fn cosmetic_rules_reach_the_page() {
        let e = engine(&["example.com##.cookie-wall", "##.ad-banner", "example.com#@#.ad-banner", "||x.com^$removeparam=ref"]);
        let res = e.url_cosmetic_resources("https://example.com/a");
        assert!(res.hide_selectors.contains(".cookie-wall"));
        let generic = e.hidden_class_id_selectors(["ad-banner"], [] as [&str; 0], &HashSet::new());
        assert_eq!(generic, vec![".ad-banner".to_string()]);
        assert!(e.hidden_class_id_selectors(["ad-banner"], [] as [&str; 0], &res.exceptions).is_empty());
        let req = adblock::request::Request::new("https://x.com/p?ref=tw&id=1", "https://x.com/p?ref=tw&id=1", "document", "GET").unwrap();
        assert_eq!(e.check_network_request(&req).rewritten_url.as_deref(), Some("https://x.com/p?id=1"));
    }

    #[test]
    fn scriptlets_need_trust_and_resolve() {
        assert!(scriptlet_resources().len() > 100, "the vendored scriptlets parse");
        let rule = "www.youtube.com##+js(trusted-rpfr, '\"adPlacements\"', '\"no_ads\"', player?)\nexample.com##+js(set-constant, foo, true)";
        for (trusted, want) in [(true, true), (false, false)] {
            let mut e = adblock::Engine::new_with_filter_set(adblock::FilterSet::new(false));
            e.deserialize(&serialize_engine(&[(rule.into(), trusted)])).unwrap();
            e.use_resources(scriptlet_resources());
            let yt = e.url_cosmetic_resources("https://www.youtube.com/watch?v=x").injected_script;
            assert_eq!(yt.contains("trustedReplaceFetchResponse("), want, "trusted={trusted}");
            assert!(e.url_cosmetic_resources("https://example.com/").injected_script.contains("setConstant("));
        }
    }

    #[test]
    fn engine_survives_a_round_trip() {
        let bytes = serialize_engine(&[("||ads.example.com^".into(), false)]);
        let mut e = adblock::Engine::new_with_filter_set(adblock::FilterSet::new(false));
        e.deserialize(&bytes).expect("serialized matcher loads");
        assert!(blocks(&e, "https://ads.example.com/x.js", "https://site.com", "script"));
        assert!(!blocks(&e, "https://site.com/app.js", "https://site.com", "script"));
    }

    #[test]
    fn a_blocked_request_says_ad_or_tracker() {
        let bytes = serialize_engine(&[("||ads.example.com^".into(), false), ("||track.example.org^".into(), false)]);
        let mut e = adblock::Engine::new_with_filter_set(adblock::FilterSet::new(false));
        e.deserialize(&bytes).expect("matcher loads");
        let trackers = tracker_hosts(&[("easylist.txt", "||ads.example.com^"), ("easyprivacy.txt", "||track.example.org^$third-party\n/pixel.gif?\n@@||ok.example.org^")]);
        assert_eq!(trackers.len(), 1, "only the tracker list's host rule goes in");
        let (tx, rx) = channel();
        let b = Blocker {
            dir: PathBuf::from("."),
            on: Cell::new(true),
            cosmetic: Cell::new(true),
            off: RefCell::new(Vec::new()),
            blocked: Cell::new(0),
            engine: RefCell::new(Some(e)),
            rx: RefCell::new(rx),
            trackers: RefCell::new(trackers),
            cookies: RefCell::new(None),
            gpc: Cell::new(false),
            next_check: Cell::new(std::time::Instant::now()),
            waited: Cell::new(false),
        };
        assert_eq!(b.check("https://ads.example.com/x.js", "https://site.com", "script"), Some(Cat::Ads));
        assert_eq!(b.check("https://track.example.org/p", "https://site.com", "image"), Some(Cat::Trackers));
        assert_eq!(b.check("https://site.com/app.js", "https://site.com", "script"), None, "the page is let through");
        b.set_off_sites(&["site.com".to_string()]);
        assert_eq!(b.check("https://ads.example.com/x.js", "https://site.com", "script"), None, "the site's own switch stops it");
        assert_eq!(b.check("https://ads.example.com/x.js", "https://www.site.com/sub", "script"), None, "its www host too");
        assert_eq!(b.check("https://ads.example.com/x.js", "https://other.com", "script"), Some(Cat::Ads), "other sites still block");
        b.set_off_sites(&[]);
        assert_eq!(b.check("https://ads.example.com/x.js", "https://site.com", "script"), Some(Cat::Ads), "switch off again, blocking is back");
        drop(tx);
        *b.trackers.borrow_mut() = Vec::new();
        assert_eq!(b.check("https://track.example.org/p", "https://site.com", "image"), Some(Cat::Other));
    }

    #[test]
    fn a_site_off_covers_the_site_and_its_subdomains() {
        let off = vec!["example.com".to_string()];
        assert!(site_off(&off, "example.com"));
        assert!(site_off(&off, "www.example.com"));
        assert!(site_off(&off, "a.b.example.com"));
        assert!(!site_off(&off, "notexample.com"), "no dot boundary, so not the site");
        assert!(!site_off(&off, "example.org"));
        let none: Vec<String> = Vec::new();
        assert!(!site_off(&none, "example.com"), "an empty list leaves blocking on");
        let one = vec!["mail.example.com".to_string()];
        assert!(site_off(&one, "example.com"));
        assert!(site_off(&one, "www.example.com"));
        assert!(!site_off(&one, "other.example.com"));
    }

    #[test]
    fn a_site_key_strips_www_case_and_port_once() {
        assert_eq!(site_key("www.Example.COM"), "example.com");
        assert_eq!(site_key("example.com."), "example.com");
        assert_eq!(site_key("example.com:8080"), "example.com");
        assert_eq!(site_key("host:8080"), "host", "the port is not part of the site");
        assert_eq!(site_key("[::1]:8080"), "::1");
        assert_eq!(site_key("::1"), "::1", "keying an already-keyed host changes nothing");
    }

    #[test]
    fn a_subdomain_of_a_tracker_is_a_tracker() {
        let t = tracker_hosts(&[("easyprivacy.txt", "||doubleclick.net^")]);
        assert_eq!(classify("https://stats.g.doubleclick.net:443/x?y", &t), Cat::Trackers);
        assert_eq!(classify("https://doubleclick.net/", &t), Cat::Trackers);
        assert_eq!(classify("https://notdoubleclick.net/", &t), Cat::Ads);
        assert_eq!(classify("https://example.com/", &t), Cat::Ads);
    }

    #[test]
    fn the_tracker_table_survives_disk() {
        let dir = std::env::temp_dir().join(format!("lumen-trackers-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let path = dir.join(TRACKERS_FILE);
        let t = tracker_hosts(&[("easyprivacy.txt", "||a.example^\n||b.example^")]);
        write_trackers(&path, &t);
        assert_eq!(read_trackers(&path), t);
        assert!(read_trackers(&dir.join("missing.bin")).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn lists_split_into_ads_and_trackers() {
        assert_eq!(list_cat("easylist.txt"), Cat::Ads);
        assert_eq!(list_cat("ublock.txt"), Cat::Ads);
        assert_eq!(list_cat("quick-fixes.txt"), Cat::Ads);
        assert_eq!(list_cat("easyprivacy.txt"), Cat::Trackers);
        assert_eq!(list_cat("privacy-ublock.txt"), Cat::Trackers);
        assert_eq!(list_cat("cookies-ublock.txt"), Cat::Trackers);
        assert_eq!(list_cat("unbreak.txt"), Cat::Other);
        assert_eq!(list_cat("something-new.txt"), Cat::Other);
    }

    #[test]
    fn a_response_says_what_it_is() {
        assert_eq!(kind_of_content_type("application/javascript; charset=utf-8"), "script");
        assert_eq!(kind_of_content_type("text/javascript"), "script");
        assert_eq!(kind_of_content_type("image/webp"), "image");
        assert_eq!(kind_of_content_type("font/woff2"), "font");
        assert_eq!(kind_of_content_type("application/font-woff"), "font");
        assert_eq!(kind_of_content_type("video/mp4"), "media");
        assert_eq!(kind_of_content_type("audio/mpeg"), "media");
        assert_eq!(kind_of_content_type("application/json"), "xmlhttprequest");
        assert_eq!(kind_of_content_type("application/vnd.api+json"), "xmlhttprequest");
        assert_eq!(kind_of_content_type("text/html"), "other");
        assert_eq!(kind_of_content_type("text/css"), "other");
        assert_eq!(kind_of_content_type(""), "other");
    }

    #[test]
    fn cookie_lists_leave_a_tally_of_their_selectors() {
        let dir = std::env::temp_dir().join(format!("lumen-cookies-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("cookies-ublock.txt"), "! comment\nnews.com##.cookie-wall\nnews.com###onetrust-banner\n##.gdpr-modal\nnews.com#@#.cookie-wall\nnews.com#?#.banner:has(> .x)\nnews.com####ad-id\n").unwrap();
        fs::write(dir.join("cookies-easylist.txt"), "shop.com##.consent-bar\n").unwrap();
        let out = cookie_selectors(&dir);
        let set: HashSet<&str> = out.lines().collect();
        assert!(set.contains(".cookie-wall"));
        assert!(set.contains("#onetrust-banner"));
        assert!(set.contains(".gdpr-modal"));
        assert!(set.contains(".consent-bar"));
        assert_eq!(set.len(), 4, "no comments, exceptions, procedural rules or removes: {set:?}");
        ensure_cookie_file(&dir);
        assert!(dir.join(COOKIE_FILE).exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn popup_rules_leave_their_hosts_behind() {
        let text = concat!(
            "! comment\n",
            "||ads.example.com^$popup\n",
            "||track.example.org^$popup,domain=news.com\n",
            "@@||good.example.com^$popup\n",
            "|http://plain.example.com^$popup\n",
            "||noanchor.example.com\n",
            "||path.example.com/path^$popup\n",
        );
        let set: HashSet<String> = scan_popup_hosts(text).into_iter().collect();
        assert!(set.contains("ads.example.com"));
        assert!(set.contains("track.example.org"));
        assert!(set.contains("path.example.com"), "a path under the host still names the host");
        assert!(!set.contains("good.example.com"), "an exception does not open the door");
        assert!(!set.contains("plain.example.com"), "no || anchor means no host to match");
        assert!(!set.contains("noanchor.example.com"), "a rule with no $popup is not a popup rule");
    }

    #[test]
    fn a_listed_host_stops_its_subdomains_at_a_label_boundary() {
        let mut set = HashSet::new();
        set.insert("example.com".to_string());
        set.insert("ads.tracker.net".to_string());
        assert!(host_matches("example.com", &set));
        assert!(host_matches("sub.example.com", &set));
        assert!(host_matches("a.b.example.com", &set));
        assert!(host_matches("ads.tracker.net", &set));
        assert!(host_matches("sub.ads.tracker.net", &set));
        assert!(!host_matches("notexample.com", &set), "a suffix that is not a label does not match");
        assert!(!host_matches("badexample.com", &set));
        assert!(!host_matches("example.org", &set));
        assert!(!host_matches("", &set));
        assert!(host_matches("example.com.", &set));
    }

    #[test]
    fn malicious_lists_hold_hosts_and_junk_falls_out() {
        let text = concat!(
            "! Title: Malicious\n",
            "[Adblock Plus 2.0]\n",
            "||bad.example.com^$all\n",
            "||worse.example.org^$all,important\n",
            "||192.168.1.10^$all\n",
            "||path.example.net/malware^$all\n",
            "||nodot^$all\n",
            "||\n",
            "\n",
        );
        let list = DangerList::read(text.as_bytes()).unwrap();
        let has = |h: &str| list.hosts.contains(&host_hash(h));
        assert!(has("bad.example.com"));
        assert!(has("worse.example.org"));
        assert!(has("192.168.1.10"), "an address on the list is kept");
        assert!(!has("path.example.net"), "a link rule never lists its whole host");
        assert_eq!(list.links, vec![host_hash("path.example.net/malware")], "it lists that one link");
        assert!(!has("nodot"), "a name with no dot is not a host");
        assert_eq!(list.hosts.len(), 3, "junk never lands");
    }

    fn danger_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lumen-danger-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_listed_link_does_not_take_its_site_down() {
        let dir = danger_dir("links");
        let a = "||google.com/amp/lnkd.in/gGdeKNQk^$all\n||docs.google.com/forms/d/e/1FAIp/viewform?usp=sf_link^$all\n||evil.example^$all\n";
        let b = "||203.0.113.9:8080/bin.sh^$all\n||www.shop.example/x.exe^$all\n";
        for (name, text) in [("a.bin", a), ("b.bin", b)] {
            DangerList::read(text.as_bytes()).unwrap().save(&dir.join(name)).unwrap();
        }
        let d = Danger::open(["a.bin", "b.bin", "missing.bin"].iter().map(|n| dir.join(n)));
        assert_eq!(d.hosts.len(), 1);
        let danger = |url: &str| d.lists(url, &privacy_stats::host(url));
        assert!(!danger("https://www.google.com/js/th/9p33isomN4Qopy3MPslGwbR6Aph0aF9ErFVaksMLY0k.js"));
        assert!(!danger("https://accounts.google.com/ServiceLogin"));
        assert!(!danger("https://docs.google.com/document/d/mine/edit"));
        assert!(danger("https://google.com/amp/lnkd.in/gGdeKNQk"), "the listed link itself");
        assert!(danger("https://docs.google.com/forms/d/e/1FAIp/viewform?usp=sf_link"));
        assert!(danger("https://docs.google.com/forms/d/e/1FAIp/viewform?usp=other"), "the link with another query");
        assert!(danger("https://sub.evil.example/x"), "a listed host and what is under it");
        assert!(danger("http://203.0.113.9:8080/bin.sh"), "a link on a port, from the second list");
        assert!(!danger("http://203.0.113.9/other"));
        assert!(danger("https://www.shop.example/x.exe"));
        drop(d);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_stub_is_not_a_list() {
        let stub = "||only-one.example.com^$all\n";
        assert!(!DangerList::read(stub.as_bytes()).unwrap().is_whole(), "one host is not the list");
        let big: String = (0..MALICIOUS_MIN).map(|i| format!("||h{i}.example.com^$all\n")).collect();
        assert!(DangerList::read(big.as_bytes()).unwrap().is_whole());
    }

    #[test]
    fn a_new_danger_list_replaces_one_in_use_and_a_cut_one_is_refused() {
        let dir = danger_dir("swap");
        let path = dir.join("list.bin");
        let list = |text: &str| DangerList::read(text.as_bytes()).unwrap();
        list("||a.example/one^$all\n").save(&path).unwrap();
        let old = Danger::open([path.clone()].into_iter());
        assert!(old.lists("https://a.example/one", "a.example"));
        list("||a.example/two^$all\n").save(&path).expect("the file is open, and is still replaced");
        let new = Danger::open([path.clone()].into_iter());
        assert!(new.lists("https://a.example/two", "a.example"));
        assert!(!new.lists("https://a.example/one", "a.example"));
        drop((old, new));
        fs::write(&path, [255u8; 40]).unwrap();
        assert!(Danger::open([path.clone()].into_iter()).links.is_empty());
        fs::write(&path, [1u8; 9]).unwrap();
        assert!(Danger::open([path].into_iter()).links.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_public_doors_answer_for_hosts_and_passes() {
        *POPUP_HOSTS.lock().unwrap() = Some(["popup.example.com".to_string()].into_iter().collect());
        DANGER.lock().unwrap().hosts = vec![host_hash("evil.example.com")];
        assert!(popup_rule("https://popup.example.com/"));
        assert!(popup_rule("https://sub.popup.example.com/"));
        assert!(!popup_rule("https://safe.example.com/"));
        assert!(danger_host("https://evil.example.com/"));
        assert!(danger_host("https://login.evil.example.com/"));
        assert!(!danger_host("https://ok.example.com/"));
        danger_pass("https://evil.example.com/");
        assert!(!danger_host("https://evil.example.com/"), "the pass silences the host");
        assert!(danger_host("https://other.evil.example.com/"), "only that host, not its parent");
        *POPUP_HOSTS.lock().unwrap() = None;
        DANGER.lock().unwrap().hosts = Vec::new();
        *DANGER_PASS.lock().unwrap() = None;
    }
}
