//! Engine layer.

use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, VecDeque},
    path::PathBuf,
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

use tao::{event_loop::EventLoopProxy, window::Window};
use webview2_com::{
    AcceleratorKeyPressedEventHandler, AddScriptToExecuteOnDocumentCreatedCompletedHandler, BytesReceivedChangedEventHandler,
    ClearBrowsingDataCompletedHandler, SetPermissionStateCompletedHandler, ContentLoadingEventHandler, FrameChildFrameCreatedEventHandler, FrameCreatedEventHandler,
    FrameWebMessageReceivedEventHandler, ContainsFullScreenElementChangedEventHandler, DownloadStartingEventHandler,
    FocusChangedEventHandler, NavigationCompletedEventHandler, NavigationStartingEventHandler, PermissionRequestedEventHandler, ProcessFailedEventHandler,
    StateChangedEventHandler, ZoomFactorChangedEventHandler, CallDevToolsProtocolMethodCompletedHandler,
    FaviconChangedEventHandler, GetCookiesCompletedHandler, GetFaviconCompletedHandler, HistoryChangedEventHandler, IsDefaultDownloadDialogOpenChangedEventHandler,
    IsDocumentPlayingAudioChangedEventHandler, LaunchingExternalUriSchemeEventHandler, Microsoft::Web::WebView2::Win32::*,
    NewWindowRequestedEventHandler, SourceChangedEventHandler, TrySuspendCompletedHandler, WebMessageReceivedEventHandler,
    WindowCloseRequestedEventHandler, BasicAuthenticationRequestedEventHandler, ContextMenuRequestedEventHandler,
    FrameNavigationStartingEventHandler, ScriptDialogOpeningEventHandler, StatusBarTextChangedEventHandler, WebResourceRequestedEventHandler,
};
use windows::{
    Win32::{
        Foundation::{CloseHandle, HWND, RECT},
        Graphics::Gdi::{CreateRoundRectRgn, SetWindowRgn},
        System::{
            Com::CoTaskMemFree,
            Threading::{GetCurrentProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
        },
        UI::{
            Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_MENU, VK_SHIFT},
            WindowsAndMessaging::{GetClientRect, HWND_TOP, SetWindowPos, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE},
        },
    },
    core::{Interface, HSTRING, PCWSTR, PWSTR},
};
use wry::{
    NewWindowResponse, PageLoadEvent, Rect, Theme, WebView, WebViewBuilder,
    WebViewBuilderExtWindows, WebViewExtWindows,
};

#[derive(Debug)]
pub struct Added {
    pub gid: String,
    pub url: String,
    pub headers: Vec<String>,
    pub name: Option<String>,
    pub private: bool,
    pub person: bool,
    pub hold: Option<String>,
    pub row: Option<u64>,
}

/// A download on its way to aria2. `held` is the page's own one, waiting to see if aria2 gets the file.
#[derive(Debug)]
pub struct Offer {
    pub tab: u64,
    pub url: String,
    pub page: String,
    pub name: String,
    pub orphan: bool,
    pub held: Option<Dl>,
    /// Where the person wants it. None: the usual folder.
    pub dir: Option<PathBuf>,
}

pub struct Held {
    args: ICoreWebView2DownloadStartingEventArgs,
    deferral: ICoreWebView2Deferral,
    op: ICoreWebView2DownloadOperation,
    private: bool,
}

