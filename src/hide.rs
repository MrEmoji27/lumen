//! "Hide this": things the person took off a site, the script that finds one and the script that keeps it gone.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

const FILE: &str = "hidden.json";
const MAX_CSS: usize = 600;
const MAX_PER_SITE: usize = 200;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    pub css: String,
    /// Set when only its place in the page tells the thing apart: another page has something else there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

pub type Hidden = BTreeMap<String, Vec<Rule>>;

pub fn load() -> Hidden {
    crate::store::load(FILE)
}

pub fn save(h: &Hidden) {
    crate::store::save(FILE, h);
}

pub fn site(url: &str) -> Option<String> {
    let host = crate::sites::zoom_host(url)?;
    Some(host.strip_prefix("www.").unwrap_or(&host).to_string())
}

pub fn add(h: &mut Hidden, site: &str, rule: Rule) -> bool {
    let css = rule.css.trim();
    if css.is_empty() || css.len() > MAX_CSS || css.contains(['{', '}', '<', '\n']) || css.contains("/*") {
        return false;
    }
    let list = h.entry(site.to_string()).or_default();
    if list.len() >= MAX_PER_SITE || list.contains(&rule) {
        return false;
    }
    list.push(rule);
    true
}

/// What the page answers when the person points at something in it.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Found {
    pub css: String,
    pub path: Option<String>,
    pub up: bool,
    pub down: bool,
    pub high: bool,
}

/// Remembers what was right-clicked and draws the line round it. A page that calls it only fools itself.
pub const PICK_JS: &str = r#"(()=>{if(window!==window.top)return;let t=null,tf=null,at=[],box=null,off=null;
addEventListener('contextmenu',e=>{t=e.composedPath()[0];tf=document.activeElement},{capture:true,passive:true});
const E=s=>CSS.escape(s),all=q=>{try{return[...document.querySelectorAll(q)]}catch(e){return[]}};
const noise=/\d{4,}|[0-9a-f]{8,}|^(css|sc|jsx|jss|emotion|styled|svelte|astro)-|(^|[-_])(active|open|opened|hover|focus|selected|current|show|shown|visible|hidden|loaded|loading|is|has)([-_]|$)/i;
const plain=s=>typeof s==='string'&&s.length>1&&s.length<50&&!noise.test(s)&&!(/\d/.test(s)&&/[a-z][A-Z]|[A-Z]\d|\d[A-Z]/.test(s));
const names=e=>{const n=e.localName,r=[];if(plain(e.id))r.push('#'+E(e.id));
for(const a of ['data-testid','data-test','data-component','data-module','aria-label','name','role']){const v=e.getAttribute(a);if(v&&v.length<80&&!/\d{3,}/.test(v))r.push(n+'['+a+'='+JSON.stringify(v)+']')}
const c=[...e.classList].filter(plain).slice(0,5);if(c.length>1)r.push(n+c.map(x=>'.'+E(x)).join(''));for(const x of c)r.push(n+'.'+E(x));
if(n.includes('-'))r.push(n);return r};
const only=(q,e)=>{const l=all(q);return l.length===1&&l[0]===e};
const rule=e=>{const own=names(e);for(const q of own)if(only(q,e))return{css:q};
let steps=0;for(let p=e.parentElement;p&&p!==document.body&&steps<12;p=p.parentElement,steps++)for(const a of names(p))if(only(a,p))for(const q of own)if(only(a+' '+q,e))return{css:a+' '+q};
const way=[];let p=e;while(p&&p!==document.body){const q=names(p).find(q=>only(q,p));if(q){way.unshift(q);break}
let n=1;for(let s=p.previousElementSibling;s;s=s.previousElementSibling)if(s.localName===p.localName)n++;way.unshift(p.localName+':nth-of-type('+n+')');p=p.parentElement}
if(!p)return null;if(p===document.body)way.unshift('body');const css=way.join('>');return only(css,e)?{css,path:location.pathname}:null};
const place=()=>{const e=at[at.length-1];if(!box||!e)return;const r=e.getBoundingClientRect();Object.assign(box.style,{left:r.left-3+'px',top:r.top-3+'px',width:r.width+6+'px',height:r.height+6+'px'})};
const stop=()=>{if(box)box.remove();if(off)off();box=off=null;at=[]};
const wider=e=>{const r=e.getBoundingClientRect();let p=e.parentElement;while(p&&p!==document.body&&p!==document.documentElement){const q=p.getBoundingClientRect();if(q.width>r.width+4||q.height>r.height+4)return p;p=p.parentElement}return null};
const say=()=>{place();const e=at[at.length-1],r=e&&rule(e);if(!r)return null;const b=e.getBoundingClientRect();return{...r,up:!!wider(e),down:at.length>1,high:b.top+Math.min(b.height,innerHeight)/2<innerHeight/2}};
const start=()=>{stop();const f=document.activeElement;let e=f&&f.localName==='iframe'&&(f!==tf||!t)?f:t;t=tf=null;while(e&&e.nodeType!==1)e=e.parentNode;
while(e&&e.getRootNode()!==document)e=e.getRootNode().host;if(!e||!e.isConnected||e===document.body||e===document.documentElement)return null;
const s=e.closest('svg');if(s)e=s;let r=e.getBoundingClientRect();while(e.parentElement&&e.parentElement!==document.body&&(r.width<8||r.height<8)){e=e.parentElement;r=e.getBoundingClientRect()}
at=[e];box=document.createElement('div');Object.assign(box.style,{all:'initial',position:'fixed',zIndex:2147483647,pointerEvents:'none',boxSizing:'border-box',border:'3px solid #ff4a3a',borderRadius:'6px',background:'rgba(255,74,58,.14)',boxShadow:'0 0 0 1px #fff'});
document.documentElement.appendChild(box);const m=()=>place();addEventListener('scroll',m,true);addEventListener('resize',m);off=()=>{removeEventListener('scroll',m,true);removeEventListener('resize',m)};return say()};
const go=w=>{if(w==='start')return start();if(w==='stop'){stop();return null}if(!at.length)return null;if(w==='up'){const p=wider(at[at.length-1]);if(p)at.push(p)}if(w==='down'&&at.length>1)at.pop();return say()};
try{Object.defineProperty(window,'__lumenHide',{value:go})}catch(e){}})();"#;

