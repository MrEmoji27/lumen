//! The ASCII look's own pieces: the sidebar, a tab's row, the strip, the memory box, the start page.

use super::gfx::lamp;
use super::pages::PageHit;
use super::theme::Color;
use super::*;

const LAMP_MS: u32 = 700;
/// Rows of the memory box. Its top line is the bottom line of the tabs.
const MEM_ROWS: f32 = 3.0;

/// Where things stand in a sidebar. The `f32`s are the middles of rows.
pub(super) struct Side {
    pub x: f32,
    pub right: f32,
    pub first: f32,
    pub ws: f32,
    pub chips: f32,
    pub ess: f32,
    pub top: f32,
    pub bottom: f32,
    pub list: R,
    /// The address box stands right on the tabs: they share a line.
    pub joined: bool,
}

struct Start {
    x: f32,
    w: f32,
    clock: Option<(f32, usize, usize)>,
    date: f32,
    notes: usize,
    field: R,
    dial: f32,
    cols: usize,
}

/// Light to heavy. In a list of tabs these marks mean this and nothing else.
fn weigh(bytes: u64) -> &'static str {
    match bytes >> 20 {
        0..100 => ":",
        100..250 => "=",
        250..600 => "*",
        600..900 => "#",
        _ => "@",
    }
}

fn asleep(t: &UiTab) -> bool {
    matches!(t.status, "asleep" | "off" | "crashed")
}

fn low(s: &str) -> String {
    lang::t(s).to_lowercase()
}

impl Inner {
    pub(super) fn cell(&self) -> (f32, f32) {
        self.gfx.ascii.as_ref().map_or((8.0, 18.0), |c| (c.w, c.h))
    }

    pub(super) fn ground(&self, r: R) {
        self.gfx.paper(r);
    }

    pub(super) fn row(&self, x: f32, right: f32, cy: f32) -> R {
        let h = self.cell().1;
        self.gfx.cols(R::new(x, cy - h / 2.0, (right - x).max(0.0), h))
    }

    /// A sign that is a button. `x` is where the sign starts; the place to click is a cell wider on each side.
    pub(super) fn sign(&mut self, x: f32, cy: f32, sign: &str, hit: Hit, on: bool, ink: Color) {
        let cw = self.cell().0;
        let w = sign.chars().count() as f32 * cw;
        let r = self.row(x - cw, x + w + cw, cy);
        let th = self.look.theme;
        if on && self.is_hover(&hit) {
            let quit = hit == Hit::Close;
            self.gfx.fill(r, if quit { th.danger } else { th.hover });
        }
        let ink = if !on { th.line } else if self.is_hover(&hit) { if hit == Hit::Close { th.bg } else { th.text } } else { ink };
        self.gfx.put(sign, x, cy, true, ink);
        if on {
            self.hit(r, hit);
        }
    }

    /// A sign of the narrow sidebar: in its middle, and all of the row is the button.
    fn sign_mid(&mut self, g: &Side, cy: f32, sign: &str, hit: Hit) {
        let cw = self.cell().0;
        let th = self.look.theme;
        let r = self.row(g.x + cw, g.right - cw, cy);
        let (over, quit) = (self.is_hover(&hit), hit == Hit::Close);
        if over {
            self.gfx.fill(r, if quit { th.danger } else { th.hover });
        }
        self.gfx.put_mid(sign, (g.x + g.right) / 2.0, cy, true, if over && quit { th.bg } else { th.text });
        self.hit(r, hit);
    }

    /// `[ words ]`, bright under the mouse. Gives back its right end.
    pub(super) fn worded(&mut self, x: f32, cy: f32, words: &str, hit: Hit, ink: Color) -> f32 {
        let cw = self.cell().0;
        let words = gfx::ascii::plain(&lang::t(words)).into_owned();
        let w = self.gfx.measure_own(&words, self.look.body) + 4.0 * cw;
        let r = self.row(x, x + w, cy);
        let hov = self.is_hover(&hit);
        if hov {
            self.gfx.fill(r, self.look.theme.hover);
        }
        let edge = self.look.cells().map_or(self.look.theme.line, |c| c.edge);
        self.gfx.put("[", x, cy, false, edge);
        self.gfx.put(&words, x + 2.0 * cw, cy, hov, ink);
        self.gfx.tell(|| access::Note::Text(r, words.clone()));
        self.gfx.put("]", x + w - cw, cy, false, edge);
        self.hit(r, hit);
        x + w
    }

    pub(super) fn typed_side(&self, s: &UiState, sb: R, small: bool) -> Side {
        let (cw, ch) = self.cell();
        let bar = self.look.kind.top_toolbar();
        let w = (sb.w / cw).round() * cw;
        let x = (sb.x / cw + 0.01).floor() * cw;
        let between = !small && (self.ws_h(s) > 0.0 || !s.listen.is_empty() || !s.kdbx.is_empty()) || !s.essentials.is_empty();
        let joined = !bar && !small && !between;
        let first = sb.y + ch / 2.0 + if bar { 0.0 } else { 6.0 };
        let mut n = if bar { 0.0 } else if small { 7.0 } else if joined { 3.0 } else { 4.0 };
        let mut take = |on: bool, rows: f32| {
            let at = first + n * ch;
            n += if on { rows } else { 0.0 };
            at
        };
        let ws = take(!small && self.ws_h(s) > 0.0, 1.0);
        let chips = take(!small && (!s.listen.is_empty() || !s.kdbx.is_empty()), 1.0);
        let per = if small { 1 } else { ((w / cw) as usize / 5).max(1) };
        let ess = take(!s.essentials.is_empty(), s.essentials.len().div_ceil(per) as f32);
        let top = take(true, 1.0);
        let foot = self.typed_foot(small);
        let bottom = sb.bottom() - 4.0 - foot * ch - ch / 2.0;
        let list = R::new(x + cw, top + ch / 2.0, w - 2.0 * cw, (bottom - top - ch).max(1.0));
        Side { x, right: x + w, first, ws, chips, ess, top, bottom, list, joined }
    }

    fn typed_foot(&self, small: bool) -> f32 {
        let lo = &self.look;
        let words = if !lo.footer_btns { 0.0 } else { 2.0 };
        words + if small { lo.show_memory as u8 as f32 } else if lo.show_memory { MEM_ROWS } else { 0.0 }
    }

    /// The whole height the footer takes, for what floats above it.
    pub(super) fn typed_foot_h(&self, small: bool) -> f32 {
        4.0 + self.typed_foot(small) * self.cell().1
    }

