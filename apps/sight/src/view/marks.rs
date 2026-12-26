//! Where dynamics, articulation, slurs and endings go: clear of everything that is in the way.

use super::*;
use crate::music::{Loud, Touch};

/// What a note, a stem or a sign covers: left, right, top, bottom.
type Ink = [f32; 4];

/// Notes that share a stem or a beam.
pub(super) struct Group {
    /// Notes of the bar, from and to (not included).
    pub from: usize,
    pub to: usize,
    pub up: bool,
    /// Height at the first stem, and slope: of the beam, or of the end of a single stem.
    pub y0: f32,
    pub slope: f32,
}

/// Stems and beams of one bar and voice, for a staff with its lowest line at `bottom`.
pub(super) fn groups(p: &Piece, sp: f32, line: &Line, b: usize, bottom: f32, bass: bool) -> Vec<Group> {
    let notes = if bass { p.bass_in_bar(b) } else { p.in_bar(b) };
    // two voices: stems of the melody go up, of the bass down
    let stems = stems(p, bass);
    let y = |step: i32| bottom - (written(step) - BOTTOM) as f32 * sp / 2.0;
    let beat = |n: &Note| (n.start - p.bars[b].start) / p.meter.pulse();
    let mut out = Vec::new();
    let mut i = 0;
    while i < notes.len() {
        let n = &notes[i];
        if n.pitches.is_empty() {
            i += 1;
            continue;
        }
        // short notes of the same beat are joined by a beam
        let mut j = i + 1;
        while flags(n.ticks) > 0 && j < notes.len() && flags(notes[j].ticks) > 0 && !notes[j].pitches.is_empty() && beat(&notes[j]) == beat(n) {
            j += 1;
        }
        let group = &notes[i..j];
        let mean = |n: &Note| (written(n.pitches[0].step) + written(n.pitches.last().unwrap().step)) as f32 / 2.0;
        let far = group.iter().map(|n| mean(n) - MIDDLE as f32).fold(0.0f32, |a, d| if d.abs() > a.abs() { d } else { a });
        let up = stems.unwrap_or(far < 0.0);
        // the note nearest to the beam
        let near = |n: &Note| y(if up { n.pitches[0].step } else { n.pitches.last().unwrap().step });
        let dir = if up { -1.0 } else { 1.0 };
        let mid = bottom - 2.0 * sp;
        let (mut y0, mut slope) = (near(n) + dir * 3.4 * sp, 0.0);
        if group.len() == 1 {
            // stems of notes on ledger lines reach the middle line
            if stems.is_none() && (mid - y0) * dir > 0.0 {
                y0 = mid;
            }
        } else {
            let x = |k: usize| line.x(group[k].start as f64);
            let width = x(group.len() - 1) - x(0);
            slope = (near(&group[group.len() - 1]) - near(n)).clamp(-sp, sp) * 0.8 / width.max(1.0);
            let most = group.iter().map(|n| flags(n.ticks)).max().unwrap_or(1);
            let least = 2.7 * sp + (most - 1) as f32 * 0.75 * sp;
            // far enough from every note, and not outside of the staff's middle line
            y0 = f32::MIN;
            for (k, n) in group.iter().enumerate() {
                y0 = y0.max((near(n) + dir * least - slope * (x(k) - x(0))) * dir);
            }
            if stems.is_none() {
                y0 = y0.max(mid * dir + (slope * width).abs() / 2.0);
            }
            y0 *= dir;
        }
        out.push(Group { from: i, to: j, up, y0, slope });
        i = j;
    }
    out
}

/// Direction of all stems of a voice (true: up), if it is fixed.
pub(super) fn stems(p: &Piece, bass: bool) -> Option<bool> {
    if p.rhythm || !p.bass.is_empty() { Some(!bass) } else { None }
}

