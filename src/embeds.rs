//! Embeds wait for a click: the frame of a video, a post or a map is stopped, and Lumen draws a button in the empty frame it leaves.

use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tao::event_loop::EventLoopProxy;
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2;
use wry::{WebView, WebViewExtWindows};

use crate::agentkit::{cdp, cdp_on};
use crate::engine::Ev;
use crate::store::Rules;

pub const KIND: &str = "embeds";

/// Host, a part of the path and query, the name on the button.
const LIST: &[(&str, &str, &str)] = &[
    ("youtube.com", "/embed/", "YouTube"),
    ("youtube-nocookie.com", "/embed/", "YouTube"),
    ("player.vimeo.com", "/video/", "Vimeo"),
    ("dailymotion.com", "/embed/", "Dailymotion"),
    ("geo.dailymotion.com", "/player", "Dailymotion"),
    ("player.twitch.tv", "/", "Twitch"),
    ("clips.twitch.tv", "/embed", "Twitch"),
    ("rumble.com", "/embed/", "Rumble"),
    ("streamable.com", "/", "Streamable"),
    ("loom.com", "/embed/", "Loom"),
    ("embed.ted.com", "/", "TED"),
    ("platform.twitter.com", "/embed/", "X"),
    ("platform.x.com", "/embed/", "X"),
    ("instagram.com", "/embed", "Instagram"),
    ("tiktok.com", "/embed", "TikTok"),
    ("tiktok.com", "/player/", "TikTok"),
    ("facebook.com", "/plugins/video", "Facebook"),
    ("facebook.com", "/plugins/post", "Facebook"),
    ("embed.reddit.com", "/", "Reddit"),
    ("redditmedia.com", "/", "Reddit"),
    ("embed.bsky.app", "/", "Bluesky"),
    ("open.spotify.com", "/embed", "Spotify"),
    ("embed.music.apple.com", "/", "Apple Music"),
    ("embed.podcasts.apple.com", "/", "Apple Podcasts"),
    ("w.soundcloud.com", "/player", "SoundCloud"),
    ("bandcamp.com", "/EmbeddedPlayer", "Bandcamp"),
    ("google.com", "/maps/embed", "Google Maps"),
    ("google.com", "output=embed", "Google Maps"),
    ("openstreetmap.org", "/export/embed", "OpenStreetMap"),
    ("codepen.io", "/embed", "CodePen"),
    ("codesandbox.io", "/embed", "CodeSandbox"),
    ("disqus.com", "/embed/comments", "Disqus"),
    ("giphy.com", "/embed/", "Giphy"),
];

#[derive(Default)]
pub struct Say {
    pub wait: bool,
    pub rules: Rules,
}

impl Say {
    /// On this page. Allow and Block are the site's own answer.
    pub fn waits(&self, page: &str) -> bool {
        let origin = crate::engine::origin_of(page);
        origin.starts_with("http") && !self.rules.get(&origin).and_then(|r| r.get(KIND)).map_or(!self.wait, |may| *may)
    }
}

fn split(url: &str) -> Option<(&str, &str)> {
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"))?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let host = rest[..end].rsplit('@').next()?;
    Some((host.split(':').next()?, rest[end..].split('#').next()?))
}

fn site(host: &str) -> &str {
    host.rmatch_indices('.').nth(1).map_or(host, |(n, _)| &host[n + 1..])
}

/// Whose embed it is. `None` on a site's own pages, and for every other frame.
pub fn name(page: &str, frame: &str) -> Option<&'static str> {
    let (host, path) = split(frame)?;
    if split(page).is_some_and(|(top, _)| site(top) == site(host)) {
        return None;
    }
    let under = |d: &str| host.strip_suffix(d).is_some_and(|r| r.is_empty() || r.ends_with('.'));
    LIST.iter().find(|(h, part, _)| under(h) && path.contains(part)).map(|(_, _, name)| *name)
}

/// Only YouTube tells the picture from the address.
fn picture(name: &str, url: &str) -> String {
    let id = url.split("/embed/").nth(1).unwrap_or("").split(['?', '&', '/', '#']).next().unwrap_or("");
    let good = name == "YouTube" && id.len() == 11 && id != "videoseries" && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    if good { format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg") } else { String::new() }
}

/// X keeps its frame hidden until the post is in it, and shows the bare text of the post. The button needs a little room there.
const ASK: &str = r#"function(){const r=[this.src,this.title,null];if(/^https:\/\/platform\.(twitter|x)\.com\/embed/.test(this.src)&&this.getBoundingClientRect().height<30){
r[2]=this.style.cssText;for(const[k,v]of Object.entries({position:'static',visibility:'visible',display:'block',width:'200px',height:'56px',opacity:'1'}))this.style.setProperty(k,v)}return r}"#;

/// The page's own element loads it: that way the embed hears which site it is on, and some refuse to play without.
const LOAD: &str = "function(u,css,video){if(css!==null)this.style.cssText=css;if(video&&!/autoplay/.test(this.allow))this.allow+=';autoplay';this.src=u}";

