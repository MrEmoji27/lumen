//! Tab folders. A folder is a name some tabs share, so one without tabs does not exist.

/// Empty is no folder.
pub fn clean(name: &str) -> String {
    name.chars().filter(|c| !c.is_control()).collect::<String>().trim().chars().take(40).collect::<String>().trim_end().to_string()
}

/// The tabs of a folder stand together, where its first one is. None: they already do.
pub fn gather(names: &[&str]) -> Option<Vec<usize>> {
    let mut out: Vec<usize> = Vec::with_capacity(names.len());
    for (n, name) in names.iter().enumerate() {
        match out.iter().rposition(|o| !name.is_empty() && names[*o] == *name) {
            Some(last) => out.insert(last + 1, n),
            None => out.push(n),
        }
    }
    (!out.iter().copied().eq(0..names.len())).then_some(out)
}

/// One row of the list, or of the strip, a tab can be dropped at.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    /// 0 is the folder's own row.
    pub tab: u64,
    /// The folder's last tab, on its own row. The tab again on a tab's.
    pub last: u64,
    pub folder: String,
    pub from: f32,
    pub to: f32,
}

/// After which tab it lands and in which folder. After 0 is the front: of the folder, or of the list.
/// The edges of a folder's row are the places before and after it.
pub fn land(spots: &[Spot], at: f32) -> (u64, String) {
    let opens = |n: usize| spots.get(n + 1).is_some_and(|s| s.tab != 0 && s.folder == spots[n].folder);
    let on = |(n, s): &(usize, &Spot)| {
        let edge = (s.to - s.from) / 4.0;
        s.tab == 0 && at >= s.from + edge && at <= if opens(*n) { s.to } else { s.to - edge }
    };
    if let Some((_, head)) = spots.iter().enumerate().find(on) {
        return (0, head.folder.clone());
    }
    let n = spots.iter().filter(|s| at > (s.from + s.to) / 2.0).count();
    let Some(above) = n.checked_sub(1).and_then(|n| spots.get(n)) else { return (0, String::new()) };
    if opens(n - 1) || (above.tab != 0 && at <= above.to) {
        return (above.tab, above.folder.clone());
    }
    // A shut one shows at most one of its tabs: past it is past them all.
    let last = spots[..n].iter().rfind(|s| s.tab == 0 && s.folder == above.folder).map_or(above.last, |s| s.last);
    (last, String::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_stays_in_one_piece() {
        assert_eq!(gather(&["", "a", "a", "", "b"]), None);
        assert_eq!(gather(&["", "", ""]), None);
        assert_eq!(gather(&["a", "", "b", "a", "", "b", "a"]), Some(vec![0, 3, 6, 1, 2, 5, 4]));
    }

    #[test]
    fn where_a_dragged_tab_lands() {
        let spot = |n: usize, tab: u64, last: u64, folder: &str| Spot { tab, last, folder: folder.into(), from: n as f32 * 10.0, to: n as f32 * 10.0 + 10.0 };
        // One tab, a folder with two, one tab, a shut folder with 5 and 6, and one with 7 and 8 that shows the open 7.
        let s = [spot(0, 1, 1, ""), spot(1, 0, 3, "work"), spot(2, 2, 2, "work"), spot(3, 3, 3, "work"), spot(4, 4, 4, ""), spot(5, 0, 6, "home"), spot(6, 0, 8, "art"), spot(7, 7, 7, "art")];
        let at = |y| land(&s, y);
        let is = |after: u64, folder: &str| (after, folder.to_string());
        assert_eq!(at(2.0), is(0, ""));
        assert_eq!(at(8.0), is(1, ""));
        assert_eq!(at(15.0), is(0, "work"));
        assert_eq!(at(28.0), is(2, "work"));
        assert_eq!(at(38.0), is(3, "work"));
        assert_eq!(at(42.0), is(3, ""));
        assert_eq!(at(48.0), is(4, ""));
        assert_eq!(at(55.0), is(0, "home"));
        assert_eq!(at(11.0), is(1, ""));
        assert_eq!(at(51.0), is(4, ""));
        assert_eq!(at(59.0), is(6, ""));
        assert_eq!(at(61.0), is(6, ""));
        assert_eq!(at(69.0), is(0, "art"));
        assert_eq!(land(&s[..6], 62.0), is(6, ""));
        assert_eq!(at(78.0), is(7, "art"));
        assert_eq!(at(99.0), is(8, ""));
        assert_eq!(land(&[], 5.0), is(0, ""));
    }

    #[test]
    fn a_name_is_short_and_plain() {
        assert_eq!(clean("  My\u{7} trip \n"), "My trip");
        assert_eq!(clean(&"x".repeat(99)).len(), 40);
        assert_eq!(clean(" \t "), "");
    }
}
