//! The Sundial look, drawn: the ground things stand on, the start page that is the dial, tabs as high as their memory, and the controls.

use super::{
    gfx::Face,
    sun::{Light, Sun},
    theme::Color,
    *,
};

const FIELD_H: f32 = 50.0;
pub(super) const TILE_H: f32 = 58.0;
const TILE_GAP: f32 = 16.0;
/// How far from the edge the hours are painted.
const RIM: f32 = 26.0;

/// How high things stand.
pub(super) const CARD: f32 = 17.0;
pub(super) const MENU: f32 = 13.0;
const NOTE: f32 = 7.0;
const CHOICE: f32 = 3.0;
const CHOSEN: f32 = 6.0;
const BUTTON: f32 = 4.0;

/// A name in capitals, as the other looks have it, in plain writing. A short one is an abbreviation.
pub(super) fn natural(s: &str) -> String {
    if s.chars().count() < 4 || s.chars().any(char::is_lowercase) {
        return s.to_string();
    }
    let mut c = s.chars();
    c.next().into_iter().chain(c.flat_map(char::to_lowercase)).collect()
}

struct Dial {
    size: f32,
    x: f32,
    /// The middle of the figures.
    mid: f32,
    under: f32,
}

impl Inner {
    pub(super) fn sun(&self) -> Option<Rc<Sun>> {
        self.look.sun.clone()
    }

    /// A new look, put on whole.
    pub(super) fn wear(&mut self, look: Look) {
        self.gfx.set_sun(look.sun.clone());
        self.theme = look.theme;
        self.look = look;
        self.on = On::Floor;
    }

    /// The light in an opening, on a tab: the white face needs a deeper one.
    pub(super) fn live_on(&self, lit: bool) -> Color {
        self.look.sun.as_ref().map_or(self.look.theme.accent, |s| match (lit, s.chosen) {
            (true, Some((_, ink))) => ink,
            (true, None) => s.card.live,
            _ => s.wall.live,
        })
    }

    /// A sound, or a voice. What is switched off is not live.
    pub(super) fn sound_ink(&self, t: &UiTab, lit: bool) -> Color {
        let p = self.look.sun.as_ref().map(|s| if lit { s.card } else { s.wall });
        p.map_or(self.look.theme.dim, |p| if t.muted { p.dim } else { self.live_on(lit) })
    }

    /// From here on things stand on this. Gives back what they stood on.
    pub(super) fn stand(&mut self, on: On) -> On {
        let was = std::mem::replace(&mut self.on, on);
        if let Some(s) = self.look.sun.clone() {
            let t = s.theme(match on {
                On::Wall => &s.wall,
                On::Card => &s.card,
                _ => &s.floor,
            });
            self.look.theme = t;
            self.theme = t;
        }
        was
    }

    pub(super) fn upon(&mut self, on: On, draw: impl FnOnce(&mut Inner)) {
        let was = self.stand(on);
        draw(self);
        self.stand(was);
    }

    /// The light has moved since the last picture.
    pub(super) fn turn_light(&mut self, s: &UiState) {
        let Some(sun) = &self.look.sun else { return };
        if (hour_now() - sun.hour).abs() < 0.0001 {
            return;
        }
        let new = Rc::new(style::sun_of(&s.settings, s.dark));
        let same = (new.wall, new.floor, new.card) == (sun.wall, sun.floor, sun.card);
        self.gfx.set_sun(Some(new.clone()));
        self.look.sun = Some(new);
        self.stand(On::Floor);
        if !same {
            self.make_brushes();
        }
    }