    pub(super) fn typed_sidebar(&mut self, s: &UiState, sb: R) {
        let small = s.compact();
        let bar = self.look.kind.top_toolbar();
        let (cw, ch) = self.cell();
        let th = self.look.theme;
        let g = self.typed_side(s, sb, small);
        self.ground(sb);
        self.hit(R::new(sb.x, sb.y, sb.w, if bar { 6.0 } else { ch + 8.0 }), Hit::Drag);
        if !bar && small {
            let loading = s.active_tab().is_some_and(|t| t.loading);
            let keys = [(0, "X", Hit::Close), (1, "[]", Hit::Max), (2, "-", Hit::Min), (4, if self.cards_right() { "<<" } else { ">>" }, Hit::Sidebar), (5, if loading { "x" } else { "F5" }, Hit::Reload), (6, ">_", Hit::Omni)];
            for (n, sign, hit) in keys {
                self.sign_mid(&g, g.first + n as f32 * ch, sign, hit);
            }
        } else if !bar {
            self.typed_nav(s, g.x + cw, g.first, true);
            self.typed_wins(g.right, g.first);
            self.typed_omni(s);
        }
        self.typed_ws(s, &g, small);
        self.typed_chips(s, &g, small);
        self.typed_essentials(s, &g, small);
        let edge = th.line;
        let tabs = R::new(g.x, g.top, g.right - g.x, g.bottom - g.top);
        if small {
            self.gfx.frame(tabs, "", th.text, None, edge);
        } else {
            let name = s.workspaces.get(s.active_workspace).filter(|_| s.workspaces.len() > 1).map(|w| w.name.to_lowercase()).unwrap_or_else(|| low("Tabs"));
            let hov = self.is_hover(&Hit::NewTab);
            let more = Some(("+", if hov { th.accent } else { th.text }));
            let plus = if self.look.show_memory { self.gfx.lid(tabs, &name, th.text, more, edge) } else { self.gfx.frame(tabs, &name, th.text, more, edge) };
            self.hit(plus, Hit::NewTab);
        }
        self.told("tabs", |i| i.draw_tab_list(s, sb, small));
        self.typed_footer(s, &g, small);
        self.draw_footer_overlays(s);
        self.told("notice", |i| i.draw_cards(s, sb, small));
        if !bar {
            self.told("suggestions", |i| i.draw_suggestions(s));
        }
    }

    fn typed_nav(&mut self, s: &UiState, x: f32, cy: f32, fold: bool) -> f32 {
        let cw = self.cell().0;
        let th = self.look.theme;
        let (back, fwd, busy) = s.active_tab().map_or((false, false, false), |t| (t.back, t.fwd, t.loading));
        let step = if fold && self.sidebar().is_some_and(|b| b.w < 27.0 * cw) { 3.0 } else { 4.0 } * cw;
        self.sign(x, cy, "<-", Hit::Back, back, th.text);
        self.sign(x + step, cy, "->", Hit::Fwd, fwd, th.text);
        if busy {
            let turn = &"|/-\\"[self.turn()..=self.turn()];
            let stop = self.is_hover(&Hit::Reload);
            self.sign(x + 2.0 * step, cy, if stop { "x " } else { turn }, Hit::Reload, true, th.accent);
        } else {
            self.sign(x + 2.0 * step, cy, "F5", Hit::Reload, true, th.text);
        }
        if fold {
            let open = s.compact() == self.cards_right();
            self.sign(x + 3.0 * step, cy, if open { "<<" } else { ">>" }, Hit::Sidebar, true, th.text);
        }
        x + if fold { 15.0 } else { 11.0 } * cw
    }

    fn turn(&self) -> usize {
        ((self.born.elapsed().as_secs_f32() / 0.8).fract() * 4.0) as usize % 4
    }

    pub(super) fn typed_wins(&mut self, right: f32, cy: f32) -> f32 {
        let cw = self.cell().0;
        let ink = self.look.theme.text;
        self.sign(right - 9.0 * cw, cy, "_", Hit::Min, true, ink);
        self.sign(right - 6.0 * cw, cy, "[]", Hit::Max, true, ink);
        self.sign(right - 2.0 * cw, cy, "X", Hit::Close, true, ink);
        right - 10.0 * cw
    }

    pub(super) fn typed_omni_rect(&self, s: &UiState) -> R {
        let (cw, ch) = self.cell();
        if let Some((_, tool, _)) = self.top_rows() {
            let fold = self.look.kind.sidebar();
            let x = ((tool.x + if fold { 17.0 } else { 13.0 } * cw) / cw).round() * cw;
            let right = tool.right() - self.typed_tools(s, fold) - cw;
            return R::new(x, tool.y + ch / 2.0, (right - x).max(12.0 * cw), 2.0 * ch);
        }
        let sb = self.sidebar().unwrap_or_default();
        let g = self.typed_side(s, sb, s.compact());
        if s.compact() {
            return self.row(g.x + cw, g.right - cw, g.first + 6.0 * ch);
        }
        R::new(g.x, g.first + ch, g.right - g.x, 2.0 * ch)
    }

    fn typed_omni(&mut self, s: &UiState) {
        let lo = self.look.clone();
        let th = lo.theme;
        let (cw, _) = self.cell();
        let o = self.typed_omni_rect(s);
        let act = s.active_tab().cloned();
        let on = self.editing;
        let url = act.as_ref().filter(|t| t.status != "new").map(|t| {
            let h = host(&t.url);
            if h.is_empty() { t.url.clone() } else { h }
        });
        let site = act.as_ref().is_some_and(|t| t.url.starts_with("http"));
        let title = match (&url, &act) {
            (Some(_), Some(t)) if !on && t.url.starts_with("https://") => "https".into(),
            (Some(_), Some(t)) if !on && site && !t.url.starts_with("https://") => "http".into(),
            _ => low("Address"),
        };
        let edge = if on { th.text } else { lo.cells().map_or(th.line, |c| c.edge) };
        let zoom = (s.zoom != 100 && !on && url.is_some()).then(|| format!("{}%", s.zoom));
        let more = zoom.as_deref().map(|z| (z, if self.is_hover(&Hit::ZoomChip) { th.accent } else { th.dim }));
        self.gfx.clear(o);
        self.hit(R::new(o.x, o.y - 6.0, o.w, o.h + 12.0), Hit::Omni);
        let ink = if on || self.is_hover(&Hit::SiteInfo) || self.site_open { th.accent } else { th.text };
        let joined = !lo.kind.top_toolbar() && self.sidebar().is_some_and(|sb| self.typed_side(s, sb, s.compact()).joined);
        let at = if joined { self.gfx.lid(o, &title, ink, more, edge) } else { self.gfx.frame(o, &title, ink, more, edge) };
        if zoom.is_some() {
            self.hit(at, Hit::ZoomChip);
        }
        if site && !on {
            let w = self.gfx.plate_w(&title);
            self.hit(R::new(o.x + cw, at.y.max(o.y - 9.0), w, 18.0), Hit::SiteInfo);
        }
        let cy = o.y + o.h / 2.0;
        let mut right = o.right() - 2.0 * cw;
        if !on && act.as_ref().is_some_and(|t| !t.url.is_empty() && !t.agent) {
            let ink = if s.bookmarked { th.accent } else if self.is_hover(&Hit::Star) { th.text } else { th.dim };
            self.sign(right - cw, cy, "*", Hit::Star, true, ink);
            right -= 3.0 * cw;
        }
        if on {
            self.gfx.put(">", o.x + 2.0 * cw, cy, true, th.accent);
            return;
        }
        match url {
            Some(u) => self.gfx.text_own(&u, self.row(o.x + 2.0 * cw, right, cy), lo.body, th.text),
            None => {
                self.gfx.put(">", o.x + 2.0 * cw, cy, true, th.dim);
                self.gfx.text("Search or enter address", self.row(o.x + 4.0 * cw, right, cy), lo.body, th.dim);
            }
        }
    }

