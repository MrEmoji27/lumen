//! The interface for screen readers: what the drawing said, as a tree for Windows, and what they press, pressed.

use super::{gfx::R, pages::PageHit, *};
use accesskit::{Action, ActionData, ActionHandler, ActionRequest, ActivationHandler, Live, Node, NodeId, Rect, Role, Toggled, TreeId, TreeInfo, TreeUpdate};
use accesskit_windows::Adapter;
use windows::Win32::{System::Variant::VARIANT, UI::Accessibility::*};
use std::{
    cell::Cell,
    hash::{Hash, Hasher},
    sync::{Arc, Mutex},
};

/// The least time between two trees. A turning mark paints 30 times a second.
pub(super) const TELL_MS: u32 = 120;
pub(super) const WM_ASKED: u32 = WM_APP + 0x21;
const ROOT: NodeId = NodeId(1);
const NOW: NodeId = NodeId(2);

/// What the drawing says while it draws, in its order.
#[derive(Clone, Debug)]
pub enum Note {
    Text(R, String),
    Head(u8, R, String),
    Hit(R, Hit),
    /// All that follows, up to `Shut`, belongs together.
    Open(&'static str),
    /// The name and the hint of what is open. A second one starts the next row.
    Name(String, String),
    /// The next button is one choice of several, or a switch, and this is how it stands.
    Choice(bool),
    Switch(bool),
    Shut,
}

/// A text box is Windows' own and tells everything about itself but its name.
/// (`IAccPropServices` says "done" for a name and often keeps nothing, so Lumen answers for it.)
#[windows::core::implement(IRawElementProviderSimple)]
struct BoxName {
    hwnd: isize,
    name: String,
}

impl IRawElementProviderSimple_Impl for BoxName_Impl {
    fn ProviderOptions(&self) -> windows::core::Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider | ProviderOptions_OverrideProvider)
    }
    fn GetPatternProvider(&self, _: UIA_PATTERN_ID) -> windows::core::Result<windows::core::IUnknown> {
        Err(windows::core::Error::empty())
    }
    fn GetPropertyValue(&self, what: UIA_PROPERTY_ID) -> windows::core::Result<VARIANT> {
        Ok(if what == UIA_NamePropertyId { VARIANT::from(windows::core::BSTR::from(self.name.as_str())) } else { VARIANT::default() })
    }
    fn HostRawElementProvider(&self) -> windows::core::Result<IRawElementProviderSimple> {
        unsafe { UiaHostProviderFromHwnd(HWND(self.hwnd as *mut _)) }
    }
}

/// WM_GETOBJECT of a text box.
pub(super) fn answer_box(hwnd: HWND, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    if lp.0 as i32 != UiaRootObjectId {
        return None;
    }
    let name = NAMES.with_borrow(|m| m.get(&(hwnd.0 as isize)).cloned()).filter(|n| !n.is_empty())?;
    let me: IRawElementProviderSimple = BoxName { hwnd: hwnd.0 as isize, name }.into();
    Some(unsafe { UiaReturnRawElementProvider(hwnd, wp, lp, &me) })
}

struct Reader {
    hwnd: HWND,
    adapter: Adapter,
    asks: Arc<Mutex<Vec<ActionRequest>>>,
}

thread_local! {
    static READER: RefCell<Option<Reader>> = const { RefCell::new(None) };
    /// The name of each text box, by its window.
    static NAMES: RefCell<HashMap<isize, String>> = RefCell::new(HashMap::new());
    static WANTED: Cell<bool> = const { Cell::new(false) };
}

struct Hands {
    hwnd: isize,
    asks: Arc<Mutex<Vec<ActionRequest>>>,
}

impl ActionHandler for Hands {
    fn do_action(&mut self, r: ActionRequest) {
        if let Ok(mut a) = self.asks.lock() {
            a.push(r);
        }
        unsafe {
            let _ = PostMessageW(Some(HWND(self.hwnd as _)), WM_ASKED, WPARAM(0), LPARAM(0));
        }
    }
}

/// The tree comes with the next paint.
struct Soon;

impl ActivationHandler for Soon {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        WANTED.set(true);
        None
    }
}

/// Before the window answers its first `WM_GETOBJECT`, or some screen readers never look again.
pub(super) fn start(hwnd: HWND) {
    let asks = Arc::new(Mutex::new(Vec::new()));
    let hands = Hands { hwnd: hwnd.0 as isize, asks: asks.clone() };
    READER.set(Some(Reader { hwnd, adapter: Adapter::new(hwnd, false, hands), asks }));
}

/// Somebody reads the interface.
pub(super) fn wanted() -> bool {
    WANTED.get()
}

