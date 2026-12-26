//! The phrase as notes on one line, and the panels over it.

use super::edit::{Panel, Tool};
use super::note::{beat, fill, total, Note, BEAT, NINE};
use super::{Phrase, Stretch};
use crate::page::Now;
use crate::program::Level;
use crate::view::{fit, Look};
use brick_core::{music, ui, ui_bold, Align, Canvas, Rgb};
use satb::view::{draw_ui_with_music as text, width_ui_with_music as text_w};
use std::ops::Range;

type Area = (f32, f32, f32, f32);

// sizes in staff spaces
const HEAD_W: f32 = 1.18;
const STEM_T: f32 = 0.12;
const STEM: f32 = 3.5;
/// Height of a line of music, and where its staff line is.
const ROW: f32 = 8.4;
const STAFF: f32 = 5.5;
/// Space after a barline.
const PAD: f32 = 1.5;
const TIME_W: f32 = 3.2;
/// Staff spaces in pixels: the largest that shows the whole phrase, or else the smallest.
const SIZES: [f32; 3] = [24.0, 20.0, 17.0];

/// A written note or rest. A long note can need several, with ties.
#[derive(Clone, Debug, PartialEq)]
struct Sign {
    /// Number of the note; None is silence after the last one.
    note: Option<usize>,
    at: u32,
    ticks: u32,
    level: Option<Level>,
    triplet: bool,
    /// Held into the next sign.
    tie: bool,
    /// The start of a sound.
    strikes: bool,
}

impl Sign {
    fn flags(&self) -> usize {
        match self.ticks {
            8 | 12 | 18 => 1,
            0..=9 => 2,
            _ => 0,
        }
    }

    fn dotted(&self) -> bool {
        matches!(self.ticks, 9 | 18 | 36 | 72 | 144)
    }

    fn room(&self) -> f32 {
        let w = match self.ticks {
            0..=8 => 1.75,
            9 => 2.1,
            10..=12 => 2.4,
            13..=18 => 2.8,
            19..=24 => 3.1,
            25..=36 => 3.7,
            37..=48 => 4.4,
            _ => 5.2,
        };
        w + if self.strikes && self.level == Some(Level::Soft) { 0.5 } else { 0.0 }
    }
}

/// `ticks` as lengths; what no length can fill stays empty.
fn lengths(ticks: u32) -> Vec<Note> {
    (0..6.min(ticks)).find_map(|less| fill(ticks - less)).unwrap_or_default()
}

/// The signs of one of the nine, for the panel.
fn one_beat(i: usize) -> Vec<Sign> {
    let mut at = 0;
    let sign = |n: Note| {
        at += n.ticks();
        Sign { note: Some(0), at: at - n.ticks(), ticks: n.ticks(), level: n.level, triplet: n.triplet, tie: false, strikes: true }
    };
    beat(i).into_iter().map(sign).collect()
}

impl Phrase {
    /// Signs of each bar. Notes over a barline are cut there and tied; rests fill the last bar.
    fn signs(&self) -> Vec<Vec<Sign>> {
        let bar = self.beats * BEAT;
        let end = self.loop_beats() * BEAT;
        let mut out = vec![Vec::new(); (end / bar) as usize];
        let mut t = 0;
        for (i, n) in self.notes.iter().enumerate() {
            let stop = t + n.ticks();
            let mut strikes = self.strikes(i);
            while t < stop {
                let to = stop.min((t / bar + 1) * bar);
                let parts = if to - t == n.ticks() { vec![*n] } else { lengths(to - t) };
                let mut at = t;
                for p in parts {
                    let tie = n.level.is_some() && (at + p.ticks() < stop || n.tie);
                    let sign = Sign { note: Some(i), at, ticks: p.ticks(), level: n.level, triplet: p.triplet, tie, strikes };
                    out[(at / bar) as usize].push(sign);
                    at += p.ticks();
                    strikes = false;
                }
                t = to;
            }
        }
        while t < end {
            // first to the next beat, then whole beats
            let to = if t.is_multiple_of(BEAT) { (t / bar + 1) * bar } else { (t / BEAT + 1) * BEAT };
            let whole = to - t == bar;
            let mut at = t;
            for p in if whole { vec![Note::default()] } else { lengths(to - t) } {
                let ticks = if whole { bar } else { p.ticks() };
                out[(at / bar) as usize].push(Sign { note: None, at, ticks, level: None, triplet: p.triplet, tie: false, strikes: false });
                at += ticks;
            }
            t = to;
        }
        out
    }
}

