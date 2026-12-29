//! Settings and Control, drawn natively.

use serde_json::{Value, json};

use super::{
    Hit, Inner, UiDl, UiState, send,
    gfx::{Align, R},
    style::{self, COL_MARGIN, COL_W, ROW_H, Look},
    theme::{Color, Style},
};
use crate::checksum::Check;
use crate::store::{CLOSE_BTNS, DATE_FORMATS, DENSITIES, LAYOUTS, MOTIONS, Settings};

#[derive(Clone, Debug, PartialEq)]
pub enum PageHit {
    Seg(&'static str, &'static str),
    FirstRunDone,
    Toggle(&'static str),
    Slider(&'static str),
    Accent,
    AccentReset,
    Color(&'static str),
    ColorClear(&'static str),
    Text(&'static str),
    Fonts(&'static str),
    FontPin(usize),
    FontClose,
    FontCard,
    ThemeSave,
    ThemeApply(usize),
    ThemeDelete(usize),
    ThemeExport,
    ThemeImport,
    ResetGroup(&'static str),
    Engine(usize),
    Nav(usize),
    Find,
    Done,
    Back,
    Unload(u64),
    Row(u64),
    LoginShow(u64),
    LoginCopy(u64),
    LoginEdit(u64),
    LoginDelete(u64),
    LoginAdd,
    LoginsOut,
    LoginAskAgain(String),
    ImportPasswords,
    BackupOut,
    BackupIn,
    SyncFolder,
    Sync(&'static str),
    UsualDownloads,
    KdbxOpen,
    KdbxLock,
    CopyAgent,
    Dl(&'static str, u64),
    DlClear,
    DlAddLink,
    DlTorrentPick,
    DlOpenFolder,
    DlSecret,
    Secret(&'static str, usize),
    DlLimit,
    DlNote,
    PermReset(usize),
    Open(String),
    Forget(String),
    Bm(u64),
    BmDel(u64),
    BmFolder(String),
    BmNewFolder,
    BmImport,
    ClearHistory,
    ClearData,
    DriveStart,
    DriveStop,
    RunOpen(u64),
    RunCopy(u64),
    RunForget(Option<u64>),
    DrivePause,
    DefaultMake,
    DefaultOff,
    SitePerm(String, String, &'static str),
    SiteReset(String),
    SiteClear(String),
    SiteZoom(String),
    SiteShow(String),
    SiteRemember(String),
    SiteHttp(String),
    SiteAdblock(String),
    PermDefault(&'static str, &'static str),
    Panels(&'static str),
    PopupSiteAdd,
    PopupSiteDel(String),
    RedirectSiteAdd,
    RedirectSiteDel(String),
    OpenTab(&'static str),
    OpenUrl(String),
    BugSend,
    BugCopy,
    BugSave,
    CrashSeen,
    SeenVersion,
    UpdateAsk,
    UpdateGet,
    UpdateHide,
    UpdateLater,
    Advanced,
    BigC,
    DoctorRun,
}

pub const PORTFOLIO: &str = "https://portfolio.mremoji47.workers.dev/";

#[derive(Clone, Copy)]
pub(super) enum Scale {
    Linear(f32, f32, f32),
    Steps(&'static [u32]),
}

struct Slide {
    key: &'static str,
    track: R,
    scale: Scale,
}

pub(super) struct FontPick {
    pub(super) key: &'static str,
    pub(super) filter: String,
    pub(super) scroll: f32,
    pub(super) max: f32,
    pub(super) shown: Vec<String>,
}

impl FontPick {
    pub(super) fn new(key: &'static str, filter: String) -> FontPick {
        FontPick { key, filter, scroll: 0.0, max: 0.0, shown: Vec::new() }
    }

    fn scroll_by(&mut self, dy: f32) {
        self.scroll = (self.scroll + dy).clamp(0.0, self.max);
    }
}

#[derive(Default)]
pub struct Page {
    pub scroll: f32,
    pub(super) which: &'static str,
    pub(super) max: f32,
    pub usage: Option<Value>,
    vals: Value,
    nav_to: Option<usize>,
    nav_at: Option<(usize, f32)>,
    slide: Option<Slide>,
    sliders: Vec<(&'static str, R, Scale)>,
    pub(super) view: R,
    pub(super) flash: Option<(String, std::time::Instant)>,
    pub(super) copied: Option<bool>,
    pub(super) bm_collapsed: std::collections::HashSet<String>,
    bm_drag: Option<BmDrag>,
    bm_rows: Vec<DropRow>,
    pub(super) font_pick: Option<FontPick>,
    pub(super) theme_name: String,
    pub(super) themes: Option<Vec<style::ThemeFile>>,
    changes: Option<(f32, Vec<ChangeBlock>)>,
    bug_lines: Option<(f32, usize, Vec<String>)>,
    back: &'static str,
    /// The run whose words and pages are shown. 0: none, unset: the newest.
    run_open: Option<u64>,
}

struct BmDrag {
    id: u64,
    y0: f32,
    moved: bool,
}

impl Page {
    pub(super) fn to_top(&mut self) {
        self.scroll = 0.0;
        self.nav_at = None;
    }

    #[cfg(debug_assertions)]
    pub(super) fn test_scroll(&mut self, px: f32) {
        self.scroll = px;
        self.max = f32::MAX;
    }
}

#[derive(Clone, Debug, PartialEq)]
struct DropRow {
    r: R,
    folder: String,
    id: u64,
}

pub(super) enum Item {
    Colors,
    Themes,
    Seg(&'static str, &'static str, &'static str, &'static [(&'static str, &'static str)]),
    Pick(&'static str, &'static str, &'static str, &'static [(&'static str, &'static str)]),
    Toggle(&'static str, &'static str, &'static str),
    Range(&'static str, &'static str, &'static str, Scale, &'static str),
    Fonts(&'static str, &'static str, &'static str),
    Text(&'static str, &'static str, &'static str),
    Wallpaper,
    DownloadDir,
    Layout,
    Reset(&'static str, &'static str),
    Engine,
    Keys,
    Button(&'static str, &'static str, &'static str, PageHit),
    KeePass,
    Sync,
    AgentSetup,
    SitePerms,
    DefaultBrowser,
    PopupSites,
    RedirectSites,
    Update,
}

const RAM: &[u32] = &[512, 768, 1024, 1536, 2048, 3072, 4096, 6144, 8192, 12288, 16384, 24576, 32768];
const NET: &[u32] = &[32, 64, 128, 256, 512, 1024, 2048, 5120, 10240, 25600, 51200, 102400];
const VIDEO_BUFFER: &[u32] = &[0, 30, 60, 100, 150, 250, 400];
const BURN_STOPS: &[u32] = &[5, 10, 15, 30, 60, 120];
const DL_SPEEDS: &[u32] = &[0, 1024, 5120, 10240];
const FREEZE_STOPS: &[u32] = &[1, 2, 3, 5, 10, 15, 20, 30, 45, 60, 90, 120, 0];
const UNLOAD_STOPS: &[u32] = &[5, 10, 15, 20, 30, 45, 60, 90, 120, 180, 240, 360, 480, 0];
const CLOCK_SIZES: &[u32] = &[0, 48, 64, 80, 96, 112, 128, 152, 176];
const DIAL_COLS: &[u32] = &[0, 3, 4, 5, 6, 7, 8];
const ENGINES: [(&str, &str); 5] = [
    ("DuckDuckGo", "https://duckduckgo.com/?q=%s"),
    ("Google", "https://www.google.com/search?q=%s"),
    ("Brave", "https://search.brave.com/search?q=%s"),
    ("Bing", "https://www.bing.com/search?q=%s"),
    ("Startpage", "https://www.startpage.com/do/search?q=%s"),
];
const KEYS: [(&str, &str); 39] = [
    ("New tab", "Ctrl+T"),
    ("New private tab", "Ctrl+Shift+N"),
    ("New private tab that closes itself", "Ctrl+Shift+E"),
    ("Reopen closed tab", "Ctrl+Shift+T"),
    ("Close tab", "Ctrl+W"),
    ("Address bar", "Ctrl+L"),
    ("Address bar, tabs, page", "F6"),
    ("From button to button", "Tab / Shift+Tab"),
    ("In a list, or on a slider", "↑ ↓ ← →"),
    ("Press it / its menu", "Enter / Shift+F10"),
    ("Next / previous tab", "Ctrl+Tab / Ctrl+Shift+Tab"),
    ("Jump to tab", "Ctrl+1…9"),
    ("Search open tabs", "Ctrl+Shift+A"),
    ("Command palette", "Ctrl+K"),
    ("Back / forward", "Alt+← / Alt+→"),
    ("Reload", "Ctrl+R"),
    ("Compact sidebar", "Ctrl+B"),
    ("Find in page", "Ctrl+F"),
    ("Print", "Ctrl+P"),
    ("Save page", "Ctrl+S"),
    ("Zoom in / out / reset", "Ctrl++ / Ctrl+- / Ctrl+0"),
    ("Zoom with the wheel", "Ctrl+wheel"),
    ("Fullscreen", "F11"),
    ("Settings", "Ctrl+,"),
    ("Control", "Shift+Esc"),
    ("Bookmark this page", "Ctrl+D"),
    ("History / bookmarks", "Ctrl+H / Ctrl+Shift+O"),
    ("Passwords / fill in your login", "Ctrl+Shift+P / Ctrl+Shift+L"),
    ("Picture of the page", "Ctrl+Shift+S"),
    ("Hand this page to an agent", "Ctrl+Shift+H"),
    ("Downloads", "Ctrl+J"),
    ("Reader view", "F9"),
    ("Read aloud in reader view", "F7"),
    ("Translate page", "F8"),
    ("Darken this site / keep its colors", "Shift+F9"),
    ("Split the stage", "Ctrl+\\"),
    ("Developer tools", "F12"),
    ("Page: switch workspace", "Ctrl+Alt+1…4"),
    ("Page: open a link in a card", "Shift+click"),
];

const ZOOM_STOPS: &[u32] = &[25, 33, 50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200, 250, 300, 400, 500];

/// What the ASCII look has of its own, and what does nothing in it: every sign in it has one size and one place.
const TYPED_ONLY: [&str; 3] = ["frames", "clock_light", "tab_marks"];
const TYPED_NOT: [&str; 8] = ["ui_font", "clock_font", "tab_row_h", "show_favicons", "density", "gap", "radius", "page_border"];
/// The same for the Sundial look: nothing in it has a round corner or a line.
const SUN_ONLY: [&str; 3] = ["light", "tall_tabs", "edges"];
const SUN_NOT: [&str; 3] = ["mono_font", "radius", "page_border"];

pub(super) fn settings_schema(style: Style) -> Vec<(&'static str, Vec<Item>)> {
    let key = |it: &Item| match it {
        Item::Seg(k, ..) | Item::Toggle(k, ..) | Item::Range(k, ..) | Item::Fonts(k, ..) => *k,
        _ => "",
    };
    let fits = |it: &Item| {
        let k = key(it);
        match style {
            Style::Ascii => !TYPED_NOT.contains(&k) && !SUN_ONLY.contains(&k),
            Style::Sundial => !SUN_NOT.contains(&k) && !TYPED_ONLY.contains(&k),
            _ => !TYPED_ONLY.contains(&k) && !SUN_ONLY.contains(&k),
        }
    };
    all_settings().into_iter().map(|(name, items)| (name, items.into_iter().filter(fits).collect())).collect()
}

fn all_settings() -> Vec<(&'static str, Vec<Item>)> {
    use Item::*;
    vec![
        ("General", vec![
            DefaultBrowser,
            Pick("language", "Language", "Lumen's own words. Pages stay as they are. The changelog, the check-up and reports are in English.", &[
                ("", "Same as Windows"),
                ("en", "English"),
                ("es", "Español"),
                ("pt", "Português (Brasil)"),
                ("id", "Bahasa Indonesia"),
            ]),
        ]),
        ("Appearance", vec![
            Colors,
            Themes,
            Seg("light", "The light", "It moves once a minute. Or it stays, high on the left.", &crate::store::LIGHTS),
            Seg("theme", "Theme", "Dark, light, what Windows is doing, or light by day and dark after six.", &[("dark", "Dark"), ("light", "Light"), ("system", "System"), ("hour", "With the hour")]),
            Seg("frames", "Frames", "ASCII types them with + and -. Lines draws them through.", &crate::store::FRAMES),
            Toggle("clock_light", "Light the clock", "The colon lights the digits. Drawn once a minute, never in between."),
            Toggle("tab_marks", "Marks for memory", "One mark before each tab, from . asleep to @ over 900 MB."),
            Toggle("tall_tabs", "Tabs stand as tall as their memory", "Off: every open tab stands the same."),
            Toggle("edges", "Draw the edges", "A line round everything you can press. On by itself with a contrast theme."),
            Seg("ui_size", "Size of Lumen", "All of Lumen, not only its text. Pages keep their own zoom.", &[("90", "90%"), ("100", "100%"), ("110", "110%"), ("125", "125%"), ("150", "150%")]),
            Toggle("dark_pages", "Darken light sites", "When Lumen is dark, Dark Reader repaints sites that have no dark mode. Shift+F9 skips a site."),
            Reset("colors", "Reset the colours"),
        ]),
        ("Fonts", vec![
            Fonts("ui_font", "Interface font", "Everything you act on: the sidebar, the pages, the settings."),
            Fonts("mono_font", "Monospace font", "The labels, the figures and the clock, in Signal and Precise. In ASCII, everything."),
            Range("font_scale", "Type size", "Every size on every screen, together.", Scale::Linear(90.0, 130.0, 5.0), "%"),
            Reset("fonts", "Reset the fonts"),
        ]),
        ("Layout", vec![
            Layout,
            Toggle("bm_bar", "Bookmarks bar", "A row of your bookmarks under the toolbar. The horizontal layout."),
            Seg("sidebar_side", "Sidebar side", "Which edge the tab sidebar sits on.", &[("left", "Left"), ("right", "Right")]),
            Range("sidebar_width", "Sidebar width", "", Scale::Linear(232.0, 400.0, 4.0), "px"),
            Toggle("compact", "Compact", "The sidebar folds to icons; the toolbar and strip tighten up. Ctrl+B toggles it."),
            Reset("layout", "Reset the layout"),
        ]),
        ("Clock and new tab", vec![
            Toggle("clock", "Clock", ""),
            Toggle("clock_24h", "24-hour clock", "Off: 12-hour with am/pm."),
            Toggle("clock_seconds", "Seconds", "A small, quiet readout beside the minutes."),
            Seg("date_format", "Date", "", &DATE_FORMATS),
            Seg("clock_font", "Clock face", "The look's own, or the interface font at the same size.", &[("display", "The look's"), ("ui", "Interface font")]),
            Range("clock_size", "Clock size", "0 follows the window's width. px", Scale::Steps(CLOCK_SIZES), "px"),
            Text("greeting", "Greeting", "A line above the clock, in your own words. Empty: none."),
            Seg("ntp_bg", "Background", "Plain, or the wallpaper image below.", &[("plain", "Plain"), ("wallpaper", "Wallpaper")]),
            Wallpaper,
            Toggle("wallpaper_blur", "Blur the wallpaper", "Drawn from a small copy, enlarged: soft, and cheap."),
            Range("wallpaper_dim", "Dim the wallpaper", "", Scale::Linear(0.0, 80.0, 5.0), "%"),
            Toggle("speed_dial", "Speed dial", "Sites you keep as tiles under the search box."),
            Range("dial_cols", "Tiles per row", "0 follows the window's width.", Scale::Steps(DIAL_COLS), ""),
            Toggle("ntp_search", "Search box", ""),
            Reset("ntp", "Reset the clock and new tab page"),
        ]),
        ("Sidebar", vec![
            Range("tab_row_h", "Tab row height", "", Scale::Linear(28.0, 48.0, 1.0), "px"),
            Toggle("show_favicons", "Site icons", "The site's favicon in a tab row. Off: the letter tile only."),
            Seg("close_btn", "Tab close button", "", &CLOSE_BTNS),
            Toggle("show_memory", "Memory readout", "The figure in the footer, above the buttons."),
            Toggle("footer_btns", "Footer buttons", "Downloads, bookmarks and settings."),
            Toggle("ws_row", "Workspace row", "The switcher at the top of the sidebar."),
            Toggle("hide_sidebar", "Hide sidebar until the mouse reaches the edge", "The page takes the whole width. The sidebar slides in over it when the mouse reaches the edge, and goes again when it leaves. The vertical and hybrid layouts."),
            Reset("sidebar", "Reset the sidebar"),
        ]),
        ("Shape", vec![
            Seg("density", "Density", "", &DENSITIES),
            Range("gap", "Page margin", "The space around the page.", Scale::Linear(0.0, 24.0, 1.0), "px"),
            Range("radius", "Page corners", "", Scale::Linear(0.0, 20.0, 1.0), "px"),
            Toggle("page_border", "Border around the page", "A hairline, so the page is not just a hole in the window."),
            Range("default_zoom", "Default zoom", "Pages open at this size unless the site has a zoom of its own. Ctrl++ and Ctrl+- still zoom the page you are on.", Scale::Steps(ZOOM_STOPS), "%"),
            Reset("shape", "Reset the shape"),
        ]),
        ("Motion", vec![
            Seg("motion", "Animations", "Reduced draws no movement; off also rests the loading spinner.", &MOTIONS),
            Range("motion_speed", "Motion speed", "How fast every animation runs, percent of the default.", Scale::Linear(50.0, 200.0, 10.0), "%"),
            Toggle("motion_system", "Follow Windows", "Obey \"Show animations in Windows\" in Accessibility: no motion when it is off."),
            Reset("motion", "Reset the motion"),
        ]),
        ("Search", vec![
            Engine,
            Toggle("remember_text", "Search history by page text", "Lumen keeps the words of pages you open, on this PC only, so the address bar finds them by what they said. Pages with a password box are skipped."),
        ]),
        ("Translation", vec![
            Pick("translate_to", "Translate pages into", "F8, or Translate page in the tab menu. The page's own language is read off the page; the model for the pair is fetched once, then it works offline.", crate::translate::TARGETS),
        ]),
        ("Performance", vec![
            Toggle("adblock", "Block ads and trackers", "Stops them before they load. Saves memory and data."),
            Toggle("cosmetic", "Hide cookie banners and ad leftovers", "Filter-list hiding rules, applied as plain CSS."),
            Toggle("keep_place", "Remember where a video stopped", "Anything over five minutes picks up there next time, and waits on the new tab page. Kept on this PC only, never for a private tab."),
            Toggle("wait_click", "Nothing plays until I click", "Video and sound wait for your first click on the page, muted video too. The sites that may start by themselves: the site's card, Autoplay, Allow."),
            Toggle("wait_embeds", "Embeds wait for my click", "A video, a post or a map from another site shows a button until you press it. Each one costs as much as a page of its own. The sites that may load them: the site's card, Embeds, Allow."),
            Toggle("float_video", "Keep watching when I leave the tab", "A video that plays with sound moves to a small window on top. Go back to its tab and it goes home."),
            Toggle("sponsorblock", "Skip sponsors on YouTube", "Fetches hashed-prefix segments and the player skips them, with a toast."),
            Toggle("userscripts", "Run my userscripts", "Your *.user.js files in the userscripts folder of Lumen's data, in your own tabs. Never private or agent tabs. A new tab picks up a change."),
            DownloadDir,
            Toggle("ask_download", "Ask where to save each file", "You pick a folder and a name before a page's file comes in. Torrents and videos go to the folder above."),
            Toggle("check_downloads", "Check downloads against their page", "A page that shows a SHA-256 or SHA-512 for its file, or links to one: Lumen compares it when the file is here. It says the file is the one the page means, not that the page is honest."),
            Toggle("accelerate_downloads", "Accelerate downloads", "aria2 splits files into up to 16 connections, resumes, and queues. Falls back to the built-in downloader when a site refuses it."),
            Toggle("keep_seeding", "Share torrents back after they finish", "Until ratio 1.0 or one hour, whichever first. Applies on next start."),
            Range("download_limit_kbps", "Download speed limit", "Caps aria2, the download engine. 0 is no limit.", Scale::Steps(DL_SPEEDS), "kbps"),
            Toggle("trim_watched", "Trim the page you are watching when you are away from the mouse and keyboard", "Measured on YouTube: 638 MB to about 400. The page comes back from disk when you touch mouse or keyboard again: a brief stutter, then as it was."),
            Seg("archive_after", "Archive tabs I have not opened for", "Tabs you have not looked at for this long close themselves into the archive, where the History page can open them again.", &crate::archive::CHOICES),
            Range("sleep_after_min", "Freeze hidden tabs after", "Frozen tabs stop running and wake instantly.", Scale::Steps(FREEZE_STOPS), "min"),
            Range("discard_after_min", "Unload hidden tabs after", "Unloaded tabs free all memory and reload when opened. A tab over 500 MB goes after 5 minutes, unless this is Never.", Scale::Steps(UNLOAD_STOPS), "min"),
            Range("video_buffer_mb", "Video buffer", "How much of a playing video each page may keep in memory. Smaller saves memory on long or high-quality video; skipping back past it loads again. Default is Chromium's own, 150 MB. Applies after restart.", Scale::Steps(VIDEO_BUFFER), "buffer"),
            Toggle("battery_saver", "Battery saver", "On battery, or with Windows' battery saver on: motion is reduced. Your freeze and unload times stay as they are. A leaf in the footer says so."),
        ]),
        ("Passwords", vec![
            Button("Your passwords", "See, copy, change and delete them, or write them all to a file. Windows Hello asks first, if it is set up.", "Open…", PageHit::Panels("passwords")),
            Toggle("save_passwords", "Offer to save passwords", "Lumen asks once you are signed in. Kept in one file on this PC, sealed by Windows for you."),
            Toggle("fill_passwords", "Offer them on sign-in pages", "A click on the login field lists what you have for that site. Nothing goes in before you pick it. Ctrl+Shift+L puts in the one used last."),
            Toggle("fill_hello", "Ask Windows Hello before filling in", "Your face, finger or PIN, every time."),
            Button("Import passwords", "From the .csv file your old browser or password manager exports. Ones you already have stay as they are.", "Choose file…", PageHit::ImportPasswords),
            KeePass,
        ]),
        ("Site permissions", vec![SitePerms]),
        ("AI agent", vec![
            Toggle("agent", "Let AI agents browse", "A local MCP server. Agents open their own tabs, marked AI, and you can stop them any time."),
            Toggle("agent_shared_profile", "Agents use my profile", "Off: agent tabs have their own cookies and logins. On: their own tabs carry your logins. Your tabs stay yours until you right-click one: Let agents use this tab."),
            Toggle("agent_strict_isolation", "Strict isolation: a browser per agent", "Each agent gets its own user-data folder and browser process: nothing shared at all. Measured: about 130 MB more memory and two more processes per agent. Off, agents still get their own profiles."),
            Toggle("agent_upload", "Let agents upload files", "Off: agents cannot put files into pages. On: only files in the Lumen agent uploads folder in your home folder (agent_upload_dir in settings.json changes it)."),
            Seg("drive_cmd", "Drive panel's command", "The agent CLI the Drive panel starts, with {task} where the task goes. Presets for the CLIs set up on this PC; any other command goes in drive_cmd in settings.json.", &[
                ("opencode run --model opencode/mimo-v2.6-flash-free \"{task}\"", "opencode"),
                ("cmdc -p \"{task}\"", "cmdc"),
                ("claude -p \"{task}\"", "claude"),
            ]),
            AgentSetup,
        ]),
        ("Privacy", vec![
            Seg("tracking", "Tracking prevention", "WebView2's own tracker blocking. Balanced blocks known trackers; Strict blocks most trackers, including ones a site loads at the top level. Applies to pages as they load.", &[("off", "Off"), ("basic", "Basic"), ("balanced", "Balanced"), ("strict", "Strict")]),
            Pick("dns", "Encrypted DNS", "Who turns site names into addresses for your pages, over https, so your network cannot read them. Downloads still ask Windows. If the server is down, pages do not open. Applies after restart.", crate::dns::CHOICES),
            Text("dns_url", "My own DNS server", "Used when the choice above is My own server. An address that starts with https://; anything else counts as Same as Windows."),
            Toggle("https_first", "Try https first", "A plain http address is tried over https first. When a site has no https at all, Lumen says so and lets you continue for this once or for good. Never happens for localhost, IP addresses or home-network names."),
            Toggle("gpc", "Tell sites not to sell or share my data", "Sends the Global Privacy Control signal (Sec-GPC: 1) and Do Not Track with every request, and tells the page itself through navigator.globalPrivacyControl. Sites that honour it must treat you as opted out."),
            Toggle("lock_app", "Lock Lumen with Windows Hello", "Lumen opens behind a lock until Windows Hello says it is you: face, finger or PIN. To lock one tab, right-click it."),
            Toggle("block_popups", "Block pop-ups", "A window a page opens on its own is stopped. A link you clicked still opens one, so does a sign-in window you asked for, and a site you trust may open as many as it likes."),
            PopupSites,
            Toggle("block_redirects", "Block redirects", "A page that sends you to another site on its own is stopped, with a way through for this once or for that site. A link you clicked, a login's own redirects and a site's first moments of loading are left alone."),
            RedirectSites,
            Button("Site settings", "What each site may do, the zoom it is read at, the data it left behind, and the http addresses you let through.", "Open…", PageHit::Panels("sites")),
            Button("Clear browsing data", "Lumen history, page text and WebView2's own browsing history and downloads. Passwords and bookmarks are never touched.", "Clear…", PageHit::ClearData),
            Toggle("clear_on_exit", "Clear history when Lumen closes", "Lumen history, the words of pages and WebView2's own browsing history go when the browser closes. Private tabs leave nothing anyway."),
            Toggle("journal", "Keep a usage journal", "Speed, memory, crashes and errors, kept on this PC only, with sites by name and never a full address. Nothing is sent anywhere unless you send a report yourself."),
            Range("burn_after_min", "Self-closing private tab", "Ctrl+Shift+E opens a private tab that closes itself after this long. Right-click it to keep it open.", Scale::Steps(BURN_STOPS), "min"),
            Toggle("private_tabs", "Open new tabs as private", "Every new tab you open leaves nothing behind: no history, no cookies that outlive it, no saved session. Agent tabs and tabs restored from your last session are not affected."),
            Button("Advanced", "What WebView2 and Microsoft may get. All off unless you say.", "Show", PageHit::Advanced),
            Toggle("webview_history", "WebView2 may keep its history", "Visited links stay coloured after a restart. Off: its copy is wiped at every start. Lumen's own history is not touched."),
            Toggle("webview_forms", "WebView2 may fill in forms", "It saves names and addresses you type and suggests them. Off: nothing is saved, and what it had is wiped."),
            Toggle("webview_smartscreen", "Microsoft SmartScreen", "Warns of bad sites and files, and sends Microsoft the addresses to check. From the next start."),
            Toggle("webview_config", "Microsoft may configure WebView2", "It asks Microsoft which features to switch on. From the next start."),
            Toggle("webview_crashes", "Send page crash reports to Microsoft", "A report can hold what was on the page. From the next start."),
        ]),
        ("Backup and sync", vec![
            Sync,
            Button("Save a backup", "One file with your settings, bookmarks, workspaces and their tabs. Plain text: no passwords, no history, no cookies in it.", "Save to…", PageHit::BackupOut),
            Button("Bring a backup back", "Its bookmarks, workspaces and tabs are added to yours. Its settings replace yours, except those that belong to this PC: folders, the lock, permissions, agents.", "Choose file…", PageHit::BackupIn),
        ]),
        ("Keys", vec![Keys]),
        ("About", vec![
            Button(concat!("Lumen ", env!("LUMEN_VERSION")), "What changed in this version and every one before it, from the changelog built into Lumen.", "What's new", PageHit::Panels("changes")),
            Update,
            Toggle("check_updates", "Look for updates once a day", "Lumen asks GitHub for the newest version number. It says nothing about you; GitHub sees your IP address, as any site does. Nothing installs until you click."),
            Button("Run a check-up", "What is wrong with this Lumen, and what to do about it: WebView2, the data folder, the filter lists, the helpers, Windows Hello, the default browser, the agent door, and the crashes. Nothing goes over the network.", "Open…", PageHit::Panels("doctor")),
            Button("Report a problem", "A plain-text report you read in full before it goes anywhere: version, Windows, your setup, recent crashes and stalls. No addresses, no page titles, nothing typed into pages.", "Make a report…", PageHit::Panels("bugreport")),
            Button("Share your numbers", "Lumen's speed, memory and crash counts from your journal, scrubbed of every address and site. You read all of it before it goes.", "Share…", PageHit::Panels("numbers")),
            Toggle("show_credit", "Show who made Lumen", "The two lines at the foot of this menu."),
        ]),
    ]
}

fn limits_schema() -> Vec<Item> {
    use Item::*;
    vec![
        Range("ram_limit_mb", "RAM limit", "Over the limit, the hidden tab looked at longest ago unloads.", Scale::Steps(RAM), "mb"),
        Range("cpu_limit_pct", "CPU limit", "Hard cap for the whole browser, share of all cores.", Scale::Linear(5.0, 100.0, 5.0), "%"),
        Range("net_limit_kbps", "Network limit", "Bandwidth cap for each tab. Downloads are not capped.", Scale::Steps(NET), "kbps"),
        Toggle("gpu_in_process", "Graphics in browser process", "About 55 MB less memory, but video is decoded on the CPU instead of the graphics card: YouTube costs about twice the CPU and drops frames. A driver crash restarts the browser. Applies after restart."),
        Toggle("share_processes", "Share processes within a site", "Far fewer processes. One heavy tab can slow its siblings. Applies after restart."),
    ]
}

fn limit_toggle(key: &str) -> Option<&'static str> {
    match key {
        "ram_limit_mb" => Some("ram_limit"),
        "cpu_limit_pct" => Some("cpu_limit"),
        "net_limit_kbps" => Some("net_limit"),
        _ => None,
    }
}

fn val<'a>(i: &'a Inner, k: &str) -> &'a Value {
    &i.page.vals[k]
}

fn get(s: &Settings, k: &str) -> Value {
    serde_json::to_value(s).ok().and_then(|v| v.get(k).cloned()).unwrap_or(Value::Null)
}

pub(super) fn set(i: &mut Inner, k: &str, v: Value) {
    let Some(st) = i.state.as_mut() else { return };
    let mut all = serde_json::to_value(&st.settings).unwrap_or(json!({}));
    if all.get(k) == Some(&v) {
        return;
    }
    all[k] = v;
    let dark = st.dark;
    if let Ok(next) = serde_json::from_value::<Settings>(all) {
        st.settings = next.clone();
        let look = Look::of(&next, dark, super::motion::system_allows());
        i.theme = look.theme;
        i.look = look;
        send(&i.proxy, json!({"t": "settings", "v": next}));
    }
    i.invalidate();
}

fn fmt_value(v: f32, unit: &str) -> String {
    match unit {
        "mb" => {
            if v >= 1024.0 { format!("{} GB", trim(v / 1024.0)) } else { format!("{} MB", v as u32) }
        }
        "kbps" => {
            if v == 0.0 {
                "No limit".to_string()
            } else if v >= 1024.0 {
                format!("{} MB/s", trim(v / 1024.0))
            } else {
                format!("{} KB/s", v as u32)
            }
        }
        "buffer" if v == 0.0 => "Default".to_string(),
        "buffer" => format!("{} MB", v as u32),
        "%" => format!("{}%", v as u32),
        "min" => match v as u32 {
            0 => "Never".to_string(),
            m if m >= 60 && m % 60 == 0 => format!("{} h", m / 60),
            m if m > 60 => format!("{} h {} min", m / 60, m % 60),
            m => format!("{m} min"),
        },
        u => format!("{} {u}", v as u32),
    }
}

fn trim(v: f32) -> String {
    if (v - v.round()).abs() < 0.05 { format!("{}", v.round() as u32) } else { format!("{v:.1}") }
}

fn unix_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u32;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era as i64 * 146097 + doe as i64 - 719468
}

fn midnight() -> u64 {
    use windows::Win32::System::SystemInformation::GetLocalTime;
    let t = unsafe { GetLocalTime() };
    let today = days_from_civil(t.wYear as i32, t.wMonth as u32, t.wDay as u32) * 86_400;
    (today - local_offset()).max(0) as u64
}

fn local_offset() -> i64 {
    use windows::Win32::System::SystemInformation::GetLocalTime;
    let t = unsafe { GetLocalTime() };
    let wall = days_from_civil(t.wYear as i32, t.wMonth as u32, t.wDay as u32) * 86_400
        + t.wHour as i64 * 3600
        + t.wMinute as i64 * 60
        + t.wSecond as i64;
    wall - unix_now() as i64
}

fn ask_range(i: &mut Inner, done: impl FnOnce(&mut Inner, Option<u64>) + 'static) {
    let now = unix_now();
    let items: Vec<(u32, String)> = [(1u32, "Last hour"), (2, "Today"), (3, "Last 7 days"), (4, "Last 4 weeks"), (5, "Everything")]
        .into_iter()
        .map(|(id, label)| (id, label.to_string()))
        .collect();
    let (x, y) = i.mouse;
    super::menu::open(i, &items, x, y, move |i, cmd| {
        let since = match cmd {
            1 => now - 3600,
            2 => midnight(),
            3 => now - 7 * 86_400,
            4 => now - 28 * 86_400,
            5 => {
                done(i, None);
                return;
            }
            _ => return,
        };
        done(i, Some(since));
    });
}

fn ratio(scale: Scale, v: f32) -> f32 {
    match scale {
        Scale::Linear(lo, hi, _) => ((v - lo) / (hi - lo)).clamp(0.0, 1.0),
        Scale::Steps(steps) => {
            let i = steps.iter().enumerate().min_by_key(|(_, s)| (**s as f32 - v).abs() as u32).map_or(0, |(i, _)| i);
            i as f32 / (steps.len() - 1) as f32
        }
    }
}

fn value_at(scale: Scale, r: f32) -> f32 {
    let r = r.clamp(0.0, 1.0);
    match scale {
        Scale::Linear(lo, hi, step) => (lo + ((hi - lo) * r / step).round() * step).clamp(lo, hi),
        Scale::Steps(steps) => steps[(r * (steps.len() - 1) as f32).round() as usize] as f32,
    }
}

pub fn draw(i: &mut Inner, st: R, s: &UiState) {
    i.page.back = s.back;
    if i.page.which != s.panel {
        i.page.which = s.panel;
        i.page.scroll = 0.0;
    }
    if s.panel == "settings" && i.page.themes.is_none() {
        i.page.themes = Some(style::saved_themes());
    }
    i.page.vals = serde_json::to_value(&s.settings).unwrap_or(Value::Null);
    let (first, said) = (i.hits.len(), i.gfx.told_so_far());
    draw_page(i, st, s);
    if i.page.scroll > i.page.max {
        i.page.scroll = i.page.max;
        i.hits.truncate(first);
        i.gfx.untell(said);
        i.gfx.round(st, i.look.page_radius, i.theme.bg);
        draw_page(i, st, s);
    }
    i.told("font", |i| draw_picker(i, st, s));
    i.page.vals = Value::Null;
}

fn draw_page(i: &mut Inner, st: R, s: &UiState) {
    i.page.sliders.clear();
    i.page.view = st;
    match s.panel {
        "settings" => draw_settings(i, st, s),
        "downloads" => draw_downloads(i, st, s),
        "history" => draw_library(i, st, s),
        "bookmarks" => draw_bookmarks(i, st, s),
        "drive" => draw_drive(i, st, s),
        "sites" => draw_sites(i, st, s),
        "passwords" => super::logins::draw_page(i, st, s),
        "report" => super::report::draw(i, st, s),
        "dashboard" => super::dashboard::draw(i, st, s),
        "changes" => draw_changes(i, st),
        "bugreport" => draw_bugreport(i, st, s),
        "doctor" => super::doctor::draw(i, st, s),
        _ => draw_control(i, st, s),
    }
}

const DRIVE_W: f32 = 880.0;
const DRIVE_RUN_W: f32 = 104.0;

pub fn drive_task_rect(st: R, s5: f32) -> R {
    let col = column(st, DRIVE_W);
    R::new(col.x + 10.0, st.y + s5 + 2.0 + 74.0, col.w - DRIVE_RUN_W - 10.0, 56.0)
}

pub(super) fn wrap_lines(i: &Inner, text: &str, f: super::gfx::Font, w: f32) -> Vec<String> {
    let mut out = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let next = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
        if !line.is_empty() && i.gfx.measure_own(&next, f) > w {
            out.push(std::mem::replace(&mut line, word.to_string()));
        } else {
            line = next;
        }
    }
    if !line.is_empty() || out.is_empty() {
        out.push(line);
    }
    out
}

fn fmt_ms(ms: u64) -> String {
    if ms < 500 { format!("{ms} ms") } else { format!("{:.1} s", ms as f64 / 1000.0) }
}

pub(super) fn stop_button(i: &mut Inner, x: f32, y: f32, label: &str, hit: PageHit) -> R {
    let th = i.theme;
    let f = i.look.body.align(Align::Center);
    let r = R::new(x, y, i.gfx.measure(label, f) + 2.0 * i.look.s4 + 18.0, 30.0);
    if i.look.ascii() {
        i.typed_button(r.right(), y + 15.0, label, hit, th.accent);
        return r;
    }
    let h = Hit::Page(hit);
    let rad = i.look.round(30.0);
    i.gfx.round(r, rad, if i.is_hover(&h) { th.hover } else { th.raise });
    i.gfx.round_stroke(r, rad, th.line, 1.0);
    i.gfx.round_stroke(R::new(r.x + i.look.s4 - 2.0, r.y + 10.0, 10.0, 10.0), 2.5, th.accent, 1.6);
    i.gfx.text(label, R::new(r.x + 18.0, r.y, r.w - 18.0, r.h), f, th.accent);
    i.hit(r, h);
    r
}

fn draw_drive(i: &mut Inner, st: R, s: &UiState) {
    let lo = i.look.clone();
    let th = i.theme;
    let col = column(st, DRIVE_W);
    i.gfx.clip(st);
    let running = s.drive.as_ref().is_some_and(|d| d.running);
    let paused = s.drive.as_ref().is_some_and(|d| d.paused);
    let sub = match &s.drive {
        Some(d) if d.running && d.paused => format!("{} paused · the tab is yours", d.name),
        Some(d) if d.running => format!("{} working · {}", d.name, d.elapsed),
        Some(d) => match d.exit {
            Some(c) if c != 0 => format!("{} finished · exit code {c}", d.name),
            _ => format!("{} finished", d.name),
        },
        None => "An agent CLI runs your task in Lumen".to_string(),
    };
    let title_y = st.y + lo.s5 + 2.0;
    let words: &[(&str, PageHit)] = match (running, paused) {
        (false, _) => &[],
        (true, true) => &[("Stop", PageHit::DriveStop)],
        (true, false) => &[("Stop", PageHit::DriveStop), ("Pause and take over", PageHit::DrivePause)],
    };
    if lo.ascii() {
        let (cw, ch) = i.cell();
        let room: f32 = words.iter().map(|(w, _)| i.choice_w(w) + cw).sum();
        i.typed_title_by(col, title_y, "Drive", &sub, room + cw);
        let mut right = i.typed_head(col).1;
        for (n, (w, hit)) in words.iter().enumerate() {
            right = i.typed_button(right, title_y + ch / 2.0, w, hit.clone(), if n == 0 { th.accent } else { th.text }) - cw;
        }
    } else {
        title_block(i, col, title_y, "Drive", &sub);
    }
    if running && !lo.ascii() {
        let f = lo.body.align(Align::Center);
        let stop_w = i.gfx.measure("Stop", f) + 2.0 * lo.s4 + 18.0;
        let x = col.right().min(st.right() - 9.0 * 8.0) - 48.0 - stop_w;
        stop_button(i, x, title_y + 22.0, "Stop", PageHit::DriveStop);
        if !paused {
            let w = i.gfx.measure("Pause and take over", f) + 2.0 * lo.s4;
            outline_button(i, x - lo.s2 - w, title_y + 22.0, "Pause and take over", PageHit::DrivePause, false);
        }
    }

    let field = drive_task_rect(st, lo.s5);
    let card = R::new(col.x, field.y, col.w, field.h);
    let focused = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetFocus() } == i.drive_edit;
    i.gfx.clear(card);
    if !i.sun_field(card, 4.0, focused) {
        i.gfx.round(card, lo.r_card, th.raise);
        i.gfx.round_stroke(card, lo.r_card, if focused { th.text.alpha(0.45) } else { th.line }, if focused { 1.5 } else { 1.0 });
    }
    let f = lo.body_strong.align(Align::Center);
    let run_w = i.gfx.measure("Run", f) + 2.0 * lo.s4;
    let run = outline_button(i, card.right() - 12.0 - run_w, card.y + (card.h - 30.0) / 2.0, "Run", PageHit::DriveStart, true);
    if running {
        i.gfx.round(run, lo.round(run.h), th.raise.alpha(0.55));
    }
    let below = R::new(st.x, card.bottom() + 2.0, st.w, (st.bottom() - card.bottom() - 2.0).max(0.0));
    i.gfx.clip(below);
    let mut y = card.bottom() + lo.s4 - i.page.scroll;

    match s.drive.as_ref().filter(|d| d.running || s.runs.is_empty()) {
        None if !s.runs.is_empty() => {}
        None => {
            let hint = "Give it a task and press Run. It browses in its own agent tabs, in a profile of its own: it never touches your tabs or your logins. Everything it downloads lands in \"Agent downloads\" under its own name.";
            y = empty_state(i, R::new(col.x, y + lo.s4, col.w, 170.0), "send", "Nothing has run yet", hint) + lo.s4;
        }
        Some(d) => {
            let gap = 14.0;
            let lw = ((col.w - gap) * 0.53).floor();
            let left = R::new(col.x, y, lw, 0.0);
            let right = R::new(col.x + lw + gap, y, col.w - lw - gap, 0.0);
            i.label(&format!("{} · {}", d.name, d.elapsed), R::new(left.x + 4.0, y, left.w, 18.0), th.faint);
            i.label("What it says", R::new(right.x + 4.0, y, right.w, 18.0), th.faint);
            y += 26.0;
            const ROW: f32 = 44.0;
            let rows = d.steps.len().max(1);
            let steps = R::new(left.x, y, left.w, rows as f32 * ROW);
            let mono = lo.mono_at(11.5, 450);
            let lines: Vec<String> = d.log.iter().flat_map(|l| wrap_lines(i, l, mono, right.w - 32.0)).collect();
            let words_h = 28.0 + 20.0 * lines.len().max(1) as f32;
            let h = steps.h.max(words_h).max(4.0 * ROW);
            let words = R::new(right.x, y, right.w, h);
            for c in [steps, words] {
                i.boxed(c);
            }
            if d.steps.is_empty() {
                i.gfx.text("No tool calls yet.", R::new(steps.x + 18.0, y, steps.w - 36.0, ROW), lo.body, th.faint);
            }
            let last = d.steps.len().saturating_sub(1);
            for (n, (what, ms)) in d.steps.iter().enumerate() {
                let r = R::new(steps.x, y + n as f32 * ROW, steps.w, ROW);
                if r.bottom() < below.y || r.y > st.bottom() {
                    continue;
                }
                if n > 0 {
                    i.gfx.line(r.x + 1.0, r.y, r.right() - 1.0, r.y, th.line, 1.0);
                }
                let now = running && n == last && ms.is_none();
                let time = match ms {
                    Some(ms) => fmt_ms(*ms),
                    None if now => "NOW".to_string(),
                    None => "—".to_string(),
                };
                let tw = i.gfx.measure(&time, mono) + 4.0;
                i.gfx.text(&format!("{:02}", n + 1), R::new(r.x + 16.0, r.y, 30.0, ROW), mono, th.faint);
                i.gfx.text_own(what, R::new(r.x + 52.0, r.y, (r.w - 52.0 - 18.0 - tw - 8.0).max(40.0), ROW), lo.body, th.text);
                i.gfx.text(&time, R::new(r.right() - 16.0 - tw, r.y, tw, ROW), mono.align(Align::Right), if now { th.accent } else { th.faint });
            }
            let mut ly = words.y + 14.0;
            if d.log.is_empty() {
                i.gfx.text("Nothing yet.", R::new(words.x + 16.0, ly, words.w - 32.0, 20.0), mono, th.faint);
            }
            for line in &lines {
                i.gfx.text_own(line, R::new(words.x + 16.0, ly, words.w - 32.0, 20.0), mono, th.dim);
                ly += 20.0;
            }
            y += h + lo.s5;
        }
    }
    if !s.runs.is_empty() {
        y = draw_runs(i, col, y, below, s) + lo.s4;
    }
    i.gfx.text(&format!("Command: {}", s.settings.drive_cmd), R::new(col.x + 4.0, y, col.w, 20.0), lo.small, th.faint);
    i.gfx.text("Safety: the task Lumen sends tells the agent to call browser_handoff before paying, sending or deleting.", R::new(col.x + 4.0, y + 20.0, col.w, 20.0), lo.small, th.faint);
    y += 44.0;
    i.gfx.unclip();
    i.gfx.unclip();
    i.page.max = (y + i.page.scroll - st.bottom() + 30.0).max(0.0);
    close_button(i, st);
}

fn draw_runs(i: &mut Inner, col: R, y: f32, view: R, s: &UiState) -> f32 {
    let lo = i.look.clone();
    let th = i.theme;
    const HEAD: f32 = 58.0;
    const LINE: f32 = 20.0;
    const PAGE: f32 = 34.0;
    let running = s.drive.as_ref().is_some_and(|d| d.running);
    let open = i.page.run_open.unwrap_or(if running { 0 } else { s.runs[0].run.at });
    let top = y;
    let mut y = group_label(i, col, y, "What agents brought back", s.runs.len());
    row_action(i, col.right(), top - 6.0, "Forget all", PageHit::RunForget(None));
    let sees = |y: f32, h: f32| y + h >= view.y && y <= view.bottom();
    for super::UiRun { when, run } in s.runs.iter() {
        let on = run.at == open;
        let words: Vec<String> = if on { run.said.lines().flat_map(|l| wrap_lines(i, l, lo.body, col.w - 40.0)).collect() } else { Vec::new() };
        let pages = if on { run.pages.as_slice() } else { &[] };
        let gap = |n: usize| if n > 0 { 12.0 } else { 0.0 };
        let h = HEAD + words.len() as f32 * LINE + gap(words.len()) + pages.len() as f32 * PAGE + gap(pages.len());
        let card = R::new(col.x, y, col.w, h);
        y += h + 8.0;
        if !sees(card.y, h) {
            continue;
        }
        i.boxed(card);
        let head = R::new(card.x, card.y, card.w, HEAD);
        let hit = Hit::Page(PageHit::RunOpen(if on { 0 } else { run.at }));
        if i.is_hover(&hit) && !on {
            i.gfx.round(head.inset(4.0, 4.0), lo.r_md, th.hover);
        }
        i.hit(head, hit);
        let mut right = card.right() - 12.0;
        if on {
            right = row_action(i, right, card.y + 15.0, "Forget", PageHit::RunForget(Some(run.at)));
            right = row_action(i, right, card.y + 15.0, "Copy", PageHit::RunCopy(run.at));
        }
        let tw = (right - 12.0 - card.x - 20.0).max(80.0);
        let title = if run.task.is_empty() { &run.name } else { &run.task };
        i.gfx.text_own(title, R::new(card.x + 20.0, card.y + 9.0, tw, 22.0), lo.body_strong, th.text);
        let mut sub = vec![when.clone()];
        if run.secs > 0 {
            sub.push(fmt_secs(run.secs));
        }
        if !run.pages.is_empty() {
            sub.push(crate::lang::t(if run.pages.len() == 1 { "1 page read" } else { "{} pages read" }).replace("{}", &run.pages.len().to_string()));
        }
        if run.failed {
            sub.push(crate::lang::t("did not finish").into_owned());
        }
        if !run.task.is_empty() {
            sub.push(run.name.clone());
        }
        i.gfx.text_own(&sub.join(" · "), R::new(card.x + 20.0, card.y + 31.0, tw, 18.0), lo.small, th.faint);
        let mut ly = head.bottom();
        for line in &words {
            if sees(ly, LINE) {
                i.gfx.text_own(line, R::new(card.x + 20.0, ly, col.w - 40.0, LINE), lo.body, th.dim);
            }
            ly += LINE;
        }
        ly += gap(words.len());
        for p in pages {
            let r = R::new(card.x, ly, card.w, PAGE);
            ly += PAGE;
            if !sees(r.y, PAGE) {
                continue;
            }
            let hit = Hit::Page(PageHit::OpenUrl(p.url.clone()));
            if i.is_hover(&hit) {
                i.gfx.round(r.inset(8.0, 1.0), lo.r_md, th.hover);
            }
            let host = super::host(&p.url);
            site_icon(i, R::new(r.x + 20.0, r.y + 9.0, 16.0, 16.0), &host);
            let hf = lo.mono_at(11.5, 450);
            let hw = (i.gfx.measure(&host, hf) + 4.0).min(240.0);
            let name = if p.title.is_empty() { &p.url } else { &p.title };
            i.gfx.text_own(name, R::new(r.x + 46.0, r.y, (r.w - 46.0 - 20.0 - hw - 12.0).max(60.0), PAGE), lo.body, th.text);
            i.gfx.text_own(&host, R::new(r.right() - 20.0 - hw, r.y, hw, PAGE), hf.align(Align::Right), th.faint);
            i.hit(r, hit);
        }
    }
    y
}

fn fmt_secs(s: u64) -> String {
    if s < 60 { format!("{s} s") } else if s < 3600 { format!("{} min", s / 60) } else { format!("{} h {:02} min", s / 3600, s % 3600 / 60) }
}

/// The words of a row. Gives its height, and where the middle of its control goes: beside the words, or under them when both do not fit.
fn row_label(i: &Inner, r: R, label: &str, hint: &str, control_w: f32) -> (f32, f32) {
    row_label_for(i, r, label, hint, (control_w, 30.0))
}

fn row_label_for(i: &Inner, r: R, label: &str, hint: &str, control: (f32, f32)) -> (f32, f32) {
    if i.look.ascii() {
        return i.typed_label(r, label, hint, control.0);
    }
    i.gfx.tell(|| super::access::Note::Name(crate::lang::t(label).into_owned(), crate::lang::t(hint).into_owned()));
    i.gfx.unsaid(|| row_words(i, r, label, hint, control))
}

/// A control too wide to stand beside its words goes under them.
fn under(i: &Inner, w: f32, control: f32) -> bool {
    w - control - i.look.s5 < w * 0.4
}

fn row_words(i: &Inner, r: R, label: &str, hint: &str, control: (f32, f32)) -> (f32, f32) {
    let th = i.theme;
    let beside = r.w - control.0 - i.look.s5;
    let cut = control.0 > 60.0 && i.gfx.measure(label, i.look.font(13.0, 500)) > beside;
    let under = control.0 > 0.0 && (cut || under(i, r.w, control.0));
    let avail = if under { r.w } else { beside };
    let h = if hint.is_empty() {
        i.gfx.text(label, R::new(r.x, r.y, avail, if under { 36.0 } else { 54.0 }), i.look.font(13.0, 500), th.text);
        if under { 36.0 } else { 54.0 }
    } else {
        i.gfx.text(label, R::new(r.x, r.y + 8.0, avail, 20.0), i.look.font(13.0, 500), th.text);
        let lines = i.gfx.lines(hint, i.look.small, avail).min(7);
        if lines == 1 {
            i.gfx.text(hint, R::new(r.x, r.y + 27.0, avail, 18.0), i.look.small, th.faint);
        } else {
            i.gfx.text_wrap(hint, R::new(r.x, r.y + 28.0, avail, 16.0 * lines as f32 + 2.0), i.look.small, th.faint);
        }
        28.0 + 16.0 * lines as f32 + 10.0
    };
    if under { (h + control.1 + 12.0, r.y + h + control.1 / 2.0) } else { (h, r.y + h / 2.0) }
}

/// Choices one after the other, in as many lines as they need. Gives where the row ends.
fn draw_chips(i: &mut Inner, r: R, y: f32, chips: &[(&str, bool, PageHit)]) -> f32 {
    if i.look.ascii() {
        return i.typed_choices(r, y, chips);
    }
    if i.look.sun.is_some() {
        let (mut x, mut y) = (r.x, y);
        for (label, on, hit) in chips {
            let w = sun_choice_w(i, label).min(r.w);
            if x > r.x && x + w > r.right() {
                x = r.x;
                y += 38.0;
            }
            i.sun_choice(R::new(x, y, w, 26.0), label, *on, Hit::Page(hit.clone()));
            x += w + SUN_GAP;
        }
        return y + 44.0;
    }
    let th = i.theme;
    let f = i.look.font(12.5, 450).align(Align::Center);
    let (mut x, mut y) = (r.x, y);
    for (label, on, hit) in chips {
        let w = i.gfx.measure(label, f) + 22.0;
        if x > r.x && x + w > r.right() {
            x = r.x;
            y += 30.0;
        }
        let chip = R::new(x, y, w, 26.0);
        let h = Hit::Page(hit.clone());
        let cr = i.look.round(26.0);
        if *on {
            i.gfx.round(chip, cr, th.pill);
        } else {
            i.gfx.round(chip, cr, if i.is_hover(&h) { th.hover } else { th.bg });
            i.gfx.round_stroke(chip, cr, th.line, 1.0);
        }
        i.gfx.text(label, chip, f, if *on { th.pill_ink } else { th.dim });
        i.hit(chip, h);
        x += w + 4.0;
    }
    y + 40.0
}

const SUN_GAP: f32 = 9.0;

/// As wide as it is when it is the chosen one, so nothing moves when it is.
fn sun_choice_w(i: &Inner, label: &str) -> f32 {
    i.gfx.measure(label, i.look.font(13.0, 600)) + 24.0
}

fn seg_width(i: &Inner, opts: &[(&str, &str)]) -> f32 {
    if i.look.sun.is_some() {
        return opts.iter().map(|(_, l)| sun_choice_w(i, l) + SUN_GAP).sum::<f32>() - SUN_GAP;
    }
    if i.look.ascii() {
        return opts.iter().map(|(_, l)| i.choice_w(l) + 2.0 * i.cell().0).sum::<f32>() - 2.0 * i.cell().0;
    }
    let f = i.look.font(13.0, 450).align(Align::Center);
    opts.iter().map(|(_, l)| i.gfx.measure(l, f) + 22.0).sum::<f32>() + 4.0
}

/// The words and the choices. Too many for one line: under the words, in as many as they need.
fn draw_seg_row(i: &mut Inner, r: R, label: &str, hint: &str, k: &'static str, opts: &'static [(&'static str, &'static str)], cur: &str) -> f32 {
    let wide = seg_width(i, opts);
    let at = R::new(r.x, r.y, r.w, 54.0);
    if wide > r.w {
        let h = row_label(i, at, label, hint, 0.0).0 - tuck(i);
        let chips: Vec<_> = opts.iter().map(|(v, l)| (*l, *v == cur, PageHit::Seg(k, v))).collect();
        return draw_chips(i, r, r.y + h, &chips) - r.y;
    }
    let (h, cy) = row_label(i, at, label, hint, wide);
    draw_seg(i, r.right(), cy, k, opts, cur);
    h
}

fn draw_seg(i: &mut Inner, right: f32, cy: f32, key: &'static str, opts: &'static [(&'static str, &'static str)], cur: &str) {
    if i.look.ascii() {
        let mut x = right - seg_width(i, opts);
        for (v, l) in opts {
            x = i.typed_choice(x, cy, l, *v == cur, PageHit::Seg(key, v)) + 2.0 * i.cell().0;
        }
        return;
    }
    if i.look.sun.is_some() {
        let mut x = right - seg_width(i, opts);
        for (v, l) in opts {
            let w = sun_choice_w(i, l);
            i.sun_choice(R::new(x, cy - 14.0, w, 28.0), l, *v == cur, Hit::Page(PageHit::Seg(key, v)));
            x += w + SUN_GAP;
        }
        return;
    }
    let th = i.theme;
    let f = i.look.font(13.0, 450).align(Align::Center);
    let widths: Vec<f32> = opts.iter().map(|(_, l)| i.gfx.measure(l, f) + 22.0).collect();
    let total: f32 = widths.iter().sum::<f32>() + 4.0;
    let pill = R::new(right - total, cy - 15.0, total, 30.0);
    let lo = i.look.clone();
    i.gfx.round(pill, lo.round(30.0), th.bg);
    i.gfx.round_stroke(pill, lo.round(30.0), th.line, 1.0);
    let mut x = pill.x + 2.0;
    for ((v, l), w) in opts.iter().zip(widths) {
        let r = R::new(x, pill.y + 2.0, w, 26.0);
        let on = *v == cur;
        let h = Hit::Page(PageHit::Seg(key, v));
        if on {
            i.gfx.round(r, lo.round(26.0), th.pill);
        } else if i.is_hover(&h) {
            i.gfx.round(r, lo.round(26.0), th.hover);
        }
        let c = if on { th.pill_ink } else if i.is_hover(&h) { th.text } else { th.faint };
        i.gfx.text(l, r, f, c);
        i.hit(r, h);
        x += w;
    }
}

/// How far choices move up in the ASCII look, to stand right under their label.
fn tuck(i: &Inner) -> f32 {
    if i.look.ascii() { 0.75 * i.cell().1 } else { 0.0 }
}

/// So many cells in the ASCII look, and this in the others.
fn cells_or(i: &Inner, cells: f32, other: f32) -> f32 {
    if i.look.ascii() { cells * i.cell().0 } else { other }
}

fn draw_toggle(i: &mut Inner, right: f32, cy: f32, key: &'static str, on: bool, enabled: bool) {
    let r = R::new(right - 38.0, cy - 11.0, 38.0, 22.0);
    let hit = enabled.then(|| Hit::Page(PageHit::Toggle(key)));
    i.switch(r, on, key, if enabled { 1.0 } else { 0.35 }, hit);
}

fn draw_slider(i: &mut Inner, right: f32, cy: f32, key: &'static str, scale: Scale, unit: &str, v: f32, dim: bool) {
    let th = i.theme;
    let wide = cells_or(i, 8.0, 64.0);
    let val = R::new(right - wide, cy - 10.0, wide, 20.0);
    i.gfx.text(&fmt_value(v, unit), val, i.look.font(12.0, 450).align(Align::Right), if dim { th.faint } else { th.dim });
    let p = ratio(scale, v);
    if i.look.ascii() {
        let track = i.typed_slider(val.x - i.cell().0, cy, p, dim);
        i.hit(R::new(track.x - 8.0, cy - 9.0, track.w + 16.0, 18.0), Hit::Page(PageHit::Slider(key)));
        i.page.sliders.push((key, track, scale));
        return;
    }
    let track = R::new(val.x - 12.0 - 160.0, cy - 2.0, 160.0, 4.0);
    if i.look.sun.is_some() {
        i.sun_slider(track, cy, p, dim);
    } else {
        i.gfx.round(track, 2.0, i.look.track());
        i.gfx.round(R::new(track.x, track.y, track.w * p, 4.0), 2.0, if dim { th.faint } else { th.text });
        i.gfx.circle(track.x + track.w * p, cy, 8.0, th.raise);
        i.gfx.ring(track.x + track.w * p, cy, 8.0, 8.0, th.text.alpha(if dim { 0.4 } else { 0.85 }), 1.5);
    }
    let grab = R::new(track.x - 8.0, cy - 12.0, track.w + 16.0, 24.0);
    i.hit(grab, Hit::Page(PageHit::Slider(key)));
    i.page.sliders.push((key, track, scale));
}

fn font_shown(key: &str) -> String {
    match key {
        "segoe" => "Segoe UI (Windows)".into(),
        "instrument" => "Instrument Sans".into(),
        "figtree" => "Figtree".into(),
        "atkinson" => "Atkinson Hyperlegible".into(),
        "fraunces" => "Fraunces".into(),
        "newsreader" => "Newsreader".into(),
        "cascadia" => "Cascadia Mono".into(),
        other => other.to_string(),
    }
}

fn font_default_key(key: &str) -> &'static str {
    match key {
        "display_font" => "instrument",
        "mono_font" => "cascadia",
        _ => "segoe",
    }
}

fn role_color(i: &Inner, k: &str, custom: &str) -> Color {
    if let Some(c) = Color::from_hex(custom) {
        return c;
    }
    let th = i.theme;
    match k {
        "bg_color" => th.bg,
        "side_color" => th.side,
        "surface_color" => th.raise,
        "text_color" => th.text,
        "wall" => super::sun::swatch(&val(i, "wall").as_str().unwrap_or_default().to_string()),
        _ => th.dim,
    }
}

fn draw_colors(i: &mut Inner, r: R, s: &UiState) -> f32 {
    let th = i.theme;
    let right = r.right();
    let mut y = r.y;
    const LOOK_HINT: &str = "Five whole looks. Each sets colours, type, corners and motion together.";
    let typed = i.look.ascii();
    if typed {
        y += draw_seg_row(i, R::new(r.x, y, r.w, 54.0), "Look", LOOK_HINT, "look", &crate::store::LOOKS, &s.settings.look);
    }
    if !typed {
        // As many in a line as there is room for. None is ever cut.
        let n = crate::store::LOOKS.len();
        let across = (((r.w + 8.0) / 100.0).floor() as usize).clamp(1, n);
        let down = n.div_ceil(across) as f32;
        let high = down * 72.0 - 12.0;
        let (h, cy) = row_label_for(i, R::new(r.x, y, r.w, 70.0), "Look", LOOK_HINT, (across as f32 * 100.0 - 8.0, high));
        let top = cy.max(y + 5.0 + high / 2.0) - high / 2.0;
        let left = if under(i, r.w, across as f32 * 100.0 - 8.0) { r.x } else { right - across as f32 * 100.0 + 8.0 };
        for (k, (key, name)) in crate::store::LOOKS.into_iter().enumerate() {
            let t = R::new(left + (k % across) as f32 * 100.0, top + (k / across) as f32 * 72.0, 92.0, 60.0);
            look_thumb(i, t, key, name, s.settings.look == key);
            i.hit(t, Hit::Page(PageHit::Seg("look", key)));
        }
        y += h.max(high + 10.0);
    }
    if i.look.sun.is_some() {
        y += draw_walls(i, R::new(r.x, y, r.w, 54.0), s);
    }
    let (h, cy) = row_label(i, R::new(r.x, y, r.w, 40.0), "Accent", "One colour, for what is live: a working agent, a running download, the clock's colon.", if typed && s.settings.accent.is_empty() { 4.0 * i.cell().0 } else { 110.0 });
    let side = if typed { 4.0 * i.cell().0 } else { 28.0 };
    let sw = R::new(right - side, cy - 14.0, side, 28.0);
    i.gfx.round(sw, i.look.r_md, th.accent);
    i.gfx.round_stroke(sw, i.look.r_md, th.line, 1.0);
    i.hit(sw, Hit::Page(PageHit::Accent));
    if !s.settings.accent.is_empty() {
        let reset = R::new(sw.x - 56.0, cy - 10.0, 48.0, 20.0);
        let hh = self_hover(i, PageHit::AccentReset);
        i.gfx.text("Clear", reset, i.look.small.align(Align::Right), if hh { th.text } else { th.faint });
        i.hit(reset, Hit::Page(PageHit::AccentReset));
    }
    y += h;
    const ROLES: [(&str, &str); 5] = [
        ("bg_color", "Background"),
        ("side_color", "Sidebar and toolbar"),
        ("surface_color", "Cards and fields"),
        ("text_color", "Text"),
        ("dim_color", "Dim text"),
    ];
    // In the Sundial look all of these come out of the wall.
    let roles: &[(&str, &str)] = if i.look.sun.is_some() { &[] } else { &ROLES };
    for &(k, label) in roles {
        let custom = val(i, k).as_str().unwrap_or("").to_string();
        let hint = if custom.is_empty() { "The palette's own".to_string() } else { custom.clone() };
        let (h, cy) = row_label(i, R::new(r.x, y, r.w, 40.0), label, &hint, if typed && custom.is_empty() { side } else { 120.0 });
        let chip = R::new(right - side, cy - 14.0, side, 28.0);
        let c = role_color(i, k, &custom);
        let hh = self_hover(i, PageHit::Color(k));
        i.gfx.round(chip, i.look.r_md, c);
        i.gfx.round_stroke(chip, i.look.r_md, if hh { th.accent } else { th.line }, 1.0);
        i.hit(chip, Hit::Page(PageHit::Color(k)));
        if !custom.is_empty() {
            let clear = R::new(chip.x - 56.0, cy - 10.0, 48.0, 20.0);
            let ch = self_hover(i, PageHit::ColorClear(k));
            i.gfx.text("Clear", clear, i.look.small.align(Align::Right), if ch { th.text } else { th.faint });
            i.hit(clear, Hit::Page(PageHit::ColorClear(k)));
        }
        y += h;
    }
    y - r.y
}

fn draw_walls(i: &mut Inner, r: R, s: &UiState) -> f32 {
    const W: f32 = 68.0;
    let step = W + 12.0;
    let own = s.settings.wall.starts_with('#');
    let n = crate::store::WALLS.len() + 1;
    let across = (((r.w + 12.0) / step).floor() as usize).clamp(1, n);
    let high = n.div_ceil(across) as f32 * 46.0 - 12.0;
    let (h, cy) = row_label_for(i, r, "Wall", "One colour for the wall. The rest is worked out from it.", (across as f32 * step - 12.0, high));
    let left = if under(i, r.w, across as f32 * step - 12.0) { r.x } else { r.right() - across as f32 * step + 12.0 };
    let at = |k: usize| R::new(left + (k % across) as f32 * step, cy - high / 2.0 + (k / across) as f32 * 46.0, W, 34.0);
    for (k, (key, name)) in crate::store::WALLS.into_iter().enumerate() {
        i.sun_wall(at(k), name, Some(key), s.settings.wall == key, Hit::Page(PageHit::Seg("wall", key)));
    }
    i.sun_wall(at(n - 1), "Your own", own.then_some(s.settings.wall.as_str()), own, Hit::Page(PageHit::Color("wall")));
    h.max(high + 14.0)
}

fn typed_thumb(i: &mut Inner, t: R, name: &str, on: bool) {
    let th = i.theme;
    let hx = |h: &str| super::theme::Color::from_hex(h).unwrap_or(th.text);
    let (ink, dim, hot) = (hx("#dbe2da"), hx("#6d7a73"), hx("#ff5b45"));
    const BIG: [(&str, u8); 9] = [
        ("", 0),
        ("### ###   ### ###", 1),
        ("# # # # # # #   #", 1),
        ("# # ###   ### ###", 1),
        ("# # # # # #     #", 1),
        ("### ###   ### ###", 1),
        ("", 0),
        ("= lumen      88M", 0),
        ("# video     640M", 2),
    ];
    const SMALL: [(&str, u8); 3] = [("# 08:23", 2), ("= lumen", 1), (". asleep", 0)];
    let big = t.h > 90.0;
    i.gfx.round(t, 12.0, hx("#0e1312"));
    let f = super::gfx::Font { face: super::gfx::Face::Mono, ..super::gfx::Font::ui(if big { 11.0 } else { 7.5 }, 600) };
    let rows: &[(&str, u8)] = if big { &BIG } else { &SMALL };
    let (above, step) = if big { (10.0, (t.h - 20.0) / rows.len() as f32) } else { (7.0, 9.0) };
    for (k, (line, c)) in rows.iter().enumerate() {
        let c = [dim, ink, hot][*c as usize];
        let r = R::new(t.x + if big { 14.0 } else { 8.0 }, t.y + above + k as f32 * step, t.w - 16.0, step);
        i.gfx.text_own(line, r, f, c);
        if big && (k == 2 || k == 4) {
            i.gfx.text_own("        #", r, f, hot);
        }
    }
    i.gfx.text(name, R::new(t.x + 8.0, t.bottom() - 19.0, t.w - 12.0, 16.0), i.look.font(10.5, 600), ink);
    let (r, rad, c, w) = if on { (t.inset(-3.0, -3.0), 15.0, th.text, 2.0) } else { (t, 12.0, th.line, 1.0) };
    i.gfx.round_stroke(r, rad, c, w);
}

/// A small picture of a look, in its own colours whatever look Lumen has on.
pub(super) fn look_thumb(i: &mut Inner, t: R, key: &str, name: &str, on: bool) {
    let (relief, cells) = (i.gfx.relief.take(), i.gfx.ascii.take());
    draw_thumb(i, t, key, name, on);
    (i.gfx.relief, i.gfx.ascii) = (relief, cells);
}

fn draw_thumb(i: &mut Inner, t: R, key: &str, name: &str, on: bool) {
    let th = i.theme;
    let hx = |h: &str| super::theme::Color::from_hex(h).unwrap_or(th.text);
    let (bg, bar, card, ink) = match key {
        "glass" => (hx("#211a3a"), super::theme::Color(1.0, 1.0, 1.0, 0.16), super::theme::Color(1.0, 1.0, 1.0, 0.10), hx("#ffffff")),
        "precise" => (hx("#0b0b0d"), hx("#26262d"), hx("#1b1b21"), hx("#ececef")),
        "ascii" => return typed_thumb(i, t, name, on),
        "sundial" => return i.sun_thumb(t, name, on),
        _ => (hx("#f1efe9"), hx("#141414"), hx("#ffffff"), hx("#141414")),
    };
    i.gfx.round(t, 12.0, bg);
    if key == "glass" {
        i.gfx.bloom_in(Some((t, 12.0)), t.x + t.w * 0.12, t.y, t.w * 0.7, hx("#5a43e6").alpha(0.9));
        i.gfx.bloom_in(Some((t, 12.0)), t.right(), t.bottom(), t.w * 0.6, hx("#d2457e").alpha(0.8));
    }
    let k = (t.w / 92.0).max(1.0);
    let pad = 8.0 * k;
    let mut y = t.y + pad;
    if t.h > 100.0 {
        let size = 34.0 * k.min(1.6);
        let (face, colon) = match key {
            "glass" => (i.look.font(size, 300), ink.alpha(0.55)),
            "precise" => (super::gfx::Font { face: super::gfx::Face::Mono, ..i.look.font(size * 0.8, 600) }, hx("#8b7bff")),
            _ => (super::gfx::Font { face: super::gfx::Face::Mono, ..i.look.font(size, 700) }, hx("#e8322b")),
        };
        let (hh, mm) = ("08", "23");
        // The figures are as wide as their face says. They never leave the picture.
        let wide = 2.0 * i.gfx.measure_own(hh, face) + i.gfx.measure_own(":", face);
        let face = super::gfx::Font { size10: (face.size10 as f32 * ((t.w - 2.0 * pad) / wide).min(1.0)) as _, ..face };
        let wh = i.gfx.measure(hh, face);
        let wc = i.gfx.measure(":", face);
        let row = R::new(t.x + pad, y, t.w, size * 1.15);
        i.gfx.text(hh, row, face, ink);
        i.gfx.text(":", R::new(row.x + wh, row.y, wc + 4.0, row.h), face, colon);
        i.gfx.text(mm, R::new(row.x + wh + wc, row.y, t.w, row.h), face, ink);
        y += size * 1.25;
    }
    let bar_h = if t.h > 100.0 { 18.0 } else { 9.0 };
    i.gfx.round(R::new(t.x + pad, y, t.w - 2.0 * pad, bar_h), bar_h / 2.0, bar);
    y += bar_h + 5.0 * k;
    let cw = (t.w - 2.0 * pad) / 3.0;
    let ch = if t.h > 100.0 { 34.0 } else { 13.0 };
    for n in 0..3 {
        i.gfx.round(R::new(t.x + pad + n as f32 * cw, y, cw - 4.0, ch), 4.0 * k.min(2.0), card);
    }
    if key == "precise" {
        i.gfx.round_stroke(t, 12.0, hx("#8b7bff").alpha(0.8), 1.0);
    }
    i.gfx.text(name, R::new(t.x + 8.0, t.bottom() - 19.0, t.w - 12.0, 16.0), i.look.font(10.5, 600), ink);
    if on {
        i.gfx.round_stroke(t.inset(-3.0, -3.0), 15.0, th.text, 2.0);
    } else {
        i.gfx.round_stroke(t, 12.0, th.line, 1.0);
    }
}

pub fn draw_first_run(i: &mut Inner, st: R, s: &UiState) {
    let th = i.theme;
    let lo = i.look.clone();
    if lo.sun.is_none() && !lo.ascii() {
        i.gfx.fill(st, th.bg);
    }
    let a = i.motion.enter(super::motion::Id::Named("firstrun"), super::motion::Prop::Opacity, 0.0, 1.0, 260, super::motion::Ease::OutCubic);
    let w = (st.w - 96.0).clamp(300.0, 980.0);
    let x0 = st.x + (st.w - w) / 2.0;
    let n = crate::store::LOOKS.len();
    let across = if w >= 860.0 { n } else if w >= 540.0 { 3 } else { 2 };
    let down = n.div_ceil(across) as f32;
    let card_w = (w - (across - 1) as f32 * 18.0) / across as f32;
    let blurb = ["Paper and ink, one red signal. Light and dark.", "Frosted, soft, over a colour wallpaper.", "Sharp and dense, one violet accent.", "Typed, characters only. Light and dark.", "One wall, one light. Shadows tell the time."];
    let bf = lo.font(12.0, 400);
    let line = if lo.ascii() { i.cell().1 } else { (bf.size10 as f32 / 10.0 * 1.34).max(16.0) };
    let lines = blurb.iter().map(|b| i.gfx.lines(b, bf, card_w - 28.0)).max().unwrap_or(2).max(2) as f32;
    // Under the picture: the name, the words, and room.
    let words = 52.0 + lines * line;
    let card_h = if down > 1.0 { ((st.h - 196.0) / down - 18.0).clamp(words + 66.0, words + 110.0) } else { words + 166.0 };
    let top = (st.y + (st.h - (120.0 + down * (card_h + 18.0) + 62.0)) / 2.0).max(st.y + 8.0);
    i.gfx.text("Pick a look", R::new(x0, top, w, 44.0), lo.font(34.0, 700).align(Align::Center), th.text.alpha(a));
    i.gfx.text(
        "Each one is a whole Lumen: colours, type, corners and motion. Change it any time in Settings.",
        R::new(x0, top + 50.0, w, 20.0),
        lo.font(13.0, 400).align(Align::Center),
        th.faint.alpha(a),
    );
    for (n, (key, name)) in crate::store::LOOKS.iter().enumerate() {
        // The last line, when it is short, stands in the middle.
        let left = crate::store::LOOKS.len() - n / across * across;
        let shift = (across - left.min(across)) as f32 * (card_w + 18.0) / 2.0;
        let r = R::new(x0 + shift + (n % across) as f32 * (card_w + 18.0), top + 100.0 + (n / across) as f32 * (card_h + 18.0), card_w, card_h);
        let on = s.settings.look == *key;
        let h = Hit::Page(PageHit::Seg("look", key));
        let hov = i.is_hover(&h);
        i.gfx.round(r, lo.r_card, th.raise.alpha(a));
        i.gfx.round_stroke(r, lo.r_card, if on { th.text } else if hov { th.text.alpha(0.4) } else { th.line }, if on { 2.0 } else { 1.0 });
        look_thumb(i, R::new(r.x + 10.0, r.y + 10.0, r.w - 20.0, card_h - words - 4.0), key, "", false);
        i.gfx.text(name, R::new(r.x + 16.0, r.y + card_h - words + 14.0, r.w - 32.0, 22.0), lo.font(15.0, 700), th.text.alpha(a));
        i.gfx.text_wrap(blurb[n], R::new(r.x + 16.0, r.y + card_h - words + 38.0, r.w - 28.0, lines * line + 4.0), bf, th.faint.alpha(a));
        i.hit(r, h);
    }
    let name = crate::store::LOOKS.iter().find(|(k, _)| *k == s.settings.look).map_or("Signal", |(_, n)| n);
    let label = format!("Start with {name}");
    let f = lo.body_strong.align(Align::Center);
    let bw = i.gfx.measure(&label, f) + 2.0 * lo.s5;
    let note = "Lumen follows Windows' light or dark setting";
    let nf = lo.font(12.0, 400);
    let nw = i.gfx.measure(note, nf) + 14.0;
    let by = top + 100.0 + down * (card_h + 18.0) + 12.0;
    let bx = st.x + (st.w - (nw + bw)) / 2.0 + nw;
    i.gfx.text(note, R::new(bx - nw, by, nw - 12.0, 34.0), nf.align(Align::Right), th.faint.alpha(a));
    let b = R::new(bx, by, bw, 34.0);
    let h = Hit::Page(PageHit::FirstRunDone);
    i.gfx.round(b, lo.round(34.0), if i.is_hover(&h) { th.pill } else { th.pill.alpha(0.92) });
    i.gfx.text(&label, b, f, th.pill_ink);
    i.hit(b, h);
}

pub(super) fn site_icon(i: &mut Inner, r: R, host: &str) {
    let th = i.theme;
    let key = super::site_key(host);
    let png = i.fav_png(host, false);
    match png.and_then(|p| i.gfx.bitmap(key, &p)) {
        Some(b) => i.gfx.draw_bitmap(&b, r, 1.0),
        None => {
            if !i.look.ascii() && i.look.sun.is_none() {
                i.gfx.round(r, 5.0, th.hover);
            }
            let letter = host.trim_start_matches("www.").chars().next().unwrap_or('·').to_uppercase().to_string();
            let (part, ink) = if i.look.sun.is_some() { (0.74, th.text) } else { (0.55, th.dim) };
            i.gfx.text(&letter, r, i.look.font(r.h * part, 700).align(Align::Center), ink);
        }
    }
}

fn self_hover(i: &Inner, h: PageHit) -> bool {
    i.is_hover(&Hit::Page(h))
}

fn draw_themes(i: &mut Inner, r: R, s: &UiState) -> f32 {
    let _ = s;
    let th = i.theme;
    let right = r.right();
    let mut y = r.y + 12.0;
    i.gfx.text("Saved themes", R::new(r.x, y - 2.0, r.w, 30.0), i.look.body_strong, th.text);
    let save_w = i.gfx.measure("Save this look…", i.look.body_strong.align(Align::Center)) + 2.0 * i.look.s4;
    let export_w = i.gfx.measure("Export…", i.look.body.align(Align::Center)) + 2.0 * i.look.s4;
    let import_w = i.gfx.measure("Import…", i.look.body.align(Align::Center)) + 2.0 * i.look.s4;
    let title_w = i.gfx.measure("Saved themes", i.look.body_strong) + i.look.s4;
    if title_w + import_w + export_w + save_w + 2.0 * i.look.s2 > r.w {
        y += 32.0;
        let mut x = r.x;
        for (w, label, hit, strong) in [(save_w, "Save this look…", PageHit::ThemeSave, true), (export_w, "Export…", PageHit::ThemeExport, false), (import_w, "Import…", PageHit::ThemeImport, false)] {
            if x > r.x && x + w > right {
                x = r.x;
                y += 36.0;
            }
            x = outline_button(i, x, y - 2.0, label, hit, strong).right() + i.look.s2;
        }
    } else {
        let save = outline_button(i, right - save_w, y - 2.0, "Save this look…", PageHit::ThemeSave, true).x;
        let export = outline_button(i, save - i.look.s2 - export_w, y - 2.0, "Export…", PageHit::ThemeExport, false).x;
        outline_button(i, export - i.look.s2 - import_w, y - 2.0, "Import…", PageHit::ThemeImport, false);
    }
    y += 38.0;
    let list = i.page.themes.clone().unwrap_or_default();
    if list.is_empty() {
        i.gfx.text("No saved looks yet. Set the colours and fonts you like, then Save.", R::new(r.x, y, r.w, 24.0), i.look.small, th.faint);
        return y + 30.0 - r.y;
    }
    let f = i.look.font(12.5, 500);
    let mut x = r.x;
    for (n, t) in list.iter().enumerate() {
        let name = if t.name.is_empty() { crate::lang::t("Untitled").into_owned() } else { t.name.clone() };
        let w = (i.gfx.measure_own(&name, f) + 52.0).min(220.0);
        if x + w > right {
            x = r.x;
            y += 34.0;
        }
        let chip = R::new(x, y, w, 28.0);
        let hit = Hit::Page(PageHit::ThemeApply(n));
        let hov = i.is_hover(&hit);
        i.gfx.round(chip, i.look.r_md, if hov { th.hover } else { th.bg });
        i.gfx.round_stroke(chip, i.look.r_md, th.line, 1.0);
        i.gfx.text_own(&name, R::new(chip.x + 8.0, chip.y, chip.w - 34.0, chip.h), f, if hov { th.text } else { th.dim });
        i.hit(chip, hit);
        let xr = R::new(chip.right() - 24.0, chip.y + 4.0, 20.0, 20.0);
        let xh = self_hover(i, PageHit::ThemeDelete(n));
        i.gfx.icon("close", xr.x + 3.0, xr.y + 3.0, 14.0, if xh { th.text } else { th.faint });
        i.hit(xr, Hit::Page(PageHit::ThemeDelete(n)));
        x += w + 6.0;
    }
    y + 38.0 - r.y
}

fn draw_layout(i: &mut Inner, r: R, s: &UiState) -> f32 {
    let th = i.theme;
    if i.look.ascii() {
        return draw_seg_row(i, r, "Layout", "Where the chrome lives. Switching moves the chrome and the page at once; nothing reloads.", "layout", &LAYOUTS, &s.settings.layout);
    }
    let mut y = r.y + 10.0;
    i.gfx.text_wrap(
        "Where the chrome lives. Switching moves the chrome and the page at once; nothing reloads.",
        R::new(r.x, y, r.w, 34.0),
        i.look.small,
        th.faint,
    );
    y += 40.0;
    let cur = s.settings.layout.clone();
    let gap = 12.0;
    let card_w = ((r.w - 2.0 * gap) / 3.0).min(168.0);
    let card_h = 108.0;
    for (n, (key, label)) in LAYOUTS.iter().enumerate() {
        let cr = R::new(r.x + n as f32 * (card_w + gap), y, card_w, card_h);
        let hit = Hit::Page(PageHit::Seg("layout", key));
        let on = *key == cur;
        let hov = i.is_hover(&hit);
        if i.look.sun.is_some() {
            i.sun_layout(cr, key, label, on, hit);
            continue;
        }
        i.gfx.round(cr, i.look.r_lg, if on { th.press } else if hov { th.hover } else { th.bg });
        i.gfx.round_stroke(cr, i.look.r_lg, if on { th.accent } else { th.line.alpha(if hov { 1.0 } else { 0.6 }) }, if on { 1.5 } else { 1.0 });
        draw_layout_shape(i, R::new(cr.x + 16.0, cr.y + 12.0, cr.w - 32.0, card_h - 46.0), key);
        i.gfx.text(label, R::new(cr.x, cr.bottom() - 26.0, cr.w, 20.0), i.look.font(12.0, if on { 600 } else { 450 }).align(Align::Center), if on { th.text } else { th.dim });
        i.hit(cr, hit);
    }
    y + card_h + 12.0 - r.y
}

fn draw_layout_shape(i: &mut Inner, a: R, kind: &str) {
    let th = i.theme;
    let chrome = th.accent.alpha(0.8);
    let dim = th.accent.alpha(0.4);
    let page = th.raise.mix(th.text, 0.06);
    let bar = (a.h * 0.16).max(6.0);
    let strip = (a.w * 0.26).max(10.0);
    match kind {
        "horizontal" => {
            i.gfx.round(R::new(a.x, a.y, a.w, bar), 2.0, chrome);
            i.gfx.round(R::new(a.x, a.y + bar + 3.0, a.w, bar * 0.8), 2.0, dim);
            i.gfx.round(R::new(a.x, a.y + bar * 2.2, a.w, a.h - bar * 2.2), 3.0, page);
        }
        "hybrid" => {
            i.gfx.round(R::new(a.x, a.y, a.w, bar), 2.0, chrome);
            i.gfx.round(R::new(a.x, a.y + bar + 3.0, strip * 0.7, a.h - bar - 3.0), 2.0, dim);
            i.gfx.round(R::new(a.x + strip * 0.7 + 3.0, a.y + bar + 3.0, a.w - strip * 0.7 - 3.0, a.h - bar - 3.0), 3.0, page);
        }
        _ => {
            i.gfx.round(R::new(a.x, a.y, strip, a.h), 2.0, chrome);
            i.gfx.round(R::new(a.x + strip + 3.0, a.y, a.w - strip - 3.0, a.h), 3.0, page);
        }
    }
}

pub(super) fn draw_picker(i: &mut Inner, st: R, s: &UiState) {
    let Some(pick) = i.page.font_pick.as_ref() else { return };
    let _ = s;
    let th = i.theme;
    let key = pick.key;
    let filter = pick.filter.clone();
    let scroll = pick.scroll;
    let label = match key {
        "display_font" => "Display font",
        "mono_font" => "Monospace font",
        _ => "Interface font",
    };
    // Not told: it is all that lies round the card.
    i.hits.push((st, Hit::Page(PageHit::FontClose)));
    let card = R::new(st.x + (st.w - 540.0) / 2.0, st.y + 36.0, 540.0_f32.min((st.w - 40.0).max(200.0)), (st.h - 96.0).max(200.0));
    i.hit(card, Hit::Page(PageHit::FontCard));
    i.gfx.round(card.inset(-2.0, -2.0), i.look.r_lg + 2.0, th.shade.alpha(0.5));
    i.gfx.round(card, i.look.r_lg, th.raise);
    if i.look.sun.is_none() {
        i.gfx.round_stroke(card, i.look.r_lg, th.accent.alpha(0.4), 1.0);
    }
    i.gfx.text(label, R::new(card.x + 16.0, card.y + 8.0, card.w - 60.0, 24.0), i.look.body_strong, th.text);
    let xr = R::new(card.right() - 40.0, card.y + 8.0, 28.0, 24.0);
    let xh = self_hover(i, PageHit::FontClose);
    i.gfx.icon("close", xr.x + 6.0, xr.y + 4.0, 16.0, if xh { th.text } else { th.dim });
    i.hit(xr, Hit::Page(PageHit::FontClose));
    let field = R::new(card.x + 16.0, card.y + 40.0, card.w - 32.0, 32.0);
    i.gfx.round(field, i.look.r_md, th.bg);
    i.gfx.round_stroke(field, i.look.r_md, th.acc_soft, 1.5);
    let caret = (i.born.elapsed().as_secs_f32() * 1.6).fract() < 0.5;
    let shown_text = if filter.is_empty() { "Type to search".to_string() } else { format!("{filter}{}", if caret { "|" } else { " " }) };
    i.gfx.text(&shown_text, R::new(field.x + 10.0, field.y, field.w - 20.0, field.h), i.look.font(13.0, 450), if filter.is_empty() { th.faint } else { th.text });
    let list = R::new(card.x + 8.0, field.bottom() + 8.0, card.w - 16.0, card.bottom() - field.bottom() - 20.0);
    i.gfx.clip(list);
    let first_row = i.hits.len();
    let row_h = 26.0;
    let f = i.look.font(13.0, 450);
    let words: Vec<String> = filter.split_whitespace().map(|w| w.to_lowercase()).collect();
    let mut shown: Vec<String> = Vec::new();
    let mut y = list.y + 2.0 - scroll;
    let default_row = R::new(list.x + 4.0, y, list.w - 8.0, row_h);
    let dh = self_hover(i, PageHit::FontPin(0));
    if y + row_h > list.y && y < list.bottom() {
        if dh {
            i.gfx.round(default_row, i.look.r_sm, th.hover);
        }
        i.gfx.text("Windows default", R::new(default_row.x + 8.0, default_row.y, default_row.w - 16.0, row_h), f, th.dim);
        i.hit(default_row, Hit::Page(PageHit::FontPin(0)));
    }
    y += row_h;
    let mut rows = 0usize;
    let fonts = i.fonts.clone();
    for fam in fonts.iter() {
        let low = fam.to_lowercase();
        if !words.iter().all(|w| low.contains(w.as_str())) {
            continue;
        }
        let rr = R::new(list.x + 4.0, y, list.w - 8.0, row_h);
        y += row_h;
        rows += 1;
        shown.push(fam.clone());
        if rr.bottom() < list.y || rr.y > list.bottom() {
            continue;
        }
        let hit = Hit::Page(PageHit::FontPin(shown.len()));
        let hov = i.is_hover(&hit);
        if hov {
            i.gfx.round(rr, i.look.r_sm, th.hover);
        }
        i.gfx.text(fam, R::new(rr.x + 8.0, rr.y, rr.w - 16.0, row_h), f, if hov { th.text } else { th.dim });
        i.hit(rr, hit);
    }
    i.gfx.unclip();
    keep_hits_in(i, first_row, list);
    if rows == 0 {
        i.gfx.text("No font here has that name.", R::new(list.x, list.y + 8.0, list.w, 24.0), i.look.small, th.faint);
    }
    if let Some(p) = i.page.font_pick.as_mut() {
        p.shown = shown;
        p.max = (y + scroll - list.bottom() + 4.0).max(0.0);
        if p.scroll > p.max {
            p.scroll = p.max;
            i.invalidate();
        }
    }
}

fn draw_item(i: &mut Inner, it: &Item, r: R, s: &UiState) -> f32 {
    i.told("row", |i| draw_item_row(i, it, r, s))
}

fn draw_item_row(i: &mut Inner, it: &Item, r: R, s: &UiState) -> f32 {
    if let Item::Pick(_, label, hint, _) | Item::Reset(label, hint) = it {
        let name = if matches!(it, Item::Reset(..)) { hint } else { label };
        i.gfx.tell(|| super::access::Note::Name(crate::lang::t(name).into_owned(), crate::lang::t(hint).into_owned()));
    }
    let th = i.theme;
    let right = r.right();
    match it {
        Item::Colors => draw_colors(i, r, s),
        Item::Themes => draw_themes(i, r, s),
        Item::Layout => draw_layout(i, r, s),
        Item::Fonts(k, label, hint) => {
            let cur = val(i, k).as_str().unwrap_or("").to_string();
            let bw = i.gfx.measure("Choose…", i.look.body.align(Align::Center)) + 2.0 * i.look.s4;
            let (h, cy) = row_label(i, R::new(r.x, r.y, r.w, 54.0), label, hint, bw + 150.0);
            // Told what it is: this look has a face of its own.
            let shown = if i.look.sun.is_some() && cur == "segoe" { format!("{} (Windows)", super::gfx::CONDENSED) } else { font_shown(&cur) };
            let name_w = (i.gfx.measure(&shown, i.look.font(12.5, 500)) + 16.0).min(r.w * 0.5);
            i.gfx.text(&shown, R::new(right - bw - 8.0 - name_w, cy - 10.0, name_w, 20.0), i.look.font(12.5, 500).align(Align::Right), th.dim);
            draw_button(i, right, cy, "Choose…", PageHit::Fonts(k));
            h
        }
        Item::Text(k, label, hint) => {
            let cur = val(i, k).as_str().unwrap_or("").to_string();
            let bw = i.gfx.measure("Edit…", i.look.body.align(Align::Center)) + 2.0 * i.look.s4;
            let (h, cy) = row_label(i, R::new(r.x, r.y, r.w, 54.0), label, hint, bw + 150.0);
            let shown = if cur.is_empty() { "None".to_string() } else { cur };
            let name_w = (i.gfx.measure(&shown, i.look.font(12.5, 500)) + 16.0).min(r.w * 0.5);
            i.gfx.text(&shown, R::new(right - bw - 8.0 - name_w, cy - 10.0, name_w, 20.0), i.look.font(12.5, 500).align(Align::Right), th.dim);
            draw_button(i, right, cy, "Edit…", PageHit::Text(k));
            h
        }
        Item::Wallpaper => {
            let file = s.settings.wallpaper.clone();
            let name = if file.is_empty() { "No image chosen".to_string() } else { file.rsplit(['\\', '/']).next().unwrap_or(&file).to_string() };
            let bw = i.gfx.measure("Choose image…", i.look.body.align(Align::Center)) + 2.0 * i.look.s4;
            let (h, cy) = row_label(i, R::new(r.x, r.y, r.w, 54.0), "Wallpaper image", "A file on this PC: PNG, JPEG, BMP or GIF.", bw + 150.0);
            let name_w = (i.gfx.measure(&name, i.look.font(12.5, 500)) + 16.0).min(r.w * 0.5);
            i.gfx.text(&name, R::new(right - bw - 8.0 - name_w, cy - 10.0, name_w, 20.0), i.look.font(12.5, 500).align(Align::Right), th.dim);
            draw_button(i, right, cy, "Choose image…", PageHit::Text("wallpaper"));
            h
        }
        Item::DownloadDir => {
            let own = s.settings.download_dir.clone();
            let bw = i.gfx.measure("Choose…", i.look.font(13.0, 450)) + 26.0;
            let back = if own.is_empty() { 0.0 } else { i.gfx.measure("Use Downloads", i.look.font(13.0, 450)) + 26.0 + 8.0 };
            let (h, cy) = row_label(i, R::new(r.x, r.y, r.w, 54.0), "Download folder", "Where files, torrents and videos go. If the folder is gone, they go to Downloads.", bw + back + 190.0);
            let f = i.look.font(12.5, 500).align(Align::Right);
            let at = R::new(right - bw - back - 8.0 - 176.0, cy - 10.0, 176.0, 20.0);
            if own.is_empty() {
                i.gfx.text("Downloads", at, f, th.dim);
            } else {
                i.gfx.text_own(&short_path(&own), at, f, th.dim);
                draw_button(i, right - bw - 8.0, cy, "Use Downloads", PageHit::UsualDownloads);
            }
            draw_button(i, right, cy, "Choose…", PageHit::Text("download_dir"));
            h
        }
        Item::Reset(group, hint) => {
            let bw = i.gfx.measure("Reset", i.look.body.align(Align::Center)) + 2.0 * i.look.s4;
            if i.look.ascii() {
                let (cw, ch) = i.cell();
                i.gfx.text(hint, R::new(r.x, r.y + 0.25 * ch, r.w - i.choice_w("Reset") - 2.0 * cw, ch), i.look.small, th.dim);
                i.typed_button(right, r.y + 0.75 * ch, "Reset", PageHit::ResetGroup(group), th.text);
                return 2.0 * ch;
            }
            i.gfx.text(hint, R::new(r.x, r.y, r.w - bw - i.look.s5, 54.0), i.look.small, th.faint);
            draw_button(i, right, r.y + 27.0, "Reset", PageHit::ResetGroup(group));
            54.0
        }
        Item::Seg(k, label, hint, opts) => {
            let cur = val(i, k).as_str().map_or_else(|| val(i, k).to_string(), str::to_string);
            draw_seg_row(i, r, label, hint, k, opts, &cur)
        }
        Item::Pick(k, label, hint, opts) => {
            let cur = val(i, k).as_str().unwrap_or("").to_string();
            if i.look.ascii() {
                let (h, _) = row_label(i, R::new(r.x, r.y, r.w, 54.0), label, hint, 0.0);
                let chips: Vec<_> = opts.iter().map(|(v, l)| (*l, *v == cur, PageHit::Seg(k, v))).collect();
                return i.typed_choices(r, r.y + h - tuck(i), &chips) - r.y;
            }
            let mut y = r.y + 8.0;
            i.gfx.text(label, R::new(r.x, y, r.w, 20.0), i.look.font(13.0, 500), th.text);
            y += 20.0;
            if !hint.is_empty() {
                let lines = i.gfx.lines(hint, i.look.small, r.w).min(7) as f32;
                i.gfx.text_wrap(hint, R::new(r.x, y, r.w, 16.0 * lines + 2.0), i.look.small, th.faint);
                y += 16.0 * lines + 4.0;
            }
            y += 4.0;
            let chips: Vec<_> = opts.iter().map(|(v, l)| (*l, *v == cur, PageHit::Seg(k, v))).collect();
            draw_chips(i, r, y, &chips) - r.y
        }
        Item::Toggle(k, label, hint) => {
            let (h, cy) = row_label(i, R::new(r.x, r.y, r.w, 54.0), label, hint, cells_or(i, 6.0, 34.0));
            let on = val(i, k).as_bool().unwrap_or(false);
            draw_toggle(i, right, cy, k, on, true);
            h
        }
        Item::Range(k, label, hint, scale, unit) => {
            let limited = limit_toggle(k).is_some();
            let (h, cy) = row_label(i, R::new(r.x, r.y, r.w, 54.0), label, hint, if limited { cells_or(i, 38.0, 290.0) } else { cells_or(i, 31.0, 240.0) });
            let v = val(i, k).as_f64().unwrap_or(0.0) as f32;
            match limit_toggle(k) {
                Some(t) => {
                    let enabled = *k != "cpu_limit_pct" || s.cpu_cap;
                    let on = val(i, t).as_bool().unwrap_or(false) && enabled;
                    draw_toggle(i, right, cy, t, on, enabled);
                    draw_slider(i, right - if i.look.ascii() { 7.0 * i.cell().0 } else { 50.0 }, cy, k, *scale, unit, v, !on);
                }
                None => draw_slider(i, right, cy, k, *scale, unit, v, false),
            }
            h
        }
        Item::Engine => {
            let f = i.look.font(13.0, 450).align(Align::Center);
            let widths: Vec<f32> = ENGINES.iter().map(|(l, _)| i.gfx.measure(l, f) + 22.0).collect();
            let total: f32 = widths.iter().sum::<f32>() + 4.0;
            if total > r.w || i.look.ascii() {
                let (h, _) = row_label(i, R::new(r.x, r.y, r.w, 54.0), "Search engine", "", 0.0);
                let h = h - tuck(i);
                let chips: Vec<_> = ENGINES.iter().enumerate().map(|(n, (l, url))| (*l, s.settings.search == *url, PageHit::Engine(n))).collect();
                return draw_chips(i, r, r.y + h, &chips) - r.y;
            }
            let (h, cy) = row_label(i, R::new(r.x, r.y, r.w, 54.0), "Search engine", "", total);
            let pill = R::new(right - total, cy - 15.0, total, 30.0);
            let rad = i.look.round(30.0);
            i.gfx.round(pill, rad, th.bg);
            i.gfx.round_stroke(pill, rad, th.line, 1.0);
            let mut x = pill.x + 2.0;
            for (n, ((label, url), w)) in ENGINES.iter().zip(widths).enumerate() {
                let rr = R::new(x, pill.y + 2.0, w, 26.0);
                let on = s.settings.search == *url;
                let h = Hit::Page(PageHit::Engine(n));
                if on {
                    i.gfx.round(rr, i.look.round(26.0), th.pill);
                }
                i.gfx.text(label, rr, f, if on { th.pill_ink } else if i.is_hover(&h) { th.text } else { th.faint });
                i.hit(rr, h);
                x += w;
            }
            h
        }
        Item::Button(label, hint, action, hit) => {
            let bw = i.gfx.measure(action, i.look.font(13.0, 450).align(Align::Center)) + 26.0;
            let (h, cy) = row_label(i, R::new(r.x, r.y, r.w, 54.0), label, hint, bw);
            draw_button(i, right, cy, action, hit.clone());
            h
        }
        Item::KeePass => {
            let hint = if s.vault > 0 {
                format!("{} entries open. Ones matching the page you are on appear by the address bar. Locks after 10 idle minutes.", s.vault)
            } else {
                "Reads a .kdbx on this PC. The password stays in memory and locks after 10 idle minutes.".to_string()
            };
            let action = if s.vault > 0 { "Lock now" } else { "Open KeePass file…" };
            let bw = i.gfx.measure(action, i.look.font(13.0, 450).align(Align::Center)) + 26.0;
            let (h, cy) = row_label(i, R::new(r.x, r.y, r.w, 54.0), "KeePass file", &hint, bw);
            draw_button(i, right, cy, action, if s.vault > 0 { PageHit::KdbxLock } else { PageHit::KdbxOpen });
            h
        }
        Item::Sync => draw_sync(i, r, s),
        Item::AgentSetup => {
            let on = s.settings.agent;
            let hint = if on { "Claude Code, opencode, Codex, Cursor: run lumen-agent.exe mcp. Copy gives the Claude Code line." } else { "Turn the agent on first." };
            let (h, cy) = row_label(i, R::new(r.x, r.y, r.w, 54.0), "Connect an AI agent", hint, if on { 180.0 } else { 0.0 });
            if on {
                draw_copy_button(i, right, cy, "Copy setup command", PageHit::CopyAgent);
            }
            h
        }
        Item::Update => {
            let (label, hint, action, hit) = update_words(&s.update);
            let bw = i.gfx.measure(&action, i.look.font(13.0, 450).align(Align::Center)) + 26.0;
            let (h, cy) = row_label(i, R::new(r.x, r.y, r.w, 54.0), &label, &hint, bw);
            draw_button(i, right, cy, &action, hit);
            h
        }
        Item::DefaultBrowser => {
            use crate::defaultapp::Status;
            let st = crate::defaultapp::status();
            let (label, hint) = match st {
                Status::Default => ("Lumen is your default browser", "Links from other apps and web files open here."),
                Status::Listed => ("Not default", "Lumen is in Windows' list of browsers. Pick it there: Windows does not let an app pick itself."),
                Status::Absent => ("Not default", "Adds Lumen to Windows' list of browsers, then opens the page where you pick it."),
            };
            let f = i.look.font(13.0, 450).align(Align::Center);
            let make = "Make Lumen your default browser";
            let (w_make, w_off) = (i.gfx.measure(make, f) + 26.0, i.gfx.measure("Unregister", f) + 26.0);
            let both = st != Status::Absent;
            let (h, cy) = row_label(i, R::new(r.x, r.y, r.w, 54.0), label, hint, w_make + if both { w_off + 8.0 } else { 0.0 });
            draw_button(i, right, cy, make, PageHit::DefaultMake);
            if both {
                draw_button(i, right - w_make - 8.0, cy, "Unregister", PageHit::DefaultOff);
            }
            h
        }
        Item::SitePerms => {
            if s.rules.is_empty() {
                i.gfx.text_wrap("No answers remembered yet. When a site asks for your camera, location or similar, the sidebar asks you.", R::new(r.x, r.y + 6.0, r.w, 36.0), i.look.font(12.5, 400), th.faint);
                return 44.0;
            }
            let mut y = r.y;
            for (n, (origin, kind, allow)) in s.rules.iter().enumerate() {
                i.gfx.text(&super::host(origin), R::new(r.x, y, r.w * 0.45, 40.0), i.look.font(13.0, 500), th.text);
                i.gfx.text(&format!("{kind} · {}", if *allow { "Allowed" } else { "Blocked" }), R::new(r.x + r.w * 0.45, y, r.w * 0.35, 40.0), i.look.font(12.5, 400), if *allow { th.dim } else { th.faint });
                let br = R::new(right - 60.0, y + 8.0, 60.0, 24.0);
                let h = Hit::Page(PageHit::PermReset(n));
                i.gfx.text("Reset", br, i.look.small.align(Align::Right), if i.is_hover(&h) { th.text } else { th.faint });
                i.hit(br, h);
                i.gfx.line(r.x, y + 40.0, right, y + 40.0, th.line, 1.0);
                y += 41.0;
            }
            y - r.y
        }
        Item::PopupSites => {
            let mut y = r.y + 8.0;
            i.gfx.text("Sites allowed to open pop-ups", R::new(r.x, y, r.w, 20.0), i.look.font(13.0, 500), th.text);
            y += 22.0;
            i.gfx.text(
                "These sites may open windows of their own. Every other site needs a link you clicked.",
                R::new(r.x, y, r.w, 18.0),
                i.look.small,
                th.faint,
            );
            y += 24.0;
            if s.settings.popup_sites.is_empty() {
                i.gfx.text("No site yet.", R::new(r.x, y, r.w * 0.5, 26.0), i.look.font(12.5, 400), th.faint);
            }
            for host in &s.settings.popup_sites {
                site_icon(i, R::new(r.x, y + 4.0, 18.0, 18.0), host);
                i.gfx.text(host, R::new(r.x + 28.0, y, r.w - 60.0, 26.0), i.look.font(12.5, 500), th.text);
                let x = R::new(right - 26.0, y + 1.0, 24.0, 24.0);
                let h = Hit::Page(PageHit::PopupSiteDel(host.clone()));
                if i.is_hover(&h) {
                    i.gfx.round(x, 12.0, th.press);
                }
                i.gfx.icon("close", x.x + 6.0, x.y + 6.0, 12.0, th.dim);
                i.hit(x, h);
                y += 30.0;
            }
            draw_button(i, right, y + 13.0, "Add a site…", PageHit::PopupSiteAdd);
            y += 38.0;
            y - r.y
        }
        Item::RedirectSites => {
            let mut y = r.y + 8.0;
            i.gfx.text("Sites allowed to redirect", R::new(r.x, y, r.w, 20.0), i.look.font(13.0, 500), th.text);
            y += 22.0;
            i.gfx.text(
                "These sites may take you to another site without a click. Every other site asks first.",
                R::new(r.x, y, r.w, 18.0),
                i.look.small,
                th.faint,
            );
            y += 24.0;
            if s.settings.redirect_sites.is_empty() {
                i.gfx.text("No site yet.", R::new(r.x, y, r.w * 0.5, 26.0), i.look.font(12.5, 400), th.faint);
            }
            for host in &s.settings.redirect_sites {
                site_icon(i, R::new(r.x, y + 4.0, 18.0, 18.0), host);
                i.gfx.text(host, R::new(r.x + 28.0, y, r.w - 60.0, 26.0), i.look.font(12.5, 500), th.text);
                let x = R::new(right - 26.0, y + 1.0, 24.0, 24.0);
                let h = Hit::Page(PageHit::RedirectSiteDel(host.clone()));
                if i.is_hover(&h) {
                    i.gfx.round(x, 12.0, th.press);
                }
                i.gfx.icon("close", x.x + 6.0, x.y + 6.0, 12.0, th.dim);
                i.hit(x, h);
                y += 30.0;
            }
            draw_button(i, right, y + 13.0, "Add a site…", PageHit::RedirectSiteAdd);
            y += 38.0;
            y - r.y
        }
        Item::Keys => {
            let mut y = r.y;
            for (what, keys) in KEYS {
                let keys_w = i.gfx.measure(keys, i.look.font(12.5, 450));
                i.gfx.text(what, R::new(r.x, y, (r.w - keys_w - 12.0).max(40.0), 36.0), i.look.font(13.0, 400), th.dim);
                i.gfx.text(keys, R::new(r.x + r.w * 0.4, y, r.w * 0.6, 36.0), i.look.font(12.5, 450).align(Align::Right), th.text);
                i.gfx.line(r.x, y + 36.0, right, y + 36.0, th.line, 1.0);
                y += 37.0;
            }
            y - r.y
        }
    }
}

fn update_words(u: &crate::update::View) -> (String, String, String, PageHit) {
    use crate::update::Step;
    let looked = match &u.checked {
        Some((day, time)) => format!("Last looked {} at {time}.", if day.ends_with("day") { day.to_lowercase() } else { day.clone() }),
        None => "Lumen has not looked yet.".to_string(),
    };
    let Some(new) = &u.newer else {
        let (label, hint) = match u.step {
            Step::Asking => ("Updates", "Asking GitHub…".to_string()),
            Step::NoAnswer => ("Updates", format!("GitHub did not answer. {looked}")),
            _ if u.checked.is_some() => ("You have the newest Lumen", looked),
            _ => ("Updates", looked),
        };
        return (label.into(), hint, "Check now".into(), PageHit::UpdateAsk);
    };
    let label = format!("Lumen {} is out", new.version);
    let mb = new.size.div_ceil(1 << 20);
    match u.step {
        Step::Getting(p) => (label, "Getting it from GitHub. Lumen closes and opens again when it is here.".into(), format!("{p}%"), PageHit::BigC),
        Step::Failed(why) => (label, format!("{why}. Nothing was changed."), "Try again…".into(), PageHit::UpdateGet),
        _ if u.can_install => (label, format!("{mb} MB. Lumen gets it, closes, installs it and opens again with your tabs."), "Update…".into(), PageHit::UpdateGet),
        _ => (label, "This copy did not come from the setup file, so it cannot replace itself. The new one is on the download page.".into(), "Open the page".into(), PageHit::UpdateGet),
    }
}

/// The end of a path says more than its middle.
fn short_path(p: &str) -> String {
    let parts: Vec<&str> = p.split('\\').filter(|x| !x.is_empty()).collect();
    match parts.as_slice() {
        [drive, .., last] if parts.len() > 2 => format!("{drive}\\…\\{last}"),
        _ => p.to_string(),
    }
}

fn draw_sync(i: &mut Inner, r: R, s: &UiState) -> f32 {
    let right = r.right();
    let mut y = r.y;
    // One line of the group: its words, then what stands at its right end. The hint is not Lumen's words only.
    let row = |i: &mut Inner, y: &mut f32, label: &str, hint: &str, room: f32| {
        let (h, cy) = row_label(i, R::new(r.x, *y, r.w, 54.0), label, hint, room);
        *y += h;
        cy
    };
    let wide = |i: &Inner, words: &str| i.gfx.measure(words, i.look.font(13.0, 450)) + 26.0;
    let Some(v) = &s.sync else {
        let w = wide(i, "Choose folder…");
        let hint = "Bookmarks, pinned tabs, what you hid, your look and settings, through a folder your PCs already share. Each PC keeps one sealed file in it. A passphrase opens it: no account, no server.";
        let cy = row(i, &mut y, "Sync with your other PCs", hint, w);
        draw_button(i, right, cy, "Choose folder…", PageHit::SyncFolder);
        return y - r.y;
    };
    if let Some((what, gone, of)) = v.held {
        let (a, b) = (wide(i, "Bring them back"), wide(i, "Delete them everywhere"));
        let hint = format!("{}. The other PCs were not told: this looks like an accident.", crate::lang::t(what));
        let cy = row(i, &mut y, &format!("Gone from this PC all at once: {gone} of {of}"), &hint, a + b + 8.0);
        draw_button(i, right, cy, "Bring them back", PageHit::Sync("back"));
        draw_button(i, right - a - 8.0, cy, "Delete them everywhere", PageHit::Sync("delete"));
    }
    let (a, b) = (wide(i, "Stop"), wide(i, "Sync now"));
    let label = if !v.trouble.is_empty() { v.trouble } else if v.busy { "Looking into the folder…" } else { "Sync is on" };
    let cy = row(i, &mut y, label, "", a + b + 188.0);
    draw_button(i, right, cy, "Stop", PageHit::Sync("stop"));
    draw_button(i, right - a - 8.0, cy, "Sync now", PageHit::Sync("now"));
    let th = i.theme;
    i.gfx.text_own(&short_path(&v.dir), R::new(right - a - b - 16.0 - 172.0, cy - 10.0, 172.0, 20.0), i.look.font(12.5, 500).align(Align::Right), th.dim);

    if v.others.is_empty() {
        row(i, &mut y, "No other PC yet", "On the next one: Settings, Backup and sync, the same folder, the same passphrase.", 0.0);
    }
    for (pc, day, time) in v.others.iter().take(6) {
        i.gfx.text_own(pc, R::new(r.x, y, r.w - 200.0, 34.0), i.look.font(13.0, 500), th.text);
        i.gfx.text_own(&format!("{} {time}", crate::lang::t(day)), R::new(right - 190.0, y, 190.0, 34.0), i.look.font(12.5, 450).align(Align::Right), th.faint);
        y += 34.0;
    }
    if v.shut > 0 {
        row(i, &mut y, &format!("Files with another passphrase: {}", v.shut), "They are in the folder and were left alone.", 0.0);
    }
    for (part, on, label, hint) in [
        ("settings", v.settings, "Look and settings", "Off: every PC keeps its own. Folders, limits, the lock, permissions and agents never travel."),
        ("passwords", v.passwords, "Passwords", "Sealed in the same file. Only the passphrase stands between it and whoever gets the file, so do not make it a short one."),
    ] {
        let cy = row(i, &mut y, label, hint, 34.0);
        i.switch(R::new(right - 38.0, cy - 11.0, 38.0, 22.0), on, part, 1.0, Some(Hit::Page(PageHit::Sync(part))));
    }
    let w = wide(i, "Show…");
    let cy = row(i, &mut y, "Passphrase", "For the next PC. Nobody can open the files without it, you included.", w);
    draw_button(i, right, cy, "Show…", PageHit::Sync("phrase"));
    y - r.y
}

fn draw_button(i: &mut Inner, right: f32, cy: f32, label: &str, hit: PageHit) {
    let th = i.theme;
    if i.look.ascii() {
        i.typed_button(right, cy, label, hit, th.text);
        return;
    }
    let f = i.look.font(13.0, 450).align(Align::Center);
    let w = i.gfx.measure(label, f) + 26.0;
    let r = R::new(right - w, cy - 15.0, w, 30.0);
    let h = Hit::Page(hit);
    let rad = i.look.round(30.0);
    i.gfx.round(r, rad, if i.is_hover(&h) { th.hover } else { th.raise });
    i.gfx.round_stroke(r, rad, th.line, 1.0);
    i.gfx.text(label, r, f, th.text);
    i.hit(r, h);
}

// The answer goes on the button itself, at the same width, so nothing moves under the pointer.
fn draw_copy_button(i: &mut Inner, right: f32, cy: f32, label: &str, hit: PageHit) {
    let Some(ok) = i.page.copied else { return draw_button(i, right, cy, label, hit) };
    let th = i.theme;
    let f = i.look.font(13.0, 600);
    let w = i.gfx.measure(label, i.look.font(13.0, 450).align(Align::Center)) + 26.0;
    let r = R::new(right - w, cy - 15.0, w, 30.0);
    let rad = i.look.round(30.0);
    i.gfx.round(r, rad, th.hover);
    i.gfx.round_stroke(r, rad, th.text, 1.0);
    let (icon, said) = if ok { ("check", "Copied") } else { ("alert", "Not copied") };
    let tw = i.gfx.measure(said, f);
    let x = r.x + ((r.w - tw - 20.0) / 2.0).max(8.0);
    i.gfx.icon(icon, x, cy - 7.0, 14.0, th.text);
    i.gfx.text(said, R::new(x + 20.0, r.y, r.right() - x - 20.0, r.h), f, th.text);
    i.hit(r, Hit::Page(hit));
}

pub(super) fn fmt_bytes(b: i64) -> String {
    let b = b.max(0) as f64;
    if b >= 1073741824.0 {
        format!("{:.2} GB", b / 1073741824.0)
    } else if b >= 1048576.0 {
        format!("{:.1} MB", b / 1048576.0)
    } else if b >= 1024.0 {
        format!("{} KB", (b / 1024.0).round())
    } else {
        format!("{b} B")
    }
}

fn eta(d: &super::UiDl) -> String {
    if d.speed == 0 || d.total <= d.received {
        return String::new();
    }
    let s = (d.total - d.received) as u64 / d.speed;
    match s {
        0..=59 => format!("{s} s left"),
        60..=3599 => format!("{} min left", s.div_ceil(60)),
        _ => format!("{} h {} min left", s / 3600, (s % 3600) / 60),
    }
}

fn summary(active: usize, down: i64, up: i64, upnp_port_open: bool) -> String {
    if active == 0 {
        return String::new();
    }
    let mut s = format!("{active} active · {}/s down · {}/s up", fmt_bytes(down), fmt_bytes(up));
    if upnp_port_open {
        s.push_str(" · port open");
    } else {
        s.push_str(" · port closed");
    }
    s
}

fn group(state: &str) -> &'static str {
    match state {
        "progress" | "paused" => "Active",
        "seeding" => "Seeding",
        "done" => "Done",
        _ => "Failed",
    }
}

fn group_order() -> [&'static str; 4] {
    ["Active", "Seeding", "Done", "Failed"]
}

fn status_line(d: &UiDl) -> String {
    let host = super::host(&d.url);
    let pct = if d.total > 0 { d.received as f32 / d.total as f32 } else { 0.0 };
    let mut s = match d.state {
        "done" => {
            let mut s = format!("Done · {}", fmt_bytes(d.received));
            if let Some(c) = d.check {
                s.push_str(match c {
                    Check::Busy => " · checking its checksum",
                    Check::Same => " · checksum matches the page",
                    Check::Other => " · checksum does not match the page",
                });
            }
            s
        }
        "failed" if !d.note.is_empty() => format!("Failed · {}", d.note),
        "failed" => "Failed".to_string(),
        "seeding" => {
            let mut s = format!("Seeding · up {}/s", fmt_bytes(d.up as i64));
            if d.ratio > 0.0 {
                s.push_str(&format!(" · ratio {:.2}", d.ratio));
            }
            if d.peers > 0 {
                s.push_str(&format!(" · {} peers", d.peers));
            }
            s
        }
        "paused" => {
            let mut s = format!("Paused · {}", fmt_bytes(d.received));
            if d.total > 0 {
                s.push_str(&format!(" of {}", fmt_bytes(d.total)));
            }
            if !d.note.is_empty() {
                s.push_str(&format!(" · {}", d.note));
            }
            s
        }
        _ if d.total > 0 => {
            let mut s = format!("{} of {} · {}%", fmt_bytes(d.received), fmt_bytes(d.total), (pct * 100.0) as u32);
            if d.speed > 0 {
                s.push_str(&format!(" · {}/s", fmt_bytes(d.speed as i64)));
            }
            let left = eta(d);
            if !left.is_empty() {
                s.push_str(&format!(" · {left}"));
            }
            match d.kind {
                "torrent" => {
                    if d.peers > 0 || d.seeds > 0 {
                        s.push_str(&format!(" · {} peers, {} seeds", d.peers, d.seeds));
                    }
                    if d.up > 0 {
                        s.push_str(&format!(" · up {}/s", fmt_bytes(d.up as i64)));
                    }
                }
                _ => {
                    if d.peers > 0 {
                        s.push_str(&format!(" · {} connections", d.peers));
                    }
                }
            }
            if !d.note.is_empty() {
                s.push_str(&format!(" · {}", d.note));
            }
            s
        }
        _ if !d.note.is_empty() => d.note.clone(),
        _ => fmt_bytes(d.received),
    };
    if !host.is_empty() {
        s.push_str(&format!(" · {host}"));
    }
    s
}

fn classify_link(text: &str) -> &'static str {
    let t = text.trim();
    if t.starts_with("magnet:?") {
        "magnet"
    } else if t.starts_with("http://") || t.starts_with("https://") {
        "url"
    } else {
        "other"
    }
}

pub(super) fn apply_theme(i: &mut Inner, t: style::ThemeFile) {
    let Some(s) = i.state.clone() else { return };
    let mut list = style::saved_themes();
    if !t.name.is_empty() {
        list.push(t.clone());
        style::save_themes(&list);
        i.page.themes = Some(list);
    }
    let mut next = s.settings.clone();
    t.apply(&mut next);
    send(&i.proxy, json!({"t": "settings", "v": serde_json::to_value(&next).unwrap_or_default()}));
    i.page.flash = Some(("Imported".into(), std::time::Instant::now()));
}

fn group_keys(group: &str) -> &'static [&'static str] {
    match group {
        "colors" => &["palette", "accent", "wall", "bg_color", "side_color", "surface_color", "text_color", "dim_color"],
        "fonts" => &["ui_font", "display_font", "mono_font", "font_scale", "title_weight"],
        "layout" => &["layout", "bm_bar", "sidebar_side", "sidebar_width", "compact"],
        "ntp" => &[
            "clock", "clock_24h", "clock_seconds", "date_format", "clock_font", "clock_size", "greeting", "ntp_bg", "wallpaper",
            "wallpaper_blur", "wallpaper_dim", "speed_dial", "dial_cols", "dial_tile", "ntp_search",
        ],
        "sidebar" => &["tab_row_h", "show_favicons", "close_btn", "show_memory", "footer_btns", "ws_row", "hide_sidebar"],
        "shape" => &["density", "gap", "radius", "page_border"],
        "motion" => &["motion", "motion_speed", "motion_system"],
        _ => &[],
    }
}

fn reset_group(i: &mut Inner, group: &str) {
    let Some(st) = i.state.as_ref().map(|s| s.settings.clone()) else { return };
    let keys = group_keys(group);
    if keys.is_empty() {
        return;
    }
    let mut all = serde_json::to_value(&st).unwrap_or(json!({}));
    let defaults = serde_json::to_value(Settings::default()).unwrap_or(json!({}));
    for k in keys {
        if let Some(v) = defaults.get(*k) {
            all[*k] = v.clone();
        }
    }
    if let Ok(next) = serde_json::from_value::<Settings>(all) {
        let look = Look::of(&next, i.theme.dark, super::motion::system_allows());
        i.theme = look.theme;
        i.look = look;
        if let Some(s) = i.state.as_mut() {
            s.settings = next.clone();
        }
        send(&i.proxy, json!({"t": "settings", "v": next}));
        i.page.flash = Some(("Back to the defaults".into(), std::time::Instant::now()));
    }
    i.invalidate();
}

fn chip_label(kbps: u32) -> &'static str {
    match kbps {
        0 => "No limit",
        1024 => "1 MB/s",
        5120 => "5 MB/s",
        _ => "10 MB/s",
    }
}

pub(super) fn column(st: R, max_w: f32) -> R {
    let w = (st.w - 2.0 * COL_MARGIN).clamp(120.0, max_w);
    R::new(st.x + (st.w - w) / 2.0, st.y, w, st.h)
}

pub(super) fn close_button(i: &mut Inner, st: R) {
    let th = i.theme;
    if i.look.ascii() {
        i.typed_button(st.right() - 2.0 * i.cell().0, st.y + i.look.s5 + 2.0 + i.cell().1 / 2.0, "Esc", PageHit::Done, th.text);
        return back_button(i, st);
    }
    let r = R::new(st.right() - i.look.s4 - 32.0, st.y + i.look.s4, 32.0, 32.0);
    let h = Hit::Page(PageHit::Done);
    let hov = i.is_hover(&h);
    i.gfx.round(r, i.look.round(32.0), if hov { th.hover } else { th.raise });
    i.gfx.round_stroke(r, i.look.round(32.0), th.line, 1.0);
    i.gfx.icon("close", r.x + 8.0, r.y + 8.0, 16.0, if hov { th.text } else { th.dim });
    i.hit(r, h);
    back_button(i, st);
}

/// What the way back says in the ASCII look.
pub(super) fn back_words(i: &Inner) -> Option<String> {
    let label = match i.page.back {
        "" => return None,
        "settings" => "Settings",
        other => other,
    };
    let wide = i.state.as_ref().is_some_and(|s| s.stage.2 >= 84.0 * i.cell().0);
    i.look.ascii().then(|| if wide { format!("<- {}", crate::lang::t(label)) } else { "<-".into() })
}

fn back_button(i: &mut Inner, st: R) {
    let label = match i.page.back {
        "" => return,
        "settings" => "Settings",
        other => other,
    };
    let th = i.theme;
    if let Some(words) = back_words(i) {
        let cw = i.cell().0;
        i.worded(st.x + 2.0 * cw, st.y + i.look.s5 + 2.0 + i.cell().1 / 2.0, &words, Hit::Page(PageHit::Back), th.text);
        return;
    }
    let f = i.look.small_strong;
    let wide = 32.0 + i.gfx.measure(label, f) + i.look.s3;
    let x = st.x + i.look.s4;
    let w = if column(st, 860.0).x >= x + wide + 12.0 { wide } else { 32.0 };
    let r = R::new(x, st.y + i.look.s4, w, 32.0);
    let h = Hit::Page(PageHit::Back);
    let hov = i.is_hover(&h);
    let ink = if hov { th.text } else { th.dim };
    i.gfx.round(r, i.look.round(32.0), if hov { th.hover } else { th.raise });
    i.gfx.round_stroke(r, i.look.round(32.0), th.line, 1.0);
    i.gfx.icon("back", r.x + 8.0, r.y + 8.0, 16.0, ink);
    if w > 32.0 {
        i.gfx.text(label, R::new(r.x + 30.0, r.y, w - 30.0, 32.0), f.align(Align::Left), ink);
    }
    i.hit(r, h);
}

pub(super) fn title_block(i: &mut Inner, col: R, y: f32, title: &str, sub: &str) -> f32 {
    let th = i.theme;
    if i.look.ascii() {
        return i.typed_title(col, y, title, sub);
    }
    let sub = &*crate::lang::t(sub);
    let short = sub.chars().count() <= 64;
    if !sub.is_empty() && short {
        i.label(&sub.trim_end_matches('.').replace(". ", " · "), R::new(col.x, y, col.w - 48.0, 18.0), th.faint);
        i.big_title(title, R::new(col.x, y + 18.0, col.w - 48.0, 42.0), i.look.title);
        return y + 74.0;
    }
    i.big_title(title, R::new(col.x, y, col.w - 48.0, 42.0), i.look.title);
    if sub.is_empty() {
        return y + 56.0;
    }
    let y = if i.look.sun.is_some() { y + 6.0 } else { y };
    i.gfx.text(sub, R::new(col.x, y + 42.0, col.w - 48.0, 20.0), i.look.small, th.faint);
    y + 74.0
}

pub(super) fn outline_button(i: &mut Inner, x: f32, y: f32, label: &str, hit: PageHit, primary: bool) -> R {
    let th = i.theme;
    if i.look.ascii() {
        let right = i.worded(x, y + 15.0, label, Hit::Page(hit), if primary { th.accent } else { th.text });
        return R::new(x, y, right - x, 30.0);
    }
    let f = if primary { i.look.body_strong } else { i.look.body }.align(Align::Center);
    if i.look.sun.is_some() {
        let r = R::new(x, y, i.gfx.measure(label, i.look.body_strong) + 2.0 * i.look.s4, 30.0);
        i.sun_button(r, label, Hit::Page(hit), primary, 1.0);
        return r;
    }
    let r = R::new(x, y, i.gfx.measure(label, f) + 2.0 * i.look.s4, 30.0);
    let h = Hit::Page(hit);
    let hov = i.is_hover(&h);
    let rad = i.look.round(30.0);
    if primary {
        let fill = if i.look.style == super::theme::Style::Signal { th.pill } else { th.accent };
        i.gfx.round(r, rad, if hov { fill } else { fill.alpha(0.9) });
        i.gfx.text(label, r, f, if i.look.style == super::theme::Style::Signal { th.pill_ink } else { th.bg });
    } else {
        i.gfx.round(r, rad, if hov { th.hover } else { th.raise });
        i.gfx.round_stroke(r, rad, th.line, 1.0);
        i.gfx.text(label, r, f, th.text);
    }
    i.hit(r, h);
    r
}

pub(super) fn row_action(i: &mut Inner, right: f32, y: f32, label: &str, hit: PageHit) -> f32 {
    let th = i.theme;
    if i.look.ascii() {
        return i.typed_button(right, y + 14.0, label, hit, th.text) - i.cell().0;
    }
    let f = i.look.small_strong.align(Align::Center);
    let w = i.gfx.measure(label, f) + 2.0 * i.look.s3;
    let r = R::new(right - w, y, w, 28.0);
    let h = Hit::Page(hit);
    let hov = i.is_hover(&h);
    if hov {
        i.gfx.round(r, i.look.round(28.0), th.hover);
    }
    i.gfx.text(label, r, f, if hov { th.text } else { th.dim });
    i.hit(r, h);
    r.x - i.look.s1
}

pub(super) fn group_label(i: &Inner, col: R, y: f32, text: &str, count: usize) -> f32 {
    if i.look.ascii() {
        i.typed_section(col.x, col.right(), y, &crate::lang::t(text), count);
        return y + 1.5 * i.cell().1;
    }
    i.section(text, count, col, y, 20.0);
    y + 28.0
}

pub(super) fn empty_state(i: &mut Inner, area: R, icon: &str, title: &str, hint: &str) -> f32 {
    let th = i.theme;
    let cx = area.x + area.w / 2.0;
    if !i.look.ascii() {
        i.gfx.circle(cx, area.y + 28.0, 28.0, th.raise);
        i.gfx.ring(cx, area.y + 28.0, 28.0, 28.0, th.line, 1.0);
        i.gfx.icon(icon, cx - 12.0, area.y + 16.0, 24.0, th.faint);
    }
    i.gfx.text(title, R::new(area.x, area.y + 70.0, area.w, 26.0), i.look.font(15.0, 550).align(Align::Center), th.text);
    i.gfx.text_wrap(hint, R::new(cx - 210.0, area.y + 100.0, 420.0, 50.0), i.look.small.align(Align::Center), th.faint);
    area.y + 150.0
}

pub(super) fn row_plate(i: &mut Inner, r: R, id: u64) -> bool {
    let th = i.theme;
    let h = Hit::Page(PageHit::Row(id));
    let hov = i.is_hover(&h) || i.hover.as_ref().is_some_and(|x| matches!(x, Hit::Page(PageHit::Dl(_, d)) if *d == id));
    if hov {
        i.gfx.round(r, i.look.r_lg, th.hover);
    }
    i.hit(r, h);
    hov
}

fn tile_label(d: &UiDl) -> String {
    let ext = d.name.rsplit_once('.').map(|(_, e)| e).filter(|e| !e.is_empty() && e.len() <= 4 && e.chars().all(|c| c.is_ascii_alphanumeric()));
    match (ext, d.kind) {
        (Some(e), _) => e.to_uppercase(),
        (None, "torrent") => "TOR".into(),
        (None, "video") => "VID".into(),
        _ => "FILE".into(),
    }
}

fn draw_secret(i: &mut Inner, col: R, st: R, y: f32, s: &UiState) -> f32 {
    let th = i.theme;
    let mut y = group_label(i, col, y, "Secret", s.secret.len());
    let note = "Kept out of your Downloads folder and out of Lumen's lists until Windows Hello. Hidden, not encrypted: anyone signed in to Windows as you can still find the folder.";
    i.gfx.text_wrap(note, R::new(col.x, y, col.w, 34.0), i.look.small, th.faint);
    y += 40.0;
    if s.secret.is_empty() {
        i.gfx.text("Nothing here yet. A finished download's \"Hide in secret\" moves it here.", R::new(col.x, y, col.w, 18.0), i.look.small, th.dim);
        return y + 30.0 + i.look.s4;
    }
    let row_h = 56.0;
    let card = R::new(col.x - 6.0, y, col.w + 12.0, s.secret.len() as f32 * row_h + 6.0);
    if card.bottom() >= st.y && card.y <= st.bottom() {
        i.boxed(card);
    }
    y += 3.0;
    for (n, f) in s.secret.iter().enumerate() {
        let tile = R::new(col.x + 10.0, y + 10.0, 36.0, 36.0);
        if i.look.sun.is_none() {
            i.gfx.round(tile, i.look.r_md, th.bg);
            i.gfx.round_stroke(tile, i.look.r_md, th.line, 1.0);
        }
        i.gfx.icon("lock", tile.x + 10.0, tile.y + 10.0, 16.0, th.dim);
        let mut right = col.right() - 10.0;
        for (label, a) in [("Move back", "back"), ("Open", "file")] {
            right = row_action(i, right, y + 14.0, label, PageHit::Secret(a, n));
        }
        let tx = tile.right() + i.look.s3;
        let tw = (right - i.look.s3 - tx).max(60.0);
        i.gfx.text_own(&f.name, R::new(tx, y + 9.0, tw, 20.0), i.look.body_strong, th.text);
        i.gfx.text(&fmt_bytes(f.size as i64), R::new(tx, y + 29.0, tw, 18.0), i.look.small, th.faint);
        y += row_h;
    }
    card.bottom() + i.look.s4
}

fn draw_downloads(i: &mut Inner, st: R, s: &UiState) {
    let th = i.theme;
    let col = column(st, COL_W);
    i.gfx.clip(st);
    let mut y = st.y + i.look.s5 + 2.0 - i.page.scroll;

    let mut flash_gone = false;
    let mut sub = String::new();
    if let Some((msg, at)) = &i.page.flash {
        if at.elapsed().as_secs_f32() < 3.0 {
            sub = msg.clone();
        } else {
            flash_gone = true;
        }
    }
    if flash_gone {
        i.page.flash = None;
    }
    if sub.is_empty() {
        let active: Vec<&UiDl> = s.downloads.iter().filter(|d| matches!(d.state, "progress" | "paused")).collect();
        let down: i64 = active.iter().map(|d| d.speed as i64).sum();
        let up: i64 = s.downloads.iter().filter(|d| matches!(d.state, "progress" | "paused" | "seeding")).map(|d| d.up as i64).sum();
        sub = summary(active.len(), down, up, s.upnp_port_open);
    }
    y = title_block(i, col, y, "Downloads", &sub);

    let mut x = col.x;
    let secret_label = if s.secret_open { "Lock secret" } else { "Secret" };
    for (label, hit) in [("Add link", PageHit::DlAddLink), ("Open torrent…", PageHit::DlTorrentPick), ("Open folder", PageHit::DlOpenFolder), (secret_label, PageHit::DlSecret)] {
        x = outline_button(i, x, y, label, hit, false).right() + i.look.s2;
    }
    let chip = format!("Speed limit: {}", chip_label(s.settings.download_limit_kbps));
    let cf = i.look.small_strong.align(Align::Center);
    let cw = i.gfx.measure(&chip, cf) + 2.0 * cells_or(i, 2.0, i.look.s3);
    let cr = R::new(col.right() - cw, y + 1.0, cw, 28.0);
    let clear = s.downloads.iter().any(|d| d.state == "done" || d.state == "failed");
    let clear_w = if clear { i.gfx.measure("Clear finished", cf) + 2.0 * i.look.s3 + i.look.s2 } else { 0.0 };
    if x + clear_w > cr.x {
        y += 36.0;
    }
    let cr = R::new(cr.x, y + 1.0, cw, 28.0);
    let ch = Hit::Page(PageHit::DlLimit);
    let chov = i.is_hover(&ch);
    if i.look.ascii() {
        i.typed_button(cr.right(), cr.y + 14.0, &chip, PageHit::DlLimit, th.text);
    } else {
        i.gfx.round(cr, 14.0, if chov { th.press } else { th.hover });
        i.gfx.text(&chip, cr, cf, if chov { th.text } else { th.dim });
        i.hit(cr, ch);
    }
    if clear {
        row_action(i, cr.x - i.look.s2, y + 1.0, "Clear finished", PageHit::DlClear);
    }
    y += 30.0 + i.look.s4;
    if s.secret_open {
        y = draw_secret(i, col, st, y, s);
    }

    if s.downloads.is_empty() {
        let area = R::new(col.x, y + 56.0, col.w, 200.0);
        empty_state(i, area, "download", "No downloads yet", "Files you download show up here. To start one yourself, copy a link or magnet and press Add link.");
        i.gfx.unclip();
        i.page.max = 0.0;
        close_button(i, st);
        return;
    }

    let (cell, ch) = i.cell();
    let typed_rows = i.look.ascii();
    // A name, how it goes, its bar, an empty row.
    let tall = |d: &UiDl| if !typed_rows { 74.0 } else if matches!(d.state, "progress" | "paused") { 4.0 * ch } else { 3.0 * ch };
    for g in group_order() {
        let rows: Vec<&UiDl> = s.downloads.iter().filter(|d| group(d.state) == g).collect();
        if rows.is_empty() {
            continue;
        }
        y += i.look.s3;
        y = group_label(i, col, y, g, rows.len());
        let card = R::new(col.x - 6.0, y, col.w + 12.0, rows.len() as f32 * 74.0 + 6.0 + if s.settings.torrent_note && rows.iter().any(|d| d.kind == "torrent") { 30.0 } else { 0.0 });
        if card.bottom() >= st.y && card.y <= st.bottom() {
            i.boxed(card);
        }
        y += 3.0;
        if s.settings.torrent_note && rows.iter().any(|d| d.kind == "torrent") {
            let msg = "Windows may ask to let aria2 through the firewall. Allow it for faster torrents. (click to hide)";
            let h = Hit::Page(PageHit::DlNote);
            i.gfx.text(msg, if typed_rows { R::new(col.x + 3.0 * cell, y, col.w - 3.0 * cell, ch) } else { R::new(col.x + 14.0, y + 4.0, col.w - 28.0, 22.0) }, i.look.small, if i.is_hover(&h) { th.text } else { th.faint });
            i.hit(R::new(col.x, y + 4.0, col.w, 22.0), h);
            y += if typed_rows { 2.0 * ch } else { 30.0 };
        }
        for d in rows {
            let r = R::new(col.x - i.look.s2, y, col.w + 2.0 * i.look.s2, 72.0);
            if r.bottom() < st.y || r.y > st.bottom() {
                y += tall(d);
                continue;
            }
            row_plate(i, if typed_rows { R::new(col.x, y, col.w, tall(d) - ch) } else { r.inset(6.0, 3.0) }, d.id);
            let failed = d.state == "failed";
            let typed = i.look.ascii();
            let line = |n: f32| y + n * ch;
            let tile = if typed { R::new(col.x + 3.0 * cell, y, 4.0 * cell, ch) } else { R::new(col.x + 10.0, y + 14.0, 44.0, 44.0) };
            if !typed && i.look.sun.is_none() {
                i.gfx.round(tile, i.look.r_md, th.bg);
                i.gfx.round_stroke(tile, i.look.r_md, th.line, 1.0);
            }
            i.gfx.text(&tile_label(d), tile, i.look.mono_at(if i.look.sun.is_some() { 14.0 } else { 10.0 }, 700).align(if typed { Align::Left } else { Align::Center }), if failed { th.faint.alpha(0.7) } else { th.text });
            let acts: &[(&str, &'static str)] = match d.state {
                "progress" => &[("Pause", "pause"), ("Cancel", "cancel")],
                "paused" => &[("Resume", "resume"), ("Cancel", "cancel")],
                "seeding" => &[("Stop seeding", "stopSeed")],
                "done" => &[("Open", "open"), ("Show in folder", "folder"), ("Hide in secret", "secret")],
                "failed" if d.url.starts_with("http") => &[("Retry", "retry")],
                _ => &[],
            };
            let act_y = if typed { line(0.5) - 14.0 } else { y + 22.0 };
            let edge = if typed { col.right() } else { col.right() - 10.0 };
            let mut right = edge;
            if typed && matches!(d.state, "done" | "failed") {
                i.sign(right - cell, line(0.5), "x", Hit::Page(PageHit::Dl("remove", d.id)), true, th.dim);
                right -= 3.0 * cell;
            } else if d.state == "done" || d.state == "failed" {
                let xr = R::new(right - 28.0, act_y, 28.0, 28.0);
                let h = Hit::Page(PageHit::Dl("remove", d.id));
                let hov = i.is_hover(&h);
                if hov {
                    i.gfx.round(xr, i.look.r_sm, th.press);
                }
                i.gfx.icon("close", xr.x + 7.0, xr.y + 7.0, 14.0, if hov { th.text } else { th.faint });
                i.hit(xr, h);
                right = xr.x - i.look.s1;
            }
            for (label, a) in acts.iter().rev() {
                right = row_action(i, right, act_y, label, PageHit::Dl(a, d.id));
            }
            let tx = tile.right() + if typed { cell } else { i.look.s3 };
            let tw = (right - i.look.s3 - tx).max(60.0);
            i.gfx.text_own(&d.name, if typed { R::new(tx, y, tw, ch) } else { R::new(tx, y + 13.0, tw, 22.0) }, i.look.body_strong, if failed { th.dim } else { th.text });
            let other = d.state == "done" && d.check == Some(Check::Other);
            i.gfx.text(&status_line(d), if typed { R::new(tx, line(1.0), edge - tx, ch) } else { R::new(tx, y + 35.0, tw, 18.0) }, i.look.small, if other { th.danger } else { th.faint });
            if d.state == "progress" || d.state == "paused" {
                let raw = if d.total > 0 { d.received as f32 / d.total as f32 } else { 0.0 };
                let pct = i.motion.tween(super::motion::Id::Dl(d.id), super::motion::Prop::Progress, raw, 600, super::motion::Ease::OutCubic);
                let bar = if typed { R::new(tx, line(2.0), edge - tx, ch) } else { R::new(tx, y + 59.0, edge - tx, 4.0) };
                if typed {
                    i.typed_load(bar, raw, d.state, d.speed);
                } else if !i.sun_meter(R::new(bar.x, bar.y - 1.0, bar.w, 6.0), pct, d.state == "paused", 1.0) {
                    i.gfx.round(bar, 2.0, i.look.track());
                }
                if pct > 0.0 && !typed && i.look.sun.is_none() {
                    i.gfx.round(R::new(bar.x, bar.y, (bar.w * pct.min(1.0)).max(4.0), 4.0), 2.0, if d.state == "paused" { th.faint } else { th.text });
                }
            }
            y += tall(d);
        }
    }
    i.gfx.unclip();
    i.page.max = (y + i.page.scroll - st.bottom() + 30.0).max(0.0);
    close_button(i, st);
}

fn draw_library(i: &mut Inner, st: R, s: &UiState) {
    let th = i.theme;
    let col = column(st, COL_W);
    i.gfx.clip(st);
    let mut y = st.y + i.look.s5 + 2.0 - i.page.scroll;
    let title_y = y;
    let about = "Newest first. Private tabs are never recorded.";
    y = if i.look.ascii() { i.typed_title_by(col, y, "History", about, i.choice_w("Clear history…") + 2.0 * i.cell().0) } else { title_block(i, col, y, "History", about) };
    if !s.history.is_empty() {
        let w = i.gfx.measure("Clear history…", i.look.body.align(Align::Center)) + 2.0 * i.look.s4;
        if i.look.ascii() {
            let right = i.typed_head(col).1;
            i.typed_button(right, title_y + i.cell().1 / 2.0, "Clear history…", PageHit::ClearHistory, th.text);
        } else {
            outline_button(i, col.right() - w - 48.0, title_y + 4.0, "Clear history…", PageHit::ClearHistory, false);
        }
    }
    let rows: Vec<(String, String, String, String)> =
        s.history.iter().map(|v| (v.url.clone(), v.title.clone(), v.day.clone(), v.time.clone())).collect();
    if rows.is_empty() {
        empty_state(i, R::new(col.x, y + 56.0, col.w, 200.0), "clock", "No history yet", "Pages you visit show up here, newest first.");
        i.gfx.unclip();
        i.page.max = 0.0;
        close_button(i, st);
        return;
    }
    let mut days: Vec<(String, Vec<(String, String, String)>)> = Vec::new();
    for (url, title, day, time) in rows {
        match days.last_mut() {
            Some((d, list)) if *d == day => list.push((url, title, time)),
            _ => days.push((day, vec![(url, title, time)])),
        }
    }
    let lo = i.look.clone();
    let row_h = if i.look.ascii() { 2.0 * i.cell().1 } else { 46.0 };
    for (day, list) in days {
        y += lo.s3;
        y = group_label(i, col, y, &day, 0);
        let card = R::new(col.x, y, col.w, list.len() as f32 * row_h);
        if card.bottom() >= st.y && card.y <= st.bottom() {
            i.boxed(card);
        }
        for (n, (url, title, time)) in list.into_iter().enumerate() {
            let r = R::new(card.x, y, card.w, row_h);
            y += row_h;
            if r.y > st.bottom() || r.bottom() < st.y {
                continue;
            }
            if n > 0 {
                i.between(card, r.y);
            }
            let open = Hit::Page(PageHit::Open(url.clone()));
            let rm = Hit::Page(PageHit::Forget(url.clone()));
            let hov = i.is_hover(&open) || i.is_hover(&rm);
            if hov {
                i.gfx.round(r.inset(4.0, 4.0), lo.r_md, th.hover);
            }
            let mut x = r.x + 18.0;
            i.gfx.text(&time, R::new(x, r.y, 48.0, row_h), lo.mono_at(11.5, 450), th.faint);
            x += 52.0;
            let host = super::host(&url);
            site_icon(i, R::new(x, r.y + (row_h - 18.0) / 2.0, 18.0, 18.0), &host);
            x += 30.0;
            let hf = lo.mono_at(11.5, 450);
            let hw = (i.gfx.measure(&host, hf) + 4.0).min(240.0);
            let hx = r.right() - 18.0 - hw - if hov { 30.0 } else { 0.0 };
            let name = if title.is_empty() { url.clone() } else { title };
            i.gfx.text_own(&name, R::new(x, r.y, (hx - lo.s4 - x).max(60.0), row_h), lo.body, th.text);
            i.gfx.text(&host, R::new(hx, r.y, hw, row_h), hf.align(Align::Right), th.faint);
            i.hit(r, open);
            if hov {
                let xr = R::new(r.right() - 42.0, r.y + 9.0, 28.0, 28.0);
                let xh = i.is_hover(&rm);
                if xh {
                    i.gfx.round(xr, lo.round(28.0), th.press);
                }
                i.gfx.icon("close", xr.x + 7.0, xr.y + 7.0, 14.0, if xh { th.text } else { th.dim });
                i.hit(xr, rm);
            }
        }
    }
    if !s.archived.is_empty() {
        y += lo.s3;
        y = group_label(i, col, y, "Archived", 0);
        let card = R::new(col.x, y, col.w, s.archived.len() as f32 * row_h);
        if card.bottom() >= st.y && card.y <= st.bottom() {
            i.boxed(card);
        }
        for (n, a) in s.archived.iter().enumerate() {
            let r = R::new(card.x, y, card.w, row_h);
            y += row_h;
            if r.y > st.bottom() || r.bottom() < st.y {
                continue;
            }
            if n > 0 {
                i.between(card, r.y);
            }
            let open = Hit::Page(PageHit::OpenUrl(a.url.clone()));
            let hov = i.is_hover(&open);
            if hov {
                i.gfx.round(r.inset(4.0, 4.0), lo.r_md, th.hover);
            }
            let mut x = r.x + 18.0;
            i.gfx.text(&a.when, R::new(x, r.y, 104.0, row_h), lo.mono_at(11.5, 450), th.faint);
            x += 108.0;
            let host = super::host(&a.url);
            site_icon(i, R::new(x, r.y + (row_h - 18.0) / 2.0, 18.0, 18.0), &host);
            x += 30.0;
            let hf = lo.mono_at(11.5, 450);
            let hw = (i.gfx.measure(&host, hf) + 4.0).min(240.0);
            let hx = r.right() - 18.0 - hw;
            let name = if a.title.is_empty() { a.url.clone() } else { a.title.clone() };
            i.gfx.text_own(&name, R::new(x, r.y, (hx - lo.s4 - x).max(60.0), row_h), lo.body, th.text);
            i.gfx.text(&host, R::new(hx, r.y, hw, row_h), hf.align(Align::Right), th.faint);
            i.hit(r, open);
        }
    }
    i.gfx.unclip();
    i.page.max = (y + i.page.scroll - st.bottom() + 30.0).max(0.0);
    close_button(i, st);
}

const BM_BUTTONS_W: f32 = 270.0;
fn bm_row_h(i: &Inner) -> f32 {
    if i.look.ascii() { 2.0 * i.cell().1 } else { 46.0 }
}

pub fn bm_search_rect(st: R, top: f32) -> R {
    let col = column(st, COL_W);
    R::new(col.x, st.y + top + 2.0 + 68.0, (col.w - BM_BUTTONS_W).max(140.0), 34.0)
}

fn bm_matches(q: &str, m: &super::UiMark) -> bool {
    let hay = format!("{} {}", m.title, m.url).to_lowercase();
    q.split_whitespace().all(|w| hay.contains(&w.to_lowercase()))
}

fn bm_groups<'a>(marks: &'a [super::UiMark], folders: &'a [String], q: &str) -> Vec<(&'a str, Vec<&'a super::UiMark>)> {
    let searching = !q.trim().is_empty();
    let pick = |folder: &str| -> Vec<&'a super::UiMark> { marks.iter().filter(|m| m.folder == folder && (!searching || bm_matches(q, m))).collect() };
    let mut out = Vec::new();
    let loose = pick("");
    if !loose.is_empty() {
        out.push(("", loose));
    }
    for f in folders {
        let rows = pick(f);
        if !searching || !rows.is_empty() {
            out.push((f.as_str(), rows));
        }
    }
    out
}

fn bm_drop(rows: &[DropRow], y: f32) -> Option<(String, Option<u64>)> {
    let n = rows.iter().position(|d| y >= d.r.y && y < d.r.bottom())?;
    let d = &rows[n];
    if d.id == 0 {
        return Some((d.folder.clone(), None));
    }
    if y < d.r.y + d.r.h / 2.0 {
        return Some((d.folder.clone(), Some(d.id)));
    }
    let next = rows[n + 1..].iter().find(|x| x.id != 0 && x.folder == d.folder).map(|x| x.id);
    Some((d.folder.clone(), next))
}

fn draw_bookmarks(i: &mut Inner, st: R, s: &UiState) {
    let th = i.theme;
    let col = column(st, COL_W);
    let q = super::wide_text(i.bm_edit);
    let q = q.trim().to_string();
    let sr = bm_search_rect(st, i.look.s5);
    let top = sr.bottom() + i.look.s3;
    let list = R::new(st.x, top, st.w, st.bottom() - top);
    let groups = bm_groups(&s.bookmarks, &s.bm_folders, &q);
    let total: usize = groups.iter().map(|g| g.1.len()).sum();
    let named = !s.bm_folders.is_empty();
    i.page.bm_rows.clear();

    i.gfx.clip(list);
    let mut y = top - i.page.scroll;
    if total == 0 && (!q.is_empty() || s.bm_folders.is_empty()) {
        let (head, hint) = if q.is_empty() {
            ("No bookmarks yet", "Press Ctrl+D, or the star in the address bar, to keep a page here. Import brings over what Chrome, Edge, Brave or Opera GX had.")
        } else {
            ("Nothing matches", "Try fewer words. The title and the address are searched.")
        };
        empty_state(i, R::new(col.x, top + 40.0, col.w, 200.0), if q.is_empty() { "star" } else { "search" }, head, hint);
        y = top;
    }
    let searching = !q.is_empty();
    let dragging = i.page.bm_drag.as_ref().filter(|d| d.moved).map(|d| d.id);
    let lo = i.look.clone();
    for (folder, rows) in &groups {
        if !folder.is_empty() || named {
            let label = if folder.is_empty() { "Unsorted" } else { folder };
            let h = R::new(col.x, y, col.w, 30.0);
            if h.bottom() >= top && h.y <= st.bottom() {
                let hit = Hit::Page(PageHit::BmFolder(folder.to_string()));
                let folded = i.page.bm_collapsed.contains(*folder) && !searching;
                let hov = i.is_hover(&hit);
                if hov {
                    i.gfx.round(h, lo.round(h.h), th.hover);
                }
                let (cx, cy) = (col.x + 12.0, y + 15.0);
                let c = if hov { th.dim } else { th.faint };
                if lo.ascii() {
                    let name = if folder.is_empty() { crate::lang::t(label) } else { (*folder).into() };
                    i.typed_section(col.x, col.right(), y + 6.0, &name, rows.len());
                    i.gfx.put(if folded { ">" } else { "v" }, col.x, cy, true, if hov { th.text } else { th.dim });
                } else if folded {
                    i.gfx.line(cx - 2.0, cy - 4.0, cx + 2.0, cy, c, 1.5);
                    i.gfx.line(cx + 2.0, cy, cx - 2.0, cy + 4.0, c, 1.5);
                } else {
                    i.gfx.line(cx - 4.0, cy - 2.0, cx, cy + 2.0, c, 1.5);
                    i.gfx.line(cx, cy + 2.0, cx + 4.0, cy - 2.0, c, 1.5);
                }
                if !lo.ascii() {
                    i.label(&format!("{label}  {}", rows.len()), R::new(col.x + 26.0, y + 7.0, col.w - 30.0, 16.0), if hov { th.dim } else { th.faint });
                }
                i.hit(h, hit);
                i.page.bm_rows.push(DropRow { r: h, folder: folder.to_string(), id: 0 });
            }
            y += 34.0;
        }
        if i.page.bm_collapsed.contains(*folder) && !searching {
            y += lo.s2;
            continue;
        }
        let card = R::new(col.x, y, col.w, rows.len().max(1) as f32 * bm_row_h(i));
        if card.bottom() >= top && card.y <= st.bottom() {
            i.boxed(card);
        }
        if rows.is_empty() {
            i.gfx.text("Empty. Drag a bookmark here, or use Move to folder.", R::new(card.x + 18.0, y, card.w - 36.0, bm_row_h(i)), lo.small, th.faint);
            y += bm_row_h(i);
        }
        for (n, m) in rows.iter().enumerate() {
            let r = R::new(card.x, y, card.w, bm_row_h(i));
            y += bm_row_h(i);
            if r.bottom() < top || r.y > st.bottom() {
                continue;
            }
            if n > 0 {
                i.between(card, r.y);
            }
            i.page.bm_rows.push(DropRow { r, folder: m.folder.clone(), id: m.id });
            let open = Hit::Page(PageHit::Bm(m.id));
            let rm = Hit::Page(PageHit::BmDel(m.id));
            let hov = i.is_hover(&open) || i.is_hover(&rm);
            let lifted = dragging == Some(m.id);
            if hov && !lifted {
                i.gfx.round(r.inset(4.0, 4.0), lo.r_md, th.hover);
            }
            let name = if m.title.is_empty() { m.url.clone() } else { m.title.clone() };
            let host = super::host(&m.url);
            let fade = if lifted { 0.4 } else { 1.0 };
            site_icon(i, R::new(r.x + 18.0, r.y + (bm_row_h(i) - 18.0) / 2.0, 18.0, 18.0), &host);
            let hf = lo.mono_at(11.5, 450);
            let hw = (i.gfx.measure(&host, hf) + 4.0).min(240.0);
            let hx = r.right() - 18.0 - hw - if hov { 30.0 } else { 0.0 };
            let tx = r.x + 48.0;
            i.gfx.text_own(&name, R::new(tx, r.y, (hx - lo.s4 - tx).max(60.0), bm_row_h(i)), lo.body, th.text.alpha(fade));
            i.gfx.text(&host, R::new(hx, r.y, hw, bm_row_h(i)), hf.align(Align::Right), th.faint.alpha(fade));
            i.hit(r, open);
            if hov && dragging.is_none() {
                let xr = R::new(r.right() - 42.0, r.y + (bm_row_h(i) - 28.0) / 2.0, 28.0, 28.0);
                let xh = i.is_hover(&rm);
                if xh {
                    i.gfx.round(xr, lo.round(28.0), th.press);
                }
                i.gfx.icon("close", xr.x + 7.0, xr.y + 7.0, 14.0, if xh { th.text } else { th.dim });
                i.hit(xr, rm);
            }
        }
        y += lo.s4;
    }
    if dragging.is_some()
        && let Some((folder, before)) = bm_drop(&i.page.bm_rows, i.mouse.1)
    {
        let rows = i.page.bm_rows.clone();
        let target = match before {
            Some(b) => rows.iter().find(|d| d.id == b).map(|d| d.r.y - 1.0),
            None => rows.iter().filter(|d| d.folder == folder && d.id != 0).map(|d| d.r.bottom() + 1.0).last(),
        };
        match target {
            Some(ly) => i.gfx.line(col.x + 12.0, ly, col.right() - 12.0, ly, th.text, 2.0),
            None => {
                if let Some(h) = rows.iter().find(|d| d.folder == folder && d.id == 0) {
                    i.gfx.round_stroke(h.r, i.look.round(h.r.h), th.text, 1.5);
                }
            }
        }
    }
    i.gfx.unclip();
    i.page.max = (y + i.page.scroll - st.bottom() + 30.0).max(0.0);

    let flash = i.page.flash.as_ref().filter(|(_, at)| at.elapsed().as_secs_f32() < 8.0).map(|(m, _)| m.clone());
    let sub = flash.unwrap_or_else(|| match s.bookmarks.len() {
        0 => "Ctrl+D, or the star in the address bar, adds one.".to_string(),
        1 => "1 bookmark. Ctrl+Shift+O opens this page.".to_string(),
        n => format!("{n} bookmarks. Ctrl+Shift+O opens this page."),
    });
    title_block(i, col, st.y + i.look.s5 + 2.0, "Bookmarks", &sub);
    let focused = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetFocus() } == i.bm_edit;
    i.gfx.clear(sr);
    if !i.sun_field(sr, 3.0, focused) {
        i.gfx.round(sr, i.look.round(sr.h), th.raise);
        i.gfx.round_stroke(sr, i.look.round(sr.h), if focused { th.text.alpha(0.45) } else { th.line }, if focused { 1.5 } else { 1.0 });
    }
    i.gfx.icon("search", sr.x + 12.0, sr.y + 10.0, 14.0, th.faint);
    if q.is_empty() && !focused {
        i.gfx.text("Search bookmarks", R::new(sr.x + 34.0, sr.y, sr.w - 44.0, sr.h), i.look.body, th.faint);
    }
    i.hit(sr, Hit::Page(PageHit::Find));
    let bf = i.look.body.align(Align::Center);
    let w_import = i.gfx.measure("Import…", bf) + 2.0 * i.look.s4;
    let w_folder = i.gfx.measure("New folder", bf) + 2.0 * i.look.s4;
    let by = sr.y + 2.0;
    let bx = outline_button(i, col.right() - w_import, by, "Import…", PageHit::BmImport, false).x;
    outline_button(i, bx - i.look.s2 - w_folder, by, "New folder", PageHit::BmNewFolder, false);
    close_button(i, st);
}

pub(super) struct ChangeBlock {
    version: String,
    date: String,
    lines: Vec<(String, u8)>,
}

const CHANGE_LINE: f32 = 21.0;

fn change_blocks(i: &Inner, w: f32) -> Vec<ChangeBlock> {
    let f = i.look.body;
    crate::changelog::releases()
        .into_iter()
        .map(|r| {
            let mut lines = Vec::new();
            for p in &r.intro {
                lines.extend(wrap_lines(i, p, f, w).into_iter().map(|l| (l, 0)));
                lines.push((String::new(), 3));
            }
            for it in &r.items {
                for (n, l) in wrap_lines(i, it, f, w - 16.0).into_iter().enumerate() {
                    lines.push((l, if n == 0 { 1 } else { 2 }));
                }
            }
            if lines.last().is_some_and(|l| l.1 == 3) {
                lines.pop();
            }
            ChangeBlock { version: r.version, date: r.date, lines }
        })
        .collect()
}

fn draw_changes(i: &mut Inner, st: R) {
    let th = i.theme;
    let lo = i.look.clone();
    let col = column(st, COL_W);
    let text_w = col.w - 36.0;
    if i.page.changes.as_ref().is_none_or(|(w, _)| (*w - text_w).abs() > 0.5) {
        let blocks = change_blocks(i, text_w);
        i.page.changes = Some((text_w, blocks));
    }
    let now = env!("LUMEN_VERSION");
    i.gfx.clip(st);
    let mut y = st.y + lo.s5 + 2.0 - i.page.scroll;
    y = title_block(i, col, y, "What's new", &format!("Lumen {now} · the changelog, built in"));
    let blocks = i.page.changes.take().map(|(w, b)| (w, b)).unwrap_or((text_w, Vec::new()));
    for b in &blocks.1 {
        let label = if b.date.is_empty() { b.version.clone() } else { format!("{} · {}", b.version, b.date) };
        let label = if b.version == now { format!("{label} · this version") } else { label };
        let card_h = 28.0 + b.lines.len() as f32 * CHANGE_LINE - b.lines.iter().filter(|l| l.1 == 3).count() as f32 * (CHANGE_LINE - 8.0);
        if y + 28.0 + card_h >= st.y && y <= st.bottom() {
            if lo.ascii() {
                i.typed_section(col.x, col.right(), y, &label, 0);
            } else {
                i.label(&label, R::new(col.x + 4.0, y, col.w, 18.0), if b.version == now { th.text } else { th.faint });
            }
            let card = R::new(col.x, y + 26.0, col.w, card_h);
            i.boxed(card);
            let mut ly = card.y + 14.0;
            for (text, kind) in &b.lines {
                match kind {
                    3 => {
                        ly += 8.0;
                        continue;
                    }
                    1 => {
                        i.gfx.circle(card.x + 22.0, ly + CHANGE_LINE / 2.0, 2.0, th.dim);
                        i.gfx.text_own(text, R::new(card.x + 34.0, ly, text_w - 16.0, CHANGE_LINE), lo.body, th.text);
                    }
                    2 => i.gfx.text_own(text, R::new(card.x + 34.0, ly, text_w - 16.0, CHANGE_LINE), lo.body, th.text),
                    _ => i.gfx.text_own(text, R::new(card.x + 18.0, ly, text_w, CHANGE_LINE), lo.body, th.dim),
                }
                ly += CHANGE_LINE;
            }
        }
        y += 26.0 + card_h + lo.s5;
    }
    i.page.changes = Some(blocks);
    i.gfx.unclip();
    i.page.max = (y + i.page.scroll - st.bottom() + 30.0).max(0.0);
    close_button(i, st);
}

pub fn bug_story_rect(st: R, s5: f32) -> R {
    let col = column(st, COL_W);
    R::new(col.x, st.y + s5 + 2.0 + 74.0 + 40.0 + 22.0, col.w, 44.0)
}

fn draw_bugreport(i: &mut Inner, st: R, s: &UiState) {
    let th = i.theme;
    let lo = i.look.clone();
    let col = column(st, COL_W);
    let story = super::wide_text(i.bug_edit);
    let flash = i.page.flash.as_ref().filter(|(_, at)| at.elapsed().as_secs_f32() < 8.0).map(|(m, _)| m.clone());
    let sub = flash.unwrap_or_else(|| "Read it all, then send it".to_string());
    let numbers = s.bug_kind == "numbers";
    let mut y = title_block(i, col, st.y + lo.s5 + 2.0, if numbers { "Share your numbers" } else { "Report a problem" }, &sub);
    let why = if numbers {
        "Lumen's own speed, memory, crash and feature counts, to help make it better. Nothing leaves this PC until you press Send, and then only the text below. No addresses, no site names, no page titles."
    } else {
        "Nothing leaves this PC until you press Send, and then only the text below, to zemo's inbox. It holds no addresses, no page titles and nothing typed into pages."
    };
    i.gfx.text_wrap(
        why,
        R::new(col.x + 4.0, y - 4.0, col.w - 8.0, 36.0),
        lo.small,
        th.faint,
    );
    y += 40.0;
    i.label(if numbers { "A note, if you like" } else { "What happened" }, R::new(col.x + 4.0, y, col.w, 16.0), th.faint);
    let field = bug_story_rect(st, lo.s5);
    let focused = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetFocus() } == i.bug_edit;
    i.gfx.clear(field);
    if !i.sun_field(field, 3.0, focused) {
        i.gfx.round(field, lo.r_card, th.raise);
        i.gfx.round_stroke(field, lo.r_card, if focused { th.text.alpha(0.45) } else { th.line }, if focused { 1.5 } else { 1.0 });
    }
    if story.is_empty() && !focused {
        let hint = if numbers { "How you use Lumen, what feels slow, or nothing at all" } else { "What you did, what you expected, what Lumen did instead" };
        i.gfx.text(hint, R::new(field.x + 16.0, field.y, field.w - 32.0, field.h), lo.body, th.faint);
    }
    i.hit(field, Hit::Page(PageHit::Find));
    y = field.bottom() + lo.s3;
    let mut x = col.x;
    let sent = s.bug_sent;
    x = outline_button(i, x, y, if sent { "Sent" } else { "Send to zemo" }, PageHit::BugSend, true).right() + lo.s2;
    if sent {
        let r = R::new(col.x, y, x - lo.s2 - col.x, 30.0);
        i.gfx.round(r, lo.round(30.0), th.raise.alpha(0.55));
    }
    x = outline_button(i, x, y, "Copy report", PageHit::BugCopy, false).right() + lo.s2;
    outline_button(i, x, y, "Save report", PageHit::BugSave, false);
    y += 30.0 + lo.s4;

    let below = R::new(st.x, y - 4.0, st.w, (st.bottom() - y + 4.0).max(0.0));
    i.gfx.clip(below);
    let top = y;
    let mut y = top - i.page.scroll;
    let mono = lo.mono_at(12.0, 450);
    let text = s.bug_report.as_deref().map(|r| crate::bugreport::with_story(r, &story)).unwrap_or_else(|| "Gathering…".to_string());
    let w = col.w - 36.0;
    if i.page.bug_lines.as_ref().is_none_or(|(bw, n, _)| (*bw - w).abs() > 0.5 || *n != text.len()) {
        let lines: Vec<String> = text.lines().flat_map(|l| if l.trim().is_empty() { vec![String::new()] } else { wrap_lines(i, l, mono, w) }).collect();
        i.page.bug_lines = Some((w, text.len(), lines));
    }
    let lines = i.page.bug_lines.as_ref().map(|b| b.2.clone()).unwrap_or_default();
    const LINE: f32 = 19.0;
    let card = R::new(col.x, y, col.w, 28.0 + lines.len() as f32 * LINE);
    i.boxed(card);
    for (n, l) in lines.iter().enumerate() {
        let ly = card.y + 14.0 + n as f32 * LINE;
        if ly + LINE < below.y || ly > st.bottom() {
            continue;
        }
        i.gfx.text_own(l, R::new(card.x + 18.0, ly, w, LINE), mono, if n == 0 { th.text } else { th.dim });
    }
    y = card.bottom() + lo.s5;
    i.gfx.unclip();
    i.page.max = (y + i.page.scroll - st.bottom() + 30.0).max(0.0);
    close_button(i, st);
}

pub(super) fn section_icon(name: &str) -> &'static str {
    match name {
        "General" => "globe",
        "Appearance" => "palette",
        "Fonts" => "type",
        "Layout" => "grid",
        "Clock and new tab" => "clock",
        "Sidebar" => "sidebar",
        "Shape" => "shapes",
        "Motion" => "wind",
        "Search" => "search",
        "Translation" => "languages",
        "Performance" => "zap",
        "Passwords" => "key",
        "Site permissions" => "lock",
        "AI agent" => "bot",
        "Privacy" => "shield",
        "Backup and sync" => "reload",
        "Keys" => "keyboard",
        "About" => "info",
        _ => "sliders",
    }
}

pub fn set_search_rect(st: R) -> R {
    R::new(st.x + 14.0, st.y + 90.0, SET_NAV_W - 28.0, 34.0)
}

const SET_NAV_W: f32 = 224.0;
const SET_HEAD_H: f32 = 26.0;
const FLASH_MS: u128 = 4_000;

fn section_at(sections: &[f32], scroll: f32, max: f32, picked: Option<(usize, f32)>) -> usize {
    match picked {
        Some((n, at)) if at == scroll => n,
        _ if max > 0.0 && scroll >= max - 1.0 => sections.len().saturating_sub(1),
        _ => sections.iter().rposition(|y| *y <= scroll + 30.0).unwrap_or(0),
    }
}

fn keep_hits_in(i: &mut Inner, from: usize, view: R) {
    for (r, _) in &mut i.hits[from..] {
        if r.bottom() < view.y || r.y > view.bottom() {
            *r = R::new(r.x, r.y, r.w, 0.0);
            continue;
        }
        let (top, bottom) = (r.y.max(view.y), r.bottom().min(view.bottom()));
        *r = R::new(r.x, top, r.w, (bottom - top).max(0.0));
    }
}

pub(super) fn draw_flash(i: &mut Inner, body: R) {
    i.told("notice", |i| draw_flash_card(i, body));
}

fn draw_flash_card(i: &mut Inner, body: R) {
    let Some((msg, at)) = i.page.flash.clone() else { return };
    let Some(left) = FLASH_MS.checked_sub(at.elapsed().as_millis()).filter(|ms| *ms > 0) else {
        i.page.flash = None;
        return;
    };
    let th = i.theme;
    let f = i.look.font(13.0, 500);
    let room = (body.w - 80.0).max(120.0);
    let text_w = i.gfx.measure(&msg, f).min(room - 36.0);
    let lines = i.gfx.lines(&msg, f, text_w + 1.0) as f32;
    let (w, h) = (text_w + 36.0, 18.0 * lines + 18.0);
    let r = R::new(body.x + (body.w - w) / 2.0, body.bottom() - h - 20.0, w, h);
    let rad = i.look.round(36.0);
    if !i.note_sheet(r) {
        i.floats.push((r, rad));
        i.gfx.round(r, rad, th.pill);
    }
    i.gfx.text_wrap(&msg, R::new(r.x + 18.0, r.y + 9.0, text_w + 1.0, h - 18.0), f, th.pill_ink);
    unsafe {
        windows::Win32::UI::WindowsAndMessaging::SetTimer(Some(i.hwnd), super::TIMER_FLASH, left as u32 + 20, None);
    }
}

fn item_words(it: &Item) -> String {
    use Item::*;
    match it {
        Seg(_, l, h, o) | Pick(_, l, h, o) => format!("{l} {h} {}", o.iter().map(|(_, n)| *n).collect::<Vec<_>>().join(" ")),
        Toggle(_, l, h) | Range(_, l, h, _, _) | Fonts(_, l, h) | Text(_, l, h) => format!("{l} {h}"),
        Button(l, h, b, _) => format!("{l} {h} {b}"),
        Reset(_, l) => l.to_string(),
        Colors => "look signal glass precise ascii sundial wall rosa ochre agave chalk colours colors palette accent".into(),
        Themes => "saved looks themes export import".into(),
        Wallpaper => "wallpaper image picture background".into(),
        DownloadDir => "download folder where files go save".into(),
        Layout => "layout vertical horizontal sidebar toolbar".into(),
        Engine => format!("search engine {}", ENGINES.iter().map(|(n, _)| *n).collect::<Vec<_>>().join(" ")),
        Keys => format!("keys keyboard shortcuts {}", KEYS.iter().map(|(n, k)| format!("{n} {k}")).collect::<Vec<_>>().join(" ")),
        KeePass => "keepass kdbx passwords vault".into(),
        Sync => "sync synchronize other pc computer folder cloud passphrase devices".into(),
        AgentSetup => "agent mcp setup lumen-agent claude".into(),
        SitePerms => "site permissions camera microphone location notifications".into(),
        DefaultBrowser => "default browser windows".into(),
        PopupSites => "pop-ups popups popup sites allowed trusted window".into(),
        RedirectSites => "redirects redirect sites allowed trusted away".into(),
        Update => "check for updates update version newest upgrade".into(),
    }
}

fn local_words(it: &Item) -> String {
    use crate::lang::t;
    use Item::*;
    let hint = match it {
        Seg(_, _, h, _) | Pick(_, _, h, _) | Toggle(_, _, h) | Range(_, _, h, _, _) | Fonts(_, _, h) | Text(_, _, h) | Button(_, h, _, _) => h,
        _ => "",
    };
    format!("{} {}", t(&pal_label(it)), t(hint))
}

// Few touch these: they wait behind "Advanced". A search finds them all the same.
fn folded(it: &Item) -> bool {
    matches!(it, Item::Toggle(k, _, _) if k.starts_with("webview_"))
}

fn opened(it: Item, open: bool) -> Item {
    match it {
        Item::Button(label, hint, _, PageHit::Advanced) if open => Item::Button(label, hint, "Hide", PageHit::Advanced),
        it => it,
    }
}

pub(super) fn item_matches(q: &str, section: &str, it: &Item) -> bool {
    let hay = format!("{section} {} {} {}", crate::lang::t(section), item_words(it), local_words(it)).to_lowercase();
    q.split_whitespace().all(|w| hay.contains(&w.to_lowercase()))
}

pub(super) fn pal_label(it: &Item) -> String {
    use Item::*;
    match it {
        Seg(_, l, _, _) | Pick(_, l, _, _) | Toggle(_, l, _) | Range(_, l, _, _, _) | Fonts(_, l, _) | Text(_, l, _) => l.to_string(),
        Button(l, _, _, _) | Reset(_, l) => l.to_string(),
        Colors => "Look".into(),
        Themes => "Saved themes".into(),
        Wallpaper => "Wallpaper".into(),
        DownloadDir => "Download folder".into(),
        Layout => "Layout".into(),
        Engine => "Search engine".into(),
        Keys => "Keyboard shortcuts".into(),
        KeePass => "KeePass".into(),
        Sync => "Sync with your other PCs".into(),
        AgentSetup => "Agent setup".into(),
        SitePerms => "Site permissions".into(),
        DefaultBrowser => "Default browser".into(),
        PopupSites => "Sites allowed to open pop-ups".into(),
        RedirectSites => "Sites allowed to redirect".into(),
        Update => "Check for updates".into(),
    }
}

fn draw_settings(i: &mut Inner, st: R, s: &UiState) {
    let th = i.theme;
    let lo = i.look.clone();
    let typed = super::wide_text(i.set_edit);
    let q = typed.trim();
    let searching = !q.is_empty();
    let schema: Vec<(&'static str, Vec<Item>)> =
        settings_schema(i.look.style)
            .into_iter()
            .map(|(name, items)| (name, items.into_iter().filter(|it| if searching { item_matches(q, name, it) } else { i.advanced || !folded(it) }).map(|it| opened(it, i.advanced)).collect()))
            .collect();
    let nav = R::new(st.x, st.y, SET_NAV_W, st.h);
    let build = env!("LUMEN_BUILD").split_whitespace().next().unwrap_or("");
    let head = if lo.ascii() { 74.0 } else { 0.0 };
    if lo.ascii() {
        i.typed_title(R::new(st.x + 16.0, st.y, st.w - 32.0, st.h), st.y + lo.s5 + 2.0, "Settings", &format!("Lumen {}  {build}", env!("LUMEN_VERSION")));
    } else {
        i.gfx.line(nav.right(), st.y + lo.s4, nav.right(), st.bottom() - lo.s4, th.line, 1.0);
        i.big_title("Settings", R::new(nav.x + 24.0, nav.y + 26.0, nav.w - 32.0, 36.0), lo.font(26.0, 700));
        i.label(&format!("Lumen {} · {build}", env!("LUMEN_VERSION")), R::new(nav.x + 24.0, nav.y + 64.0, nav.w - 32.0, 16.0), th.faint);
    }
    let body = R::new(nav.right() + 1.0, st.y + head, st.w - nav.w - 1.0, st.h - head);
    let col = R::new(body.x + 40.0, body.y, (body.w - 96.0).clamp(160.0, 720.0), body.h);
    let pad = if i.look.ascii() || i.look.sun.is_some() { 0.0 } else { 18.0 };
    let inner = |r: R| R::new(r.x + pad, r.y, r.w - 2.0 * pad, r.h);
    let mark = i.hits.len();
    i.gfx.measure_only(true);
    let heights: Vec<Vec<f32>> = schema
        .iter()
        .map(|(_, items)| items.iter().map(|it| draw_item(i, it, R::new(inner(col).x, 0.0, inner(col).w, 54.0), s) + if lo.ascii() { 0.0 } else { 1.0 }).collect())
        .collect();
    i.gfx.measure_only(false);
    i.hits.truncate(mark);
    let mut sections = Vec::with_capacity(schema.len());
    let mut total = 0.0;
    for hs in &heights {
        sections.push(total);
        if !hs.is_empty() {
            total += SET_HEAD_H + hs.iter().sum::<f32>() + 10.0 + 30.0;
        }
    }
    i.page.max = (total + 54.0 - body.h).max(0.0);
    if let Some(n) = i.page.nav_to.take()
        && let Some(y) = sections.get(n)
    {
        i.page.scroll = y.min(i.page.max);
        i.page.nav_at = Some((n, i.page.scroll));
    }
    i.page.scroll = i.page.scroll.clamp(0.0, i.page.max);
    let picked = i.page.nav_at.filter(|(_, at)| *at == i.page.scroll).map(|(n, _)| n);
    let current = if searching { picked.unwrap_or(usize::MAX) } else { section_at(&sections, i.page.scroll, i.page.max, i.page.nav_at) };

    let sr = set_search_rect(st);
    let focused = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetFocus() } == i.set_edit;
    i.gfx.clear(sr);
    if !i.sun_field(sr, 3.0, focused) {
        i.gfx.round(sr, lo.round(sr.h), if focused || !typed.is_empty() { th.solid(th.raise) } else { th.raise });
        i.gfx.round_stroke(sr, lo.round(sr.h), if focused { th.text.alpha(0.45) } else { th.line }, if focused { 1.5 } else { 1.0 });
    }
    i.gfx.icon("search", sr.x + 12.0, sr.y + 10.0, 14.0, th.faint);
    if typed.is_empty() && !focused {
        i.gfx.text("Search settings", R::new(sr.x + 34.0, sr.y, sr.w - 44.0, sr.h), lo.body, th.faint);
    }
    i.hit(sr, Hit::Page(PageHit::Find));
    let nav_top = sr.bottom() + 12.0;
    let step = if lo.ascii() { i.cell().1 } else { ((st.bottom() - 12.0 - nav_top) / schema.len() as f32).clamp(24.0, 34.0) };
    for (n, (name, items)) in schema.iter().enumerate() {
        let r = R::new(nav.x + lo.s3, nav_top + n as f32 * step, nav.w - 2.0 * lo.s3, if lo.ascii() { step } else { step - 2.0 });
        let h = Hit::Page(PageHit::Nav(n));
        let on = n == current;
        let empty = items.is_empty();
        if on {
            i.gfx.round(r, lo.round(r.h), th.pill);
        } else if i.is_hover(&h) && !empty {
            i.gfx.round(r, lo.round(r.h), th.hover);
        }
        let ink = if on { th.pill_ink } else if empty { th.faint.alpha(0.6) } else { th.dim };
        if lo.ascii() {
            i.gfx.text(name, R::new(r.x + 8.0, r.y, r.w - 16.0, r.h), if on { lo.body_strong } else { lo.body }, if on || empty { ink } else { th.text });
        } else {
            i.gfx.icon(section_icon(name), r.x + 12.0, r.y + (r.h - 16.0) / 2.0, 16.0, ink.alpha(if on { 1.0 } else { 0.85 }));
            i.gfx.text(name, R::new(r.x + 38.0, r.y, r.w - 44.0, r.h), lo.body, ink);
        }
        i.hit(r, h);
    }

    let credit = R::new(nav.x + lo.s3 + 12.0, st.bottom() - 60.0, nav.w - 2.0 * lo.s3 - 12.0, 22.0);
    let last = nav_top + schema.len() as f32 * step;
    if s.settings.show_credit && credit.y > last + 8.0 {
        let f = lo.font(11.0, 450);
        let lead = "made by ";
        let lw = i.gfx.measure(lead, f);
        let nw = i.gfx.measure("zemo", f);
        i.gfx.text(lead, R::new(credit.x, credit.y, lw + 2.0, credit.h), f, th.faint.alpha(0.8));
        let name = R::new(credit.x + lw, credit.y, nw + 2.0, credit.h);
        let h = Hit::Page(PageHit::OpenTab(PORTFOLIO));
        let hov = i.is_hover(&h);
        i.gfx.text("zemo", name, f, if hov { th.text } else { th.faint.alpha(0.8) });
        if hov {
            let y = name.y + name.h / 2.0 + 7.0;
            i.gfx.line(name.x, y, name.x + nw, y, th.text, 1.0);
        }
        i.hit(name, h);
        let lead = "juggled by big ";
        let y2 = credit.y + 20.0;
        let lw = i.gfx.measure(lead, f);
        i.gfx.text(lead, R::new(credit.x, y2, lw + 2.0, credit.h), f, th.faint.alpha(0.8));
        let h = Hit::Page(PageHit::BigC);
        let hov = i.is_hover(&h);
        let t = i.motion.tween(super::motion::Id::Named("big-c"), super::motion::Prop::Progress, if hov { 1.0 } else { 0.0 }, 320, super::motion::Ease::OutCubic);
        let shown = &"Claude"[..1 + (t * 5.0).round() as usize];
        let full = i.gfx.measure("Claude", f);
        i.gfx.text(shown, R::new(credit.x + lw, y2, full + 4.0, credit.h), f, if hov { th.text } else { th.faint.alpha(0.8) });
        let cw = if hov { full } else { i.gfx.measure("C", f) };
        i.hit(R::new(credit.x + lw, y2, cw + 2.0, credit.h), h);
    }

    i.gfx.clip(body);
    let first_row = i.hits.len();
    let mut y = body.y + if lo.ascii() { 10.0 } else { 34.0 } - i.page.scroll;
    if searching && schema.iter().all(|(_, items)| items.is_empty()) {
        empty_state(i, R::new(col.x, y + 40.0, col.w, 200.0), "search", "Nothing matches", "Try fewer words, or another name for it.");
    }
    for ((name, items), hs) in schema.iter().zip(heights) {
        if items.is_empty() {
            continue;
        }
        if lo.ascii() {
            i.typed_section(col.x, col.right(), y, &crate::lang::t(name), 0);
        } else {
            i.section(name, 0, col, y, 18.0);
        }
        y += SET_HEAD_H;
        let card_h: f32 = hs.iter().sum::<f32>() + 10.0;
        let card = R::new(col.x, y, col.w, card_h);
        if card.bottom() >= body.y && card.y <= body.bottom() {
            i.boxed(card);
        }
        y += 5.0;
        for (n, (it, h)) in items.iter().zip(hs.iter()).enumerate() {
            if y + h >= body.y && y <= body.bottom() || i.walked() {
                draw_item(i, it, R::new(inner(col).x, y, inner(col).w, 54.0), s);
            }
            y += h;
            if !lo.ascii() && n + 1 < items.len() && !matches!(it, Item::Keys) {
                i.gfx.line(card.x + 1.0, y - 1.0, card.right() - 1.0, y - 1.0, th.line, 1.0);
            }
        }
        y += 5.0 + 30.0;
    }
    i.gfx.unclip();
    keep_hits_in(i, first_row, body);
    draw_flash(i, body);
    close_button(i, st);
}

#[derive(Clone, Copy)]
enum PermTarget<'a> {
    Site(&'a str, &'a str),
    Default(&'static str),
}

fn perm_chips(i: &mut Inner, right: f32, cy: f32, target: PermTarget<'_>, cur: Option<bool>) -> f32 {
    // Autoplay has nobody to ask: without an answer the site follows the setting.
    let unset = |label: &'static str| if label == "Ask" && matches!(target, PermTarget::Site(_, kind) if crate::sites::follows_settings(kind)) { "Default" } else { label };
    let th = i.theme;
    let lo = i.look.clone();
    let f = lo.font(12.5, 450).align(Align::Center);
    let opts: &[(&'static str, Option<bool>)] =
        if matches!(target, PermTarget::Site(..)) { &[("Allow", Some(true)), ("Block", Some(false)), ("Ask", None)] } else { &[("Block", Some(false)), ("Ask", None)] };
    let widths: Vec<f32> = opts.iter().map(|(l, _)| i.gfx.measure(unset(l), f) + 22.0).collect();
    let total: f32 = widths.iter().sum::<f32>() + 4.0;
    if lo.ascii() {
        let left = right - opts.iter().map(|(l, _)| i.choice_w(unset(l)) + 2.0 * i.cell().0).sum::<f32>() + 2.0 * i.cell().0;
        let mut x = left;
        for (label, v) in opts {
            let hit = match target {
                PermTarget::Site(origin, kind) => PageHit::SitePerm(origin.to_string(), kind.to_string(), label),
                PermTarget::Default(kind) => PageHit::PermDefault(kind, if *label == "Block" { "block" } else { "ask" }),
            };
            x = i.typed_choice(x, cy, unset(label), *v == cur, hit) + 2.0 * i.cell().0;
        }
        return left;
    }
    let sun = lo.sun.is_some();
    let total = if sun { total - 4.0 + SUN_GAP * (opts.len() as f32 - 1.0) } else { total };
    let pill = R::new(right - total, cy - 15.0, total, 30.0);
    if !sun {
        i.gfx.round(pill, lo.round(30.0), th.bg);
        i.gfx.round_stroke(pill, lo.round(30.0), th.line, 1.0);
    }
    let mut x = pill.x + if sun { 0.0 } else { 2.0 };
    for ((label, v), w) in opts.iter().zip(widths) {
        let r = R::new(x, pill.y + 2.0, w, 26.0);
        let h = Hit::Page(match target {
            PermTarget::Site(origin, kind) => PageHit::SitePerm(origin.to_string(), kind.to_string(), label),
            PermTarget::Default(kind) => PageHit::PermDefault(kind, if *label == "Block" { "block" } else { "ask" }),
        });
        let on = *v == cur;
        if sun {
            i.gfx.tell(|| super::access::Note::Choice(on));
            i.sun_choice(r, unset(label), on, h);
            x += w + SUN_GAP;
            continue;
        }
        if on {
            i.gfx.round(r, lo.round(26.0), th.pill);
        } else if i.is_hover(&h) {
            i.gfx.round(r, lo.round(26.0), th.hover);
        }
        i.gfx.text(unset(label), r, f, if on { th.pill_ink } else { th.dim });
        i.gfx.tell(|| super::access::Note::Choice(on));
        i.hit(r, h);
        x += w;
    }
    pill.x
}

fn chip_state(v: crate::sites::Verdict) -> Option<bool> {
    match v {
        crate::sites::Verdict::Allow => Some(true),
        crate::sites::Verdict::Block => Some(false),
        crate::sites::Verdict::Ask => None,
    }
}

pub(super) fn rows_card(i: &mut Inner, col: R, y: f32, rows: usize, row: f32) -> R {
    let th = i.theme;
    let card = R::new(col.x, y, col.w, rows.max(1) as f32 * row);
    if i.look.ascii() {
        return card;
    }
    i.boxed(card);
    for n in 1..rows {
        let ly = y + n as f32 * row;
        i.gfx.line(card.x + 1.0, ly, card.right() - 1.0, ly, th.line, 1.0);
    }
    card
}

fn draw_sites(i: &mut Inner, st: R, s: &UiState) {
    let th = i.theme;
    let lo = i.look.clone();
    let col = column(st, COL_W);
    i.gfx.clip(st);
    let mut y = st.y + lo.s5 + 2.0 - i.page.scroll;
    let origins: Vec<&str> = {
        let mut o: Vec<&str> = s.rules.iter().map(|(o, _, _)| o.as_str()).collect();
        o.dedup();
        o
    };
    let sub = if origins.is_empty() && s.zooms.is_empty() {
        "How sites behave, and what to do about one in particular.".to_string()
    } else {
        format!("{} sites with answers · {} at their own zoom", origins.len(), s.zooms.len())
    };
    y = title_block(i, col, y, "Site settings", &sub);
    const ROW: f32 = 50.0;
    let pad = if i.look.ascii() || i.look.sun.is_some() { 0.0 } else { 18.0 };
    let inner = |r: R| R::new(r.x + pad, r.y, r.w - 2.0 * pad, r.h);

    y = group_label(i, col, y, "Pages open at", 0);
    let range = Item::Range(
        "default_zoom",
        "Default zoom",
        "Every site follows this unless it has a zoom of its own. Ctrl++ and Ctrl+- set one; the chip in the address bar takes it back to 100%.",
        Scale::Steps(ZOOM_STOPS),
        "%",
    );
    let mark = i.hits.len();
    i.gfx.measure_only(true);
    let h = draw_item(i, &range, R::new(inner(col).x, 0.0, inner(col).w, 54.0), s);
    i.gfx.measure_only(false);
    i.hits.truncate(mark);
    rows_card(i, col, y, 1, h + 10.0);
    draw_item(i, &range, R::new(inner(col).x, y + 5.0, inner(col).w, 54.0), s);
    y += h + 10.0 + lo.s5;

    y = group_label(i, col, y, "When a site has no answer", 0);
    let kinds = || crate::sites::KINDS.iter().filter(|k| !crate::sites::follows_settings(k.key));
    let card = rows_card(i, col, y, kinds().count(), ROW);
    for (n, kind) in kinds().enumerate() {
        let r = R::new(card.x, y + n as f32 * ROW, card.w, ROW);
        if r.y > st.bottom() || r.bottom() < st.y {
            continue;
        }
        let cur = chip_state(crate::sites::default_for(&s.settings.perm_defaults, kind.key));
        i.gfx.text(kind.label, R::new(r.x + 18.0, r.y, r.w * 0.5, ROW), lo.font(13.0, 500), th.text);
        perm_chips(i, r.right() - 14.0, r.y + ROW / 2.0, PermTarget::Default(kind.key), cur);
    }
    y = card.bottom() + lo.s5;

    y = group_label(i, col, y, "Answers remembered", origins.len());
    if origins.is_empty() {
        let card = rows_card(i, col, y, 1, 64.0);
        i.gfx.text_wrap(
            "No site has an answer yet. When a site asks for your camera, location or similar, the answer is remembered here and can be changed.",
            R::new(card.x + 18.0, card.y + 14.0, card.w - 36.0, 40.0),
            lo.small,
            th.faint,
        );
        y = card.bottom() + lo.s3;
    }
    for origin in origins {
        let answers: Vec<(&str, bool)> = s.rules.iter().filter(|(o, _, _)| o == origin).map(|(_, k, a)| (k.as_str(), *a)).collect();
        let card = rows_card(i, col, y, answers.len() + 1, ROW);
        if card.bottom() >= st.y && card.y <= st.bottom() {
            let host = super::host(origin);
            site_icon(i, R::new(card.x + 18.0, y + (ROW - 18.0) / 2.0, 18.0, 18.0), &host);
            i.gfx.text(&host, R::new(card.x + 48.0, y, card.w * 0.5, ROW), lo.body_strong, th.text);
            let right = row_action(i, card.right() - 12.0, y + (ROW - 28.0) / 2.0, "Clear data", PageHit::SiteClear(origin.to_string()));
            row_action(i, right, y + (ROW - 28.0) / 2.0, "Reset all", PageHit::SiteReset(origin.to_string()));
            for (n, (kind, allow)) in answers.iter().enumerate() {
                let r = R::new(card.x, y + (n + 1) as f32 * ROW, card.w, ROW);
                i.gfx.text(&crate::sites::label(kind), R::new(r.x + 48.0, r.y, r.w * 0.5, ROW), lo.body, th.dim);
                perm_chips(i, r.right() - 14.0, r.y + ROW / 2.0, PermTarget::Site(origin, kind), Some(*allow));
            }
        }
        y = card.bottom() + lo.s3;
    }
    y += lo.s5 - lo.s3;

    y = group_label(i, col, y, "Zoom by site", s.zooms.len());
    let card = rows_card(i, col, y, s.zooms.len(), ROW);
    if s.zooms.is_empty() {
        i.gfx.text("Every site opens at the default zoom.", R::new(card.x + 18.0, y, card.w - 36.0, ROW), lo.small, th.faint);
    }
    for (n, (host, pct)) in s.zooms.iter().enumerate() {
        let r = R::new(card.x, y + n as f32 * ROW, card.w, ROW);
        if r.y > st.bottom() || r.bottom() < st.y {
            continue;
        }
        site_icon(i, R::new(r.x + 18.0, r.y + (ROW - 18.0) / 2.0, 18.0, 18.0), host);
        i.gfx.text(host, R::new(r.x + 48.0, r.y, r.w * 0.6, ROW), lo.body, th.text);
        let left = row_action(i, r.right() - 12.0, r.y + (ROW - 28.0) / 2.0, "Reset", PageHit::SiteZoom(host.clone()));
        i.gfx.text(&format!("{pct}%"), R::new(left - 80.0, r.y, 72.0, ROW), lo.mono_at(12.0, 500).align(Align::Right), th.dim);
    }
    y = card.bottom() + lo.s5;

    if !s.settings.never_remember.is_empty() {
        y = group_label(i, col, y, "Never remembered", s.settings.never_remember.len());
        let card = rows_card(i, col, y, s.settings.never_remember.len(), ROW);
        for (n, host) in s.settings.never_remember.iter().enumerate() {
            let r = R::new(card.x, y + n as f32 * ROW, card.w, ROW);
            if r.y > st.bottom() || r.bottom() < st.y {
                continue;
            }
            site_icon(i, R::new(r.x + 18.0, r.y + (ROW - 18.0) / 2.0, 18.0, 18.0), host);
            i.gfx.text_own(host, R::new(r.x + 48.0, r.y, r.w * 0.6, ROW), lo.body, th.text);
            row_action(i, r.right() - 12.0, r.y + (ROW - 28.0) / 2.0, "Remember it again", PageHit::SiteRemember(host.clone()));
        }
        y = card.bottom() + lo.s5;
    }

    if !s.hidden.is_empty() {
        y = group_label(i, col, y, "Things you hid", s.hidden.iter().map(|(_, n)| n).sum());
        let card = rows_card(i, col, y, s.hidden.len(), ROW);
        for (n, (site, count)) in s.hidden.iter().enumerate() {
            let r = R::new(card.x, y + n as f32 * ROW, card.w, ROW);
            if r.y > st.bottom() || r.bottom() < st.y {
                continue;
            }
            site_icon(i, R::new(r.x + 18.0, r.y + (ROW - 18.0) / 2.0, 18.0, 18.0), site);
            i.gfx.text_own(site, R::new(r.x + 48.0, r.y, r.w * 0.6, ROW), lo.body, th.text);
            let left = row_action(i, r.right() - 12.0, r.y + (ROW - 28.0) / 2.0, "Show again", PageHit::SiteShow(site.clone()));
            i.gfx.text(&count.to_string(), R::new(left - 80.0, r.y, 72.0, ROW), lo.mono_at(12.0, 500).align(Align::Right), th.dim);
        }
        y = card.bottom() + lo.s5;
    }

    if !s.settings.http_ok.is_empty() {
        y = group_label(i, col, y, "May stay on plain http", s.settings.http_ok.len());
        let card = rows_card(i, col, y, s.settings.http_ok.len(), ROW);
        for (n, host) in s.settings.http_ok.iter().enumerate() {
            let r = R::new(card.x, y + n as f32 * ROW, card.w, ROW);
            if r.y > st.bottom() || r.bottom() < st.y {
                continue;
            }
            i.gfx.text(host, R::new(r.x + 18.0, r.y, r.w * 0.6, ROW), lo.body, th.text);
            row_action(i, r.right() - 12.0, r.y + (ROW - 28.0) / 2.0, "Reset", PageHit::SiteHttp(host.clone()));
        }
        y = card.bottom() + lo.s5;
    }

    if !s.settings.adblock_off_sites.is_empty() {
        y = group_label(i, col, y, "Ads allowed on", s.settings.adblock_off_sites.len());
        let card = rows_card(i, col, y, s.settings.adblock_off_sites.len(), ROW);
        for (n, host) in s.settings.adblock_off_sites.iter().enumerate() {
            let r = R::new(card.x, y + n as f32 * ROW, card.w, ROW);
            if r.y > st.bottom() || r.bottom() < st.y {
                continue;
            }
            site_icon(i, R::new(r.x + 18.0, r.y + (ROW - 18.0) / 2.0, 18.0, 18.0), host);
            i.gfx.text(host, R::new(r.x + 48.0, r.y, r.w * 0.6, ROW), lo.body, th.text);
            row_action(i, r.right() - 12.0, r.y + (ROW - 28.0) / 2.0, "Reset", PageHit::SiteAdblock(host.clone()));
        }
        y = card.bottom() + lo.s5;
    }

    i.gfx.unclip();
    i.page.max = (y + i.page.scroll - st.bottom() + 30.0).max(0.0);
    close_button(i, st);
}

fn mem(b: f64) -> String {
    let mb = b / 1048576.0;
    if mb >= 1024.0 {
        format!("{:.2} GB", mb / 1024.0)
    } else if mb >= 10.0 {
        format!("{} MB", mb.round())
    } else {
        format!("{mb:.1} MB")
    }
}

fn cpu(c: f64) -> String {
    if c >= 10.0 { format!("{}%", c.round()) } else { format!("{c:.1}%") }
}

fn net(bps: f64) -> String {
    if bps < 1.0 {
        "—".into()
    } else if bps >= 1048576.0 {
        format!("{:.1} MB/s", bps / 1048576.0)
    } else {
        format!("{} KB/s", (bps / 1024.0).round().max(1.0))
    }
}

struct UsageRow {
    id: u64,
    name: String,
    state: &'static str,
    mem: f64,
    cpu: Option<f64>,
    net: Option<f64>,
    live: bool,
    unload: bool,
}

fn draw_control(i: &mut Inner, st: R, s: &UiState) {
    let th = i.theme;
    let row_h = if i.look.ascii() { i.cell().1 } else { ROW_H };
    let have = i.page.usage.is_some();
    let u = i.page.usage.clone().unwrap_or(json!({}));
    let col = column(st, 860.0);
    i.gfx.clip(st);
    let mut y = st.y + i.look.s5 + 2.0 - i.page.scroll;
    y = title_block(i, col, y, "Control", if have { "What each tab costs, right now. Updates every second." } else { "Measuring…" });

    let t = &u["total"];
    let tiles = [
        ("MEMORY", t["mem"].as_f64().map(mem), "all processes"),
        ("CPU", t["cpu"].as_f64().map(cpu), "of the whole machine"),
        ("NETWORK", t["net"].as_f64().map(|n| if n < 1.0 { "0 KB/s".into() } else { net(n) }), "pages, all tabs"),
        ("PROCESSES", t["procs"].as_u64().map(|p| p.to_string()), "Lumen and its pages"),
    ];
    let gap = i.look.s3;
    let narrow = col.w < 640.0;
    let across = if narrow { 2 } else { 4 };
    let tw = (col.w - (across - 1) as f32 * gap) / across as f32;
    for (n, (label, value, note)) in tiles.into_iter().enumerate() {
        let r = R::new(col.x + (n % across) as f32 * (tw + gap), y + (n / across) as f32 * (92.0 + gap), tw, 92.0);
        if !i.look.ascii() {
            i.boxed(r);
            i.label(label, R::new(r.x + i.look.s4, r.y + i.look.s3, r.w - 2.0 * i.look.s4, 16.0), th.faint);
        }
        let (v, c) = match value {
            Some(v) => (v, th.text),
            None => ("—".to_string(), th.faint),
        };
        if i.look.ascii() {
            i.typed_tile_of(r, label, &v, note);
            continue;
        }
        i.gfx.text(&v, R::new(r.x + i.look.s4, r.y + 28.0, r.w - 2.0 * i.look.s4, 40.0), i.look.big_num, c);
        i.gfx.text(note, R::new(r.x + i.look.s4, r.y + 68.0, r.w - 2.0 * i.look.s4, 18.0), i.look.small, th.faint);
    }
    y += if narrow { 2.0 * 92.0 + gap } else { 92.0 } + i.look.s5;

    let net_r = col.right() - if i.look.ascii() { i.choice_w("Unload") + 16.0 } else { (i.gfx.measure("Unload", i.look.small_strong) + 2.0 * i.look.s3 + 14.0).max(80.0) };
    let cpu_r = net_r - 96.0;
    let mem_r = cpu_r - 72.0;
    let bar_x = mem_r - 80.0 - i.look.s4 - 96.0;
    let name_w = (if narrow { mem_r - 80.0 } else { bar_x } - i.look.s4 - col.x).max(80.0);
    let typed = i.look.ascii();
    i.label("Tab", R::new(col.x, y, 200.0, if typed { row_h } else { 20.0 }), th.faint);
    for (label, right) in [("Memory", mem_r), ("CPU", cpu_r), ("Network", net_r)] {
        let lw = i.gfx.measure_tracked(&crate::lang::t(label).to_uppercase(), i.look.label, i.look.label_track);
        i.label(label, R::new(right - lw, y, lw + if typed { 0.0 } else { 4.0 }, if typed { row_h } else { 20.0 }), th.faint);
    }
    y += if typed { 2.0 * row_h } else { 24.0 };
    let under = if typed { y - row_h / 2.0 } else { y };
    i.gfx.line(col.x, under, col.right(), under, th.line, 1.0);

    let total_mem = t["mem"].as_f64().unwrap_or(0.0).max(1.0);
    let mut rows: Vec<UsageRow> = Vec::new();
    for tab in &s.tabs {
        let x = &u["tabs"][tab.id.to_string()];
        let live = tab.status == "live" || tab.status == "asleep";
        let state = match tab.status {
            "off" => "Unloaded",
            "asleep" => "Frozen",
            "crashed" => "Crashed",
            _ if tab.id == s.active => "Active",
            _ => "",
        };
        let name = if tab.veiled { crate::lang::t("Locked tab").into_owned() } else if tab.title.is_empty() { if tab.status == "new" { crate::lang::t("Start").into_owned() } else { super::host(&tab.url) } } else { tab.title.clone() };
        rows.push(UsageRow {
            id: tab.id,
            name,
            state,
            mem: x["mem"].as_f64().unwrap_or(0.0),
            cpu: x["cpu"].as_f64(),
            net: Some(x["net"].as_f64().unwrap_or(0.0)),
            live,
            unload: live && tab.id != s.active,
        });
    }
    rows.sort_by(|a, b| b.mem.total_cmp(&a.mem));
    let (ui, core, helpers) = (&u["ui"], &u["core"], &u["helpers"]);
    for (name, state, v) in [("Lumen", "interface", ui), ("Browser core", "shared", core), ("Helpers", "downloads", helpers)] {
        let m = v["mem"].as_f64().unwrap_or(0.0);
        if name == "Helpers" && m <= 0.0 {
            continue;
        }
        rows.push(UsageRow { id: 0, name: crate::lang::t(name).into_owned(), state, mem: m, cpu: v["cpu"].as_f64(), net: None, live: true, unload: false });
    }
    for (n, row) in rows.iter().enumerate() {
        let r = R::new(col.x - i.look.s2, y + 2.0, col.w + 2.0 * i.look.s2, row_h - 4.0);
        let hov = row.id != 0 && i.is_hover(&Hit::Page(PageHit::Row(row.id)));
        if row.id != 0 {
            i.hit(r, Hit::Page(PageHit::Row(row.id)));
        }
        if hov {
            i.gfx.round(r, i.look.r_md, th.hover);
        }
        let c_text = if row.live { th.text } else { th.faint };
        let known = row.live && row.mem > 0.0;
        let nw = i.gfx.measure_own(&row.name, i.look.body).min(if row.state.is_empty() { name_w } else { name_w - 90.0 }).max(40.0);
        i.gfx.text_own(&row.name, R::new(col.x, y, nw + 2.0, row_h), i.look.body, c_text);
        if !row.state.is_empty() {
            let c = if row.state == "Active" { th.text } else { th.faint };
            i.gfx.text(row.state, R::new(col.x + nw + i.look.s3, y, 90.0, row_h), i.look.small, c);
        }
        if known && !narrow {
            let bar = R::new(bar_x, y + row_h / 2.0 - 2.0, 96.0, 4.0);
            i.gfx.round(bar, 2.0, th.press);
            let w = (96.0 * (row.mem / total_mem).min(1.0) as f32).max(if row.mem > 0.0 { 3.0 } else { 0.0 });
            if w > 0.0 {
                i.gfx.round(R::new(bar.x, bar.y, w, 4.0), 2.0, th.text.alpha(0.85));
            }
        }
        let vals = [
            if known { mem(row.mem) } else { "—".into() },
            match row.cpu {
                Some(c) if known => cpu(c),
                _ => "—".into(),
            },
            match row.net {
                Some(b) if known => net(b),
                _ => "—".into(),
            },
        ];
        for (k, (v, right)) in vals.iter().zip([mem_r, cpu_r, net_r]).enumerate() {
            let strong = k == 0 && row.live;
            let c = if !row.live || v == "—" { th.faint } else if k == 0 { th.text } else { th.dim };
            i.gfx.text(v, R::new(right - 90.0, y, 90.0, row_h), i.look.font(13.0, if strong { 550 } else { 400 }).align(Align::Right), c);
        }
        if row.unload {
            row_action(i, col.right(), y + (row_h - 28.0) / 2.0, "Unload", PageHit::Unload(row.id));
        }
        y += row_h;
        if n + 1 < rows.len() && !i.look.ascii() {
            i.gfx.line(col.x, y, col.right(), y, th.line.alpha(0.6), 1.0);
        }
    }
    if i.look.ascii() {
        y += row_h;
        i.gfx.line(col.x, y - row_h / 2.0, col.right(), y - row_h / 2.0, th.line, 1.0);
    } else {
        i.gfx.line(col.x, y, col.right(), y, th.faint.alpha(0.5), 1.0);
    }
    i.gfx.text("Total", R::new(col.x, y, 200.0, row_h), i.look.body_strong, th.text);
    let totals = [t["mem"].as_f64().map(mem), t["cpu"].as_f64().map(cpu), t["net"].as_f64().map(net)];
    for (v, right) in totals.iter().zip([mem_r, cpu_r, net_r]) {
        let text = v.clone().unwrap_or_else(|| "—".into());
        i.gfx.text(&text, R::new(right - 90.0, y, 90.0, row_h), i.look.mono_strong.align(Align::Right), if v.is_some() { th.text } else { th.faint });
    }
    y += row_h + i.look.s5 + i.look.s2;

    if i.look.ascii() {
        i.typed_section(col.x, col.right(), y, &crate::lang::t("Limits"), 0);
    } else {
        i.gfx.text("Limits", R::new(col.x, y, 300.0, 30.0), i.look.h2, th.text);
    }
    y += 40.0;
    let items = limits_schema();
    for (n, it) in items.iter().enumerate() {
        let h = draw_item(i, it, R::new(col.x, y, col.w, 54.0), s);
        y += h;
        if n + 1 < items.len() && !i.look.ascii() {
            i.gfx.line(col.x, y, col.right(), y, th.line, 1.0);
        }
        y += 1.0;
    }
    i.gfx.unclip();
    i.page.max = (y + i.page.scroll - st.bottom() + 30.0).max(0.0);
    close_button(i, st);
}

pub fn press(i: &mut Inner, p: PageHit, x: f32, y: f32) {
    if let PageHit::Bm(id) = p {
        i.page.bm_drag = Some(BmDrag { id, y0: y, moved: false });
        unsafe {
            windows::Win32::UI::Input::KeyboardAndMouse::SetCapture(i.hwnd);
        }
        return;
    }
    if p == PageHit::Find {
        i.focus_find();
        return;
    }
    if let PageHit::Slider(key) = p
        && let Some((_, track, scale)) = i.page.sliders.iter().find(|(k, _, _)| *k == key).map(|t| (t.0, t.1, t.2))
    {
        i.page.slide = Some(Slide { key, track, scale });
        unsafe {
            windows::Win32::UI::Input::KeyboardAndMouse::SetCapture(i.hwnd);
        }
        drag_to(i, x);
    }
}

fn slider_of(i: &Inner, key: &str) -> Option<Scale> {
    i.page.sliders.iter().find(|s| s.0 == key).map(|s| s.2)
}

/// The least, the most, the value, and the value in words.
pub(super) fn slider_now(i: &Inner, key: &str, vals: &Value) -> Option<(f32, f32, f32, String)> {
    let v = vals[key].as_f64()? as f32;
    let (lo, hi) = match slider_of(i, key)? {
        Scale::Linear(lo, hi, _) => (lo, hi),
        Scale::Steps(s) => (*s.first()? as f32, *s.last()? as f32),
    };
    let schema = settings_schema(i.look.style);
    let unit = schema.iter().flat_map(|(_, items)| items).find_map(|it| match it {
        Item::Range(k, _, _, _, unit) if *k == key => Some(*unit),
        _ => None,
    });
    Some((lo, hi, v, crate::lang::t(&fmt_value(v, unit.unwrap_or(""))).into_owned()))
}

/// One step up or down.
pub(super) fn nudge(i: &mut Inner, key: &'static str, by: i32) {
    let Some(s) = i.state.clone() else { return };
    let (Some(scale), Some(v)) = (slider_of(i, key), get(&s.settings, key).as_f64()) else { return };
    let next = match scale {
        Scale::Linear(lo, hi, step) => (v as f32 + by as f32 * step).clamp(lo, hi),
        Scale::Steps(all) => {
            let at = (ratio(scale, v as f32) * (all.len() - 1) as f32).round() as i32;
            all[(at + by).clamp(0, all.len() as i32 - 1) as usize] as f32
        }
    };
    set(i, key, json!(next.round() as u32));
}

pub(super) fn slide_to(i: &mut Inner, key: &'static str, v: f32) {
    if let Some(scale) = slider_of(i, key) {
        set(i, key, json!(value_at(scale, ratio(scale, v)).round() as u32));
    }
}

fn drag_to(i: &mut Inner, x: f32) {
    let Some(sl) = &i.page.slide else { return };
    let v = value_at(sl.scale, (x - sl.track.x) / sl.track.w);
    let key = sl.key;
    set(i, key, json!(v.round() as u32));
}

pub fn drag_move(i: &mut Inner, x: f32, y: f32) -> bool {
    if let Some(d) = &mut i.page.bm_drag {
        if !d.moved && (y - d.y0).abs() > 6.0 {
            d.moved = true;
        }
        if d.moved {
            i.invalidate();
            return true;
        }
        return false;
    }
    if i.page.slide.is_none() {
        return false;
    }
    drag_to(i, x);
    true
}

pub fn drag_end(i: &mut Inner, y: f32) -> bool {
    if let Some(d) = i.page.bm_drag.take() {
        unsafe {
            let _ = windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture();
        }
        if !d.moved {
            return false;
        }
        if let Some((folder, before)) = bm_drop(&i.page.bm_rows, y) {
            send(&i.proxy, json!({"t": "bmPlace", "id": d.id, "folder": folder, "before": before}));
        }
        i.invalidate();
        return true;
    }
    if i.page.slide.take().is_none() {
        return false;
    }
    unsafe {
        let _ = windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture();
    }
    true
}

pub fn click(i: &mut Inner, p: PageHit) {
    let Some(s) = i.state.clone() else { return };
    match p {
        PageHit::Seg(k, v) => {
            let number = v.parse::<u32>().ok().filter(|_| val(i, k).is_number());
            set(i, k, number.map_or_else(|| json!(v), |n| json!(n)));
        }
        PageHit::FirstRunDone => set(i, "first_run_done", json!(true)),
        PageHit::Toggle(k) => {
            let on = get(&s.settings, k).as_bool().unwrap_or(false);
            set(i, k, json!(!on));
        }
        PageHit::AccentReset => set(i, "accent", json!("")),
        PageHit::Accent => {
            let anchor = i.hits.iter().find(|(_, h)| *h == Hit::Page(PageHit::Accent)).map(|(r, _)| *r);
            super::color::open(i, "accent", s.settings.accent.clone(), i.theme.accent, anchor);
        }
        PageHit::Color(k) => {
            let was = get(&s.settings, k).as_str().unwrap_or("").to_string();
            let start = role_color(i, k, &was);
            let anchor = i.hits.iter().find(|(_, h)| *h == Hit::Page(PageHit::Color(k))).map(|(r, _)| *r);
            super::color::open(i, k, was, start, anchor);
        }
        PageHit::ColorClear(k) => set(i, k, json!("")),
        PageHit::UsualDownloads => set(i, "download_dir", json!("")),
        PageHit::Text("download_dir") => super::files::open_at(i, super::files::FileWhat::Folder, crate::store::download_dir()),
        PageHit::Text("wallpaper") => {
            super::files::open(i, super::files::FileWhat::Image);
        }
        PageHit::Text(k) => {
            let cur = get(&s.settings, k).as_str().unwrap_or("").to_string();
            super::form::open(i, "Edit", &[("Text", &cur)], super::form::FormAct::TextSetting { key: k.to_string() });
        }
        PageHit::Fonts(k) => {
            i.page.font_pick = Some(FontPick::new(k, String::new()));
            unsafe {
                let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(i.hwnd));
            }
            i.invalidate();
        }
        PageHit::FontPin(n) => {
            let (key, family) = match i.page.font_pick.as_ref() {
                Some(p) if n == 0 => (p.key, font_default_key(p.key).to_string()),
                Some(p) => match p.shown.get(n - 1) {
                    Some(f) => (p.key, f.clone()),
                    None => return,
                },
                None => return,
            };
            i.page.font_pick = None;
            set(i, key, json!(family));
        }
        PageHit::FontCard => {}
        PageHit::FontClose => {
            i.page.font_pick = None;
            i.invalidate();
        }
        PageHit::ThemeSave => {
            let cur = i.page.theme_name.clone();
            super::form::open(i, "Save this look", &[("Name", &cur)], super::form::FormAct::SaveLook);
        }
        PageHit::ThemeApply(n) => {
            let list = style::saved_themes();
            let Some(t) = list.get(n) else { return };
            let mut next = s.settings.clone();
            t.apply(&mut next);
            set(i, "palette", json!(next.palette));
            send(&i.proxy, json!({"t": "settings", "v": serde_json::to_value(&next).unwrap_or_default()}));
        }
        PageHit::ThemeDelete(n) => {
            let mut list = style::saved_themes();
            if n < list.len() {
                let gone = list.remove(n);
                style::save_themes(&list);
                i.page.themes = Some(list);
                i.page.flash = Some((format!("Removed \"{}\"", gone.name), std::time::Instant::now()));
            }
            i.invalidate();
        }
        PageHit::ThemeExport => {
            let mut file = style::ThemeFile::of(&s.settings);
            file.name = i.page.theme_name.clone();
            let suggested = format!("{}.json", if file.name.is_empty() { "lumen-theme" } else { &file.name });
            super::files::open(i, super::files::FileWhat::ThemeSave { text: file.to_json(), suggested });
        }
        PageHit::ThemeImport => {
            super::files::open(i, super::files::FileWhat::ThemeOpen);
        }
        PageHit::ResetGroup(group) => reset_group(i, group),        PageHit::Engine(n) => set(i, "search", json!(ENGINES[n].1)),
        PageHit::Nav(n) => {
            let q = super::wide_text(i.set_edit);
            let q = q.trim();
            let found = settings_schema(i.look.style).get(n).is_some_and(|(name, items)| items.iter().any(|it| item_matches(q, name, it)));
            if !q.is_empty() && !found {
                unsafe {
                    windows::Win32::UI::WindowsAndMessaging::SetWindowTextW(i.set_edit, &windows::core::HSTRING::new()).ok();
                }
                i.layout_edits();
            }
            i.page.nav_to = Some(n);
            i.invalidate();
        }
        PageHit::Find => {}
        PageHit::Done => send(&i.proxy, json!({"t": "panel", "open": false})),
        PageHit::Back => send(&i.proxy, json!({"t": "panel", "open": false, "back": true})),
        PageHit::Unload(id) => send(&i.proxy, json!({"t": "sleep", "id": id})),
        PageHit::Row(_) => {}
        PageHit::Slider(_) => {}
        PageHit::LoginShow(id) => send(&i.proxy, json!({"t": "login", "a": "show", "id": id})),
        PageHit::LoginCopy(id) => send(&i.proxy, json!({"t": "login", "a": "copy", "id": id})),
        PageHit::LoginEdit(id) => send(&i.proxy, json!({"t": "login", "a": "edit", "id": id})),
        PageHit::LoginsOut => send(&i.proxy, json!({"t": "login", "a": "out"})),
        PageHit::LoginAskAgain(site) => send(&i.proxy, json!({"t": "login", "a": "again", "site": site})),
        PageHit::LoginAdd => super::logins::open_form(i, None, "", ""),
        PageHit::LoginDelete(id) => {
            if let Some(l) = s.logins.as_ref().and_then(|v| v.rows.iter().find(|l| l.id == id)) {
                super::confirm::open(i, super::confirm::ConfirmKind::LoginDelete { id, host: l.host.clone(), user: l.user.clone() });
            }
        }
        PageHit::ImportPasswords => super::files::open(i, super::files::FileWhat::Passwords),
        PageHit::BackupOut => super::files::open(i, super::files::FileWhat::BackupOut),
        PageHit::SyncFolder => super::files::open(i, super::files::FileWhat::SyncFolder),
        PageHit::Sync(a) => send(&i.proxy, json!({"t": "sync", "a": a})),
        PageHit::BackupIn => super::files::open(i, super::files::FileWhat::BackupIn),
        PageHit::KdbxOpen => {
            super::files::open(i, super::files::FileWhat::Kdbx);
        }
        PageHit::KdbxLock => send(&i.proxy, json!({"t": "kdbxLock"})),
        PageHit::CopyAgent => {
            i.page.copied = Some(super::copy_text(i.hwnd_raw(), &s.agent_cmd));
            unsafe {
                windows::Win32::UI::WindowsAndMessaging::SetTimer(Some(i.hwnd), super::TIMER_COPIED, 2_000, None);
            }
            i.invalidate();
        }
        PageHit::Dl("open", id) if s.downloads.iter().any(|d| d.id == id && d.check == Some(Check::Other)) => {
            let name = s.downloads.iter().find(|d| d.id == id).map(|d| d.name.clone()).unwrap_or_default();
            super::confirm::open(i, super::confirm::ConfirmKind::OtherFile { id, name });
        }
        PageHit::Dl(a, id) => send(&i.proxy, json!({"t": "dl", "a": a, "id": id})),
        PageHit::DlClear => send(&i.proxy, json!({"t": "dl", "a": "clear"})),
        PageHit::DlOpenFolder => send(&i.proxy, json!({"t": "dl", "a": "openFolder"})),
        PageHit::DlSecret => {
            let open = i.state.as_ref().is_some_and(|s| s.secret_open);
            send(&i.proxy, json!({"t": "secret", "a": if open { "lock" } else { "open" }}));
        }
        PageHit::Secret(a, n) => {
            if let Some(f) = i.state.as_ref().and_then(|s| s.secret.get(n)) {
                send(&i.proxy, json!({"t": "secret", "a": a, "name": f.name}));
            }
        }
        PageHit::DlAddLink => {
            let text = super::read_clipboard(i.hwnd_raw());
            match classify_link(&text) {
                "magnet" | "url" => send(&i.proxy, json!({"t": "dl", "a": "addUrl", "url": text})),
                _ => {
                    i.page.flash = Some(("Copy a link or magnet first".into(), std::time::Instant::now()));
                    i.invalidate();
                }
            }
        }
        PageHit::DlTorrentPick => {
            super::files::open(i, super::files::FileWhat::Torrent);
        }
        PageHit::DlLimit => {
            let (x, y) = i.mouse;
            super::menu::open(
                i,
                &[(1, "No limit".into()), (2, "1 MB/s".into()), (3, "5 MB/s".into()), (4, "10 MB/s".into())],
                x,
                y,
                |i, cmd| {
                    let kbps = match cmd {
                        1 => 0,
                        2 => 1024,
                        3 => 5120,
                        4 => 10240,
                        _ => return,
                    };
                    send(&i.proxy, json!({"t": "dl", "a": "limit", "kbps": kbps}));
                },
            );
        }
        PageHit::DlNote => {
            set(i, "torrent_note", json!(false));
        }
        PageHit::Open(url) => send(&i.proxy, json!({"t": "nav", "url": url})),
        PageHit::Forget(url) => send(&i.proxy, json!({"t": "forget", "url": url})),
        PageHit::Bm(id) => {
            if let Some(m) = s.bookmarks.iter().find(|m| m.id == id) {
                send(&i.proxy, json!({"t": "nav", "url": m.url}));
            }
        }
        PageHit::BmDel(id) => send(&i.proxy, json!({"t": "bmDelete", "id": id})),
        PageHit::BmFolder(name) => {
            if !i.page.bm_collapsed.remove(&name) {
                i.page.bm_collapsed.insert(name);
            }
            i.invalidate();
        }
        PageHit::BmNewFolder => {
            super::form::open(i, "New folder", &[("Name", "")], super::form::FormAct::NewFolder);
        }
        PageHit::BmImport => {
            let found = crate::bookmarks::scan();
            if found.is_empty() {
                i.page.flash = Some(("No Chrome, Edge, Brave or Opera GX bookmarks found on this PC".into(), std::time::Instant::now()));
                i.invalidate();
                return;
            }
            let mut items: Vec<(u32, String)> = found.iter().enumerate().map(|(n, f)| (n as u32 + 1, format!("{}  ({} bookmarks)", f.browser, f.items.len()))).collect();
            if found.len() > 1 {
                items.push((0, String::new()));
                items.push((50, "All of them".into()));
            }
            let (x, y) = i.mouse;
            super::menu::open(i, &items, x, y, move |i, cmd| {
                let browser = match cmd {
                    0 => return,
                    50 => "all".to_string(),
                    n => match found.get(n as usize - 1) {
                        Some(f) => f.browser.to_string(),
                        None => return,
                    },
                };
                send(&i.proxy, json!({"t": "bmImport", "browser": browser}));
            });
        }
        PageHit::DriveStart => send(&i.proxy, json!({"t": "driveStart"})),
        PageHit::DriveStop => send(&i.proxy, json!({"t": "driveStop"})),
        PageHit::RunOpen(at) => {
            i.page.run_open = Some(at);
            i.invalidate();
        }
        PageHit::RunCopy(at) => {
            let text = i.state.as_ref().and_then(|s| s.runs.iter().find(|r| r.run.at == at)).map(|r| crate::runs::text(&r.run));
            if let Some(text) = text {
                let done = super::copy_text(i.hwnd, &text);
                i.page.flash = Some((if done { "Copied" } else { "Could not copy" }.into(), std::time::Instant::now()));
                i.invalidate();
            }
        }
        PageHit::RunForget(at) => send(&i.proxy, json!({"t": "runForget", "at": at})),
        PageHit::DrivePause => send(&i.proxy, json!({"t": "drivePause"})),
        PageHit::ClearHistory => {
            ask_range(i, |i, since| send(&i.proxy, json!({"t": "clearHistory", "since": since})));
        }
        PageHit::ClearData => {
            ask_range(i, |i, since| {
                let (x, y) = i.mouse;
                super::menu::open(i, &[(1, "History only".into()), (2, "History, cookies and cache".into())], x, y, move |i, cmd| {
                    let more = match cmd {
                        1 => false,
                        2 => true,
                        _ => return,
                    };
                    send(&i.proxy, json!({"t": "clearData", "since": since, "more": more}));
                });
            });
        }
        PageHit::DefaultMake => {
            let note = crate::defaultapp::make_default();
            i.page.flash = Some((note, std::time::Instant::now()));
            i.invalidate();
        }
        PageHit::DefaultOff => {
            let note = crate::defaultapp::unregister();
            i.page.flash = Some((note, std::time::Instant::now()));
            i.invalidate();
        }
        PageHit::PermReset(n) => {
            if let Some((origin, kind, _)) = s.rules.get(n) {
                send(&i.proxy, json!({"t": "permReset", "origin": origin, "kind": kind}));
            }
        }
        PageHit::SitePerm(origin, kind, v) => send(&i.proxy, json!({"t": "permSet", "origin": origin, "kind": kind, "v": v})),
        PageHit::SiteReset(origin) => send(&i.proxy, json!({"t": "permResetSite", "origin": origin})),
        PageHit::SiteClear(origin) => send(&i.proxy, json!({"t": "siteClear", "origin": origin})),
        PageHit::SiteZoom(host) => send(&i.proxy, json!({"t": "zoomForget", "host": host})),
        PageHit::SiteShow(site) => send(&i.proxy, json!({"t": "hiddenShow", "site": site})),
        PageHit::SiteHttp(host) => send(&i.proxy, json!({"t": "httpForget", "host": host})),
        PageHit::SiteRemember(host) => {
            let mut list = s.settings.never_remember.clone();
            list.retain(|h| *h != host);
            set(i, "never_remember", json!(list));
        }
        PageHit::SiteAdblock(host) => {
            let mut list = s.settings.adblock_off_sites.clone();
            list.retain(|h| *h != host);
            set(i, "adblock_off_sites", json!(list));
        }
        PageHit::PermDefault(kind, v) => send(&i.proxy, json!({"t": "permDefault", "kind": kind, "v": v})),
        PageHit::PopupSiteAdd => {
            super::form::open(i, "Allow pop-ups on a site", &[("Site", "")], super::form::FormAct::PopupSite);
        }
        PageHit::PopupSiteDel(host) => {
            let mut list = s.settings.popup_sites.clone();
            list.retain(|h| *h != host);
            set(i, "popup_sites", json!(list));
        }
        PageHit::RedirectSiteAdd => {
            super::form::open(i, "Allow redirects on a site", &[("Site", "")], super::form::FormAct::RedirectSite);
        }
        PageHit::RedirectSiteDel(host) => {
            let mut list = s.settings.redirect_sites.clone();
            list.retain(|h| *h != host);
            set(i, "redirect_sites", json!(list));
        }
        PageHit::Panels(which) => {
            if which == "changes" && s.settings.seen_version != env!("LUMEN_VERSION") {
                set(i, "seen_version", json!(env!("LUMEN_VERSION")));
            }
            send(&i.proxy, json!({"t": "panel", "open": true, "which": which}));
        }
        PageHit::OpenTab(url) => send(&i.proxy, json!({"t": "openTab", "url": url})),
        PageHit::BigC => {}
        PageHit::OpenUrl(url) => send(&i.proxy, json!({"t": "openTab", "url": url})),
        PageHit::UpdateAsk => send(&i.proxy, json!({"t": "updateAsk"})),
        PageHit::UpdateHide => send(&i.proxy, json!({"t": "updateHide"})),
        PageHit::Advanced => {
            i.advanced = !i.advanced;
            i.invalidate();
        }
        PageHit::UpdateLater => send(&i.proxy, json!({"t": "updateLater"})),
        PageHit::UpdateGet => match &s.update.newer {
            Some(new) if s.update.can_install => {
                super::confirm::open(i, super::confirm::ConfirmKind::Update { version: new.version.clone() });
            }
            Some(_) => send(&i.proxy, json!({"t": "openTab", "url": crate::update::PAGE})),
            None => {}
        },
        PageHit::SeenVersion => set(i, "seen_version", json!(env!("LUMEN_VERSION"))),
        PageHit::BugSend => {
            if !s.bug_sent {
                send(&i.proxy, json!({"t": "bugSend", "what": super::wide_text(i.bug_edit)}));
            }
        }
        PageHit::CrashSeen => send(&i.proxy, json!({"t": "crashSeen"})),
        PageHit::BugCopy => {
            if let Some(report) = s.bug_report.as_deref() {
                let text = crate::bugreport::with_story(report, &super::wide_text(i.bug_edit));
                let note = if super::copy_text(i.hwnd, &text) { "Copied. Paste it wherever you report it." } else { "Not copied: another app holds the clipboard. Try again." };
                i.page.flash = Some((note.into(), std::time::Instant::now()));
                i.invalidate();
            }
        }
        PageHit::BugSave => send(&i.proxy, json!({"t": "bugSave"})),
        PageHit::DoctorRun => send(&i.proxy, json!({"t": "doctorRun"})),
    }
}

pub fn wheel(i: &mut Inner, delta: i32) -> bool {
    let Some(s) = &i.state else { return false };
    let over_page = s.panel != "none" && i.page.view.contains(i.mouse.0, i.mouse.1);
    if !over_page {
        return false;
    }
    if let Some(p) = i.page.font_pick.as_mut() {
        p.scroll_by(-delta as f32 / 120.0 * 78.0);
        i.invalidate();
        return true;
    }
    let next = (i.page.scroll - delta as f32 / 120.0 * 60.0).clamp(0.0, i.page.max);
    if next != i.page.scroll {
        i.page.scroll = next;
        i.invalidate();
    }
    true
}

pub fn key(i: &mut Inner, vk: u32) -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_BACK, VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_MENU, VK_RETURN, VK_UP};
    let down = |k: u16| unsafe { GetKeyState(k as i32) } < 0;
    if i.page.font_pick.is_none() || down(VK_CONTROL.0) || down(VK_MENU.0) {
        return false;
    }
    match vk {
        v if v == VK_ESCAPE.0 as u32 => i.page.font_pick = None,
        v if v == VK_BACK.0 as u32 => {
            if let Some(p) = i.page.font_pick.as_mut() {
                p.filter.pop();
                p.scroll = 0.0;
            }
        }
        v if v == VK_RETURN.0 as u32 => {
            let (key, family) = match i.page.font_pick.as_ref() {
                Some(p) => (p.key, p.shown.first().cloned()),
                None => return false,
            };
            match family {
                Some(f) => {
                    i.page.font_pick = None;
                    set(i, key, json!(f));
                }
                None => i.page.font_pick = None,
            }
        }
        v if v == VK_DOWN.0 as u32 => {
            if let Some(p) = i.page.font_pick.as_mut() {
                p.scroll_by(26.0);
            }
        }
        v if v == VK_UP.0 as u32 => {
            if let Some(p) = i.page.font_pick.as_mut() {
                p.scroll_by(-26.0);
            }
        }
        _ => {}
    }
    i.invalidate();
    true
}

pub fn pick_char(i: &mut Inner, ch: u32) -> bool {
    let Some(p) = i.page.font_pick.as_mut() else { return false };
    if let Some(c) = char::from_u32(ch)
        && !c.is_control()
        && p.filter.chars().count() < 40
    {
        p.filter.push(c);
        p.scroll = 0.0;
        i.invalidate();
    }
    true
}

impl Inner {
    fn hwnd_raw(&self) -> windows::Win32::Foundation::HWND {
        self.hwnd
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_menu_lights_the_section_you_are_in() {
        let at = [0.0, 100.0, 900.0, 1000.0];
        assert_eq!(super::section_at(&at, 0.0, 700.0, None), 0);
        assert_eq!(super::section_at(&at, 80.0, 700.0, None), 1);
        assert_eq!(super::section_at(&at, 700.0, 700.0, None), 3, "the end of the page is the last section");
        assert_eq!(super::section_at(&at, 700.0, 700.0, Some((2, 700.0))), 2, "the one that was clicked wins");
        assert_eq!(super::section_at(&at, 80.0, 700.0, Some((2, 700.0))), 1, "until the page is scrolled");
        assert_eq!(super::section_at(&at, 0.0, 0.0, None), 0);
    }

    use super::{classify_link, column, days_from_civil, fmt_bytes, fmt_value, group, midnight, summary, tile_label, unix_now};

    #[test]
    fn sleep_times_read_as_words() {
        assert_eq!(fmt_value(0.0, "min"), "Never");
        assert_eq!(fmt_value(45.0, "min"), "45 min");
        assert_eq!(fmt_value(120.0, "min"), "2 h");
        assert_eq!(fmt_value(90.0, "min"), "1 h 30 min");
    }
    use crate::chrome::gfx::R;
    use crate::chrome::UiDl;

    fn dl(state: &'static str, kind: &'static str) -> UiDl {
        UiDl {
            id: 1,
            name: "x".into(),
            url: "https://example.com/f.bin".into(),
            received: 0,
            total: 0,
            state,
            speed: 0,
            note: String::new(),
            kind,
            up: 0,
            peers: 0,
            seeds: 0,
            ratio: 0.0,
            check: None,
        }
    }

    #[test]
    fn civil_days_are_the_epoch_count() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(1970, 1, 2), 1);
        assert_eq!(days_from_civil(2000, 3, 1), 11017);
        assert_eq!(days_from_civil(2024, 2, 29), days_from_civil(2024, 3, 1) - 1);
        assert_eq!(days_from_civil(1900, 3, 1), days_from_civil(1900, 2, 28) + 1);
    }

    #[test]
    fn midnight_is_the_start_of_today() {
        let now = unix_now();
        let m = midnight();
        assert!(m <= now, "midnight is not in the future");
        assert!(now - m < 86_400, "midnight is not within the last day");
        assert_eq!((now - m) / 3600, ((now - m) / 3600).min(23));
    }

    #[test]
    fn summary_counts_and_speeds() {
        assert_eq!(summary(3, 4_404_019, 317_440, true), "3 active · 4.2 MB/s down · 310 KB/s up · port open");
        assert_eq!(summary(3, 4_404_019, 317_440, false), "3 active · 4.2 MB/s down · 310 KB/s up · port closed");
        assert_eq!(summary(0, 0, 0, true), "");
    }

    #[test]
    fn groups_cover_every_state() {
        assert_eq!(group("progress"), "Active");
        assert_eq!(group("paused"), "Active");
        assert_eq!(group("seeding"), "Seeding");
        assert_eq!(group("done"), "Done");
        assert_eq!(group("failed"), "Failed");
    }

    #[test]
    fn links_classify_by_scheme() {
        assert_eq!(classify_link("https://example.com/f.bin"), "url");
        assert_eq!(classify_link("  http://a.test/x  "), "url");
        assert_eq!(classify_link("magnet:?xt=urn:btih:abc"), "magnet");
        assert_eq!(classify_link("hello world"), "other");
        assert_eq!(classify_link("ftp://a.test/x"), "other");
        assert_eq!(classify_link(""), "other");
    }

    #[test]
    fn status_lines_name_peers_and_ratio() {
        let mut d = dl("seeding", "torrent");
        d.up = 300 * 1024;
        d.ratio = 0.42;
        d.peers = 9;
        assert_eq!(super::status_line(&d), "Seeding · up 300 KB/s · ratio 0.42 · 9 peers · example.com");

        let mut d = dl("progress", "torrent");
        d.received = 120 * 1048576;
        d.total = 1_503_238_553;
        d.speed = 4308992;
        d.peers = 23;
        d.seeds = 7;
        d.up = 300 * 1024;
        let s = super::status_line(&d);
        assert!(s.contains("120.0 MB of 1.40 GB"), "{s}");
        assert!(s.contains("4.1 MB/s"), "{s}");
        assert!(s.contains("23 peers, 7 seeds"), "{s}");
        assert!(s.contains("up 300 KB/s"), "{s}");

        let mut d = dl("progress", "file");
        d.peers = 16;
        d.received = 120 * 1048576;
        d.total = 1_503_238_553;
        let s = super::status_line(&d);
        assert!(s.contains("16 connections"), "{s}");
        assert!(!s.contains("peers"), "{s}");
    }

    #[test]
    fn fmt_bytes_rounds_like_the_brief() {
        assert_eq!(fmt_bytes(4_404_019), "4.2 MB");
        assert_eq!(fmt_bytes(317_440), "310 KB");
    }

    #[test]
    fn a_torrent_waiting_for_its_info_says_what_it_is_doing() {
        let mut d = dl("progress", "torrent");
        d.note = "Finding peers for torrent info · 12 peers".into();
        let s = super::status_line(&d);
        assert!(s.contains("Finding peers for torrent info"), "{s}");
        assert!(!s.contains("0 B of 0 B"), "{s}");

        let mut d = dl("paused", "torrent");
        d.note = "from example.com: press Resume to start".into();
        let s = super::status_line(&d);
        assert!(s.starts_with("Paused"), "{s}");
        assert!(s.contains("press Resume to start"), "{s}");
        assert!(!s.contains("0 B of 0 B"), "{s}");
    }

    #[test]
    fn tile_says_what_the_file_is() {
        let named = |n: &str, kind: &'static str| UiDl { name: n.into(), ..dl("done", kind) };
        assert_eq!(tile_label(&named("report.pdf", "file")), "PDF");
        assert_eq!(tile_label(&named("a.tar.gz", "file")), "GZ");
        assert_eq!(tile_label(&named("README", "file")), "FILE");
        assert_eq!(tile_label(&named("some file.not an ext", "file")), "FILE");
        assert_eq!(tile_label(&named("movie", "video")), "VID");
        assert_eq!(tile_label(&named("ubuntu", "torrent")), "TOR");
    }

    fn mark(id: u64, title: &str, url: &str, folder: &str) -> crate::chrome::UiMark {
        crate::chrome::UiMark { id, title: title.into(), url: url.into(), folder: folder.into() }
    }

    #[test]
    fn search_wants_every_word_in_the_title_or_the_address() {
        let m = mark(1, "The Rust Programming Language", "https://doc.rust-lang.org/book/", "");
        assert!(super::bm_matches("rust book", &m));
        assert!(super::bm_matches("  LANGUAGE ", &m));
        assert!(super::bm_matches("rust-lang.org", &m));
        assert!(!super::bm_matches("rust python", &m));
    }

    #[test]
    fn groups_run_unsorted_then_folders_and_hide_what_does_not_match() {
        let marks = vec![
            mark(1, "A", "https://a.test/", ""),
            mark(2, "B", "https://b.test/", "Work"),
            mark(3, "C", "https://c.test/", "Work"),
        ];
        let folders = vec!["Work".to_string(), "Empty".to_string()];
        let g = super::bm_groups(&marks, &folders, "");
        let names: Vec<(&str, usize)> = g.iter().map(|(f, r)| (*f, r.len())).collect();
        assert_eq!(names, [("", 1), ("Work", 2), ("Empty", 0)]);
        let g = super::bm_groups(&marks, &folders, "c.test");
        assert_eq!(g.iter().map(|(f, r)| (*f, r.len())).collect::<Vec<_>>(), [("Work", 1)]);
        let g = super::bm_groups(&marks[1..], &folders, "");
        assert_eq!(g[0].0, "Work");
    }

    #[test]
    fn a_dragged_bookmark_lands_before_the_row_under_it_or_at_the_end_of_the_folder() {
        use super::DropRow;
        let row = |y: f32, folder: &str, id: u64| DropRow { r: R::new(0.0, y, 100.0, 40.0), folder: folder.into(), id };
        let rows = vec![row(0.0, "", 0), row(40.0, "", 1), row(80.0, "", 2), row(120.0, "Work", 0), row(160.0, "Work", 3)];
        assert_eq!(super::bm_drop(&rows, 45.0), Some(("".into(), Some(1))));
        assert_eq!(super::bm_drop(&rows, 70.0), Some(("".into(), Some(2))));
        assert_eq!(super::bm_drop(&rows, 110.0), Some(("".into(), None)));
        assert_eq!(super::bm_drop(&rows, 195.0), Some(("Work".into(), None)));
        assert_eq!(super::bm_drop(&rows, 130.0), Some(("Work".into(), None)));
        assert_eq!(super::bm_drop(&rows, 500.0), None);
    }

    #[test]
    fn column_is_centred_capped_and_keeps_its_margin() {
        let wide = column(R::new(300.0, 0.0, 1400.0, 800.0), 760.0);
        assert_eq!(wide.w, 760.0);
        assert_eq!(wide.x, 300.0 + (1400.0 - 760.0) / 2.0);
        let narrow = column(R::new(0.0, 0.0, 400.0, 800.0), 760.0);
        assert!(narrow.x >= 56.0 && narrow.right() <= 400.0 - 56.0 + 0.01);
    }
}
