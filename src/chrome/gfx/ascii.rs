//! The ASCII look: every box, bar and sign out of the characters of one font, in cells of one width.

use std::{borrow::Cow, cell::RefCell, collections::HashMap, mem::ManuallyDrop};

use windows::Win32::Graphics::DirectWrite::*;
use windows::core::{BOOL, HSTRING, Interface};
use windows_numerics::Vector2;

use super::{Align, Color, Font, Gfx, R};

const CELL_W: f32 = 8.0;
const CELL_H: f32 = 18.0;
/// A box lower than this is a button: `[ word ]`. A higher one gets a frame.
const BUTTON_H: f32 = 40.0;
const BAR_H: f32 = 9.0;

#[derive(Clone, PartialEq, Debug)]
pub struct Ask {
    pub scale: f32,
    pub lines: bool,
    pub bg: Color,
    pub edge: Color,
    pub band: Option<Color>,
}

pub struct Cells {
    pub w: f32,
    pub h: f32,
    ask: Ask,
    dpi: f32,
    family: String,
    pub(super) em: f32,
    pub(super) base: f32,
    pub(super) faces: [IDWriteFontFace; 2],
    glyphs: RefCell<HashMap<char, u16>>,
    pub(super) shapes: RefCell<Option<super::lamp::Shapes>>,
    pub(super) clock: RefCell<Option<super::lamp::Drawn>>,
}

/// How big a cell is, in units. `k` is the pixels in one unit: a cell is whole pixels.
pub fn cell_of(scale: f32, k: f32) -> (f32, f32) {
    ((CELL_W * scale * k).round().max(4.0) / k, (CELL_H * scale * k).round().max(8.0) / k)
}

/// The column nearest to `x`.
fn column(x: f32, w: f32) -> f32 {
    (x / w + 0.501).floor() * w
}

/// `s` cut at its spaces into rows of `room` signs.
fn rows(s: &str, room: usize) -> Vec<String> {
    let mut out = vec![String::new()];
    for word in s.split(' ') {
        let last = out.last_mut().expect("one row");
        if last.is_empty() {
            last.push_str(word);
        } else if last.chars().count() + 1 + word.chars().count() <= room {
            last.push(' ');
            last.push_str(word);
        } else {
            out.push(word.into());
        }
    }
    out
}

/// The typed form of a sign that is not on a typewriter.
pub fn plain(s: &str) -> Cow<'_, str> {
    if s.is_ascii() {
        return Cow::Borrowed(s);
    }
    let mut out = String::with_capacity(s.len());
    for (n, c) in s.chars().enumerate() {
        match c {
            '…' => out.push_str(".."),
            '·' | '•' if n == 0 => out.push('*'),
            '·' if out.ends_with(' ') => {}
            '·' | '\u{a0}' | '\u{202f}' => out.push(' '),
            '•' => out.push('*'),
            '—' | '–' | '−' => out.push('-'),
            '‘' | '’' => out.push('\''),
            '“' | '”' => out.push('"'),
            '→' => out.push_str("->"),
            '↑' => out.push('^'),
            '↓' => out.push('v'),
            '←' => out.push_str("<-"),
            '×' => out.push('x'),
            c => out.push(c),
        }
    }
    Cow::Owned(out)
}

fn sign(name: &str) -> &'static str {
    match name {
        "back" => "<-",
        "fwd" | "external" | "send" => "->",
        "reload" => "F5",
        "stop" | "close" => "x",
        "min" => "_",
        "max" | "restore" => "[]",
        "sidebar" => "<<",
        "unfold" => ">>",
        "plus" => "+",
        "search" | "play" => ">",
        "globe" | "home" | "https" => "/",
        "tab" => "=",
        "lock" => "#",
        "key" => "o-",
        "folder" => ">",
        "folder-open" | "download" => "v",
        "clock" | "history" => "o",
        "star" | "star-on" | "bookmark" | "check" | "pin" => "*",
        "pause" => "||",
        "next" => ">|",
        "sound" => "~",
        "muted" => "-",
        "mic" => "o",
        "alert" | "danger" | "zap" | "unlink" => "!",
        "info" => "i",
        "redirect" => "=>",
        "split" => "||",
        "pip" => "^",
        "leaf" => ",",
        "sliders" => "=",
        "dashboard" | "grid" => "::",
        "bot" => "ai",
        "type" | "languages" => "Aa",
        "palette" => "*",
        "shield" => "#",
        "keyboard" => "=",
        "shapes" => "+",
        "wind" => "~",
        "mask" => "?",
        "cookie" => "o",
        "eraser" => "-",
        "image" => "[]",
        _ => "",
    }
}

