//! Lumen's own passwords: one file, sealed by Windows for this person. Each use reads it and forgets it again.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use zeroize::Zeroize;

const FILE: &str = "passwords.lumen";
const OLD: &str = "passwords.webview2";
const KEEP_OLD: u64 = 30 * 24 * 60 * 60;
const MAGIC: &[u8] = b"LUMENPW1";
const SALT: &[u8] = b"Lumen passwords";

/// Never shows itself in a log, and leaves nothing in memory when it goes.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Secret(String);

impl Secret {
    pub fn new(s: impl Into<String>) -> Secret {
        Secret(s.into())
    }

    pub fn show(&self) -> &str {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("***")
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Login {
    pub id: u64,
    /// `https://example.com/`: scheme, host and port, nothing after.
    pub site: String,
    pub user: String,
    pub pass: Secret,
    #[serde(default)]
    pub changed: u64,
    #[serde(default)]
    pub used: u64,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Data {
    next: u64,
    logins: Vec<Login>,
    /// Sites never to ask about.
    never: Vec<String>,
}

#[derive(Debug, PartialEq)]
pub enum Seen {
    New,
    Same(u64),
    Changed(u64),
}

pub struct Store {
    path: PathBuf,
    data: Data,
}

#[derive(Debug, PartialEq)]
pub struct Sealed;

pub fn path() -> PathBuf {
    crate::store::data_dir().join(FILE)
}

pub fn open() -> Result<Store, Sealed> {
    open_at(&path())
}

/// A file Windows will not open is an error, never an empty store: the next save would write over it.
fn open_at(path: &Path) -> Result<Store, Sealed> {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Store { path: path.into(), data: Data::default() }),
        Err(_) => return Err(Sealed),
    };
    let data = bytes.strip_prefix(MAGIC).and_then(unseal).and_then(|mut plain| {
        let d = serde_json::from_slice(&plain).ok();
        plain.zeroize();
        d
    });
    Ok(Store { path: path.into(), data: data.ok_or(Sealed)? })
}

/// The first start with a store of our own: what WebView2 saved comes along. True: ours is safe, WebView2's may go.
/// Its file, still sealed, waits a month in case.
pub fn move_in(root: &Path, now: u64) -> bool {
    let old = path().with_file_name(OLD);
    if path().exists() {
        if std::fs::metadata(&old).and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e.as_secs() > KEEP_OLD)) {
            let _ = std::fs::remove_file(&old);
        }
        return false;
    }
    let Some(theirs) = crate::passwords::from_webview(root) else { return false };
    let Ok(mut store) = open() else { return false };
    let had = !theirs.logins.is_empty() || !theirs.never.is_empty();
    // Last used comes first in WebView2's list. Of two passwords for one name, that is the one that works.
    let list = theirs.logins.into_iter().map(|l| (l.site, l.user, l.pass));
    store.merge(list, now);
    theirs.never.iter().for_each(|s| store.set_never(s, true));
    store.save() && had && theirs.lost == 0 && std::fs::copy(root.join("Default").join("Login Data"), &old).is_ok()
}

impl Store {
    /// Written beside, read back, and only then put in place.
    pub fn save(&self) -> bool {
        let Ok(mut plain) = serde_json::to_vec(&self.data) else { return false };
        let sealed = seal(&plain);
        plain.zeroize();
        let Some(sealed) = sealed else { return false };
        let tmp = self.path.with_extension("tmp");
        std::fs::write(&tmp, [MAGIC, &sealed].concat()).is_ok()
            && open_at(&tmp).is_ok_and(|back| back.data.logins == self.data.logins)
            && std::fs::rename(&tmp, &self.path).is_ok()
    }

    pub fn all(&self) -> &[Login] {
        &self.data.logins
    }

    pub fn get(&self, id: u64) -> Option<&Login> {
        self.data.logins.iter().find(|l| l.id == id)
    }