    fn typed_ws(&mut self, s: &UiState, g: &Side, small: bool) {
        if small || self.ws_h(s) <= 0.0 {
            return;
        }
        let lo = self.look.clone();
        let th = lo.theme;
        let cw = self.cell().0;
        let mut x = g.x + cw;
        let room = g.right - g.x - 6.0 * cw;
        let each = (room / s.workspaces.len().max(1) as f32 / cw).floor() * cw;
        for (n, w) in s.workspaces.iter().enumerate() {
            let on = n == s.active_workspace;
            let hit = Hit::Workspace(n);
            let wide = (self.gfx.measure_own(&w.name, lo.body) + 2.0 * cw).min(each).max(3.0 * cw);
            let r = self.row(x, x + wide, g.ws);
            if on {
                self.gfx.fill(r, th.pill);
            } else if self.is_hover(&hit) {
                self.gfx.fill(r, th.hover);
            }
            let ink = if on { th.pill_ink } else { workspace_colour(th.dark, &w.colour).unwrap_or(th.dim) };
            self.gfx.text_own(&w.name, self.row(x + cw, x + wide - cw, g.ws), if on { lo.body_strong } else { lo.body }, ink);
            self.hit(r, hit);
            x += wide;
        }
        self.sign(x + cw, g.ws, "+", Hit::WorkspaceAdd, true, th.dim);
        if s.glance && x + 18.0 * cw < g.right {
            self.worded(x + 4.0 * cw, g.ws, "Open as tab", Hit::GlanceOpen, th.accent);
        }
    }

    fn typed_chips(&mut self, s: &UiState, g: &Side, small: bool) {
        if small || (s.listen.is_empty() && s.kdbx.is_empty()) {
            return;
        }
        let th = self.look.theme;
        let mut x = g.x + self.cell().0;
        if !s.listen.is_empty() {
            let word = match s.listen {
                "playing" => "Pause",
                "paused" => "Resume",
                _ => "Listen",
            };
            x = self.worded(x, g.chips, word, Hit::Listen, th.text);
            if s.listen != "ready" {
                x = self.worded(x, g.chips, "Stop", Hit::ListenStop, th.text);
            }
        }
        if !s.kdbx.is_empty() {
            self.worded(x, g.chips, "KeePass", Hit::KdbxFill, th.text);
        }
    }

    fn typed_essentials(&mut self, s: &UiState, g: &Side, small: bool) {
        let (cw, ch) = self.cell();
        let th = self.look.theme;
        let per = if small { 1 } else { (((g.right - g.x) / cw) as usize / 5).max(1) };
        let active = s.active_tab().map(|t| t.url.clone()).unwrap_or_default();
        for (n, e) in s.essentials.iter().enumerate() {
            let x = g.x + cw * (1 + 5 * (n % per)) as f32 + if small { cw } else { 0.0 };
            let cy = g.ess + (n / per) as f32 * ch;
            let host = host(&e.url);
            let letter = e.title.chars().next().or_else(|| host.chars().next()).unwrap_or('.').to_uppercase().to_string();
            self.typed_pin(x, cy, &letter, Hit::Essential(n), e.url == active, true);
            if e.away {
                self.sign(x + 3.0 * cw, cy, "/", Hit::PinHome(e.tab), true, th.dim);
            }
        }
    }

    fn typed_pin(&mut self, x: f32, cy: f32, letter: &str, hit: Hit, on: bool, awake: bool) {
        let cw = self.cell().0;
        let th = self.look.theme;
        let r = self.row(x, x + 3.0 * cw, cy);
        if on {
            self.gfx.fill(r, th.pill);
        } else if self.is_hover(&hit) {
            self.gfx.fill(r, th.hover);
        }
        let ink = if on { th.pill_ink } else if awake { th.text } else { th.dim };
        self.gfx.put("[", x, cy, false, ink);
        self.gfx.text_own(letter, self.row(x + cw, x + 2.0 * cw, cy), if awake { self.look.body_strong } else { self.look.body }, ink);
        self.gfx.put("]", x + 2.0 * cw, cy, false, ink);
        self.hit(r, hit);
    }

    pub(super) fn tab_name(t: &UiTab) -> String {
        if t.veiled {
            return lang::t("Locked tab").into_owned();
        }
        if !t.title.is_empty() {
            return t.title.clone();
        }
        if t.status == "new" {
            return lang::t("Start").into_owned();
        }
        let h = host(&t.url);
        if h.is_empty() { lang::t("Untitled").into_owned() } else { h }
    }

    /// One tab in one row. `live` is false for a row that is only a picture: one being dragged.
    pub(super) fn typed_tab(&mut self, t: &UiTab, r: R, s: &UiState, pinned: bool, live: bool) {
        let lo = self.look.clone();
        let th = lo.theme;
        let (cw, _) = self.cell();
        let r = self.gfx.cols(r);
        let cy = r.y + r.h / 2.0;
        let on = t.id == s.active;
        let hov = live && [Hit::Tab(t.id), Hit::TabX(t.id), Hit::TabSnd(t.id), Hit::TabPip(t.id), Hit::TabSlim(t.id)].iter().any(|h| self.is_hover(h));
        let sleeps = asleep(t);
        if pinned {
            let first = Self::tab_name(t).chars().next().unwrap_or('.').to_uppercase().to_string();
            self.typed_pin(r.x, cy, if t.veiled { "#" } else { &first }, Hit::Tab(t.id), on, !sleeps);
            if t.audio || t.muted || t.call {
                self.sign(r.x + 3.0 * cw, cy, if t.muted { "-" } else { "~" }, Hit::TabSnd(t.id), true, th.accent);
            } else if t.pin_away {
                self.sign(r.x + 3.0 * cw, cy, "/", Hit::PinHome(t.id), true, th.dim);
            } else if t.private {
                self.gfx.put("*", r.x + 3.0 * cw, cy, true, self.look.private_mark());
            }
            return;
        }
        if on {
            self.gfx.fill(r, th.pill);
        } else if hov || !live {
            self.gfx.fill(r, th.hover);
        }
        if live {
            self.hit(r, Hit::Tab(t.id));
        }
        let mem = self.tab_mem.get(&t.id).copied().filter(|b| *b > 0 && !sleeps);
        let heavy = mem.is_some_and(|b| b >= HEAVY_TAB);
        let hot = if on { style::danger_beside(th.pill_ink) } else { th.accent };
        let quiet = if on { th.pill_ink } else { th.dim };
        let sign = if t.loading {
            &"|/-\\"[self.turn()..=self.turn()]
        } else if t.veiled {
            "#"
        } else if !lo.tab_marks || t.status == "new" {
            " "
        } else if sleeps {
            "."
        } else {
            mem.map_or(" ", weigh)
        };
        let lead = if r.w < 5.5 * cw { 0.0 } else { cw };
        self.gfx.put(sign, r.x + lead, cy, true, if t.loading || heavy { hot } else { quiet });
        let name = Self::tab_name(t);
        if r.w < 9.0 * cw {
            let letter = if t.status == "new" { ">".into() } else { name.chars().next().unwrap_or('.').to_uppercase().to_string() };
            let ink = if on { th.pill_ink } else if sleeps { th.dim } else { th.text };
            self.gfx.text_own(&letter, self.row(r.x + lead + 2.0 * cw, r.x + lead + 4.0 * cw, cy), if sleeps { lo.body } else { lo.body_strong }, ink);
            if (t.audio || t.muted || t.call) && live {
                self.sign(r.x + lead + 4.0 * cw, cy, if t.muted { "-" } else { "~" }, Hit::TabSnd(t.id), true, hot);
            }
            return;
        }
        let mut end = r.right() - cw;
        let shut = match lo.close_btn {
            style::CloseBtn::Always => true,
            style::CloseBtn::Hover => hov || on,
            style::CloseBtn::Off => false,
        };
        if shut && live {
            let ink = if on { th.pill_ink } else { th.text };
            let hit = Hit::TabX(t.id);
            if self.is_hover(&hit) {
                self.gfx.fill(self.row(end - 2.0 * cw, end + cw, cy), if on { th.pill_ink.alpha(0.2) } else { th.press });
            }
            self.gfx.put("x", end - cw, cy, true, ink);
            self.hit(self.row(end - 2.0 * cw, end + cw, cy), hit);
            end -= 2.0 * cw;
        }
        let wide = r.w >= 22.0 * cw;
        let keep = r.x + if r.w < 16.0 * cw { 7.0 } else { 9.0 } * cw;
        let word = |me: &mut Self, words: &str, hit: Option<Hit>, ink: Color, end: f32| -> f32 {
            let sound = matches!(hit, Some(Hit::TabSnd(_)));
            let words = if end - me.gfx.measure_own(words, lo.body) >= keep { words } else if sound { "~" } else { return end };
            let w = me.gfx.measure_own(words, lo.body);
            let over = hit.as_ref().is_some_and(|h| me.is_hover(h));
            if let Some(h) = hit.filter(|_| live) {
                me.hit(me.row(end - w - cw / 2.0, end + cw / 2.0, cy), h);
            }
            me.gfx.text_own(words, me.row(end - w, end, cy), if over { lo.body_strong } else { lo.body }, if over && !on { th.text } else { ink });
            end - w - cw
        };
        if sleeps && wide && !shut {
            end = word(self, &low("asleep"), None, quiet, end);
        } else if let Some(b) = mem.filter(|_| (wide && !shut) || heavy) {
            let slim = (heavy && !t.agent && t.status == "live").then_some(Hit::TabSlim(t.id));
            end = word(self, &mem_short(b), slim, if heavy { hot } else { quiet }, end);
        }
        if t.audio || t.muted || t.call {
            let w = if t.muted { "mute" } else if t.call && !t.audio { "call" } else { "play" };
            end = word(self, &lang::t(w), Some(Hit::TabSnd(t.id)), quiet, end);
        }
        if t.audio && !t.muted && hov {
            end = word(self, "^", Some(Hit::TabPip(t.id)), quiet, end);
        }
        if t.agent || t.agent_ok {
            end = word(self, &lang::t("ai"), None, if t.agent { quiet } else { hot }, end);
        }
        if let Some(m) = t.burn {
            end = word(self, &format!("{m}m"), None, quiet, end);
        } else if t.private {
            end = word(self, &lang::t("priv"), None, quiet, end);
        }
        if t.split {
            end = word(self, &lang::t("split"), None, quiet, end);
        }
        if t.translated || t.translating {
            end = word(self, "Aa", None, if t.translating { quiet } else { hot }, end);
        }
        if t.servo {
            end = word(self, "sv", None, quiet, end);
        }
        let ink = if on { th.pill_ink } else if sleeps { th.dim } else { th.text };
        let room = ((end - r.x) / cw).round() as usize;
        let name: String = if room < 15 { name.chars().take(room.saturating_sub(3)).collect() } else { name };
        self.gfx.text_own(&name, self.row(r.x + 3.0 * cw, end, cy), if on { lo.body_strong } else { lo.body }, ink);
    }