/// How much two colours differ to the eye, 1 to 21.
fn contrast(a: Color, b: Color) -> f32 {
    let lum = |c: Color| {
        let f = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        0.2126 * f(c.0) + 0.7152 * f(c.1) + 0.0722 * f(c.2)
    };
    let (x, y) = (lum(a) + 0.05, lum(b) + 0.05);
    x.max(y) / x.min(y)
}

fn same(a: Color, b: Color) -> bool {
    (a.0 - b.0).abs() + (a.1 - b.1).abs() + (a.2 - b.2).abs() < 0.012
}

impl Gfx {
    /// The cells for this look, or none. Asked on every state, so it does nothing when nothing changed.
    pub fn set_ascii(&mut self, want: Option<Ask>) {
        let Some(ask) = want else {
            if self.ascii.take().is_some() {
                self.forget_sizes();
            }
            return;
        };
        if self.ascii.as_ref().is_some_and(|c| c.dpi == self.dpi && c.family == self.mono_family && c.ask.scale == ask.scale) {
            if let Some(c) = &mut self.ascii {
                c.ask = ask;
            }
            return;
        }
        self.ascii = self.cells(ask);
        self.forget_sizes();
    }

    fn forget_sizes(&mut self) {
        self.formats.borrow_mut().clear();
        self.sizes.borrow_mut().clear();
        self.ellipsis.borrow_mut().clear();
    }

    pub fn refit(&mut self) {
        if let Some(c) = &self.ascii {
            let ask = c.ask.clone();
            self.set_ascii(Some(ask));
        }
    }

    fn cells(&self, ask: Ask) -> Option<Cells> {
        let k = self.dpi / 96.0;
        let (w, h) = cell_of(ask.scale, k);
        let faces = [self.mono_face(DWRITE_FONT_WEIGHT_NORMAL)?, self.mono_face(DWRITE_FONT_WEIGHT_BOLD)?];
        unsafe {
            let mut m = DWRITE_FONT_METRICS::default();
            faces[0].GetMetrics(&mut m);
            let units = m.designUnitsPerEm.max(1) as f32;
            let (mut id, mut g) = (0u16, DWRITE_GLYPH_METRICS::default());
            faces[0].GetGlyphIndices(&('0' as u32), 1, &mut id).ok()?;
            faces[0].GetDesignGlyphMetrics(&id, 1, &mut g, false).ok()?;
            let em = w / (g.advanceWidth.max(1) as f32 / units);
            let base = (m.ascent as f32 - m.descent as f32) / units * em / 2.0;
            Some(Cells { w, h, ask, dpi: self.dpi, family: self.mono_family.clone(), em, base, faces, glyphs: RefCell::new(HashMap::new()), shapes: RefCell::new(None), clock: RefCell::new(None) })
        }
    }

    /// The family for the cells: the person's, if all its signs are as wide as each other.
    pub fn even_family(&self, want: &str) -> String {
        const SAFE: &str = "Consolas";
        let mut last = self.even.borrow_mut();
        if last.0 != want {
            let even = self.face_of(want, DWRITE_FONT_WEIGHT_NORMAL).is_some_and(|f| unsafe {
                let (mut ids, mut m) = ([0u16; 2], [DWRITE_GLYPH_METRICS::default(); 2]);
                f.GetGlyphIndices([b'i' as u32, b'W' as u32].as_ptr(), 2, ids.as_mut_ptr()).is_ok()
                    && f.GetDesignGlyphMetrics(ids.as_ptr(), 2, m.as_mut_ptr(), false).is_ok()
                    && m[0].advanceWidth == m[1].advanceWidth
            });
            *last = (want.into(), if even { want.into() } else { SAFE.into() });
        }
        last.1.clone()
    }

