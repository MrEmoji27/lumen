//! Nothing on a page plays before the first click on it, unless the site may.

use crate::store::Rules;

pub const KIND: &str = "autoplay";

/// Chromium lets muted video start by itself whatever the policy says, so the page's own `play` has to be held.
/// A camera or a call is left alone: that is not a video that starts itself.
const JS: &str = r#"(()=>{try{const R=__RULES__,A=location.ancestorOrigins,T=A&&A.length?A[A.length-1]:location.origin;
if(!/^https?:/.test(T)||(T in R?R[T]:!__WAIT__))return;
const U=navigator.userActivation,P=HTMLMediaElement.prototype,play0=P.play,pause0=P.pause,auto=Object.getOwnPropertyDescriptor(P,'autoplay'),held=new WeakSet();
const free=v=>!U||U.hasBeenActive||v.srcObject instanceof MediaStream;
P.play=function play(){if(free(this))return play0.apply(this,arguments);held.add(this);return Promise.reject(new DOMException("play() failed because the user didn't interact with the document first.",'NotAllowedError'))};
const strip=e=>{const v=e.target;if(v instanceof HTMLMediaElement&&!free(v)&&v.hasAttribute('autoplay')){held.add(v);v.removeAttribute('autoplay')}};
const stop=e=>{const v=e.target;if(v instanceof HTMLMediaElement&&!free(v)){held.add(v);pause0.call(v)}};
const watch=t=>{t.addEventListener('loadstart',strip,true);t.addEventListener('play',stop,true)};
watch(window);
const shadow=Element.prototype.attachShadow;Element.prototype.attachShadow=function attachShadow(){const r=shadow.apply(this,arguments);watch(r);return r};
Object.defineProperty(P,'autoplay',{configurable:true,enumerable:true,get:auto.get,set(v){if(v&&!this.isConnected)watch(this);auto.set.call(this,v)}});
addEventListener('click',e=>{if(!e.isTrusted)return;for(const v of [...e.composedPath(),...document.elementsFromPoint(e.clientX,e.clientY)])
if(held.has(v)){held.delete(v);setTimeout(()=>{if(v.paused&&!v.controls)play0.call(v).catch(()=>0)},60);break}},true);
}catch(e){}})();"#;

/// Empty when no page has to wait.
pub fn script(wait: bool, rules: &Rules) -> String {
    let said: serde_json::Map<String, serde_json::Value> =
        rules.iter().filter_map(|(origin, r)| r.get(KIND).map(|may| (origin.clone(), (*may).into()))).collect();
    if !wait && !said.values().any(|may| may == false) {
        return String::new();
    }
    JS.replace("__RULES__", &serde_json::Value::Object(said).to_string()).replace("__WAIT__", if wait { "true" } else { "false" })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(list: &[(&str, bool)]) -> Rules {
        let mut r = Rules::new();
        for (origin, may) in list {
            r.entry(origin.to_string()).or_default().insert(KIND.into(), *may);
        }
        r
    }

    #[test]
    fn no_script_when_nobody_waits() {
        assert!(script(false, &rules(&[])).is_empty());
        assert!(script(false, &rules(&[("https://a.test", true)])).is_empty());
    }

    #[test]
    fn a_site_can_say_no_while_the_rest_plays() {
        let js = script(false, &rules(&[("https://a.test", false)]));
        assert!(js.contains(r#"{"https://a.test":false}"#) && js.contains("!false"));
    }

    #[test]
    fn a_site_can_play_while_the_rest_waits() {
        let js = script(true, &rules(&[("https://a.test", true)]));
        assert!(js.contains(r#"{"https://a.test":true}"#) && js.contains("!true"));
    }
}