    /// The page's own site first, then others of the same owner. Used last comes first.
    pub fn for_page(&self, url: &str) -> Vec<&Login> {
        let Some(page) = site(url) else { return Vec::new() };
        let mut hits: Vec<(u8, &Login)> = self.data.logins.iter().filter_map(|l| Some((fits(&l.site, &page)?, l))).collect();
        hits.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.used.max(b.1.changed).cmp(&a.1.used.max(a.1.changed))));
        hits.into_iter().map(|(_, l)| l).collect()
    }

    pub fn seen(&self, site: &str, user: &str, pass: &Secret) -> Seen {
        let theirs: Vec<&Login> = self.data.logins.iter().filter(|l| fits(&l.site, site).is_some()).collect();
        if let Some(l) = theirs.iter().find(|l| l.pass == *pass && (l.user == user || user.is_empty())) {
            return Seen::Same(l.id);
        }
        match theirs.iter().find(|l| l.site == site && l.user == user).or(theirs.iter().find(|l| l.user == user && !user.is_empty())) {
            Some(l) => Seen::Changed(l.id),
            None if user.is_empty() && theirs.len() == 1 => Seen::Changed(theirs[0].id),
            None => Seen::New,
        }
    }

    pub fn add(&mut self, site: &str, user: &str, pass: Secret, now: u64) -> u64 {
        self.data.next += 1;
        let id = self.data.next;
        self.data.logins.push(Login { id, site: site.into(), user: user.into(), pass, changed: now, used: 0 });
        self.data.never.retain(|s| s != site);
        id
    }

    pub fn set_pass(&mut self, id: u64, pass: Secret, now: u64) -> bool {
        let Some(l) = self.data.logins.iter_mut().find(|l| l.id == id) else { return false };
        l.pass = pass;
        l.changed = now;
        true
    }

    pub fn edit(&mut self, id: u64, site: &str, user: &str, pass: Secret, now: u64) -> bool {
        let Some(l) = self.data.logins.iter_mut().find(|l| l.id == id) else { return false };
        l.site = site.into();
        l.user = user.into();
        l.pass = pass;
        l.changed = now;
        true
    }

    pub fn used(&mut self, id: u64, now: u64) {
        if let Some(l) = self.data.logins.iter_mut().find(|l| l.id == id) {
            l.used = now;
        }
    }

    pub fn delete(&mut self, id: u64) {
        self.data.logins.retain(|l| l.id != id);
    }

    pub fn never(&self) -> &[String] {
        &self.data.never
    }

    pub fn is_never(&self, site: &str) -> bool {
        self.data.never.iter().any(|s| s == site)
    }

    pub fn set_never(&mut self, site: &str, on: bool) {
        self.data.never.retain(|s| s != site);
        if on {
            self.data.never.push(site.into());
            self.data.never.sort();
        }
    }

    /// Ones that are here already stay as they are. How many were new.
    pub fn merge(&mut self, list: impl IntoIterator<Item = (String, String, Secret)>, now: u64) -> usize {
        let mut new = 0;
        for (site, user, pass) in list {
            if !pass.is_empty() && !self.data.logins.iter().any(|l| l.site == site && l.user == user) {
                self.add(&site, &user, pass, now);
                new += 1;
            }
        }
        new
    }

    pub fn csv(&self) -> String {
        let cell = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
        let mut out = String::from("name,url,username,password\r\n");
        for l in &self.data.logins {
            let line = [host(&l.site), &l.site, &l.user, l.pass.show()].map(cell).join(",");
            out.push_str(&line);
            out.push_str("\r\n");
        }
        out
    }
}

/// `https://example.com/`. Not a web page, or a name not in ASCII: None.
pub fn site(url: &str) -> Option<String> {
    crate::passwords::site(url)
}

/// What a person types for a site: the address, or only its name.
pub fn typed_site(text: &str) -> Option<String> {
    let t = text.trim();
    site(&if t.contains("://") { t.into() } else { format!("https://{t}") }).filter(|s| !host(s).is_empty())
}

pub fn host(site: &str) -> &str {
    site.split("://").nth(1).unwrap_or(site).trim_end_matches('/')
}

/// How well a saved site fits a page: 0 the same, 1 the same owner. A password from https never goes to http.
fn fits(saved: &str, page: &str) -> Option<u8> {
    if saved == page {
        return Some(0);
    }
    if !page.starts_with("https://") {
        return None;
    }
    let (a, b) = (host(saved), host(page));
    if a == b {
        return Some(0);
    }
    let (a, b) = (owner(a)?, owner(b)?);
    (a == b).then_some(1)
}

pub fn same_owner(a: &str, b: &str) -> bool {
    a == b || matches!((owner(host(a)), owner(host(b))), (Some(a), Some(b)) if a == b)
}

/// What one owner has under the public suffix list: two names under github.io are two owners.
fn owner(host: &str) -> Option<String> {
    if host.contains(':') || host.starts_with('[') {
        return None;
    }
    Some(addr::parse_domain_name(host).ok()?.root()?.to_ascii_lowercase())
}

