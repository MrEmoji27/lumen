//! The backup file, as the app sees it: what goes in, and how what comes in lands in the open Lumen.

use std::path::Path;

use crate::{
    App, MAX_ESSENTIALS, Tab,
    bundle::{self, Changes, Items, Stores, To},
    chrome,
    hide, logins, pins,
    store::{self, SavedTab, Workspace},
    workspaces,
};

const BEFORE: &str = "settings-before-backup.json";

impl App {
    /// Every workspace with its tabs. Private and agent tabs are never among them.
    fn spaces(&self) -> Vec<Workspace> {
        let tabs: Vec<SavedTab> = crate::keepable(&self.tabs, self.active).iter().map(|t| t.saved()).collect();
        workspaces::to_session(&self.workspaces, self.active_workspace, &tabs, 0, 0.0, 0.0, false).workspaces
    }

    pub fn pack(&self, to: To) -> Items {
        let logins = matches!(to, To::Sync { passwords: true, .. }).then(logins::open).and_then(Result::ok);
        let spaces = self.spaces();
        let stores = Stores {
            settings: &self.settings,
            library: &self.library,
            zooms: &self.zooms,
            hidden: &self.hidden,
            spaces: &spaces,
            every: &self.essentials,
            logins: logins.as_ref(),
        };
        bundle::pack(&stores, to)
    }

    pub fn backup_out(&mut self, path: &Path) {
        let ok = bundle::write(path, self.pack(To::File), &chrome::today());
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        self.chrome.flash(if ok { format!("Backup written: {name}") } else { "Could not write that file".into() });
    }

    pub fn backup_look(&mut self, path: &Path) {
        self.backup = bundle::read(path);
        match &self.backup {
            Some(b) => self.chrome.ask_backup(b.made.clone(), b.count("mark"), b.count("tabs")),
            None => self.chrome.flash("That file is not a Lumen backup".into()),
        }
    }

    pub fn backup_in(&mut self) {
        let Some(b) = self.backup.take() else { return };
        store::save(BEFORE, &self.settings);
        self.take_changes(&b.changes, true);
        let mut left_out = 0;
        for w in b.spaces() {
            let Some(n) = self.space_named(&w.name, &w.colour) else {
                left_out += 1;
                continue;
            };
            w.tabs.into_iter().for_each(|t| self.add_asleep(n, t));
        }
        self.dirty = true;
        self.push();
        self.chrome.flash(if left_out == 0 { "The backup is in. Your old settings are kept beside the new ones.".into() } else { format!("The backup is in. Workspaces that did not fit: {left_out}") });
    }

    /// The workspace of that name, made if there is room for one more.
    fn space_named(&mut self, name: &str, colour: &str) -> Option<usize> {
        if let Some(n) = self.workspaces.iter().position(|w| w.name == name) {
            return Some(n);
        }
        if self.workspaces.len() >= workspaces::MAX_WORKSPACES || name.trim().is_empty() {
            return None;
        }
        let mut w = workspaces::WorkspaceData::new(name);
        w.colour = colour.to_string();
        self.workspaces.push(w);
        Some(self.workspaces.len() - 1)
    }

    /// A tab without a page: it loads when somebody opens it.
    fn add_asleep(&mut self, space: usize, s: SavedTab) {
        let home = bundle::home(&s).to_string();
        if space != self.active_workspace {
            if let Some(w) = self.workspaces.get_mut(space)
                && !w.saved.iter().any(|t| t.pinned == s.pinned && (t.url == s.url || bundle::home(t) == home))
            {
                let at = if s.pinned { w.saved.iter().filter(|t| t.pinned).count() } else { w.saved.len() };
                w.saved.insert(at, s);
            }
            return;
        }
        if self.tabs.iter().any(|t| !t.private && !t.agent && t.pinned == s.pinned && (t.url == s.url || (t.pinned && t.pin_url == home))) {
            return;
        }
        let mut t = Tab::new(self.ctx.alloc_id(), s.url);
        t.title = if s.title.is_empty() { crate::host_of(&t.url) } else { s.title };
        (t.pinned, t.locked, t.workspace) = (s.pinned, s.locked, space);
        t.pin_url = pins::restored_pin_url(s.pinned, &s.pin_url, &t.url);
        let at = if t.pinned { self.pinned_count() } else { self.tabs.len() };
        self.tabs.insert(at, t);
    }

