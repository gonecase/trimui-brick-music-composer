//! Draws the drills: the card on top, the neck or what to do below it, and the summary.

use crate::app::place_name;
use crate::drills::{note_name, place_title, where_it_is, Card, Drill, Kind, Phase, Summary};
use crate::facts::Tag;
use crate::music::{key_title, position_name, Piece, Pitch};
use crate::view::{draw_music, fit, layout, size, written, Look, BOTTOM, G_CLEF_8VB, HEAD_WHOLE, KEY_STEP, NEUTRAL_CLEF, SIGNS, WHOLE_W};
use brick_core::{music, ui, ui_bold, Align, Canvas, Rgb, Theme, SCREEN_H, SCREEN_W};
use satb::model::key_alter;
use satb::view::{draw_ui_with_music as text, width_ui_with_music as text_w};

const W: f32 = SCREEN_W as f32;
const H: f32 = SCREEN_H as f32;
const X0: f32 = 24.0;
const X1: f32 = W - 24.0;
const STRINGS: [&str; 6] = ["E", "A", "D", "G", "B", "E"];

/// Text size, and the edges of the content.
#[derive(Clone, Copy)]
struct Metrics {
    px: f32,
    line_h: f32,
    top: f32,
    bottom: f32,
}

/// Text, colour, bold.
type Item = (String, Rgb, bool);

/// "4 s", "1.75 s".
pub fn time_name(ms: u32) -> String {
    if ms == 0 { "no limit".into() } else { format!("{} s", ms as f32 / 1000.0) }
}

/// Text in the middle, made smaller if it is too wide. Returns the size used.
fn centered(c: &mut Canvas, (x0, x1): (f32, f32), y: f32, px: f32, col: Rgb, s: &str) -> f32 {
    let px = fit(c, px, x1 - x0, s);
    let w = text_w(c, px, s);
    text(c, (x0 + x1 - w) / 2.0, y, px, col, s);
    px
}

/// Text pieces with dots between them in a bar; small enough for all of them.
fn items(c: &mut Canvas, t: &Theme, (y0, y1): (f32, f32), px: f32, list: &[Item]) {
    let dot = "  \u{00B7}  ";
    let width = |c: &mut Canvas, px: f32| {
        let texts: f32 = list.iter().map(|(s, _, bold)| if *bold { ui_bold().measure(px, s) } else { text_w(c, px, s) }).sum();
        texts + ui().measure(px, dot) * list.len().saturating_sub(1) as f32
    };
    let w = width(c, px);
    let px = if w > X1 - X0 { px * (X1 - X0) / w * 0.995 } else { px };
    let y = ((y0 + y1 - px * 1.2) / 2.0).round();
    let mut x = X0;
    for (i, (s, col, bold)) in list.iter().enumerate() {
        if i > 0 {
            x += c.draw_text(ui(), px, x, y, t.line, dot);
        }
        x += if *bold { c.draw_text(ui_bold(), px, x, y, *col, s) } else { text(c, x, y, px, *col, s) };
    }
}

impl Drill {
    /// Draw the whole screen. `px` is the text size (28 at 100 %), `learn_y` the top of the
    /// learn bar, if there is one; the app draws that bar.
    pub fn draw(&self, c: &mut Canvas, t: &'static Theme, px: f32, learn_y: Option<f32>) {
        let line_h = (px * 1.43).round();
        let (header_h, status_y) = ((px + 28.0).round(), H - 20.0 - line_h);
        let bottom = learn_y.unwrap_or(status_y);
        c.clear(t.bg);
        self.pips(c, t, header_h + 18.0);
        let m = Metrics { px, line_h, top: header_h + 36.0, bottom: bottom - 10.0 };
        match (self.phase(), self.card(), self.done()) {
            (Phase::Done, _, Some(s)) => self.draw_summary(c, t, &m, s),
            (Phase::Ready, Some(card), _) => self.draw_ready(c, t, &m, card),
            (_, Some(card), _) if self.kind.one_note() => self.draw_note(c, t, &m, card),
            (_, Some(card), _) => self.draw_bars(c, t, &m, card),
            _ => {}
        }
        c.rect(0.0, 0.0, W, header_h, t.panel);
        items(c, t, (0.0, header_h), px, &self.header(t));
        c.rect(0.0, status_y, W, H - status_y, t.panel);
        items(c, t, (status_y, H), px, &self.status(t));
    }

