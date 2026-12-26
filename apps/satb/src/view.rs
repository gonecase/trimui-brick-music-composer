//! Draws the score in one of three modes: grand staff, guitar tab, or both stacked.
//! Every voice keeps its colour in both, so S/A/T/B stay easy to follow on the tab.
//!
//! Music symbols come from Bravura (SMuFL). In SMuFL, 1 em = 4 staff spaces, so the music
//! font is drawn at `4 * space` px and glyph origins sit on staff lines. UI text uses
//! Atkinson Hyperlegible. Sizes are chosen for the Brick's ~400 ppi screen: check them with
//! the true-size preview (`--true-size`, or T in the desktop window).

use crate::editor::{Editor, ViewMode};
use crate::model::{key_name, pitch_class_name, step_name, Dur, Note, VOICE_NAMES};
use crate::counterpoint::Issue;
use crate::exercise::Advice;
use crate::learn::button_name;
use crate::settings::{Page, Row};
use crate::tools::Tool;
use crate::tab::Fingering;
use brick_core::{music, ui, ui_bold, Align, Canvas, Rgb, Theme, SCREEN_H, SCREEN_W};


/// Text size at 100% (px on the 1024x768, ~400 ppi screen). All text uses one size.
const BASE_TEXT_PX: f32 = 28.0;

/// Text metrics for the current text size.
#[derive(Clone, Copy, Debug)]
struct Metrics {
    px: f32,
    line_h: f32,
    header_h: f32,
    /// Top of the text in the header.
    text_y: f32,
    /// Top of the status bar.
    status_y: f32,
    /// Bottom of the score area: above the status bar, learn line and solve panel.
    score_y: f32,
    /// Top of the learn line, in learn mode.
    learn_y: Option<f32>,
    /// Lines of explanation in the solve panel.
    solve_lines: usize,
}

/// Longest explanation the solve panel must hold, in characters.
const SOLVE_CHARS: f32 = 170.0;

impl Metrics {
    fn new(e: &Editor) -> Self {
        let px = BASE_TEXT_PX * e.text_zoom as f32 / 100.0;
        let line_h = (px * 1.43).round();
        let header_h = (px + 28.0).round();
        let text_y = ((header_h - px * 1.2) / 2.0).round();
        let status_y = SCREEN_H as f32 - 20.0 - line_h;
        let learn_y = e.learn.then_some(status_y - line_h - 16.0);
        let mut score_y = learn_y.unwrap_or(status_y);
        // room for the longest text, but at least 240 px stay for the score
        let want = (SOLVE_CHARS * px * 0.49 / (SCREEN_W as f32 - 48.0)).ceil();
        let room = ((score_y - header_h - 240.0 - 24.0) / line_h).floor() - 2.0;
        let solve_lines = want.min(room).max(2.0) as usize;
        // less is enough when mistakes are only named
        let solve_lines = if e.solve.explain { solve_lines } else { 2 };
        if e.score.exercise.solve {
            score_y -= (solve_lines + 1) as f32 * line_h + 16.0;
        }
        Metrics { px, line_h, header_h, text_y, status_y, score_y, learn_y, solve_lines }
    }

    /// Dialog rectangle: x, y, width, height. It leaves the learn line free.
    fn dialog(&self) -> (f32, f32, f32, f32) {
        let bottom = self.learn_y.map_or(732.0, |y| y - 8.0);
        (40.0, 36.0, 944.0, bottom - 36.0)
    }
}

// ---- SMuFL glyphs (Bravura) ----
const G_CLEF: char = '\u{E050}';
const F_CLEF: char = '\u{E062}';
const HEAD_WHOLE: char = '\u{E0A2}';
const HEAD_HALF: char = '\u{E0A3}';
const HEAD_BLACK: char = '\u{E0A4}';
const FLAG_8_UP: char = '\u{E240}';
const FLAG_8_DOWN: char = '\u{E241}';
const FLAG_16_UP: char = '\u{E242}';
const FLAG_16_DOWN: char = '\u{E243}';
const REST_WHOLE: char = '\u{E4E3}';
const REST_HALF: char = '\u{E4E4}';
const REST_QUARTER: char = '\u{E4E5}';
const REST_8: char = '\u{E4E6}';
const REST_16: char = '\u{E4E7}';
const FLAT: char = '\u{E260}';
const NATURAL: char = '\u{E261}';
const SHARP: char = '\u{E262}';
const DOT: char = '\u{E1E7}';
const TIME_SIG_0: u32 = 0xE080;

// Bravura metadata (staff spaces): notehead widths and stem anchors.
const HEAD_W: f32 = 1.18;
const WHOLE_W: f32 = 1.688;
const STEM_Y: f32 = 0.168;
const STEM_T: f32 = 0.12;
const STEM_LEN: f32 = 3.5;
const LINE_T: f32 = 0.13;
const LEDGER_T: f32 = 0.16;
const LEDGER_EXT: f32 = 0.4;

const TREBLE_BOTTOM_STEP: i32 = 2; // E4
const BASS_BOTTOM_STEP: i32 = -10; // G2
const G_CLEF_8VB: char = '\u{E052}';

/// One staff. Steps are diatonic (0 = C4); a note is drawn at its step plus `shift`.
#[derive(Clone, Copy, Debug)]
struct Staff {
    /// y of the bottom line.
    bottom: f32,
    /// Written step on the bottom line.
    bottom_step: i32,
    /// Written step minus sounding step (7 for the octave-down treble clef).
    shift: i32,
    clef: char,
    /// Written step of the line the clef sits on.
    clef_step: i32,
    /// Key signature steps relative to the treble clef positions.
    key_offset: i32,
}

impl Staff {
    const fn treble(bottom: f32) -> Self {
        Staff { bottom, bottom_step: TREBLE_BOTTOM_STEP, shift: 0, clef: G_CLEF, clef_step: 4, key_offset: 0 }
    }

    /// Treble clef with a small 8 below: sounds an octave lower than written (as guitar music).
    const fn treble_8vb(bottom: f32) -> Self {
        Staff { shift: 7, clef: G_CLEF_8VB, ..Staff::treble(bottom) }
    }

    const fn bass(bottom: f32) -> Self {
        Staff { bottom, bottom_step: BASS_BOTTOM_STEP, shift: 0, clef: F_CLEF, clef_step: -4, key_offset: -14 }
    }

    /// y of a written step.
    fn y(&self, sp: f32, written: i32) -> f32 {
        self.bottom - (written - self.bottom_step) as f32 * sp / 2.0
    }
}

/// The staves of the notation: one octave-down treble staff, or a grand staff split at middle C.
#[derive(Clone, Copy, Debug)]
struct Staves {
    sp: f32,
    upper: Staff,
    lower: Option<Staff>,
}

impl Staves {
    fn one(sp: f32, bottom: f32) -> Self {
        Staves { sp, upper: Staff::treble_8vb(bottom), lower: None }
    }

    fn two(sp: f32, treble_bottom: f32, bass_bottom: f32) -> Self {
        Staves { sp, upper: Staff::treble(treble_bottom), lower: Some(Staff::bass(bass_bottom)) }
    }

    fn all(&self) -> impl Iterator<Item = &Staff> {
        std::iter::once(&self.upper).chain(self.lower.as_ref())
    }

    /// Staff for a sounding step: middle C and up on the treble staff, below it on the bass.
    fn for_step(&self, step: i32) -> &Staff {
        match &self.lower {
            Some(lower) if step < 0 => lower,
            _ => &self.upper,
        }
    }

    /// Staff for a voice's rests.
    fn for_voice(&self, v: usize) -> &Staff {
        match &self.lower {
            Some(lower) if v >= 2 => lower,
            _ => &self.upper,
        }
    }

    fn top(&self) -> f32 {
        self.upper.bottom - 4.0 * self.sp
    }

    fn bottom(&self) -> f32 {
        self.lower.unwrap_or(self.upper).bottom
    }
}

const STAFF_X0: f32 = 24.0;
const NOTES_X1: f32 = SCREEN_W as f32 - 30.0;

/// Horizontal layout at 100%: x grows with time (PX_PER_TICK) but every onset gets at least
/// the mode's minimum gap, and each bar start gets BAR_PAD extra room for the barline.
const PX_PER_TICK: f32 = 9.0;
const BAR_PAD: f32 = 28.0;

/// Geometry for a view mode, scaled by the notation and tab zoom.
struct Geo {
    staff: Option<Staves>,
    /// Tab: (top line y, line gap, fret number px).
    tab: Option<(f32, f32, f32)>,
    /// Minimum distance between onsets.
    min_gap: f32,
    /// Horizontal scale (1.0 at 100%).
    h: f32,
    /// Top of the bar number row.
    label_y: f32,
    /// Top of the chord symbol row, when the score has chord symbols.
    chord_y: Option<f32>,
    /// Top of the interval number row, in solve mode.
    interval_y: Option<f32>,
    /// Give every beat its own room (tab only view, with its beat ruler).
    beat_spacing: bool,
}