#[derive(Debug)]
pub enum Ev {
    Ui(String),
    /// A page's file begins: tab, address, name, and whether that tab was opened for it alone.
    DlBorn(u64, String, String, bool),
    Sums(String, serde_json::Value),
    Checked(u64, Option<crate::checksum::Check>),
    /// Look if this file is here: row, bytes at the last look, looks without a new byte.
    Landed(u64, i64, u8),
    Title(u64, String),
    Url(u64, String),
    Loading(u64, bool),
    Favicon(u64, String),
    Nav(u64, bool, bool),
    NavStart(u64, String),
    NavDone(u64, bool, i32, i32),
    NavRedirected(u64),
    Audio(u64, bool),
    Call(u64, bool),
    /// A video of the page left for a small window, or came out of it.
    Float(u64, bool),
    FloatOut(u64),
    /// What the page answered `App::float`.
    FloatSaid(u64, String),
    HideSaid(u64, String),
    Login(u64, crate::autofill::Said),
    Picture(u64, crate::picture::Step),
    Slim(u64, serde_json::Value),
    /// That tab has frames that were stopped and need their button.
    Embeds(u64),
    EmbedGo(u64, crate::embeds::Waiting),
    Synced(Box<crate::sync::Back>),
    SyncMade(Result<Box<crate::sync::State>, crate::sync::Trouble>),
    SyncForm(std::path::PathBuf, crate::logins::Secret),
    /// The form on the Passwords page: which login (none: a new one), site, name, password.
    LoginForm(Option<u64>, String, String, crate::logins::Secret),
    /// A long video or recording on the page: what it did, the page's address, position and length in seconds.
    Spot(u64, crate::progress::Said, String, f64, f64),
    PageAsk { aid: u64, tab: u64, origin: String, ask: Ask },
    PageMenu { aid: u64, tab: u64, x: f32, y: f32, items: Vec<(i32, String, bool)>, link: String, selection: String },
    LinkHover(u64, String),
    SignInAnswer(u64, Option<(String, String)>),
    LowMemory,
    Front(bool),
    /// Windows' contrast theme went on, off, or got other colours.
    Contrast,
    FullScreen(u64, bool),
    CloseMe(u64),
    /// A new window: its tab, the opener's, and if it stays behind.
    Popup(u64, u64, bool),
    PopupBlocked(u64, String, String, String),
    /// A window on trial went to a place no pop-up may go: its tab, the opener's, where to, from where.
    PopupStray(u64, u64, String, String),
    PopupWaited(u64),
    Hello(&'static str, u64, crate::hello::Verdict),
    HelloReady(bool),
    Update(crate::update::News),
    RedirectBlocked(u64, String, String),
    Download(Dl),
    Permission { pid: u64, tab: u64, origin: String, kind: &'static str },
    ExternalUri { tab: u64, origin: String, uri: String, user: bool },
    ExternalAnswer { origin: String, uri: String, answer: crate::extlink::Answer },
    Zoom(u64, f64),
    Upgrade(u64, String, String),
    Probed(u64, String, String, crate::sites::Probe),
    HttpChoice(u64, crate::sites::HttpChoice),
    Danger(u64, String),
    DangerChoice(u64, crate::sites::DangerChoice),
    ErrorChoice(u64, crate::sites::ErrorChoice),
    SiteCookies(u64, usize),
    SiteCleared(String, bool),
    Redirect(u64, String),
    Magnet(u64, String, bool),
    MagnetSettled(u64, String),
    Capture(u64, String),
    PageText(u64, String, String),
    TextHits(String, Vec<crate::recall::Hit>),
    ShowMe,
    Orphan(u64),
    Video(u64, crate::video::Up),
    MediaId(u64, bool, String),
    Reader(u64, String, String),
    SponsorBlock(u64, String),
    AloudPrep(u64, String),
    AloudLine(u64, usize),
    VaultOpen(String, String),
    VaultReady(Result<Box<crate::kdbx::Vault>, String>),
    Handoff(Box<Offer>),
    /// The person says where first. True: big enough for aria2 after that.
    AskWhere(Box<Offer>, bool),
    AriaRefused(u64),
    IsFile(u64),
    CutOff(u64, Instant),
    AriaAdded(Box<Added>),
    AriaFailed(u64, String, bool),
    AriaJobs(Vec<crate::aria::Job>),
    Agent(crate::agent::Call),
    Suspended(u64, bool),
    Key(Action),
    Usage(Vec<crate::monitor::Proc>),
    Crashed(u64, bool),
    Glance(u64, String),
    GlanceKey(&'static str),
    PaneFocus(u64),
    SplitDrag(f64),
    SplitDrop,
    SplitReset,
    TrPage(u64, String, String),
    Doctor(Box<crate::doctor::Report>),
    TrModel(u64, bool, String),
    TrMsg(String),
    #[cfg(feature = "servo")]
    ServoWake,
    #[cfg(feature = "servo")]
    ServoUrl(u64, String),
    #[cfg(feature = "servo")]
    ServoTitle(u64, String),
    #[cfg(feature = "servo")]
    ServoLoad(u64, bool),
    #[cfg(feature = "servo")]
    ServoGone(u64),
}

#[derive(Debug, Clone)]
pub struct Dl {
    pub id: u64,
    pub url: String,
    pub path: String,
    pub received: i64,
    pub total: i64,
    pub state: &'static str,
    pub speed: u64,
    pub note: String,
    pub private: bool,
    pub name: String,
    pub kind: &'static str,
    pub up: u64,
    pub peers: u64,
    pub seeds: u64,
    pub ratio: f64,
    pub files: usize,
}

#[derive(Debug, Clone, Copy)]
pub enum Action {
    NewTab,
    NewPrivate,
    NewBurn,
    CloseTab,
    Reopen,
    NextTab,
    PrevTab,
    Nth(usize),
    LastTab,
    Omnibox,
    /// The address bar, the tabs, the page: one on, or one back.
    Pane(bool),
    Reload,
    Back,
    Forward,
    Sidebar,
    Fullscreen,
    Settings,
    Control,
    Downloads,
    Bookmark,
    History,
    Bookmarks,
    Report,
    Dashboard,
    DevTools,
    Reader,
    Listen,
    DarkSite,
    Workspace(usize),
    Split,
    TranslatePage,
    TabSearch,
    Palette,
    FillLogin,
    Passwords,
    Picture,
    HandPage,
}

/// What a new window asked for, as WebView2 tells it before wry does.
#[derive(Default)]
pub struct Opening {
    pub gesture: bool,
    pub site: String,
    pub tab: u64,
    /// The frame it came from, 0 for the page itself. None: nobody knows.
    pub frame: Option<u32>,
}

pub type PopupQueue = VecDeque<Opening>;

pub struct Ctx {
    pub window: Rc<Window>,
    pub proxy: EventLoopProxy<Ev>,
    pub env: RefCell<Option<ICoreWebView2Environment>>,
    pub next_id: Cell<u64>,
    pub popups: RefCell<Vec<(u64, WebView)>>,
    pub dark: Cell<bool>,
    pub on_built: RefCell<Option<Box<dyn Fn(&WebView, crate::privacy_stats::Who)>>>,
    pub web_context: RefCell<wry::WebContext>,
    pub args: String,
    pub dns: Option<String>,
    pub tracking: RefCell<String>,
    pub downloads: RefCell<HashMap<u64, ICoreWebView2DownloadOperation>>,
    pub passwords: Cell<bool>,
    pub forms: Cell<bool>,
    pub smartscreen: bool,
    pub crash_reports: bool,
    pub perms: RefCell<HashMap<u64, (ICoreWebView2PermissionRequestedEventArgs, ICoreWebView2Deferral)>>,
    pub waiting: RefCell<HashMap<u64, Waiting>>,
    pub aria_on: Cell<bool>,
    pub ask_download: Cell<bool>,
    pub held: RefCell<HashMap<u64, Held>>,
    pub dl_tab: RefCell<HashMap<u64, u64>>,
    pub bypass: RefCell<std::collections::HashSet<String>>,
    pub dark_js: RefCell<Option<Rc<str>>>,
    /// The person's own rules for pages (what waits for a click), ahead of the dark one.
    pub rules_js: RefCell<String>,
    pub rewrite: RefCell<Option<Rc<dyn Fn(&str, crate::privacy_stats::Who) -> Option<String>>>>,
    pub dark_ids: Rc<RefCell<HashMap<u64, String>>>,
    pub own_envs: RefCell<HashMap<String, ICoreWebView2Environment>>,
    pub pending_envs: RefCell<Vec<PendingEnv>>,
    pub own_env_failed: RefCell<std::collections::HashSet<String>>,
    pub profiles: RefCell<HashMap<String, ICoreWebView2Profile>>,
    pub https: Rc<RefCell<crate::sites::HttpsPolicy>>,
    pub gpc: Cell<bool>,
    pub userscripts: Cell<bool>,
    pub popup_info: Rc<RefCell<PopupQueue>>,
    pub popup_policy: RefCell<crate::popup::Policy>,
    pub redirect_policy: Rc<RefCell<crate::popup::RedirectPolicy>>,
    pub docs: Rc<RefCell<HashMap<u64, Doc>>>,
    pub redirect_pass: Rc<RefCell<Option<(u64, String)>>>,
    pub api_nav: Rc<RefCell<HashMap<u64, Instant>>>,
    pub clicks: Rc<RefCell<HashMap<u64, crate::popup::Page>>>,
    pub popup_js: String,
    pub login_js: String,
    pub popup_token: String,
    pub embeds: RefCell<crate::embeds::Say>,
    pub embed_go: RefCell<Option<crate::embeds::Go>>,
    /// The frame a login field was seen in last: where to fill.
    pub login_frame: RefCell<Option<(u64, u32, ICoreWebView2Frame2)>>,
}

pub struct PendingEnv {
    pub key: String,
    rx: std::sync::mpsc::Receiver<Result<ICoreWebView2Environment, String>>,
}

#[derive(Clone, Debug, Default)]
pub struct Doc {
    pub url: String,
    pub loaded: Option<Instant>,
}

impl Ctx {
    pub fn alloc_id(&self) -> u64 {
        let id = self.next_id.get();
        self.next_id.set(id + 1);
        id
    }
}

fn read_stream(stream: &windows::Win32::System::Com::IStream) -> Vec<u8> {
    let mut out = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        let mut n = 0u32;
        let hr = unsafe { stream.Read(buf.as_mut_ptr() as _, buf.len() as u32, Some(&mut n)) };
        if hr.is_err() || n == 0 || out.len() > 256 * 1024 {
            break;
        }
        out.extend_from_slice(&buf[..n as usize]);
    }
    out
}

pub fn runtime_version() -> Option<String> {
    if cfg!(debug_assertions) && std::env::var_os("LUMEN_TEST_NO_WEBVIEW2").is_some() {
        return None;
    }
    let mut v = PWSTR::null();
    unsafe { GetAvailableCoreWebView2BrowserVersionString(PCWSTR::null(), &mut v) }.ok()?;
    let text = take(v);
    (!text.is_empty()).then_some(text)
}

pub fn webview2_present() -> bool {
    runtime_version().is_some()
}

pub fn browser_version(env: &ICoreWebView2Environment) -> String {
    let mut p = PWSTR::null();
    if unsafe { env.BrowserVersionString(&mut p) }.is_err() {
        return String::new();
    }
    take(p)
}

pub(crate) fn take(p: PWSTR) -> String {
    if p.is_null() {
        return String::new();
    }
    let s = unsafe { p.to_string() }.unwrap_or_default();
    unsafe { CoTaskMemFree(Some(p.0 as *const _)) };
    s
}

pub fn theme(dark: bool) -> Theme {
    if dark { Theme::Dark } else { Theme::Light }
}

fn page_bg(dark: bool) -> (u8, u8, u8, u8) {
    if dark { (22, 20, 19, 255) } else { (247, 244, 240, 255) }
}

const UNNEEDED: &[&str] = &[
    "SpareRendererForSitePerProcess",
    "BackForwardCache",
    "Translate",
    "MediaRouter",
    "InterestFeedContentSuggestions",
    "AutofillServerCommunication",
    "OptimizationHints",
    "msWebView2EnableShoppingFeatures",
    "msEdgeCollections",
    "msEdgeRewards",
    "msEdgeWallet",
];

fn init_on(name: &str) -> bool {
    match std::env::var("LUMEN_TEST_NOINIT") {
        Ok(list) => !list.split(',').any(|s| s.trim().eq_ignore_ascii_case(name)),
        Err(_) => true,
    }
}

pub fn browser_args(gpu_in_process: bool, share_processes: bool, video_buffer_mb: u32, config: bool, smartscreen: bool) -> String {
    // The last switch stops Microsoft's remote feature config; revocation and DRM updates still come (measured).
    let mut a = String::from(if config { "" } else { "--disable-background-networking " });
    a.push_str("--disable-features=msWebOOUI,msPdfOOUI");
    if !smartscreen {
        a.push_str(",msSmartScreenProtection");
    }
    for f in UNNEEDED {
        a.push(',');
        a.push_str(f);
    }
    if crate::headless() {
        a.push_str(",CalculateNativeWinOcclusion --disable-backgrounding-occluded-windows");
    }
    if gpu_in_process {
        a.push_str(" --in-process-gpu --enable-features=NetworkServiceInProcess2");
    }
    if share_processes {
        a.push_str(" --process-per-site");
    }
    if video_buffer_mb > 0 {
        a.push_str(&format!(" --mse-video-buffer-size-limit-mb={video_buffer_mb}"));
    }
    a.push_str(" --force-webrtc-ip-handling-policy=default_public_interface_only");
    if let Ok(extra) = std::env::var("LUMEN_ARGS") {
        a.push(' ');
        a.push_str(&extra);
    }
    a
}

#[derive(Clone, Debug, PartialEq)]
pub enum Profile {
    Main,
    Shared(String),
    Own(String),
}

impl Profile {
    #[allow(dead_code)]
    pub fn key(&self) -> &str {
        match self {
            Profile::Main => "",
            Profile::Shared(k) | Profile::Own(k) => k,
        }
    }

    pub fn agent(&self) -> bool {
        !matches!(self, Profile::Main)
    }
}

pub fn build_tab(ctx: &Rc<Ctx>, id: u64, url: Option<&str>, bounds: Rect, profile: Profile, private: bool, agent_tab: bool) -> wry::Result<WebView> {
    let env = ctx.env.borrow().clone();
    build_tab_in(ctx, id, url, bounds, env, &profile, private, agent_tab)
}

fn build_tab_in(
    ctx: &Rc<Ctx>,
    id: u64,
    url: Option<&str>,
    bounds: Rect,
    opener_env: Option<ICoreWebView2Environment>,
    profile: &Profile,
    private: bool,
    agent_tab: bool,
) -> wry::Result<WebView> {
    let dark = ctx.dark.get();
    let who = crate::privacy_stats::Who::new(id, private, profile.agent());
    let p_title = ctx.proxy.clone();
    let p_load = ctx.proxy.clone();
    let popup_ctx = ctx.clone();
    let popup_profile = profile.clone();

    let env = match profile {
        Profile::Own(key) => own_env(ctx, key),
        _ => opener_env.clone(),
    };
    if matches!(profile, Profile::Own(_)) && env.is_none() {
        return Err(wry::Error::InitScriptError);
    }
    let first = env.is_none();
    let env = if first { main_env(ctx) } else { env };
    let mut wc = env.is_none().then(|| ctx.web_context.borrow_mut());
    let base = match (env, wc.as_mut()) {
        (Some(env), _) => WebViewBuilder::new().with_environment(env),
        (None, Some(wc)) => WebViewBuilder::new_with_web_context(wc).with_additional_browser_args(ctx.args.clone()),
        (None, None) => unreachable!(),
    };
    let base = match profile {
        Profile::Shared(key) => base.with_profile_name(format!("agent-{key}")),
        _ => base,
    };
    let user_js = if !agent_tab && !private && ctx.userscripts.get() { crate::userscripts::bootstrap() } else { Vec::new() };
    let mut b = base
        .with_bounds(bounds)
        .with_visible(false)
        .with_focused(!crate::headless())
        .with_devtools(true)
        .with_hotkeys_zoom(true)
        .with_initialization_script(if init_on("COSMETIC") { crate::blocker::COSMETIC_JS } else { "" })
        .with_initialization_script(if init_on("GLANCE") { crate::glance::GLANCE_JS } else { "" })
        .with_initialization_script(if !agent_tab && !private && init_on("HIDE") { crate::hide::PICK_JS } else { "" })
        .with_initialization_script(if !agent_tab && init_on("LOGIN") { ctx.login_js.as_str() } else { "" })
        .with_initialization_script(if ctx.gpc.get() { GPC_JS } else { "" })
        .with_initialization_script(if init_on("WEBRTC") { WEBRTC_JS } else { "" })
        .with_initialization_script(if init_on("CALL") { CALL_JS } else { "" })
        .with_initialization_script(if init_on("PAINT") { PAINT_JS } else { "" })
        .with_initialization_script(if !agent_tab && !private && init_on("SPOT") { crate::progress::JS } else { "" })
        .with_initialization_script(if init_on("POPUP") { ctx.popup_js.as_str() } else { "" })
        .with_theme(theme(dark))
        .with_background_color(page_bg(dark))
        .with_incognito(private)
        .with_document_title_changed_handler(title_pacer(id, p_title))
        .with_on_page_load_handler(move |e, _| {
            let _ = p_load.send_event(Ev::Loading(id, matches!(e, PageLoadEvent::Started)));
        })
        .with_new_window_req_handler(move |uri, features| {
            let ctx = &popup_ctx;
            let Opening { gesture, site, tab, frame } = ctx.popup_info.borrow_mut().pop_front().unwrap_or_default();
            let target = crate::privacy_stats::host(&uri);
            let page = ctx.clicks.borrow().get(&tab).cloned().unwrap_or_default().click_in(frame.unwrap_or(0), &uri);
            let (block, trusted) = {
                let p = ctx.popup_policy.borrow();
                (p.block, p.trusted.clone())
            };
            let link = crate::popup::link_click(&page, &target);
            let may = !block || link || crate::popup::same_site(&site, &target) || crate::popup::trusted_site(&trusted, &site);
            let mended = if may { None } else { crate::popup::mended(&page, &uri) };
            let (uri, target) = match &mended {
                Some(was) => (was.clone(), crate::privacy_stats::host(was)),
                None => (uri, target),
            };
            let ask = crate::popup::Ask {
                gesture,
                link,
                opener: site.clone(),
                target: target.clone(),
                sign_in: crate::popup::sign_in(&uri),
                popup_rule: crate::blocker::popup_rule(&uri),
                empty: crate::popup::empty(&uri),
                mended: mended.is_some(),
            };
            let verdict = crate::popup::decide(&ask, block, &trusted);
            if verdict == crate::popup::Verdict::Deny {
                if !site.is_empty() {
                    crate::privacy_stats::popup(&site, who);
                }
                let _ = ctx.proxy.send_event(Ev::PopupBlocked(tab, target, site, uri));
                return NewWindowResponse::Deny;
            }
            let new_id = ctx.alloc_id();
            if verdict == crate::popup::Verdict::Trial {
                ctx.clicks.borrow_mut().entry(new_id).or_default().trial = Some((tab, site));
            } else if block && !agent_tab && !link && !ask.mended && !ask.sign_in && !crate::popup::trusted_site(&trusted, &site) {
                let said = page.was.clone().filter(|_| page.link && !page.veil && page.url == uri).unwrap_or_default();
                ctx.clicks.borrow_mut().entry(new_id).or_default().own = Some(crate::popup::Own { tab, site, said });
            }
            ctx.clicks.borrow_mut().entry(tab).or_default().spent = Some(Instant::now());
            // WebView2 never shows the first request of a window with no opener, so nobody could clean it later.
            let own = if mended.is_some() || crate::blocker::danger_host(&uri) {
                Some(uri.clone())
            } else if frame.is_some() && !ask.sign_in && crate::popup::alone_click(&page) {
                let clean = clean_url(&uri);
                let listed = ctx.rewrite.borrow().as_ref().and_then(|f| f(clean.as_deref().unwrap_or(&uri), who));
                listed.or(clean)
            } else {
                None
            };
            let bounds = content_bounds_now(ctx);
            match build_tab_in(ctx, new_id, own.as_deref(), bounds, Some(features.opener.environment.clone()), &popup_profile, private, agent_tab) {
                Ok(wv) => {
                    let core = wv.webview();
                    ctx.popups.borrow_mut().push((new_id, wv));
                    let _ = ctx.proxy.send_event(Ev::Popup(new_id, id, crate::popup::behind(&page)));
                    if own.is_some() { NewWindowResponse::Deny } else { NewWindowResponse::Create { webview: core } }
                }
                Err(_) => {
                    ctx.clicks.borrow_mut().remove(&new_id);
                    NewWindowResponse::Deny
                }
            }
        });
    for js in &user_js {
        b = b.with_initialization_script(js.as_str());
    }
    let agent_page = profile.agent();
    let scripts_first = !agent_page && (ctx.dark_js.borrow().is_some() || !ctx.rules_js.borrow().is_empty());
    let wv = b.build_as_child(&*ctx.window)?;
    clip_siblings(&wv);
    drop(wc);
    if first {
        ctx.env.replace(Some(wv.environment()));
    }
    set_tracking(&wv, &ctx.tracking.borrow());
    hook_page(
        &wv,
        id,
        ctx.proxy.clone(),
        ctx.rewrite.borrow().clone(),
        NavRules {
            https: ctx.https.clone(),
            redirect: ctx.redirect_policy.clone(),
            docs: ctx.docs.clone(),
            pass: ctx.redirect_pass.clone(),
            api_nav: ctx.api_nav.clone(),
            fresh: url.is_some(),
        },
        ctx.clicks.clone(),
        who,
    );
    hook_zoom(&wv, id, ctx.proxy.clone());
    crate::glance::hook(&wv, id, ctx.proxy.clone());
    hook_downloads(ctx, &wv, id, private, agent_page);
    hook_crash(&wv, id, ctx.proxy.clone());
    hook_permissions(ctx, &wv, id, agent_page);
    if !agent_page {
        hook_page_asks(ctx, &wv, id);
    }
    hook_external(&wv, id, ctx.proxy.clone(), agent_page);
    hook_popup_sensor(&wv, ctx.popup_info.clone(), id);
    hook_popup_page(&wv, id, ctx, agent_page);
    hook_ground(&wv, ctx);
    hook_rtc(&wv, who);
    hook_call(&wv, id, ctx.proxy.clone());
    keep_nothing(ctx, &wv, !agent_page && !private);
    hook_keys(&wv, ctx.proxy.clone());
    hook_focus(&wv, id, ctx.proxy.clone());
    if crate::headless() {
        set_muted(&wv, true);
    }
    ctx.dark_ids.borrow_mut().remove(&id);
    if !agent_page {
        set_page_js(ctx, &wv, id, false, url.filter(|_| scripts_first).map(str::to_string));
    }
    if let Some(f) = ctx.on_built.borrow().as_ref() {
        f(&wv, who);
    }
    // Last: a page that loads while its view is built is on the wire before any hook above can stop it.
    if let Some(u) = url.filter(|_| !scripts_first) {
        let _ = wv.load_url(u);
    }
    Ok(wv)
}

fn safe_key(key: &str) -> String {
    let k: String = key.chars().filter(|c| c.is_ascii_alphanumeric() || "-_.".contains(*c)).take(48).collect();
    if k.is_empty() || k == "." || k == ".." { "agent".into() } else { k }
}

pub fn own_env_dir(key: &str) -> PathBuf {
    crate::store::data_dir().join("agent_envs").join(safe_key(key))
}

pub fn own_env(ctx: &Rc<Ctx>, key: &str) -> Option<ICoreWebView2Environment> {
    ctx.own_envs.borrow().get(&safe_key(key)).cloned()
}

pub fn own_env_failed(ctx: &Rc<Ctx>, key: &str) -> bool {
    ctx.own_env_failed.borrow().contains(&safe_key(key))
}

fn env_options(ctx: &Ctx) -> ICoreWebView2EnvironmentOptions {
    let options = webview2_com::CoreWebView2EnvironmentOptions::default();
    unsafe {
        if !ctx.args.is_empty() {
            options.set_additional_browser_arguments(ctx.args.clone());
        }
        // Or Windows may send a crashed page's memory to Microsoft.
        options.set_is_custom_crash_reporting_enabled(!ctx.crash_reports);
    }
    ICoreWebView2EnvironmentOptions::from(options)
}

// wry would make it without the line above. None: wry makes it after all.
fn main_env(ctx: &Ctx) -> Option<ICoreWebView2Environment> {
    let dir = crate::store::data_dir().join("WebView2");
    let (tx, rx) = std::sync::mpsc::channel();
    let done = webview2_com::CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |hr, env| {
        let _ = tx.send(hr.ok().and(env));
        Ok(())
    }));
    unsafe { CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &HSTRING::from(dir.as_os_str()), &env_options(ctx), &done) }.ok()?;
    webview2_com::wait_with_pump(rx).ok().flatten()
}