    /// The sidebar and the toolbar stand in front of the page, and their shadow lies on it.
    pub(super) fn shade_of_walls(&self, s: &UiState) {
        let Some(sun) = &self.look.sun else { return };
        let (x, y) = sun.light.cast(11.0);
        let (w, h) = self.size_dip();
        let top = if self.look.kind.top_toolbar() { self.metrics().top() } else { 0.0 };
        if top > 0.0 {
            self.gfx.fill(R::new(0.0, top, w, y * 0.9), sun.floor.cast);
        }
        if let Some(sb) = self.sidebar() {
            let right = s.settings.sidebar_side == "right";
            if self.side_slide < 0.01 {
            } else if x > 0.0 && !right {
                self.gfx.fill(R::new(sb.right(), top, x, h - top), sun.floor.cast);
            } else if x < 0.0 && right {
                self.gfx.fill(R::new(sb.x + x, top, -x, h - top), sun.floor.cast);
            }
        }
    }

    /// A card, over the page as well. False in the other looks.
    pub(super) fn sheet(&mut self, r: R, h: f32, a: f32) -> bool {
        let Some(shape) = self.gfx.sheet_hull(r, h) else { return false };
        self.gfx.sheet(r, h, a);
        // The window's cut-out is whole pixels, and so is the card: a hair less, or it rounds up to one more.
        let r = self.gfx.snap(r).inset(0.01, 0.01);
        self.floats.push((r, 0.0));
        self.sheets.push(shape);
        true
    }

    pub(super) fn note_sheet(&mut self, r: R) -> bool {
        self.sheet(r, NOTE, 1.0)
    }

    fn dial(&self, st: R) -> Dial {
        let lo = &self.look;
        let size = if lo.clock_size > 0 { lo.clock_size as f32 } else { (st.w * 0.165).clamp(96.0, 190.0).min(st.h * 0.3) };
        let x = st.x + (st.w * 0.09).max(RIM + 18.0);
        if !lo.clock {
            return Dial { size, x, mid: st.y + st.h * 0.2, under: st.y + st.h * 0.24 };
        }
        let mid = st.y + st.h * 0.155 + size * 0.38;
        Dial { size, x, mid, under: mid + size * 0.36 + 34.0 }
    }

    pub(super) fn sun_geometry(&self, s: &UiState) -> NtpGeo {
        let st = R::new(s.stage.0, s.stage.1, s.stage.2, s.stage.3);
        let d = self.dial(st);
        let w = (st.right() - RIM - 24.0 - d.x).min(660.0).min(st.w * 0.82).max(220.0);
        let cells = dial_cells(s);
        let want = if self.look.dial_cols > 0 { self.look.dial_cols as usize } else if w >= 560.0 { 6 } else if w >= 400.0 { 4 } else { 3 };
        let cols = want.clamp(1, 10);
        let cell_w = (w - TILE_GAP * (cols as f32 - 1.0)) / cols as f32;
        let grid = DialGrid::Typed { cols, cell_w, n: cells.len(), x0: d.x, row_h: TILE_H + TILE_GAP + 2.0, gap: TILE_GAP };
        let hint = if cells.iter().any(|c| matches!(c, Cell::Sugg(_))) { 24.0 } else { 0.0 };
        let field_h = if self.look.ntp_search { FIELD_H + 26.0 } else { 0.0 };
        let n = s.spots.len().min(if w >= 560.0 { 3 } else { 2 });
        let spots_h = if n > 0 { hint + SPOT_HEAD + SPOT_H } else { 0.0 };
        let need = field_h + grid.height() + RIM + 14.0;
        let lowest = |more: f32| st.bottom() - need - more;
        let usual = st.y + st.h * if self.look.clock { 0.51 } else { 0.3 };
        let least = d.under + 34.0;
        let fits = lowest(spots_h) >= least;
        let y = usual.min(lowest(if fits { spots_h } else { 0.0 })).max(least);
        let field = R::new(d.x, y, w, FIELD_H);
        let top = y + field_h;
        let sw = (w - TILE_GAP * (n.max(1) as f32 - 1.0)) / n.max(1) as f32;
        let sy = top + grid.height() + hint + SPOT_HEAD;
        let spots = (0..if fits { n } else { 0 }).map(|k| R::new(d.x + k as f32 * (sw + TILE_GAP), sy, sw, SPOT_H)).collect();
        NtpGeo { field, grid, top, cells, spots }
    }

