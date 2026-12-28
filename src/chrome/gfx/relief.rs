//! The Sundial look's two shapes: what stands out of the wall, and what is cut into it.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use super::*;
use crate::chrome::sun::{Plane, Sun};

/// What a thing stands on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum On {
    Wall,
    Floor,
    Card,
    /// The face of something that stands out itself.
    Face,
    /// The bottom of something cut in.
    Slot,
}

#[derive(Clone, Copy)]
struct Block {
    r: R,
    on: On,
    p: Plane,
    depth: f32,
}

pub struct Relief {
    pub sun: Rc<Sun>,
    blocks: RefCell<Vec<Block>>,
    /// The long shadow of the dial: what throws it, and how high that stands.
    ray: Cell<Option<(R, f32)>>,
}

const BAR_H: f32 = 8.0;
const DOT: f32 = 12.0;

fn like(a: Color, b: Color) -> bool {
    (a.0 - b.0).abs() < 2.0e-5 && (a.1 - b.1).abs() < 2.0e-5 && (a.2 - b.2).abs() < 2.0e-5
}

fn holds(b: R, r: R) -> bool {
    let (x, y) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
    b.contains(x, y) && b.w * b.h >= r.w * r.h - 0.5
}

/// What is left of these after that one is taken out.
fn without(from: Vec<R>, b: R) -> Vec<R> {
    let mut out = Vec::with_capacity(from.len() + 3);
    for f in from {
        let (l, t, r, d) = (b.x.max(f.x), b.y.max(f.y), b.right().min(f.right()), b.bottom().min(f.bottom()));
        if l >= r || t >= d {
            out.push(f);
            continue;
        }
        for p in [
            R::new(f.x, f.y, f.w, t - f.y),
            R::new(f.x, d, f.w, f.bottom() - d),
            R::new(f.x, t, l - f.x, d - t),
            R::new(r, t, f.right() - r, d - t),
        ] {
            if p.w > 0.05 && p.h > 0.05 {
                out.push(p);
            }
        }
    }
    out
}

fn hull(r: R, dx: f32, dy: f32) -> [(f32, f32); 6] {
    let (x, y, x2, y2) = (r.x, r.y, r.right(), r.bottom());
    if dx >= 0.0 {
        [(x, y2), (x, y), (x2, y), (x2 + dx, y + dy), (x2 + dx, y2 + dy), (x + dx, y2 + dy)]
    } else {
        [(x2, y2), (x2, y), (x, y), (x + dx, y + dy), (x + dx, y2 + dy), (x2 + dx, y2 + dy)]
    }
}

impl Gfx {
    pub fn set_sun(&mut self, sun: Option<Rc<Sun>>) {
        match (sun, &mut self.relief) {
            (None, r) => *r = None,
            (Some(s), Some(r)) => r.sun = s,
            (Some(s), r) => *r = Some(Relief { sun: s, blocks: RefCell::default(), ray: Cell::new(None) }),
        }
    }

    /// A new picture: nothing stands anywhere yet.
    pub fn bare(&self) {
        if let Some(v) = &self.relief {
            v.blocks.borrow_mut().clear();
            v.ray.set(None);
        }
    }

    pub fn plane(&self, r: R, on: On) {
        let Some(v) = &self.relief else { return };
        let p = match on {
            On::Wall => v.sun.wall,
            On::Card => v.sun.card,
            _ => v.sun.floor,
        };
        self.fill(r, p.base);
        self.stand_on(r, on, p, 0.0);
    }

    fn stand_on(&self, r: R, on: On, p: Plane, depth: f32) {
        if let Some(v) = self.relief.as_ref().filter(|_| !self.quiet.get()) {
            v.blocks.borrow_mut().push(Block { r, on, p, depth });
        }
    }

    pub fn set_ray(&self, ray: Option<(R, f32)>) {
        if let Some(v) = &self.relief {
            v.ray.set(ray);
        }
    }

    /// On whole pixels, or a flat face gets a soft edge.
    pub fn snap(&self, r: R) -> R {
        let k = self.dpi / 96.0;
        let s = |v: f32| (v * k).round() / k;
        let (x, y) = (s(r.x), s(r.y));
        R::new(x, y, s(r.right()) - x, s(r.bottom()) - y)
    }

    fn ground(&self, r: R) -> Option<(usize, Block)> {
        let v = self.relief.as_ref()?;
        let all = v.blocks.borrow();
        let n = all.iter().rposition(|b| holds(b.r, r))?;
        Some((n, all[n]))
    }

