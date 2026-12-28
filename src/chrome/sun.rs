//! The Sundial look, the parts of it that are only numbers: where the light stands, and every colour worked out from one wall.

use super::theme::{Color, Theme, oklch};

/// A colour as lightness, chroma and hue.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lch(pub f32, pub f32, pub f32);

impl Lch {
    fn sh(self, dl: f32, dc: f32, dh: f32) -> Lch {
        Lch((self.0 + dl).clamp(0.06, 0.99), (self.1 + dc).max(0.0), self.2 + dh)
    }

    pub fn color(self) -> Color {
        oklch(self.0, self.1, self.2)
    }

    pub fn of(c: Color) -> Lch {
        let f = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        let (r, g, b) = (f(c.0), f(c.1), f(c.2));
        let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
        let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
        let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
        let a = 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s;
        let bb = 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s;
        Lch(0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s, a.hypot(bb), bb.atan2(a).to_degrees().rem_euclid(360.0))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Wall {
    day: Lch,
    night: Lch,
    live: Lch,
    lamp: Lch,
}

fn wall(name: &str) -> Wall {
    let w = |day, night, live, lamp| Wall { day, night, live, lamp };
    if let Some(c) = Color::from_hex(name) {
        // One of the person's own: as light as a wall has to be for what is painted on it.
        let Lch(l, c, h) = Lch::of(c);
        let (c, turn) = (c.min(0.12), if (40.0..130.0).contains(&h) { 192.0 } else { 235.0 });
        return w(Lch(l.clamp(0.80, 0.88), c, h), Lch(0.28, c * 0.5, h), Lch(0.40, 0.155, h + turn), Lch(0.84, 0.13, 80.0));
    }
    match name {
        "ochre" => w(Lch(0.800, 0.128, 76.0), Lch(0.285, 0.045, 62.0), Lch(0.40, 0.160, 268.0), Lch(0.84, 0.125, 88.0)),
        "agave" => w(Lch(0.760, 0.078, 162.0), Lch(0.275, 0.040, 172.0), Lch(0.42, 0.170, 358.0), Lch(0.84, 0.125, 80.0)),
        "chalk" => w(Lch(0.875, 0.011, 235.0), Lch(0.250, 0.012, 250.0), Lch(0.47, 0.165, 32.0), Lch(0.83, 0.130, 74.0)),
        _ => w(Lch(0.775, 0.112, 14.0), Lch(0.285, 0.062, 8.0), Lch(0.40, 0.155, 262.0), Lch(0.84, 0.135, 82.0)),
    }
}

/// What one wall looks like by day: the four squares in Settings.
pub fn swatch(name: &str) -> Color {
    wall(name).day.color()
}

/// Where the light stands. It crosses from one side to the other between six and six, twice a day.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    /// -1 when it is just up, 1 when it is about to go.
    pub a: f32,
    /// Where shadows fall.
    pub x: f32,
    pub y: f32,
    /// How long they are for each unit of height.
    pub len: f32,
    pub faint: f32,
}

impl Light {
    pub fn at(hour: f32) -> Light {
        let a = ((hour + 18.0).rem_euclid(24.0)).rem_euclid(12.0) / 6.0 - 1.0;
        let (x, y) = Light::way(a);
        Light { a, x, y, len: 1.0 + 1.15 * a * a, faint: ((1.0 - a.abs()) * 6.0 / 0.45).min(1.0) }
    }

    pub fn way(a: f32) -> (f32, f32) {
        let ang = (a * 62.0).to_radians();
        (-ang.sin(), ang.cos())
    }

    pub fn cast(&self, h: f32) -> (f32, f32) {
        (self.x * h * self.len, self.y * h * self.len)
    }
}

/// A flat piece things stand on, and what they look like there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plane {
    pub base: Color,
    pub face: Color,
    pub hover: Color,
    pub edge: Color,
    pub cast: Color,
    /// A shadow that lies on something standing here.
    pub up: Color,
    pub niche: Color,
    pub ink: Color,
    pub dim: Color,
    pub off: Color,
    pub live: Color,
}