/// Height of the middle of a rest, clear of the other voice.
pub(super) fn rest_y(p: &Piece, sp: f32, bottom: f32, rest: &Note, bass: bool) -> f32 {
    let mid = bottom - 2.0 * sp;
    if p.rhythm || p.bass.is_empty() {
        return mid;
    }
    let y = |step: i32| bottom - (written(step) - BOTTOM) as f32 * sp / 2.0;
    let other = if bass { &p.notes } else { &p.bass };
    let at = other.binary_search_by_key(&rest.start, |n| n.start).ok().map(|i| &other[i]);
    match at.and_then(|n| if bass { n.pitches.last() } else { n.pitches.first() }) {
        Some(q) if bass => (bottom + sp).max(y(q.step) + 2.5 * sp),
        Some(q) => (bottom - 4.0 * sp).min(y(q.step) - if rest.ticks < 6 { 3.0 } else { 2.5 } * sp),
        None if bass => bottom + sp,
        None => bottom - 4.0 * sp,
    }
}

/// Marks of one line, ready to draw.
#[derive(Default)]
pub(super) struct Placed {
    /// Bar, middle, sign.
    touches: Vec<(usize, f32, f32, char)>,
    /// Bar, ends and the point the curve is pulled to.
    slurs: Vec<(usize, [f32; 6])>,
    /// Middle of the row of dynamics.
    row: f32,
    /// Bar, left edge, sign.
    dynamics: Vec<(usize, f32, char)>,
    /// Left and right end, and how far they are open (0 to 1).
    hairpins: Vec<[f32; 4]>,
    /// Bar, left and right end, height, number.
    endings: Vec<(usize, f32, f32, f32, u32)>,
    /// Highest and lowest ink of the line.
    pub top: f32,
    pub low: f32,
}

fn loud_sign(l: Loud) -> char {
    match l {
        Loud::P => '\u{E520}',
        Loud::Mp => '\u{E52C}',
        Loud::Mf => '\u{E52D}',
        Loud::F => '\u{E522}',
    }
}

/// Ties lie on the side of the heads; with two voices, away from the other voice.
pub(super) fn tie_above(p: &Piece, g: &Group, bass: bool) -> bool {
    if p.bass.is_empty() { !g.up } else { !bass }
}

/// What the notes, stems, signs and rests of a voice cover.
#[allow(clippy::too_many_arguments)]
fn ink(p: &Piece, sp: f32, line: &Line, signs: &Signs, b: usize, bottom: f32, bass: bool, out: &mut Vec<Ink>) {
    let (voice, notes) = if bass { (&p.bass, p.bass_in_bar(b)) } else { (&p.notes, p.in_bar(b)) };
    let offset = voice.partition_point(|n| n.start < p.bars[b].start);
    let y = |step: i32| bottom - (written(step) - BOTTOM) as f32 * sp / 2.0;
    let x = |i: usize| line.x(notes[i].start as f64);
    for (i, n) in notes.iter().enumerate() {
        if n.pitches.is_empty() {
            if !(p.pickup && b == 0 && i == 0) {
                let mid = rest_y(p, sp, bottom, n, bass);
                out.push([x(i) - 0.6 * sp, x(i) + 0.6 * sp, mid - 1.5 * sp, mid + 1.5 * sp]);
            }
            continue;
        }
        let (top, low) = (y(n.pitches[0].step), y(n.pitches.last().unwrap().step));
        out.push([x(i) - 0.65 * sp, x(i) + 0.65 * sp, top - 0.5 * sp, low + 0.5 * sp]);
        for (q, sign) in n.pitches.iter().zip(&signs[offset + i]) {
            if sign.is_some() {
                out.push([x(i) - 1.8 * sp, x(i) - 0.7 * sp, y(q.step) - 1.5 * sp, y(q.step) + 1.3 * sp]);
            }
        }
    }
    for g in groups(p, sp, line, b, bottom, bass) {
        let (x0, x1) = (x(g.from), x(g.to - 1));
        let half = if g.up { 0.55 * sp } else { -0.55 * sp };
        let tied = |i: usize| voice.get(offset + i).is_some_and(|n| n.tied);
        for (i, n) in notes.iter().enumerate().take(g.to).skip(g.from) {
            let tip = g.y0 + g.slope * (x(i) - x0);
            let edge = if g.up { n.pitches.last() } else { n.pitches.first() }.map_or(tip, |q| y(q.step));
            if n.ticks < 48 {
                let flag = if g.to - g.from == 1 && flags(n.ticks) > 0 { sp } else { 0.0 };
                out.push([x(i) + half - 0.1 * sp, x(i) + half + 0.1 * sp + flag, tip.min(edge), tip.max(edge)]);
            }
            if tied(i) || tied(i + 1) {
                // room for the tie
                let above = tie_above(p, &g, bass);
                let q = y(if above { n.pitches.first() } else { n.pitches.last() }.map_or(0, |q| q.step));
                let (a, z) = if above { (q - 1.6 * sp, q) } else { (q, q + 1.6 * sp) };
                let (left, right) = (if tied(i) { 2.0 } else { 0.0 }, if tied(i + 1) { 2.0 } else { 0.0 });
                out.push([x(i) - left * sp, x(i) + right * sp, a, z]);
            }
        }
        if g.to - g.from > 1 && notes[g.from..g.to].iter().all(|n| n.triplet) {
            let mid = (x0 + x1) / 2.0 + half;
            let at = g.y0 + g.slope * (x1 - x0) / 2.0;
            let (a, z) = if g.up { (at - 2.1 * sp, at) } else { (at, at + 2.1 * sp) };
            out.push([mid - 0.6 * sp, mid + 0.6 * sp, a, z]);
        }
    }
}