/// Styles go in one by one: the empty frame has the page's own rules, and those often forbid a style sheet.
const DRAW: &str = r#"(o=>{const d=document,old=d.getElementById('lumen-embed');if(old){if(old.dataset.of===o.url)return'';old.remove()}
const put=(e,s)=>{for(const k in s)e.style.setProperty(k,s[k]);return e},make=(t,s,x)=>{const e=put(d.createElement(t),s);if(x)e.textContent=x;return e};
const wide=innerWidth,high=innerHeight;put(d.documentElement,{height:'100%',background:'#161615','color-scheme':'dark'});put(d.body,{margin:'0',height:'100%',overflow:'hidden'});
const b=make('button',{position:'fixed',inset:'0',width:'100%',height:'100%',margin:'0',padding:'8px',border:'0',background:'#161615',color:'#f0eee8',font:'500 14px/1.35 "Segoe UI",system-ui,sans-serif',cursor:'pointer',display:'flex','flex-direction':'column','align-items':'center','justify-content':'center',gap:'10px','box-sizing':'border-box','text-align':'center',overflow:'hidden'});
b.id='lumen-embed';b.type='button';b.dataset.of=o.url;
if(o.picture&&high>110){const i=make('img',{position:'absolute',inset:'0',width:'100%',height:'100%','object-fit':'cover',opacity:'.55'});i.alt='';i.referrerPolicy='no-referrer';i.onerror=()=>i.remove();i.src=o.picture;b.append(i)}
const title=o.title.trim(),say=/^(youtube video player|embedded|iframe|x post|twitter tweet|video|map)/i.test(title)?'':title.slice(0,90);
if(high>150&&say)b.append(make('span',{position:'relative','max-width':'90%','text-shadow':'0 1px 6px #000'},say));
b.append(make('span',{position:'relative',padding:high<60?'2px 12px':'8px 18px','border-radius':'999px',background:'#f0eee8',color:'#161615','font-weight':'600','white-space':'nowrap','max-width':'100%','box-sizing':'border-box',overflow:'hidden','text-overflow':'ellipsis'},wide<150?o.name:o.words));
d.body.append(b);return new Promise(go=>b.addEventListener('click',e=>{if(e.isTrusted)go('go')}))})"#;

fn draw(name: &str, url: &str, title: &str) -> String {
    let words = crate::lang::t("Load {}").replace("{}", name);
    format!("{DRAW}({})", json!({"name": name, "words": words, "picture": picture(name, url), "title": title, "url": url}))
}

/// A frame that waits: the page's element for it, by its DevTools id.
#[derive(Clone, Debug)]
pub struct Waiting {
    pub name: &'static str,
    url: String,
    element: String,
    css: Value,
}

