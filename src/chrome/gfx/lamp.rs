//! The clock of the ASCII look: big digits out of small ones, lit by the two lamps of the colon.

use std::{collections::BTreeMap, mem::ManuallyDrop};

use windows::Win32::Graphics::DirectWrite::*;
use windows::core::{BOOL, HSTRING, Interface};

use super::{Color, Gfx};

const MARKS: &str = " .,:;'\"`-_=+*/\\|()<>^~!#%&@$";
const BODY: [char; 7] = ['-', '=', '+', '*', '%', '#', '@'];
const BAYER: [u8; 16] = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];
const GAP: usize = 2;
const COLON: usize = 8;
const EM: f32 = 500.0;
const FINE: f32 = 6.0;
/// Steps from one digit to the next.
pub const TURNS: u8 = 12;
/// Rows of light above and under the digits.
pub const HALO: usize = 5;

type Six = [f32; 6];

#[derive(Clone, PartialEq)]
pub struct Face {
    pub digits: [Option<char>; 4],
    /// The digits before, and how many of `TURNS` steps are done.
    pub was: [Option<char>; 4],
    pub turn: u8,
    pub dw: usize,
    pub rows: usize,
    /// 0 dark, 16 full.
    pub lamp: u8,
    pub lit: bool,
    pub dim: Color,
    pub ink: Color,
    pub hot: Color,
    pub bg: Color,
}

pub struct Drawn {
    of: Face,
    cell: (f32, f32),
    parts: Vec<(Color, Vec<u16>, Vec<DWRITE_GLYPH_OFFSET>)>,
}

pub struct Shapes {
    marks: Vec<(char, Six)>,
    digits: BTreeMap<(char, usize, usize), Vec<Six>>,
}

struct Mask {
    a: Vec<u8>,
    w: usize,
    h: usize,
    x: f32,
    y: f32,
}

impl Mask {
    /// How full a cell is, in six parts: two across, three down.
    fn six(&self, x: f32, y: f32, w: f32, h: f32) -> Six {
        std::array::from_fn(|n| {
            let (x0, y0) = (x - self.x + (n % 2) as f32 * w / 2.0, y - self.y + (n / 2) as f32 * h / 3.0);
            let (mut sum, mut all) = (0u32, 0u32);
            for py in (y0 as i32)..((y0 + h / 3.0).ceil() as i32) {
                for px in (x0 as i32)..((x0 + w / 2.0).ceil() as i32) {
                    all += 255;
                    if px >= 0 && py >= 0 && (px as usize) < self.w && (py as usize) < self.h {
                        sum += self.a[py as usize * self.w + px as usize] as u32;
                    }
                }
            }
            sum as f32 / all.max(1) as f32
        })
    }
}

pub fn width(dw: usize) -> usize {
    dw * 4 + GAP * 3 + COLON
}

impl Gfx {
    fn mask(&self, face: &IDWriteFontFace, em: f32, ch: char) -> Option<Mask> {
        unsafe {
            let mut id = 0u16;
            face.GetGlyphIndices(&(ch as u32), 1, &mut id).ok()?;
            let adv = 0.0f32;
            let mut run = DWRITE_GLYPH_RUN {
                fontFace: ManuallyDrop::new(Some(face.clone())),
                fontEmSize: em,
                glyphCount: 1,
                glyphIndices: &id,
                glyphAdvances: &adv,
                glyphOffsets: std::ptr::null(),
                isSideways: BOOL(0),
                bidiLevel: 0,
            };
            let found = self.dw.CreateGlyphRunAnalysis(&run, None, DWRITE_RENDERING_MODE1_ALIASED, DWRITE_MEASURING_MODE_NATURAL, DWRITE_GRID_FIT_MODE_DISABLED, DWRITE_TEXT_ANTIALIAS_MODE_GRAYSCALE, 0.0, 0.0);
            ManuallyDrop::drop(&mut run.fontFace);
            let found = found.ok()?;
            let b = found.GetAlphaTextureBounds(DWRITE_TEXTURE_ALIASED_1x1).ok()?;
            let (w, h) = ((b.right - b.left).max(0) as usize, (b.bottom - b.top).max(0) as usize);
            let mut a = vec![0u8; w * h];
            if !a.is_empty() {
                found.CreateAlphaTexture(DWRITE_TEXTURE_ALIASED_1x1, &b, &mut a).ok()?;
            }
            Some(Mask { a, w, h, x: b.left as f32, y: b.top as f32 })
        }
    }