pub struct Ask<'a> {
    pub wall: &'a str,
    pub accent: &'a str,
    pub hour: f32,
    pub night: bool,
    pub clock: bool,
    pub edges: bool,
    pub tall: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sun {
    pub hour: f32,
    pub night: bool,
    pub light: Light,
    pub wall: Plane,
    pub floor: Plane,
    pub card: Plane,
    /// The shadow of a card, over whatever is under it.
    pub card_cast: Color,
    pub lit_edge: Color,
    /// The opening: the sky by day, a lamp by night.
    pub live: Color,
    pub on_live: Color,
    /// Windows' own pair for what is chosen, while a contrast theme is on.
    pub chosen: Option<(Color, Color)>,
    pub edges: bool,
    pub tall: bool,
}

const NIGHT_FROM: f32 = 18.0;
const DAY_FROM: f32 = 6.0;

pub fn night_at(hour: f32) -> bool {
    !(DAY_FROM..NIGHT_FROM).contains(&hour)
}

impl Sun {
    pub fn of(ask: &Ask) -> Sun {
        let mut w = wall(ask.wall);
        if let Some(c) = Color::from_hex(ask.accent) {
            let c = Lch::of(c);
            w.live = Lch(w.live.0.min(0.40), c.1.min(0.17), c.2);
            w.lamp = Lch(0.84, c.1.min(0.14), c.2);
        }
        // A light that stays stands as at ten: high on the left.
        let light = Light::at(if ask.clock { ask.hour } else { 10.0 });
        let low = light.a * light.a;
        let k = 0.45 + 0.55 * light.faint;
        let hue = w.day.2;
        let (wall, floor, card, card_cast, lit_edge, live, on_live);
        if ask.night {
            let base = w.night;
            let ground = base.sh(-0.045, -0.008, 0.0);
            let (ink, dim) = (Lch(0.945, 0.014, base.2 + 40.0).color(), Lch(0.79, 0.028, base.2 + 20.0).color());
            let lamp = w.lamp.color();
            wall = Plane {
                base: base.color(),
                face: base.sh(0.07, 0.006, 0.0).color(),
                hover: base.sh(0.12, 0.008, 0.0).color(),
                edge: base.sh(0.20, 0.015, 0.0).color(),
                cast: base.sh(-0.115 * k, -0.02, 0.0).color(),
                up: base.sh(0.07 - 0.12 * k, -0.01, 0.0).color(),
                niche: base.sh(-0.06, -0.012, 0.0).color(),
                ink,
                dim,
                off: base.sh(0.22, 0.0, 0.0).color(),
                live: lamp,
            };
            floor = Plane {
                base: ground.color(),
                face: ground.sh(0.085, 0.008, 0.0).color(),
                hover: ground.sh(0.135, 0.01, 0.0).color(),
                edge: ground.sh(0.20, 0.015, 0.0).color(),
                cast: ground.sh(-0.10 * k, -0.02, 0.0).color(),
                up: ground.sh(0.085 - 0.13 * k, -0.012, 0.0).color(),
                niche: ground.sh(-0.055, -0.012, 0.0).color(),
                ..wall
            };
            let lit = Lch(0.915, 0.026, 78.0);
            card = paper(lit, 0.845, Lch(0.23, 0.035, base.2), Lch(0.43, 0.045, base.2), Lch(0.44, 0.10, 62.0).color());
            lit_edge = Lch(0.985, 0.01, 80.0).color();
            card_cast = Lch(0.08, 0.01, 20.0).color().alpha(0.62);
            (live, on_live) = (lamp, card.ink);
        } else {
            let base = w.day.sh(-0.02 * low, 0.008 * low, 0.0);
            // A wall with hardly any colour is light as it is.
            let (up, less) = if w.day.1 < 0.04 { (0.045, -0.003) } else { (0.075, -0.034) };
            let ground = base.sh(up, less, 0.0);
            let turn = -10.0 * low;
            let (ink, dim) = (Lch(0.205, (w.day.1 * 0.5).min(0.05), hue).color(), Lch(0.298, (w.day.1 * 0.65).min(0.065), hue).color());
            wall = Plane {
                base: base.color(),
                face: base.sh(0.05, -0.012, 0.0).color(),
                hover: base.sh(0.085, -0.03, 0.0).color(),
                edge: base.sh(0.13, -0.05, 0.0).color(),
                cast: base.sh(-0.145 * k, 0.012, turn).color(),
                up: base.sh(-0.10 * k, 0.01, turn).color(),
                niche: base.sh(-0.04, 0.004, 0.0).color(),
                ink,
                dim,
                off: base.sh(-0.2, 0.0, 0.0).color(),
                live: w.live.sh(-0.07, 0.0, 0.0).color(),
            };
            floor = Plane {
                base: ground.color(),
                face: ground.sh(0.035, -0.012, 0.0).color(),
                hover: ground.sh(0.06, -0.02, 0.0).color(),
                edge: ground.sh(0.09, -0.02, 0.0).color(),
                cast: ground.sh(-0.15 * k, 0.034, turn).color(),
                up: ground.sh(-0.13 * k, 0.03, turn).color(),
                niche: ground.sh(-0.045, 0.006, 0.0).color(),
                ..wall
            };
            card = paper(Lch(0.988, 0.006, hue), 0.93, Lch(0.225, 0.03, hue), Lch(0.45, 0.045, hue), w.live.color());
            lit_edge = Lch(0.99, 0.0, 0.0).color();
            card_cast = Lch(0.30, 0.07, hue - 15.0).color().alpha(0.42 * (0.4 + 0.6 * light.faint));
            (live, on_live) = (w.live.color(), card.base);
        }
        Sun { hour: ask.hour, night: ask.night, light, wall, floor, card, card_cast, lit_edge, live, on_live, chosen: None, edges: ask.edges, tall: ask.tall }
    }