    fn header(&self, t: &Theme) -> Vec<Item> {
        let mut list = vec![(self.kind.name().to_string(), t.ink, true)];
        if let (Some(card), Some(i)) = (self.card(), self.index()) {
            if card.piece.rhythm {
                list.push(("one open string".into(), t.ink, false));
            } else {
                list.push((key_title(card.bar().key, card.bar().minor), t.ink, false));
                list.push((place_name(card.bar().position), t.ink, false));
            }
            let of = format!("{} of {}", i + 1, self.cards.len());
            list.push((if card.first.is_some() { format!("{of}, again") } else { of }, t.dim, false));
        }
        list
    }

    fn status(&self, t: &Theme) -> Vec<Item> {
        let hint = |s: &str| (s.to_string(), t.dim, false);
        let ask = |s: &str| (s.to_string(), t.accent, true);
        let mut list = match (self.phase(), self.kind) {
            (Phase::Ready, _) => vec![ask("Get ready"), hint("A start now"), hint("B leave")],
            (Phase::Ask, Kind::Pattern) => vec![ask("Look"), hint("A hide it now"), hint("B leave")],
            (Phase::Ask, Kind::Hear) => vec![ask("Hear it, then play it"), hint("A listen"), hint("X the start again"), hint("B leave")],
            (Phase::Ask, Kind::Find) => vec![ask("Play it"), hint("A show"), hint("B leave")],
            (Phase::Ask, Kind::Name) => vec![ask("Name it"), hint("A show"), hint("B leave")],
            (Phase::Hidden, _) => vec![ask("Play it"), hint("A show"), hint("B leave")],
            (Phase::Answer, _) => vec![ask("Right?"), hint("A yes"), hint("B no"), hint("X hear it"), hint("Menu leave")],
            (Phase::Done, _) => return vec![hint("A again"), hint("B close")],
        };
        if self.kind != Kind::Hear {
            list.push(hint(&format!("Up/Down time {}", time_name(self.time()))));
        }
        list
    }

    /// A dot for each card: right, wrong (a ring), still to come.
    fn pips(&self, c: &mut Canvas, t: &Theme, y: f32) {
        let gap = 34.0;
        let x = (W - gap * (self.cards.len() - 1) as f32) / 2.0;
        for (i, card) in self.cards.iter().enumerate() {
            let x = x + i as f32 * gap;
            match card.first {
                Some(true) => c.circle(x, y, 7.0, t.voices[3]),
                Some(false) => {
                    c.ellipse(x, y, 6.0, 6.0, 0.0, t.voices[0], Some(3.0));
                    if card.fixed {
                        c.circle(x, y, 3.0, t.voices[3]);
                    }
                }
                None => c.circle(x, y, 4.0, t.line),
            }
            if self.index() == Some(i) {
                c.ellipse(x, y, 12.0, 12.0, 0.0, t.accent, Some(2.5));
            }
        }
    }

    fn draw_ready(&self, c: &mut Canvas, t: &Theme, m: &Metrics, card: &Card) {
        let all = (X0 + 20.0, X1 - 20.0);
        let (key, place) = (key_title(card.bar().key, card.bar().minor), place_title(card.bar().position));
        let small = m.px.min((m.bottom - m.top) / 12.0);
        let big = small * 1.7;
        let about = if self.moving() { 0.0 } else { small * 1.6 };
        let mut y = m.top + (m.bottom - m.top - big * 5.6 - about) / 2.0;
        let title = if self.moving() { "Next place" } else { self.kind.name() };
        let bw = ui_bold().measure(big, title);
        c.draw_text(ui_bold(), big, (W - bw) / 2.0, y, t.ink, title);
        y += big * 1.45;
        if !self.moving() {
            centered(c, all, y, small, t.dim, self.kind.about());
        }
        y += about + big * 0.4;
        let s = if card.piece.rhythm { "On one open string".into() } else { format!("{place}, {key}") };
        centered(c, all, y, big, t.accent, &s);
        y += big * 1.6;
        c.draw_text_aligned(ui_bold(), big * 1.6, W / 2.0, y, Align::Center, t.ink, &self.count().max(1).to_string());
    }

    // ---- one note --------------------------------------------------------

