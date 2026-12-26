//! Draws the music in lines of up to four bars, and the menu, rating and progress screens.
//!
//! Music symbols come from Bravura: the music font is drawn at 4 x the staff space, and glyph
//! origins sit on staff lines. Notes are written an octave above their sound (treble clef with
//! an 8 below), as usual for guitar.

use crate::app::{key_at, place_name, Mode, Trainer};
use crate::coach;
use crate::course::{self, STEPS, UNITS};
use crate::menu::{Page, Row};
use crate::music::{position_name, Meter, Note, Piece, Signs, Style};
use crate::progress::{day, RATINGS};
use brick_core::{music, ui, ui_bold, Align, Button, Canvas, Rgb, Theme, SCREEN_H, SCREEN_W};
use satb::view::{draw_ui_with_music as text, width_ui_with_music as text_w};
use std::time::Instant;

mod marks;

const W: f32 = SCREEN_W as f32;
const H: f32 = SCREEN_H as f32;
const X0: f32 = 24.0;
const X1: f32 = W - 24.0;
/// Seconds for the music to glide to the next line.
const GLIDE: f32 = 0.3;

pub(crate) const G_CLEF_8VB: char = '\u{E052}';
pub(crate) const HEAD_WHOLE: char = '\u{E0A2}';
const HEAD_HALF: char = '\u{E0A3}';
const HEAD_BLACK: char = '\u{E0A4}';
const DOT: char = '\u{E1E7}';
pub(crate) const SIGNS: [char; 3] = ['\u{E260}', '\u{E261}', '\u{E262}'];
pub(crate) const NEUTRAL_CLEF: char = '\u{E069}';
const TUPLET_3: char = '\u{E883}';
const HEAD_W: f32 = 1.18;
pub(crate) const WHOLE_W: f32 = 1.688;
const STEM_T: f32 = 0.12;
const BEAM_T: f32 = 0.5;
/// Written step of the bottom line (E4), and of the middle one.
pub(crate) const BOTTOM: i32 = 2;
const MIDDLE: i32 = 6;

/// Text sizes and the edges of the music area.
#[derive(Clone, Copy)]
pub(crate) struct Metrics {
    pub(crate) px: f32,
    pub(crate) line_h: f32,
    pub(crate) header_h: f32,
    pub(crate) status_y: f32,
    pub(crate) learn_y: Option<f32>,
    /// Bottom of the music.
    pub(crate) score_y: f32,
}

impl Metrics {
    pub(crate) fn new(e: &Trainer) -> Self {
        let px = 28.0 * e.prefs.text_zoom as f32 / 100.0;
        let line_h = (px * 1.43).round();
        let status_y = H - 20.0 - line_h;
        let learn_y = e.prefs.learn.then_some(status_y - line_h - 16.0);
        Self { px, line_h, header_h: (px + 28.0).round(), status_y, learn_y, score_y: learn_y.unwrap_or(status_y) }
    }

    pub(crate) fn dialog(&self) -> (f32, f32, f32, f32) {
        let bottom = self.learn_y.map_or(732.0, |y| y - 8.0);
        (40.0, 36.0, 944.0, bottom - 36.0)
    }
}

/// One line of music.
pub(crate) struct Line {
    first: usize,
    /// (tick, x) of every note, and the end.
    points: Vec<(u32, f32)>,
    /// Left edge of each bar (the barline), and the right end of the line.
    bars: Vec<f32>,
    /// Where the sign for the start of a repeat stands, for each bar that has one.
    starts: Vec<(usize, f32)>,
}

impl Line {
    fn x(&self, tick: f64) -> f32 {
        let i = self.points.partition_point(|p| p.0 as f64 <= tick).clamp(1, self.points.len() - 1);
        let ((t0, x0), (t1, x1)) = (self.points[i - 1], self.points[i]);
        x0 + (x1 - x0) * ((tick - t0 as f64) / (t1 - t0).max(1) as f64).clamp(0.0, 1.0) as f32
    }
}

/// Room a note wants, in staff spaces.
fn room(ticks: u32) -> f32 {
    match ticks {
        0..=3 => 1.55,
        4 => 1.65,
        5..=6 => 1.95,
        7..=9 => 2.3,
        10..=12 => 2.9,
        13..=18 => 3.5,
        19..=24 => 4.2,
        25..=36 => 5.0,
        _ => 5.8,
    }
}

pub(crate) const KEY_STEP: f32 = 1.05;

/// Width of a key signature change (sharps or flats, or naturals when going to C).
fn change_w(from: i8, to: i8) -> f32 {
    (if to == 0 { from } else { to }).unsigned_abs() as f32 * KEY_STEP + 0.8
}

/// Space from the left edge to the first barline-free note, in staff spaces.
fn prefix_w(key: i8, time: Option<Meter>) -> f32 {
    3.4 + key.unsigned_abs() as f32 * KEY_STEP + time.map_or(0.9, |m| 1.6 + time_w(m))
}

/// Width of a time signature; two digits need more.
fn time_w(m: Meter) -> f32 {
    if m.beats >= 10 { 3.4 } else { 1.8 }
}

/// Split the piece into lines of at most `most` bars that fit the screen.
#[allow(clippy::needless_range_loop)]
pub(crate) fn layout(p: &Piece, sp: f32, most: usize) -> Vec<Line> {
    let (signs, low_signs) = p.accidentals();
    // room for the accidentals at a tick: those of the bass stand under the melody's, or
    // next to them
    let sign_room = |tick: u32| {
        let find = |v: &[Note], s: &Signs| v.binary_search_by_key(&tick, |n| n.start).ok().filter(|&i| s[i].iter().any(Option::is_some));
        match (find(&p.notes, &signs), find(&p.bass, &low_signs)) {
            (Some(i), Some(j)) if signs_meet(&p.notes[i], &p.bass[j]) => 2.2,
            (None, None) => 0.0,
            _ => 1.15,
        }
    };
    // tick, room for signs, and all the room up to the next note of any voice
    let columns: Vec<Vec<(u32, f32, f32)>> = (0..p.bars.len())
        .map(|b| {
            let mut at: Vec<u32> = p.in_bar(b).iter().chain(p.bass_in_bar(b)).map(|n| n.start).collect();
            at.sort_unstable();
            at.dedup();
            let end = p.bars[b].start + p.meter.ticks();
            let next = |i: usize| at.get(i + 1).copied().unwrap_or(end);
            let hidden = |t: u32| p.pickup && t == 0;
            // a flag needs room that a beam does not
            let notes = p.in_bar(b);
            let beat = |n: &Note| (n.start - p.bars[b].start) / p.meter.pulse();
            let flagged = |i: usize| flags(notes[i].ticks) > 0 && !notes[i].pitches.is_empty();
            let joined = |i: usize, j: usize| j < notes.len() && flagged(i) && flagged(j) && beat(&notes[i]) == beat(&notes[j]);
            let alone = |t: u32| {
                let i = notes.binary_search_by_key(&t, |n| n.start).ok();
                i.is_some_and(|i| flagged(i) && !joined(i, i + 1) && !joined(i, i.wrapping_sub(1)))
            };
            (0..at.len()).map(|i| if hidden(at[i]) { (at[i], 0.0, 0.2) } else {
                let (sign, flag) = (sign_room(at[i]), if alone(at[i]) { 0.5 } else { 0.0 });
                (at[i], sign, room(next(i) - at[i]) + sign + flag)
            }).collect()
        })
        .collect();
    const LEAD: f32 = 1.5; // barline to first note
    let changed = |b: usize| b > 0 && p.bars[b].key != p.bars[b - 1].key;
    // repeat signs; the start of the piece needs none
    let opens = |b: usize| b > 0 && p.marks.sections.iter().any(|s| s.start == b);
    let closes = |b: usize| p.marks.sections.iter().any(|s| s.end == b + 1);
    let sign_w = |b: usize| if opens(b) { 1.5 } else { 0.0 } + if closes(b) { 1.1 } else { 0.0 };
    let bar_w = |b: usize| columns[b].iter().map(|c| c.2).sum::<f32>() + LEAD;
    let mut lines = Vec::new();
    let mut b = 0;
    while b < p.bars.len() {
        let prefix = prefix_w(p.bars[b].key, (b == 0).then_some(p.meter));
        let avail = (X1 - X0) / sp - prefix;
        let fixed = |n: usize| (b + 1..b + n).filter(|&i| changed(i)).map(|i| change_w(p.bars[i - 1].key, p.bars[i].key)).sum::<f32>() + (b..b + n).map(sign_w).sum::<f32>();
        // busy bars may be squeezed a little before one moves to the next line
        let fits = |n: usize| (b..b + n).map(bar_w).sum::<f32>() * 0.86 + fixed(n) <= avail;
        let left = p.bars.len() - b;
        let mut n = (1..=most.min(left)).rev().find(|&n| fits(n)).unwrap_or(1);
        if left > n && left < n + 2 && n > 2 {
            n -= 1; // no single bar on the last line
        }
        let want: f32 = (b..b + n).map(bar_w).sum();
        // a short last line is not stretched over the whole screen
        let scale = ((avail - fixed(n)) / want).min(2.6);
        let mut x = X0 + prefix * sp;
        let mut line = Line { first: b, points: Vec::new(), bars: Vec::new(), starts: Vec::new() };
        for i in b..b + n {
            line.bars.push(if i == b { X0 } else { x });
            if i > b && changed(i) {
                x += change_w(p.bars[i - 1].key, p.bars[i].key) * sp;
            }
            if opens(i) {
                line.starts.push((i, x));
                x += 1.5 * sp;
            }
            x += if i == b { 0.6 * sp } else { LEAD * scale.min(1.4) * sp };
            let used = if i == b { 0.6 } else { LEAD * scale.min(1.4) };
            let sum: f32 = columns[i].iter().map(|c| c.2).sum();
            let k = (bar_w(i) * scale - used) / sum;
            for &(tick, sign, width) in &columns[i] {
                line.points.push((tick, x + sign * sp));
                x += width * k * sp;
            }
            if closes(i) {
                x += 1.1 * sp;
            }
        }
        line.points.push((p.bars[b].start + n as u32 * p.meter.ticks(), x));
        line.bars.push(x);
        lines.push(line);
        b += n;
    }
    lines
}