    /// The person picked these because they can read them: nothing is tinted, and what stands out has a line round it.
    pub fn of_windows(t: &Theme, ask: &Ask) -> Sun {
        let light = Light::at(if ask.clock { ask.hour } else { 10.0 });
        let p = Plane { base: t.bg, face: t.bg, hover: t.hover, edge: t.bg, cast: t.press, up: t.press, niche: t.bg, ink: t.text, dim: t.text, off: t.bg.mix(t.text, 0.5), live: t.accent };
        Sun {
            hour: ask.hour,
            night: t.dark,
            light,
            wall: p,
            floor: p,
            card: p,
            card_cast: t.press,
            lit_edge: t.pill,
            live: t.accent,
            on_live: t.bg,
            chosen: Some((t.pill, t.pill_ink)),
            edges: true,
            tall: ask.tall,
        }
    }

    pub fn theme(&self, p: &Plane) -> Theme {
        // On a card all is white already: there the chosen one is dark.
        let (pill, pill_ink) = match self.chosen {
            Some(pair) => pair,
            None if *p == self.card => (self.card.ink, self.card.base),
            None => (self.card.base, self.card.ink),
        };
        Theme {
            dark: self.night && *p != self.card,
            pill,
            pill_ink,
            side: self.wall.base,
            bg: p.base,
            raise: p.face,
            hover: p.hover,
            press: p.hover.mix(p.base, 0.5),
            line: p.niche,
            text: p.ink,
            dim: p.dim,
            faint: p.dim,
            accent: p.live,
            acc_soft: p.base.mix(p.live, 0.22),
            shade: Color(0.0, 0.0, 0.0, 0.3),
            danger: if self.chosen.is_some() { p.live } else if self.night && *p != self.card { oklch(0.80, 0.12, 25.0) } else { oklch(0.37, 0.14, 27.0) },
        }
    }

    /// The hours the shadow of the dial is on: from six to six, morning or evening.
    pub fn first_hour(&self, clock: bool) -> u32 {
        let night = if clock { night_at(self.hour) } else { self.night };
        if night { 18 } else { 6 }
    }

    /// How high a tab stands: as high as what it takes.
    pub fn stands(&self, bytes: u64, asleep: bool) -> f32 {
        if asleep {
            0.0
        } else if self.tall {
            let mb = (bytes as f32 / 1_048_576.0).clamp(20.0, 2048.0);
            // In quarters: a tab that moves a megabyte does not move on the wall.
            ((1.5 + mb.sqrt() / 4.0) * 4.0).round() / 4.0
        } else {
            4.0
        }
    }
}