/// Find a place for every mark of a line.
pub(super) fn place(p: &Piece, sp: f32, line: &Line, signs: &(Signs, Signs), bottom: f32) -> Placed {
    let count = line.bars.len() - 1;
    let bars = line.first..line.first + count;
    let staff_top = bottom - 4.0 * sp;
    let mut all: Vec<Ink> = Vec::new();
    let mut out = Placed::default();
    let k = &p.marks;
    let y = |step: i32| bottom - (written(step) - BOTTOM) as f32 * sp / 2.0;
    let above = |all: &[Ink], a: f32, z: f32| all.iter().filter(|i| i[0] < z && i[1] > a).map(|i| i[2]).fold(staff_top, f32::min);
    let below = |all: &[Ink], a: f32, z: f32| all.iter().filter(|i| i[0] < z && i[1] > a).map(|i| i[3]).fold(bottom, f32::max);
    for b in bars.clone() {
        ink(p, sp, line, &signs.0, b, bottom, false, &mut all);
        if !p.bass.is_empty() {
            ink(p, sp, line, &signs.1, b, bottom, true, &mut all);
        }
    }
    let ticks = (line.points[0].0, line.points[line.points.len() - 1].0);
    let here = |t: u32| (ticks.0..ticks.1).contains(&t);
    for b in bars.clone().filter(|_| !k.touches.is_empty() || !k.slurs.is_empty()) {
        let notes = p.in_bar(b);
        for g in groups(p, sp, line, b, bottom, false) {
            for n in &notes[g.from..g.to] {
                let Some(touch) = k.touch(n.start) else { continue };
                let x = line.x(n.start as f64);
                // by the head, or above the upper one of two voices
                let up = !g.up || !p.bass.is_empty();
                let dir = if up { -1.0 } else { 1.0 };
                let accent = touch == Touch::Accent;
                let q = if up { n.pitches[0].step } else { n.pitches.last().unwrap().step };
                let mut at = if g.up == up {
                    above(&all, x - 0.6 * sp, x + 0.7 * sp).min(g.y0 + g.slope * (x - line.x(notes[g.from].start as f64))) - 0.75 * sp
                } else {
                    // in a space of the staff
                    y(q) + dir * if (written(q) - BOTTOM).rem_euclid(2) == 0 { 1.5 } else { 1.0 } * sp
                };
                if accent && g.up != up {
                    let edge = if up { staff_top.min(y(q) - 0.5 * sp) } else { bottom.max(y(q) + 0.5 * sp) };
                    at = edge + dir * 0.85 * sp;
                }
                let sign = match (touch, up) {
                    (Touch::Accent, true) => '\u{E4A0}',
                    (Touch::Accent, false) => '\u{E4A1}',
                    (Touch::Staccato, true) => '\u{E4A2}',
                    (Touch::Staccato, false) => '\u{E4A3}',
                    (Touch::Tenuto, true) => '\u{E4A4}',
                    (Touch::Tenuto, false) => '\u{E4A5}',
                };
                let h = if accent { 0.5 } else { 0.25 } * sp;
                all.push([x - 0.65 * sp, x + 0.65 * sp, at - h, at + h]);
                out.touches.push((b, x, at, sign));
            }
        }
    }
    for &(from, to) in k.slurs.iter().filter(|s| here(s.0)) {
        let b = p.bar_at(from);
        let gs = groups(p, sp, line, b, bottom, false);
        let notes = p.in_bar(b);
        let mut inside = gs.iter().filter(|g| notes[g.from].start <= to && notes[g.to - 1].start >= from);
        // on the side of the heads, but above if there is a choice
        let up = !p.bass.is_empty() || inside.any(|g| !g.up);
        let dir = if up { -1.0 } else { 1.0 };
        let (x0, x1) = (line.x(from as f64), line.x(to as f64));
        let edge = |x: f32| {
            let near: Vec<Ink> = all.iter().copied().filter(|i| i[0] < x + 0.6 * sp && i[1] > x - 0.6 * sp).collect();
            let y = near.iter().map(|i| if up { i[2] } else { -i[3] }).fold(f32::MAX, f32::min);
            (if up { y } else { -y }) + dir * 0.4 * sp
        };
        let (mut y0, mut y1) = (edge(x0), edge(x1));
        // curved enough to pass what is between the ends, otherwise further away
        let inner: Vec<(f32, f32)> = all
            .iter()
            .filter(|i| i[0] < x1 && i[1] > x0)
            .flat_map(|i| [i[0], i[1]].map(|x| ((x - x0) / (x1 - x0), if up { i[2] } else { i[3] })))
            .filter(|&(u, _)| (0.0..=1.0).contains(&u))
            .collect();
        let miss = |y0: f32, y1: f32, bend: f32| {
            let at = |u: f32| y0 + (y1 - y0) * u + dir * 2.0 * u * (1.0 - u) * bend;
            inner.iter().map(|&(u, y)| (at(u) - y) * -dir + 0.3 * sp).fold(0.0f32, f32::max)
        };
        // nearly level: a steep slur is hard to see
        let most = 1.2 * sp;
        if (y0 - y1).abs() > most {
            if (y0 - y1) * dir > 0.0 { y1 = y0 - dir * most } else { y0 = y1 - dir * most }
        }
        let mut bend = 1.3 * sp;
        while miss(y0, y1, bend) > 0.0 && bend < 2.6 * sp {
            bend += 0.2 * sp;
        }
        let push = miss(y0, y1, bend) * dir;
        (y0, y1) = (y0 + push, y1 + push);
        let peak = (y0 + y1) / 2.0 + dir * bend / 2.0;
        out.slurs.push((b, [x0, y0, (x0 + x1) / 2.0, (y0 + y1) / 2.0 + dir * bend, x1, y1]));
        all.push([x0, x1, y0.min(y1).min(peak), y0.max(y1).max(peak)]);
    }

    // one row for all dynamics of the line
    let mut spans: Vec<(f32, f32)> = Vec::new();
    let mut signs: Vec<(u32, f32, f32)> = Vec::new();
    for &(t, l) in k.dynamics.iter().filter(|d| here(d.0)) {
        let g = loud_sign(l);
        let (bx, _, w, _) = music().glyph_box(g, 4.0 * sp);
        let left = line.x(t as f64) - w / 2.0;
        out.dynamics.push((p.bar_at(t), left - bx, g));
        signs.push((t, left - 0.35 * sp, left + w + 0.35 * sp));
        spans.push((left, left + w));
    }
    for h in k.hairpins.iter().filter(|h| h.from < ticks.1 && h.to > ticks.0) {
        let by = |t: u32| signs.iter().find(|s| s.0 == t);
        let left = if h.from < ticks.0 { line.points[0].1 - 0.6 * sp } else { by(h.from).map_or(line.x(h.from as f64) - 0.4 * sp, |s| s.2) };
        let right = if h.to >= ticks.1 { line.bars[count] - 0.5 * sp } else { by(h.to).map_or(line.x(h.to as f64) + 0.4 * sp, |s| s.1) };
        let part = |t: u32| (t.clamp(h.from, h.to) - h.from) as f32 / (h.to - h.from) as f32;
        let open = |x: f32| if h.end > h.start { x } else { 1.0 - x };
        if right - left > 1.5 * sp {
            out.hairpins.push([left, right, open(part(ticks.0)), open(part(ticks.1))]);
            spans.push((left, right));
        }
    }
    if !spans.is_empty() {
        out.row = spans.iter().map(|s| below(&all, s.0 - 0.2 * sp, s.1 + 0.2 * sp)).fold(bottom + 0.9 * sp, f32::max) + 1.55 * sp;
        all.push([X0, X0, out.row - sp, out.row + 1.0 * sp]);
    }

    // first and second endings
    let mut found: Vec<(usize, f32, f32, u32)> = Vec::new();
    for s in k.sections.iter().filter(|s| s.endings) {
        for (b, n) in [(s.end - 1, 1), (s.end, 2)] {
            if bars.contains(&b) {
                let i = b - line.first;
                let left = if i == 0 { line.points[0].1 - 0.95 * sp } else { line.bars[i] };
                found.push((b, left + 0.15 * sp, line.bars[i + 1] - 0.3 * sp, n));
            }
        }
    }
    let height = found.iter().map(|e| above(&all, e.1, e.2)).fold(staff_top - 0.4 * sp, f32::min) - 2.0 * sp;
    for (b, x0, x1, n) in found {
        out.endings.push((b, x0, x1, height, n));
        all.push([x0, x1, height - 0.2 * sp, height]);
    }
    out.top = all.iter().map(|i| i[2]).fold(staff_top, f32::min);
    out.low = all.iter().map(|i| i[3]).fold(bottom, f32::max);
    out
}