/// A line of music: its bars, and where times are across the screen.
struct Row {
    bars: Range<usize>,
    points: Vec<(u32, f32)>,
    lines: Vec<f32>,
}

impl Row {
    fn x(&self, tick: f64) -> f32 {
        let i = self.points.partition_point(|p| p.0 as f64 <= tick).clamp(1, self.points.len() - 1);
        let ((t0, x0), (t1, x1)) = (self.points[i - 1], self.points[i]);
        let part = ((tick - t0 as f64) / (t1 - t0).max(1) as f64).clamp(0.0, 1.0);
        x0 + (x1 - x0) * part as f32
    }

    fn ticks(&self) -> (u32, u32) {
        (self.points[0].0, self.points[self.points.len() - 1].0)
    }
}

fn layout(bars: &[Vec<Sign>], bar_ticks: u32, sp: f32, x0: f32, width: f32) -> Vec<Row> {
    // a flag needs more room before a rest
    let room = |b: &[Sign], i: usize| {
        let flag = b[i].level.is_some() && b[i].flags() > 0 && b.get(i + 1).is_some_and(|n| n.level.is_none());
        (b[i].room() + if flag { 0.6 } else { 0.0 }) * sp
    };
    let wide = |b: &[Sign]| (0..b.len()).map(|i| room(b, i)).sum::<f32>();
    let mut rows = Vec::new();
    let mut from = 0;
    while from < bars.len() {
        let start = if from == 0 { TIME_W * sp } else { 0.0 };
        let (mut to, mut sum) = (from, 0.0);
        while to < bars.len() {
            let pads = (to - from + 1) as f32 * PAD * sp;
            if to > from && (to - from == 4 || start + sum + wide(&bars[to]) + pads > width) {
                break;
            }
            sum += wide(&bars[to]);
            to += 1;
        }
        let k = ((width - start - (to - from) as f32 * PAD * sp) / sum).min(1.7);
        let mut row = Row { bars: from..to, points: Vec::new(), lines: Vec::new() };
        let mut x = x0 + start;
        for b in &bars[from..to] {
            x += PAD * sp;
            for (i, s) in b.iter().enumerate() {
                row.points.push((s.at, x));
                x += room(b, i) * k;
            }
            row.lines.push(x);
        }
        row.points.push((to as u32 * bar_ticks, x));
        rows.push(row);
        from = to;
    }
    rows
}

fn glyph(c: &mut Canvas, sp: f32, x: f32, y: f32, col: Rgb, g: char) {
    let (bx, _, bw, _) = music().glyph_box(g, 4.0 * sp);
    c.glyph(music(), 4.0 * sp, x - bw / 2.0 - bx, y, col, g);
}