    fn mono_face(&self, weight: DWRITE_FONT_WEIGHT) -> Option<IDWriteFontFace> {
        self.face_of(&self.mono_family, weight)
    }

    fn face_of(&self, family: &str, weight: DWRITE_FONT_WEIGHT) -> Option<IDWriteFontFace> {
        unsafe {
            let mut c: Option<IDWriteFontCollection1> = None;
            self.dw.GetSystemFontCollection(false, &mut c, false).ok()?;
            let c = c?.cast::<IDWriteFontCollection>().ok()?;
            let (mut n, mut found) = (0u32, BOOL(0));
            c.FindFamilyName(&HSTRING::from(family), &mut n, &mut found).ok()?;
            let family = found.as_bool().then(|| c.GetFontFamily(n).ok())??;
            family.GetFirstMatchingFont(weight, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL).ok()?.CreateFontFace().ok()
        }
    }

    /// One size, one face, thin or bold: what any font is in this look.
    pub(super) fn typed(&self, f: Font) -> Font {
        if self.ascii.is_none() {
            return f;
        }
        Font { face: super::Face::Mono, size10: 0, weight: if f.weight >= 550 { 700 } else { 400 }, italic: false, align: f.align }
    }

    pub fn typed_size(&self) -> Option<f32> {
        self.ascii.as_ref().map(|c| c.em)
    }

    /// None when the font lacks a sign: then DirectWrite finds another font for the whole line.
    pub(super) fn ids(&self, c: &Cells, s: &str) -> Option<Vec<u16>> {
        let mut known = c.glyphs.borrow_mut();
        s.chars()
            .map(|ch| {
                let id = *known.entry(ch).or_insert_with(|| {
                    let mut id = 0u16;
                    let _ = unsafe { c.faces[0].GetGlyphIndices(&(ch as u32), 1, &mut id) };
                    id
                });
                (id != 0).then_some(id)
            })
            .collect()
    }

    pub(super) fn typed_w(&self, s: &str) -> Option<f32> {
        let c = self.ascii.as_ref()?;
        self.ids(c, s).map(|v| v.len() as f32 * c.w)
    }

    /// The column of the window that `x` stands in. Everything typed stands in one, or two rows never line up.
    pub fn col(&self, x: f32) -> f32 {
        self.ascii.as_ref().map_or(x, |c| column(x, c.w))
    }

    pub fn cols(&self, r: R) -> R {
        let x = self.col(r.x);
        R::new(x, r.y, self.col(r.right()) - x, r.h)
    }

    fn run(&self, ids: &[u16], x: f32, cy: f32, adv: f32, bold: bool, ink: Color) {
        self.glyphs(ids, &vec![adv; ids.len()], &[], x, cy, bold, ink);
    }

    /// Every sign at its own place, counted from `x` and `cy`.
    pub(super) fn scatter(&self, ids: &[u16], at: &[DWRITE_GLYPH_OFFSET], x: f32, cy: f32, bold: bool, ink: Color) {
        self.glyphs(ids, &vec![0.0; ids.len()], at, x, cy, bold, ink);
    }

    fn glyphs(&self, ids: &[u16], adv: &[f32], off: &[DWRITE_GLYPH_OFFSET], x: f32, cy: f32, bold: bool, ink: Color) {
        let Some(c) = &self.ascii else { return };
        if ids.is_empty() || ink.3 <= 0.004 || self.quiet.get() {
            return;
        }
        let k = self.dpi / 96.0;
        let at = Vector2 { X: (x * k).round() / k, Y: ((cy + c.base) * k).round() / k };
        let mut run = DWRITE_GLYPH_RUN {
            fontFace: ManuallyDrop::new(Some(c.faces[bold as usize].clone())),
            fontEmSize: c.em,
            glyphCount: ids.len() as u32,
            glyphIndices: ids.as_ptr(),
            glyphAdvances: adv.as_ptr(),
            glyphOffsets: if off.is_empty() { std::ptr::null() } else { off.as_ptr() },
            isSideways: BOOL(0),
            bidiLevel: 0,
        };
        unsafe {
            self.t().DrawGlyphRun(at, &run, self.b(ink), DWRITE_MEASURING_MODE_NATURAL);
            ManuallyDrop::drop(&mut run.fontFace);
        }
    }