/// The person clicked: the next load of that kind in that tab may pass.
pub struct Go(u64, &'static str, Instant);

impl Go {
    pub fn new(tab: u64, name: &'static str) -> Go {
        Go(tab, name, Instant::now())
    }

    pub fn is(&self, tab: u64, name: &str) -> bool {
        (self.0, self.1) == (tab, name) && self.2.elapsed() < Duration::from_secs(3)
    }
}

/// Puts the button into every stopped frame of the page. WebView2 runs no script in a frame that never loaded, DevTools does,
/// and in a world of its own: the page sees the button and cannot press it.
pub fn show(wv: &WebView, tab: u64, page: &str, proxy: &EventLoopProxy<Ev>) {
    let (core, page, proxy) = (wv.webview(), page.to_string(), proxy.clone());
    cdp(wv, "Page.getFrameTree", &json!({}), move |r| {
        let Ok(tree) = r else { return };
        for f in tree["frameTree"]["childFrames"].as_array().into_iter().flatten().map(|c| &c["frame"]) {
            if matches!(f["url"].as_str(), Some("" | "about:blank"))
                && let Some(frame) = f["id"].as_str()
            {
                show_one(&core, tab, frame.to_string(), page.clone(), proxy.clone());
            }
        }
    });
}

fn show_one(core: &ICoreWebView2, tab: u64, frame: String, page: String, proxy: EventLoopProxy<Ev>) {
    let c = core.clone();
    cdp_on(core, "DOM.getFrameOwner", &json!({"frameId": frame}), move |r| {
        let Ok(owner) = r else { return };
        let c2 = c.clone();
        cdp_on(&c, "DOM.resolveNode", &json!({"backendNodeId": owner["backendNodeId"]}), move |r| {
            let Some(element) = r.ok().and_then(|r| r["object"]["objectId"].as_str().map(str::to_string)) else { return };
            let c3 = c2.clone();
            cdp_on(&c2, "Runtime.callFunctionOn", &json!({"objectId": element, "functionDeclaration": ASK, "returnByValue": true}), move |r| {
                let Ok(r) = r else { return };
                let said = &r["result"]["value"];
                let (url, title) = (said[0].as_str().unwrap_or("").to_string(), said[1].as_str().unwrap_or("").to_string());
                let Some(name) = name(&page, &url) else { return };
                let w = Waiting { name, url, element, css: said[2].clone() };
                let c4 = c3.clone();
                cdp_on(&c3, "Page.createIsolatedWorld", &json!({"frameId": frame, "worldName": "lumen"}), move |r| {
                    let Ok(world) = r else { return };
                    let ask = json!({"contextId": world["executionContextId"], "expression": draw(w.name, &w.url, &title), "awaitPromise": true, "returnByValue": true});
                    // It answers when the person clicks, maybe never: nothing of the view may be kept in here.
                    cdp_on(&c4, "Runtime.evaluate", &ask, move |r| {
                        if r.is_ok_and(|r| r["result"]["value"] == "go") {
                            let _ = proxy.send_event(Ev::EmbedGo(tab, w));
                        }
                    });
                });
            });
        });
    });
}

pub fn load(wv: &WebView, w: &Waiting) {
    let args = json!([{"value": started(w.name, &w.url)}, {"value": w.css}, {"value": VIDEO.contains(&w.name)}]);
    cdp(wv, "Runtime.callFunctionOn", &json!({"objectId": w.element, "functionDeclaration": LOAD, "arguments": args, "userGesture": true}), |_| ());
}

const VIDEO: &[&str] = &["YouTube", "Vimeo", "Dailymotion"];

/// One click is enough: the video plays at once.
fn started(name: &str, url: &str) -> String {
    if !VIDEO.contains(&name) || url.contains("autoplay=") {
        return url.to_string();
    }
    let (bare, hash) = url.split_once('#').map_or((url, String::new()), |(a, b)| (a, format!("#{b}")));
    format!("{bare}{}autoplay=1{hash}", if bare.contains('?') { '&' } else { '?' })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embeds_are_told_from_other_frames() {
        let page = "https://news.example/a";
        for (url, want) in [
            ("https://www.youtube.com/embed/aqz-KE-bpKQ?rel=0", Some("YouTube")),
            ("https://www.youtube-nocookie.com/embed/aqz-KE-bpKQ", Some("YouTube")),
            ("https://www.google.com/maps/embed?pb=1", Some("Google Maps")),
            ("https://maps.google.com/maps?q=Berlin&output=embed", Some("Google Maps")),
            ("https://www.instagram.com/p/abc/embed/captioned/", Some("Instagram")),
            ("https://www.youtube.com/live_chat?v=1", None),
            ("https://notyoutube.com/embed/x", None),
            ("https://youtube.com.evil.example/embed/x", None),
            ("https://pay.example/embed/https://www.youtube.com/embed/x", None),
            ("https://www.google.com/recaptcha/api2/anchor?k=1", None),
            ("https://www.facebook.com/plugins/like.php?href=x", None),
            ("about:blank", None),
        ] {
            assert_eq!(name(page, url), want, "{url}");
        }
    }

    #[test]
    fn a_sites_own_player_is_left_alone() {
        assert_eq!(name("https://vimeo.com/1", "https://player.vimeo.com/video/1"), None);
        assert_eq!(name("https://www.google.com/search?q=x", "https://www.google.com/maps/embed?pb=1"), None);
    }

    #[test]
    fn a_site_answers_for_itself() {
        let mut say = Say { wait: true, ..Say::default() };
        assert!(say.waits("https://a.test/x") && !say.waits("about:blank") && !say.waits("file:///C:/a.html"));
        say.rules.entry("https://a.test".into()).or_default().insert(KIND.into(), true);
        say.rules.entry("https://b.test".into()).or_default().insert(KIND.into(), false);
        assert!(!say.waits("https://a.test/x") && say.waits("https://b.test/"));
        say.wait = false;
        assert!(say.waits("https://b.test/") && !say.waits("https://c.test/"));
    }

    #[test]
    fn a_click_starts_a_video_and_keeps_the_rest_of_the_address() {
        assert_eq!(started("YouTube", "https://www.youtube.com/embed/x?start=3#a"), "https://www.youtube.com/embed/x?start=3&autoplay=1#a");
        assert_eq!(started("YouTube", "https://www.youtube.com/embed/x?autoplay=0"), "https://www.youtube.com/embed/x?autoplay=0");
        assert_eq!(started("X", "https://platform.twitter.com/embed/Tweet.html?id=20"), "https://platform.twitter.com/embed/Tweet.html?id=20");
        assert!(picture("YouTube", "https://www.youtube.com/embed/aqz-KE-bpKQ?x=1").contains("/aqz-KE-bpKQ/"));
        assert!(picture("YouTube", "https://www.youtube.com/embed/videoseries?list=1").is_empty() && picture("Vimeo", "https://player.vimeo.com/video/1").is_empty());
    }
}