/// Notes and rests of a bar, without ties; `y` is the staff line.
fn draw_bar(c: &mut Canvas, sp: f32, y: f32, signs: &[Sign], x: &dyn Fn(u32) -> f32, ink: Rgb, col: &dyn Fn(&Sign) -> Rgb) {
    let stem_t = (STEM_T * sp).max(2.0);
    let stem_x = |s: &Sign| x(s.at) + (HEAD_W * sp - stem_t) / 2.0;
    let tip = y - STEM * sp;
    for s in signs {
        let (x, col) = (x(s.at), col(s));
        if s.level.is_none() {
            draw_rest(c, sp, y, s, x, col);
            continue;
        }
        let head = match s.ticks {
            0..=24 | 36 => '\u{E0A4}',
            25..=63 | 72 => '\u{E0A3}',
            _ => '\u{E0A2}',
        };
        glyph(c, sp, x, y, col, head);
        if s.dotted() {
            glyph(c, sp, x + (HEAD_W / 2.0 + 0.55) * sp, y - 0.5 * sp, col, '\u{E1E7}');
        }
        if s.strikes && s.level == Some(Level::Soft) {
            glyph(c, sp, x - 0.88 * sp, y, col, '\u{E0F5}');
            glyph(c, sp, x + 0.88 * sp, y, col, '\u{E0F6}');
        }
        if s.strikes && s.level == Some(Level::Accent) {
            glyph(c, sp, x, y + if s.tie { 2.1 } else { 1.2 } * sp, col, '\u{E4A1}');
        }
        if head != '\u{E0A2}' {
            c.line(stem_x(s), y - 0.17 * sp, stem_x(s), tip, stem_t, col);
        }
    }
    // beams within a beat
    let joined = |a: &Sign, b: &Sign| {
        let short = |s: &Sign| s.level.is_some() && s.flags() > 0;
        short(a) && short(b) && a.at / BEAT == b.at / BEAT
    };
    let mut whole_beams: Vec<(u32, u32)> = Vec::new();
    for group in signs.chunk_by(joined).filter(|g| g[0].level.is_some() && g[0].flags() > 0) {
        if let [s] = group {
            c.glyph(music(), 4.0 * sp, stem_x(s) - stem_t / 2.0, tip, col(s), if s.flags() == 1 { '\u{E240}' } else { '\u{E242}' });
            continue;
        }
        let last = group.len() - 1;
        whole_beams.push((group[0].at, group[last].at));
        let mut beam = |a: f32, b: f32, level: usize| {
            c.rect(a - stem_t / 2.0, tip + level as f32 * 0.75 * sp, b - a + stem_t, 0.5 * sp, ink);
        };
        beam(stem_x(&group[0]), stem_x(&group[last]), 0);
        let two = |k: usize| group[k].flags() == 2;
        for k in (0..=last).filter(|k| two(*k)) {
            let here = stem_x(&group[k]);
            if k < last && two(k + 1) {
                beam(here, stem_x(&group[k + 1]), 1);
            } else if k == 0 {
                beam(here, here + 1.1 * sp, 1);
            } else if !two(k - 1) {
                beam(here - 1.1 * sp, here, 1);
            }
        }
    }
    // triplets, in groups that fill half a beat or more
    let mut i = 0;
    while i < signs.len() {
        let (mut j, mut sum) = (i, 0u32);
        while j < signs.len() && signs[j].triplet && (sum == 0 || !sum.is_multiple_of(BEAT / 2)) {
            sum += signs[j].ticks;
            j += 1;
        }
        if j == i {
            i += 1;
            continue;
        }
        let (a, b) = (&signs[i], &signs[j - 1]);
        let (xa, xb) = (x(a.at) - HEAD_W / 2.0 * sp, stem_x(b) + stem_t / 2.0);
        let beamed = whole_beams.iter().any(|w| w.0 <= a.at && b.at <= w.1);
        let mid = if beamed { (stem_x(a) + stem_x(b)) / 2.0 } else { (xa + xb) / 2.0 };
        let (_, by, bw, bh) = music().glyph_box('\u{E883}', 4.0 * sp);
        let line = tip - 0.45 * sp - bh / 2.0;
        glyph(c, sp, mid, line - by - bh / 2.0, ink, '\u{E883}');
        if !beamed {
            for (from, to, end) in [(xa, mid - bw / 2.0 - 0.3 * sp, xa), (mid + bw / 2.0 + 0.3 * sp, xb, xb)] {
                if to > from {
                    c.line(from, line, to, line, 2.0, ink);
                }
                c.line(end, line, end, line + 0.6 * sp, 2.0, ink);
            }
        }
        i = j;
    }
}

fn draw_rest(c: &mut Canvas, sp: f32, y: f32, s: &Sign, x: f32, col: Rgb) {
    let g = match s.ticks {
        0..=6 | 9 => '\u{E4E7}',
        7..=8 | 12 | 18 => '\u{E4E6}',
        10..=24 | 36 => '\u{E4E5}',
        25..=63 | 72 => '\u{E4E4}',
        _ => '\u{E4E3}',
    };
    glyph(c, sp, x, y, col, g);
    if s.dotted() {
        let w = music().glyph_box(g, 4.0 * sp).2;
        glyph(c, sp, x + w / 2.0 + 0.5 * sp, y - 0.5 * sp, col, '\u{E1E7}');
    }
}

/// A tie under the notes.
fn arc(c: &mut Canvas, sp: f32, x0: f32, x1: f32, y: f32, col: Rgb) {
    let y = y + 0.65 * sp;
    let bend = (0.9 + (x1 - x0) / sp * 0.05).min(1.7) * sp;
    c.curve(x0, y, (x0 + x1) / 2.0, y + bend, x1, y, (0.17 * sp).max(2.0), col);
}