    fn draw_note(&self, c: &mut Canvas, t: &Theme, m: &Metrics, card: &Card) {
        let p = card.pitch();
        let answer = self.phase() == Phase::Answer;
        let mid = m.top + (m.bottom - m.top) * 0.54;
        // the staff on the left, as large as the clef and the notes of the round allow
        let steps = || self.cards.iter().map(|c| written(c.pitch().step));
        let up = (steps().max().unwrap_or(10) - 10).max(3) as f32 / 2.0 + 0.8;
        let down = (BOTTOM - steps().min().unwrap_or(BOTTOM)).max(4) as f32 / 2.0 + 0.8;
        let sp = ((mid - m.top) / (4.0 + up + down)).min(28.0);
        let free = mid - m.top - sp * (4.0 + up + down);
        let staff = m.top + free / 2.0 + (up + 4.0) * sp;
        let right = 500.0;
        draw_staff(c, t, &card.piece, (X0, right), sp, staff);
        if answer || self.kind == Kind::Find {
            draw_whole(c, t, &p, card.bar().key, (X0 + (3.4 + card.bar().key.unsigned_abs() as f32 * KEY_STEP) * sp + right) / 2.0, sp, staff);
        }

        // words on the right
        let area = (right + 40.0, X1);
        let small = m.px.min((mid - m.top) / 7.0);
        if answer {
            let big = small * 2.4;
            let y = m.top + (mid - m.top - big * 1.15 - small * 3.7) / 2.0;
            centered(c, area, y, big, t.accent, &note_name(&p));
            centered(c, area, y + big * 1.2, small, t.ink, &where_it_is(&p));
            self.choice(c, t, area, y + big * 1.2 + small * 1.9, small);
        } else {
            let y = m.top + (mid - m.top - small * 4.2) / 2.0;
            let (say, more) = if self.kind == Kind::Find { ("Play this note", "Where is it?") } else { ("Which note is it?", "Where on the staff?") };
            centered(c, area, y, small * 1.25, t.ink, say);
            centered(c, area, y + small * 1.8, small, t.dim, more);
            self.clock_bar(c, t, area, y + small * 3.7);
        }
        let dot = (answer || self.kind == Kind::Name).then_some(&p);
        draw_neck(c, t, m, (mid + 8.0, m.bottom), card.bar().position, dot);
    }

    /// The two buttons that say how it went.
    fn choice(&self, c: &mut Canvas, t: &Theme, (x0, x1): (f32, f32), y: f32, px: f32) {
        let words = [("A", "right", t.voices[3]), ("B", "wrong", t.voices[0])];
        let r = px * 0.75;
        let one = |s: &str| r * 2.0 + px * 0.4 + ui().measure(px, s);
        let gap = px * 1.4;
        let mut x = (x0 + x1 - one(words[0].1) - one(words[1].1) - gap) / 2.0;
        for (b, s, col) in words {
            c.circle(x + r, y + r, r, col);
            c.draw_text_aligned(ui_bold(), px, x + r, y + r - px * 0.62, Align::Center, t.bg, b);
            c.draw_text(ui(), px, x + r * 2.0 + px * 0.4, y + r - px * 0.62, t.ink, s);
            x += one(s) + gap;
        }
    }

    /// The time that is left.
    fn clock_bar(&self, c: &mut Canvas, t: &Theme, (x0, x1): (f32, f32), y: f32) {
        let Some(left) = self.left() else { return };
        c.rect(x0, y, x1 - x0, 10.0, t.panel);
        c.rect(x0, y, (x1 - x0) * left, 10.0, t.accent);
    }

    // ---- bars ------------------------------------------------------------

    fn draw_bars(&self, c: &mut Canvas, t: &'static Theme, m: &Metrics, card: &Card) {
        let all = (X0 + 20.0, X1 - 20.0);
        let small = m.px.min((m.bottom - m.top) / 9.0);
        let mid = m.bottom - small * 5.4;
        let phase = self.phase();
        // all bars on one line
        let look = |zoom| Look { lines: 1, line_bars: 2, tab: false, zoom };
        let at = |zoom| size(&card.piece, look(zoom), mid - m.top, m.line_h);
        let zoom = (4..=10).rev().map(|z| z * 10).find(|&z| layout(&card.piece, at(z).0, 2).len() == 1).unwrap_or(40);
        if phase == Phase::Hidden {
            // the staff stays where it is
            let (sp, staff, _) = at(zoom);
            draw_staff(c, t, &card.piece, (X0, X1), sp, m.top + staff);
        } else {
            draw_music(c, &card.piece, t, (m.top, mid), m.px, look(zoom));
        }
        let y = mid + small * 0.4;
        let (say, more) = match (phase, self.kind) {
            (Phase::Answer, _) => ("Did you play the same?", ""),
            (Phase::Hidden, _) => ("Now play it from memory", "Keep going, even if you are not sure"),
            (_, Kind::Hear) => ("Hear it in your head, or sing it. Then play it.", "You heard the chord of the key and the first note"),
            _ if card.piece.rhythm => ("Look at the whole bar", "Feel the beat while you look"),
            _ => ("Look at the whole bar", "Shape, rhythm, first note"),
        };
        centered(c, all, y, small * 1.25, t.ink, say);
        if phase == Phase::Answer {
            self.choice(c, t, all, y + small * 2.2, small);
        } else {
            centered(c, all, y + small * 1.9, small, t.dim, more);
            self.clock_bar(c, t, (X0, X1), y + small * 3.9);
        }
    }