pub fn ask(what: &str) -> String {
    format!("window.__lumenHide?JSON.stringify(__lumenHide('{what}')):null")
}

/// A sheet of its own: a page's content policy does not stop it. A name that fits more than three things
/// on another page is not the thing that was hidden, so there it does nothing.
const KEEP_JS: &str = r#"(()=>{if(window!==window.top)return;const H=__HIDDEN__[location.hostname.replace(/^www\./,'')];if(!H)return;
const s=new CSSStyleSheet();const put=()=>{let t='';for(const r of H){if(r.path&&r.path!==location.pathname)continue;try{if(document.querySelectorAll(r.css).length>3)continue}catch(e){continue}t+=r.css+'{display:none!important}\n'}
s.replaceSync(t);if(!document.adoptedStyleSheets.includes(s))document.adoptedStyleSheets=[...document.adoptedStyleSheets,s]};
put();document.addEventListener('DOMContentLoaded',put);addEventListener('load',put);if(window.navigation)navigation.addEventListener('navigatesuccess',put)})();"#;

pub fn script(h: &Hidden) -> String {
    if h.values().all(Vec::is_empty) {
        return String::new();
    }
    KEEP_JS.replace("__HIDDEN__", &serde_json::to_string(h).unwrap_or_else(|_| "{}".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(css: &str) -> Rule {
        Rule { css: css.into(), path: None }
    }

    #[test]
    fn a_site_is_its_host_without_www() {
        assert_eq!(site("https://www.example.com/a?b").as_deref(), Some("example.com"));
        assert_eq!(site("https://news.example.com:8080/").as_deref(), Some("news.example.com"));
        assert_eq!(site("file:///c:/x.html"), None);
    }

    #[test]
    fn only_a_plain_selector_gets_in_and_only_once() {
        let mut h = Hidden::new();
        assert!(add(&mut h, "a.test", rule("#promo")));
        assert!(!add(&mut h, "a.test", rule("#promo")));
        for bad in ["", "x{} body", "a}b", "x/*", &"a".repeat(MAX_CSS + 1)] {
            assert!(!add(&mut h, "a.test", rule(bad)), "{bad}");
        }
        assert_eq!(h["a.test"].len(), 1);
    }

    #[test]
    fn no_script_when_nothing_is_hidden() {
        let mut h = Hidden::new();
        assert!(script(&h).is_empty());
        add(&mut h, "a.test", Rule { css: "div[role=\"x\"]".into(), path: Some("/p".into()) });
        let js = script(&h);
        assert!(js.contains(r#""a.test":[{"css":"div[role=\"x\"]","path":"/p"}]"#));
    }

    #[test]
    fn what_the_page_answers_is_read() {
        let f: Found = serde_json::from_str(r#"{"css":".x","up":true,"down":false}"#).unwrap();
        assert_eq!(f, Found { css: ".x".into(), path: None, up: true, down: false, high: false });
    }
}
