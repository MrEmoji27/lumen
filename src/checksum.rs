//! A download against the checksum its page shows: what the page says, what the file is, and whether they agree.

use std::fs;
use std::io::Read;
use std::path::Path;

use serde_json::{Value, json};
use sha2::{Digest, Sha256, Sha512};

/// The page is asked while the download starts: later it may be gone. `own` is true only when the page ties the sum to this file
/// (its row, its line, its own checksum file). A sum that is merely somewhere on the page can say yes, never no.
/// The page fetches its own checksum files, so its cookies, its DNS and its private tab apply.
const FIND: &str = r#"(async(u,saved)=>{
const HEX=/(?<![0-9a-z])(?:[0-9a-f]{128}|[0-9a-f]{64})(?![0-9a-z])/gi;
const FILE=/\.(exe|msi|msix|appx|zip|7z|rar|iso|img|bin|dmg|pkg|deb|rpm|appimage|apk|jar|tar|t?gz|t?xz|t?bz2|zst|whl|run|vsix)$/i;
const last=h=>{try{return decodeURIComponent(new URL(h,location.href).pathname.split('/').pop())}catch{return''}};
const names=[...new Set([last(u),saved.replace(/ \(\d+\)(?=(\.\w+)*$)/,'')].map(n=>n.toLowerCase()).filter(n=>n.length>3&&n.includes('.')))];
const esc=s=>s.replace(/[.*+?^${}()|[\]\\]/g,'\\$&');
const RX=names.map(n=>new RegExp('(?<![\\w.+-])'+esc(n)+'(?![\\w+-]|\\.\\w)','i'));
const says=t=>RX.some(r=>r.test(t));
const got=new Map(),keep=(h,own)=>{h=h.toLowerCase();if(got.size<300||got.has(h)||own)got.set(h,got.get(h)||own)};
const marks=[];
const walk=document.createTreeWalker(document.body||document,NodeFilter.SHOW_TEXT);
for(let n;marks.length<300&&(n=walk.nextNode());){
  if(n.data.length<64||!n.parentElement||/^(SCRIPT|STYLE|NOSCRIPT|TEMPLATE)$/.test(n.parentElement.nodeName))continue;
  for(const m of n.data.matchAll(HEX)){
    const a=n.data.lastIndexOf('\n',m.index)+1,z=n.data.indexOf('\n',m.index);
    marks.push([n.parentElement,m[0].toLowerCase(),says(n.data.slice(a,z<0?undefined:z))]);
  }
}
for(const k of['value','title','data-clipboard-text','data-copy','data-sha256','data-checksum'])
  for(const e of document.querySelectorAll('['+k+']'))
    for(const m of(e.getAttribute(k)||'').slice(0,2000).matchAll(HEX))if(marks.length<300)marks.push([e,m[0].toLowerCase(),false]);
const tied=(e,h)=>{
  for(let p=e,i=0;p&&i<7&&p!==document.body&&p.nodeName!=='MAIN';p=p.parentElement,i++){
    if(marks.some(m=>m[1]!==h&&m[1].length===h.length&&p.contains(m[0])))return false;
    let own=p.nodeName==='A'&&p.href===u;
    for(const a of p.querySelectorAll('a[href]')){
      const f=last(a.href).toLowerCase();
      if(a.href===u||names.includes(f))own=true;else if(FILE.test(f))return false;
    }
    if(own||says(p.textContent))return true;
  }
  return false;
};
for(const[e,h,line]of marks)keep(h,line||tied(e,h));
if(![...got.values()].includes(true)){
  const EXT=/\.sha(256|512)(sums?)?(\.txt)?$/i,LIST=/(^|[._-])(sha(256|512)(sums?)?|checksums?)(\.txt)?$/i,dir=s=>s.slice(0,s.lastIndexOf('/')+1);
  const links=[];
  for(const a of document.links){
    if(a.origin!==location.origin||links.length>50)continue;
    const l=a.href.split('#')[0],f=last(l);
    const rank=EXT.test(f)&&names.includes(f.replace(EXT,'').toLowerCase())?0:LIST.test(f)?(dir(l)===dir(u)?1:2):9;
    if(rank<9&&!links.some(x=>x[1]===l))links.push([rank,l]);
  }
  for(const[rank,l]of links.sort((a,b)=>a[0]-b[0]).slice(0,3)){
    try{
      const r=await fetch(l,{signal:AbortSignal.timeout(8000)});
      if(!r.ok||+r.headers.get('content-length')>2e6)continue;
      const t=(await r.text()).slice(0,2e6),all=new Set((t.match(HEX)||[]).map(h=>h.toLowerCase()));
      if(rank===0&&all.size===1){keep([...all][0],true);break}
      let hit=false;
      for(const s of t.split('\n'))if(says(s))for(const h of s.match(HEX)||[]){keep(h,true);hit=true}
      if(hit)break;
    }catch{}
  }
}
return[...got];
})"#;