    pub(super) fn sun_ntp(&mut self, st: R, s: &UiState) {
        let Some(sun) = self.sun() else { return };
        self.draw_wallpaper(st);
        let lo = self.look.clone();
        let th = lo.theme;
        let photo = lo.ntp_bg == style::NtpBg::Wallpaper && self.wallpaper.is_some();
        let (ink, dim, cast) = if photo { (sun.card.base, sun.card.base, Color(0.0, 0.0, 0.0, 0.45)) } else { (th.text, th.dim, sun.floor.cast) };
        let d = self.dial(st);
        let geo = self.sun_geometry(s);
        let t = self.motion.enter(Id::Named("ntp1"), Prop::Opacity, 0.0, 1.0, 260, Ease::OutQuint);
        if lo.clock {
            self.draw_dial_clock(st, &d, &sun, (ink, dim, cast), photo, t);
        }
        let now = local_now();
        let date = now.date(lo.date_fmt).replace(',', "");
        if !date.is_empty() {
            self.gfx.text_own(&date, R::new(d.x + 2.0, d.under - 12.0, geo.field.w, 24.0), lo.font(16.0, 400), ink);
        }
        if !lo.greeting.is_empty() {
            self.gfx.text_own(&lo.greeting, R::new(d.x + 2.0, d.mid - d.size * 0.36 - 38.0, geo.field.w, 24.0), lo.font(16.0, 400), ink);
        }
        if let Some(tab) = s.active_tab().filter(|t| t.private) {
            self.gfx.text(&private_line(tab.burn), R::new(d.x + 2.0, geo.field.y - 26.0, geo.field.w, 20.0), lo.font(13.0, 600), ink);
        }
        if lo.clock && st.w >= 830.0 {
            self.sun_facts(st, s, ink, dim);
        }
        if lo.ntp_search {
            let on = unsafe { GetFocus() } == self.ntp_edit;
            let f = geo.field;
            self.gfx.sink(f, 5.0, 1.0, 0.0, th.accent);
            if on {
                self.gfx.outline(f, th.text, 1.5);
            }
            self.gfx.icon("search", f.x + 18.0, f.y + (f.h - 18.0) / 2.0, 18.0, th.dim);
            if wide_text(self.ntp_edit).is_empty() && !on {
                self.gfx.text("Search the web or type an address", R::new(f.x + 52.0, f.y, f.w - 140.0, f.h), lo.font(16.0, 400), th.dim);
            }
            let kf = lo.font(13.0, 400).align(Align::Right);
            self.gfx.text("Ctrl L", R::new(f.right() - 78.0, f.y, 60.0, f.h), kf, th.dim);
            self.hit(f, Hit::NtpSearch);
        }
        self.draw_dial(s, 1.0);
        self.draw_spots(s, &geo.spots, 1.0);
        self.gfx.set_ray(None);
    }

