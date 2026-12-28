//! What moves in the ASCII look. All of it ends by itself, and Settings > Motion turns it off.

use super::*;

const CLOCK_MS: u32 = 460;
const CARD_MS: u32 = 190;
const TITLE_MS: u32 = 260;
const GONE_MS: u32 = 200;
const BAR_MS: u32 = 380;
/// More tabs than this at once is a clean-up, and nobody waits for that.
const GONE_MOST: usize = 3;
const PULSE: usize = 8;

/// The same number for the same two, and no pattern to see in it.
pub(super) fn toss(a: usize, b: usize) -> usize {
    let mut x = (a as u32).wrapping_mul(0x9E37_79B1) ^ (b as u32).wrapping_add(0x51).wrapping_mul(0x85EB_CA6B);
    x = (x ^ (x >> 15)).wrapping_mul(0x2C1B_3C6D);
    (x ^ (x >> 13)) as usize
}

/// A row of text on its way out: letters, then dots, then nothing.
fn crumble(name: &str, p: f32) -> String {
    let step = |n: usize, c: char| {
        let at = (toss(n, name.len()) % 100) as f32 / 100.0 * 0.6;
        if c == ' ' || p >= at + 0.4 {
            ' '
        } else if p < at {
            c
        } else if p < at + 0.2 {
            [':', '*', '%'][toss(n, 7) % 3]
        } else {
            '.'
        }
    };
    name.chars().enumerate().map(|(n, c)| step(n, c)).collect()
}

impl Inner {
    /// 0 to 1, once, from the first frame that asks. 1 at once where nothing may move.
    fn act(&mut self, id: Id, ms: u32) -> f32 {
        if self.gfx.measuring() {
            return 1.0;
        }
        self.motion.set_config(self.look.motion);
        let p = self.motion.enter(id, Prop::Progress, 0.0, 1.0, ms, Ease::OutCubic);
        self.motion.set_config(ascii::still());
        p.min(1.0)
    }

    /// How far the clock is from the old digits to the new ones, in `gfx::lamp::TURNS` steps, and the old ones.
    pub(super) fn clock_turn(&mut self, digits: [Option<char>; 4]) -> ([Option<char>; 4], u8) {
        let id = || Id::Named("clock-turn");
        self.motion.set_config(self.look.motion);
        let p = if self.clock_shows.0 == digits {
            self.motion.tween(id(), Prop::Progress, 1.0, CLOCK_MS, Ease::OutCubic)
        } else {
            let first = self.clock_shows.0 == [None; 4];
            self.clock_shows = (digits, if first { digits } else { self.clock_shows.0 });
            self.motion.restart(id(), Prop::Progress, if first { 1.0 } else { 0.0 }, 1.0, CLOCK_MS, Ease::OutCubic)
        };
        self.motion.set_config(ascii::still());
        let step = (p * gfx::lamp::TURNS as f32) as u8;
        (if step >= gfx::lamp::TURNS { digits } else { self.clock_shows.1 }, step)
    }

    pub(super) fn card_act(&mut self, r: R) -> f32 {
        let id = match self.card_name.get() {
            "" => Id::Spot(r.x as i32, r.y as i32),
            name => Id::Card(name),
        };
        self.act(id, CARD_MS)
    }

    /// The part of a page's name that is typed by now, and the cursor behind it.
    pub(super) fn typed_so_far(&mut self, title: &str, words: &str) -> (String, bool) {
        let at = title.bytes().fold(7, |a, b| toss(a, b as usize) & 0x7fff);
        let p = self.act(Id::Spot(-1, at as i32), TITLE_MS);
        let n = words.chars().count();
        (words.chars().take((p * n as f32).ceil() as usize).collect(), p < 1.0)
    }

    /// Closed tabs that still stand in the list: where, and how far gone.
    pub(super) fn leaving(&mut self) -> Vec<(UiTab, f32, f32)> {
        if !self.look.motion.enabled || self.closing.len() > GONE_MOST {
            return Vec::new();
        }
        let all: Vec<(UiTab, f32)> = self.closing.iter().filter(|c| c.y > 0.0).map(|c| (c.tab.clone(), c.y)).collect();
        let mut out: Vec<_> = all.into_iter().map(|(t, y)| { let p = self.act(Id::Ghost(t.id), GONE_MS); (t, y, p) }).filter(|g| g.2 < 1.0).collect();
        out.sort_by(|a, b| a.1.total_cmp(&b.1));
        out
    }

