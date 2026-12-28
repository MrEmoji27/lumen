//! Logins in a page: the script that sees a login field and what was typed in it, and the one that fills it.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::logins::{Secret, site};

/// A page that signs in on the next page, or shows the password box a second later, gets this long.
const TRY_FOR: Duration = Duration::from_secs(30);
const WHO_FOR: Duration = Duration::from_secs(300);
const MAX_WORD: usize = 400;

/// In every frame. It tells Lumen where the field is and what was sent, with a word only Lumen knows. It never asks for a password.
const JS: &str = r#"(()=>{const W=window.chrome&&window.chrome.webview;if(!W||!/^https?:$/.test(location.protocol)||self.origin==='null')return;
const post=W.postMessage.bind(W),T='__TOKEN__',say=(k,o)=>post({__proto__:null,t:T,lumen:'login',k,...o});
const was=new WeakSet(),input=e=>!!e&&e.localName==='input',isPw=e=>{if(e.type==='password')was.add(e);return was.has(e)};
const vis=e=>{if(e.disabled||e.readOnly)return false;const r=e.getBoundingClientRect();return r.width>20&&r.height>8&&getComputedStyle(e).visibility==='visible'};
const near=e=>(e.form?[...e.form.elements].filter(input):[...e.getRootNode().querySelectorAll('input')]);
const text=e=>/^(text|email|tel)$/.test(e.type)&&!isPw(e),ac=e=>(e.autocomplete||'').toLowerCase();
const NAME=/user|login|log_in|e-?mail|ident|account|acct|phone|mobile|member|benutzer|usuario|correo|pengguna/i,NOT=/search|query|coupon|otp|code|captcha|newsletter|subscribe/i;
const nameOf=(l,p)=>l.find(e=>text(e)&&/\busername\b/.test(ac(e))&&e.value)||l.slice(0,Math.max(0,l.indexOf(p))).filter(e=>text(e)&&vis(e)&&!NOT.test(e.name+e.id)).pop()||l.slice(0,Math.max(0,l.indexOf(p))).filter(e=>text(e)&&e.value&&NAME.test(e.name+e.id)).pop();
const kind=e=>{if(!input(e)||!vis(e))return'';if(isPw(e))return'pw';if(!text(e))return'';const l=near(e),p=l.find(x=>isPw(x)&&vis(x));if(p)return nameOf(l.filter(x=>vis(x)),p)===e||/\busername\b/.test(ac(e))?'name':'';
if(/\busername\b/.test(ac(e)))return'name';const t=l.filter(x=>text(x)&&vis(x));return t.length===1&&NAME.test(e.name+' '+e.id)&&!NOT.test(e.name+' '+e.id+' '+(e.form?e.form.id+e.form.className+e.form.action:''))?'name':''};
const fresh=e=>{const l=near(e).filter(x=>isPw(x)&&vis(x));if(!isPw(e))return false;if(/new-password/.test(ac(e)))return true;if(/current-password/.test(ac(e)))return false;if(l.length>2)return l.indexOf(e)>0;if(l.length===2)return!/current-password/.test(ac(l[0]));
const f=e.form;return!!f&&/sign-?_?up|regist|create.?(an.?)?account|join/i.test((f.getAttribute('action')||'')+f.id+f.className+f.name)};
const off=()=>{let x=0,y=0,w=window;try{while(w!==w.parent){const f=w.frameElement,r=f.getBoundingClientRect();x+=r.left+f.clientLeft;y+=r.top+f.clientTop;w=w.parent}return[x,y]}catch(e){return null}};
let at=null,shown=false,last=null,sent='',eye=0,tick=0;
const away=()=>{if(shown){shown=false;say('away')}};
const tell=()=>{const k=at&&at.isConnected&&kind(at);if(!k||at.value)return away();const r=at.getBoundingClientRect(),o=off();shown=true;say('field',{r:[r.left+(o?o[0]:0),r.top+(o?o[1]:0),r.width,r.height],placed:!!o,name:k==='name',fresh:fresh(at),dpr:devicePixelRatio})};
const soon=()=>{if(at&&!tick)tick=setTimeout(()=>{tick=0;if(at&&shown)tell()},80)};
addEventListener('focusin',e=>{const x=e.composedPath()[0];at=input(x)?x:null;if(at)tell();else away()},true);
addEventListener('focusout',()=>setTimeout(()=>{if(!document.hasFocus())return;let a=document.activeElement;while(a&&a.shadowRoot&&a.shadowRoot.activeElement)a=a.shadowRoot.activeElement;if(a!==at){at=null;away()}},60),true);
addEventListener('input',e=>{const x=e.composedPath()[0];if(!input(x))return;if(isPw(x))last=x;if(x===at)tell()},true);
addEventListener('scroll',soon,{capture:true,passive:true});addEventListener('resize',soon);
const watch=()=>{clearInterval(eye);let n=0;eye=setInterval(()=>{const p=last&&last.isConnected&&vis(last);if(!p&&![...document.querySelectorAll('input[type=password]')].some(vis)){clearInterval(eye);say('gone')}else if(++n>60)clearInterval(eye)},400)};
const take=()=>{if(!last||!last.isConnected)return false;const l=near(last),p=l.filter(e=>isPw(e)&&e.value);if(!p.length)return false;let w=p[0];
if(p.length===2&&p[0].value!==p[1].value){if(/new-password/.test(ac(p[0])))return false;w=p[1]}else if(p.length>2){if(p[p.length-1].value!==p[p.length-2].value)return false;w=p[p.length-1]}
const n=nameOf(l,p[0]),u=n?n.value.trim():'',key=u+'\n'+w.value;if(key!==sent){sent=key;say('try',{u,p:w.value})}watch();return true};
const go=x=>{if(take())return;const e=x||at;if(input(e)&&kind(e)==='name'&&e.value)say('who',{u:e.value.trim()})};
addEventListener('submit',e=>{const f=e.composedPath()[0];go(f&&f.elements?[...f.elements].find(x=>input(x)&&kind(x)==='name'):null)},true);
addEventListener('click',e=>{const b=e.composedPath().find(x=>x.matches&&x.matches('button,input[type=submit],input[type=button],input[type=image],[role=button],a'));if(!b)return;
const r=b.getRootNode(),f=b.form||b.closest('form')||r;go([...f.querySelectorAll('input')].find(x=>kind(x)==='name'&&x.value))},true);
addEventListener('keydown',e=>{if(e.key==='Enter'){const x=e.composedPath()[0];if(input(x)&&(isPw(x)||kind(x)==='name'))go(x)}else if(e.key==='Escape')away()},true)})();"#;