    /// The figures, and between them the peg whose shadow is the hand.
    fn draw_dial_clock(&mut self, st: R, d: &Dial, sun: &Sun, (ink, dim, cast): (Color, Color, Color), photo: bool, t: f32) {
        let lo = self.look.clone();
        let th = lo.theme;
        let now = local_now();
        let face = if lo.clock_display_face { Face::Cond } else { Face::Ui };
        let f = Font { face, ..Font::ui(d.size, 600) };
        let (hh, mm) = (now.hour(lo.clock_24h), format!("{:02}", now.m));
        self.gfx.tell(|| access::Note::Text(R::new(d.x, d.mid - d.size * 0.5, d.size * 2.4, d.size), format!("{hh}:{mm}")));
        self.gfx.hush(true);
        let (wa, wb) = (self.gfx.measure_own(&hh, f), self.gfx.measure_own(&mm, f));
        let (gap, peg) = (d.size * 0.30, (d.size * 0.115).round());
        let (px, py) = (d.x + wa + gap / 2.0, d.mid);
        let peg_r = self.gfx.snap(R::new(px - peg / 2.0, py - peg / 2.0, peg, peg));
        // Where a shadow from the peg leaves the wall.
        let leaves = |dx: f32, dy: f32| {
            let across = if dx > 0.001 { (st.right() - RIM - px) / dx } else if dx < -0.001 { (st.x + RIM - px) / dx } else { 1.0e9 };
            let k = across.min((st.bottom() - RIM - py) / dy);
            (px + dx * k, py + dy * k)
        };
        let l = sun.light;
        let (ex, ey) = leaves(l.x, l.y);
        let far = ((ex - px).hypot(ey - py) - 22.0).max(0.0) * t;
        self.gfx.clip(st);
        self.gfx.throws_wide(peg_r, l.x * far, l.y * far, cast);
        if !photo {
            self.gfx.set_ray(Some((peg_r, far / l.len)));
        }
        let from = sun.first_hour(lo.sun_clock);
        let near_h = (sun.hour - from as f32).rem_euclid(24.0);
        for i in 0..=12u32 {
            let (hx, hy) = Light::way(i as f32 / 6.0 - 1.0);
            let (x, y) = leaves(hx, hy);
            let near = lo.sun_clock && (near_h - i as f32).abs() < 0.5;
            let hour = (from + i) % 24;
            let hour = if lo.clock_24h { hour } else { (hour + 11) % 12 + 1 };
            let hf = Font::ui(if near { 19.0 } else { 14.0 }, if near { 600 } else { 400 }).align(Align::Center);
            self.gfx.text_own(&hour.to_string(), R::new(x - 20.0, y - 14.0, 40.0, 28.0), hf, if near { ink } else { dim });
        }
        let at = |x: f32, w: f32, dx: f32, dy: f32| R::new(x + dx, d.mid - d.size * 0.7 + dy, w + d.size * 0.1, d.size * 1.4);
        let (bx, deep) = (d.x + wa + gap, 15.0 * l.len * t);
        let mut k = deep;
        while k > 0.0 && !photo {
            let (dx, dy) = (l.x * k, l.y * k);
            self.gfx.text_own(&hh, at(d.x, wa, dx, dy), f, cast);
            self.gfx.text_own(&mm, at(bx, wb, dx, dy), f, cast);
            k -= 1.0;
        }
        let digits = if sun.night || photo { sun.card.base } else { th.text };
        self.gfx.text_own(&hh, at(d.x, wa, 0.0, 0.0), f, digits);
        self.gfx.text_own(&mm, at(bx, wb, 0.0, 0.0), f, digits);
        self.gfx.fill(peg_r, sun.live);
        let sx = bx + wb + d.size * 0.07;
        if lo.clock_seconds {
            self.gfx.text_own(&format!("{:02}", now.s), R::new(sx, d.mid + d.size * 0.12, d.size * 0.5, d.size * 0.26), Font { face: Face::Cond, ..Font::ui(d.size * 0.2, 600) }, dim);
        }
        if !lo.clock_24h {
            self.gfx.text_own(now.suffix(), R::new(sx, d.mid - d.size * 0.38, d.size * 0.5, d.size * 0.26), Font { face: Face::Cond, ..Font::ui(d.size * 0.2, 600) }, dim);
        }
        self.gfx.unclip();
        self.gfx.hush(false);
    }