const MOST: usize = 400;

#[derive(Clone, Debug, PartialEq)]
pub struct Sum {
    pub hex: String,
    pub own: bool,
}

/// What is known of a finished file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Check {
    Busy,
    Same,
    Other,
}

pub fn ask(url: &str, name: &str) -> String {
    format!("{FIND}({},{})", json!(url), json!(name))
}

/// The answer comes from the page, so nothing in it is taken on trust.
pub fn read(v: &Value) -> Vec<Sum> {
    let rows = v.as_array().map(Vec::as_slice).unwrap_or_default();
    rows.iter()
        .take(MOST)
        .filter_map(|r| {
            let hex = r[0].as_str()?;
            let good = matches!(hex.len(), 64 | 128) && hex.bytes().all(|b| b.is_ascii_hexdigit());
            good.then(|| Sum { hex: hex.to_ascii_lowercase(), own: r[1].as_bool() == Some(true) })
        })
        .collect()
}

/// None: the page says nothing about this file.
pub fn judge(file: &[String], sums: &[Sum]) -> Option<Check> {
    if sums.iter().any(|s| file.contains(&s.hex)) {
        return Some(Check::Same);
    }
    sums.iter().any(|s| s.own && file.iter().any(|f| f.len() == s.hex.len())).then_some(Check::Other)
}

/// The file's own sums, only of the kinds the page has. Reads all of it: never on the UI thread.
pub fn of_file(path: &Path, sums: &[Sum]) -> Option<Vec<String>> {
    let want = |n: usize| sums.iter().any(|s| s.hex.len() == n);
    let (mut a, mut b) = (want(64).then(Sha256::new), want(128).then(Sha512::new));
    let mut f = fs::File::open(path).ok()?;
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        if let Some(h) = &mut a {
            h.update(&buf[..n]);
        }
        if let Some(h) = &mut b {
            h.update(&buf[..n]);
        }
    }
    Some([a.map(|h| hex(&h.finalize())), b.map(|h| hex(&h.finalize()))].into_iter().flatten().collect())
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn sum(hex: &str, own: bool) -> Sum {
        Sum { hex: hex.into(), own }
    }

    #[test]
    fn only_a_sum_tied_to_the_file_can_say_no() {
        let file = vec![ABC.to_string()];
        let other = "0".repeat(64);
        assert_eq!(judge(&file, &[]), None);
        assert_eq!(judge(&file, &[sum(&other, false)]), None);
        assert_eq!(judge(&file, &[sum(&other, true)]), Some(Check::Other));
        assert_eq!(judge(&file, &[sum(&other, false), sum(ABC, false)]), Some(Check::Same));
        assert_eq!(judge(&file, &[sum(&other, true), sum(ABC, false)]), Some(Check::Same));
        assert_eq!(judge(&file, &[sum(&"0".repeat(128), true)]), None);
    }

    #[test]
    fn a_page_can_answer_anything() {
        let long = "f".repeat(65);
        let v = json!([[ABC.to_uppercase(), true], ["xyz", true], [long, true], [ABC, "yes"], 7, [null, true]]);
        assert_eq!(read(&v), vec![sum(ABC, true), sum(ABC, false)]);
        assert!(read(&json!("no")).is_empty() && read(&Value::Null).is_empty());
        assert_eq!(read(&json!(vec![json!([ABC, true]); 5000])).len(), MOST);
    }

    #[test]
    fn a_file_gives_the_kinds_asked_for() {
        let p = std::env::temp_dir().join(format!("lumen-sum-{}", std::process::id()));
        fs::write(&p, b"abc").unwrap();
        assert_eq!(of_file(&p, &[sum(&"0".repeat(64), true)]).unwrap(), vec![ABC.to_string()]);
        let both = of_file(&p, &[sum(ABC, true), sum(&"0".repeat(128), false)]).unwrap();
        assert!(both[0] == ABC && both[1].starts_with("ddaf35a193617aba"));
        fs::remove_file(&p).unwrap();
        assert!(of_file(&p, &[sum(ABC, true)]).is_none());
    }

    #[test]
    fn the_address_goes_in_as_data() {
        assert!(ask("https://a.example/\"),alert(1)//", "x\\").ends_with(r#"("https://a.example/\"),alert(1)//","x\\")"#));
    }
}