pub(super) fn draw(p: &Phrase, c: &mut Canvas, area: Area, look: &Look, now: &Now) {
    match p.edit.panel {
        Some(Panel::Nine) => return draw_nine(p, c, area, look),
        Some(Panel::Tools) if !now.playing => return draw_tools(p, c, area, look),
        _ => {}
    }
    let (x, y, w, h) = area;
    let route = p.route();
    let round = now.segment / route.len();
    let i = now.segment % route.len();
    let here = route[i];
    // the engine may still play the phrase as it was before a change
    let at = now.at.min(here.beats as f64);
    let tick = (now.playing && !now.lead).then(|| (here.from as f64 + at) % p.loop_beats() as f64 * BEAT as f64);

    let line = look.line_h;
    let top = if p.parts > 0 { (look.px * 0.6 + 66.0).max(line * 2.0) } else { line };
    if now.playing {
        let reading = (round < p.read as usize).then_some(round + 1);
        draw_speed(p, c, (x, y, w, top), look, (&route, i, at), reading);
    } else {
        draw_cursor_text(p, c, (x, y, w), look);
    }
    draw_music(p, c, (x, y + top + 6.0, w, h - top - 6.0), look, now.playing, tick);
}

/// Where the cursor is and what it stands on; below it the speeds.
fn draw_cursor_text(p: &Phrase, c: &mut Canvas, (x, y, w): (f32, f32, f32), look: &Look) {
    let t = look.theme;
    let mut s = match (p.selected(), p.notes.get(p.edit.cursor)) {
        (Some(_), _) => format!("Selected {}", p.selection_text()),
        (_, None) => "Empty: A adds a note, R1 a rhythm".into(),
        (_, Some(n)) => {
            let beat = p.onset(p.edit.cursor) / BEAT;
            let kind = match n.level {
                None => "rest",
                Some(Level::Accent) => "accent",
                Some(Level::Normal) => "note",
                Some(Level::Soft) => "soft note",
            };
            format!("Bar {}, beat {}  \u{00B7}  {} {kind}", beat / p.beats + 1, beat % p.beats + 1, n.name())
        }
    };
    if p.read > 0 {
        s += "  \u{00B7}  read first";
    }
    let px = fit(c, look.px, w, &s);
    text(c, x, y, px, t.ink, &s);
    if p.parts > 0 {
        let mut s = p.routine();
        // too long to read when small: name the first blocks
        while text_w(c, look.px * 0.75, &s) > w {
            let Some(cut) = s.trim_end_matches(", ...").rfind(", ") else { break };
            s.truncate(cut);
            s += ", ...";
        }
        let px = fit(c, look.px, w, &s);
        text(c, x, y + look.line_h, px, t.dim, &s);
    }
}

/// The speed now, and the one that comes: big and in colour one beat ahead.
fn draw_speed(
    p: &Phrase,
    c: &mut Canvas,
    (x, y, w, h): Area,
    look: &Look,
    (route, i, at): (&[Stretch], usize, f64),
    reading: Option<usize>,
) {
    let t = look.theme;
    let mut left = x;
    let big = 66.0;
    if p.parts > 0 {
        left += c.draw_text(ui_bold(), big, x, y, t.ink, &format!("{}%", route[i].speed)) + 28.0;
        // the next other speed, and the beats until then
        let mut wait = route[i].beats as f64 - at;
        let next = (1..route.len()).map(|k| route[(i + k) % route.len()]).find(|s| {
            let other = s.speed != route[i].speed;
            wait += if other { 0.0 } else { s.beats as f64 };
            other
        });
        if let Some(next) = next {
            let beats = wait.ceil().max(1.0) as u32;
            if beats == 1 {
                let s = format!("{} {}%", if next.speed > route[i].speed { "faster" } else { "slower" }, next.speed);
                let sw = ui_bold().measure(big * 0.8, &s);
                c.rect(x + w - sw - 36.0, y, sw + 36.0, big + 8.0, t.accent);
                c.draw_text(ui_bold(), big * 0.8, x + w - sw - 18.0, y + 6.0, t.bg, &s);
                return;
            }
            let s = format!("{}% in {beats} beats", next.speed);
            c.draw_text_aligned(ui(), look.px, x + w, y + h - look.line_h, Align::Right, t.dim, &s);
        }
    }
    if let Some(n) = reading {
        let s = if p.read == 1 { "Read, it plays next".into() } else { format!("Read, round {n} of {}", p.read) };
        let px = fit(c, look.px, x + w - left, &s);
        c.draw_text(ui_bold(), px, left, y, t.accent, &s);
    }
}

