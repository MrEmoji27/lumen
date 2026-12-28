//! The style every screen draws from.

use super::{
    gfx::{Face, Font},
    layout::{Kind, Metrics},
    motion,
    sun::{Ask, Sun},
    theme::{Color, Custom, Style, Theme},
};
use crate::store::Settings;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CloseBtn {
    Hover,
    Always,
    Off,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DateFmt {
    Off,
    Long,
    Short,
    Iso,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NtpBg {
    Plain,
    Wallpaper,
}

#[derive(Clone, Debug)]
pub struct Look {
    pub theme: Theme,
    pub kind: Kind,
    pub bm_bar: bool,
    pub compact: bool,

    pub s1: f32,
    pub s2: f32,
    pub s3: f32,
    pub s4: f32,
    pub s5: f32,
    pub r_sm: f32,
    pub r_md: f32,
    pub r_lg: f32,
    pub page_radius: f32,
    pub page_border: bool,
    pub style: Style,
    pub r_card: f32,
    pub pill: bool,
    pub label: Font,
    pub label_track: f32,
    pub clock_font: Font,

    pub scale: f32,
    pub title: Font,
    pub h2: Font,
    pub big_num: Font,
    pub body: Font,
    pub body_strong: Font,
    pub small: Font,
    pub small_strong: Font,
    pub caption: Font,
    pub mono_strong: Font,

    pub tab_row_h: f32,
    pub show_favicons: bool,
    pub close_btn: CloseBtn,
    pub show_memory: bool,
    pub footer_btns: bool,
    pub ws_row: bool,

    pub clock: bool,
    pub clock_24h: bool,
    pub clock_seconds: bool,
    pub date_fmt: DateFmt,
    pub clock_display_face: bool,
    pub clock_size: u32,
    pub greeting: String,
    pub ntp_bg: NtpBg,
    pub wallpaper_blur: bool,
    pub wallpaper_dim: u32,
    pub dial_cols: u32,
    pub ntp_search: bool,

    pub lines: bool,
    pub clock_light: bool,
    pub tab_marks: bool,
    /// The light, the wall and all that comes out of them. Only the Sundial look has it.
    pub sun: Option<Rc<Sun>>,
    pub sun_clock: bool,

    pub motion: motion::Config,
}

impl Default for Look {
    fn default() -> Self {
        Look::of(&Settings::default(), true, true)
    }
}

impl Look {
    pub fn of(s: &Settings, dark: bool, system_allows: bool) -> Look {
        let custom = Custom::from_hex(&s.bg_color, &s.side_color, &s.surface_color, &s.text_color, &s.dim_color);
        let contrast = super::theme::contrast();
        let style = match style_of(s) {
            // Glass has no colours of its own to give up, and Signal writes on black: the plain one has neither.
            Style::Glass | Style::Signal if contrast.is_some() => Style::Precise,
            v => v,
        };
        let sun = (style == Style::Sundial).then(|| Rc::new(sun_of(s, dark)));
        let theme = match &sun {
            Some(v) => v.theme(&v.floor),
            None => contrast.unwrap_or_else(|| Theme::styled(style, dark, &s.accent, &custom)),
        };
        let d = match s.density.as_str() {
            _ if style == Style::Ascii => 1.0,
            "compact" => 0.8,
            "roomy" => 1.25,
            _ => 1.0,
        };
        let sp = |v: f32| (v * d).round();
        let scale = s.font_scale as f32 / 100.0;
        let f = |size: f32, weight: u32| Font::ui(size * scale, weight);
        let mono = |size: f32, weight: u32| Font { face: Face::Mono, ..Font::ui(size * scale, weight) };
        let tw = if style == Style::Glass { 600 } else { 700 };
        let cond = |size: f32| Font { face: Face::Cond, ..Font::ui(size * scale, 600) };
        let sf = |size: f32| if style == Style::Sundial { cond(size * 1.2) } else { Font::ui(size * scale, tw) };
        let (r_sm, r_md, r_lg, r_card, pill) = match style {
            Style::Signal => (8.0, 12.0, 16.0, 18.0, true),
            Style::Glass => (8.0, 11.0, 14.0, 16.0, true),
            Style::Precise => (5.0, 7.0, 8.0, 10.0, false),
            Style::Ascii | Style::Sundial => (0.0, 0.0, 0.0, 0.0, false),
        };
        let label = match style {
            Style::Glass => f(10.5, 600),
            Style::Sundial => f(13.0, 400),
            _ => mono(10.5, 500),
        };
        let clock_font = match style {
            Style::Signal => mono(104.0, 700),
            Style::Glass => f(104.0, 300),
            Style::Precise => mono(56.0, 600),
            Style::Ascii => mono(16.0, 700),
            Style::Sundial => cond(150.0),
        };
        let m = motion::Config::of(&s.motion, s.motion_speed, s.motion_system, system_allows);
        Look {
            theme,
            kind: Kind::of(&s.layout),
            bm_bar: s.bm_bar,
            compact: s.compact,
            s1: sp(4.0),
            s2: sp(8.0),
            s3: if style == Style::Ascii { 16.0 } else { sp(12.0) },
            s4: sp(16.0),
            s5: sp(24.0),
            r_sm,
            r_md,
            r_lg,
            page_radius: if matches!(style, Style::Ascii | Style::Sundial) { 0.0 } else { s.radius as f32 },
            page_border: s.page_border && style != Style::Sundial,
            style,
            r_card,
            pill,
            label,
            label_track: if style == Style::Glass { 0.6 } else { 1.3 },
            clock_font,
            scale,
            title: sf(30.0),
            h2: sf(22.0),
            big_num: if style == Style::Sundial { cond(30.0) } else { mono(34.0, 700) },
            body: f(13.0, 450),
            body_strong: f(13.0, 550),
            small: f(12.0, 400),
            small_strong: f(12.0, 500),
            caption: f(11.0, 600),
            mono_strong: if style == Style::Sundial { f(13.0, 600) } else { Font { face: Face::Mono, ..f(13.0, 550) } },
            tab_row_h: match style {
                Style::Ascii => 18.0 * scale,
                Style::Sundial => s.tab_row_h as f32 - 4.0,
                _ => s.tab_row_h as f32,
            },
            show_favicons: s.show_favicons && style != Style::Ascii,
            close_btn: match s.close_btn.as_str() {
                "always" => CloseBtn::Always,
                "off" => CloseBtn::Off,
                _ => CloseBtn::Hover,
            },
            show_memory: s.show_memory,
            footer_btns: s.footer_btns,
            ws_row: s.ws_row,
            clock: s.clock,
            clock_24h: s.clock_24h,
            clock_seconds: s.clock_seconds,
            date_fmt: match s.date_format.as_str() {
                "off" => DateFmt::Off,
                "short" => DateFmt::Short,
                "iso" => DateFmt::Iso,
                _ => DateFmt::Long,
            },
            clock_display_face: s.clock_font != "ui",
            clock_size: s.clock_size,
            greeting: s.greeting.clone(),
            ntp_bg: if s.ntp_bg == "wallpaper" && contrast.is_none() { NtpBg::Wallpaper } else { NtpBg::Plain },
            wallpaper_blur: s.wallpaper_blur,
            wallpaper_dim: s.wallpaper_dim,
            dial_cols: s.dial_cols,
            ntp_search: s.ntp_search,
            lines: s.frames == "lines",
            clock_light: s.clock_light,
            tab_marks: s.tab_marks,
            sun,
            sun_clock: s.light != "fixed",
            motion: m,
        }
    }

    pub fn ascii(&self) -> bool {
        self.style == Style::Ascii
    }

    pub fn cells(&self) -> Option<super::gfx::ascii::Ask> {
        let edge = if super::theme::contrast().is_some() { self.theme.line } else { Color::from_hex(if self.theme.dark { "#6d7c75" } else { "#6f8276" })? };
        self.ascii().then_some(super::gfx::ascii::Ask { scale: self.scale, lines: self.lines, bg: self.theme.bg, edge, band: (!self.theme.dark && Some(self.theme.bg) == Color::from_hex("#f6f8f0")).then(|| self.theme.bg.mix(self.theme.hover, 0.36)) })
    }

    /// The empty part of a bar, a slider or a switch. In a contrast theme the lines are as bright as the text.
    pub fn track(&self) -> Color {
        if super::theme::contrast().is_some() { self.theme.press } else { self.theme.line }
    }

    pub fn private_mark(&self) -> Color {
        if self.sun.is_some() && !self.theme.dark { super::theme::oklch(0.36, 0.14, 300.0) } else { private_mark(self.theme.dark) }
    }

    /// How much of its colour a sleeping tab keeps.
    pub fn asleep(&self) -> f32 {
        if self.sun.is_some() {
            1.0
        } else if super::theme::contrast().is_some() { 0.85 } else { super::theme::asleep(self.theme.dark) }
    }

    pub fn round(&self, h: f32) -> f32 {
        if self.pill { h / 2.0 } else { self.r_md }
    }

    pub fn mono_at(&self, size: f32, weight: u32) -> Font {
        let f = Font::ui(size * self.scale, weight);
        if matches!(self.style, Style::Glass | Style::Sundial) { f } else { Font { face: Face::Mono, ..f } }
    }

    pub fn metrics(&self) -> Metrics {
        if self.ascii() { Metrics::typed(self.kind, self.bm_bar, 18.0 * self.scale) } else { Metrics::new(self.kind, self.compact, self.bm_bar) }
    }

    /// The room round a page: at its sides, and above and below it.
    pub fn page_gap(s: &Settings, gap: f32, k: f32) -> (f32, f32) {
        Self::typed_cell(s, k).unwrap_or((gap, gap))
    }

    /// The ASCII look's cell, before there is anything drawn. `k` is the pixels in one unit.
    pub fn typed_cell(s: &Settings, k: f32) -> Option<(f32, f32)> {
        (style_of(s) == Style::Ascii).then(|| super::gfx::ascii::cell_of(s.font_scale as f32 / 100.0, k))
    }

    /// How wide the sidebar is. In the ASCII look whole columns, and an odd number of them when it is narrow: that has a middle.
    pub fn side_w(s: &Settings, narrow: bool, k: f32) -> f32 {
        match (Self::typed_cell(s, k), narrow) {
            (Some((cw, _)), true) => 7.0 * cw,
            (Some((cw, _)), false) => (s.sidebar_width as f32 / cw).round() * cw,
            (None, true) => 56.0,
            (None, false) => s.sidebar_width as f32,
        }
    }

    pub fn font(&self, size: f32, weight: u32) -> Font {
        Font::ui(size * self.scale, weight)
    }

}

pub fn sun_of(s: &Settings, dark: bool) -> Sun {
    let ask = Ask { wall: &s.wall, accent: &s.accent, hour: super::hour_now(), night: dark, clock: s.light != "fixed", edges: s.edges, tall: s.tall_tabs };
    match super::theme::contrast() {
        Some(t) => Sun::of_windows(&t, &ask),
        None => Sun::of(&ask),
    }
}

pub fn style_of(s: &Settings) -> Style {
    if cfg!(debug_assertions)
        && let Ok(v) = std::env::var("LUMEN_LOOK")
    {
        return Style::of(&v);
    }
    Style::of(look_setting(s))
}

fn look_setting(s: &Settings) -> &str {
    &s.look
}

pub const ROW_H: f32 = 40.0;
pub const COL_W: f32 = 760.0;
pub const COL_MARGIN: f32 = 56.0;

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ThemeFile {
    pub name: String,
    pub palette: String,
    pub accent: String,
    pub bg_color: String,
    pub side_color: String,
    pub surface_color: String,
    pub text_color: String,
    pub dim_color: String,
    pub wall: String,
    pub theme: String,
    pub ui_font: String,
    pub display_font: String,
    pub mono_font: String,
    pub font_scale: u32,
    pub title_weight: u32,
    pub density: String,
    pub radius: u32,
    pub gap: u32,
    pub page_border: bool,
}

impl Default for ThemeFile {
    fn default() -> Self {
        ThemeFile::of(&Settings::default())
    }
}

impl ThemeFile {
    pub fn of(s: &Settings) -> ThemeFile {
        ThemeFile {
            name: String::new(),
            palette: s.palette.clone(),
            accent: s.accent.clone(),
            bg_color: s.bg_color.clone(),
            side_color: s.side_color.clone(),
            surface_color: s.surface_color.clone(),
            text_color: s.text_color.clone(),
            dim_color: s.dim_color.clone(),
            wall: s.wall.clone(),
            theme: s.theme.clone(),
            ui_font: s.ui_font.clone(),
            display_font: s.display_font.clone(),
            mono_font: s.mono_font.clone(),
            font_scale: s.font_scale,
            title_weight: s.title_weight,
            density: s.density.clone(),
            radius: s.radius,
            gap: s.gap,
            page_border: s.page_border,
        }
    }

    pub fn apply(&self, s: &mut Settings) {
        s.palette = self.palette.clone();
        s.accent = self.accent.clone();
        s.bg_color = self.bg_color.clone();
        s.side_color = self.side_color.clone();
        s.surface_color = self.surface_color.clone();
        s.text_color = self.text_color.clone();
        s.dim_color = self.dim_color.clone();
        s.wall = self.wall.clone();
        s.theme = self.theme.clone();
        s.ui_font = self.ui_font.clone();
        s.display_font = self.display_font.clone();
        s.mono_font = self.mono_font.clone();
        s.font_scale = self.font_scale;
        s.title_weight = self.title_weight;
        s.density = self.density.clone();
        s.radius = self.radius;
        s.gap = self.gap;
        s.page_border = self.page_border;
        s.clamp();
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    pub fn from_json(text: &str) -> Option<ThemeFile> {
        let t: ThemeFile = serde_json::from_str(text).ok()?;
        (t != ThemeFile::default() || text.contains("palette")).then_some(t)
    }
}

fn themes_path() -> std::path::PathBuf {
    crate::store::data_dir().join("themes.json")
}

pub fn saved_themes() -> Vec<ThemeFile> {
    #[derive(Default, serde::Serialize, serde::Deserialize)]
    #[serde(default)]
    struct File {
        themes: Vec<ThemeFile>,
    }
    std::fs::read_to_string(themes_path())
        .ok()
        .and_then(|s| serde_json::from_str::<File>(&s).ok())
        .map(|f| f.themes)
        .unwrap_or_default()
}

pub fn save_themes(list: &[ThemeFile]) {
    #[derive(serde::Serialize)]
    struct File<'a> {
        themes: &'a [ThemeFile],
    }
    let path = themes_path();
    let tmp = path.with_extension("tmp");
    if let Ok(json) = serde_json::to_string_pretty(&File { themes: list }) {
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

/// A red to read where `ink` is what the text is drawn in: the pill of the tab in front is light, dark or see-through.
pub fn danger_beside(ink: Color) -> Color {
    super::theme::oklch(if ink.0 + ink.1 + ink.2 > 1.5 { 0.74 } else { 0.5 }, 0.18, 27.0)
}

pub fn private_mark(dark: bool) -> Color {
    super::theme::oklch(if dark { 0.74 } else { 0.52 }, 0.14, 300.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_look_is_signal() {
        let lo = Look::default();
        assert_eq!(lo.style, Style::Signal);
        assert_eq!(lo.theme.bg, Theme::styled(Style::Signal, true, "", &Custom::default()).bg);
        assert_eq!(lo.theme.side, lo.theme.bg);
        assert_eq!((lo.s1, lo.s2, lo.s3, lo.s4, lo.s5), (4.0, 8.0, 12.0, 16.0, 24.0));
        assert_eq!((lo.r_sm, lo.r_md, lo.r_lg, lo.r_card), (8.0, 12.0, 16.0, 18.0));
        assert!(lo.pill);
        assert_eq!(lo.round(34.0), 17.0);
        assert_eq!(lo.body.size10, 130);
        assert_eq!(lo.body.weight, 450);
        assert_eq!(lo.small.size10, 120);
        assert_eq!(lo.caption.size10, 110);
        assert_eq!(lo.title.size10, 300);
        assert_eq!(lo.title.face, Face::Ui);
        assert_eq!(lo.title.weight, 700);
        assert_eq!(lo.big_num.face, Face::Mono);
        assert_eq!(lo.label.face, Face::Mono);
        assert_eq!(lo.mono_strong.face, Face::Mono);
        assert_eq!(lo.kind, Kind::Vertical);
        assert_eq!(lo.tab_row_h, 32.0);
        assert_eq!(lo.page_radius, 10.0);
        assert!(lo.show_favicons && lo.footer_btns && lo.ws_row);
        assert_eq!(lo.close_btn, CloseBtn::Hover);
        assert!(lo.clock && lo.clock_24h && !lo.clock_seconds);
        assert_eq!(lo.date_fmt, DateFmt::Long);
        assert!(lo.ntp_search);
        assert!(lo.motion.enabled);
    }

    #[test]
    fn precise_is_square_and_glass_has_no_monospace() {
        let lo = Look::default();
        let mut p = lo.clone();
        p.style = Style::Precise;
        p.pill = false;
        assert_eq!(p.round(34.0), lo.r_md);
        let mut g = lo.clone();
        g.style = Style::Glass;
        assert_eq!(g.mono_at(12.0, 500).face, Face::Ui);
    }

    #[test]
    fn a_settings_file_drives_the_whole_look() {
        let mut s = Settings::default();
        s.layout = "hybrid".into();
        s.bm_bar = true;
        s.density = "roomy".into();
        s.font_scale = 130;
        s.title_weight = 700;
        s.ui_font = "Georgia".into();
        s.bg_color = "#101418".into();
        s.side_color = "#1c2024".into();
        s.surface_color = "#24282c".into();
        s.text_color = "#f4f4f4".into();
        s.dim_color = "#9aa0a6".into();
        s.compact = true;
        s.tab_row_h = 40;
        s.show_favicons = false;
        s.close_btn = "always".into();
        s.show_memory = false;
        s.footer_btns = false;
        s.ws_row = false;
        s.clock = false;
        s.clock_24h = false;
        s.clock_seconds = true;
        s.date_format = "iso".into();
        s.clock_font = "ui".into();
        s.clock_size = 96;
        s.greeting = "Hello".into();
        s.ntp_bg = "wallpaper".into();
        s.wallpaper_blur = true;
        s.wallpaper_dim = 50;
        s.dial_cols = 6;
        s.dial_tile = 80;
        s.ntp_search = false;
        s.motion = "reduced".into();
        let lo = Look::of(&s, true, true);
        assert_eq!(lo.kind, Kind::Hybrid);
        assert!(lo.bm_bar);
        assert_eq!(lo.s3, 15.0);
        assert_eq!(lo.s5, 30.0);
        assert_eq!(lo.body.size10, 169);
        assert_eq!(lo.title.size10, 390);
        assert_eq!(lo.theme.side, Color::from_hex("#1c2024").unwrap());
        assert_eq!(lo.theme.bg, Color::from_hex("#101418").unwrap());
        assert_eq!(lo.theme.raise, Color::from_hex("#24282c").unwrap());
        assert_eq!(lo.theme.dim, Color::from_hex("#9aa0a6").unwrap());
        assert_eq!(lo.tab_row_h, 40.0);
        assert!(!lo.show_favicons && !lo.footer_btns && !lo.ws_row && !lo.show_memory);
        assert_eq!(lo.close_btn, CloseBtn::Always);
        assert!(!lo.clock && !lo.clock_24h && lo.clock_seconds);
        assert_eq!(lo.date_fmt, DateFmt::Iso);
        assert!(!lo.clock_display_face);
        assert_eq!(lo.clock_size, 96);
        assert_eq!(lo.greeting, "Hello");
        assert_eq!(lo.ntp_bg, NtpBg::Wallpaper);
        assert!(lo.wallpaper_blur);
        assert_eq!(lo.wallpaper_dim, 50);
        assert_eq!(lo.dial_cols, 6);
        assert!(!lo.ntp_search);
        assert!(!lo.motion.enabled, "reduced motion must not move");
    }

    #[test]
    fn density_only_moves_spacing() {
        let mut s = Settings::default();
        s.density = "compact".into();
        let compact = Look::of(&s, true, true);
        s.density = "roomy".into();
        let roomy = Look::of(&s, true, true);
        assert!(compact.s3 < roomy.s3);
        assert_eq!(compact.body.size10, roomy.body.size10);
        assert_eq!(compact.r_md, roomy.r_md);
    }

    #[test]
    fn the_metrics_follow_the_layout() {
        let mut s = Settings::default();
        assert_eq!(Look::of(&s, true, true).metrics().top(), 0.0);
        s.layout = "horizontal".into();
        assert_eq!(Look::of(&s, true, true).metrics().top(), 78.0);
        s.compact = true;
        assert_eq!(Look::of(&s, true, true).metrics().top(), 66.0);
        s.bm_bar = true;
        assert_eq!(Look::of(&s, true, true).metrics().top(), 96.0);
        s.layout = "hybrid".into();
        assert_eq!(Look::of(&s, true, true).metrics().top(), 34.0);
        assert_eq!(Look::of(&s, true, false).metrics().bm_h, 0.0);
    }
}