/// The white face: the one the person is on, and every card.
fn paper(lit: Lch, hover: f32, ink: Lch, dim: Lch, live: Color) -> Plane {
    let base = lit.color();
    Plane {
        base,
        // Told apart from the ground by a hair nobody sees: a thing in this colour stands on it.
        face: Color(base.0 - 1.0e-4, base.1, base.2, 1.0),
        hover: Lch(hover, lit.1 + 0.01, lit.2).color(),
        edge: base,
        cast: lit.sh(-0.17, 0.02, 0.0).color(),
        up: lit.sh(-0.17, 0.02, 0.0).color(),
        niche: Lch(hover - 0.004, lit.1 + 0.01, lit.2).color(),
        ink: ink.color(),
        dim: dim.color(),
        off: lit.sh(-0.35, 0.0, 0.0).color(),
        live,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::WALLS;

    fn ask(wall: &str, hour: f32, night: bool) -> Ask<'_> {
        Ask { wall, accent: "", hour, night, clock: true, edges: false, tall: true }
    }

    #[test]
    fn a_colour_comes_back_from_its_three_numbers() {
        for c in [Lch(0.775, 0.112, 14.0), Lch(0.42, 0.17, 358.0), Lch(0.25, 0.012, 250.0)] {
            let b = Lch::of(c.color());
            assert!((b.0 - c.0).abs() < 0.004 && (b.1 - c.1).abs() < 0.004 && (b.2 - c.2).abs() < 2.0, "{c:?} {b:?}");
        }
    }

    #[test]
    fn the_light_crosses_the_window_twice_a_day() {
        let l = Light::at(12.0);
        assert!(l.x.abs() < 0.001 && (l.y - 1.0).abs() < 0.001 && (l.len - 1.0).abs() < 0.001);
        assert!(Light::at(8.0).x > 0.0 && Light::at(16.0).x < 0.0, "shadows go right in the morning and left after noon");
        assert!(Light::at(20.0).x > 0.0 && Light::at(4.0).x < 0.0);
        for n in 0..96 {
            let l = Light::at(n as f32 / 4.0);
            assert!(l.y > 0.4 && (1.0..=2.16).contains(&l.len), "a shadow always falls down, and never far: {l:?}");
        }
    }

    #[test]
    fn a_tab_stands_as_high_as_what_it_takes() {
        let mut s = Sun::of(&ask("rosa", 10.0, false));
        let mb = 1_048_576;
        assert_eq!(s.stands(0, true), 0.0);
        assert!(s.stands(40 * mb, false) < s.stands(400 * mb, false));
        assert!(s.stands(100_000 * mb, false) < 13.0);
        s.tall = false;
        assert_eq!(s.stands(40 * mb, false), s.stands(900 * mb, false));
    }

    #[test]
    fn small_text_can_be_read_on_every_wall_at_every_hour() {
        let mut bad = std::collections::BTreeMap::new();
        let own = ["#ff0000", "#00ff66", "#0033ff", "#ffee00", "#000000", "#ffffff", "#8a4fff", "#c08040"];
        let accents = ["", "#2f6bff", "#ffd400", "#00c853", "#ff2d95", "#888888"];
        for name in WALLS.iter().map(|w| w.0).chain(own) {
            for accent in accents {
                for n in 0..96 {
                    let hour = n as f32 / 4.0;
                    for night in [false, true] {
                        let s = Sun::of(&Ask { accent, ..ask(name, hour, night) });
                        let mut see = |what: &str, ink: Color, ground: Color, min: f32| {
                            let k = ink.contrast(ground);
                            if k < min {
                                let e = bad.entry(format!("{name} {accent} night={night} {what}")).or_insert(k);
                                *e = e.min(k);
                            }
                        };
                        for (on, p) in [("wall", &s.wall), ("floor", &s.floor), ("card", &s.card)] {
                            let t = s.theme(p);
                            for (what, g) in [("base", p.base), ("face", p.face), ("hover", p.hover), ("niche", p.niche), ("cast", p.cast), ("up", p.up)] {
                                if on == "card" && matches!(what, "cast" | "up") {
                                    continue;
                                }
                                see(&format!("ink on {on} {what}"), t.text, g, 4.5);
                                if !matches!(what, "cast" | "up") {
                                    see(&format!("dim on {on} {what}"), t.dim, g, 4.5);
                                    see(&format!("faint on {on} {what}"), t.faint, g, 4.5);
                                }
                                if matches!(what, "base" | "face") {
                                    see(&format!("live on {on} {what}"), t.accent, g, 4.5);
                                    see(&format!("danger on {on} {what}"), t.danger, g, 4.5);
                                }
                            }
                            see("ink on the white face", t.pill_ink, t.pill, 4.5);
                        }
                        see("words on the opening", s.on_live, s.live, 4.5);
                        see("the opening on the wall", s.live, s.wall.base, 3.0);
                        see("the opening on the floor", s.live, s.floor.base, 3.0);
                    }
                }
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }
}