    pub(super) fn typed_ghost(&self, t: &UiTab, r: R, p: f32) {
        let cw = self.cell().0;
        let name: String = Self::tab_name(t).chars().take(((r.w / cw) as usize).saturating_sub(5)).collect();
        self.gfx.put(&crumble(&name, p), r.x + 3.0 * cw, r.y + r.h / 2.0, false, self.look.theme.dim);
    }

    /// The share of the memory bar a tab has now, on its way to `cells`.
    pub(super) fn mem_cells(&mut self, id: u64, cells: usize) -> usize {
        self.motion.set_config(self.look.motion);
        let w = self.motion.enter(Id::Tab(id), Prop::W, 0.0, cells as f32, BAR_MS, Ease::OutCubic);
        self.motion.set_config(ascii::still());
        w.round().max(0.0) as usize
    }

    /// A download's bar. While bytes come in, a pulse runs to its head.
    pub(super) fn typed_load(&mut self, r: R, part: f32, state: &str, speed: u64) {
        let th = self.look.theme;
        let cw = self.cell().0;
        let cy = r.y + r.h / 2.0;
        let cells = (r.w / cw) as usize;
        let done = ((part.clamp(0.0, 1.0) * cells as f32) as usize).clamp(1, cells.max(1));
        let live = state == "progress" && speed > 0;
        let edge = self.look.cells().map_or(th.line, |c| c.edge);
        self.gfx.put(&".".repeat(cells.saturating_sub(done)), r.x + done as f32 * cw, cy, false, edge);
        let at = (self.born.elapsed().as_millis() / LOAD_MS as u128) as usize % (done + PULSE);
        let runs = live && self.look.motion.enabled;
        let lit = |n: usize| runs && at >= n && at - n < done - 1;
        let bar: String = (0..done - 1).map(|k| if (0..3).any(|n| lit(n) && at - n == k) { ' ' } else { '=' }).collect();
        self.gfx.put(&bar, r.x, cy, true, if live { th.text } else { th.dim });
        self.gfx.put(if live { ">" } else { "|" }, r.x + (done - 1) as f32 * cw, cy, true, if live { th.accent } else { th.dim });
        if runs {
            self.loads = true;
            for (n, sign) in ["#", "*", "+"].into_iter().enumerate() {
                if lit(n) {
                    self.gfx.put(sign, r.x + (at - n) as f32 * cw, cy, true, th.accent);
                }
            }
        }
    }

    /// Runs only while a download's bar is on screen and bytes come in.
    pub(super) fn load_timer(&mut self) {
        let want = std::mem::take(&mut self.loads);
        if want != self.loading {
            self.loading = want;
            unsafe {
                if want {
                    SetTimer(Some(self.hwnd), TIMER_LOAD, LOAD_MS, None);
                } else {
                    let _ = KillTimer(Some(self.hwnd), TIMER_LOAD);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_closed_tab_goes_letter_by_letter_and_leaves_nothing() {
        let name = "The Rust Programming Language";
        assert_eq!(crumble(name, 0.0).chars().zip(name.chars()).filter(|(a, b)| a != b).count(), name.chars().enumerate().filter(|(n, c)| *c != ' ' && toss(*n, name.len()) % 100 == 0).count());
        assert_eq!(crumble(name, 1.0).trim(), "");
        let mut left = usize::MAX;
        for p in [0.2, 0.4, 0.6, 0.8, 1.0] {
            let now = crumble(name, p).chars().filter(|c| *c != ' ').count();
            assert!(now <= left, "{p}");
            assert_eq!(crumble(name, p).chars().count(), name.chars().count(), "nothing moves sideways");
            left = now;
        }
        assert_eq!(crumble("añ→b", 0.5).chars().count(), 4);
    }
}