    fn sun_facts(&mut self, st: R, s: &UiState, ink: Color, dim: Color) {
        let lo = self.look.clone();
        let w = 196.0;
        let x = st.right() - st.w * 0.085 - w;
        let mut y = st.y + st.h * 0.155 - 4.0;
        let open = s.tabs.iter().filter(|t| !t.agent).count();
        let asleep = s.tabs.iter().filter(|t| !t.agent && matches!(t.status, "asleep" | "off")).count();
        let blocked = s.privacy_today.unwrap_or_default().blocked();
        let mem = s.mem.map(|(b, _)| mem_label(b));
        let facts = [
            (group_digits(blocked), "ads and trackers never got in today".to_string()),
            (mem.unwrap_or_else(|| "—".into()), format!("{open} tab{} · {asleep} asleep", if open == 1 { "" } else { "s" })),
        ];
        let small = lo.font(14.0, 400);
        for (big, words) in facts {
            self.gfx.text_own(&big, R::new(x, y, w, 34.0), lo.big_num, ink);
            let lines = self.gfx.lines(&words, small, w).max(1) as f32;
            self.gfx.text_wrap(&words, R::new(x, y + 34.0, w, lines * 18.0 + 2.0), small, dim);
            y += 34.0 + lines * 18.0 + 14.0;
        }
    }

    pub(super) fn sun_tile(&mut self, r: R, n: usize, name: &str, url: &str, plus: bool, hov: f32, a: f32) {
        let lo = self.look.clone();
        let th = lo.theme;
        let Some(sun) = lo.sun.clone() else { return };
        let photo = lo.ntp_bg == style::NtpBg::Wallpaper && self.wallpaper.is_some();
        if plus {
            if hov > 0.02 {
                self.gfx.lift(r, BUTTON * hov, th.hover.alpha(hov));
            }
            self.gfx.text("Add a site", R::new(r.x + 12.0, r.bottom() - 30.0, r.w - 14.0, 20.0), lo.font(13.0, 400), if photo { sun.card.base } else { th.dim });
            return;
        }
        // The first ones are the ones that are used: they stand highest.
        let high = (13.0 - n as f32 * 2.4).max(3.0);
        self.gfx.lift(r, high, th.raise.mix(th.hover, hov).alpha(a.max(0.62)));
        let host = speeddial::host_of(url);
        let words = a.clamp(0.0, 1.0);
        let mut ty = r.bottom() - 30.0;
        if lo.show_favicons
            && let Some(b) = self.fav_png(&host, true).and_then(|p| self.gfx.bitmap(super::site_key(&host), &p))
        {
            self.gfx.draw_bitmap(&b, R::new(r.x + 12.0, r.y + 10.0, 16.0, 16.0), words);
            ty = r.bottom() - 28.0;
        }
        let name = if name.is_empty() { host.as_str() } else { name };
        self.gfx.text_own(name, R::new(r.x + 12.0, ty, r.w - 18.0, 20.0), lo.font(13.0, 600), th.text);
    }

    /// The block a tab is.
    pub(super) fn sun_tab(&mut self, t: &UiTab, r: R, s: &UiState, hov: f32, alpha: f32) {
        let Some(sun) = self.sun() else { return };
        let th = self.look.theme;
        let active = t.id == s.active;
        let asleep = matches!(t.status, "asleep" | "off" | "crashed");
        let pressed = self.press.as_ref() == Some(&Hit::Tab(t.id));
        let high = sun.stands(self.tab_mem.get(&t.id).copied().unwrap_or(40 << 20), asleep && !active);
        let want = if pressed { high.min(0.8) } else { high.max(hov * 2.0) };
        let h = self.motion.tween(Id::Tab(t.id), Prop::H, want, 170, Ease::OutCubic);
        let on = self.motion.tween(Id::Tab(t.id), Prop::Progress, if active { 1.0 } else { 0.0 }, 120, Ease::OutCubic);
        if on > 0.99 {
            self.gfx.lift(r, h.max(1.5), th.pill.alpha(alpha));
        } else if on > 0.01 {
            self.gfx.lift(r, h, th.raise.mix(th.pill, on).alpha(alpha));
        } else if h > 0.05 {
            self.gfx.lift(r, h, th.raise.mix(th.hover, hov).alpha(alpha * if asleep { hov.max(0.1) } else { 1.0 }));
        }
    }

