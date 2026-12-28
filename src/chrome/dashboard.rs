//! The dashboard: Lumen at a glance.

use serde_json::{Value, json};

use super::{
    Hit, Inner, UiState,
    gfx::{Align, R},
    pages::{close_button, column, fmt_bytes, title_block},
    send,
};

#[derive(Clone, Debug, PartialEq)]
pub enum Click {
    Open(&'static str),
    FreeMemory,
    StopAgents,
}

fn mb(b: f64) -> String {
    if b >= 1024.0 * 1024.0 * 1024.0 {
        format!("{:.1} GB", b / (1024.0 * 1024.0 * 1024.0))
    } else {
        format!("{} MB", (b / (1024.0 * 1024.0)).round())
    }
}

pub fn tab_counts(s: &UiState) -> (usize, usize, usize, usize) {
    let mut c = (0, 0, 0, 0);
    for t in &s.tabs {
        c.0 += 1;
        match t.status {
            "live" | "new" | "loading" => c.1 += 1,
            "asleep" => c.2 += 1,
            "off" => c.3 += 1,
            _ => {}
        }
    }
    c
}

struct Tile {
    caption: &'static str,
    value: String,
    note: String,
    open: Option<&'static str>,
}

pub fn draw(i: &mut Inner, st: R, s: &UiState) {
    let th = i.theme;
    let u: Value = i.page.usage.clone().unwrap_or(json!({}));
    let t = &u["total"];
    let col = column(st, 860.0);
    i.gfx.clip(st);
    let mut y = st.y + i.look.s5 + 2.0 - i.page.scroll;
    y = title_block(i, col, y, "Dashboard", &format!("Lumen {} at a glance. Live while this page is open.", crate::VERSION));

    let (open, live, asleep, off) = tab_counts(s);
    let active_dl: Vec<_> = s.downloads.iter().filter(|d| d.state == "progress").collect();
    let speed = active_dl.iter().map(|d| d.speed).sum::<u64>() as i64;
    let agents = s.tabs.iter().filter(|t| t.agent).count();
    let privacy = s.privacy_today.unwrap_or_default();

    let tiles = [
        Tile {
            caption: "MEMORY",
            value: t["mem"].as_f64().map(mb).or_else(|| s.mem.map(|(b, _)| mb(b as f64))).unwrap_or_else(|| "—".into()),
            note: u["ui"]["mem"].as_f64().map(|m| format!("Lumen itself {}", mb(m))).unwrap_or_else(|| "Measuring…".into()),
            open: Some("control"),
        },
        Tile {
            caption: "CPU",
            value: t["cpu"].as_f64().map(|c| format!("{c:.1}%")).unwrap_or_else(|| "—".into()),
            note: "of the whole machine".into(),
            open: Some("control"),
        },
        Tile {
            caption: "NETWORK",
            value: t["net"].as_f64().map(|n| format!("{}/s", fmt_bytes(n as i64))).unwrap_or_else(|| "—".into()),
            note: "pages, all tabs".into(),
            open: Some("control"),
        },
        Tile {
            caption: "TABS",
            value: open.to_string(),
            note: format!("{live} live · {asleep} asleep · {off} unloaded"),
            open: None,
        },
        Tile {
            caption: "DOWNLOADS",
            value: active_dl.len().to_string(),
            note: if active_dl.is_empty() { "nothing running".into() } else { format!("{}/s", fmt_bytes(speed)) },
            open: Some("downloads"),
        },
        Tile {
            caption: "BLOCKED TODAY",
            value: privacy.blocked().to_string(),
            note: "ads, trackers and the rest".into(),
            open: Some("report"),
        },
    ];

    let gap = i.look.s3;
    let per = 3usize;
    let tw = (col.w - (per as f32 - 1.0) * gap) / per as f32;
    let tall = if i.look.ascii() { 4.0 * i.cell().1 } else { 104.0 };
    for (n, tile) in tiles.iter().enumerate() {
        let r = R::new(col.x + (n % per) as f32 * (tw + gap), y + (n / per) as f32 * (tall + gap), tw, tall);
        let h = tile.open.map(|p| Hit::Dash(Click::Open(p)));
        let hov = h.as_ref().is_some_and(|h| i.is_hover(h));
        if i.look.ascii() {
            i.typed_tile_of(r, tile.caption, &tile.value, &tile.note);
            if let Some(h) = h {
                i.hit(r, h);
            }
            continue;
        }
        i.gfx.round(r, i.look.r_card, if hov { th.raise.mix(th.hover, 0.5) } else { th.raise });
        i.gfx.round_stroke(r, i.look.r_card, if hov { th.text.alpha(0.3) } else { th.line }, 1.0);
        i.label(tile.caption, R::new(r.x + i.look.s4, r.y + i.look.s3, r.w - 2.0 * i.look.s4, 16.0), th.faint);
        i.gfx.text(&tile.value, R::new(r.x + i.look.s4, r.y + 30.0, r.w - 2.0 * i.look.s4, 40.0), i.look.big_num, th.text);
        i.gfx.text(&tile.note, R::new(r.x + i.look.s4, r.y + 74.0, r.w - 2.0 * i.look.s4, 18.0), i.look.small, th.faint);
        if let Some(h) = h {
            i.hit(r, h);
        }
    }
    y += 2.0 * tall + gap + i.look.s5;

    let mut x = col.x;
    for (label, c) in [
        ("Free memory", Click::FreeMemory),
        ("Open Control", Click::Open("control")),
        ("Bookmarks", Click::Open("bookmarks")),
        ("Privacy report", Click::Open("report")),
    ] {
        let f = i.look.small_strong.align(Align::Center);
        let r = R::new(x, y, i.gfx.measure(label, f) + 2.0 * i.look.s3, 30.0);
        let h = Hit::Dash(c);
        let hov = i.is_hover(&h);
        if hov {
            i.gfx.round(r, i.look.r_md, th.hover);
        }
        i.gfx.round_stroke(r, i.look.r_md, th.line, 1.0);
        i.gfx.text(label, r, f, if hov { th.text } else { th.dim });
        i.hit(r, h);
        x = r.right() + i.look.s2;
    }
    y += 30.0 + i.look.s5;

    y = super::pages::group_label(i, col, y, "Agents", 0);
    if agents == 0 {
        i.gfx.text("No agent is working. Agents connect through lumen-agent (Settings > AI agent).", R::new(col.x + 4.0, y, col.w, 20.0), i.look.small, th.dim);
        y += 30.0;
    } else {
        let mut seen: Vec<(String, String, usize)> = Vec::new();
        for t in s.tabs.iter().filter(|t| t.agent) {
            match seen.iter_mut().find(|(o, _, _)| *o == t.owner) {
                Some(e) => e.2 += 1,
                None => seen.push((t.owner.clone(), t.owner_name.clone(), 1)),
            }
        }
        const ROW: f32 = 50.0;
        let card = R::new(col.x, y, col.w, seen.len() as f32 * ROW);
        i.boxed(card);
        for (n, (owner, name, tabs)) in seen.iter().enumerate() {
            let r = R::new(card.x, y, card.w, ROW);
            if n > 0 {
                i.between(r, r.y);
            }
            let name = if name.trim().is_empty() { "agent".to_string() } else { name.trim().to_string() };
            i.gfx.circle(r.x + 22.0, r.y + ROW / 2.0, 4.0, super::agent_color(owner));
            let note = s.agent_notes.iter().find(|(id, _)| id == owner).map(|(_, m)| m.clone()).unwrap_or_else(|| crate::lang::t(&format!("{tabs} tab{}", if *tabs == 1 { "" } else { "s" })).into_owned());
            let f = i.look.small_strong.align(Align::Center);
            // The other looks have round ends, and the room for them.
            let more = if i.look.sun.is_some() { 6.0 } else { 0.0 };
            let stop_w = i.gfx.measure("Stop", f) + 34.0 + more;
            let msg_w = i.gfx.measure("Message", f) + 34.0 + more;
            let stop = R::new(r.right() - 14.0 - stop_w, r.y + 10.0, stop_w, 30.0);
            let msg = R::new(stop.x - 8.0 - msg_w, stop.y, msg_w, 30.0);
            i.gfx.text_own(&name, R::new(r.x + 36.0, r.y, 220.0, ROW), i.look.body_strong, th.text);
            let nw = i.gfx.measure_own(&name, i.look.body_strong) + 12.0;
            i.gfx.text(&if i.look.ascii() { note } else { format!("· {note}") }, R::new(r.x + 36.0 + nw, r.y, (msg.x - r.x - 48.0 - nw).max(0.0), ROW), i.look.small, th.faint);
            for (b, label, icon, hit, live) in [
                (msg, "Message", "send", Hit::AgentMessage(owner.clone(), name.clone()), false),
                (stop, "Stop", "", Hit::AgentStopSession(owner.clone()), true),
            ] {
                if i.look.ascii() {
                    let x = if live { r.right() - i.choice_w("Stop") } else { r.right() - i.choice_w("Stop") - i.choice_w("Message") - i.cell().0 };
                    i.worded(x, r.y + ROW / 2.0, label, hit, if live { th.accent } else { th.text });
                    continue;
                }
                let hov = i.is_hover(&hit);
                i.gfx.round(b, i.look.round(30.0), if hov { th.hover } else { th.raise });
                i.gfx.round_stroke(b, i.look.round(30.0), th.line, 1.0);
                if icon.is_empty() {
                    i.gfx.round_stroke(R::new(b.x + 12.0, b.y + 10.0, 10.0, 10.0), 2.5, th.accent, 1.6);
                } else {
                    i.gfx.icon(icon, b.x + 11.0, b.y + 8.0, 14.0, th.dim);
                }
                i.gfx.text(label, R::new(b.x + 24.0 + more / 2.0, b.y, b.w - 26.0 - more / 2.0, b.h), f, if live { th.accent } else { th.text });
                i.hit(b, hit);
            }
            y += ROW;
        }
        y += i.look.s3;
        let label = "Stop all agents";
        let f = i.look.small_strong.align(Align::Center);
        let w = i.gfx.measure(label, f) + 2.0 * i.look.s4;
        let r = R::new(col.x, y, w, 30.0);
        let h = Hit::Dash(Click::StopAgents);
        let hov = i.is_hover(&h);
        i.gfx.round(r, i.look.round(30.0), if hov { th.hover } else { th.raise });
        i.gfx.round_stroke(r, i.look.round(30.0), th.line, 1.0);
        i.gfx.text(label, r, f, th.accent);
        i.hit(r, h);
        y += 30.0 + i.look.s3;
    }

    i.gfx.unclip();
    i.page.max = (y + i.page.scroll - st.bottom() + 30.0).max(0.0);
    close_button(i, st);
}

pub fn click(i: &mut Inner, c: Click) {
    let p = &i.proxy;
    match c {
        Click::Open(which) => send(p, json!({"t": "panel", "open": true, "which": which})),
        Click::FreeMemory => send(p, json!({"t": "freeMemory"})),
        Click::StopAgents => send(p, json!({"t": "agentStop"})),
    }
}

#[cfg(test)]
mod tests {
    use super::mb;

    #[test]
    fn memory_reads_in_mb_then_gb() {
        assert_eq!(mb(300.0 * 1024.0 * 1024.0), "300 MB");
        assert_eq!(mb(1.5 * 1024.0 * 1024.0 * 1024.0), "1.5 GB");
    }
}
