//! Passwords on screen: the list under a login field, the card that asks to save, and the Passwords page.

use super::gfx::{Align, R};
use super::pages::{PageHit, bm_search_rect, close_button, column, empty_state, group_label, outline_button, row_action, rows_card, site_icon, title_block};
use super::{Hit, Inner, UiState, float_col};
use crate::logins::Secret;

#[derive(Clone, Debug)]
pub struct UiFill {
    /// The page's part of the window.
    pub pane: (f32, f32, f32, f32),
    /// Where the field is. None: in a frame that does not know.
    pub field: Option<(f32, f32, f32, f32)>,
    pub site: String,
    pub rows: Vec<(u64, String, String)>,
    pub strong: bool,
}

#[derive(Clone, Debug)]
pub struct UiLogin {
    pub id: u64,
    pub host: String,
    pub user: String,
    pub short: bool,
    pub reused: bool,
}

#[derive(Clone, Debug, Default)]
pub struct LoginView {
    pub rows: Vec<UiLogin>,
    pub never: Vec<String>,
    /// Windows will not open the file.
    pub sealed: bool,
    pub shown: Option<(u64, Secret)>,
    /// Nothing can ask before a password shows.
    pub no_hello: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoginHit {
    Card,
    Pick(u64),
    Strong,
    All,
    Save,
    NotNow,
    Never,
}

const ROW: f32 = 44.0;
const FOOT: f32 = 34.0;

fn named(user: &str) -> String {
    if user.is_empty() { crate::lang::t("No name").into_owned() } else { user.into() }
}

fn hover_row(i: &mut Inner, r: R, h: LoginHit) {
    let h = Hit::Login(h);
    if i.is_hover(&h) {
        i.gfx.round(r.inset(4.0, 2.0), i.look.r_sm, i.theme.hover);
    }
    i.hit(r, h);
}

pub fn draw_fill(i: &mut Inner, s: &UiState) {
    let Some(f) = s.fill.as_ref().filter(|_| !s.full && s.panel == "none") else { return };
    let lo = i.look.clone();
    let th = lo.theme;
    let head = if f.field.is_none() { 30.0 } else { 0.0 };
    let h = 6.0 + head + (f.rows.len() + f.strong as usize) as f32 * ROW + 1.0 + FOOT + 4.0;
    let (px, py, pw, ph) = f.pane;
    let card = match f.field {
        Some((x, y, w, fh)) => {
            let w = w.clamp(260.0, 360.0).min(pw - 16.0);
            let below = y + fh + 6.0;
            let y = if below + h <= py + ph - 8.0 { below } else { (y - h - 6.0).max(py + 8.0) };
            R::new(x.min(px + pw - w - 8.0).max(px + 8.0), y, w, h)
        }
        None => R::new(px + ((pw - 320.0) / 2.0).max(8.0), py + 12.0, 320.0_f32.min(pw - 16.0), h),
    };
    i.float_card(card, 1.0);
    i.hit(card, Hit::Login(LoginHit::Card));
    let mut y = card.y + 6.0;
    if head > 0.0 {
        i.gfx.text_own(&f.site, R::new(card.x + 16.0, y, card.w - 32.0, head), lo.font(12.0, 600), th.dim);
        y += head;
    }
    if f.strong {
        let r = R::new(card.x, y, card.w, ROW);
        hover_row(i, r, LoginHit::Strong);
        i.gfx.icon("key", r.x + 16.0, r.y + 14.0, 16.0, th.text);
        i.gfx.text("Use a strong password", R::new(r.x + 44.0, r.y + 5.0, r.w - 56.0, 18.0), lo.font(13.0, 600), th.text);
        i.gfx.text("Lumen makes it and remembers it", R::new(r.x + 44.0, r.y + 22.0, r.w - 56.0, 16.0), lo.font(11.5, 400), th.faint);
        y += ROW;
    }
    for (id, user, host) in &f.rows {
        let r = R::new(card.x, y, card.w, ROW);
        hover_row(i, r, LoginHit::Pick(*id));
        let from = if host.is_empty() { &f.site } else { host };
        site_icon(i, R::new(r.x + 15.0, r.y + 13.0, 18.0, 18.0), from);
        i.gfx.text_own(&named(user), R::new(r.x + 44.0, r.y + 5.0, r.w - 56.0, 18.0), lo.font(13.0, 600), th.text);
        i.gfx.text_own(from, R::new(r.x + 44.0, r.y + 22.0, r.w - 56.0, 16.0), lo.font(11.5, 400), th.faint);
        y += ROW;
    }
    i.gfx.line(card.x + 1.0, y, card.right() - 1.0, y, th.line, 1.0);
    let r = R::new(card.x, y + 1.0, card.w, FOOT);
    hover_row(i, r, LoginHit::All);
    i.gfx.text("All passwords", R::new(r.x + 16.0, r.y, r.w - 32.0, r.h), lo.font(12.0, 500), th.dim);
}

/// Where a site's own question goes, and never over one.
pub fn draw_ask(i: &mut Inner, s: &UiState, sb: R, foot: f32) {
    let Some((host, user, change)) = s.login_ask.as_ref().filter(|_| s.prompt.is_none() && s.handoff.is_none()) else { return };
    let lo = i.look.clone();
    let th = lo.theme;
    let (x, w) = float_col(sb, i.cards_right());
    let h = if *change { 118.0 } else { 146.0 };
    let card = R::new(x, sb.bottom() - foot - h, w, h);
    i.float_card(card, 1.0);
    i.hit(card, Hit::Login(LoginHit::Card));
    let head = if *change { "Change the saved password?" } else { "Save this password?" };
    i.gfx.text(head, R::new(card.x + 14.0, card.y + 10.0, card.w - 28.0, 20.0), lo.font(13.0, 600), th.text);
    site_icon(i, R::new(card.x + 14.0, card.y + 40.0, 18.0, 18.0), host);
    i.gfx.text_own(&named(user), R::new(card.x + 42.0, card.y + 32.0, card.w - 56.0, 18.0), lo.font(12.5, 500), th.text);
    i.gfx.text_own(host, R::new(card.x + 42.0, card.y + 49.0, card.w - 56.0, 16.0), lo.font(11.5, 400), th.faint);
    let bw = (card.w - 32.0) / 2.0;
    let no = R::new(card.x + 12.0, card.y + 76.0, bw, 30.0);
    i.pill_button(no, "Not now", Hit::Login(LoginHit::NotNow), false, 1.0);
    i.pill_button(R::new(no.right() + 8.0, no.y, bw, 30.0), if *change { "Change" } else { "Save" }, Hit::Login(LoginHit::Save), true, 1.0);
    if !change {
        let r = R::new(card.x + 12.0, card.bottom() - 34.0, card.w - 24.0, 26.0);
        let hit = Hit::Login(LoginHit::Never);
        let c = if i.is_hover(&hit) { th.text } else { th.faint };
        i.gfx.text("Never for this site", r, lo.font(12.0, 500).align(Align::Center), c);
        i.hit(r, hit);
    }
}

pub fn open_form(i: &mut Inner, id: Option<u64>, site: &str, user: &str) {
    let (title, pass) = if id.is_some() { ("Edit the password", "New password (empty: keep it)") } else { ("Add a password", "Password (empty: a strong one)") };
    super::form::open_fields(i, title, &[("Site", site, false), ("Name", user, false), (pass, "", true)], super::form::FormAct::Login { id });
}

fn found(q: &str, l: &UiLogin) -> bool {
    let hay = format!("{} {}", l.host, l.user).to_lowercase();
    q.split_whitespace().all(|w| hay.contains(&w.to_lowercase()))
}

pub fn draw_page(i: &mut Inner, st: R, s: &UiState) {
    const H: f32 = 58.0;
    let lo = i.look.clone();
    let th = lo.theme;
    let col = column(st, 760.0);
    let none = LoginView::default();
    let v = s.logins.as_deref().unwrap_or(&none);
    let q = super::wide_text(i.bm_edit).trim().to_string();
    let sr = bm_search_rect(st, lo.s5);
    let top = sr.bottom() + lo.s3;
    let rows: Vec<&UiLogin> = v.rows.iter().filter(|l| found(&q, l)).collect();
    i.gfx.clip(R::new(st.x, top, st.w, st.bottom() - top));
    let mut y = top - i.page.scroll;
    if rows.is_empty() {
        let (icon, head, hint) = if v.sealed {
            ("lock", "Windows will not open the password file", "It was made by another Windows user, or on another PC. Lumen leaves it as it is and saves nothing over it.")
        } else if q.is_empty() {
            ("key", "No passwords yet", "Sign in somewhere and Lumen asks to keep it. Or import the .csv file your old browser or password manager exports.")
        } else {
            ("search", "Nothing matches", "The site and the name are searched, never the password.")
        };
        empty_state(i, R::new(col.x, top + 40.0, col.w, 200.0), icon, head, hint);
        y += 260.0;
    } else {
        let card = rows_card(i, col, y, rows.len(), H);
        for (n, l) in rows.iter().enumerate() {
            let r = R::new(card.x, y + n as f32 * H, card.w, H);
            if r.bottom() < top || r.y > st.bottom() {
                continue;
            }
            site_icon(i, R::new(r.x + 18.0, r.y + (H - 18.0) / 2.0, 18.0, 18.0), &l.host);
            let shown = v.shown.as_ref().filter(|(id, _)| *id == l.id).map(|(_, p)| p);
            let by = r.y + (H - 28.0) / 2.0;
            let mut right = r.right() - 12.0;
            for (label, hit) in [
                ("Delete", PageHit::LoginDelete(l.id)),
                ("Edit", PageHit::LoginEdit(l.id)),
                (if shown.is_some() { "Hide" } else { "Show" }, PageHit::LoginShow(l.id)),
                ("Copy", PageHit::LoginCopy(l.id)),
            ] {
                right = row_action(i, right, by, label, hit);
            }
            if l.reused {
                right = i.tag("Used twice", right - 6.0, r.y + H / 2.0, th.dim) - 6.0;
            }
            if l.short {
                right = i.tag("Short", right - 6.0, r.y + H / 2.0, th.dim) - 6.0;
            }
            let tx = r.x + 48.0;
            let tw = (right - tx - 8.0).max(60.0);
            i.gfx.text_own(&l.host, R::new(tx, r.y + 10.0, tw, 20.0), lo.body_strong, th.text);
            let user = named(&l.user);
            let uw = if shown.is_some() { (i.gfx.measure_own(&user, lo.small) + 2.0).min(tw / 2.0) } else { tw };
            i.gfx.text_own(&user, R::new(tx, r.y + 30.0, uw, 18.0), lo.small, th.dim);
            if let Some(p) = shown {
                i.gfx.text_own(p.show(), R::new(tx + uw + 12.0, r.y + 30.0, tw - uw - 12.0, 18.0), lo.mono_at(12.5, 500), th.text);
            }
        }
        y = card.bottom() + lo.s5;
    }
    if !v.never.is_empty() && q.is_empty() {
        y = group_label(i, col, y, "Never asked about", v.never.len());
        let card = rows_card(i, col, y, v.never.len(), 46.0);
        for (n, site) in v.never.iter().enumerate() {
            let r = R::new(card.x, y + n as f32 * 46.0, card.w, 46.0);
            if r.bottom() < top || r.y > st.bottom() {
                continue;
            }
            let host = crate::logins::host(site);
            site_icon(i, R::new(r.x + 18.0, r.y + 14.0, 18.0, 18.0), host);
            i.gfx.text_own(host, R::new(r.x + 48.0, r.y, r.w * 0.6, 46.0), lo.body, th.text);
            row_action(i, r.right() - 12.0, r.y + 9.0, "Ask again", PageHit::LoginAskAgain(site.clone()));
        }
        y = card.bottom() + lo.s5;
    }
    i.gfx.unclip();
    i.page.max = (y + i.page.scroll - st.bottom() + 30.0).max(0.0);

    let sub = if v.no_hello && !v.rows.is_empty() {
        "Windows Hello is not set up on this PC, so nothing asks before a password shows."
    } else {
        "One file on this PC, sealed by Windows for you. No account, no server."
    };
    title_block(i, col, st.y + lo.s5 + 2.0, "Passwords", sub);
    let focused = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetFocus() } == i.bm_edit;
    i.gfx.clear(sr);
    if !i.sun_field(sr, 3.0, focused) {
        i.gfx.round(sr, lo.round(sr.h), th.raise);
        i.gfx.round_stroke(sr, lo.round(sr.h), if focused { th.text.alpha(0.45) } else { th.line }, if focused { 1.5 } else { 1.0 });
    }
    i.gfx.icon("search", sr.x + 12.0, sr.y + 10.0, 14.0, th.faint);
    if q.is_empty() && !focused {
        i.gfx.text("Search passwords", R::new(sr.x + 34.0, sr.y, sr.w - 44.0, sr.h), lo.body, th.faint);
    }
    i.hit(sr, Hit::Page(PageHit::Find));
    if !v.sealed {
        let f = lo.body.align(Align::Center);
        let mut x = col.right();
        for (label, hit) in [("Export…", PageHit::LoginsOut), ("Import…", PageHit::ImportPasswords), ("Add", PageHit::LoginAdd)] {
            x -= i.gfx.measure(label, f) + 2.0 * lo.s4;
            x = outline_button(i, x, sr.y + 2.0, label, hit, false).x - lo.s2;
        }
    }
    super::pages::draw_flash(i, st);
    close_button(i, st);
}