    /// A site that is in every workspace. It lies flat until it has a page.
    pub(super) fn sun_pin(&mut self, r: R, tab: u64, lit: bool, hov: f32) {
        let Some(sun) = self.sun() else { return };
        let th = self.look.theme;
        let high = self.tab_mem.get(&tab).map_or(0.0, |b| sun.stands(*b, false)).max(if lit { 2.0 } else { hov * 2.0 });
        if high > 0.05 {
            self.gfx.lift(r, high, if lit { th.pill } else { th.raise.mix(th.hover, hov) });
        }
    }

    /// Something makes a sound: an opening with three bars of light.
    pub(super) fn sun_bars(&self, cx: f32, cy: f32, c: Color) {
        for (n, h) in [5.0, 10.0, 7.0].into_iter().enumerate() {
            self.gfx.fill(self.gfx.snap(R::new(cx - 6.5 + n as f32 * 5.0, cy + 5.0 - h, 3.0, h)), c);
        }
    }

    /// One of a few: the chosen one has the white face and stands higher. On a card, where all is white, it is the dark one.
    pub(super) fn sun_choice(&mut self, r: R, label: &str, on: bool, hit: Hit) {
        let Some(sun) = self.sun() else { return };
        let th = self.look.theme;
        let hov = self.is_hover(&hit);
        let card = self.on == On::Card;
        let pressed = self.press.as_ref() == Some(&hit);
        let (face, ink, h) = match (on, card) {
            (true, true) => (sun.card.ink, sun.card.base, BUTTON),
            (true, false) => (th.pill, th.pill_ink, CHOSEN),
            (false, true) => (if hov { sun.card.hover.mix(sun.card.ink, 0.06) } else { sun.card.hover }, th.text, CHOICE),
            (false, false) => (if hov { th.hover } else { th.raise }, th.text, CHOICE),
        };
        self.gfx.lift(r, if pressed { 0.8 } else { h }, face);
        let f = self.look.font(13.0, if on { 600 } else { 400 }).align(Align::Center);
        self.gfx.text(label, r, f, ink);
        self.hit(r, hit);
    }

    pub(super) fn sun_button(&mut self, r: R, label: &str, hit: Hit, primary: bool, a: f32) {
        let Some(sun) = self.sun() else { return };
        let th = self.look.theme;
        let hov = self.is_hover(&hit);
        let hb = self.motion.hover(Self::button_id(&hit), if hov { 1.0 } else { 0.0 }).min(1.0);
        let pressed = self.press.as_ref() == Some(&hit);
        let card = self.on == On::Card;
        let (face, ink, h) = match (primary, card) {
            (true, true) => (sun.live.mix(sun.on_live, 0.12 * hb), sun.on_live, BUTTON),
            (true, false) => (if sun.chosen.is_some() { th.pill } else { th.pill.mix(sun.card.hover, hb) }, th.pill_ink, CHOSEN),
            (false, true) => (sun.card.hover.mix(sun.card.ink, 0.07 * hb), th.text, CHOICE),
            (false, false) => (th.raise.mix(th.hover, hb), th.text, BUTTON),
        };
        self.gfx.lift(r, if pressed { 0.8 } else { h }, face.alpha(a));
        let f = self.look.font(13.0, if primary { 600 } else { 400 }).align(Align::Center);
        self.gfx.text(label, r, f, ink.alpha(a));
        self.hit(r, hit);
    }

    /// A slot with a shutter: pushed aside, it shows the opening.
    pub(super) fn sun_switch(&mut self, r: R, on: bool, key: &'static str, a: f32, hit: Option<Hit>) {
        let Some(sun) = self.sun() else { return };
        let r = R::new(r.right() - 46.0, r.y + r.h / 2.0 - 12.0, 46.0, 24.0);
        let t = self.motion.tween(Id::Chip(key), Prop::Progress, if on { 1.0 } else { 0.0 }, 160, Ease::OutCubic);
        self.gfx.sink(r, 3.0, a, 0.56 * t, sun.live);
        let hov = hit.as_ref().is_some_and(|h| self.is_hover(h));
        let p = if self.on == On::Card { sun.card } else { sun.floor };
        let face = if self.on == On::Card { sun.card.face } else if hov { p.hover } else { p.face };
        self.gfx.lift(R::new(r.x + 3.0 + 20.0 * t, r.y + 3.0, 20.0, 18.0), CHOICE, face.alpha(a));
        if let Some(h) = hit {
            self.hit(r.inset(-4.0, -4.0), h);
        }
    }