    pub fn take_changes(&mut self, c: &Changes, file: bool) {
        let has = |kinds: &[&str]| c.keys().any(|k| kinds.contains(&bundle::kind(k)));
        if has(&["set", "site", "tile", "tiles"]) {
            let new = bundle::settings_in(&self.settings, c, file);
            if serde_json::to_value(&new).ok() != serde_json::to_value(&self.settings).ok() {
                self.apply_settings(new);
            }
        }
        self.library.take(c);
        self.library.flush();
        if bundle::hidden_in(&mut self.hidden, c) {
            hide::save(&self.hidden);
            self.refresh_rules_js();
        }
        if bundle::zooms_in(&mut self.zooms, c) {
            store::save_zooms(&self.zooms);
        }
        if has(&["pass", "nopass"]) {
            self.change_logins(|s| {
                bundle::logins_in(s, c);
            });
        }
        for (k, v) in c {
            let Some(url) = k.strip_prefix("every/").filter(|u| bundle::web(u)) else { continue };
            let title = v.as_ref().map(|t| t.as_str().unwrap_or_default().to_string());
            match title {
                None => self.remove_essential(url),
                Some(title) if self.essentials.len() < MAX_ESSENTIALS && !self.essentials.iter().any(|e| e.url == url) => {
                    self.essentials.push(SavedTab { url: url.into(), title, pin_url: url.into(), ..Default::default() });
                }
                Some(_) => {}
            }
        }
        for (k, v) in c {
            if let (Some(name), Some(colour)) = (k.strip_prefix("space/"), v) {
                let colour = colour.as_str().unwrap_or_default();
                if let Some(n) = self.space_named(name, colour) {
                    self.workspaces[n].colour = colour.to_string();
                }
            }
        }
        for (space, url, there) in bundle::pins(c) {
            let Some(n) = self.workspaces.iter().position(|w| w.name == space) else { continue };
            if there {
                self.add_asleep(n, SavedTab { title: crate::host_of(&url), pin_url: url.clone(), url, pinned: true, ..Default::default() });
            } else {
                self.unpin(n, &url);
            }
        }
        for (k, _) in c.iter().filter(|(_, v)| v.is_none()) {
            if let Some(name) = k.strip_prefix("space/") {
                self.drop_empty_space(name);
            }
        }
        self.dirty = true;
    }

    /// Unpinned on another PC. A page that is open here stays, as a plain tab.
    fn unpin(&mut self, space: usize, url: &str) {
        if space != self.active_workspace {
            if let Some(w) = self.workspaces.get_mut(space) {
                w.saved.retain(|t| !t.pinned || bundle::home(t) != url);
            }
            return;
        }
        let Some(i) = self.tabs.iter().position(|t| t.pinned && !t.private && !t.agent && (t.pin_url == url || (t.pin_url.is_empty() && t.url == url))) else { return };
        if self.tabs[i].view.is_none() && self.tabs[i].id != self.active {
            self.tabs.remove(i);
        } else {
            let mut t = self.tabs.remove(i);
            t.pinned = false;
            t.pin_url.clear();
            let at = self.pinned_count();
            self.tabs.insert(at, t);
        }
    }

    fn drop_empty_space(&mut self, name: &str) {
        let Some(n) = self.workspaces.iter().position(|w| w.name == name) else { return };
        if n == self.active_workspace || !self.workspaces[n].saved.is_empty() {
            return;
        }
        self.workspaces.remove(n);
        if n < self.active_workspace {
            self.active_workspace -= 1;
            let now = self.active_workspace;
            self.tabs.iter_mut().for_each(|t| t.workspace = now);
        }
    }
}