/// Height each block needs, in staff spaces or tab line gaps (with room for ledger notes).
const ONE_STAFF_H: f32 = 16.0;
const TWO_STAVES_H: f32 = 22.0;
const TAB_H: f32 = 6.6;
/// Extra room for the beat ruler above a tab-only view, in tab line gaps.
const BEAT_RULER_H: f32 = 0.6;

impl Geo {
    fn new(e: &Editor, m: &Metrics) -> Self {
        let nz = e.notation_zoom as f32 / 100.0;
        let tz = e.tab_zoom as f32 / 100.0;
        let both = e.mode == ViewMode::Both;
        let has_staff = e.mode != ViewMode::Tab;
        let has_tab = e.mode.shows_tab();
        // sizes at 100%
        let base_sp = match (both, e.two_staves) {
            (false, true) => 22.0,
            (false, false) => 24.0,
            (true, true) => 16.0,
            (true, false) => 18.0,
        };
        let (base_gap, num_ratio) = if both { (28.0, 26.0 / 28.0) } else { (56.0, 40.0 / 56.0) };
        let staff_units = if e.two_staves { TWO_STAVES_H } else { ONE_STAFF_H };
        let staff_h = |sp: f32| if has_staff { sp * staff_units } else { 0.0 };
        // tab only: room above the strings for the beat ruler
        let ruler = if has_tab && !has_staff { BEAT_RULER_H } else { 0.0 };
        let tab_h = |gap: f32| if has_tab { gap * (TAB_H + ruler) } else { 0.0 };
        let (mut sp, mut gap) = (base_sp * nz, base_gap * tz);

        // fit the blocks between the bar number row and the status bar
        let label_y = m.header_h + 8.0;
        let chord_y = (!e.score.chords.is_empty()).then_some(label_y + m.line_h);
        let mut top = label_y + m.line_h * if chord_y.is_some() { 2.0 } else { 1.0 };
        let interval_y = (e.score.exercise.solve && e.solve.intervals).then_some(top);
        if interval_y.is_some() {
            top += m.line_h;
        }
        let avail = m.score_y - 8.0 - top;
        let need = staff_h(sp) + tab_h(gap);
        if need > avail {
            let k = avail / need;
            (sp, gap) = (sp * k, gap * k);
        }
        let free = (avail - staff_h(sp) - tab_h(gap)).max(0.0);
        let pad = free / if both { 3.0 } else { 2.0 };

        let staff = has_staff.then(|| {
            let block = top + pad;
            if e.two_staves {
                let tb = block + 8.0 * sp;
                Staves::two(sp, tb, tb + 10.0 * sp)
            } else {
                Staves::one(sp, block + 10.0 * sp)
            }
        });
        let tab = has_tab.then(|| {
            let block = top + pad + staff_h(sp) + if both { pad } else { 0.0 };
            (block + (0.8 + ruler) * gap, gap, gap * num_ratio)
        });
        // horizontal scale follows what is shown
        let h = match e.mode {
            ViewMode::Notation => sp / base_sp,
            ViewMode::Tab => gap / base_gap,
            ViewMode::Both => (sp / base_sp).max(gap / base_gap),
        };
        let min_gap = h * match e.mode {
            ViewMode::Notation => 54.0,
            ViewMode::Both => 46.0,
            ViewMode::Tab => 74.0,
        };
        Geo { staff, tab, min_gap, h, label_y, chord_y, interval_y, beat_spacing: e.mode == ViewMode::Tab }
    }

    /// Vertical extent of the whole system (for barlines, cursor, playhead).
    fn system(&self) -> (f32, f32) {
        let top = match (self.staff, self.tab) {
            (Some(st), _) => st.top(),
            (None, Some((t, _, _))) => t,
            _ => 100.0,
        };
        let bottom = match (self.tab, self.staff) {
            (Some((t, g, _)), _) => t + 5.0 * g,
            (None, Some(st)) => st.bottom(),
            _ => 600.0,
        };
        (top, bottom)
    }

    /// Vertical extent of the cursor band and playhead: the system plus room for ledger notes.
    fn band(&self) -> (f32, f32) {
        let (top, bottom) = self.system();
        match (self.staff, self.tab) {
            (Some(st), Some(_)) => (st.top() - 5.0 * st.sp, bottom + 30.0),
            (Some(st), None) => (st.top() - 5.0 * st.sp, bottom + 5.0 * st.sp),
            _ => (top - 40.0, bottom + 40.0),
        }
    }

    fn string_y(&self, string: u8) -> f32 {
        let (top, gap, _) = self.tab.expect("tab");
        top + (5 - string.min(5)) as f32 * gap
    }
}

pub struct Layout {
    /// (tick, x) points, sorted by tick.
    pts: Vec<(u32, f32)>,
    px_per_tick: f32,
}

impl Layout {
    fn new(e: &Editor, g: &Geo) -> Self {
        let (min_gap, px_per_tick, bar_pad) = (g.min_gap, PX_PER_TICK * g.h, BAR_PAD * g.h);
        let mut ticks: Vec<u32> = Vec::new();
        for v in &e.score.voices {
            let mut t = 0;
            for n in &v.notes {
                ticks.push(t);
                t += n.ticks();
            }
            ticks.push(t);
        }
        let last_bar = e.score.bar_at(e.score.total_ticks()).index + 12;
        let bar_starts: Vec<u32> = (0..=last_bar).map(|i| e.score.bar(i).start).collect();
        ticks.extend(&bar_starts);
        if g.beat_spacing {
            // every beat is a layout point, so each beat gets at least the minimum gap
            for i in 0..last_bar {
                let bar = e.score.bar(i);
                let beat = Dur::from_beat_unit(bar.settings.beat_unit).ticks().max(1);
                ticks.extend((1..bar.settings.beats_per_bar).map(|k| bar.start + k * beat));
            }
        }
        ticks.sort_unstable();
        ticks.dedup();
        let mut pts = Vec::with_capacity(ticks.len());
        let mut x = 0.0;
        let mut prev = 0;
        for (i, &t) in ticks.iter().enumerate() {
            if i > 0 {
                x += ((t - prev) as f32 * px_per_tick).max(min_gap);
                if bar_starts.binary_search(&t).is_ok() {
                    x += bar_pad;
                }
            }
            pts.push((t, x));
            prev = t;
        }
        Self { pts, px_per_tick }
    }

    /// Tick at layout x (nearest point at or before it).
    pub fn tick_at(&self, x: f32) -> u32 {
        let i = self.pts.partition_point(|&(_, px)| px <= x);
        self.pts.get(i.saturating_sub(1)).map(|p| p.0).unwrap_or(0)
    }

    /// Layout x of a (possibly fractional) tick.
    pub fn x(&self, tick: f64) -> f32 {
        let i = self.pts.partition_point(|&(t, _)| (t as f64) <= tick);
        if i == 0 {
            return 0.0;
        }
        let (t0, x0) = self.pts[i - 1];
        match self.pts.get(i) {
            Some(&(t1, x1)) => x0 + (x1 - x0) * ((tick - t0 as f64) / (t1 - t0) as f64) as f32,
            None => x0 + (tick - t0 as f64) as f32 * self.px_per_tick,
        }
    }
}

/// Everything one frame needs.
struct Frame<'a> {
    e: &'a Editor,
    t: &'static Theme,
    m: Metrics,
    /// Screen x of layout x = 0 (after clef, key and time signature).
    x0: f32,
    lay: Layout,
    g: Geo,
    fing: Option<Fingering>,
    issues: Vec<Issue>,
}