pub fn start_own_env(ctx: &Rc<Ctx>, key: &str) -> bool {
    let key = safe_key(key);
    if ctx.own_envs.borrow().contains_key(&key) || ctx.own_env_failed.borrow().contains(&key) || ctx.pending_envs.borrow().iter().any(|p| p.key == key) {
        return false;
    }
    let dir = own_env_dir(&key);
    if std::fs::create_dir_all(&dir).is_err() {
        eprintln!("lumen: strict isolation: no folder for agent {key}");
        ctx.own_env_failed.borrow_mut().insert(key);
        return false;
    }
    crate::dns::write(&dir.join("EBWebView"), ctx.dns.as_deref(), Duration::ZERO);
    let (tx, rx) = std::sync::mpsc::channel();
    let made = unsafe {
        CreateCoreWebView2EnvironmentWithOptions(
            PCWSTR::null(),
            &HSTRING::from(dir.as_os_str()),
            &env_options(ctx),
            &webview2_com::CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |hr, env| {
                let out = match (hr, env) {
                    (Ok(()), Some(env)) => Ok(env),
                    (Err(e), _) => Err(e.to_string()),
                    (_, None) => Err("WebView2 gave no environment".to_string()),
                };
                let _ = tx.send(out);
                Ok(())
            })),
        )
    };
    if let Err(e) = made {
        eprintln!("lumen: strict isolation: could not ask for agent {key}'s browser: {e}");
        ctx.own_env_failed.borrow_mut().insert(key);
        return false;
    }
    ctx.pending_envs.borrow_mut().push(PendingEnv { key, rx });
    true
}

pub fn poll_own_envs(ctx: &Rc<Ctx>) -> Vec<String> {
    let mut ready = Vec::new();
    let mut keep = Vec::new();
    for p in ctx.pending_envs.borrow_mut().drain(..) {
        match p.rx.try_recv() {
            Ok(Ok(env)) => {
                ctx.own_envs.borrow_mut().insert(p.key.clone(), env);
                ready.push(p.key);
            }
            Ok(Err(e)) => {
                eprintln!("lumen: strict isolation: no browser of its own for agent {}: {e}", p.key);
                ctx.own_env_failed.borrow_mut().insert(p.key.clone());
                ready.push(p.key);
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => keep.push(p),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                ctx.own_env_failed.borrow_mut().insert(p.key.clone());
                ready.push(p.key);
            }
        }
    }
    *ctx.pending_envs.borrow_mut() = keep;
    ready
}

pub fn webview_profile(wv: &WebView) -> Option<ICoreWebView2Profile> {
    unsafe { wv.webview().cast::<ICoreWebView2_13>().ok()?.Profile().ok() }
}

pub fn profile_name(profile: &ICoreWebView2Profile) -> String {
    let mut p = PWSTR::null();
    unsafe { profile.ProfileName(&mut p).ok() };
    take(p)
}

pub fn profile_path(profile: &ICoreWebView2Profile) -> Option<PathBuf> {
    let mut p = PWSTR::null();
    unsafe { profile.ProfilePath(&mut p).ok()? };
    let s = take(p);
    (!s.is_empty()).then(|| PathBuf::from(s))
}

pub fn set_profile_download_dir(wv: &WebView, dir: &std::path::Path) {
    if let Some(profile) = webview_profile(wv) {
        unsafe {
            let _ = profile.SetDefaultDownloadFolderPath(&HSTRING::from(dir.as_os_str()));
        }
    }
}

pub fn clear_profile(profile: &ICoreWebView2Profile) {
    let Ok(p2) = profile.cast::<ICoreWebView2Profile2>() else { return };
    let done = webview2_com::ClearBrowsingDataCompletedHandler::create(Box::new(|_| Ok(())));
    unsafe {
        let _ = p2.ClearBrowsingData(COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_PROFILE, &done);
    }
}

pub fn remember_profile(ctx: &Rc<Ctx>, key: &str, wv: &WebView) {
    if key.is_empty() {
        return;
    }
    if let Some(p) = webview_profile(wv) {
        ctx.profiles.borrow_mut().entry(safe_key(key)).or_insert(p);
    }
}

pub fn purge_profile(ctx: &Rc<Ctx>, key: &str, strict: bool) {
    if key.is_empty() {
        return;
    }
    let key = safe_key(key);
    if let Some(p) = ctx.profiles.borrow_mut().remove(&key) {
        clear_profile(&p);
    }
    if strict {
        ctx.own_envs.borrow_mut().remove(&key);
        own_env_dir(&key).is_dir().then(|| delete_profile_files(own_env_dir(&key)));
    }
    queue_purge_in(&crate::store::data_dir(), &key);
}

fn purge_queue_path(dir: &std::path::Path) -> PathBuf {
    dir.join("agent_purge.json")
}

fn queue_purge_in(dir: &std::path::Path, key: &str) {
    let path = purge_queue_path(dir);
    let mut list: Vec<String> = std::fs::read_to_string(&path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let key = safe_key(key);
    if !list.contains(&key) {
        list.push(key);
    }
    list.truncate(200);
    let tmp = path.with_extension("tmp");
    if let Ok(json) = serde_json::to_string(&list)
        && std::fs::write(&tmp, json).is_ok()
    {
        let _ = std::fs::rename(&tmp, &path);
    }
}

pub fn purge_at_start() {
    purge_at_start_in(&crate::store::data_dir(), &crate::store::data_dir().join("WebView2").join("EBWebView"));
}

fn purge_at_start_in(dir: &std::path::Path, wv_root: &std::path::Path) {
    let path = purge_queue_path(dir);
    let Ok(text) = std::fs::read_to_string(&path) else { return };
    let _ = std::fs::remove_file(&path);
    let list: Vec<String> = serde_json::from_str(&text).unwrap_or_default();
    for key in list {
        let key = safe_key(&key);
        for p in profile_dirs(wv_root, &key) {
            let _ = std::fs::remove_dir_all(p);
        }
        let env = dir.join("agent_envs").join(&key);
        if env.is_dir() {
            let _ = std::fs::remove_dir_all(env);
        }
    }
}

fn profile_dirs(wv_root: &std::path::Path, key: &str) -> Vec<PathBuf> {
    let needle = format!("agent-{}", safe_key(key));
    let mut out = vec![wv_root.join(format!("WV2Profile_{needle}"))];
    for e in std::fs::read_dir(wv_root).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if name.ends_with(&needle) && e.path().is_dir() {
            out.push(e.path());
        }
    }
    out.sort();
    out.dedup();
    out
}

pub fn delete_profile_files(dir: PathBuf) {
    let _ = std::thread::Builder::new().name("lumen-agent-purge".into()).spawn(move || {
        for _ in 0..12 {
            if !dir.exists() {
                return;
            }
            if std::fs::remove_dir_all(&dir).is_ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(350));
        }
    });
}

pub fn build_hidden(ctx: &Rc<Ctx>, bounds: Rect) -> Option<WebView> {
    let env = ctx.env.borrow().clone()?;
    let dark = ctx.dark.get();
    WebViewBuilder::new()
        .with_environment(env)
        .with_bounds(bounds)
        .with_visible(false)
        .with_focused(false)
        .with_theme(theme(dark))
        .with_background_color(page_bg(dark))
        .build_as_child(&*ctx.window)
        .ok()
}

fn content_bounds_now(ctx: &Ctx) -> Rect {
    let size = ctx.window.inner_size();
    Rect {
        position: wry::dpi::PhysicalPosition::new(0, 0).into(),
        size: wry::dpi::PhysicalSize::new(size.width, size.height).into(),
    }
}

fn title_pacer(id: u64, proxy: EventLoopProxy<Ev>) -> impl Fn(String) + 'static {
    use crate::pacing::{TITLE_GAP, Throttle};
    use std::sync::{Arc, Mutex};
    struct State {
        gate: Throttle<String>,
        sent: String,
        waiting: bool,
    }
    let st = Arc::new(Mutex::new(State { gate: Throttle::default(), sent: String::new(), waiting: false }));
    move |t: String| {
        let Ok(mut s) = st.lock() else { return };
        let now = Instant::now();
        match s.gate.offer(now, TITLE_GAP, t) {
            Some(t) => {
                if t != s.sent {
                    s.sent = t.clone();
                    let _ = proxy.send_event(Ev::Title(id, t));
                }
            }
            None if !s.waiting => {
                s.waiting = true;
                let (st, proxy) = (st.clone(), proxy.clone());
                let wait = s.gate.due(TITLE_GAP).map_or(TITLE_GAP, |d| d.saturating_duration_since(now));
                let _ = std::thread::Builder::new().name("lumen-title".into()).spawn(move || {
                    std::thread::sleep(wait + Duration::from_millis(2));
                    let Ok(mut s) = st.lock() else { return };
                    s.waiting = false;
                    if let Some(t) = s.gate.release(Instant::now(), TITLE_GAP)
                        && t != s.sent
                    {
                        s.sent = t.clone();
                        let _ = proxy.send_event(Ev::Title(id, t));
                    }
                });
            }
            None => {}
        }
    }
}

fn history_nav(args: &ICoreWebView2NavigationStartingEventArgs) -> bool {
    let Ok(third) = args.cast::<ICoreWebView2NavigationStartingEventArgs3>() else {
        return true;
    };
    let mut kind = COREWEBVIEW2_NAVIGATION_KIND_NEW_DOCUMENT;
    if unsafe { third.NavigationKind(&mut kind) }.is_err() {
        return true;
    }
    kind == COREWEBVIEW2_NAVIGATION_KIND_BACK_OR_FORWARD || kind == COREWEBVIEW2_NAVIGATION_KIND_RELOAD
}

struct NavRules {
    https: Rc<RefCell<crate::sites::HttpsPolicy>>,
    redirect: Rc<RefCell<crate::popup::RedirectPolicy>>,
    docs: Rc<RefCell<HashMap<u64, Doc>>>,
    pass: Rc<RefCell<Option<(u64, String)>>>,
    api_nav: Rc<RefCell<HashMap<u64, Instant>>>,
    fresh: bool,
}

const API_NAV: Duration = Duration::from_secs(2);

/// A page load that gets its answer from Lumen. Cancelled in NavigationStarting, the first request of a new page view, and one
/// a frame asked for its page, still reach the server (measured, WebView2 159). WebView2 shows them to us before they go.
struct Turn {
    url: String,
    posts: bool,
    answer: Answer,
}

enum Answer {
    Clean(String),
    /// No page at all, and what to tell the app if it was not told yet.
    Refuse(Option<Ev>),
}

fn same_request(a: &str, b: &str) -> bool {
    let bare = |u: &str| u.split('#').next().unwrap_or("").to_string();
    bare(a) == bare(b)
}

fn posts(args: &ICoreWebView2NavigationStartingEventArgs) -> bool {
    let mut has = windows::core::BOOL::default();
    let asked = unsafe { args.RequestHeaders().and_then(|h| h.Contains(&HSTRING::from("Content-Type"), &mut has)) };
    asked.is_ok() && has.as_bool()
}

/// Once for each load, so a site that puts its tags back cannot send us round in circles.
fn answer_turns(wv: &WebView, turn: Rc<RefCell<Option<Turn>>>, refused: Rc<RefCell<Option<Ev>>>) {
    let core = wv.webview();
    let environment = wv.environment();
    let mut token = 0i64;
    unsafe {
        let _ = core.AddWebResourceRequestedFilter(&HSTRING::from("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT);
        let _ = core.add_WebResourceRequested(
            &WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args.filter(|_| turn.borrow().is_some()) else { return Ok(()) };
                let mut u = PWSTR::null();
                args.Request()?.Uri(&mut u)?;
                let u = take(u);
                let Some(t) = turn.borrow_mut().take_if(|t| same_request(&t.url, &u)) else { return Ok(()) };
                let (code, reason, headers) = match &t.answer {
                    Answer::Clean(to) => (307, "Temporary Redirect", format!("Location: {to}")),
                    Answer::Refuse(_) => (204, "No Content", String::new()),
                };
                // Told when the load is over: a view dropped before that lets the request go after all.
                if let Answer::Refuse(ev) = t.answer {
                    refused.replace(ev);
                }
                let reply = environment.CreateWebResourceResponse(None, code, &HSTRING::from(reason), &HSTRING::from(headers))?;
                args.SetResponse(&reply)
            })),
            &mut token,
        );
    }
}

