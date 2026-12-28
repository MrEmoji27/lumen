//! Pop-up protection: what a page may open, and which sites the person trusts.

use std::collections::HashMap;
use std::time::{Duration, Instant};

pub fn token() -> String {
    let mut b = [0u8; 16];
    let ok = unsafe {
        use windows::Win32::Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom};
        BCryptGenRandom(None, &mut b, BCRYPT_USE_SYSTEM_PREFERRED_RNG).is_ok()
    };
    if !ok {
        b = [0x5a; 16];
    }
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn script(token: &str) -> String {
    const SCRIPT: &str = r#"try{(()=>{const W=window.chrome&&window.chrome.webview;if(!W)return;
const T='__TOKEN__';
const P=W.postMessage.bind(W);
const say=(k,link,url,alone,behind,veil,was)=>{try{P({__proto__:null,t:T,lumen:k,link:link,url:url,alone:alone||0,behind:behind||0,veil:veil||0,was:was})}catch(_){}};
const attr=Element.prototype.getAttribute;
const opens=t=>!!t&&t!=='_self'&&t!=='_top'&&t!=='_parent';
const goal=el=>{const t=attr.call(el,'target');if(t!==null)return t;const b=el.ownerDocument.querySelector('base[target]');return b?b.getAttribute('target'):''};
const path=Event.prototype.composedPath,under=Document.prototype.elementsFromPoint;
const linkAt=e=>path.call(e).find(n=>n.nodeType===1&&(n.tagName==='A'||n.tagName==='AREA'));
const seen=el=>{try{return el.checkVisibility({opacityProperty:true,visibilityProperty:true})}catch(_){return true}};
const blank=a=>{if(!seen(a))return true;if(a.tagName!=='A'||a.getAttribute('aria-label')||a.getAttribute('aria-labelledby')||a.title||a.innerText.trim())return false;
 for(const n of [a,...a.querySelectorAll('*')]){if(/^(img|svg|picture|video|canvas|object|embed|iframe|input)$/i.test(n.tagName)&&seen(n))return false;
  for(const p of [null,'::before','::after']){const c=getComputedStyle(n,p);if(c.backgroundImage!=='none'||(p&&!/^(none|normal|""|'')$/.test(c.content)))return false}}
 return true};
const veiled=(a,e)=>{try{if(!blank(a))return 0;let b=a.getBoundingClientRect();for(const n of a.children){const c=n.getBoundingClientRect();if(c.width*c.height>b.width*b.height)b=c}
 const w=Math.min(b.right,innerWidth)-Math.max(b.left,0),h=Math.min(b.bottom,innerHeight)-Math.max(b.top,0);
 if(getComputedStyle(a).position==='fixed'||w*h>=innerWidth*innerHeight/2)return 1;
 const o=under.call(document,e.clientX,e.clientY).find(n=>!a.contains(n)&&!n.contains(a)),c=o&&o.closest('a[href],button,input,select,textarea,label,video,iframe,[role=button],[onclick]');
 return c&&!c.contains(a)&&c.href!==a.href?1:0}catch(_){return 0}};
let press=null;
const onPress=e=>{if(!e.isTrusted)return;const a=linkAt(e);press=a?{a,url:a.href?String(a.href):''}:null};
const onClick=e=>{if(!e.isTrusted)return;let el=e.target,link=0,url='',alone=0,veil=0,was;const tab=e.ctrlKey||e.metaKey||e.button===1;
 while(el&&el.nodeType===1){const tag=el.tagName;
  if(tag==='A'||tag==='AREA'){if(!url)url=el.href?String(el.href):'';const to=goal(el);veil=veiled(el,e);if(press&&press.a===el&&press.url!==url)was=press.url;
   if(opens(to)||(tab&&/^https?:/i.test(url)))link=1;
   const rel=el.getAttribute('rel')||'';
   if(tab||/(^|\s)no(opener|referrer)(\s|$)/i.test(rel)||(/^_blank$/i.test(to)&&!/(^|\s)opener(\s|$)/i.test(rel)))alone=1;
   break}
  if(tag==='FORM'){if(opens(goal(el)))link=1;break}
  if(tag==='BUTTON'||tag==='INPUT'){if(opens(el.getAttribute('formtarget')))link=1;
   else if(el.form&&opens(goal(el.form)))link=1;break}
  el=el.parentElement}
 press=null;say('click',link,url,alone,tab&&!e.shiftKey?1:0,veil,was)};
const onKey=e=>{if(!e.isTrusted)return;if(e.key==='Enter'||e.key===' '||e.key==='Spacebar')say('key',0,'')};
let by=null;
const onSubmit=e=>{by=e.submitter};
const onForm=e=>{const f=e.target,s=by&&by.form===f?by:null;by=null;
 const a=n=>(s&&attr.call(s,'form'+n))||attr.call(f,n)||'';
 say('form',0,'',/^_blank$/i.test((s&&attr.call(s,'formtarget'))||goal(f))&&!/^(post|dialog)$/i.test(a('method'))?1:0)};
const ears=w=>{for(const [k,f] of [['pointerdown',onPress],['click',onClick],['auxclick',onClick],['keydown',onKey],['submit',onSubmit],['formdata',onForm]])w.addEventListener(k,f,true);
 for(const k of ['load','pointerover'])w.document.addEventListener(k,into,true)};
const mute=f=>{try{return !!f&&f.tagName==='IFRAME'&&f.hasAttribute('sandbox')&&!f.sandbox.contains('allow-scripts')}catch(_){return false}};
const told={};
const into=e=>{if(!mute(e.target))return;const w=e.target.contentWindow;if(!w)return;let k='open_frame';try{ears(w)}catch(_){k='sealed_frame'}
 if(!told[k]){told[k]=1;say(k,0,'')}};
ears(window);
if(window===window.top&&window.navigation)navigation.addEventListener('navigate',e=>{if(!e.userInitiated&&!e.destination.sameDocument&&document.links.length>9)say('leave',0,e.destination.url)},true);
if(window!==window.top&&!mute(window.frameElement))say('here',0,'');
for(const k of ['open','write','writeln']){const F=Document.prototype[k];if(typeof F==='function')Document.prototype[k]=function(){const r=F.apply(this,arguments);if(this===document)ears(window);return r}}
const O=window.open;
if(typeof O==='function')window.open=function(u,n,f){let a=String(u||'');try{if(a)a=new URL(a,document.baseURI).href}catch(_){}
 say('open',0,a,/\bno(opener|referrer)\b/i.test(String(f||''))?1:0);return O.apply(this,arguments)};
})()}catch(e){}"#;
    SCRIPT.replace("__TOKEN__", token)
}