    /// A rule with the agent's name in it, the way to talk to it, and the way to stop it.
    pub(super) fn typed_agent(&mut self, head: &UiTab, r: R, note: Option<String>) {
        let th = self.look.theme;
        let (cw, ch) = self.cell();
        let cy = r.bottom() - ch / 2.0;
        let name = if head.owner_name.trim().is_empty() { low("Agent") } else { head.owner_name.trim().to_string() };
        let label = note.map_or(name.clone(), |n| format!("{name} {n}"));
        let stop = Hit::AgentStopSession(head.owner.clone());
        let at = self.gfx.ruled(r.x - cw, r.right() + cw, cy, "", th.text, Some((&low("Stop"), if self.is_hover(&stop) { th.text } else { th.accent })), th.line);
        let say = Hit::AgentMessage(head.owner.clone(), name);
        let title = R::new(r.x, at.y, at.x - r.x - 3.0 * cw, at.h);
        let room = ((title.w / cw) as usize).saturating_sub(4);
        let label: String = if label.chars().count() > room { label.chars().take(room.saturating_sub(2)).chain("..".chars()).collect() } else { label };
        let w = self.gfx.plate_w(&label);
        self.ground(R::new(r.x, at.y, w, at.h));
        self.gfx.plate(&label, r.x, cy, agent_color(&head.owner).mix(th.text, if th.dark { 0.1 } else { 0.6 }), th.line);
        self.ground(R::new(at.x - 4.0 * cw, at.y, 4.0 * cw, at.h));
        self.sign(at.x - 3.0 * cw, cy, "->", say, true, th.dim);
        self.hit(at, stop);
    }

    fn typed_footer(&mut self, s: &UiState, g: &Side, small: bool) {
        let lo = self.look.clone();
        let th = lo.theme;
        let (cw, ch) = self.cell();
        let mut cy = g.bottom + ch;
        let live = s.downloads.iter().filter(|d| matches!(d.state, "progress" | "paused" | "seeding")).count();
        let count = if live > 0 { live.to_string() } else if s.dl_unseen { "*".into() } else { String::new() };
        if small {
            if lo.show_memory {
                let t = s.mem.map_or_else(|| "-".into(), |(b, _)| mem_short(b));
                let r = self.row(g.x, g.right, cy);
                self.gfx.put_mid(&t, (g.x + g.right) / 2.0, cy, false, if self.is_hover(&Hit::Mem) { th.text } else { th.dim });
                self.gfx.tell(|| access::Note::Text(r, t));
                self.hit(r, Hit::Mem);
                cy += ch;
            }
            if lo.footer_btns {
                let gap = if count.is_empty() { 0 } else { count.len() + 1 };
                self.sign_mid(g, cy, &format!("dl{}", " ".repeat(gap)), Hit::DlFooter);
                self.gfx.put_mid(&format!("   {count}"), (g.x + g.right) / 2.0, cy, true, th.accent);
                self.sign_mid(g, cy + ch, "cfg", Hit::Gear);
            }
            return;
        }
        if lo.show_memory {
            self.typed_memory(s, g, g.bottom);
            cy += MEM_ROWS * ch;
        }
        if !lo.footer_btns {
            return;
        }
        let wide = self.gfx.measure("Downloads", lo.body_strong) + if count.is_empty() { 0.0 } else { (count.len() + 1) as f32 * cw };
        let half = ((g.right - g.x) / cw / 2.0).floor() * cw;
        let half = half.min(g.right - g.x - 2.0 * cw - wide.max(self.gfx.measure("Settings", lo.body_strong)));
        let driving = s.drive.as_ref().is_some_and(|d| d.running);
        let words = [("Dashboard", "dashboard", Hit::DashFooter), ("Drive", "drive", Hit::DriveFooter), ("Downloads", "downloads", Hit::DlFooter), ("Settings", "settings", Hit::Gear)];
        for (n, (label, panel, hit)) in words.into_iter().enumerate() {
            let x = g.x + (n / 2) as f32 * half;
            let y = cy + (n % 2) as f32 * ch;
            let end = if n < 2 { x + half } else { g.right };
            let r = self.row(x, end, y);
            let on = s.panel == panel;
            if on {
                self.gfx.fill(r, th.pill);
            } else if self.is_hover(&hit) {
                self.gfx.fill(r, th.hover);
            }
            let ink = if on { th.pill_ink } else if n == 1 && driving { th.accent } else { th.text };
            let f = if on { lo.body_strong } else { lo.body };
            self.gfx.text(label, self.row(x + 2.0 * cw, end, y), f, ink);
            if n == 2 && !count.is_empty() {
                let at = x + 3.0 * cw + self.gfx.measure(label, f);
                self.gfx.put(&count, at, y, true, if on { th.pill_ink } else { th.accent });
            }
            self.hit(r, hit);
        }
    }