const LOWER: &[u8] = b"abcdefghijkmnpqrstuvwxyz";
const UPPER: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ";
const DIGIT: &[u8] = b"23456789";

/// Eighteen letters and digits in three groups, about 100 bits, and nothing that looks like something else.
pub fn strong() -> Option<Secret> {
    let all = [LOWER, UPPER, DIGIT].concat();
    loop {
        let mut raw = [0u8; 64];
        random(&mut raw)?;
        let top = 256 - 256 % all.len();
        let picked: Vec<u8> = raw.iter().filter(|b| (**b as usize) < top).map(|b| all[*b as usize % all.len()]).take(18).collect();
        let has = |set: &[u8]| picked.iter().any(|c| set.contains(c));
        if picked.len() == 18 && has(LOWER) && has(UPPER) && has(DIGIT) {
            let groups: Vec<&str> = picked.chunks(6).filter_map(|c| std::str::from_utf8(c).ok()).collect();
            return Some(Secret(groups.join("-")));
        }
    }
}

fn random(into: &mut [u8]) -> Option<()> {
    use windows::Win32::Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom};
    unsafe { BCryptGenRandom(None, into, BCRYPT_USE_SYSTEM_PREFERRED_RNG).ok().ok() }
}

fn seal(plain: &[u8]) -> Option<Vec<u8>> {
    dpapi(plain, true)
}

fn unseal(sealed: &[u8]) -> Option<Vec<u8>> {
    dpapi(sealed, false)
}