    /// How far something is: a groove that fills with light.
    pub(super) fn sun_meter(&self, r: R, p: f32, rests: bool, a: f32) -> bool {
        let Some(sun) = &self.look.sun else { return false };
        self.gfx.sink(r, 2.0, a, p.clamp(0.0, 1.0), if rests { self.look.theme.dim } else { sun.live });
        true
    }

    /// One way to lay the window out, as a small window.
    pub(super) fn sun_layout(&mut self, r: R, kind: &str, label: &str, on: bool, hit: Hit) {
        let Some(sun) = self.sun() else { return };
        let th = self.look.theme;
        self.gfx.tell(|| access::Note::Choice(on));
        let hov = self.is_hover(&hit);
        let (face, ink) = if on { (th.pill, th.pill_ink) } else { (if hov { th.hover } else { th.raise }, th.text) };
        self.gfx.lift(r, if on { CHOSEN } else { CHOICE }, face);
        let a = R::new(r.x + 14.0, r.y + 12.0, r.w - 28.0, r.h - 46.0);
        let (bar, strip) = ((a.h * 0.17).round(), (a.w * 0.26).round());
        self.gfx.fill(a, sun.floor.base);
        let wall = |r: R| self.gfx.fill(r, sun.wall.base.mix(sun.wall.ink, 0.12));
        if kind != "vertical" {
            wall(R::new(a.x, a.y, a.w, bar * if kind == "horizontal" { 2.0 } else { 1.0 }));
        }
        if kind != "horizontal" {
            wall(R::new(a.x, a.y, strip, a.h));
        }
        let lit = |r: R| self.gfx.fill(r, sun.card.base);
        match kind {
            "horizontal" => lit(R::new(a.x + 5.0, a.y + 3.0, strip * 0.8, bar - 4.0)),
            _ => lit(R::new(a.x + 5.0, a.y + bar + 6.0, strip - 10.0, bar - 4.0)),
        }
        self.gfx.outline(self.gfx.snap(a), sun.wall.ink.alpha(0.35), 1.0);
        let f = self.look.font(13.0, if on { 600 } else { 400 }).align(Align::Center);
        self.gfx.text(label, R::new(r.x, r.bottom() - 28.0, r.w, 20.0), f, ink);
        self.hit(r, hit);
    }

    pub(super) fn sun_slider(&self, track: R, cy: f32, p: f32, dim: bool) {
        let Some(sun) = self.sun() else { return };
        let plane = if self.on == On::Card { sun.card } else { sun.floor };
        self.gfx.sink(R::new(track.x, cy - 4.0, track.w, 8.0), 2.0, 1.0, p, if dim { plane.dim } else { sun.live });
        let face = if self.on == On::Card { plane.hover } else { plane.face };
        self.gfx.lift(R::new(track.x + track.w * p - 6.0, cy - 10.0, 12.0, 20.0), if dim { 1.5 } else { BUTTON }, face);
    }

    /// One colour of wall, as a piece of it.
    pub(super) fn sun_wall(&mut self, r: R, name: &str, wall: Option<&str>, on: bool, hit: Hit) {
        let Some(sun) = self.sun() else { return };
        self.gfx.tell(|| access::Note::Choice(on));
        let hov = self.is_hover(&hit);
        let face = wall.map_or(if hov { sun.floor.hover } else { sun.floor.face }, sun::swatch);
        let ink = if wall.is_some() { Color(0.13, 0.08, 0.08, 1.0) } else { self.look.theme.text };
        self.gfx.lift(r, if on { CHOSEN + 2.0 } else { CHOICE + if hov { 1.0 } else { 0.0 } }, face);
        self.gfx.text(name, r, self.look.font(12.5, if on { 600 } else { 400 }).align(Align::Center), ink);
        if on {
            self.gfx.outline(self.gfx.snap(r), self.look.theme.text, 1.5);
        }
        self.hit(r, hit);
    }