fn hook_page(
    wv: &WebView,
    id: u64,
    proxy: EventLoopProxy<Ev>,
    rewrite: Option<Rc<dyn Fn(&str, crate::privacy_stats::Who) -> Option<String>>>,
    rules: NavRules,
    clicks: Rc<RefCell<HashMap<u64, crate::popup::Page>>>,
    who: crate::privacy_stats::Who,
) {
    let NavRules { https, redirect, docs, pass, api_nav, fresh } = rules;
    let core = wv.webview();
    let mut token = 0i64;
    let turn = Rc::new(RefCell::new(None::<Turn>));
    let refused = Rc::new(RefCell::new(None::<Ev>));
    let fresh = Cell::new(fresh);
    answer_turns(wv, turn.clone(), refused.clone());
    unsafe {
        let p = proxy.clone();
        let (d_start, pass_start, turn_start, stray) = (docs.clone(), pass.clone(), turn.clone(), refused.clone());
        let _ = core.add_NavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut redirected = Default::default();
                let _ = args.IsRedirected(&mut redirected);
                let mut u = PWSTR::null();
                args.Uri(&mut u)?;
                let u = take(u);
                if redirected.as_bool() {
                    let own = clicks.borrow_mut().remove(&id).and_then(|p| p.own);
                    if let Some(own) = own {
                        let to = crate::privacy_stats::host(&u);
                        if !own.may_go(&u) {
                            crate::privacy_stats::popup(&own.site, who);
                            stray.replace(Some(Ev::PopupStray(id, own.tab, to, own.site)));
                            return args.SetCancel(true);
                        }
                        if crate::popup::same_site(&own.site, &to) {
                            clicks.borrow_mut().entry(id).or_default().own = Some(own);
                        }
                    }
                    let _ = p.send_event(Ev::NavRedirected(id));
                    return Ok(());
                }
                turn_start.replace(None);
                if u.starts_with("magnet:") {
                    args.SetCancel(true)?;
                    let clicked = clicks.borrow().get(&id).is_some_and(|p| crate::popup::clicked_magnet(p, &u));
                    let _ = p.send_event(Ev::Magnet(id, u, clicked));
                    return Ok(());
                }
                if u.starts_with("lumen-http:") {
                    args.SetCancel(true)?;
                    if let Some(choice) = crate::sites::parse_http_choice(&u) {
                        let _ = p.send_event(Ev::HttpChoice(id, choice));
                    }
                    return Ok(());
                }
                if u.starts_with("lumen-error:") {
                    args.SetCancel(true)?;
                    if let Some(choice) = crate::sites::parse_error_choice(&u) {
                        let _ = p.send_event(Ev::ErrorChoice(id, choice));
                    }
                    return Ok(());
                }
                if u.starts_with("lumen-danger:") {
                    args.SetCancel(true)?;
                    if let Some(choice) = crate::sites::parse_danger_choice(&u) {
                        let _ = p.send_event(Ev::DangerChoice(id, choice));
                    }
                    return Ok(());
                }
                let first = crate::popup::web_page(&u) && fresh.replace(false);
                // A cancel comes too late for the first page of a view, and for a page a frame sends away: the request is answered too.
                let refuse = |ev: Ev| {
                    let told = if first { Some(ev) } else { let _ = p.send_event(ev); None };
                    turn_start.replace(Some(Turn { url: u.clone(), posts: false, answer: Answer::Refuse(told) }));
                    if first { Ok(()) } else { args.SetCancel(true) }
                };
                if crate::blocker::danger_host(&u) {
                    return refuse(Ev::Danger(id, u.clone()));
                }
                let mut served = windows::core::BOOL::default();
                let _ = args.IsRedirected(&mut served);
                let doc = d_start.borrow().get(&id).cloned().unwrap_or_default();
                let from = crate::privacy_stats::host(&doc.url);
                let person = clicks.borrow().get(&id).cloned().unwrap_or_default();
                let ours = api_nav.borrow_mut().remove(&id).is_some_and(|t| t.elapsed() <= API_NAV);
                let web = crate::popup::web_page(&u);
                if let Some((opener, site)) = person.trial.clone().filter(|_| web)
                    && !ours
                    && !crate::popup::asked_nav(&person, &u)
                    && !crate::popup::passes_trial(&site, &u)
                {
                    crate::privacy_stats::popup(&site, who);
                    let stray = Ev::PopupStray(id, opener, crate::privacy_stats::host(&u), site);
                    turn_start.replace(Some(Turn { url: u, posts: false, answer: Answer::Refuse(Some(stray)) }));
                    return Ok(());
                }
                if let Some(own) = person.own.clone().filter(|o| web && !o.may_go(&u))
                    && !ours
                {
                    crate::privacy_stats::popup(&own.site, who);
                    let stray = Ev::PopupStray(id, own.tab, crate::privacy_stats::host(&u), own.site);
                    turn_start.replace(Some(Turn { url: u, posts: false, answer: Answer::Refuse(Some(stray)) }));
                    return Ok(());
                }
                let step = crate::popup::Step {
                    gesture: ours || history_nav(&args) || (crate::popup::asked_nav(&person, &u) && !crate::popup::used_up(&person, &doc.url, &u)),
                    redirected: served.as_bool(),
                    from: doc.url,
                    to: u.clone(),
                    loaded: doc.loaded.map(|t| t.elapsed()).unwrap_or_default(),
                    full: crate::popup::left_full(&person, &u) || crate::popup::touched(&person),
                    agent: who.agent,
                };
                let mut once = pass_start.borrow_mut();
                let asked = matches!(once.as_ref(), Some((t, url)) if *t == id && *url == u);
                if asked {
                    *once = None;
                }
                drop(once);
                let (block, allowed) = {
                    let r = redirect.borrow();
                    (r.block, r.allowed.clone())
                };
                if !asked && crate::popup::blocks_redirect(&step, block, &allowed) {
                    crate::privacy_stats::redirect(&from, who);
                    return refuse(Ev::RedirectBlocked(id, u.clone(), from));
                }
                if let Some(secure) = crate::sites::https_upgrade(&u, &https.borrow()) {
                    crate::privacy_stats::https_upgrade(&crate::privacy_stats::host(&u), who);
                    return refuse(Ev::Upgrade(id, secure, u.clone()));
                }
                let _ = p.send_event(Ev::NavStart(id, u.clone()));
                clicks.borrow_mut().remove(&id);
                let passed = person.trial.clone().filter(|_| web && !who.agent).map(|(tab, site)| crate::popup::Own { tab, site, said: String::new() });
                if let Some(trial) = person.trial.filter(|_| !web) {
                    clicks.borrow_mut().entry(id).or_default().trial = Some(trial);
                }
                if let Some(own) = person.own.or(passed).filter(|o| !web || crate::popup::same_site(&o.site, &crate::privacy_stats::host(&u))) {
                    clicks.borrow_mut().entry(id).or_default().own = Some(own);
                }
                let clean = clean_url(&u);
                let listed = rewrite.as_ref().and_then(|f| f(clean.as_deref().unwrap_or(&u), who));
                if let Some(clean) = listed.or(clean) {
                    turn_start.replace(Some(Turn { url: u, posts: posts(&args), answer: Answer::Clean(clean) }));
                }
                Ok(())
            })),
            &mut token,
        );

        let p = proxy.clone();
        let d_src = docs.clone();
        let _ = core.add_SourceChanged(
            &SourceChangedEventHandler::create(Box::new(move |w, args| {
                if let Some(w) = w {
                    let mut s = PWSTR::null();
                    w.Source(&mut s)?;
                    let url = take(s);
                    let mut fresh = windows::core::BOOL::default();
                    if let Some(args) = args {
                        let _ = args.IsNewDocument(&mut fresh);
                    }
                    if fresh.as_bool()
                        && crate::popup::web_page(&url)
                        && let Some(t) = turn.take()
                    {
                        match t.answer {
                            Answer::Clean(to) if !t.posts && same_request(&t.url, &url) => {
                                let _ = p.send_event(Ev::Redirect(id, to));
                            }
                            Answer::Clean(_) => {}
                            Answer::Refuse(Some(ev)) => {
                                let _ = p.send_event(ev);
                            }
                            Answer::Refuse(None) => {}
                        }
                    }
                    let mut d = d_src.borrow_mut();
                    let doc = d.entry(id).or_default();
                    doc.url = url.clone();
                    doc.loaded = None;
                    let _ = p.send_event(Ev::Url(id, url));
                }
                Ok(())
            })),
            &mut token,
        );

        let p = proxy.clone();
        let d_done = docs.clone();
        let _ = core.add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut ok = Default::default();
                let _ = args.IsSuccess(&mut ok);
                let mut err = COREWEBVIEW2_WEB_ERROR_STATUS::default();
                let _ = args.WebErrorStatus(&mut err);
                let told = refused.take();
                if told.is_some() {
                    err = COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED;
                }
                let mut http = 0i32;
                if let Ok(second) = args.cast::<ICoreWebView2NavigationCompletedEventArgs2>() {
                    let _ = second.HttpStatusCode(&mut http);
                }
                if ok.as_bool()
                    && let Some(doc) = d_done.borrow_mut().get_mut(&id)
                {
                    doc.loaded = Some(Instant::now());
                }
                let _ = p.send_event(Ev::NavDone(id, ok.as_bool() && told.is_none(), err.0, http));
                if let Some(ev) = told {
                    let _ = p.send_event(ev);
                }
                Ok(())
            })),
            &mut token,
        );

        let p = proxy.clone();
        let _ = core.add_HistoryChanged(
            &HistoryChangedEventHandler::create(Box::new(move |w, _| {
                if let Some(w) = w {
                    let (mut b, mut f) = (Default::default(), Default::default());
                    w.CanGoBack(&mut b)?;
                    w.CanGoForward(&mut f)?;
                    let _ = p.send_event(Ev::Nav(id, b.as_bool(), f.as_bool()));
                }
                Ok(())
            })),
            &mut token,
        );

        let p = proxy.clone();
        let _ = core.add_ContainsFullScreenElementChanged(
            &ContainsFullScreenElementChangedEventHandler::create(Box::new(move |w, _| {
                if let Some(w) = w {
                    let mut fs = Default::default();
                    w.ContainsFullScreenElement(&mut fs)?;
                    let _ = p.send_event(Ev::FullScreen(id, fs.as_bool()));
                }
                Ok(())
            })),
            &mut token,
        );

        let p = proxy.clone();
        let _ = core.add_WindowCloseRequested(
            &WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
                let _ = p.send_event(Ev::CloseMe(id));
                Ok(())
            })),
            &mut token,
        );

        if let Ok(c15) = core.cast::<ICoreWebView2_15>() {
            let p = proxy.clone();
            let _ = c15.add_FaviconChanged(
                &FaviconChangedEventHandler::create(Box::new(move |w, _| {
                    let Some(w) = w.and_then(|w| w.cast::<ICoreWebView2_15>().ok()) else { return Ok(()) };
                    let p = p.clone();
                    w.GetFavicon(
                        COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG,
                        &GetFaviconCompletedHandler::create(Box::new(move |hr, stream| {
                            if hr.is_ok()
                                && let Some(stream) = stream
                            {
                                let png = read_stream(&stream);
                                if !png.is_empty() {
                                    use base64::Engine as _;
                                    let b64 = base64::engine::general_purpose::STANDARD.encode(png);
                                    let _ = p.send_event(Ev::Favicon(id, format!("data:image/png;base64,{b64}")));
                                }
                            }
                            Ok(())
                        })),
                    )?;
                    Ok(())
                })),
                &mut token,
            );
        }

        if let Ok(c8) = core.cast::<ICoreWebView2_8>() {
            let p = proxy.clone();
            let _ = c8.add_IsDocumentPlayingAudioChanged(
                &IsDocumentPlayingAudioChangedEventHandler::create(Box::new(move |w, _| {
                    if let Some(w) = w.and_then(|w| w.cast::<ICoreWebView2_8>().ok()) {
                        let mut on = Default::default();
                        w.IsDocumentPlayingAudio(&mut on)?;
                        let _ = p.send_event(Ev::Audio(id, on.as_bool()));
                    }
                    Ok(())
                })),
                &mut token,
            );
        }

        if init_on("MEDIA") {
            let _ = core.AddScriptToExecuteOnDocumentCreated(
                &HSTRING::from(crate::pagekit::MEDIA_SHIM),
                &AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(|_, _| Ok(()))),
            );
        }
        if init_on("GATE") {
            let _ = core.AddScriptToExecuteOnDocumentCreated(
                &HSTRING::from(crate::pagekit::AV1_GATE),
                &AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(|_, _| Ok(()))),
            );
        }
    }
}

fn hook_keys(wv: &WebView, proxy: EventLoopProxy<Ev>) {
    let controller = wv.controller();
    let mut token = 0i64;
    unsafe {
        let _ = controller.add_AcceleratorKeyPressed(
            &AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
                args.KeyEventKind(&mut kind)?;
                let mut vk = 0u32;
                args.VirtualKey(&mut vk)?;
                const ALT: u32 = 0x12;
                const F10: u32 = 0x79;
                if vk == ALT || vk == F10 {
                    args.SetHandled(true)?;
                    return Ok(());
                }
                if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                    && kind != COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN
                {
                    return Ok(());
                }
                let mut status = COREWEBVIEW2_PHYSICAL_KEY_STATUS::default();
                args.PhysicalKeyStatus(&mut status)?;
                let down = |k: u16| GetAsyncKeyState(k as i32) < 0;
                let (ctrl, shift, alt) = (down(VK_CONTROL.0), down(VK_SHIFT.0), down(VK_MENU.0));
                if let Some(a) = map_key(vk, ctrl, shift, alt) {
                    args.SetHandled(true)?;
                    let repeat = status.WasKeyDown.as_bool();
                    if !repeat || matches!(a, Action::NextTab | Action::PrevTab) {
                        let _ = proxy.send_event(Ev::Key(a));
                    }
                }
                Ok(())
            })),
            &mut token,
        );
    }
}

fn hook_focus(wv: &WebView, id: u64, proxy: EventLoopProxy<Ev>) {
    let mut token = 0i64;
    unsafe {
        let _ = wv.controller().add_GotFocus(
            &FocusChangedEventHandler::create(Box::new(move |_, _| {
                let _ = proxy.send_event(Ev::PaneFocus(id));
                Ok(())
            })),
            &mut token,
        );
    }
}

fn hook_zoom(wv: &WebView, id: u64, proxy: EventLoopProxy<Ev>) {
    let mut token = 0i64;
    unsafe {
        let _ = wv.controller().add_ZoomFactorChanged(
            &ZoomFactorChangedEventHandler::create(Box::new(move |c, _| {
                if let Some(c) = c {
                    let mut f = 1.0f64;
                    if c.ZoomFactor(&mut f).is_ok() {
                        let _ = proxy.send_event(Ev::Zoom(id, f));
                    }
                }
                Ok(())
            })),
            &mut token,
        );
    }
}

pub fn zoom_factor(wv: &WebView) -> Option<f64> {
    let mut f = 1.0f64;
    unsafe { wv.controller().ZoomFactor(&mut f).ok().map(|_| f) }
}

pub fn set_zoom_factor(wv: &WebView, f: f64) -> bool {
    unsafe { wv.controller().SetZoomFactor(f).is_ok() }
}

pub fn cookie_count(wv: &WebView, url: &str, done: impl FnOnce(usize) + 'static) {
    cookie_list(wv, url, move |list| done(list.len()));
}

