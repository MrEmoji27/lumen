//! A heavy page is loaded again, and the person lands where they were: at the same thing if it is still there, else at the same height.

use serde_json::Value;

/// What scrolls: often not the page but a box in the middle of it.
const SCROLLER: &str = "const sc=()=>{for(let e=document.elementFromPoint(innerWidth/2,innerHeight/2);e;e=e.parentElement)if(e.scrollHeight>e.clientHeight+50&&/auto|scroll/.test(getComputedStyle(e).overflowY)&&e!==document.body)return e;return document.scrollingElement||document.documentElement}";

/// Text nobody sent, the height, and the links on screen: the one that is on the page only once finds the place again.
pub fn ask() -> String {
    format!(
        "(()=>{{{SCROLLER};const seen=e=>e.getClientRects().length>0;\
const typed=[...document.querySelectorAll('textarea,input:not([type]),input[type=text],input[type=email],input[type=tel],input[type=url]')].some(e=>seen(e)&&e.value.trim()&&e.value!==e.defaultValue&&e.getAttribute('role')!=='combobox')||\
[...document.querySelectorAll('[contenteditable=\"\"],[contenteditable=true]')].some(e=>seen(e)&&e.innerText.trim());\
const n={{}};for(const a of document.links)n[a.href]=(n[a.href]||0)+1;\
const links=[...document.links].filter(a=>n[a.href]===1&&a.href.split('#')[0]!==location.href.split('#')[0]).map(a=>[a.href,a.getBoundingClientRect()]).filter(([,r])=>r.height>0&&r.top>=0&&r.top<innerHeight).slice(0,8).map(([h,r])=>[h,r.top]);\
return{{y:sc().scrollTop,typed,links}}}})()"
    )
}

pub fn typed(place: &Value) -> bool {
    place["typed"].as_bool().unwrap_or(false)
}

/// An endless page grows as it is scrolled, so it is walked down for up to eight seconds. The first touch of the person ends it.
pub fn back(place: &Value) -> String {
    format!(
        "(p=>{{if(!(p.y>0))return;{SCROLLER};const end=Date.now()+8000;let off=false,calm=0;\
for(const e of['wheel','touchstart','keydown','pointerdown'])addEventListener(e,()=>off=true,{{once:true,passive:true,capture:true}});\
const step=()=>{{if(off||Date.now()>end||calm>4)return;const s=sc();\
for(const[h,top]of p.links){{const a=[...document.links].find(a=>a.href===h&&a.getClientRects().length);if(a){{const d=a.getBoundingClientRect().top-top;s.scrollTo({{top:s.scrollTop+d,behavior:'instant'}});calm=Math.abs(d)<2?calm+1:0;return setTimeout(step,200)}}}}\
const max=s.scrollHeight-s.clientHeight;s.scrollTo({{top:Math.min(p.y,max),behavior:'instant'}});if(max>=p.y)calm+=p.links.length?.3:1;setTimeout(step,250)}};step()}})({place})"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_place_goes_back_in_as_data() {
        let p = json!({"y": 1200, "typed": false, "links": [["https://a.example/\"));alert(1)//", 40]]});
        assert!(back(&p).ends_with(&format!("({p})")));
        assert!(!typed(&p) && typed(&json!({"typed": true})) && !typed(&Value::Null));
    }
}