/// Are the accidentals of two voices so near that they have to stand side by side?
fn signs_meet(high: &Note, low: &Note) -> bool {
    matches!((high.pitches.last(), low.pitches.first()), (Some(a), Some(b)) if a.step - b.step < 6)
}

/// What is needed to draw notation; knows nothing of the trainer.
struct Frame<'a> {
    p: &'a Piece,
    t: &'static Theme,
    /// Size and line height of text.
    px: f32,
    line_h: f32,
    /// Bars whose notes are not shown, and bars marked as missed.
    hidden: Vec<bool>,
    missed: &'a [bool],
    /// Something plays, and a line moves with it.
    running: bool,
    playhead: bool,
    sp: f32,
    /// Bottom staff line, below the top of a line's block.
    staff: f32,
    /// First string line below the top of a block, and the gap between strings.
    tab: Option<(f32, f32)>,
    /// Printed accidentals of melody and bass.
    signs: (Signs, Signs),
    /// Beats per minute, for the word at the start.
    tempo: Option<u32>,
}

/// The usual word for a tempo.
pub fn tempo_word(beats: u32) -> &'static str {
    match beats {
        0..=49 => "Largo",
        50..=65 => "Adagio",
        66..=84 => "Andante",
        85..=104 => "Moderato",
        105..=119 => "Allegretto",
        120..=159 => "Allegro",
        _ => "Presto",
    }
}

pub(crate) fn written(step: i32) -> i32 {
    step + 7
}

/// How to show a piece.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// Lines on screen, and most bars on a line.
    pub lines: usize,
    pub line_bars: usize,
    pub tab: bool,
    /// Percent.
    pub zoom: u32,
}

/// Staff space, staff bottom and tab, see `Frame`.
type Sizes = (f32, f32, Option<(f32, f32)>);

/// The sizes found for a piece, to use them again for the next picture.
pub(crate) struct Fitted {
    piece: Piece,
    look: Look,
    block: f32,
    line_h: f32,
    sizes: Sizes,
}

/// Sizes for lines that are `block` high.
pub(crate) fn size(p: &Piece, look: Look, block: f32, line_h: f32) -> Sizes {
    let shown = look.lines;
    let zoom = look.zoom as f32 / 100.0;
    // as large as the highest and lowest note allow
    let steps = || p.all().flat_map(|n| &n.pitches).map(|p| written(p.step));
    // with a bass, the stems of the melody always go up and need room above it
    let up = (steps().max().unwrap_or(10) - 10).max(3) as f32 / 2.0 + if p.bass.is_empty() { 1.0 } else { 3.2 };
    let down = (BOTTOM - steps().min().unwrap_or(BOTTOM)).max(3) as f32 / 2.0 + if p.bass.is_empty() { 1.2 } else { 3.0 };
    // marks need more, depending on where they are
    let signs = p.accidentals();
    let marked = !p.marks.dynamics.is_empty() || !p.marks.touches.is_empty() || !p.marks.slurs.is_empty() || p.marks.sections.iter().any(|s| s.endings);
    let room = |sp: f32| {
        if !marked {
            return (up, down);
        }
        layout(p, sp, look.line_bars).iter().fold((up, down), |(up, down), line| {
            let k = marks::place(p, sp, line, &signs, 0.0);
            (up.max(-k.top / sp - 4.0 + 0.2), down.max(k.low / sp + 0.2))
        })
    };
    let label = line_h * 0.9;
    let mut sp = if shown == 1 { 28.0 } else { 21.0 } * zoom;
    let gap = 23.0f32;
    let tab_h = if look.tab { gap * 6.4 } else { 0.0 };
    let most = |(up, down): (f32, f32)| (block - label - tab_h) / (4.0 + up + down);
    sp = sp.min(most((up, down)));
    sp = sp.min(most(room(sp)));
    // busy music gets smaller, so that three or four bars are in sight
    let wanted = (4 / shown).min(look.line_bars).min(3);
    let least = if shown == 1 { 19.0 } else { 15.0 } * zoom;
    while sp > least && layout(p, sp, look.line_bars).iter().rev().skip(1).any(|l| l.bars.len() <= wanted) {
        sp *= 0.95;
    }
    // other line breaks bring other neighbours
    for _ in 0..3 {
        let fits = most(room(sp));
        if sp <= fits {
            break;
        }
        sp = fits;
    }
    let (up, down) = room(sp);
    let free = (block - label - tab_h - sp * (4.0 + up + down)).max(0.0);
    let staff = label + free * 0.45 + sp * (4.0 + up);
    (sp, staff, look.tab.then_some((staff + down * sp + free * 0.3 + gap * 0.6, gap)))
}

/// Draw the start of a piece between two heights, with nothing around it. For drills.
pub fn draw_music(c: &mut Canvas, p: &Piece, t: &'static Theme, (top, bottom): (f32, f32), px: f32, look: Look) {
    let look = Look { lines: look.lines.max(1), ..look };
    let block = (bottom - top) / look.lines as f32;
    let line_h = (px * 1.43).round();
    let (sp, staff, tab) = size(p, look, block, line_h);
    let hidden = vec![false; p.bars.len()];
    let f = Frame { p, t, px, line_h, hidden, missed: &[], running: false, playhead: false, sp, staff, tab, signs: p.accidentals(), tempo: None };
    let lines = layout(p, sp, look.line_bars);
    for (i, line) in lines.iter().take(look.lines).enumerate() {
        draw_line(&f, c, line, top + i as f32 * block, i + 1 == lines.len(), None);
    }
}

