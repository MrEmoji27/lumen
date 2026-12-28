//! The interface by keyboard: Tab walks from thing to thing, the arrows inside a list, Enter presses.

use super::{gfx::R, pages::PageHit, *};
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_APPS, VK_END, VK_HOME, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RIGHT, VK_SPACE};

/// How often a page may scroll to bring one thing into view.
const LOOKS: u8 = 12;

#[derive(Default)]
pub(super) struct Walk {
    pub at: Option<Hit>,
    /// The keys are here, so the ring shows.
    pub on: bool,
    was: Option<R>,
    /// Where it stood when a card opened over it.
    before: Option<Hit>,
    seek: u8,
    go: Option<bool>,
    panel: &'static str,
}

#[derive(Clone)]
enum Stop {
    Thing(R, Hit),
    Box(R, HWND),
}

impl Stop {
    fn r(&self) -> R {
        match self {
            Stop::Thing(r, _) | Stop::Box(r, _) => *r,
        }
    }

    fn hit(&self) -> Option<&Hit> {
        match self {
            Stop::Thing(_, h) => Some(h),
            Stop::Box(..) => None,
        }
    }
}

/// One stop for Tab, and the arrows inside.
fn family(h: &Hit) -> Option<&'static str> {
    match h {
        Hit::Tab(_) | Hit::Folder(_) => Some("tabs"),
        Hit::Essential(_) => Some("essentials"),
        Hit::Workspace(_) => Some("workspaces"),
        Hit::Shortcut(_) | Hit::DialSugg(_) | Hit::DialPin(_) | Hit::DialAdd => Some("dial"),
        Hit::Page(PageHit::Nav(_)) => Some("nav"),
        Hit::Page(PageHit::Seg(k, _)) => Some(k),
        Hit::ColorPreset(_) | Hit::ColorRecent(_) => Some("colours"),
        Hit::FileRow(_) => Some("files"),
        Hit::FilePlace(_) | Hit::FileDrive(_) => Some("places"),
        _ => None,
    }
}

/// The nearest one that way. What lies straight ahead wins over what lies near.
fn ahead(from: R, list: &[R], vk: u16) -> Option<usize> {
    let mid = |r: &R| (r.x + r.w / 2.0, r.y + r.h / 2.0);
    let (x, y) = mid(&from);
    let way = |r: &R| {
        let (dx, dy) = (mid(r).0 - x, mid(r).1 - y);
        let apart = |a0: f32, a1: f32, b0: f32, b1: f32| (b0 - a1).max(a0 - b1).max(0.0);
        let (side_x, side_y) = (apart(from.x, from.right(), r.x, r.right()), apart(from.y, from.bottom(), r.y, r.bottom()));
        match vk {
            v if v == VK_DOWN.0 && dy > 4.0 => Some(dy + 3.0 * side_x),
            v if v == VK_UP.0 && dy < -4.0 => Some(-dy + 3.0 * side_x),
            v if v == VK_RIGHT.0 && dx > 4.0 => Some(dx + 6.0 * side_y),
            v if v == VK_LEFT.0 && dx < -4.0 => Some(-dx + 6.0 * side_y),
            _ => None,
        }
    };
    list.iter().enumerate().filter_map(|(n, r)| way(r).map(|d| (n, d))).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(n, _)| n)
}