pub(super) fn draw(f: &Frame, c: &mut Canvas, line: &Line, k: &Placed) {
    let (sp, col) = (f.sp, f.t.ink);
    let shown = |b: usize| !f.hidden[b];
    for &(_, x, y, g) in k.touches.iter().filter(|x| shown(x.0)) {
        let (bx, by, w, h) = music().glyph_box(g, 4.0 * sp);
        c.glyph(music(), 4.0 * sp, x - w / 2.0 - bx, y - h / 2.0 - by, col, g);
    }
    for &(_, [x0, y0, cx, cy, x1, y1]) in k.slurs.iter().filter(|x| shown(x.0)) {
        c.curve(x0, y0, cx, cy, x1, y1, (0.17 * sp).max(2.0), col);
    }
    for &(_, x, g) in k.dynamics.iter().filter(|x| shown(x.0)) {
        c.glyph(music(), 4.0 * sp, x, k.row + 0.5 * sp, col, g);
    }
    let half = 0.6 * sp;
    for &[x0, x1, a, z] in &k.hairpins {
        let open = |x: f32| (a + (z - a) * (x - x0) / (x1 - x0)) * half;
        for (i, w) in line.bars.windows(2).enumerate().filter(|(i, _)| shown(line.first + i)) {
            let l = if i == 0 { x0 } else { x0.max(w[0]) };
            let r = x1.min(w[1]);
            if l + 0.5 * sp < r {
                for d in [-1.0, 1.0] {
                    c.line(l, k.row + d * open(l), r, k.row + d * open(r), (0.14 * sp).max(1.8), col);
                }
            }
        }
    }
    for &(_, x0, x1, y, n) in &k.endings {
        let w = (0.16 * sp).max(2.0);
        c.rect(x0, y, x1 - x0, w, col);
        c.rect(x0, y, w, 1.6 * sp, col);
        if n == 1 {
            c.rect(x1 - w, y, w, 1.6 * sp, col);
        }
        c.draw_text(ui_bold(), 1.5 * sp, x0 + 0.45 * sp, y + 0.12 * sp, col, &format!("{n}."));
    }
}