    fn polygon(&self, pts: &[(f32, f32)], c: Color) {
        if self.quiet.get() {
            return;
        }
        unsafe {
            let Ok(g) = self.d2d.CreatePathGeometry() else { return };
            let Ok(sink) = g.Open() else { return };
            sink.BeginFigure(Vector2 { X: pts[0].0, Y: pts[0].1 }, D2D1_FIGURE_BEGIN_FILLED);
            for p in &pts[1..] {
                sink.AddLine(Vector2 { X: p.0, Y: p.1 });
            }
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            let _ = sink.Close();
            self.t().FillGeometry(&g, self.b(c), None);
        }
    }

    /// The shadow of a block of this height, on its own ground only and on nothing that stands beside it.
    fn throw(&self, r: R, h: f32, n: usize, c: Color) {
        let Some(v) = &self.relief else { return };
        let (dx, dy) = v.sun.light.cast(h);
        let shape = hull(r, dx, dy);
        let all = R::new(r.x + dx.min(0.0), r.y, r.w + dx.abs(), r.h + dy);
        let mut free = without(vec![all], r);
        {
            let blocks = v.blocks.borrow();
            let ground = blocks[n].r;
            free = free.into_iter().filter_map(|f| overlap(f, ground)).collect();
            for b in blocks[n + 1..].iter().filter(|b| overlap(b.r, all).is_some()) {
                free = without(free, b.r);
            }
        }
        for f in free {
            self.clip(f);
            self.polygon(&shape, c);
            self.unclip();
        }
    }

    /// A block: its shadow, its face, and the light on its edge.
    pub fn lift(&self, r: R, h: f32, c: Color) {
        if self.quiet.get() || c.3 <= 0.02 || r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let r = self.snap(r);
        let Some(v) = &self.relief else { return };
        let Some((n, g)) = self.ground(r) else { return self.fill(r, c) };
        let again = (g.r.w * g.r.h - r.w * r.h).abs() < 1.0;
        let h = if again { 0.0 } else { h * c.3 };
        let sun = &v.sun;
        if h > 0.05 {
            self.throw(r, h, n, g.p.cast);
        }
        if again {
            return self.fill(r, c);
        }
        let face = c.over(g.p.base);
        self.fill(r, face);
        let lit = like(c, sun.card.base) || like(c, sun.card.face);
        if g.on == On::Floor && let Some((peg, high)) = v.ray.get() {
            let (dx, dy) = sun.light.cast(-h);
            let up = if lit { sun.card.up } else { g.p.up };
            self.shine(r, peg, high, dx, dy, up.alpha(c.3));
        }
        if h > 0.05 {
            let edge = if lit { sun.lit_edge } else if like(c, g.p.face) || like(c, g.p.hover) { g.p.edge } else { face.mix(Color(1.0, 1.0, 1.0, 1.0), 0.16) };
            self.light(r, edge.alpha(c.3));
        }
        if sun.edges {
            self.outline(r, g.p.ink.alpha(c.3), 1.0);
        }
        let p = if lit { sun.card } else { Plane { base: face, cast: g.p.up, ..g.p } };
        self.stand_on(r, if lit && g.on != On::Card { On::Card } else { On::Face }, p, 0.0);
    }

    fn light(&self, r: R, c: Color) {
        let Some(v) = &self.relief else { return };
        let one = 96.0 / self.dpi;
        self.fill(R::new(r.x, r.y, r.w, one), c);
        let x = v.sun.light.x;
        if x.abs() > 0.12 {
            self.fill(R::new(if x > 0.0 { r.x } else { r.right() - one }, r.y, one, r.h), c);
        }
    }

    fn shine(&self, r: R, peg: R, high: f32, dx: f32, dy: f32, c: Color) {
        let Some(v) = &self.relief else { return };
        let (lx, ly) = v.sun.light.cast(high);
        self.clip(r);
        self.polygon(&hull(R::new(peg.x + dx, peg.y + dy, peg.w, peg.h), lx, ly), c);
        self.unclip();
    }

    pub fn outline(&self, r: R, c: Color, w: f32) {
        if self.quiet.get() {
            return;
        }
        let half = w / 2.0;
        unsafe { self.t().DrawRectangle(&r.inset(half, half).d2d(), self.b(c), w, None) };
    }