/// Runs where the field is. The page may have changed under the click: another site gets nothing.
const FILL: &str = r#"(()=>{if(location.origin!==__SITE__)return 0;const U=__USER__,P=__PASS__,NEW=__NEW__;let n=0;
const input=e=>!!e&&e.localName==='input',vis=e=>{if(e.disabled||e.readOnly)return false;const r=e.getBoundingClientRect();return r.width>20&&r.height>8&&getComputedStyle(e).visibility==='visible'};
const put=(e,v)=>{Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(e,v);for(const k of['input','change'])e.dispatchEvent(new Event(k,{bubbles:true,composed:true}));n++};
let a=document.activeElement;while(a&&a.shadowRoot&&a.shadowRoot.activeElement)a=a.shadowRoot.activeElement;if(!input(a)||!vis(a))a=null;
let l=(a?(a.form?[...a.form.elements]:[...a.getRootNode().querySelectorAll('input')]):[...document.querySelectorAll('input')]).filter(e=>input(e)&&vis(e));
if(!a){const p=l.find(e=>e.type==='password');if(p&&p.form)l=[...p.form.elements].filter(e=>input(e)&&vis(e))}
const p=l.filter(e=>e.type==='password'||/password/.test(e.autocomplete)),text=e=>/^(text|email|tel)$/.test(e.type)&&!p.includes(e);
if(NEW){for(const e of p.length>2?p.slice(1):p.length===2&&/current-password/.test(p[0].autocomplete)?p.slice(1):p)put(e,P);return n}
const w=p.includes(a)?a:p[0],who=l.find(e=>text(e)&&/\busername\b/.test(e.autocomplete))||(w?l.slice(0,l.indexOf(w)).filter(text).pop():a&&text(a)?a:null);
if(who&&U&&who.value!==U)put(who,U);if(w)put(w,P);return n})()"#;