#[derive(Clone, Debug, Default)]
pub struct Policy {
    pub block: bool,
    pub trusted: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ask {
    pub gesture: bool,
    pub link: bool,
    pub opener: String,
    pub target: String,
    pub sign_in: bool,
    pub popup_rule: bool,
    /// Opened with no address: the page sends it somewhere afterwards.
    pub empty: bool,
    /// The window goes where the link said before the page changed it.
    pub mended: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Allow,
    Deny,
    /// Open, but where it goes first decides if it stays.
    Trial,
}

pub fn decide(ask: &Ask, block: bool, trusted: &[String]) -> Verdict {
    if ask.popup_rule {
        return Verdict::Deny;
    }
    if !block {
        return Verdict::Allow;
    }
    if !ask.gesture {
        return Verdict::Deny;
    }
    if trusted_site(trusted, &ask.opener) {
        return Verdict::Allow;
    }
    if ask.link || ask.sign_in || ask.mended {
        return Verdict::Allow;
    }
    if same_site(&ask.opener, &ask.target) {
        return Verdict::Allow;
    }
    if ask.empty {
        return Verdict::Trial;
    }
    Verdict::Deny
}

pub fn empty(url: &str) -> bool {
    url.is_empty() || url.eq_ignore_ascii_case("about:blank")
}

/// The first page of a window that opened empty: the rules a window with an address had to pass.
pub fn passes_trial(opener: &str, to: &str) -> bool {
    !crate::blocker::popup_rule(to) && (sign_in(to) || same_site(opener, &crate::privacy_stats::host(to)))
}

/// A page's window to its own site, sent on from there: to that site again, or to somebody who asks for a login.
pub fn passes_own(opener: &str, to: &str) -> bool {
    let query = to.split_once('?').map_or("", |(_, q)| q);
    let has = |k: &str| query.split('&').any(|p| p.split('=').next() == Some(k));
    passes_trial(opener, to) || (!crate::blocker::popup_rule(to) && (has("SAMLRequest") || (has("client_id") && (has("redirect_uri") || has("response_type")))))
}

const SIGN_IN: &[(&str, &str)] = &[
    ("accounts.google.com", "/"),
    ("appleid.apple.com", "/"),
    ("login.microsoftonline.com", "/"),
    ("login.live.com", "/"),
    ("github.com", "/login"),
    ("gitlab.com", "/oauth/"),
    ("discord.com", "/oauth2/"),
    ("discord.com", "/api/oauth2/"),
    ("www.facebook.com", "/login"),
    ("www.facebook.com", "/dialog/oauth"),
    ("x.com", "/i/oauth2/"),
    ("twitter.com", "/i/oauth2/"),
    ("api.x.com", "/oauth/"),
    ("api.twitter.com", "/oauth/"),
    ("www.linkedin.com", "/oauth/"),
    ("www.amazon.com", "/ap/oa"),
    ("slack.com", "/oauth"),
    ("slack.com", "/openid/"),
    ("id.twitch.tv", "/oauth2/"),
    ("accounts.spotify.com", "/"),
    ("steamcommunity.com", "/openid/"),
    ("login.yahoo.com", "/"),
    ("api.login.yahoo.com", "/oauth2/"),
];

const SERVICES: &[(&str, &str)] = &[
    (".auth0.com", "/authorize"),
    (".okta.com", "/oauth2/"),
    (".oktapreview.com", "/oauth2/"),
    (".b2clogin.com", "/"),
    (".ciamlogin.com", "/"),
    (".amazoncognito.com", "/oauth2/"),
    (".amazoncognito.com", "/login"),
];

pub fn sign_in(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else { return false };
    let (host, path) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
    let host = host.to_ascii_lowercase();
    // Firebase keeps /__/ for itself: a site hosted there cannot put its own page under it.
    if host.ends_with(".firebaseapp.com") {
        return path.starts_with("/__/auth/");
    }
    // Login services: each customer has a name there, and only these paths are the service's own.
    if SERVICES.iter().any(|(h, p)| host.ends_with(h) && path.starts_with(p)) {
        return true;
    }
    // Facebook puts a version in front: /v21.0/dialog/oauth
    let path = match path.strip_prefix("/v").and_then(|p| p.split_once('/')) {
        Some((v, _)) if host == "www.facebook.com" && v.bytes().all(|b| b.is_ascii_digit() || b == b'.') => &path[v.len() + 2..],
        _ => path,
    };
    SIGN_IN.iter().any(|(h, p)| *h == host && path.starts_with(p))
}

pub fn trusted_site(list: &[String], host: &str) -> bool {
    let h = crate::blocker::site_key(host);
    !h.is_empty() && list.iter().any(|e| under(&h, e))
}

pub fn same_site(a: &str, b: &str) -> bool {
    let a = crate::privacy_stats::registrable(&crate::blocker::site_key(a));
    let b = crate::privacy_stats::registrable(&crate::blocker::site_key(b));
    !a.is_empty() && a == b
}

fn under(host: &str, site: &str) -> bool {
    host == site || (host.len() > site.len() && host.ends_with(site) && host.as_bytes()[host.len() - site.len() - 1] == b'.')
}

const CLICK_WINDOW: Duration = Duration::from_secs(10);

/// A window a script opened to its own site, and nobody has clicked in it yet.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Own {
    /// The tab and the site that opened it.
    pub tab: u64,
    pub site: String,
    /// Where the link said it goes, when the page sends clicks past its own counter.
    pub said: String,
}

