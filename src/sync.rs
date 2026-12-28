//! Sync without a server: every PC writes one sealed file of its own into a folder the person shares, and reads the others.
//! The newest change to a thing wins. No two PCs ever write the same file.

use std::{
    collections::{BTreeMap, BTreeSet},
    io::{Read as _, Write as _},
    path::{Path, PathBuf},
    time::SystemTime,
};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use zeroize::Zeroize;

use crate::{
    bundle::{self, Changes, Items, kind},
    crypt,
    logins::Secret,
};

const STATE: &str = "sync.lumen";
const MAGIC: &[u8; 8] = b"LUMENSY1";
const SALT: usize = 16;
const HEAD: usize = 8 + SALT;
const MAX_FILE: u64 = 64 << 20;
const MAX_FILES: usize = 32;
pub const SHORTEST: usize = 12;
/// How long "this is gone" is remembered. A PC that was away longer may bring a thing back.
const KEEP_GONE: u64 = 180 * 24 * 60 * 60 * 1000;
/// In `Known::1`: the thing is gone.
const GONE: u64 = 0;
/// Another PC has it and this one cannot take it.
const NOT_HERE: u64 = 1;

/// When it changed last (ms, by the clock of the PC that changed it), what it is here, and what it was said to be.
/// The last two differ when this PC made something else of it. Of two changes in the same millisecond the greater one wins, on every PC.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct Known(u64, u64, u64);

