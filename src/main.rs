#![windows_subsystem = "windows"]

mod address;
mod archive;
mod aria;
mod agent;
mod agent_doctor;
mod agent_policy;
mod agentkit;
mod agent_result;
mod agent_tasks;
mod agent_consent;
mod aloud;
mod backdrop;
mod blocker;
mod bookmarks;
mod bugreport;
mod changelog;
mod checksum;
mod crashlog;
mod bundle;
mod chrome;
mod crypt;
mod defaultapp;
mod dns;
mod doctor;
mod embeds;
mod engine;
mod extlink;
mod favicons;
mod glance;
mod handoff;
mod hello;
mod journal;
mod kdbx;
mod lang;
mod launch;
mod library;
mod logins;
mod monitor;
mod mru;
mod pacing;
mod pagekit;
mod passwords;
mod privacy_stats;
mod popup;
mod progress;
mod picture;
mod pins;
mod secret;
mod recall;
mod runs;
#[cfg(feature = "servo")]
mod servo_engine;
mod share;
mod share_sync;
mod slim;
mod split;
mod stage;
mod watch;
mod translate;
mod autofill;
mod autoplay;
mod folders;
mod forget;
mod hide;
mod update;
mod upnp;
mod userscripts;
mod video;
mod workspaces;
mod store;
mod sites;
mod sync;
mod tabsearch;
mod sitefavs;
mod speeddial;
mod sponsorblock;
mod trackers;

use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use tao::{
    dpi::{LogicalPosition, LogicalSize},
    event::{DeviceEvent, ElementState, Event, StartCause, WindowEvent},
    keyboard::{KeyCode, ModifiersState},
    event_loop::{ControlFlow, DeviceEventFilter, EventLoopBuilder, EventLoopWindowTarget},
    platform::windows::{IconExtWindows, WindowBuilderExtWindows, WindowExtWindows},
    window::{Fullscreen, Icon, ResizeDirection, Theme as WinTheme, WindowBuilder},
};
use windows::Win32::Foundation::HWND;
use wry::{MemoryUsageLevel, Rect, WebView, WebViewExtWindows};

use engine::{Action, Ctx, Ev};
use store::{ArchivedTab, SavedTab, Session, Settings};

const TICK: Duration = Duration::from_secs(3);
const SEALED: &str = "Windows will not open the password file. It was made by another Windows user.";
const NOT_SAVED: &str = "The password file could not be written. Nothing was changed.";
const LOGIN_ASK: Duration = Duration::from_secs(90);
const LOGIN_OPEN: Duration = Duration::from_secs(120);
const LOGIN_SHOWN: Duration = Duration::from_secs(60);
const COPIED_FOR: Duration = Duration::from_secs(60);
const FILL_CALM: Duration = Duration::from_millis(400);
const ARCHIVE_TICK: Duration = Duration::from_secs(60);
const MAX_ARCHIVED: usize = 200;
const STAGE_IDLE: Duration = Duration::from_secs(30);
const METADATA_PATIENCE: Duration = Duration::from_secs(120);
const MAGNET_SETTLE: Duration = Duration::from_millis(400);
const TRIM_AFTER: Duration = Duration::from_secs(30);
const WATCH_TRIM_AWAY: Duration = Duration::from_secs(15);
const WATCH_POLL: Duration = Duration::from_secs(1);
const IDLE_TICK: Duration = Duration::from_secs(30);
const MEM_TICK: Duration = Duration::from_secs(5);
const MAX_CLOSED: usize = 25;
const MAX_ESSENTIALS: usize = 12;
const SAMPLE: Duration = Duration::from_millis(1000);
const SAMPLE_FIRST: Duration = Duration::from_millis(400);
const TAB_MEM_EVERY: Duration = Duration::from_secs(60);
const HEAVY_MEM: u64 = 500 * 1024 * 1024;
const HEAVY_AFTER: Duration = Duration::from_secs(300);
const NEVER: Duration = Duration::from_secs(100 * 365 * 24 * 3600);
const NET_WINDOW: usize = 5;
const LENT_SHOW: Duration = Duration::from_secs(8);

/// An agent that waits for the person. `auto`: a login, which Lumen can see is finished.
struct Handoff {
    tab: u64,
    who: String,
    message: String,
    auto: bool,
    reply: std::sync::mpsc::Sender<Result<Value, String>>,
}

struct Lent {
    tab: u64,
    session: String,
    name: String,
    at: Instant,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Panel {
    None,
    Settings,
    Control,
    Downloads,
    History,
    Bookmarks,
    Drive,
    Report,
    Dashboard,
    Sites,
    Changes,
    Bug,
    Doctor,
    Passwords,
}

impl Panel {
    fn live(self) -> bool {
        matches!(self, Panel::Control | Panel::Dashboard)
    }

    fn name(self) -> &'static str {
        match self {
            Panel::None => "none",
            Panel::Settings => "settings",
            Panel::Control => "control",
            Panel::Downloads => "downloads",
            Panel::History => "history",
            Panel::Bookmarks => "bookmarks",
            Panel::Drive => "drive",
            Panel::Report => "report",
            Panel::Dashboard => "dashboard",
            Panel::Sites => "sites",
            Panel::Passwords => "passwords",
            Panel::Changes => "changes",
            Panel::Bug => "bugreport",
            Panel::Doctor => "doctor",
        }
    }
}

fn clean_line(line: &str) -> String {
    let mut out = String::new();
    let mut in_escape = false;
    for c in line.chars() {
        if c == '\u{1b}' {
            in_escape = true;
            continue;
        }
        if in_escape {
            if c.is_ascii_alphabetic() {
                in_escape = false;
            }
            continue;
        }
        if !c.is_control() || c == '\t' {
            out.push(c);
        }
    }
    out.trim_end().to_string()
}

fn drive_pipe(pipe: impl std::io::Read + Send + 'static, out: Arc<Mutex<std::collections::VecDeque<String>>>, done: Arc<AtomicBool>) {
    let reader = std::io::BufReader::new(pipe);
    for line in std::io::BufRead::lines(reader).map_while(Result::ok) {
        let line = clean_line(&line);
        if line.is_empty() {
            continue;
        }
        let mut q = out.lock().unwrap_or_else(|e| e.into_inner());
        if q.len() >= 400 {
            q.pop_front();
        }
        q.push_back(line);
    }
    done.store(true, Ordering::Relaxed);
}

struct Drive {
    name: String,
    task: String,
    child: std::process::Child,
    out: std::sync::Arc<std::sync::Mutex<std::collections::VecDeque<String>>>,
    finished: std::sync::Arc<std::sync::atomic::AtomicBool>,
    started: Instant,
    session: Option<String>,
    paused: bool,
    exit: Option<i32>,
}

impl Drive {
    fn ago(&self) -> String {
        let s = self.started.elapsed().as_secs();
        if s < 60 { format!("{s}s") } else if s < 3600 { format!("{}m", s / 60) } else { format!("{}h {:02}m", s / 3600, (s % 3600) / 60) }
    }
}

#[derive(Clone, PartialEq)]
struct Fill {
    tab: u64,
    field: autofill::Field,
    /// Which login, its name, and its site when it is not this one.
    rows: Vec<(u64, String, String)>,
    strong: bool,
}

/// A picture being taken.
struct Shoot {
    run: u64,
    tab: u64,
    part: picture::Part,
    back: Option<[f64; 2]>,
    parts: std::collections::VecDeque<Value>,
    to: Option<std::sync::mpsc::Sender<String>>,
}

#[derive(Clone, Copy, Debug)]
enum LoginWant {
    Show(u64),
    Copy(u64),
    Edit(u64),
    Out,
}

/// What the Passwords page holds, only while it is open.
#[derive(Default)]
struct LoginPage {
    view: Rc<chrome::logins::LoginView>,
    want: Option<LoginWant>,
    /// Windows Hello said yes: good for a while, on this page.
    yes: Option<Instant>,
    shown: Option<(u64, Instant)>,
}

struct LoginAsk {
    login: autofill::Try,
    /// The one to change. None: a new one.
    old: Option<u64>,
    at: Instant,
}

struct Tab {
    id: u64,
    url: String,
    title: String,
    favicon: String,
    loading: bool,
    back: bool,
    fwd: bool,
    pinned: bool,
    pin_url: String,
    essential: bool,
    idle_ms: u64,
    idle_at: Option<Instant>,
    audio: bool,
    muted: bool,
    error_shown: bool,
    asks_n: u32,
    asks_off: bool,
    call: bool,
    /// One of its videos is in the small window. `float_ours`: Lumen put it there when the tab was left.
    float: bool,
    float_ours: bool,
    suspended: bool,
    trimmed: bool,
    agent: bool,
    crashed: bool,
    reader: Option<String>,
    translated: Option<String>,
    translating: bool,
    popup: bool,
    opener: Option<u64>,
    workspace: usize,
    private: bool,
    burn_at: Option<Instant>,
    /// Where its video stood: address, position, length. Used when the page was dropped and comes back.
    spot: Option<(String, f64, f64)>,
    /// Where the person was before the page was loaded again to free its memory.
    place: Option<(String, Value)>,
    dropped: bool,
    owner: String,
    owner_name: String,
    folder: String,
    shut: bool,
    profile: String,
    downloads: String,
    own_env: bool,
    agent_ok: Option<String>,
    locked: bool,
    unlocked: bool,
    view: Option<WebView>,
    #[cfg(feature = "servo")]
    servo: Option<servo_engine::Page>,
    hidden_at: Option<Instant>,
    last_nav: Option<(bool, i32, i32)>,
    nav_to: String,
    stage_idle: bool,
    nav_pending: Option<Instant>,
    nav_started: bool,
    visible: bool,
    typed: Option<Typed>,
    zoom: u32,
    zoom_set: Option<u32>,
    no_https: Option<String>,
    no_danger: Option<String>,
}

#[derive(Clone, Copy)]
struct SleepState {
    audio: bool,
    call: bool,
    trimmed: bool,
    suspended: bool,
    pinned: bool,
    heavy: bool,
}

struct Unloadable {
    shown: bool,
    live: bool,
    pinned: bool,
    audio: bool,
    call: bool,
    agent_busy: bool,
    hidden_at: Option<Instant>,
}

fn unload_victim(tabs: &[Unloadable], now: Instant) -> Option<usize> {
    oldest_hidden(tabs, now, false)
}

// When Windows itself is short, a hidden pin may go too: it keeps its pin and comes back on a click.
fn low_memory_victim(tabs: &[Unloadable], now: Instant) -> Option<usize> {
    oldest_hidden(tabs, now, false).or_else(|| oldest_hidden(tabs, now, true))
}

fn oldest_hidden(tabs: &[Unloadable], now: Instant, pins: bool) -> Option<usize> {
    tabs.iter()
        .enumerate()
        .filter(|(_, t)| t.live && t.hidden_at.is_some() && !t.shown && t.pinned == pins && !t.audio && !t.call && !t.agent_busy)
        .min_by_key(|(_, t)| t.hidden_at.unwrap_or(now))
        .map(|(i, _)| i)
}

const POWER_EVERY: Duration = Duration::from_secs(30);
const LOW_MEMORY_EVERY: Duration = Duration::from_secs(5);

fn on_battery() -> bool {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut p = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut p) }.is_err() {
        return false;
    }
    p.ACLineStatus == 0 || p.SystemStatusFlag & 1 != 0
}

thread_local! {
    static FRONT: std::cell::RefCell<Option<(isize, tao::event_loop::EventLoopProxy<Ev>)>> = const { std::cell::RefCell::new(None) };
}

// Windows calls this on the UI thread whenever another window comes to the front: no polling.
fn watch_front(window: HWND, proxy: tao::event_loop::EventLoopProxy<Ev>) -> bool {
    use windows::Win32::UI::Accessibility::SetWinEventHook;
    use windows::Win32::UI::WindowsAndMessaging::{EVENT_SYSTEM_FOREGROUND, GetForegroundWindow, WINEVENT_OUTOFCONTEXT};
    FRONT.with(|f| *f.borrow_mut() = Some((window.0 as isize, proxy)));
    let hook = unsafe { SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(front_changed), 0, 0, WINEVENT_OUTOFCONTEXT) };
    if hook.is_invalid() {
        return true;
    }
    is_ours(unsafe { GetForegroundWindow() })
}

fn is_ours(hwnd: HWND) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GA_ROOTOWNER, GetAncestor, GetWindowThreadProcessId};
    if hwnd.is_invalid() {
        return false;
    }
    let root = unsafe { GetAncestor(hwnd, GA_ROOTOWNER) };
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(if root.is_invalid() { hwnd } else { root }, Some(&mut pid)) };
    pid == std::process::id() || FRONT.with(|f| f.borrow().as_ref().is_some_and(|(w, _)| *w == root.0 as isize))
}

unsafe extern "system" fn front_changed(
    _hook: windows::Win32::UI::Accessibility::HWINEVENTHOOK,
    _event: u32,
    hwnd: HWND,
    _object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    let ours = is_ours(hwnd);
    FRONT.with(|f| {
        if let Some((_, p)) = f.borrow().as_ref() {
            let _ = p.send_event(Ev::Front(ours));
        }
    });
}

fn watch_low_memory(proxy: tao::event_loop::EventLoopProxy<Ev>) {
    use windows::Win32::System::{
        Memory::{CreateMemoryResourceNotification, LowMemoryResourceNotification},
        Threading::{INFINITE, WaitForSingleObject},
    };
    let Ok(h) = (unsafe { CreateMemoryResourceNotification(LowMemoryResourceNotification) }) else { return };
    let h = h.0 as isize;
    let _ = std::thread::Builder::new().name("lumen-lowmem".into()).spawn(move || {
        let h = windows::Win32::Foundation::HANDLE(h as _);
        loop {
            if unsafe { WaitForSingleObject(h, INFINITE) }.0 != 0 {
                return;
            }
            if proxy.send_event(Ev::LowMemory).is_err() {
                return;
            }
            std::thread::sleep(LOW_MEMORY_EVERY);
        }
    });
}

// Idle ends at the first key or mouse move; Behind ends when Lumen comes to the front.
#[derive(Debug, PartialEq, Clone, Copy)]
enum Away {
    Idle,
    Behind,
}

fn away_kind(idle: Duration, behind: Duration) -> Result<Away, Duration> {
    if behind >= WATCH_TRIM_AWAY {
        Ok(Away::Behind)
    } else if idle >= WATCH_TRIM_AWAY {
        Ok(Away::Idle)
    } else {
        Err(WATCH_TRIM_AWAY - idle.max(behind))
    }
}

#[derive(Debug, PartialEq, Clone, Copy)]
enum SleepStep {
    Trim,
    Suspend,
    Discard,
}

fn sleep_durations(sleep_min: u32, discard_min: u32) -> (Duration, Duration) {
    let d = |m: u32| if m == 0 { NEVER } else { Duration::from_secs(m as u64 * 60) };
    (d(sleep_min), d(discard_min))
}

fn due_sleep_step(t: &SleepState, idle: Duration, sleep: Duration, discard: Duration) -> Option<SleepStep> {
    if t.call {
        return None;
    }
    if t.audio {
        return (idle >= TRIM_AFTER && !t.trimmed).then_some(SleepStep::Trim);
    }
    let discard = if t.heavy && discard < NEVER { discard.min(HEAVY_AFTER) } else { discard };
    if idle >= discard && !t.pinned {
        Some(SleepStep::Discard)
    } else if idle >= sleep && !t.suspended {
        Some(SleepStep::Suspend)
    } else if idle >= TRIM_AFTER && !t.trimmed {
        Some(SleepStep::Trim)
    } else {
        None
    }
}

fn input_idle() -> Duration {
    use windows::Win32::System::SystemInformation::GetTickCount;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    unsafe {
        let mut last = LASTINPUTINFO {
            cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        if GetLastInputInfo(&mut last).as_bool() {
            Duration::from_millis(GetTickCount().wrapping_sub(last.dwTime) as u64)
        } else {
            Duration::ZERO
        }
    }
}

fn just_clicked() -> bool {
    input_idle() < Duration::from_secs(1) || cfg!(debug_assertions) && std::env::var_os("LUMEN_TEST_CLICKED").is_some()
}

fn next_sleep_step_after(t: &SleepState, sleep: Duration, discard: Duration) -> Option<Duration> {
    let discard = if t.heavy && discard < NEVER { discard.min(HEAVY_AFTER) } else { discard };
    if t.call {
        None
    } else if !t.trimmed {
        Some(TRIM_AFTER)
    } else if t.audio {
        None
    } else if !t.suspended {
        Some(if t.heavy && !t.pinned { sleep.min(discard) } else { sleep })
    } else if !t.pinned {
        Some(discard)
    } else {
        None
    }
}

struct Typed {
    raw: String,
    url: String,
    started: bool,
}

impl Tab {
    fn recorded(&self) -> bool {
        self.agent || self.agent_ok.is_some()
    }

    fn new(id: u64, url: String) -> Self {
        Self {
            id,
            url,
            title: String::new(),
            favicon: String::new(),
            loading: false,
            back: false,
            fwd: false,
            pinned: false,
            pin_url: String::new(),
            essential: false,
            idle_ms: 0,
            idle_at: None,
            audio: false,
            error_shown: false,
            asks_n: 0,
            asks_off: false,
            call: false,
            float: false,
            float_ours: false,
            muted: false,
            suspended: false,
            trimmed: false,
            agent: false,
            crashed: false,
            reader: None,
            translated: None,
            translating: false,
            popup: false,
            opener: None,
            workspace: 0,
            private: false,
            burn_at: None,
            spot: None,
            place: None,
            dropped: false,
            owner: String::new(),
            owner_name: String::new(),
            folder: String::new(),
            shut: false,
            profile: String::new(),
            downloads: String::new(),
            own_env: false,
            agent_ok: None,
            locked: false,
            unlocked: false,
            view: None,
            #[cfg(feature = "servo")]
            servo: None,
            hidden_at: None,
            last_nav: None,
            nav_to: String::new(),
            stage_idle: false,
            nav_pending: None,
            nav_started: false,
            visible: false,
            typed: None,
            zoom: 100,
            zoom_set: None,
            no_https: None,
            no_danger: None,
        }
    }

    fn from_saved(id: u64, s: SavedTab, workspace: usize) -> Self {
        let mut t = Tab::new(id, s.url);
        t.title = s.title;
        t.favicon = s.favicon;
        t.pinned = s.pinned;
        t.pin_url = pins::restored_pin_url(s.pinned || s.essential, &s.pin_url, &t.url);
        t.essential = s.essential;
        t.idle_ms = s.idle_ms;
        t.idle_at = Some(Instant::now());
        t.locked = s.locked;
        t.folder = folders::clean(&s.folder);
        t.shut = s.folder_shut;
        t.workspace = workspace;
        t
    }

    fn saved(&self) -> SavedTab {
        SavedTab {
            url: self.url.clone(),
            title: self.title.clone(),
            favicon: self.favicon.clone(),
            pinned: self.pinned,
            pin_url: self.pin_url.clone(),
            essential: self.essential,
            idle_ms: self.idle_ms,
            locked: self.locked,
            folder: self.folder.clone(),
            folder_shut: self.shut,
        }
    }

    fn veiled(&self) -> bool {
        self.locked && !self.unlocked
    }

    fn idle(&self, now: Instant) -> Duration {
        archive::idle(self.idle_ms, self.idle_at, now)
    }

    /// Somebody talks in it or watches it, in front or not.
    fn held(&self) -> bool {
        self.call || self.float
    }

    fn sleep_state(&self, mem: Option<u64>) -> SleepState {
        SleepState {
            audio: self.audio,
            call: self.held(),
            trimmed: self.trimmed,
            suspended: self.suspended,
            pinned: self.pinned,
            heavy: mem.is_some_and(|b| b > HEAVY_MEM) && (!self.agent || self.stage_idle),
        }
    }

    fn has_page(&self) -> bool {
        if self.view.is_some() {
            return true;
        }
        #[cfg(feature = "servo")]
        if self.servo.is_some() {
            return true;
        }
        false
    }

    fn status(&self) -> &'static str {
        match (self.has_page(), self.url.is_empty(), self.crashed, self.suspended) {
            (false, true, _, _) => "new",
            (false, false, _, _) => "off",
            (true, _, true, _) => "crashed",
            (true, _, _, true) => "asleep",
            (true, _, _, false) => "live",
        }
    }
}

struct Aloud {
    tab: u64,
    ranges: Vec<(usize, usize)>,
    playing: bool,
}

struct BlockNote {
    kind: chrome::NoteKind,
    target: String,
    site: String,
    url: String,
    at: Instant,
}

struct App {
    ctx: Rc<Ctx>,
    chrome: chrome::Chrome,
    blocker: Rc<blocker::Blocker>,
    tabs: Vec<Tab>,
    workspaces: Vec<workspaces::WorkspaceData>,
    active_workspace: usize,
    glance: Option<(u64, String, WebView)>,
    active: u64,
    mru: mru::Mru,
    closed: Vec<SavedTab>,
    essentials: Vec<SavedTab>,
    archived: Vec<ArchivedTab>,
    test_idle: Option<Duration>,
    settings: Settings,
    panel: Panel,
    panel_back: Option<Panel>,
    report_range: String,
    report_site: Option<String>,
    peek: bool,
    pal_open: bool,
    media_tab: Option<u64>,
    page_asks: Vec<(u64, u64, String, engine::Ask)>,
    on_battery: bool,
    power_at: Instant,
    page_fs: bool,
    user_fs: bool,
    ui_ready: bool,
    ui_dirty: bool,
    fav_queue: Vec<u64>,
    site_favs: sitefavs::Favs,
    site_favs_dirty: bool,
    bg: (u8, u8, u8),
    split: Option<u64>,
    pane_right: bool,
    split_at: f64,
    divider: split::Divider,
    div_colors: ((u8, u8, u8), (u8, u8, u8)),
    rounded: HashMap<u64, (u32, u32)>,
    was_max: bool,
    shown: bool,
    dirty: bool,
    mem: Option<(u64, u32)>,
    bug_report: Option<String>,
    bug_kind: &'static str,
    bug_sent: bool,
    doctor: Option<doctor::Report>,
    unclean_last: bool,
    update: update::Known,
    update_step: update::Step,
    update_stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    run_setup: Option<(std::path::PathBuf, String)>,
    born: Instant,
    next_tick: Instant,
    next_archive: Instant,
    next_burn: Option<Instant>,
    next_mem: Instant,
    journal_at: Instant,
    minimized: bool,
    exit: bool,
    job: Option<monitor::Job>,
    next_sample: Option<Instant>,
    tab_mem: HashMap<u64, u64>,
    next_tab_mem: Option<Instant>,
    next_trim: Option<Instant>,
    away: Option<Away>,
    behind_since: Option<Instant>,
    trails: runs::Trails,
    /// The Drive page's list, only while it is open.
    past: std::cell::RefCell<Option<Rc<Vec<chrome::UiRun>>>>,
    low_mem_said: Option<Instant>,
    prev_cpu: HashMap<u32, u64>,
    prev_at: Instant,
    net: monitor::NetBytes,
    net_hist: std::collections::VecDeque<(HashMap<u64, u64>, f64)>,
    watches: HashMap<u64, monitor::NetWatch>,
    cores: f64,
    downloads: Vec<engine::Dl>,
    agent: agent::Agent,
    agent_seen: Option<Instant>,
    agent_last: Instant,
    stage: Option<stage::Stage>,
    watch: Option<watch::Watch>,
    taken: std::collections::HashSet<String>,
    lent: Option<Lent>,
    mods: ModifiersState,
    rules: store::Rules,
    zooms: sites::Zooms,
    hidden: hide::Hidden,
    /// Chromium's own history holds a site nobody may remember. Wiping it empties Back in every tab, so that waits for the next start.
    unseen: bool,
    /// The tab, its site, and what has the line round it.
    hiding: Option<(u64, String, hide::Found)>,
    probed: HashSet<String>,
    site_cookies: Option<(u64, usize)>,
    prompts: Vec<(u64, u64, String, &'static str)>,
    ext_gate: extlink::Gate,
    library: library::Library,
    aria: std::sync::Arc<aria::Aria>,
    aria_ids: HashMap<String, u64>,
    aria_adopted: bool,
    /// aria2 has work from last time and has not answered yet.
    aria_left: bool,
    aria_poll: std::sync::Arc<aria::Poll>,
    upnp: upnp::Upnp,
    recall: recall::Recall,
    progress: progress::Progress,
    agent_logs: agentkit::Logs,
    handoff: Option<Handoff>,
    /// Files that wait until the person says where, and the folder they said last.
    asking: std::collections::VecDeque<(engine::Offer, bool)>,
    asked_dir: Option<std::path::PathBuf>,
    consent: Option<(u64, String, String, String, std::sync::mpsc::Sender<Result<Value, String>>)>,
    agent_dl: HashMap<String, String>,
    pending_own: Vec<u64>,
    drive: Option<Drive>,
    drive_n: u32,
    next_drive: Instant,
    aria_meta: HashMap<String, (String, Vec<String>, Option<String>)>,
    aria_person: HashSet<String>,
    aria_page: HashSet<String>,
    aria_hold: HashMap<String, String>,
    aria_since: HashMap<String, Instant>,
    block_notes: HashMap<u64, BlockNote>,
    /// "Later" on the update note over a page: it comes back a day on, or at the next start.
    update_later: Option<Instant>,
    /// Sites let through until Lumen closes: pop-ups, redirects. Never written down.
    opens_now: [Vec<String>; 2],
    translator: Option<translate::Page>,
    old_passwords: bool,
    tries: autofill::Tries,
    fill: Option<Fill>,
    /// Waits for Windows Hello: what to fill, and with which login.
    fill_wait: Option<(Fill, u64)>,
    fill_at: Instant,
    /// A password Lumen made, and the tab it went into. Nobody has seen it: it is kept the moment it is sent.
    strong: Option<(u64, logins::Secret)>,
    backup: Option<bundle::Backup>,
    sync: Option<share_sync::Sync>,
    shoot: Option<Shoot>,
    shoots: u64,
    login_ask: Option<LoginAsk>,
    login_page: Option<LoginPage>,
    /// A copied password: the clipboard's number when it went in, and when.
    copied: Option<(u32, Instant)>,
    #[cfg(feature = "servo")]
    servo: Option<servo_engine::Engine>,
    tr_busy: Option<u64>,
    tr_pair: Option<&'static translate::P>,
    tr_texts: Option<String>,
    dl_seq: u64,
    dl_dirty: bool,
    dl_unseen: bool,
    dl_pace: HashMap<u64, Pace>,
    dl_meta: HashMap<u64, (String, Vec<String>, Option<String>)>,
    /// What a page says its file's checksum is, by the file's address. None: still asking.
    sums: HashMap<String, Option<Vec<checksum::Sum>>>,
    /// Files that are here and not compared yet.
    unchecked: Vec<(u64, String)>,
    checks: HashMap<u64, checksum::Check>,
    landing: std::collections::HashSet<u64>,
    parked: Vec<(u64, WebView)>,
    cut_off: HashMap<u64, Instant>,
    /// Windows on trial, which nobody sees yet, and the tab that opened each.
    on_trial: HashMap<u64, u64>,
    test_magnet: bool,
    test_pending: bool,
    test_dl: Option<(String, Instant)>,
    test_translate: bool,
    videos: HashMap<u64, (String, String, video::Slot, bool)>,
    clear_pending: bool,
    aloud: Option<Aloud>,
    side_w: f64,
    side_anim: Option<(f64, f64, Instant)>,
    spb: HashMap<u64, String>,
    vault: Option<kdbx::Vault>,
    vault_seen: Instant,
    app_locked: bool,
    hello: Option<bool>,
    hello_note: String,
    secret_open: bool,
}

pub fn headless() -> bool {
    HEADLESS.load(std::sync::atomic::Ordering::Relaxed)
}

fn agent_idle() -> Duration {
    static D: std::sync::OnceLock<Duration> = std::sync::OnceLock::new();
    *D.get_or_init(|| Duration::from_secs(std::env::var("LUMEN_AGENT_IDLE").ok().and_then(|v| v.parse().ok()).unwrap_or(600)))
}

static HEADLESS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// One Lumen for each data folder: "" is the one that runs, "-closing" says it is on its way out.
fn instance_name(end: &str) -> windows::core::HSTRING {
    let dir = store::data_dir().to_string_lossy().to_lowercase();
    let h = dir.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    windows::core::HSTRING::from(format!("Local\\Lumen-{h:016x}{end}"))
}

/// aria2 takes 3 s to stop, and Lumen has no window by then. A start in that time waits for the end.
fn mark_closing() {
    use windows::Win32::System::Threading::CreateEventW;
    let _ = unsafe { CreateEventW(None, false, false, &instance_name("-closing")) };
}

fn claim_instance(opens: &[launch::Open]) -> Option<windows::Win32::Foundation::HANDLE> {
    use windows::Win32::{
        Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError},
        System::Threading::{CreateEventW, OpenEventW, SYNCHRONIZATION_SYNCHRONIZE, SetEvent},
        UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow},
    };
    let (name, closing) = (instance_name(""), instance_name("-closing"));
    let until = Instant::now() + Duration::from_secs(15);
    unsafe {
        loop {
            let ev = CreateEventW(None, false, false, &name).ok()?;
            if GetLastError() != ERROR_ALREADY_EXISTS {
                return Some(ev);
            }
            match OpenEventW(SYNCHRONIZATION_SYNCHRONIZE, false, &closing) {
                Ok(mark) if Instant::now() < until => {
                    let _ = CloseHandle(mark);
                    let _ = CloseHandle(ev);
                    std::thread::sleep(Duration::from_millis(100));
                    continue;
                }
                _ => {}
            }
            let sent = !opens.is_empty() && launch::forward(opens, !headless());
            if !headless() || sent {
                if !headless() {
                    let _ = AllowSetForegroundWindow(ASFW_ANY);
                }
                let _ = SetEvent(ev);
            }
            return None;
        }
    }
}

fn register_from_cli() -> String {
    let Some(reg) = defaultapp::Reg::current() else { return "Could not find the Lumen exe.".into() };
    match reg.ensure() {
        Ok(_) => "Lumen is registered as a browser. To finish, pick it in Settings > Apps > Default apps: Windows only lets you do that part.".into(),
        Err(e) => e,
    }
}

fn say_on_console(msg: &str) {
    use std::io::Write;
    let text = crlf(msg);
    if redirected() {
        let mut out = std::io::stdout();
        let _ = out.write_all(text.as_bytes());
        let _ = out.flush();
        return;
    }
    use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
    unsafe {
        if AttachConsole(ATTACH_PARENT_PROCESS).is_err() {
            return;
        }
    }
    if let Ok(mut out) = std::fs::OpenOptions::new().write(true).open("CONOUT$") {
        let _ = out.write_all(text.as_bytes());
    }
}

fn redirected() -> bool {
    use windows::Win32::{
        Storage::FileSystem::{FILE_TYPE_DISK, FILE_TYPE_PIPE, GetFileType},
        System::Console::{GetStdHandle, STD_OUTPUT_HANDLE},
    };
    unsafe {
        let Ok(h) = GetStdHandle(STD_OUTPUT_HANDLE) else { return false };
        let kind = GetFileType(h);
        kind == FILE_TYPE_DISK || kind == FILE_TYPE_PIPE
    }
}

fn crlf(msg: &str) -> String {
    let text = msg.replace("\r\n", "\n");
    let body = text.strip_suffix('\n').unwrap_or(&text);
    let mut out = String::with_capacity(body.len() + 8);
    for line in body.split('\n') {
        out.push_str(line);
        out.push_str("\r\n");
    }
    out
}

fn show_window(w: &tao::window::Window) {
    if !headless() {
        w.set_visible(true);
        return;
    }
    use windows::Win32::UI::WindowsAndMessaging::{HWND_BOTTOM, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOSIZE, SetWindowPos, ShowWindow};
    let h = HWND(w.hwnd() as _);
    unsafe {
        let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
        let _ = SetWindowPos(h, Some(HWND_BOTTOM), -10000, -10000, 0, 0, SWP_NOACTIVATE | SWP_NOSIZE);
    }
}

fn hide_window(w: &tao::window::Window) {
    use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, ShowWindow};
    let h = HWND(w.hwnd() as _);
    unsafe {
        let _ = ShowWindow(h, SW_HIDE);
    }
}

pub const VERSION: &str = concat!(env!("LUMEN_VERSION"), " (", env!("LUMEN_BUILD"), ")");

static BORN: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

pub fn startup_line(what: &str, ms: f64) {
    if std::env::var_os("LUMEN_PROFILE_PAINT").is_some() {
        eprintln!("lumen: startup {what} {ms:.1} ms");
    }
}

fn startup_mark(what: &str) {
    startup_line(what, since_born());
}

pub fn since_born() -> f64 {
    BORN.get().map_or(0.0, |b| b.elapsed().as_secs_f64() * 1000.0)
}

fn ago(when: u64) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(when);
    let mins = now.saturating_sub(when) / 60;
    match mins {
        0..=1 => "now".into(),
        2..=59 => format!("{mins}m ago"),
        60..=1439 => format!("{}h ago", mins / 60),
        _ => format!("{}d ago", mins / 1440),
    }
}

fn main() {
    let _ = BORN.set(Instant::now());
    if std::env::args().any(|a| a == "--version") {
        say_on_console(&format!("Lumen {VERSION}"));
        return;
    }
    if std::env::args().any(|a| a == "--doctor") {
        let report = doctor::run(&doctor::Live::default());
        say_on_console(&report.text());
        std::process::exit(if report.failed() { 1 } else { 0 });
    }
    HEADLESS.store(
        std::env::var_os("LUMEN_HEADLESS").is_some_and(|v| v != "0") || std::env::args().any(|a| a == "--headless"),
        std::sync::atomic::Ordering::Relaxed,
    );
    let cli = launch::from_process();
    if cli.register || cli.unregister {
        let said = if cli.unregister { defaultapp::unregister() } else { register_from_cli() };
        say_on_console(&said);
        return;
    }
    let Some(instance) = claim_instance(&cli.opens) else { return };
    launch::sweep();
    defaultapp::startup_check();
    install_panic_hook();
    crashlog::install(note_native_crash);
    if !engine::webview2_present() {
        if !headless() || std::env::var_os("LUMEN_TEST_SHOT").is_some() {
            chrome::nowebview::show();
        }
        return;
    }
    let job = monitor::Job::adopt_self();
    let mut settings = store::load_settings();
    store::set_download_dir(&settings.download_dir);
    if headless() && !(cfg!(debug_assertions) && std::env::var_os("LUMEN_TEST_FIRSTRUN").is_some()) {
        settings.first_run_done = true;
    }
    let session = store::load_session();
    engine::purge_at_start();
    let old_passwords = logins::move_in(&store::data_dir().join("WebView2").join("EBWebView"), unix_now());
    let dns = dns::server(&settings.dns, &settings.dns_url);
    if !dns::write(&store::data_dir().join("WebView2").join("EBWebView"), dns.as_deref(), dns::START_WAIT) {
        eprintln!("lumen: the DNS setting could not be written; it is tried again at the next start");
    }
    let unclean = journal::start(&settings, restored_tabs(&session));
    startup_mark("settings_at");

    chrome::set_size(settings.ui_size);
    let event_loop = EventLoopBuilder::<Ev>::with_user_event().build();
    event_loop.set_device_event_filter(DeviceEventFilter::Always);
    let (w, h) = if session.width >= 720.0 && session.height >= 480.0 {
        (session.width, session.height)
    } else {
        (1360.0, 860.0)
    };
    let window = WindowBuilder::new()
        .with_title("Lumen")
        .with_window_icon(Icon::from_resource(1, None).ok())
        .with_decorations(false)
        .with_transparent(false)
        .with_background_color((0, 0, 0, 255))
        .with_undecorated_shadow(true)
        .with_visible(false)
        .with_skip_taskbar(headless())
        .with_inner_size(LogicalSize::new(w, h))
        .with_min_inner_size(least_size())
        .with_maximized(session.maximized)
        .build(&event_loop)
        .expect("window");
    fill_maximized(HWND(window.hwnd() as _));
    startup_mark("window_at");

    chrome::theme::read_contrast();
    let dark = resolve_dark(&settings, window.theme());
    let popup_token = popup::token();
    let popup_js = popup::script(&popup_token);
    let login_js = autofill::script(&popup_token);
    let ctx = Rc::new(Ctx {
        window: Rc::new(window),
        proxy: event_loop.create_proxy(),
        env: RefCell::new(None),
        next_id: Cell::new(1),
        popups: RefCell::new(Vec::new()),
        popup_policy: RefCell::new(popup::Policy { block: settings.block_popups, trusted: settings.popup_sites.clone() }),
        redirect_policy: Rc::new(RefCell::new(popup::RedirectPolicy {
            block: settings.block_redirects,
            allowed: settings.redirect_sites.clone(),
        })),
        docs: Rc::new(RefCell::new(HashMap::new())),
        redirect_pass: Rc::new(RefCell::new(None)),
        api_nav: Rc::new(RefCell::new(HashMap::new())),
        dark: Cell::new(dark),
        on_built: RefCell::new(None),
        web_context: RefCell::new(wry::WebContext::new(Some(store::data_dir().join("WebView2")))),
        args: engine::browser_args(settings.gpu_in_process, settings.share_processes, settings.video_buffer_mb, settings.webview_config, settings.webview_smartscreen),
        dns,
        tracking: RefCell::new(settings.tracking.clone()),
        downloads: RefCell::new(HashMap::new()),
        passwords: Cell::new(settings.save_passwords),
        forms: Cell::new(settings.webview_forms),
        smartscreen: settings.webview_smartscreen,
        crash_reports: settings.webview_crashes,
        perms: RefCell::new(HashMap::new()),
        waiting: RefCell::new(HashMap::new()),
        aria_on: Cell::new(false),
        ask_download: Cell::new(false),
        held: RefCell::new(HashMap::new()),
        dl_tab: RefCell::new(HashMap::new()),
        bypass: RefCell::new(Default::default()),
        dark_js: RefCell::new(None),
        rules_js: RefCell::new(String::new()),
        rewrite: RefCell::new(None),
        dark_ids: Rc::new(RefCell::new(HashMap::new())),
        own_envs: RefCell::new(HashMap::new()),
        pending_envs: RefCell::new(Vec::new()),
        own_env_failed: RefCell::new(HashSet::new()),
        profiles: RefCell::new(HashMap::new()),
        https: Rc::new(RefCell::new(https_policy(&settings))),
        gpc: Cell::new(settings.gpc),
        userscripts: Cell::new(settings.userscripts),
        popup_info: Rc::new(RefCell::new(std::collections::VecDeque::new())),
        clicks: Rc::new(RefCell::new(HashMap::new())),
        popup_js,
        login_js,
        embeds: RefCell::default(),
        embed_go: RefCell::new(None),
        login_frame: RefCell::new(None),
        popup_token,
    });

    {
        let (ev, proxy) = (instance.0 as isize, ctx.proxy.clone());
        std::thread::Builder::new()
            .name("lumen-instance".into())
            .spawn(move || loop {
                let h = windows::Win32::Foundation::HANDLE(ev as _);
                let r = unsafe { windows::Win32::System::Threading::WaitForSingleObject(h, windows::Win32::System::Threading::INFINITE) };
                if r != windows::Win32::Foundation::WAIT_OBJECT_0 || proxy.send_event(Ev::ShowMe).is_err() {
                    break;
                }
            })
            .ok();
    }

    let blocker = blocker::Blocker::start(store::data_dir());
    blocker.set_enabled(settings.adblock);
    blocker.set_cosmetic(settings.cosmetic);
    blocker.set_off_sites(&settings.adblock_off_sites);
    forget::set(&settings.never_remember);
    privacy_stats::set_enabled(settings.privacy_stats);
    blocker.set_gpc(settings.gpc);
    {
        let b = blocker.clone();
        ctx.rewrite.replace(Some(Rc::new(move |u: &str, who| b.rewrite(u, who))));
        let b = blocker.clone();
        ctx.on_built.replace(Some(Box::new(move |wv: &WebView, who| b.attach(wv, who))));
    }

    startup_mark("blocker_at");
    let chrome = chrome::Chrome::new(HWND(ctx.window.hwnd() as _), ctx.proxy.clone());
    startup_mark("chrome_at");
    let divider = split::Divider::new(HWND(ctx.window.hwnd() as _), ctx.proxy.clone());

let bg = if dark { (24, 24, 26) } else { (243, 243, 244) };
    let keep_seeding = settings.keep_seeding;
    let dl_limit = settings.download_limit_kbps;
    let side_w = chrome::Look::side_w(&settings, settings.compact, chrome::unit(HWND(ctx.window.hwnd() as _)) as f32) as f64;
    let bt_port = settings.ensure_bt_port();
    let upnp = upnp::Upnp::start(bt_port, settings.upnp);
    watch_low_memory(ctx.proxy.clone());
    let mut app = App {
        ctx,
        chrome,
        blocker,
        tabs: Vec::new(),
        workspaces: Vec::new(),
        active_workspace: 0,
        glance: None,
        active: 0,
        mru: mru::Mru::new(),
        closed: Vec::new(),
        essentials: Vec::new(),
        archived: Vec::new(),
        test_idle: None,
        settings,
        panel: Panel::None,
        panel_back: None,
        report_range: "today".into(),
        report_site: None,
        peek: false,
        pal_open: false,
        media_tab: None,
        page_asks: Vec::new(),
        on_battery: false,
        power_at: Instant::now(),
        page_fs: false,
        user_fs: false,
        ui_ready: true,
        ui_dirty: false,
        fav_queue: Vec::new(),
        site_favs: sitefavs::load(),
        site_favs_dirty: false,
        bg,
        split: None,
        pane_right: false,
        split_at: 0.5,
        divider,
        div_colors: ((0, 0, 0), (0, 0, 0)),
        rounded: HashMap::new(),
        was_max: session.maximized,
        shown: false,
        dirty: false,
        mem: None,
        bug_report: None,
        bug_kind: "problem",
        bug_sent: false,
        doctor: None,
        unclean_last: false,
        update: update::Known::load(),
        update_step: update::Step::Idle,
        update_stop: Default::default(),
        run_setup: None,
        born: Instant::now(),
        next_tick: Instant::now() + TICK,
        next_archive: Instant::now() + ARCHIVE_TICK,
        next_burn: None,
        next_mem: Instant::now() + MEM_TICK,
        journal_at: Instant::now() + journal::period(),
        minimized: false,
        exit: false,
        job,
        next_sample: None,
        tab_mem: HashMap::new(),
        next_tab_mem: None,
        next_trim: None,
        away: None,
        behind_since: None,
        trails: runs::Trails::default(),
        past: std::cell::RefCell::new(None),
        low_mem_said: None,
        prev_cpu: HashMap::new(),
        prev_at: Instant::now(),
        net: Rc::new(RefCell::new(HashMap::new())),
        net_hist: Default::default(),
        watches: HashMap::new(),
        cores: std::thread::available_parallelism().map_or(1.0, |n| n.get() as f64),
        downloads: Vec::new(),
        agent: agent::Agent::new(&store::data_dir()),
        agent_seen: None,
        agent_last: Instant::now(),
        stage: None,
        watch: None,
        taken: Default::default(),
        lent: None,
        mods: ModifiersState::empty(),
        rules: store::load_rules(),
        zooms: store::load_zooms(),
        hidden: hide::load(),
        unseen: false,
        hiding: None,
        probed: HashSet::new(),
        site_cookies: None,
        prompts: Vec::new(),
        ext_gate: Default::default(),
        library: library::Library::load(&store::data_dir()),
        aria: aria::Aria::idle(&store::data_dir(), &store::usual_download_dir(), keep_seeding, dl_limit, bt_port),
        aria_ids: HashMap::new(),
        aria_adopted: false,
        aria_left: false,
        aria_poll: aria::Poll::new(),
        upnp,
        recall: recall::Recall::start(&store::data_dir()),
        progress: progress::Progress::load(),
        agent_logs: Default::default(),
        handoff: None,
        asking: Default::default(),
        asked_dir: None,
        consent: None,
        agent_dl: HashMap::new(),
        pending_own: Vec::new(),
        drive: None,
        drive_n: 0,
        next_drive: Instant::now(),
        aria_meta: HashMap::new(),
        aria_person: HashSet::new(),
        aria_page: HashSet::new(),
        aria_hold: HashMap::new(),
        aria_since: HashMap::new(),
        block_notes: HashMap::new(),
        update_later: None,
        opens_now: Default::default(),
        translator: None,
        old_passwords,
        tries: Default::default(),
        fill: None,
        fill_wait: None,
        fill_at: Instant::now(),
        strong: None,
        backup: None,
        sync: None,
        shoot: None,
        shoots: 0,
        login_ask: None,
        login_page: None,
        copied: None,
        #[cfg(feature = "servo")]
        servo: None,
        tr_busy: None,
        tr_pair: None,
        tr_texts: None,
        videos: HashMap::new(),
        dl_seq: 0,
        dl_dirty: false,
        dl_unseen: false,
        dl_pace: HashMap::new(),
        dl_meta: HashMap::new(),
        sums: HashMap::new(),
        unchecked: Vec::new(),
        checks: HashMap::new(),
        landing: Default::default(),
        parked: Vec::new(),
        cut_off: HashMap::new(),
        on_trial: HashMap::new(),
        test_magnet: false,
        test_pending: false,
        test_dl: None,
        test_translate: false,
        clear_pending: false,
        aloud: None,
        side_w,
        side_anim: None,
        spb: HashMap::new(),
        vault: None,
        vault_seen: Instant::now(),
        app_locked: false,
        hello: None,
        hello_note: String::new(),
        secret_open: false,
    };
    app.unclean_last = unclean;
    startup_mark("app_at");
    app.app_locked = app.settings.lock_app && !headless();
    {
        let proxy = app.ctx.proxy.clone();
        hello::check(move |ok| {
            let _ = proxy.send_event(Ev::HelloReady(ok));
        });
    }
    if aria::Aria::has_session(&store::data_dir()) {
        app.aria_left = true;
        app.aria.wake();
        app.aria_poll.store(true);
    }
    app.ctx.aria_on.set(app.settings.accelerate_downloads);
    app.ctx.ask_download.set(app.settings.ask_download && !headless());
    {
        let (aria, poll, proxy) = (app.aria.clone(), app.aria_poll.clone(), app.ctx.proxy.clone());
        std::thread::Builder::new()
            .name("lumen-aria-poll".into())
            .spawn(move || loop {
                poll.wait();
                std::thread::sleep(Duration::from_millis(700));
                if proxy.send_event(Ev::AriaJobs(aria.jobs())).is_err() {
                    break;
                }
            })
            .ok();
    }
    app.agent.set(app.settings.agent, app.settings.agent_port, &app.ctx.proxy);
    if cfg!(debug_assertions) && app.settings.agent && std::env::var_os("LUMEN_TEST_AGENT_OFF").is_some() {
        app.agent.set(false, app.settings.agent_port, &app.ctx.proxy);
    }
    // WebView2 writes its own copy of where you have been. Lumen never reads it: gone at every start, unless kept on purpose.
    app.clear_pending = !app.settings.webview_history || store::clear_history_pending();
    app.apply_backdrop();
    if cfg!(debug_assertions)
        && let Ok(v) = std::env::var("LUMEN_TEST_BACKDROP")
    {
        let b = match v.to_ascii_lowercase().as_str() {
            "mica" => Some(backdrop::Backdrop::Mica),
            "acrylic" => Some(backdrop::Backdrop::Acrylic),
            "none" => Some(backdrop::Backdrop::None),
            _ => None,
        };
        if let Some(b) = b {
            let took = backdrop::set(app.ctx.window.hwnd(), b, dark);
            eprintln!("lumen: backdrop {b:?} dark={dark} took={took}");
        }
    }
    app.apply_limits(None);
    app.ctx.rules_js.replace(app.rules_js());
    app.refresh_embeds();
    app.refresh_dark();
    app.load_downloads();
    startup_mark("ready_at");
    app.restore(session);
    app.sync_start();
    startup_mark("restored_at");
    app.shown = true;
    show_window(&app.ctx.window);
    startup_mark("shown_at");
    app.layout();
    // Making the first page waits for the whole browser to start (0.4 to 2 s), so the window is
    // on screen and drawn before that, not after.
    app.flush();
    app.chrome.paint_now();
    app.activate(app.active);
    for o in &cli.opens {
        app.open_launched(o);
    }
    app.flush();
    if !headless() {
        app.focus_page();
    }
    if !watch_front(HWND(app.ctx.window.hwnd() as _), app.ctx.proxy.clone()) {
        app.behind_since = Some(Instant::now());
    }
    if cfg!(debug_assertions) {
        if std::env::var_os("LUMEN_TEST_COMPACT").is_some() {
            app.settings.compact = true;
        }
        let panel = match std::env::var("LUMEN_TEST_PANEL").as_deref() {
            Ok("downloads") => Panel::Downloads,
            Ok("control") => Panel::Control,
            Ok("history") => Panel::History,
            Ok("bookmarks") => Panel::Bookmarks,
            Ok("settings") => Panel::Settings,
            Ok("drive") => Panel::Drive,
            Ok("report") => Panel::Report,
            Ok("dashboard") => Panel::Dashboard,
            Ok("sites") => Panel::Sites,
            Ok("passwords") => Panel::Passwords,
            Ok("changes") => Panel::Changes,
            Ok("bugreport") => Panel::Bug,
            Ok("doctor") => Panel::Doctor,
            _ => Panel::None,
        };
        if panel != Panel::None || app.settings.compact {
            app.set_panel(panel);
        }
        #[cfg(debug_assertions)]
        chrome::test_script(app.ctx.proxy.clone(), app.chrome.hwnd);
    }
    if cfg!(debug_assertions)
        && let Ok(list) = std::env::var("LUMEN_TEST_EXT")
    {
        let origin = std::env::var("LUMEN_TEST_EXT_ORIGIN").unwrap_or_else(|_| "https://open.spotify.com".into());
        for uri in list.split('|') {
            let _ = app.ctx.proxy.send_event(Ev::ExternalUri { tab: app.active, origin: origin.clone(), uri: uri.to_string(), user: true });
        }
    }
    if cfg!(debug_assertions) && std::env::var_os("LUMEN_TEST_PRIVATE").is_some() {
        app.new_tab(Some("https://example.com/".into()), None);
        let id = app.new_private_tab();
        if let Some(i) = app.idx(id) {
            app.tabs[i].url = "https://private.example/".into();
            app.ensure_view(i);
        }
    }
    if cfg!(debug_assertions) && std::env::var_os("LUMEN_TEST_SPLIT").is_some() {
        app.new_tab(Some("https://example.com/".into()), None);
        app.new_tab(Some("https://example.org/".into()), None);
        app.on_key(Action::Split);
        let (act, other, div) = app.panes();
        eprintln!("lumen: split test: active {act:?} other {other:?} divider {div:?}");
    }
    if cfg!(debug_assertions) && std::env::var_os("LUMEN_TEST_TRANSLATE").is_some() {
        app.test_translate = true;
        app.new_tab(Some("https://es.wikipedia.org/wiki/Wikipedia:Portada".into()), None);
    }
    if cfg!(debug_assertions)
        && let Some(h) = std::env::var("LUMEN_TEST_IDLE_HOURS").ok().and_then(|v| v.parse::<u64>().ok())
    {
        app.test_idle = Some(Duration::from_secs(h * 3600));
        app.next_archive = Instant::now() + ARCHIVE_TICK;
    }
    if cfg!(debug_assertions) && std::env::var_os("LUMEN_TEST_MAGNET").is_some() {
        app.test_magnet = true;
    }

    watch_end_session(HWND(app.ctx.window.hwnd() as _), app.ctx.proxy.clone());
    watch_hangs();
    startup_mark("loop_at");
    let test_env = |k: &str| if cfg!(debug_assertions) { std::env::var(k).ok() } else { None };
    let mut test_freeze = test_env("LUMEN_TEST_FREEZE").and_then(|v| v.parse::<u64>().ok());
    let mut test_crash = test_env("LUMEN_TEST_CRASH").is_some();
    event_loop.run(move |event, target, cf| {
        busy(match &event {
            Event::NewEvents(_) => 0,
            Event::WindowEvent { .. } => 1,
            Event::UserEvent(_) => 2,
            Event::MainEventsCleared | Event::RedrawRequested(_) => 3,
            Event::DeviceEvent { .. } => 4,
            _ => 5,
        });
        if let Some(secs) = test_freeze.take() {
            std::thread::sleep(Duration::from_secs(secs));
        }
        if std::mem::take(&mut test_crash) {
            use windows::Win32::System::Diagnostics::Debug::{RaiseException, SEM_NOGPFAULTERRORBOX, SetErrorMode};
            unsafe {
                SetErrorMode(SEM_NOGPFAULTERRORBOX);
                RaiseException(0x87a, 0, None);
            }
        }
        if matches!(&event, Event::NewEvents(_)) && app.journal_busy() {
            journal::wake();
        }
        #[cfg(feature = "servo")]
        if let Some(e) = &app.servo {
            e.spin();
        }
        match event {
            Event::NewEvents(StartCause::ResumeTimeReached { .. }) => {
                let now = Instant::now();
                if app.side_anim.is_some() {
                    app.layout();
                }
                if app.next_sample.is_some_and(|t| t <= now) {
                    app.sample();
                }
                if app.next_tab_mem.is_some_and(|t| t <= now) {
                    app.sample_tabs();
                }
                if app.lent.as_ref().is_some_and(|l| l.at + LENT_SHOW <= now) {
                    app.lent = None;
                    app.sync_watch();
                }
                if app.mem_due().is_some_and(|t| t <= now) {
                    app.read_memory(now);
                }
                if app.tick_due(now) {
                    app.tick();
                }
                app.away_poll(now, target);
            }
            Event::DeviceEvent { event: DeviceEvent::Added | DeviceEvent::Removed, .. } => {}
            Event::DeviceEvent { .. } if app.away == Some(Away::Idle) => app.come_back(Some(target)),
            Event::WindowEvent { event, .. } => match event {
                WindowEvent::Moved(_) => app.sync_watch(),
                WindowEvent::Resized(size) => {
                    if size.width == 0 || size.height == 0 {
                        app.minimized = true;
                        if let Some(v) = app.active_tab().filter(|t| !t.call).and_then(|t| t.view.as_ref()) {
                            let _ = v.set_memory_usage_level(MemoryUsageLevel::Low);
                        }
                    } else {
                        app.minimized = false;
                        if let Some(t) = app.active_tab()
                            && let Some(v) = t.view.as_ref()
                        {
                            let _ = v.set_memory_usage_level(MemoryUsageLevel::Normal);
                        }
                        app.retrim_soon();
                        app.layout();
                        let max = app.ctx.window.is_maximized();
                        if max != app.was_max {
                            app.was_max = max;
                            app.push();
                        }
                    }
                }
                WindowEvent::ScaleFactorChanged { .. } => {
                    app.rounded.clear();
                    app.layout();
                }
                WindowEvent::Focused(true) => {
                    if app.ui_full() || !app.chrome.focus_card() {
                        app.focus_page();
                    }
                    if app.panel == Panel::Settings {
                        app.push();
                    }
                }
                WindowEvent::ThemeChanged(_) if app.settings.theme == "system" => {
                    app.retheme();
                    app.push();
                }
                WindowEvent::CloseRequested => app.ask_close(),
                WindowEvent::ModifiersChanged(m) => app.mods = m,
                WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                    let m = app.mods;
                    if let Some(vk) = vk_of(event.physical_key) {
                        if app.glance.is_some() {
                            match vk {
                                0x1B if !m.shift_key() => app.close_glance(),
                                0x0D => app.promote_glance(),
                                _ => {}
                            }
                        }
                        if let Some(a) = engine::map_key(vk, m.control_key(), m.shift_key(), m.alt_key())
                            && (!event.repeat || matches!(a, Action::NextTab | Action::PrevTab))
                        {
                            app.on_key(a);
                        }
                    }
                    app.focus_page();
                }
                _ => {}
            },
            Event::UserEvent(ev) => app.on_event(ev),
            Event::MainEventsCleared => {
                app.flush();
                privacy_stats::flush_if_due();
            }
            _ => {}
        }
        if app.exit {
            mark_closing();
            hide_window(&app.ctx.window);
            app.chrome.set_visible(false);
            if let Some(w) = &app.watch {
                w.hide();
            }
            app.library.flush();
            app.progress.save(true);
            app.keep_open_runs();
            app.clear_on_exit();
            app.save_session();
            app.forget_copied();
            app.sync_last();
            app.save_downloads();
            app.upnp.release();
            app.close_aria();
            journal::stop(true, app.born.elapsed());
            privacy_stats::flush();
            if let Some((setup, sha)) = app.run_setup.take()
                && !update::run_setup(&setup, &sha, app.job.as_ref())
            {
                eprintln!("lumen: the update's setup did not start");
            }
            *cf = ControlFlow::Exit;
        } else {
            let now = Instant::now();
            *cf = ControlFlow::WaitUntil(pacing::clamp_wake(now, app.next_wake(now)));
        }
        busy(usize::MAX);
    });
}

static LAST_SESSION: std::sync::Mutex<Option<Session>> = std::sync::Mutex::new(None);

// Windows ending the session kills Lumen right after WM_ENDSESSION returns: save what can be saved.
fn watch_end_session(hwnd: HWND, proxy: tao::event_loop::EventLoopProxy<Ev>) {
    use windows::Win32::UI::Shell::SetWindowSubclass;
    unsafe {
        let _ = SetWindowSubclass(hwnd, Some(end_session_proc), 0x4c45_4e44, Box::into_raw(Box::new(proxy)) as usize);
    }
}

unsafe extern "system" fn end_session_proc(
    hwnd: HWND,
    msg: u32,
    wp: windows::Win32::Foundation::WPARAM,
    lp: windows::Win32::Foundation::LPARAM,
    _id: usize,
    data: usize,
) -> windows::Win32::Foundation::LRESULT {
    use windows::Win32::UI::{Shell::DefSubclassProc, WindowsAndMessaging::{WM_ENDSESSION, WM_SETTINGCHANGE, WM_SYSCOLORCHANGE}};
    if msg == WM_ENDSESSION && wp.0 != 0 {
        if let Ok(g) = LAST_SESSION.lock()
            && let Some(s) = g.as_ref()
        {
            store::save_session(s);
        }
        privacy_stats::flush();
        journal::stop_for_windows(BORN.get().map_or(Duration::ZERO, |b| b.elapsed()));
    }
    if matches!(msg, WM_SETTINGCHANGE | WM_SYSCOLORCHANGE) && chrome::theme::read_contrast() {
        // As long as the window: `watch_end_session` made it and nobody frees it.
        let p = unsafe { &*(data as *const tao::event_loop::EventLoopProxy<Ev>) };
        let _ = p.send_event(Ev::Contrast);
    }
    unsafe { DefSubclassProc(hwnd, msg, wp, lp) }
}

// tao leaves an auto-hiding taskbar one row of a maximized window, and nobody paints that row:
// what is behind Lumen shows through it. The page takes the row back; the property (the shell's
// own name for "not full screen") is what lets the taskbar still come up over the window.
fn fill_maximized(hwnd: HWND) {
    use windows::Win32::UI::{
        Shell::SetWindowSubclass,
        WindowsAndMessaging::{SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos},
    };
    keep_taskbar(hwnd, true);
    unsafe {
        let _ = SetWindowSubclass(hwnd, Some(fill_maximized_proc), 0x4c45_4e46, 0);
        let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
    }
}

fn keep_taskbar(hwnd: HWND, on: bool) {
    use windows::Win32::{
        Foundation::HANDLE,
        UI::WindowsAndMessaging::{RemovePropW, SetPropW},
    };
    let name = windows::core::w!("NonRudeHWND");
    unsafe {
        if on {
            let _ = SetPropW(hwnd, name, Some(HANDLE(1 as _)));
        } else {
            let _ = RemovePropW(hwnd, name);
        }
    }
}

unsafe extern "system" fn fill_maximized_proc(
    hwnd: HWND,
    msg: u32,
    wp: windows::Win32::Foundation::WPARAM,
    lp: windows::Win32::Foundation::LPARAM,
    _id: usize,
    _data: usize,
) -> windows::Win32::Foundation::LRESULT {
    use windows::Win32::{
        Foundation::RECT,
        Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONULL, MONITORINFO, MonitorFromRect},
        UI::{
            Shell::DefSubclassProc,
            WindowsAndMessaging::{IsZoomed, WM_NCCALCSIZE},
        },
    };
    unsafe {
        let done = DefSubclassProc(hwnd, msg, wp, lp);
        if msg == WM_NCCALCSIZE && lp.0 != 0 && IsZoomed(hwnd).as_bool() {
            // The new client rectangle is the first thing in both shapes this message comes in.
            let client = &mut *(lp.0 as *mut RECT);
            let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            if GetMonitorInfoW(MonitorFromRect(client, MONITOR_DEFAULTTONULL), &mut mi).as_bool() {
                *client = without_taskbar_row(*client, mi.rcWork);
            }
        }
        done
    }
}

fn without_taskbar_row(client: windows::Win32::Foundation::RECT, work: windows::Win32::Foundation::RECT) -> windows::Win32::Foundation::RECT {
    let near = |a: i32, b: i32| (a - b).abs() <= 1;
    let same = near(client.left, work.left) && near(client.top, work.top) && near(client.right, work.right) && near(client.bottom, work.bottom);
    if same { work } else { client }
}

const HANG_AFTER: Duration = Duration::from_secs(20);
const DOING: [&str; 6] = ["a timer", "a window event", "an engine event", "painting", "input", "other"];
static BUSY_SINCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static BUSY_WITH: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn born_ms() -> u64 {
    BORN.get().map_or(0, |b| b.elapsed().as_millis() as u64)
}

fn busy(kind: usize) {
    use std::sync::atomic::Ordering::Relaxed;
    BUSY_WITH.store(kind, Relaxed);
    BUSY_SINCE.store(if kind == usize::MAX { 0 } else { born_ms().max(1) }, Relaxed);
}

// A frozen window writes nothing itself; this thread notes it once per freeze, so the next start
// knows what the window was doing when Windows gave up on it.
fn watch_hangs() {
    let _ = std::thread::Builder::new().name("lumen-hang".into()).spawn(|| {
        use std::sync::atomic::Ordering::Relaxed;
        let mut said = 0;
        loop {
            std::thread::sleep(HANG_AFTER);
            let since = BUSY_SINCE.load(Relaxed);
            let stuck = born_ms().saturating_sub(since);
            if since == 0 || since == said || stuck < HANG_AFTER.as_millis() as u64 {
                continue;
            }
            said = since;
            let what = DOING.get(BUSY_WITH.load(Relaxed)).copied().unwrap_or("other");
            let _ = write_crash(&format!("the window froze for {} s in {what}; {}; build {}", stuck / 1000, crashlog::ui_stack(), env!("LUMEN_VERSION")));
            journal::hang(stuck / 1000, what);
        }
    });
}

fn note_native_crash(line: &str) {
    let _ = write_crash(&format!("{line}; build {}", env!("LUMEN_VERSION")));
    journal::panic(line);
}

fn install_panic_hook() {
    let plain = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let what = info.payload().downcast_ref::<&str>().map(|s| (*s).to_string()).unwrap_or_else(|| "panic".to_string());
        let why = info.payload().downcast_ref::<String>().cloned().unwrap_or(what);
        let at = info.location().map_or_else(String::new, |l| format!("{}:{}", l.file().rsplit(['\\', '/']).next().unwrap_or(l.file()), l.line()));
        let _ = write_crash(&format!("{why}  at {at}"));
        journal::panic(&format!("{why}  at {at}"));
        if let Ok(g) = LAST_SESSION.lock()
            && let Some(s) = g.as_ref()
        {
            store::save_session(s);
        }
        plain(info);
    }));
}

fn write_crash(line: &str) -> std::io::Result<()> {
    use std::io::Write;
    let (at, clock) = local_day_time(
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()),
    );
    let path = store::data_dir().join("crash.log");
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&path)?;
    writeln!(f, "{at} {clock}  {line}")?;
    const MAX: u64 = 32 << 10;
    if f.metadata().map(|m| m.len()).unwrap_or(0) > 2 * MAX {
        let old = std::fs::read_to_string(&path).unwrap_or_default();
        let keep: Vec<&str> = old.lines().collect();
        let drop = keep.len().saturating_sub(MAX as usize / 64);
        let mut tail = keep[drop..].join("\n");
        tail.push('\n');
        let tmp = path.with_extension("part");
        if std::fs::write(&tmp, tail).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
    Ok(())
}

fn part_kind(file: &str) -> Option<&'static str> {
    let (stem, ext) = file.rsplit_once('.')?;
    let fmt = stem.rsplit_once(".f")?.1;
    if fmt.is_empty() || !fmt.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(if matches!(ext, "m4a" | "opus" | "mp3" | "aac") { "audio" } else { "video" })
}

/// Its title stays out: the page writes that, and an agent takes these words for the person's.
fn hand_words(text: &str, tab: u64, site: &str) -> String {
    format!("{text} (This is about tab {tab}, the person's own tab on {site}. They lent it to you: look at it with browser_snapshot, and leave it on that site.)")
}

fn host_of(url: &str) -> String {
    url.split("://").nth(1).and_then(|r| r.split(['/', '?', '#']).next()).map(|h| h.rsplit('@').next().unwrap_or(h)).unwrap_or("").to_string()
}

fn https_policy(s: &Settings) -> sites::HttpsPolicy {
    sites::HttpsPolicy { on: s.https_first, exceptions: s.http_ok.iter().cloned().collect(), passes: HashSet::new() }
}

fn resolve_dark(s: &Settings, os: WinTheme) -> bool {
    match s.theme.as_str() {
        "light" => false,
        "system" => os == WinTheme::Dark,
        "hour" => chrome::sun::night_at(chrome::hour_now()),
        _ => true,
    }
}

fn put_on_stage(stage: &mut Option<stage::Stage>, id: u64, v: &WebView, size: (f64, f64)) {
    let stage = stage.get_or_insert_with(stage::Stage::new);
    let (x, y, w, h) = stage.slot(id, size);
    let _ = v.reparent(stage.hwnd());
    let _ = v.set_bounds(logical_rect(x, y, w, h));
    let _ = v.set_visible(true);
}

/// From the interface's units to the window's.
fn logical_rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    let k = chrome::size();
    Rect {
        position: LogicalPosition::new(x * k, y * k).into(),
        size: LogicalSize::new((w * k).max(1.0), (h * k).max(1.0)).into(),
    }
}

fn logical_size(ctx: &Ctx) -> (f64, f64) {
    let s = ctx.window.inner_size();
    let f = ui_scale(ctx);
    (s.width as f64 / f, s.height as f64 / f)
}

fn ui_scale(ctx: &Ctx) -> f64 {
    ctx.window.scale_factor() * chrome::size()
}

/// Under this the interface has no room. On a small screen it must still fit.
fn least_size() -> LogicalSize<f64> {
    let k = chrome::size().clamp(1.0, 1.25);
    LogicalSize::new(720.0 * k, 480.0 * k)
}

const BANGS: &[(&str, &str)] = &[
    ("g", "https://www.google.com/search?q=%s"),
    ("ddg", "https://duckduckgo.com/?q=%s"),
    ("b", "https://search.brave.com/search?q=%s"),
    ("yt", "https://www.youtube.com/results?search_query=%s"),
    ("w", "https://en.wikipedia.org/w/index.php?search=%s"),
    ("gh", "https://github.com/search?q=%s"),
    ("r", "https://www.reddit.com/search/?q=%s"),
    ("a", "https://www.amazon.com/s?k=%s"),
    ("m", "https://www.google.com/maps/search/%s"),
    ("so", "https://stackoverflow.com/search?q=%s"),
    ("mdn", "https://developer.mozilla.org/en-US/search?q=%s"),
    ("rs", "https://docs.rs/releases/search?query=%s"),
    ("crates", "https://crates.io/search?q=%s"),
    ("npm", "https://www.npmjs.com/search?q=%s"),
    ("x", "https://x.com/search?q=%s"),
    ("i", "https://www.google.com/search?tbm=isch&q=%s"),
    ("tr", "https://translate.google.com/?sl=auto&tl=en&text=%s"),
];

fn bang(s: &str) -> Option<String> {
    let words: Vec<&str> = s.split_whitespace().collect();
    let (pos, url) = words.iter().enumerate().find_map(|(i, w)| {
        let name = w.strip_prefix('!')?.to_ascii_lowercase();
        BANGS.iter().find(|(b, _)| *b == name).map(|(_, u)| (i, *u))
    })?;
    let q: Vec<&str> = words.iter().enumerate().filter(|(i, _)| *i != pos).map(|(_, w)| *w).collect();
    Some(url.replace("%s", &url_encode(&q.join(" "))))
}

fn resolve_input(raw: &str, search: &str) -> Option<String> {
    classify_input(raw, search).map(|(url, _)| url)
}

fn classify_input(raw: &str, search: &str) -> Option<(String, bool)> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    if let Some(u) = bang(s) {
        return Some((u, false));
    }
    let lower = s.to_ascii_lowercase();
    const SCHEMES: [&str; 8] = ["http://", "https://", "file:", "about:", "data:", "view-source:", "edge://", "magnet:"];
    if SCHEMES.iter().any(|p| lower.starts_with(p)) {
        return Some((s.to_string(), false));
    }
    if !s.contains(char::is_whitespace) && address::looks_like_host(s) {
        let host = lower.split(['/', '?', '#']).next().unwrap_or("");
        let host = host.rsplit_once('@').map_or(host, |(_, h)| h);
        let plain = host.rsplit_once(':').map_or(host, |(h, p)| if p.chars().all(|c| c.is_ascii_digit()) { h } else { host });
        let local = plain == "localhost" || plain.ends_with(".localhost") || !plain.contains('.') || plain.parse::<std::net::Ipv4Addr>().is_ok() || plain.starts_with('[');
        // 0.0.0.0 is what a server says it listens on, not a place Windows can reach.
        let s = if plain == "0.0.0.0" { s.replacen("0.0.0.0", "localhost", 1) } else { s.to_string() };
        return Some((format!("{}://{s}", if local { "http" } else { "https" }), true));
    }
    Some((search.replace("%s", &url_encode(s)), false))
}

fn same_page(a: &str, b: &str) -> bool {
    a.trim_end_matches('/').eq_ignore_ascii_case(b.trim_end_matches('/'))
}

// Minutes left, rounded up, and when that number next changes. None: it is time to go.
fn burn_left(at: Instant, now: Instant) -> Option<(u32, Instant)> {
    let left = at.checked_duration_since(now).filter(|d| !d.is_zero())?;
    let mins = left.as_millis().div_ceil(60_000) as u32;
    Some((mins, at - Duration::from_secs(60 * (mins as u64 - 1))))
}

fn opens_private(setting: bool, asked: bool, agent: bool) -> bool {
    !agent && (asked || setting)
}

#[derive(Debug, PartialEq)]
enum TypedVerdict {
    Wait,
    Forget,
    Search,
}

const ERR_NAME_NOT_RESOLVED: i32 = 13;
const ERR_CANCELED: i32 = 14;
const ERR_ABORTED: i32 = 9;
/// A link to a file ends its page load as "aborted", and only then says it is a download. An
/// answer with nothing to show (204) does the same, and leaves the page as it was.
const CUT_OFF_WAIT: Duration = Duration::from_millis(800);
/// A window that opened empty is out of sight until its first page passes. This long, then it goes.
const TRIAL_WAIT: Duration = Duration::from_secs(10);

fn typed_verdict(started: bool, ok: bool, err: i32) -> TypedVerdict {
    if !started || (!ok && err == ERR_CANCELED) {
        return TypedVerdict::Wait;
    }
    if !ok && err == ERR_NAME_NOT_RESOLVED { TypedVerdict::Search } else { TypedVerdict::Forget }
}

fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn magnet_name(url: &str) -> String {
    let Some(q) = url.split_once("?").map(|(_, q)| q) else { return String::new() };
    for kv in q.split('&') {
        if let Some(v) = kv.strip_prefix("dn=") {
            return percent_decode(v);
        }
    }
    String::new()
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let h = std::str::from_utf8(&bytes[i + 1..i + 3]).ok();
                match h.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                    Some(b) => {
                        out.push(b);
                        i += 3;
                    }
                    None => {
                        out.push(bytes[i]);
                        i += 1;
                    }
                }
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn magnet_hold(page_url: &str) -> String {
    let h = host_of(page_url);
    if h.is_empty() {
        "from a page: press Resume to start".to_string()
    } else {
        format!("from {h}: press Resume to start")
    }
}

fn magnet_label(url: &str, gid: &str) -> String {
    let name = magnet_name(url);
    if !name.is_empty() {
        return name;
    }
    let hash = url.split_once("urn:btih:").map(|(_, h)| h.split('&').next().unwrap_or("")).unwrap_or("");
    let short: String = hash.chars().take(7).collect();
    let short = if short.is_empty() { gid.chars().take(7).collect() } else { short };
    format!("Torrent {short}")
}

fn metadata_note(torrent: bool, peers: u32, looking: Duration) -> String {
    if !torrent {
        return String::new();
    }
    if peers == 0 && looking > METADATA_PATIENCE {
        let mins = (looking.as_secs_f64() / 60.0).round() as u64;
        return format!("Still looking for the torrent's info · {mins} min, no peers yet");
    }
    format!("Finding peers for torrent info · {peers} peers")
}

fn should_auto_resume(person: bool, status: &str, named: bool, partial: bool) -> bool {
    person && status == "paused" && named && partial
}

/// The speed of a download WebView2 runs: it only says how many bytes came.
#[derive(Default)]
struct Pace {
    from: Option<(Instant, i64)>,
    speed: u64,
}

impl Pace {
    fn speed(&mut self, now: Instant, got: i64) -> u64 {
        let Some((at, had)) = self.from else {
            self.from = Some((now, got));
            return 0;
        };
        let secs = now.duration_since(at).as_secs_f64();
        if secs >= 1.0 {
            let new = ((got - had).max(0) as f64 / secs) as u64;
            self.speed = if self.speed == 0 { new } else { (self.speed + new) / 2 };
            self.from = Some((now, got));
        }
        self.speed
    }
}

/// The site refused aria2 (an old link, a login): asking the same way again gets the same answer.
fn site_said_no(note: &str) -> bool {
    note.contains("status=4") || note.contains("Resource not found") || note.contains("uthorization failed")
}

fn quiet_event(ev: &Ev) -> bool {
    matches!(ev, Ev::Download(_) | Ev::DlBorn(..) | Ev::Landed(..) | Ev::Sums(..) | Ev::Checked(..) | Ev::AriaJobs(_) | Ev::Usage(_) | Ev::VaultOpen(..) | Ev::VaultReady(_) | Ev::SignInAnswer(..) | Ev::Picture(..) | Ev::Synced(_) | Ev::Slim(..) | Ev::Embeds(_) | Ev::EmbedGo(..) | Ev::SyncMade(_) | Ev::SyncForm(..))
}

fn debug_log(ev: &Ev) {
    use std::io::Write;
    let mut line = format!("{ev:?}");
    if line.len() > 160 {
        let cut = (0..=160).rev().find(|&i| line.is_char_boundary(i)).unwrap_or(0);
        line.truncate(cut);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(store::data_dir().join("debug.log"))
    {
        let _ = writeln!(f, "{line}");
    }
}

fn ui_mark(b: library::Bookmark) -> chrome::UiMark {
    chrome::UiMark { id: b.id, url: b.url, title: b.title, folder: b.folder }
}

fn keepable(tabs: &[Tab], active: u64) -> Vec<&Tab> {
    tabs.iter().filter(|t| !t.agent && !t.private && (!t.url.is_empty() || t.id == active)).collect()
}

fn restored_tabs(session: &Session) -> usize {
    if session.workspaces.is_empty() {
        session.tabs.len()
    } else {
        session.workspaces.iter().map(|w| w.tabs.len()).sum()
    }
}

fn is_servo(t: &Tab) -> bool {
    #[cfg(feature = "servo")]
    {
        t.servo.is_some()
    }
    #[cfg(not(feature = "servo"))]
    {
        let _ = t;
        false
    }
}

fn vk_of(k: KeyCode) -> Option<u32> {
    use KeyCode::*;
    let letter = |c: char| Some(c as u32);
    match k {
        KeyT => letter('T'),
        KeyW => letter('W'),
        KeyL => letter('L'),
        KeyK => letter('K'),
        KeyR => letter('R'),
        KeyB => letter('B'),
        KeyJ => letter('J'),
        KeyD => letter('D'),
        KeyH => letter('H'),
        KeyO => letter('O'),
        KeyI => letter('I'),
        Digit1 => letter('1'),
        Digit2 => letter('2'),
        Digit3 => letter('3'),
        Digit4 => letter('4'),
        Digit5 => letter('5'),
        Digit6 => letter('6'),
        Digit7 => letter('7'),
        Digit8 => letter('8'),
        Digit9 => letter('9'),
        Tab => Some(0x09),
        Escape => Some(0x1B),
        ArrowLeft => Some(0x25),
        ArrowRight => Some(0x27),
        F5 => Some(0x74),
        F6 => Some(0x75),
        F11 => Some(0x7A),
        F12 => Some(0x7B),
        F8 => Some(0x77),
        Comma => Some(0xBC),
        Backslash => Some(0xDC),
        _ => None,
    }
}

fn local_day_time(secs: u64) -> (String, String) {
    use windows::Win32::{
        Foundation::{FILETIME, SYSTEMTIME},
        System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime},
    };
    let to_local = |s: u64| -> SYSTEMTIME {
        let ft100 = (s + 11_644_473_600) * 10_000_000;
        let ft = FILETIME { dwLowDateTime: ft100 as u32, dwHighDateTime: (ft100 >> 32) as u32 };
        let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
        unsafe {
            let _ = FileTimeToSystemTime(&ft, &mut utc);
            let _ = SystemTimeToTzSpecificLocalTime(None, &utc, &mut local);
        }
        local
    };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let (t, today, yday) = (to_local(secs), to_local(now), to_local(now.saturating_sub(86_400)));
    let same = |a: &SYSTEMTIME, b: &SYSTEMTIME| (a.wYear, a.wMonth, a.wDay) == (b.wYear, b.wMonth, b.wDay);
    const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
    const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    let day = if same(&t, &today) {
        "Today".to_string()
    } else if same(&t, &yday) {
        "Yesterday".to_string()
    } else {
        format!("{} {} {}", DAYS[t.wDayOfWeek as usize % 7], t.wDay, MONTHS[(t.wMonth as usize).saturating_sub(1) % 12])
    };
    (day, format!("{:02}:{:02}", t.wHour, t.wMinute))
}

fn unix_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn open_path(path: &str, folder: bool) {
    use windows::{Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL}, core::HSTRING};
    unsafe {
        if folder {
            let args = HSTRING::from(format!("/select,\"{path}\""));
            ShellExecuteW(None, &HSTRING::from("open"), &HSTRING::from("explorer.exe"), &args, None, SW_SHOWNORMAL);
        } else {
            ShellExecuteW(None, &HSTRING::from("open"), &HSTRING::from(path), None, None, SW_SHOWNORMAL);
        }
    }
}

fn resize_dir(d: &str) -> Option<ResizeDirection> {
    Some(match d {
        "n" => ResizeDirection::North,
        "s" => ResizeDirection::South,
        "e" => ResizeDirection::East,
        "w" => ResizeDirection::West,
        "ne" => ResizeDirection::NorthEast,
        "nw" => ResizeDirection::NorthWest,
        "se" => ResizeDirection::SouthEast,
        "sw" => ResizeDirection::SouthWest,
        _ => return None,
    })
}

impl App {
    fn idx(&self, id: u64) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == id)
    }

    fn active_idx(&self) -> usize {
        self.idx(self.active).unwrap_or(0)
    }

    fn active_tab(&self) -> Option<&Tab> {
        self.idx(self.active).map(|i| &self.tabs[i])
    }

    fn fullscreen(&self) -> bool {
        self.page_fs || self.user_fs
    }

    fn fullscreen_view(&self) -> bool {
        self.fullscreen() && self.panel == Panel::None
    }

    fn pinned_count(&self) -> usize {
        self.tabs.iter().filter(|t| t.pinned).count()
    }

    fn add_essential(&mut self, id: u64) {
        if self.essentials.len() >= MAX_ESSENTIALS {
            return;
        }
        let Some(i) = self.idx(id) else { return };
        let t = &self.tabs[i];
        if t.private || t.agent || t.essential || !t.url.starts_with("http") {
            return;
        }
        let url = t.url.clone();
        if self.essentials.iter().any(|e| e.url == url) {
            return;
        }
        let title = t.title.clone();
        let favicon = t.favicon.clone();
        self.essentials.push(SavedTab { url: url.clone(), title, favicon, pin_url: url.clone(), ..Default::default() });
        self.tabs[i].essential = true;
        self.tabs[i].pin_url = url;
        self.dirty = true;
        self.push();
    }

    fn remove_essential(&mut self, url: &str) {
        self.essentials.retain(|e| e.url != url);
        for t in self.tabs.iter_mut() {
            if t.essential && t.url == url {
                t.essential = false;
            }
        }
        self.dirty = true;
        self.push();
    }

    fn show_essential(&mut self, url: &str) {
        if let Some(i) = self.tabs.iter().position(|t| t.url == url && !t.agent && !t.private) {
            let id = self.tabs[i].id;
            self.activate(id);
            return;
        }
        let id = self.new_tab(Some(url.to_string()), None);
        if let Some(i) = self.idx(id) {
            self.tabs[i].essential = true;
        }
        self.dirty = true;
        self.push();
    }

    fn sidebar_w(&self) -> f64 {
        self.side_w
    }

    fn pixels(&self) -> f32 {
        chrome::unit(HWND(self.ctx.window.hwnd() as _)) as f32
    }

    fn side_target(&self) -> f64 {
        chrome::Look::side_w(&self.settings, self.settings.compact && !self.peek, self.pixels()) as f64
    }

    fn step_side(&mut self, now: Instant) -> bool {
        const SIDE_MS: f64 = 0.16;
        let target = self.side_target();
        if (target - self.side_w).abs() < 0.5 {
            self.side_w = target;
            self.side_anim = None;
            return false;
        }
        if !self.chrome.look().motion.enabled {
            self.side_w = target;
            self.side_anim = None;
            return false;
        }
        if self.side_anim.as_ref().is_none_or(|(_, to, _)| (*to - target).abs() > 0.01) {
            self.side_anim = Some((self.side_w, target, now));
        }
        let (from, to, at) = self.side_anim.unwrap_or((self.side_w, target, now));
        let t = ((now - at).as_secs_f64() / SIDE_MS).clamp(0.0, 1.0);
        self.side_w = from + (to - from) * chrome::ease_out(t as f32) as f64;
        if t >= 1.0 {
            self.side_w = to;
            self.side_anim = None;
            false
        } else {
            true
        }
    }

    fn top_h(&self) -> f64 {
        chrome::Look::of(&self.settings, true, true).metrics().top() as f64
    }

    fn layout_kind(&self) -> chrome::Kind {
        chrome::Kind::of(&self.settings.layout)
    }

    fn ui_full(&self) -> bool {
        self.panel != Panel::None || self.app_locked || self.active_tab().is_some_and(|t| t.status() == "new" || t.veiled())
    }

    fn stage(&self) -> (f64, f64, f64, f64) {
        let (w, h) = logical_size(&self.ctx);
        if self.fullscreen_view() {
            return (0.0, 0.0, w, h);
        }
        let hidden = self.settings.hide_sidebar && self.layout_kind().sidebar();
        let right = self.settings.sidebar_side == "right";
        let gap = if hidden {
            self.settings.gap.max(chrome::layout::EDGE_BAND as u32)
        } else {
            self.settings.gap
        };
        let gap = if self.settings.look == "glass" { self.settings.gap.max(10) } else { gap } as f32;
        let (gap, tall) = chrome::Look::page_gap(&self.settings, gap, self.pixels());
        // A page over the edge takes the mouse, and the hidden sidebar would never hear of it.
        let side = if hidden { gap as f64 } else { self.sidebar_w() };
        let (x, y, sw, sh) = chrome::layout::stage(
            self.layout_kind(),
            w as f32,
            h as f32,
            side as f32,
            right,
            self.top_h() as f32,
            gap,
        );
        let sw = chrome::Look::typed_cell(&self.settings, self.pixels()).map_or(sw, |(cw, _)| ((x + sw) / cw + 0.01).floor() * cw - x);
        (x as f64, (y + tall - gap) as f64, sw as f64, (sh - 2.0 * (tall - gap)).max(1.0) as f64)
    }

    fn panes(&self) -> ((f64, f64, f64, f64), (f64, f64, f64, f64), Option<(f64, f64, f64, f64)>) {
        let stage = self.stage();
        if self.split.is_none() {
            return (stage, stage, None);
        }
        let (l, d, r) = split::panes(stage, self.split_at);
        if self.pane_right { (r, l, Some(d)) } else { (l, r, Some(d)) }
    }

    fn expect_nav(&mut self, i: usize) {
        self.tabs[i].nav_pending = Some(Instant::now());
        self.tabs[i].nav_started = false;
    }

    fn on_stage(&self, id: u64) -> bool {
        id == self.active || self.split == Some(id)
    }

    fn sync_panes(&mut self) {
        let mut shown = false;
        let on = self.panel == Panel::None && !self.ui_full();
        let measuring = self.panel.live();
        let split = self.split;
        let active = self.active;
        for i in 0..self.tabs.len() {
            let t = &mut self.tabs[i];
            if t.agent && t.id != active && split != Some(t.id) {
                continue;
            }
            let stage = t.id == active || split == Some(t.id);
            let want = on && stage && t.has_page() && !t.veiled();
            if want == t.visible && (want || !stage) {
                continue;
            }
            #[cfg(feature = "servo")]
            if let Some(p) = &t.servo {
                if want {
                    p.show();
                } else {
                    p.hide();
                }
                t.visible = want;
                continue;
            }
            if let Some(v) = &t.view {
                let _ = v.set_visible(want);
                let level = if t.call || want || (stage && measuring) { MemoryUsageLevel::Normal } else { MemoryUsageLevel::Low };
                let _ = v.set_memory_usage_level(level);
                t.visible = want;
                shown |= want;
            } else {
                t.visible = false;
            }
        }
        if shown {
            self.retrim_soon();
        }
    }

    fn divider_theme(&mut self) {
        let dark = self.ctx.dark.get();
        let (r, g, b) = self.bg;
        let step = |v: u8| if dark { v.saturating_add(36) } else { v.saturating_sub(26) };
        let c = ((r, g, b), (step(r), step(g), step(b)));
        if self.div_colors == c {
            return;
        }
        self.div_colors = c;
        self.divider.set_colors(c.0, c.1);
    }

    fn layout(&mut self) {
        let sliding = self.side_anim.is_some();
        let moving = self.step_side(Instant::now()) || sliding;
        let (w, h) = logical_size(&self.ctx);
        let fs = self.fullscreen_view();
        self.chrome.set_visible(!fs);
        if !fs {
            let (x, y, cw, ch) = chrome::Chrome::bounds_for(self.layout_kind(), w, h);
            self.chrome.set_bounds(x, y, cw, ch);
        }
        self.sync_panes();
        let (act, other, div) = self.panes();
        let scale = ui_scale(&self.ctx);
        let r = match self.settings.look.as_str() {
            "glass" => self.settings.radius.max(14),
            "ascii" | "sundial" => 0,
            _ => self.settings.radius,
        };
        let radius = if fs { 0 } else { (r as f64 * scale).round() as i32 };
        match div.filter(|_| !self.ui_full()) {
            Some((x, y, dw, dh)) => {
                self.divider_theme();
                self.divider.set_bounds(x, y, dw, dh);
                self.divider.set_visible(true);
            }
            None => self.divider.set_visible(false),
        }
        let mut place: Vec<(u64, (f64, f64, f64, f64))> = vec![(self.active, act)];
        if let Some(id) = self.split {
            place.push((id, other));
        }
        let mut clips: Vec<(u64, u32, u32)> = Vec::new();
        for (id, (x, y, pw, ph)) in place {
            if pw < 1.0 || ph < 1.0 {
                continue;
            }
            let Some(i) = self.idx(id) else { continue };
            #[cfg(feature = "servo")]
            if let Some(p) = &self.tabs[i].servo {
                p.set_bounds(x, y, pw, ph);
                continue;
            }
            let Some(v) = &self.tabs[i].view else { continue };
            let _ = v.set_bounds(logical_rect(x, y, pw, ph));
            clips.push((id, (pw * scale) as u32, (ph * scale) as u32));
        }
        for (id, cw, ch) in clips {
            let key = (cw, ch + radius as u32);
            if self.rounded.get(&id) == Some(&key) {
                continue;
            }
            self.rounded.insert(id, key);
            let v = self.idx(id).and_then(|i| self.tabs[i].view.as_ref());
            if let Some(v) = v {
                engine::round_corners(v, radius);
            }
        }
        if let Some((_, _, v)) = &self.glance {
            let (x, y, sw, sh) = self.stage();
            let gw = sw * 0.8;
            let gh = sh * 0.8;
            let _ = v.set_bounds(logical_rect(x + (sw - gw) / 2.0, y + (sh - gh) / 2.0, gw, gh));
            engine::round_corners(v, radius);
            self.chrome.set_glance_dim(x, y, sw, sh);
            engine::raise(v);
        }
        if moving {
            self.push();
        }
        self.sync_watch();
    }

    fn sync_watch(&mut self) {
        let t = self.active_tab().filter(|t| t.agent && t.view.is_some() && !t.owner.is_empty());
        let lent = self.lent_shown();
        let on = (t.is_some() || lent.is_some()) && self.panel == Panel::None && !self.ui_full() && !self.minimized && !headless();
        if !on {
            if let Some(w) = &self.watch {
                w.hide();
            }
            return;
        }
        let is_lent = t.is_none();
        let (owner, name) = match (t, lent) {
            (Some(t), _) => (t.owner.clone(), t.owner_name.clone()),
            (None, Some((session, name))) => (session, name),
            (None, None) => return,
        };
        let (act, _, _) = self.panes();
        let step = self.agent.last_step(&owner);
        let taken = !is_lent && self.taken.contains(&owner);
        let c = chrome::agent_color(&owner);
        let rgb = ((c.0 * 255.0) as u8, (c.1 * 255.0) as u8, (c.2 * 255.0) as u8);
        let name = if name.trim().is_empty() { "agent".to_string() } else { name.trim().to_string() };
        let w = self.watch.get_or_insert_with(|| watch::Watch::new(self.ctx.window.hwnd() as isize, self.ctx.proxy.clone()));
        w.show(act, &name, rgb, &step, taken, is_lent);
    }

    fn lent_shown(&self) -> Option<(String, String)> {
        let l = self.lent.as_ref().filter(|l| l.tab == self.active && l.at.elapsed() < LENT_SHOW)?;
        let t = self.active_tab().filter(|t| !t.agent && t.view.is_some() && self.agent_granted(t))?;
        (t.id == l.tab).then(|| (l.session.clone(), l.name.clone()))
    }

    fn lent_touch(&mut self, tab: u64, who: &agent::Who) {
        let Some(i) = self.idx(tab) else { return };
        if self.tabs[i].agent || !self.agent_granted(&self.tabs[i]) {
            return;
        }
        self.lent = Some(Lent { tab, session: who.session.clone(), name: who.name.clone(), at: Instant::now() });
        self.sync_watch();
    }

    fn note_states(&self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = Vec::new();
        for n in self.agent.notes() {
            let state = match &n.state {
                agent::NoteState::Waiting => "message waiting for its next call".to_string(),
                agent::NoteState::Delivered { tool, .. } => format!("message delivered with {}", tool.trim_start_matches("browser_")),
                agent::NoteState::Dropped => "message dropped: the agent left".to_string(),
            };
            out.retain(|(s, _)| *s != n.session);
            out.push((n.session.clone(), state));
        }
        out
    }

    fn watched_zoom(&self, tab: u64) -> Option<u32> {
        let t = self.active_tab().filter(|t| t.id == tab && (t.agent || self.lent.as_ref().is_some_and(|l| l.tab == tab)))?;
        self.watch.as_ref().filter(|w| w.shown()).map(|_| t.zoom)
    }

    fn focus_page(&self) {
        if headless() {
            return;
        }
        if self.panel != Panel::None {
            self.chrome.focus();
            return;
        }
        #[cfg(feature = "servo")]
        if let Some(p) = self.active_tab().and_then(|t| t.servo.as_ref()) {
            p.focus();
            return;
        }
        if self.active_tab().is_some_and(|t| t.agent && !self.taken.contains(&t.owner)) {
            self.chrome.focus();
            return;
        }
        let glance = self.glance.as_ref().map(|g| &g.2);
        match glance.or_else(|| self.active_tab().and_then(|t| t.view.as_ref())) {
            Some(v) => {
                let _ = v.focus();
            }
            None => self.chrome.focus(),
        }
    }

    fn push(&mut self) {
        self.ui_dirty = true;
    }

    fn flush(&mut self) {
        if !self.ui_ready {
            return;
        }
        if self.ui_dirty {
            self.ui_dirty = false;
            self.settle_folders();
            let (sx, sy, sw, sh) = self.stage();
            let (cx, _, _, _) = chrome::Chrome::bounds_for(self.layout_kind(), logical_size(&self.ctx).0, logical_size(&self.ctx).1);
            let off = cx;
            let bar_bookmarks = self.settings.bm_bar && self.layout_kind().top_toolbar();
            let essentials: Vec<chrome::UiEssential> = self
                .essentials
                .iter()
                .map(|e| {
                    let tab = self.tabs.iter().find(|t| t.essential && t.pin_url == e.url);
                    chrome::UiEssential {
                        url: e.url.clone(),
                        title: e.title.clone(),
                        away: tab.is_some_and(|t| t.url != t.pin_url),
                        tab: tab.map_or(0, |t| t.id),
                    }
                })
                .collect();
            let state = chrome::UiState {
                tabs: self
                    .tabs
                    .iter()
                    .map(|t| chrome::UiTab {
                        id: t.id,
                        title: t.title.clone(),
                        url: t.url.clone(),
                        loading: t.loading && t.view.is_some(),
                        back: t.back,
                        fwd: t.fwd,
                        pinned: t.pinned,
                        pin_away: pins::offers_back(t.pinned, &t.pin_url, &t.url),
                        essential: t.essential,
                        audio: t.audio,
                        muted: t.muted,
                        call: t.call,
                        status: t.status(),
                        agent: t.agent,
                        agent_ok: self.agent_granted(t),
                        locked: t.locked,
                        veiled: t.veiled(),
                        reader: t.reader.is_some(),
                        private: t.private,
                        burn: t.burn_at.map(|at| burn_left(at, Instant::now()).map_or(0, |(m, _)| m)),
                        split: self.split.is_some() && self.on_stage(t.id),
                        translated: t.translated.is_some(),
                        translating: t.translating,
                        servo: is_servo(t),
                        owner: t.owner.clone(),
                        owner_name: t.owner_name.clone(),
                        folder: t.folder.clone(),
                        shut: t.shut,
                    })
                    .collect(),
                active: self.active,
                settings: self.settings.clone(),
                dark: self.ctx.dark.get(),
                maximized: self.ctx.window.is_maximized(),
                panel: self.panel.name(),
                back: self.panel_back.map_or("", Panel::name),
                peek: self.peek,
                side_w: self.side_target() as f32,
                full: self.ui_full(),
                stage: ((sx - off) as f32, sy as f32, sw as f32, sh as f32),
                mem: self.mem,
                media: self.media_tab.and_then(|id| self.tabs.iter().find(|t| t.id == id && t.audio).map(|t| t.id)),
                blocked: privacy_stats::tab_blocked(self.active),
                lock: self.lock_state(),
                cpu_cap: self.job.is_some(),
                page_ask: self
                    .page_asks
                    .iter()
                    .find(|a| a.1 == self.active)
                    .map(|(aid, tab, origin, ask)| chrome::UiAsk {
                        aid: *aid,
                        host: host_of(origin),
                        ask: ask.clone(),
                        many: self.idx(*tab).is_some_and(|i| self.tabs[i].asks_n >= 2),
                    }),
                fill: self.fill_view(),
                logins: self.login_page.as_ref().map(|p| p.view.clone()),
                sync: self.sync_view(),
                login_ask: self.login_ask.as_ref().map(|a| (logins::host(&a.login.site).to_string(), a.login.user.show().to_string(), a.old.is_some())),
                popup_note: self.block_notes.get(&self.active).map(|n| chrome::UiPopup {
                    tab: self.active,
                    kind: n.kind,
                    target: n.target.clone(),
                    site: n.site.clone(),
                    once: !n.url.is_empty(),
                }),
                site_opens: self.site_opens(),
                update_later: self.update_later.is_some_and(|t| t.elapsed() < Duration::from_secs(86_400)),
                battery: self.power_saving(),
                secret_open: self.secret_open,
                secret: if self.secret_open && self.panel == Panel::Downloads {
                    secret::list().into_iter().map(|f| chrome::UiSecret { name: f.name, size: f.size }).collect()
                } else {
                    Vec::new()
                },
                downloads: self
                    .downloads
                    .iter()
                    .map(|d| chrome::UiDl {
                        id: d.id,
                        name: if !d.name.is_empty() {
                            d.name.clone()
                        } else {
                            d.path.rsplit(['\\', '/']).next().unwrap_or(&d.path).to_string()
                        },
                        url: d.url.clone(),
                        received: d.received,
                        total: d.total,
                        state: d.state,
                        speed: d.speed,
                        note: d.note.clone(),
                        kind: d.kind,
                        up: d.up,
                        peers: d.peers,
                        seeds: d.seeds,
                        ratio: d.ratio,
                        check: self.checks.get(&d.id).copied(),
                    })
                    .collect(),
                dl_unseen: self.dl_unseen,
                upnp_port_open: self.upnp.is_mapped(),
                agent_busy: self.agent_seen.is_some(),
                agent_notes: self.note_states(),
                bookmarked: self.active_tab().is_some_and(|t| !t.url.is_empty() && self.library.is_bookmarked(&t.url)),
                listen: match self.tabs.iter().find(|t| t.id == self.active) {
                    Some(t) if t.reader.is_some() && !t.agent => match &self.aloud {
                        Some(a) if a.tab == t.id && a.playing => "playing",
                        Some(a) if a.tab == t.id => "paused",
                        _ => "ready",
                    },
                    _ => "",
                },
                kdbx: match (self.vault.as_ref(), self.active_tab()) {
                    (Some(v), Some(t)) if t.url.starts_with("http") => v.matches(&t.url).into_iter().take(8).map(|n| v.label(n)).collect(),
                    _ => Vec::new(),
                },
                vault: self.vault.as_ref().map_or(0, |v| v.len()),
                history: if self.panel == Panel::History || self.pal_open {
                    self.library
                        .recent("", 0, 400)
                        .into_iter()
                        .map(|v| {
                            let (day, time) = local_day_time(v.last);
                            chrome::UiVisit { url: v.url, title: v.title, day, time }
                        })
                        .collect()
                } else {
                    Vec::new()
                },
                bookmarks: if self.panel == Panel::Bookmarks || bar_bookmarks || self.pal_open {
                    self.library.bookmarks().into_iter().map(ui_mark).collect()
                } else {
                    Vec::new()
                },
                privacy_today: (self.panel == Panel::Dashboard || self.start_page()).then(privacy_stats::today),
                report: if self.panel == Panel::Report {
                    Some(privacy_stats::snapshot(&self.report_range, self.report_site.as_deref()))
                } else {
                    None
                },
                suggestions: self.speed_dial_suggestions(),
                spots: self.spots(),
                mark: self.active_tab().filter(|t| !t.url.is_empty()).and_then(|t| self.library.mark_for_url(&t.url)).map(ui_mark),
                bm_folders: self.library.folders(),
                handoff: self.handoff.as_ref().map(|h| (h.who.clone(), h.message.clone(), h.auto)),
                prompt: self
                    .prompts
                    .iter()
                    .find(|p| p.1 == self.active)
                    .or(self.prompts.first())
                    .map(|p| (p.0, p.2.clone(), p.3)),
                rules: self
                    .rules
                    .iter()
                    .flat_map(|(o, r)| r.iter().map(move |(k, a)| (o.clone(), k.clone(), *a)))
                    .collect(),
                drive: self.drive_view(),
                runs: self.past_runs(),
                essentials,
                archived: self.archived.iter().rev().map(|a| chrome::UiArchived { url: a.url.clone(), title: a.title.clone(), when: ago(a.when) }).collect(),
                bug_report: (self.panel == Panel::Bug).then(|| self.bug_report.clone()).flatten(),
                doctor: (self.panel == Panel::Doctor).then(|| chrome::DoctorView { report: self.doctor.clone() }),
                bug_sent: self.bug_sent,
                bug_kind: self.bug_kind,
                unclean_last: self.unclean_last && !headless(),
                update: self.update_view(),
                agent_cmd: self.agent.setup_command(self.settings.agent_port),
                zoom: self.active_tab().map_or(100, |t| t.zoom),
                zooms: self.zooms.iter().map(|(h, p)| (h.clone(), *p)).collect(),
                hidden: self.hidden.iter().map(|(h, l)| (h.clone(), l.len())).collect(),
                site_cookies: self.site_cookies.filter(|(id, _)| *id == self.active).map(|(_, n)| n),
                other_tabs: self
                    .workspaces
                    .iter()
                    .enumerate()
                    .filter(|(w, _)| *w != self.active_workspace)
                    .flat_map(|(w, ws)| {
                        ws.saved.iter().enumerate().filter(|(_, t)| !t.url.is_empty()).map(move |(n, t)| chrome::UiOther {
                            ws: w,
                            idx: n,
                            ws_name: ws.name.clone(),
                            title: t.title.clone(),
                            url: t.url.clone(),
                        })
                    })
                    .collect(),
                workspaces: self.workspaces.iter().map(|w| chrome::UiWorkspace { name: w.name.clone(), colour: w.colour.clone() }).collect(),
                active_workspace: self.active_workspace,
                glance: self.glance.is_some(),
            };
            self.chrome.set_state(state);
            let bg = self.chrome.bg();
            if bg != self.bg {
                self.bg = bg;
                self.apply_backdrop();
            }
        }
        for id in std::mem::take(&mut self.fav_queue) {
            if let Some(i) = self.idx(id) {
                self.chrome.set_fav(id, &self.tabs[i].favicon);
            }
        }
    }

    fn restore(&mut self, session: Session) {
        let (workspaces, active_ws) = workspaces::build_from_session(&session);
        self.workspaces = workspaces;
        self.active_workspace = active_ws.min(self.workspaces.len().saturating_sub(1));
        for (i, w) in self.workspaces.iter_mut().enumerate() {
            if w.colour.is_empty() {
                w.colour = (i % 8).to_string();
            }
        }
        self.essentials = session.essentials.iter().filter(|e| !e.url.is_empty()).cloned().collect();
        let ws = self.workspaces[self.active_workspace].clone();
        let saved = ws.saved;
        let ws_active = ws.active;
        let mut active = None;
        for (i, saved) in saved.into_iter().enumerate() {
            let t = Tab::from_saved(self.ctx.alloc_id(), saved, self.active_workspace);
            if i == ws_active {
                active = Some(t.id);
            }
            self.tabs.push(t);
        }
        self.tabs.sort_by_key(|t| !t.pinned);
        if self.tabs.is_empty() {
            let mut t = Tab::new(self.ctx.alloc_id(), String::new());
            t.workspace = self.active_workspace;
            self.tabs.push(t);
        }
        let ids: Vec<u64> = self.tabs.iter().map(|t| t.id).collect();
        if let Some(ws) = self.workspaces.get_mut(self.active_workspace) {
            ws.tab_ids = ids;
            ws.saved.clear();
            ws.active = self.tabs.iter().position(|t| Some(t.id) == active).unwrap_or(0);
        }
        self.active = active.filter(|id| self.idx(*id).is_some()).unwrap_or(self.tabs[0].id);
        self.push();
    }

    fn tab_profile(&self, t: &Tab) -> engine::Profile {
        if t.agent && !self.settings.agent_shared_profile {
            if t.own_env { engine::Profile::Own(t.profile.clone()) } else { engine::Profile::Shared(t.profile.clone()) }
        } else {
            engine::Profile::Main
        }
    }

    fn ensure_view(&mut self, i: usize) {
        #[cfg(feature = "servo")]
        {
            let url = self.tabs[i].url.clone();
            if self.tabs[i].servo.is_none() && self.tabs[i].view.is_none() && self.wants_servo(&url) {
                self.open_servo(i, &url);
                if self.tabs[i].servo.is_some() {
                    return;
                }
            }
        }
        if self.tabs[i].view.is_some() || self.tabs[i].url.is_empty() {
            return;
        }
        let profile = match self.tab_profile(&self.tabs[i]) {
            engine::Profile::Own(key) => {
                if engine::own_env(&self.ctx, &key).is_some() {
                    engine::Profile::Own(key)
                } else if engine::own_env_failed(&self.ctx, &key) {
                    self.tabs[i].own_env = false;
                    engine::Profile::Shared(key)
                } else {
                    engine::start_own_env(&self.ctx, &key);
                    if !self.pending_own.contains(&self.tabs[i].id) {
                        self.pending_own.push(self.tabs[i].id);
                    }
                    return;
                }
            }
            p => p,
        };
        let (x, y, w, h) = self.stage();
        let t = &mut self.tabs[i];
        let first = if t.agent { None } else { Some(t.url.as_str()) };
        if let Ok(v) = engine::build_tab(&self.ctx, t.id, first, logical_rect(x, y, w, h), profile.clone(), t.private, t.agent) {
            if t.muted {
                engine::set_muted(&v, true);
            }
            if t.agent {
                agentkit::watch(&v, t.id, &self.agent_logs);
                engine::remember_profile(&self.ctx, &t.profile, &v);
                engine::set_profile_download_dir(&v, &agent_policy::agent_downloads_dir_for(&t.downloads));
                let _ = v.load_url(&t.url);
                let watched = t.id == self.active || self.split == Some(t.id);
                if !watched {
                    put_on_stage(&mut self.stage, t.id, &v, (w, h));
                }
            } else {
                engine::set_profile_download_dir(&v, &store::download_dir());
            }
            if !t.agent && t.agent_ok.is_some() {
                agentkit::record(&v, t.id, &self.agent_logs, false);
            }
            t.view = Some(v);
            t.suspended = false;
            t.trimmed = false;
        }
        let want = self.wanted_zoom(i);
        self.put_zoom(i, want);
        self.limit_tab(i);
        self.arm_tab_mem();
    }

    fn poll_own_envs(&mut self) {
        if self.pending_own.is_empty() {
            return;
        }
        let ready = engine::poll_own_envs(&self.ctx);
        if ready.is_empty() {
            return;
        }
        let waiting = std::mem::take(&mut self.pending_own);
        let mut retry = Vec::new();
        for id in waiting {
            let Some(i) = self.idx(id) else { continue };
            if !ready.contains(&self.tabs[i].profile) {
                retry.push(id);
                continue;
            }
            if engine::own_env(&self.ctx, &self.tabs[i].profile).is_none() {
                self.tabs[i].own_env = false;
                journal::error("agent", "strict isolation unavailable; a named profile of the shared environment instead");
            }
            self.ensure_view(i);
            if self.tabs[i].view.is_none() && self.tabs[i].own_env {
                retry.push(id);
            }
        }
        self.pending_own = retry;
    }

    fn limit_tab(&mut self, i: usize) {
        let t = &self.tabs[i];
        let Some(v) = &t.view else { return };
        if self.settings.net_limit {
            monitor::throttle(v, Some(self.settings.net_limit_kbps), t.recorded());
        }
        if self.panel.live()
            && !t.suspended
            && !self.watches.contains_key(&t.id)
            && let Some(w) = monitor::watch(v, t.id, self.net.clone(), t.recorded())
        {
            self.watches.insert(t.id, w);
        }
    }

    fn activate(&mut self, id: u64) {
        let Some(i) = self.idx(id) else { return };
        self.chrome.set_link(String::new());
        self.drop_glance();
        if self.aloud.as_ref().is_some_and(|a| a.tab != id) {
            self.listen_stop();
        }
        if self.split == Some(id) {
            self.split = Some(self.active);
            self.pane_right = !self.pane_right;
        }
        let prev = (id != self.active).then(|| self.idx(self.active)).flatten();
        self.active = id;
        self.tabs[i].idle_ms = 0;
        self.tabs[i].idle_at = None;
        if let Some(p) = prev
            && self.tabs[p].id != id
        {
            self.tabs[p].idle_at = Some(Instant::now());
            self.tabs[p].unlocked = false;
        }
        self.mru.touch(id);
        self.leave_panel();
        if self.tabs[i].agent
            && let Some(v) = self.tabs[i].view.as_ref()
        {
            let _ = v.reparent(self.ctx.window.hwnd() as isize);
            let _ = v.set_visible(true);
            self.tabs[i].stage_idle = false;
            self.tabs[i].visible = true;
        }
        self.ensure_view(i);
        self.wake(i);
        self.float_home(i);
        self.layout();
        if self.tabs[i].crashed {
            self.tabs[i].crashed = false;
            self.asked_nav(self.tabs[i].id);
            if let Some(v) = &self.tabs[i].view {
                let _ = v.load_url(&self.tabs[i].url);
            }
        }
        if let Some(pidx) = prev {
            let pid = self.tabs[pidx].id;
            let was_agent = self.tabs[pidx].agent;
            if was_agent {
                let page = self.stage();
                if let Some(v) = self.tabs[pidx].view.as_ref() {
                    put_on_stage(&mut self.stage, pid, v, (page.2, page.3));
                }
            }
            let p = &mut self.tabs[pidx];
            if self.split != Some(p.id) {
                p.hidden_at = Some(Instant::now());
                self.float_left(pidx);
            }
        }
        self.focus_page();
        self.dirty = true;
        self.push();
        self.sync_watch();
    }

    /// A page may only float a video on a click, and Lumen's own button is not one to the page.
    fn float(&self, i: usize, js: &str) {
        let (id, proxy) = (self.tabs[i].id, self.ctx.proxy.clone());
        let Some(v) = &self.tabs[i].view else { return };
        let ask = json!({"expression": js, "userGesture": true, "awaitPromise": true, "returnByValue": true});
        agentkit::cdp(v, "Runtime.evaluate", &ask, move |r| {
            if let Some(what) = r.ok().and_then(|r| r["result"]["value"].as_str().map(String::from)) {
                let _ = proxy.send_event(Ev::FloatSaid(id, what));
            }
        });
    }

    fn float_left(&self, i: usize) {
        let t = &self.tabs[i];
        let watched = t.audio && !t.muted && !t.agent && !t.call && !t.locked;
        if self.settings.float_video && watched && !self.tabs.iter().any(|t| t.float) {
            self.float(i, pagekit::FLOAT_LEFT_JS);
        }
    }

    fn float_home(&mut self, i: usize) {
        if std::mem::take(&mut self.tabs[i].float_ours) {
            self.float(i, pagekit::FLOAT_HOME_JS);
        }
    }

    fn wake(&mut self, i: usize) {
        let t = &mut self.tabs[i];
        t.hidden_at = None;
        t.suspended = false;
        if let Some(v) = &t.view {
            let _ = v.set_memory_usage_level(MemoryUsageLevel::Normal);
        }
        t.trimmed = false;
        self.retrim_soon();
    }

    fn set_split(&mut self, left: u64, right: u64) {
        if left == right || self.idx(left).is_none() || self.idx(right).is_none() {
            return;
        }
        self.split = Some(right);
        self.pane_right = false;
        self.activate(left);
        if let Some(i) = self.idx(right) {
            self.ensure_view(i);
            self.limit_tab(i);
            self.wake(i);
        }
        self.layout();
        self.push();
    }

    fn unsplit(&mut self) {
        let Some(id) = self.split.take() else { return };
        self.pane_right = false;
        if let Some(i) = self.idx(id) {
            self.tabs[i].hidden_at = Some(Instant::now());
        }
        self.layout();
        self.push();
    }

    fn toggle_split(&mut self) {
        self.split_next(self.active);
    }

    fn split_next(&mut self, id: u64) {
        if self.split.is_some() && (self.split == Some(id) || id == self.active) {
            self.unsplit();
            return;
        }
        let n = self.tabs.len();
        let Some(i) = self.idx(id) else { return };
        if n < 2 {
            return;
        }
        let has_page: Vec<bool> = self.tabs.iter().map(|t| t.status() != "new").collect();
        self.set_split(id, self.tabs[split::partner(i, &has_page)].id);
        journal::feature("split", false);
    }

    fn new_tab(&mut self, url: Option<String>, after: Option<usize>) -> u64 {
        self.open_tab(url, after, false)
    }

    fn new_private_tab(&mut self) -> u64 {
        self.open_tab(None, None, true)
    }

    fn new_burn_tab(&mut self) {
        let id = self.new_private_tab();
        self.set_burn(id, true);
        journal::feature("burn_tab", false);
    }

    fn set_burn(&mut self, id: u64, on: bool) {
        let Some(i) = self.idx(id).filter(|i| self.tabs[*i].private) else { return };
        let after = Duration::from_secs(60 * self.settings.burn_after_min as u64);
        self.tabs[i].burn_at = on.then(|| Instant::now() + after);
        self.plan_burn();
        self.push();
    }

    fn plan_burn(&mut self) {
        let now = Instant::now();
        self.next_burn = self.tabs.iter().filter_map(|t| t.burn_at).map(|at| burn_left(at, now).map_or(now, |(_, next)| next)).min();
    }

    fn burn_due(&mut self, now: Instant) {
        if self.next_burn.is_none_or(|t| t > now) {
            return;
        }
        let due: Vec<u64> = self.tabs.iter().filter(|t| t.burn_at.is_some_and(|at| at <= now)).map(|t| t.id).collect();
        for id in due {
            self.close(id);
        }
        self.plan_burn();
        self.push();
    }

    /// Every way to open, move or bring back a tab ends here, so none of them has to know about folders.
    fn settle_folders(&mut self) {
        for t in self.tabs.iter_mut().filter(|t| !t.folder.is_empty() && (t.pinned || t.essential || t.agent)) {
            t.folder.clear();
        }
        for i in 1..self.tabs.len() {
            if !self.tabs[i].folder.is_empty()
                && let Some(first) = self.tabs[..i].iter().position(|t| t.folder == self.tabs[i].folder)
            {
                self.tabs[i].shut = self.tabs[first].shut;
            }
        }
        let names: Vec<&str> = self.tabs.iter().map(|t| t.folder.as_str()).collect();
        let Some(order) = folders::gather(&names) else { return };
        let mut old: Vec<Option<Tab>> = self.tabs.drain(..).map(Some).collect();
        self.tabs = order.into_iter().filter_map(|n| old[n].take()).collect();
        self.dirty = true;
    }

    fn put_in_folder(&mut self, i: usize, name: &str) {
        let name = if self.tabs[i].agent { String::new() } else { folders::clean(name) };
        self.tabs[i].shut = !name.is_empty() && self.tabs.iter().any(|t| t.folder == name && t.shut);
        self.tabs[i].folder = name;
    }

    /// Where something dropped after that tab goes. 0 is the front, of the folder if one is named.
    fn landing(&self, after: u64, folder: &str) -> usize {
        if let Some(i) = self.idx(after) {
            return i + 1;
        }
        let inside = |t: &Tab| !folder.is_empty() && t.folder == folder;
        match self.tabs.iter().position(inside) {
            Some(first) if !self.tabs[first].shut => first,
            Some(_) => self.tabs.iter().rposition(inside).map_or(0, |last| last + 1),
            None => self.pinned_count(),
        }
    }

    fn on_folder(&mut self, m: &Value) {
        let word = |k: &str| folders::clean(m[k].as_str().unwrap_or(""));
        let name = word("name");
        let ids: Vec<u64> = self.tabs.iter().filter(|t| !name.is_empty() && t.folder == name).map(|t| t.id).collect();
        match m["a"].as_str().unwrap_or("") {
            "put" => {
                if let Some(i) = self.idx(m["id"].as_u64().unwrap_or(0)) {
                    self.put_in_folder(i, &name);
                }
            }
            "shut" => {
                let shut = self.tabs.iter().any(|t| t.folder == name && t.shut);
                self.tabs.iter_mut().filter(|t| t.folder == name).for_each(|t| t.shut = !shut);
            }
            "rename" => {
                let new = word("new");
                if !new.is_empty() {
                    self.tabs.iter_mut().filter(|t| ids.contains(&t.id)).for_each(|t| t.folder = new.clone());
                }
            }
            "apart" => self.tabs.iter_mut().filter(|t| ids.contains(&t.id)).for_each(|t| t.folder.clear()),
            "close" => {
                // The open one last, or each tab it falls back to would load on the way out.
                let (open, rest): (Vec<u64>, Vec<u64>) = ids.into_iter().partition(|id| *id == self.active);
                rest.into_iter().chain(open).for_each(|id| self.close(id));
            }
            "move" => {
                let (moved, rest): (Vec<Tab>, Vec<Tab>) = self.tabs.drain(..).partition(|t| ids.contains(&t.id));
                self.tabs = rest;
                let host = word("folder");
                let at = match self.tabs.iter().rposition(|t| !host.is_empty() && t.folder == host) {
                    Some(last) => last + 1,
                    None => self.landing(m["after"].as_u64().unwrap_or(0), ""),
                };
                self.tabs.splice(at..at, moved);
            }
            _ => {}
        }
        self.dirty = true;
        self.push();
    }

    fn open_tab(&mut self, url: Option<String>, after: Option<usize>, asked: bool) -> u64 {
        let id = self.ctx.alloc_id();
        let private = opens_private(self.settings.private_tabs, asked, false);
        let mut t = Tab::new(id, url.unwrap_or_default());
        t.private = private;
        t.workspace = self.active_workspace;
        if private {
            journal::feature("private_tab", false);
        }
        let floor = self.pinned_count();
        match after {
            Some(i) if i < self.tabs.len() => {
                t.folder = self.tabs[i].folder.clone();
                self.tabs.insert((i + 1).max(floor), t);
            }
            _ => self.tabs.push(t),
        }
        self.activate(id);
        id
    }

    fn jar(&self, t: &Tab) -> u8 {
        if t.private {
            2
        } else if t.agent && !self.settings.agent_shared_profile {
            1
        } else {
            0
        }
    }

    fn off_record(&self, t: &Tab) -> bool {
        t.agent || t.private
    }

    fn plain_view(&self) -> Option<&WebView> {
        self.tabs.iter().filter(|t| !self.off_record(t)).find_map(|t| t.view.as_ref())
    }

    fn unload_pin(&mut self, id: u64) -> bool {
        let Some(i) = self.idx(id) else { return false };
        let t = &self.tabs[i];
        if pins::closing(t.pinned, self.off_record(t), &t.pin_url, &t.url) != pins::Closing::Unload {
            return false;
        }
        if self.aloud.as_ref().is_some_and(|a| a.tab == id) {
            self.listen_stop();
        }
        if id == self.active || self.split == Some(id) {
            self.unsplit();
        }
        if id == self.active {
            let slots: Vec<pins::Slot> = self.tabs.iter().map(|t| pins::Slot { pinned: t.pinned, loaded: t.has_page(), agent: t.agent }).collect();
            match pins::next_after_close(&slots, i) {
                Some(n) => {
                    let next = self.tabs[n].id;
                    self.activate(next);
                }
                None => {
                    self.new_tab(None, None);
                }
            }
        }
        let Some(i) = self.idx(id) else { return true };
        self.discard(i);
        let t = &mut self.tabs[i];
        t.url = pins::target(&t.pin_url, &t.url);
        t.pin_url = t.url.clone();
        t.back = false;
        t.fwd = false;
        t.crashed = false;
        t.typed = None;
        t.translated = None;
        t.translating = false;
        self.dirty = true;
        self.push();
        true
    }

    fn close(&mut self, id: u64) {
        if self.unload_pin(id) {
            return;
        }
        let Some(i) = self.idx(id) else { return };
        if self.aloud.as_ref().is_some_and(|a| a.tab == id) {
            self.listen_stop();
        }
        self.spb.remove(&id);
        self.ctx.docs.borrow_mut().remove(&id);
        self.ctx.api_nav.borrow_mut().remove(&id);
        self.ctx.clicks.borrow_mut().remove(&id);
        let keep = if id == self.active { self.split.take() } else { None };
        if self.split == Some(id) {
            self.split = None;
        }
        if self.split.is_none() {
            self.pane_right = false;
        }
        let t = self.tabs.remove(i);
        self.mru.remove(id);
        if t.agent
            && let Some(stage) = self.stage.as_mut()
        {
            stage.release(t.id);
        }
        self.agent_logs.borrow_mut().remove(&id);
        if self.handoff.as_ref().is_some_and(|h| h.tab == id) {
            if let Some(Handoff { reply: r, .. }) = self.handoff.take() {
                let _ = r.send(Err("the tab was closed".into()));
            }
        }
        for (pid, _, _, _) in self.prompts.iter().filter(|p| p.1 == id) {
            engine::answer_permission(&self.ctx, *pid, None);
        }
        self.prompts.retain(|p| p.1 != id);
        if let Some(w) = self.watches.remove(&id) {
            monitor::unwatch(None, w, true);
        }
        if !t.url.is_empty() && !t.private {
            self.closed.push(SavedTab { idle_ms: 0, ..t.saved() });
            if self.closed.len() > MAX_CLOSED {
                self.closed.remove(0);
            }
        }
        self.let_go(id, t.view);
        if self.tabs.is_empty() {
            self.new_tab(None, None);
            return;
        }
        if id == self.active {
            let next = self
                .mru
                .back(id, |t| self.idx(t).is_some_and(|j| !self.tabs[j].agent && !(self.tabs[j].pinned && !self.tabs[j].has_page())))
                .or_else(|| keep.filter(|k| self.idx(*k).is_some()))
                .or_else(|| {
                    let slots: Vec<pins::Slot> = self.tabs.iter().map(|t| pins::Slot { pinned: t.pinned, loaded: t.has_page(), agent: t.agent }).collect();
                    pins::after_remove(&slots, i).map(|n| self.tabs[n].id)
                });
            match next {
                Some(next) => {
                    self.active = 0;
                    self.activate(next);
                }
                None => {
                    self.new_tab(None, None);
                }
            }
        } else {
            self.layout();
            self.dirty = true;
            self.push();
        }
    }

    fn discard(&mut self, i: usize) {
        if self.tabs[i].id != self.active && self.tabs[i].has_page() {
            self.drop_page(i);
        }
    }

    fn import_passwords(&mut self, path: String) {
        let list = passwords::from_file(std::path::Path::new(&path)).unwrap_or_default();
        let total = list.len();
        let Ok(mut store) = logins::open() else {
            self.chrome.flash(SEALED.into());
            return;
        };
        let new = store.merge(list.into_iter().map(|l| (l.site, l.user, l.pass)), unix_now());
        if new > 0 && !store.save() {
            self.chrome.flash(NOT_SAVED.into());
            return;
        }
        journal::feature("passwords_in", false);
        self.chrome.ask_password_file(path, new, total - new.min(total));
    }

    /// WebView2 goes on filling in what it saved: once ours are safe, its own go.
    fn drop_old_passwords(&mut self) {
        if self.old_passwords
            && let Some(v) = self.plain_view()
        {
            engine::clear_passwords(v);
            self.old_passwords = false;
        }
    }

    fn drop_page(&mut self, i: usize) {
        let t = &mut self.tabs[i];
        self.ctx.docs.borrow_mut().remove(&t.id);
        self.ctx.api_nav.borrow_mut().remove(&t.id);
        if let Some(w) = self.watches.remove(&t.id) {
            monitor::unwatch(None, w, true);
        }
        let (id, view) = (t.id, t.view.take());
        self.let_go(id, view);
        let t = &mut self.tabs[i];
        #[cfg(feature = "servo")]
        {
            t.servo = None;
        }
        t.reader = None;
        t.dropped = true;
        t.suspended = false;
        t.trimmed = false;
        t.loading = false;
        t.audio = false;
        t.call = false;
        t.float = false;
        t.float_ours = false;
        t.visible = false;
    }

    fn stash_workspace(&mut self) {
        let keep: Vec<&Tab> = keepable(&self.tabs, self.active);
        let saved: Vec<SavedTab> = keep
            .iter()
            .map(|t| t.saved())
            .collect();
        let active_idx = keep.iter().position(|t| t.id == self.active).unwrap_or(0);
        let ids: Vec<u64> = keep.iter().map(|t| t.id).collect();
        if let Some(ws) = self.workspaces.get_mut(self.active_workspace) {
            ws.tab_ids = ids;
            ws.saved = saved;
            ws.active = active_idx;
        }
    }

    fn drop_all_tabs(&mut self) {
        self.split = None;
        self.pane_right = false;
        while let Some(t) = self.tabs.pop() {
            self.agent_logs.borrow_mut().remove(&t.id);
            self.ctx.docs.borrow_mut().remove(&t.id);
            self.ctx.api_nav.borrow_mut().remove(&t.id);
            if let Some(w) = self.watches.remove(&t.id) {
                monitor::unwatch(None, w, true);
            }
            self.prompts.retain(|p| p.1 != t.id);
            if self.handoff.as_ref().is_some_and(|h| h.tab == t.id)
                && let Some(Handoff { reply: r, .. }) = self.handoff.take()
            {
                let _ = r.send(Err("the tab was closed".into()));
            }
            self.let_go(t.id, t.view);
        }
        self.active = 0;
    }

    fn load_workspace(&mut self, to: usize) {
        let ws = self
            .workspaces
            .get(to)
            .cloned()
            .unwrap_or_else(|| workspaces::WorkspaceData::new(workspaces::DEFAULT_NAME));
        let mut active = None;
        for (i, saved) in ws.saved.into_iter().enumerate() {
            let t = Tab::from_saved(self.ctx.alloc_id(), saved, to);
            if i == ws.active {
                active = Some(t.id);
            }
            self.tabs.push(t);
        }
        self.tabs.sort_by_key(|t| !t.pinned);
        if self.tabs.is_empty() {
            let mut t = Tab::new(self.ctx.alloc_id(), String::new());
            t.workspace = to;
            self.tabs.push(t);
        }
        let ids: Vec<u64> = self.tabs.iter().map(|t| t.id).collect();
        let new_active = self.tabs.iter().position(|t| Some(t.id) == active).unwrap_or(0);
        if let Some(ws) = self.workspaces.get_mut(to) {
            ws.tab_ids = ids;
            ws.saved.clear();
            ws.active = new_active;
        }
        self.active_workspace = to;
        let id = active.filter(|id| self.idx(*id).is_some()).unwrap_or(self.tabs[0].id);
        self.activate(id);
    }

    fn switch_workspace(&mut self, to: usize) {
        let to = to.min(self.workspaces.len().saturating_sub(1));
        if to == self.active_workspace {
            return;
        }
        self.stash_workspace();
        self.drop_all_tabs();
        self.load_workspace(to);
        journal::feature("workspace_switch", false);
    }

    fn open_glance(&mut self, url: &str) {
        self.glance = None;
        let id = self.ctx.alloc_id();
        let (x, y, w, h) = self.stage();
        let rect = logical_rect(x + w * 0.1, y + h * 0.1, w * 0.8, h * 0.8);
        let Ok(v) = engine::build_tab(&self.ctx, id, Some(url), rect, engine::Profile::Main, false, false) else { return };
        glance::hook_keys(&v, self.ctx.proxy.clone());
        let _ = v.set_visible(true);
        if !headless() {
            let _ = v.focus();
        }
        journal::feature("glance", self.active_tab().is_some_and(|t| t.private));
        self.glance = Some((id, url.to_string(), v));
        self.chrome.set_glance(true);
        self.layout();
        self.push();
    }

    fn close_glance(&mut self) {
        if self.drop_glance() {
            self.dirty = true;
            self.push();
            self.focus_page();
        }
    }

    fn drop_glance(&mut self) -> bool {
        if self.glance.take().is_some() {
            self.chrome.set_glance(false);
            self.layout();
            true
        } else {
            false
        }
    }

    fn promote_glance(&mut self) {
        let Some((_, url, _v)) = self.glance.take() else { return };
        self.chrome.set_glance(false);
        self.new_tab(Some(url), None);
        self.layout();
        self.dirty = true;
        self.push();
    }

    fn open_launched(&mut self, o: &launch::Open) {
        let id = self.ctx.alloc_id();
        let mut t = Tab::new(id, o.url.clone());
        t.private = o.private;
        t.workspace = self.active_workspace;
        self.tabs.push(t);
        if cfg!(debug_assertions) {
            eprintln!("lumen: launch open {} private={}", o.url, o.private);
        }
        if o.private {
            journal::feature("private_tab", false);
        }
        self.activate(id);
    }

    fn on_external(&mut self, tab: u64, origin: String, uri: String, user: bool) {
        let Some(scheme) = extlink::scheme_of(&uri) else { return };
        let Some(i) = self.idx(tab) else { return };
        let (agent, private) = (self.tabs[i].agent, self.tabs[i].private);
        match extlink::decide(&self.rules, &origin, &scheme, user, agent) {
            extlink::Decision::Drop => {}
            extlink::Decision::Open => self.open_external(&uri),
            extlink::Decision::Ask => {
                if !self.ext_gate.begin(&origin, &scheme, Instant::now()) {
                    return;
                }
                let remember = !private && origin.contains("://") && !origin.starts_with("file:");
                if cfg!(debug_assertions)
                    && let Ok(a) = std::env::var("LUMEN_TEST_EXT_ANSWER")
                {
                    eprintln!("lumen: ext asked {origin} {scheme} remember={remember} answer={a}");
                    let answer = match a.as_str() {
                        "always" if remember => extlink::Answer::Always,
                        "once" | "always" => extlink::Answer::Once,
                        _ => extlink::Answer::Cancel,
                    };
                    self.on_external_answer(origin, uri, answer);
                    return;
                }
                if headless() {
                    self.ext_gate.finish(&origin, &scheme, extlink::Answer::Cancel, Instant::now());
                    return;
                }
                self.chrome.ask_external(&origin, &scheme, remember, &uri);
            }
        }
    }

    fn on_external_answer(&mut self, origin: String, uri: String, answer: extlink::Answer) {
        let Some(scheme) = extlink::scheme_of(&uri) else { return };
        self.ext_gate.finish(&origin, &scheme, answer, Instant::now());
        match answer {
            extlink::Answer::Cancel => {}
            extlink::Answer::Once => self.open_external(&uri),
            extlink::Answer::Always => {
                self.rules.entry(origin).or_default().insert(extlink::rule_kind(&scheme), true);
                store::save_rules(&self.rules);
                self.open_external(&uri);
                self.push();
            }
        }
    }

    fn open_external(&mut self, uri: &str) {
        if cfg!(debug_assertions) && std::env::var_os("LUMEN_TEST_EXT_ANSWER").is_some() {
            eprintln!("lumen: ext open {}", extlink::scheme_of(uri).unwrap_or_default());
            return;
        }
        if !extlink::launch(uri) {
            journal::error("external", "Windows had no app for a link");
        }
    }

    fn show_me(&mut self) {
        let w = self.ctx.window.clone();
        if headless() {
            HEADLESS.store(false, std::sync::atomic::Ordering::Relaxed);
            use tao::platform::windows::WindowExtWindows as _;
            let _ = w.set_skip_taskbar(false);
            if let Some(m) = w.current_monitor().or_else(|| w.primary_monitor()) {
                let (ms, mp, ws) = (m.size(), m.position(), w.outer_size());
                let x = mp.x + (ms.width as i32 - ws.width as i32).max(0) / 2;
                let y = mp.y + (ms.height as i32 - ws.height as i32).max(0) / 2;
                w.set_outer_position(tao::dpi::PhysicalPosition::new(x, y));
            }
            for t in &self.tabs {
                if let Some(v) = &t.view {
                    engine::set_muted(v, t.muted);
                }
            }
        }
        w.set_visible(true);
        w.set_minimized(false);
        w.set_focus();
        self.layout();
        self.focus_page();
    }

    fn next_dl(&mut self, band: u64) -> u64 {
        self.dl_seq += 1;
        (band << 40) + self.dl_seq
    }

    fn load_downloads(&mut self) {
        for s in store::load_downloads().into_iter().take(100) {
            let id = self.next_dl(3);
            let state = if s.state == "done" { "done" } else { "failed" };
            let name = s.path.rsplit(['\\', '/']).next().unwrap_or(&s.path).to_string();
            if let Some(same) = s.sum {
                self.checks.insert(id, if same { checksum::Check::Same } else { checksum::Check::Other });
            }
            self.downloads.push(engine::Dl {
                id,
                url: s.url,
                path: s.path,
                received: s.size,
                total: s.size,
                state,
                speed: 0,
                note: s.note,
                private: false,
                name,
                kind: "file",
                up: 0,
                peers: 0,
                seeds: 0,
                ratio: 0.0,
                files: 1,
            });
        }
    }

    fn save_downloads(&mut self) {
        self.dl_dirty = false;
        let keep: Vec<store::SavedDl> = self
            .downloads
            .iter()
            .filter(|d| !d.private && !forget::url(&d.url))
            .filter(|d| d.kind == "file" || d.state == "done" || d.state == "failed")
            .filter(|d| !self.aria_ids.values().any(|v| *v == d.id) || d.state == "done" || d.state == "failed")
            .take(100)
            .map(|d| {
                let over = d.state == "done" || d.state == "failed";
                let (state, note) = if over { (d.state, d.note.clone()) } else { ("failed", "Lumen closed before it was done".to_string()) };
                let sum = match self.checks.get(&d.id) {
                    Some(checksum::Check::Same) => Some(true),
                    Some(checksum::Check::Other) => Some(false),
                    _ => None,
                };
                store::SavedDl { url: d.url.clone(), path: d.path.clone(), state: state.to_string(), size: d.received, note, sum }
            })
            .collect();
        store::save_downloads(&keep);
    }

    fn remove_download(&mut self, id: u64) {
        if let Some(gid) = self.aria_ids.iter().find(|(_, v)| **v == id).map(|(g, _)| g.clone()) {
            self.aria_ids.remove(&gid);
            self.aria_meta.remove(&gid);
            self.aria_person.remove(&gid);
            self.aria_page.remove(&gid);
            self.aria_hold.remove(&gid);
            self.aria_since.remove(&gid);
            self.aria_drop(gid);
        } else if self.ctx.held.borrow().contains_key(&id) {
            engine::settle_download(&self.ctx, id, true);
        } else if let Some((_, _, slot, _)) = self.videos.remove(&id) {
            video::stop(&slot);
        } else if self.downloads.iter().any(|d| d.id == id && (d.state == "progress" || d.state == "paused")) {
            engine::dl_control(&self.ctx, id, "cancel");
        }
        self.ctx.downloads.borrow_mut().remove(&id);
        self.dl_pace.remove(&id);
        self.dl_meta.remove(&id);
        self.checks.remove(&id);
        self.download_over(id);
        self.downloads.retain(|d| d.id != id);
        self.dl_dirty = true;
        self.push();
    }

    /// aria2 was stopped from outside and started again, without the jobs it had not saved yet.
    fn find_lost_jobs(&mut self, jobs: &[aria::Job]) {
        if self.aria_ids.is_empty() {
            return;
        }
        let Some(born) = self.aria.born() else { return };
        let lost: Vec<u64> = self
            .aria_ids
            .iter()
            .filter(|(gid, _)| self.aria_since.get(*gid).is_some_and(|t| *t < born) && !jobs.iter().any(|j| j.gid == **gid))
            .map(|(_, id)| *id)
            .collect();
        for id in lost {
            let Some(d) = self.downloads.iter_mut().find(|d| d.id == id) else { continue };
            if d.state == "progress" && d.url.starts_with("http") {
                self.retry_download(id);
            } else if matches!(d.state, "progress" | "paused" | "seeding") {
                d.state = "failed";
                d.speed = 0;
                d.note = "aria2 stopped".into();
                self.dl_dirty = true;
            }
        }
    }

    /// Forgets it in aria2 and deletes the half file, off the UI thread.
    fn aria_drop(&self, gid: String) {
        let aria = self.aria.clone();
        std::thread::spawn(move || {
            let _ = aria.discard(&gid);
        });
    }

    /// The next file that waits for a folder and a name.
    fn ask_where(&mut self) {
        while let Some((offer, _)) = self.asking.front() {
            let id = offer.held.as_ref().map_or(0, |d| d.id);
            if self.ctx.held.borrow().contains_key(&id) {
                let dir = self.asked_dir.clone().filter(|d| d.is_dir()).unwrap_or_else(store::download_dir);
                self.chrome.ask_where(id, &offer.name, dir);
                return;
            }
            self.asking.pop_front();
        }
    }

    /// None: the person does not want it after all.
    fn asked_where(&mut self, id: u64, path: Option<std::path::PathBuf>) {
        if self.asking.front().is_none_or(|(o, _)| o.held.as_ref().is_none_or(|d| d.id != id)) {
            return;
        }
        let Some((mut offer, split)) = self.asking.pop_front() else { return };
        let (tab, orphan) = (offer.tab, offer.orphan);
        let path = path.and_then(|p| Some(store::free_name(p.parent()?, &p.file_name()?.to_string_lossy()))).filter(|p| engine::save_held_as(&self.ctx, id, p));
        let handed_on = split && path.is_some();
        match path {
            Some(path) => {
                offer.dir = path.parent().map(std::path::PathBuf::from);
                self.asked_dir = offer.dir.clone();
                offer.name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                if let Some(d) = offer.held.as_mut() {
                    d.path = path.display().to_string();
                }
                if split {
                    let _ = self.ctx.proxy.send_event(Ev::Handoff(Box::new(offer)));
                } else {
                    engine::settle_download(&self.ctx, id, false);
                }
            }
            None => {
                engine::settle_download(&self.ctx, id, true);
                self.unpark();
            }
        }
        if orphan && !handed_on {
            let _ = self.ctx.proxy.send_event(Ev::Orphan(tab));
        }
        self.ask_where();
        self.push();
    }

    fn aim_downloads(&self) {
        for t in &self.tabs {
            if let Some(v) = &t.view {
                let dir = if t.agent { agent_policy::agent_downloads_dir_for(&t.downloads) } else { store::download_dir() };
                engine::set_profile_download_dir(v, &dir);
            }
        }
    }

    fn cancel_download(&mut self, id: u64) {
        if let Some(gid) = self.aria_ids.iter().find(|(_, v)| **v == id).map(|(g, _)| g.clone()) {
            self.aria_ids.remove(&gid);
            if let Some(meta) = self.aria_meta.remove(&gid) {
                self.dl_meta.insert(id, meta);
            }
            self.aria_person.remove(&gid);
            self.aria_page.remove(&gid);
            self.aria_hold.remove(&gid);
            self.aria_since.remove(&gid);
            self.aria_drop(gid);
        } else if self.ctx.held.borrow().contains_key(&id) {
            engine::settle_download(&self.ctx, id, true);
            self.unpark();
        } else {
            engine::dl_control(&self.ctx, id, "cancel");
        }
        if let Some(d) = self.downloads.iter_mut().find(|d| d.id == id) {
            d.state = "failed";
            d.speed = 0;
            d.note = "cancelled".into();
        }
        self.dl_dirty = true;
        self.push();
    }

    /// A page that is still downloading cannot be let go: it waits, blank, until the file is here.
    fn let_go(&mut self, tab: u64, view: Option<WebView>) {
        let Some(view) = view else { return };
        if self.ctx.dl_tab.borrow().values().any(|t| *t == tab) {
            let _ = view.set_visible(false);
            let _ = view.load_url("about:blank");
            self.parked.push((tab, view));
        }
    }

    fn look_for_file(&self, id: u64, had: i64, still: u8) {
        let proxy = self.ctx.proxy.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(2));
            let _ = proxy.send_event(Ev::Landed(id, had, still));
        });
    }

    /// WebView2 never says "completed" for a program (.exe, .msi, .bat): it has its name, its mark and all its bytes, and the state stays
    /// "in progress" for good. Until then the bytes are in another file, so the full size under the right name is the end.
    fn landed(&mut self, id: u64, had: i64, still: u8) {
        let Some(d) = self.downloads.iter().find(|d| d.id == id && d.state == "progress") else {
            self.landing.remove(&id);
            return;
        };
        let all = d.received > 0 && (d.total <= 0 || d.received >= d.total);
        if d.received != had || !all {
            return self.look_for_file(id, d.received, 0);
        }
        if std::fs::metadata(&d.path).is_ok_and(|m| m.len() == d.received as u64) {
            let done = engine::Dl { state: "done", speed: 0, ..d.clone() };
            self.landing.remove(&id);
            return self.on_event(Ev::Download(done));
        }
        if still < 30 {
            self.look_for_file(id, had, still + 1);
        } else {
            self.landing.remove(&id);
        }
    }

    /// Asked while the page is still there.
    fn ask_sums(&mut self, tab: u64, url: String, name: String, orphan: bool) {
        if !self.settings.check_downloads || !url.starts_with("http") {
            return;
        }
        let opener = || self.on_trial.get(&tab).copied().or_else(|| self.idx(tab).and_then(|i| self.tabs[i].opener));
        let page = if orphan || self.on_trial.contains_key(&tab) { opener() } else { Some(tab) };
        let Some(v) = page.and_then(|t| self.idx(t)).and_then(|i| self.tabs[i].view.as_ref()) else { return };
        let (ask, proxy, u) = (checksum::ask(&url, &name), self.ctx.proxy.clone(), url.clone());
        agentkit::cdp(v, "Runtime.evaluate", &json!({"expression": ask, "awaitPromise": true, "returnByValue": true}), move |r| {
            let _ = proxy.send_event(Ev::Sums(u, r.map(|r| r["result"]["value"].clone()).unwrap_or_default()));
        });
        if self.sums.len() > 50 {
            self.sums.clear();
        }
        self.sums.insert(url, None);
    }

    fn check_files(&mut self) {
        for (id, url) in std::mem::take(&mut self.unchecked) {
            let Some(d) = self.downloads.iter().find(|d| d.id == id) else { continue };
            match self.sums.get(&url) {
                None => continue,
                Some(None) => {
                    self.unchecked.push((id, url));
                    continue;
                }
                Some(Some(_)) => {}
            }
            let (Some(Some(sums)), path, proxy) = (self.sums.remove(&url), std::path::PathBuf::from(&d.path), self.ctx.proxy.clone()) else { continue };
            self.checks.insert(id, checksum::Check::Busy);
            std::thread::spawn(move || {
                let said = checksum::of_file(&path, &sums).and_then(|f| checksum::judge(&f, &sums));
                let _ = proxy.send_event(Ev::Checked(id, said));
            });
        }
    }

    fn checked(&mut self, id: u64, said: Option<checksum::Check>) {
        let Some(d) = self.downloads.iter().find(|d| d.id == id) else { return };
        let Some(c) = said else {
            self.checks.remove(&id);
            return self.push();
        };
        let other = c == checksum::Check::Other;
        journal::feature(if other { "checksum_other" } else { "checksum_same" }, d.private);
        self.checks.insert(id, c);
        self.dl_dirty = true;
        if other {
            self.dl_unseen |= self.panel != Panel::Downloads;
            self.chrome.flash("The file is not the one its page describes. See Downloads.".into());
        }
        self.push();
    }

    fn download_over(&mut self, id: u64) {
        self.ctx.dl_tab.borrow_mut().remove(&id);
        self.unpark();
    }

    fn unpark(&mut self) {
        let busy = self.ctx.dl_tab.borrow();
        self.parked.retain(|(tab, _)| busy.values().any(|t| t == tab));
    }

    /// The browser process is gone, and every download a page ran went with it.
    // A download of the page's own dies with Lumen (aria2's come back), so ask. A second close goes.
    fn ask_close(&mut self) {
        let running = self.ctx.dl_tab.borrow().keys().any(|id| self.downloads.iter().any(|d| d.id == *id && matches!(d.state, "progress" | "paused")));
        if !running || self.chrome.asking_quit() {
            self.exit = true;
            return;
        }
        self.show_me();
        self.chrome.ask_quit();
    }

    fn page_downloads_lost(&mut self) {
        let lost: Vec<u64> = self.ctx.dl_tab.borrow_mut().drain().map(|(id, _)| id).collect();
        self.ctx.held.borrow_mut().clear();
        self.ctx.downloads.borrow_mut().clear();
        self.parked.clear();
        for id in lost {
            self.fail_download(id, "the connection was lost");
        }
    }

    fn fail_download(&mut self, id: u64, why: &str) {
        if let Some(d) = self.downloads.iter_mut().find(|d| d.id == id && matches!(d.state, "progress" | "paused")) {
            d.state = "failed";
            d.speed = 0;
            d.note = why.into();
            self.dl_dirty = true;
        }
    }

    /// The page's way, without aria2: in a tab that closes when the file starts.
    fn fetch_in_tab(&mut self, url: String, private: bool) {
        self.ctx.bypass.borrow_mut().insert(url.clone());
        let tab = self.open_tab(Some(url), None, private);
        if let Some(i) = self.idx(tab) {
            self.tabs[i].popup = true;
        }
    }

    /// A private download leaves no line in the list aria2 saves when it goes.
    fn close_aria(&mut self) {
        let private: Vec<String> = self
            .aria_ids
            .iter()
            .filter(|(_, id)| self.downloads.iter().any(|d| d.id == **id && d.private))
            .map(|(gid, _)| gid.clone())
            .collect();
        for gid in private {
            let _ = self.aria.discard(&gid);
        }
        self.aria.shutdown();
    }

    fn retry_download(&mut self, id: u64) {
        let Some(d) = self.downloads.iter().find(|d| d.id == id) else { return };
        if self.videos.contains_key(&id) {
            if let Some(d) = self.downloads.iter_mut().find(|d| d.id == id) {
                d.state = "progress";
                d.note = "trying again".into();
            }
            self.run_video(id);
            self.push();
            return;
        }
        let url = d.url.clone();
        if !url.starts_with("http") {
            return;
        }
        let private = d.private;
        if private || site_said_no(&d.note) {
            self.remove_download(id);
            self.fetch_in_tab(url, private);
            return;
        }
        let gid = self.aria_ids.iter().find(|(_, v)| **v == id).map(|(g, _)| g.clone());
        let (headers, name) = gid
            .as_ref()
            .and_then(|g| self.aria_meta.get(g))
            .or_else(|| self.dl_meta.get(&id))
            .map(|(_, h, n)| (h.clone(), n.clone()))
            .unwrap_or_else(|| (Vec::new(), d.path.rsplit(['\\', '/']).next().map(str::to_string).filter(|s| !s.is_empty())));
        if let Some(gid) = &gid {
            self.aria_ids.remove(gid);
            self.aria_meta.remove(gid);
            self.aria_since.remove(gid);
        }
        let dir = std::path::Path::new(&d.path).parent().filter(|p| p.is_absolute() && p.is_dir()).map_or_else(store::download_dir, std::path::PathBuf::from);
        self.remove_download(id);
        let (aria, proxy) = (self.aria.clone(), self.ctx.proxy.clone());
        let tab = self.active;
        std::thread::spawn(move || {
            if let Some(gid) = gid {
                let _ = aria.remove(&gid);
            }
            let _ = match aria.add_in(&url, &headers, name.as_deref(), false, Some(&dir)) {
                Ok(gid) => proxy.send_event(Ev::AriaAdded(Box::new(engine::Added {
                    gid,
                    url,
                    headers,
                    name,
                    private,
                    person: true,
                    hold: None,
                    row: None,
                }))),
                Err(_) => proxy.send_event(Ev::AriaFailed(tab, url, private)),
            };
        });
    }

    fn start_magnet(&mut self, tab: u64, url: &str, clicked: bool) {
        let private = self.idx(tab).is_some_and(|i| self.tabs[i].private);
        let page = self.idx(tab).map(|i| self.tabs[i].url.clone()).unwrap_or_default();
        let hold = if clicked { None } else { Some(magnet_hold(&page)) };
        self.add_magnet(url, private, hold);
    }

    fn add_magnet(&mut self, url: &str, private: bool, hold: Option<String>) {
        let name = magnet_name(url);
        let person = hold.is_none();
        let (aria, proxy) = (self.aria.clone(), self.ctx.proxy.clone());
        let u = url.to_string();
        let headers: Vec<String> = Vec::new();
        std::thread::spawn(move || {
            let _ = match aria.add_in(&u, &headers, None, !person, Some(&store::download_dir())) {
                Ok(gid) => proxy.send_event(Ev::AriaAdded(Box::new(engine::Added {
                    gid,
                    url: u,
                    headers,
                    name: Some(name),
                    private,
                    person,
                    hold,
                    row: None,
                }))),
                Err(_) => proxy.send_event(Ev::AriaFailed(0, u, private)),
            };
        });
        self.aria_poll.store(true);
    }

    fn save_media(&mut self, i: usize, audio: bool) {
        let t = &self.tabs[i];
        let url = t.reader.clone().unwrap_or_else(|| t.url.clone());
        if !url.starts_with("http") {
            return;
        }
        if video::is_youtube(&url)
            && let Some(v) = &t.view
        {
            let (id, proxy) = (t.id, self.ctx.proxy.clone());
            let asked = v.evaluate_script_with_callback(video::PLAYING_ID, move |out| {
                let playing = serde_json::from_str::<String>(&out).unwrap_or_default();
                let _ = proxy.send_event(Ev::MediaId(id, audio, playing));
            });
            if asked.is_ok() {
                return;
            }
        }
        self.start_media(i, audio, &url);
    }

    fn start_media(&mut self, i: usize, audio: bool, url: &str) {
        let t = &self.tabs[i];
        let url = url.to_string();
        let ext = if audio { "m4a" } else { "mp4" };
        let title = if t.title.is_empty() { host_of(&url) } else { t.title.clone() };
        let ua = t.view.as_ref().map(engine::user_agent).unwrap_or_default();
        let private = t.private;
        let id = self.next_dl(2);
        self.downloads.insert(
            0,
            engine::Dl {
                id,
                url: url.clone(),
                path: format!("{title}.{ext}"),
                received: 0,
                total: 0,
                state: "progress",
                speed: 0,
                note: "starting".into(),
                private,
                name: format!("{title}.{ext}"),
                kind: "video",
                up: 0,
                peers: 0,
                seeds: 0,
                ratio: 0.0,
                files: 1,
            },
        );
        self.videos.insert(id, (url, ua, Default::default(), audio));
        journal::feature(if audio { "save_audio" } else { "save_video" }, private);
        self.run_video(id);
        self.push();
    }

    fn run_video(&self, id: u64) {
        let Some((url, ua, slot, audio)) = self.videos.get(&id).cloned() else { return };
        let tools = store::data_dir().join("tools");
        let out = store::download_dir();
        let proxy = self.ctx.proxy.clone();
        let sponsorblock = self.settings.sponsorblock;
        std::thread::Builder::new()
            .name("lumen-video".into())
            .spawn(move || {
                video::grab(&tools, &out, &url, &ua, &slot, video::Want { audio, sponsorblock }, |u| {
                    let _ = proxy.send_event(Ev::Video(id, u));
                })
            })
            .ok();
    }

    fn on_video(&mut self, id: u64, up: video::Up) {
        let Some(d) = self.downloads.iter_mut().find(|d| d.id == id) else { return };
        if d.state != "progress" {
            return;
        }
        match up {
            video::Up::Note(n) => d.note = n,
            video::Up::Progress { done, total, speed, file } => {
                d.received = done as i64;
                d.total = total as i64;
                d.speed = speed;
                d.note = match part_kind(&file) {
                    Some(k) => k.to_string(),
                    None => String::new(),
                };
            }
            video::Up::Done(f) => {
                self.dl_dirty = true;
                if self.panel != Panel::Downloads {
                    self.dl_unseen = true;
                }
                d.path = f;
                d.state = "done";
                d.speed = 0;
                d.note.clear();
                d.received = std::fs::metadata(&d.path).map(|m| m.len() as i64).unwrap_or(d.received);
                journal::download(id, "video", "done", d.received, d.private);
            }
            video::Up::Failed(e) => {
                self.dl_dirty = true;
                if self.panel != Panel::Downloads {
                    self.dl_unseen = true;
                }
                d.state = "failed";
                d.speed = 0;
                journal::download(id, "video", "failed", d.received, d.private);
                journal::error("video", &e);
                d.note = e;
            }
        }
        self.push();
    }

    fn video_control(&mut self, id: u64, a: &str) {
        let Some((_, _, slot, _)) = self.videos.get(&id) else { return };
        video::stop(slot);
        let Some(d) = self.downloads.iter_mut().find(|d| d.id == id) else { return };
        match a {
            "pause" => {
                d.state = "paused";
                d.speed = 0;
            }
            "resume" => {
                d.state = "progress";
                d.note = "resuming".into();
                self.run_video(id);
            }
            _ => {
                d.state = "failed";
                d.speed = 0;
                d.note = "cancelled".into();
            }
        }
        self.push();
    }

    fn toggle_reader(&mut self, i: usize) {
        let id = self.tabs[i].id;
        if let Some(orig) = self.tabs[i].reader.take() {
            if let Some(v) = &self.tabs[i].view {
                let _ = v.load_url(&orig);
            }
            if self.aloud.as_ref().is_some_and(|a| a.tab == id) {
                self.listen_stop();
            }
            self.push();
            return;
        }
        if !self.tabs[i].url.starts_with("http") {
            return;
        }
        let t = &self.tabs[i];
        let Some(v) = &t.view else { return };
        let (id, url, proxy) = (t.id, t.url.clone(), self.ctx.proxy.clone());
        let _ = v.evaluate_script_with_callback(&pagekit::extract_script(), move |out| {
            let _ = proxy.send_event(Ev::Reader(id, url.clone(), out));
        });
    }

    fn listen_toggle(&mut self) {
        match self.aloud.as_mut() {
            Some(a) if a.playing => {
                aloud::pause();
                a.playing = false;
            }
            Some(a) => {
                aloud::resume();
                a.playing = true;
            }
            None => self.listen_start(),
        }
        self.push();
    }

    fn listen_start(&mut self) {
        let i = self.active_idx();
        let t = &self.tabs[i];
        if t.reader.is_none() || t.agent {
            return;
        }
        let Some(v) = &t.view else { return };
        let (id, proxy, private) = (t.id, self.ctx.proxy.clone(), t.private);
        journal::feature("read_aloud", private);
        let _ = v.evaluate_script_with_callback(&aloud::prep_script(), move |out| {
            let _ = proxy.send_event(Ev::AloudPrep(id, out));
        });
    }

    fn listen_stop(&mut self) {
        let Some(a) = self.aloud.take() else { return };
        aloud::stop();
        if let Some(i) = self.idx(a.tab)
            && let Some(v) = &self.tabs[i].view
        {
            let _ = v.evaluate_script(&aloud::highlight_script(None));
        }
        self.push();
    }

    fn kdbx_fill(&mut self, n: usize) {
        let Some(i) = self.idx(self.active) else { return };
        let Some(v) = &self.vault else { return };
        let Some(k) = v.matches(&self.tabs[i].url).get(n).copied() else { return };
        let Some((user, pass)) = v.get(k) else { return };
        let js = kdbx::fill_js(user, pass);
        if let Some(view) = &self.tabs[i].view {
            let _ = view.evaluate_script(&js);
        }
        journal::feature("kdbx_fill", self.tabs[i].private);
        self.vault_seen = Instant::now();
    }

    fn show_reader(&mut self, id: u64, url: &str, out: &str) {
        let Some(i) = self.idx(id) else { return };
        let Ok(article) = serde_json::from_str::<Value>(out) else { return };
        if article.is_null() || self.tabs[i].url != url {
            return;
        }
        let th = chrome::theme::Theme::new(&self.settings.palette, self.ctx.dark.get(), &self.settings.accent);
        let st = pagekit::Style { dark: th.dark, bg: th.bg.hex(), text: th.text.hex(), dim: th.dim.hex(), accent: th.accent.hex() };
        let html = pagekit::render(&article, url, &st);
        let t = &mut self.tabs[i];
        if let Some(v) = &t.view
            && v.load_html(&html).is_ok()
        {
            t.reader = Some(url.to_string());
            journal::feature("reader", t.private);
            self.push();
        }
    }

    fn refresh_dark(&mut self) {
        let on = self.settings.dark_pages && self.ctx.dark.get();
        let js = on.then(|| {
            let th = chrome::theme::Theme::new(&self.settings.palette, true, &self.settings.accent);
            let look = pagekit::Look { bg: th.bg.hex(), text: th.text.hex() };
            Rc::<str>::from(pagekit::dark_script(&look, &self.settings.dark_skip))
        });
        self.ctx.dark_js.replace(js);
        for t in self.tabs.iter().filter(|t| !t.agent) {
            if let Some(v) = &t.view {
                engine::set_page_js(&self.ctx, v, t.id, true, None);
            }
        }
    }

    fn rules_js(&self) -> String {
        autoplay::script(self.settings.wait_click, &self.rules) + &hide::script(&self.hidden)
    }

    fn note_unseen(&mut self, url: &str) {
        if !self.unseen && forget::url(url) {
            self.unseen = true;
            store::set_clear_history_pending(true);
        }
    }

    fn forget_site(&mut self, site: &str) {
        let n = self.library.forget_site(site);
        self.library.flush();
        self.recall.forget_site(site);
        self.progress.forget_site(site);
        runs::forget_site(site);
        self.past.replace(None);
        self.site_favs.retain(|h, _| !forget::of(site, h));
        sitefavs::save(&self.site_favs);
        favicons::forget_site(site);
        privacy_stats::forget_site(site);
        journal::forget_site(site);
        self.archived.retain(|a| !forget::url_of(site, &a.url));
        self.closed.retain(|t| !forget::url_of(site, &t.url));
        self.unseen = true;
        store::set_clear_history_pending(true);
        self.dirty = true;
        self.chrome.flash(format!("Pages forgotten: {n}"));
    }

    fn on_login(&mut self, tab: u64, said: autofill::Said) {
        use autofill::Said;
        let Some(i) = self.idx(tab).filter(|i| !self.tabs[*i].agent) else { return };
        let (private, now) = (self.tabs[i].private, Instant::now());
        match said {
            Said::Field(field) => {
                let offer = self.fill_offer(tab, private, field);
                if offer != self.fill {
                    if self.fill.is_none() {
                        self.fill_at = now;
                    }
                    self.fill = offer;
                    self.push();
                }
            }
            Said::Away => {
                if self.fill.take_if(|f| f.tab == tab).is_some() {
                    self.push();
                }
            }
            Said::Who { site, user } => self.tries.who(tab, site, user, now),
            Said::Try { site, user, pass } => {
                if self.fill.take_if(|f| f.tab == tab).is_some() {
                    self.push();
                }
                if private || !self.settings.save_passwords {
                    return;
                }
                let t = self.tries.typed(tab, autofill::Try { site, user, pass }, now);
                if self.strong.as_ref().is_some_and(|(id, p)| *id == tab && *p == t.pass) {
                    self.strong = None;
                    self.tries.worked(tab, now);
                    if self.keep_login(&t, None) {
                        self.chrome.flash("Password saved.".into());
                    }
                }
            }
            Said::Gone => self.login_worked(tab),
            Said::Landed(asks) if asks => self.tries.closed(tab),
            Said::Landed(_) => self.login_worked(tab),
        }
    }

    fn login_landed(&mut self, tab: u64, ok: bool) {
        self.fill.take_if(|f| f.tab == tab);
        if !self.tries.waiting(tab) {
            return;
        }
        let Some(v) = self.idx(tab).filter(|_| ok).and_then(|i| self.tabs[i].view.as_ref()) else { return };
        let proxy = self.ctx.proxy.clone();
        let ask = json!({"expression": autofill::STILL_ASKS, "awaitPromise": true, "returnByValue": true});
        agentkit::cdp(v, "Runtime.evaluate", &ask, move |r| {
            if let Some(word) = r.ok().and_then(|r| r["result"]["value"].as_str().map(|w| w == "yes")) {
                let _ = proxy.send_event(Ev::Login(tab, autofill::Said::Landed(word)));
            }
        });
    }

    fn login_worked(&mut self, tab: u64) {
        let Some(t) = self.tries.worked(tab, Instant::now()) else { return };
        let Ok(mut store) = logins::open() else { return };
        let old = match store.seen(&t.site, t.user.show(), &t.pass) {
            logins::Seen::Same(id) => {
                store.used(id, unix_now());
                store.save();
                return;
            }
            logins::Seen::Changed(id) => Some(id),
            logins::Seen::New if store.is_never(&t.site) => return,
            logins::Seen::New => None,
        };
        self.login_ask = Some(LoginAsk { login: t, old, at: Instant::now() });
        self.push();
    }

    fn login_answer(&mut self, answer: &str) {
        let Some(a) = self.login_ask.take() else { return };
        match answer {
            "save" => {
                self.keep_login(&a.login, a.old);
            }
            "never" => {
                if let Ok(mut store) = logins::open() {
                    store.set_never(&a.login.site, true);
                    store.save();
                }
            }
            _ => {}
        }
        self.push();
    }

    fn keep_login(&mut self, t: &autofill::Try, old: Option<u64>) -> bool {
        let Ok(mut store) = logins::open() else {
            self.chrome.flash(SEALED.into());
            return false;
        };
        let old = old.or(match store.seen(&t.site, t.user.show(), &t.pass) {
            logins::Seen::Changed(id) => Some(id),
            logins::Seen::Same(_) => return true,
            logins::Seen::New => None,
        });
        let now = unix_now();
        if !old.is_some_and(|id| store.set_pass(id, t.pass.clone(), now)) {
            store.add(&t.site, t.user.show(), t.pass.clone(), now);
        }
        let saved = store.save();
        if saved {
            journal::feature("login_saved", false);
        } else {
            self.chrome.flash(NOT_SAVED.into());
        }
        saved
    }

    fn next_login(&self) -> Option<Instant> {
        let shown = self.login_page.as_ref().and_then(|p| p.shown).map(|(_, t)| t + LOGIN_SHOWN);
        [shown, self.copied.map(|(_, t)| t + COPIED_FOR), self.login_ask.as_ref().map(|a| a.at + LOGIN_ASK)].into_iter().flatten().min()
    }

    fn login_tick(&mut self, now: Instant) {
        if self.copied.is_some_and(|(_, t)| now >= t + COPIED_FOR) {
            self.forget_copied();
        }
        let hide = self.login_page.as_mut().is_some_and(|p| p.shown.take_if(|(_, t)| now >= *t + LOGIN_SHOWN).is_some());
        if hide {
            self.read_logins();
        }
        if self.login_ask.take_if(|a| now >= a.at + LOGIN_ASK).is_some() || hide {
            self.push();
        }
    }

    fn forget_copied(&mut self) {
        if let Some((number, _)) = self.copied.take() {
            chrome::clear_copied(HWND(self.ctx.window.hwnd() as _), number);
        }
    }

    fn read_logins(&mut self) {
        let Some(p) = &mut self.login_page else { return };
        let mut v = chrome::logins::LoginView { no_hello: self.hello == Some(false), ..Default::default() };
        match logins::open() {
            Ok(store) => {
                v.shown = p.shown.and_then(|(id, _)| Some((id, store.get(id)?.pass.clone())));
                v.rows = store
                    .all()
                    .iter()
                    .map(|l| chrome::logins::UiLogin {
                        id: l.id,
                        host: logins::host(&l.site).to_string(),
                        user: l.user.clone(),
                        short: l.pass.show().chars().count() < 8,
                        reused: store.all().iter().any(|o| o.pass == l.pass && !logins::same_owner(&o.site, &l.site)),
                    })
                    .collect();
                v.rows.sort_by(|a, b| (&a.host, &a.user).cmp(&(&b.host, &b.user)));
                v.never = store.never().to_vec();
            }
            Err(_) => v.sealed = true,
        }
        p.view = Rc::new(v);
    }

    fn login_do(&mut self, m: &Value, id: u64) {
        match m["a"].as_str().unwrap_or("") {
            "show" if self.login_page.as_ref().is_some_and(|p| p.shown.is_some_and(|(s, _)| s == id)) => {
                if let Some(p) = &mut self.login_page {
                    p.shown = None;
                }
            }
            "show" => self.login_want(LoginWant::Show(id)),
            "copy" => self.login_want(LoginWant::Copy(id)),
            "edit" => self.login_want(LoginWant::Edit(id)),
            "out" => self.login_want(LoginWant::Out),
            "write" => self.write_passwords(m["path"].as_str().unwrap_or("")),
            "delete" => self.change_logins(|s| s.delete(id)),
            "again" => self.change_logins(|s| s.set_never(m["site"].as_str().unwrap_or(""), false)),
            _ => return,
        }
        self.read_logins();
        self.push();
    }

    fn change_logins(&mut self, change: impl FnOnce(&mut logins::Store)) {
        let Ok(mut store) = logins::open() else {
            self.chrome.flash(SEALED.into());
            return;
        };
        change(&mut store);
        if !store.save() {
            self.chrome.flash(NOT_SAVED.into());
        }
    }

    fn login_want(&mut self, want: LoginWant) {
        let Some(p) = &mut self.login_page else { return };
        if p.yes.is_some_and(|t| t.elapsed() < LOGIN_OPEN) {
            self.login_go(want);
        } else {
            p.want = Some(want);
            self.ask_hello("passwords", 0);
        }
    }

    fn login_go(&mut self, want: LoginWant) {
        let Ok(store) = logins::open() else { return };
        match want {
            LoginWant::Show(id) => {
                if let Some(p) = &mut self.login_page {
                    p.shown = Some((id, Instant::now()));
                }
                self.read_logins();
            }
            LoginWant::Copy(id) => {
                let Some(l) = store.get(id) else { return };
                self.copy_for_a_minute(&l.pass);
            }
            LoginWant::Edit(id) => {
                if let Some(l) = store.get(id) {
                    self.chrome.login_form(id, l.site.trim_end_matches('/'), &l.user);
                }
            }
            LoginWant::Out => self.chrome.passwords_out(),
        }
    }

    fn copy_for_a_minute(&mut self, s: &logins::Secret) {
        self.copied = chrome::copy_secret(HWND(self.ctx.window.hwnd() as _), s).map(|n| (n, Instant::now()));
        self.chrome.flash(if self.copied.is_some() { "Copied. It leaves the clipboard in a minute." } else { "Not copied: another app holds the clipboard. Try again." }.into());
    }

    fn login_form(&mut self, id: Option<u64>, site: &str, user: &str, pass: logins::Secret) {
        let Some(site) = logins::typed_site(site) else {
            self.chrome.flash("That is not a site name".into());
            return;
        };
        let (user, now) = (user.trim(), unix_now());
        match id {
            Some(id) => self.change_logins(|s| {
                let pass = if pass.is_empty() { s.get(id).map(|l| l.pass.clone()) } else { Some(pass) };
                if let Some(pass) = pass {
                    s.edit(id, &site, user, pass, now);
                }
            }),
            None => {
                let Some(pass) = (if pass.is_empty() { logins::strong() } else { Some(pass) }) else { return };
                self.keep_login(&autofill::Try { site, user: logins::Secret::new(user), pass }, None);
            }
        }
        self.read_logins();
        self.push();
    }

    fn write_passwords(&mut self, path: &str) {
        let Ok(store) = logins::open() else { return };
        let out = std::fs::write(path, store.csv());
        self.chrome.flash(if out.is_ok() { "Written. Anyone who opens that file can read every password in it." } else { "Could not write that file" }.into());
    }

    fn fill_offer(&self, tab: u64, private: bool, field: autofill::Field) -> Option<Fill> {
        if (tab != self.active && self.split != Some(tab)) || self.panel != Panel::None || self.app_locked || !self.settings.fill_passwords {
            return None;
        }
        let store = logins::open().ok()?;
        let row = |l: &logins::Login| {
            let host = if l.site == field.site { String::new() } else { logins::host(&l.site).to_string() };
            (l.id, l.user.clone(), host)
        };
        let rows: Vec<_> = store.for_page(&field.site).into_iter().take(5).map(row).collect();
        let strong = field.fresh && !private && self.settings.save_passwords;
        (strong || !rows.is_empty()).then_some(Fill { tab, field, rows, strong })
    }

    fn fill_view(&self) -> Option<chrome::logins::UiFill> {
        let f = self.fill.as_ref().filter(|f| self.panel == Panel::None && (f.tab == self.active || self.split == Some(f.tab)))?;
        let (mine, other, _) = self.panes();
        let pane = if f.tab == self.active { mine } else { other };
        let k = f.field.dpr / ui_scale(&self.ctx) as f32;
        let [x, y, w, h] = f.field.rect.map(|v| v * k);
        Some(chrome::logins::UiFill {
            pane: (pane.0 as f32, pane.1 as f32, pane.2 as f32, pane.3 as f32),
            field: f.field.placed.then_some((pane.0 as f32 + x, pane.1 as f32 + y, w, h)),
            site: logins::host(&f.field.site).to_string(),
            rows: f.rows.clone(),
            strong: f.strong,
        })
    }

    fn fill_picked(&mut self, login: u64) {
        let Some(f) = self.fill.take() else { return };
        self.push();
        if self.settings.fill_hello {
            self.fill_wait = Some((f, login));
            self.ask_hello("fill", login);
        } else {
            self.fill_now(&f, login);
        }
    }

    fn fill_now(&mut self, f: &Fill, login: u64) {
        let Some(i) = self.idx(f.tab) else { return };
        let Ok(mut store) = logins::open() else { return };
        let Some(l) = store.for_page(&f.field.site).into_iter().find(|l| l.id == login).cloned() else { return };
        if let Some(v) = &self.tabs[i].view {
            engine::run_in_frame(&self.ctx, v, f.tab, f.field.frame, &autofill::fill(&f.field.site, &l.user, &l.pass, false));
        }
        self.focus_page();
        journal::feature("login_filled", self.tabs[i].private);
        if !self.tabs[i].private {
            store.used(login, unix_now());
            store.save();
        }
    }

    fn fill_strong(&mut self) {
        let Some(f) = self.fill.take().filter(|f| f.strong) else { return };
        self.push();
        let (Some(i), Some(pass)) = (self.idx(f.tab), logins::strong()) else { return };
        if let Some(v) = &self.tabs[i].view
            && engine::run_in_frame(&self.ctx, v, f.tab, f.field.frame, &autofill::fill(&f.field.site, "", &pass, true))
        {
            self.strong = Some((f.tab, pass));
        }
        self.focus_page();
    }

    /// Ctrl+Shift+L: the one used last, into the page as it is.
    fn fill_best(&mut self) {
        // A key an agent pressed in a tab it was lent is not the person.
        let Some(t) = self.active_tab().filter(|t| !t.agent && t.agent_ok.is_none()) else { return };
        let best = |site: &str| logins::open().ok()?.for_page(site).first().map(|l| l.id);
        let f = self.fill.clone().filter(|f| f.tab == self.active).or_else(|| {
            let field = autofill::Field { frame: 0, site: logins::site(&t.url)?, rect: [0.0; 4], dpr: 1.0, placed: false, name: false, fresh: false };
            Some(Fill { tab: t.id, field, rows: Vec::new(), strong: false })
        });
        let Some((f, login)) = f.and_then(|f| best(&f.field.site).map(|id| (f, id))) else {
            self.chrome.flash("No password is saved for this site.".into());
            return;
        };
        self.fill = Some(f);
        self.fill_picked(login);
    }

    fn slim(&mut self, id: u64) {
        let Some(t) = self.idx(id).map(|i| &self.tabs[i]).filter(|t| !t.agent && !t.loading) else { return };
        let Some(v) = &t.view else { return };
        let proxy = self.ctx.proxy.clone();
        agentkit::cdp(v, "Runtime.evaluate", &json!({"expression": slim::ask(), "returnByValue": true}), move |r| {
            let _ = proxy.send_event(Ev::Slim(id, r.map(|r| r["result"]["value"].clone()).unwrap_or_default()));
        });
    }

    fn slim_go(&mut self, id: u64, place: Value) {
        let Some(i) = self.idx(id) else { return };
        if slim::typed(&place) {
            self.chrome.flash("There is text on that page that you did not send. It was left as it is.".into());
            return;
        }
        let Some(v) = &self.tabs[i].view else { return };
        if v.reload().is_err() {
            return;
        }
        journal::feature("slim", self.tabs[i].private);
        self.tabs[i].place = Some((self.tabs[i].url.clone(), place));
        // The old figure is wrong now, and the next sample is up to a minute away.
        self.tab_mem.remove(&id);
        self.chrome.set_tab_mem(self.tab_mem.clone());
        self.next_tab_mem = self.next_tab_mem.map(|t| t.min(Instant::now() + Duration::from_secs(10)));
    }

    fn picture_ask(&self) {
        if self.panel == Panel::None && self.active_tab().is_some_and(|t| t.view.is_some() && !t.url.is_empty()) {
            self.chrome.ask_picture();
        } else {
            self.chrome.flash("There is no page here to take a picture of.".into());
        }
    }

    fn picture(&mut self, part: picture::Part) {
        use picture::{Part, Step};
        if let Some(old) = self.shoot.take()
            && let Some(v) = self.idx(old.tab).and_then(|i| self.tabs[i].view.as_ref())
        {
            let _ = v.evaluate_script(picture::GIVE_UP);
        }
        let Some(t) = self.active_tab().filter(|t| t.view.is_some()) else { return };
        let (tab, private) = (t.id, t.private);
        self.shoots += 1;
        let run = self.shoots;
        self.shoot = Some(Shoot { run, tab, part, back: None, parts: Default::default(), to: None });
        journal::feature("picture", private);
        let js = |s: String| json!({"expression": s, "awaitPromise": true, "returnByValue": true});
        match part {
            Part::Seen => self.on_picture(run, Step::Size(None, Value::Null)),
            Part::Cut => {
                self.focus_page();
                let hint = lang::t("Drag over the part you want. Esc to stop.");
                self.shoot_ask("Runtime.evaluate", js(picture::drag(&hint)), |r| Step::Dragged(r.ok().and_then(|r| serde_json::from_value(r["result"]["value"].clone()).ok())));
            }
            Part::Whole => {
                self.chrome.flash("Taking the picture…".into());
                self.shoot_ask("Runtime.evaluate", js(picture::READY.into()), |r| Step::Top(r.ok().and_then(|r| serde_json::from_value(r["result"]["value"].clone()).ok()).unwrap_or_default()));
            }
        }
    }

    fn shoot_ask(&self, method: &str, params: Value, then: impl FnOnce(Result<Value, String>) -> picture::Step + 'static) {
        let Some(s) = &self.shoot else { return };
        let (run, proxy) = (s.run, self.ctx.proxy.clone());
        if let Some(v) = self.idx(s.tab).and_then(|i| self.tabs[i].view.as_ref()) {
            agentkit::cdp(v, method, &params, move |r| {
                let _ = proxy.send_event(Ev::Picture(run, then(r)));
            });
        }
    }

    fn on_picture(&mut self, run: u64, step: picture::Step) {
        use picture::{Part, Step};
        let Some(s) = self.shoot.as_mut().filter(|s| s.run == run) else { return };
        match step {
            Step::Dragged(None) => self.shoot = None,
            Step::Dragged(part) => self.shoot_ask("Page.getLayoutMetrics", json!({}), move |r| Step::Size(part, r.unwrap_or_default())),
            Step::Top(at) => {
                s.back = Some(at);
                self.shoot_ask("Page.getLayoutMetrics", json!({}), |r| Step::Size(None, r.unwrap_or_default()));
            }
            Step::Size(part, m) => {
                let plan = if s.part == Part::Seen { Some((vec![json!({"format": "png"})], 0)) } else { picture::plan(&m, part) };
                let Some((parts, rows)) = plan else { return self.picture_failed("no size") };
                let (to, from) = std::sync::mpsc::channel();
                (s.parts, s.to) = (parts.into(), Some(to));
                let tab = s.tab;
                let title = self.idx(tab).map(|i| &self.tabs[i]).map(|t| if t.title.is_empty() { host_of(&t.url) } else { t.title.clone() }).unwrap_or_default();
                let proxy = self.ctx.proxy.clone();
                let started = std::thread::Builder::new().name("lumen-picture".into()).spawn(move || {
                    let kept = picture::keep(from, rows, &store::download_dir(), &picture::name(&title));
                    let _ = proxy.send_event(Ev::Picture(run, Step::Kept(kept)));
                });
                if started.is_ok() { self.shoot_next() } else { self.picture_failed("no thread") }
            }
            Step::Shot(Ok(b64)) => {
                if let Some(to) = &s.to {
                    let _ = to.send(b64);
                }
                if s.parts.is_empty() {
                    s.to = None;
                    self.shoot_back();
                } else {
                    self.shoot_next();
                }
            }
            Step::Shot(Err(e)) => {
                self.shoot_back();
                self.picture_failed(&e);
            }
            Step::Kept(Err(e)) => self.picture_failed(&e),
            Step::Kept(Ok(k)) => {
                let tab = s.tab;
                self.shoot = None;
                self.picture_done(tab, k);
            }
        }
    }

    fn shoot_next(&mut self) {
        if let Some(p) = self.shoot.as_mut().and_then(|s| s.parts.pop_front()) {
            self.shoot_ask("Page.captureScreenshot", p, |r| picture::Step::Shot(r.and_then(|r| r["data"].as_str().map(str::to_string).ok_or_else(|| "no picture".into()))));
        }
    }

    fn shoot_back(&self) {
        if let Some((tab, at)) = self.shoot.as_ref().and_then(|s| Some((s.tab, s.back?)))
            && let Some(v) = self.idx(tab).and_then(|i| self.tabs[i].view.as_ref())
        {
            let _ = v.evaluate_script(&picture::back_to(at));
        }
    }

    fn picture_failed(&mut self, why: &str) {
        self.shoot = None;
        journal::error("picture", why);
        self.chrome.flash("The picture did not work out. Nothing was saved.".into());
    }

    fn picture_done(&mut self, tab: u64, k: picture::Kept) {
        let copied = chrome::copy_picture(HWND(self.ctx.window.hwnd() as _), &k.png, &k.plain);
        let name = k.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        self.chrome.flash(if copied { format!("Saved and copied: {name}") } else { format!("Saved: {name}") });
        let private = self.idx(tab).is_none_or(|i| self.tabs[i].private);
        if !private {
            let url = self.idx(tab).map(|i| self.tabs[i].url.clone()).unwrap_or_default();
            let id = self.next_dl(2);
            let size = k.size as i64;
            let path = k.path.to_string_lossy().to_string();
            self.downloads.insert(0, engine::Dl { id, url, path, received: size, total: size, state: "done", speed: 0, note: String::new(), private, name, kind: "file", up: 0, peers: 0, seeds: 0, ratio: 0.0, files: 1 });
            self.dl_dirty = true;
            self.push();
        }
    }

    fn may_hide(&self, i: usize) -> bool {
        let t = &self.tabs[i];
        !t.agent && !self.off_record(t) && t.reader.is_none() && hide::site(&t.url).is_some()
    }

    fn hide_step(&mut self, to: &str) {
        let Some(i) = self.idx(self.active).filter(|i| self.may_hide(*i)) else { return };
        let (id, proxy) = (self.active, self.ctx.proxy.clone());
        if to == "stop" {
            self.hiding = None;
        }
        if let Some(v) = &self.tabs[i].view {
            let quiet = to == "stop";
            let _ = v.evaluate_script_with_callback(&hide::ask(to), move |out| {
                if !quiet {
                    let _ = proxy.send_event(Ev::HideSaid(id, out));
                }
            });
        }
    }

    fn on_hide(&mut self, id: u64, out: &str) {
        let Some(i) = self.idx(id).filter(|_| id == self.active) else { return };
        let found = serde_json::from_str::<String>(out).ok().and_then(|s| serde_json::from_str::<Option<hide::Found>>(&s).ok()).flatten();
        let (Some(found), Some(site)) = (found, hide::site(&self.tabs[i].url)) else {
            self.hide_step("stop");
            self.chrome.flash("Lumen cannot tell this apart from the rest of the page.".into());
            return;
        };
        self.chrome.ask_hide(site.clone(), found.path.is_some(), found.up, found.down, found.high);
        self.hiding = Some((id, site, found));
    }

    fn hide_it(&mut self) {
        let Some((id, site, found)) = self.hiding.take() else { return };
        self.hide_step("stop");
        let Some(i) = self.idx(id).filter(|i| hide::site(&self.tabs[*i].url).as_deref() == Some(&site)) else { return };
        if !hide::add(&mut self.hidden, &site, hide::Rule { css: found.css, path: found.path }) {
            return;
        }
        hide::save(&self.hidden);
        self.refresh_rules_js();
        if let Some(v) = &self.tabs[i].view {
            let _ = v.evaluate_script(&hide::script(&self.hidden));
        }
        self.chrome.flash("Gone. To get it back, open the site's card in the address bar.".into());
        journal::feature("hide_this", false);
        self.push();
    }

    fn show_hidden(&mut self, site: &str) {
        if self.hidden.remove(site).is_none() {
            return;
        }
        hide::save(&self.hidden);
        self.refresh_rules_js();
        for t in self.tabs.iter().filter(|t| !t.agent && hide::site(&t.url).as_deref() == Some(site)) {
            if let Some(v) = &t.view {
                let _ = v.reload();
            }
        }
        self.push();
    }

    fn let_play(&self, origin: &str) {
        let may = self.rules.get(origin).and_then(|r| r.get(autoplay::KIND)) == Some(&true);
        if let Some(v) = self.plain_view() {
            engine::let_play(v, origin, may);
        }
    }

    fn refresh_embeds(&self) {
        self.ctx.embeds.replace(embeds::Say { wait: self.settings.wait_embeds, rules: self.rules.clone() });
    }

    /// A page that is open keeps what it started with: the next load follows the new rules.
    fn refresh_rules_js(&mut self) {
        self.refresh_embeds();
        let js = self.rules_js();
        if *self.ctx.rules_js.borrow() == js {
            return;
        }
        self.ctx.rules_js.replace(js);
        for t in self.tabs.iter().filter(|t| !t.agent) {
            if let Some(v) = &t.view {
                engine::set_page_js(&self.ctx, v, t.id, false, None);
            }
        }
    }

    fn toggle_dark_site(&mut self, i: usize) {
        let h = host_of(&self.tabs[i].url);
        if h.is_empty() {
            return;
        }
        let mut s = self.settings.clone();
        if !s.dark_pages {
            s.dark_pages = true;
            s.dark_skip.retain(|x| *x != h);
        } else if let Some(k) = s.dark_skip.iter().position(|x| *x == h) {
            s.dark_skip.remove(k);
        } else {
            s.dark_skip.push(h);
        }
        journal::feature("dark_site", self.tabs[i].private);
        self.apply_settings(s);
    }

    fn asked_nav(&self, id: u64) {
        self.ctx.api_nav.borrow_mut().insert(id, Instant::now());
    }

    fn navigate(&mut self, raw: &str) {
        let Some((url, bare)) = classify_input(raw, &self.settings.search) else { return };
        if url.starts_with("magnet:") {
            self.add_magnet(&url, self.active_tab().is_some_and(|t| t.private), None);
            return;
        }
        let i = self.active_idx();
        self.leave_panel();
        self.tabs[i].typed = bare.then(|| Typed { raw: raw.trim().to_string(), url: url.clone(), started: false });
        #[cfg(feature = "servo")]
        self.place_on_engine(i, &url);
        #[cfg(feature = "servo")]
        if self.tabs[i].servo.is_some() {
            if let Some(p) = &self.tabs[i].servo {
                p.load(&url);
            }
            self.tabs[i].url = url;
            self.layout();
            self.focus_page();
            self.dirty = true;
            self.push();
            return;
        }
        if let Some(v) = &self.tabs[i].view {
            self.asked_nav(self.tabs[i].id);
            let _ = v.load_url(&url);
            self.tabs[i].url = url;
        } else {
            self.tabs[i].url = url;
            self.ensure_view(i);
            if let Some(v) = &self.tabs[i].view {
                let _ = v.set_visible(true);
            }
        }
        self.layout();
        self.focus_page();
        self.dirty = true;
        self.push();
    }

    fn cycle(&mut self, step: isize) {
        let n = self.tabs.len() as isize;
        let i = (self.active_idx() as isize + step).rem_euclid(n) as usize;
        let id = self.tabs[i].id;
        self.activate(id);
    }

    fn set_panel(&mut self, p: Panel) {
        let was = self.panel;
        self.panel = p;
        if was == Panel::Settings && !matches!(p, Panel::None | Panel::Settings) {
            self.panel_back = Some(Panel::Settings);
        } else if p != was {
            self.panel_back = None;
        }
        if p == Panel::Bug && was != Panel::Bug {
            self.bug_kind = if self.unclean_last { "crash" } else { "problem" };
            self.unclean_last = false;
            self.bug_sent = false;
            self.bug_report = Some(self.make_bug_report());
        }
        if p == Panel::Passwords {
            self.login_page.get_or_insert_default();
            self.read_logins();
        } else {
            self.login_page = None;
        }
        if p == Panel::Doctor && was != Panel::Doctor {
            self.doctor = None;
            self.run_doctor();
        }
        if p == Panel::Downloads {
            self.dl_unseen = false;
        }
        if was.live() && !p.live() {
            self.stop_monitor();
        }
        if p.live() && !was.live() {
            self.start_monitor();
        }
        self.layout();
        self.focus_page();
        self.push();
    }

    fn run_doctor(&self) {
        let live = doctor::Live { in_app: true, locked: self.settings.lock_app || self.tabs.iter().any(|t| t.locked) };
        let proxy = self.ctx.proxy.clone();
        let _ = std::thread::Builder::new().name("lumen-doctor".into()).spawn(move || {
            let _ = proxy.send_event(Ev::Doctor(Box::new(doctor::run(&live))));
        });
    }

    fn make_bug_report(&self) -> String {
        let webview = self.ctx.env.borrow().as_ref().map(engine::browser_version).unwrap_or_default();
        let facts = bugreport::Facts {
            version: env!("LUMEN_VERSION").to_string(),
            build: env!("LUMEN_BUILD").to_string(),
            os: bugreport::os_version(),
            webview,
            look: self.settings.look.clone(),
            layout: self.settings.layout.clone(),
            theme: self.settings.theme.clone(),
            blocker: self.settings.adblock,
            agent_door: self.settings.agent,
            uptime_s: self.born.elapsed().as_secs(),
            tabs: self.tabs.len(),
            mem_mb: self.mem.map(|(b, _)| b / (1024 * 1024)),
        };
        let dir = store::data_dir();
        let journal = bugreport::journal_digest(&dir.join("journal"), 3, 60);
        let crash = bugreport::crash_tail(&dir.join("crash.log"), 20);
        bugreport::build(&facts, &journal, &crash)
    }

    fn leave_panel(&mut self) {
        if self.panel.live() {
            self.stop_monitor();
        }
        self.login_page = None;
        self.panel = Panel::None;
    }

    fn start_monitor(&mut self) {
        self.net.borrow_mut().clear();
        self.net_hist.clear();
        self.prev_cpu.clear();
        self.prev_at = Instant::now();
        for i in 0..self.tabs.len() {
            self.limit_tab(i);
        }
        self.sample();
    }

    fn stop_monitor(&mut self) {
        self.next_sample = None;
        let keep = self.settings.net_limit;
        for (id, w) in std::mem::take(&mut self.watches) {
            let t = self.idx(id).map(|i| &self.tabs[i]);
            let recorded = t.is_some_and(|t| t.recorded());
            monitor::unwatch(t.and_then(|t| t.view.as_ref()), w, keep || recorded);
        }
    }

    fn sample(&mut self) {
        let gap = if self.prev_cpu.is_empty() { SAMPLE_FIRST } else { SAMPLE };
        self.next_sample = Some(Instant::now() + gap);
        self.ask_usage();
    }

    fn sample_tabs(&mut self) {
        self.next_tab_mem = None;
        if !self.panel.live() {
            self.ask_usage();
        }
    }

    fn arm_tab_mem(&mut self) {
        let any = self.tabs.iter().any(|t| !t.agent && t.view.is_some());
        if !any {
            self.next_tab_mem = None;
            self.tab_mem.clear();
        } else if self.next_tab_mem.is_none() {
            self.next_tab_mem = Some(Instant::now() + TAB_MEM_EVERY);
        }
    }

    fn ask_usage(&self) {
        let mut envs: Vec<_> = self.ctx.env.borrow().iter().map(|e| (String::new(), e.clone())).collect();
        envs.extend(self.ctx.own_envs.borrow().iter().map(|(k, e)| (k.clone(), e.clone())));
        monitor::sample(envs, self.ctx.proxy.clone());
    }

    fn tab_owners(&self) -> HashMap<(String, u32), u64> {
        let mut owner = HashMap::new();
        for t in &self.tabs {
            if let Some(f) = t.view.as_ref().and_then(monitor::frame_id) {
                let env = if t.own_env { engine::own_env_key(&t.profile) } else { String::new() };
                owner.insert((env, f), t.id);
            }
        }
        owner
    }

    fn on_usage(&mut self, procs: Vec<monitor::Proc>) {
        let owner = self.tab_owners();
        let mut mem: HashMap<u64, u64> = HashMap::new();
        for p in &procs {
            let mine: Vec<u64> = p.frames.iter().filter_map(|f| owner.get(&(p.env.clone(), *f)).copied()).collect();
            for id in &mine {
                *mem.entry(*id).or_default() += p.mem / mine.len() as u64;
            }
        }
        self.chrome.set_tab_mem(mem.clone());
        self.tab_mem = mem;
        self.arm_tab_mem();
        if !self.panel.live() {
            return;
        }
        let now = Instant::now();
        let secs = (now - self.prev_at).as_secs_f64().max(0.001);
        self.prev_at = now;
        let first = self.prev_cpu.is_empty();
        let pct = |c: f64| if first { Value::Null } else { json!(c) };
        let mut tabs: HashMap<u64, (f64, f64)> = HashMap::new();
        let (mut ui, mut core, mut helpers, mut total) = ((0.0, 0.0), (0.0, 0.0), (0.0, 0.0), (0.0, 0.0));
        let mut next_cpu = HashMap::new();
        let mut parts: Vec<Value> = Vec::new();
        for p in &procs {
            let prev = self.prev_cpu.get(&p.pid).copied().unwrap_or(p.cpu);
            next_cpu.insert(p.pid, p.cpu);
            let cpu = if first { 0.0 } else { (p.cpu.saturating_sub(prev) as f64 / 1e7) / secs / self.cores * 100.0 };
            let mem = p.mem as f64;
            total.0 += mem;
            total.1 += cpu;
            let mine: Vec<u64> = p.frames.iter().filter_map(|f| owner.get(&(p.env.clone(), *f)).copied()).collect();
            if !mine.is_empty() {
                let n = mine.len() as f64;
                for id in mine {
                    let e = tabs.entry(id).or_default();
                    e.0 += mem / n;
                    e.1 += cpu / n;
                }
            } else if p.kind == "host" {
                ui = (ui.0 + mem, ui.1 + cpu);
            } else if p.kind == "helper" {
                helpers = (helpers.0 + mem, helpers.1 + cpu);
            } else {
                core = (core.0 + mem, core.1 + cpu);
                parts.push(json!({"kind": p.kind, "mem": mem, "cpu": cpu}));
            }
        }
        self.prev_cpu = next_cpu;
        self.net_hist.push_back((std::mem::take(&mut *self.net.borrow_mut()), secs));
        while self.net_hist.len() > NET_WINDOW {
            self.net_hist.pop_front();
        }
        let span: f64 = self.net_hist.iter().map(|h| h.1).sum();
        let mut net: HashMap<u64, u64> = HashMap::new();
        for (id, b) in self.net_hist.iter().flat_map(|h| h.0.iter()) {
            *net.entry(*id).or_default() += b;
        }
        let net_total: u64 = net.values().sum();
        let per_tab: serde_json::Map<String, Value> = self
            .tabs
            .iter()
            .map(|t| {
                let (m, c) = tabs.get(&t.id).copied().unwrap_or_default();
                let n = net.get(&t.id).copied().unwrap_or(0) as f64 / span;
                (t.id.to_string(), json!({"mem": m, "cpu": pct(c), "net": n}))
            })
            .collect();
        let report = json!({
            "tabs": per_tab,
            "ui": {"mem": ui.0, "cpu": pct(ui.1)},
            "core": {"mem": core.0, "cpu": pct(core.1), "parts": parts},
            "helpers": {"mem": helpers.0, "cpu": pct(helpers.1)},
            "total": {"mem": total.0, "cpu": pct(total.1), "net": net_total as f64 / span, "procs": procs.len()},
        });
        self.chrome.usage(report);
    }

    fn apply_limits(&mut self, old: Option<&Settings>) {
        let s = &self.settings;
        let cpu_changed = old.is_none_or(|o| (o.cpu_limit, o.cpu_limit_pct) != (s.cpu_limit, s.cpu_limit_pct));
        if cpu_changed && let Some(job) = &self.job {
            job.cap_cpu(s.cpu_limit.then_some(s.cpu_limit_pct));
        }
        let net_changed = old.is_some_and(|o| (o.net_limit, o.net_limit_kbps) != (s.net_limit, s.net_limit_kbps));
        if net_changed {
            let cap = s.net_limit.then_some(s.net_limit_kbps);
            for t in &self.tabs {
                if let Some(v) = &t.view {
                    monitor::throttle(v, cap, t.recorded());
                }
            }
        }
    }

    fn set_fullscreen(&mut self) {
        let on = self.fullscreen();
        keep_taskbar(HWND(self.ctx.window.hwnd() as _), !on);
        self.ctx.window.set_fullscreen(on.then_some(Fullscreen::Borderless(None)));
        self.rounded.clear();
        self.layout();
        self.push();
    }

    fn apply_backdrop(&mut self) {
        let (r, g, b) = self.bg;
        let w = self.ctx.window.clone();
        w.set_background_color(Some((r, g, b, 255)));
        engine::set_glass(w.hwnd(), false);
        self.divider_theme();
    }

    fn retheme(&mut self) {
        let dark = resolve_dark(&self.settings, self.ctx.window.theme());
        self.ctx.dark.set(dark);
        let theme = engine::theme(dark);
        for v in self.tabs.iter().filter_map(|t| t.view.as_ref()) {
            let _ = v.set_theme(theme);
        }
        self.apply_backdrop();
        self.refresh_dark();
    }

    fn apply_settings(&mut self, mut new: Settings) {
        new.clamp();
        let old = std::mem::replace(&mut self.settings, new);
        if old.compact != self.settings.compact {
            self.peek = false;
        }
        if old.ui_size != self.settings.ui_size {
            chrome::set_size(self.settings.ui_size);
            self.ctx.window.set_min_inner_size(Some(least_size()));
            self.chrome.rescale();
            self.layout();
        }
        if old.theme != self.settings.theme {
            self.retheme();
        } else if old.backdrop != self.settings.backdrop {
            self.apply_backdrop();
        }
        if old.tracking != self.settings.tracking {
            self.ctx.tracking.replace(self.settings.tracking.clone());
            for v in self.tabs.iter().filter_map(|t| t.view.as_ref()) {
                engine::set_tracking(v, &self.settings.tracking);
            }
        }
        if old.https_first != self.settings.https_first || old.http_ok != self.settings.http_ok {
            let mut p = self.ctx.https.borrow_mut();
            p.on = self.settings.https_first;
            p.exceptions = self.settings.http_ok.iter().cloned().collect();
        }
        if old.gpc != self.settings.gpc {
            self.blocker.set_gpc(self.settings.gpc);
            self.ctx.gpc.set(self.settings.gpc);
        }
        if old.userscripts != self.settings.userscripts {
            self.ctx.userscripts.set(self.settings.userscripts);
        }
        if old.trim_watched != self.settings.trim_watched && !self.settings.trim_watched {
            for t in self.tabs.iter().filter(|t| t.visible && !t.call) {
                if let Some(v) = &t.view {
                    let _ = v.set_memory_usage_level(MemoryUsageLevel::Normal);
                }
            }
        }
        if old.never_remember != self.settings.never_remember {
            forget::set(&self.settings.never_remember);
            for site in self.settings.never_remember.clone() {
                if !old.never_remember.contains(&site) {
                    self.forget_site(&site);
                }
            }
        }
        if old.adblock_off_sites != self.settings.adblock_off_sites {
            self.blocker.set_off_sites(&self.settings.adblock_off_sites);
        }
        self.push_opens();
        self.refresh_rules_js();
        if old.default_zoom != self.settings.default_zoom {
            for i in 0..self.tabs.len() {
                let want = self.wanted_zoom(i);
                self.put_zoom(i, want);
            }
        }
        if old.radius != self.settings.radius {
            self.rounded.clear();
        }
        self.blocker.set_enabled(self.settings.adblock);
        self.blocker.set_cosmetic(self.settings.cosmetic);
        privacy_stats::set_enabled(self.settings.privacy_stats);
        self.apply_limits(Some(&old));
        if old.webview_forms != self.settings.webview_forms {
            self.ctx.forms.set(self.settings.webview_forms);
            for t in self.tabs.iter().filter(|t| !t.agent) {
                if let Some(v) = &t.view {
                    engine::keep_nothing(&self.ctx, v, !t.private);
                }
            }
        }
        if old.save_passwords != self.settings.save_passwords {
            self.ctx.passwords.set(self.settings.save_passwords);
        }
        if old.dark_pages != self.settings.dark_pages
            || old.dark_skip != self.settings.dark_skip
            || old.palette != self.settings.palette
            || old.accent != self.settings.accent
        {
            self.refresh_dark();
        }
        if old.agent != self.settings.agent || old.agent_port != self.settings.agent_port {
            self.agent.set(self.settings.agent, self.settings.agent_port, &self.ctx.proxy);
            if !self.settings.agent {
                for i in 0..self.tabs.len() {
                    self.lend(i, None);
                }
            }
        }
        if old.journal != self.settings.journal {
            journal::set_enabled(self.settings.journal);
        }
        if old.download_dir != self.settings.download_dir {
            store::set_download_dir(&self.settings.download_dir);
            self.aim_downloads();
        }
        if old.download_limit_kbps != self.settings.download_limit_kbps {
            self.aria.set_speed_limit(self.settings.download_limit_kbps as u64 * 1024);
        }
        store::save_settings(&self.settings);
        self.layout();
        self.push();
    }

    fn on_event(&mut self, ev: Ev) {
        if cfg!(debug_assertions) && !quiet_event(&ev) {
            debug_log(&ev);
        }
        match ev {
            Ev::Ui(msg) => self.on_ui(&msg),
            Ev::Key(a) => self.on_key(a),
            Ev::Title(id, t) => {
                if let Some(i) = self.idx(id) {
                    if self.tabs[i].title != t {
                        let tab = &self.tabs[i];
                        if tab.agent && !tab.loading {
                            self.trails.saw(&tab.owner, &tab.url, &t);
                        }
                        self.show_title(i, t);
                    }
                }
            }
            Ev::Url(id, u) => {
                if let Some(i) = self.idx(id) {
                    if self.tabs[i].error_shown {
                        if !u.starts_with("http") {
                            return;
                        }
                        self.tabs[i].error_shown = false;
                    }
                    if self.tabs[i].no_https.is_some() {
                        if !u.starts_with("http") {
                            return;
                        }
                        self.tabs[i].no_https = None;
                    }
                    if self.tabs[i].reader.is_some() {
                        if !u.starts_with("http") {
                            return;
                        }
                        self.tabs[i].reader = None;
                        let id = self.tabs[i].id;
                        if self.aloud.as_ref().is_some_and(|a| a.tab == id) {
                            self.listen_stop();
                        }
                    }
                    self.spb.remove(&self.tabs[i].id);
                    if self.settings.sponsorblock && sponsorblock::is_youtube_watch(&u) {
                        if let Some(vid) = sponsorblock::video_id(&u) {
                            if self.tabs[i].view.is_some() {
                                let tab_id = self.tabs[i].id;
                                let who = privacy_stats::Who::new(tab_id, self.tabs[i].private, self.tabs[i].agent);
                                let site = privacy_stats::host(&u);
                                let proxy = self.ctx.proxy.clone();
                                std::thread::spawn(move || {
                                    let segs = sponsorblock::fetch_segments(&vid);
                                    privacy_stats::sponsor(&site, segs.len() as u64, who);
                                    let json = serde_json::json!(segs.iter().map(|s| [s.start, s.end]).collect::<Vec<_>>());
                                    let script = sponsorblock::init_script(&json.to_string());
                                    let _ = proxy.send_event(Ev::SponsorBlock(tab_id, script));
                                });
                            }
                        }
                    }
                    if !self.off_record(&self.tabs[i]) {
                        self.library.visit(&u, &self.tabs[i].title);
                        self.note_unseen(&u);
                    }
                    if self.tabs[i].agent_ok.as_deref().is_some_and(|site| site != engine::origin_of(&u)) {
                        self.lend(i, None);
                    }
                    if self.tabs[i].url != u {
                        self.tabs[i].translated = None;
                        self.tabs[i].translating = false;
                        if self.tr_busy == Some(id) {
                            self.stop_translating(id);
                        }
                    }
                    self.tabs[i].url = u;
                    let want = self.wanted_zoom(i);
                    self.put_zoom(i, want);
                    self.dirty = true;
                    self.push();
                }
            }
            Ev::Loading(id, on) => {
                        if on && let Some(i) = self.idx(id) {
                    self.tabs[i].asks_n = 0;
                    self.tabs[i].asks_off = false;
                }
                static FIRST_PAGE: std::sync::Once = std::sync::Once::new();
                if !on {
                    FIRST_PAGE.call_once(|| startup_line("first_page_at", since_born()));
                }
                if let Some(i) = self.idx(id) {
                    if on && self.tabs[i].crashed {
                        self.tabs[i].crashed = false;
                        self.push();
                    }
                    if self.tabs[i].loading != on {
                        self.tabs[i].loading = on;
                        self.push();
                        if on
                            && !self.minimized
                            && self.tabs[i].visible
                            && !self.tabs[i].call
                            && let Some(v) = &self.tabs[i].view
                        {
                            let _ = v.set_memory_usage_level(MemoryUsageLevel::Normal);
                        }
                        // Trimmed the moment it finishes, a page keeps about twice the memory it
                        // keeps when trimmed a second later (Wikipedia: 64-80 MB against 33-36).
                        if !on && self.away.is_some() && self.tabs[i].visible {
                            self.next_trim = Some(Instant::now() + WATCH_POLL);
                        }
                        if !on && self.tabs[i].agent {
                            let t = &self.tabs[i];
                            self.trails.saw(&t.owner, &t.url, &t.title);
                        }
                        if !on
                            && let Some((url, place)) = self.tabs[i].place.take()
                            && url == self.tabs[i].url
                            && let Some(v) = &self.tabs[i].view
                        {
                            let _ = v.evaluate_script(&slim::back(&place));
                        }
                        if !on && let Some(script) = self.spb.remove(&id) {
                            if let Some(v) = &self.tabs[i].view {
                                let _ = v.evaluate_script(&script);
                            }
                        }
                        let t = &self.tabs[i];
                        if !on && self.settings.remember_text && !self.off_record(t) && t.reader.is_none() && t.url.starts_with("http") {
                            let (proxy, url) = (self.ctx.proxy.clone(), t.url.clone());
                            std::thread::spawn(move || {
                                std::thread::sleep(Duration::from_millis(1500));
                                let _ = proxy.send_event(Ev::Capture(id, url));
                            });
                        }
                    }
                }
            }
            Ev::Capture(id, url) => {
                if let Some(i) = self.idx(id)
                    && self.tabs[i].url == url
                    && self.tabs[i].reader.is_none()
                    && let Some(v) = &self.tabs[i].view
                {
                    let js = format!(
                        "(()=>{{if(document.querySelector('input[type=password]'))return null;const b=document.body;if(!b)return null;return {{t:document.title,x:b.innerText.slice(0,{})}}}})()",
                        recall::MAX_TEXT
                    );
                    let proxy = self.ctx.proxy.clone();
                    let _ = v.evaluate_script_with_callback(&js, move |out| {
                        let _ = proxy.send_event(Ev::PageText(id, url.clone(), out));
                    });
                }
            }
            Ev::PageText(id, url, out) => {
                if self.idx(id).is_some_and(|i| !self.off_record(&self.tabs[i]) && self.tabs[i].url == url)
                    && let Ok(v) = serde_json::from_str::<Value>(&out)
                    && let Some(text) = v["x"].as_str()
                    && text.trim().len() > 40
                {
                    self.recall.add(&url, v["t"].as_str().unwrap_or(""), text);
                }
            }
            Ev::TextHits(q, hits) => {
                let hits = hits
                    .into_iter()
                    .map(|(url, title, snip)| {
                        let name = if title.is_empty() { host_of(&url) } else { title };
                        (url, name, false, snip)
                    })
                    .collect();
                self.chrome.set_suggest(&q, hits, None);
            }
            Ev::Favicon(id, f) => {
                if let Some(i) = self.idx(id)
                    && self.tabs[i].reader.is_none()
                    && self.tabs[i].favicon != f
                {
                    if !self.tabs[i].private && !self.tabs[i].agent {
                        let u = self.tabs[i].url.clone();
                        self.note_unseen(&u);
                        if sitefavs::remember(&mut self.site_favs, &self.tabs[i].url, &f) {
                            self.site_favs_dirty = true;
                            self.chrome.set_site_fav(&speeddial::host_of(&self.tabs[i].url), &f);
                        }
                        use base64::Engine as _;
                        if let Some(b64) = f.strip_prefix("data:image/png;base64,")
                            && let Ok(png) = base64::engine::general_purpose::STANDARD.decode(b64)
                        {
                            favicons::remember(&speeddial::host_of(&self.tabs[i].url), &png);
                        }
                    }
                    self.tabs[i].favicon = f;
                    self.fav_queue.push(id);
                    self.dirty = true;
                }
            }
            Ev::Nav(id, b, f) => {
                if let Some(i) = self.idx(id)
                    && (self.tabs[i].back, self.tabs[i].fwd) != (b, f)
                {
                    self.tabs[i].back = b;
                    self.tabs[i].fwd = f;
                    self.push();
                }
            }
            Ev::NavStart(id, url) => {
                if popup::web_page(&url)
                    && let Some(parent) = self.on_trial.remove(&id)
                {
                    self.show_popup(id, parent, false);
                }
                self.cut_off.remove(&id);
                if self.block_notes.remove(&id).is_some() {
                    self.push();
                }
                if let Some(i) = self.idx(id) {
                    self.tabs[i].nav_pending = Some(Instant::now());
                    self.tabs[i].nav_started = true;
                    self.tabs[i].nav_to = url.clone();
                    match self.tabs[i].typed.as_mut() {
                        Some(t) if same_page(&t.url, &url) => t.started = true,
                        Some(_) => self.tabs[i].typed = None,
                        None => {}
                    }
                }
                let (agent, private) = self.idx(id).map_or((false, true), |i| (self.tabs[i].agent, self.tabs[i].private));
                journal::nav_started(id, &url, agent, private, self.blocked_count());
            }
            Ev::NavDone(id, ok, err, http) => {
                self.login_landed(id, ok && http < 400);
                journal::nav_done(id, ok, err, http, self.blocked_count());
                let typed = self.typed_done(id, ok, err);
                if !ok && !typed && http == 0 && err == ERR_ABORTED {
                    let at = Instant::now();
                    self.cut_off.insert(id, at);
                    let proxy = self.ctx.proxy.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(CUT_OFF_WAIT);
                        let _ = proxy.send_event(Ev::CutOff(id, at));
                    });
                } else if !ok && !typed && http == 0 && err != 0 && err != ERR_CANCELED {
                    self.error_page(id, err);
                }
                if let Some(i) = self.idx(id) {
                    self.tabs[i].last_nav = Some((ok, err, http));
                    if !ok && err == 14 {
                        self.expect_nav(i);
                    } else {
                        self.tabs[i].nav_pending = None;
                    }
                }
            }
            Ev::CutOff(id, at) => {
                if self.cut_off.get(&id) == Some(&at) {
                    self.cut_off.remove(&id);
                    let kept = self.idx(id).is_some_and(|i| {
                        let t = &self.tabs[i];
                        t.view.as_ref().and_then(|v| v.url().ok()).is_some_and(|u| u.starts_with("http") && u != t.nav_to)
                    });
                    if kept {
                        self.stay_on_page(id);
                    } else {
                        self.error_page(id, ERR_ABORTED);
                    }
                }
            }
            Ev::IsFile(id) => {
                if self.cut_off.remove(&id).is_some() {
                    self.stay_on_page(id);
                }
            }
            Ev::NavRedirected(id) => {
                if let Some(i) = self.idx(id) {
                    self.tabs[i].typed = None;
                }
            }
            Ev::LowMemory => self.low_memory(),
            Ev::Front(ours) => self.on_front(ours),
            Ev::Contrast => self.push(),
            Ev::LinkHover(id, text) => {
                if id == self.active {
                    self.chrome.set_link(text);
                }
            }
            Ev::PageAsk { aid, tab, origin, ask } => {
                let Some(i) = self.idx(tab) else {
                    engine::answer_script(&self.ctx, aid, false, None);
                    engine::answer_sign_in(&self.ctx, aid, None);
                    return;
                };
                if self.tabs[i].asks_off && !matches!(ask, engine::Ask::SignIn(_)) {
                    engine::answer_script(&self.ctx, aid, matches!(ask, engine::Ask::Alert(_) | engine::Ask::Leave), None);
                    return;
                }
                self.tabs[i].asks_n += 1;
                self.page_asks.push((aid, tab, origin, ask));
                self.push();
            }
            Ev::SignInAnswer(aid, with) => {
                self.page_asks.retain(|a| a.0 != aid);
                engine::answer_sign_in(&self.ctx, aid, with);
                self.push();
            }
            Ev::PageMenu { aid, tab, x, y, items, link, selection } => {
                if tab != self.active {
                    engine::answer_menu(&self.ctx, aid, None);
                    return;
                }
                let can_hide = self.idx(tab).is_some_and(|i| self.may_hide(i));
                if !self.chrome.page_menu(aid, x, y, items, link, selection, can_hide) {
                    engine::answer_menu(&self.ctx, aid, None);
                }
            }
            Ev::Spot(id, said, url, pos, len) => self.on_spot(id, said, &url, pos, len),
            Ev::HideSaid(id, out) => self.on_hide(id, &out),
            Ev::Login(id, said) => self.on_login(id, said),
            Ev::Slim(id, place) => self.slim_go(id, place),
            Ev::Embeds(id) => {
                if let Some(t) = self.idx(id).map(|i| &self.tabs[i])
                    && let Some(v) = &t.view
                {
                    embeds::show(v, id, &t.url, &self.ctx.proxy);
                }
            }
            Ev::EmbedGo(id, w) => {
                if let Some(v) = self.idx(id).and_then(|i| self.tabs[i].view.as_ref()) {
                    self.ctx.embed_go.replace(Some(embeds::Go::new(id, w.name)));
                    embeds::load(v, &w);
                    journal::feature("embed", self.idx(id).is_some_and(|i| self.tabs[i].private));
                }
            }
            Ev::Synced(back) => self.on_synced(*back),
            Ev::SyncMade(made) => self.sync_made(made),
            Ev::SyncForm(dir, phrase) => self.sync_form(&dir, phrase),
            Ev::Picture(run, step) => self.on_picture(run, step),
            Ev::LoginForm(id, site, user, pass) => self.login_form(id, &site, &user, pass),
            Ev::FloatSaid(id, what) => {
                let Some(i) = self.idx(id) else { return };
                if what == "left" {
                    self.tabs[i].float = true;
                    self.tabs[i].float_ours = true;
                    if self.on_stage(id) {
                        self.float_home(i);
                    }
                } else if what == "plays" && !self.on_stage(id) {
                    self.activate(id);
                    if !headless() {
                        self.show_me();
                    }
                }
            }
            Ev::FloatOut(id) => {
                if let Some(i) = self.idx(id)
                    && !self.tabs.iter().any(|t| t.float)
                {
                    self.float(i, pagekit::FLOAT_PLAYS_JS);
                }
            }
            Ev::Float(id, on) => {
                let Some(i) = self.idx(id) else { return };
                self.tabs[i].float = on;
                if on {
                    return;
                }
                // Its "back to tab" button tells us nothing: the video comes out and plays on. After the X it
                // pauses, and one that another tab's video pushed out plays on too: both show a moment later.
                if std::mem::take(&mut self.tabs[i].float_ours) && !self.on_stage(id) && just_clicked() {
                    let proxy = self.ctx.proxy.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(200));
                        let _ = proxy.send_event(Ev::FloatOut(id));
                    });
                }
                if self.tabs[i].hidden_at.is_some() {
                    self.tabs[i].hidden_at = Some(Instant::now());
                }
            }
            Ev::Call(id, on) => {
                if let Some(i) = self.idx(id) {
                    self.tabs[i].call = on;
                    if on {
                        let t = &mut self.tabs[i];
                        if let Some(v) = &t.view {
                            if t.suspended {
                                engine::resume(v);
                            }
                            let _ = v.set_memory_usage_level(MemoryUsageLevel::Normal);
                        }
                        t.suspended = false;
                        t.trimmed = false;
                    } else if self.tabs[i].hidden_at.is_some() {
                        self.tabs[i].hidden_at = Some(Instant::now());
                    }
                    self.push();
                }
            }
            Ev::Audio(id, on) => {
                if let Some(i) = self.idx(id) {
                    self.tabs[i].audio = on;
                    if on {
                        self.media_tab = Some(id);
                        if self.tabs[i].suspended
                            && let Some(v) = &self.tabs[i].view
                        {
                            engine::resume(v);
                            self.tabs[i].suspended = false;
                        }
                    } else if self.tabs[i].hidden_at.is_some() {
                        self.tabs[i].hidden_at = Some(Instant::now());
                    }
                    self.push();
                }
            }
            Ev::Suspended(id, ok) => {
                if let Some(i) = self.idx(id) {
                    self.tabs[i].suspended = ok && id != self.active;
                    self.push();
                }
            }
            Ev::Crashed(id, browser) => {
                let host = self.idx(id).map_or_else(String::new, |i| host_of(&self.tabs[i].url));
                let private = self.idx(id).is_some_and(|i| self.tabs[i].private);
                journal::crash(id, if browser { "browser" } else { "renderer" }, &host, private);
                if browser {
                    self.ctx.env.replace(None);
                    self.ctx.popups.borrow_mut().clear();
                    for t in &mut self.tabs {
                        t.view = None;
                    }
                    self.page_downloads_lost();
                } else if let Some(i) = self.idx(id) {
                    self.tabs[i].crashed = true;
                }
                self.push();
            }
            Ev::PaneFocus(id) => {
                let shown = id == self.active || self.split == Some(id) || self.glance.as_ref().is_some_and(|g| g.0 == id);
                if shown && self.panel == Panel::None {
                    self.chrome.page_focused();
                    if self.glance.as_ref().is_some_and(|g| g.0 != id) {
                        self.close_glance();
                    }
                }
                if self.split == Some(id) {
                    self.activate(id);
                }
            }
            Ev::SplitDrag(x) => {
                if self.split.is_none() {
                    return;
                }
                let (sx, _, sw, _) = self.stage();
                let at = split::fraction(sx, sw, x);
                if (at - self.split_at).abs() > 0.002 {
                    self.split_at = at;
                    self.layout();
                }
            }
            Ev::SplitDrop => {}
            Ev::SplitReset => {
                if self.split.is_some() {
                    self.split_at = 0.5;
                    self.layout();
                }
            }
            Ev::TrPage(id, target, out) => self.on_tr_page(id, &target, &out),
            Ev::TrModel(id, ok, why) => self.on_tr_model(id, ok, why),
            Ev::TrMsg(msg) => self.on_tr_msg(&msg),
            #[cfg(feature = "servo")]
            Ev::ServoWake => {}
            #[cfg(feature = "servo")]
            Ev::ServoUrl(id, u) => {
                if let Some(i) = self.idx(id) {
                    if !self.off_record(&self.tabs[i]) {
                        self.library.visit(&u, &self.tabs[i].title);
                    }
                    self.tabs[i].url = u;
                    self.dirty = true;
                    self.push();
                }
            }
            #[cfg(feature = "servo")]
            Ev::ServoTitle(id, title) => {
                if let Some(i) = self.idx(id) {
                    if !self.off_record(&self.tabs[i]) {
                        self.library.set_title(&self.tabs[i].url, &title);
                    }
                    self.tabs[i].title = title;
                    self.dirty = true;
                    self.push();
                }
            }
            #[cfg(feature = "servo")]
            Ev::ServoLoad(id, on) => {
                if let Some(i) = self.idx(id) {
                    if self.tabs[i].loading != on {
                        self.tabs[i].loading = on;
                        self.push();
                    }
                    #[cfg(debug_assertions)]
                    if !on
                        && let Some(p) = self.tabs[i].servo.as_ref()
                    {
                        p.proof_of_paint();
                    }
                }
            }
            #[cfg(feature = "servo")]
            Ev::ServoGone(id) => {
                if let Some(i) = self.idx(id) {
                    self.tabs[i].servo = None;
                    self.tabs[i].crashed = true;
                    self.push();
                }
            }
            Ev::FullScreen(id, on) => {
                if id == self.active {
                    self.page_fs = on;
                    self.set_fullscreen();
                }
            }
            Ev::CloseMe(id) if self.on_trial.remove(&id).is_some() => self.drop_popup(id),
            Ev::CloseMe(id) => self.close(id),
            Ev::Usage(procs) => self.on_usage(procs),
            Ev::DlBorn(tab, url, name, orphan) => self.ask_sums(tab, url, name, orphan),
            Ev::Sums(url, said) => {
                let sums = checksum::read(&said);
                if sums.is_empty() {
                    self.sums.remove(&url);
                } else {
                    self.sums.insert(url, Some(sums));
                }
                self.check_files();
                self.push();
            }
            Ev::Checked(id, said) => self.checked(id, said),
            Ev::Landed(id, had, still) => self.landed(id, had, still),
            Ev::Download(mut d) => {
                if d.state == "progress" && self.ctx.downloads.borrow().contains_key(&d.id) && self.landing.insert(d.id) {
                    self.look_for_file(d.id, d.received, 0);
                }
                if d.state == "progress" {
                    d.speed = self.dl_pace.entry(d.id).or_default().speed(Instant::now(), d.received);
                } else {
                    self.dl_pace.remove(&d.id);
                }
                if matches!(d.state, "done" | "failed") {
                    self.download_over(d.id);
                }
                journal::download(d.id, d.kind, d.state, d.received, d.private);
                if matches!(d.state, "done" | "failed") {
                    self.dl_dirty = true;
                    if self.panel != Panel::Downloads {
                        self.dl_unseen = true;
                    }
                    let was = self.downloads.iter().find(|x| x.id == d.id).map(|x| x.state);
                    if d.state == "done" && was != Some("done") {
                        self.unchecked.push((d.id, d.url.clone()));
                    }
                    if d.state == "failed" && was.is_none_or(|w| w != "failed") {
                        let what = if d.name.is_empty() { host_of(&d.url) } else { d.name.clone() };
                        let why = if d.note.is_empty() { format!("{what} did not finish") } else { d.note.clone() };
                        journal::error("download", &why);
                    }
                }
                match self.downloads.iter_mut().find(|x| x.id == d.id) {
                    Some(x) if x.state == "failed" && d.state == "failed" => {}
                    Some(x) => *x = d,
                    None => {
                        self.dl_dirty = true;
                        self.downloads.insert(0, d);
                        self.downloads.truncate(100);
                    }
                }
                self.check_files();
                self.push();
            }
            Ev::Agent(call) => self.on_agent(call),
            Ev::Permission { pid, tab, origin, kind } => {
                match sites::verdict(&self.rules, &self.settings.perm_defaults, &origin, kind) {
                    sites::Verdict::Allow => engine::answer_permission(&self.ctx, pid, Some(true)),
                    sites::Verdict::Block => engine::answer_permission(&self.ctx, pid, Some(false)),
                    sites::Verdict::Ask => {
                        self.prompts.push((pid, tab, origin, kind));
                        self.push();
                    }
                }
            }
            Ev::Zoom(id, f) => {
                let Some(i) = self.idx(id) else { return };
                let pct = sites::pct_of(f);
                let ours = self.tabs[i].zoom_set.take() == Some(pct);
                self.tabs[i].zoom = pct;
                if !ours {
                    self.remember_zoom(i, pct);
                }
                self.push();
            }
            Ev::Upgrade(id, secure, plain) => self.upgrade(id, secure, plain),
            Ev::Probed(id, secure, plain, answer) => self.probed(id, secure, plain, answer),
            Ev::HttpChoice(id, choice) => self.http_choice(id, choice),
            Ev::Danger(id, url) => self.danger(id, url),
            Ev::DangerChoice(id, choice) => self.danger_choice(id, choice),
            Ev::ErrorChoice(id, choice) => self.error_choice(id, choice),
            Ev::SiteCookies(id, n) => {
                self.site_cookies = Some((id, n));
                self.push();
            }
            Ev::SiteCleared(origin, ok) => {
                self.site_cookies = None;
                let what = if ok { format!("Cleared the data of {}", host_of(&origin)) } else { "Could not clear that site".to_string() };
                self.chrome.flash(what);
                self.ask_site_cookies();
                self.push();
            }
            Ev::Handoff(offer) => {
                let engine::Offer { tab, url, page, name, orphan, held, dir } = *offer;
                if held.is_none() {
                    self.ask_sums(tab, url.clone(), name.clone(), orphan);
                }
                let row = held.as_ref().map(|d| d.id);
                let size = held.as_ref().map_or(0, |d| d.total as u64);
                if let Some(mut d) = held {
                    d.note = "starting".into();
                    self.dl_dirty = true;
                    self.downloads.insert(0, d);
                    self.downloads.truncate(100);
                    self.push();
                }
                let mut headers = Vec::new();
                let view = self.idx(tab).and_then(|i| self.tabs[i].view.as_ref());
                if let Some(v) = view {
                    let ua = engine::user_agent(v);
                    if !ua.is_empty() {
                        headers.push(format!("User-Agent: {ua}"));
                    }
                }
                if !page.is_empty() && page != "about:blank" {
                    headers.push(format!("Referer: {page}"));
                }
                let (aria, proxy) = (self.aria.clone(), self.ctx.proxy.clone());
                let u = url.clone();
                let jar = self.idx(tab).map_or(0, |i| self.jar(&self.tabs[i]));
                let private = jar == 2;
                let into = self
                    .agent_dl
                    .get(&url)
                    .cloned()
                    .or_else(|| self.idx(tab).filter(|&i| self.tabs[i].agent).map(|i| self.tabs[i].downloads.clone()))
                    .filter(|f| !f.is_empty())
                    .map(|folder| {
                        let dir = agent_policy::agent_downloads_dir_for(&folder);
                        let _ = std::fs::create_dir_all(&dir);
                        dir
                    })
                    .or(dir)
                    .unwrap_or_else(store::download_dir);
                let start = move |cookie: String| {
                    if !cookie.is_empty() {
                        headers.push(format!("Cookie: {cookie}"));
                    }
                    std::thread::spawn(move || {
                        let name = (!name.is_empty()).then_some(name);
                        let got = match row {
                            Some(_) => aria.take(&u, &headers, name.as_deref(), Some(&into), size),
                            None => aria.add_in(&u, &headers, name.as_deref(), false, Some(&into)),
                        };
                        let _ = match (got, row) {
                            (Ok(gid), _) => proxy.send_event(Ev::AriaAdded(Box::new(engine::Added {
                                gid,
                                url: u,
                                headers,
                                name,
                                private,
                                person: false,
                                hold: None,
                                row,
                            }))),
                            (Err(_), Some(row)) => proxy.send_event(Ev::AriaRefused(row)),
                            (Err(_), None) => proxy.send_event(Ev::AriaFailed(tab, u, private)),
                        };
                        if orphan {
                            let _ = proxy.send_event(Ev::Orphan(tab));
                        }
                    });
                };
                let asker = self
                    .tabs
                    .iter()
                    .filter(|t| t.id != tab && !t.popup && self.jar(t) == jar)
                    .find_map(|t| t.view.as_ref())
                    .or(view);
                match asker {
                    Some(v) => engine::cookie_header(v, &url, start),
                    None => start(String::new()),
                }
            }
            Ev::AskWhere(offer, split) => {
                self.asking.push_back((*offer, split));
                if self.asking.len() == 1 {
                    self.ask_where();
                }
            }
            Ev::AriaRefused(row) => {
                if !engine::settle_download(&self.ctx, row, false) {
                    self.fail_download(row, "the connection was lost");
                }
                journal::feature("aria2_passed", self.downloads.iter().find(|d| d.id == row).is_some_and(|d| d.private));
                self.push();
            }
            Ev::AriaAdded(a) => {
                let engine::Added { gid, url, headers, name, private, person, hold, row } = *a;
                if let Some(row) = row {
                    if engine::held_is_ahead(&self.ctx, row) {
                        let (aria, proxy) = (self.aria.clone(), self.ctx.proxy.clone());
                        std::thread::spawn(move || {
                            let _ = aria.discard(&gid);
                            aria.settled(&gid);
                            let _ = proxy.send_event(Ev::AriaRefused(row));
                        });
                        return;
                    }
                    engine::settle_download(&self.ctx, row, true);
                    self.aria.settled(&gid);
                    self.unpark();
                    if !self.downloads.iter().any(|d| d.id == row && d.state != "failed") {
                        self.aria_drop(gid);
                        return;
                    }
                    self.aria_ids.insert(gid.clone(), row);
                    self.dl_dirty = true;
                }
                if person {
                    self.aria_person.insert(gid.clone());
                } else if hold.is_none() {
                    self.aria_page.insert(gid.clone());
                }
                self.aria_since.insert(gid.clone(), Instant::now());
                if let Some(note) = hold {
                    self.aria_hold.insert(gid.clone(), note);
                }
                if !self.aria_ids.contains_key(&gid) {
                    let id = self.next_dl(1);
                    self.aria_ids.insert(gid.clone(), id);
                    if private {
                        let held = self.aria_hold.get(&gid).cloned();
                        let magnet = url.starts_with("magnet:");
                        self.downloads.insert(
                            0,
                            engine::Dl {
                                id,
                                url: url.clone(),
                                path: String::new(),
                                received: 0,
                                total: 0,
                                state: if held.is_some() { "paused" } else { "progress" },
                                speed: 0,
                                note: held.unwrap_or_else(|| "starting".into()),
                                private,
                                name: if magnet { magnet_label(&url, &gid) } else { String::new() },
                                kind: if magnet { "torrent" } else { "file" },
                                up: 0,
                                peers: 0,
                                seeds: 0,
                                ratio: 0.0,
                                files: 1,
                            },
                        );
                        self.push();
                    }
                }
                if !private {
                    let aria = self.aria.clone();
                    std::thread::spawn(move || aria.save_now());
                }
                self.aria_meta.insert(gid.clone(), (url, headers, name));
                if self.test_pending {
                    self.test_pending = false;
                    self.test_dl = Some((gid, Instant::now() + Duration::from_secs(
                        std::env::var("LUMEN_TEST_CANCEL").ok().and_then(|v| v.parse().ok()).unwrap_or(60),
                    )));
                }
                self.aria_poll.store(true);
            }
            Ev::AriaFailed(tab, url, private) => {
                if tab == 0 && !url.is_empty() {
                    journal::error("download", "aria2 refused it");
                    let id = self.next_dl(1);
                    let name = if url.starts_with("magnet:") {
                        magnet_name(&url)
                    } else {
                        url.rsplit(['/', '?', '#']).next().unwrap_or("").to_string()
                    };
                    let name = if name.is_empty() { "download".to_string() } else { name };
                    let magnet = url.starts_with("magnet:");
                    self.downloads.insert(
                        0,
                        engine::Dl {
                            id,
                            url,
                            path: String::new(),
                            received: 0,
                            total: 0,
                            state: "failed",
                            speed: 0,
                            note: "aria2 refused it".into(),
                            private,
                            name,
                            kind: if magnet { "torrent" } else { "file" },
                            up: 0,
                            peers: 0,
                            seeds: 0,
                            ratio: 0.0,
                            files: 1,
                        },
                    );
                    self.dl_dirty = true;
                    if self.panel != Panel::Downloads {
                        self.dl_unseen = true;
                    }
                    self.push();
                    return;
                }
                self.ctx.bypass.borrow_mut().insert(url.clone());
                if let Some(v) = self.idx(tab).and_then(|i| self.tabs[i].view.as_ref()) {
                    let _ = v.load_url(&url);
                }
            }
            Ev::AriaJobs(jobs) => {
                self.find_lost_jobs(&jobs);
                let none = jobs.is_empty();
                if !jobs.is_empty() && !self.aria_adopted {
                    self.aria_adopted = true;
                    for j in &jobs {
                        if self.aria_ids.contains_key(&j.gid) {
                            continue;
                        }
                        let id = self.next_dl(1);
                        self.aria_ids.insert(j.gid.clone(), id);
                        let same = |p: &str| p.replace('/', "\\").eq_ignore_ascii_case(&j.path.replace('/', "\\"));
                        self.downloads.retain(|d| d.state != "failed" || j.path.is_empty() || !same(&d.path));
                        let name = if !j.name.is_empty() {
                            j.name.clone()
                        } else {
                            j.path.rsplit(['\\', '/']).next().unwrap_or("").to_string()
                        };
                        self.downloads.insert(
                            0,
                            engine::Dl {
                                id,
                                url: j.url.clone(),
                                path: j.path.clone(),
                                received: j.done as i64,
                                total: j.total as i64,
                                state: "progress",
                                speed: j.speed,
                                note: String::new(),
                                private: false,
                                name,
                                kind: if j.name.is_empty() { "file" } else { "torrent" },
                                up: 0,
                                peers: 0,
                                seeds: 0,
                                ratio: 0.0,
                                files: j.files.max(1),
                            },
                        );
                    }
                }
                let fmap = aria::follow_map(&jobs);
                let mut busy_pending = false;
                for (old, new) in &fmap {
                    if let Some(&id) = self.aria_ids.get(old)
                        && !self.aria_ids.contains_key(new)
                    {
                        self.aria_ids.remove(old);
                        if let Some(meta) = self.aria_meta.remove(old) {
                            self.aria_meta.insert(new.clone(), meta);
                        }
                        if let Some(at) = self.aria_since.remove(old) {
                            self.aria_since.insert(new.clone(), at);
                        }
                        self.aria_ids.insert(new.clone(), id);
                        if self.aria_person.remove(old) {
                            self.aria_person.insert(new.clone());
                            let gid = new.clone();
                            let aria = self.aria.clone();
                            std::thread::spawn(move || {
                                let _ = aria.resume(&gid);
                            });
                            busy_pending = true;
                        } else if self.aria_page.remove(old) {
                            self.aria_hold.insert(new.clone(), "press Resume to start this torrent".into());
                            let gid = new.clone();
                            let aria = self.aria.clone();
                            std::thread::spawn(move || {
                                let _ = aria.pause(&gid);
                            });
                        }
                    }
                }
                let mut busy = busy_pending || self.aria_left;
                if self.aria_adopted || self.aria.ready() || self.aria.failed() {
                    self.aria_left = false;
                }
                let mut torrent_active = false;
                for j in jobs {
                    let Some(&id) = self.aria_ids.get(&j.gid) else { continue };
                    let meta_url = self.aria_meta.get(&j.gid).map(|(u, _, _)| u.clone()).unwrap_or_default();
                    let url = if meta_url.starts_with("magnet:") { meta_url } else { j.url.clone() };
                    let magnet = url.starts_with("magnet:");
                    let name = if !j.name.is_empty() {
                        j.name.clone()
                    } else if magnet {
                        magnet_label(&url, &j.gid)
                    } else {
                        j.path.rsplit(['\\', '/']).next().unwrap_or("").to_string()
                    };
                    let ratio = if j.done > 0 { j.upload_length as f64 / j.done as f64 } else { 0.0 };
                    let kind = if !j.name.is_empty() || magnet { "torrent" } else { "file" };
                    if should_auto_resume(self.aria_person.contains(&j.gid), &j.status, !j.name.is_empty(), j.done < j.total) {
                        let gid = j.gid.clone();
                        let aria = self.aria.clone();
                        std::thread::spawn(move || {
                            let _ = aria.resume(&gid);
                        });
                        busy = true;
                    }
                    let state = match j.status {
                        "active" | "waiting" => {
                            if j.seeder { "seeding" } else { "progress" }
                        }
                        "paused" => "paused",
                        "complete" => {
                            if j.seeder { "seeding" } else { "done" }
                        }
                        _ => "failed",
                    };
                    busy |= matches!(state, "progress" | "seeding");
                    let note = match j.status {
                        "active" if j.seeder => format!("{} peers", j.connections),
                        "active" if kind == "torrent" && j.total == 0 => {
                            let looking = self.aria_since.get(&j.gid).map(|at| Instant::now().duration_since(*at)).unwrap_or_default();
                            metadata_note(true, j.connections, looking)
                        }
                        "waiting" => "queued".to_string(),
                        "paused" => self.aria_hold.get(&j.gid).cloned().unwrap_or_default(),
                        "removed" => "cancelled".to_string(),
                        "error" if !j.error.is_empty() => j.error.trim().trim_end_matches('.').to_string(),
                        _ => String::new(),
                    };
                    let was = self.downloads.iter().find(|x| x.id == id).map(|x| x.state);
                    if matches!(state, "done" | "failed" | "seeding")
                        && was.is_some_and(|w| w != state)
                    {
                        if state != "seeding" {
                            self.dl_dirty = true;
                        }
                        if self.panel != Panel::Downloads {
                            self.dl_unseen = true;
                        }
                    }
                    let private = self.downloads.iter().find(|x| x.id == id).is_some_and(|x| x.private);
                    if j.status == "complete" && j.files == 1 && was != Some("done") {
                        aria::mark_from_web(&j.path);
                        if kind == "file" {
                            let from = self.aria_meta.get(&j.gid).map_or_else(|| j.url.clone(), |m| m.0.clone());
                            self.unchecked.push((id, from));
                        }
                    }
                    journal::download(id, kind, state, j.done as i64, private);
                    if state == "failed" && was.is_some_and(|w| w != "failed") && !note.is_empty() {
                        journal::error("download", &note);
                    }
                    let d = engine::Dl {
                        id,
                        url: j.url,
                        path: j.path,
                        received: j.done as i64,
                        total: j.total as i64,
                        state,
                        speed: j.speed,
                        note,
                        private,
                        name,
                        kind,
                        up: j.upload_speed,
                        peers: j.connections as u64,
                        seeds: j.num_seeders,
                        ratio,
                        files: j.files.max(1),
                    };
                    if kind == "torrent" && matches!(state, "progress" | "seeding") {
                        torrent_active = true;
                    }
                    match self.downloads.iter_mut().find(|x| x.id == id) {
                        Some(x) => *x = d,
                        None => self.downloads.insert(0, d),
                    }
                }
                self.check_files();
                if torrent_active {
                    self.upnp.torrent_active();
                } else {
                    self.upnp.torrent_idle();
                }
                let ours: Vec<u64> = self.aria_ids.values().copied().collect();
                if none && self.downloads.iter().any(|d| d.state == "progress" && ours.contains(&d.id)) {
                    if self.aria.failed() {
                        for d in self.downloads.iter_mut().filter(|d| d.state == "progress" && ours.contains(&d.id)) {
                            d.state = "failed";
                            d.speed = 0;
                            d.note = "aria2 stopped".into();
                        }
                        self.dl_dirty = true;
                    } else {
                        busy = true;
                    }
                }
                if !busy && !self.downloads.iter().any(|d| d.state == "paused" && ours.contains(&d.id)) {
                    self.aria_poll.store(false);
                }
                self.push();
            }
            Ev::Reader(id, url, out) => self.show_reader(id, &url, &out),
            Ev::SponsorBlock(id, script) => {
                if !script.contains("const SEGMENTS = [];") {
                    let private = self.idx(id).is_some_and(|i| self.tabs[i].private);
                    journal::feature("sponsorblock_skip", private);
                }
                let loading = self.idx(id).is_some_and(|i| self.tabs[i].loading);
                if loading {
                    self.spb.insert(id, script);
                } else {
                    self.spb.remove(&id);
                    if let Some(i) = self.idx(id) {
                        if let Some(v) = &self.tabs[i].view {
                            let _ = v.evaluate_script(&script);
                        }
                    }
                }
            }
            Ev::AloudPrep(id, out) => {
                let Ok(rows) = serde_json::from_str::<Vec<(usize, usize, String)>>(&out) else { return };
                if rows.is_empty() {
                    return;
                }
                let ranges: Vec<(usize, usize)> = rows.iter().map(|r| (r.0, r.1)).collect();
                let texts: Vec<String> = rows.into_iter().map(|r| r.2).collect();
                let (tab, proxy) = (id, self.ctx.proxy.clone());
                let back = proxy.clone();
                let ok = aloud::speak(
                    texts,
                    move |n| {
                        let _ = proxy.send_event(Ev::AloudLine(tab, n));
                    },
                    move || {
                        let _ = back.send_event(Ev::AloudLine(tab, usize::MAX));
                    },
                );
                if ok {
                    self.aloud = Some(Aloud {
                        tab,
                        ranges,
                        playing: true,
                    });
                    self.push();
                }
            }
            Ev::AloudLine(tab, n) => {
                if !self.aloud.as_ref().is_some_and(|a| a.tab == tab) {
                    return;
                }
                let Some(i) = self.idx(tab) else { return };
                if n == usize::MAX {
                    self.aloud = None;
                    if let Some(v) = &self.tabs[i].view {
                        let _ = v.evaluate_script(&aloud::highlight_script(None));
                    }
                } else if self.aloud.as_ref().is_some_and(|a| a.ranges.get(n).is_some())
                    && let Some(v) = &self.tabs[i].view
                {
                    let _ = v.evaluate_script(&aloud::highlight_script(Some(n)));
                }
                self.push();
            }
            Ev::VaultOpen(path, pw) => {
                let proxy = self.ctx.proxy.clone();
                std::thread::spawn(move || {
                    let r = kdbx::Vault::open(std::path::Path::new(&path), &pw).map(Box::new);
                    let _ = proxy.send_event(Ev::VaultReady(r));
                });
            }
            Ev::VaultReady(r) => match r {
                Ok(v) => {
                    self.vault = Some(*v);
                    self.vault_seen = Instant::now();
                    self.push();
                }
                Err(e) => {
                    let msg = format!("Couldn't open that file: {e}");
                    journal::error("kdbx", &msg);
                    self.chrome.flash(msg);
                }
            },
            Ev::Video(id, up) => self.on_video(id, up),
            Ev::MediaId(tab, audio, playing) => {
                if let Some(i) = self.idx(tab) {
                    let t = &self.tabs[i];
                    let url = video::source_url(&t.reader.clone().unwrap_or_else(|| t.url.clone()), &playing);
                    self.start_media(i, audio, &url);
                }
            }
            Ev::ShowMe => {
                let q = launch::drain();
                for o in &q.opens {
                    self.open_launched(o);
                }
                if q.opens.is_empty() || q.show {
                    self.show_me();
                }
            }
            Ev::ExternalUri { tab, origin, uri, user } => self.on_external(tab, origin, uri, user),
            Ev::ExternalAnswer { origin, uri, answer } => self.on_external_answer(origin, uri, answer),
            Ev::Glance(id, url) => {
                if id == self.active {
                    self.open_glance(&url);
                } else if let Some((gid, _, v)) = &self.glance
                    && *gid == id
                {
                    let _ = v.load_url(&url);
                }
            }
            Ev::GlanceKey(k) => match k {
                "esc" => self.close_glance(),
                _ => self.promote_glance(),
            },
            Ev::Orphan(id) => {
                if let Some(i) = self.idx(id) {
                    if self.tabs[i].popup {
                        self.close(id);
                    } else {
                        let view = self.tabs[i].view.take();
                        self.let_go(id, view);
                        let t = &mut self.tabs[i];
                        t.url.clear();
                        t.title.clear();
                        t.favicon.clear();
                        t.loading = false;
                        t.visible = false;
                        self.dirty = true;
                        self.layout();
                        self.push();
                    }
                }
            }
            Ev::Redirect(id, url) => {
                if let Some(i) = self.idx(id)
                    && let Some(v) = &self.tabs[i].view
                {
                    self.asked_nav(id);
                    let _ = v.load_url(&url);
                    self.tabs[i].url = url;
                }
            }
            Ev::Magnet(tab, url, user) => {
                if user {
                    self.start_magnet(tab, &url, true);
                } else {
                    let (proxy, tab, url) = (self.ctx.proxy.clone(), tab, url);
                    std::thread::Builder::new()
                        .name("lumen-magnet".into())
                        .spawn(move || {
                            std::thread::sleep(MAGNET_SETTLE);
                            let _ = proxy.send_event(Ev::MagnetSettled(tab, url));
                        })
                        .ok();
                }
            }
            Ev::MagnetSettled(tab, url) => {
                let clicked = self.ctx.clicks.borrow().get(&tab).is_some_and(|p| popup::clicked_magnet(p, &url));
                self.start_magnet(tab, &url, clicked);
            }
            Ev::Update(news) => {
                self.on_update(news);
                self.push();
            }
            Ev::HelloReady(ok) => {
                self.hello = Some(ok);
                if !ok {
                    self.app_locked = false;
                    self.tabs.iter_mut().filter(|t| t.locked).for_each(|t| t.unlocked = true);
                    self.hello_note = "Windows Hello is not set up on this PC, so locks cannot hold.".into();
                    self.layout();
                }
                self.push();
            }
            Ev::Hello(what, id, verdict) => self.on_hello(what, id, verdict),
            Ev::Doctor(report) => {
                self.doctor = Some(*report);
                if self.panel == Panel::Doctor {
                    self.push();
                }
            }
            Ev::PopupBlocked(tab, target, site, url) => {
                if self.idx(tab).is_some_and(|i| !self.tabs[i].agent) {
                    self.block_notes.insert(
                        tab,
                        BlockNote { kind: chrome::NoteKind::Popup, target, site, url: if url.starts_with("http") { url } else { String::new() }, at: Instant::now() },
                    );
                    self.push();
                }
            }
            Ev::RedirectBlocked(tab, url, site) => {
                if self.idx(tab).is_some_and(|i| !self.tabs[i].agent) {
                    let target = host_of(&url);
                    self.block_notes.insert(
                        tab,
                        BlockNote { kind: chrome::NoteKind::Redirect, target, site, url, at: Instant::now() },
                    );
                    self.push();
                }
            }
            Ev::PopupStray(id, opener, target, site) => {
                if self.on_trial.remove(&id).is_some() {
                    self.drop_popup(id);
                } else {
                    self.close(id);
                }
                self.on_event(Ev::PopupBlocked(opener, target, site, String::new()));
            }
            Ev::PopupWaited(id) => {
                let Some(parent) = self.on_trial.remove(&id) else { return };
                self.drop_popup(id);
                let Some(i) = self.idx(parent) else { return };
                let (site, t) = (host_of(&self.tabs[i].url), &self.tabs[i]);
                privacy_stats::popup(&site, privacy_stats::Who { tab: parent, private: t.private, agent: t.agent });
                self.on_event(Ev::PopupBlocked(parent, String::new(), site, String::new()));
            }
            Ev::Popup(id, parent, _) if self.ctx.clicks.borrow().get(&id).is_some_and(|p| p.trial.is_some()) => {
                self.on_trial.insert(id, parent);
                let proxy = self.ctx.proxy.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(TRIAL_WAIT);
                    let _ = proxy.send_event(Ev::PopupWaited(id));
                });
            }
            Ev::Popup(id, parent, behind) => self.show_popup(id, parent, behind),
        }
    }

    fn drop_popup(&mut self, id: u64) {
        self.ctx.popups.borrow_mut().retain(|(p, _)| *p != id);
        self.ctx.clicks.borrow_mut().remove(&id);
    }

    fn show_popup(&mut self, id: u64, parent: u64, behind: bool) {
        if self.idx(parent).is_none() {
            self.drop_popup(id);
            return;
        }
        let agent = self.idx(parent).is_some_and(|i| self.tabs[i].agent);
        let parent_private = self.idx(parent).is_some_and(|i| self.tabs[i].private);
        let burn_at = self.idx(parent).and_then(|i| self.tabs[i].burn_at);
        let private = opens_private(self.settings.private_tabs, parent_private, agent);
        let (owner, owner_name, profile, downloads, own_env) = self
            .idx(parent)
            .map(|i| {
                let t = &self.tabs[i];
                (t.owner.clone(), t.owner_name.clone(), t.profile.clone(), t.downloads.clone(), t.own_env)
            })
            .unwrap_or_default();
        let found = {
            let mut p = self.ctx.popups.borrow_mut();
            p.iter().position(|(pid, _)| *pid == id).map(|k| p.remove(k).1)
        };
        if let Some(v) = found {
            let mut t = Tab::new(id, String::new());
            t.agent = agent;
            t.private = private;
            t.burn_at = burn_at;
            t.owner = owner;
            t.owner_name = owner_name;
            t.profile = profile;
            t.downloads = downloads;
            t.own_env = own_env;
            t.popup = true;
            t.workspace = self.active_workspace;
            t.opener = Some(parent);
            if agent {
                agentkit::watch(&v, id, &self.agent_logs);
            }
            let watched = parent == self.active || self.split == Some(parent);
            let behind = if agent { !watched } else { behind };
            let page = self.stage();
            let mut at = (self.active_idx() + 1).max(self.pinned_count());
            if behind {
                if agent {
                    put_on_stage(&mut self.stage, id, &v, (page.2, page.3));
                } else {
                    let _ = v.set_bounds(logical_rect(page.0, page.1, page.2, page.3));
                    t.hidden_at = Some(Instant::now());
                    t.idle_at = t.hidden_at;
                }
                at = self.idx(parent).map_or(at, |i| (i + 1).max(self.pinned_count()));
                at += self.tabs[at.min(self.tabs.len())..].iter().take_while(|t| t.opener == Some(parent)).count();
            }
            t.view = Some(v);
            t.title = "Loading…".into();
            let at = at.min(self.tabs.len());
            t.folder = self.idx(parent).map(|i| self.tabs[i].folder.clone()).unwrap_or_default();
            self.tabs.insert(at, t);
            self.limit_tab(at);
            if behind {
                self.dirty = true;
                self.push();
            } else {
                self.activate(id);
            }
        }
    }

    fn on_key(&mut self, a: Action) {
        let i = self.active_idx();
        match a {
            Action::NewTab => {
                self.new_tab(None, None);
                self.on_key(Action::Omnibox);
            }
            Action::NewPrivate => {
                self.new_private_tab();
            }
            Action::NewBurn => self.new_burn_tab(),
            Action::CloseTab => self.close(self.active),
            Action::Reopen => {
                if let Some(t) = self.closed.pop() {
                    // Pins and essentials were not closed for good: what comes back is a plain tab.
                    let t = Tab::from_saved(self.ctx.alloc_id(), SavedTab { pinned: false, essential: false, pin_url: String::new(), ..t }, self.active_workspace);
                    let (id, at) = (t.id, (i + 1).clamp(self.pinned_count(), self.tabs.len()));
                    self.tabs.insert(at, t);
                    self.activate(id);
                }
            }
            Action::NextTab => self.cycle(1),
            Action::PrevTab => self.cycle(-1),
            Action::Nth(n) => {
                if let Some(t) = self.tabs.get(n) {
                    let id = t.id;
                    self.activate(id);
                }
            }
            Action::LastTab => {
                let id = self.tabs[self.tabs.len() - 1].id;
                self.activate(id);
            }
            Action::Omnibox => {
                self.chrome.focus_omnibox();
            }
            Action::Pane(back) => {
                if !self.chrome.next_pane(back) {
                    self.focus_page();
                }
            }
            Action::Reload => {
                #[cfg(feature = "servo")]
                if let Some(p) = &self.tabs[i].servo {
                    p.reload();
                    self.dirty = true;
                    self.push();
                    return;
                }
                match &self.tabs[i].view {
                    Some(v) => {
                        let _ = v.reload();
                    }
                    None => self.activate(self.active),
                }
            }
            Action::Back => {
                #[cfg(feature = "servo")]
                if let Some(p) = &self.tabs[i].servo {
                    p.back();
                    return;
                }
                if let Some(v) = &self.tabs[i].view {
                    let _ = v.go_back();
                }
            }
            Action::Forward => {
                #[cfg(feature = "servo")]
                if let Some(p) = &self.tabs[i].servo {
                    p.forward();
                    return;
                }
                if let Some(v) = &self.tabs[i].view {
                    let _ = v.go_forward();
                }
            }
            Action::Sidebar => {
                if self.settings.hide_sidebar && self.layout_kind().sidebar() {
                    self.chrome.show_sidebar();
                    return;
                }
                let mut s = self.settings.clone();
                s.compact = !s.compact;
                self.apply_settings(s);
            }
            Action::Fullscreen => {
                self.user_fs = !self.user_fs;
                self.set_fullscreen();
            }
            Action::Settings => {
                let p = if self.panel == Panel::Settings { Panel::None } else { Panel::Settings };
                self.set_panel(p);
            }
            Action::Bookmark => self.toggle_bookmark(),
            Action::History => {
                let p = if self.panel == Panel::History { Panel::None } else { Panel::History };
                self.set_panel(p);
            }
            Action::Bookmarks => {
                let p = if self.panel == Panel::Bookmarks { Panel::None } else { Panel::Bookmarks };
                self.set_panel(p);
            }
            Action::Downloads => {
                let p = if self.panel == Panel::Downloads { Panel::None } else { Panel::Downloads };
                self.set_panel(p);
            }
            Action::Control => {
                let p = if self.panel == Panel::Control { Panel::None } else { Panel::Control };
                self.set_panel(p);
            }
            Action::Report => {
                let p = if self.panel == Panel::Report { Panel::None } else { Panel::Report };
                self.set_panel(p);
            }
            Action::Dashboard => {
                let p = if self.panel == Panel::Dashboard { Panel::None } else { Panel::Dashboard };
                self.set_panel(p);
            }
            Action::DevTools => match &self.tabs[i].view {
                Some(v) => v.open_devtools(),
                None => {}
            },
            Action::Reader => self.toggle_reader(i),
            Action::Listen => self.listen_toggle(),
            Action::DarkSite => self.toggle_dark_site(i),
            Action::Workspace(n) => {
                if n < self.workspaces.len() {
                    self.switch_workspace(n);
                }
            }
            Action::Split => self.toggle_split(),
            Action::TranslatePage => self.toggle_translate(i),
            Action::TabSearch => self.chrome.open_tab_search(),
            Action::Palette => self.chrome.open_palette(),
            Action::FillLogin => self.fill_best(),
            Action::Picture => self.picture_ask(),
            Action::HandPage => self.hand_ask(self.active),
            Action::Passwords => self.set_panel(if self.panel == Panel::Passwords { Panel::None } else { Panel::Passwords }),
        }
    }

    fn on_ui(&mut self, raw: &str) {
        let Ok(m) = serde_json::from_str::<Value>(raw) else { return };
        let id = m["id"].as_u64().unwrap_or(0);
        if self.app_locked && !matches!(m["t"].as_str(), Some("helloUnlock" | "ready" | "win")) {
            return;
        }
        match m["t"].as_str().unwrap_or("") {
            "lockTab" => self.toggle_lock(id),
            "helloUnlock" => {
                let what = match m["what"].as_str() {
                    Some("app") => "app",
                    Some("secret") => "secret",
                    _ => "tab",
                };
                self.ask_hello(what, id);
            }
            "fileList" => {
                self.chrome.file_list(&m);
            }
            "ready" => {
                self.ui_ready = true;
                self.fav_queue = self.tabs.iter().filter(|t| !t.favicon.is_empty()).map(|t| t.id).collect();
                for (host, uri) in &self.site_favs {
                    self.chrome.set_site_fav(host, uri);
                }
                self.push();
                if !self.shown {
                    self.shown = true;
                    show_window(&self.ctx.window);
                    self.layout();
                    if !headless() {
                        self.focus_page();
                    }
                }
            }
            "nav" => self.navigate(m["url"].as_str().unwrap_or("")),
            "openTab" => {
                let url = m["url"].as_str().unwrap_or("").to_string();
                if url.starts_with("https://") {
                    let after = self.idx(self.active);
                    self.new_tab(Some(url), after);
                }
            }
            "bugSend" => {
                if let Some(report) = self.bug_report.clone().filter(|_| !self.bug_sent) {
                    let text = bugreport::with_story(&report, m["what"].as_str().unwrap_or(""));
                    let (kind, proxy) = (self.bug_kind, self.ctx.proxy.clone());
                    self.bug_sent = true;
                    self.chrome.flash("Sending…".into());
                    self.push();
                    let _ = std::thread::Builder::new().name("lumen-report".into()).spawn(move || {
                        let r = bugreport::send(&text, kind, env!("LUMEN_VERSION"));
                        let msg = json!({"t": "bugSent", "ok": r.is_ok(), "why": r.err().unwrap_or_default()});
                        let _ = proxy.send_event(Ev::Ui(msg.to_string()));
                    });
                }
            }
            "bugSent" => {
                if m["ok"].as_bool().unwrap_or(false) {
                    self.chrome.flash("Sent to zemo. Thank you.".into());
                } else {
                    self.bug_sent = false;
                    let why = m["why"].as_str().unwrap_or("it did not go");
                    self.chrome.flash(format!("Not sent: {why}. Copy it instead, or try again."));
                }
                journal::feature("report_send", false);
                self.push();
            }
            "updateAsk" => {
                self.ask_update();
                self.push();
            }
            "updateGet" => {
                self.get_update();
                self.push();
            }
            "updateLater" => {
                self.update_later = Some(Instant::now());
                self.push();
            }
            "updateHide" => {
                self.update.hidden = self.update.newer().map(|r| r.version.clone()).unwrap_or_default();
                self.update_step = update::Step::Idle;
                self.update_stop.store(true, std::sync::atomic::Ordering::Relaxed);
                self.update.save();
                self.push();
            }
            "crashSeen" => {
                self.unclean_last = false;
                self.push();
            }
            "doctorRun" => {
                self.doctor = None;
                self.run_doctor();
                self.push();
            }
            "popupAllow" => {
                let id = m["id"].as_u64().unwrap_or(0);
                let site = m["site"].as_str().unwrap_or("").trim().to_string();
                let redirect = m["kind"].as_str() == Some("redirect");
                self.let_open(id, &site, redirect, m["forNow"].as_bool().unwrap_or(false));
                if redirect {
                    self.redirect_go(id);
                }
                self.block_notes.remove(&id);
                self.push();
            }
            "redirectGo" => {
                let id = m["id"].as_u64().unwrap_or(0);
                self.redirect_go(id);
                self.block_notes.remove(&id);
                self.push();
            }
            "siteOpens" => {
                let id = self.active;
                let Some(site) = self.active_tab().map(|t| host_of(&t.url)) else { return };
                let redirect = m["redirect"].as_bool() == Some(true);
                if m["on"].as_bool() == Some(true) {
                    self.let_open(id, &site, redirect, false);
                } else {
                    self.shut_again(&site, redirect);
                }
                self.push();
            }
            "popupDismiss" => {
                let id = m["id"].as_u64().unwrap_or(0);
                self.block_notes.remove(&id);
                self.push();
            }
            "bugSave" => {
                if let Some(text) = self.bug_report.clone() {
                    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
                    let name = format!("lumen-report-{:04}{:02}{:02}-{:02}{:02}.txt", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute);
                    let path = store::download_dir().join(&name);
                    let msg = match std::fs::write(&path, text) {
                        Ok(()) => format!("Saved {name} in your download folder"),
                        Err(_) => "could not write the report to your download folder".to_string(),
                    };
                    self.chrome.flash(msg);
                    self.push();
                }
            }
            "saveAs" => self.asked_where(id, m["path"].as_str().map(std::path::PathBuf::from)),
            "newtab" => {
                self.new_tab(None, None);
            }
            "newPrivate" => {
                self.new_private_tab();
            }
            "newBurn" => self.new_burn_tab(),
            "burn" => {
                if let Some(i) = m["id"].as_u64().and_then(|id| self.idx(id)) {
                    let (id, on) = (self.tabs[i].id, self.tabs[i].burn_at.is_none());
                    self.set_burn(id, on);
                }
            }
            "pageAnswer" => {
                let aid = m["aid"].as_u64().unwrap_or(0);
                if let Some(at) = self.page_asks.iter().position(|a| a.0 == aid) {
                    let (_, tab, _, _) = self.page_asks.remove(at);
                    if m["stop"].as_bool().unwrap_or(false)
                        && let Some(i) = self.idx(tab)
                    {
                        self.tabs[i].asks_off = true;
                    }
                }
                engine::answer_script(&self.ctx, aid, m["ok"].as_bool().unwrap_or(false), m["text"].as_str());
                self.push();
            }
            "pageMenuPick" => {
                let aid = m["aid"].as_u64().unwrap_or(0);
                engine::answer_menu(&self.ctx, aid, m["cmd"].as_i64().map(|c| c as i32));
            }
            "openPrivateUrl" => {
                let url = m["url"].as_str().unwrap_or("").to_string();
                if url.starts_with("http") {
                    self.new_private_tab();
                    self.navigate(&url);
                }
            }
            "searchNewTab" => {
                let q = m["q"].as_str().unwrap_or("").trim().to_string();
                if !q.is_empty() {
                    let after = self.idx(self.active);
                    self.new_tab(None, after);
                    self.navigate(&q);
                }
            }
            "activate" => self.activate(id),
            "close" => self.close(id),
            "agentGrant" => {
                self.toggle_agent_grant(id);
            }
            "pin" => {
                if let Some(i) = self.idx(id) {
                    let mut t = self.tabs.remove(i);
                    t.pinned = !t.pinned;
                    t.pin_url = if t.pinned { t.url.clone() } else { String::new() };
                    let at = self.pinned_count();
                    self.tabs.insert(at, t);
                    self.dirty = true;
                    self.push();
                }
            }
            "pinBack" => {
                if let Some(i) = self.idx(id) {
                    let url = self.tabs[i].pin_url.clone();
                    let pin = self.tabs[i].pinned || self.tabs[i].essential;
                    if pin && !url.is_empty() {
                        self.tabs[i].url = url.clone();
                        self.asked_nav(self.tabs[i].id);
                        if let Some(v) = &self.tabs[i].view {
                            let _ = v.load_url(&url);
                        }
                        self.dirty = true;
                        self.push();
                    }
                }
            }
            "pinHome" => {
                if let Some(i) = self.idx(id) {
                    let url = self.tabs[i].url.clone();
                    if self.tabs[i].pinned && !url.is_empty() {
                        self.tabs[i].pin_url = url;
                        self.dirty = true;
                        self.push();
                    }
                }
            }
            "essentialBack" => {
                let home = m["url"].as_str().unwrap_or("").to_string();
                if let Some(i) = self.tabs.iter().position(|t| t.essential && t.pin_url == home) {
                    let url = self.tabs[i].pin_url.clone();
                    self.tabs[i].url = url.clone();
                    self.asked_nav(self.tabs[i].id);
                    if let Some(v) = &self.tabs[i].view {
                        let _ = v.load_url(&url);
                    }
                    self.dirty = true;
                    self.push();
                }
            }
            "essentialHome" => {
                let home = m["url"].as_str().unwrap_or("").to_string();
                if let Some(i) = self.tabs.iter().position(|t| t.essential && t.pin_url == home) {
                    let url = self.tabs[i].url.clone();
                    self.tabs[i].pin_url = url.clone();
                    for e in self.essentials.iter_mut() {
                        if e.url == home {
                            e.url = url.clone();
                        }
                    }
                    self.dirty = true;
                    self.push();
                }
            }
            "essentialAdd" => self.add_essential(id),
            "essentialRemove" => {
                let url = m["url"].as_str().unwrap_or("").to_string();
                self.remove_essential(&url);
            }
            "essential" => {
                let url = m["url"].as_str().unwrap_or("").to_string();
                if !url.is_empty() {
                    self.show_essential(&url);
                }
            }
            "reader" => {
                if let Some(i) = self.idx(id) {
                    self.toggle_reader(i);
                }
            }
            "video" | "audio" => {
                if let Some(i) = self.idx(id) {
                    self.save_media(i, m["t"] == "audio");
                }
            }
            "darksite" => {
                if let Some(i) = self.idx(id) {
                    self.toggle_dark_site(i);
                }
            }
            "split" => self.split_next(id),
            "webview2" => {
                #[cfg(feature = "servo")]
                if let Some(i) = self.idx(id) {
                    let host = host_of(&self.tabs[i].url);
                    if !host.is_empty() {
                        let mut s = self.settings.clone();
                        s.servo_sites.retain(|h| !host.eq_ignore_ascii_case(h.trim().trim_start_matches("www.")));
                        self.apply_settings(s);
                    }
                    self.tabs[i].servo = None;
                    self.tabs[i].visible = false;
                    self.ensure_view(i);
                    self.layout();
                    self.focus_page();
                    self.push();
                }
            }
            "translate" => {
                if let Some(i) = self.idx(id) {
                    self.toggle_translate(i);
                }
            }
            "mute" => {
                if let Some(i) = self.idx(id) {
                    let t = &mut self.tabs[i];
                    t.muted = !t.muted;
                    if let Some(v) = &t.view {
                        engine::set_muted(v, t.muted);
                    }
                    self.push();
                }
            }
            "sleep" => {
                if let Some(i) = self.idx(id) {
                    self.discard(i);
                    self.push();
                }
            }
            "duplicate" => {
                if let Some(i) = self.idx(id) {
                    let url = self.tabs[i].url.clone();
                    if !url.is_empty() {
                        let locked = self.tabs[i].locked;
                        let copy = self.new_tab(Some(url), Some(i));
                        if locked {
                            self.toggle_lock(copy);
                        }
                    }
                }
            }
            "folder" => self.on_folder(&m),
            "closeOthers" => {
                let others: Vec<u64> =
                    self.tabs.iter().filter(|t| t.id != id && !t.pinned).map(|t| t.id).collect();
                if self.idx(id).is_some() {
                    self.activate(id);
                }
                for o in others {
                    self.close(o);
                }
            }
            "move" => {
                if let Some(i) = self.idx(id) {
                    let folder = folders::clean(m["folder"].as_str().unwrap_or(""));
                    if !self.tabs[i].pinned {
                        self.put_in_folder(i, &folder);
                    }
                    let t = self.tabs.remove(i);
                    let after = m["after"].as_u64().unwrap_or(0);
                    let group = self.tabs.iter().position(|o| t.agent && o.agent && o.owner == t.owner);
                    let to = match group {
                        _ if t.pinned => (m["to"].as_u64().unwrap_or(0) as usize).min(self.pinned_count()),
                        Some(first) if after == 0 => first,
                        _ => self.landing(after, &folder),
                    };
                    self.tabs.insert(to, t);
                    self.dirty = true;
                    self.push();
                }
            }
            "back" => self.on_key(Action::Back),
            "fwd" => self.on_key(Action::Forward),
            "reload" => self.on_key(Action::Reload),
            "slim" => self.slim(id),
            "stop" => {
                if let Some(v) = self.active_tab().and_then(|t| t.view.as_ref()) {
                    let _ = v.evaluate_script("window.stop()");
                }
            }
            "reopen" => self.on_key(Action::Reopen),
            "devtools" => self.on_key(Action::DevTools),
            "quitNow" => self.exit = true,
            "win" => {
                let w = &self.ctx.window;
                match m["a"].as_str().unwrap_or("") {
                    "min" => w.set_minimized(true),
                    "max" => w.set_maximized(!w.is_maximized()),
                    "close" => self.ask_close(),
                    _ => {}
                }
            }
            "drag" => {
                let _ = self.ctx.window.drag_window();
            }
            "resize" => {
                if let Some(d) = resize_dir(m["d"].as_str().unwrap_or("")) {
                    let _ = self.ctx.window.drag_resize_window(d);
                }
            }
            "settings" => {
                if let Ok(s) = serde_json::from_value::<Settings>(m["v"].clone()) {
                    self.apply_settings(s);
                }
            }
            "palOpen" => {
                self.pal_open = m["open"].as_bool().unwrap_or(false);
                self.push();
            }
            "pip" => {
                if let Some(i) = self.idx(id) {
                    self.float(i, pagekit::FLOAT_JS);
                }
            }
            "media" => {
                if let Some(mid) = self.media_tab
                    && let Some(i) = self.idx(mid)
                    && let Some(v) = &self.tabs[i].view
                {
                    let _ = v.evaluate_script(crate::pagekit::media_js(m["cmd"].as_str().unwrap_or("toggle")));
                }
            }
            "dashboard" => {
                let i = self.active_idx();
                self.leave_panel();
                self.tabs[i].url.clear();
                self.tabs[i].title.clear();
                self.tabs[i].typed = None;
                let (tab, view) = (self.tabs[i].id, self.tabs[i].view.take());
                self.let_go(tab, view);
                self.tabs[i].visible = false;
                self.tabs[i].suspended = false;
                self.tabs[i].trimmed = false;
                self.tabs[i].crashed = false;
                self.tabs[i].reader = None;
                self.tabs[i].translated = None;
                self.layout();
                self.focus_page();
                self.dirty = true;
                self.push();
            }
            "panel" => {
                let back = m["back"].as_bool().unwrap_or(false);
                let p = match (m["open"].as_bool().unwrap_or(false), m["which"].as_str()) {
                    (false, _) if back => self.panel_back.unwrap_or(Panel::None),
                    (false, _) => Panel::None,
                    (true, Some("control")) => Panel::Control,
                    (true, Some("downloads")) => Panel::Downloads,
                    (true, Some("history")) => Panel::History,
                    (true, Some("bookmarks")) => Panel::Bookmarks,
                    (true, Some("drive")) => Panel::Drive,
                    (true, Some("report")) => Panel::Report,
                    (true, Some("dashboard")) => Panel::Dashboard,
                    (true, Some("sites")) => Panel::Sites,
                    (true, Some("passwords")) => Panel::Passwords,
                    (true, Some("changes")) => Panel::Changes,
                    (true, Some("bugreport" | "numbers")) => Panel::Bug,
                    (true, Some("doctor")) => Panel::Doctor,
                    (true, _) => Panel::Settings,
                };
                self.set_panel(p);
                if m["which"].as_str() == Some("numbers") {
                    self.bug_kind = "numbers";
                    self.bug_report = self.bug_report.take().map(|r| bugreport::as_numbers(&r));
                    self.push();
                }
            }
            "report" => {
                if let Some(r) = m["range"].as_str()
                    && matches!(r, "today" | "7" | "30" | "all")
                {
                    self.report_range = r.to_string();
                }
                if let Some(host) = m["site"].as_str() {
                    self.report_site = (!host.is_empty()).then(|| host.to_string());
                }
                self.push();
            }
            "freeMemory" => {
                for t in self.tabs.iter().filter(|t| !self.on_stage(t.id)) {
                    if let Some(v) = &t.view {
                        let _ = v.set_memory_usage_level(MemoryUsageLevel::Low);
                    }
                }
                self.push();
            }
            "reportReset" => {
                privacy_stats::reset();
                self.report_site = None;
                self.push();
            }
            "workspaceSwitch" => {
                if let Some(n) = m["to"].as_u64() {
                    self.switch_workspace(n as usize);
                }
            }
            "workspaceAdd" => {
                let n = self.workspaces.len();
                if n < workspaces::MAX_WORKSPACES {
                    journal::feature("workspace_add", false);
                    let mut ws = workspaces::WorkspaceData::new(&format!("Workspace {}", n + 1));
                    ws.colour = (n % 8).to_string();
                    self.workspaces.push(ws);
                    self.switch_workspace(n);
                }
            }
            "workspaceColour" => {
                let i = m["i"].as_u64().unwrap_or(0) as usize;
                let c = m["c"].as_str().unwrap_or("").to_string();
                if let Some(ws) = self.workspaces.get_mut(i) {
                    ws.colour = c;
                    self.dirty = true;
                    self.push();
                }
            }
            "workspaceRename" => {
                let i = m["i"].as_u64().unwrap_or(0) as usize;
                let name = m["name"].as_str().unwrap_or("").trim().to_string();
                if let Some(ws) = self.workspaces.get_mut(i) {
                    if !name.is_empty() {
                        ws.name = name;
                    }
                    self.dirty = true;
                    self.push();
                }
            }
            "workspaceDuplicate" => {
                let i = m["i"].as_u64().unwrap_or(0) as usize;
                let dup = self.workspaces.get(i).map(|ws| {
                    let saved = if i == self.active_workspace {
                        keepable(&self.tabs, self.active)
                            .iter()
                            .map(|t| t.saved())
                            .collect()
                    } else {
                        ws.saved.clone()
                    };
                    (format!("{} copy", ws.name), saved)
                });
                if let Some((name, saved)) = dup
                    && self.workspaces.len() < workspaces::MAX_WORKSPACES
                {
                    let mut ws = workspaces::WorkspaceData::new(&name);
                    ws.saved = saved;
                    self.workspaces.push(ws);
                    self.dirty = true;
                    self.push();
                }
            }
            "workspaceClose" => {
                let i = m["i"].as_u64().unwrap_or(0) as usize;
                if self.workspaces.len() > 1 && i < self.workspaces.len() {
                    let was_active = i == self.active_workspace;
                    self.workspaces.remove(i);
                    if was_active {
                        self.active_workspace = self.active_workspace.min(self.workspaces.len() - 1);
                        self.drop_all_tabs();
                        self.load_workspace(self.active_workspace);
                    } else {
                        if i < self.active_workspace {
                            self.active_workspace -= 1;
                        }
                        for t in &mut self.tabs {
                            t.workspace = self.active_workspace;
                        }
                        self.dirty = true;
                        self.push();
                    }
                }
            }
            "moveTabToWorkspace" => {
                let to = m["to"].as_u64().map(|n| n as usize).unwrap_or(usize::MAX);
                if let Some(id) = m["id"].as_u64()
                    && to < self.workspaces.len()
                    && to != self.active_workspace
                    && let Some(i) = self.idx(id)
                    && !self.tabs[i].private
                    && !self.tabs[i].agent
                {
                    let keep = if id == self.active { self.split.take() } else { None };
                    if self.split == Some(id) {
                        self.split = None;
                    }
                    if self.split.is_none() {
                        self.pane_right = false;
                    }
                    let t = self.tabs.remove(i);
                    let saved = SavedTab { folder: String::new(), folder_shut: false, ..t.saved() };
                    self.agent_logs.borrow_mut().remove(&t.id);
                    self.prompts.retain(|p| p.1 != t.id);
                    if let Some(w) = self.watches.remove(&t.id) {
                        monitor::unwatch(None, w, true);
                    }
                    self.let_go(t.id, t.view);
                    if let Some(ws) = self.workspaces.get_mut(to) {
                        ws.saved.push(saved);
                    }
                    if id == self.active {
                        if self.tabs.is_empty() {
                            self.new_tab(None, None);
                        } else {
                            let next = keep.filter(|k| self.idx(*k).is_some()).unwrap_or_else(|| self.tabs[i.min(self.tabs.len() - 1)].id);
                            self.active = 0;
                            self.activate(next);
                        }
                    } else {
                        self.layout();
                        self.dirty = true;
                        self.push();
                    }
                }
            }
            "glanceOpen" => self.promote_glance(),
            "glanceClose" => self.close_glance(),
            "peek" => {
                self.peek = m["on"].as_bool().unwrap_or(false);
                self.layout();
                self.push();
            }
            "focusPage" if self.chrome.busy() => {}
            "focusPage" => self.focus_page(),
            "secret" => self.on_secret(&m),
            "dl" => {
                let a = m["a"].as_str().unwrap_or("");
                match a {
                    "secret" => self.hide_download(id),
                    "retry" => self.retry_download(id),
                    "remove" => self.remove_download(id),
                    "pause" | "resume" | "cancel" if self.videos.contains_key(&id) => self.video_control(id, a),
                    "cancel" => self.cancel_download(id),
                    "pause" | "resume" => match self.aria_ids.iter().find(|(_, v)| **v == id).map(|(g, _)| g.clone()) {
                        Some(gid) => {
                            if a == "resume" {
                                self.aria_hold.remove(&gid);
                                self.aria_person.insert(gid.clone());
                            } else if a == "pause" {
                                self.aria_person.remove(&gid);
                            }
                            let aria = self.aria.clone();
                            let act = a.to_string();
                            self.aria_poll.store(true);
                            std::thread::spawn(move || {
                                let _ = match act.as_str() {
                                    "pause" => aria.pause(&gid),
                                    _ => aria.resume(&gid),
                                };
                            });
                        }
                        None => engine::dl_control(&self.ctx, id, a),
                    },
                    "open" | "folder" => {
                        if let Some(d) = self.downloads.iter().find(|d| d.id == id) {
                            let folder = a == "folder" || (a == "open" && d.kind == "torrent" && d.files > 1);
                            open_path(&d.path, folder);
                        }
                    }
                    "clear" => {
                        let gone: Vec<u64> = self.downloads.iter().filter(|d| d.state == "done" || d.state == "failed").map(|d| d.id).collect();
                        for id in gone {
                            self.remove_download(id);
                        }
                    }
                    "addUrl" => {
                        let url = m["url"].as_str().unwrap_or("").to_string();
                        if url.starts_with("magnet:") {
                            let private = self.active_tab().is_some_and(|t| t.private);
                            self.add_magnet(&url, private, None);
                        } else if url.starts_with("http") {
                            let private = self.active_tab().is_some_and(|t| t.private);
                            if private {
                                self.fetch_in_tab(url, true);
                                return;
                            }
                            let (aria, proxy) = (self.aria.clone(), self.ctx.proxy.clone());
                            let u = url.clone();
                            let headers: Vec<String> = Vec::new();
                            std::thread::spawn(move || {
                                let _ = match aria.add_in(&u, &headers, None, false, Some(&store::download_dir())) {
                                    Ok(gid) => proxy.send_event(Ev::AriaAdded(Box::new(engine::Added {
                                        gid,
                                        url: u,
                                        headers,
                                        name: None,
                                        private,
                                        person: true,
                                        hold: None,
                                        row: None,
                                    }))),
                                    Err(_) => proxy.send_event(Ev::AriaFailed(0, u, private)),
                                };
                            });
                            self.aria_poll.store(true);
                        }
                    }
                    "addTorrent" => {
                        let b64 = m["b64"].as_str().unwrap_or("");
                        if b64.is_empty() {
                            return;
                        }
                        let private = self.active_tab().is_some_and(|t| t.private);
                        let b64 = b64.to_string();
                        let (aria, proxy) = (self.aria.clone(), self.ctx.proxy.clone());
                        std::thread::spawn(move || {
                            let _ = match aria.add_torrent(&b64, &[], &store::download_dir()) {
                                Ok(gid) => proxy.send_event(Ev::AriaAdded(Box::new(engine::Added {
                                    gid,
                                    url: String::new(),
                                    headers: Vec::new(),
                                    name: None,
                                    private,
                                    person: true,
                                    hold: None,
                                    row: None,
                                }))),
                                Err(_) => proxy.send_event(Ev::AriaFailed(0, String::new(), private)),
                            };
                        });
                        self.aria_poll.store(true);
                    }
                    "openFolder" => open_path(&store::download_dir().to_string_lossy(), false),
                    "limit" => {
                        let kbps = m["kbps"].as_u64().unwrap_or(0) as u32;
                        self.aria.set_speed_limit(kbps as u64 * 1024);
                        let mut s = self.settings.clone();
                        s.download_limit_kbps = kbps;
                        self.apply_settings(s);
                    }
                    "stopSeed" => {
                        if let Some(gid) = self.aria_ids.iter().find(|(_, v)| **v == id).map(|(g, _)| g.clone()) {
                            self.aria_ids.remove(&gid);
                            self.aria_meta.remove(&gid);
                            self.aria_person.remove(&gid);
                            self.aria_page.remove(&gid);
                            self.aria_hold.remove(&gid);
                            let aria = self.aria.clone();
                            std::thread::spawn(move || {
                                let _ = aria.remove(&gid);
                            });
                        }
                        if let Some(d) = self.downloads.iter_mut().find(|d| d.id == id) {
                            d.state = "done";
                            d.speed = 0;
                            d.up = 0;
                        }
                        self.dl_dirty = true;
                        self.push();
                    }
                    "note" => {
                        let mut s = self.settings.clone();
                        s.torrent_note = false;
                        self.apply_settings(s);
                    }
                    _ => {}
                }
            }
            "suggest" => {
                let q = m["q"].as_str().unwrap_or("").to_string();
                journal::history_search(&q);
                let hits = self
                    .library
                    .search(&q, 6)
                    .into_iter()
                    .map(|h| (h.url, h.title, h.kind == library::Kind::Bookmark, String::new()))
                    .collect();
                self.chrome.set_suggest(&q, hits, self.library.complete(&q));
                if self.settings.remember_text && q.trim().len() >= 3 && !q.contains("://") && !(q.contains('.') && !q.contains(' ')) {
                    let proxy = self.ctx.proxy.clone();
                    self.recall.search(&q, 4, move |q, hits| {
                        if !hits.is_empty() {
                            let _ = proxy.send_event(Ev::TextHits(q, hits));
                        }
                    });
                }
            }
            "complete" => {
                let q = m["q"].as_str().unwrap_or("");
                self.chrome.set_ntp_fill(q, self.library.complete(q));
            }
            "bookmark" => self.toggle_bookmark(),
            "listen" => self.listen_toggle(),
            "listenStop" => self.listen_stop(),
            "kdbxFill" => self.kdbx_fill(m["n"].as_u64().unwrap_or(0) as usize),
            "kdbxLock" => {
                self.vault = None;
                self.push();
            }
            "bmOpen" => {
                let url = m["url"].as_str().unwrap_or("").to_string();
                if url.is_empty() {
                    return;
                }
                if m["bg"].as_bool().unwrap_or(false) {
                    let mut t = Tab::new(self.ctx.alloc_id(), url.clone());
                    t.title = self.library.mark_for_url(&url).map(|b| b.title).unwrap_or_default();
                    t.workspace = self.active_workspace;
                    self.tabs.push(t);
                    self.dirty = true;
                    self.push();
                } else {
                    self.navigate(&url);
                }
            }
            "bmEdit" => {
                let s = |k: &str| m[k].as_str().unwrap_or("").to_string();
                if self.library.edit_bookmark(id, &s("title"), &s("url"), &s("folder")) {
                    self.library.flush();
                    self.push();
                }
            }
            "bmMove" => {
                self.library.move_bookmark(id, m["folder"].as_str().unwrap_or(""));
                self.library.flush();
                self.push();
            }
            "bmPlace" => {
                self.library.place(id, m["folder"].as_str().unwrap_or(""), m["before"].as_u64());
                self.library.flush();
                self.push();
            }
            "bmShift" => {
                self.library.shift_bookmark(id, m["d"].as_i64().unwrap_or(0).signum() as i32);
                self.library.flush();
                self.push();
            }
            "bmDelete" => {
                self.library.delete_bookmark(id);
                self.library.flush();
                self.push();
            }
            "bmFolderAdd" => {
                self.library.add_folder(m["name"].as_str().unwrap_or(""));
                self.library.flush();
                self.push();
            }
            "bmFolderRename" => {
                self.library.rename_folder(m["old"].as_str().unwrap_or(""), m["new"].as_str().unwrap_or(""));
                self.library.flush();
                self.push();
            }
            "bmFolderDelete" => {
                self.library.delete_folder(m["name"].as_str().unwrap_or(""));
                self.library.flush();
                self.push();
            }
            "bmImport" => {
                let want = m["browser"].as_str().unwrap_or("");
                let found: Vec<bookmarks::Found> = bookmarks::scan().into_iter().filter(|f| want == "all" || f.browser == want).collect();
                let (mut added, mut skipped) = (0, 0);
                for f in &found {
                    let (a, s) = self.library.import(&f.items);
                    added += a;
                    skipped += s;
                }
                self.library.flush();
                let msg = match found.as_slice() {
                    [one] => bookmarks::summary(one.browser, added, skipped),
                    [] => "That browser's bookmarks are gone".to_string(),
                    many => format!("Imported {added} from {} browsers, skipped {skipped} already here", many.len()),
                };
                self.chrome.flash(msg);
                self.push();
            }
            "unbookmark" => {
                self.library.unbookmark(m["url"].as_str().unwrap_or(""));
                self.library.flush();
                self.push();
            }
            "forget" => {
                self.library.forget(m["url"].as_str().unwrap_or(""));
                self.library.flush();
                self.recall.forget(m["url"].as_str().unwrap_or(""));
                self.push();
            }
            "spotDrop" => {
                self.progress.forget(m["key"].as_str().unwrap_or(""));
                self.progress.save(true);
                self.push();
            }
            "clearHistory" => {
                let since = m["since"].as_u64();
                self.library.clear_history(since);
                self.progress.clear(since);
                runs::clear(since);
                self.past.replace(None);
                self.forget_site_favs(since);
                self.recall.clear(since);
                self.library.flush();
                if let Some(v) = self.plain_view() {
                    engine::clear_data(v, since, false);
                }
                self.push();
            }
            "clearData" => {
                let since = m["since"].as_u64();
                let more = m["more"].as_bool().unwrap_or(false);
                self.library.clear_history(since);
                self.progress.clear(since);
                runs::clear(since);
                self.past.replace(None);
                self.forget_site_favs(since);
                self.recall.clear(since);
                self.library.flush();
                if let Some(v) = self.plain_view() {
                    engine::clear_data(v, since, more);
                }
                self.push();
            }
            "perm" => {
                let pid = m["pid"].as_u64().unwrap_or(0);
                let allow = m["allow"].as_bool().unwrap_or(false);
                if let Some(k) = self.prompts.iter().position(|p| p.0 == pid) {
                    let (_, tab, origin, kind) = self.prompts.remove(k);
                    let private = self.idx(tab).is_some_and(|i| self.off_record(&self.tabs[i]));
                    if !private {
                        let v = if allow { sites::Verdict::Allow } else { sites::Verdict::Block };
                        sites::set_rule(&mut self.rules, &origin, kind, v);
                        store::save_rules(&self.rules);
                    }
                }
                engine::answer_permission(&self.ctx, pid, Some(allow));
                self.push();
            }
            "permReset" => {
                let (origin, kind) = (m["origin"].as_str().unwrap_or(""), m["kind"].as_str().unwrap_or(""));
                sites::set_rule(&mut self.rules, origin, kind, sites::Verdict::Ask);
                store::save_rules(&self.rules);
                self.refresh_rules_js();
                self.let_play(origin);
                self.push();
            }
            "permSet" => {
                let (origin, kind) = (m["origin"].as_str().unwrap_or(""), m["kind"].as_str().unwrap_or(""));
                let v = match m["v"].as_str() {
                    Some("Allow") => sites::Verdict::Allow,
                    Some("Block") => sites::Verdict::Block,
                    _ => sites::Verdict::Ask,
                };
                let keep = !(m["lock"].as_bool().unwrap_or(false) && self.active_tab().is_some_and(|t| self.off_record(t)));
                let known = sites::KINDS.iter().any(|k| k.key == kind) || kind.starts_with("open ");
                if keep && known && origin.starts_with("http") {
                    sites::set_rule(&mut self.rules, origin, kind, v);
                    store::save_rules(&self.rules);
                    if kind == autoplay::KIND {
                        self.refresh_rules_js();
                        self.let_play(origin);
                        self.chrome.flash("The site starts with this the next time it loads.".into());
                    }
                    if kind == embeds::KIND {
                        self.refresh_embeds();
                        self.chrome.flash("The site starts with this the next time it loads.".into());
                    }
                    self.push();
                }
            }
            "permResetSite" => {
                let origin = m["origin"].as_str().unwrap_or("");
                self.rules.remove(origin);
                store::save_rules(&self.rules);
                self.refresh_rules_js();
                self.let_play(origin);
                self.push();
            }
            "zoomSet" => {
                let pct = sites::clamp_pct(m["pct"].as_u64().unwrap_or(100) as u32);
                let i = self.active_idx();
                self.put_zoom(i, pct);
                self.remember_zoom(i, pct);
                self.push();
            }
            // A page can pull the card up under a click that was meant for something else.
            "fillLogin" | "fillStrong" if self.fill_at.elapsed() < FILL_CALM => {}
            "backup" => {
                let path = std::path::PathBuf::from(m["path"].as_str().unwrap_or(""));
                match m["a"].as_str().unwrap_or("") {
                    "out" => self.backup_out(&path),
                    "look" => self.backup_look(&path),
                    "in" => self.backup_in(),
                    _ => self.backup = None,
                }
            }
            "sync" => self.sync_ui(m["a"].as_str().unwrap_or(""), m["path"].as_str().unwrap_or("")),
            "pictureAsk" => self.picture_ask(),
            "handAsk" => self.hand_ask(if id == 0 { self.active } else { id }),
            "handPage" => self.hand_page(id, m["session"].as_str().unwrap_or(""), m["text"].as_str().unwrap_or("")),
            "picture" => {
                if let Some(part) = m["part"].as_str().and_then(picture::Part::of) {
                    self.picture(part);
                }
            }
            "fillLogin" => self.fill_picked(id),
            "fillStrong" => self.fill_strong(),
            "fillClose" => {
                self.fill = None;
                self.push();
            }
            "login" => self.login_do(&m, id),
            "loginAnswer" => self.login_answer(m["a"].as_str().unwrap_or("")),
            "hideStep" => self.hide_step(m["to"].as_str().unwrap_or("stop")),
            "hideDo" => self.hide_it(),
            "hiddenShow" => self.show_hidden(m["site"].as_str().unwrap_or("")),
            "zoomForget" => {
                let host = m["host"].as_str().unwrap_or("").to_string();
                if self.zooms.remove(&host).is_some() {
                    store::save_zooms(&self.zooms);
                }
                self.follow_zoom(&host);
                self.push();
            }
            "siteOpen" => self.ask_site_cookies(),
            "siteClear" => {
                let origin = m["origin"].as_str().unwrap_or("").to_string();
                if m["lock"].as_bool().unwrap_or(false) && self.active_tab().is_some_and(|t| self.off_record(t)) {
                    self.chrome.flash("Private tabs forget everything when they close".into());
                } else {
                    self.clear_site(&origin);
                }
            }
            "switchTab" => {
                if m["other"].as_bool().unwrap_or(false) {
                    let ws = m["ws"].as_u64().unwrap_or(0) as usize;
                    let idx = m["idx"].as_u64().unwrap_or(0) as usize;
                    if ws < self.workspaces.len() && ws != self.active_workspace {
                        self.switch_workspace(ws);
                    }
                    if let Some(t) = self.tabs.get(idx) {
                        let id = t.id;
                        self.activate(id);
                    }
                } else {
                    let id = m["id"].as_u64().unwrap_or(0);
                    if self.idx(id).is_some() {
                        self.activate(id);
                    }
                }
            }
            "httpForget" => {
                let host = m["host"].as_str().unwrap_or("").to_string();
                if self.settings.http_ok.iter().any(|h| *h == host) {
                    let mut st = self.settings.clone();
                    st.http_ok.retain(|h| *h != host);
                    self.apply_settings(st);
                }
                self.push();
            }
            "permDefault" => {
                let kind = m["kind"].as_str().unwrap_or("");
                if sites::KINDS.iter().any(|k| k.key == kind) {
                    let v = if m["v"].as_str() == Some("block") { sites::Verdict::Block } else { sites::Verdict::Ask };
                    let mut st = self.settings.clone();
                    sites::set_default(&mut st.perm_defaults, kind, v);
                    self.apply_settings(st);
                }
            }
            "passwordsIn" => self.import_passwords(m["path"].as_str().unwrap_or("").to_string()),
            "passwordFileGone" => {
                let gone = std::fs::remove_file(m["path"].as_str().unwrap_or("")).is_ok();
                self.chrome.flash(if gone { "The file is deleted." } else { "That file would not delete. Delete it yourself." }.into());
            }
            "handoffDone" => {
                if let Some(Handoff { reply: r, .. }) = self.handoff.take() {
                    let _ = r.send(Ok(Value::Null));
                }
                if let Some(sid) = self.drive.as_ref().filter(|d| d.paused).and_then(|d| d.session.clone()) {
                    self.agent.set_paused(&sid, false);
                    if let Some(d) = self.drive.as_mut() {
                        d.paused = false;
                    }
                }
                self.push();
            }
            "driveStart" => self.drive_start(),
            "runForget" => {
                match m["at"].as_u64() {
                    Some(at) => runs::remove(at),
                    None => runs::clear(None),
                }
                self.past.replace(None);
                self.push();
            }
            "driveStop" => self.drive_stop("stopped by the person"),
            "drivePause" => self.drive_pause(),
            "handoffDecline" => {
                if let Some(Handoff { reply: r, .. }) = self.handoff.take() {
                    let _ = r.send(Err("declined".into()));
                }
                self.push();
            }
            "consentApprove" => {
                if let Some((_, _, _, _, r)) = self.consent.take() {
                    let _ = r.send(Ok(Value::Null));
                }
                self.push();
            }
            "consentDecline" => {
                if let Some((_, _, _, _, r)) = self.consent.take() {
                    let _ = r.send(Err("declined".into()));
                }
                self.push();
            }
            "agentStop" => {
                if let Some(Handoff { reply: r, .. }) = self.handoff.take() {
                    let _ = r.send(Err("the person stopped the agents".into()));
                }
                let mut s = self.settings.clone();
                s.agent = false;
                self.apply_settings(s);
                self.end_all_agent_sessions();
                self.agent_seen = None;
                self.push();
            }
            "openMessage" => {
                let (session, name) = (m["session"].as_str().unwrap_or(""), m["name"].as_str().unwrap_or("agent"));
                self.chrome.open_message(session, name);
            }
            "watchStop" => {
                if let Some(l) = self.lent.take()
                    && let Some(i) = self.idx(l.tab)
                {
                    self.lend(i, None);
                    self.chrome.flash("Agents can no longer use this tab".into());
                }
                self.sync_watch();
                self.push();
            }
            "watchMessage" => {
                let lent = self.lent_shown();
                if let Some((owner, name)) = self.active_tab().filter(|t| t.agent).map(|t| (t.owner.clone(), t.owner_name.clone())).or(lent) {
                    let name = if name.trim().is_empty() { "agent".to_string() } else { name };
                    self.chrome.open_message(&owner, &name);
                }
            }
            "watchTakeOver" | "watchGiveBack" => {
                let Some(owner) = self.active_tab().filter(|t| t.agent).map(|t| t.owner.clone()) else { return };
                let take = m["t"] == "watchTakeOver";
                self.agent.set_paused(&owner, take);
                if take {
                    self.taken.insert(owner);
                } else {
                    self.taken.remove(&owner);
                }
                self.sync_watch();
                self.focus_page();
                self.chrome.flash(if take { "The tab is yours; the agent waits until you give it back".into() } else { "Given back to the agent".into() });
                self.push();
            }
            "agentTell" => {
                let session = m["session"].as_str().unwrap_or("").to_string();
                let text = m["text"].as_str().unwrap_or("").trim().to_string();
                if text.is_empty() {
                    return;
                }
                match m["say"].as_str().unwrap_or("") {
                    "new" => self.drive_start_task(text),
                    say => {
                        let say = if say == "later" { agent::Say::Later } else { agent::Say::Now };
                        let drive_over = self.drive.as_ref().is_some_and(|d| d.exit.is_some() && d.session.as_deref() == Some(session.as_str()));
                        if drive_over {
                            self.drive_start_task(text);
                        } else if self.agent.tell(&session, say, &text) {
                            self.chrome.flash(match say {
                                agent::Say::Now => "Sent: it reaches the agent with its next call".into(),
                                agent::Say::Later => "Queued: it reaches the agent with its next call, for after its task".into(),
                            });
                        } else {
                            self.chrome.flash("That agent is gone; the message was not sent".into());
                        }
                    }
                }
                self.push();
            }
            "agentStopSession" => {
                let session = m["session"].as_str().unwrap_or("");
                if let Some(Handoff { reply: r, .. }) = self.handoff.take() {
                    let _ = r.send(Err("the person stopped this agent".into()));
                }
                if let Some(who) = self.agent.end_session(session) {
                    self.end_agent_session(&who);
                    journal::agent_session(&who.session, &format!("{} (stopped)", who.name));
                }
                self.chrome.flash("Agent stopped, its data deleted".into());
                self.push();
            }
            _ => {}
        }
    }

    fn toggle_translate(&mut self, i: usize) {
        if self.tabs[i].translated.take().is_some() {
            if let Some(v) = &self.tabs[i].view {
                let _ = v.evaluate_script(translate::RESTORE);
            }
            self.tabs[i].translating = false;
            self.push();
            return;
        }
        if self.tabs[i].translating || self.tr_busy.is_some() {
            return;
        }
        let url = self.tabs[i].url.clone();
        if !url.starts_with("http") || self.tabs[i].view.is_none() {
            return;
        }
        let id = self.tabs[i].id;
        let target = self.settings.translate_to.clone();
        self.tabs[i].translating = true;
        journal::feature("translate", self.tabs[i].private);
        self.tr_busy = Some(id);
        self.push();
        let proxy = self.ctx.proxy.clone();
        if let Some(v) = &self.tabs[i].view {
            let _ = v.evaluate_script_with_callback(translate::COLLECT, move |out| {
                let _ = proxy.send_event(Ev::TrPage(id, target.clone(), out));
            });
        }
    }

    fn on_tr_page(&mut self, id: u64, target: &str, out: &str) {
        if self.tr_busy != Some(id) {
            return;
        }
        let Ok(v) = serde_json::from_str::<Value>(out) else {
            self.stop_translating(id);
            return;
        };
        let texts = v.get("texts").cloned().unwrap_or(Value::Null);
        if !texts.as_array().is_some_and(|a| !a.is_empty()) {
            self.stop_translating(id);
            return;
        }
        let src = translate::page_lang(v.get("lang").and_then(|l| l.as_str()).unwrap_or(""));
        let Some(p) = translate::pair(&src, target) else {
            eprintln!("lumen: no translation model for {src} -> {target}");
            self.stop_translating(id);
            return;
        };
        self.tr_pair = Some(p);
        self.tr_texts = Some(texts.to_string());
        let proxy = self.ctx.proxy.clone();
        let note = format!("{} -> {}", p.src, p.dst);
        std::thread::Builder::new()
            .name("lumen-translate".into())
            .spawn(move || {
                let (ok, why) = match translate::fetch(p) {
                    Ok(()) => (true, String::new()),
                    Err(e) => (false, format!("{note}: {e}")),
                };
                let _ = proxy.send_event(Ev::TrModel(id, ok, why));
            })
            .ok();
    }

    fn on_tr_model(&mut self, id: u64, ok: bool, why: String) {
        if self.tr_busy != Some(id) {
            return;
        }
        if !ok {
            eprintln!("lumen: translation model: {why}");
            self.stop_translating(id);
            return;
        }
        let Some(p) = self.tr_pair else { return };
        if self.idx(id).is_none() {
            self.stop_translating(id);
            return;
        }
        match translate::Page::open(&self.ctx, p) {
            Some(page) => self.translator = Some(page),
            None => {
                eprintln!("lumen: the translator page would not open");
                self.stop_translating(id);
            }
        }
    }

    fn on_tr_msg(&mut self, msg: &str) {
        let Ok(m) = serde_json::from_str::<Value>(msg) else { return };
        if m["lumen"] != "tr" {
            return;
        }
        if m["ready"] == 1 {
            let texts = self.tr_texts.take();
            if let (Some(texts), Some(page)) = (texts, self.translator.as_ref()) {
                page.run(&texts);
            }
            return;
        }
        if let Some(err) = m["err"].as_str() {
            eprintln!("lumen: translation: {err}");
            if let Some(id) = self.tr_busy {
                self.stop_translating(id);
            }
            return;
        }
        if let Some(texts) = m["texts"].as_array() {
            let texts = Value::Array(texts.clone()).to_string();
            self.show_translation(&texts);
        }
    }

    fn show_translation(&mut self, texts_json: &str) {
        let Some(id) = self.tr_busy.take() else { return };
        self.translator = None;
        self.tr_pair = None;
        self.tr_texts = None;
        let Some(i) = self.idx(id) else { return };
        self.tabs[i].translating = false;
        self.tabs[i].translated = Some(self.settings.translate_to.clone());
        if let Some(v) = &self.tabs[i].view {
            let _ = v.evaluate_script(&translate::apply(texts_json));
            if cfg!(debug_assertions) && std::env::var_os("LUMEN_TEST_TRANSLATE").is_some() {
                let _ = v.evaluate_script_with_callback("document.body.innerText.slice(0,200)", |out| {
                    eprintln!("lumen: translated page text: {out}");
                });
                let _ = v.evaluate_script_with_callback("(window.__lumenTrRestore(),document.body.innerText.slice(0,120))", |out| {
                    eprintln!("lumen: page text after restore: {out}");
                });
            }
        }
        self.push();
    }

    fn stop_translating(&mut self, id: u64) {
        self.tr_busy = None;
        self.tr_pair = None;
        self.tr_texts = None;
        self.translator = None;
        if let Some(i) = self.idx(id) {
            self.tabs[i].translating = false;
        }
        self.push();
    }

    #[cfg(feature = "servo")]
    fn wants_servo(&self, url: &str) -> bool {
        let host = host_of(url);
        if host.is_empty() {
            return false;
        }
        self.settings.servo_sites.iter().any(|s| {
            let s = s.trim().trim_start_matches("www.");
            !s.is_empty() && (host.eq_ignore_ascii_case(s) || host.eq_ignore_ascii_case(&format!("www.{s}")))
        })
    }

    #[cfg(feature = "servo")]
    fn open_servo(&mut self, i: usize, url: &str) {
        let id = self.tabs[i].id;
        if self.servo.is_none() {
            self.servo = Some(servo_engine::Engine::new(self.ctx.proxy.clone()));
        }
        let parent = HWND(self.ctx.window.hwnd() as _);
        let proxy = self.ctx.proxy.clone();
        let page = self.servo.as_ref().and_then(|e| e.page(parent, id, url, proxy));
        match page {
            Some(page) => {
                let (x, y, w, h) = self.stage();
                page.set_bounds(x, y, w, h);
                self.tabs[i].servo = Some(page);
            }
            None => eprintln!("lumen: servo would not open {url}"),
        }
    }

    #[cfg(feature = "servo")]
    fn place_on_engine(&mut self, i: usize, url: &str) {
        let wants = self.wants_servo(url);
        if wants == self.tabs[i].servo.is_some() {
            return;
        }
        if wants {
            let (tab, view) = (self.tabs[i].id, self.tabs[i].view.take());
            self.let_go(tab, view);
            self.tabs[i].visible = false;
            self.tabs[i].trimmed = false;
            self.tabs[i].suspended = false;
        } else {
            self.tabs[i].servo = None;
        }
    }

    fn update_view(&self) -> update::View {
        update::View {
            newer: self.update.newer().cloned(),
            hidden: self.update.newer().is_some_and(|r| r.version == self.update.hidden),
            step: self.update_step.clone(),
            checked: (self.update.checked_at > 0).then(|| local_day_time(self.update.checked_at)),
            can_install: update::can_install(),
        }
    }

    fn ask_update(&mut self) {
        if !update::may_ask() || matches!(self.update_step, update::Step::Asking | update::Step::Getting(_)) {
            return;
        }
        self.update.tried_at = unix_now();
        self.update_step = update::Step::Asking;
        let proxy = self.ctx.proxy.clone();
        let asked = std::thread::Builder::new().name("lumen-update".into()).spawn(move || {
            update::sweep();
            let _ = proxy.send_event(Ev::Update(update::News::Latest(update::ask())));
        });
        if asked.is_err() {
            self.update_step = update::Step::NoAnswer;
        }
    }

    fn get_update(&mut self) {
        let Some(new) = self.update.newer().cloned() else { return };
        if !update::can_install() || matches!(self.update_step, update::Step::Asking | update::Step::Getting(_)) {
            return;
        }
        self.update_step = update::Step::Getting(0);
        self.update_stop = Default::default();
        let (proxy, stop) = (self.ctx.proxy.clone(), self.update_stop.clone());
        let started = std::thread::Builder::new().name("lumen-update".into()).spawn(move || {
            let told = |p| {
                let _ = proxy.send_event(Ev::Update(update::News::Got(p)));
            };
            let end = update::fetch(&new, &stop, told).map_or_else(update::News::Failed, update::News::Ready);
            let _ = proxy.send_event(Ev::Update(end));
        });
        if started.is_err() {
            self.update_step = update::Step::Failed("The download could not start");
        }
    }

    fn on_update(&mut self, news: update::News) {
        use update::{News, Step};
        if !matches!(news, News::Latest(_)) && !matches!(self.update_step, Step::Getting(_)) {
            return;
        }
        match news {
            News::Latest(None) => self.update_step = Step::NoAnswer,
            News::Latest(latest) => {
                self.update_step = Step::Idle;
                self.update.latest = latest;
                self.update.checked_at = unix_now();
                self.update.save();
            }
            News::Got(p) => self.update_step = Step::Getting(p),
            News::Failed(why) => self.update_step = Step::Failed(why),
            News::Ready(setup) => {
                let Some(sha) = self.update.newer().map(|r| r.sha256.clone()) else { return };
                journal::feature("update_install", false);
                self.run_setup = Some((setup, sha));
                self.exit = true;
            }
        }
    }

    fn tick_due(&self, now: Instant) -> bool {
        self.next_tick <= now && self.tick_waiting(now)
    }

    fn tick_waiting(&self, now: Instant) -> bool {
        if self.dirty || self.dl_dirty || self.agent_seen.is_some() || self.settings.ram_limit || self.hour_struck() {
            return true;
        }
        if now >= self.next_archive || self.next_burn.is_some_and(|t| t <= now) {
            return true;
        }
        if !self.pending_own.is_empty() || self.next_login().is_some_and(|t| t <= now) || self.sync_due().is_some_and(|t| t <= now) {
            return true;
        }
        if self.tabs.iter().any(|t| t.agent && t.view.is_some() && !t.stage_idle && !self.on_stage(t.id)) {
            return true;
        }
        if self.drive.is_some() && now >= self.next_drive {
            return true;
        }
        if !self.shown || headless() {
            return true;
        }
        self.next_tab_wake().is_some_and(|t| t <= now)
    }

    fn next_wake(&self, now: Instant) -> Instant {
        let mut at = now + IDLE_TICK;
        if self.side_anim.is_some() {
            at = at.min(now + Duration::from_millis(16));
        }
        let mem = self.mem_due();
        let lent = self.lent.as_ref().map(|l| l.at + LENT_SHOW);
        for t in [self.next_sample, self.next_tab_mem, mem, lent, self.next_burn, self.next_login(), self.sync_due()].into_iter().flatten() {
            if t < at {
                at = t;
            }
        }
        if self.awayable() && self.away.is_none() {
            at = at.min(self.next_trim.unwrap_or(now));
        } else if let Some(t) = self.next_trim.filter(|_| self.away.is_some()) {
            at = at.min(t);
        }
        if self.tick_waiting(now) {
            if self.next_tick < at {
                at = self.next_tick;
            }
        } else if let Some(t) = self.next_tab_wake()
            && t < at
        {
            at = t;
        }
        at
    }

    fn next_tab_wake(&self) -> Option<Instant> {
        let (sleep, discard) = self.sleep_times();
        self.tabs
            .iter()
            .filter(|t| t.has_page() && !t.crashed && !self.on_stage(t.id))
            .filter_map(|t| {
                let mem = self.tab_mem.get(&t.id).copied();
                let step = next_sleep_step_after(&t.sleep_state(mem), sleep, discard).filter(|d| *d < NEVER)?;
                Some(t.hidden_at? + step)
            })
            .min()
    }

    fn typed_done(&mut self, id: u64, ok: bool, err: i32) -> bool {
        let Some(i) = self.idx(id) else { return false };
        let Some(t) = &self.tabs[i].typed else { return false };
        match typed_verdict(t.started, ok, err) {
            TypedVerdict::Wait => true,
            TypedVerdict::Forget => {
                self.tabs[i].typed = None;
                false
            }
            TypedVerdict::Search => {
                let Some(t) = self.tabs[i].typed.take() else { return true };
                let url = self.settings.search.replace("%s", &url_encode(&t.raw));
                journal::feature("typed_name_search", self.tabs[i].private);
                self.asked_nav(self.tabs[i].id);
                if let Some(v) = &self.tabs[i].view {
                    let _ = v.load_url(&url);
                }
                self.tabs[i].url = url;
                self.dirty = true;
                self.push();
                true
            }
        }
    }

    /// The address was no page, so the tab still shows the one it had.
    fn stay_on_page(&mut self, id: u64) {
        let Some(i) = self.idx(id) else { return };
        let t = &mut self.tabs[i];
        t.loading = false;
        t.last_nav = Some((true, 0, 0));
        if let Some(url) = t.view.as_ref().and_then(|v| v.url().ok()).filter(|u| u.starts_with("http")) {
            t.url = url;
        }
        self.push();
    }

    fn error_page(&mut self, id: u64, err: i32) {
        let Some(i) = self.idx(id) else { return };
        let t = &self.tabs[i];
        if t.agent || !t.url.starts_with("http") {
            return;
        }
        let html = sites::error_html(&t.url, err, self.ctx.dark.get(), t.back, self.ctx.dns.is_some());
        if let Some(v) = &t.view {
            let _ = v.load_html(&html);
        }
        self.tabs[i].error_shown = true;
    }

    fn error_choice(&mut self, id: u64, choice: sites::ErrorChoice) {
        let Some(i) = self.idx(id) else { return };
        let Some(v) = self.tabs[i].view.as_ref() else { return };
        match choice {
            sites::ErrorChoice::Retry(url) => {
                let _ = v.load_url(&url);
            }
            sites::ErrorChoice::Back => {
                let _ = v.go_back();
            }
        }
    }

    fn show_title(&mut self, i: usize, t: String) {
        if !self.off_record(&self.tabs[i]) {
            self.library.set_title(&self.tabs[i].url, &t);
        }
        self.tabs[i].title = t;
        self.dirty = true;
        self.push();
    }

    fn archive_idle(&mut self, now: Instant) {
        let Some(after) = archive::after(&self.settings.archive_after) else { return };
        let mut gone = Vec::new();
        for (i, t) in self.tabs.iter().enumerate() {
            if self.on_stage(t.id) {
                continue;
            }
            // The archive shows a tab's title and opens it without Windows Hello. Put in a folder is kept on purpose.
            if t.locked || !t.folder.is_empty() || !archive::may_archive(t.pinned, t.essential, false, t.audio || t.muted, t.held(), t.agent, t.private) {
                continue;
            }
            if t.idle(now) < after && self.test_idle.is_none_or(|d| d < after) {
                continue;
            }
            gone.push(i);
        }
        for i in gone.into_iter().rev() {
            self.archive_tab(i);
        }
    }

    fn archive_tab(&mut self, i: usize) {
        let Some(t) = self.tabs.get(i) else { return };
        if t.url.is_empty() || t.private || t.agent || forget::url(&t.url) {
            return;
        }
        let when = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        self.archived.push(ArchivedTab { url: t.url.clone(), title: t.title.clone(), favicon: t.favicon.clone(), when });
        if self.archived.len() > MAX_ARCHIVED {
            self.archived.remove(0);
        }
        let id = t.id;
        self.close(id);
        self.dirty = true;
        self.push();
    }

    /// The theme goes with the hour, and the hour has come.
    fn hour_struck(&self) -> bool {
        self.settings.theme == "hour" && self.ctx.dark.get() != chrome::sun::night_at(chrome::hour_now())
    }

    fn tick(&mut self) {
        let now = Instant::now();
        if self.hour_struck() {
            self.retheme();
            self.dirty = true;
        }
        if now >= self.next_archive {
            self.next_archive = now + ARCHIVE_TICK;
            self.archive_idle(now);
            if self.settings.check_updates && self.update.due(unix_now()) {
                self.ask_update();
            }
        }
        self.burn_due(now);
        self.poll_own_envs();
        self.blocker.refresh_if_due(now);
        if self.drive.is_some() && now >= self.next_drive {
            self.drive_poll();
        }
        if headless() && self.handoff.is_none() && !self.tabs.iter().any(|t| t.agent) && now - self.agent_last > agent_idle() {
            self.library.flush();
            self.progress.save(true);
            self.keep_open_runs();
            self.clear_on_exit();
            self.save_session();
            self.save_downloads();
            self.upnp.release();
            self.close_aria();
            journal::stop(true, self.born.elapsed());
            privacy_stats::flush();
            std::process::exit(0);
        }
        let stage_idle = if cfg!(debug_assertions) {
            std::env::var("LUMEN_STAGE_IDLE_MS").ok().and_then(|v| v.parse::<u64>().ok()).map(Duration::from_millis).unwrap_or(STAGE_IDLE)
        } else {
            STAGE_IDLE
        };
        for i in 0..self.tabs.len() {
            let t = &self.tabs[i];
            if !t.agent || t.stage_idle || self.on_stage(t.id) {
                continue;
            }
            let last = self.agent.session_last(&t.owner).unwrap_or(now);
            if now.duration_since(last) >= stage_idle
                && let Some(v) = t.view.as_ref()
            {
                let _ = v.set_visible(false);
                let _ = v.set_memory_usage_level(MemoryUsageLevel::Low);
                self.tabs[i].stage_idle = true;
            }
        }
        self.next_tick = now + TICK;

        if now >= self.power_at {
            self.power_at = now + POWER_EVERY;
            let on = on_battery();
            if on != self.on_battery {
                self.on_battery = on;
                self.push();
            }
        }
        let (sleep, discard) = self.sleep_times();
        for i in 0..self.tabs.len() {
            let id = self.tabs[i].id;
            if self.on_stage(id) {
                continue;
            }
            let mem = self.tab_mem.get(&id).copied();
            let t = &mut self.tabs[i];
            if !t.has_page() {
                continue;
            }
            let Some(at) = t.hidden_at else { continue };
            match due_sleep_step(&t.sleep_state(mem), now - at, sleep, discard) {
                Some(SleepStep::Discard) => {
                    self.discard(i);
                    self.push();
                }
                Some(SleepStep::Suspend) => {
                    if let Some(v) = &t.view {
                        engine::try_suspend(v, t.id, self.ctx.proxy.clone());
                    }
                }
                Some(SleepStep::Trim) => {
                    if let Some(v) = &t.view {
                        let _ = v.set_memory_usage_level(MemoryUsageLevel::Low);
                    }
                    t.trimmed = true;
                }
                None => {}
            }
        }

        self.enforce_ram(now);
        self.settle_clear();
        self.drop_old_passwords();
        self.login_tick(now);
        self.sync_tick(now);
        self.ctx.aria_on.set(self.settings.accelerate_downloads);
        self.ctx.ask_download.set(self.settings.ask_download && !headless());
        self.library.flush();
        if self.agent_seen.is_some_and(|t| now - t > Duration::from_secs(6)) {
            self.agent_seen = None;
            self.push();
        }

        if self.vault.is_some() && now - self.vault_seen > Duration::from_secs(600) {
            self.vault = None;
            self.push();
        }

        let old: Vec<u64> = self
            .block_notes
            .iter()
            .filter(|(_, n)| now.duration_since(n.at) > Duration::from_secs(6))
            .map(|(id, _)| *id)
            .collect();
        if !old.is_empty() {
            for id in old {
                self.block_notes.remove(&id);
            }
            self.push();
        }

        if !self.shown && now - self.born > Duration::from_secs(3) {
            self.shown = true;
            show_window(&self.ctx.window);
        }

        if self.dirty {
            self.save_session();
        }
        if self.dl_dirty {
            self.save_downloads();
        }
        if cfg!(debug_assertions) {
            if self.test_translate && self.tr_busy.is_none() {
                let settled = self
                    .tabs
                    .iter()
                    .position(|t| t.url.starts_with("http") && !t.loading && t.view.is_some() && t.translated.is_none());
                if let Some(i) = settled {
                    self.test_translate = false;
                    self.toggle_translate(i);
                }
            }
            if self.test_magnet && !self.test_pending && self.test_dl.is_none() {
                self.test_magnet = false;
                self.test_pending = true;
                const MAGNET: &str = "magnet:?xt=urn:btih:dd8255ecdc7ca55fb0bbf81323d87062db1f6d1c&dn=Big+Buck+Bunny&tr=udp%3A%2F%2Fexplodie.org%3A6969&tr=udp%3A%2F%2Ftracker.opentrackr.org%3A1337&tr=wss%3A%2F%2Ftracker.webtorrent.dev";
                self.add_magnet(MAGNET, false, None);
            }
            if let Some((gid, _)) = self.test_dl.take_if(|(_, at)| now >= *at) {
                if let Some(&id) = self.aria_ids.get(&gid) {
                    self.remove_download(id);
                }
            }
        }
    }

    fn journal_busy(&self) -> bool {
        self.tabs.iter().any(|t| t.loading) || (self.shown && !self.minimized)
    }

    fn watches_memory(&self) -> bool {
        self.settings.show_memory || (journal::on() && self.journal_busy())
    }

    fn trim_watchable(&self) -> bool {
        self.settings.trim_watched
            && !self.minimized
            && self.tabs.iter().any(|t| t.visible && t.has_page() && !t.loading && !t.call)
    }

    fn awayable(&self) -> bool {
        self.shown && !self.minimized && (self.settings.trim_watched || self.settings.show_memory)
    }

    fn mem_due(&self) -> Option<Instant> {
        if !self.watches_memory() {
            return None;
        }
        if self.away.is_some() || self.minimized {
            let journal_work = journal::on() && self.journal_busy();
            return journal_work.then(|| self.next_mem.max(self.journal_at));
        }
        Some(self.next_mem)
    }

    fn set_watched_level(&self, level: MemoryUsageLevel) {
        let low = level == MemoryUsageLevel::Low;
        for t in self.tabs.iter().filter(|t| t.visible && t.has_page() && !t.call && !(low && t.loading)) {
            if let Some(v) = &t.view {
                let _ = v.set_memory_usage_level(level);
            }
        }
    }

    // Away: the visible page is trimmed and raw input is on, so the first key or mouse move
    // anywhere brings it back. Nothing polls while the person is gone.
    fn away_poll(&mut self, now: Instant, target: &EventLoopWindowTarget<Ev>) {
        if !self.awayable() {
            self.next_trim = None;
            if self.away.is_some() {
                self.come_back(Some(target));
                self.next_trim = None;
            }
            return;
        }
        if self.away.is_some() {
            if self.next_trim.is_some_and(|at| at <= now) {
                self.next_trim = None;
                if self.trim_watchable() {
                    self.set_watched_level(MemoryUsageLevel::Low);
                }
            }
            return;
        }
        if self.next_trim.is_some_and(|at| at > now) {
            return;
        }
        let idle = input_idle();
        let behind = self.behind_since.map_or(Duration::ZERO, |t| now - t);
        let gone = match away_kind(idle, behind) {
            Ok(gone) => gone,
            Err(wait) => {
                self.next_trim = Some(now + wait.max(WATCH_POLL));
                return;
            }
        };
        if self.trim_watchable() {
            self.set_watched_level(MemoryUsageLevel::Low);
        }
        self.next_trim = None;
        self.away = Some(gone);
        self.sync_soon();
        if gone == Away::Idle {
            target.set_device_event_filter(DeviceEventFilter::Never);
        }
    }

    // Something gave the page on screen its memory back while the person is away: take it again
    // a second later, as the old 1 s poll did.
    fn retrim_soon(&mut self) {
        if self.away.is_some() {
            let at = Instant::now() + WATCH_POLL;
            self.next_trim = Some(self.next_trim.map_or(at, |t| t.min(at)));
        }
    }

    fn on_front(&mut self, ours: bool) {
        if ours {
            self.behind_since = None;
            if self.away == Some(Away::Behind) {
                self.come_back(None);
            }
        } else if self.behind_since.is_none() {
            let now = Instant::now();
            self.behind_since = Some(now);
            if self.away.is_none() {
                self.next_trim = Some(self.next_trim.map_or(now, |t| t.min(now + WATCH_TRIM_AWAY)));
            }
        }
    }

    fn come_back(&mut self, target: Option<&EventLoopWindowTarget<Ev>>) {
        if self.away.take() == Some(Away::Idle)
            && let Some(target) = target
        {
            target.set_device_event_filter(DeviceEventFilter::Always);
        }
        let now = Instant::now();
        if self.settings.trim_watched && !self.minimized {
            self.set_watched_level(MemoryUsageLevel::Normal);
        }
        self.next_trim = Some(now + WATCH_TRIM_AWAY);
        self.sync_soon();
        if self.watches_memory() && !self.minimized {
            self.read_memory(now);
        }
    }

    fn blocked_count(&self) -> Option<u64> {
        self.settings.adblock.then(|| self.blocker.blocked())
    }

    fn journal_sample(&self) -> journal::Sample {
        let count = |want: [&'static str; 1]| self.tabs.iter().filter(|t| want.contains(&t.status())).count();
        journal::Sample {
            tabs: self.tabs.len(),
            live: count(["live"]),
            asleep: count(["asleep"]),
            discarded: count(["off"]),
            workspaces: self.workspaces.len(),
            panel: self.panel.name(),
            playing: self.tabs.iter().filter(|t| t.audio).count(),
            away: match self.away {
                Some(Away::Idle) => "idle",
                Some(Away::Behind) => "behind",
                None => "",
            },
            heaviest: self
                .tabs
                .iter()
                .filter(|t| !t.private && !t.agent)
                .filter_map(|t| Some((t, *self.tab_mem.get(&t.id)?)))
                .max_by_key(|(_, b)| *b)
                .map(|(t, b)| (journal::host_only(&t.url), b)),
        }
    }

    fn read_memory(&mut self, now: Instant) {
        self.next_mem = now + MEM_TICK;
        let journal_work = journal::on() && self.journal_busy();
        let env = self.ctx.env.borrow();
        let (own, total, procs, cpu) = engine::memory_with_cpu(env.as_ref(), journal_work);
        if journal_work {
            journal::mem_read(own, total, cpu);
            if now >= self.journal_at {
                self.journal_at = now + journal::period();
                journal::sample(&self.journal_sample());
            }
            journal::flush_due();
        }
        if self.settings.show_memory && self.mem.is_none_or(|(b, _)| b.abs_diff(total) > 1 << 20) {
            self.mem = Some((total, procs));
            self.ui_dirty = true;
        }
    }

    fn agent_granted(&self, t: &Tab) -> bool {
        !t.agent && t.agent_ok.as_deref().is_some_and(|site| site == engine::origin_of(&t.url))
    }

    fn hide_download(&mut self, id: u64) {
        let Some(d) = self.downloads.iter().find(|d| d.id == id && d.state == "done") else { return };
        match secret::move_in(std::path::Path::new(&d.path)) {
            Ok(_) => {
                self.remove_download(id);
                self.chrome.flash("Moved to your secret downloads".into());
            }
            Err(_) => self.chrome.flash("Could not move it: the file is gone or in use".into()),
        }
        self.push();
    }

    fn on_secret(&mut self, m: &Value) {
        let name = m["name"].as_str().unwrap_or("");
        match m["a"].as_str().unwrap_or("") {
            "open" => {
                if self.hello == Some(false) {
                    self.secret_open = true;
                } else {
                    self.ask_hello("secret", 0);
                }
            }
            "lock" => self.secret_open = false,
            "file" if self.secret_open => {
                if let Ok(p) = secret::path_of(name) {
                    open_path(&p.display().to_string(), false);
                }
            }
            "back" if self.secret_open => match secret::move_out(name) {
                Ok(_) => self.chrome.flash("Moved back to your download folder".into()),
                Err(_) => self.chrome.flash("Could not move it back".into()),
            },
            _ => {}
        }
        self.push();
    }

    fn lock_state(&self) -> Option<chrome::UiLock> {
        let hello = self.hello;
        let note = self.hello_note.clone();
        if self.app_locked {
            return Some(chrome::UiLock { app: true, hello, note });
        }
        self.active_tab().filter(|t| t.veiled())?;
        Some(chrome::UiLock { app: false, hello, note })
    }

    fn toggle_lock(&mut self, id: u64) {
        let Some(i) = self.idx(id) else { return };
        if self.tabs[i].agent {
            return;
        }
        if self.tabs[i].locked {
            if self.tabs[i].veiled() {
                return;
            }
            self.tabs[i].locked = false;
        } else {
            self.tabs[i].locked = true;
            self.tabs[i].unlocked = false;
            self.lend(i, None);
        }
        self.hello_note.clear();
        self.save_session();
        self.layout();
        self.push();
    }

    fn ask_hello(&mut self, what: &'static str, id: u64) {
        let why = match what {
            "app" => "Unlock Lumen",
            "secret" => "Open your secret downloads in Lumen",
            "fill" => "Fill in your password",
            "passwords" => "See your passwords in Lumen",
            "sync" => "Let your passwords into the sync, or see its passphrase",
            _ => "Unlock this tab in Lumen",
        };
        let proxy = self.ctx.proxy.clone();
        hello::ask(self.ctx.window.hwnd() as isize, why, move |v| {
            let _ = proxy.send_event(Ev::Hello(what, id, v));
        });
    }

    fn on_hello(&mut self, what: &'static str, id: u64, verdict: hello::Verdict) {
        self.hello_note = match verdict {
            hello::Verdict::Yes => String::new(),
            hello::Verdict::No => "Not unlocked. Try again when you are ready.".into(),
            hello::Verdict::Unavailable => {
                self.hello = Some(false);
                "Windows Hello is not set up on this PC.".into()
            }
        };
        if what == "sync" {
            self.hello_note.clear();
            self.sync_asked(verdict);
            return;
        }
        if matches!(what, "fill" | "passwords") {
            // No Hello on this PC: there is nothing to ask with.
            let may = verdict != hello::Verdict::No;
            self.hello_note.clear();
            if what == "fill" {
                if let Some((f, login)) = self.fill_wait.take().filter(|_| may) {
                    self.fill_now(&f, login);
                }
            } else if let Some(p) = &mut self.login_page {
                let want = p.want.take();
                if may {
                    p.yes = Some(Instant::now());
                    if let Some(w) = want {
                        self.login_go(w);
                    }
                }
            }
            self.push();
            return;
        }
        if verdict == hello::Verdict::Yes {
            match what {
                "app" => self.app_locked = false,
                "secret" => self.secret_open = true,
                _ => {
                    if id == self.active
                        && let Some(i) = self.idx(id)
                    {
                        self.tabs[i].unlocked = true;
                    }
                }
            }
        }
        self.layout();
        self.push();
    }

    fn toggle_agent_grant(&mut self, id: u64) {
        let Some(i) = self.idx(id) else { return };
        let t = &self.tabs[i];
        let site = if t.agent_ok.is_some() || t.agent || t.private || t.locked || !t.url.starts_with("http") { None } else { Some(engine::origin_of(&t.url)) };
        self.lend(i, site);
        self.push();
    }

    /// Why that tab cannot go to an agent, in words for the person.
    fn no_hand(&self, id: u64) -> Option<&'static str> {
        let Some(t) = self.idx(id).map(|i| &self.tabs[i]) else { return Some("Open a page first.") };
        if !self.settings.agent {
            Some("Agents are off. Settings > AI agent turns them on.")
        } else if t.agent {
            Some("This tab is an agent's own. Its row in the sidebar takes a message.")
        } else if t.private || t.locked {
            Some("A private or a locked tab never goes to an agent.")
        } else if !t.url.starts_with("http") {
            Some("Open a page first.")
        } else {
            None
        }
    }

    fn hand_ask(&mut self, id: u64) {
        if let Some(why) = self.no_hand(id) {
            self.chrome.flash(why.into());
            return;
        }
        let mut near: Vec<(Duration, String, String)> =
            self.agent.sessions().into_iter().filter_map(|w| Some((self.agent.session_last(&w.session)?.elapsed(), w.session, w.name))).collect();
        near.sort();
        near.truncate(2);
        // An agent that sits still hears nothing until its next call: then a new run is the better guess.
        let awake = near.first().is_some_and(|a| a.0 < Duration::from_secs(120));
        self.chrome.open_hand(id, near.into_iter().map(|(_, s, n)| (s, n)).collect(), awake);
    }

    fn hand_page(&mut self, id: u64, session: &str, text: &str) {
        let text: String = text.trim().chars().take(1500).collect();
        if text.is_empty() {
            return;
        }
        if let Some(why) = self.no_hand(id) {
            self.chrome.flash(why.into());
            return;
        }
        if !session.is_empty() && self.agent.session(session).is_none() {
            self.chrome.flash("That agent is gone; the message was not sent".into());
            return;
        }
        let Some(i) = self.idx(id) else { return };
        let site = engine::origin_of(&self.tabs[i].url);
        let words = hand_words(&text, id, &site);
        if !self.agent_granted(&self.tabs[i]) {
            self.lend(i, Some(site));
        }
        journal::feature("hand_page", false);
        if session.is_empty() {
            self.drive_start_task(words);
        } else if self.agent.tell(session, agent::Say::Now, &words) {
            self.chrome.flash("Sent: it reaches the agent with its next call".into());
        }
        self.push();
    }

    fn lend(&mut self, i: usize, site: Option<String>) {
        let keep_net = self.settings.net_limit || self.watches.contains_key(&self.tabs[i].id);
        let t = &mut self.tabs[i];
        let was = t.agent_ok.is_some();
        t.agent_ok = site;
        if t.agent || was == t.agent_ok.is_some() {
            return;
        }
        if was {
            agentkit::stop(t.view.as_ref(), t.id, &self.agent_logs, keep_net);
        } else if let Some(v) = &t.view {
            agentkit::record(v, t.id, &self.agent_logs, false);
        }
    }

    fn on_agent(&mut self, call: agent::Call) {
        use agent::Op;
        self.agent_last = Instant::now();
        self.poll_own_envs();
        let wake_tab = match &call.op {
            Op::Navigate { tab, .. } | Op::Back { tab } | Op::Forward { tab } | Op::Reload { tab } | Op::NavInfo { tab }
            | Op::Eval { tab, .. } | Op::Cdp { tab, .. } | Op::Log { tab, .. } | Op::NetIdle { tab }
            | Op::Contexts { tab } | Op::CdpForSession { tab, .. } | Op::DragData { tab, .. }
            | Op::Dialogs { tab, .. } | Op::Show { tab } | Op::Handoff { tab, .. } | Op::HandoffOver { tab } | Op::Consent { tab, .. } => Some(*tab),
            _ => None,
        };
        if let Some(i) = wake_tab.and_then(|t| self.idx(t))
            && self.tabs[i].agent
            && self.tabs[i].stage_idle
        {
            self.tabs[i].stage_idle = false;
            if let Some(v) = self.tabs[i].view.as_ref() {
                let _ = v.set_visible(true);
                let _ = v.set_memory_usage_level(MemoryUsageLevel::Normal);
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        let reads = matches!(
            call.op,
            Op::Eval { .. } | Op::Cdp { .. } | Op::Log { .. } | Op::NetIdle { .. } | Op::Contexts { .. } | Op::CdpForSession { .. }
                | Op::DragData { .. } | Op::NavInfo { .. } | Op::Policy | Op::List | Op::Status | Op::Downloads | Op::Dialogs { .. }
        );
        if !reads || self.agent_seen.is_none_or(|t| t.elapsed() > Duration::from_secs(5)) {
            self.push();
        }
        self.agent_seen = Some(Instant::now());
        if self.watch.as_ref().is_some_and(|w| w.shown()) && self.active_tab().is_some_and(|t| t.agent && t.owner == call.who.session) {
            self.sync_watch();
        }
        let (reply, who) = (call.reply, call.who);
        journal::agent_session(&who.session, &who.name);
        let access = |app: &App, t: &Tab| agent_policy::access(&who.session, t.agent, &t.owner, app.agent_granted(t));
        let mine = |app: &App, tab: u64| app.idx(tab).filter(|&i| access(app, &app.tabs[i]).is_some());
        let no_tab = |tab: u64| Err(format!("no tab {tab} you may use; browser_tabs lists yours"));
        let crashed = "this tab's page crashed; browser_reload brings it back".to_string();
        match call.op {
            Op::List => {
                let list: Vec<Value> = self
                    .tabs
                    .iter()
                    .filter(|t| access(self, t).is_some())
                    .map(|t| json!({"tab": t.id, "title": t.title, "url": t.url, "front": t.id == self.active, "yours": t.agent, "crashed": t.crashed}))
                    .collect();
                let _ = reply.send(Ok(Value::Array(list)));
            }
            Op::Locks => {
                let _ = reply.send(Ok(json!(self.app_locked || self.tabs.iter().any(|t| t.locked))));
            }
            Op::Policy => {
                let tabs = self.tabs.iter().map(|t| agent_policy::TabInfo { id: t.id, agent: t.agent, owner: t.owner.clone(), granted: self.agent_granted(t) }).collect();
                let s = &self.settings;
                let paused = self.agent.session(&who.session).is_some_and(|w| w.paused);
                let _ = reply.send(Ok(agent_policy::ctx_value(tabs, s.agent_shared_profile, s.agent_upload, &s.agent_upload_dir, paused)));
            }
            Op::TestState => {
                let all: Vec<Value> = self
                    .tabs
                    .iter()
                    .map(|t| json!({"id": t.id, "agent": t.agent, "owner": t.owner_name, "granted": self.agent_granted(t), "crashed": t.crashed, "url": t.url, "asleep": t.stage_idle}))
                    .collect();
                let _ = reply.send(if cfg!(debug_assertions) { Ok(Value::Array(all)) } else { Err("no such thing".into()) });
            }
            Op::TestGrant { tab } => {
                let r = match self.idx(tab) {
                    Some(i) if cfg!(debug_assertions) => {
                        self.toggle_agent_grant(tab);
                        Ok(json!({"url": self.tabs[i].url, "granted": self.agent_granted(&self.tabs[i])}))
                    }
                    _ => Err(format!("no tab {tab}")),
                };
                let _ = reply.send(r);
            }
            Op::TestProfile { tab } => {
                let r = match (self.idx(tab), cfg!(debug_assertions)) {
                    (Some(i), true) => match self.tabs[i].view.as_ref().and_then(engine::webview_profile) {
                        Some(p) => Ok(json!({"profile": engine::profile_name(&p), "path": engine::profile_path(&p).map(|d| d.display().to_string())})),
                        None => Err("the tab has no page yet".into()),
                    },
                    _ => Err(format!("no tab {tab}")),
                };
                let _ = reply.send(r);
            }
            Op::TestPause { paused } => {
                let r = if cfg!(debug_assertions) {
                    self.agent.set_paused(&who.session, paused);
                    Ok(json!({"paused": paused}))
                } else {
                    Err("no such thing".into())
                };
                let _ = reply.send(r);
            }
            Op::TestDecline => {
                if cfg!(debug_assertions) {
                    if let Some(Handoff { reply: r, .. }) = self.handoff.take() {
                        let _ = r.send(Err("declined".into()));
                    }
                    let _ = reply.send(Ok(Value::Null));
                    self.push();
                } else {
                    let _ = reply.send(Err("no such thing".into()));
                }
            }
            Op::TestConsentApprove => {
                if cfg!(debug_assertions) {
                    if let Some((_, _, _, _, r)) = self.consent.take() {
                        let _ = r.send(Ok(Value::Null));
                    }
                    let _ = reply.send(Ok(Value::Null));
                    self.push();
                } else {
                    let _ = reply.send(Err("no such thing".into()));
                }
            }
            Op::TestConsentDecline => {
                if cfg!(debug_assertions) {
                    if let Some((_, _, _, _, r)) = self.consent.take() {
                        let _ = r.send(Err("declined".into()));
                    }
                    let _ = reply.send(Ok(Value::Null));
                    self.push();
                } else {
                    let _ = reply.send(Err("no such thing".into()));
                }
            }
            Op::TestActivate { tab } => {
                if cfg!(debug_assertions) {
                    self.activate(tab);
                    let _ = reply.send(Ok(Value::Null));
                } else {
                    let _ = reply.send(Err("no such thing".into()));
                }
            }
            Op::TestDone => {
                match self.handoff.take() {
                    Some(Handoff { reply: r, .. }) if cfg!(debug_assertions) => {
                        let _ = r.send(Ok(Value::Null));
                        let _ = reply.send(Ok(Value::Null));
                        self.push();
                    }
                    other => {
                        self.handoff = other;
                        let _ = reply.send(Err("no handoff to finish".into()));
                    }
                }
            }
            Op::Open { url, activate } => {
                let Some(url) = resolve_input(&url, &self.settings.search) else {
                    let _ = reply.send(Err("empty url".into()));
                    return;
                };
                let id = self.ctx.alloc_id();
                let mut t = Tab::new(id, url);
                t.agent = true;
                t.owner = who.session.clone();
                t.owner_name = who.name.clone();
                t.profile = who.profile.clone();
                t.downloads = who.downloads.clone();
                t.own_env = self.settings.agent_strict_isolation;
                self.tabs.push(t);
                let i = self.tabs.len() - 1;
                self.expect_nav(i);
                if activate {
                    self.activate(id);
                } else {
                    self.ensure_view(i);
                }
                let _ = reply.send(Ok(json!({"tab": id})));
            }
            Op::Pointer { tab, x, y } => {
                self.lent_touch(tab, &who);
                if let Some(zoom) = self.watched_zoom(tab)
                    && let Some(w) = &self.watch
                {
                    w.point(x, y, zoom, "type");
                }
                let _ = reply.send(Ok(Value::Null));
            }
            Op::NavInfo { tab } => {
                if let Some(i) = mine(self, tab) {
                    let v = self.tabs[i].last_nav;
                    let (ok, err, http) = v.unwrap_or((true, 0, 0));
                    let mut resp = if v.is_none() {
                        json!({"ok": Value::Null, "err": Value::Null, "http": Value::Null})
                    } else {
                        json!({"ok": ok, "err": err, "http": http})
                    };
                    let t = &self.tabs[i];
                    resp["pending"] = json!(t.nav_pending.is_some_and(|at| t.nav_started || at.elapsed() < Duration::from_millis(1500)));
                    let _ = reply.send(Ok(resp));
                } else {
                    let _ = reply.send(no_tab(tab));
                }
            }
            Op::Navigate { tab, url } => match (mine(self, tab), resolve_input(&url, &self.settings.search)) {
                (Some(i), Some(url)) => {
                    match &self.tabs[i].view {
                        Some(v) => {
                            let _ = v.load_url(&url);
                            self.tabs[i].url = url;
                            self.tabs[i].crashed = false;
                        }
                        None => {
                            self.tabs[i].url = url;
                            self.ensure_view(i);
                        }
                    }
                    self.expect_nav(i);
                    let _ = reply.send(Ok(Value::Null));
                }
                _ => {
                    let _ = reply.send(no_tab(tab));
                }
            },
            op @ (Op::Back { .. } | Op::Forward { .. } | Op::Reload { .. }) => {
                let (tab, js) = match op {
                    Op::Back { tab } => (tab, "history.back()"),
                    Op::Forward { tab } => (tab, "history.forward()"),
                    Op::Reload { tab } => (tab, "location.reload()"),
                    _ => return,
                };
                let Some(i) = mine(self, tab) else {
                    let _ = reply.send(no_tab(tab));
                    return;
                };
                self.expect_nav(i);
                if self.tabs[i].crashed {
                    let url = self.tabs[i].url.clone();
                    let sent = match (&self.tabs[i].view, js) {
                        (Some(v), "location.reload()") => v.load_url(&url).is_ok(),
                        _ => false,
                    };
                    if sent {
                        self.tabs[i].crashed = false;
                        self.push();
                    }
                    let _ = reply.send(if sent { Ok(Value::Null) } else { Err(crashed) });
                    return;
                }
                let Some(v) = &self.tabs[i].view else {
                    let _ = reply.send(no_tab(tab));
                    return;
                };
                let _ = v.evaluate_script(js);
                let _ = reply.send(Ok(Value::Null));
            }
            Op::Eval { tab, js } => {
                let Some(i) = mine(self, tab) else {
                    let _ = reply.send(no_tab(tab));
                    return;
                };
                if self.tabs[i].crashed {
                    let _ = reply.send(Err(crashed));
                    return;
                }
                if self.tabs[i].view.is_none() {
                    self.ensure_view(i);
                }
                match &self.tabs[i].view {
                    Some(v) => {
                        let r = reply.clone();
                        let ok = v.evaluate_script_with_callback(&js, move |out| {
                            let val = serde_json::from_str(&out).unwrap_or(Value::String(out));
                            let _ = r.send(Ok(val));
                        });
                        if ok.is_err() {
                            let _ = reply.send(Err("script failed to start".into()));
                        }
                    }
                    None => {
                        let _ = reply.send(Err("tab has no page".into()));
                    }
                }
            }
            Op::Cdp { tab, method, params } => {
                let Some(i) = mine(self, tab) else {
                    let _ = reply.send(no_tab(tab));
                    return;
                };
                if !self.tabs[i].agent && !agent_policy::cdp_allowed_on_person_tab(&method) {
                    let _ = reply.send(Err(format!("{method} is not allowed in the person's tab")));
                    return;
                }
                if self.tabs[i].crashed {
                    let _ = reply.send(Err(crashed));
                    return;
                }
                if self.tabs[i].view.is_none() {
                    self.ensure_view(i);
                }
                if method.starts_with("Input.") {
                    self.lent_touch(tab, &who);
                }
                if method == "Input.dispatchMouseEvent"
                    && let Some(zoom) = self.watched_zoom(tab)
                    && let Some(w) = &self.watch
                {
                    let kind = if params["type"] == "mousePressed" { "press" } else { "move" };
                    w.point(params["x"].as_f64().unwrap_or(0.0), params["y"].as_f64().unwrap_or(0.0), zoom, kind);
                }
                match &self.tabs[i].view {
                    Some(v) => agentkit::cdp(v, &method, &params, move |r| {
                        let _ = reply.send(r);
                    }),
                    None => {
                        let _ = reply.send(Err("tab has no page".into()));
                    }
                }
            }
            Op::Log { tab, network, clear } => {
                if mine(self, tab).is_none() {
                    let _ = reply.send(no_tab(tab));
                    return;
                }
                let mut logs = self.agent_logs.borrow_mut();
                let Some(log) = logs.get_mut(&tab) else {
                    let _ = reply.send(Err("this tab is not recorded: a tab the person lends is recorded from the moment they lend it".into()));
                    return;
                };
                let out = if network {
                    json!(
                        log.net
                            .iter()
                            .map(|n| json!({"id": n.id, "method": n.method, "url": n.url, "kind": n.kind, "status": n.status, "failed": n.failed, "mime": n.mime}))
                            .collect::<Vec<_>>()
                    )
                } else {
                    json!(log.console.iter().collect::<Vec<_>>())
                };
                if clear {
                    if network {
                        log.net.clear();
                    } else {
                        log.console.clear();
                    }
                }
                let _ = reply.send(Ok(out));
            }
            Op::NetIdle { tab } => {
                if mine(self, tab).is_none() {
                    let _ = reply.send(no_tab(tab));
                    return;
                }
                let left = self.agent_logs.borrow().get(&tab).map_or(Some(Duration::ZERO), |log| log.quiet_in(Duration::from_millis(250)));
                let _ = reply.send(Ok(json!(left.map(|d| d.as_micros().div_ceil(1000) as u64))));
            }
            Op::Contexts { tab } => {
                if mine(self, tab).is_none() {
                    let _ = reply.send(no_tab(tab));
                    return;
                }
                let out = self
                    .agent_logs
                    .borrow()
                    .get(&tab)
                    .map(|log| json!(log.contexts.iter().map(|(f, c)| json!({"frame": f, "context": c})).collect::<Vec<_>>()))
                    .unwrap_or_else(|| json!([]));
                let _ = reply.send(Ok(out));
            }
            Op::CdpForSession { tab, session, method, params } => {
                let Some(i) = mine(self, tab) else {
                    let _ = reply.send(no_tab(tab));
                    return;
                };
                if !self.tabs[i].agent && !agent_policy::cdp_allowed_on_person_tab(&method) {
                    let _ = reply.send(Err(format!("{method} is not allowed in the person's tab")));
                    return;
                }
                if self.tabs[i].view.is_none() {
                    self.ensure_view(i);
                }
                match &self.tabs[i].view {
                    Some(v) => agentkit::cdp_session(v, &session, &method, &params, move |r| {
                        let _ = reply.send(r);
                    }),
                    None => {
                        let _ = reply.send(Err("tab has no page".into()));
                    }
                }
            }
            Op::DragData { tab, take } => {
                if mine(self, tab).is_none() {
                    let _ = reply.send(no_tab(tab));
                    return;
                }
                let data = self.agent_logs.borrow_mut().get_mut(&tab).and_then(|log| if take { log.drag.take() } else { log.drag.clone() });
                let _ = reply.send(Ok(data.unwrap_or(Value::Null)));
            }
            Op::Dialogs { tab, accept, text } => {
                if mine(self, tab).is_none() {
                    let _ = reply.send(no_tab(tab));
                    return;
                }
                let mut logs = self.agent_logs.borrow_mut();
                let log = logs.entry(tab).or_default();
                log.accept = accept;
                log.prompt_text = text;
                let _ = reply.send(Ok(Value::Null));
            }
            Op::Show { tab } => {
                let _ = reply.send(if mine(self, tab).is_none() { no_tab(tab) } else { Ok(Value::Null) });
            }
            Op::Handoff { tab, message, auto } => {
                if mine(self, tab).is_none() {
                    let _ = reply.send(no_tab(tab));
                    return;
                }
                if self.handoff.is_some() {
                    let _ = reply.send(Err("the person is already helping another agent; try again in a minute".into()));
                    return;
                }
                self.activate(tab);
                self.handoff = Some(Handoff { tab, who: who.name.clone(), message, auto, reply });
                self.push();
            }
            Op::HandoffOver { tab } => {
                let over = mine(self, tab).is_some() && self.handoff.as_ref().is_some_and(|h| h.tab == tab);
                if over {
                    self.handoff = None;
                    self.push();
                }
                let _ = reply.send(Ok(json!(over)));
            }
            Op::Status => {
                let tabs: Vec<Value> = self
                    .tabs
                    .iter()
                    .filter(|t| access(self, t).is_some())
                    .map(|t| json!({"tab": t.id, "title": t.title, "url": t.url, "yours": t.agent, "loading": t.loading, "crashed": t.crashed}))
                    .collect();
                let handoff = self.handoff.as_ref().map(|h| {
                    if mine(self, h.tab).is_some() { json!({"tab": h.tab, "message": h.message}) } else { json!("the person is helping another agent") }
                });
                let _ = reply.send(Ok(json!({"tabs": tabs, "handoff": handoff, "downloads": self.agent_downloads(&who)})));
            }
            Op::Consent { tab, kind, message } => {
                if mine(self, tab).is_none() {
                    let _ = reply.send(no_tab(tab));
                    return;
                }
                if self.handoff.is_some() || self.consent.is_some() {
                    let _ = reply.send(Err("the person is already helping another agent; try again in a minute".into()));
                    return;
                }
                self.activate(tab);
                self.consent = Some((tab, who.name.clone(), kind, message, reply));
                self.push();
            }
            Op::Close { tab } => {
                if mine(self, tab).is_none_or(|i| !self.tabs[i].agent) {
                    let _ = reply.send(no_tab(tab));
                    return;
                }
                self.close(tab);
                let _ = reply.send(Ok(Value::Null));
            }
            Op::End => {
                self.end_agent_session(&who);
                let _ = reply.send(Ok(Value::Null));
            }
            Op::Download { url, tab } => {
                if !url.starts_with("http") {
                    let _ = reply.send(Err("only http(s) URLs".into()));
                    return;
                }
                let tab = tab.filter(|t| mine(self, *t).is_some()).unwrap_or(0);
                let page = self.idx(tab).map(|i| self.tabs[i].url.clone()).unwrap_or_default();
                if self.agent_dl.len() > 500 {
                    self.agent_dl.clear();
                }
                self.agent_dl.insert(url.clone(), who.downloads.clone());
                let _ = self.ctx.proxy.send_event(Ev::Handoff(Box::new(engine::Offer { tab, url, page, name: String::new(), orphan: false, held: None, dir: None })));
                let _ = reply.send(Ok(Value::Null));
            }
            Op::Downloads => {
                let _ = reply.send(Ok(Value::Array(self.agent_downloads(&who))));
            }
        }
    }

    /// What this agent fetched, never what the person did.
    fn agent_downloads(&self, who: &agent::Who) -> Vec<Value> {
        let dir = agent_policy::agent_downloads_dir_for(&who.downloads);
        self.downloads
            .iter()
            .filter(|d| !d.private && agent_policy::is_agent_download(&dir, &d.path, &d.url, |u| self.agent_dl.get(u) == Some(&who.downloads)))
            .map(|d| json!({"url": d.url, "path": d.path, "state": d.state, "size": d.received, "total": d.total, "note": d.note, "checksum": match self.checks.get(&d.id) {
                Some(checksum::Check::Same) => "matches the page",
                Some(checksum::Check::Other) => "does not match the page",
                Some(checksum::Check::Busy) => "checking",
                None => "the page shows none",
            }}))
            .collect()
    }

    fn keep_run(&mut self, session: &str, mut run: runs::Run) {
        let trail = self.trails.take(session);
        if trail.hush {
            run.said.clear();
        }
        if run.secs == 0 {
            run.secs = trail.secs;
        }
        run.pages = trail.pages;
        if run.task.is_empty() && run.pages.is_empty() {
            return;
        }
        runs::add(run);
        self.past.replace(None);
    }

    fn keep_drive_run(&mut self) {
        let Some(d) = &self.drive else { return };
        let said: Vec<String> = d.out.lock().unwrap_or_else(|e| e.into_inner()).iter().rev().take(40).rev().cloned().collect();
        let run = runs::Run { name: d.name.clone(), task: d.task.clone(), said: said.join("\n"), secs: d.started.elapsed().as_secs().max(1), failed: d.exit != Some(0), ..Default::default() };
        let session = d.session.clone().unwrap_or_default();
        self.keep_run(&session, run);
    }

    /// Lumen closes while agents are at work.
    fn keep_open_runs(&mut self) {
        if self.drive.as_ref().is_some_and(|d| d.exit.is_none()) {
            self.keep_drive_run();
        }
        for s in self.trails.sessions() {
            let name = self.agent.session(&s).map(|w| w.name).unwrap_or_default();
            self.keep_run(&s, runs::Run { name, ..Default::default() });
        }
    }

    fn past_runs(&self) -> Rc<Vec<chrome::UiRun>> {
        if self.panel != Panel::Drive {
            self.past.replace(None);
            return Rc::default();
        }
        let when = |at: u64| {
            let (day, time) = local_day_time(at / 1000);
            format!("{day} {time}")
        };
        let list = || runs::load().into_iter().map(|run| chrome::UiRun { when: when(run.at), run }).collect();
        self.past.borrow_mut().get_or_insert_with(|| Rc::new(list())).clone()
    }

    fn end_agent_session(&mut self, who: &agent::Who) {
        self.keep_run(&who.session, runs::Run { name: who.name.clone(), ..Default::default() });
        let ids: Vec<u64> = self.tabs.iter().filter(|t| t.agent && t.owner == who.session).map(|t| t.id).collect();
        for id in ids {
            self.close(id);
        }
        if who.profile.is_empty() || who.keeps {
            return;
        }
        engine::purge_profile(&self.ctx, &who.profile, self.settings.agent_strict_isolation);
    }

    fn end_all_agent_sessions(&mut self) {
        let sessions: Vec<(String, bool, bool)> = self
            .tabs
            .iter()
            .filter(|t| t.agent && !t.profile.is_empty())
            .map(|t| {
                let keeps = self.agent.session(&t.owner).is_some_and(|w| w.keeps);
                (t.profile.clone(), t.own_env, keeps)
            })
            .collect();
        let ids: Vec<u64> = self.tabs.iter().filter(|t| t.agent).map(|t| t.id).collect();
        for id in ids {
            self.close(id);
        }
        let strict = self.settings.agent_strict_isolation;
        for (profile, own, keeps) in sessions {
            if !keeps {
                engine::purge_profile(&self.ctx, &profile, strict && own);
            }
        }
    }

    fn drive_start(&mut self) {
        let task = self.chrome.drive_task();
        self.drive_start_task(task);
    }

    fn drive_start_task(&mut self, task: String) {
        if self.drive.as_ref().is_some_and(|d| d.exit.is_none()) {
            self.chrome.flash("a Drive run is going; stop it first".into());
            self.push();
            return;
        }
        if task.trim().is_empty() {
            self.chrome.flash("type a task in the Drive panel first".into());
            self.push();
            return;
        }
        if !self.settings.agent {
            self.chrome.flash("the AI agent door is off: turn on Settings > AI agent first".into());
            self.push();
            return;
        }
        let Some((program, args)) = store::drive_command(&self.settings.drive_cmd, &task) else {
            self.chrome.flash("the Drive command in Settings needs to say where {task} goes".into());
            self.push();
            return;
        };
        self.drive_n += 1;
        let name = format!("drive-{}", self.drive_n);
        let out: Arc<Mutex<std::collections::VecDeque<String>>> = Arc::new(Mutex::new(Default::default()));
        let finished = Arc::new(AtomicBool::new(false));
        let env = |cmd: &mut std::process::Command| {
            cmd.env("LUMEN_SESSION", &name)
                .env("LUMEN_DATA", store::data_dir())
                .env("LUMEN_DOWNLOADS", store::download_dir())
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped());
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        };
        let mut cmd = std::process::Command::new(&program);
        cmd.args(&args);
        env(&mut cmd);
        let child = cmd.spawn().or_else(|_| {
            let line = self.settings.drive_cmd.replace("{task}", &store::drive_prompt(&task));
            let mut c = std::process::Command::new("cmd");
            c.arg("/C").arg(&line);
            env(&mut c);
            c.spawn()
        });
        let child = match child {
            Ok(c) => c,
            Err(e) => {
                self.chrome.flash(format!("could not start the Drive command: {e}"));
                self.push();
                return;
            }
        };
        let mut child = child;
        if let Some(pipe) = child.stdout.take() {
            let (o, f) = (out.clone(), finished.clone());
            let _ = std::thread::Builder::new().name("lumen-drive-out".into()).spawn(move || drive_pipe(pipe, o, f));
        }
        if let Some(pipe) = child.stderr.take() {
            let o = out.clone();
            let _ = std::thread::Builder::new().name("lumen-drive-err".into()).spawn(move || drive_pipe(pipe, o, Arc::new(AtomicBool::new(false))));
        }
        journal::feature("drive", false);
        journal::error("agent", "drive run started");
        self.drive = Some(Drive {
            name,
            task,
            child,
            out,
            finished,
            started: Instant::now(),
            session: None,
            paused: false,
            exit: None,
        });
        self.next_drive = Instant::now();
        self.panel = Panel::Drive;
        self.chrome.flash("Drive run started: its tabs show up in the sidebar under its name".into());
        self.push();
    }

    fn drive_stop(&mut self, why: &str) {
        let Some(d) = self.drive.as_mut() else { return };
        if d.exit.is_some() {
            self.chrome.flash("nothing is running".into());
            self.push();
            return;
        }
        let _ = d.child.kill();
        d.exit = Some(-1);
        let (name, session) = (d.name.clone(), d.session.clone());
        self.keep_drive_run();
        if self.handoff.as_ref().is_some_and(|h| self.idx(h.tab).is_some_and(|i| self.tabs[i].owner == session.clone().unwrap_or_default())) {
            if let Some(Handoff { reply: r, .. }) = self.handoff.take() {
                let _ = r.send(Err("the Drive run was stopped".into()));
            }
        }
        if let Some(sid) = session
            && let Some(who) = self.agent.end_session(&sid)
        {
            self.drive_end_session(&who);
        }
        self.chrome.flash(format!("{name} stopped: {why}"));
        self.push();
    }

    fn drive_end_session(&mut self, who: &agent::Who) {
        let own = self.tabs.iter().find(|t| t.agent && t.owner == who.session).is_some_and(|t| t.own_env);
        self.end_agent_session(who);
        if !who.profile.is_empty() {
            engine::purge_profile(&self.ctx, &who.profile, own);
        }
    }

    fn drive_pause(&mut self) {
        let Some(d) = self.drive.as_mut() else { return };
        let Some(sid) = d.session.clone() else {
            self.chrome.flash("the run has not opened a tab yet".into());
            self.push();
            return;
        };
        d.paused = true;
        self.agent.set_paused(&sid, true);
        let tab = self.tabs.iter().find(|t| t.agent && t.owner == sid).map(|t| t.id);
        let name = d.name.clone();
        if let Some(id) = tab {
            self.activate(id);
            let (tx, _rx) = std::sync::mpsc::channel();
            self.handoff = Some(Handoff {
                tab: id,
                who: name.clone(),
                message: "Paused: the tab is yours. Press Done when the run may have it back.".into(),
                auto: false,
                reply: tx,
            });
        }
        self.chrome.flash(format!("{name} paused; it may only ask for the tab back now"));
        self.push();
    }

    fn drive_poll(&mut self) {
        self.next_drive = Instant::now() + Duration::from_millis(500);
        let Some(d) = self.drive.as_mut() else { return };
        if d.session.is_none() {
            d.session = self.agent.session_by_label(&format!("cli-{}", d.name)).map(|w| w.session);
        }
        if d.exit.is_some() || !d.finished.load(Ordering::Relaxed) {
            return;
        }
        let code = d.child.try_wait().ok().flatten().and_then(|s| s.code());
        d.exit = Some(code.unwrap_or(-1));
        let (name, session) = (d.name.clone(), d.session.clone());
        self.keep_drive_run();
        let next = session.as_deref().map(|s| self.agent.take_later(s)).unwrap_or_default();
        if let Some(sid) = session
            && let Some(who) = self.agent.end_session(&sid)
        {
            self.drive_end_session(&who);
        }
        self.chrome.flash(format!("Drive run {name} finished"));
        if !next.is_empty() {
            self.drive_start_task(next.join("\n"));
        }
        self.push();
    }

    fn drive_view(&self) -> Option<chrome::DriveView> {
        if self.panel != Panel::Drive {
            return None;
        }
        let d = self.drive.as_ref()?;
        let steps = d.session.as_deref().map(|s| self.agent.steps(s)).unwrap_or_default();
        let log: Vec<String> = d.out.lock().unwrap_or_else(|e| e.into_inner()).iter().rev().take(12).rev().cloned().collect();
        Some(chrome::DriveView {
            name: d.name.clone(),
            running: d.exit.is_none(),
            paused: d.paused,
            task: d.task.clone(),
            elapsed: d.ago(),
            steps,
            log,
            exit: d.exit,
        })
    }

    fn wanted_zoom(&self, i: usize) -> u32 {
        sites::zoom_host(&self.tabs[i].url).map_or(100, |h| sites::zoom_for(&self.zooms, self.settings.default_zoom, &h))
    }

    fn put_zoom(&mut self, i: usize, pct: u32) {
        let t = &mut self.tabs[i];
        t.zoom = pct;
        let Some(v) = &t.view else { return };
        if engine::zoom_factor(v).map(sites::pct_of) != Some(pct) {
            t.zoom_set = Some(pct);
            engine::set_zoom_factor(v, sites::factor_of(pct));
        }
    }

    fn follow_zoom(&mut self, host: &str) {
        for i in 0..self.tabs.len() {
            if sites::zoom_host(&self.tabs[i].url).as_deref() == Some(host) {
                let want = self.wanted_zoom(i);
                self.put_zoom(i, want);
            }
        }
    }

    fn remember_zoom(&mut self, i: usize, pct: u32) {
        let t = &self.tabs[i];
        if self.off_record(t) {
            return;
        }
        let Some(host) = sites::zoom_host(&t.url) else { return };
        if sites::remember_zoom(&mut self.zooms, self.settings.default_zoom, &host, pct) {
            store::save_zooms(&self.zooms);
        }
        self.follow_zoom(&host);
    }

    fn upgrade(&mut self, id: u64, secure: String, plain: String) {
        let Some(i) = self.idx(id) else { return };
        let host = sites::exception_host(&plain).unwrap_or_default();
        self.tabs[i].no_https = None;
        self.tabs[i].url = secure.clone();
        if self.probed.contains(&host) {
            if let Some(v) = &self.tabs[i].view {
                let _ = v.load_url(&secure);
            }
        } else {
            self.tabs[i].loading = true;
            let proxy = self.ctx.proxy.clone();
            let target = format!("{}:443", host.trim_start_matches('['));
            std::thread::Builder::new()
                .name("lumen-https-probe".into())
                .spawn(move || {
                    let answer = sites::probe(&target, Duration::from_secs(4));
                    let _ = proxy.send_event(Ev::Probed(id, secure, plain, answer));
                })
                .ok();
        }
        self.dirty = true;
        self.push();
    }

    fn probed(&mut self, id: u64, secure: String, plain: String, answer: sites::Probe) {
        let Some(i) = self.idx(id) else { return };
        if self.tabs[i].url != secure || self.tabs[i].no_https.is_some() {
            return;
        }
        let host = sites::exception_host(&plain).unwrap_or_default();
        let t = &mut self.tabs[i];
        t.loading = false;
        match answer {
            sites::Probe::Shut => {
                t.no_https = Some(plain.clone());
                t.url = plain.clone();
                t.title = format!("{} does not use https", host);
                if let Some(v) = &t.view {
                    let _ = v.load_html(&sites::interstitial_html(&plain, self.ctx.dark.get()));
                }
                journal::feature("https_first_warning", t.private);
            }
            other => {
                if other == sites::Probe::Open {
                    self.probed.insert(host);
                }
                if let Some(v) = &t.view {
                    let _ = v.load_url(&secure);
                }
            }
        }
        self.dirty = true;
        self.push();
    }

    fn http_choice(&mut self, id: u64, choice: sites::HttpChoice) {
        use sites::HttpChoice::*;
        let Some(i) = self.idx(id) else { return };
        let Some(shown) = self.tabs[i].no_https.clone() else { return };
        let (url, always) = match choice {
            Back => {
                self.tabs[i].no_https = None;
                if self.tabs[i].back {
                    if let Some(v) = &self.tabs[i].view {
                        let _ = v.go_back();
                    }
                } else if self.tabs.len() > 1 {
                    self.close(id);
                }
                return;
            }
            Once(u) => (u, false),
            Always(u) => (u, true),
        };
        if url != shown {
            return;
        }
        let Some(host) = sites::exception_host(&url) else { return };
        if always && !self.tabs[i].agent && !self.tabs[i].private {
            let mut st = self.settings.clone();
            st.http_ok.push(host);
            self.apply_settings(st);
        } else {
            self.ctx.https.borrow_mut().passes.insert(host);
        }
        self.tabs[i].no_https = None;
        self.tabs[i].url = url.clone();
        if let Some(v) = &self.tabs[i].view {
            let _ = v.load_url(&url);
        }
        self.dirty = true;
        self.push();
    }

    fn danger(&mut self, id: u64, url: String) {
        let Some(i) = self.idx(id) else { return };
        let host = sites::host_of(&url);
        let t = &mut self.tabs[i];
        t.no_danger = Some(url.clone());
        t.url = url.clone();
        t.title = format!("{host} is a dangerous site");
        if let Some(v) = &t.view {
            let _ = v.load_html(&sites::danger_html(&url, self.ctx.dark.get()));
        }
        privacy_stats::danger(&host, privacy_stats::Who::new(id, t.private, t.agent));
        self.dirty = true;
        self.push();
    }

    fn danger_choice(&mut self, id: u64, choice: sites::DangerChoice) {
        let Some(i) = self.idx(id) else { return };
        let Some(shown) = self.tabs[i].no_danger.clone() else { return };
        match choice {
            sites::DangerChoice::Back => {
                self.tabs[i].no_danger = None;
                if self.tabs[i].back {
                    if let Some(v) = &self.tabs[i].view {
                        let _ = v.go_back();
                    }
                } else if self.tabs.len() > 1 {
                    self.close(id);
                }
            }
            sites::DangerChoice::Continue(url) => {
                if url != shown {
                    return;
                }
                if !self.tabs[i].agent && !self.tabs[i].private {
                    blocker::danger_pass(&url);
                }
                self.tabs[i].no_danger = None;
                self.tabs[i].url = url.clone();
                if let Some(v) = &self.tabs[i].view {
                    let _ = v.load_url(&url);
                }
            }
        }
        self.dirty = true;
        self.push();
    }

    fn redirect_go(&mut self, id: u64) {
        let Some(note) = self.block_notes.get(&id) else { return };
        if note.url.is_empty() {
            return;
        }
        let (url, popup) = (note.url.clone(), note.kind == chrome::NoteKind::Popup);
        let Some(i) = self.idx(id) else { return };
        if popup {
            let private = self.tabs[i].private;
            self.open_tab(Some(url), Some(i), private);
            return;
        }
        self.ctx.redirect_pass.replace(Some((id, url.clone())));
        self.tabs[i].url = url.clone();
        if let Some(v) = &self.tabs[i].view {
            let _ = v.load_url(&url);
        } else {
            self.ensure_view(i);
        }
        self.dirty = true;
        self.push();
    }

    fn push_opens(&mut self) {
        let with = |list: &[String], now: &[String]| list.iter().chain(now).cloned().collect::<Vec<_>>();
        self.ctx.popup_policy.replace(popup::Policy { block: self.settings.block_popups, trusted: with(&self.settings.popup_sites, &self.opens_now[0]) });
        self.ctx.redirect_policy.replace(popup::RedirectPolicy {
            block: self.settings.block_redirects,
            allowed: with(&self.settings.redirect_sites, &self.opens_now[1]),
        });
    }

    // A private tab and a site never remembered keep it in memory: its name goes on no disk.
    fn let_open(&mut self, tab: u64, site: &str, redirect: bool, for_now: bool) {
        let host = blocker::site_key(site);
        if host.is_empty() {
            return;
        }
        if for_now || self.idx(tab).is_some_and(|i| self.tabs[i].private) || forget::host(&host) {
            self.opens_now[redirect as usize].push(host);
            self.push_opens();
            return;
        }
        let mut s = self.settings.clone();
        let list = if redirect { &mut s.redirect_sites } else { &mut s.popup_sites };
        if !list.contains(&host) {
            list.push(host);
            self.apply_settings(s);
        }
    }

    fn shut_again(&mut self, site: &str, redirect: bool) {
        let open = |e: &String| popup::trusted_site(std::slice::from_ref(e), site);
        self.opens_now[redirect as usize].retain(|e| !open(e));
        let mut s = self.settings.clone();
        let list = if redirect { &mut s.redirect_sites } else { &mut s.popup_sites };
        list.retain(|e| !open(e));
        self.apply_settings(s);
        self.push_opens();
    }

    fn site_opens(&self) -> (bool, bool) {
        let Some(site) = self.tabs.iter().find(|t| t.id == self.active).map(|t| host_of(&t.url)) else { return (false, false) };
        let open = |list: &[String], now: &[String]| popup::trusted_site(list, &site) || popup::trusted_site(now, &site);
        (open(&self.settings.popup_sites, &self.opens_now[0]), open(&self.settings.redirect_sites, &self.opens_now[1]))
    }

    fn ask_site_cookies(&mut self) {
        let Some(t) = self.active_tab() else { return };
        let (id, url) = (t.id, t.url.clone());
        let Some(v) = t.view.as_ref() else { return };
        let proxy = self.ctx.proxy.clone();
        engine::cookie_count(v, &url, move |n| {
            let _ = proxy.send_event(Ev::SiteCookies(id, n));
        });
    }

    fn clear_site(&mut self, origin: &str) {
        if !origin.starts_with("http") {
            return;
        }
        let Some(v) = self.plain_view() else {
            self.chrome.flash("Open a page first: clearing needs one".into());
            return;
        };
        let (proxy, o) = (self.ctx.proxy.clone(), origin.to_string());
        engine::clear_site(v, origin, move |ok| {
            let _ = proxy.send_event(Ev::SiteCleared(o, ok));
        });
    }

    fn forget_site_favs(&mut self, since: Option<u64>) {
        if since.is_none() && !self.site_favs.is_empty() {
            self.site_favs.clear();
            sitefavs::save(&self.site_favs);
        }
    }

    fn on_spot(&mut self, id: u64, said: progress::Said, url: &str, pos: f64, len: f64) {
        use progress::Said;
        let Some(i) = self.idx(id) else { return };
        if self.off_record(&self.tabs[i]) || !self.settings.keep_place {
            return;
        }
        match said {
            Said::Loaded => {
                let dropped = std::mem::take(&mut self.tabs[i].dropped);
                let mine = self.tabs[i].spot.take().filter(|_| dropped);
                let to = mine.and_then(|m| progress::Progress::same_place(&m, url, len)).or_else(|| self.progress.resume(url, len));
                if let (Some(to), Some(v)) = (to, &self.tabs[i].view) {
                    let _ = v.evaluate_script(&progress::seek_js(to, len));
                }
            }
            Said::Playing | Said::Stopped => {
                self.tabs[i].spot = Some((url.to_string(), pos, len));
                let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
                let title = self.tabs[i].title.clone();
                self.progress.note(url, &title, pos, len, now);
                self.progress.save(said == Said::Stopped);
            }
            Said::Ended => {
                self.tabs[i].spot = None;
                self.progress.ended(url);
                self.progress.save(true);
            }
        }
    }

    fn start_page(&self) -> bool {
        self.panel == Panel::None && self.active_tab().is_some_and(|t| t.status() == "new")
    }

    fn spots(&self) -> Vec<progress::Spot> {
        let showing = self.start_page() && self.active_tab().is_some_and(|t| !self.off_record(t));
        if showing && self.settings.keep_place { self.progress.latest(3) } else { Vec::new() }
    }

    fn speed_dial_suggestions(&self) -> Vec<store::Shortcut> {
        if !self.start_page() || !self.settings.speed_dial || !self.settings.shortcuts.is_empty() {
            return Vec::new();
        }
        let seen: Vec<speeddial::Seen> =
            self.library.top_visits(60).into_iter().filter(|v| !v.url.is_empty()).map(|v| speeddial::Seen { url: v.url }).collect();
        speeddial::suggest(&seen, &self.settings.shortcuts, 8)
    }

    fn toggle_bookmark(&mut self) {
        let Some(t) = self.active_tab() else { return };
        if t.url.is_empty() || t.agent {
            return;
        }
        let (url, title) = (t.url.clone(), t.title.clone());
        if self.library.is_bookmarked(&url) {
            self.library.unbookmark(&url);
        } else {
            self.library.bookmark(&url, &title);
        }
        self.push();
    }

    fn enforce_ram(&mut self, now: Instant) {
        if !self.settings.ram_limit {
            return;
        }
        let used = if self.settings.show_memory {
            self.mem.map_or(0, |m| m.0)
        } else {
            self.ctx.env.borrow().as_ref().map_or(0, |e| engine::memory(e).0)
        };
        if used <= self.settings.ram_limit_mb as u64 * 1024 * 1024 {
            return;
        }
        if let Some(i) = unload_victim(&self.unloadable(), now) {
            self.discard(i);
            self.push();
        }
    }

    fn unloadable(&self) -> Vec<Unloadable> {
        self.tabs
            .iter()
            .map(|t| Unloadable {
                shown: self.on_stage(t.id),
                live: t.has_page(),
                pinned: t.pinned,
                audio: t.audio,
                call: t.held(),
                agent_busy: t.agent && !t.stage_idle,
                hidden_at: t.hidden_at,
            })
            .collect()
    }

    fn low_memory(&mut self) {
        let now = Instant::now();
        if let Some(i) = low_memory_victim(&self.unloadable(), now) {
            self.discard(i);
            self.push();
            self.low_mem_said = Some(now);
            journal::low_memory(1);
            return;
        }
        for t in self.tabs.iter().filter(|t| t.hidden_at.is_some() && t.has_page() && !t.held() && !self.on_stage(t.id)) {
            if let Some(v) = &t.view {
                let _ = v.set_memory_usage_level(MemoryUsageLevel::Low);
            }
        }
        // Windows repeats the signal every 5 s while it lasts: one line a minute is enough.
        if self.low_mem_said.is_none_or(|t| now - t >= Duration::from_secs(60)) {
            self.low_mem_said = Some(now);
            journal::low_memory(0);
        }
    }

    fn power_saving(&self) -> bool {
        self.settings.battery_saver && self.on_battery
    }

    fn sleep_times(&self) -> (Duration, Duration) {
        sleep_durations(self.settings.sleep_after_min, self.settings.discard_after_min)
    }

    fn clear_on_exit(&mut self) {
        if !self.settings.clear_on_exit {
            return;
        }
        self.library.clear_history(None);
        self.progress.clear(None);
        runs::clear(None);
        self.forget_site_favs(None);
        self.library.flush();
        if let Some(v) = self.plain_view() {
            engine::clear_data(v, None, false);
        }
        store::set_clear_history_pending(true);
    }

    fn settle_clear(&mut self) {
        if !self.clear_pending {
            return;
        }
        self.clear_pending = false;
        let Some(v) = self.plain_view() else {
            self.clear_pending = true;
            return;
        };
        store::set_clear_history_pending(self.unseen);
        engine::clear_data(v, None, false);
    }

    fn save_session(&mut self) {
        self.dirty = false;
        if std::mem::take(&mut self.site_favs_dirty) {
            sitefavs::save(&self.site_favs);
        }
        let now = Instant::now();
        for t in self.tabs.iter_mut() {
            if let Some(at) = t.idle_at {
                t.idle_ms += now.saturating_duration_since(at).as_millis() as u64;
                t.idle_at = Some(now);
            }
        }
        let LogicalSize { width, height } = self.ctx.window.inner_size().to_logical::<f64>(self.ctx.window.scale_factor());
        let maximized = self.ctx.window.is_maximized();
        let keep: Vec<&Tab> = keepable(&self.tabs, self.active);
        let saved: Vec<SavedTab> = keep
            .iter()
            .map(|t| t.saved())
            .collect();
        let active_tab_idx = keep.iter().position(|t| t.id == self.active).unwrap_or(0);
        let mut s = workspaces::to_session(
            &self.workspaces,
            self.active_workspace,
            &saved,
            active_tab_idx,
            if maximized || self.fullscreen() { 0.0 } else { width },
            if maximized || self.fullscreen() { 0.0 } else { height },
            maximized,
        );
        s.essentials = self.essentials.clone();
        s.archived = self.archived.clone();
        if let Ok(mut g) = LAST_SESSION.lock() {
            *g = Some(s.clone());
        }
        store::save_session(&s);
    }
}

#[cfg(test)]
mod tests {
    use super::{Instant, Pace, burn_left, site_said_no};
    use super::{HEAVY_AFTER, HEAVY_MEM, METADATA_PATIENCE, NEVER, sleep_durations, SleepState, SleepStep, TRIM_AFTER, Tab, Unloadable, unload_victim, low_memory_victim, away_kind, Away, classify_input, due_sleep_step, magnet_label, metadata_note, next_sleep_step_after, keepable, magnet_hold, magnet_name, opens_private, resolve_input, same_page, should_auto_resume, typed_verdict};
    use std::time::Duration;

    #[test]
    fn a_page_download_gets_a_speed() {
        let t = Instant::now();
        let mut p = Pace::default();
        assert_eq!(p.speed(t, 0), 0);
        assert_eq!(p.speed(t + Duration::from_millis(300), 900), 0, "too early to say");
        assert_eq!(p.speed(t + Duration::from_secs(2), 2000), 1000);
        assert_eq!(p.speed(t + Duration::from_secs(4), 2000), 500, "it slows down, it does not jump to 0");
    }

    #[test]
    fn a_refusal_is_not_asked_twice() {
        assert!(site_said_no("The response status is not successful. status=403"));
        assert!(site_said_no("Resource not found"));
        assert!(!site_said_no("The response status is not successful. status=503"));
        assert!(!site_said_no("aria2 stopped"));
        assert!(!site_said_no("cancelled"));
    }

    #[test]
    fn session_holds_normal_tabs_only() {
        let mut tabs = vec![Tab::new(1, "https://plain.example/".into())];
        tabs.push(Tab::new(2, String::new()));
        let mut private = Tab::new(3, "https://secret.example/login".into());
        private.private = true;
        tabs.push(private);
        let mut agent = Tab::new(4, "https://agent.example/".into());
        agent.agent = true;
        tabs.push(agent);

        let keep = keepable(&tabs, 1);
        assert_eq!(keep.iter().map(|t| t.id).collect::<Vec<_>>(), vec![1]);

        let keep = keepable(&tabs, 2);
        assert_eq!(keep.iter().map(|t| t.id).collect::<Vec<_>>(), vec![1, 2]);
    }

    #[test]
    fn a_pinned_private_tab_is_not_saved_either() {
        let mut private = Tab::new(7, "https://secret.example/".into());
        private.private = true;
        private.pinned = true;
        assert!(keepable(&[private], 7).is_empty());
    }

    #[test]
    fn magnet_name_reads_dn() {
        let m = "magnet:?xt=urn:btih:dd8255ecdc7ca55fb0bbf81323d87062db1f6d1c&dn=Big+Buck+Bunny&tr=udp%3A%2F%2Ftracker.example%3A1337";
        assert_eq!(magnet_name(m), "Big Buck Bunny");
        assert_eq!(magnet_name("magnet:?xt=urn:btih:abc"), "");
        assert_eq!(magnet_name("https://example.com/"), "");
    }

    #[test]
    fn magnet_hold_names_the_page() {
        assert_eq!(magnet_hold("https://example.com/files?x=1"), "from example.com: press Resume to start");
        assert_eq!(magnet_hold("about:blank"), "from a page: press Resume to start");
    }

    #[test]
    fn magnet_label_falls_back_to_a_short_hash() {
        let m = "magnet:?xt=urn:btih:dd8255ecdc7ca55fb0bbf81323d87062db1f6d1c&dn=Big+Buck+Bunny";
        assert_eq!(magnet_label(m, "abc123"), "Big Buck Bunny");
        let m = "magnet:?xt=urn:btih:dd8255ecdc7ca55fb0bbf81323d87062db1f6d1c&tr=udp%3A%2F%2Ftracker.example%3A1337";
        assert_eq!(magnet_label(m, "abc123"), "Torrent dd8255e");
        assert_eq!(magnet_label("magnet:?tr=udp%3A%2F%2Ftracker.example", "abc123def"), "Torrent abc123d");
    }

    #[test]
    fn the_metadata_phase_says_what_it_is_doing() {
        let soon = Duration::from_secs(30);
        let long = Duration::from_secs(METADATA_PATIENCE.as_secs() + 30);
        assert_eq!(metadata_note(true, 12, soon), "Finding peers for torrent info · 12 peers");
        assert_eq!(metadata_note(true, 0, long), "Still looking for the torrent's info · 3 min, no peers yet");
        assert_eq!(metadata_note(false, 0, long), "");
    }

    #[test]
    fn only_person_torrents_auto_resume() {
        assert!(should_auto_resume(true, "paused", true, true));
        assert!(!should_auto_resume(false, "paused", true, true));
        assert!(!should_auto_resume(true, "paused", false, true));
        assert!(!should_auto_resume(true, "paused", true, false));
        assert!(!should_auto_resume(true, "active", true, true));
    }

    #[test]
    fn resolve_input_passes_magnets_through() {
        let m = "magnet:?xt=urn:btih:abc&dn=x";
        assert_eq!(resolve_input(m, "https://duckduckgo.com/?q=%s").as_deref(), Some(m));
        assert_eq!(resolve_input("https://a.test/", "x").as_deref(), Some("https://a.test/"));
    }

    const DDG: &str = "https://duckduckgo.com/?q=%s";

    #[test]
    fn address_bar_classifies_typing() {
        let url = |s: &str| classify_input(s, DDG).unwrap();
        assert_eq!(url("youtube.music"), ("https://duckduckgo.com/?q=youtube.music".into(), false));
        assert_eq!(url("index.html").0, "https://duckduckgo.com/?q=index.html");
        assert_eq!(url("rust lang"), ("https://duckduckgo.com/?q=rust+lang".into(), false));
        assert_eq!(url("music.youtube.com"), ("https://music.youtube.com".into(), true));
        assert_eq!(url("localhost:3000"), ("http://localhost:3000".into(), true));
        assert_eq!(url("192.168.1.1"), ("http://192.168.1.1".into(), true));
        assert_eq!(url("example.co.uk"), ("https://example.co.uk".into(), true));
        assert_eq!(url("github.com/rust-lang/rust").0, "https://github.com/rust-lang/rust");
        assert_eq!(url("https://youtube.music"), ("https://youtube.music".into(), false));
        assert_eq!(classify_input("  ", DDG), None);
    }

    #[test]
    fn typed_host_falls_back_to_search_only_for_missing_names() {
        use crate::TypedVerdict::*;
        assert_eq!(typed_verdict(true, false, 13), Search);
        assert_eq!(typed_verdict(false, false, 13), Wait);
        assert_eq!(typed_verdict(true, false, 14), Wait);
        assert_eq!(typed_verdict(true, true, 0), Forget);
        assert_eq!(typed_verdict(true, false, 9), Forget);
        assert_eq!(typed_verdict(true, false, 6), Forget);
        assert!(same_page("https://a.com", "https://A.com/"));
        assert!(!same_page("https://a.com", "https://b.com/"));
    }

    #[test]
    fn new_tabs_are_private_when_the_setting_or_the_person_asks() {
        assert!(!opens_private(false, false, false));
        assert!(opens_private(true, false, false));
        assert!(opens_private(false, true, false));
        assert!(!opens_private(true, false, true));
    }

    fn st(audio: bool, trimmed: bool, suspended: bool, pinned: bool) -> SleepState {
        SleepState { audio, call: false, trimmed, suspended, pinned, heavy: false }
    }

    #[test]
    fn unload_takes_the_oldest_hidden_tab_it_may() {
        use std::time::{Duration, Instant};
        let now = Instant::now();
        let ago = |s: u64| Some(now - Duration::from_secs(s));
        let t = |hidden: u64| Unloadable { shown: false, live: true, pinned: false, audio: false, call: false, agent_busy: false, hidden_at: ago(hidden) };
        let tabs = [
            Unloadable { shown: true, hidden_at: None, ..t(0) },
            Unloadable { audio: true, ..t(900) },
            Unloadable { call: true, ..t(800) },
            Unloadable { pinned: true, ..t(700) },
            Unloadable { agent_busy: true, ..t(600) },
            Unloadable { live: false, ..t(500) },
            t(100),
            t(300),
        ];
        assert_eq!(unload_victim(&tabs, now), Some(7), "the one hidden longest that may go");
        assert_eq!(unload_victim(&tabs[..7], now), Some(6));
        assert_eq!(unload_victim(&tabs[..6], now), None, "nothing it may take");
        assert_eq!(low_memory_victim(&tabs[..6], now), Some(3), "short of memory, a hidden pin may go");
        assert_eq!(low_memory_victim(&tabs, now), Some(7), "plain tabs first");
        let active = [Unloadable { hidden_at: None, ..t(0) }];
        assert_eq!(unload_victim(&active, now), None, "the tab on screen is never picked");
    }

    #[test]
    fn away_means_behind_other_windows_or_no_input() {
        let s = Duration::from_secs;
        assert_eq!(away_kind(s(3), s(20)), Ok(Away::Behind), "typing in another app still counts as away");
        assert_eq!(away_kind(s(20), s(0)), Ok(Away::Idle));
        assert_eq!(away_kind(s(20), s(20)), Ok(Away::Behind), "behind wins: input elsewhere must not bring it back");
        assert_eq!(away_kind(s(5), s(9)), Err(s(6)), "wake when the nearer of the two reaches 15 s");
        assert_eq!(away_kind(s(0), s(0)), Err(s(15)));
    }

    #[test]
    fn a_maximized_window_takes_the_taskbar_row_back() {
        use super::without_taskbar_row;
        use windows::Win32::Foundation::RECT;
        let rc = |left, top, right, bottom| RECT { left, top, right, bottom };
        let work = rc(0, 0, 1920, 1080);
        assert_eq!(without_taskbar_row(rc(0, 0, 1920, 1079), work), work);
        assert_eq!(without_taskbar_row(rc(1, 0, 1920, 1080), work), work);
        assert_eq!(without_taskbar_row(rc(200, 100, 1500, 900), work), rc(200, 100, 1500, 900));
    }

    #[test]
    fn sleep_policy_leaves_a_call_alone() {
        use std::time::Duration;
        let (sleep, discard) = (Duration::from_secs(300), Duration::from_secs(1800));
        let call = |audio, trimmed| SleepState { call: true, ..st(audio, trimmed, false, false) };
        for idle in [TRIM_AFTER, sleep, discard, Duration::from_secs(5 * 3600)] {
            assert_eq!(due_sleep_step(&call(false, false), idle, sleep, discard), None, "silent call at {idle:?}");
            assert_eq!(due_sleep_step(&call(true, false), idle, sleep, discard), None, "talking call at {idle:?}");
        }
        assert_eq!(next_sleep_step_after(&call(false, false), sleep, discard), None);
        assert_eq!(due_sleep_step(&st(false, true, false, false), sleep, sleep, discard), Some(SleepStep::Suspend));
    }

    #[test]
    fn sleep_policy_never_freezes_or_drops_a_playing_tab() {
        use std::time::Duration;
        let (sleep, discard) = (Duration::from_secs(300), Duration::from_secs(1800));
        let hours = Duration::from_secs(5 * 3600);
        assert_eq!(due_sleep_step(&st(true, false, false, false), Duration::from_secs(1), sleep, discard), None);
        assert_eq!(due_sleep_step(&st(true, false, false, false), TRIM_AFTER, sleep, discard), Some(SleepStep::Trim));
        assert_eq!(due_sleep_step(&st(true, true, false, false), hours, sleep, discard), None);
        assert_eq!(due_sleep_step(&st(true, false, false, false), hours, sleep, discard), Some(SleepStep::Trim));
        assert_eq!(next_sleep_step_after(&st(true, true, false, false), sleep, discard), None);
        assert_eq!(next_sleep_step_after(&st(true, false, false, false), sleep, discard), Some(TRIM_AFTER));
    }

    #[test]
    fn a_self_closing_tab_counts_whole_minutes_down() {
        let now = Instant::now();
        let s = Duration::from_secs;
        assert_eq!(burn_left(now + s(900), now), Some((15, now + s(60))));
        assert_eq!(burn_left(now + s(841), now), Some((15, now + s(1))));
        assert_eq!(burn_left(now + s(840), now), Some((14, now + s(60))));
        assert_eq!(burn_left(now + s(5), now), Some((1, now + s(5))));
        assert_eq!(burn_left(now, now), None);
        assert_eq!(burn_left(now, now + s(5)), None);
    }

    #[test]
    fn sleep_policy_for_silent_tabs_is_unchanged() {
        use std::time::Duration;
        let (sleep, discard) = (Duration::from_secs(300), Duration::from_secs(1800));
        let s = |x| Duration::from_secs(x);
        assert_eq!(due_sleep_step(&st(false, false, false, false), s(10), sleep, discard), None);
        assert_eq!(due_sleep_step(&st(false, false, false, false), s(31), sleep, discard), Some(SleepStep::Trim));
        assert_eq!(due_sleep_step(&st(false, true, false, false), s(301), sleep, discard), Some(SleepStep::Suspend));
        assert_eq!(due_sleep_step(&st(false, true, true, false), s(301), sleep, discard), None);
        assert_eq!(due_sleep_step(&st(false, true, true, false), s(1801), sleep, discard), Some(SleepStep::Discard));
        assert_eq!(due_sleep_step(&st(false, true, true, true), s(99999), sleep, discard), None);
        assert_eq!(next_sleep_step_after(&st(false, true, true, true), sleep, discard), None);
        assert_eq!(next_sleep_step_after(&st(false, true, false, false), sleep, discard), Some(sleep));
        assert_eq!(next_sleep_step_after(&st(false, true, true, false), sleep, discard), Some(discard));
    }

    #[test]
    fn a_locked_tab_stays_shut_until_hello_and_across_a_restart() {
        let mut t = Tab::new(1, "https://mail.example.com/".into());
        assert!(!t.veiled());
        t.locked = true;
        assert!(t.veiled());
        t.unlocked = true;
        assert!(!t.veiled());
        let saved = t.saved();
        assert!(saved.locked);
        let back = Tab::from_saved(2, saved, 0);
        assert!(back.veiled());
    }

    #[test]
    fn never_means_never() {
        use std::time::Duration;
        let (sleep, discard) = sleep_durations(0, 0);
        assert!(sleep >= NEVER && discard >= NEVER);
        let year = Duration::from_secs(365 * 24 * 3600);
        assert_eq!(due_sleep_step(&st(false, true, false, false), year, sleep, discard), None);
        let heavy = SleepState { heavy: true, ..st(false, true, true, false) };
        assert_eq!(due_sleep_step(&heavy, year, sleep, discard), None);
        assert!(next_sleep_step_after(&heavy, sleep, discard).is_some_and(|d| d >= NEVER));
        let (sleep, discard) = sleep_durations(5, 0);
        assert_eq!(due_sleep_step(&st(false, true, false, false), Duration::from_secs(300), sleep, discard), Some(SleepStep::Suspend));
        assert_eq!(due_sleep_step(&st(false, true, true, false), year, sleep, discard), None);
        assert_eq!(sleep_durations(5, 30), (Duration::from_secs(300), Duration::from_secs(1800)));
    }

    #[test]
    fn sleep_policy_unloads_a_heavy_hidden_tab_sooner() {
        use std::time::Duration;
        let (sleep, discard) = (Duration::from_secs(600), Duration::from_secs(1800));
        let s = |x| Duration::from_secs(x);
        let heavy = |audio, trimmed, suspended, pinned| SleepState { heavy: true, ..st(audio, trimmed, suspended, pinned) };
        assert_eq!(due_sleep_step(&heavy(false, true, true, false), s(299), sleep, discard), None);
        assert_eq!(due_sleep_step(&heavy(false, true, true, false), s(300), sleep, discard), Some(SleepStep::Discard));
        assert_eq!(due_sleep_step(&st(false, true, true, false), s(300), sleep, discard), None);
        assert_eq!(due_sleep_step(&st(false, true, true, false), s(1801), sleep, discard), Some(SleepStep::Discard));
        assert_eq!(next_sleep_step_after(&heavy(false, true, true, false), sleep, discard), Some(HEAVY_AFTER));
        assert_eq!(next_sleep_step_after(&heavy(false, true, false, false), sleep, discard), Some(HEAVY_AFTER));
        assert_eq!(next_sleep_step_after(&heavy(false, true, false, false), s(60), discard), Some(s(60)));
        assert_eq!(due_sleep_step(&heavy(true, true, false, false), s(3600), sleep, discard), None);
        assert_eq!(due_sleep_step(&SleepState { call: true, ..heavy(false, true, true, false) }, s(3600), sleep, discard), None);
        assert_eq!(due_sleep_step(&heavy(false, true, true, true), s(3600), sleep, discard), None);
        let (sleep, discard) = (s(60), s(120));
        assert_eq!(due_sleep_step(&heavy(false, true, true, false), s(119), sleep, discard), None);
        assert_eq!(due_sleep_step(&heavy(false, true, true, false), s(121), sleep, discard), Some(SleepStep::Discard));
        assert_eq!(next_sleep_step_after(&heavy(false, true, true, false), sleep, discard), Some(discard));
    }

    #[test]
    fn a_heavy_tab_is_one_the_memory_sample_says_is_heavy() {
        let t = Tab::new(1, "https://feed.example/".into());
        assert!(!t.sleep_state(None).heavy, "no figure yet is not heavy");
        assert!(!t.sleep_state(Some(HEAVY_MEM)).heavy, "at the line is not over it");
        assert!(t.sleep_state(Some(HEAVY_MEM + 1)).heavy);
        let mut busy = Tab::new(2, "https://agent.example/".into());
        busy.agent = true;
        assert!(!busy.sleep_state(Some(HEAVY_MEM * 2)).heavy);
        busy.stage_idle = true;
        assert!(busy.sleep_state(Some(HEAVY_MEM * 2)).heavy);
    }
}