fn draw_music(p: &Phrase, c: &mut Canvas, (x0, y0, w, h): Area, look: &Look, playing: bool, tick: Option<f64>) {
    let t = look.theme;
    let bars = p.signs();
    let bar_ticks = p.beats * BEAT;
    let (mut sp, mut rows) = (0.0, Vec::new());
    for size in SIZES {
        (sp, rows) = (size, layout(&bars, bar_ticks, size, x0, w - 2.0));
        if rows.len() as f32 * ROW * sp <= h {
            break;
        }
    }
    let row_h = ROW * sp;
    let shows = ((h / row_h) as usize).clamp(1, rows.len());
    // while playing the line that sounds is at the top, to read ahead; the count-in shows the first
    let look_at = tick.unwrap_or(if playing { 0.0 } else { p.onset(p.edit.cursor) as f64 });
    let cur = rows.iter().position(|r| look_at < r.ticks().1 as f64).unwrap_or(rows.len() - 1);
    let first = if playing { cur } else { cur.saturating_sub(shows / 2) }.min(rows.len() - shows);
    let top = y0 + ((h - shows as f32 * row_h) / 2.0).max(0.0);

    // time of the cursor or the selection, and of the sound that is heard
    let band = (!playing).then(|| match p.selected() {
        Some((a, b)) => (p.onset(a), p.onset(b)),
        None => (p.onset(p.edit.cursor), p.onset(p.edit.cursor + 1).max(p.onset(p.edit.cursor) + 1)),
    });
    let lit = tick.filter(|now| (*now as u32) < total(&p.notes)).map(|now| {
        let mut a = p.index_at(now as u32);
        let mut b = a;
        while a > 0 && p.notes[a - 1].tie {
            a -= 1;
        }
        while p.notes[b].tie && b + 1 < p.notes.len() {
            b += 1;
        }
        a..b + 1
    });
    let col = |s: &Sign| match s.note {
        None => t.line,
        Some(n) if lit.as_ref().is_some_and(|l| l.contains(&n)) && s.level.is_some() => t.accent,
        _ => t.ink,
    };
    let thin = (0.13 * sp).max(2.0);
    for (k, row) in rows.iter().enumerate().skip(first).take(shows) {
        let y = top + (k - first) as f32 * row_h + STAFF * sp;
        let x = |tick: u32| row.x(tick as f64);
        let (from, to) = row.ticks();
        let right = row.lines[row.lines.len() - 1];
        if let Some((a, b)) = band.filter(|(a, b)| *a < to && *b > from) {
            let left = x(a.max(from)) - 1.1 * sp;
            let end = if b >= to { right } else { x(b) - 1.0 * sp };
            c.rect(left, y - (STAFF - 0.1) * sp, (end - left).max(2.0 * sp), (ROW - 0.2) * sp, t.bg.mix(t.voices[2], 0.28));
        }
        c.rect(x0, y - thin / 2.0, right - x0, thin, t.line);
        if k == 0 {
            for (n, dy) in [(p.beats, -1.12), (4, 1.12)] {
                let digit = char::from_u32(0xE080 + n).unwrap_or('\u{E084}');
                glyph(c, sp, x0 + 1.4 * sp, y + dy * sp, t.ink, digit);
            }
        } else {
            c.rect(x0, y - 2.0 * sp, thin, 4.0 * sp, t.line);
        }
        for (i, lx) in row.lines.iter().enumerate() {
            c.rect(lx - thin, y - 2.0 * sp, thin, 4.0 * sp, t.line);
            if row.bars.start + i + 1 == bars.len() {
                c.rect(lx - thin - 0.75 * sp, y - 2.0 * sp, thin, 4.0 * sp, t.line);
            }
        }
        for b in row.bars.clone() {
            let signs = &bars[b];
            if let [s] = &signs[..] {
                if s.level.is_none() && s.ticks == bar_ticks {
                    // a silent bar has a whole rest in its middle
                    let i = b - row.bars.start;
                    let left = if i > 0 { row.lines[i - 1] } else { x(s.at) - PAD * sp };
                    glyph(c, sp, (left + row.lines[i]) / 2.0, y, col(s), '\u{E4E3}');
                    continue;
                }
            }
            draw_bar(c, sp, y, signs, &x, t.ink, &col);
        }
        // ties, which also cross barlines and lines
        let half = HEAD_W / 2.0 * sp;
        let signs = bars[row.bars.clone()].iter().flatten();
        for s in signs.filter(|s| s.tie) {
            let end = s.at + s.ticks;
            let to = if end >= to { right } else { x(end) - half * 0.5 };
            arc(c, sp, x(s.at) + half * 0.5, to, y, col(s));
        }
        if k > 0 && bars[row.bars.start - 1].last().is_some_and(|s| s.tie) {
            let to = x(from) - half * 0.5;
            arc(c, sp, to - 1.4 * sp, to, y, col(&bars[row.bars.start][0]));
        }
        if let Some(now) = tick.filter(|now| (from as f64..to as f64).contains(now)) {
            c.rect(row.x(now) - 1.5, y - 5.2 * sp, 3.0, 7.8 * sp, t.accent.mix(t.bg, 0.35));
        }
    }
    scroll_marks(c, look, (x0 + w - 12.0, y0, y0 + h), first > 0, first + shows < rows.len());
}