pub fn draw(e: &mut Trainer, c: &mut Canvas) {
    let m = Metrics::new(e);
    if let Some(d) = &e.drill {
        d.draw(c, e.theme(), m.px, m.learn_y);
        return draw_learn(e, c, &m);
    }
    let shown = if e.tab { 1 } else { e.prefs.lines as usize };
    let look = Look { lines: shown, line_bars: e.prefs.line_bars as usize, tab: e.tab, zoom: e.prefs.notation_zoom };
    let block = (m.score_y - m.header_h - 6.0) / shown as f32;
    let known = e.sized.as_ref().filter(|s| (s.look, s.block, s.line_h) == (look, block, m.line_h) && s.piece == e.piece);
    let (sp, staff, tab) = match known {
        Some(s) => s.sizes,
        None => {
            let sizes = size(&e.piece, look, block, m.line_h);
            e.sized = Some(Fitted { piece: e.piece.clone(), look, block, line_h: m.line_h, sizes });
            sizes
        }
    };

    let lines = layout(&e.piece, sp, e.prefs.line_bars as usize);
    let here = e.here();
    let bar = e.piece.bar_at(here as u32);
    let now = lines.iter().rposition(|l| l.first <= bar).unwrap_or(0);
    // the line being read is on top, with the next one below it; the last two stay together
    let mut target = now.min(lines.len().saturating_sub(shown)) as f32;
    if let Some((back, close)) = e.next_jump().map(|(from, to, close)| (lines.iter().rposition(|l| l.first <= to).filter(|_| from < lines[now].first + lines[now].bars.len() - 1), close)) {
        // before the music jumps back, the place where it goes on has to be in sight
        match back {
            Some(line) if line < now && (now - line < shown || close) => target = line as f32,
            _ => {}
        }
    }
    let dt = e.last_draw.map_or(0.0, |t| t.elapsed().as_secs_f32()).min(0.1);
    e.last_draw = Some(Instant::now());
    if e.scroll == f32::MAX {
        e.scroll = target;
    } else if e.scrolling || e.run.is_some() {
        let way = target - e.scroll;
        e.scroll = if way.abs() > 1.5 || way.abs() <= dt / GLIDE { target } else { e.scroll + way.signum() * dt / GLIDE };
        e.scrolling = e.scroll != target;
    } else if e.scroll != target {
        // starts to glide with the next picture
        e.scrolling = true;
    }

    let e = &*e;
    let f = Frame {
        p: &e.piece,
        t: e.theme(),
        px: m.px,
        line_h: m.line_h,
        hidden: (0..e.piece.bars.len()).map(|b| e.hidden(b)).collect(),
        missed: &e.missed,
        running: e.run.is_some(),
        playhead: e.prefs.playhead,
        sp,
        staff,
        tab,
        signs: e.piece.accidentals(),
        tempo: Some(e.tempo),
    };
    c.clear(f.t.bg);
    let first = e.scroll.floor() as usize;
    for (i, line) in lines.iter().enumerate().skip(first).take(shown + 1) {
        let y = m.header_h + 6.0 + (i as f32 - e.scroll) * block;
        if y < m.score_y {
            draw_line(&f, c, line, y, lines.get(i + 1).is_none(), (i == now).then_some(here));
        }
    }
    draw_header(e, c, &m, bar);
    draw_status(e, c, &m, bar);
    if e.menu.is_some() {
        draw_menu(e, c, &m);
    }
    if e.stats.is_some() {
        draw_stats(e, c, &m);
    }
    if e.today.row.is_some() {
        crate::today::draw(e, c, &m);
    }
    if e.rating.is_some() {
        draw_rating(e, c, &m);
    }
    draw_learn(e, c, &m);
}

/// Key signature with its first sign at `x`; naturals if `cancel`.
fn draw_key(f: &Frame, c: &mut Canvas, key: i8, cancel: bool, x: f32, bottom: f32) {
    const SHARPS: [i32; 7] = [10, 7, 11, 8, 5, 9, 6];
    const FLATS: [i32; 7] = [6, 9, 5, 8, 4, 7, 3];
    let steps = if key >= 0 { SHARPS } else { FLATS };
    let sign = if cancel { SIGNS[1] } else if key >= 0 { SIGNS[2] } else { SIGNS[0] };
    for (i, s) in steps.iter().take(key.unsigned_abs() as usize).enumerate() {
        let y = bottom - (s - BOTTOM) as f32 * f.sp / 2.0;
        c.glyph(music(), 4.0 * f.sp, x + i as f32 * KEY_STEP * f.sp, y, f.t.ink, sign);
    }
}

fn draw_number(c: &mut Canvas, sp: f32, x: f32, y: f32, width: f32, n: u32, col: Rgb) {
    let digits: Vec<char> = n.to_string().chars().filter_map(|d| char::from_u32(0xE080 + d.to_digit(10)?)).collect();
    let w: f32 = digits.iter().map(|&d| music().glyph_box(d, 4.0 * sp).2).sum();
    let mut x = x + (width * sp - w) / 2.0;
    for d in digits {
        c.glyph(music(), 4.0 * sp, x, y, col, d);
        x += music().glyph_box(d, 4.0 * sp).2 + 1.0;
    }
}

fn draw_line(f: &Frame, c: &mut Canvas, line: &Line, top: f32, last: bool, here: Option<f64>) {
    let (t, sp, p) = (f.t, f.sp, f.p);
    let bottom = top + f.staff;
    let staff_top = bottom - 4.0 * sp;
    let right = *line.bars.last().unwrap();
    let count = line.bars.len() - 1;
    // barlines: the whole staff, or around the one line of a rhythm
    let (bar_y, bar_h) = if p.rhythm { (staff_top + sp, 2.0 * sp) } else { (staff_top, 4.0 * sp) };
    let low = f.tab.map_or(bottom + 2.2 * sp, |(y, gap)| top + y + 5.5 * gap);

    // the bar to read
    if let Some(tick) = here {
        let i = p.bar_at(tick as u32) - line.first;
        let x = if i == 0 { line.points[0].1 - 0.95 * sp } else { line.bars[i] };
        let col = t.bg.mix(t.voices[2], if f.running { 0.13 } else { 0.2 });
        c.rect(x, staff_top - 2.2 * sp, line.bars[i + 1] - x, low - staff_top + 2.2 * sp, col);
    }

    for i in 0..5 {
        if p.rhythm && i != 2 {
            continue;
        }
        let y = bottom - i as f32 * sp;
        c.line(X0, y, right, y, (0.13 * sp).max(1.5), t.line);
    }
    let first = p.bars[line.first];
    if p.rhythm {
        c.glyph(music(), 4.0 * sp, X0 + 1.2 * sp, bottom - 2.0 * sp, t.ink, NEUTRAL_CLEF);
    } else {
        c.glyph(music(), 4.0 * sp, X0 + 0.4 * sp, bottom - sp, t.ink, G_CLEF_8VB);
    }
    draw_key(f, c, first.key, false, X0 + 3.4 * sp, bottom);
    if line.first == 0 {
        let x = X0 + (4.1 + first.key.unsigned_abs() as f32 * KEY_STEP) * sp;
        draw_number(c, sp, x, bottom - 3.0 * sp, time_w(p.meter), p.meter.beats, t.ink);
        draw_number(c, sp, x, bottom - sp, time_w(p.meter), p.meter.unit, t.ink);
    }
    if let Some((ty, gap)) = f.tab {
        for s in 0..6 {
            let y = top + ty + s as f32 * gap;
            c.line(X0, y, right, y, 1.5, t.line);
        }
    }

    let small = f.px * 0.85;
    let label_y = top + f.line_h * 0.05;
    let mut label_end = X0 + c.draw_text(ui(), small, X0, label_y, t.dim, &p.number(line.first).to_string());
    for i in 0..count {
        let b = line.first + i;
        let x = line.bars[i];
        let prev = b.checked_sub(1).map(|j| p.bars[j]);
        let new_key = prev.filter(|q| (q.key, q.minor) != (p.bars[b].key, p.bars[b].minor));
        let bar = |c: &mut Canvas, x: f32, w: f32| {
            c.rect(x - w / 2.0, bar_y, w, bar_h, t.ink);
            if let Some((ty, gap)) = f.tab {
                c.rect(x - w / 2.0, top + ty, w, 5.0 * gap, t.ink);
            }
        };
        if i == 0 || !p.marks.sections.iter().any(|s| s.end == b || (s.start == b && new_key.is_none())) {
            bar(c, x, 2.0);
        }
        if let (Some(q), true) = (new_key, i > 0) {
            if !p.marks.sections.iter().any(|s| s.end == b) {
                bar(c, x - 6.0, 2.0);
            }
            let to = p.bars[b].key;
            if q.key != to {
                draw_key(f, c, if to == 0 { q.key } else { to }, to == 0, x + 0.6 * sp, bottom);
            }
        }
        // position and new key, above the bar where they begin
        let mut words: Vec<(String, Rgb)> = Vec::new();
        if b == 0 && p.marks.words {
            let tempo = f.tempo.map(tempo_word);
            let all: Vec<&str> = tempo.into_iter().chain(p.marks.character).collect();
            words.extend((!all.is_empty()).then(|| (all.join(" "), t.ink)));
        }
        if p.marks.rit == Some(p.bars[b].start) {
            words.push(("rit.".into(), t.ink));
        }
        // you can also come here from the end of the repeat; a pickup has named the position already
        let named = b == 1 && p.pickup && p.bars[0].position == p.bars[1].position;
        let from = p.marks.sections.iter().find(|s| s.start == b && !named).map(|s| p.bars[s.end - 1]);
        if !p.rhythm && (b == 0 || prev.into_iter().chain(from).any(|q| q.position != p.bars[b].position)) {
            // where words crowd each other, the number is enough
            let next_moves = b + 1 < p.bars.len() && p.bars[b + 1].position != p.bars[b].position;
            let crowded = if i == 0 { !words.is_empty() && next_moves } else { label_end + small * 0.7 > x };
            words.push((if crowded { position_name(p.bars[b].position).into() } else { place_name(p.bars[b].position) }, t.accent));
        }
        if new_key.is_some() {
            words.push((key_at(p, b), t.voices[2]));
        }
        for (w, col) in words {
            let at = (if i == 0 { line.points[0].1 } else { x }).max(label_end + small * 0.7);
            label_end = at + text(c, at, label_y, small, col, &w);
        }
        let word = if p.marks.fine == Some(b) { "Fine" } else if p.marks.fine.is_some() && b + 1 == p.bars.len() { "D.C. al Fine" } else { "" };
        if !word.is_empty() {
            let at = (line.bars[i + 1] - ui_bold().measure(small, word)).max(label_end + small * 0.7);
            label_end = at + c.draw_text(ui_bold(), small, at, label_y, t.ink, word);
        }
        if f.missed.get(b) == Some(&true) {
            // a missed bar: a red bracket above the staff
            let (x0, x1) = (if i == 0 { line.points[0].1 - 0.95 * sp } else { x } + 0.3 * sp, line.bars[i + 1] - 0.3 * sp);
            let (y, w) = (staff_top - 2.2 * sp, (0.22 * sp).max(4.0));
            c.rect(x0, y, x1 - x0, w, t.voices[0]);
            c.rect(x0, y, w, 0.9 * sp, t.voices[0]);
            c.rect(x1 - w, y, w, 0.9 * sp, t.voices[0]);
        }
        if f.hidden[b] {
            continue;
        }
        draw_bar(f, c, line, b, bottom, false);
        if !p.bass.is_empty() {
            draw_bar(f, c, line, b, bottom, true);
        }
        if let Some((ty, gap)) = f.tab {
            draw_tab(f, c, line, b, top + ty, gap, here.is_some_and(|h| p.bar_at(h as u32) == b));
        }
    }
    marks::draw(f, c, line, &marks::place(p, sp, line, &f.signs, bottom));
    for &(_, x) in &line.starts {
        draw_repeat(f, c, x + 0.25 * sp, bottom, top, 1.0);
    }
    for s in &p.marks.sections {
        if let Some(i) = s.end.checked_sub(line.first).filter(|i| (1..=count).contains(i)) {
            let shift = if i == count { 0.25 * sp } else { 0.0 };
            draw_repeat(f, c, line.bars[i] - shift, bottom, top, -1.0);
        }
    }
    let end = |c: &mut Canvas, x: f32, w: f32| {
        c.rect(x, bar_y, w, bar_h, t.ink);
        if let Some((ty, gap)) = f.tab {
            c.rect(x, top + ty, w, 5.0 * gap, t.ink);
        }
    };
    if p.marks.sections.iter().any(|s| s.end == line.first + count) {
        // the repeat sign is there
    } else if last {
        end(c, right - 5.0, 5.0);
        end(c, right - 11.0, 2.0);
    } else {
        end(c, right - 2.0, 2.0);
    }

    if let (Some(tick), true, true) = (here, f.running, f.playhead) {
        c.rect(line.x(tick) - 1.5, staff_top - 2.2 * sp, 3.0, low - staff_top + 2.2 * sp, t.accent);
    }
}