fn cookie_list(wv: &WebView, url: &str, done: impl FnOnce(Vec<ICoreWebView2Cookie>) + 'static) {
    let done = Rc::new(RefCell::new(Some(done)));
    let fire = {
        let done = done.clone();
        move |v: Vec<ICoreWebView2Cookie>| {
            if let Some(f) = done.borrow_mut().take() {
                f(v);
            }
        }
    };
    let fire2 = fire.clone();
    let asked = unsafe {
        wv.webview().cast::<ICoreWebView2_2>().and_then(|c| c.CookieManager()).and_then(|m| {
            m.GetCookies(
                &HSTRING::from(url),
                &GetCookiesCompletedHandler::create(Box::new(move |hr, list| {
                    let mut out = Vec::new();
                    if hr.is_ok()
                        && let Some(list) = list
                    {
                        let mut n = 0u32;
                        let _ = list.Count(&mut n);
                        for i in 0..n {
                            if let Ok(c) = list.GetValueAtIndex(i) {
                                out.push(c);
                            }
                        }
                    }
                    fire2(out);
                    Ok(())
                })),
            )
        })
    };
    if asked.is_err() {
        fire(Vec::new());
    }
}

pub fn clear_site(wv: &WebView, origin: &str, done: impl FnOnce(bool) + 'static) {
    let url = format!("{}/", origin.trim_end_matches('/'));
    let core = wv.webview();
    let origin = origin.to_string();
    cookie_list(wv, &url, move |list| unsafe {
        if let Ok(m) = core.cast::<ICoreWebView2_2>().and_then(|c| c.CookieManager()) {
            for c in &list {
                let _ = m.DeleteCookie(c);
            }
        }
        let params = serde_json::json!({"origin": origin, "storageTypes": "all"}).to_string();
        let _ = core.CallDevToolsProtocolMethod(
            &HSTRING::from("Storage.clearDataForOrigin"),
            &HSTRING::from(params),
            &CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |hr, _| {
                done(hr.is_ok());
                Ok(())
            })),
        );
    });
}

const GPC_JS: &str = "try{Object.defineProperty(Navigator.prototype,'globalPrivacyControl',{get:()=>true,configurable:true});Object.defineProperty(Navigator.prototype,'doNotTrack',{get:()=>'1',configurable:true})}catch(e){}";

const WEBRTC_JS: &str = "try{const O=window.RTCPeerConnection;if(O){window.RTCPeerConnection=function(c,i){const pc=new O(c,i);let n=false;pc.addEventListener('icecandidate',e=>{if(!n&&e.candidate){n=true;try{window.chrome.webview.postMessage({lumen:'rtc'})}catch(_){}}});return pc};window.RTCPeerConnection.prototype=O.prototype}}catch(e){}";

const PAINTED: &str = r#"{"lumen":"painted"}"#;

const PAINT_JS: &str = r#"try{(()=>{if(window!==window.top)return;const W=window.chrome&&window.chrome.webview;if(!W)return;
const P=W.postMessage.bind(W);
new PerformanceObserver((l,o)=>{if(!l.getEntriesByName('first-contentful-paint').length)return;o.disconnect();P({lumen:'painted'})}).observe({type:'paint',buffered:true});
})()}catch(e){}"#;

const CALL_JS: &str = r#"try{(()=>{if(window!==window.top)return;const W=window.chrome&&window.chrome.webview;if(!W)return;
const live=new Set(),pcs=new Set();let last=false,tick=0;
const up=s=>s==='connected'||s==='connecting'||s==='checking'||s==='completed'||s==='new';
const say=()=>{let on=false;for(const t of live){if(t.readyState==='live'){on=true}else live.delete(t)}
 for(const p of pcs){const s=p.connectionState||p.iceConnectionState;if(s==='closed'||s==='failed'){pcs.delete(p)}else if(up(s)&&p.remoteDescription){on=true}}
 if(on!==last){last=on;try{W.postMessage({lumen:'call',on})}catch(_){}}
 if((live.size||pcs.size)&&!tick)tick=setInterval(say,15000);if(!live.size&&!pcs.size&&tick){clearInterval(tick);tick=0}};
const keep=st=>{try{for(const t of st.getTracks()){live.add(t);t.addEventListener('ended',say)}}catch(_){}say();return st};
const md=navigator.mediaDevices;
if(md)for(const k of['getUserMedia','getDisplayMedia']){const f=md[k];if(f)md[k]=function(...a){return f.apply(this,a).then(keep)}}
const T=window.MediaStreamTrack&&MediaStreamTrack.prototype;if(T&&T.stop){const f=T.stop;T.stop=function(){f.apply(this);say()}}
const P=window.RTCPeerConnection&&RTCPeerConnection.prototype;
if(P&&P.setRemoteDescription){const f=P.setRemoteDescription;P.setRemoteDescription=function(...a){if(!pcs.has(this)){pcs.add(this);this.addEventListener('connectionstatechange',say);this.addEventListener('iceconnectionstatechange',say)}const r=f.apply(this,a);Promise.resolve(r).then(say,say);return r}}
if(P&&P.close){const f=P.close;P.close=function(){f.apply(this);say()}}
})()}catch(e){}"#;

fn hook_crash(wv: &WebView, id: u64, proxy: EventLoopProxy<Ev>) {
    let mut token = 0i64;
    unsafe {
        let _ = wv.webview().add_ProcessFailed(
            &ProcessFailedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                let _ = args.ProcessFailedKind(&mut kind);
                let dead_page = kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED;
                let whole_browser = kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED;
                if dead_page || whole_browser {
                    let _ = proxy.send_event(Ev::Crashed(id, whole_browser));
                }
                Ok(())
            })),
            &mut token,
        );
    }
}

pub fn map_key(vk: u32, ctrl: bool, shift: bool, alt: bool) -> Option<Action> {
    use Action::*;
    const TAB: u32 = 0x09;
    const LEFT: u32 = 0x25;
    const RIGHT: u32 = 0x27;
    const F5: u32 = 0x74;
    const F6: u32 = 0x75;
    const F7: u32 = 0x76;
    const F8: u32 = 0x77;
    const F9: u32 = 0x78;
    const F11: u32 = 0x7A;
    const F12: u32 = 0x7B;
    const ESC: u32 = 0x1B;
    const COMMA: u32 = 0xBC;
    const BACKSLASH: u32 = 0xDC;
    let k = |c: char| c as u32;
    Some(match (ctrl, shift, alt, vk) {
        (true, false, false, v) if v == k('T') => NewTab,
        (true, true, false, v) if v == k('N') => NewPrivate,
        (true, true, false, v) if v == k('E') => NewBurn,
        (true, true, false, v) if v == k('T') => Reopen,
        (true, false, false, v) if v == k('W') => CloseTab,
        (true, false, false, v) if v == k('L') => Omnibox,
        (true, false, false, v) if v == k('K') => Palette,
        (true, true, false, v) if v == k('L') => FillLogin,
        (true, true, false, v) if v == k('P') => Passwords,
        (true, true, false, v) if v == k('S') => Picture,
        (true, true, false, v) if v == k('H') => HandPage,
        (false, false, false, F6) => Pane(false),
        (false, true, false, F6) => Pane(true),
        (true, false, false, TAB) => NextTab,
        (true, true, false, TAB) => PrevTab,
        (true, false, false, v) if (k('1')..=k('8')).contains(&v) => Nth((v - k('1')) as usize),
        (true, false, false, v) if v == k('9') => LastTab,
        (true, false, false, v) if v == k('R') => Reload,
        (false, false, false, F5) => Reload,
        (false, false, true, LEFT) => Back,
        (false, false, true, RIGHT) => Forward,
        (true, false, false, v) if v == k('B') => Sidebar,
        (false, false, false, F11) => Fullscreen,
        (true, false, false, COMMA) => Settings,
        (false, false, false, F12) => DevTools,
        (false, false, false, F9) => Reader,
        (false, false, false, F7) => Listen,
        (false, false, false, F8) => TranslatePage,
        (false, true, false, F9) => DarkSite,
        (false, true, false, ESC) => Control,
        (true, false, false, BACKSLASH) => Split,
        (true, false, false, v) if v == k('J') => Downloads,
        (true, false, false, v) if v == k('D') => Bookmark,
        (true, false, false, v) if v == k('H') => History,
        (true, true, false, v) if v == k('O') => Bookmarks,
        (true, true, false, v) if v == k('R') => Report,
        (true, true, false, v) if v == k('D') => Dashboard,
        (true, true, false, v) if v == k('A') => TabSearch,
        (true, true, false, v) if v == k('I') => DevTools,
        (true, false, true, v) if (k('1')..=k('4')).contains(&v) => Workspace((v - k('1')) as usize),
        _ => return None,
    })
}

static NEXT_DL: AtomicU64 = AtomicU64::new(1);
/// aria2 does not split a file smaller than this, so it would only ask the site twice.
const WORTH_SPLITTING: i64 = 1 << 20;

fn dl_state(op: &ICoreWebView2DownloadOperation, id: u64, private: bool) -> Dl {
    unsafe {
        let (mut uri, mut path) = (PWSTR::null(), PWSTR::null());
        let _ = op.Uri(&mut uri);
        let _ = op.ResultFilePath(&mut path);
        let (mut got, mut total) = (0i64, 0i64);
        let _ = op.BytesReceived(&mut got);
        let _ = op.TotalBytesToReceive(&mut total);
        let mut st = COREWEBVIEW2_DOWNLOAD_STATE::default();
        let _ = op.State(&mut st);
        let mut resumable = Default::default();
        let _ = op.CanResume(&mut resumable);
        let state = match st {
            COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED => "done",
            COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED if resumable.as_bool() => "paused",
            COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED => "failed",
            _ => "progress",
        };
        Dl {
            id,
            url: take(uri),
            path: take(path),
            received: got,
            total,
            state,
            speed: 0,
            note: if state == "failed" { why_it_stopped(op).into() } else { String::new() },
            private,
            name: String::new(),
            kind: "file",
            up: 0,
            peers: 0,
            seeds: 0,
            ratio: 0.0,
            files: 1,
        }
    }
}

fn why_it_stopped(op: &ICoreWebView2DownloadOperation) -> &'static str {
    let mut r = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON::default();
    let _ = unsafe { op.InterruptReason(&mut r) };
    match r {
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_NO_SPACE => "the disk is full",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_ACCESS_DENIED | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_NAME_TOO_LONG => "Windows did not let Lumen write the file",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_MALICIOUS
        | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_BLOCKED_BY_POLICY
        | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_SECURITY_CHECK_FAILED => "Windows blocked it as unsafe",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_FAILED
        | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_TIMEOUT
        | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_DISCONNECTED
        | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_SERVER_DOWN => "the connection was lost",
        r if (COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_FAILED.0..=COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_CROSS_ORIGIN_REDIRECT.0).contains(&r.0) => "the site refused it",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED => "cancelled",
        _ => "",
    }
}

fn hook_downloads(ctx: &Rc<Ctx>, wv: &WebView, tab: u64, private: bool, agent: bool) {
    if let Ok(c9) = wv.webview().cast::<ICoreWebView2_9>() {
        let mut token = 0i64;
        unsafe {
            let _ = c9.add_IsDefaultDownloadDialogOpenChanged(
                &IsDefaultDownloadDialogOpenChangedEventHandler::create(Box::new(|w, _| {
                    if let Some(w) = w.and_then(|w| w.cast::<ICoreWebView2_9>().ok()) {
                        let mut open = Default::default();
                        if w.IsDefaultDownloadDialogOpen(&mut open).is_ok() && open.as_bool() {
                            let _ = w.CloseDefaultDownloadDialog();
                        }
                    }
                    Ok(())
                })),
                &mut token,
            );
        }
    }
    let Ok(c4) = wv.webview().cast::<ICoreWebView2_4>() else { return };
    let ctx = ctx.clone();
    let mut token = 0i64;
    unsafe {
        let _ = c4.add_DownloadStarting(
            &DownloadStartingEventHandler::create(Box::new(move |sender, args| {
                let Some(args) = args else { return Ok(()) };
                args.SetHandled(true)?;
                let op = args.DownloadOperation()?;
                let mut u = PWSTR::null();
                let _ = op.Uri(&mut u);
                let url = take(u);
                let id = NEXT_DL.fetch_add(1, Ordering::Relaxed);
                let page = sender
                    .as_ref()
                    .map(|w| {
                        let mut s = PWSTR::null();
                        let _ = w.Source(&mut s);
                        take(s)
                    })
                    .unwrap_or_default();
                let mut back = Default::default();
                let _ = sender.as_ref().map(|w| w.CanGoBack(&mut back));
                let orphan = !back.as_bool() && (page.is_empty() || page == "about:blank" || page == url);
                let _ = ctx.proxy.send_event(Ev::IsFile(tab));
                ctx.dl_tab.borrow_mut().insert(id, tab);
                let mut dl = dl_state(&op, id, private);
                let plain = ctx.bypass.borrow_mut().remove(&url);
                let name = dl.path.rsplit(['\\', '/']).next().unwrap_or("").to_string();
                let _ = ctx.proxy.send_event(Ev::DlBorn(tab, url.clone(), name.clone(), orphan));
                let mut dir = std::path::Path::new(&dl.path).parent().map(PathBuf::from).filter(|_| !agent);
                let ours = crate::store::download_dir();
                if dir.as_ref().is_some_and(|d| !d.is_dir()) {
                    dl.path = crate::store::free_name(&ours, &name).display().to_string();
                    let _ = args.SetResultFilePath(&HSTRING::from(dl.path.as_str()));
                    dir = Some(ours.clone());
                }
                // aria2 writes what it downloads to its session file: nothing of a private tab goes there.
                let split = ctx.aria_on.get() && !plain && !private && url.starts_with("http") && dl.total >= WORTH_SPLITTING;
                // Any other folder: the person named it a moment ago, in the page menu's Save as.
                let ask = ctx.ask_download.get() && dir.as_ref() == Some(&ours);
                if (ask || split)
                    && let Ok(deferral) = args.GetDeferral()
                {
                    ctx.held.borrow_mut().insert(id, Held { args, deferral, op, private });
                    let offer = Box::new(Offer { tab, url, page, name, orphan, held: Some(dl), dir });
                    let _ = ctx.proxy.send_event(if ask { Ev::AskWhere(offer, split) } else { Ev::Handoff(offer) });
                    return Ok(());
                }
                follow_download(&ctx, id, op, private);
                if orphan {
                    let _ = ctx.proxy.send_event(Ev::Orphan(tab));
                }
                Ok(())
            })),
            &mut token,
        );
    }
}