    /// The memory of all tabs, one mark a share. Under it: what is under the mouse, what plays, or what the marks mean.
    fn typed_memory(&mut self, s: &UiState, g: &Side, top: f32) {
        let lo = self.look.clone();
        let th = lo.theme;
        let (cw, ch) = self.cell();
        let mut tabs: Vec<(u64, u64)> = s.tabs.iter().filter(|t| !asleep(t)).filter_map(|t| Some((t.id, *self.tab_mem.get(&t.id).filter(|b| **b > 0)?))).collect();
        tabs.sort_by_key(|(_, b)| std::cmp::Reverse(*b));
        let all: u64 = tabs.iter().map(|(_, b)| b).sum();
        let over = match &self.hover {
            Some(Hit::Tab(id) | Hit::TabX(id) | Hit::TabSnd(id) | Hit::TabPip(id) | Hit::TabSlim(id)) => s.tabs.iter().find(|t| t.id == *id),
            _ => None,
        }
        .cloned();
        let own = over.as_ref().and_then(|t| tabs.iter().find(|(id, _)| *id == t.id)).copied();
        let unit = if g.right - g.x < 28.0 * cw { "" } else { "B" };
        let total = s.mem.map(|(b, _)| format!("{}{unit}", mem_short(b)));
        let r = R::new(g.x, top, g.right - g.x, MEM_ROWS * ch);
        let shown = own.map(|(_, b)| format!("{}{unit}", mem_short(b))).or(total);
        let name = if s.battery { format!("{}, bat", low("Memory")) } else { low("Memory") };
        self.gfx.frame(r, &name, th.text, shown.as_deref().map(|t| (t, if own.is_some() { th.text } else { th.dim })), th.line);
        let hit = Hit::Mem;
        let (x0, x1) = (g.x + cw, g.right - cw);
        self.hit(R::new(g.x, top - ch / 2.0, r.w, 2.0 * ch), hit);
        let cells = ((x1 - x0) / cw) as usize;
        let (mut left, mut used, mut rest, mut x) = (cells, 0, all, x0);
        for (id, b) in &tabs {
            if left == 0 {
                break;
            }
            let n = ((left as f64 * *b as f64 / rest.max(1) as f64).round() as usize).clamp(1, left);
            let mine = own.is_some_and(|(o, _)| o == *id);
            let ink = if own.is_some() && !mine { th.line } else if mine || *b >= HEAVY_TAB { th.accent } else { th.dim };
            let drawn = self.mem_cells(*id, n).min(cells - used);
            self.gfx.put(&weigh(*b).repeat(drawn), x, top + ch, true, ink);
            x += drawn as f32 * cw;
            used += drawn;
            left -= n;
            rest -= b;
        }
        self.gfx.put(&".".repeat(cells - used), x, top + ch, false, th.line);
        let cy = top + 2.0 * ch;
        let line = self.row(x0 + cw, x1 - cw, cy);
        if let Some(t) = over.filter(|t| t.status != "new") {
            let words = match own {
                Some((_, b)) => format!("{} {}B, {}%", weigh(b), mem_short(b), (100 * b + all / 2) / all.max(1)),
                None if asleep(&t) => format!(". {}", low("asleep")),
                None => host(&t.url),
            };
            self.gfx.text_own(&words, line, lo.body, th.text);
        } else if let Some(hint) = self.hover.as_ref().and_then(typed_hint) {
            self.gfx.text(hint, line, lo.body, th.text);
        } else if s.agent_busy {
            self.gfx.put("*", line.x, cy, true, th.accent);
            let w = self.gfx.measure("Stop", lo.body) + 4.0 * cw;
            self.gfx.text("Agent working", self.row(line.x + 2.0 * cw, line.right() - w - cw, cy), lo.body, th.text);
            self.worded(line.right() - w, cy, "Stop", Hit::AgentStop, th.accent);
        } else if let Some(t) = s.media.and_then(|id| s.tabs.iter().find(|t| t.id == id)).cloned() {
            self.sign(line.x, cy, "||", Hit::MediaPlay, true, th.accent);
            self.sign(line.right() - 2.0 * cw, cy, ">|", Hit::MediaNext, true, th.text);
            let mid = self.row(line.x + 4.0 * cw, line.right() - 4.0 * cw, cy);
            let hit = Hit::MediaTitle(t.id);
            self.gfx.text_own(&Self::tab_name(&t), mid, lo.body, if self.is_hover(&hit) { th.text } else { th.dim });
            self.hit(mid, hit);
        } else if lo.tab_marks {
            let word = low("asleep");
            let mut x = line.x;
            self.gfx.put(".", x, cy, true, th.dim);
            self.gfx.text_own(&word, self.row(x + 2.0 * cw, line.right(), cy), lo.body, th.dim);
            x += 4.0 * cw + self.gfx.measure_own(&word, lo.body);
            self.gfx.put(": = * #", x, cy, true, th.dim);
            self.gfx.put("@", x + 8.0 * cw, cy, true, th.accent);
            if x + 15.0 * cw <= line.right() + 0.5 {
                self.gfx.put("900M+", x + 10.0 * cw, cy, false, th.dim);
            }
        }
    }

    /// What stands right of the address: words where there is room, and the window's own three when there is no strip.
    fn tools(&self, s: &UiState, fold: bool) -> Vec<(String, Hit)> {
        let live = s.downloads.iter().filter(|d| matches!(d.state, "progress" | "paused" | "seeding")).count();
        let dl = lang::t("Downloads");
        let mut out = vec![(if live > 0 { format!("{dl} {live}") } else if s.dl_unseen { format!("{dl} *") } else { dl.into_owned() }, Hit::DlFooter), (lang::t("Settings").into_owned(), Hit::Gear)];
        if !fold && self.look.show_memory
            && let Some((b, _)) = s.mem
        {
            out.push((format!("{}B", mem_short(b)), Hit::Mem));
        }
        out.push((":".into(), Hit::Menu));
        out
    }

    fn typed_tools(&self, s: &UiState, fold: bool) -> f32 {
        let cw = self.cell().0;
        self.tools(s, fold).iter().map(|(t, _)| self.gfx.measure_own(t, self.look.body) + 2.0 * cw).sum::<f32>()
    }

    pub(super) fn typed_toolbar(&mut self, s: &UiState) {
        let Some((_, tool, _)) = self.top_rows() else { return };
        let (cw, ch) = self.cell();
        let th = self.look.theme;
        let fold = self.look.kind.sidebar();
        self.ground(tool);
        self.hit(tool, Hit::Drag);
        let cy = tool.y + 1.5 * ch;
        self.typed_nav(s, tool.x + cw, cy, fold);
        self.typed_omni(s);
        let list = self.tools(s, fold);
        let mut x = tool.right() - self.typed_tools(s, fold);
        for (t, hit) in list {
            let on = (hit == Hit::DlFooter && s.panel == "downloads") || (hit == Hit::Gear && s.panel == "settings");
            let w = self.gfx.measure_own(&t, self.look.body);
            let r = self.row(x - cw, x + w + cw, cy);
            if on {
                self.gfx.fill(r, th.pill);
            } else if self.is_hover(&hit) {
                self.gfx.fill(r, th.hover);
            }
            self.gfx.text_own(&t, self.row(x, x + w, cy), self.look.body, if on { th.pill_ink } else { th.text });
            self.hit(r, hit);
            x += w + 2.0 * cw;
        }
    }

