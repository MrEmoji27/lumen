//! What agents brought back: the task, the last words, the pages they read. The Drive page shows it.

use std::collections::HashMap;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

const FILE: &str = "runs.json";
const RUNS: usize = 50;
const PAGES: usize = 60;
const SAID: usize = 6000;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Page {
    pub url: String,
    pub title: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Run {
    /// When it ended, in milliseconds. Its name in the interface too.
    pub at: u64,
    pub name: String,
    /// Empty for an agent the person did not start from here.
    pub task: String,
    pub said: String,
    pub pages: Vec<Page>,
    pub secs: u64,
    pub failed: bool,
}

pub fn load() -> Vec<Run> {
    crate::store::load(FILE)
}

fn save(list: &[Run]) {
    crate::store::save(FILE, &list);
}

pub fn add(mut run: Run) {
    let n = run.said.chars().count();
    if n > SAID {
        run.said = run.said.chars().skip(n - SAID).collect();
    }
    let mut list = load();
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    run.at = now.max(list.first().map_or(0, |r| r.at + 1));
    list.insert(0, run);
    list.truncate(RUNS);
    save(&list);
}

pub fn remove(at: u64) {
    let mut list = load();
    list.retain(|r| r.at != at);
    save(&list);
}

/// `since` in seconds, like the history. `None` is all of it.
pub fn clear(since: Option<u64>) {
    let mut list = load();
    if list.is_empty() {
        return;
    }
    match since {
        Some(t) => list.retain(|r| r.at / 1000 < t),
        None => list.clear(),
    }
    save(&list);
}

pub fn forget_site(site: &str) {
    let mut list = load();
    if forget_in(&mut list, site) {
        save(&list);
    }
}

fn forget_in(list: &mut Vec<Run>, site: &str) -> bool {
    let before = list.clone();
    for r in list.iter_mut() {
        r.pages.retain(|p| !crate::forget::url_of(site, &p.url));
        // The words may speak of what was read there.
        if before.iter().any(|b| b.at == r.at && b.pages.len() != r.pages.len()) {
            r.said.clear();
        }
    }
    list.retain(|r| !(r.pages.is_empty() && r.said.is_empty()));
    *list != before
}

#[derive(Default)]
pub struct Trail {
    pub secs: u64,
    pub pages: Vec<Page>,
    /// It was on a site that is never remembered: its words stay out too.
    pub hush: bool,
}

/// What each agent that is at work now has seen.
#[derive(Default)]
pub struct Trails(HashMap<String, (Instant, Trail)>);

impl Trails {
    pub fn saw(&mut self, session: &str, url: &str, title: &str) {
        if session.is_empty() || !url.starts_with("http") {
            return;
        }
        let (_, Trail { pages, hush, .. }) = self.0.entry(session.to_string()).or_insert_with(|| (Instant::now(), Trail::default()));
        if crate::forget::url(url) {
            *hush = true;
            return;
        }
        if a_search(url) {
            return;
        }
        let bare = |u: &str| u.split('#').next().unwrap_or("").to_string();
        if let Some(p) = pages.iter_mut().find(|p| bare(&p.url) == bare(url)) {
            if !title.is_empty() {
                p.title = title.to_string();
            }
        } else if pages.len() < PAGES {
            pages.push(Page { url: url.to_string(), title: title.to_string() });
        }
    }

    pub fn take(&mut self, session: &str) -> Trail {
        self.0.remove(session).map_or_else(Trail::default, |(t, trail)| Trail { secs: t.elapsed().as_secs(), ..trail })
    }

    pub fn sessions(&self) -> Vec<String> {
        self.0.keys().cloned().collect()
    }
}

/// A list of hits is the way to a source, not one.
fn a_search(url: &str) -> bool {
    let rest = url.split("://").nth(1).unwrap_or("");
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let asks = path.contains("?q=") || path.contains("&q=") || path.contains("?p=");
    asks && (path.starts_with("search") || path.starts_with('?') || path.starts_with("html")) && ["google.", "bing.", "duckduckgo.", "yahoo.", "brave.", "startpage.", "ecosia."].iter().any(|h| host.contains(h))
}

/// All of it as text, for the clipboard.
pub fn text(r: &Run) -> String {
    let mut out: Vec<String> = [&r.task, &r.said].into_iter().filter(|t| !t.is_empty()).cloned().collect();
    if !r.pages.is_empty() {
        out.push(r.pages.iter().map(|p| if p.title.is_empty() { p.url.clone() } else { format!("{}\n{}", p.title, p.url) }).collect::<Vec<_>>().join("\n"));
    }
    out.join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trail_keeps_each_page_once_and_no_searches() {
        let mut t = Trails::default();
        t.saw("s", "https://a.example/x", "");
        t.saw("s", "https://a.example/x#part", "The A page");
        t.saw("s", "https://www.google.com/search?q=kettle", "kettle");
        t.saw("s", "https://duckduckgo.com/?q=kettle", "kettle");
        t.saw("s", "about:blank", "");
        t.saw("", "https://b.example/", "nobody's");
        t.saw("s", "https://shop.example/search?q=kettle", "Kettles in the shop");
        let pages = t.take("s").pages;
        assert_eq!(pages.iter().map(|p| p.title.as_str()).collect::<Vec<_>>(), ["The A page", "Kettles in the shop"]);
        assert!(t.take("s").pages.is_empty() && t.sessions().is_empty());
        (0..200).for_each(|n| t.saw("s", &format!("https://a.example/{n}"), ""));
        assert_eq!(t.take("s").pages.len(), PAGES);
    }

    #[test]
    fn a_forgotten_site_takes_its_words_along() {
        let page = |u: &str| Page { url: u.into(), title: String::new() };
        let run = |at, said: &str, pages: Vec<Page>| Run { at, said: said.into(), pages, ..Run::default() };
        let mut list = vec![run(1, "from both", vec![page("https://bank.example/a"), page("https://a.example/")]), run(2, "only a", vec![page("https://a.example/")]), run(3, "", vec![page("https://www.bank.example/")])];
        assert!(forget_in(&mut list, "bank.example"));
        assert_eq!(list.iter().map(|r| (r.at, r.said.as_str(), r.pages.len())).collect::<Vec<_>>(), [(1, "", 1), (2, "only a", 1)]);
        assert!(!forget_in(&mut list, "bank.example"));
    }

    #[test]
    fn the_text_has_words_and_links() {
        let r = Run { task: "Find it".into(), said: "Found.".into(), pages: vec![Page { url: "https://a.example/".into(), title: "A".into() }], ..Run::default() };
        assert_eq!(text(&r), "Find it\n\nFound.\n\nA\nhttps://a.example/");
    }
}