fn follow_download(ctx: &Ctx, id: u64, op: ICoreWebView2DownloadOperation, private: bool) {
    let mut t = 0i64;
    unsafe {
        let p = ctx.proxy.clone();
        let _ = op.add_BytesReceivedChanged(
            &BytesReceivedChangedEventHandler::create(Box::new(move |op, _| {
                if let Some(op) = op {
                    let _ = p.send_event(Ev::Download(dl_state(&op, id, private)));
                }
                Ok(())
            })),
            &mut t,
        );
        let p = ctx.proxy.clone();
        let _ = op.add_StateChanged(
            &StateChangedEventHandler::create(Box::new(move |op, _| {
                if let Some(op) = op {
                    let _ = p.send_event(Ev::Download(dl_state(&op, id, private)));
                }
                Ok(())
            })),
            &mut t,
        );
    }
    let _ = ctx.proxy.send_event(Ev::Download(dl_state(&op, id, private)));
    ctx.downloads.borrow_mut().insert(id, op);
}

/// The page's own copy came further than aria2 would save: it is over half here already.
pub fn held_is_ahead(ctx: &Ctx, id: u64) -> bool {
    ctx.held.borrow().get(&id).is_some_and(|h| {
        let d = dl_state(&h.op, id, h.private);
        d.received * 2 > d.total
    })
}

pub fn save_held_as(ctx: &Ctx, id: u64, path: &std::path::Path) -> bool {
    ctx.held.borrow().get(&id).is_some_and(|h| unsafe { h.args.SetResultFilePath(&HSTRING::from(path.as_os_str())) }.is_ok())
}

/// Ends the wait of a held download: `taken` stops it, else the page's own download goes on
/// with the answer it already has.
/// False: there is no such download any more.
pub fn settle_download(ctx: &Ctx, id: u64, taken: bool) -> bool {
    let Some(h) = ctx.held.borrow_mut().remove(&id) else { return false };
    if taken {
        let _ = unsafe { h.args.SetCancel(true) };
        ctx.dl_tab.borrow_mut().remove(&id);
    } else {
        follow_download(ctx, id, h.op, h.private);
    }
    let _ = unsafe { h.deferral.Complete() };
    true
}

pub fn dl_control(ctx: &Ctx, id: u64, action: &str) {
    let Some(op) = ctx.downloads.borrow().get(&id).cloned() else { return };
    unsafe {
        let _ = match action {
            "pause" => op.Pause(),
            "resume" => op.Resume(),
            "cancel" => op.Cancel(),
            _ => Ok(()),
        };
    }
}

static NEXT_PERM: AtomicU64 = AtomicU64::new(1);

fn perm_name(k: COREWEBVIEW2_PERMISSION_KIND) -> &'static str {
    match k {
        COREWEBVIEW2_PERMISSION_KIND_MICROPHONE => "microphone",
        COREWEBVIEW2_PERMISSION_KIND_CAMERA => "camera",
        COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION => "location",
        COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS => "notifications",
        COREWEBVIEW2_PERMISSION_KIND_OTHER_SENSORS => "motion sensors",
        COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ => "clipboard",
        COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS => "multiple downloads",
        COREWEBVIEW2_PERMISSION_KIND_FILE_READ_WRITE => "files",
        COREWEBVIEW2_PERMISSION_KIND_AUTOPLAY => "autoplay",
        COREWEBVIEW2_PERMISSION_KIND_LOCAL_FONTS => "fonts",
        COREWEBVIEW2_PERMISSION_KIND_MIDI_SYSTEM_EXCLUSIVE_MESSAGES => "MIDI devices",
        COREWEBVIEW2_PERMISSION_KIND_WINDOW_MANAGEMENT => "window placement",
        _ => "something",
    }
}

pub fn origin_of(url: &str) -> String {
    match url.split_once("://") {
        Some((scheme, rest)) => format!("{scheme}://{}", rest.split(['/', '?', '#']).next().unwrap_or("")),
        None => url.to_string(),
    }
}

fn hook_permissions(ctx: &Rc<Ctx>, wv: &WebView, id: u64, isolated: bool) {
    let ctx = ctx.clone();
    let mut token = 0i64;
    unsafe {
        let _ = wv.webview().add_PermissionRequested(
            &PermissionRequestedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                if isolated {
                    args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?;
                    return Ok(());
                }
                let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
                args.PermissionKind(&mut kind)?;
                let mut u = PWSTR::null();
                args.Uri(&mut u)?;
                let deferral = args.GetDeferral()?;
                let pid = NEXT_PERM.fetch_add(1, Ordering::Relaxed);
                ctx.perms.borrow_mut().insert(pid, (args.clone(), deferral));
                let _ = ctx.proxy.send_event(Ev::Permission { pid, tab: id, origin: origin_of(&take(u)), kind: perm_name(kind) });
                Ok(())
            })),
            &mut token,
        );
    }
}

fn hook_external(wv: &WebView, id: u64, proxy: EventLoopProxy<Ev>, isolated: bool) {
    let Ok(c18) = wv.webview().cast::<ICoreWebView2_18>() else { return };
    let mut token = 0i64;
    unsafe {
        let _ = c18.add_LaunchingExternalUriScheme(
            &LaunchingExternalUriSchemeEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                args.SetCancel(true)?;
                if isolated {
                    return Ok(());
                }
                let (mut u, mut o) = (PWSTR::null(), PWSTR::null());
                args.Uri(&mut u)?;
                let _ = args.InitiatingOrigin(&mut o);
                let mut user = windows::core::BOOL::default();
                let _ = args.IsUserInitiated(&mut user);
                let _ = proxy.send_event(Ev::ExternalUri { tab: id, origin: origin_of(&take(o)), uri: take(u), user: user.as_bool() });
                Ok(())
            })),
            &mut token,
        );
    }
}

static NEXT_ASK: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    Alert(String),
    Confirm(String),
    Prompt(String, String),
    Leave,
    SignIn(String),
}

pub enum Waiting {
    Script(ICoreWebView2ScriptDialogOpeningEventArgs, ICoreWebView2Deferral),
    Auth(ICoreWebView2BasicAuthenticationRequestedEventArgs, ICoreWebView2Deferral),
    Menu(ICoreWebView2ContextMenuRequestedEventArgs, ICoreWebView2Deferral),
}

fn realm_of(challenge: &str) -> String {
    challenge.split_once("realm=").map(|(_, r)| r.trim().trim_matches('"').split('"').next().unwrap_or("").to_string()).unwrap_or_default()
}

fn menu_label(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '&' {
            if it.peek() == Some(&'&') {
                out.push('&');
                it.next();
            }
            continue;
        }
        out.push(c);
    }
    out
}

fn menu_items(list: &ICoreWebView2ContextMenuItemCollection) -> Vec<(i32, String, bool)> {
    let mut out: Vec<(i32, String, bool)> = Vec::new();
    unsafe {
        let mut n = 0u32;
        if list.Count(&mut n).is_err() {
            return out;
        }
        for k in 0..n {
            let Ok(item) = list.GetValueAtIndex(k) else { continue };
            let mut kind = COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND::default();
            let _ = item.Kind(&mut kind);
            if kind == COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR {
                if out.last().is_some_and(|l| l.0 != i32::MIN) {
                    out.push((i32::MIN, String::new(), false));
                }
                continue;
            }
            if kind == COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SUBMENU {
                continue;
            }
            let (mut l, mut id, mut on) = (PWSTR::null(), 0i32, windows::core::BOOL::default());
            let _ = item.Label(&mut l);
            let _ = item.CommandId(&mut id);
            let _ = item.IsEnabled(&mut on);
            let label = menu_label(&take(l));
            if !label.is_empty() {
                out.push((id, label, on.as_bool()));
            }
        }
    }
    while out.last().is_some_and(|l| l.0 == i32::MIN) {
        out.pop();
    }
    out
}

fn hook_page_asks(ctx: &Rc<Ctx>, wv: &WebView, id: u64) {
    let core = wv.webview();
    unsafe {
        if let Ok(s) = core.Settings() {
            let _ = s.SetAreDefaultScriptDialogsEnabled(false);
            let _ = s.SetIsBuiltInErrorPageEnabled(false);
            let _ = s.SetIsStatusBarEnabled(false);
        }
        if let Ok(c12) = core.cast::<ICoreWebView2_12>() {
            let p = ctx.proxy.clone();
            let mut token = 0i64;
            let _ = c12.add_StatusBarTextChanged(
                &StatusBarTextChangedEventHandler::create(Box::new(move |w, _| {
                    let Some(w) = w.and_then(|w| w.cast::<ICoreWebView2_12>().ok()) else { return Ok(()) };
                    let mut t = PWSTR::null();
                    w.StatusBarText(&mut t)?;
                    let _ = p.send_event(Ev::LinkHover(id, take(t)));
                    Ok(())
                })),
                &mut token,
            );
        }
        let mut token = 0i64;
        let c = ctx.clone();
        let _ = core.add_ScriptDialogOpening(
            &ScriptDialogOpeningEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut kind = COREWEBVIEW2_SCRIPT_DIALOG_KIND::default();
                args.Kind(&mut kind)?;
                let (mut u, mut m, mut d) = (PWSTR::null(), PWSTR::null(), PWSTR::null());
                args.Uri(&mut u)?;
                args.Message(&mut m)?;
                let _ = args.DefaultText(&mut d);
                let msg = take(m);
                let ask = match kind {
                    COREWEBVIEW2_SCRIPT_DIALOG_KIND_ALERT => Ask::Alert(msg),
                    COREWEBVIEW2_SCRIPT_DIALOG_KIND_CONFIRM => Ask::Confirm(msg),
                    COREWEBVIEW2_SCRIPT_DIALOG_KIND_PROMPT => Ask::Prompt(msg, take(d)),
                    _ => Ask::Leave,
                };
                let deferral = args.GetDeferral()?;
                let aid = NEXT_ASK.fetch_add(1, Ordering::Relaxed);
                c.waiting.borrow_mut().insert(aid, Waiting::Script(args.clone(), deferral));
                let _ = c.proxy.send_event(Ev::PageAsk { aid, tab: id, origin: origin_of(&take(u)), ask });
                Ok(())
            })),
            &mut token,
        );
        if let Ok(c10) = core.cast::<ICoreWebView2_10>() {
            let c = ctx.clone();
            let _ = c10.add_BasicAuthenticationRequested(
                &BasicAuthenticationRequestedEventHandler::create(Box::new(move |_, args| {
                    let Some(args) = args else { return Ok(()) };
                    let (mut u, mut ch) = (PWSTR::null(), PWSTR::null());
                    args.Uri(&mut u)?;
                    let _ = args.Challenge(&mut ch);
                    let deferral = args.GetDeferral()?;
                    let aid = NEXT_ASK.fetch_add(1, Ordering::Relaxed);
                    c.waiting.borrow_mut().insert(aid, Waiting::Auth(args.clone(), deferral));
                    let _ = c.proxy.send_event(Ev::PageAsk { aid, tab: id, origin: origin_of(&take(u)), ask: Ask::SignIn(realm_of(&take(ch))) });
                    Ok(())
                })),
                &mut token,
            );
        }
        if let Ok(c11) = core.cast::<ICoreWebView2_11>() {
            let c = ctx.clone();
            let _ = c11.add_ContextMenuRequested(
                &ContextMenuRequestedEventHandler::create(Box::new(move |_, args| {
                    let Some(args) = args else { return Ok(()) };
                    let items = args.MenuItems().map(|l| menu_items(&l)).unwrap_or_default();
                    let (mut link, mut selection) = (String::new(), String::new());
                    if let Ok(t) = args.ContextMenuTarget() {
                        let (mut has, mut p) = (windows::core::BOOL::default(), PWSTR::null());
                        if t.HasLinkUri(&mut has).is_ok() && has.as_bool() && t.LinkUri(&mut p).is_ok() {
                            link = take(p);
                        }
                        let (mut has, mut p) = (windows::core::BOOL::default(), PWSTR::null());
                        if t.HasSelection(&mut has).is_ok() && has.as_bool() && t.SelectionText(&mut p).is_ok() {
                            selection = take(p);
                        }
                    }
                    let mut pt = windows::Win32::Foundation::POINT::default();
                    let _ = args.Location(&mut pt);
                    args.SetHandled(true)?;
                    let deferral = args.GetDeferral()?;
                    let aid = NEXT_ASK.fetch_add(1, Ordering::Relaxed);
                    c.waiting.borrow_mut().insert(aid, Waiting::Menu(args.clone(), deferral));
                    let _ = c.proxy.send_event(Ev::PageMenu { aid, tab: id, x: pt.x as f32, y: pt.y as f32, items, link, selection });
                    Ok(())
                })),
                &mut token,
            );
        }
    }
}

pub fn answer_script(ctx: &Ctx, aid: u64, ok: bool, text: Option<&str>) {
    let Some(Waiting::Script(args, deferral)) = ctx.waiting.borrow_mut().remove(&aid) else { return };
    unsafe {
        if let Some(t) = text {
            let _ = args.SetResultText(&windows::core::HSTRING::from(t));
        }
        if ok {
            let _ = args.Accept();
        }
        let _ = deferral.Complete();
    }
}

pub fn answer_sign_in(ctx: &Ctx, aid: u64, with: Option<(String, String)>) {
    let Some(Waiting::Auth(args, deferral)) = ctx.waiting.borrow_mut().remove(&aid) else { return };
    unsafe {
        match with.as_ref().and_then(|w| args.Response().ok().map(|r| (r, w))) {
            Some((r, (user, pass))) => {
                let _ = r.SetUserName(&windows::core::HSTRING::from(user.as_str()));
                let _ = r.SetPassword(&windows::core::HSTRING::from(pass.as_str()));
            }
            None => {
                let _ = args.SetCancel(true);
            }
        }
        let _ = deferral.Complete();
    }
}