    // ---- the end ---------------------------------------------------------

    fn draw_summary(&self, c: &mut Canvas, t: &Theme, m: &Metrics, s: &Summary) {
        let all = (X0 + 20.0, X1 - 20.0);
        let h = m.bottom - m.top;
        let small = m.px.min(h / 11.5);
        let big = small * 2.0;
        let say = match s.right * 100 / s.of.max(1) {
            100 => "All of them. Well done!",
            75.. => "Good work",
            50..=74 => "It is getting there",
            _ => "Hard ones. They get easier each time",
        };
        let mut lines: Vec<(String, Rgb)> = Vec::new();
        if self.kind.one_note() {
            lines.push((format!("{:.1} seconds a card", s.average), t.dim));
        } else if self.kind == Kind::Pattern {
            lines.push((format!("Time to look is now {}", time_name(self.time())), t.dim));
        }
        // what to work on, as much as fits
        let room = ((h - big * 1.4 - small * 2.7) / (small * 1.45)) as usize;
        let mut work: Vec<String> = Vec::new();
        for w in &s.work {
            let slow = if w.missed { "" } else { " (slow)" };
            let place = if w.pitch.fret == 0 { String::new() } else { format!(", position {}", position_name(w.position)) };
            let place = if w.position == 0 { String::new() } else { place };
            work.push(format!("{}: {}{place}{slow}", note_name(&w.pitch), where_it_is(&w.pitch)));
        }
        if !self.kind.one_note() {
            let of_a_bar = |tag: &Tag| !matches!(tag, Tag::Key(..) | Tag::Position(_));
            let hard = s.hard();
            work.extend(hard.iter().filter(|x| of_a_bar(x)).chain(hard.iter().filter(|x| !of_a_bar(x))).map(|x| x.name()).take(3));
        }
        let shown = work.len().min(room.saturating_sub(lines.len() + 1)).min(5);
        if shown > 0 {
            lines.push(("To work on".into(), t.accent));
            lines.extend(work.into_iter().take(shown).map(|s| (s, t.ink)));
        }

        let used = big * 1.4 + small * (2.2 + 1.45 * lines.len() as f32);
        let mut y = m.top + ((h - used) / 2.0).max(0.0);
        c.draw_text_aligned(ui_bold(), big, W / 2.0, y, Align::Center, t.ink, &format!("{} of {}", s.right, s.of));
        y += big * 1.4;
        centered(c, all, y, small * 1.15, t.ink, say);
        y += small * 1.8;
        for (i, (s, col)) in lines.iter().enumerate() {
            if *col == t.accent && i > 0 {
                y += small * 0.4;
            }
            centered(c, all, y, small, *col, s);
            y += small * 1.45;
        }
    }
}

/// Staff with clef and key signature; `y` is its bottom line. A rhythm has one line.
fn draw_staff(c: &mut Canvas, t: &Theme, p: &Piece, (x0, x1): (f32, f32), sp: f32, y: f32) {
    for i in (0..5).filter(|&i| !p.rhythm || i == 2) {
        let y = y - i as f32 * sp;
        c.line(x0, y, x1, y, (0.13 * sp).max(1.5), t.line);
    }
    if p.rhythm {
        c.glyph(music(), 4.0 * sp, x0 + 1.2 * sp, y - 2.0 * sp, t.ink, NEUTRAL_CLEF);
        return;
    }
    c.glyph(music(), 4.0 * sp, x0 + 0.4 * sp, y - sp, t.ink, G_CLEF_8VB);
    const SHARPS: [i32; 7] = [10, 7, 11, 8, 5, 9, 6];
    const FLATS: [i32; 7] = [6, 9, 5, 8, 4, 7, 3];
    let key = p.bars[0].key;
    let (steps, sign) = if key >= 0 { (SHARPS, SIGNS[2]) } else { (FLATS, SIGNS[0]) };
    for (i, s) in steps.iter().take(key.unsigned_abs() as usize).enumerate() {
        c.glyph(music(), 4.0 * sp, x0 + (3.4 + i as f32 * KEY_STEP) * sp, y - (s - BOTTOM) as f32 * sp / 2.0, t.ink, sign);
    }
}

