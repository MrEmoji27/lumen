//! The drawn question card: a title, a line or two, and the buttons.

use serde_json::json;
use windows::Win32::UI::Input::KeyboardAndMouse::{SetFocus, VK_ESCAPE, VK_RETURN};

use super::{Hit, Inner, gfx::R, send};
use crate::{engine::Ev, extlink};

#[derive(Clone, Debug, PartialEq)]
pub enum ConfirmKind {
    ResetStats,
    External { origin: String, uri: String, remember: bool, scheme: String },
    Replace { path: String, text: String },
    Update { version: String },
    Passwords { path: String, count: usize },
    PasswordFile { path: String, new: usize, had: usize },
    LoginDelete { id: u64, host: String, user: String },
    OtherFile { id: u64, name: String },
    Picture,
    Quit,
    Phrase { phrase: crate::logins::Secret },
    Backup { made: String, marks: usize, spaces: usize },
    Hide { site: String, here: bool, up: bool, down: bool, high: bool },
    Page { aid: u64, host: String, ask: crate::engine::Ask, many: bool },
}

const UPDATE: &str = "Lumen closes, installs it and comes back with your tabs. Private tabs close for good.";
const IMPORT: &str = "Ones you already have stay as they are.";
const PLAIN: &str = "Anyone who opens the file you imported can read every password in it. Delete it?";
const STOP: &str = "Stop this page asking";

fn page_words(text: &str) -> String {
    let t: String = text.chars().take(600).collect();
    if text.chars().count() > 600 { t + "…" } else { t }
}

const PAGE_LINES: usize = 8;
const LINE_H: f32 = 18.0;

pub struct ConfirmCard {
    title: String,
    text: String,
    pub act: ConfirmKind,
    pub rect: R,
    pub buttons: Vec<R>,
}

const PAD: f32 = 14.0;
const BTN_H: f32 = 28.0;
const GAP: f32 = 8.0;

fn buttons_of(act: &ConfirmKind) -> Vec<String> {
    match act {
        ConfirmKind::ResetStats => vec!["Reset".into(), "Cancel".into()],
        ConfirmKind::Quit => vec!["Close anyway".into(), "Cancel".into()],
        ConfirmKind::Replace { .. } => vec!["Replace".into(), "Cancel".into()],
        ConfirmKind::Update { .. } => vec!["Update".into(), "Not now".into()],
        ConfirmKind::Passwords { .. } => vec!["Import".into(), "Cancel".into()],
        ConfirmKind::PasswordFile { .. } => vec!["Delete the file".into(), "Keep it".into()],
        ConfirmKind::LoginDelete { .. } => vec!["Delete".into(), "Cancel".into()],
        ConfirmKind::OtherFile { .. } => vec!["Cancel".into(), "Open anyway".into()],
        ConfirmKind::Backup { .. } => vec!["Bring it in".into(), "Cancel".into()],
        ConfirmKind::Phrase { .. } => vec!["Copy".into(), "Close".into()],
        ConfirmKind::Picture => vec!["What you see".into(), "The whole page".into(), "Choose a part".into(), "Cancel".into()],
        ConfirmKind::Hide { up, down, .. } => {
            let steps = [(true, "Hide it"), (*up, "Bigger"), (*down, "Smaller"), (true, "Cancel")];
            steps.iter().filter(|(on, _)| *on).map(|(_, l)| l.to_string()).collect()
        }
        ConfirmKind::Page { ask, many, .. } => {
            use crate::engine::Ask;
            let mut b: Vec<String> = match ask {
                Ask::Leave => vec!["Leave".into(), "Stay".into()],
                Ask::Alert(_) => vec!["OK".into()],
                _ => vec!["OK".into(), "Cancel".into()],
            };
            if *many && !matches!(ask, Ask::Leave) {
                let at = if matches!(ask, Ask::Alert(_)) { 1 } else { b.len() - 1 };
                b.insert(at, STOP.into());
            }
            b
        }
        ConfirmKind::External { remember, .. } => {
            let mut b = vec!["Open".to_string()];
            if *remember {
                b.push("Always for this site".into());
            }
            b.push("Cancel".into());
            b
        }
    }
}