    /// Characters from `x` on, their middle at `cy`. No cutting.
    pub fn put(&self, s: &str, x: f32, cy: f32, bold: bool, ink: Color) {
        if let Some(c) = &self.ascii
            && let Some(ids) = self.ids(c, s)
        {
            self.run(&ids, column(x, c.w), cy, c.w, bold, ink);
        }
    }

    /// Characters with their middle at `cx`, between two columns if it must be.
    pub fn put_mid(&self, s: &str, cx: f32, cy: f32, bold: bool, ink: Color) {
        if let Some(c) = &self.ascii
            && let Some(ids) = self.ids(c, s)
        {
            self.run(&ids, cx - ids.len() as f32 * c.w / 2.0, cy, c.w, bold, ink);
        }
    }

    /// True when it is drawn.
    pub(super) fn type_text(&self, s: &str, r: R, f: Font, ink: Color) -> bool {
        let Some(c) = &self.ascii else { return false };
        let Some(mut ids) = self.ids(c, s) else { return false };
        let r = self.cols(r);
        let room = (r.w / c.w).round().max(0.0) as usize;
        if ids.len() > room {
            let Some(dots) = self.ids(c, "..") else { return false };
            ids.truncate(if room > 3 { room - 2 } else { room });
            if room > 3 {
                ids.extend(dots);
            }
        }
        let w = ids.len() as f32 * c.w;
        let x = match f.align {
            Align::Left => r.x,
            Align::Center => r.x + ((r.w - w) / c.w / 2.0).floor() * c.w,
            Align::Right => r.right() - w,
        };
        self.run(&ids, x, r.y + r.h / 2.0, c.w, f.weight >= 550, ink);
        true
    }

    /// Words in as many rows as they need, a cell apart. True when they are drawn.
    pub(super) fn type_rows(&self, s: &str, r: R, f: Font, ink: Color) -> bool {
        let Some(c) = &self.ascii else { return false };
        if self.ids(c, s).is_none() {
            return false;
        }
        let r = self.cols(r);
        for (n, l) in rows(s, (r.w / c.w).round() as usize).iter().enumerate() {
            self.type_text(l, R::new(r.x, r.y + n as f32 * c.h, r.w, c.h), f, ink);
        }
        true
    }

    fn row_of(&self, ch: char, x: f32, right: f32, cy: f32, bold: bool, ink: Color) {
        let Some(c) = &self.ascii else { return };
        let (x, right) = (column(x, c.w), column(right, c.w));
        let n = ((right - x) / c.w).round() as usize;
        if n == 0 {
            return;
        }
        if let Some(id) = self.ids(c, ch.encode_utf8(&mut [0; 4])) {
            self.run(&vec![id[0]; n], x, cy, c.w, bold, ink);
        }
    }

    fn column_of(&self, ch: char, x: f32, top: f32, bottom: f32, ink: Color) {
        let Some(c) = &self.ascii else { return };
        let n = ((bottom - top) / c.h).ceil() as usize;
        if n == 0 {
            return;
        }
        let step = (bottom - top) / n as f32;
        if let Some(id) = self.ids(c, ch.encode_utf8(&mut [0; 4])) {
            let at: Vec<_> = (0..n).map(|i| DWRITE_GLYPH_OFFSET { advanceOffset: 0.0, ascenderOffset: -(i as f32) * step }).collect();
            self.scatter(&vec![id[0]; n], &at, column(x, c.w), top + step / 2.0, false, ink);
        }
    }

    fn thin(&self, x1: f32, y1: f32, x2: f32, y2: f32, ink: Color) {
        if self.quiet.get() {
            return;
        }
        let k = self.dpi / 96.0;
        let snap = |v: f32| ((v * k).floor() + 0.5) / k;
        unsafe { self.t().DrawLine(Vector2 { X: snap(x1), Y: snap(y1) }, Vector2 { X: snap(x2), Y: snap(y2) }, self.b(ink), 1.0 / k, None) };
    }