    /// Cut in: the bottom, how much of it is filled, and the shadow of the edge the light comes over.
    pub fn sink(&self, r: R, depth: f32, a: f32, part: f32, fill: Color) {
        if self.quiet.get() || a <= 0.02 || r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let r = self.snap(r);
        let Some(v) = &self.relief else { return };
        let Some((_, g)) = self.ground(r) else { return };
        self.fill(r, g.p.niche.alpha(a));
        if part > 0.0 {
            self.fill(self.snap(R::new(r.x, r.y, r.w * part.min(1.0), r.h)), fill.alpha(a));
        }
        if g.on == On::Floor && let Some((peg, high)) = v.ray.get() {
            let (dx, dy) = v.sun.light.cast(depth);
            self.shine(r, peg, high, dx, dy, g.p.cast.alpha(a));
        }
        let b = Block { r, on: On::Slot, p: Plane { base: g.p.niche, ..g.p }, depth: depth * a };
        self.shade(&b, r, a);
        if v.sun.edges {
            self.outline(r, g.p.ink.alpha(a), 1.0);
        }
        self.stand_on(r, On::Slot, b.p, b.depth);
    }

    fn shade(&self, b: &Block, within: R, a: f32) {
        let Some(v) = &self.relief else { return };
        let (dx, dy) = v.sun.light.cast(b.depth);
        let (dx, dy) = (dx.clamp(-b.r.w, b.r.w), dy.min(b.r.h));
        let c = b.p.cast.alpha(a);
        let side = if dx > 0.0 { R::new(b.r.x, b.r.y + dy, dx, b.r.h - dy) } else { R::new(b.r.right() + dx, b.r.y + dy, -dx, b.r.h - dy) };
        for s in [R::new(b.r.x, b.r.y, b.r.w, dy), side] {
            if let Some(s) = overlap(s, within) {
                self.fill(s, c);
            }
        }
    }

    /// A card over everything: its shadow is thin enough to see through.
    pub fn sheet(&self, r: R, h: f32, a: f32) -> R {
        let r = self.snap(r);
        let Some(v) = &self.relief else { return r };
        if self.quiet.get() {
            return r;
        }
        let (dx, dy) = v.sun.light.cast(h);
        self.polygon(&hull(r, dx, dy), v.sun.card_cast.alpha(a));
        self.fill(r, v.sun.card.base.alpha(a));
        if v.sun.edges {
            self.outline(r, v.sun.card.ink.alpha(a), 1.0);
        }
        self.stand_on(r, On::Card, v.sun.card, 0.0);
        r
    }

    /// Where such a card and its shadow are, in corners.
    pub fn sheet_hull(&self, r: R, h: f32) -> Option<[(f32, f32); 6]> {
        let v = self.relief.as_ref()?;
        let (dx, dy) = v.sun.light.cast(h);
        Some(hull(self.snap(r), dx, dy))
    }

    pub fn throws_wide(&self, r: R, dx: f32, dy: f32, c: Color) {
        self.polygon(&hull(r, dx, dy), c);
    }

    pub(super) fn cut_round(&self, r: R, c: Color) -> bool {
        let Some(v) = self.cuts() else { return false };
        if c.3 <= 0.02 || r.w <= 0.0 || r.h <= 0.0 {
            return true;
        }
        let Some((_, g)) = self.ground(r) else {
            self.fill(r, c);
            return true;
        };
        let sun = &v.sun;
        let any = |f: fn(&Plane) -> Color| [&sun.wall, &sun.floor, &sun.card].into_iter().any(|p| like(c, f(p)));
        let is_plane = matches!(g.on, On::Wall | On::Floor);
        if is_plane && r.w * r.h > 0.9 * g.r.w * g.r.h {
            self.fill(r, c);
        } else if any(|p| p.niche) {
            self.sink(r, if r.h <= DOT { 1.5 } else { 3.0 }, c.3, 0.0, c);
        } else if any(|p| p.base) && !like(c, sun.card.base) || like(c, sun.card.base) && g.on == On::Card {
            self.sink(r, if r.h <= DOT { 2.0 } else { 4.0 }, c.3, 0.0, c);
        } else if any(|p| p.hover) || any(|p| p.hover.mix(p.base, 0.5)) {
            if matches!(g.on, On::Card | On::Face) { self.fill(self.snap(r), g.p.hover.alpha(c.3)) } else { self.lift(r, 4.0, c) }
        } else if g.on == On::Slot {
            self.fill(self.snap(r), c);
            self.shade(&g, r, c.3);
        } else if r.h <= BAR_H || r.w <= BAR_H || (r.w <= DOT && r.h <= DOT) || c.3 < 0.6 {
            self.fill(self.snap(r), c);
        } else {
            self.lift(r, if like(c, sun.card.base) || like(c, g.p.live) { 6.0 } else if r.h > 60.0 { 5.0 } else { 4.0 }, c);
        }
        true
    }