fn destructive(act: &ConfirmKind, n: usize) -> bool {
    matches!(act, ConfirmKind::ResetStats | ConfirmKind::Replace { .. } | ConfirmKind::PasswordFile { .. } | ConfirmKind::Quit) && n == 0
}

pub fn external_parts(origin: &str, scheme: &str) -> (String, String) {
    extlink::prompt_words(origin, scheme)
}

fn geometry(i: &Inner, act: &ConfirmKind) -> Option<(R, Vec<R>)> {
    let area = i.float_area()?;
    let (x, foath) = super::float_col(area, i.cards_right());
    let labels = buttons_of(act);
    let f = i.look.font(12.5, 600);
    let widths: Vec<f32> = labels.iter().map(|l| if i.look.ascii() { i.choice_w(l) } else { (i.gfx.measure(l, f) + 30.0).max(64.0) }).collect();
    let row = widths.iter().sum::<f32>() + GAP * (labels.len() as f32 - 1.0);
    let page = matches!(act, ConfirmKind::Page { .. } | ConfirmKind::Hide { .. } | ConfirmKind::Picture | ConfirmKind::Quit);
    let w = if page { foath.max(380.0) } else { foath }.max(row + 2.0 * PAD);
    let lines = super::pages::wrap_lines(i, &words(act).1, i.look.font(12.5, 450), w - 2.0 * PAD).len().clamp(1, PAGE_LINES);
    let roomy = matches!(act, ConfirmKind::ResetStats | ConfirmKind::Replace { .. } | ConfirmKind::External { .. })
        || matches!(act, ConfirmKind::Page { ask, .. } if !matches!(ask, crate::engine::Ask::Alert(_) | crate::engine::Ask::Confirm(_)));
    let text_h = (lines as f32 * LINE_H).max(if roomy { 36.0 } else { 0.0 });
    let h = PAD + 14.0 + 8.0 + text_h + 16.0 + BTN_H + PAD;
    let over_page = page.then(|| i.state.as_ref().map(|s| s.stage)).flatten();
    let rect = if let Some((sx, sy, sw, sh)) = over_page {
        let low = matches!(act, ConfirmKind::Hide { high: true, .. });
        R::new(sx + ((sw - w) / 2.0).max(8.0), if low { sy + (sh - h - 24.0).max(16.0) } else { sy + 16.0 }, w, h)
    } else {
        match i.files.as_ref().map(|f| f.rect).filter(|r| r.w > 0.0 && matches!(act, ConfirmKind::Replace { .. })) {
        Some(on) => R::new(on.x + (on.w - w) / 2.0, on.y + (on.h - h) / 2.0, w, h),
        None => R::new(x, area.y + 8.0, w, h),
        }
    };
    let mut buttons: Vec<R> = Vec::new();
    let mut bx = rect.right() - PAD;
    for width in widths.iter().rev() {
        bx -= width;
        buttons.push(R::new(bx, rect.bottom() - PAD - BTN_H, *width, BTN_H));
        bx -= GAP;
    }
    buttons.reverse();
    Some((rect, buttons))
}

pub fn open(i: &mut Inner, act: ConfirmKind) {
    i.close_cards();
    open_over(i, act);
}

fn words(act: &ConfirmKind) -> (String, String) {
    let (title, text) = english(act);
    let pages_own = matches!(act, ConfirmKind::Page { ask, .. } if !matches!(ask, crate::engine::Ask::Leave));
    let text = if pages_own { text } else { crate::lang::t(&text).into_owned() };
    (title, text)
}