impl Inner {
    pub(super) fn boxes(&self) -> Vec<(R, HWND)> {
        let k = self.k();
        let mut all = vec![
            self.edit, self.ntp_edit, self.bm_edit, self.drive_edit, self.search_edit, self.say_edit, self.palette_edit, self.set_edit, self.bug_edit,
            self.color_edit, self.form_secret_edit, self.file_path_edit, self.file_name_edit,
        ];
        all.extend(self.form_edits);
        let place = |h: HWND| unsafe {
            if h.0.is_null() || !IsWindowVisible(h).as_bool() && !crate::headless() || GetWindowLongPtrW(h, GWL_STYLE) as u32 & WS_VISIBLE.0 == 0 {
                return None;
            }
            let mut rc = RECT::default();
            let _ = GetWindowRect(h, &mut rc);
            let mut p = POINT { x: rc.left, y: rc.top };
            let _ = ScreenToClient(self.hwnd, &mut p);
            let r = R::new(p.x as f32 / k, p.y as f32 / k, (rc.right - rc.left) as f32 / k, (rc.bottom - rc.top) as f32 / k);
            (r.w > 1.0 && r.h > 1.0).then_some((r, h))
        };
        all.into_iter().filter_map(place).collect()
    }

    /// Everything the keys can stand on, in the order it is drawn. With a card open: only what is on the card.
    fn stops(&self) -> Vec<Stop> {
        let card = self.hits.iter().rposition(|(_, h)| access::is_card(h));
        let ground = card.map(|n| self.hits[n].0);
        let from = card.map_or(0, |n| n + 1);
        let mut list: Vec<Stop> = Vec::new();
        for (r, h) in &self.hits[from..] {
            let skip = matches!(h, Hit::Drag | Hit::TabX(_)) || r.w < 1.0 || ground.is_some_and(|g| !g.contains(r.x + r.w / 2.0, r.y + r.h / 2.0));
            if !skip && !list.iter().any(|s| s.hit() == Some(h)) {
                list.push(Stop::Thing(*r, h.clone()));
            }
        }
        access::by_rows(&mut list, Stop::r);
        for (r, e) in self.boxes() {
            let (x, y) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
            if ground.is_some_and(|g| !g.contains(x, y)) {
                continue;
            }
            let same = |s: &Stop| matches!(s.hit(), Some(Hit::Omni | Hit::NtpSearch | Hit::FilePath | Hit::FileName | Hit::Page(PageHit::Find))) && s.r().contains(x, y);
            match list.iter().position(same) {
                Some(n) => list[n] = Stop::Box(r, e),
                None => {
                    let at = list.iter().position(|s| s.r().y + s.r().h / 2.0 > y + 2.0 && s.r().x < r.right() && s.r().right() > r.x).unwrap_or(list.len());
                    list.insert(at, Stop::Box(r, e));
                }
            }
        }
        list
    }

    fn at_in(&self, list: &[Stop]) -> Option<usize> {
        let f = unsafe { GetFocus() };
        if let Some(n) = list.iter().position(|s| matches!(s, Stop::Box(_, e) if *e == f)) {
            return Some(n);
        }
        let h = self.kb.at.as_ref()?;
        list.iter().position(|s| s.hit() == Some(h)).or_else(|| {
            let was = self.kb.was?;
            let far = |r: R| (r.x - was.x).abs() + (r.y - was.y).abs();
            (0..list.len()).min_by(|a, b| far(list[*a].r()).total_cmp(&far(list[*b].r())))
        })
    }

    fn is_page_thing(&self, s: &Stop) -> bool {
        self.state.as_ref().is_some_and(|s| s.panel != "none") && matches!(s.hit(), Some(Hit::Page(_) | Hit::Report(_) | Hit::Dash(_)))
    }

    /// The one to stand on when the keys come into a list: what is on, or the first.
    fn first_of(&self, list: &[Stop], n: usize) -> usize {
        let Some(f) = list[n].hit().and_then(family) else { return n };
        let vals = self.state.as_ref().map(|s| serde_json::to_value(&s.settings).unwrap_or_default()).unwrap_or_default();
        let on = |h: &Hit| match h {
            Hit::Tab(id) => self.state.as_ref().is_some_and(|s| s.active == *id),
            Hit::Workspace(k) => self.state.as_ref().is_some_and(|s| s.active_workspace == *k),
            Hit::Page(PageHit::Seg(k, v)) => vals[*k].as_str() == Some(v) || vals[*k].to_string() == *v,
            _ => false,
        };
        let mine = |s: &Stop| s.hit().is_some_and(|h| family(h) == Some(f));
        (0..list.len()).find(|k| list[*k].hit().is_some_and(|h| mine(&list[*k]) && on(h))).or_else(|| list.iter().position(mine)).unwrap_or(n)
    }