impl Frame<'_> {
    fn sx(&self, tick: f64) -> f32 {
        self.x0 + self.lay.x(tick) - self.e.view_x
    }

    fn visible(&self, x: f32) -> bool {
        (self.x0 - 40.0..=NOTES_X1 + 20.0).contains(&x)
    }

    /// Background of the cursor column or the selection.
    fn band(&self) -> Rgb {
        match self.e.selected() {
            Some((_, _, true)) => self.t.bg.mix(self.t.accent, 0.22),
            Some(_) => self.t.bg.mix(self.t.voices[self.e.voice], 0.30),
            None => self.t.bg.mix(self.t.voices[self.e.voice], 0.18),
        }
    }

    /// Time that `band` covers.
    fn band_ticks(&self) -> (u32, u32) {
        let tick = self.e.cursor_tick();
        let cursor = (tick, tick + self.e.current().map(|n| n.ticks()).unwrap_or(4));
        self.e.selected().map_or(cursor, |(a, b, _)| (a, b))
    }

    /// Is note `i` of voice `v`, at tick `start`, selected or under the cursor?
    fn is_selected(&self, v: usize, i: usize, start: u32) -> bool {
        match self.e.selected() {
            Some((a, b, all)) => (all || v == self.e.voice) && (a..b).contains(&start),
            None => v == self.e.voice && i == self.e.cursor[v],
        }
    }

    /// Colour of the mistake mark of note `i` in voice `v`, if it has one.
    fn mark(&self, v: usize, i: usize) -> Option<Rgb> {
        if !self.e.solve.marks {
            return None;
        }
        let mut here = self.issues.iter().filter(|x| x.voice == v && x.note == i).peekable();
        here.peek()?;
        Some(if here.any(|x| x.error) { self.t.warn } else { self.t.caution })
    }

    fn color(&self, v: usize) -> Rgb {
        if v == self.e.voice {
            self.t.voices[v]
        } else {
            self.t.voices[v].mix(self.t.bg, 0.45)
        }
    }
}

/// Scroll so layout x `x` is on screen, with some context to the left.
fn scroll_to(e: &mut Editor, x: f32, x0: f32) {
    let width = NOTES_X1 - x0;
    if x < e.view_x + 20.0 || x > e.view_x + width - 60.0 {
        e.view_x = (x - width * 0.25).max(0.0);
    }
}

pub fn draw(e: &mut Editor, c: &mut Canvas) {
    let m = Metrics::new(e);
    clamp_help_scroll(e, &m);
    let g = Geo::new(e, &m);
    let lay = Layout::new(e, &g);
    let cursor_tick = e.cursor_tick();
    let playhead = e.playhead();
    let x0 = match g.staff {
        Some(Staves { sp, .. }) => {
            let max_acc = std::iter::once(e.score.key_fifths)
                .chain(e.score.bar_changes.iter().map(|c| c.settings.key_fifths))
                .map(|k| k.unsigned_abs())
                .max()
                .unwrap_or(0);
            // clef (4 sp) + key + time signature (2.4 sp) + room for accidentals before the first note
            STAFF_X0 + sp * (4.0 + 0.6 + 2.4 + 2.2) + max_acc as f32 * sp * 1.1
        }
        None => {
            let (_, gap, _) = g.tab.unwrap();
            STAFF_X0 + 40.0 + 2.3 * gap
        }
    };
    scroll_to(e, lay.x(playhead.unwrap_or(cursor_tick as f64)), x0);
    let fing = e.mode.shows_tab().then(|| e.fingering().clone());
    let issues = e.issues().to_vec();
    let advice = e.score.exercise.solve.then(|| e.advice());
    let f = Frame { e, t: e.theme(), m, x0, lay, g, fing, issues };
    let t = f.t;

    c.clear(t.bg);
    draw_header(&f, c);
    draw_cursor(&f, c);
    if f.g.staff.is_some() {
        draw_staves(&f, c);
    }
    if f.g.tab.is_some() {
        draw_tab_lines(&f, c);
    }
    draw_barlines(&f, c);
    draw_chord_line(&f, c, cursor_tick);
    draw_intervals(&f, c);
    // inactive voices first, active voice on top
    let shown = |v: &usize| !f.e.hidden[*v];
    for v in (0..4).filter(|&v| v != f.e.voice).chain([f.e.voice]).filter(shown) {
        if f.g.staff.is_some() {
            draw_voice(&f, c, v);
        }
        if f.g.tab.is_some() {
            draw_tab_voice(&f, c, v);
        }
    }
    if let Some(ph) = playhead {
        let (top, bottom) = f.g.band();
        c.rect(f.sx(ph) - 1.0, top, 3.0, bottom - top, t.ink);
    }
    if let Some(a) = advice {
        draw_advice(&f, c, &a);
    }
    draw_status(&f, c);
    if f.e.settings.is_some() {
        draw_settings(f.e, c, &f.m);
    }
    if f.e.chord_panel.open {
        draw_chord_panel(f.e, c, &f.m);
    }
    if f.e.browser.is_some() {
        draw_browser(f.e, c, &f.m);
    }
    if f.e.tools.is_some() {
        draw_tools(f.e, c, &f.m);
    }
    draw_learn(&f, c);
}

/// Split text into lines that fit `width`.
fn wrap(c: &mut Canvas, px: f32, width: f32, text: &str) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let last = lines.last_mut().unwrap();
        let longer = if last.is_empty() { word.to_string() } else { format!("{last} {word}") };
        if last.is_empty() || width_ui_with_music(c, px, &longer) <= width {
            *last = longer;
        } else {
            lines.push(word.to_string());
        }
    }
    lines
}

/// Solve mode: the mistake at the cursor and how to fix it, between score and status bar.
fn draw_advice(f: &Frame, c: &mut Canvas, a: &Advice) {
    let (t, m) = (f.t, &f.m);
    let y0 = m.score_y;
    let w = SCREEN_W as f32;
    let h = m.learn_y.unwrap_or(m.status_y) - y0;
    let col = match a.error {
        Some(true) => t.warn,
        Some(false) => t.caution,
        None => t.accent,
    };
    c.rect(0.0, y0, w, h, t.bg.mix(t.panel, 0.6));
    c.rect(0.0, y0, w, 3.0, col);
    let mut y = y0 + 10.0;
    draw_ui_with_music(c, 24.0, y, m.px, col, &a.title);
    let lines = wrap(c, m.px, w - 48.0, &a.text);
    for (i, line) in lines.iter().take(m.solve_lines).enumerate() {
        y += m.line_h;
        let cut = i + 1 == m.solve_lines && lines.len() > m.solve_lines;
        draw_ui_with_music(c, 24.0, y, m.px, t.ink, &if cut { format!("{line} ...") } else { line.clone() });
    }
}

/// Learn mode: the last button and what it did.
fn draw_learn(f: &Frame, c: &mut Canvas) {
    let (t, m) = (f.t, &f.m);
    let Some(y0) = m.learn_y else { return };
    let w = SCREEN_W as f32;
    c.rect(0.0, y0, w, m.line_h + 16.0, t.accent);
    let y = y0 + 10.0;
    let (name, text) = match &f.e.callout {
        Some((b, text)) => (button_name(*b), text.as_str()),
        None => ("Learn mode", "press any button to see what it does"),
    };
    let nw = ui_bold().measure(m.px, name);
    c.rect(16.0, y - 4.0, nw + 24.0, m.line_h + 4.0, t.bg);
    c.draw_text(ui_bold(), m.px, 28.0, y, t.ink, name);
    draw_ui_with_music(c, nw + 56.0, y, m.px, t.bg, text);
}

fn music_px(sp: f32) -> f32 {
    4.0 * sp
}

fn draw_staves(f: &Frame, c: &mut Canvas) {
    let t = f.t;
    let st = f.g.staff.unwrap();
    let sp = st.sp;
    let x1 = SCREEN_W as f32 - 16.0;
    for staff in st.all() {
        for i in 0..5 {
            let y = staff.bottom - i as f32 * sp;
            c.line(STAFF_X0, y, x1, y, (LINE_T * sp).max(1.5), t.line);
        }
    }
    c.line(STAFF_X0, st.top(), STAFF_X0, st.bottom(), 2.0, t.ink);
    if st.lower.is_some() {
        c.rect(STAFF_X0 - 10.0, st.top(), 4.0, st.bottom() - st.top(), t.ink);
    }

    let mpx = music_px(sp);
    for staff in st.all() {
        c.glyph(music(), mpx, STAFF_X0 + 0.6 * sp, staff.y(sp, staff.clef_step), t.ink, staff.clef);
    }

    // key and time signature of the first visible bar
    let first = f.e.score.bar_at(f.lay.tick_at(f.e.view_x));
    let bs = first.settings;
    let acc_x = STAFF_X0 + 4.0 * sp;
    draw_key_signature(f, c, bs.key_fifths, acc_x, sp);
    let ts_x = acc_x + bs.key_fifths.unsigned_abs() as f32 * 1.1 * sp + 0.6 * sp;
    for staff in st.all() {
        draw_time_digits(c, ts_x, staff.bottom - 3.0 * sp, sp, bs.beats_per_bar, t.ink);
        draw_time_digits(c, ts_x, staff.bottom - sp, sp, bs.beat_unit, t.ink);
    }
}