    /// A line across, its middle at `cy`. `double` is the strong one, under a page's name.
    pub fn rule(&self, x: f32, right: f32, cy: f32, double: bool, ink: Color) {
        let Some(c) = &self.ascii else { return };
        if !c.ask.lines {
            return self.row_of(if double { '=' } else { '-' }, x, right, cy, false, ink);
        }
        let (x, right) = (column(x, c.w), column(right, c.w));
        if double {
            self.thin(x, cy - 1.5, right, cy - 1.5, ink);
            self.thin(x, cy + 1.5, right, cy + 1.5, ink);
        } else {
            self.thin(x, cy, right, cy, ink);
        }
    }

    /// `[ words ]` standing in a line. The width it took.
    pub fn plate(&self, s: &str, x: f32, cy: f32, ink: Color, edge: Color) -> f32 {
        let Some(c) = &self.ascii else { return 0.0 };
        let w = self.measure_own(s, Font::ui(12.0, 700));
        if c.ask.lines {
            self.put(s, x + c.w, cy, true, ink);
            return w + 2.0 * c.w;
        }
        self.put("[", x, cy, false, edge);
        self.put(s, x + 2.0 * c.w, cy, true, ink);
        self.put("]", x + w + 3.0 * c.w, cy, false, edge);
        w + 4.0 * c.w
    }

    pub fn plate_w(&self, s: &str) -> f32 {
        let Some(c) = &self.ascii else { return 0.0 };
        self.measure_own(s, Font::ui(12.0, 700)) + if c.ask.lines { 2.0 } else { 4.0 } * c.w
    }

    /// A rule with a name in it, and maybe one more at its right end. Gives back where that one is.
    pub fn ruled(&self, x: f32, right: f32, cy: f32, title: &str, ink: Color, more: Option<(&str, Color)>, edge: Color) -> R {
        self.ruled_in(x, right, cy, title, ink, more, edge, 0.0)
    }

    /// `inset`: a drawn line starts and ends in the middle of a corner, not at its edge.
    #[allow(clippy::too_many_arguments)]
    fn ruled_in(&self, x: f32, right: f32, cy: f32, title: &str, ink: Color, more: Option<(&str, Color)>, edge: Color, inset: f32) -> R {
        let Some(c) = &self.ascii else { return R::default() };
        let line = |a: f32, b: f32| {
            if inset > 0.0 {
                self.thin(a.max(x + inset), cy, b.min(right - inset), cy, edge);
            } else {
                self.rule(a, b, cy, false, edge);
            }
        };
        let (x, right) = (column(x, c.w), column(right, c.w));
        let mut from = x;
        let mut to = right;
        let mut at = R::default();
        if let Some((s, m)) = more {
            let w = self.plate_w(s);
            at = R::new(right - c.w - w, cy - c.h / 2.0, w, c.h);
            self.plate(s, at.x, cy, m, edge);
            line(at.right(), right);
            to = at.x;
        }
        if !title.is_empty() {
            let room = ((to - x) / c.w).floor() as usize;
            let title: String = if title.chars().count() + 6 > room { title.chars().take(room.saturating_sub(6)).collect() } else { title.into() };
            line(x, x + c.w);
            from = x + c.w + self.plate(&title, x + c.w, cy, ink, edge);
        }
        line(from, to);
        at
    }

    /// A box. Its lines run through the middle of its outermost cells.
    pub fn frame(&self, r: R, title: &str, ink: Color, more: Option<(&str, Color)>, edge: Color) -> R {
        let at = self.lid(r, title, ink, more, edge);
        let r = self.cols(r);
        let Some(c) = &self.ascii else { return at };
        if c.ask.lines {
            self.thin(r.x + c.w / 2.0, r.bottom(), r.right() - c.w / 2.0, r.bottom(), edge);
        } else {
            self.put("+", r.x, r.bottom(), false, edge);
            self.put("+", r.right() - c.w, r.bottom(), false, edge);
            self.rule(r.x + c.w, r.right() - c.w, r.bottom(), false, edge);
        }
        at
    }