/// Small triangles: there is more above or below.
fn scroll_marks(c: &mut Canvas, look: &Look, (x, top, bottom): (f32, f32, f32), up: bool, down: bool) {
    for i in 0..9 {
        let half = i as f32;
        if up {
            c.rect(x - half, top + half, 2.0 * half + 1.0, 1.0, look.theme.accent);
        }
        if down {
            c.rect(x - half, bottom - half, 2.0 * half + 1.0, 1.0, look.theme.accent);
        }
    }
}

/// The nine base rhythms, three by three; those that are off are pale.
fn draw_nine(p: &Phrase, c: &mut Canvas, (x, y, w, h): Area, look: &Look) {
    let t = look.theme;
    text(c, x, y, look.px, t.ink, "Rhythms to use");
    let top = y + look.line_h + 8.0;
    let (cw, ch) = (w / 3.0, (y + h - top) / 3.0);
    let sp = ((ch - 12.0) / 6.4).min(20.0);
    for i in 0..NINE.len() {
        let (cx, cy) = (x + (i % 3) as f32 * cw + 6.0, top + (i / 3) as f32 * ch + 6.0);
        let (bw, bh) = (cw - 12.0, ch - 12.0);
        let on = p.nine[i];
        let edge = if i == p.edit.cell { t.accent } else { t.panel };
        c.rect(cx - 4.0, cy - 4.0, bw + 8.0, bh + 8.0, edge);
        c.rect(cx, cy, bw, bh, if on { t.panel } else { t.bg });
        let ink = if on { t.ink } else { t.line };
        let signs = one_beat(i);
        let wide: f32 = signs.iter().map(|s| s.room() * 1.35 * sp).sum();
        let left = cx + (bw - wide) / 2.0 + 0.8 * sp;
        let at = |tick: u32| left + signs.iter().take_while(|s| s.at < tick).map(|s| s.room() * 1.35 * sp).sum::<f32>();
        draw_bar(c, sp, cy + bh / 2.0 + 2.3 * sp, &signs, &at, ink, &|_| ink);
        let word = if on { "on" } else { "off" };
        c.draw_text_aligned(ui(), 24.0, cx + bw - 10.0, cy + 6.0, Align::Right, if on { t.accent } else { t.dim }, word);
    }
}

fn draw_tools(p: &Phrase, c: &mut Canvas, (x, y, w, h): Area, look: &Look) {
    let t = look.theme;
    let what = if p.edit.anchor.is_some() { p.selection_text() } else { "bar at the cursor".into() };
    text(c, x, y, look.px, t.ink, &format!("Tools: {what}"));
    c.draw_text_aligned(ui(), look.px, x + w - 40.0, y, Align::Right, t.dim, "A do it  B close");
    let top = y + look.line_h + 8.0;
    let row_h = look.line_h + 4.0;
    let shows = (((y + h - top) / row_h) as usize).clamp(1, Tool::ALL.len());
    let first = p.edit.tool.saturating_sub(shows / 2).min(Tool::ALL.len() - shows);
    for (k, (_, name, keys, _)) in Tool::ALL.iter().enumerate().skip(first).take(shows) {
        let ly = top + (k - first) as f32 * row_h;
        let here = k == p.edit.tool;
        if here {
            c.rect(x, ly - 2.0, w - 32.0, row_h, t.panel.mix(t.voices[2], 0.3));
        }
        text(c, x + 16.0, ly, look.px, if here { t.ink } else { t.dim }, name);
        c.draw_text_aligned(ui(), look.px, x + w - 48.0, ly, Align::Right, t.dim, keys);
    }
    scroll_marks(c, look, (x + w - 12.0, top, y + h), first > 0, first + shows < Tool::ALL.len());
}