/// Call it with nothing borrowed: Windows asks again while it is answered.
pub(super) fn answer(hwnd: HWND, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    let first = !wanted();
    let got = READER.with(|r| {
        let mut r = r.try_borrow_mut().ok()?;
        r.as_mut().filter(|r| r.hwnd == hwnd)?.adapter.handle_wm_getobject(wp, lp, &mut Soon)
    });
    if first && wanted() {
        unsafe {
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
    }
    got.map(Into::into)
}

/// The same: with nothing borrowed.
pub(super) fn tell(tree: TreeUpdate) {
    let events = READER.with(|r| r.try_borrow_mut().ok()?.as_mut()?.adapter.update_if_active(|| tree));
    if let Some(e) = events {
        e.raise();
    }
}

pub(super) fn focused(hwnd: HWND, on: bool) {
    let events = READER.with(|r| r.try_borrow_mut().ok()?.as_mut().filter(|r| r.hwnd == hwnd)?.adapter.update_window_focus_state(on));
    if let Some(e) = events {
        e.raise();
    }
}

pub(super) fn asked() -> Vec<ActionRequest> {
    READER.with(|r| {
        let r = r.borrow();
        r.as_ref().and_then(|r| r.asks.lock().ok().map(|mut a| std::mem::take(&mut *a))).unwrap_or_default()
    })
}

enum What {
    Area(&'static str, String, String),
    Text(String),
    Head(u8, String),
    Hit(Hit),
}

#[derive(Clone, Copy, PartialEq)]
enum Stands {
    Plain,
    Choice(bool),
    Switch(bool),
}

struct Thing {
    r: R,
    up: usize,
    what: What,
    words: Vec<String>,
    stands: Stands,
}

fn holds(a: &R, b: &R) -> bool {
    b.x >= a.x - 1.0 && b.right() <= a.right() + 1.0 && b.y >= a.y - 1.0 && b.bottom() <= a.bottom() + 1.0
}

fn has_words(s: &str) -> bool {
    s.chars().any(char::is_alphanumeric)
}

/// The ground under a card's things. No button.
pub(super) fn is_card(h: &Hit) -> bool {
    use Hit::*;
    matches!(h, SearchCard | SiteCard | PaletteCard | SayCard | ColorCard | FormCard | ConfirmCard | MenuCard | FileCard | Login(logins::LoginHit::Card) | Page(PageHit::FontCard))
}

/// Things that stand side by side are read from left to right, whatever was drawn first.
pub(super) fn by_rows<T>(list: &mut [T], r: impl Fn(&T) -> R) {
    let mut from = 0;
    while from < list.len() {
        let a = r(&list[from]);
        let beside = |b: R| (a.y..=a.bottom()).contains(&(b.y + b.h / 2.0)) && (b.y..=b.bottom()).contains(&(a.y + a.h / 2.0));
        let to = from + list[from..].iter().take_while(|t| beside(r(t))).count().max(1);
        list[from..to].sort_by(|p, q| r(p).x.total_cmp(&r(q).x));
        from = to;
    }
}

fn gather(notes: Vec<Note>) -> Vec<Thing> {
    let none = R::new(0.0, 0.0, 0.0, 0.0);
    let area = |name| What::Area(name, String::new(), String::new());
    let mut all = vec![Thing { r: none, up: 0, what: area("lumen"), words: Vec::new(), stands: Stands::Plain }];
    let mut open = vec![0usize];
    let mut next = Stands::Plain;
    for n in notes {
        let top = *open.last().unwrap_or(&0);
        let (r, what) = match n {
            Note::Open(name) => (none, area(name)),
            Note::Shut => {
                if open.len() > 1 {
                    open.pop();
                }
                continue;
            }
            Note::Name(label, hint) => {
                let up = all[top].up;
                match &mut all[top].what {
                    What::Area(_, l, h) if l.is_empty() => (*l, *h) = (label, hint),
                    What::Area("row", ..) => {
                        all.push(Thing { r: none, up, what: What::Area("row", label, hint), words: Vec::new(), stands: Stands::Plain });
                        open.pop();
                        open.push(all.len() - 1);
                    }
                    _ => {}
                }
                continue;
            }
            Note::Choice(on) => {
                next = Stands::Choice(on);
                continue;
            }
            Note::Switch(on) => {
                next = Stands::Switch(on);
                continue;
            }
            Note::Text(r, s) if has_words(&s) && !matches!(&all[top].what, What::Area(_, l, h) if *l == s || *h == s) => (r, What::Text(s)),
            Note::Head(n, r, s) if has_words(&s) => (r, What::Head(n, s)),
            Note::Hit(r, h) if h != Hit::Drag && !is_card(&h) => (r, What::Hit(h)),
            _ => continue,
        };
        let opens = matches!(what, What::Area(..));
        let stands = if matches!(what, What::Hit(_)) { std::mem::replace(&mut next, Stands::Plain) } else { Stands::Plain };
        let up = match &what {
            What::Hit(_) => all.iter().rposition(|t| t.up == top && matches!(t.what, What::Hit(_)) && holds(&t.r, &r) && t.r.w * t.r.h > r.w * r.h + 1.0).unwrap_or(top),
            _ => top,
        };
        all.push(Thing { r, up, what, words: Vec::new(), stands });
        if opens {
            open.push(all.len() - 1);
        }
    }
    for n in 0..all.len() {
        let What::Text(s) = &all[n].what else { continue };
        let (r, s, mut top) = (all[n].r, s.clone(), all[n].up);
        while matches!(all[top].what, What::Hit(_)) {
            top = all[top].up;
        }
        let y = r.y + r.h / 2.0;
        let spots = [(r.x + r.w / 2.0, y), (r.x + 2.0, y)];
        let inside = |t: &Thing| {
            let mut up = t.up;
            while matches!(all[up].what, What::Hit(_)) {
                up = all[up].up;
            }
            up == top && matches!(t.what, What::Hit(_)) && spots.iter().any(|p| t.r.contains(p.0, p.1))
        };
        let home = (0..all.len()).filter(|k| inside(&all[*k])).min_by(|a, b| (all[*a].r.w * all[*a].r.h).total_cmp(&(all[*b].r.w * all[*b].r.h)));
        if let Some(home) = home {
            all[home].words.push(s);
            all[n].what = What::Text(String::new());
        }
    }
    for t in &mut all {
        if t.words.len() > 1 {
            // The letter that stands for a site without a picture.
            t.words.retain(|w| w.chars().count() > 1);
        }
    }
    all
}

fn key_of(name: &str, n: usize) -> NodeId {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (name, n).hash(&mut h);
    NodeId(h.finish() | 1 << 40)
}

/// The library stops the program when a node hangs in the air, or in two places. So none leaves here.
fn whole(nodes: Vec<(NodeId, Node)>, focus: NodeId) -> (Vec<(NodeId, Node)>, NodeId) {
    let mut left: HashMap<NodeId, Node> = nodes.into_iter().collect();
    let mut out = Vec::with_capacity(left.len());
    let mut next = vec![ROOT];
    let mut taken = std::collections::HashSet::from([ROOT]);
    while let Some(id) = next.pop() {
        let Some(mut node) = left.remove(&id) else { continue };
        let kids: Vec<NodeId> = node.children().iter().copied().filter(|k| left.contains_key(k) && taken.insert(*k)).collect();
        next.extend(&kids);
        node.set_children(kids);
        out.push((id, node));
    }
    let focus = if taken.contains(&focus) { focus } else { ROOT };
    (out, focus)
}

/// `DlOpenFolder("x")` says "dl open folder" when nothing better is known.
fn plain_name(h: &Hit) -> String {
    let s = format!("{h:?}");
    let inner = s.strip_prefix("Page(").or(s.strip_prefix("Login(")).unwrap_or(&s);
    let mut out = String::new();
    for c in inner.chars().take_while(|c| c.is_ascii_alphabetic()) {
        if c.is_ascii_uppercase() && !out.is_empty() {
            out.push(' ');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

fn find_name(panel: &str) -> &'static str {
    match panel {
        "settings" => "Search settings",
        "bookmarks" => "Search bookmarks",
        "passwords" => "Search passwords",
        "bugreport" => "What happened",
        _ => "Search",
    }
}

impl Inner {
    fn tab_words(&self, t: &UiTab) -> String {
        let mut all = vec![Self::tab_name(t)];
        let marks = [
            (t.private, "private"),
            (t.pinned, "pinned"),
            (t.loading, "loading"),
            (t.call, "in a call"),
            (t.muted, "muted"),
            (t.audio && !t.muted, "playing sound"),
            (matches!(t.status, "asleep" | "off"), "asleep"),
            (t.split, "in split view"),
            (t.agent, "an agent's tab"),
        ];
        all.extend(marks.iter().filter(|(on, _)| *on).map(|(_, w)| lang::t(w).into_owned()));
        all.join(", ")
    }

    /// What a permission's choice is about.
    fn about(&self, h: &Hit) -> Option<String> {
        match h {
            Hit::Page(PageHit::PermDefault(kind, _)) => Some(crate::sites::label(kind)),
            Hit::Page(PageHit::SitePerm(site, kind, _)) => Some(format!("{}, {}", host(site), lang::t(&crate::sites::label(kind)))),
            Hit::SitePerm(kind, _) => Some(crate::sites::label(kind)),
            _ => None,
        }
        .map(|s| lang::t(&s).into_owned())
    }

    /// The names of what has only a sign on it.
    fn sign_name(&self, h: &Hit, s: &UiState) -> &'static str {
        let tab = |id: &u64| s.tabs.iter().find(|t| t.id == *id);
        match h {
            Hit::Back | Hit::Page(PageHit::Back) => "Back",
            Hit::Fwd => "Forward",
            Hit::Reload if s.active_tab().is_some_and(|t| t.loading) => "Stop loading",
            Hit::Reload => "Reload",
            Hit::Min => "Minimize",
            Hit::Max => if s.maximized { "Restore" } else { "Maximize" },
            Hit::Close => "Close Lumen",
            Hit::Omni => "Address and search",
            Hit::NtpSearch => "Search the web or type an address",
            Hit::TabX(_) => "Close tab",
            Hit::TabSnd(id) => if tab(id).is_some_and(|t| t.muted) { "Unmute" } else { "Mute" },
            Hit::TabPip(_) => "Float the video",
            Hit::TabSlim(_) => "Load again to free memory",
            Hit::MediaPlay => "Play or pause",
            Hit::MediaNext => "Next track",
            Hit::NewTab => "New tab",
            Hit::Gear => "Settings",
            Hit::Sidebar => "Narrow or wide sidebar",
            Hit::Mem => "Memory and control",
            Hit::DlFooter => "Downloads",
            Hit::DriveFooter => "Drive",
            Hit::DashFooter => "Dashboard",
            Hit::Star => if s.bookmarked { "Edit bookmark" } else { "Bookmark this page" },
            Hit::Listen => "Read aloud",
            Hit::ListenStop => "Stop reading",
            Hit::PinHome(_) => "Back to pinned page",
            Hit::SpotDrop(_) | Hit::Page(PageHit::Forget(_)) => "Forget",
            Hit::DialAdd => "Add a site",
            Hit::DialPin(_) => "Keep this site",
            Hit::WorkspaceAdd => "New workspace",
            Hit::Workspace(_) | Hit::WsChip => "Workspaces",
            Hit::Menu => "Menu",
            Hit::SiteInfo => "About this site",
            Hit::ZoomChip => "Zoom",
            Hit::SayClose | Hit::PopupDismiss(_) | Hit::Page(PageHit::Done | PageHit::FontClose | PageHit::UpdateLater) => "Close",
            Hit::SaySend => "Send",
            Hit::ColorArea => "Brightness and strength",
            Hit::ColorHue => "Hue",
            Hit::ColorPreset(_) | Hit::ColorRecent(_) => "Colour",
            Hit::Page(PageHit::Accent | PageHit::Color(_)) => "Colour",
            Hit::Page(PageHit::ColorClear(_) | PageHit::AccentReset) => "Clear",
            Hit::Page(PageHit::Dl("remove", _)) => "Remove from the list",
            Hit::Page(PageHit::BigC) => "Claude",
            Hit::AgentMessage(..) => "Message the agent",
            Hit::AgentStopSession(_) => "Stop this agent",
            Hit::FileUp => "Up one folder",
            Hit::FilePath => "Folder",
            Hit::FileName => "File name",
            Hit::FileCancel | Hit::FormCancel => "Cancel",
            Hit::Page(PageHit::Find) => find_name(s.panel),
            Hit::Page(PageHit::BmDel(_) | PageHit::LoginDelete(_) | PageHit::ThemeDelete(_) | PageHit::PopupSiteDel(_) | PageHit::RedirectSiteDel(_)) => "Delete",
            Hit::Page(PageHit::LoginShow(_)) => "Show password",
            Hit::Page(PageHit::LoginCopy(_)) => "Copy password",
            Hit::Page(PageHit::LoginEdit(_)) => "Edit",
            Hit::Page(PageHit::RunForget(_)) => "Forget",
            Hit::Page(PageHit::Unload(_)) => "Unload",
            _ => "",
        }
    }

    fn node_of(&self, h: &Hit, words: &str, stands: Stands, row: (&str, &str), vals: &serde_json::Value, s: &UiState) -> Node {
        let (row, hint) = row;
        let sign = self.sign_name(h, s);
        let mut name = if sign.is_empty() { words.to_string() } else { lang::t(sign).into_owned() };
        let mut role = Role::Button;
        let mut n = Node::new(role);
        let picked = |n: &mut Node, on: bool| n.set_selected(on);
        n.add_action(Action::Click);
        n.add_action(Action::Focus);
        n.add_action(Action::ScrollIntoView);
        match h {
            Hit::Tab(id) => {
                role = Role::Tab;
                picked(&mut n, *id == s.active);
                name = s.tabs.iter().find(|t| t.id == *id).map(|t| self.tab_words(t)).unwrap_or(name);
                n.add_action(Action::ShowContextMenu);
            }
            Hit::Omni | Hit::NtpSearch | Hit::FilePath | Hit::FileName | Hit::Page(PageHit::Find) => {
                role = Role::TextInput;
                if *h == Hit::Omni {
                    n.set_value(s.active_tab().map(|t| t.url.clone()).unwrap_or_default());
                }
            }
            Hit::Folder(f) => {
                name = f.clone();
                n.set_expanded(!s.tabs.iter().any(|t| t.folder == *f && t.shut));
            }
            Hit::Essential(k) => name = s.essentials.get(*k).map(|e| e.title.clone()).filter(|t| !t.is_empty()).unwrap_or(name),
            Hit::Workspace(k) => {
                role = Role::Tab;
                name = s.workspaces.get(*k).map(|w| w.name.clone()).unwrap_or(name);
                picked(&mut n, *k == s.active_workspace);
            }
            Hit::Mem if s.mem.is_some() => name = format!("{name}, {} MB", s.mem.map_or(0, |m| m.0 >> 20)),
            Hit::WsChip | Hit::Mem | Hit::ZoomChip | Hit::DlFooter if has_words(words) && words != name => name = format!("{name}, {words}"),
            Hit::Sugg(k) => (role, _) = (Role::ListBoxOption, picked(&mut n, *k == self.sel)),
            Hit::Pal(k) => (role, _) = (Role::ListBoxOption, picked(&mut n, *k == self.pal_sel)),
            Hit::TabSearch(k) => (role, _) = (Role::ListBoxOption, picked(&mut n, *k == self.search_sel)),
            Hit::FileRow(_) | Hit::FilePlace(_) | Hit::FileDrive(_) => role = Role::ListBoxOption,
            Hit::MenuRow(_) => role = Role::MenuItem,
            Hit::SayMode(k) => (role, _) = (Role::RadioButton, n.set_toggled(Toggled::from(self.say.as_ref().is_some_and(|c| c.mode == *k)))),
            Hit::ColorPreset(k) => name = format!("{name} {}", color::presets().get(*k).copied().unwrap_or_default()),
            Hit::ColorRecent(k) => name = format!("{name} {}", s.settings.recent_colors.get(*k).map_or("", String::as_str)),
            Hit::Page(PageHit::Accent | PageHit::Color(_)) if !row.is_empty() => name = format!("{name}: {row}"),
            Hit::Page(PageHit::Toggle(_)) => name = if row.is_empty() { words.to_string() } else { row.to_string() },
            Hit::Page(PageHit::Seg("look", k)) => name = crate::store::LOOKS.iter().find(|l| l.0 == *k).map_or(name, |l| l.1.to_string()),
            Hit::Page(PageHit::BmFolder(f)) => {
                name = if f.is_empty() { lang::t("Unsorted").into_owned() } else { f.clone() };
                n.set_expanded(!self.page.bm_collapsed.contains(f));
            }
            Hit::Page(PageHit::Slider(k)) => {
                role = Role::Slider;
                name = if row.is_empty() { words.to_string() } else { row.to_string() };
                if let Some((lo, hi, now, said)) = pages::slider_now(self, k, vals) {
                    n.set_min_numeric_value(lo as f64);
                    n.set_max_numeric_value(hi as f64);
                    n.set_numeric_value(now as f64);
                    n.set_value(said);
                    n.add_action(Action::SetValue);
                    n.add_action(Action::Increment);
                    n.add_action(Action::Decrement);
                }
            }
            Hit::Page(PageHit::Open(_) | PageHit::OpenUrl(_)) | Hit::Shortcut(_) | Hit::DialSugg(_) | Hit::SpotOpen(_) => role = Role::Link,
            _ => {}
        }
        if let Hit::Page(PageHit::Seg(k, v)) = h {
            role = Role::RadioButton;
            n.set_toggled(Toggled::from(vals[*k].as_str() == Some(v) || vals[*k].to_string() == *v));
        }
        match stands {
            Stands::Plain => {}
            Stands::Choice(on) => (role, _) = (Role::RadioButton, n.set_toggled(Toggled::from(on))),
            Stands::Switch(on) => (role, _) = (Role::Switch, n.set_toggled(Toggled::from(on))),
        }
        if let Some(what) = self.about(h) {
            name = format!("{what}: {name}");
        }
        if !hint.is_empty() && matches!(role, Role::Switch | Role::Slider) {
            n.set_description(hint);
        }
        if !has_words(&name) {
            name = plain_name(h);
            if cfg!(debug_assertions) {
                eprintln!("access: no name for {h:?}");
            }
        }
        n.set_role(role);
        n.set_label(name);
        n
    }

    /// Where the keys go, for a screen reader.
    fn focus_node(&self, s: &UiState) -> Option<Hit> {
        if let Some(sel) = menu::selected(self) {
            return Some(Hit::MenuRow(sel));
        }
        if let Some(h) = self.kb.at.clone() {
            return Some(h);
        }
        if self.confirm.is_some() {
            return Some(Hit::ConfirmButton(0));
        }
        (s.panel == "none" && !s.full).then_some(Hit::Tab(s.active))
    }

    /// What the arrows pick while the keys go to a text box: Windows does not see that by itself.
    fn picked_now(&self) -> Option<Hit> {
        let f = unsafe { GetFocus() };
        if self.pal_open && f == self.palette_edit {
            Some(Hit::Pal(self.pal_sel))
        } else if self.search_open && f == self.search_edit {
            Some(Hit::TabSearch(self.search_sel))
        } else if self.editing && f == self.edit && !self.sugg.is_empty() && self.sel > 0 {
            Some(Hit::Sugg(self.sel))
        } else {
            None
        }
    }

    pub(super) fn build_tree(&mut self, notes: Vec<Note>, s: &UiState) -> TreeUpdate {
        let k = self.k() as f64;
        let mut all = gather(notes);
        let boxes = self.boxes();
        let vals = serde_json::to_value(&s.settings).unwrap_or_default();
        let rect = |r: &R| Rect { x0: r.x as f64 * k, y0: r.y as f64 * k, x1: r.right() as f64 * k, y1: r.bottom() as f64 * k };
        let mut kids: Vec<Vec<usize>> = vec![Vec::new(); all.len()];
        let mut skip = vec![false; all.len()];
        for n in (1..all.len()).rev() {
            let t = &all[n];
            let gone = match &t.what {
                What::Text(s) => s.is_empty(),
                What::Area(..) => kids[n].is_empty(),
                // The text box itself lies over it, and has a name of its own.
                What::Hit(Hit::Omni | Hit::NtpSearch | Hit::FilePath | Hit::FileName | Hit::Page(PageHit::Find)) => boxes.iter().any(|(b, _)| t.r.contains(b.x + b.w / 2.0, b.y + b.h / 2.0)),
                _ => false,
            };
            // A switch or a slider says its row's name itself, and a row without a name is none.
            let single = matches!(&t.what, What::Area("row", ..)) && kids[n].iter().any(|c| matches!(&all[*c].what, What::Hit(Hit::Page(PageHit::Toggle(_) | PageHit::Slider(_)))));
            let loose = matches!(&t.what, What::Area("row", l, _) if l.is_empty());
            let up = t.up;
            if gone {
                all[n].what = What::Text(String::new());
                let mine = std::mem::take(&mut kids[n]);
                kids[up].extend(mine);
            } else if single || loose {
                let mut mine = std::mem::take(&mut kids[n]);
                if single {
                    mine.retain(|c| matches!(all[*c].what, What::Hit(_)));
                }
                kids[up].extend(mine);
                kids[up].sort_by_key(|c| std::cmp::Reverse(*c));
                skip[n] = true;
            } else {
                kids[up].push(n);
            }
        }
        kids.iter_mut().for_each(|k| k.sort());
        let mut rects: Vec<R> = all.iter().map(|t| t.r).collect();
        for n in (0..all.len()).rev() {
            if matches!(all[n].what, What::Area(..)) {
                let live = kids[n].iter().map(|c| rects[*c]).filter(|r| r.w > 0.0);
                rects[n] = live.reduce(|a, b| {
                    let (x, y) = (a.x.min(b.x), a.y.min(b.y));
                    R::new(x, y, a.right().max(b.right()) - x, a.bottom().max(b.bottom()) - y)
                }).unwrap_or(rects[n]);
            }
        }
        for list in &mut kids {
            by_rows(list, |n| rects[*n]);
        }
        let mut names: HashMap<String, usize> = HashMap::new();
        let mut ids = vec![ROOT; all.len()];
        for (n, t) in all.iter().enumerate().skip(1) {
            let name = match &t.what {
                What::Area(a, l, _) => format!("area {a} {l}"),
                What::Text(s) => format!("text {s}"),
                What::Head(_, s) => format!("head {s}"),
                What::Hit(h) => format!("{h:?}"),
            };
            let c = names.entry(name.clone()).or_default();
            ids[n] = key_of(&name, *c);
            *c += 1;
        }
        self.known.clear();
        let (want, picked) = (self.focus_node(s), self.picked_now());
        let (mut focus, mut card, mut now) = (None, None, String::new());
        let mut nodes = Vec::with_capacity(all.len() + 2);
        for (n, t) in all.iter().enumerate() {
            if skip[n] || matches!(&t.what, What::Text(s) if s.is_empty()) {
                continue;
            }
            let row = match &all[t.up].what {
                What::Area("row", l, h) => (l.as_str(), h.as_str()),
                _ => ("", ""),
            };
            let mut node = match &t.what {
                What::Text(s) => {
                    let mut x = Node::new(Role::Label);
                    x.set_value(s.as_str());
                    x
                }
                What::Head(level, s) => {
                    let mut x = Node::new(Role::Heading);
                    x.set_label(s.as_str());
                    x.set_level(*level as usize);
                    x
                }
                What::Hit(h) => {
                    let x = self.node_of(h, &t.words.join(", "), t.stands, row, &vals, s);
                    if want.as_ref() == Some(h) && focus.is_none() {
                        focus = Some(ids[n]);
                    }
                    if picked.as_ref() == Some(h) {
                        now = x.label().unwrap_or_default().to_string();
                    }
                    self.known.insert(ids[n].0, (t.r, h.clone()));
                    x
                }
                What::Area(name, label, hint) => {
                    let said = |top: bool| {
                        kids[n].iter().find_map(|c| match &all[*c].what {
                            What::Head(level, s) if *level == 1 || !top => Some(s.as_str()),
                            What::Text(s) if !top => Some(s.as_str()),
                            _ => None,
                        })
                    };
                    let first = said(true).or_else(|| said(false));
                    let (role, fixed) = match *name {
                        "lumen" => (Role::Pane, "Lumen"),
                        "row" => (Role::Group, ""),
                        "tabs" => (Role::TabList, "Tabs"),
                        "page" => (Role::ScrollView, ""),
                        "start" => (Role::Region, "Start page"),
                        "suggestions" => (Role::ListBox, "Suggestions"),
                        "menu" => (Role::Menu, "Menu"),
                        "palette" => (Role::Dialog, "Command palette"),
                        "font" => (Role::Dialog, "Fonts"),
                        "search" => (Role::Dialog, "Search open tabs"),
                        "site" => (Role::Dialog, "About this site"),
                        "confirm" => (Role::AlertDialog, ""),
                        "notice" => (Role::Alert, ""),
                        _ => (Role::Dialog, ""),
                    };
                    let mut x = Node::new(role);
                    let label = if !label.is_empty() { label.clone() } else if fixed.is_empty() { first.unwrap_or(name).to_string() } else { lang::t(fixed).into_owned() };
                    x.set_label(label);
                    if !hint.is_empty() {
                        x.set_description(hint.as_str());
                    }
                    match role {
                        Role::Alert => x.set_live(Live::Polite),
                        Role::Dialog | Role::AlertDialog => {
                            x.set_modal();
                            card = Some(ids[n]);
                        }
                        Role::ScrollView => {
                            x.set_scroll_y(self.page.scroll as f64);
                            x.set_scroll_y_min(0.0);
                            x.set_scroll_y_max(self.page.max as f64);
                            x.add_action(Action::ScrollDown);
                            x.add_action(Action::ScrollUp);
                            card = card.or(Some(ids[n]));
                        }
                        _ => {}
                    }
                    x
                }
            };
            if rects[n].w > 0.0 {
                let r = &rects[n];
                node.set_bounds(rect(&if r.h > 0.0 { *r } else { R::new(r.x, r.y, r.w, 20.0) }));
            }
            node.set_children(kids[n].iter().map(|c| ids[*c]).collect::<Vec<_>>());
            nodes.push((ids[n], node));
        }
        if !now.is_empty() {
            let mut say = Node::new(Role::Label);
            say.set_value(now);
            say.set_live(Live::Polite);
            nodes[0].1.push_child(NOW);
            nodes.push((NOW, say));
        }
        let (nodes, focus) = whole(nodes, focus.or(card).unwrap_or(ROOT));
        TreeUpdate { nodes, tree: Some(TreeInfo::new(ROOT)), tree_id: TreeId::ROOT, focus }
    }

    pub(super) fn do_asked(&mut self, a: ActionRequest) {
        let page = matches!(a.action, Action::ScrollDown | Action::ScrollUp);
        if page {
            self.scroll_page(if a.action == Action::ScrollDown { 0.85 } else { -0.85 });
            return;
        }
        let Some((r, h)) = self.known.get(&a.target_node.0).cloned() else { return };
        let slider = match &h {
            Hit::Page(PageHit::Slider(k)) => Some(*k),
            _ => None,
        };
        match (a.action, slider) {
            (Action::Increment, Some(k)) => pages::nudge(self, k, 1),
            (Action::Decrement, Some(k)) => pages::nudge(self, k, -1),
            (Action::SetValue, Some(k)) => {
                if let Some(ActionData::NumericValue(v)) = a.data {
                    pages::slide_to(self, k, v as f32);
                }
            }
            (Action::Focus, _) | (Action::ScrollIntoView, _) => self.walk_to(h, a.action == Action::Focus),
            (Action::ShowContextMenu, _) => self.press_thing(r, h, true),
            (Action::Click | Action::Expand | Action::Collapse, _) => {
                self.kb.at.get_or_insert(h.clone());
                self.press_thing(r, h, false);
            }
            _ => {}
        }
    }

    /// Windows' own text boxes have no name by themselves.
    pub(super) fn name_boxes(&mut self) {
        let form = form::labels(self);
        let secret = form::secret_label(self);
        let find = find_name(self.state.as_ref().map_or("", |s| s.panel));
        let fixed = [
            (self.edit, "Address and search"),
            (self.ntp_edit, "Search the web or type an address"),
            (self.bm_edit, find),
            (self.set_edit, "Search settings"),
            (self.drive_edit, DRIVE_CUE),
            (self.search_edit, "Search open tabs"),
            (self.palette_edit, "Command palette"),
            (self.say_edit, "Message"),
            (self.bug_edit, "What happened"),
            (self.color_edit, "Colour"),
            (self.file_path_edit, "Folder"),
            (self.file_name_edit, "File name"),
        ];
        let mut all: Vec<(HWND, String)> = fixed.into_iter().map(|(h, n)| (h, lang::t(n).into_owned())).collect();
        all.extend(self.form_edits.iter().copied().zip(form));
        all.push((self.form_secret_edit, secret));
        NAMES.with_borrow_mut(|m| *m = all.into_iter().map(|(h, n)| (h.0 as isize, n)).collect());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(x: f32, y: f32, w: f32, h: f32) -> R {
        R::new(x, y, w, h)
    }

    #[test]
    fn words_go_to_the_smallest_button_round_them() {
        let all = gather(vec![
            Note::Open("tabs"),
            Note::Hit(r(0.0, 0.0, 200.0, 30.0), Hit::Tab(7)),
            Note::Text(r(10.0, 5.0, 100.0, 20.0), "Mail".into()),
            Note::Hit(r(170.0, 5.0, 20.0, 20.0), Hit::TabX(7)),
            Note::Shut,
            Note::Text(r(0.0, 100.0, 100.0, 20.0), "alone".into()),
            Note::Text(r(0.0, 130.0, 100.0, 20.0), "·".into()),
        ]);
        let tab = all.iter().position(|t| matches!(t.what, What::Hit(Hit::Tab(7)))).unwrap();
        assert_eq!(all[tab].words, ["Mail"]);
        let x = all.iter().find(|t| matches!(t.what, What::Hit(Hit::TabX(7)))).unwrap();
        assert_eq!(x.up, tab, "what lies in a button belongs to it");
        assert!(all.iter().any(|t| t.up == 0 && matches!(&t.what, What::Text(s) if s == "alone")));
        assert!(!all.iter().any(|t| matches!(&t.what, What::Text(s) if s == "·")), "a dot is no word");
    }

    #[test]
    fn a_row_is_read_from_left_to_right() {
        let mut list = vec![r(90.0, 0.0, 20.0, 20.0), r(10.0, 2.0, 20.0, 16.0), r(50.0, 0.0, 20.0, 20.0), r(0.0, 40.0, 200.0, 20.0), r(0.0, 70.0, 9.0, 9.0)];
        by_rows(&mut list, |r| *r);
        assert_eq!(list.iter().map(|r| r.x as i32).collect::<Vec<_>>(), [10, 50, 90, 0, 0]);
    }

    #[test]
    fn no_node_hangs_in_the_air_or_in_two_places() {
        let node = |kids: &[u64]| {
            let mut n = Node::new(Role::Group);
            n.set_children(kids.iter().map(|k| NodeId(*k)).collect::<Vec<_>>());
            n
        };
        let all = vec![(ROOT, node(&[10, 11, 99])), (NodeId(10), node(&[12, 12])), (NodeId(11), node(&[12])), (NodeId(12), node(&[])), (NodeId(50), node(&[51])), (NodeId(51), node(&[]))];
        let (nodes, focus) = whole(all, NodeId(51));
        assert_eq!(focus, ROOT, "the keys cannot be on what is not there");
        let mut ids: Vec<u64> = nodes.iter().map(|n| n.0.0).collect();
        ids.sort();
        assert_eq!(ids, [1, 10, 11, 12]);
        let named: Vec<u64> = nodes.iter().flat_map(|n| n.1.children().iter().map(|k| k.0)).collect();
        assert_eq!(named.iter().filter(|k| **k == 12).count(), 1);
        assert!(!named.contains(&99));
    }

    #[test]
    fn a_thing_without_a_name_still_says_what_it_is() {
        assert_eq!(plain_name(&Hit::Page(PageHit::DlOpenFolder)), "dl open folder");
        assert_eq!(plain_name(&Hit::SiteForget), "site forget");
    }
}