fn english(act: &ConfirmKind) -> (String, String) {
    match act {
        ConfirmKind::ResetStats => ("Reset statistics".into(), "Forget every count in the privacy report?".into()),
        ConfirmKind::External { origin, scheme, .. } => external_parts(origin, scheme),
        ConfirmKind::Replace { path, .. } => {
            let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
            ("Replace the file?".into(), format!("{name} is already there. Replacing it cannot be taken back."))
        }
        ConfirmKind::Update { version } => (format!("Update to Lumen {version}?"), UPDATE.into()),
        ConfirmKind::Passwords { count, .. } => (format!("Import passwords: {count}"), IMPORT.into()),
        ConfirmKind::PasswordFile { new, had, .. } => (
            format!("New passwords: {new}"),
            if *had > 0 { format!("Already here, left as they were: {had}. {PLAIN}") } else { PLAIN.into() },
        ),
        ConfirmKind::Backup { made, marks, spaces } => (format!("The backup from {made}"), format!("Bookmarks: {marks}. Workspaces: {spaces}. They are added to yours. Its settings replace yours.")),
        ConfirmKind::Phrase { phrase } => ("The passphrase of your sync".into(), phrase.show().to_string()),
        ConfirmKind::Quit => ("Close Lumen?".into(), "A download is still running. Closing stops it.".into()),
        ConfirmKind::Picture => ("Picture of the page".into(), "It goes into your downloads folder and onto the clipboard.".into()),
        ConfirmKind::LoginDelete { host, user, .. } => ("Delete this password?".into(), if user.is_empty() { host.clone() } else { format!("{user}, {host}") }),
        ConfirmKind::OtherFile { name, .. } => (
            "Open it anyway?".into(),
            format!("The checksum of {name} is not the one its page shows. It can be broken, or not the file you wanted."),
        ),
        ConfirmKind::Hide { site, here, .. } => (
            "Hide this?".into(),
            if *here { format!("The part in the red box stays hidden on this page of {site}.") } else { format!("The part in the red box stays hidden on every page of {site}.") },
        ),
        ConfirmKind::Page { host, ask, .. } => match ask {
            crate::engine::Ask::Leave => ("Leave this site?".into(), "Changes you made may not be saved.".into()),
            crate::engine::Ask::Alert(t) | crate::engine::Ask::Confirm(t) => (format!("{host} says"), page_words(t)),
            _ => (format!("{host} asks"), String::new()),
        },
    }
}

pub fn open_over(i: &mut Inner, act: ConfirmKind) {
    let (title, text) = words(&act);
    let (rect, buttons) = match geometry(i, &act) {
        Some(g) => g,
        None => return,
    };
    i.confirm = Some(ConfirmCard { title, text, act, rect, buttons });
    i.card_opened();
    i.layout_edits();
    unsafe {
        let _ = SetFocus(Some(i.hwnd));
    }
    i.invalidate();
}

pub fn cancel(i: &mut Inner) {
    let Some(card) = i.confirm.take() else { return };
    if let ConfirmKind::Page { aid, .. } = card.act {
        send(&i.proxy, json!({"t": "pageAnswer", "aid": aid, "ok": false, "stop": false}));
    } else if let ConfirmKind::Hide { .. } = card.act {
        send(&i.proxy, json!({"t": "hideStep", "to": "stop"}));
    }
    i.invalidate();
}

pub fn pick(i: &mut Inner, n: usize) {
    let Some(card) = i.confirm.take() else { return };
    match card.act {
        ConfirmKind::Quit => {
            if n == 0 {
                send(&i.proxy, json!({"t": "quitNow"}));
            }
        }
        ConfirmKind::ResetStats => {
            if n == 0 {
                send(&i.proxy, json!({"t": "reportReset"}));
            }
        }
        ConfirmKind::External { origin, uri, remember, .. } => {
            let answer = match n {
                0 => extlink::Answer::Once,
                1 if remember => extlink::Answer::Always,
                _ => extlink::Answer::Cancel,
            };
            let _ = i.proxy.send_event(Ev::ExternalAnswer { origin, uri, answer });
        }
        ConfirmKind::Replace { path, text } => {
            if n == 0 {
                super::files::write_theme(i, std::path::Path::new(&path), &text);
            }
        }
        ConfirmKind::Update { .. } => {
            if n == 0 {
                send(&i.proxy, json!({"t": "updateGet"}));
            }
        }
        ConfirmKind::Passwords { path, .. } => {
            if n == 0 {
                send(&i.proxy, json!({"t": "passwordsIn", "path": path}));
            }
        }
        ConfirmKind::Backup { .. } => send(&i.proxy, json!({"t": "backup", "a": if n == 0 { "in" } else { "no" }})),
        ConfirmKind::Phrase { .. } => {
            if n == 0 {
                send(&i.proxy, json!({"t": "sync", "a": "copy"}));
            }
        }
        ConfirmKind::Picture => {
            if let Some(part) = ["seen", "whole", "cut"].get(n) {
                send(&i.proxy, json!({"t": "picture", "part": part}));
            }
        }
        ConfirmKind::LoginDelete { id, .. } => {
            if n == 0 {
                send(&i.proxy, json!({"t": "login", "a": "delete", "id": id}));
            }
        }
        ConfirmKind::OtherFile { id, .. } => {
            if n == 1 {
                send(&i.proxy, json!({"t": "dl", "a": "open", "id": id}));
            }
        }
        ConfirmKind::PasswordFile { path, .. } => {
            if n == 0 {
                send(&i.proxy, json!({"t": "passwordFileGone", "path": path}));
            }
        }
        act @ ConfirmKind::Hide { .. } => match buttons_of(&act).get(n).map(String::as_str) {
            Some("Hide it") => send(&i.proxy, json!({"t": "hideDo"})),
            Some("Bigger") => send(&i.proxy, json!({"t": "hideStep", "to": "up"})),
            Some("Smaller") => send(&i.proxy, json!({"t": "hideStep", "to": "down"})),
            _ => send(&i.proxy, json!({"t": "hideStep", "to": "stop"})),
        },
        ConfirmKind::Page { aid, ask, many, .. } => {
            let labels = buttons_of(&ConfirmKind::Page { aid, host: String::new(), ask: ask.clone(), many });
            let stop = labels.get(n).is_some_and(|l| l == STOP);
            let ok = n == 0 || (stop && matches!(ask, crate::engine::Ask::Alert(_)));
            send(&i.proxy, json!({"t": "pageAnswer", "aid": aid, "ok": ok, "stop": stop}));
        }
    }
    i.invalidate();
}