    /// A box with no bottom: the box under it has a top, and one line is enough for both.
    pub fn lid(&self, r: R, title: &str, ink: Color, more: Option<(&str, Color)>, edge: Color) -> R {
        let Some(c) = &self.ascii else { return R::default() };
        let r = self.cols(r);
        let (l, rt) = (r.x, r.right() - c.w);
        if c.ask.lines {
            let h = c.w / 2.0;
            let at = self.ruled_in(l, rt + c.w, r.y, title, ink, more, edge, h);
            self.thin(l + h, r.y, l + h, r.bottom(), edge);
            self.thin(rt + h, r.y, rt + h, r.bottom(), edge);
            return at;
        }
        let at = self.ruled(l + c.w, rt, r.y, title, ink, more, edge);
        self.put("+", l, r.y, false, edge);
        self.put("+", rt, r.y, false, edge);
        let gap = c.h / 2.0;
        self.column_of('|', l, r.y + gap, r.bottom() - gap, edge);
        self.column_of('|', rt, r.y + gap, r.bottom() - gap, edge);
        at
    }

    /// The ground of the page: one colour, or paper with bands of three rows, like the paper of a line printer.
    pub fn paper(&self, r: R) {
        let Some(c) = &self.ascii else { return };
        self.fill(r, c.ask.bg);
        let Some(band) = c.ask.band else { return };
        let h = 3.0 * c.h;
        let mut n = (r.y / (2.0 * h)).floor();
        while (2.0 * n + 1.0) * h < r.bottom() {
            let (top, bottom) = (((2.0 * n + 1.0) * h).max(r.y), ((2.0 * n + 2.0) * h).min(r.bottom()));
            if bottom > top {
                self.fill(R::new(r.x, top, r.w, bottom - top), band);
            }
            n += 1.0;
        }
    }

    /// Plain ground under a text box: Windows paints the box in one colour, and a band would show round it.
    pub fn clear(&self, r: R) {
        if let Some(c) = &self.ascii {
            let r = self.cols(r);
            self.fill(R::new(r.x + c.w / 2.0, r.y, r.w - c.w, r.h), c.ask.bg);
        }
    }

    /// One side of a box.
    pub fn wall(&self, x: f32, top: f32, bottom: f32, edge: Color) {
        let Some(c) = &self.ascii else { return };
        if c.ask.lines {
            let x = column(x, c.w);
            self.thin(x + c.w / 2.0, top - c.h / 2.0, x + c.w / 2.0, bottom + c.h / 2.0, edge);
        } else {
            self.column_of('|', x, top, bottom, edge);
        }
    }

    /// A box that is only partly there: two pens start at its left top corner and meet at the right bottom one.
    fn card_part(&self, r: R, edge: Color, shade: Color, part: f32) {
        let Some(c) = &self.ascii else { return };
        let (rt, h) = (r.right() - c.w, r.h);
        let (wide, tall) = (((rt - r.x) / c.w).round(), (h / c.h).round());
        let far = ((wide + tall) * part).floor();
        let (across, down) = (far.min(wide), (far - wide).max(0.0).min(tall));
        let (low, along) = (far.min(tall), (far - tall).max(0.0).min(wide));
        let (x2, y2) = ((r.x + across * c.w).min(rt), (r.y + down * c.h).min(r.bottom()));
        let (y3, x3) = ((r.y + low * c.h).min(r.bottom()), (r.x + along * c.w).min(rt));
        if down > 0.0 {
            self.column_of(':', r.right(), r.y + c.h / 2.0, y2.max(r.y + c.h), shade);
        }
        if along > 1.0 {
            self.row_of(':', r.x + c.w, x3, r.bottom() + c.h * 0.6, false, shade);
        }
        if c.ask.lines {
            let m = c.w / 2.0;
            self.thin(r.x + m, r.y, x2 + m, r.y, edge);
            self.thin(r.x + m, r.y, r.x + m, y3, edge);
            if down > 0.0 {
                self.thin(rt + m, r.y, rt + m, y2, edge);
            }
            if along > 0.0 {
                self.thin(r.x + m, r.bottom(), x3 + m, r.bottom(), edge);
            }
            return;
        }
        self.put("+", r.x, r.y, false, edge);
        self.row_of('=', r.x + c.w, x2, r.y, false, edge);
        if across >= wide {
            self.put("+", rt, r.y, false, edge);
        }
        if y2 > r.y + c.h {
            self.column_of('|', rt, r.y + c.h / 2.0, y2 - c.h / 2.0, edge);
        }
        if y3 > r.y + c.h {
            self.column_of('|', r.x, r.y + c.h / 2.0, y3 - c.h / 2.0, edge);
        }
        if low >= tall {
            self.put("+", r.x, r.bottom(), false, edge);
        }
        if along > 1.0 {
            self.row_of('=', r.x + c.w, x3, r.bottom(), false, edge);
        }
    }