pub fn script(token: &str) -> String {
    JS.replace("__TOKEN__", token)
}

fn word(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

pub fn fill(page: &str, user: &str, pass: &Secret, new: bool) -> String {
    let origin = page.trim_end_matches('/');
    // The words go in last: a password that reads __NEW__ is a password.
    let (head, rest) = FILL.split_once("__USER__").unwrap_or((FILL, ""));
    let (mid, tail) = rest.split_once("__PASS__").unwrap_or((rest, ""));
    let head = head.replace("__SITE__", &word(origin));
    let tail = tail.replace("__NEW__", if new { "true" } else { "false" });
    [&head, &word(user), mid, &word(pass.show()), &tail].concat()
}

/// Is there a password box to see? Asked a moment after a page came up.
pub const STILL_ASKS: &str = r#"new Promise(r=>setTimeout(()=>r([...document.querySelectorAll('input[type=password]')].some(e=>{const b=e.getBoundingClientRect();return b.width>20&&b.height>8&&getComputedStyle(e).visibility==='visible'})?'yes':'no'),700))"#;

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    /// 0 is the page itself.
    pub frame: u32,
    pub site: String,
    /// In CSS pixels from the page's corner, and how many real pixels one is.
    pub rect: [f32; 4],
    pub dpr: f32,
    /// False in a frame from elsewhere, which does not know where it is.
    pub placed: bool,
    pub name: bool,
    pub fresh: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Said {
    Field(Field),
    Away,
    Try { site: String, user: Secret, pass: Secret },
    Who { site: String, user: Secret },
    /// The password box went away with the page still there.
    Gone,
    /// A page came up after a try: does it still ask for a password?
    Landed(bool),
}

/// `from` is where WebView2 says the message came from: the page's own word for it does not count.
pub fn said(msg: &Value, from: &str, frame: u32) -> Option<Said> {
    let site = site(from)?;
    let words = |k: &str| msg[k].as_str().filter(|s| s.len() <= MAX_WORD).map(Secret::new);
    Some(match msg["k"].as_str()? {
        "field" => {
            let r: Vec<f32> = msg["r"].as_array()?.iter().filter_map(|v| v.as_f64()).map(|v| v as f32).filter(|v| v.is_finite()).collect();
            Said::Field(Field {
                frame,
                site,
                rect: r.try_into().ok()?,
                dpr: (msg["dpr"].as_f64()? as f32).clamp(0.1, 20.0),
                placed: msg["placed"] == true,
                name: msg["name"] == true,
                fresh: msg["fresh"] == true,
            })
        }
        "away" => Said::Away,
        "try" => Said::Try { site, user: words("u")?, pass: words("p").filter(|p| !p.is_empty())? },
        "who" => Said::Who { site, user: words("u")? },
        "gone" => Said::Gone,
        _ => return None,
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct Try {
    pub site: String,
    pub user: Secret,
    pub pass: Secret,
}

/// What was typed in each tab, until it is known if it worked.
#[derive(Default)]
pub struct Tries {
    open: HashMap<u64, (Try, Instant)>,
    who: HashMap<u64, (String, Secret, Instant)>,
}

impl Tries {
    /// The name was on the page before, the password on this one.
    pub fn who(&mut self, tab: u64, site: String, user: Secret, now: Instant) {
        self.who.insert(tab, (site, user, now));
    }

    pub fn typed(&mut self, tab: u64, mut t: Try, now: Instant) -> Try {
        if t.user.is_empty()
            && let Some((site, user, at)) = self.who.get(&tab)
            && now.duration_since(*at) < WHO_FOR
            && crate::logins::same_owner(site, &t.site)
        {
            t.user = user.clone();
        }
        self.open.insert(tab, (t.clone(), now));
        t
    }

    pub fn waiting(&self, tab: u64) -> bool {
        self.open.contains_key(&tab)
    }

    /// It worked: the box is gone.
    pub fn worked(&mut self, tab: u64, now: Instant) -> Option<Try> {
        self.who.remove(&tab);
        self.open.remove(&tab).filter(|(_, at)| now.duration_since(*at) < TRY_FOR).map(|(t, _)| t)
    }

    pub fn closed(&mut self, tab: u64) {
        self.open.remove(&tab);
        self.who.remove(&tab);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn s(x: &str) -> Secret {
        Secret::new(x)
    }

    #[test]
    fn the_site_is_where_the_message_came_from() {
        let m = json!({"k": "try", "u": "ann", "p": "x", "site": "https://bank.example/"});
        assert_eq!(said(&m, "https://evil.example/login?a", 0), Some(Said::Try { site: "https://evil.example/".into(), user: s("ann"), pass: s("x") }));
        assert_eq!(said(&m, "about:blank", 0), None);
        assert_eq!(said(&m, "file:///c:/x.html", 0), None);
    }

    #[test]
    fn a_message_with_nothing_in_it_or_too_much_is_dropped() {
        let from = "https://a.example/";
        for m in [json!({"k": "try", "u": "ann", "p": ""}), json!({"k": "try", "u": "ann"}), json!({"k": "try", "u": "a".repeat(401), "p": "x"}), json!({"k": "field", "r": [1, 2, 3], "dpr": 1}), json!({"k": "field", "r": [1, 2, 3, 4]}), json!({"k": "x"}), json!({})] {
            assert_eq!(said(&m, from, 0), None, "{m}");
        }
        let m = json!({"k": "field", "r": [1, 2, 3, 4], "dpr": 1.25, "placed": true, "name": true});
        let want = Field { frame: 7, site: from.into(), rect: [1.0, 2.0, 3.0, 4.0], dpr: 1.25, placed: true, name: true, fresh: false };
        assert_eq!(said(&m, from, 7), Some(Said::Field(want)));
    }

    #[test]
    fn the_name_from_the_page_before_joins_the_password() {
        let now = Instant::now();
        let mut t = Tries::default();
        let one = |site: &str, user: &str| Try { site: site.into(), user: s(user), pass: s("x") };
        t.who(1, "https://accounts.example.com/".into(), s("ann"), now);
        assert_eq!(t.typed(1, one("https://login.example.com/", ""), now).user, s("ann"));
        assert_eq!(t.typed(1, one("https://login.example.com/", "bob"), now).user, s("bob"));
        assert_eq!(t.typed(2, one("https://login.example.com/", ""), now).user, s(""));
        assert_eq!(t.typed(1, one("https://other.example.net/", ""), now).user, s(""));
        assert_eq!(t.typed(1, one("https://login.example.com/", ""), now + WHO_FOR).user, s(""));
    }

    #[test]
    fn a_try_works_once_and_not_too_late() {
        let now = Instant::now();
        let mut t = Tries::default();
        let one = Try { site: "https://a.example/".into(), user: s("ann"), pass: s("x") };
        assert_eq!(t.worked(1, now), None);
        t.typed(1, one.clone(), now);
        assert!(t.waiting(1) && !t.waiting(2));
        assert_eq!(t.worked(1, now), Some(one.clone()));
        assert_eq!(t.worked(1, now), None);
        t.typed(1, one, now);
        assert_eq!(t.worked(1, now + TRY_FOR), None);
    }

    #[test]
    fn a_page_cannot_read_the_word_as_it_goes_out() {
        // With a prototype, the page's own `Object.prototype.toJSON` sees the whole message.
        assert!(script("w0rd").contains("post({__proto__:null,t:T,") && script("w0rd").contains("T='w0rd'"));
    }

    #[test]
    fn a_password_cannot_get_out_of_its_quotes() {
        let js = fill("https://a.example/", "__PASS__\"", &s("\";alert(1)//</script>\\ __NEW__ \u{2028}"), true);
        assert!(js.contains(r#"location.origin!=="https://a.example")"#), "{js}");
        assert!(js.contains(r#"U="__PASS__\"",P="\";alert(1)//</script>\\ __NEW__ "#), "{js}");
        assert!(js.contains("NEW=true;"));
        assert!(!format!("{:?}", Said::Who { site: "x".into(), user: s("ann") }).contains("ann"));
    }
}