impl Known {
    fn new(t: u64, h: u64) -> Known {
        Known(t, h, h)
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct State {
    pub dir: PathBuf,
    id: String,
    salt: [u8; SALT],
    pub phrase: Secret,
    /// One key for each salt in the folder. `None`: another passphrase.
    keys: BTreeMap<String, Option<[u8; 32]>>,
    pub settings: bool,
    pub passwords: bool,
    known: BTreeMap<String, Known>,
    wrote: u64,
    #[serde(skip)]
    seen: Vec<(PathBuf, u64, Option<SystemTime>)>,
}

impl Drop for State {
    fn drop(&mut self) {
        self.keys.values_mut().flatten().for_each(|k| k.zeroize());
    }
}

#[derive(Serialize, Deserialize)]
pub struct Body {
    pc: String,
    at: u64,
    items: BTreeMap<String, (u64, Option<Value>)>,
}

impl Drop for Body {
    fn drop(&mut self) {
        bundle::wipe(self.items.iter_mut().filter_map(|(k, (_, v))| Some((k, v.as_mut()?))));
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Trouble {
    NoFolder,
    CannotWrite,
    WrongPhrase,
    NoRandom,
}

/// So much went away at once that it looks like an accident: nobody else is told before the person says so.
#[derive(Clone, Debug, PartialEq)]
pub struct Held {
    pub kind: String,
    pub gone: usize,
    pub of: usize,
}

#[derive(Default)]
pub struct News(BTreeMap<String, (u64, Option<Value>)>);

pub struct Back {
    pub state: State,
    /// What was here when the round began.
    pub items: Items,
    pub news: News,
    pub held: Option<Held>,
    pub others: Vec<(String, u64)>,
    /// Files in the folder that this passphrase does not open.
    pub shut: usize,
    pub trouble: Option<Trouble>,
}

fn wants(k: &str, settings: bool, passwords: bool) -> bool {
    match kind(k) {
        "mark" | "fold" | "hide" | "every" | "space" | "pin" => true,
        "set" | "site" | "tile" | "tiles" => settings,
        "pass" | "nopass" => passwords,
        _ => false,
    }
}

impl std::fmt::Debug for State {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("sync")
    }
}

impl std::fmt::Debug for Back {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("synced")
    }
}

fn hash(v: &Value) -> u64 {
    let h = Sha256::digest(v.to_string().as_bytes());
    u64::from_le_bytes(h[..8].try_into().unwrap_or_default()).max(NOT_HERE + 1)
}

fn hash_of(items: &Items, k: &str) -> u64 {
    items.list.get(k).map_or(GONE, hash)
}

/// When a thing was made, for the first meeting of two PCs: the bookmark or the password that is newer wins.
fn born(k: &str, v: &Value) -> Option<u64> {
    let at = match kind(k) {
        "mark" => v["added"].as_u64()?,
        "pass" => v["changed"].as_u64()?,
        _ => return None,
    };
    Some(at.saturating_mul(1000))
}

impl State {
    fn new(dir: &Path, phrase: Secret, salt: [u8; SALT], key: [u8; 32]) -> Option<State> {
        let mut id = [0u8; 4];
        crypt::random(&mut id)?;
        let (id, keys) = (hex(&id), BTreeMap::from([(hex(&salt), Some(key))]));
        Some(State { dir: dir.into(), id, salt, phrase, keys, settings: true, passwords: false, known: BTreeMap::new(), wrote: 0, seen: Vec::new() })
    }

    pub fn to(&self) -> bundle::To {
        bundle::To::Sync { settings: self.settings, passwords: self.passwords }
    }

    pub fn file(&self) -> PathBuf {
        self.dir.join(format!("lumen-{}.sync", self.id))
    }

    /// A part switched off is forgotten, not gone.
    pub fn parts(&mut self, settings: bool, passwords: bool) {
        (self.settings, self.passwords) = (settings, passwords);
        self.known.retain(|k, _| wants(k, settings, passwords));
        self.seen.clear();
    }

    /// The first round, for all or for a part just switched on. Who starts the folder is right about the settings;
    /// who joins later takes them, and loses nothing else.
    fn meet(&mut self, items: &Items, theirs: &[Body], now: u64) {
        let old: BTreeSet<String> = self.known.keys().map(|k| kind(k).to_string()).collect();
        for (k, v) in &items.list {
            if old.contains(kind(k)) || !wants(k, self.settings, self.passwords) {
                continue;
            }
            let there = theirs.iter().filter_map(|b| b.items.get(k)).map(|(t, v)| (*t, v.is_some())).max();
            let t = match there {
                Some((t, false)) => t + 1,
                Some(_) => born(k, v).unwrap_or(1),
                None => born(k, v).unwrap_or(now),
            };
            self.known.insert(k.clone(), Known::new(t, hash(v)));
        }
    }

    /// What changed on this PC since the last round.
    fn mine(&mut self, items: &Items, now: u64, sure: bool) -> Option<Held> {
        let (settings, passwords) = (self.settings, self.passwords);
        for (k, v) in items.list.iter().filter(|(k, _)| wants(k, settings, passwords)) {
            let h = hash(v);
            match self.known.get_mut(k) {
                Some(old) if old.1 != h => *old = Known::new(now.max(old.0 + 1), h),
                Some(_) => {}
                None => drop(self.known.insert(k.clone(), Known::new(now, h))),
            }
        }
        let mut gone: BTreeMap<String, (Vec<String>, usize)> = BTreeMap::new();
        for (k, Known(_, h, _)) in self.known.iter().filter(|(k, _)| items.kinds.contains(kind(k))) {
            if *h > NOT_HERE {
                let of = gone.entry(kind(k).to_string()).or_default();
                of.1 += 1;
                if !items.list.contains_key(k) {
                    of.0.push(k.clone());
                }
            }
        }
        let mut held = None;
        for (kind, (keys, of)) in gone {
            if !sure && keys.len() >= 5 && keys.len() * 2 > of {
                held = held.or(Some(Held { kind, gone: keys.len(), of }));
                continue;
            }
            for k in keys {
                if let Some(old) = self.known.get_mut(&k) {
                    *old = Known::new(now.max(old.0 + 1), GONE);
                }
            }
        }
        self.known.retain(|_, Known(t, h, _)| *h != GONE || now.saturating_sub(*t) < KEEP_GONE);
        held
    }

    /// "Bring them back": as if this PC never had what is missing.
    pub fn bring_back(&mut self, items: &Items) {
        self.known.retain(|k, Known(_, h, _)| *h <= NOT_HERE || !items.kinds.contains(kind(k)) || items.list.contains_key(k));
        self.seen.clear();
    }

    fn news(&mut self, items: &Items, theirs: &mut [Body]) -> News {
        let mut best: BTreeMap<String, (u64, Option<Value>)> = BTreeMap::new();
        for b in theirs {
            for (k, (t, v)) in std::mem::take(&mut b.items) {
                if !wants(&k, self.settings, self.passwords) || !items.kinds.contains(kind(&k)) {
                    continue;
                }
                let rank = |t: u64, v: &Option<Value>| (t, v.as_ref().map_or(GONE, hash));
                if best.get(&k).is_none_or(|(t2, v2)| rank(t, &v) > rank(*t2, v2)) {
                    best.insert(k, (t, v));
                }
            }
        }
        best.retain(|k, (t, v)| {
            let (here, there) = (hash_of(items, k), v.as_ref().map_or(GONE, hash));
            if self.known.get(k).is_some_and(|Known(at, _, said)| (*at, *said) >= (*t, there)) {
                return false;
            }
            if here == there {
                self.known.insert(k.clone(), Known::new(*t, here));
            }
            here != there
        });
        News(best)
    }

    /// What this PC made of the news. A thing that came out different here is still the same thing, or two PCs would correct each other for ever.
    pub fn took(&mut self, news: News, before: &Items, after: &Items) {
        for k in before.list.keys().chain(after.list.keys()) {
            if hash_of(before, k) != hash_of(after, k)
                && !news.0.contains_key(k)
                && let Some(known) = self.known.get_mut(k).filter(|known| known.1 == hash_of(before, k))
            {
                known.1 = hash_of(after, k);
            }
        }
        for (k, (t, v)) in &news.0 {
            let h = match hash_of(after, k) {
                GONE if v.is_some() => NOT_HERE,
                h => h,
            };
            self.known.insert(k.clone(), Known(*t, h, v.as_ref().map_or(GONE, hash)));
        }
    }

    fn body(&self, items: &Items, at: u64) -> Body {
        let one = |(k, Known(t, h, _)): (&String, &Known)| match (*h, items.list.get(k)) {
            (NOT_HERE, _) => None,
            (GONE, _) => Some((k.clone(), (*t, None))),
            (_, v) => Some((k.clone(), (*t, Some(v?.clone())))),
        };
        Body { pc: std::env::var("COMPUTERNAME").unwrap_or_else(|_| "PC".into()), at, items: self.known.iter().filter_map(one).collect() }
    }

    fn key_for(&mut self, salt: &[u8]) -> Option<[u8; 32]> {
        if let Some(k) = self.keys.get(&hex(salt)) {
            return *k;
        }
        // Two PCs may both have started the folder before it was shared. The same phrase opens both.
        Some(key(&self.phrase, salt))
    }

    fn read_all(&mut self) -> Option<(Vec<Body>, usize, bool)> {
        let files = files(&self.dir)?;
        let same = files == self.seen;
        let (mut out, mut shut) = (Vec::new(), 0);
        let mine = self.file();
        for (path, len, _) in files.iter().filter(|f| f.0 != mine) {
            if *len > MAX_FILE {
                continue;
            }
            // Half here, or held by the program that syncs the folder: the next round reads it.
            let Ok(raw) = std::fs::read(path) else {
                self.seen.clear();
                return Some((out, shut, false));
            };
            let Some(salt) = raw.strip_prefix(MAGIC).and_then(|r| r.get(..SALT)) else { continue };
            let k = self.key_for(salt);
            match k.and_then(|k| open(&k, &raw)) {
                Some(b) => {
                    self.keys.insert(hex(salt), k);
                    out.push(b);
                }
                None => {
                    shut += 1;
                    self.keys.entry(hex(salt)).or_insert(None);
                }
            }
        }
        self.seen = files;
        Some((out, shut, same))
    }

    fn write(&mut self, items: &Items, now: u64) -> Option<Trouble> {
        let body = self.body(items, now);
        let mark = {
            let mut h = Sha256::new();
            for (k, (t, _)) in &body.items {
                h.update(k.as_bytes());
                h.update(t.to_le_bytes());
                h.update(self.known.get(k).map_or(0, |n| n.1).to_le_bytes());
            }
            u64::from_le_bytes(h.finalize()[..8].try_into().unwrap_or_default())
        };
        let to = self.file();
        if mark == self.wrote && to.exists() {
            return None;
        }
        let Some(sealed) = self.keys.get(&hex(&self.salt)).copied().flatten().and_then(|k| seal(&k, &self.salt, &body)) else { return Some(Trouble::NoRandom) };
        let tmp = self.dir.join(format!(".lumen-{}.tmp", self.id));
        if std::fs::write(&tmp, sealed).is_err() || std::fs::rename(&tmp, &to).is_err() {
            let _ = std::fs::remove_file(&tmp);
            return Some(Trouble::CannotWrite);
        }
        self.wrote = mark;
        None
    }

    pub fn save(&self) -> bool {
        let Ok(mut plain) = serde_json::to_vec(self) else { return false };
        let sealed = crate::logins::seal(&plain);
        plain.zeroize();
        let to = crate::store::data_dir().join(STATE);
        let tmp = to.with_extension("tmp");
        sealed.is_some_and(|s| std::fs::write(&tmp, s).is_ok()) && std::fs::rename(&tmp, &to).is_ok()
    }
}

impl News {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// What the person changed since the round began is newer than any news.
    pub fn but_not_touched(&mut self, began: &Items, now: &Items) {
        self.0.retain(|k, _| now.kinds.contains(kind(k)) && hash_of(began, k) == hash_of(now, k));
    }

    pub fn changes(&self) -> Changes {
        self.0.iter().map(|(k, (_, v))| (k.clone(), v.clone())).collect()
    }
}

impl Drop for News {
    fn drop(&mut self) {
        bundle::wipe(self.0.iter_mut().filter_map(|(k, (_, v))| Some((k, v.as_mut()?))));
    }
}

pub fn load() -> Option<State> {
    let mut plain = crate::logins::unseal(&std::fs::read(crate::store::data_dir().join(STATE)).ok()?)?;
    let s = serde_json::from_slice(&plain).ok();
    plain.zeroize();
    s
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

/// Argon2id, 64 MB, three passes: a guess costs whoever finds the file as much as it costs us.
fn key(phrase: &Secret, salt: &[u8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    let p = argon2::Params::new(64 * 1024, 3, 1, Some(32)).unwrap_or_default();
    let _ = argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, p).hash_password_into(phrase.show().trim().as_bytes(), salt, &mut out);
    out
}

fn seal(k: &[u8; 32], salt: &[u8; SALT], body: &Body) -> Option<Vec<u8>> {
    let mut nonce = [0u8; crypt::NONCE];
    crypt::random(&mut nonce)?;
    let mut plain = serde_json::to_vec(body).ok()?;
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    let packed = gz.write_all(&plain).ok().and_then(|_| gz.finish().ok());
    plain.zeroize();
    let head = [&MAGIC[..], salt].concat();
    let sealed = crypt::seal(k, &nonce, &head, &packed?)?;
    Some([head, nonce.to_vec(), sealed].concat())
}

fn open(k: &[u8; 32], raw: &[u8]) -> Option<Body> {
    let (head, rest) = raw.split_at_checked(HEAD)?;
    let (nonce, sealed) = rest.split_at_checked(crypt::NONCE)?;
    let packed = crypt::open(k, nonce.try_into().ok()?, head, sealed)?;
    let mut plain = Vec::new();
    flate2::read::GzDecoder::new(&packed[..]).take(4 * MAX_FILE).read_to_end(&mut plain).ok()?;
    let body = serde_json::from_slice(&plain).ok();
    plain.zeroize();
    body
}

/// Every Lumen file in the folder. A copy the syncing program made of one is as good as the file.
fn files(dir: &Path) -> Option<Vec<(PathBuf, u64, Option<SystemTime>)>> {
    let ours = |n: &str| n.starts_with("lumen-") && n.ends_with(".sync");
    let mut out: Vec<_> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| ours(&e.file_name().to_string_lossy()))
        .filter_map(|e| e.metadata().ok().filter(|m| m.is_file()).map(|m| (e.path(), m.len(), m.modified().ok())))
        .take(MAX_FILES)
        .collect();
    out.sort();
    Some(out)
}

/// Is somebody in this folder already? Then their passphrase is wanted, not a new one.
pub fn in_use(dir: &Path) -> bool {
    files(dir).is_some_and(|f| !f.is_empty())
}

pub fn set_up(dir: &Path, phrase: Secret) -> Result<State, Trouble> {
    let files = files(dir).ok_or(Trouble::NoFolder)?;
    for (path, _, _) in &files {
        let Ok(raw) = std::fs::read(path) else { continue };
        let Some(salt) = raw.strip_prefix(MAGIC).and_then(|r| r.get(..SALT)) else { continue };
        let k = key(&phrase, salt);
        if open(&k, &raw).is_some() {
            return State::new(dir, phrase, salt.try_into().unwrap_or_default(), k).ok_or(Trouble::NoRandom);
        }
    }
    if !files.is_empty() {
        return Err(Trouble::WrongPhrase);
    }
    let mut salt = [0u8; SALT];
    crypt::random(&mut salt).ok_or(Trouble::NoRandom)?;
    let k = key(&phrase, &salt);
    State::new(dir, phrase, salt, k).ok_or(Trouble::NoRandom)
}

/// What the person said about things that went away: gone for good, or back please.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ask {
    pub sure: bool,
    pub back: bool,
}

/// Off the UI thread: the folder may be on a disk that sleeps, or in a cloud.
pub fn round(mut state: State, items: Items, ask: Ask, now: u64) -> Back {
    if ask.back {
        state.bring_back(&items);
    }
    let Some((mut theirs, shut, _)) = state.read_all() else {
        return Back { state, items, news: News::default(), held: None, others: Vec::new(), shut: 0, trouble: Some(Trouble::NoFolder) };
    };
    let others = {
        let mut list: Vec<(String, u64)> = theirs.iter().map(|b| (b.pc.clone(), b.at)).collect();
        list.sort_by_key(|(_, at)| std::cmp::Reverse(*at));
        list
    };
    state.meet(&items, &theirs, now);
    let held = state.mine(&items, now, ask.sure);
    let news = state.news(&items, &mut theirs);
    let trouble = state.write(&items, now);
    state.save();
    Back { state, items, news, held, others, shut, trouble }
}

/// Lumen closes: what changed here goes out, what is new there waits for the next start.
pub fn last(state: &mut State, items: &Items, now: u64) {
    if !state.known.is_empty() && state.dir.is_dir() {
        state.mine(items, now, false);
        state.write(items, now);
        state.save();
    }
}

pub fn is_on() -> bool {
    crate::store::data_dir().join(STATE).exists()
}

/// Stop: this PC's file goes from the folder, everything here stays.
pub fn leave(state: &State) {
    let _ = std::fs::remove_file(state.file());
    let _ = std::fs::remove_file(crate::store::data_dir().join(STATE));
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A PC without a Lumen: its things are the list itself.
    struct Pc {
        s: State,
        has: Items,
    }

    fn pc(dir: &Path) -> Pc {
        let mut s = State::new(dir, Secret::new("x"), [1; SALT], [2; 32]).unwrap();
        s.passwords = true;
        Pc { s, has: Items { list: BTreeMap::new(), kinds: ["mark", "fold", "hide", "every", "space", "pin", "set", "site", "tile", "tiles", "pass", "nopass"].into() } }
    }

    fn sync(p: &mut Pc, others: &[&Pc], now: u64) -> (usize, Option<Held>) {
        let mut theirs: Vec<Body> = others.iter().map(|o| o.s.body(&o.has, 0)).collect();
        p.s.meet(&p.has, &theirs, now);
        let held = p.s.mine(&p.has, now, false);
        let news = p.s.news(&p.has, &mut theirs);
        let (before, n) = (p.has.clone(), news.0.len());
        for (k, v) in news.changes() {
            match v {
                Some(v) => drop(p.has.list.insert(k, v)),
                None => drop(p.has.list.remove(&k)),
            }
        }
        let after = p.has.clone();
        p.s.took(news, &before, &after);
        (n, held)
    }

    fn set(p: &mut Pc, k: &str, v: Value) {
        p.has.list.insert(k.into(), v);
    }

    #[test]
    fn who_joins_loses_nothing_and_takes_the_settings() {
        let d = Path::new("x");
        let (mut a, mut b) = (pc(d), pc(d));
        set(&mut a, "set/theme", json!("light"));
        set(&mut a, "mark/https://a/", json!({"title": "A", "added": 5}));
        set(&mut a, "mark/https://old/", json!({"title": "Old", "added": 5}));
        set(&mut a, "pass/https://s/\nann", json!({"pass": "new", "changed": 90}));
        sync(&mut a, &[], 1_000_000);
        a.has.list.remove("mark/https://old/");
        sync(&mut a, &[], 1_000_500);
        set(&mut b, "set/theme", json!("dark"));
        set(&mut b, "mark/https://b/", json!({"title": "B", "added": 6}));
        set(&mut b, "mark/https://old/", json!({"title": "Old", "added": 5}));
        set(&mut b, "pass/https://s/\nann", json!({"pass": "old", "changed": 10}));
        sync(&mut b, &[&a], 2_000_000);
        assert_eq!(b.has.list["set/theme"], "light");
        assert_eq!(b.has.list["pass/https://s/\nann"]["pass"], "new");
        assert!(b.has.list.contains_key("mark/https://old/"), "joining deletes nothing");
        sync(&mut a, &[&b], 2_000_100);
        assert_eq!(a.has.list, b.has.list);
        assert_eq!(a.has.list.len(), 5);
    }

    #[test]
    fn the_newest_change_wins_and_gone_is_gone() {
        let d = Path::new("x");
        let (mut a, mut b) = (pc(d), pc(d));
        set(&mut a, "set/gap", json!(1));
        set(&mut a, "mark/https://a/", json!({"title": "A", "added": 1}));
        sync(&mut a, &[], 1000);
        sync(&mut b, &[&a], 2000);
        set(&mut a, "set/gap", json!(2));
        sync(&mut a, &[], 3000);
        set(&mut b, "set/gap", json!(3));
        b.has.list.remove("mark/https://a/");
        assert_eq!(sync(&mut b, &[&a], 4000).0, 0);
        sync(&mut a, &[&b], 5000);
        assert_eq!(a.has.list, BTreeMap::from([("set/gap".to_string(), json!(3))]));
        // Nothing moves any more, and nothing is written again.
        assert_eq!((sync(&mut a, &[&b], 6000).0, sync(&mut b, &[&a], 6000).0), (0, 0));
        assert_eq!(a.s.known, b.s.known);
    }

    #[test]
    fn a_clock_that_is_behind_does_not_lose_a_change() {
        let d = Path::new("x");
        let (mut a, mut b) = (pc(d), pc(d));
        set(&mut a, "set/gap", json!(1));
        sync(&mut a, &[], 9_000_000);
        sync(&mut b, &[&a], 5);
        set(&mut b, "set/gap", json!(7));
        sync(&mut b, &[&a], 6);
        sync(&mut a, &[&b], 9_000_001);
        assert_eq!(a.has.list["set/gap"], 7);
    }

    #[test]
    fn a_loss_is_held_until_the_person_says() {
        let d = Path::new("x");
        let (mut a, mut b) = (pc(d), pc(d));
        for n in 0..8 {
            set(&mut a, &format!("mark/https://{n}/"), json!({"title": n, "added": n}));
        }
        sync(&mut a, &[], 1000);
        sync(&mut b, &[&a], 2000);
        a.has.list.clear();
        assert_eq!(sync(&mut a, &[&b], 3000).1, Some(Held { kind: "mark".into(), gone: 8, of: 8 }));
        sync(&mut b, &[&a], 3500);
        assert_eq!(b.has.list.len(), 8, "the other PC keeps them meanwhile");
        let has = a.has.clone();
        a.s.bring_back(&has);
        assert_eq!(sync(&mut a, &[&b], 4000), (8, None));
        a.has.list.clear();
        a.s.mine(&a.has.clone(), 5000, true);
        sync(&mut b, &[&a], 6000);
        assert!(b.has.list.is_empty());
    }

    #[test]
    fn a_list_that_could_not_be_read_is_not_gone() {
        let d = Path::new("x");
        let mut a = pc(d);
        set(&mut a, "pass/https://s/\nann", json!({"pass": "p", "changed": 1}));
        sync(&mut a, &[], 1000);
        a.has.list.clear();
        a.has.kinds.remove("pass");
        assert_eq!(a.s.mine(&a.has.clone(), 2000, false), None);
        assert!(a.s.known.values().all(|k| k.1 > NOT_HERE));
        a.s.parts(true, false);
        assert!(a.s.known.is_empty(), "switched off: forgotten here, not gone there");
    }

    #[test]
    fn what_a_pc_cannot_take_does_not_go_back_and_forth() {
        let d = Path::new("x");
        let (mut a, mut b) = (pc(d), pc(d));
        set(&mut a, "set/new_thing", json!(1));
        set(&mut a, "set/gap", json!("odd"));
        sync(&mut a, &[], 1000);
        let mut theirs = [a.s.body(&a.has, 0)];
        let news = b.s.news(&b.has, &mut theirs);
        assert_eq!(news.0.len(), 2);
        let (before, mut after) = (b.has.clone(), b.has.clone());
        after.list.insert("set/gap".into(), json!("even"));
        b.has = after.clone();
        b.s.took(news, &before, &after);
        for t in 2..6 {
            sync(&mut a, &[&b], t * 1000);
            assert_eq!(sync(&mut b, &[&a], t * 1000).0, 0);
        }
        assert!(b.has.list["set/gap"] == "even", "it is not told again");
        assert!(!b.s.body(&b.has, 0).items.contains_key("set/new_thing"));
    }

    #[test]
    fn three_pcs_always_end_up_the_same() {
        let d = Path::new("x");
        let mut seed = 7u64;
        let mut dice = |n: u64| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) % n
        };
        for _ in 0..60 {
            let mut p = [pc(d), pc(d), pc(d)];
            let mut now = 1000;
            for _ in 0..80 {
                now += dice(50);
                let i = dice(3) as usize;
                let k = format!("mark/https://{}/", dice(12));
                match dice(4) {
                    0 => drop(p[i].has.list.remove(&k)),
                    1 | 2 => set(&mut p[i], &k, json!({"title": dice(5), "added": 1})),
                    _ => {
                        let [a, b, c] = &mut p;
                        let (me, others) = match i {
                            0 => (a, [&*b, &*c]),
                            1 => (b, [&*a, &*c]),
                            _ => (c, [&*a, &*b]),
                        };
                        // The cloud is slow: sometimes only one of the others is there.
                        sync(me, &others[..1 + dice(2) as usize], now);
                    }
                }
            }
            for _ in 0..3 {
                now += 10;
                let [a, b, c] = &mut p;
                a.s.mine(&a.has.clone(), now, true);
                sync(a, &[b, c], now);
                b.s.mine(&b.has.clone(), now, true);
                sync(b, &[a, c], now);
                c.s.mine(&c.has.clone(), now, true);
                sync(c, &[a, b], now);
            }
            assert_eq!(p[0].has.list, p[1].has.list);
            assert_eq!(p[1].has.list, p[2].has.list);
        }
    }

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("lumen-sync-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn the_file_says_nothing_and_opens_only_with_the_phrase() {
        let d = dir("file");
        let mut a = set_up(&d, Secret::new("correct horse battery")).ok().unwrap();
        a.passwords = true;
        let mut items = pc(&d).has;
        items.list.insert("pass/https://bank.example/\nann".into(), json!({"pass": "hunter-two", "changed": 1}));
        a.meet(&items, &[], 1);
        assert_eq!(a.write(&items, 1), None);
        let raw = std::fs::read(a.file()).unwrap();
        for word in ["bank", "ann", "hunter", "pass"] {
            assert!(!raw.windows(word.len()).any(|w| w == word.as_bytes()), "{word}");
        }
        assert!(in_use(&d));
        assert_eq!(set_up(&d, Secret::new("correct horse batterx")).err(), Some(Trouble::WrongPhrase));
        let mut b = set_up(&d, Secret::new(" correct horse battery ")).ok().unwrap();
        assert_eq!((b.salt, b.id == a.id), (a.salt, false));
        b.passwords = true;
        let (bodies, shut, _) = b.read_all().unwrap();
        assert_eq!((bodies.len(), shut, bodies[0].items["pass/https://bank.example/\nann"].1.as_ref().unwrap()["pass"].as_str()), (1, 0, Some("hunter-two")));
        // Another phrase in the same folder is counted, tried once, and in nobody's way.
        let mut c = State::new(&d, Secret::new("another one entirely"), [9; SALT], key(&Secret::new("another one entirely"), &[9; SALT])).unwrap();
        c.meet(&items, &[], 1);
        c.write(&items, 1);
        assert_eq!(b.read_all().map(|r| (r.0.len(), r.1)), Some((1, 1)));
        assert_eq!(b.keys.get(&hex(&[9; SALT])), Some(&None));
        // Cut short on its way through the cloud.
        std::fs::write(a.file(), &raw[..raw.len() / 2]).unwrap();
        assert_eq!(b.read_all().map(|r| r.0.len()), Some(0));
        std::fs::write(a.file(), &raw).unwrap();
        assert_eq!(b.read_all().map(|r| r.0.len()), Some(1), "and right again when all of it is there");
        assert!(set_up(&d.join("nowhere"), Secret::new("x")).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn two_who_started_the_same_folder_find_each_other() {
        let d = dir("two");
        let phrase = || Secret::new("the same words twice");
        let start = |salt: u8| State::new(&d, phrase(), [salt; SALT], key(&phrase(), &[salt; SALT])).unwrap();
        let (mut a, mut b) = (start(1), start(2));
        let items = pc(&d).has;
        a.meet(&items, &[], 1);
        b.meet(&items, &[], 1);
        a.write(&items, 1);
        b.write(&items, 1);
        assert_eq!((a.read_all().map(|r| (r.0.len(), r.1)), b.read_all().map(|r| (r.0.len(), r.1))), (Some((1, 0)), Some((1, 0))));
        let _ = std::fs::remove_dir_all(&d);
    }
}
