//! Lumen's own words in other languages: one table, looked up as the text is drawn.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::RwLock;

/// One line a text, one column a language. `{}` holds anything, `{n}` only what starts with a digit.
const TABLE: &str = include_str!("../assets/lang/ui.txt");
const CODES: [&str; 4] = ["en", "es", "pt", "id"];

static NOW: RwLock<(usize, Option<Words>)> = RwLock::new((0, None));

struct Shape {
    fixed: Vec<&'static str>,
    number: Vec<bool>,
    to: &'static str,
}

struct Words {
    exact: HashMap<&'static str, &'static str>,
    shapes: Vec<Shape>,
}

/// `choice` is the setting: a code, or empty for the language Windows is in. True when it changed.
pub fn set(choice: &str) -> bool {
    let n = CODES.iter().position(|c| *c == choice).unwrap_or_else(windows);
    if NOW.read().is_ok_and(|now| now.0 == n) {
        return false;
    }
    if let Ok(mut now) = NOW.write() {
        *now = (n, (n > 0).then(|| Words::load(n)));
    }
    true
}

pub fn code() -> &'static str {
    NOW.read().map_or("en", |n| CODES[n.0])
}

pub fn t(s: &str) -> Cow<'_, str> {
    let found = NOW.read().ok().and_then(|n| n.1.as_ref().and_then(|w| w.find(s)));
    found.unwrap_or(Cow::Borrowed(s))
}

fn windows() -> usize {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetUserDefaultUILanguage() -> u16;
    }
    match unsafe { GetUserDefaultUILanguage() } & 0x3ff {
        0x0a => 1,
        0x16 => 2,
        0x21 => 3,
        _ => 0,
    }
}

impl Words {
    fn load(n: usize) -> Words {
        let mut w = Words { exact: HashMap::new(), shapes: Vec::new() };
        for line in TABLE.lines() {
            let mut cells = line.split('|');
            let (Some(from), Some(to)) = (cells.next(), cells.nth(n - 1)) else { continue };
            if from.contains('{') {
                let cut: Vec<&str> = from.split('{').collect();
                w.shapes.push(Shape {
                    fixed: cut.iter().enumerate().map(|(i, c)| if i == 0 { c } else { c.split_once('}').map_or("", |x| x.1) }).collect(),
                    number: cut[1..].iter().map(|c| c.starts_with('n')).collect(),
                    to,
                });
            } else {
                w.exact.insert(from, to);
            }
        }
        w.shapes.sort_by_key(|s| std::cmp::Reverse(s.fixed.iter().map(|f| f.len()).sum::<usize>()));
        w
    }

    fn find(&self, s: &str) -> Option<Cow<'static, str>> {
        if let Some(to) = self.exact.get(s) {
            return Some(Cow::Borrowed(to));
        }
        if let Some(said) = self.shapes.iter().find_map(|shape| shape.fill(s, &self.exact)) {
            return Some(Cow::Owned(said));
        }
        if !s.contains(" · ") {
            return None;
        }
        let parts: Vec<(&str, Option<Cow<str>>)> = s.split(" · ").map(|p| (p, self.find(p))).collect();
        parts.iter().any(|p| p.1.is_some()).then(|| {
            Cow::Owned(parts.into_iter().map(|(p, to)| to.unwrap_or(Cow::Borrowed(p))).collect::<Vec<_>>().join(" · "))
        })
    }
}

impl Shape {
    fn fill(&self, s: &str, exact: &HashMap<&str, &'static str>) -> Option<String> {
        let mut rest = s.strip_prefix(self.fixed[0])?;
        let mut to = self.to.split("{}");
        let mut out = to.next()?.to_string();
        for (i, number) in self.number.iter().enumerate() {
            let fixed = self.fixed[i + 1];
            let at = if i + 1 == self.number.len() { rest.strip_suffix(fixed)?.len() } else { rest.find(fixed)? };
            let held = &rest[..at];
            if held.is_empty() || (*number && (held.len() > 12 || !held.starts_with(|c: char| c.is_ascii_digit()))) {
                return None;
            }
            out.push_str(exact.get(held).copied().unwrap_or(held));
            out.push_str(to.next()?);
            rest = &rest[at + fixed.len()..];
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_line_has_every_language_and_the_same_holes() {
        let mut seen = std::collections::HashSet::new();
        for line in TABLE.lines() {
            let cells: Vec<&str> = line.split('|').collect();
            assert_eq!(cells.len(), CODES.len(), "{line}");
            assert!(cells.iter().all(|c| !c.trim().is_empty()), "{line}");
            assert!(seen.insert(cells[0]), "twice: {}", cells[0]);
            let holes = cells[0].matches('{').count();
            assert!(cells[1..].iter().all(|c| c.matches("{}").count() == holes && c.matches('{').count() == holes), "{line}");
        }
    }

    #[test]
    fn whole_texts_holes_and_joined_parts() {
        let w = Words::load(1);
        let say = |s: &str| w.find(s).map(|c| c.into_owned());
        assert_eq!(say("Settings").as_deref(), Some("Ajustes"));
        assert_eq!(say("Start with Signal").as_deref(), Some("Empezar con Signal"));
        assert_eq!(say("3 tabs · 2 asleep").as_deref(), Some("3 pestañas · 2 dormidas"));
        assert_eq!(say("Done · 12 MB").as_deref(), Some("Listo · 12 MB"));
        assert_eq!(say("wants your Camera").as_deref(), Some("quiere usar: Cámara"));
        assert_eq!(say("many tabs"), None);
        assert_eq!(say(" asks"), None);
        assert_eq!(say("12 MB · 40%"), None);
    }

    #[test]
    fn a_heading_with_a_count_is_translated() {
        let w = Words::load(1);
        let mut seen = 0;
        for line in [include_str!("chrome/pages.rs"), include_str!("chrome/report.rs")].iter().flat_map(|f| f.lines()) {
            let Some((_, call)) = line.split_once("= group_label(") else { continue };
            let Some(text) = call.split('"').nth(1) else { continue };
            if !call.ends_with(", 0);") {
                assert!(w.find(&format!("{text}  12")).is_some(), "{text}");
                seen += 1;
            }
        }
        assert!(seen > 5);
        for group in ["Active", "Seeding", "Done", "Failed"] {
            assert!(w.find(&format!("{group}  3")).is_some(), "{group}");
        }
    }

    #[test]
    fn a_lost_letter_is_not_split() {
        assert_eq!(Words::load(2).find("é asks").as_deref(), Some("é pergunta"));
    }

    #[test]
    fn what_is_only_told_is_translated_too() {
        // The names in access.rs are never drawn, so nobody sees a missing one.
        let src = include_str!("chrome/access.rs");
        let from = src.find("fn sign_name").unwrap();
        let end = from + src[from..].find("\n    }\n").or_else(|| src[from..].find("\r\n    }\r\n")).unwrap();
        let known: std::collections::HashSet<&str> = TABLE.lines().filter_map(|l| l.split('|').next()).map(str::trim).collect();
        let missing: Vec<&str> = src[from..end].split("=> ").skip(1).flat_map(|p| p.lines().next().unwrap_or("").split('"').skip(1).step_by(2)).filter(|w| w.starts_with(char::is_uppercase) && !["Claude", "Lumen"].contains(w) && !known.contains(w)).collect();
        assert!(missing.is_empty(), "{missing:?}");
    }
}
