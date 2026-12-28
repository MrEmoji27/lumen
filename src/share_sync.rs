//! The sync, as the app sees it: when a round runs, what the person asked for, and what the Settings page shows.

use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use crate::{
    App, chrome,
    engine::Ev,
    hello, journal,
    logins::Secret,
    sync::{self, Ask, Back, Held, State, Trouble},
};

const EVERY: Duration = Duration::from_secs(60);
const FIRST: Duration = Duration::from_secs(5);
/// At the end only this PC's file is written. A folder that does not answer does not hold Lumen open.
const AT_END: Duration = Duration::from_secs(3);

#[derive(Clone, Copy)]
pub enum Want {
    Passwords,
    Phrase,
}

#[derive(Default)]
pub struct Sync {
    /// Not here while a round is out, and before the first one.
    state: Option<State>,
    out: bool,
    /// Asked for while one was out.
    again: bool,
    due: Option<Instant>,
    last: Option<Instant>,
    ask: Ask,
    dir: PathBuf,
    parts: Option<(bool, bool)>,
    others: Vec<(String, u64)>,
    shut: usize,
    trouble: Option<Trouble>,
    held: Option<Held>,
    want: Option<Want>,
    /// The phrase was shown a moment ago: its card may copy it.
    shown: Option<Instant>,
}

impl App {
    pub fn sync_start(&mut self) {
        if sync::is_on() {
            self.sync = Some(Sync { due: Some(Instant::now() + FIRST), ..Default::default() });
        }
    }

    pub fn sync_due(&self) -> Option<Instant> {
        self.sync.as_ref().filter(|s| !s.out).and_then(|s| s.due)
    }

    /// The person left or came back: one round now, and none while nobody is here.
    pub fn sync_soon(&mut self) {
        let now = Instant::now();
        if let Some(s) = self.sync.as_mut().filter(|s| s.last.is_some_and(|t| now - t > Duration::from_secs(10))) {
            s.due = Some(now);
        }
    }

    pub fn sync_tick(&mut self, now: Instant) {
        if self.sync_due().is_some_and(|t| now >= t) {
            self.sync_round();
        }
    }

    fn sync_round(&mut self) {
        let Some(s) = &mut self.sync else { return };
        if s.out {
            s.again = true;
            return;
        }
        let (mut state, ask, parts) = (s.state.take(), std::mem::take(&mut s.ask), s.parts);
        if state.is_none() {
            state = sync::load();
        }
        let Some(mut state) = state else {
            self.sync = None;
            self.push();
            return;
        };
        if let Some((settings, passwords)) = parts.filter(|p| *p != (state.settings, state.passwords)) {
            state.parts(settings, passwords);
        }
        (s.out, s.due, s.dir, s.parts) = (true, None, state.dir.clone(), Some((state.settings, state.passwords)));
        let (items, proxy) = (self.pack(state.to()), self.ctx.proxy.clone());
        let started = std::thread::Builder::new().name("lumen-sync".into()).spawn(move || {
            let _ = proxy.send_event(Ev::Synced(Box::new(sync::round(state, items, ask, sync::now()))));
        });
        if started.is_err()
            && let Some(s) = &mut self.sync
        {
            (s.out, s.due) = (false, Some(Instant::now() + EVERY));
        }
    }

    pub fn on_synced(&mut self, back: Back) {
        let Back { mut state, items, mut news, held, others, shut, trouble } = back;
        if self.sync.is_none() {
            sync::leave(&state);
            return;
        }
        let mut again = self.sync.as_mut().is_some_and(|s| std::mem::take(&mut s.again));
        if !news.is_empty() {
            let before = self.pack(state.to());
            news.but_not_touched(&items, &before);
            self.take_changes(&news.changes(), false);
            state.took(news, &before, &self.pack(state.to()));
            again = true;
        }
        let away = self.away.is_some();
        let Some(s) = &mut self.sync else { return };
        if trouble.is_some() && trouble != s.trouble {
            journal::error("sync", if trouble == Some(Trouble::NoFolder) { "no folder" } else { "cannot write" });
        }
        let now = Instant::now();
        // The second round tells the others what became of the news.
        let wait = if again { Some(Duration::from_millis(500)) } else { (!away).then_some(EVERY) };
        (s.state, s.out, s.last, s.due) = (Some(state), false, Some(now), wait.map(|w| now + w));
        (s.held, s.others, s.shut, s.trouble) = (held, others, shut, trouble);
        self.push();
    }

    pub fn sync_last(&mut self) {
        let Some(mut state) = self.sync.as_mut().and_then(|s| s.state.take()) else { return };
        let items = self.pack(state.to());
        let (tx, rx) = std::sync::mpsc::channel();
        let _ = std::thread::Builder::new().name("lumen-sync".into()).spawn(move || {
            sync::last(&mut state, &items, sync::now());
            let _ = tx.send(());
        });
        let _ = rx.recv_timeout(AT_END);
    }