/// A whole note with its sign and ledger lines.
fn draw_whole(c: &mut Canvas, t: &Theme, p: &Pitch, key: i8, x: f32, sp: f32, bottom: f32) {
    let step = written(p.step);
    let y = |s: i32| bottom - (s - BOTTOM) as f32 * sp / 2.0;
    let left = x - WHOLE_W * sp / 2.0;
    let low = (step..BOTTOM - 1).filter(|s| (s - BOTTOM) % 2 == 0);
    for s in low.chain((BOTTOM + 10..=step).filter(|s| (s - BOTTOM) % 2 == 0)) {
        c.line(left - 0.45 * sp, y(s), left + (WHOLE_W + 0.45) * sp, y(s), (0.16 * sp).max(1.5), t.ink);
    }
    c.glyph(music(), 4.0 * sp, left, y(step), t.ink, HEAD_WHOLE);
    if p.alter != key_alter(p.step, key) {
        let g = SIGNS[(p.alter + 1) as usize];
        let w = music().glyph_box(g, 4.0 * sp).2;
        c.glyph(music(), 4.0 * sp, left - w - 0.35 * sp, y(step), t.ink, g);
    }
}

/// The neck around a position, thin string on top. The frets under the four fingers have
/// another colour.
fn draw_neck(c: &mut Canvas, t: &Theme, m: &Metrics, (top, bottom): (f32, f32), position: u8, dot: Option<&Pitch>) {
    let pos = position as i32;
    let px = m.px.min((bottom - top) / 6.5);
    let small = px * 0.85;
    let (x0, x1) = (X0 + (px * 2.3).max(58.0), X1);
    // six strings, and the numbers of the frets below them
    let y0 = top + small * 0.6;
    let gap = (bottom - small * 1.25 - y0) / 5.42;
    let y1 = y0 + 5.0 * gap;
    // one fret on each side of what the hand reaches
    let first = (pos - 1).max(1);
    let count = (pos.max(1) + 5 - first + 1).max(6);
    let fret_w = (x1 - x0) / count as f32;
    let x = |fret: i32| x0 + (fret - first) as f32 * fret_w;
    let y = |string: u8| y0 + (5 - string) as f32 * gap;

    let from = pos.max(1);
    let hand = (x(from), x(pos + 4));
    c.rect(hand.0, y0 - gap * 0.35, hand.1 - hand.0, y1 - y0 + gap * 0.7, t.bg.mix(t.voices[2], 0.18));
    for fret in first..first + count {
        let mid = x(fret) + fret_w / 2.0;
        let marks: &[f32] = match fret % 12 {
            3 | 5 | 7 | 9 => &[2.5],
            0 => &[1.5, 3.5],
            _ => &[],
        };
        for k in marks {
            c.circle(mid, y0 + k * gap, gap * 0.17, t.line);
        }
        let inside = (from..pos + 4).contains(&fret);
        c.draw_text_aligned(if inside { ui_bold() } else { ui() }, small, mid, y1 + gap * 0.42, Align::Center, if inside { t.ink } else { t.dim }, &fret.to_string());
    }
    for fret in first..=first + count {
        // the nut is thick
        let w = if fret == 1 { 8.0 } else { 3.0 };
        c.rect(x(fret) - w / 2.0, y0, w, y1 - y0, if fret == 1 { t.ink } else { t.line });
    }
    for s in 0..6u8 {
        c.line(x0, y(s), x1, y(s), 1.5 + (5 - s) as f32 * 0.5, t.dim);
        c.draw_text_aligned(ui_bold(), small, X0 + small * 0.4, y(s) - small * 0.62, Align::Center, t.dim, STRINGS[s as usize]);
    }
    let Some(p) = dot else { return };
    let r = (gap * 0.46).min(fret_w * 0.4);
    if p.fret == 0 {
        // an open string: a ring beside the nut
        let r = r.min((px * 0.42).max(11.0));
        c.circle(x0 - r - 7.0, y(p.string), r, t.bg);
        c.ellipse(x0 - r - 7.0, y(p.string), r - 2.0, r - 2.0, 0.0, t.accent, Some(4.0));
    } else {
        c.circle(x(p.fret as i32) + fret_w / 2.0, y(p.string), r, t.accent);
    }
}