fn flags(ticks: u32) -> usize {
    match ticks {
        3 => 2,
        4 | 6 | 9 => 1,
        _ => 0,
    }
}

/// Notes, rests, beams and ties of one bar, for the melody or the bass.
fn draw_bar(f: &Frame, c: &mut Canvas, line: &Line, b: usize, bottom: f32, bass: bool) {
    let p = f.p;
    let (sp, t) = (f.sp, f.t);
    let (voice, notes, signs) = if bass { (&p.bass, p.bass_in_bar(b), &f.signs.1) } else { (&p.notes, p.in_bar(b), &f.signs.0) };
    let offset = voice.partition_point(|n| n.start < p.bars[b].start);
    let x = |i: usize| line.x(notes[i].start as f64);
    let y = |step: i32| bottom - (written(step) - BOTTOM) as f32 * sp / 2.0;
    for (i, n) in notes.iter().enumerate().filter(|(i, n)| n.pitches.is_empty() && !(p.pickup && b == 0 && *i == 0)) {
        let ticks = if n.ticks == p.meter.ticks() { 48 } else { n.ticks };
        draw_rest(c, sp, ticks, x(i), marks::rest_y(p, sp, bottom, n, bass) + 2.0 * sp, t.ink);
    }
    for g in marks::groups(p, sp, line, b, bottom, bass) {
        let (i, j) = (g.from, g.to);
        let (n, group) = (&notes[i], &notes[i..j]);
        let stem_up = g.up;
        let above = marks::tie_above(p, &g, bass);
        let half = HEAD_W * sp / 2.0;
        let stem_x = |k: usize| x(i + k) + if stem_up { half - STEM_T * sp / 2.0 } else { STEM_T * sp / 2.0 - half };
        // where stems start
        let base = |n: &Note| y(if stem_up { n.pitches.last().unwrap().step } else { n.pitches[0].step });
        let dir = if stem_up { -1.0 } else { 1.0 };

        for (k, n) in group.iter().enumerate() {
            // the sign of the bass stands left of the one of the melody
            let upper = if bass { p.notes.binary_search_by_key(&n.start, |n| n.start).ok() } else { None };
            let beside = upper.is_some_and(|m| f.signs.0[m].iter().any(Option::is_some) && signs_meet(&p.notes[m], n));
            draw_heads(f, c, n, &signs[offset + i + k], (x(i + k), if beside { 1.05 * sp } else { 0.0 }), &y, stem_up);
            if n.tied {
                draw_tie(f, c, line, voice[offset + i + k - 1].start, n, &y, above);
            }
        }
        // a note held into the next line: half a tie to the edge
        let end = notes[j - 1].start + notes[j - 1].ticks;
        if line.points.last().unwrap().0 == end && voice.get(offset + j).is_some_and(|n| n.tied) {
            let edge = *line.bars.last().unwrap();
            for q in &notes[j - 1].pitches {
                let from = x(j - 1) + half;
                arc(c, sp, from, edge.max(from + 1.1 * sp), y(q.step), above, t.ink);
            }
        }

        if group.len() == 1 {
            if n.ticks < 48 {
                let tip = g.y0;
                c.line(stem_x(0), base(n) + dir * 0.17 * sp, stem_x(0), tip, (STEM_T * sp).max(2.0), t.ink);
                let flag = match (flags(n.ticks), stem_up) {
                    (1, true) => Some('\u{E240}'),
                    (1, false) => Some('\u{E241}'),
                    (2, true) => Some('\u{E242}'),
                    (2, false) => Some('\u{E243}'),
                    _ => None,
                };
                if let Some(g) = flag {
                    c.glyph(music(), 4.0 * sp, stem_x(0) - STEM_T * sp / 2.0, tip, t.ink, g);
                }
            }
        } else {
            draw_beam(c, sp, group, &stem_x, &base, dir, (g.y0, g.slope), t.ink);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_beam(
    c: &mut Canvas,
    sp: f32,
    group: &[Note],
    stem_x: &dyn Fn(usize) -> f32,
    base: &dyn Fn(&Note) -> f32,
    dir: f32,
    (y0, slope): (f32, f32),
    col: Rgb,
) {
    let last = group.len() - 1;
    let (x0, x1) = (stem_x(0), stem_x(last));
    let at = |x: f32| y0 + slope * (x - x0);
    let thick = BEAM_T * sp;
    let stem = (STEM_T * sp).max(2.0);
    for (k, n) in group.iter().enumerate() {
        let x = stem_x(k);
        c.line(x, base(n) + dir * 0.17 * sp, x, at(x), stem, col);
    }
    let mut beam = |a: f32, b: f32, level: usize| {
        let d = -dir * (thick / 2.0 + level as f32 * 0.75 * sp);
        c.line(a - stem / 2.0, at(a) + d, b + stem / 2.0, at(b) + d, thick, col);
    };
    beam(x0, x1, 0);
    let two = |k: usize| flags(group[k].ticks) == 2;
    for k in 0..=last {
        if !two(k) {
            continue;
        }
        if k < last && two(k + 1) {
            beam(stem_x(k), stem_x(k + 1), 1);
        } else if k == 0 {
            beam(stem_x(0), stem_x(0) + 1.1 * sp, 1);
        } else if !two(k - 1) {
            beam(stem_x(k) - 1.1 * sp, stem_x(k), 1);
        }
    }
    if group.iter().all(|n| n.triplet) {
        let mid = (x0 + x1) / 2.0;
        let (bx, by, bw, bh) = music().glyph_box(TUPLET_3, 4.0 * sp);
        let y = at(mid) + dir * 0.5 * sp + if dir < 0.0 { -(by + bh) } else { -by };
        c.glyph(music(), 4.0 * sp, mid - bw / 2.0 - bx, y, col, TUPLET_3);
    }
}

fn draw_heads(f: &Frame, c: &mut Canvas, n: &Note, signs: &[Option<i8>], (x, beside): (f32, f32), y: &dyn Fn(i32) -> f32, stem_up: bool) {
    let (sp, col) = (f.sp, f.t.ink);
    let (head, w) = match n.ticks {
        48 => (HEAD_WHOLE, WHOLE_W * sp),
        24 | 36 => (HEAD_HALF, HEAD_W * sp),
        _ => (HEAD_BLACK, HEAD_W * sp),
    };
    let left = x - w / 2.0;
    let bottom = y(BOTTOM - 7);
    let mut sign_x = left;
    let mut sign_y = f32::MIN;
    for (p, sign) in n.pitches.iter().zip(signs) {
        let step = written(p.step);
        let low = (step..BOTTOM - 1).filter(|s| (s - BOTTOM) % 2 == 0);
        let high = (BOTTOM + 10..=step).filter(|s| (s - BOTTOM) % 2 == 0);
        for s in low.chain(high) {
            let ly = bottom - (s - BOTTOM) as f32 * sp / 2.0;
            c.line(left - 0.35 * sp, ly, left + w + 0.35 * sp, ly, (0.16 * sp).max(1.5), col);
        }
        c.glyph(music(), 4.0 * sp, left, y(p.step), col, head);
        if matches!(n.ticks, 9 | 18 | 36) {
            let on_line = (step - BOTTOM).rem_euclid(2) == 0;
            let dy = if on_line { -sp / 2.0 } else { 0.0 };
            // clear of a flag
            let dx = if stem_up && n.ticks == 9 && n.pitches.len() == 1 { 0.45 } else { 0.35 };
            c.glyph(music(), 4.0 * sp, left + w + dx * sp, y(p.step) + dy, col, DOT);
        }
        if let Some(a) = sign {
            let g = SIGNS[(a + 1) as usize];
            let gw = music().glyph_box(g, 4.0 * sp).2;
            // signs that are close together stand side by side
            sign_x = if y(p.step) - sign_y < 2.8 * sp { sign_x - gw - 0.15 * sp } else { left - gw - 0.25 * sp - beside };
            sign_y = y(p.step);
            c.glyph(music(), 4.0 * sp, sign_x, sign_y, col, g);
        }
    }
}

fn arc(c: &mut Canvas, sp: f32, x0: f32, x1: f32, y: f32, above: bool, col: Rgb) {
    let d = if above { -1.0 } else { 1.0 };
    let y = y + d * 0.6 * sp;
    let bend = (0.9 + (x1 - x0) / sp * 0.05).min(1.8) * sp;
    c.curve(x0, y, (x0 + x1) / 2.0, y + d * bend, x1, y, (0.17 * sp).max(2.0), col);
}

/// Tie from the note at tick `from` to `n`.
fn draw_tie(f: &Frame, c: &mut Canvas, line: &Line, from: u32, n: &Note, y: &dyn Fn(i32) -> f32, above: bool) {
    let half = HEAD_W * f.sp / 2.0;
    let x1 = line.x(n.start as f64) - half;
    // from the note, or from the line's start if that note is on the line before
    let x0 = if from >= line.points[0].0 { line.x(from as f64) + half } else { x1 - 1.0 * f.sp };
    for p in &n.pitches {
        arc(c, f.sp, x0, x1, y(p.step), above, f.t.ink);
    }
}

fn draw_rest(c: &mut Canvas, sp: f32, ticks: u32, x: f32, bottom: f32, col: Rgb) {
    let mid = bottom - 2.0 * sp;
    let (g, y) = match ticks {
        48 => ('\u{E4E3}', mid - sp),
        24 | 36 => ('\u{E4E4}', mid),
        12 | 18 => ('\u{E4E5}', mid),
        6 | 9 => ('\u{E4E6}', mid),
        _ => ('\u{E4E7}', mid),
    };
    let (bx, _, bw, _) = music().glyph_box(g, 4.0 * sp);
    c.glyph(music(), 4.0 * sp, x - bw / 2.0 - bx, y, col, g);
    if matches!(ticks, 9 | 18 | 36) {
        c.glyph(music(), 4.0 * sp, x + bw / 2.0 + 0.3 * sp, mid - 0.5 * sp, col, DOT);
    }
}

/// A repeat sign on a barline at `x`; `dir` is 1 where the repeat starts and -1 where it ends.
fn draw_repeat(f: &Frame, c: &mut Canvas, x: f32, bottom: f32, top: f32, dir: f32) {
    let (sp, col) = (f.sp, f.t.ink);
    let mut on = |y: f32, h: f32, step: f32| {
        c.rect(x - 0.25 * sp, y, 0.5 * sp, h, col);
        let thin = (0.16 * sp).max(2.0);
        c.rect(x + dir * 0.62 * sp - thin / 2.0, y, thin, h, col);
        for d in [-1.0, 1.0] {
            c.circle(x + dir * 1.12 * sp, y + h / 2.0 + d * step / 2.0, 0.22 * sp, col);
        }
    };
    on(bottom - 4.0 * sp, 4.0 * sp, sp);
    if let Some((ty, gap)) = f.tab {
        on(top + ty, 5.0 * gap, 2.0 * gap);
    }
}

fn draw_tab(f: &Frame, c: &mut Canvas, line: &Line, b: usize, top: f32, gap: f32, current: bool) {
    let t = f.t;
    let px = gap * 1.05;
    let run = if f.running { 0.13 } else { 0.2 };
    let behind = if current { t.bg.mix(t.voices[2], run) } else { t.bg };
    let p = f.p;
    for n in p.in_bar(b).iter().chain(p.bass_in_bar(b)).filter(|n| !n.tied) {
        for p in &n.pitches {
            let s = p.fret.to_string();
            let w = ui_bold().measure(px, &s);
            let (x, y) = (line.x(n.start as f64) - w / 2.0, top + (5 - p.string) as f32 * gap);
            c.rect(x - 2.0, y - gap * 0.4, w + 4.0, gap * 0.8, behind);
            c.draw_text(ui_bold(), px, x, y + px * 0.36 - ui_bold().ascent(px), t.voices[1], &s);
        }
    }
}

/// Text pieces with dots between them, as many as fit.
fn items(c: &mut Canvas, m: &Metrics, y: f32, sep: Rgb, list: &[(String, Rgb, bool)]) {
    let mut x = X0;
    for (i, (s, col, bold)) in list.iter().enumerate() {
        let dot = "  \u{00B7}  ";
        let w = if *bold { ui_bold().measure(m.px, s) } else { text_w(c, m.px, s) };
        let lead = if i > 0 { ui().measure(m.px, dot) } else { 0.0 };
        if x + lead + w > X1 {
            break;
        }
        if i > 0 {
            x += c.draw_text(ui(), m.px, x, y, sep, dot);
        }
        x += if *bold { c.draw_text(ui_bold(), m.px, x, y, *col, s) } else { text(c, x, y, m.px, *col, s) };
    }
}

pub(crate) fn draw_header(e: &Trainer, c: &mut Canvas, m: &Metrics, bar: usize) {
    let t = e.theme();
    c.rect(0.0, 0.0, W, m.header_h, t.panel);
    let dotted = if e.piece.meter.compound() { "." } else { "" };
    let mut place = place_name(e.piece.bars[bar].position);
    if e.lesson.is_none() && e.task.is_none() && e.cold.is_none() && e.prefs.request.position.is_some() {
        place += " (locked)";
    }
    let mut list = match e.lesson {
        _ if crate::today::title(e).is_some() => vec![(crate::today::title(e).unwrap_or_default(), t.ink, true)],
        Some(at) => vec![(format!("{} {}", UNITS[at.unit].id, at.step().name()), t.ink, true)],
        None => vec![(format!("Level {}", e.level as u32), t.ink, true)],
    };
    if !e.piece.rhythm {
        list.push((key_at(&e.piece, bar), t.ink, false));
    }
    list.push((e.piece.meter.name(), t.dim, false));
    list.push((format!("\u{2669}{dotted} = {}", e.tempo), t.dim, false));
    list.push((if e.piece.rhythm { "one open string".into() } else { place }, t.dim, false));
    if e.piece.marks.style != Style::Plain {
        list.push((e.piece.marks.style.name().into(), t.dim, false));
    }
    items(c, m, ((m.header_h - m.px * 1.2) / 2.0).round(), t.line, &list);
}

fn draw_status(e: &Trainer, c: &mut Canvas, m: &Metrics, bar: usize) {
    let t = e.theme();
    c.rect(0.0, m.status_y, W, H - m.status_y, t.panel);
    let y = m.status_y + 10.0;
    let hint = |s: &str| (s.to_string(), t.dim, false);
    let place = (match e.piece.number(bar) {
        0 => "Upbeat".to_string(),
        n => format!("Bar {n} of {}", e.piece.number(e.piece.bars.len() - 1)),
    }, t.ink, true);
    let list = match (&e.run, e.count_in()) {
        (None, _) if e.marking && e.message.is_empty() => {
            let missed = e.missed.iter().filter(|&&x| x).count();
            let mut l = vec![("Which bars went wrong?".to_string(), t.accent, true)];
            l.push(hint(if e.missed[bar] { "A unmark" } else { "A mark" }));
            l.push(hint("X hear it"));
            l.push(match missed {
                0 => hint("Start: none"),
                n => (format!("Start: done, {n}"), t.ink, false),
            });
            l
        }
        _ if e.scanning().is_some() => {
            // what to look for in the seconds before you play
            let p = &e.piece;
            let mut l = vec![("Look it over".to_string(), t.ink, true), (e.scanning().unwrap_or(0).to_string(), t.accent, true)];
            l.push(hint(&format!("hardest: bar {}", p.number(p.hardest()))));
            if p.modulates() {
                l.push(hint("key changes"));
            } else if p.bars.iter().any(|b| b.position != p.bars[0].position) {
                l.push(hint("position shifts"));
            }
            if p.played() > p.total() {
                l.push(hint("has repeats"));
            }
            l.push(hint("Start begins"));
            if e.cold.is_none() {
                l.push(hint("X new music"));
            }
            l
        }
        (_, Some(n)) => vec![("Get ready".to_string(), t.ink, true), (n.to_string(), t.accent, true)],
        (Some(r), _) => {
            let mut l = vec![(if r.mode == Mode::Read { "Read" } else { "Listen" }.to_string(), t.accent, true), place];
            if e.repeating() {
                l.push(("2nd time".to_string(), t.accent, false));
            }
            l.push(hint(if e.marking { "any button stops" } else { "Start stops" }));
            if e.cold.is_none() && !e.marking {
                l.push(hint("X new music"));
            }
            l
        }
        _ if !e.message.is_empty() => vec![(e.message.clone(), t.accent, false)],
        _ => {
            let mut l = vec![place];
            if e.cold.is_some() {
                l.extend([hint("one try, no listening"), hint("Start begin"), hint("B leave")]);
                return items(c, m, y, t.line, &l);
            }
            if let Some(tag) = e.aimed {
                l.push((coach::more(tag), t.voices[3], false));
            }
            l.extend([hint("Start read"), hint("A listen"), hint("X new music")]);
            l.push(hint(if e.tries > 0 { "Select rate" } else { "Select today" }));
            l.push(hint("FN1 menu"));
            l
        }
    };
    items(c, m, y, t.line, &list);
}

pub fn button_name(b: Button) -> &'static str {
    match b {
        Button::Up => "Up",
        Button::Down => "Down",
        Button::Left => "Left",
        Button::Right => "Right",
        Button::Select => "Select",
        Button::Start => "Start",
        Button::Menu => "Menu",
        _ => b.name(),
    }
}

fn draw_learn(e: &Trainer, c: &mut Canvas, m: &Metrics) {
    let (t, Some(y0)) = (e.theme(), m.learn_y) else { return };
    c.rect(0.0, y0, W, m.line_h + 16.0, t.accent);
    let y = y0 + 10.0;
    let (name, said) = match &e.callout {
        Some((b, s)) => (button_name(*b), s.as_str()),
        None => ("Learn mode", "press any button to see what it does"),
    };
    let nw = ui_bold().measure(m.px, name);
    c.rect(16.0, y - 4.0, nw + 24.0, m.line_h + 4.0, t.bg);
    c.draw_text(ui_bold(), m.px, 28.0, y, t.ink, name);
    text(c, nw + 56.0, y, m.px, t.bg, said);
}

/// Frame and title of a dialog; returns the y range for its content.
pub(crate) fn dialog(c: &mut Canvas, t: &Theme, m: &Metrics, area: (f32, f32, f32, f32), title: &str, hint: &str) -> (f32, f32) {
    let (x, y, w, h) = area;
    c.rect(x - 3.0, y - 3.0, w + 6.0, h + 6.0, t.line);
    c.rect(x, y, w, h, t.panel);
    c.draw_text(ui_bold(), m.px, x + 28.0, y + 16.0, t.ink, title);
    c.draw_text_aligned(ui(), m.px, x + w - 28.0, y + 16.0, Align::Right, t.dim, hint);
    (y + 16.0 + m.line_h + 12.0, y + h - 12.0)
}

fn select_bar(c: &mut Canvas, t: &Theme, m: &Metrics, x: f32, w: f32, y: f32) {
    c.rect(x + 16.0, y - 4.0, w - 32.0, m.line_h, t.panel.mix(t.voices[2], 0.3));
}

/// Which rows of a list to show: `n` rows, `fit` on screen, around `sel`.
fn window(n: usize, fit: usize, sel: usize) -> std::ops::Range<usize> {
    let fit = fit.clamp(1, n);
    let first = sel.saturating_sub(fit / 2).min(n - fit);
    first..first + fit
}

fn scroll_marks(c: &mut Canvas, t: &Theme, right: f32, top: f32, bottom: f32, up: bool, down: bool) {
    for i in 0..9 {
        let half = i as f32;
        if up {
            c.rect(right - 18.0 - half, top + half, 2.0 * half + 1.0, 1.0, t.accent);
        }
        if down {
            c.rect(right - 18.0 - half, bottom - half, 2.0 * half + 1.0, 1.0, t.accent);
        }
    }
}

fn draw_menu(e: &Trainer, c: &mut Canvas, m: &Metrics) {
    let Some(menu) = e.menu else { return };
    let t = e.theme();
    if let Some(scroll) = menu.controls {
        return draw_controls(e, c, m, scroll);
    }
    let (x, _, w, _) = m.dialog();
    let hint = if menu.page == Page::Home { "A open  B close" } else { "B back  FN1 close" };
    let (top, bottom) = dialog(c, t, m, m.dialog(), menu.page.name(), hint);
    let foot = bottom - m.line_h;
    c.line(x + 28.0, foot - 8.0, x + w - 28.0, foot - 8.0, 2.0, t.line);
    let (line, col) = if e.message.is_empty() { (menu.row().hint(), t.dim) } else { (e.message.as_str(), t.accent) };
    let px = fit(c, m.px, w - 56.0, line);
    text(c, x + 28.0, foot, px, col, line);

    let rows = menu.page.rows();
    let row_h = m.line_h + 8.0;
    let end = foot - 14.0;
    let shown = window(rows.len(), ((end - top) / row_h) as usize, menu.row);
    let label_w = rows.iter().map(|r| ui().measure(m.px, r.label())).fold(0.0, f32::max);
    let vx = x + 44.0 + label_w + m.px * 1.2;
    for i in shown.clone() {
        let (row, y) = (rows[i], top + (i - shown.start) as f32 * row_h);
        let here = i == menu.row;
        if here {
            select_bar(c, t, m, x, w, y);
        }
        c.draw_text(ui(), m.px, x + 44.0, y, if here { t.ink } else { t.dim }, row.label());
        let value = e.value(row);
        if row.opens() {
            let px = fit(c, m.px, x + w - 32.0 - m.px * 0.8 - (vx + m.px), &value);
            text(c, vx + m.px, y, px, if here { t.ink } else { t.dim }, &value);
            c.draw_text_aligned(ui_bold(), m.px, x + w - 32.0, y, Align::Right, t.accent, "\u{203A}");
        } else {
            let vw = text(c, vx + m.px, y, m.px, t.ink, &value);
            if here && !matches!(row, Row::Version | Row::Exit) {
                c.draw_text(ui_bold(), m.px, vx, y, t.accent, "\u{2039}");
                c.draw_text(ui_bold(), m.px, vx + m.px * 1.5 + vw, y, t.accent, "\u{203A}");
            }
        }
    }
    scroll_marks(c, t, x + w, top, end, shown.start > 0, shown.end < rows.len());
}

/// Text size that fits `s` into `width`, at most `px`.
pub(crate) fn fit(c: &mut Canvas, px: f32, width: f32, s: &str) -> f32 {
    let w = text_w(c, px, s);
    if w > width { px * width / w } else { px }
}

const CONTROLS: [(&str, &str, &str); 14] = [
    ("Start", "read along / stop", "Enter"),
    ("A", "listen / stop", "L"),
    ("X", "new music, also while you look it over", "I"),
    ("Y", "show / hide the tab", "J"),
    ("Select", "today's practice / say how it was", "Shift"),
    ("B", "back to the first bar", "K"),
    ("Left / Right", "previous / next bar", "arrows"),
    ("Up / Down", "previous / next line", "arrows"),
    ("L1 / R1", "course step, or lock a position", "Q / E"),
    ("L2 / R2", "slower / faster", "1 / 3"),
    ("FN1 / Menu+X", "menu", "Tab"),
    ("FN2 / Menu+Y", "progress", "O"),
    ("Menu", "save and quit", "Esc"),
    ("", "true size window (desktop)", "T"),
];

fn draw_controls(e: &Trainer, c: &mut Canvas, m: &Metrics, scroll: usize) {
    let t = e.theme();
    let (x, _, w, _) = m.dialog();
    let (top, bottom) = dialog(c, t, m, m.dialog(), "All buttons", "Up/Down scroll  B close");
    let rows: Vec<_> = CONTROLS.iter().filter(|r| e.desktop_keys || r.2 != "T").collect();
    let fit = (((bottom - top) / m.line_h) as usize).min(rows.len());
    let first = scroll.min(rows.len() - fit);
    let name_w = rows.iter().map(|r| ui_bold().measure(m.px, r.0)).fold(0.0, f32::max);
    for (k, r) in rows.iter().skip(first).take(fit).enumerate() {
        let y = top + k as f32 * m.line_h;
        c.draw_text(ui_bold(), m.px, x + 28.0, y, t.ink, r.0);
        c.draw_text(ui(), m.px, x + 28.0 + name_w + m.px, y, t.ink, r.1);
        if e.desktop_keys {
            c.draw_text_aligned(ui(), m.px, x + w - 28.0, y, Align::Right, t.dim, r.2);
        }
    }
    scroll_marks(c, t, x + w, top, bottom, first > 0, first + fit < rows.len());
}

fn draw_rating(e: &Trainer, c: &mut Canvas, m: &Metrics) {
    let Some(sel) = e.rating else { return };
    let t = e.theme();
    let row_h = m.line_h + 8.0;
    let h = 16.0 + m.line_h + 12.0 + RATINGS.len() as f32 * row_h + m.line_h + 30.0;
    let (w, bottom) = ((m.px * 25.0).min(944.0), m.learn_y.unwrap_or(H) - 8.0);
    let area = ((W - w) / 2.0, ((bottom - h) / 2.0).max(8.0), w, h);
    let (top, end) = dialog(c, t, m, area, "How was it?", "A choose");
    for (i, name) in RATINGS.iter().enumerate() {
        let y = top + i as f32 * row_h;
        if i == sel {
            select_bar(c, t, m, area.0, w, y);
        }
        c.draw_text(ui(), m.px, area.0 + 44.0, y, if i == sel { t.ink } else { t.dim }, name);
        if let (Some(at), Some(to)) = (e.lesson, e.next_place_after(i as u8 + 1)) {
            let what = if to == at {
                "once more".to_string()
            } else if to.unit != at.unit {
                format!("go to unit {}", UNITS[to.unit].id)
            } else {
                format!("go to {}", to.step().name().to_lowercase())
            };
            c.draw_text_aligned(ui(), m.px, area.0 + w - 44.0, y, Align::Right, if i == sel { t.accent } else { t.line }, &what);
        }
    }
    let y = end - m.line_h;
    c.line(area.0 + 28.0, y - 6.0, area.0 + w - 28.0, y - 6.0, 2.0, t.line);
    let s = "Start again   X listen   Y other position   Select new music   B back";
    let px = fit(c, m.px, w - 56.0, s);
    text(c, area.0 + 28.0, y, px, t.dim, s);
}

pub const STATS_PAGES: usize = 6;
pub(crate) const COLD_PAGE: usize = 3;

fn hours(seconds: u32) -> String {
    match seconds / 60 {
        m if m >= 60 => format!("{} h {:02} min", m / 60, m % 60),
        m => format!("{m} min"),
    }
}

fn track_name(track: &str) -> String {
    match track {
        "auto" => "By level".into(),
        "open" => "Open".into(),
        n => n.parse::<u8>().map_or(n.into(), |n| format!("Position {}", position_name(n))),
    }
}

fn draw_stats(e: &Trainer, c: &mut Canvas, m: &Metrics) {
    let Some(page) = e.stats else { return };
    let t = e.theme();
    let (x, _, w, _) = m.dialog();
    let title = ["Course", "Progress", "What is hard for you", "Cold reads", "Free practice levels", "Last pieces"][page.min(5)];
    let (top, bottom) = dialog(c, t, m, m.dialog(), title, &format!("\u{2039} {} of {STATS_PAGES} \u{203A}  B close", page + 1));
    let (l, r) = (x + 28.0, x + w - 28.0);
    let p = &e.progress;
    if page == 0 {
        return stats_course(e, c, m, (l, top, r, bottom));
    }
    if page == 2 {
        return crate::coach_view::weak_page(e, c, m, (l, top, r, bottom));
    }
    if page == COLD_PAGE {
        return crate::coach_view::cold_page(e, c, m, (l, top, r, bottom));
    }
    if p.pieces().next().is_none() {
        text(c, l, top, m.px, t.ink, "Nothing here yet.");
        let s = "Read a piece with Start, then say how it was.";
        let px = fit(c, m.px, r - l, s);
        text(c, l, top + m.line_h, px, t.dim, s);
        return;
    }
    match page {
        1 => stats_overview(e, c, m, (l, top, r, bottom)),
        4 => stats_tracks(e, c, m, (l, top, r, bottom)),
        _ => stats_list(e, c, m, (l, top, r, bottom)),
    }
}

pub(crate) type Area = (f32, f32, f32, f32);

/// Map of the course: a row for each grade, a box for each unit, a dot for each step.
fn stats_course(e: &Trainer, c: &mut Canvas, m: &Metrics, (l, top, r, bottom): Area) {
    let t = e.theme();
    let (done, finished, here) = (course::done(&e.progress), course::finished(&e.progress), e.current_place());
    let fluent = coach::fluent(&e.progress);
    let foot = bottom - m.line_h;
    let s = format!(
        "{} {}: {}. {} of {} units done, {} fluent",
        UNITS[here.unit].id,
        here.step().name(),
        UNITS[here.unit].title(),
        finished.iter().filter(|&&x| x).count(),
        UNITS.len(),
        fluent.iter().filter(|&&x| x).count()
    );
    let px = fit(c, m.px, r - l, &s);
    text(c, l, foot, px, t.ink, &s);
    let rows = course::grade(UNITS.len() - 1);
    let row_h = (foot - 10.0 - top) / rows as f32;
    let label = m.px * 1.1;
    let w = (r - l - label) / 7.0;
    for g in 1..=rows {
        let y = top + (g - 1) as f32 * row_h;
        c.draw_text(ui_bold(), m.px, l, y + row_h * 0.2, t.dim, &g.to_string());
        for (i, u) in (0..UNITS.len()).filter(|&u| course::grade(u) == g).enumerate() {
            let x = l + label + i as f32 * w;
            let (bw, bh) = (w - 8.0, row_h - 8.0);
            if u == here.unit {
                c.rect(x - 2.0, y - 2.0, bw + 4.0, bh + 4.0, t.accent);
            }
            c.rect(x, y, bw, bh, if finished[u] { t.panel.mix(t.voices[3], 0.35) } else { t.bg });
            let (key, place) = UNITS[u].short();
            let s = format!("{key} {place}");
            let px = fit(c, (bh * 0.42).min(m.px), bw - 14.0, &s);
            text(c, x + 7.0, y + bh * 0.06, px, if finished[u] || u == here.unit { t.ink } else { t.dim }, &s);
            if fluent[u] {
                // read at the target tempo
                c.rect(x, y, 5.0, bh, t.voices[1]);
            }
            for (k, &read) in done[u].iter().enumerate() {
                let (dx, dy) = (x + 14.0 + k as f32 * (bw - 28.0) / 4.0, y + bh * 0.77);
                let now = u == here.unit && k == here.step;
                c.circle(dx, dy, bh * 0.1, if now { t.accent } else if read { t.voices[3] } else { t.line });
            }
        }
    }
}

fn stats_overview(e: &Trainer, c: &mut Canvas, m: &Metrics, (l, top, r, bottom): Area) {
    let (t, p) = (e.theme(), &e.progress);
    let now = satb::library::now();
    let count = p.pieces().count();
    let bars: u32 = p.pieces().map(|e| e.bars).sum();
    let seconds: u32 = p.pieces().map(|e| e.seconds).sum();
    let streak = p.streak(now);
    let facts = [
        (count.to_string(), if count == 1 { "piece" } else { "pieces" }),
        (bars.to_string(), "bars"),
        (hours(seconds), "reading"),
        (streak.to_string(), if streak == 1 { "day in a row" } else { "days in a row" }),
    ];
    let col = (r - l) / facts.len() as f32;
    for (i, (n, what)) in facts.iter().enumerate() {
        let x = l + i as f32 * col;
        let px = fit(c, m.px * 1.3, col - 12.0, n);
        c.draw_text(ui_bold(), px, x, top, t.accent, n);
        let px = fit(c, m.px, col - 12.0, what);
        c.draw_text(ui(), px, x, top + m.line_h * 1.15, t.dim, what);
    }

    // level over the last pieces, and bars on each of the last 14 days
    let y0 = top + m.line_h * 2.5;
    let half = (bottom - y0) * 0.55;
    c.draw_text(ui(), m.px, l, y0, t.ink, "Level in free practice");
    let line: Vec<f32> = {
        let v: Vec<f32> = p.pieces().filter(|e| crate::progress::is_free(&e.track)).map(|e| e.after).collect();
        v[v.len().saturating_sub(60)..].to_vec()
    };
    let low = (line.iter().copied().fold(f32::MAX, f32::min) - 1.0).floor().max(0.0);
    let high = (line.iter().copied().fold(0.0, f32::max) + 1.0).ceil();
    let (gy0, gy1) = (y0 + m.line_h + 6.0, y0 + half - 14.0);
    let axis = m.px * 1.6;
    let at = |i: usize, v: f32| {
        let k = if line.len() > 1 { i as f32 / (line.len() - 1) as f32 } else { 0.5 };
        (l + axis + 8.0 + k * (r - l - axis - 16.0), gy1 - (v - low) / (high - low) * (gy1 - gy0))
    };
    if line.is_empty() {
        c.draw_text(ui(), m.px, l, gy0, t.dim, "No pieces yet. The course has its own map.");
    }
    for v in [low, high].into_iter().filter(|_| !line.is_empty()) {
        let y = at(0, v).1;
        c.line(l + axis, y, r, y, 1.5, t.line);
        c.draw_text_aligned(ui(), m.px * 0.85, l + axis - 8.0, y - m.px * 0.55, Align::Right, t.dim, &format!("{v}"));
    }
    for i in 1..line.len() {
        let (a, b) = (at(i - 1, line[i - 1]), at(i, line[i]));
        c.line(a.0, a.1, b.0, b.1, 4.0, t.voices[2]);
    }
    if let Some(&v) = line.last() {
        let (x, y) = at(line.len() - 1, v);
        c.circle(x, y, 7.0, t.accent);
    }

    let y1 = y0 + half;
    c.draw_text(ui(), m.px, l, y1, t.ink, "Bars a day, last two weeks");
    let days = p.last_days(now, 14);
    let most = days.iter().copied().max().unwrap_or(0).max(1) as f32;
    let step = (r - l) / days.len() as f32;
    let (by0, by1) = (y1 + m.line_h + m.px, bottom - 4.0);
    for (i, &n) in days.iter().enumerate() {
        let x = l + i as f32 * step;
        let h = (n as f32 / most * (by1 - by0)).max(2.0);
        c.rect(x + step * 0.15, by1 - h, step * 0.7, h, if n == 0 { t.line } else if i == 13 { t.accent } else { t.voices[3] });
        if n > 0 {
            c.draw_text_aligned(ui(), m.px * 0.8, x + step / 2.0, by1 - h - m.px * 1.05, Align::Center, t.dim, &n.to_string());
        }
    }
}

fn stats_tracks(e: &Trainer, c: &mut Canvas, m: &Metrics, (l, top, r, bottom): Area) {
    let (t, p) = (e.theme(), &e.progress);
    let order = |s: &str| match s {
        "auto" => 0,
        "open" => 1,
        n => n.parse::<u32>().unwrap_or(98) + 1,
    };
    let mut rows: Vec<(String, f32)> = p.tracks().into_iter().collect();
    if rows.is_empty() {
        c.draw_text(ui(), m.px, l, top, t.dim, "Nothing here yet. Choose free practice in the menu.");
        return;
    }
    rows.sort_by_key(|x| order(&x.0));
    let row_h = (m.line_h + 6.0).min((bottom - top) / rows.len() as f32);
    let px = m.px.min(row_h * 0.72);
    let name_w = rows.iter().map(|x| ui().measure(px, &track_name(&x.0))).fold(0.0, f32::max);
    for (i, (track, level)) in rows.iter().enumerate() {
        let y = top + i as f32 * row_h;
        c.draw_text(ui(), px, l, y, t.ink, &track_name(track));
        let n = p.pieces().filter(|e| e.track == *track).count();
        let (x0, x1) = (l + name_w + px, r - px * 7.5);
        let bar_y = y + px * 0.35;
        c.rect(x0, bar_y, x1 - x0, px * 0.6, t.bg);
        c.rect(x0, bar_y, (x1 - x0) * level / crate::music::MAX_LEVEL as f32, px * 0.6, t.voices[2]);
        c.draw_text(ui_bold(), px, x1 + px * 0.6, y, t.accent, &format!("{level:.1}"));
        c.draw_text_aligned(ui(), px, r, y, Align::Right, t.dim, &format!("{n} pcs"));
    }
}

fn stats_list(e: &Trainer, c: &mut Canvas, m: &Metrics, (l, top, r, bottom): Area) {
    let t = e.theme();
    let row_h = m.line_h + 2.0;
    for (i, x) in e.progress.pieces().rev().take(((bottom - top) / row_h) as usize).enumerate() {
        let y = top + i as f32 * row_h;
        let (_, month, d) = satb::library::civil_from_days(day(x.time));
        let name = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][(month - 1).clamp(0, 11) as usize];
        c.draw_text(ui(), m.px, l, y, t.dim, &format!("{d} {name}"));
        let answer = RATINGS[(x.rating as usize).clamp(1, 5) - 1];
        let aw = ui().measure(m.px, answer);
        let col = [t.voices[2], t.voices[2], t.voices[3], t.caution, t.warn][(x.rating as usize).clamp(1, 5) - 1];
        c.draw_text(ui(), m.px, r - aw, y, col, answer);
        let key = crate::music::key_title(x.key.clamp(-7, 7), x.minor);
        let what = match (x.track == course::TRACK, STEPS.get((x.step as usize).wrapping_sub(1))) {
            (true, Some(crate::music::Step::Rhythm)) => format!("{} Rhythm, {}, {} bpm", x.unit, x.meter, x.tempo),
            (true, Some(s)) => format!("{} {}, {key}, {}, {} bpm", x.unit, s.name(), x.meter, x.tempo),
            _ if x.track == coach::COLD => format!("Cold read, {} of {} bars, {key}, {}", x.right, x.of, x.meter),
            _ if x.track == coach::WEAK => format!("Weak spot, {key}, {}, {} bpm", x.meter, x.tempo),
            _ if x.track == coach::REVIEW || x.track == coach::EASY => {
                let step = STEPS.get((x.step as usize).wrapping_sub(1)).map_or("", |s| s.name());
                format!("{} {} {step}, {key}, {}", if x.track == coach::EASY { "Easy" } else { "Review" }, x.unit, x.meter)
            }
            _ => format!("Level {}, {key}, {}, {} bpm", x.level as u32, x.meter, x.tempo),
        };
        let x0 = l + m.px * 3.6;
        let px = fit(c, m.px, r - aw - m.px - x0, &what);
        text(c, x0, y, px, t.ink, &what);
    }
}