    pub fn sync_ui(&mut self, a: &str, path: &str) {
        match a {
            "folder" => {
                let dir = PathBuf::from(path);
                self.chrome.sync_form(dir.clone(), sync::in_use(&dir));
            }
            "stop" => self.sync_stop(),
            "passwords" if self.sync.as_ref().is_some_and(|s| s.parts.is_some_and(|p| !p.1)) => self.sync_hello(Want::Passwords),
            "phrase" => self.sync_hello(Want::Phrase),
            "copy" => {
                let may = self.sync.as_mut().and_then(|s| s.shown.take()).is_some_and(|t| t.elapsed() < Duration::from_secs(120));
                if let Some(p) = self.sync_phrase().filter(|_| may) {
                    self.copy_for_a_minute(&p);
                }
            }
            _ => {
                let Some(s) = &mut self.sync else { return };
                match (a, &mut s.parts) {
                    ("settings", Some(p)) => p.0 = !p.0,
                    ("passwords", Some(p)) => p.1 = false,
                    ("back", _) => s.ask.back = true,
                    ("delete", _) => s.ask.sure = true,
                    ("now", _) => {}
                    _ => return,
                }
                s.due = Some(Instant::now());
                self.sync_round();
                self.push();
            }
        }
    }

    /// What goes to the folder can be read by who knows the phrase: the same guard as looking at the passwords here.
    fn sync_hello(&mut self, want: Want) {
        if let Some(s) = &mut self.sync {
            s.want = Some(want);
            self.ask_hello("sync", 0);
        }
    }

    pub fn sync_asked(&mut self, verdict: hello::Verdict) {
        let Some(s) = &mut self.sync else { return };
        match s.want.take().filter(|_| verdict != hello::Verdict::No) {
            Some(Want::Passwords) => {
                if let Some(p) = &mut s.parts {
                    p.1 = true;
                }
                s.due = Some(Instant::now());
                self.sync_round();
                self.push();
            }
            Some(Want::Phrase) => {
                s.shown = Some(Instant::now());
                if let Some(p) = self.sync_phrase() {
                    self.chrome.show_phrase(p);
                }
            }
            None => {}
        }
    }

    fn sync_phrase(&self) -> Option<Secret> {
        let s = self.sync.as_ref()?;
        s.state.as_ref().map(|s| s.phrase.clone()).or_else(|| sync::load().map(|s| s.phrase.clone()))
    }

    pub fn sync_form(&mut self, dir: &Path, phrase: Secret) {
        if phrase.show().trim().chars().count() < sync::SHORTEST {
            self.chrome.flash(format!("Too short. Letters it needs at least: {}", sync::SHORTEST));
            return;
        }
        self.chrome.flash("Opening the folder…".into());
        let (dir, proxy) = (dir.to_path_buf(), self.ctx.proxy.clone());
        let _ = std::thread::Builder::new().name("lumen-sync".into()).spawn(move || {
            let _ = proxy.send_event(Ev::SyncMade(sync::set_up(&dir, phrase).map(Box::new)));
        });
    }

    pub fn sync_made(&mut self, made: Result<Box<State>, Trouble>) {
        match made {
            Ok(state) if self.sync.is_none() => {
                journal::feature("sync_on", false);
                self.sync = Some(Sync { dir: state.dir.clone(), parts: Some((state.settings, state.passwords)), state: Some(*state), ..Default::default() });
                self.chrome.flash("Sync is on".into());
                self.sync_round();
                self.push();
            }
            Ok(_) => {}
            Err(t) => self.chrome.flash(words(t).into()),
        }
    }

    fn sync_stop(&mut self) {
        let Some(s) = self.sync.take() else { return };
        if let Some(state) = s.state.or_else(|| if s.out { None } else { sync::load() }) {
            sync::leave(&state);
        }
        journal::feature("sync_off", false);
        self.chrome.flash("Sync is off. Everything stays on this PC.".into());
        self.push();
    }

    pub fn sync_view(&self) -> Option<chrome::UiSync> {
        let s = self.sync.as_ref()?;
        let parts = s.parts.unwrap_or_default();
        Some(chrome::UiSync {
            dir: s.dir.to_string_lossy().to_string(),
            settings: parts.0,
            passwords: parts.1,
            busy: s.last.is_none(),
            others: s
                .others
                .iter()
                .map(|(pc, at)| {
                    let (day, time) = crate::local_day_time(at / 1000);
                    (pc.clone(), day, time)
                })
                .collect(),
            shut: s.shut,
            trouble: s.trouble.map(words).unwrap_or_default(),
            held: s.held.as_ref().map(|h| (things(&h.kind), h.gone, h.of)),
        })
    }
}

fn words(t: Trouble) -> &'static str {
    match t {
        Trouble::NoFolder => "The folder is not there",
        Trouble::CannotWrite => "Lumen may not write in that folder",
        Trouble::WrongPhrase => "That is not the passphrase of this folder",
        Trouble::NoRandom => "Windows gave no random numbers. Try again.",
    }
}

fn things(kind: &str) -> &'static str {
    match kind {
        "mark" | "fold" => "Bookmarks",
        "pass" | "nopass" => "Passwords",
        "pin" | "every" | "space" => "Pinned tabs",
        "hide" => "Hidden things",
        _ => "Settings",
    }
}