pub fn put_away(i: &mut Inner) {
    if i.confirm.as_ref().is_some_and(|c| matches!(c.act, ConfirmKind::Page { .. })) {
        i.confirm = None;
        i.invalidate();
    }
}

pub fn key(i: &mut Inner, vk: u32) -> bool {
    if i.confirm.is_none() {
        return false;
    }
    match vk {
        v if v == VK_ESCAPE.0 as u32 => {
            cancel(i);
            true
        }
        v if v == VK_RETURN.0 as u32 => {
            pick(i, 0);
            true
        }
        _ => false,
    }
}

/// What a page asked needs an answer: a click beside it is not one.
pub fn stays(i: &Inner) -> bool {
    i.confirm.as_ref().is_some_and(|c| matches!(c.act, ConfirmKind::Page { .. } | ConfirmKind::External { .. }))
}

pub fn clicked_outside(i: &mut Inner, h: &Option<Hit>) {
    if i.confirm.is_some() && !matches!(h, Some(Hit::ConfirmCard | Hit::ConfirmButton(_))) {
        cancel(i);
    }
}

pub fn draw(i: &mut Inner, _s: &super::UiState) {
    let Some(mut card) = i.confirm.take() else { return };
    let lo = i.look.clone();
    let th = lo.theme;
    let Some((rect, buttons)) = geometry(i, &card.act) else {
        i.confirm = Some(card);
        return;
    };
    card.rect = rect;
    card.buttons = buttons;
    i.float_card(rect, 1.0);
    i.hit(rect, Hit::ConfirmCard);
    i.label(&card.title, R::new(rect.x + PAD, rect.y + PAD + 1.0, rect.w - 2.0 * PAD, 14.0), th.faint);
    let text_y = rect.y + PAD + 14.0 + 8.0;
    let text_h = (rect.bottom() - PAD - BTN_H - 16.0 - text_y).max(18.0);
    i.gfx.text_wrap_own(&card.text, R::new(rect.x + PAD, text_y, rect.w - 2.0 * PAD, text_h), lo.font(12.5, 450), th.text);
    let labels = buttons_of(&card.act);
    for (n, r) in card.buttons.iter().enumerate() {
        let label = labels.get(n).cloned().unwrap_or_default();
        if destructive(&card.act, n) {
            let hov = i.is_hover(&Hit::ConfirmButton(n));
            i.gfx.round(*r, lo.round(r.h), th.danger.alpha(if hov { 1.0 } else { 0.92 }));
            i.gfx.text(&label, *r, lo.font(12.5, 600).align(super::gfx::Align::Center), th.pill_ink);
            i.hit(*r, Hit::ConfirmButton(n));
        } else {
            i.pill_button(*r, &label, Hit::ConfirmButton(n), n == 0, 1.0);
        }
    }
    i.confirm = Some(card);
}