    fn digit_face(&self) -> Option<IDWriteFontFace> {
        unsafe {
            let mut c: Option<IDWriteFontCollection1> = None;
            self.dw.GetSystemFontCollection(false, &mut c, false).ok()?;
            let c = c?.cast::<IDWriteFontCollection>().ok()?;
            let (mut n, mut found) = (0u32, BOOL(0));
            c.FindFamilyName(&HSTRING::from("Bahnschrift"), &mut n, &mut found).ok()?;
            let f = found.as_bool().then(|| c.GetFontFamily(n).ok())??;
            f.GetFirstMatchingFont(DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL).ok()?.CreateFontFace().ok()
        }
    }

    fn mark_shapes(&self) -> Option<Vec<(char, Six)>> {
        let c = self.ascii.as_ref()?;
        let (w, h) = (c.w * FINE, c.h * FINE);
        let mut all: Vec<(char, Six)> = MARKS
            .chars()
            .filter_map(|ch| Some((ch, self.mask(&c.faces[1], c.em * FINE, ch)?.six(0.0, -(c.h / 2.0 + c.base) * FINE, w, h))))
            .collect();
        let top: Six = std::array::from_fn(|i| all.iter().map(|(_, s)| s[i]).fold(0.01, f32::max));
        all.iter_mut().for_each(|(_, s)| (0..6).for_each(|i| s[i] /= top[i]));
        Some(all)
    }

    fn digit_cells(&self, face: &IDWriteFontFace, ch: char, dw: usize, rows: usize) -> Option<Vec<Six>> {
        let m = self.mask(face, EM, ch)?;
        let slim = ch == '1';
        let used = if slim { dw as f32 * 0.62 } else { dw as f32 };
        let lead = if slim { dw as f32 * 0.14 } else { 0.0 };
        let (w, h) = (m.w as f32 / used, m.h as f32 / rows as f32);
        Some((0..rows * dw).map(|n| m.six(m.x + ((n % dw) as f32 - lead) * w, m.y + (n / dw) as f32 * h, w, h)).collect())
    }

    /// The clock with its left top digit cell at `x`, `y`.
    pub fn lamp_clock(&self, face: &Face, x: f32, y: f32) {
        if self.quiet.get() {
            return;
        }
        let Some(c) = &self.ascii else { return };
        let stale = c.clock.borrow().as_ref().is_none_or(|d| d.of != *face || d.cell != (c.w, c.h));
        if stale {
            let made = self.compose(face);
            *c.clock.borrow_mut() = made;
        }
        if let Some(d) = c.clock.borrow().as_ref() {
            for (ink, ids, at) in &d.parts {
                self.scatter(ids, at, x, y + c.h / 2.0, true, *ink);
            }
        }
    }