    /// A box that floats: double lines across, and a shadow of colons right and below.
    pub fn card(&self, r: R, edge: Color, shade: Color, part: f32) {
        let Some(c) = &self.ascii else { return };
        let r = self.cols(r);
        if part < 1.0 {
            return self.card_part(r, edge, shade, part);
        }
        self.column_of(':', r.right(), r.y + c.h / 2.0, r.bottom() + c.h / 2.0, shade);
        self.row_of(':', r.x + c.w, r.right(), r.bottom() + c.h * 0.6, false, shade);
        if c.ask.lines {
            self.frame(r, "", edge, None, edge);
            return;
        }
        let rt = r.right() - c.w;
        for y in [r.y, r.bottom()] {
            self.put("+", r.x, y, false, edge);
            self.put("+", rt, y, false, edge);
            self.row_of('=', r.x + c.w, rt, y, false, edge);
        }
        self.column_of('|', r.x, r.y + c.h / 2.0, r.bottom() - c.h / 2.0, edge);
        self.column_of('|', rt, r.y + c.h / 2.0, r.bottom() - c.h / 2.0, edge);
    }

    /// A column of a chart: whole cells of `#`, and a lighter sign for what is left on top.
    pub fn tower(&self, x: f32, wide: usize, floor: f32, height: f32, ink: Color) {
        let Some(c) = &self.ascii else { return };
        let (full, part) = ((height / c.h) as usize, (height / c.h).fract());
        for n in 0..full {
            self.put(&"#".repeat(wide), x, floor - (n as f32 + 0.5) * c.h, false, ink);
        }
        let sign = if part > 0.66 { "=" } else if part > 0.33 { ":" } else if part > 0.02 { "." } else { return };
        self.put(&sign.repeat(wide), x, floor - (full as f32 + 0.5) * c.h, false, ink);
    }

    /// `[===#]` on, `[#...]` off.
    pub fn toggle(&self, x: f32, cy: f32, on: bool, ink: Color, live: Color, faint: Color, edge: Color) {
        let Some(c) = &self.ascii else { return };
        self.put("[", x, cy, false, edge);
        self.put("]", x + 5.0 * c.w, cy, false, edge);
        if on {
            self.put("===", x + c.w, cy, false, ink);
            self.put("#", x + 4.0 * c.w, cy, true, live);
        } else {
            self.put("#", x + c.w, cy, true, faint);
            self.put("...", x + 2.0 * c.w, cy, false, faint);
        }
    }

    pub(super) fn type_round(&self, r: R, ink: Color) -> bool {
        let Some(c) = &self.ascii else { return false };
        if ink.3 <= 0.02 || same(ink, c.ask.bg) {
            return true;
        }
        let cy = r.y + r.h / 2.0;
        if r.h <= BAR_H && r.w > 12.0 {
            let r = self.cols(r);
            self.paper(R::new(r.x, cy - c.h / 2.0 + 1.0, r.w, c.h - 2.0));
            let empty = contrast(ink, c.ask.bg) < 2.6;
            self.row_of(if empty { '.' } else { '#' }, r.x, r.right(), cy, false, if empty { c.ask.edge } else { ink });
        } else if r.w <= BAR_H && r.h >= 2.0 * c.h {
            self.column_of('|', r.x + (r.w - c.w) / 2.0, r.y, r.bottom(), ink);
        } else if r.w <= 12.0 && r.h <= 12.0 {
            self.put("#", r.x + (r.w - c.w) / 2.0, cy, true, ink);
        } else if r.h > c.h && r.h <= 2.5 * c.h {
            let r = self.cols(r);
            self.fill(R::new(r.x, cy - c.h / 2.0, r.w, c.h), ink);
        } else {
            self.fill(self.cols(r), ink);
        }
        true
    }