    /// The page's own frame, in the room the look leaves round it.
    pub(super) fn typed_page(&mut self, s: &UiState) {
        let (cw, ch) = self.cell();
        let th = self.look.theme;
        let (x, y, w, h) = s.stage;
        let Some(t) = s.active_tab() else { return };
        let side = self.look.kind.sidebar() && !self.hidden_sidebar(s);
        let right = self.cards_right();
        let l = x - if side && !right { 0.0 } else { cw };
        let r = x + w + if side && right { 0.0 } else { cw };
        let edge = self.look.cells().map_or(th.line, |c| c.edge);
        let full = R::new(l, y - ch / 2.0, r - l, h + ch);
        let room = ((full.w / cw) as usize).saturating_sub(12);
        let name = Self::tab_name(t);
        let name: String = if name.chars().count() > room { name.chars().take(room.saturating_sub(2)).chain("..".chars()).collect() } else { name };
        self.gfx.ruled(full.x, full.right(), full.y, &gfx::ascii::plain(&name), th.text, None, edge);
        self.gfx.rule(full.x, full.right(), full.bottom(), false, edge);
        for (on, at) in [(!side || right, l), (!side || !right, r - cw)] {
            if on {
                self.gfx.wall(at, y, y + h, edge);
            }
        }
    }

    fn typed_start(&self, s: &UiState) -> Start {
        let lo = &self.look;
        let (cw, ch) = self.cell();
        let (sx, sy, sw, sh) = s.stage;
        let all = (sw / cw) as usize;
        let cols = all.saturating_sub(10).clamp(30.min(all.max(1)), 118);
        let auto = (cols.saturating_sub(28) / 4).clamp(8, 22);
        let dw = if lo.clock_size > 0 { ((lo.clock_size / 6) as usize).clamp(8, 26).min(auto.max(8)) } else { auto };
        let rows = ((dw as f32 * 0.62).round() as usize).max(8);
        let shows = lo.clock && lamp::width(dw) <= cols;
        let notes = (!lo.greeting.is_empty()) as usize + s.active_tab().is_some_and(|t| t.private) as usize;
        let cells = dial_cells(s).len();
        let per = if lo.dial_cols > 0 { lo.dial_cols as usize } else if cols < 100 { 3 } else { 6 }.min(cols / 14).max(1);
        let head = if shows { rows + 3 } else { 0 };
        let stats = 2 + notes + 1;
        let need = head + stats + 4 + 3 * cells.div_ceil(per);
        let have = (sh / ch) as usize;
        let top = ((have.saturating_sub(need)) as f32 * 0.46).floor().max(if shows { 3.0 } else { 1.0 });
        let x = ((sx + (sw - cols as f32 * cw) / 2.0) / cw).round() * cw;
        let y = sy + top * ch;
        let date = y + head as f32 * ch + ch / 2.0;
        let w = cols as f32 * cw;
        let field = R::new(x, date + stats as f32 * ch, w, 2.0 * ch);
        Start { x, w, clock: shows.then_some((y, dw, rows)), date, notes, field, dial: field.bottom() + 1.5 * ch, cols: per }
    }

    pub(super) fn typed_geometry(&self, s: &UiState) -> NtpGeo {
        let (cw, ch) = self.cell();
        let g = self.typed_start(s);
        let cells = dial_cells(s);
        let cell_w = (g.w / cw / g.cols as f32).floor() * cw;
        let grid = DialGrid::Typed { cols: g.cols, cell_w, n: cells.len(), x0: g.x, row_h: 3.0 * ch, gap: 0.0 };
        let under = g.dial + grid.height() + 2.0 * ch;
        let n = s.spots.len().min(if g.w >= 760.0 { 3 } else { 2 });
        let fits = under + SPOT_HEAD + SPOT_H < s.stage.1 + s.stage.3;
        let w = ((g.w - 2.0 * cw * (n.max(1) as f32 - 1.0)) / n.max(1) as f32 / cw).floor() * cw;
        let spots = (0..if fits { n } else { 0 }).map(|k| R::new(g.x + k as f32 * (w + 2.0 * cw), under + SPOT_HEAD, w, SPOT_H)).collect();
        NtpGeo { field: g.field, grid, top: g.dial, cells, spots }
    }

    pub(super) fn typed_ntp(&mut self, s: &UiState) {
        let lo = self.look.clone();
        let th = lo.theme;
        let (cw, ch) = self.cell();
        let g = self.typed_start(s);
        let now = local_now();
        if let Some((y, dw, rows)) = g.clock {
            let hour: Vec<char> = now.hour(lo.clock_24h).chars().collect();
            let min: Vec<char> = format!("{:02}", now.m).chars().collect();
            let digits = [(hour.len() > 1).then(|| hour[0]), hour.last().copied(), Some(min[0]), Some(min[1])];
            let (was, turn) = self.clock_turn(digits);
            self.motion.set_config(lo.motion);
            let on = if lo.clock_light { self.motion.enter(Id::Named("lamp"), Prop::Progress, 0.0, 1.0, LAMP_MS, Ease::OutCubic) } else { 1.0 };
            self.motion.set_config(still());
            let edge = lo.cells().map_or(th.dim, |c| c.edge);
            self.gfx.tell(|| access::Note::Text(R::new(g.field.x, y, 20.0 * cw, rows as f32 * ch), format!("{}:{:02}", now.hour(lo.clock_24h), now.m)));
            let face = lamp::Face { digits, was, turn, dw, rows, lamp: (on * 16.0).round() as u8, lit: lo.clock_light, dim: edge, ink: th.text, hot: th.accent, bg: th.bg };
            self.gfx.lamp_clock(&face, g.x, y);
            let at = g.x + (lamp::width(dw) as f32 + 2.0) * cw;
            if lo.clock_seconds {
                self.gfx.put(&format!("{:02}", now.s), at, y + (rows as f32 - 0.5) * ch, true, th.dim);
            }
            if !lo.clock_24h {
                self.gfx.put(now.suffix(), at, y + (rows as f32 - 1.5) * ch, true, th.dim);
            }
        }
        let date = now.date(lo.date_fmt).replace(',', "");
        let date = if matches!(lo.date_fmt, style::DateFmt::Long) { format!("{date} {}", now.year) } else { date };
        let right = g.x + g.w;
        let sx = right - (46.0 * cw).min(g.w * 0.48);
        self.gfx.text_own(&date, self.row(g.x, sx - 2.0 * cw, g.date), lo.body_strong, th.text);
        let sleeping = s.tabs.iter().filter(|t| !t.agent && matches!(t.status, "asleep" | "off")).count();
        let blocked = group_digits(s.privacy_today.unwrap_or_default().blocked());
        let mem = s.mem.map_or_else(|| "-".to_string(), |(b, _)| format!("{}B", mem_short(b)));
        let stats = [("Blocked today", blocked), ("Memory", if sleeping > 0 { format!("{mem}, {sleeping} {}", low("asleep")) } else { mem })];
        for (n, (label, value)) in stats.iter().enumerate() {
            let cy = g.date + n as f32 * ch;
            self.gfx.text(label, self.row(sx, right, cy), lo.body, th.dim);
            self.gfx.text_own(value, self.row(sx, right, cy), lo.body_strong.align(Align::Right), th.text);
            let from = sx + self.gfx.measure(label, lo.body) + cw;
            let to = right - self.gfx.measure_own(value, lo.body_strong) - cw;
            self.leader(from, to, cy);
        }
        let mut cy = g.date + 2.0 * ch - if g.notes > 0 { ch } else { 0.0 };
        if !lo.greeting.is_empty() {
            self.gfx.text_own(&lo.greeting, self.row(g.x, sx - 2.0 * cw, cy), lo.body, th.dim);
            cy += ch;
        }
        if let Some(t) = s.active_tab().filter(|t| t.private) {
            cy = cy.max(g.date + 2.0 * ch);
            self.gfx.text(&private_line(t.burn), self.row(g.x, right, cy), lo.body, self.look.private_mark());
        }
        if lo.ntp_search {
            let on = unsafe { GetFocus() } == self.ntp_edit;
            let f = g.field;
            self.gfx.clear(f);
            let edge = if on { th.text } else { lo.cells().map_or(th.line, |c| c.edge) };
            self.gfx.frame(f, &low("Search"), if on { th.accent } else { th.text }, Some(("Ctrl L", th.dim)), edge);
            let cy = f.y + f.h / 2.0;
            self.gfx.put(">", f.x + 2.0 * cw, cy, true, th.accent);
            if wide_text(self.ntp_edit).is_empty() && !on {
                self.gfx.text("Search the web or type an address", self.row(f.x + 4.0 * cw, f.right() - 2.0 * cw, cy), lo.body, th.dim);
            }
            self.hit(R::new(f.x, f.y - 6.0, f.w, f.h + 12.0), Hit::NtpSearch);
        }
        self.draw_dial(s, 1.0);
        let spots = self.ntp_geometry().spots;
        self.draw_spots(s, &spots, 1.0);
    }