impl Own {
    pub fn may_go(&self, to: &str) -> bool {
        passes_own(&self.site, to) || (!crate::blocker::popup_rule(to) && same_site(&crate::privacy_stats::host(&self.said), &crate::privacy_stats::host(to)))
    }
}

#[derive(Clone, Debug, Default)]
pub struct Page {
    pub link: bool,
    pub url: String,
    /// The link opens a window that knows nothing of this page: no `window.opener`.
    pub alone: bool,
    /// The last form sent, and if it was a plain GET into a window like that.
    pub form: Option<(Instant, bool)>,
    pub at: Option<Instant>,
    pub keyed: Option<Instant>,
    pub opened: Option<(String, Instant)>,
    /// That one was asked for with no opener.
    pub opened_alone: bool,
    /// The page goes there by itself, and it was a page to read: ten links or more.
    pub leaves: Option<(String, Instant)>,
    /// This page is a window on trial: the tab and the site that opened it.
    pub trial: Option<(u64, String)>,
    pub own: Option<Own>,
    /// A window came out of this page: the click behind it is used up.
    pub spent: Option<Instant>,
    /// The link clicked shows nothing and lies over the page: a trap.
    pub veil: bool,
    /// Where the link went when the button went down, if the page changed it before the click. Empty: nowhere.
    pub was: Option<String>,
    /// The click asked for a tab that stays behind: the middle button or Ctrl, without Shift.
    pub behind: bool,
    /// It has a frame that may run no script: one its own scripts can reach into, one they cannot.
    pub open_frame: bool,
    pub sealed_frame: bool,
    /// The same, for each frame in the page.
    pub frames: HashMap<u32, Page>,
}

impl Page {
    /// The click behind a window that frame wants to open. A frame that may run no script never says a word (`here` is the first one):
    /// then the page round it heard the click, or nobody could, and no script can have made the window.
    pub fn click_in(&self, frame: u32, to: &str) -> Page {
        if frame == 0 {
            return self.clone();
        }
        if let Some(p) = self.frames.get(&frame) {
            return p.clone();
        }
        let all = || self.frames.values().chain([self]);
        let sealed = all().any(|p| p.sealed_frame) && !all().any(|p| p.open_frame);
        let last = all().filter(|p| p.at.is_some()).max_by_key(|p| p.at);
        match last.filter(|p| !sealed && p.at.is_some_and(|t| t.elapsed() <= NAV_ASK)) {
            Some(p) => p.clone(),
            None => Page { link: true, alone: true, url: to.to_string(), at: Some(Instant::now()), ..Page::default() },
        }
    }

    pub fn hear(&mut self, frame: u32, msg: &serde_json::Value) {
        if frame != 0 {
            if matches!(msg["lumen"].as_str(), Some("click" | "key")) {
                self.own = None;
            }
            return self.frames.entry(frame).or_default().hear(0, msg);
        }
        let yes = |k: &str| msg[k].as_u64() == Some(1);
        let url = msg["url"].as_str().unwrap_or("").to_string();
        let now = Instant::now();
        match msg["lumen"].as_str().unwrap_or("") {
            "click" => {
                (self.link, self.alone, self.behind) = (yes("link"), yes("alone"), yes("behind"));
                (self.url, self.at) = (url, Some(now));
                (self.veil, self.was) = (yes("veil"), msg["was"].as_str().map(String::from));
                self.own = None;
            }
            "key" => (self.keyed, self.own) = (Some(now), None),
            "leave" => self.leaves = Some((url, now)),
            "open_frame" => self.open_frame = true,
            "sealed_frame" => self.sealed_frame = true,
            "form" => self.form = Some((now, yes("alone"))),
            "open" => (self.opened, self.opened_alone) = (Some((url, now)), yes("alone")),
            _ => {}
        }
    }
}

pub fn behind(page: &Page) -> bool {
    page.behind && page.at.is_some_and(|t| t.elapsed() <= CLICK_WINDOW)
}

pub fn clicked_magnet(page: &Page, url: &str) -> bool {
    !page.url.is_empty() && page.url == url && page.at.is_some_and(|t| t.elapsed() <= CLICK_WINDOW)
}

/// A click that opens a plain GET in a window with no opener. Lumen may open that one itself, and nothing is lost.
/// Not a plain `window.open`, which wants its window back, and not a POST. A click on no link and no form is a link a script made.
pub fn alone_click(page: &Page) -> bool {
    let Some(at) = page.at.filter(|t| t.elapsed() <= CLICK_WINDOW) else { return false };
    if page.opened.as_ref().is_some_and(|(_, opened)| *opened >= at) {
        return page.opened_alone;
    }
    if let Some((_, alone)) = page.form.filter(|(sent, _)| *sent >= at) {
        return alone;
    }
    if page.url.is_empty() { !page.link } else { page.alone }
}

pub fn link_click(page: &Page, target: &str) -> bool {
    let Some(at) = page.at else { return false };
    if at.elapsed() > CLICK_WINDOW || page.veil {
        return false;
    }
    let host = crate::privacy_stats::host(&page.url);
    if page.was.as_ref().is_some_and(|w| !same_site(&crate::privacy_stats::host(w), &host)) {
        return false;
    }
    if let Some((url, opened)) = &page.opened
        && *opened >= at
        && crate::privacy_stats::host(url) == target
    {
        // Some pages open the clicked link by script: a video player's title does.
        return !host.is_empty() && host == target && bare(url) == bare(&page.url);
    }
    page.link && (host.is_empty() || host == target)
}