    pub(super) fn type_stroke(&self, r: R, ink: Color) -> bool {
        let Some(c) = &self.ascii else { return false };
        if r.w < 3.0 * c.w {
            return true;
        }
        if r.h > BUTTON_H {
            self.frame(r, "", ink, None, ink);
            return true;
        }
        let cy = r.y + r.h / 2.0;
        let edge = if contrast(ink, c.ask.bg) < 2.6 { Color(c.ask.edge.0, c.ask.edge.1, c.ask.edge.2, ink.3) } else { ink };
        let r = self.cols(r);
        self.put("[", r.x, cy, false, edge);
        self.put("]", r.right() - c.w, cy, false, edge);
        true
    }

    pub(super) fn type_line(&self, x1: f32, y1: f32, x2: f32, y2: f32, ink: Color) -> bool {
        let Some(c) = &self.ascii else { return false };
        if (y1 - y2).abs() < 0.6 && (x2 - x1).abs() >= 2.0 * c.w {
            self.rule(x1.min(x2), x1.max(x2), y1, false, ink);
            return true;
        }
        if (x1 - x2).abs() < 0.6 && (y2 - y1).abs() >= c.h {
            if c.ask.lines {
                self.thin(x1, y1, x2, y2, ink);
            } else {
                self.column_of('|', x1 - c.w / 2.0, y1.min(y2), y1.max(y2), ink);
            }
            return true;
        }
        false
    }

    pub(super) fn type_dot(&self, cx: f32, cy: f32, r: f32, ink: Color) -> bool {
        let Some(c) = &self.ascii else { return false };
        if r <= 5.0 {
            self.put("*", cx - c.w / 2.0, cy, true, ink);
        } else {
            self.fill(R::new(cx - r, cy - (c.h / 2.0).min(r), 2.0 * r, c.h.min(2.0 * r)), ink);
        }
        true
    }

    pub(super) fn type_icon(&self, name: &str, x: f32, y: f32, s: f32, ink: Color) -> bool {
        let Some(c) = &self.ascii else { return false };
        let sign = sign(name);
        // A hair to the left: a sign half a cell off goes to the column its neighbours start in.
        self.put(sign, x + (s - sign.len() as f32 * c.w) / 2.0 - 0.06 * c.w, y + s / 2.0, true, ink);
        true
    }

    pub(super) fn type_spinner(&self, cx: f32, cy: f32, phase: f32, ink: Color) -> bool {
        let Some(c) = &self.ascii else { return false };
        let n = ((phase * 4.0) as usize).min(3);
        self.put(&"|/-\\"[n..=n], cx - c.w / 2.0, cy, true, ink);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_signs_of_a_typewriter() {
        assert_eq!(plain("35% · 4 MB… – done"), "35%  4 MB.. - done");
        assert_eq!(plain("· Work"), "* Work");
        assert_eq!(plain("Configurações"), "Configurações");
        assert!(matches!(plain("abc"), Cow::Borrowed(_)));
    }

    #[test]
    fn what_is_as_wide_stays_as_wide_wherever_it_starts() {
        for n in 0..80 {
            let x = 100.0 + n as f32 / 10.0;
            assert_eq!(((column(x + 24.0, 8.0) - column(x, 8.0)) / 8.0).round(), 3.0, "{x}");
            assert!((column(x, 8.0) - x).abs() <= 4.01);
        }
    }

    #[test]
    fn rows_break_at_spaces() {
        assert_eq!(rows("one two three", 7), ["one two", "three"]);
        assert_eq!(rows("longerthanthat a", 4), ["longerthanthat", "a"]);
        assert_eq!(rows("", 4), [""]);
    }

    #[test]
    fn black_on_white_is_21() {
        let (b, w) = (Color(0.0, 0.0, 0.0, 1.0), Color(1.0, 1.0, 1.0, 1.0));
        assert!((contrast(b, w) - 21.0).abs() < 0.1 && (contrast(b, b) - 1.0).abs() < 0.01);
    }
}