fn dpapi(from: &[u8], lock: bool) -> Option<Vec<u8>> {
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData};
    use windows::core::PCWSTR;
    let blob = |b: &[u8]| CRYPT_INTEGER_BLOB { cbData: b.len() as u32, pbData: b.as_ptr() as *mut u8 };
    let (from, salt, mut to) = (blob(from), blob(SALT), CRYPT_INTEGER_BLOB::default());
    unsafe {
        if lock {
            CryptProtectData(&from, PCWSTR::null(), Some(&salt), None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut to).ok()?;
        } else {
            CryptUnprotectData(&from, None, Some(&salt), None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut to).ok()?;
        }
        let out = std::slice::from_raw_parts_mut(to.pbData, to.cbData as usize);
        let copy = out.to_vec();
        out.zeroize();
        LocalFree(Some(HLOCAL(to.pbData as *mut _)));
        Some(copy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(p: &str) -> Secret {
        Secret::new(p)
    }

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("lumen-logins-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d.join(FILE)
    }

    #[test]
    fn a_store_comes_back_and_its_file_says_nothing() {
        let p = temp("round");
        let mut st = open_at(&p).unwrap();
        let id = st.add("https://a.example/", "ann@mail.example", s("hunter-two"), 5);
        st.set_never("https://b.example/", true);
        assert!(st.save());
        let raw = std::fs::read(&p).unwrap();
        for word in ["hunter", "ann@", "a.example", "b.example"] {
            assert!(!raw.windows(word.len()).any(|w| w == word.as_bytes()), "{word}");
        }
        let back = open_at(&p).unwrap();
        assert_eq!(back.get(id).unwrap().pass.show(), "hunter-two");
        assert!(back.is_never("https://b.example/") && !back.is_never("https://a.example/"));
        assert_eq!(std::fs::read_dir(p.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn a_file_windows_will_not_open_is_never_taken_for_an_empty_one() {
        let p = temp("broken");
        let mut st = open_at(&p).unwrap();
        st.add("https://a.example/", "u", s("p"), 0);
        assert!(st.save());
        let mut raw = std::fs::read(&p).unwrap();
        let at = raw.len() - 9;
        raw[at] ^= 1;
        std::fs::write(&p, &raw).unwrap();
        assert!(open_at(&p).is_err());
        std::fs::write(&p, b"something else").unwrap();
        assert!(open_at(&p).is_err());
        std::fs::write(&p, b"").unwrap();
        assert!(open_at(&p).is_err());
    }

    #[test]
    fn who_a_page_may_have() {
        let yes = [
            ("https://a.example.com/", "https://a.example.com/", 0),
            ("http://a.example.com/", "https://a.example.com/", 0),
            ("https://login.example.com/", "https://www.example.com/", 1),
            ("https://example.co.uk/", "https://my.example.co.uk/", 1),
            ("http://localhost:8080/", "http://localhost:8080/", 0),
        ];
        for (saved, page, how) in yes {
            assert_eq!(fits(saved, page), Some(how), "{saved} {page}");
        }
        let no = [
            ("https://a.example.com/", "http://a.example.com/"),
            ("https://a.co.uk/", "https://b.co.uk/"),
            ("https://ann.github.io/", "https://bob.github.io/"),
            ("https://example.com/", "https://example.com.evil.net/"),
            ("https://example.com/", "https://badexample.com/"),
            ("https://example.com/", "https://example.com:8443/"),
            ("http://localhost:8080/", "http://localhost:9090/"),
            ("https://10.0.0.1/", "https://10.0.0.2/"),
        ];
        for (saved, page) in no {
            assert_eq!(fits(saved, page), None, "{saved} {page}");
        }
    }

    #[test]
    fn the_pages_own_come_first_and_the_last_used_on_top() {
        let mut st = open_at(&temp("order")).unwrap();
        let other = st.add("https://www.example.com/", "o", s("1"), 9);
        let old = st.add("https://login.example.com/", "a", s("2"), 1);
        let new = st.add("https://login.example.com/", "b", s("3"), 2);
        let ids = |st: &Store| st.for_page("https://login.example.com/x?y").iter().map(|l| l.id).collect::<Vec<_>>();
        assert_eq!(ids(&st), [new, old, other]);
        st.used(old, 7);
        assert_eq!(ids(&st), [old, new, other]);
        assert!(st.for_page("file:///c:/x.html").is_empty());
    }

    #[test]
    fn what_was_typed_is_new_the_same_or_changed() {
        let mut st = open_at(&temp("seen")).unwrap();
        let a = "https://a.example/";
        assert_eq!(st.seen(a, "ann", &s("x")), Seen::New);
        let id = st.add(a, "ann", s("x"), 0);
        assert_eq!(st.seen(a, "ann", &s("x")), Seen::Same(id));
        assert_eq!(st.seen(a, "ann", &s("y")), Seen::Changed(id));
        assert_eq!(st.seen(a, "bob", &s("y")), Seen::New);
        assert_eq!(st.seen(a, "", &s("x")), Seen::Same(id));
        assert_eq!(st.seen(a, "", &s("y")), Seen::Changed(id));
        assert_eq!(st.seen("https://b.example/", "ann", &s("x")), Seen::New);
    }

    #[test]
    fn bringing_some_in_never_changes_what_is_here() {
        let mut st = open_at(&temp("merge")).unwrap();
        st.add("https://a.example/", "ann", s("mine"), 0);
        let of = |u: &str, p: &str| ("https://a.example/".to_string(), u.to_string(), s(p));
        assert_eq!(st.merge([of("ann", "theirs"), of("bob", "b"), of("bob", "again"), of("eve", "")], 1), 1);
        assert_eq!(st.all().iter().map(|l| l.pass.show()).collect::<Vec<_>>(), ["mine", "b"]);
    }

    #[test]
    fn a_strong_password_is_strong_and_new() {
        let mut seen = std::collections::HashSet::new();
        for _ in 0..200 {
            let p = strong().unwrap();
            let t = p.show();
            assert_eq!((t.len(), t.matches('-').count()), (20, 2), "{t}");
            assert!(t.chars().any(|c| c.is_ascii_uppercase()) && t.chars().any(|c| c.is_ascii_lowercase()) && t.chars().any(|c| c.is_ascii_digit()));
            assert!(!t.contains(['0', 'O', 'l', '1', 'I', 'o']), "{t}");
            assert!(seen.insert(t.to_string()));
        }
    }

    #[test]
    fn the_file_for_others_can_be_read_back() {
        let mut st = open_at(&temp("csv")).unwrap();
        st.add("https://a.example/", "ann", s("p,\"q\"\nr"), 0);
        let f = std::env::temp_dir().join(format!("lumen-logins-{}.csv", std::process::id()));
        std::fs::write(&f, st.csv()).unwrap();
        let back = crate::passwords::from_file(&f).unwrap();
        let _ = std::fs::remove_file(&f);
        assert_eq!((back[0].site.as_str(), back[0].user.as_str(), back[0].pass.show()), ("https://a.example/", "ann", "p,\"q\"\nr"));
    }

    #[test]
    fn a_secret_does_not_show_in_a_log() {
        let l = Login { id: 1, site: "https://a.example/".into(), user: "ann".into(), pass: s("hunter"), changed: 0, used: 0 };
        assert!(!format!("{l:?}").contains("hunter"));
    }
}