    /// The look, small: a dial on the rose wall. Drawn the same whatever look is on.
    pub(super) fn sun_thumb(&mut self, t: R, name: &str, on: bool) {
        let th = self.theme;
        let sun = Rc::new(Sun::of(&sun::Ask { wall: "rosa", accent: "", hour: 8.4, night: false, clock: true, edges: false, tall: true }));
        self.gfx.set_sun(Some(sun.clone()));
        let big = t.h > 90.0;
        let size = if big { (t.w * 0.34).min(t.h * 0.46) } else { 27.0 };
        let f = Font { face: Face::Cond, ..Font::ui(size, 600) };
        self.gfx.clip(t);
        self.gfx.plane(t, On::Floor);
        self.gfx.hush(true);
        let (hh, mm) = ("08", "23");
        let (wa, gap, peg) = (self.gfx.measure_own(hh, f), size * 0.34, (size * 0.14).round().max(3.0));
        let (x, mid) = (t.x + if big { t.w * 0.09 } else { 8.0 }, t.y + if big { t.h * 0.3 } else { 19.0 });
        let l = sun.light;
        let peg_r = self.gfx.snap(R::new(x + wa + (gap - peg) / 2.0, mid - peg / 2.0, peg, peg));
        let far = t.w + t.h;
        self.gfx.throws_wide(peg_r, l.x * far, l.y * far, sun.floor.cast);
        self.gfx.set_ray(Some((peg_r, far / l.len)));
        let at = |x: f32, dx: f32, dy: f32| R::new(x + dx, mid - size * 0.7 + dy, size * 1.4, size * 1.4);
        let mut d = size * 0.10 * l.len;
        while d >= 0.0 {
            let c = if d < 0.6 { sun.floor.ink } else { sun.floor.cast };
            let d2 = if d < 0.6 { 0.0 } else { d };
            self.gfx.text_own(hh, at(x, l.x * d2, l.y * d2), f, c);
            self.gfx.text_own(mm, at(x + wa + gap, l.x * d2, l.y * d2), f, c);
            d = if d < 0.6 { -1.0 } else { (d - 0.7).max(0.0) };
        }
        self.gfx.fill(peg_r, sun.live);
        self.gfx.hush(false);
        if big {
            let wide = t.w * 0.82;
            self.gfx.sink(R::new(x, t.y + t.h * 0.62, wide, t.h * 0.12), 2.5, 1.0, 0.0, sun.live);
            for n in 0..3 {
                let w = (wide - 16.0) / 3.0;
                self.gfx.lift(R::new(x + n as f32 * (w + 8.0), t.y + t.h * 0.81, w, t.h * 0.11), 5.0 - n as f32 * 1.6, sun.floor.face);
            }
        }
        self.gfx.set_ray(None);
        self.gfx.unclip();
        self.gfx.relief = None;
        self.gfx.text(name, R::new(t.x + 8.0, t.bottom() - 19.0, t.w - 12.0, 16.0), self.look.font(10.5, 600), sun.floor.ink);
        let (r, c, w) = if on { (t.inset(-3.0, -3.0), th.text, 2.0) } else { (t, th.line, 1.0) };
        self.gfx.outline(r, c, w);
    }

    /// Where you type.
    pub(super) fn sun_field(&self, r: R, deep: f32, on: bool) -> bool {
        if self.look.sun.is_none() {
            return false;
        }
        self.gfx.sink(r, deep, 1.0, 0.0, self.look.theme.accent);
        if on {
            self.gfx.outline(self.gfx.snap(r), self.look.theme.text, 1.5);
        }
        true
    }
}