    fn stand_on(&mut self, s: &Stop) {
        if self.editing && !matches!(s, Stop::Box(_, e) if *e == self.edit) {
            self.end_edit();
        }
        match s {
            Stop::Box(_, e) => {
                self.kb.at = None;
                unsafe {
                    let _ = SetFocus(Some(*e));
                    SendMessageW(*e, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
                }
            }
            Stop::Thing(r, h) => {
                self.kb.at = Some(h.clone());
                self.kb.was = Some(*r);
                self.kb.seek = LOOKS;
                self.take_keys();
            }
        }
        self.invalidate();
    }

    fn take_keys(&mut self) {
        if unsafe { GetFocus() } != self.hwnd {
            unsafe {
                let _ = SetFocus(Some(self.hwnd));
            }
            self.layout_edits();
        }
    }

    /// Somebody goes through the page without looking at it, or without a mouse: what is out of sight counts too.
    pub(super) fn walked(&self) -> bool {
        self.kb.at.is_some() || access::wanted()
    }

    /// One stop on, or back. Past the last one: the web page, if there is one.
    pub(super) fn step(&mut self, back: bool) {
        let list = self.stops();
        if list.is_empty() {
            return;
        }
        let card = self.hits.iter().any(|(_, h)| access::is_card(h));
        if card && self.kb.before.is_none() {
            // A card with a text box took the keys by itself: this is where they go when it shuts.
            self.kb.before = self.kb.at.clone().filter(|h| !list.iter().any(|s| s.hit() == Some(h)));
        }
        let Some(at) = self.at_in(&list) else {
            let first = if back { list.len() - 1 } else { 0 };
            let n = self.first_of(&list, first);
            self.stand_on(&list[n].clone());
            return;
        };
        let own = list[at].hit().and_then(family);
        let same = |n: usize| own.is_some() && list[n].hit().and_then(family) == own;
        let next = if back { (0..at).rev().find(|n| !same(*n)) } else { (at + 1..list.len()).find(|n| !same(*n)) };
        let leaves = self.is_page_thing(&list[at]) && next.is_none_or(|n| !self.is_page_thing(&list[n]) && list[n].hit().is_some());
        let more = if back { self.page.scroll > 1.0 } else { self.page.scroll < self.page.max - 1.0 };
        if leaves && more && self.kb.go.is_none() && !card {
            self.kb.go = Some(back);
            self.scroll_page(if back { -0.6 } else { 0.6 });
            return;
        }
        match next {
            Some(n) => {
                let n = self.first_of(&list, n);
                self.stand_on(&list[n].clone());
            }
            None if !card && self.state.as_ref().is_some_and(|s| !s.full) => {
                self.kb.at = None;
                self.invalidate();
                send(&self.proxy, json!({"t": "focusPage"}));
            }
            None => {
                let n = self.first_of(&list, if back { list.len() - 1 } else { 0 });
                self.stand_on(&list[n].clone());
            }
        }
    }

    fn arrow(&mut self, vk: u16) -> bool {
        let Some(h) = self.kb.at.clone() else { return false };
        let less = vk == VK_LEFT.0 || vk == VK_UP.0;
        if let Hit::Page(PageHit::Slider(k)) = &h
            && (vk == VK_LEFT.0 || vk == VK_RIGHT.0)
        {
            pages::nudge(self, k, if less { -1 } else { 1 });
            return true;
        }
        let list = self.stops();
        let Some(at) = self.at_in(&list) else { return true };
        let next = match family(&h) {
            Some(f) => {
                let same = |n: &usize| list[*n].hit().and_then(family) == Some(f);
                if less { (0..at).rev().find(same) } else { (at + 1..list.len()).find(same) }
            }
            None => None,
        };
        let next = next.or_else(|| ahead(list[at].r(), &list.iter().map(Stop::r).collect::<Vec<_>>(), vk));
        if let Some(n) = next {
            self.stand_on(&list[n].clone());
        } else if self.is_page_thing(&list[at]) {
            self.scroll_page(if less { -0.4 } else { 0.4 });
        }
        true
    }

    pub(super) fn scroll_page(&mut self, part: f32) {
        let next = (self.page.scroll + part * self.page.view.h).clamp(0.0, self.page.max);
        if next != self.page.scroll {
            self.page.scroll = next;
        }
        self.invalidate();
    }

    /// The mouse's own way, without the mouse: whatever lies over the thing now, this one is pressed.
    pub(super) fn press_thing(&mut self, r: R, h: Hit, menu: bool) {
        let text = matches!(h, Hit::Omni | Hit::NtpSearch | Hit::FilePath | Hit::FileName | Hit::Page(PageHit::Find));
        let (x, y) = if matches!(h, Hit::Menu | Hit::WsChip) || menu { (r.x + 8.0, r.bottom()) } else { (r.x + r.w / 2.0, r.y + r.h / 2.0) };
        let kept = self.kb.at.clone();
        self.aim = Some(h);
        if menu {
            self.click_off(&self.aim.clone());
            self.context(x, y);
        } else {
            self.mouse_down(x, y, false);
            self.mouse_up(x, y);
        }
        self.aim = None;
        self.kb.at = if text { None } else { kept };
        self.kb.seek = LOOKS;
        self.invalidate();
    }

    pub(super) fn walk_to(&mut self, h: Hit, focus: bool) {
        let list = self.stops();
        let Some(s) = list.iter().find(|s| s.hit() == Some(&h)).cloned() else { return };
        if focus {
            self.stand_on(&s);
        } else {
            let kept = self.kb.at.replace(h);
            self.bring_into_view();
            self.kb.at = kept;
        }
    }

    pub(super) fn walk_key(&mut self, vk: u32) -> bool {
        let vk = vk as u16;
        let down = |k: u16| unsafe { GetKeyState(k as i32) } < 0;
        let (shift, ctrl, alt) = (down(VK_SHIFT.0), down(VK_CONTROL.0), down(VK_MENU.0));
        if ctrl || alt || self.menu.is_some() {
            return false;
        }
        let page = self.state.as_ref().is_some_and(|s| s.panel != "none") && self.page.font_pick.is_none() && self.cards_open() == 0;
        let on = self.kb.at.is_some();
        match vk {
            v if v == VK_TAB.0 => self.step(shift),
            v if on && (v == VK_LEFT.0 || v == VK_RIGHT.0 || v == VK_UP.0 || v == VK_DOWN.0) => return self.arrow(v),
            v if on && (v == VK_RETURN.0 || v == VK_SPACE.0) => {
                let (list, h) = (self.stops(), self.kb.at.clone());
                let Some(Stop::Thing(r, h)) = list.into_iter().find(|s| s.hit() == h.as_ref()) else { return true };
                self.press_thing(r, h, false);
            }
            v if on && (v == VK_APPS.0 || v == VK_F10.0 && shift) => {
                let (list, h) = (self.stops(), self.kb.at.clone());
                let Some(Stop::Thing(r, h)) = list.into_iter().find(|s| s.hit() == h.as_ref()) else { return true };
                self.press_thing(r, h, true);
            }
            v if v == VK_DELETE.0 => match self.kb.at {
                Some(Hit::Tab(id)) => send(&self.proxy, json!({"t": "close", "id": id})),
                _ => return false,
            },
            v if on && (v == VK_HOME.0 || v == VK_END.0) => {
                let list = self.stops();
                let f = self.kb.at.as_ref().and_then(family);
                let mut mine = (0..list.len()).filter(|n| f.is_none() || list[*n].hit().and_then(family) == f);
                if let Some(n) = if v == VK_HOME.0 { mine.next() } else { mine.next_back() } {
                    self.stand_on(&list[n].clone());
                }
            }
            v if page && (v == VK_NEXT.0 || v == VK_PRIOR.0) => self.scroll_page(if v == VK_NEXT.0 { 0.85 } else { -0.85 }),
            v if page && !on && (v == VK_DOWN.0 || v == VK_UP.0) => self.scroll_page(if v == VK_DOWN.0 { 0.12 } else { -0.12 }),
            _ => return false,
        }
        true
    }

    /// Esc with nothing left to shut: back to the page.
    pub(super) fn stop_walking(&mut self) -> bool {
        if self.kb.at.take().is_none() {
            return false;
        }
        self.invalidate();
        send(&self.proxy, json!({"t": "focusPage"}));
        true
    }

    /// Address bar, tabs, page, and round again. False: the keys go to the web page.
    pub(super) fn next_pane(&mut self, back: bool) -> bool {
        let Some(s) = self.state.clone() else { return false };
        let f = unsafe { GetFocus() };
        let list = self.stops();
        let st = R::new(s.stage.0, s.stage.1, s.stage.2, s.stage.3);
        let in_page = |r: R| s.full && st.contains(r.x + r.w / 2.0, r.y + r.h / 2.0);
        let here = self.at_in(&list).filter(|_| f == self.hwnd && self.kb.at.is_some() || self.boxes().iter().any(|b| b.1 == f)).map(|n| list[n].r());
        let now = match here {
            _ if self.editing && f == self.edit => 1,
            Some(r) if in_page(r) => 3,
            Some(_) => 2,
            None => 0,
        };
        let round: &[u8] = if s.full { &[1, 2, 3] } else { &[1, 2, 0] };
        let at = round.iter().position(|p| *p == now);
        let next = match (at, back) {
            (Some(n), false) => round[(n + 1) % 3],
            (Some(n), true) => round[(n + 2) % 3],
            (None, false) => 1,
            (None, true) => 2,
        };
        match next {
            1 => {
                self.kb.at = None;
                self.begin_edit();
                unsafe {
                    let _ = SetFocus(Some(self.edit));
                    SendMessageW(self.edit, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
                }
                self.invalidate();
            }
            2 => {
                let tab = list.iter().find(|x| x.hit() == Some(&Hit::Tab(s.active))).or_else(|| list.iter().find(|x| !in_page(x.r()) && x.hit().is_some()));
                let Some(x) = tab.cloned() else { return false };
                self.stand_on(&x);
            }
            3 if self.ntp_visible() => {
                self.kb.at = None;
                self.focus_ntp();
                self.invalidate();
            }
            3 => {
                let Some(x) = list.iter().find(|x| in_page(x.r())).cloned() else { return false };
                self.stand_on(&x);
            }
            _ => {
                self.kb.at = None;
                if self.editing {
                    self.end_edit();
                }
                self.invalidate();
                return false;
            }
        }
        true
    }

    /// True when it had to scroll, and wants another look.
    fn bring_into_view(&mut self) -> bool {
        let Some(h) = self.kb.at.clone() else { return false };
        let Some(r) = self.hits.iter().find(|(_, k)| *k == h).map(|(r, _)| *r) else { return false };
        let tab = matches!(h, Hit::Tab(_) | Hit::Folder(_));
        let page = self.is_page_thing(&Stop::Thing(r, h));
        if !tab && !page {
            return false;
        }
        let v = if tab { self.list_view } else { self.page.view };
        let (scroll, max) = if tab { (self.scroll, self.list_max) } else { (self.page.scroll, self.page.max) };
        let room = if tab { 30.0 } else { (v.h * 0.2).min(110.0) };
        let by = if r.y < v.y + room { r.y - v.y - room } else if r.bottom() > v.bottom() - room { r.bottom() - v.bottom() + room } else { 0.0 };
        let next = (scroll + by).clamp(0.0, max);
        if (next - scroll).abs() < 1.0 {
            return false;
        }
        if tab {
            self.scroll = next;
        } else {
            self.page.scroll = next;
        }
        true
    }

    /// After a paint: what the paint moved, opened or took away.
    pub(super) fn settle_walk(&mut self) {
        let panel = self.state.as_ref().map_or("none", |s| s.panel);
        if std::mem::replace(&mut self.kb.panel, panel) != panel && panel != "none" && self.kb.at.take().is_some() {
            // A page opened by key: the next Tab starts at its top.
            self.invalidate();
            return;
        }
        if let Some(back) = self.kb.go {
            self.step(back);
            self.kb.go = None;
            return;
        }
        let Some(h) = self.kb.at.clone() else { return };
        if self.menu.is_some() || !self.kb.on {
            return;
        }
        let list = self.stops();
        if let Some(s) = list.iter().find(|s| s.hit() == Some(&h)) {
            self.kb.was = Some(s.r());
            if self.kb.seek > 0 {
                self.kb.seek -= 1;
                if self.bring_into_view() {
                    self.invalidate();
                } else {
                    self.kb.seek = 0;
                }
            }
            return;
        }
        let card = self.hits.iter().any(|(_, h)| access::is_card(h));
        let next = if card {
            self.kb.before.get_or_insert(h);
            list.first().cloned()
        } else {
            let before = self.kb.before.take();
            list.iter().find(|s| before.is_some() && s.hit() == before.as_ref()).cloned().or_else(|| self.at_in(&list).map(|n| list[n].clone()))
        };
        if let Some(s) = next {
            self.stand_on(&s);
        }
    }

    pub(super) fn draw_ring(&mut self) {
        let Some(h) = self.kb.at.as_ref().filter(|_| self.kb.on && self.menu.is_none()) else { return };
        let Some((mut r, h)) = self.hits.iter().find(|(_, k)| k == h).cloned() else { return };
        if self.is_page_thing(&Stop::Thing(r, h)) {
            let v = self.page.view;
            let (top, end) = (r.y.max(v.y), r.bottom().min(v.bottom()));
            r = R::new(r.x, top, r.w, end - top);
        }
        if r.h < 2.0 {
            return;
        }
        let th = self.look.theme;
        let round = if self.look.ascii() { 0.0 } else if r.h <= 52.0 { self.look.round(r.h) } else { self.look.r_card };
        self.gfx.ring_box(r, round, if self.look.ascii() { 2.0 } else { 4.0 }, th.text, th.bg);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrows_go_to_what_lies_that_way() {
        let r = |x: f32, y: f32| R::new(x, y, 40.0, 20.0);
        let list = [r(0.0, 0.0), r(100.0, 0.0), r(0.0, 50.0), r(100.0, 45.0), r(300.0, 200.0)];
        assert_eq!(ahead(list[0], &list, VK_DOWN.0), Some(2), "straight down, though the other one is nearer in height");
        assert_eq!(ahead(list[0], &list, VK_RIGHT.0), Some(1));
        assert_eq!(ahead(list[3], &list, VK_LEFT.0), Some(2));
        assert_eq!(ahead(list[3], &list, VK_UP.0), Some(1));
        assert_eq!(ahead(list[0], &list, VK_UP.0), None);
        assert_eq!(ahead(list[2], &list, VK_DOWN.0), Some(4), "the only one below");
    }

    #[test]
    fn the_tabs_are_one_stop_and_two_choices_are_two() {
        assert_eq!(family(&Hit::Tab(1)), family(&Hit::Tab(2)));
        assert_ne!(family(&Hit::Page(PageHit::Seg("theme", "dark"))), family(&Hit::Page(PageHit::Seg("look", "glass"))));
        assert_eq!(family(&Hit::Page(PageHit::Toggle("mute"))), None);
    }
}