/// Time signature number (may have two digits) centred on a staff line.
fn draw_time_digits(c: &mut Canvas, x: f32, y: f32, sp: f32, n: u32, col: Rgb) {
    let mpx = music_px(sp);
    let digits: Vec<char> = n.to_string().chars().map(|d| char::from_u32(TIME_SIG_0 + d.to_digit(10).unwrap()).unwrap()).collect();
    let w: f32 = digits.iter().map(|&d| music().glyph_box(d, mpx).2).sum();
    let mut px = x + (1.8 * sp - w) / 2.0;
    for d in digits {
        c.glyph(music(), mpx, px, y, col, d);
        px += music().glyph_box(d, mpx).2 + 1.0;
    }
}

/// Sharps or flats on both staves, in the standard order and positions.
fn draw_key_signature(f: &Frame, c: &mut Canvas, fifths: i8, x: f32, sp: f32) {
    let t = f.t;
    const SHARP_STEPS: [i32; 7] = [10, 7, 11, 8, 5, 9, 6]; // treble: F5 C5 G5 D5 A4 E5 B4
    const FLAT_STEPS: [i32; 7] = [6, 9, 5, 8, 4, 7, 3]; // treble: B4 E5 A4 D5 G4 C5 F4
    let (steps, sym) = if fifths >= 0 { (SHARP_STEPS, SHARP) } else { (FLAT_STEPS, FLAT) };
    let mpx = music_px(sp);
    for (i, &step) in steps.iter().take(fifths.unsigned_abs().min(7) as usize).enumerate() {
        let ax = x + i as f32 * 1.1 * sp;
        let st = f.g.staff.unwrap();
        for staff in st.all() {
            c.glyph(music(), mpx, ax, staff.y(sp, step + staff.key_offset), t.ink, sym);
        }
    }
}

fn draw_tab_lines(f: &Frame, c: &mut Canvas) {
    let t = f.t;
    let (top, gap, num_px) = f.g.tab.unwrap();
    let x1 = SCREEN_W as f32 - 16.0;
    let label_px = (num_px * 0.8).max(16.0);
    let lx = STAFF_X0 + (label_px * 1.4).max(40.0);
    for s in 0..6u8 {
        let y = f.g.string_y(s);
        c.line(lx, y, x1, y, 1.5, t.line);
        let midi = f.e.score.tuning.get(s as usize).copied().unwrap_or(40);
        c.draw_text(ui(), label_px, STAFF_X0, y - label_px * 0.55, t.dim, pitch_class_name(midi));
    }
    c.line(lx, top, lx, top + 5.0 * gap, 2.0, t.ink);
    if f.g.staff.is_none() {
        draw_beat_ruler(f, c, lx);
        // "TAB" written downwards, like a clef
        let px = gap * 0.8;
        for (i, ch) in ["T", "A", "B"].iter().enumerate() {
            let y = top + 0.3 * gap + i as f32 * 1.5 * gap;
            c.draw_text_aligned(ui_bold(), px, lx + gap, y, Align::Center, t.ink, ch);
        }
    }
}

/// Tab only: a line above the strings with a tick on every beat (from the bar's time
/// signature), so the room each beat takes is visible. Bar starts get a longer tick.
fn draw_beat_ruler(f: &Frame, c: &mut Canvas, x_start: f32) {
    let t = f.t;
    let (top, gap, _) = f.g.tab.unwrap();
    let y = top - 0.85 * gap;
    let (beat_h, bar_h) = (0.28 * gap, 0.55 * gap);
    let x_end = SCREEN_W as f32 - 16.0;
    c.line(x_start, y, x_end, y, 1.5, t.line);
    let score = &f.e.score;
    let first = score.bar_at(f.lay.tick_at(f.e.view_x)).index;
    for i in first.. {
        let bar = score.bar(i);
        let bs = bar.settings;
        let beat = crate::model::Dur::from_beat_unit(bs.beat_unit).ticks().max(1);
        let start_x = f.sx(bar.start as f64);
        if start_x > x_end {
            break;
        }
        for k in 0..bs.beats_per_bar {
            // the bar's first tick sits on the barline, the others where their beat's notes go
            let x = if k == 0 { start_x - BAR_PAD * f.g.h * 0.75 } else { f.sx((bar.start + k * beat) as f64) };
            if x < x_start || x > x_end {
                continue;
            }
            let (h, col, w) = if k == 0 { (bar_h, t.ink, 2.0) } else { (beat_h, t.dim, 2.0) };
            c.line(x, y, x, y + h, w, col);
        }
    }
}

fn draw_barlines(f: &Frame, c: &mut Canvas) {
    let t = f.t;
    let (top, bottom) = f.g.system();
    let score = &f.e.score;
    let first = score.bar_at(f.lay.tick_at(f.e.view_x)).index;
    for i in first.max(1).. {
        let bar = score.bar(i);
        let x = f.sx(bar.start as f64) - BAR_PAD * f.g.h * 0.75;
        if x > NOTES_X1 + 20.0 {
            break;
        }
        if x < f.x0 - 30.0 {
            continue;
        }
        match (f.g.staff, f.g.tab) {
            // gap between bass staff and tab stays open
            (Some(st), Some((tt, _, _))) => {
                c.line(x, top, x, st.bottom(), 2.0, t.ink);
                c.line(x, tt, x, bottom, 2.0, t.ink);
            }
            _ => c.line(x, top, x, bottom, 2.0, t.ink),
        }
        let label_y = f.g.label_y;
        let nw = c.draw_text(ui(), f.m.px, x + 5.0, label_y, t.dim, &(i + 1).to_string());
        // time signature / key change at this bar
        let prev = score.settings_at(i - 1);
        let now = bar.settings;
        let mut label = String::new();
        if (now.beats_per_bar, now.beat_unit) != (prev.beats_per_bar, prev.beat_unit) {
            label.push_str(&format!("{}/{}  ", now.beats_per_bar, now.beat_unit));
        }
        if now.key_fifths != prev.key_fifths {
            label.push_str(key_name(now.key_fifths).split(" /").next().unwrap_or(""));
        }
        if !label.is_empty() {
            // time signature / key change: next to the bar number
            draw_ui_with_music(c, x + 5.0 + nw + 12.0, label_y, f.m.px, t.accent, label.trim());
        }
    }
}

fn draw_cursor(f: &Frame, c: &mut Canvas) {
    let (tick, end) = f.band_ticks();
    let h = f.g.h;
    let left = f.sx(tick as f64) - 22.0 * h;
    let w = (f.sx(end as f64) - left - 16.0 * h).max(44.0 * h);
    // a long selection can start left of the screen: keep the clef clear
    let x = left.max(f.x0 - 40.0);
    let w = w - (x - left);
    if w <= 0.0 {
        return;
    }
    let col = f.band();
    let (top, bottom) = f.g.band();
    c.rect(x, top, w, bottom - top, col);
}

/// Written steps of the ledger lines a written step needs.
fn ledger_steps(staff: &Staff, step: i32) -> Vec<i32> {
    let bottom = staff.bottom_step;
    let top = bottom + 8;
    let mut out = Vec::new();
    let mut s = bottom - 2;
    while s >= step {
        out.push(s);
        s -= 2;
    }
    let mut s = top + 2;
    while s <= step {
        out.push(s);
        s += 2;
    }
    out
}

fn draw_voice(f: &Frame, c: &mut Canvas, v: usize) {
    let color = f.color(v);
    let mut tick = 0u32;
    for (i, n) in f.e.score.voices[v].notes.iter().enumerate() {
        let start = tick;
        tick += n.ticks();
        let x = f.sx(start as f64);
        if !f.visible(x) {
            continue;
        }
        let selected = f.is_selected(v, i, start);
        let unplayable = f.fing.as_ref().is_some_and(|fg| fg.is_unplayable(v, i));
        let mark = f.mark(v, i).or(unplayable.then_some(f.t.warn));
        match n.step {
            Some(step) => draw_note(f, c, v, n, step, x, color, selected, mark),
            None => draw_rest(f, c, v, n, x, color, selected, mark),
        }
    }
}