    /// Dots from a name to its value, on every second cell of the page.
    pub(super) fn leader(&self, from: f32, to: f32, cy: f32) {
        let cw = self.cell().0;
        let (a, b) = ((from / cw).ceil() as i32, (to / cw).floor() as i32);
        let a = a + (a & 1);
        if b > a {
            let dots: String = (a..b).map(|n| if n & 1 == 0 { '.' } else { ' ' }).collect();
            self.gfx.put(&dots, a as f32 * cw, cy, false, self.look.theme.line);
        }
    }

    pub(super) fn typed_tile(&mut self, r: R, n: Option<usize>, name: &str, url: &str, over: bool) {
        let lo = self.look.clone();
        let th = lo.theme;
        let (cw, ch) = self.cell();
        let cy = r.y + ch / 2.0;
        let right = r.right() - 2.0 * cw;
        if over {
            self.gfx.fill(R::new(r.x - cw / 2.0, r.y, r.w - cw, 2.0 * ch), th.hover);
        }
        let tag = n.map_or_else(|| "[+]".to_string(), |n| format!("[{}]", n + 1));
        self.gfx.put(&tag, r.x, cy, false, th.dim);
        let x = r.x + (tag.len() + 1) as f32 * cw;
        match n {
            Some(_) => {
                self.gfx.text_own(name, self.row(x, right, cy), lo.body_strong, th.text);
                self.gfx.text_own(&speeddial::host_of(url), self.row(x, right, cy + ch), lo.body, th.dim);
            }
            None => self.gfx.text("Add a site", self.row(x, r.right(), cy), lo.body, if over { th.text } else { th.dim }),
        }
    }

    /// A card: strong lines on top and below, and a shadow of colons.
    pub(super) fn typed_card(&mut self, r: R) {
        let th = self.look.theme;
        let (cw, ch) = self.cell();
        self.floats.push((R::new(r.x, r.y, r.w + cw, r.h + ch / 2.0), 0.0));
        self.gfx.fill(R::new(r.x, r.y, r.w + cw, r.h + ch / 2.0), th.bg);
        let part = self.card_act(r);
        self.gfx.card(R::new(r.x, r.y + 6.0, r.w, r.h - 12.0), th.dim, th.line, part);
    }

    /// A setting: its name, dots up to its control, and what it does under it. Gives the height and the control's row.
    pub(super) fn typed_label(&self, r: R, label: &str, hint: &str, control: f32) -> (f32, f32) {
        let lo = &self.look;
        let th = lo.theme;
        let (cw, ch) = self.cell();
        let w = self.gfx.measure(label, lo.body_strong);
        let under = control > 0.0 && w + 3.0 * cw > r.w - control;
        let cy = r.y + ch * 0.75;
        self.gfx.tell(|| access::Note::Name(lang::t(label).into_owned(), lang::t(hint).into_owned()));
        self.gfx.unsaid(|| self.gfx.text(label, self.row(r.x, r.right(), cy), lo.body_strong, th.text));
        if control > 0.0 && !under {
            self.leader(r.x + w + cw, r.right() - control - cw, cy);
        }
        let mut n = 1.0;
        if !hint.is_empty() {
            for l in pages::wrap_lines(self, &lang::t(hint), lo.body, r.w) {
                self.gfx.unsaid(|| self.gfx.text_own(&l, self.row(r.x, r.right(), cy + n * ch), lo.body, th.dim));
                n += 1.0;
            }
        }
        if under { ((n + 2.0) * ch, cy + n * ch) } else { ((n + 1.0) * ch, cy) }
    }

    /// A button as wide as it leaves the same room left and right of its words.
    pub(super) fn even_pill(&self, r: R, words: &str) -> R {
        if !self.look.ascii() {
            return r;
        }
        let cw = self.cell().0;
        let r = self.gfx.cols(r);
        let odd = ((r.w - self.gfx.measure(words, self.look.body)) / cw).round() as i32 % 2 != 0;
        if odd { R::new(r.x + cw, r.y, r.w - cw, r.h) } else { r }
    }

    pub(super) fn choice_w(&self, words: &str) -> f32 {
        self.gfx.measure(words, self.look.body) + 4.0 * self.cell().0
    }

    /// `( ) one  (o) two`: gives back the right end.
    pub(super) fn typed_choice(&mut self, x: f32, cy: f32, words: &str, on: bool, hit: PageHit) -> f32 {
        let lo = self.look.clone();
        let th = lo.theme;
        let cw = self.cell().0;
        let hit = Hit::Page(hit);
        let over = self.is_hover(&hit);
        let w = self.choice_w(words);
        let edge = lo.cells().map_or(th.line, |c| c.edge);
        self.gfx.put("( )", x, cy, false, if on || over { th.text } else { edge });
        if on {
            self.gfx.put("o", x + cw, cy, true, th.accent);
        }
        self.gfx.text(words, self.row(x + 4.0 * cw, x + w + cw, cy), if on { lo.body_strong } else { lo.body }, if on || over { th.text } else { th.dim });
        self.gfx.tell(|| access::Note::Choice(on));
        self.hit(self.row(x, x + w + cw, cy), hit);
        x + w
    }