/// The page changed the link under the finger and asks for the new address: where the link said it goes.
pub fn mended(page: &Page, uri: &str) -> Option<String> {
    let was = page.was.as_deref().filter(|w| web_page(w))?;
    let fresh = page.at.is_some_and(|t| t.elapsed() <= CLICK_WINDOW);
    (fresh && page.link && !page.veil && page.url == uri).then(|| was.to_string())
}

fn bare(url: &str) -> &str {
    url.split(['?', '#']).next().unwrap_or("")
}

const REDIRECT_GRACE: Duration = Duration::from_secs(1);

#[derive(Clone, Debug, Default)]
pub struct RedirectPolicy {
    pub block: bool,
    pub allowed: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Step {
    pub gesture: bool,
    pub redirected: bool,
    pub from: String,
    pub to: String,
    pub loaded: Duration,
    pub full: bool,
    pub agent: bool,
}

pub fn blocks_redirect(step: &Step, block: bool, allowed: &[String]) -> bool {
    if !block || step.agent || step.gesture || step.redirected {
        return false;
    }
    if !web_page(&step.from) || !web_page(&step.to) {
        return false;
    }
    let (from, to) = (crate::privacy_stats::host(&step.from), crate::privacy_stats::host(&step.to));
    if same_site(&from, &to) || trusted_site(allowed, &from) {
        return false;
    }
    step.full || step.loaded > REDIRECT_GRACE
}

/// A page that sends people on by itself has next to nothing on it. One full of links came to stay.
pub fn left_full(page: &Page, to: &str) -> bool {
    page.leaves.as_ref().is_some_and(|(url, t)| url == to && t.elapsed() <= CLICK_WINDOW)
}

pub fn web_page(url: &str) -> bool {
    let b = url.as_bytes();
    b.len() >= 7 && (b[..7].eq_ignore_ascii_case(b"http://") || (b.len() >= 8 && b[..8].eq_ignore_ascii_case(b"https://")))
}

const NAV_ASK: Duration = Duration::from_secs(5);

pub fn asked_nav(page: &Page, to: &str) -> bool {
    // A click beside a link counts for the page, not for a frame: an advert in one may not take the page away.
    if page.frames.values().any(|f| linked(f, to)) {
        return true;
    }
    // One click, one thing: a page that got its window may not go to an advert behind it.
    let free = |t: Option<Instant>| t.is_some_and(|t| t.elapsed() <= NAV_ASK && page.spent.is_none_or(|s| s < t));
    free(page.keyed) || linked(page, to) || (page.url.is_empty() && free(page.at))
}

/// The person used the page. One that only sends people on is gone before that.
pub fn touched(page: &Page) -> bool {
    page.at.is_some() || page.keyed.is_some() || page.frames.values().any(touched)
}

/// The click went into a window of the page's own, and Windows has not told yet: the page's word comes first.
pub fn used_up(page: &Page, from: &str, to: &str) -> bool {
    let (Some(at), Some((url, opened))) = (page.at.max(page.keyed), &page.opened) else { return false };
    *opened >= at && url != to && (empty(url) || same_site(&crate::privacy_stats::host(from), &crate::privacy_stats::host(url)))
}

fn linked(page: &Page, to: &str) -> bool {
    !page.veil && page.at.is_some_and(|t| t.elapsed() <= NAV_ASK) && same_site(&crate::privacy_stats::host(&page.url), &crate::privacy_stats::host(to))
}

pub fn host_of(text: &str) -> String {
    let t = text.trim();
    if t.is_empty() {
        return String::new();
    }
    let h = if t.contains("://") { crate::privacy_stats::host(t) } else { t.to_string() };
    let h = crate::blocker::site_key(&h);
    if h.is_empty() || h.contains(['/', ' ', '*', '?', '#']) {
        return String::new();
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(opener: &str, target: &str) -> Ask {
        Ask { gesture: true, link: false, opener: opener.into(), target: target.into(), sign_in: false, popup_rule: false, empty: false, mended: false }
    }

    fn trusted() -> Vec<String> {
        vec!["example.com".into()]
    }

    fn clicked(url: &str) -> Page {
        Page { link: true, url: url.into(), at: Some(Instant::now()), ..Page::default() }
    }

    #[test]
    fn an_invisible_link_over_the_page_opens_nothing() {
        let page = Page { veil: true, ..clicked("https://ads.example.net/x") };
        assert!(!link_click(&page, "ads.example.net"));
        assert!(!asked_nav(&page, "https://ads.example.net/x"), "nor in the same tab");
        assert!(asked_nav(&Page { veil: false, ..page }, "https://ads.example.net/x"));
    }

    #[test]
    fn a_link_changed_under_the_finger_goes_where_it_said() {
        let ad = "https://ads.example.net/x";
        let page = Page { was: Some("https://news.example.org/a".into()), ..clicked(ad) };
        assert!(!link_click(&page, "ads.example.net"));
        assert_eq!(mended(&page, ad).as_deref(), Some("https://news.example.org/a"));
        assert_eq!(mended(&page, "https://ads.example.net/other"), None, "only for the link itself");
        let bare = Page { was: Some(String::new()), ..clicked(ad) };
        assert!(!link_click(&bare, "ads.example.net"), "it went nowhere before");
        assert_eq!(mended(&bare, ad), None);
        let own = Page { was: Some("https://www.example.net/a".into()), ..clicked(ad) };
        assert!(link_click(&own, "ads.example.net"), "a site may count its own clicks");
        let mut a = ask("shop.example", "news.example.org");
        a.mended = true;
        assert_eq!(decide(&a, true, &[]), Verdict::Allow);
        a.gesture = false;
        assert_eq!(decide(&a, true, &[]), Verdict::Deny);
    }

    #[test]
    fn a_click_that_opened_a_window_does_not_move_the_page_too() {
        let now = Instant::now();
        let page = Page { at: Some(now), spent: Some(now + Duration::from_millis(1)), ..Page::default() };
        assert!(!asked_nav(&page, "https://ads.example.net/x"));
        assert!(asked_nav(&Page { spent: None, ..page.clone() }, "https://ads.example.net/x"));
        let said = |url: &str| Page { spent: None, opened: Some((url.into(), now + Duration::from_millis(1))), ..page.clone() };
        let (shop, ad) = ("https://shop.example/", "https://ads.example.net/x");
        assert!(used_up(&said("https://shop.example/?two"), shop, ad), "the window is on its way");
        assert!(!used_up(&said("https://other.example.org/"), shop, ad), "that one is stopped, the click is still there");
        assert!(!used_up(&said(ad), shop, ad), "no window, so here");
        assert!(!used_up(&Page { spent: None, ..page.clone() }, shop, ad));
        assert!(asked_nav(&Page { at: Some(now + Duration::from_millis(2)), ..page.clone() }, "https://ads.example.net/x"), "the next click is a new one");
        assert!(!asked_nav(&Page { at: None, keyed: Some(now), ..page }, "https://ads.example.net/x"));
    }

    #[test]
    fn a_window_to_the_own_site_may_go_on_to_a_login_and_nowhere_else() {
        assert!(passes_own("shop.example", "https://www.shop.example/file"));
        assert!(passes_own("shop.example", "https://accounts.google.com/o/oauth2/v2/auth"));
        assert!(passes_own("shop.example", "https://login.corp.example.com/saml?SAMLRequest=abc"));
        assert!(passes_own("shop.example", "https://id.corp.example.com/a?client_id=1&redirect_uri=x"));
        assert!(!passes_own("shop.example", "https://ads.example.net/x?client_id=1"));
        assert!(!passes_own("shop.example", "https://ads.example.net/SAMLRequest=abc"));
    }

    #[test]
    fn a_click_past_the_sites_own_counter_ends_where_the_link_said() {
        let own = Own { tab: 1, site: "shop.example".into(), said: "https://news.example.org/a".into() };
        assert!(own.may_go("https://www.news.example.org/a"));
        assert!(own.may_go("https://shop.example/out"));
        assert!(!own.may_go("https://ads.example.net/x"));
        assert!(!Own { said: String::new(), ..own }.may_go("https://news.example.org/a"));
    }

    #[test]
    fn a_click_in_the_window_makes_it_the_persons() {
        for frame in [0, 7] {
            let mut page = Page { own: Some(Own::default()), ..Page::default() };
            page.hear(frame, &serde_json::json!({"lumen": "here"}));
            assert!(page.own.is_some());
            page.hear(frame, &serde_json::json!({"lumen": "click", "url": ""}));
            assert!(page.own.is_none());
        }
        let mut page = Page::default();
        page.hear(0, &serde_json::json!({"lumen": "click", "link": 1, "url": "https://a.example/", "veil": 1, "was": "https://b.example/"}));
        assert!(page.veil && page.was.as_deref() == Some("https://b.example/"));
        page.hear(0, &serde_json::json!({"lumen": "click", "link": 1, "url": "https://a.example/", "veil": 0}));
        assert!(!page.veil && page.was.is_none(), "each click speaks for itself");
    }

    #[test]
    fn a_click_with_no_link_behind_it_is_a_pop_under() {
        let a = ask("news.example", "ads.example.net");
        assert_eq!(decide(&a, true, &[]), Verdict::Deny);
    }

    #[test]
    fn a_link_the_person_clicked_may_open_a_window() {
        let mut a = ask("news.example", "other.example.org");
        a.link = true;
        assert_eq!(decide(&a, true, &[]), Verdict::Allow);
    }

    #[test]
    fn no_click_at_all_is_never_a_pop_up() {
        let mut a = ask("news.example", "other.example.org");
        a.gesture = false;
        assert_eq!(decide(&a, true, &[]), Verdict::Deny);
        a.link = true;
        assert_eq!(decide(&a, true, &[]), Verdict::Deny);
    }

    #[test]
    fn a_window_to_the_same_site_keeps_the_old_rule() {
        let a = ask("news.example.com", "shop.example.com");
        assert_eq!(decide(&a, true, &[]), Verdict::Allow);
        let a = ask("news.example.com", "a.b.example.com");
        assert_eq!(decide(&a, true, &[]), Verdict::Allow);
    }

    #[test]
    fn a_trusted_site_keeps_the_old_rule() {
        let a = ask("example.com", "accounts.google.com");
        assert_eq!(decide(&a, true, &trusted()), Verdict::Allow);
        let a = ask("a.example.com", "accounts.google.com");
        assert_eq!(decide(&a, true, &trusted()), Verdict::Allow);
        let a = ask("notexample.com", "accounts.google.com");
        assert_eq!(decide(&a, true, &trusted()), Verdict::Deny);
    }

    #[test]
    fn a_sign_in_window_the_person_clicked_for_opens() {
        let mut a = ask("news.example", "accounts.google.com");
        a.sign_in = true;
        assert_eq!(decide(&a, true, &[]), Verdict::Allow);
        a.gesture = false;
        assert_eq!(decide(&a, true, &[]), Verdict::Deny);
        a.gesture = true;
        a.popup_rule = true;
        assert_eq!(decide(&a, true, &[]), Verdict::Deny);
    }

    #[test]
    fn only_a_plain_get_with_no_opener_is_opened_by_lumen_itself() {
        let now = Instant::now();
        let later = now + Duration::from_millis(1);
        let link = Page { alone: true, link: true, url: "https://a.example/?utm_source=x".into(), at: Some(now), ..Page::default() };
        assert!(alone_click(&link));
        assert!(!alone_click(&Page { alone: false, ..link.clone() }), "a named window keeps its opener");
        assert!(!alone_click(&Page { opened: Some((String::new(), later)), ..link.clone() }), "window.open wants its window");
        assert!(alone_click(&Page { opened: Some((String::new(), later)), opened_alone: true, ..link.clone() }), "unless it said noopener");
        assert!(alone_click(&Page { opened: Some((String::new(), now - Duration::from_secs(3))), ..link.clone() }));
        assert!(!alone_click(&Page { at: Some(now - Duration::from_secs(60)), ..link.clone() }));
        assert!(!alone_click(&Page::default()));
        let button = Page { at: Some(now), ..Page::default() };
        assert!(alone_click(&button), "a link a script made");
        assert!(!alone_click(&Page { form: Some((later, false)), ..button.clone() }), "a POST keeps its body");
        assert!(alone_click(&Page { form: Some((later, true)), link: true, ..button.clone() }));
        assert!(!alone_click(&Page { link: true, ..button }), "a form nobody told us about");
    }

    fn click(link: u8, url: &str) -> serde_json::Value {
        serde_json::json!({"lumen": "click", "link": link, "url": url, "alone": link, "behind": 0})
    }

    #[test]
    fn a_frame_is_judged_by_its_own_click() {
        let mut tab = Page::default();
        tab.hear(0, &click(1, "https://ads.example.net/"));
        tab.hear(7, &serde_json::json!({"lumen": "here"}));
        assert!(!link_click(&tab.click_in(7, "https://ads.example.net/"), "ads.example.net"), "the click was in the page, not in the frame");
        tab.hear(7, &click(1, "https://news.example.net/a"));
        assert!(link_click(&tab.click_in(7, "https://news.example.net/a"), "news.example.net"));
        assert!(!link_click(&tab.click_in(7, "https://ads.example.net/"), "ads.example.net"));
        assert!(!link_click(&tab.click_in(0, "https://news.example.net/a"), "news.example.net"));
    }

    #[test]
    fn a_frame_without_scripts_is_heard_by_the_page_round_it_or_by_nobody() {
        let to = "https://news.example.net/a";
        let mut tab = Page::default();
        assert!(link_click(&tab.click_in(9, to), "news.example.net"), "nobody could hear it, and no script could do it");
        assert!(alone_click(&tab.click_in(9, to)));
        tab.hear(0, &click(0, ""));
        assert!(!link_click(&tab.click_in(9, to), "news.example.net"), "a click in the page that a script passed on");
        tab.hear(3, &click(1, to));
        assert!(link_click(&tab.click_in(9, to), "news.example.net"), "the newest click counts");
        for p in tab.frames.values_mut() {
            p.at = Some(Instant::now() - Duration::from_secs(7));
        }
        tab.at = Some(Instant::now() - Duration::from_secs(6));
        assert!(link_click(&tab.click_in(9, to), "news.example.net"), "an old click has nothing to do with it");
        tab.hear(0, &click(0, ""));
        assert!(!link_click(&tab.click_in(9, to), "news.example.net"));
        tab.hear(3, &serde_json::json!({"lumen": "sealed_frame"}));
        assert!(link_click(&tab.click_in(9, to), "news.example.net"), "no script can reach into it");
        tab.hear(0, &serde_json::json!({"lumen": "open_frame"}));
        assert!(!link_click(&tab.click_in(9, to), "news.example.net"), "there is one a script can reach into");
    }

    #[test]
    fn a_link_in_a_frame_may_move_the_page_and_a_bare_click_may_not() {
        let mut tab = Page::default();
        tab.hear(4, &click(0, ""));
        assert!(!asked_nav(&tab, "https://ads.example.org/"));
        tab.hear(4, &serde_json::json!({"lumen": "key"}));
        assert!(!asked_nav(&tab, "https://ads.example.org/"));
        tab.hear(4, &click(0, "https://news.example.net/a"));
        assert!(asked_nav(&tab, "https://news.example.net/a"));
        assert!(!asked_nav(&tab, "https://ads.example.org/"));
        tab.hear(0, &click(0, ""));
        assert!(asked_nav(&tab, "https://ads.example.org/"), "a button in the page itself");
    }

    #[test]
    fn a_tab_stays_behind_only_while_its_click_is_fresh() {
        let page = Page { behind: true, at: Some(Instant::now()), ..Page::default() };
        assert!(behind(&page));
        assert!(!behind(&Page { at: Some(Instant::now() - Duration::from_secs(60)), ..page.clone() }));
        assert!(!behind(&Page { behind: false, ..page }));
    }

    #[test]
    fn an_empty_window_is_judged_by_where_it_goes() {
        let mut a = ask("news.example", "");
        a.empty = true;
        assert_eq!(decide(&a, true, &[]), Verdict::Trial);
        assert_eq!(decide(&a, true, &["news.example".into()]), Verdict::Allow);
        a.gesture = false;
        assert_eq!(decide(&a, true, &[]), Verdict::Deny);
        assert!(empty("") && empty("about:blank") && !empty("https://ads.example/"));
        assert!(passes_trial("news.example", "https://accounts.google.com/o/oauth2/auth"));
        assert!(passes_trial("news.example", "https://login.news.example/start"));
        assert!(!passes_trial("news.example", "https://ads.example.net/win"));
        assert!(!passes_trial("", "https://ads.example.net/win"));
    }

    #[test]
    fn sign_in_pages_are_known_by_host_and_path() {
        for u in [
            "https://accounts.google.com/o/oauth2/v2/auth?client_id=x",
            "https://accounts.google.com/gsi/select?client_id=x",
            "https://appleid.apple.com/auth/authorize?client_id=x",
            "https://login.microsoftonline.com/common/oauth2/v2.0/authorize",
            "https://github.com/login/oauth/authorize?client_id=x",
            "https://discord.com/oauth2/authorize?client_id=x",
            "https://discord.com/api/oauth2/authorize?client_id=x",
            "https://www.facebook.com/v21.0/dialog/oauth?client_id=x",
            "https://www.facebook.com/dialog/oauth?client_id=x",
            "https://my-app.firebaseapp.com/__/auth/handler?apiKey=x",
            "https://shop.eu.auth0.com/authorize?client_id=x",
            "https://acme.okta.com/oauth2/default/v1/authorize",
            "https://acme.b2clogin.com/acme.onmicrosoft.com/oauth2/v2.0/authorize",
            "https://acme.auth.us-east-1.amazoncognito.com/oauth2/authorize",
        ] {
            assert!(sign_in(u), "{u}");
        }
    }

    #[test]
    fn a_page_that_only_looks_like_a_sign_in_is_not_one() {
        for u in [
            "",
            "about:blank",
            "http://accounts.google.com/o/oauth2/auth",
            "https://accounts.google.com.evil.test/o/oauth2/auth",
            "https://accounts.google.com@evil.test/",
            "https://accounts.google.com:pw@evil.test/",
            "https://evil.test/accounts.google.com/",
            "https://evil.test/?u=https://accounts.google.com/",
            "https://notgithub.com/login/oauth/authorize",
            "https://github.com/someone/ads",
            "https://discord.com/invite/x",
            "https://www.facebook.com/somepage",
            "https://www.facebook.com/video/dialog/oauth",
            "https://ads.firebaseapp.com/",
            "https://ads.firebaseapp.com/x/__/auth/",
            "https://firebaseapp.com.evil.test/__/auth/handler",
            "https://auth0.com/authorize",
            "https://evilauth0.com/authorize",
            "https://ads.auth0.com/promo",
            "https://x.auth0.com.evil.test/authorize",
        ] {
            assert!(!sign_in(u), "{u}");
        }
    }

    #[test]
    fn a_trusted_site_still_needs_a_click() {
        let mut a = ask("example.com", "accounts.google.com");
        a.gesture = false;
        assert_eq!(decide(&a, true, &trusted()), Verdict::Deny);
    }

    #[test]
    fn the_filter_lists_have_the_last_word() {
        let mut a = ask("example.com", "ads.example.net");
        a.popup_rule = true;
        assert_eq!(decide(&a, true, &trusted()), Verdict::Deny);
        assert_eq!(decide(&a, false, &trusted()), Verdict::Deny);
    }

    #[test]
    fn with_pop_ups_off_only_the_rule_stops_them() {
        let a = ask("news.example", "ads.example.net");
        assert_eq!(decide(&a, false, &[]), Verdict::Allow);
    }

    #[test]
    fn a_trusted_site_is_the_site_or_a_name_under_it() {
        assert!(trusted_site(&trusted(), "example.com"));
        assert!(trusted_site(&trusted(), "a.b.example.com"));
        assert!(!trusted_site(&trusted(), "notexample.com"));
        assert!(!trusted_site(&trusted(), "example.com.evil.test"));
        assert!(!trusted_site(&[], "example.com"));
    }

    #[test]
    fn the_link_must_go_where_the_window_went() {
        let page = Page { link: true, url: "https://other.example.org/x".into(), at: Some(Instant::now()), keyed: None, opened: None, ..Page::default() };
        assert!(link_click(&page, "other.example.org"));
        assert!(!link_click(&page, "ads.example.net"));
    }

    #[test]
    fn a_script_that_opened_the_window_is_not_the_person() {
        let now = Instant::now();
        let page = Page {
            link: true,
            url: "https://other.example.org/x".into(),
            at: Some(now),
            keyed: None,
            opened: Some(("https://other.example.org/ad".into(), now + Duration::from_millis(1))),
            ..Page::default()
        };
        assert!(!link_click(&page, "other.example.org"));
        let asked = Page { link: false, opened: Some(("https://other.example.org/x?from=player".into(), now + Duration::from_millis(1))), ..page };
        assert!(link_click(&asked, "other.example.org"), "the very link that was clicked");
        assert!(!link_click(&asked, "ads.example.net"));
        assert!(!link_click(&Page { url: String::new(), ..asked.clone() }, "other.example.org"), "no link was clicked");
        assert!(!link_click(&Page { url: String::new(), opened: Some((String::new(), now + Duration::from_millis(1))), ..asked }, ""), "an empty window is no link");
    }

    #[test]
    fn a_script_that_opened_something_else_leaves_the_link_alone() {
        let now = Instant::now();
        let page = Page { link: true, url: "https://other.example.org/x".into(), at: Some(now), keyed: None, opened: Some((String::new(), now + Duration::from_millis(1))), ..Page::default() };
        assert!(link_click(&page, "other.example.org"));
    }

    #[test]
    fn an_old_click_is_not_the_one_that_asked() {
        let page = Page { link: true, url: "https://other.example.org/x".into(), at: Some(Instant::now() - Duration::from_secs(60)), keyed: None, opened: None, ..Page::default() };
        assert!(!link_click(&page, "other.example.org"));
    }

    #[test]
    fn a_typed_site_is_a_host_and_nothing_else() {
        assert_eq!(host_of("example.com"), "example.com");
        assert_eq!(host_of("  https://www.example.com/x  "), "example.com");
        assert_eq!(host_of(""), "");
        assert_eq!(host_of("not a host"), "");
        assert_eq!(host_of("example.com/evil"), "");
    }

    fn step(from: &str, to: &str) -> Step {
        Step { gesture: false, redirected: false, from: from.into(), to: to.into(), loaded: Duration::from_secs(5), full: false, agent: false }
    }

    #[test]
    fn a_page_sending_the_person_away_on_its_own_is_stopped() {
        let s = step("https://news.example/a", "https://ads.example.net/x");
        assert!(blocks_redirect(&s, true, &[]));
    }

    #[test]
    fn a_click_may_go_anywhere() {
        let mut s = step("https://news.example/a", "https://shop.example.org/x");
        s.gesture = true;
        assert!(!blocks_redirect(&s, true, &[]));
    }

    #[test]
    fn a_server_redirect_is_the_sites_own_routing() {
        let mut s = step("https://login.example/a", "https://accounts.example.org/in");
        s.redirected = true;
        assert!(!blocks_redirect(&s, true, &[]));
    }

    #[test]
    fn the_same_site_is_not_another_site() {
        assert!(!blocks_redirect(&step("https://news.example.com/a", "https://shop.example.com/b"), true, &[]));
        assert!(!blocks_redirect(&step("https://example.com/a", "https://www.example.com/b"), true, &[]));
    }

    #[test]
    fn routing_while_the_page_loads_is_left_alone() {
        let mut s = step("https://news.example/a", "https://cdn.example.net/b");
        s.loaded = Duration::from_millis(400);
        assert!(!blocks_redirect(&s, true, &[]));
        s.loaded = Duration::from_millis(1001);
        assert!(blocks_redirect(&s, true, &[]));
        s.loaded = Duration::ZERO;
        s.full = true;
        assert!(blocks_redirect(&s, true, &[]), "a page full of links gets no second to do it in");
    }

    #[test]
    fn a_page_says_where_it_goes_by_itself() {
        let mut page = Page::default();
        page.hear(0, &serde_json::json!({ "lumen": "leave", "url": "https://ads.example.net/x" }));
        assert!(left_full(&page, "https://ads.example.net/x"));
        assert!(!left_full(&page, "https://news.example/a"));
        assert!(!left_full(&Page::default(), "https://ads.example.net/x"));
        assert!(!touched(&page));
        page.hear(7, &serde_json::json!({ "lumen": "click", "url": "" }));
        assert!(touched(&page), "a click in a frame is a click on the page");
    }

    #[test]
    fn an_agents_tab_is_never_redirect_blocked() {
        let mut s = step("https://news.example/a", "https://ads.example.net/x");
        s.agent = true;
        assert!(!blocks_redirect(&s, true, &[]));
    }

    #[test]
    fn only_real_pages_are_judged() {
        assert!(!blocks_redirect(&step("", "https://news.example/a"), true, &[]));
        assert!(!blocks_redirect(&step("lumen:start", "https://news.example/a"), true, &[]));
        assert!(!blocks_redirect(&step("https://news.example/a", "about:blank"), true, &[]));
        assert!(!blocks_redirect(&step("file:///C:/x.html", "https://news.example/a"), true, &[]));
    }

    #[test]
    fn a_site_the_person_trusts_may_redirect() {
        let allowed = vec!["example.com".into()];
        assert!(!blocks_redirect(&step("https://example.com/a", "https://ads.example.net/x"), true, &allowed));
        assert!(blocks_redirect(&step("https://other.example/a", "https://ads.example.net/x"), true, &allowed));
    }

    #[test]
    fn with_redirects_off_nothing_is_stopped() {
        assert!(!blocks_redirect(&step("https://news.example/a", "https://ads.example.net/x"), false, &[]));
    }

    #[test]
    fn a_magnet_is_the_persons_only_when_they_clicked_it() {
        let m = "magnet:?xt=urn:btih:dd8255ecdc7ca55fb0bbf81323d87062db1f6d1c";
        let page = Page { link: false, url: m.into(), at: Some(Instant::now()), keyed: None, opened: None, ..Page::default() };
        assert!(clicked_magnet(&page, m));
        assert!(!clicked_magnet(&page, "magnet:?xt=urn:btih:0000"));
        let old = Page { link: false, url: m.into(), at: Some(Instant::now() - Duration::from_secs(60)), keyed: None, opened: None, ..Page::default() };
        assert!(!clicked_magnet(&old, m));
        assert!(!clicked_magnet(&Page::default(), m));
    }

    fn person(url: &str, ago: Duration) -> Page {
        Page { link: false, url: url.into(), at: Some(Instant::now() - ago), keyed: None, opened: None, ..Page::default() }
    }

    #[test]
    fn a_click_on_a_link_asks_for_where_the_link_goes() {
        let p = person("https://other.example.org/x", Duration::from_millis(200));
        assert!(asked_nav(&p, "https://other.example.org/y"));
        assert!(!asked_nav(&p, "https://ads.example.net/x"));
    }

    #[test]
    fn a_click_on_a_button_lets_the_page_choose() {
        let p = person("", Duration::from_millis(200));
        assert!(asked_nav(&p, "https://accounts.example.org/in"));
    }

    #[test]
    fn a_key_that_activates_something_is_the_persons() {
        let p = Page { keyed: Some(Instant::now()), ..Page::default() };
        assert!(asked_nav(&p, "https://accounts.example.org/in"));
        let old = Page { keyed: Some(Instant::now() - Duration::from_secs(60)), ..Page::default() };
        assert!(!asked_nav(&old, "https://accounts.example.org/in"));
    }

    #[test]
    fn with_no_input_the_page_asked_for_itself() {
        assert!(!asked_nav(&Page::default(), "https://ads.example.net/x"));
        assert!(!asked_nav(&person("https://other.example.org/x", Duration::from_secs(60)), "https://other.example.org/y"));
    }
}
