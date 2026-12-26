//! The tala on the main screen: a hand for each akshara, and below them the present one in detail.

use super::{Act, Anga, Tala};
use crate::page::Now;
use crate::view::{fit, Look};
use brick_core::{ui, ui_bold, Align, Canvas, Rgb};

/// Space between angas, in cells, and above each row for the eduppu mark.
const GAP: f32 = 0.3;
const MARK_H: f32 = 20.0;

/// Angas on each row when a cell is `s` wide; None if one does not fit.
fn wrap(angas: &[Anga], s: f32, w: f32) -> Option<Vec<Vec<usize>>> {
    let mut rows: Vec<Vec<usize>> = vec![vec![]];
    let mut used = 0.0;
    for (i, a) in angas.iter().enumerate() {
        let n = a.acts.len() as f32;
        // the eduppu mark can stand beyond the last cell
        if (n + GAP) * s > w {
            return None;
        }
        if used + (n + GAP) * s > w {
            rows.push(vec![]);
            used = 0.0;
        }
        used += (n + GAP) * s;
        rows.last_mut()?.push(i);
    }
    Some(rows)
}

fn number_px(look: &Look, s: f32) -> f32 {
    (look.px * 0.95).min(s * 0.42)
}

fn row_h(look: &Look, s: f32) -> f32 {
    MARK_H + s + number_px(look, s) * 1.35
}

/// A right hand as its owner sees it, so the little finger is at the right. `r` is half its height.
/// Colours: what counts, the rest of the hand, and the ground.
fn hand(c: &mut Canvas, x: f32, y: f32, r: f32, act: Act, [on, off, bg]: [Rgb; 3]) {
    // little finger first: foot and tip of each, in units of r
    const FINGERS: [(f32, f32, f32, f32); 5] = [
        (0.46, 0.12, 0.74, -0.42),
        (0.2, 0.05, 0.32, -0.78),
        (-0.08, 0.02, -0.08, -0.92),
        (-0.36, 0.08, -0.46, -0.74),
        (-0.42, 0.55, -0.88, 0.08),
    ];
    let mut shape = |thin: f32, only: Option<usize>, col: Rgb| {
        if only.is_none() {
            c.ellipse(x + 0.04 * r, y + 0.48 * r, 0.56 * r - thin, 0.5 * r - thin, 0.0, col, None);
        }
        for (_, f) in FINGERS.iter().enumerate().filter(|(i, _)| only.is_none_or(|o| o == *i)) {
            let w = 0.21 * r - 2.0 * thin + if only.is_some() { 0.09 * r } else { 0.0 };
            let (x0, y0, x1, y1) = (x + f.0 * r, y + f.1 * r, x + f.2 * r, y + f.3 * r);
            c.line(x0, y0, x1, y1, w, col);
            c.circle(x1, y1, w / 2.0, col);
        }
    };
    match act {
        Act::Clap => shape(0.0, None, on),
        // the hand turned over: only its outline
        Act::Wave => {
            shape(0.0, None, on);
            shape((0.055 * r).max(2.0), None, bg);
        }
        Act::Finger(f) => {
            shape(0.0, None, off);
            shape(0.0, Some(f), on);
        }
        Act::Rest => c.circle(x, y, r * 0.16, off),
    }
}

/// A triangle that points down at (x, y).
fn mark(c: &mut Canvas, x: f32, y: f32, col: Rgb) {
    for i in 0..14 {
        c.rect((x - i as f32 * 0.8).round(), y - i as f32, (i as f32 * 1.6).round() + 1.0, 1.0, col);
    }
}