    /// Choices in as many rows as they need. Gives where the last row ends.
    pub(super) fn typed_choices(&mut self, r: R, y: f32, list: &[(&str, bool, PageHit)]) -> f32 {
        let (cw, ch) = self.cell();
        let (mut x, mut cy) = (r.x, y + ch / 2.0);
        for (words, on, hit) in list {
            if x > r.x && x + self.choice_w(words) > r.right() {
                x = r.x;
                cy += ch;
            }
            x = self.typed_choice(x, cy, words, *on, hit.clone()) + 2.0 * cw;
        }
        cy + 1.25 * ch
    }

    /// `[=====#.....]`. Gives the part the mouse drags along.
    pub(super) fn typed_slider(&self, right: f32, cy: f32, part: f32, dim: bool) -> R {
        let th = self.look.theme;
        let cw = self.cell().0;
        const N: usize = 20;
        let edge = self.look.cells().map_or(th.line, |c| c.edge);
        let x = right - (N + 2) as f32 * cw;
        let at = (part.clamp(0.0, 1.0) * (N - 1) as f32).round() as usize;
        self.gfx.put("[", x, cy, false, edge);
        self.gfx.put(&"=".repeat(at), x + cw, cy, false, if dim { th.dim } else { th.text });
        self.gfx.put("#", x + (at + 1) as f32 * cw, cy, true, if dim { th.dim } else { th.accent });
        self.gfx.put(&".".repeat(N - 1 - at), x + (at + 2) as f32 * cw, cy, false, edge);
        self.gfx.put("]", right - cw, cy, false, edge);
        R::new(x + cw * 1.5, cy - 2.0, (N - 1) as f32 * cw, 4.0)
    }

    /// The head of a page: its name, what it says about itself, a double line under all of the page. Gives where the page starts.
    pub(super) fn typed_title(&mut self, col: R, y: f32, title: &str, sub: &str) -> f32 {
        self.typed_title_by(col, y, title, sub, 0.0)
    }

    /// Where the head of a page starts and ends, with room for the ways out of it.
    pub(super) fn typed_head(&self, col: R) -> (f32, f32) {
        let cw = self.cell().0;
        let (sx, _, sw, _) = self.state.as_ref().map_or((col.x, 0.0, col.w, 0.0), |s| s.stage);
        let back = pages::back_words(self).map_or(0.0, |w| self.choice_w(&w) + 2.0 * cw);
        (self.gfx.col(sx + 2.0 * cw + back), self.gfx.col(sx + sw - 11.0 * cw))
    }

    /// The same, with this much room kept free at its right for a button.
    pub(super) fn typed_title_by(&mut self, col: R, y: f32, title: &str, sub: &str, room: f32) -> f32 {
        let lo = self.look.clone();
        let lo = &lo;
        let th = lo.theme;
        let (cw, ch) = self.cell();
        let cy = y + ch / 2.0;
        let name = lang::t(title).to_uppercase();
        let (x, right) = self.typed_head(col);
        let end = x + self.gfx.measure_own(&name, lo.body_strong);
        self.gfx.tell(|| access::Note::Head(1, self.row(x, right, cy), name.clone()));
        let (typed, going) = self.typed_so_far(title, &name);
        if going {
            self.gfx.put("_", x + self.gfx.measure_own(&typed, lo.body_strong), cy, true, th.accent);
        }
        self.gfx.unsaid(|| self.gfx.text_own(&typed, self.row(x, right, cy), lo.body_strong, th.text));
        if let Some((sx, _, sw, _)) = self.state.as_ref().map(|s| s.stage) {
            self.gfx.rule(sx + 2.0 * cw, sx + sw - 2.0 * cw, cy + ch, true, lo.cells().map_or(th.line, |c| c.edge));
        }
        let sub = gfx::ascii::plain(lang::t(sub).trim_end_matches('.')).into_owned();
        let from = end + 3.0 * cw;
        if from + self.gfx.measure_own(&sub, lo.body) <= right - room {
            self.gfx.text_own(&sub, self.row(from, right, cy), lo.body, th.dim);
            return y + 3.0 * ch;
        }
        let lines = pages::wrap_lines(self, &sub, lo.body, col.w);
        for (n, l) in lines.iter().enumerate() {
            self.gfx.text_own(l, self.row(col.x, col.right(), cy + (n as f32 + 2.0) * ch), lo.body, th.dim);
        }
        y + (3 + lines.len()) as f32 * ch
    }

    pub(super) fn typed_tile_of(&self, r: R, name: &str, value: &str, note: &str) {
        let lo = &self.look;
        let th = lo.theme;
        let (cw, ch) = self.cell();
        let f = R::new(r.x, r.y + ch / 2.0, r.w, 3.0 * ch);
        self.gfx.frame(f, &low(name), th.dim, None, th.line);
        self.gfx.text_own(value, self.row(f.x + 2.0 * cw, f.right() - 2.0 * cw, f.y + ch), lo.body_strong, th.text);
        self.gfx.text(note, self.row(f.x + 2.0 * cw, f.right() - 2.0 * cw, f.y + 2.0 * ch), lo.body, th.dim);
    }

    /// A rule with the name of what is under it, and how many there are. The name is shown as it is given.
    pub(super) fn typed_section(&self, x: f32, right: f32, y: f32, name: &str, count: usize) {
        let th = self.look.theme;
        let cy = y + self.cell().1 / 2.0;
        let n = count.to_string();
        self.gfx.tell(|| access::Note::Head(2, self.row(x, right, cy), if count > 0 { format!("{name}, {n}") } else { name.to_string() }));
        self.gfx.ruled(x, right, cy, &gfx::ascii::plain(&name.to_lowercase()), th.text, (count > 0).then_some((n.as_str(), th.dim)), th.line);
    }

    /// The box round a list. A rule with a name does that work here.
    /// The plate a list lies on. Nothing presses a plate, so in the Sundial look there is none.
    pub(super) fn boxed(&self, r: R) {
        if !self.look.ascii() && self.look.sun.is_none() {
            self.gfx.round(r, self.look.r_card, self.theme.raise);
            self.gfx.round_stroke(r, self.look.r_card, self.theme.line, 1.0);
        }
    }

    pub(super) fn between(&self, r: R, y: f32) {
        if !self.look.ascii() {
            self.gfx.line(r.x + 1.0, y, r.right() - 1.0, y, self.theme.line, 1.0);
        }
    }

    /// `[ words ]` on the right, for the pages. Gives its left end.
    pub(super) fn typed_button(&mut self, right: f32, cy: f32, words: &str, hit: PageHit, ink: Color) -> f32 {
        let w = self.choice_w(words);
        self.worded(right - w, cy, words, Hit::Page(hit), ink);
        right - w
    }
}

pub(super) fn still() -> motion::Config {
    motion::Config { enabled: false, speed: 1.0 }
}

fn typed_hint(h: &Hit) -> Option<&'static str> {
    Some(match h {
        Hit::Back => "Back",
        Hit::Fwd => "Forward",
        Hit::Reload => "Reload",
        Hit::Sidebar => "Narrow sidebar",
        Hit::NewTab => "New tab",
        Hit::Star => "Bookmark",
        Hit::SiteInfo => "Site settings",
        Hit::WorkspaceAdd => "New workspace",
        Hit::Mem => "Control",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mark_grows_with_the_weight() {
        let marks: String = [10u64, 120, 300, 700, 2000].iter().map(|mb| weigh(mb << 20)).collect();
        assert_eq!(marks, ":=*#@");
    }
}