pub fn answer_menu(ctx: &Ctx, aid: u64, cmd: Option<i32>) {
    let Some(Waiting::Menu(args, deferral)) = ctx.waiting.borrow_mut().remove(&aid) else { return };
    unsafe {
        if let Some(c) = cmd {
            let _ = args.SetSelectedCommandId(c);
        }
        let _ = deferral.Complete();
    }
}

pub fn answer_permission(ctx: &Ctx, pid: u64, allow: Option<bool>) {
    let Some((args, deferral)) = ctx.perms.borrow_mut().remove(&pid) else { return };
    unsafe {
        let _ = args.SetState(match allow {
            Some(true) => COREWEBVIEW2_PERMISSION_STATE_ALLOW,
            Some(false) => COREWEBVIEW2_PERMISSION_STATE_DENY,
            None => COREWEBVIEW2_PERMISSION_STATE_DEFAULT,
        });
        let _ = deferral.Complete();
    }
}

fn hook_popup_sensor(wv: &WebView, queue: Rc<RefCell<PopupQueue>>, id: u64) {
    let core = wv.webview();
    let mut token = 0i64;
    unsafe {
        let _ = core.add_NewWindowRequested(
            &NewWindowRequestedEventHandler::create(Box::new(move |sender, args| {
                let Some(args) = args else { return Ok(()) };
                let mut user = windows::core::BOOL::default();
                let _ = args.IsUserInitiated(&mut user);
                let site = sender
                    .and_then(|s| {
                        let mut p = PWSTR::null();
                        s.Source(&mut p).ok()?;
                        Some(crate::privacy_stats::host(&take(p)))
                    })
                    .unwrap_or_default();
                let mut kind = COREWEBVIEW2_FRAME_KIND::default();
                let frame = args.cast::<ICoreWebView2NewWindowRequestedEventArgs3>().and_then(|a| a.OriginalSourceFrameInfo()).and_then(|f| f.cast::<ICoreWebView2FrameInfo2>());
                let frame = frame.ok().and_then(|f| {
                    f.FrameKind(&mut kind).ok()?;
                    if kind == COREWEBVIEW2_FRAME_KIND_MAIN_FRAME {
                        return Some(0);
                    }
                    let mut n = 0u32;
                    f.FrameId(&mut n).ok().map(|_| n)
                });
                let mut q = queue.borrow_mut();
                if q.len() < 32 {
                    q.push_back(Opening { gesture: user.as_bool(), site, tab: id, frame });
                }
                Ok(())
            })),
            &mut token,
        );
    }
}

fn hook_popup_page(wv: &WebView, id: u64, ctx: &Rc<Ctx>, agent: bool) {
    let core = wv.webview();
    let mut token = 0i64;
    let c = ctx.clone();
    unsafe {
        let _ = core.add_WebMessageReceived(
            &WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    hear_click(&c, id, 0, &args, None);
                }
                Ok(())
            })),
            &mut token,
        );
        let c = ctx.clone();
        if let Ok(core) = core.cast::<ICoreWebView2_4>() {
            let _ = core.add_FrameCreated(
                &FrameCreatedEventHandler::create(Box::new(move |top, args| {
                    if let Some(frame) = args.and_then(|a| a.Frame().ok()) {
                        let mut at = PWSTR::null();
                        let page = top.filter(|w| !agent && w.Source(&mut at).is_ok()).map(|_| take(at)).filter(|u| c.embeds.borrow().waits(u));
                        hook_frame(&frame, id, &c, page.map(Rc::from));
                    }
                    Ok(())
                })),
                &mut token,
            );
        }
    }
}

/// A frame's messages come to the frame, not to the page it is in.
/// `page` is the address on top, when its embeds wait for a click.
fn hook_frame(frame: &ICoreWebView2Frame, id: u64, ctx: &Rc<Ctx>, page: Option<Rc<str>>) {
    let (mut n, mut token) = (0u32, 0i64);
    unsafe {
        if frame.cast::<ICoreWebView2Frame5>().and_then(|f| f.FrameId(&mut n)).is_err() {
            return;
        }
        let c = ctx.clone();
        if let Ok(f) = frame.cast::<ICoreWebView2Frame2>() {
            if let Some(page) = page {
                hold_embed(&f, id, page, ctx);
            }
            let _ = f.add_WebMessageReceived(
                &FrameWebMessageReceivedEventHandler::create(Box::new(move |from, args| {
                    if let Some(args) = args {
                        hear_click(&c, id, n, &args, from);
                    }
                    Ok(())
                })),
                &mut token,
            );
        }
        let c = ctx.clone();
        if let Ok(f) = frame.cast::<ICoreWebView2Frame7>() {
            let _ = f.add_FrameCreated(
                &FrameChildFrameCreatedEventHandler::create(Box::new(move |_, args| {
                    if let Some(frame) = args.and_then(|a| a.Frame().ok()) {
                        hook_frame(&frame, id, &c, None);
                    }
                    Ok(())
                })),
                &mut token,
            );
        }
    }
}

/// The frame stays on its first, empty document, which lives in the page's own process: a page of ours in it would cost 63 MB.
fn hold_embed(f: &ICoreWebView2Frame2, id: u64, page: Rc<str>, ctx: &Rc<Ctx>) {
    let mut token = 0i64;
    // Once the person started it, the embed goes where it likes.
    let started = Cell::new(false);
    let c = ctx.clone();
    unsafe {
        let _ = f.add_NavigationStarting(
            &FrameNavigationStartingEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args.filter(|_| !started.get()) else { return Ok(()) };
                let mut u = PWSTR::null();
                args.Uri(&mut u)?;
                let Some(name) = crate::embeds::name(&page, &take(u)) else { return Ok(()) };
                if c.embed_go.borrow_mut().take_if(|go| go.is(id, name)).is_some() {
                    started.set(true);
                    return Ok(());
                }
                // No "completed" comes for a frame that a script made empty first.
                let _ = c.proxy.send_event(Ev::Embeds(id));
                args.SetCancel(true)
            })),
            &mut token,
        );
    }
}

fn hear_click(ctx: &Ctx, id: u64, frame: u32, args: &ICoreWebView2WebMessageReceivedEventArgs, from: Option<ICoreWebView2Frame>) {
    let mut j = PWSTR::null();
    if unsafe { args.WebMessageAsJson(&mut j) }.is_err() {
        return;
    }
    let Ok(msg) = serde_json::from_str::<serde_json::Value>(&take(j)) else { return };
    if msg["t"].as_str() == Some(ctx.popup_token.as_str()) {
        if msg["lumen"] == "login" {
            let mut src = PWSTR::null();
            if unsafe { args.Source(&mut src) }.is_ok()
                && let Some(said) = crate::autofill::said(&msg, &take(src), frame)
            {
                if matches!(said, crate::autofill::Said::Field(_)) {
                    *ctx.login_frame.borrow_mut() = from.and_then(|f| f.cast().ok()).map(|f| (id, frame, f));
                }
                let _ = ctx.proxy.send_event(Ev::Login(id, said));
            }
            return;
        }
        ctx.clicks.borrow_mut().entry(id).or_default().hear(frame, &msg);
    }
}

/// Under a page that sets no colours is white, as its author expects. While a page loads it is the theme's, or the window flashes.
fn hook_ground(wv: &WebView, ctx: &Rc<Ctx>) {
    let core = wv.webview();
    let Ok(view) = wv.controller().cast::<ICoreWebView2Controller2>() else { return };
    let mut token = 0i64;
    let paint = move |(r, g, b, a): (u8, u8, u8, u8)| unsafe {
        let _ = view.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR { A: a, R: r, G: g, B: b });
    };
    let (white, paint) = (paint.clone(), paint);
    let c = ctx.clone();
    unsafe {
        let _ = core.add_ContentLoading(
            &ContentLoadingEventHandler::create(Box::new(move |_, _| {
                paint(page_bg(c.dark.get()));
                Ok(())
            })),
            &mut token,
        );
        let _ = core.add_WebMessageReceived(
            &WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                let mut j = PWSTR::null();
                if args.is_some_and(|a| a.WebMessageAsJson(&mut j).is_ok()) && take(j) == PAINTED {
                    white((255, 255, 255, 255));
                }
                Ok(())
            })),
            &mut token,
        );
    }
}

fn hook_rtc(wv: &WebView, who: crate::privacy_stats::Who) {
    let core = wv.webview();
    let mut token = 0i64;
    unsafe {
        let _ = core.add_WebMessageReceived(
            &WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut j = PWSTR::null();
                if args.WebMessageAsJson(&mut j).is_err() {
                    return Ok(());
                }
                let Ok(msg) = serde_json::from_str::<serde_json::Value>(&take(j)) else { return Ok(()) };
                if msg["lumen"] == "rtc" {
                    let mut src = PWSTR::null();
                    let site = args.Source(&mut src).map(|_| crate::privacy_stats::host(&take(src))).unwrap_or_default();
                    crate::privacy_stats::rtc(&site, who);
                }
                Ok(())
            })),
            &mut token,
        );
    }
}

fn hook_call(wv: &WebView, id: u64, proxy: EventLoopProxy<Ev>) {
    let core = wv.webview();
    let mut token = 0i64;
    unsafe {
        let _ = core.add_WebMessageReceived(
            &WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut j = PWSTR::null();
                if args.WebMessageAsJson(&mut j).is_err() {
                    return Ok(());
                }
                let Ok(msg) = serde_json::from_str::<serde_json::Value>(&take(j)) else { return Ok(()) };
                if msg["lumen"] == "call" {
                    let _ = proxy.send_event(Ev::Call(id, msg["on"].as_bool().unwrap_or(false)));
                }
                if msg["lumen"] == "float" {
                    let _ = proxy.send_event(Ev::Float(id, msg["on"] == true));
                }
                if msg["lumen"] == "spot"
                    && let Some(said) = crate::progress::said(msg["k"].as_str().unwrap_or(""))
                    && let (Some(pos), Some(len)) = (msg["p"].as_f64(), msg["d"].as_f64())
                {
                    let mut src = PWSTR::null();
                    if args.Source(&mut src).is_ok() {
                        let _ = proxy.send_event(Ev::Spot(id, said, take(src), pos, len));
                    }
                }
                Ok(())
            })),
            &mut token,
        );
    }
}

const TRACKERS: &[&str] = &[
    "fbclid", "gclid", "gclsrc", "dclid", "gbraid", "wbraid", "msclkid", "mc_cid", "mc_eid", "igshid", "yclid",
    "twclid", "ttclid", "li_fat_id", "_hsenc", "_hsmi", "mkt_tok", "oly_anon_id", "oly_enc_id", "vero_id", "wickedid",
];