pub fn draw(tala: &Tala, c: &mut Canvas, area: (f32, f32, f32, f32), look: &Look, now: &Now) {
    let t = look.theme;
    let (x, y, w, h) = area;
    let angas = tala.angas();
    let numbers = Tala::numbers(&angas);
    let (nadai, kalai) = tala.split();
    let live = now.playing && !now.lead;
    let part = ((now.at + 1e-6) * nadai as f64).max(0.0) as usize;
    let here = if live { (part / nadai / kalai).min(numbers.len() - 1) } else { 0 };
    // akshara of the eduppu, and how far into it
    let song = tala.song() / kalai as f64;
    let (song_at, song_in) = (song as usize, song.fract() as f32);
    let off = t.bg.mix(t.dim, 0.45);
    let blue = t.voices[2];

    let mut detail = (look.line_h * 2.0 + 24.0).max(124.0);
    let room = h - detail - 12.0;
    let fits = |s: &f32| wrap(&angas, *s, w).filter(|r| r.len() as f32 * row_h(look, *s) <= room);
    let s = (20..=108).rev().map(|s| s as f32).find(|s| fits(s).is_some()).unwrap_or(20.0);
    let rows = fits(&s).unwrap_or_else(|| vec![(0..angas.len()).collect()]);
    let spare = (room - rows.len() as f32 * row_h(look, s)).max(0.0) / (rows.len() + 1) as f32;
    // above the panel the row of hands can become too small to read: then the present hand has all the room
    let alone = look.small && s < 44.0;
    if alone {
        detail = h;
    }
    let mut i = 0;
    for (r, row) in rows.iter().enumerate().filter(|_| !alone) {
        let cells: usize = row.iter().map(|a| angas[*a].acts.len()).sum();
        let mut cx = x + (w - (cells as f32 + GAP * (row.len() - 1) as f32) * s) / 2.0 + s / 2.0;
        let top = y + spare + r as f32 * (row_h(look, s) + spare);
        let cy = top + MARK_H + s / 2.0;
        for a in row {
            let n = angas[*a].acts.len();
            let under = top + row_h(look, s) - 2.0;
            c.rect(cx - s * 0.42, under, (n as f32 - 0.16) * s, 3.0, t.line);
            for act in &angas[*a].acts {
                let lit = live && i == here;
                if lit {
                    c.rect(cx - s / 2.0, top + MARK_H, s, under - top - MARK_H, t.bg.mix(t.accent, 0.22));
                }
                let bg = if lit { t.bg.mix(t.accent, 0.22) } else { t.bg };
                hand(c, cx, cy, s * 0.42, *act, [if lit { t.accent } else { t.ink }, off, bg]);
                let num = (numbers[i] + 1).to_string();
                let col = if lit { t.ink } else { t.dim };
                c.draw_text_aligned(ui(), number_px(look, s), cx, top + MARK_H + s, Align::Center, col, &num);
                if tala.eduppu != 0 && i == song_at {
                    mark(c, cx + song_in * s, top + MARK_H - 2.0, blue);
                }
                cx += s;
                i += 1;
            }
            cx += GAP * s;
        }
    }

    // the present akshara, large
    let top = y + h - detail;
    let acts = angas.iter().flat_map(|a| a.acts.iter().map(|act| (a.name, *act)));
    let Some((anga, act)) = acts.clone().nth(here) else { return };
    c.rect(x, top, w, detail, t.panel);
    let size = (detail * 0.39).clamp(48.0, 84.0);
    hand(c, x + size + 14.0, top + detail / 2.0, size, act, [if live { t.accent } else { t.ink }, t.panel.mix(t.dim, 0.45), t.panel]);
    let left = x + size * 2.0 + 34.0;
    let wide = w - size * 2.0 - 54.0;
    let mut end = wide;
    if tala.eduppu != 0 {
        let s = format!("Song {}", tala.eduppu_name());
        let px = fit(c, look.px, wide * 0.55, &s);
        let sw = c.draw_text_aligned(ui(), px, left + wide, top + 10.0, Align::Right, t.ink, &s);
        mark(c, left + wide - sw - 20.0, top + 10.0 + px * 0.95, blue);
        end -= sw + 50.0;
    }
    let what = match (live, tala.chapu()) {
        (false, _) => format!("{} = {}", tala.sum(), numbers.len()),
        (_, true) => act.name().into(),
        _ => format!("{anga}: {}", act.name()),
    };
    let what = if alone && live { format!("{} of {}, {what}", numbers[here] + 1, numbers.len()) } else { what };
    let px = look.px * (end / ui_bold().measure(look.px, &what)).min(1.0);
    c.draw_text(ui_bold(), px, left, top + 10.0, t.ink, &what);

    // parts of the nadai, one group for each count of the kalai; a chapu tala shows its units
    let (parts, group) = if tala.chapu() { (numbers.len(), angas[0].acts.len()) } else { (nadai * kalai, nadai) };
    let gap = 0.8;
    let step = (wide / (parts as f32 + gap * (parts.div_ceil(group) - 1) as f32)).min(64.0);
    let py = top + detail - (detail - look.line_h - 10.0) / 2.0;
    let current = if tala.chapu() { here } else { part % parts };
    for p in 0..parts {
        let groups = if tala.chapu() { (p >= group) as usize } else { p / group };
        let px = left + (p as f32 + gap * groups as f32 + 0.5) * step;
        let first = if tala.chapu() { p == 0 || p == group } else { p % group == 0 };
        let r = step.min(40.0) * if first { 0.38 } else { 0.26 };
        if live && p == current {
            c.circle(px, py, r + 3.0, t.accent);
        } else {
            c.circle(px, py, r, if first { t.dim } else { t.panel.mix(t.dim, 0.6) });
        }
    }
}