    pub(super) fn cut_stroke(&self, r: R, c: Color, w: f32) -> bool {
        let Some(v) = self.cuts() else { return false };
        if [&v.sun.wall, &v.sun.floor, &v.sun.card].into_iter().all(|p| !like(c, p.niche)) {
            self.outline(self.snap(r), c, w);
        }
        true
    }

    pub(super) fn cut_line(&self, x1: f32, y1: f32, x2: f32, y2: f32, c: Color, w: f32) -> bool {
        let Some(v) = self.cuts() else { return false };
        if [&v.sun.wall, &v.sun.floor, &v.sun.card].into_iter().any(|p| like(c, p.niche)) {
            return true;
        }
        if (x1 - x2).abs() < 0.1 || (y1 - y2).abs() < 0.1 {
            self.fill(R::new(x1.min(x2) - if x1 == x2 { w / 2.0 } else { 0.0 }, y1.min(y2) - if y1 == y2 { w / 2.0 } else { 0.0 }, (x2 - x1).abs().max(w), (y2 - y1).abs().max(w)), c);
            return true;
        }
        false
    }

    /// An icon drawn by hand, line by line, is no piece of wall.
    pub(super) fn cuts(&self) -> Option<&Relief> {
        self.relief.as_ref().filter(|_| !self.by_hand.get())
    }

    /// A small opening whose light rises and falls.
    pub(super) fn cut_spinner(&self, cx: f32, cy: f32, phase: f32, c: Color) -> bool {
        if self.cuts().is_none() {
            return false;
        }
        let up = 1.0 - (2.0 * phase - 1.0).abs();
        self.sink(R::new(cx - 5.5, cy - 5.5, 11.0, 11.0), 2.0, c.3, 0.15 + 0.85 * up, Color(c.0, c.1, c.2, 1.0));
        true
    }

    pub(super) fn cut_dot(&self, cx: f32, cy: f32, r: f32, c: Color) -> bool {
        self.cuts().is_some() && self.cut_round(self.snap(R::new(cx - r, cy - r, 2.0 * r, 2.0 * r)), c)
    }
}

fn overlap(a: R, b: R) -> Option<R> {
    let (l, t, r, d) = (a.x.max(b.x), a.y.max(b.y), a.right().min(b.right()), a.bottom().min(b.bottom()));
    (r - l > 0.05 && d - t > 0.05).then(|| R::new(l, t, r - l, d - t))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shadow_keeps_off_what_stands_beside_it() {
        let area = |v: &[R]| v.iter().map(|r| r.w * r.h).sum::<f32>();
        let all = R::new(0.0, 0.0, 10.0, 10.0);
        assert_eq!(area(&without(vec![all], R::new(20.0, 0.0, 5.0, 5.0))), 100.0);
        assert_eq!(area(&without(vec![all], R::new(2.0, 2.0, 5.0, 5.0))), 75.0);
        assert_eq!(area(&without(vec![all], R::new(-5.0, -5.0, 30.0, 30.0))), 0.0);
        let left = without(without(vec![all], R::new(0.0, 0.0, 5.0, 10.0)), R::new(5.0, 0.0, 5.0, 5.0));
        assert_eq!(area(&left), 25.0);
    }

    #[test]
    fn the_shape_of_a_shadow_holds_the_block_and_where_it_lands() {
        let r = R::new(10.0, 10.0, 20.0, 10.0);
        for dx in [-7.0, 0.0, 7.0] {
            let h = hull(r, dx, 5.0);
            let far = |f: fn(f32, f32) -> f32, pick: fn(&(f32, f32)) -> f32| h.iter().map(pick).reduce(f).unwrap();
            assert_eq!(far(f32::max, |p| p.1), 25.0);
            assert_eq!(far(f32::min, |p| p.1), 10.0);
            assert_eq!(far(f32::min, |p| p.0), 10.0 + dx.min(0.0));
            assert_eq!(far(f32::max, |p| p.0), 30.0 + dx.max(0.0));
        }
    }
}