    fn compose(&self, f: &Face) -> Option<Drawn> {
        let c = self.ascii.as_ref()?;
        let mut kept = c.shapes.borrow_mut();
        if kept.is_none() {
            *kept = Some(Shapes { marks: self.mark_shapes()?, digits: BTreeMap::new() });
        }
        let shapes = kept.as_mut()?;
        let bahn = self.digit_face();
        for ch in f.digits.iter().chain(&f.was).flatten() {
            if !shapes.digits.contains_key(&(*ch, f.dw, f.rows)) {
                let made = self.digit_cells(bahn.as_ref().unwrap_or(&c.faces[1]), *ch, f.dw, f.rows)?;
                shapes.digits.retain(|k, _| k.1 == f.dw && k.2 == f.rows);
                shapes.digits.insert((*ch, f.dw, f.rows), made);
            }
        }
        let on = if f.lit { f.lamp as f32 / 16.0 } else { 0.0 };
        let (dw, rows) = (f.dw, f.rows);
        let lamp_x = (2 * dw + GAP) as f32 + COLON as f32 / 2.0 + GAP as f32 / 2.0;
        let lamp_y = [rows as f32 * 0.27, rows as f32 * 0.73];
        let far = |i: f32, j: f32| lamp_y.iter().map(|l| ((i + 0.5 - lamp_x) * c.w).hypot((j + 0.5 - l) * c.h)).fold(f32::MAX, f32::min);
        let mut grid: BTreeMap<(usize, i32), (char, u8, u8)> = BTreeMap::new();
        let reach = c.h * 6.4f32.min(rows as f32 * 0.46);
        for j in 0..rows + 2 * HALO {
            for i in 0..width(dw) {
                let v = on * (1.0 - far(i as f32, j as f32 - HALO as f32) / reach);
                let n = (BAYER[(j & 3) * 4 + (i & 3)] as f32 + 0.5) / 16.0;
                if v > n * 0.85 {
                    grid.insert((i, j as i32 - HALO as i32), (if v > 0.62 { ':' } else { '.' }, 0, (v * 8.0) as u8));
                }
            }
        }
        let at = [0, dw + GAP, 2 * dw + 2 * GAP + COLON, 3 * dw + 3 * GAP + COLON];
        let glow = dw as f32 * c.w * 1.3;
        for (k, ch) in f.digits.iter().enumerate() {
            let Some(cells) = ch.and_then(|ch| shapes.digits.get(&(ch, dw, rows))) else { continue };
            let old = f.was[k].filter(|w| f.turn < TURNS && Some(*w) != *ch).and_then(|w| shapes.digits.get(&(w, dw, rows)));
            for (n, v) in cells.iter().enumerate() {
                let (i, j) = (at[k] + n % dw, n / dw);
                let loose = old.filter(|_| super::super::play::toss(n, k) % 8 + (n % dw) * 4 / dw >= f.turn as usize);
                let blank = |v: &Six| v.iter().all(|p| *p < 0.16);
                if blank(v) && loose.is_none_or(|o| blank(&o[n])) {
                    continue;
                }
                let light = if f.lit { on * (-(far(i as f32, j as f32) / glow).powf(1.6)).exp() } else { 0.9 };
                let sign = if loose.is_some() {
                    shapes.marks[1 + super::super::play::toss(n * 5 + k, f.turn as usize) % (shapes.marks.len() - 1)].0
                } else if v.iter().any(|p| *p < 0.72) {
                    let want: Six = std::array::from_fn(|p| v[p] * (0.5 + light * 0.5));
                    let off = |s: &Six| (0..6).map(|p| (s[p] - want[p]).powi(2)).sum::<f32>();
                    shapes.marks.iter().min_by(|a, b| off(&a.1).total_cmp(&off(&b.1))).map_or('#', |m| m.0)
                } else {
                    BODY[((light * 1.12 * 7.0) as usize).min(6)]
                };
                grid.insert((i, j as i32), (sign, 1, ((0.25 + light * 1.1).min(1.0) * 8.0).round() as u8));
            }
        }
        let dark = f.lit && on < 0.15;
        for l in lamp_y {
            for j in -1..=(if rows < 11 { 0 } else { 1 }) {
                for i in -3..3i32 {
                    let d = ((i as f32 + 0.5) * c.w).hypot(j as f32 * c.h) / (c.w * 3.4);
                    if d <= 1.0 {
                        let sign = if dark { '.' } else if d < 0.72 { '@' } else { '%' };
                        grid.insert(((lamp_x.round() as i32 + i) as usize, l as i32 + j), (sign, if dark { 1 } else { 2 }, 0));
                    }
                }
            }
        }
        let mut parts: BTreeMap<(u8, u8), (Vec<u16>, Vec<DWRITE_GLYPH_OFFSET>)> = BTreeMap::new();
        for ((i, j), (sign, kind, level)) in grid {
            if sign == ' ' {
                continue;
            }
            let id = self.ids(c, sign.encode_utf8(&mut [0; 4]))?[0];
            let p = parts.entry((kind, level)).or_default();
            p.0.push(id);
            p.1.push(DWRITE_GLYPH_OFFSET { advanceOffset: i as f32 * c.w, ascenderOffset: -(j as f32) * c.h });
        }
        let parts = parts
            .into_iter()
            .map(|((kind, level), (ids, at))| {
                let k = level as f32 / 8.0;
                let ink = match kind {
                    0 => f.bg.mix(f.hot, 0.28 + k * 0.6),
                    1 => f.dim.mix(f.ink, k),
                    _ => f.hot,
                };
                (ink, ids, at)
            })
            .collect();
        Some(Drawn { of: f.clone(), cell: (c.w, c.h), parts })
    }
}