pub fn clean_url(url: &str) -> Option<String> {
    if !url.starts_with("http") {
        return None;
    }
    let (head, frag) = match url.split_once('#') {
        Some((h, f)) => (h, Some(f)),
        None => (url, None),
    };
    let (base, query) = head.split_once('?')?;
    let keep: Vec<&str> = query
        .split('&')
        .filter(|kv| {
            let k = kv.split('=').next().unwrap_or("").to_ascii_lowercase();
            !(k.starts_with("utm_") || TRACKERS.contains(&k.as_str()))
        })
        .collect();
    if keep.len() == query.split('&').count() {
        return None;
    }
    let mut out = base.to_string();
    if !keep.is_empty() {
        out.push('?');
        out.push_str(&keep.join("&"));
    }
    if let Some(f) = frag {
        out.push('#');
        out.push_str(f);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::{Action, clean_url, map_key, menu_label, origin_of, purge_at_start_in, purge_queue_path, queue_purge_in, realm_of, safe_key};

    #[test]
    fn a_realm_and_a_menu_label_read_plainly() {
        assert_eq!(realm_of("Basic realm=\"Lumen test\""), "Lumen test");
        assert_eq!(realm_of("Basic realm=\"Intranet\", charset=\"UTF-8\""), "Intranet");
        assert_eq!(realm_of("Basic"), "");
        assert_eq!(menu_label("&Back"), "Back");
        assert_eq!(menu_label("Save &as"), "Save as");
        assert_eq!(menu_label("Tom && Jerry"), "Tom & Jerry");
    }

    #[test]
    fn ctrl_shift_n_is_a_new_private_tab() {
        let n = 'N' as u32;
        assert!(matches!(map_key(n, true, true, false), Some(Action::NewPrivate)));
        let t = 'T' as u32;
        assert!(matches!(map_key(t, true, true, false), Some(Action::Reopen)));
        assert!(map_key(n, true, false, false).is_none());
        assert!(map_key(n, false, true, false).is_none());
    }

    #[test]
    fn ctrl_k_is_the_command_palette_and_ctrl_l_the_address_bar() {
        let k = 'K' as u32;
        let l = 'L' as u32;
        assert!(matches!(map_key(k, true, false, false), Some(Action::Palette)));
        assert!(matches!(map_key(l, true, false, false), Some(Action::Omnibox)));
        assert!(matches!(map_key(0x75, false, false, false), Some(Action::Pane(false))));
    }

    #[test]
    fn strips_trackers_only() {
        assert_eq!(clean_url("https://a.com/x?utm_source=t&id=5&fbclid=z#top").as_deref(), Some("https://a.com/x?id=5#top"));
        assert_eq!(clean_url("https://a.com/x?gclid=1").as_deref(), Some("https://a.com/x"));
        assert_eq!(clean_url("https://a.com/x?id=5"), None);
        assert_eq!(clean_url("https://a.com/x"), None);
        assert_eq!(clean_url("data:text/html,?utm_source=x"), None);
    }

    #[test]
    fn origins() {
        assert_eq!(origin_of("https://meet.example.com:8443/room?x=1"), "https://meet.example.com:8443");
    }

    #[test]
    fn finished_profiles_are_deleted_at_the_next_start() {
        let dir = std::env::temp_dir().join(format!("lumen-purge-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let root = dir.join("WebView2").join("EBWebView");
        std::fs::create_dir_all(&root).unwrap();
        let key = "a1b2c3d4e5f6";
        let mine = root.join(format!("WV2Profile_agent-{key}"));
        let its = root.join("WV2Profile_agent-other");
        let unrelated = root.join("Default");
        for d in [&mine, &its, &unrelated] {
            std::fs::create_dir_all(d).unwrap();
            std::fs::write(d.join("Cookies"), "x").unwrap();
        }
        queue_purge_in(&dir, key);
        queue_purge_in(&dir, key);
        assert_eq!(std::fs::read_to_string(purge_queue_path(&dir)).unwrap(), format!("[\"{key}\"]"));
        purge_at_start_in(&dir, &root);
        assert!(!mine.exists(), "the ended session's folder is gone");
        assert!(its.exists() && unrelated.exists(), "no other profile was touched");
        assert!(!purge_queue_path(&dir).exists(), "the queue is emptied");
        std::fs::write(purge_queue_path(&dir), "{not json").unwrap();
        purge_at_start_in(&dir, &root);
        assert!(its.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_profile_key_names_one_folder() {
        assert_eq!(safe_key("a1b2"), "a1b2");
        assert_eq!(safe_key("../../windows"), "....windows");
        for bad in ["..", "../..", "a\\b", "C:/x", "", "  "] {
            let k = safe_key(bad);
            assert!(!k.is_empty() && !k.contains(['/', '\\']), "{bad:?} -> {k:?}");
        }
        assert_eq!(safe_key(".."), "agent");
        assert_eq!(safe_key("a\\b/c:d"), "abcd");
        let long = safe_key(&"z".repeat(100));
        assert!(!long.is_empty() && long.len() <= 48);
    }
}

/// The Cookie header this profile would send to `url`. Never blocks: `done` runs when
/// WebView2 answers (or at once, empty, if it cannot be asked).
pub fn cookie_header(wv: &WebView, url: &str, done: impl FnOnce(String) + 'static) {
    let done = Rc::new(RefCell::new(Some(done)));
    let fire = {
        let done = done.clone();
        move |s: String| {
            if let Some(f) = done.borrow_mut().take() {
                f(s);
            }
        }
    };
    let fire2 = fire.clone();
    let asked = unsafe {
        wv.webview().cast::<ICoreWebView2_2>().and_then(|c| c.CookieManager()).and_then(|m| {
            m.GetCookies(
                &HSTRING::from(url),
                &GetCookiesCompletedHandler::create(Box::new(move |hr, list| {
                    let mut out = Vec::new();
                    if hr.is_ok()
                        && let Some(list) = list
                    {
                        let mut n = 0u32;
                        let _ = list.Count(&mut n);
                        for i in 0..n {
                            if let Ok(c) = list.GetValueAtIndex(i) {
                                let (mut a, mut b) = (PWSTR::null(), PWSTR::null());
                                let _ = c.Name(&mut a);
                                let _ = c.Value(&mut b);
                                out.push(format!("{}={}", take(a), take(b)));
                            }
                        }
                    }
                    fire2(out.join("; "));
                    Ok(())
                })),
            )
        })
    };
    if asked.is_err() {
        fire(String::new());
    }
}

pub fn user_agent(wv: &WebView) -> String {
    unsafe {
        let Ok(s2) = wv.webview().Settings().and_then(|s| s.cast::<ICoreWebView2Settings2>()) else { return String::new() };
        let mut p = PWSTR::null();
        if s2.UserAgent(&mut p).is_ok() { take(p) } else { String::new() }
    }
}

/// Swaps the scripts a tab starts every page with. `dark_now`: the page that is open turns dark, or light again.
pub fn set_page_js(ctx: &Ctx, wv: &WebView, tab: u64, dark_now: bool, then: Option<String>) {
    let core = wv.webview();
    let old = ctx.dark_ids.borrow_mut().remove(&tab);
    unsafe {
        if let Some(old) = old.filter(|s| !s.is_empty()) {
            let _ = core.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(old));
        }
        let dark = ctx.dark_js.borrow().clone();
        if dark_now {
            let _ = wv.evaluate_script(dark.as_deref().unwrap_or(crate::pagekit::DARK_OFF));
        }
        let js = format!("{}\n{}", ctx.rules_js.borrow(), dark.as_deref().unwrap_or(""));
        match Some(js.trim()).filter(|js| !js.is_empty()) {
            Some(js) => {
                ctx.dark_ids.borrow_mut().insert(tab, String::new());
                let ids = ctx.dark_ids.clone();
                let c = core.clone();
                let _ = core.AddScriptToExecuteOnDocumentCreated(
                    &HSTRING::from(js),
                    &AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |hr, sid| {
                        if let Some(u) = &then {
                            let _ = c.Navigate(&HSTRING::from(u.as_str()));
                        }
                        if hr.is_ok() {
                            let mut m = ids.borrow_mut();
                            match m.get_mut(&tab) {
                                Some(slot) if slot.is_empty() => *slot = sid,
                                _ => {
                                    let _ = c.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(sid));
                                }
                            }
                        }
                        Ok(())
                    })),
                );
            }
            None => {
                if let Some(u) = then {
                    let _ = wv.load_url(&u);
                }
            }
        }
    }
}

/// Chromium holds sound back by itself until a click; only its own permission lets a site off.
pub fn let_play(wv: &WebView, origin: &str, may: bool) {
    unsafe {
        if let Ok(p4) = wv.webview().cast::<ICoreWebView2_13>().and_then(|c| c.Profile()).and_then(|p| p.cast::<ICoreWebView2Profile4>()) {
            let _ = p4.SetPermissionState(
                COREWEBVIEW2_PERMISSION_KIND_AUTOPLAY,
                &HSTRING::from(origin),
                if may { COREWEBVIEW2_PERMISSION_STATE_ALLOW } else { COREWEBVIEW2_PERMISSION_STATE_DEFAULT },
                &SetPermissionStateCompletedHandler::create(Box::new(|_| Ok(()))),
            );
        }
    }
}

/// Runs a script in the page, or in the frame of it that was heard last.
pub fn run_in_frame(ctx: &Ctx, wv: &WebView, id: u64, frame: u32, js: &str) -> bool {
    if frame == 0 {
        return wv.evaluate_script(js).is_ok();
    }
    let held = ctx.login_frame.borrow();
    let Some((_, _, f)) = held.as_ref().filter(|(t, n, _)| (*t, *n) == (id, frame)) else { return false };
    unsafe { f.ExecuteScript(&HSTRING::from(js), &webview2_com::ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(())))).is_ok() }
}

static WIPED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Unless the person says so in Privacy, WebView2 asks nobody about addresses and keeps no typed form
/// data; passwords never. `main`: the person's own profile, where what was kept before goes once.
pub fn keep_nothing(ctx: &Ctx, wv: &WebView, main: bool) {
    let forms = main && ctx.forms.get();
    let wipe = main && !forms;
    let core = wv.webview();
    unsafe {
        if let Ok(s8) = core.Settings().and_then(|s| s.cast::<ICoreWebView2Settings8>()) {
            let _ = s8.SetIsReputationCheckingRequired(ctx.smartscreen);
        }
        let Ok(profile) = core.cast::<ICoreWebView2_13>().and_then(|c| c.Profile()) else { return };
        if let Ok(p6) = profile.cast::<ICoreWebView2Profile6>() {
            let _ = p6.SetIsPasswordAutosaveEnabled(false);
            let _ = p6.SetIsGeneralAutofillEnabled(forms);
        }
        // Never the passwords here: they are moved into Lumen's store first.
        if wipe
            && !WIPED.swap(true, std::sync::atomic::Ordering::Relaxed)
            && let Ok(p2) = profile.cast::<ICoreWebView2Profile2>()
        {
            let done = ClearBrowsingDataCompletedHandler::create(Box::new(|_| Ok(())));
            let _ = p2.ClearBrowsingData(COREWEBVIEW2_BROWSING_DATA_KINDS_GENERAL_AUTOFILL, &done);
        }
    }
}

pub fn clear_passwords(wv: &WebView) {
    unsafe {
        if let Ok(p2) = wv
            .webview()
            .cast::<ICoreWebView2_13>()
            .and_then(|c| c.Profile())
            .and_then(|p| p.cast::<ICoreWebView2Profile2>())
        {
            let _ = p2.ClearBrowsingData(
                COREWEBVIEW2_BROWSING_DATA_KINDS_PASSWORD_AUTOSAVE,
                &ClearBrowsingDataCompletedHandler::create(Box::new(|_| Ok(()))),
            );
        }
    }
}

fn unix_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub fn clear_data(wv: &WebView, since: Option<u64>, more: bool) -> bool {
    let mut kinds = COREWEBVIEW2_BROWSING_DATA_KINDS_BROWSING_HISTORY | COREWEBVIEW2_BROWSING_DATA_KINDS_DOWNLOAD_HISTORY;
    if more {
        kinds |= COREWEBVIEW2_BROWSING_DATA_KINDS_COOKIES
            | COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE
            | COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_SITE
            | COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_DOM_STORAGE
            | COREWEBVIEW2_BROWSING_DATA_KINDS_CACHE_STORAGE;
    }
    let start = since.unwrap_or(0);
    unsafe {
        let Ok(p2) = wv
            .webview()
            .cast::<ICoreWebView2_13>()
            .and_then(|c| c.Profile())
            .and_then(|p| p.cast::<ICoreWebView2Profile2>())
        else {
            return false;
        };
        p2.ClearBrowsingDataInTimeRange(
            kinds,
            start as f64,
            unix_now() as f64,
            &ClearBrowsingDataCompletedHandler::create(Box::new(|_| Ok(()))),
        )
        .is_ok()
    }
}

pub fn try_suspend(wv: &WebView, id: u64, proxy: EventLoopProxy<Ev>) {
    if let Ok(c3) = wv.webview().cast::<ICoreWebView2_3>() {
        unsafe {
            let _ = c3.TrySuspend(&TrySuspendCompletedHandler::create(Box::new(move |hr, ok| {
                let _ = proxy.send_event(Ev::Suspended(id, hr.is_ok() && ok));
                Ok(())
            })));
        }
    }
}

pub fn resume(wv: &WebView) {
    if let Ok(c3) = wv.webview().cast::<ICoreWebView2_3>() {
        unsafe {
            let _ = c3.Resume();
        }
    }
}

pub fn set_muted(wv: &WebView, muted: bool) {
    if let Ok(c8) = wv.webview().cast::<ICoreWebView2_8>() {
        unsafe {
            let _ = c8.SetIsMuted(muted);
        }
    }
}

pub fn set_tracking(wv: &WebView, level: &str) {
    let lvl = match level {
        "strict" => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_STRICT,
        "basic" => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BASIC,
        "off" => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_NONE,
        _ => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BALANCED,
    };
    unsafe {
        if let Ok(p3) = wv
            .webview()
            .cast::<ICoreWebView2_13>()
            .and_then(|c| c.Profile())
            .and_then(|p| p.cast::<ICoreWebView2Profile3>())
        {
            let _ = p3.SetPreferredTrackingPreventionLevel(lvl);
        }
    }
}

pub fn set_glass(hwnd: isize, on: bool) {
    use windows::Win32::{
        Graphics::{
            Dwm::DwmExtendFrameIntoClientArea,
            Gdi::{RDW_ERASE, RDW_ERASENOW, RDW_INVALIDATE, RedrawWindow},
        },
        UI::Controls::MARGINS,
    };
    let hwnd = HWND(hwnd as _);
    let m = if on { -1 } else { 0 };
    let margins = MARGINS { cxLeftWidth: m, cxRightWidth: m, cyTopHeight: m, cyBottomHeight: m };
    unsafe {
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
        let _ = RedrawWindow(Some(hwnd), None, None, RDW_INVALIDATE | RDW_ERASE | RDW_ERASENOW);
    }
}

pub fn round_corners(wv: &WebView, r: i32) {
    unsafe {
        let mut hwnd = HWND::default();
        if wv.controller().ParentWindow(&mut hwnd).is_err() || hwnd.is_invalid() {
            return;
        }
        if r <= 0 {
            SetWindowRgn(hwnd, None, true);
            return;
        }
        let mut rc = RECT::default();
        if GetClientRect(hwnd, &mut rc).is_err() {
            return;
        }
        let rgn = CreateRoundRectRgn(0, 0, rc.right + 1, rc.bottom + 1, r * 2, r * 2);
        SetWindowRgn(hwnd, Some(rgn), true);
    }
}

fn clip_siblings(wv: &WebView) {
    use windows::Win32::UI::WindowsAndMessaging::{GWL_STYLE, GetWindowLongPtrW, SWP_FRAMECHANGED, SWP_NOZORDER, SetWindowLongPtrW, WS_CLIPSIBLINGS};
    unsafe {
        let mut hwnd = HWND::default();
        if wv.controller().ParentWindow(&mut hwnd).is_err() || hwnd.is_invalid() {
            return;
        }
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        if style & WS_CLIPSIBLINGS.0 as isize == 0 {
            SetWindowLongPtrW(hwnd, GWL_STYLE, style | WS_CLIPSIBLINGS.0 as isize);
            let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
        }
    }
}

pub fn raise(wv: &WebView) {
    unsafe {
        let mut hwnd = HWND::default();
        if wv.controller().ParentWindow(&mut hwnd).is_err() || hwnd.is_invalid() {
            return;
        }
        let _ = SetWindowPos(hwnd, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}

pub fn memory(_env: &ICoreWebView2Environment) -> (u64, u32) {
    let (_, total, count, _) = memory_with_cpu(None, false);
    (total, count)
}

pub fn memory_with_cpu(_env: Option<&ICoreWebView2Environment>, cpu: bool) -> (u64, u64, u32, u64) {
    use crate::monitor::{cpu_time, private_ws, tree};
    let me = unsafe { GetCurrentProcess() };
    let own = private_ws(me);
    let mut total = own;
    let mut ticks = if cpu { cpu_time(me) } else { 0 };
    let mut count = 1u32;
    let mine = std::process::id();
    for (pid, _) in tree() {
        if pid == mine {
            continue;
        }
        unsafe {
            if let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                total += private_ws(h);
                if cpu {
                    ticks += cpu_time(h);
                }
                count += 1;
                let _ = CloseHandle(h);
            }
        }
    }
    (own, total, count, ticks)
}

pub fn own_env_key(key: &str) -> String {
    safe_key(key)
}