/// `x` is the centre of the notehead.
#[allow(clippy::too_many_arguments)]
fn draw_note(f: &Frame, c: &mut Canvas, v: usize, n: &Note, step: i32, x: f32, color: Rgb, selected: bool, mark: Option<Rgb>) {
    let t = f.t;
    let st = f.g.staff.unwrap();
    let sp = st.sp;
    let mpx = music_px(sp);
    let stem_up = v.is_multiple_of(2); // S and T up, A and B down
    let staff = st.for_step(step);
    let written = step + staff.shift;
    let y = staff.y(sp, written);
    let (head, w) = match n.dur {
        Dur::Whole => (HEAD_WHOLE, WHOLE_W * sp),
        Dur::Half => (HEAD_HALF, HEAD_W * sp),
        _ => (HEAD_BLACK, HEAD_W * sp),
    };
    let left = x - w / 2.0;

    for ls in ledger_steps(staff, written) {
        let ly = staff.y(sp, ls);
        c.line(left - LEDGER_EXT * sp, ly, left + w + LEDGER_EXT * sp, ly, (LEDGER_T * sp).max(1.5), color);
    }
    if let Some(col) = mark {
        c.ellipse(x, y, w * 0.95, sp * 0.95, 0.0, col, Some(if selected { (sp * 0.22).max(2.5) } else { 2.5 }));
    } else if selected {
        c.ellipse(x, y, w * 0.95, sp * 0.95, 0.0, t.ink, Some(2.0));
    }
    c.glyph(music(), mpx, left, y, color, head);

    if n.dur != Dur::Whole {
        let t = (STEM_T * sp).max(2.0);
        let (sx, sy0, sy1) = if stem_up {
            (left + w - t / 2.0, y - STEM_Y * sp, y - STEM_LEN * sp)
        } else {
            (left + t / 2.0, y + STEM_Y * sp, y + STEM_LEN * sp)
        };
        c.line(sx, sy0, sx, sy1, t, color);
        let flag = match (n.dur, stem_up) {
            (Dur::Eighth, true) => Some(FLAG_8_UP),
            (Dur::Eighth, false) => Some(FLAG_8_DOWN),
            (Dur::Sixteenth, true) => Some(FLAG_16_UP),
            (Dur::Sixteenth, false) => Some(FLAG_16_DOWN),
            _ => None,
        };
        if let Some(fl) = flag {
            c.glyph(music(), mpx, sx - t / 2.0, sy1, color, fl);
        }
    }
    if n.dotted {
        // dots sit in a space: notes on a line move the dot half a space away from the stem
        let on_line = (written - staff.bottom_step).rem_euclid(2) == 0;
        let dy = if on_line { if stem_up { -sp / 2.0 } else { sp / 2.0 } } else { 0.0 };
        c.glyph(music(), mpx, left + w + 0.3 * sp, y + dy, color, DOT);
    }
    if let Some(a) = n.alter {
        let sym = match a {
            1 => SHARP,
            -1 => FLAT,
            _ => NATURAL,
        };
        let aw = music().glyph_box(sym, mpx).2;
        c.glyph(music(), mpx, left - aw - 0.25 * sp, y, color, sym);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_rest(f: &Frame, c: &mut Canvas, v: usize, n: &Note, x: f32, color: Rgb, selected: bool, mark: Option<Rgb>) {
    let t = f.t;
    let st = f.g.staff.unwrap();
    let sp = st.sp;
    let mpx = music_px(sp);
    let mid = st.for_voice(v).bottom - 2.0 * sp;
    // two staves: upper voice of each staff above the middle line, lower voice below.
    // one staff: S, A, T, B from top to bottom.
    let offset = if st.lower.is_some() {
        if v.is_multiple_of(2) { -1.0 } else { 1.0 }
    } else {
        [-2.0, -1.0, 1.0, 2.0][v]
    };
    let y = mid + offset * sp;
    let (glyph, y) = match n.dur {
        Dur::Whole => (REST_WHOLE, y - sp), // hangs from the line above
        Dur::Half => (REST_HALF, y),
        Dur::Quarter => (REST_QUARTER, y),
        Dur::Eighth => (REST_8, y),
        Dur::Sixteenth => (REST_16, y),
    };
    let (bx, by, bw, bh) = music().glyph_box(glyph, mpx);
    let left = x - bw / 2.0 - bx;
    if selected || mark.is_some() {
        let col = mark.unwrap_or(t.ink);
        c.rect(left + bx - 5.0, y + by - 5.0, bw + 10.0, 2.0, col);
        c.rect(left + bx - 5.0, y + by + bh + 3.0, bw + 10.0, 2.0, col);
    }
    c.glyph(music(), mpx, left, y, color, glyph);
    if n.dotted {
        c.glyph(music(), mpx, left + bx + bw + 0.3 * sp, y - sp / 2.0, color, DOT);
    }
}

fn draw_tab_voice(f: &Frame, c: &mut Canvas, v: usize) {
    let t = f.t;
    let Some(fing) = &f.fing else { return };
    let (top, gap, num_px) = f.g.tab.unwrap();
    let color = f.color(v);
    let font = ui_bold();
    let th = num_px * 0.72; // digit height
    let mut tick = 0u32;
    for (i, n) in f.e.score.voices[v].notes.iter().enumerate() {
        let start = tick;
        tick += n.ticks();
        let x = f.sx(start as f64);
        if !f.visible(x) || n.step.is_none() {
            continue;
        }
        let selected = f.is_selected(v, i, start);
        let (label, y, col) = match fing.get(v, i) {
            Some(p) => (p.fret.to_string(), f.g.string_y(p.string), color),
            // could not place: red x on the outer string of the voice's side
            None => ("x".to_string(), f.g.string_y(if v < 2 { 5 } else { 0 }), t.warn),
        };
        let w = font.measure(num_px, &label);
        if fing.get(v, i).is_some() {
            // sustain line along the string, in the voice colour
            let end_x = f.sx(tick as f64) - 16.0;
            if end_x > x + w / 2.0 + 8.0 {
                c.line(x + w / 2.0 + 6.0, y, end_x, y, 3.0, color.mix(t.bg, 0.55));
            }
            if n.string.is_some() {
                // string chosen by hand
                c.circle(x + w / 2.0 + 6.0, y - th / 2.0 - 4.0, 3.5, t.ink);
            }
        }
        let (bx, by, bw, bh) = (x - w / 2.0 - 5.0, y - th / 2.0 - 5.0, w + 10.0, th + 10.0);
        if selected {
            c.rect(bx - 2.0, by - 2.0, bw + 4.0, bh + 4.0, t.ink);
        }
        // hide the string line behind the number, in the colour behind it
        let (from, to) = f.band_ticks();
        let in_band = (from..to).contains(&start);
        c.rect(bx, by, bw, bh, if in_band { f.band() } else { t.bg });
        // centre the digits on the string line
        let ascent = font.ascent(num_px);
        c.draw_text(font, num_px, x - w / 2.0, y + th / 2.0 - ascent, col, &label);
        if let Some(col) = f.mark(v, i) {
            c.rect(bx, by + bh, bw, 4.0, col);
        }
    }
    // stretched hand shapes: orange bar under the tab
    if v == f.e.voice {
        for &st in &fing.stretch {
            let x = f.sx(st as f64);
            if f.visible(x) {
                c.rect(x - 14.0, top + 5.0 * gap + 14.0, 28.0, 6.0, t.caution);
            }
        }
    }
}

const METRONOME_QUARTER: char = '\u{ECA5}';

/// Music symbol (Bravura glyph, size factor, lift above baseline in px units) for a UI char.
fn music_sub(ch: char) -> Option<(char, f32, f32)> {
    match ch {
        '\u{266F}' => Some((SHARP, 1.1, 0.32)),
        '\u{266D}' => Some((FLAT, 1.1, 0.32)),
        '\u{266E}' => Some((NATURAL, 1.1, 0.32)),
        '\u{2669}' => Some((METRONOME_QUARTER, 0.9, 0.0)),
        _ => None,
    }
}

/// UI text where ♯ ♭ ♮ ♩ are drawn with Bravura (the UI font has no such glyphs).
pub fn draw_ui_with_music(c: &mut Canvas, x: f32, y: f32, px: f32, col: Rgb, s: &str) -> f32 {
    let mut pen = x;
    let baseline = y + ui().ascent(px);
    for ch in s.chars() {
        match music_sub(ch) {
            Some((g, k, lift)) => {
                let mpx = px * k;
                let (bx, _, bw, _) = music().glyph_box(g, mpx);
                c.glyph(music(), mpx, pen + 1.0 - bx, baseline - px * lift, col, g);
                pen += bw + 4.0;
            }
            None => pen += c.draw_text(ui(), px, pen, y, col, &ch.to_string()),
        }
    }
    pen - x
}

/// One piece of text in a bar.
struct Item {
    text: String,
    col: Rgb,
    bold: bool,
    /// Joined to the item before with a space instead of a separator dot.
    joined: bool,
}

fn item(text: impl Into<String>, col: Rgb) -> Item {
    Item { text: text.into(), col, bold: false, joined: false }
}

pub fn width_ui_with_music(c: &mut Canvas, px: f32, s: &str) -> f32 {
    // measure by drawing off screen: keeps one code path for mixed text and music glyphs
    draw_ui_with_music(c, -10_000.0, -10_000.0, px, Rgb(0, 0, 0), s)
}

/// Draw items left to right with separators; items that do not fit before `max_x` are left out.
fn draw_items(c: &mut Canvas, m: &Metrics, x: f32, y: f32, max_x: f32, sep_col: Rgb, items: &[Item]) {
    let sep = "  \u{00B7}  ";
    let sep_w = width_ui_with_music(c, m.px, sep);
    let space_w = ui().measure(m.px, "  ");
    let mut x = x;
    let mut first = true;
    for it in items {
        if it.text.is_empty() {
            continue;
        }
        let w = if it.bold { ui_bold().measure(m.px, &it.text) } else { width_ui_with_music(c, m.px, &it.text) };
        let lead = if first { 0.0 } else if it.joined { space_w } else { sep_w };
        if x + lead + w > max_x {
            break;
        }
        if !first && it.joined {
            x += space_w;
        } else if !first {
            x += draw_ui_with_music(c, x, y, m.px, sep_col, sep);
        }
        first = false;
        x += if it.bold { c.draw_text(ui_bold(), m.px, x, y, it.col, &it.text) } else { draw_ui_with_music(c, x, y, m.px, it.col, &it.text) };
    }
}

fn draw_header(f: &Frame, c: &mut Canvas) {
    let (e, t, m) = (f.e, f.t, &f.m);
    c.rect(0.0, 0.0, SCREEN_W as f32, m.header_h, t.panel);
    // song level: title, tempo, length, tuning
    let total = e.score.total_ticks();
    let bars = e.score.bar_at(total.saturating_sub(1)).index + 1;
    let secs = (total as f64 * 60.0 / (e.score.tempo as f64 * crate::model::TPQ as f64)).round() as u32;
    let items = [
        Item { text: e.score.title.clone(), col: t.ink, bold: true, joined: false },
        item(format!("\u{2669} = {}", e.score.tempo), t.dim),
        item(format!("{} bar{}  {}:{:02}", bars, if bars == 1 { "" } else { "s" }, secs / 60, secs % 60), t.dim),
        item(format!("Guitar: {}", crate::model::tuning_name(&e.score.tuning)), t.dim),
    ];
    draw_items(c, m, 24.0, m.text_y, SCREEN_W as f32 - 24.0, t.line, &items);
}

fn draw_status(f: &Frame, c: &mut Canvas) {
    let (e, t, m) = (f.e, f.t, &f.m);
    let y0 = m.status_y;
    c.rect(0.0, y0, SCREEN_W as f32, SCREEN_H as f32 - y0, t.panel);
    let y1 = y0 + 10.0;
    let max_x = SCREEN_W as f32 - 24.0;

    // the current note
    let v = e.voice;
    let note = match e.current() {
        Some(n) => {
            let pitch = match n.step {
                Some(s) => {
                    let acc = match n.alter {
                        Some(1) => "\u{266F}",
                        Some(-1) => "\u{266D}",
                        Some(0) => "\u{266E}",
                        _ => "",
                    };
                    let name = step_name(s);
                    let (letter, octave) = name.split_at(1);
                    format!("{letter}{acc}{octave}")
                }
                None => "rest".into(),
            };
            format!("{} {}{}", pitch, n.dur.name(), if n.dotted { " dotted" } else { "" })
        }
        None => "no notes yet".into(),
    };
    let tabinfo = match (&f.fing, e.current().and_then(|n| n.step)) {
        (Some(fing), Some(_)) => match fing.get(v, e.cursor[v]) {
            Some(p) => item(
                format!(
                    "string {} fret {}{}",
                    6 - p.string,
                    p.fret,
                    if e.current().is_some_and(|n| n.string.is_some()) { " (set)" } else { "" }
                ),
                t.ink,
            ),
            None => item("not playable", t.warn),
        },
        _ => item("", t.ink),
    };
    let new_len = e.new_note_len(v, e.cursor_tick());
    // the bar the cursor is in
    let bs = e.score.bar_at(e.cursor_tick()).settings;
    let ex = &e.score.exercise;
    let key = if ex.solve {
        format!("{} {}", crate::counterpoint::tonic_name(bs.key_fifths, ex.mode), ex.mode.name())
    } else {
        key_name(bs.key_fifths)
    };
    let line = [
        Item { text: VOICE_NAMES[v].into(), col: t.voices[v], bold: true, joined: false },
        Item { joined: true, ..item(if e.score.exercise.solve && v == e.score.exercise.cantus { "(cantus)" } else { "" }, t.dim) },
        Item { joined: true, ..item(note, t.ink) },
        tabinfo,
        item(format!("{}/{}", bs.beats_per_bar, bs.beat_unit), t.dim),
        item(key, t.dim),
        item(format!("new notes {}{}", new_len.0.name(), if new_len.1 { " dotted" } else { "" }), t.dim),
    ];
    if e.selection.is_some() {
        // what the buttons do now
        let mut items = vec![Item { text: e.selection_text(), col: t.accent, bold: true, joined: false }];
        items.extend(["A copy", "B cut", "X clear", "Y tools", "Start play", "Up/Down move"].map(|s| item(s, t.ink)));
        draw_items(c, m, 24.0, y1, max_x, t.line, &items);
    } else if e.select_held {
        let items = ["Left/Right select", "X bar", "A paste", "B undo", "Y tools", "Up/Down octave"].map(|s| item(s, t.ink));
        draw_items(c, m, 24.0, y1, max_x, t.line, &items);
    } else {
        draw_items(c, m, 24.0, y1, max_x, t.line, &line);
    }

    if !e.message.is_empty() {
        let w = ui_bold().measure(m.px, &e.message);
        c.rect(SCREEN_W as f32 - w - 44.0, y1 - 4.0, w + 44.0, m.line_h, t.panel);
        c.draw_text(ui_bold(), m.px, SCREEN_W as f32 - w - 24.0, y1, t.accent, &e.message);
    }
}

/// Draws the dialog frame and title; returns the y range for its list.
fn draw_dialog(c: &mut Canvas, t: &Theme, m: &Metrics, title: &str, hint: &str) -> (f32, f32) {
    let (x, y, w, h) = m.dialog();
    c.rect(x - 3.0, y - 3.0, w + 6.0, h + 6.0, t.line);
    c.rect(x, y, w, h, t.panel);
    c.draw_text(ui_bold(), m.px, x + 28.0, y + 16.0, t.ink, title);
    c.draw_text_aligned(ui(), m.px, x + w - 28.0, y + 16.0, Align::Right, t.dim, hint);
    (y + 16.0 + m.line_h + 12.0, y + h - 12.0)
}

/// Scroll offset that keeps the span (top, bottom) of a list of height `content` inside `avail`.
fn scroll_for(content: f32, avail: f32, top: f32, bottom: f32) -> f32 {
    let centre = (top + bottom) / 2.0 - avail / 2.0;
    centre.clamp(0.0, (content - avail).max(0.0))
}

fn draw_settings(e: &Editor, c: &mut Canvas, m: &Metrics) {
    let Some(st) = &e.settings else { return };
    let t = e.theme();
    if st.help {
        return draw_help(e, c, m);
    }
    let (x, _, w, _) = m.dialog();
    let editing = st.title_pos.is_some();
    let hint = if editing {
        "Up/Down letter  Left/Right move  B delete  A done"
    } else if st.page == Page::Home {
        "A open  B close"
    } else {
        "B back  FN1 close"
    };
    let title = match st.page {
        Page::KeyTime => format!("Key and time, bar {} on", st.bar + 1),
        p => p.name().to_string(),
    };
    let title = if editing { "Title".to_string() } else { title };
    let (list_top, bottom) = draw_dialog(c, t, m, &title, hint);
    // a line about the selected row, or the message of the last action
    let foot_y = bottom - m.line_h;
    let list_bottom = foot_y - 14.0;
    c.line(x + 28.0, foot_y - 8.0, x + w - 28.0, foot_y - 8.0, 2.0, t.line);
    let (foot, foot_col) = if e.message.is_empty() { (st.row().hint(), t.dim) } else { (e.message.as_str(), t.accent) };
    if let Some(line) = wrap(c, m.px, w - 56.0, foot).first() {
        draw_ui_with_music(c, x + 28.0, foot_y, m.px, foot_col, line);
    }

    // scroll so the selected row is visible (only needed with large text)
    let rows = st.page.rows();
    let row_h = m.line_h + if st.page == Page::Home { 8.0 } else { 6.0 };
    let items: Vec<(f32, Row)> = rows.iter().enumerate().map(|(i, &r)| (i as f32 * row_h, r)).collect();
    let y = rows.len() as f32 * row_h;
    let avail = list_bottom - list_top;
    let sel_y = st.row as f32 * row_h;
    // scroll by whole items, so no row is cut off at the top
    let want = scroll_for(y, avail, sel_y, sel_y + row_h);
    let mut scroll = items.iter().map(|it| it.0).find(|&iy| iy >= want - 0.5).unwrap_or(0.0);
    if sel_y + row_h - scroll > avail {
        scroll = items.iter().map(|it| it.0).find(|&iy| sel_y + row_h - iy <= avail).unwrap_or(sel_y);
    }

    let label_w = rows.iter().map(|r| ui().measure(m.px, r.label())).fold(0.0, f32::max);
    let vx = x + 44.0 + label_w + m.px * 1.2;
    let arrow_w = m.px;
    for (i, (iy, row)) in items.into_iter().enumerate() {
        let ry = list_top + iy - scroll;
        if ry < list_top - 1.0 || ry + m.line_h > list_bottom + 1.0 {
            continue;
        }
        let selected = i == st.row;
        if selected {
            c.rect(x + 16.0, ry - 4.0, w - 32.0, m.line_h, t.bg.mix(t.voices[2], 0.28));
        }
        c.draw_text(ui(), m.px, x + 44.0, ry, if selected { t.ink } else { t.dim }, row.label());
        let value = e.setting_value(row);
        if matches!(row, Row::Page(_) | Row::Chords | Row::Tools) {
            // opens a page: a summary, and an arrow at the right
            draw_ui_with_music(c, vx + arrow_w, ry, m.px, if selected { t.ink } else { t.dim }, &value);
            c.draw_text_aligned(ui_bold(), m.px, x + w - 32.0, ry, Align::Right, t.accent, "\u{203A}");
        } else if selected && row.is_action() {
            draw_ui_with_music(c, vx + arrow_w, ry, m.px, t.accent, &value);
        } else if selected && !editing {
            c.draw_text(ui_bold(), m.px, vx, ry, t.accent, "\u{2039}");
            let vw = draw_ui_with_music(c, vx + arrow_w, ry, m.px, t.ink, &value);
            c.draw_text(ui_bold(), m.px, vx + arrow_w * 1.5 + vw, ry, t.accent, "\u{203A}");
        } else {
            draw_ui_with_music(c, vx + arrow_w, ry, m.px, t.ink, &value);
        }
        if let (true, Some(pos)) = (selected, st.title_pos) {
            // underline the letter being edited
            let before: String = value.chars().take(pos).collect();
            let cur: String = value.chars().nth(pos).map(String::from).unwrap_or_default();
            let ux = vx + arrow_w + ui().measure(m.px, &before);
            let uw = ui().measure(m.px, &cur).max(10.0);
            c.rect(ux, ry + m.px * 1.1, uw, 4.0, t.voices[0]);
        }
    }
    draw_scroll_marks(c, t, x + w, list_top, list_bottom, scroll > 0.5, scroll + avail < y - 0.5);
}

/// The tools panel: what each tool does to the selection.
fn draw_tools(e: &Editor, c: &mut Canvas, m: &Metrics) {
    let Some(sel) = e.tools else { return };
    let t = e.theme();
    let (x, _, w, _) = m.dialog();
    let (top, bottom) = draw_dialog(c, t, m, &format!("Tools for {}", e.selection_text()), "A do it  B back");
    let foot_y = bottom - m.line_h;
    let list_bottom = foot_y - 14.0;
    c.line(x + 28.0, foot_y - 8.0, x + w - 28.0, foot_y - 8.0, 2.0, t.line);
    if let Some(line) = wrap(c, m.px, w - 56.0, Tool::ALL[sel].hint()).first() {
        draw_ui_with_music(c, x + 28.0, foot_y, m.px, t.dim, line);
    }
    let row_h = m.line_h + 2.0;
    let visible = (((list_bottom - top) / row_h).floor() as usize).clamp(1, Tool::ALL.len());
    let first = sel.saturating_sub(visible / 2).min(Tool::ALL.len() - visible);
    for (k, tool) in Tool::ALL.iter().enumerate().skip(first).take(visible) {
        let y = top + (k - first) as f32 * row_h;
        if k == sel {
            c.rect(x + 16.0, y - 4.0, w - 32.0, m.line_h, t.bg.mix(t.voices[2], 0.28));
        }
        c.draw_text(ui(), m.px, x + 44.0, y, if k == sel { t.ink } else { t.ink.mix(t.dim, 0.5) }, tool.label());
        c.draw_text_aligned(ui(), m.px, x + w - 44.0, y, Align::Right, t.dim, tool.keys());
    }
    draw_scroll_marks(c, t, x + w, top, list_bottom, first > 0, first + visible < Tool::ALL.len());
}

/// Small arrows at the dialog's right edge when the list continues above or below.
fn draw_scroll_marks(c: &mut Canvas, t: &Theme, right: f32, top: f32, bottom: f32, up: bool, down: bool) {
    let ax = right - 18.0;
    // small triangles drawn line by line (the UI font has no arrow glyphs)
    for i in 0..9 {
        let half = i as f32;
        if up {
            c.rect(ax - half, top + i as f32, 2.0 * half + 1.0, 1.0, t.accent);
        }
        if down {
            c.rect(ax - half, bottom - i as f32, 2.0 * half + 1.0, 1.0, t.accent);
        }
    }
}

/// Button, action and desktop key for the controls page.
const CONTROLS: [(&str, &str, &str); 22] = [
    ("Left / Right", "previous / next note", "arrows"),
    ("Up / Down", "note up / down (half steps or in key)", "arrows"),
    ("A", "add a note", "L"),
    ("B", "delete the note", "K"),
    ("X", "sharp / flat / natural", "I"),
    ("Y", "dot", "J"),
    ("L1 / R1", "previous / next voice", "Q / E"),
    ("L2 / R2", "shorter / longer", "1 / 3"),
    ("Select", "note / rest", "Shift"),
    ("Hold Select", "and press:", ""),
    ("  + L / R", "select notes", ""),
    ("  + X", "select the bar", ""),
    ("  + R1 / L1", "all voices / one voice", ""),
    ("  + A / B", "paste / undo", ""),
    ("  + Y", "tools: copy, invert ...", ""),
    ("  + Up / Dn", "octave up / down", ""),
    ("Start", "play / stop", "Enter"),
    ("FN1 / Menu+X", "menu", "Tab"),
    ("FN2 / Menu+Y", "guitar string (tab views)", "O"),
    ("", "next mistake (solve mode)", ""),
    ("Menu", "save and quit", "Esc"),
    ("", "true size window (desktop)", "T"),
];

fn help_rows(e: &Editor) -> Vec<(&'static str, &'static str, &'static str)> {
    CONTROLS.iter().copied().filter(|r| e.desktop_keys || r.2 != "T").collect()
}

/// How many controls rows fit on the page.
fn help_visible(m: &Metrics) -> usize {
    let (_, y, _, h) = m.dialog();
    let list = (y + h - 12.0) - (y + 16.0 + m.line_h + 12.0) - m.line_h; // minus the column heads
    (list / help_row_h(m)).floor().max(1.0) as usize
}

fn help_row_h(m: &Metrics) -> f32 {
    (m.line_h * 0.88).round()
}

/// Keep the controls page scroll within what can scroll.
fn clamp_help_scroll(e: &mut Editor, m: &Metrics) {
    let max = help_rows(e).len().saturating_sub(help_visible(m));
    if let Some(s) = &mut e.settings {
        s.help_scroll = s.help_scroll.min(max);
    }
}

fn draw_help(e: &Editor, c: &mut Canvas, m: &Metrics) {
    let t = e.theme();
    let (x, _, w, _) = m.dialog();
    let rows = help_rows(e);
    let visible = help_visible(m);
    let hint = if rows.len() > visible { "Up/Down scroll  B close" } else { "B close" };
    let (list_top, list_bottom) = draw_dialog(c, t, m, "All buttons", hint);
    let right = x + w - 28.0;
    let button_w = rows.iter().map(|r| ui_bold().measure(m.px, r.0)).fold(ui_bold().measure(m.px, "Button"), f32::max);
    let ax = x + 28.0 + button_w + m.px;

    let mut ry = list_top;
    c.draw_text(ui_bold(), m.px, x + 28.0, ry, t.accent, "Button");
    if e.desktop_keys {
        c.draw_text_aligned(ui_bold(), m.px, right, ry, Align::Right, t.accent, "Keyboard");
    }
    ry += m.line_h;
    let scroll = e.settings.as_ref().map(|s| s.help_scroll).unwrap_or(0);
    for (button, action, key) in rows.iter().skip(scroll).take(visible) {
        c.draw_text(ui_bold(), m.px, x + 28.0, ry, t.ink, button);
        c.draw_text(ui(), m.px, ax, ry, t.ink, action);
        if e.desktop_keys {
            c.draw_text_aligned(ui(), m.px, right, ry, Align::Right, t.dim, key);
        }
        ry += help_row_h(m);
    }
    draw_scroll_marks(c, t, x + w, list_top + m.line_h, list_bottom, scroll > 0, scroll + visible < rows.len());
}

/// The open screen: one entry per song, title on the first line, dates on the second.
fn draw_browser(e: &Editor, c: &mut Canvas, m: &Metrics) {
    let Some(br) = &e.browser else { return };
    let t = e.theme();
    let hint = match () {
        _ if br.songs.is_empty() => "B back",
        _ if br.confirm => "A delete  B keep",
        _ => "A open  X delete  B back",
    };
    let (x, _, w, _) = m.dialog();
    let (top, bottom) = draw_dialog(c, t, m, "Song library", hint);
    if br.songs.is_empty() {
        c.draw_text(ui(), m.px, x + 28.0, top, t.dim, "No songs yet");
        return;
    }
    let entry_h = 2.0 * m.line_h + 8.0;
    let visible = (((bottom - top) / entry_h).floor() as usize).max(1);
    // keep the selected song in view, a little above the bottom when possible
    let first = br.sel.saturating_sub(visible.saturating_sub(2)).min(br.songs.len().saturating_sub(visible));
    let mut y = top;
    for (i, song) in br.songs.iter().enumerate().skip(first).take(visible) {
        let selected = i == br.sel;
        if selected {
            c.rect(x + 16.0, y - 4.0, w - 32.0, entry_h - 6.0, t.bg.mix(t.voices[2], 0.28));
        }
        let open_now = e.is_open(&song.file);
        let title = if open_now { format!("{}  (open)", song.title) } else { song.title.clone() };
        c.draw_text(ui_bold(), m.px, x + 44.0, y, if selected { t.ink } else { t.ink.mix(t.dim, 0.4) }, &title);
        let dates = format!(
            "created {}  \u{00B7}  updated {}",
            crate::library::format_time(song.created),
            crate::library::format_time(song.updated)
        );
        // the question takes the place of the dates
        let (col, line) = match () {
            _ if selected && br.confirm => (t.warn, "Delete this song for good?"),
            _ if selected && br.failed => (t.warn, "Could not delete this song"),
            _ => (t.dim, dates.as_str()),
        };
        draw_ui_with_music(c, x + 44.0, y + m.line_h, m.px, col, line);
        y += entry_h;
    }
    draw_scroll_marks(c, t, x + w, top, bottom, first > 0, first + visible < br.songs.len());
}

/// Solve mode: interval numbers with the cantus; dissonances stand out.
fn draw_intervals(f: &Frame, c: &mut Canvas) {
    let Some(y) = f.g.interval_y else { return };
    let (score, t) = (&f.e.score, f.t);
    let cantus = score.exercise.cantus;
    // on the cantus itself: the numbers of the first other voice with notes
    let other = (0..4).find(|&v| v != cantus && score.voices[v].notes.iter().any(|n| n.step.is_some()));
    let voice = if f.e.voice != cantus { Some(f.e.voice) } else { other };
    let Some(voice) = voice else { return };
    if STAFF_X0 + ui().measure(f.m.px, "Interval") < f.x0 - 30.0 {
        c.draw_text(ui(), f.m.px, STAFF_X0, y, t.dim, "Interval");
    }
    for (tick, n, consonant) in crate::counterpoint::intervals(score, voice, cantus) {
        let x = f.sx(tick as f64);
        if f.visible(x) {
            let col = if consonant { t.dim } else { t.accent };
            c.draw_text_aligned(ui(), f.m.px, x, y, Align::Center, col, &n.to_string());
        }
    }
}

/// Chord symbols on their own row above the score (or tab), at their ticks.
fn draw_chord_line(f: &Frame, c: &mut Canvas, cursor_tick: u32) {
    let Some(y) = f.g.chord_y else { return };
    let t = f.t;
    let mut last_end = f32::MIN;
    for mark in &f.e.score.chords {
        let x = f.sx(mark.tick as f64) - 4.0;
        if x > NOTES_X1 + 20.0 {
            break;
        }
        if x < f.x0 - 30.0 || x < last_end {
            continue; // off screen, or no room after the previous symbol
        }
        let col = if mark.tick == cursor_tick { t.accent } else { t.ink };
        let w = draw_ui_with_music(c, x, y, f.m.px, col, &crate::chords::display_name(&mark.name));
        last_end = x + w + f.m.px * 0.5;
    }
}

/// Chords screen: filter and insert rows, then a preview of the selected progression.
fn draw_chord_panel(e: &Editor, c: &mut Canvas, m: &Metrics) {
    use crate::chord_panel::{CROWS, CSECTIONS};
    let t = e.theme();
    let p = &e.chord_panel;
    let (x, _, w, _) = m.dialog();
    let key = e.score.bar_at(e.cursor_tick()).settings.key_fifths;
    let title = format!("Chords in {}", key_name(key).split(" (").next().unwrap_or(""));
    let (top, bottom) = draw_dialog(c, t, m, &title, "B back");

    // preview at the bottom: numerals, chords in this key, level and uses
    let preview_h = 3.0 * m.line_h + 16.0;
    let list_bottom = bottom - preview_h;
    let py = list_bottom + 12.0;
    c.rect(x + 16.0, py - 6.0, w - 32.0, 2.0, t.line);
    match p.selected() {
        Some(prog) => {
            let max_x = x + w - 28.0;
            let chords: Vec<String> = prog.chords_in(key).iter().map(|s| crate::chords::display_name(s)).collect();
            let mode = if prog.minor { "minor" } else { "major" };
            let lines = [
                (prog.numerals.to_string(), t.ink, true),
                (chords.join("  "), t.accent, false),
                (format!("{} {} \u{00B7} {}", prog.level.name(), mode, prog.tags), t.dim, false),
            ];
            for (i, (text, col, _bold)) in lines.iter().enumerate() {
                draw_items(c, m, x + 28.0, py + i as f32 * m.line_h, max_x, t.dim, &[item(text.clone(), *col)]);
            }
        }
        None => {
            c.draw_text(ui(), m.px, x + 28.0, py, t.dim, "No progression matches these filters");
        }
    }

    // rows, scrolled so the selected one shows
    let row_h = m.line_h + 2.0;
    let mut items: Vec<(f32, Option<usize>, &str)> = Vec::new();
    let mut y = 0.0;
    for i in 0..CROWS.len() {
        if let Some((_, head)) = CSECTIONS.iter().find(|s| s.0 == i) {
            y += if i == 0 { 0.0 } else { m.px * 0.4 };
            items.push((y, None, head));
            y += m.line_h;
        }
        items.push((y, Some(i), ""));
        y += row_h;
    }
    let avail = list_bottom - top;
    let sel_y = items.iter().find(|it| it.1 == Some(p.row)).map(|it| it.0).unwrap_or(0.0);
    let want = scroll_for(y, avail, sel_y - m.line_h, sel_y + row_h);
    let mut scroll = items.iter().map(|it| it.0).find(|&iy| iy >= want - 0.5).unwrap_or(0.0);
    if sel_y + row_h - scroll > avail {
        scroll = items.iter().map(|it| it.0).find(|&iy| sel_y + row_h - iy <= avail).unwrap_or(sel_y);
    }
    let label_w = CROWS.iter().map(|r| ui().measure(m.px, r.label())).fold(0.0, f32::max);
    let vx = x + 44.0 + label_w + m.px * 1.2;
    let arrow_w = m.px;
    for (iy, row, head) in items {
        let ry = top + iy - scroll;
        if ry < top - 1.0 || ry + m.line_h > list_bottom + 1.0 {
            continue;
        }
        let Some(i) = row else {
            c.draw_text(ui_bold(), m.px, x + 28.0, ry, t.accent, head);
            continue;
        };
        let row = CROWS[i];
        let selected = i == p.row;
        if selected {
            c.rect(x + 16.0, ry - 4.0, w - 32.0, m.line_h, t.bg.mix(t.voices[2], 0.28));
        }
        c.draw_text(ui(), m.px, x + 44.0, ry, if selected { t.ink } else { t.dim }, row.label());
        let value = e.chord_value(row);
        if selected && row.is_action() {
            draw_ui_with_music(c, vx + arrow_w, ry, m.px, t.accent, &value);
        } else if selected {
            c.draw_text(ui_bold(), m.px, vx, ry, t.accent, "\u{2039}");
            let vw = draw_ui_with_music(c, vx + arrow_w, ry, m.px, t.ink, &value);
            c.draw_text(ui_bold(), m.px, vx + arrow_w * 1.5 + vw, ry, t.accent, "\u{203A}");
        } else {
            draw_ui_with_music(c, vx + arrow_w, ry, m.px, t.ink, &value);
        }
    }
    draw_scroll_marks(c, t, x + w, top, list_bottom, scroll > 0.5, scroll + avail < y - 0.5);
}
