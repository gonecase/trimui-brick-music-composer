//! Selecting notes, the clipboard, undo, and quick composition tools (invert, reverse, ...).
//!
//! Hold Select for the shortcuts; while notes are selected some buttons act on all of them.
//! A selection runs from the anchor to the cursor in the current voice. It can also take in
//! the same stretch of time in all voices; notes that stick out of it are then cut there.

use crate::chords::ChordMark;
use crate::editor::Editor;
use crate::model::{key_alter, spell, step_to_midi, Dur, Note, Score, MIDI_RANGE};
use brick_core::{Button, Input};

/// Notes with the key signature they were written in.
type Piece = Vec<(Note, i8)>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    pub anchor: usize,
    /// The same time in all voices, not only the current one.
    pub all: bool,
}

/// A copied stretch of music: one voice, or all four with their chord symbols.
#[derive(Clone, Debug)]
pub struct Clip {
    voices: Vec<Piece>,
    /// Ticks count from the start of the clip.
    chords: Vec<ChordMark>,
    len: u32,
}

impl Clip {
    fn all(&self) -> bool {
        self.voices.len() > 1
    }
}

/// The score and the cursor before a change.
#[derive(Clone)]
pub struct Snapshot {
    score: Score,
    voice: usize,
    cursor: [usize; 4],
}

#[derive(Default)]
pub struct History {
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    /// Button of the last change; holding it down counts as one change.
    last: Option<Button>,
}

const UNDO_MAX: usize = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Copy,
    Cut,
    Paste,
    PasteOver,
    Repeat,
    RepeatHigher,
    RepeatLower,
    Reverse,
    InvertInKey,
    InvertExact,
    Longer,
    Faster,
    OctaveUp,
    OctaveDown,
    Clear,
    SelectAll,
    Undo,
    Redo,
}

impl Tool {
    pub const ALL: [Tool; 18] = [
        Tool::Copy,
        Tool::Cut,
        Tool::Paste,
        Tool::PasteOver,
        Tool::Repeat,
        Tool::RepeatHigher,
        Tool::RepeatLower,
        Tool::Reverse,
        Tool::InvertInKey,
        Tool::InvertExact,
        Tool::Longer,
        Tool::Faster,
        Tool::OctaveUp,
        Tool::OctaveDown,
        Tool::Clear,
        Tool::SelectAll,
        Tool::Undo,
        Tool::Redo,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Tool::Copy => "Copy",
            Tool::Cut => "Cut",
            Tool::Paste => "Paste",
            Tool::PasteOver => "Paste over",
            Tool::Repeat => "Repeat",
            Tool::RepeatHigher => "Repeat a step higher",
            Tool::RepeatLower => "Repeat a step lower",
            Tool::Reverse => "Reverse",
            Tool::InvertInKey => "Invert in the key",
            Tool::InvertExact => "Invert exactly",
            Tool::Longer => "Twice as long",
            Tool::Faster => "Twice as fast",
            Tool::OctaveUp => "Octave up",
            Tool::OctaveDown => "Octave down",
            Tool::Clear => "Clear to rests",
            Tool::SelectAll => "Select the whole song",
            Tool::Undo => "Undo",
            Tool::Redo => "Redo",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Tool::Copy => "To paste it elsewhere, also in another voice or song",
            Tool::Cut => "Copy, then remove and close the gap",
            Tool::Paste => "After the note at the cursor; on a rest, from that rest on",
            Tool::PasteOver => "Replaces what is there, later notes keep their place",
            Tool::Repeat => "Once more, right after it",
            Tool::RepeatHigher => "A sequence: again, one step up in the key",
            Tool::RepeatLower => "A sequence: again, one step down in the key",
            Tool::Reverse => "Last note first, with its length",
            Tool::InvertInKey => "Up becomes down, around the first note, in the key",
            Tool::InvertExact => "Up becomes down, with exactly the same half steps",
            Tool::Longer => "Doubles every length; later notes move back",
            Tool::Faster => "Halves every length; later notes move up",
            Tool::OctaveUp | Tool::OctaveDown => "Moves all the notes by an octave",
            Tool::Clear => "Silence, with the same rhythm",
            Tool::SelectAll => "In this voice; then Select + R1 for all voices",
            Tool::Undo => "Takes back the last change to the song",
            Tool::Redo => "Does again what Undo took back",
        }
    }

    /// Shortcut, if it has one.
    pub fn keys(self) -> &'static str {
        match self {
            Tool::Copy => "A",
            Tool::Cut => "B",
            Tool::Clear => "X",
            Tool::Paste => "Select + A",
            Tool::Undo => "Select + B",
            Tool::OctaveUp => "Select + Up",
            Tool::OctaveDown => "Select + Down",
            _ => "",
        }
    }

    /// Works without selected notes; the others then take the bar at the cursor.
    fn needs_no_selection(self) -> bool {
        matches!(self, Tool::Paste | Tool::PasteOver | Tool::SelectAll | Tool::Undo | Tool::Redo)
    }
}

fn plural(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

/// Note lengths that fill `ticks`, longest first.
fn lengths(mut ticks: u32) -> Vec<(Dur, bool)> {
    use Dur::*;
    let all = [(Whole, true), (Whole, false), (Half, true), (Half, false), (Quarter, true), (Quarter, false), (Eighth, true), (Eighth, false), (Sixteenth, false)];
    let mut out = Vec::new();
    for (dur, dotted) in all {
        let t = dur.ticks() * if dotted { 3 } else { 2 } / 2;
        while ticks >= t {
            out.push((dur, dotted));
            ticks -= t;
        }
    }
    out
}

fn rests(ticks: u32, key: i8) -> Piece {
    let rest = |(dur, dotted)| (Note { step: None, alter: None, dur, dotted, string: None }, key);
    lengths(ticks).into_iter().map(rest).collect()
}

fn ticks(p: &Piece) -> u32 {
    p.iter().map(|(n, _)| n.ticks()).sum()
}

/// The part of voice `v` from t0 to t1. Of a note that is cut the first length keeps the pitch
/// and rests fill up the remainder (there are no ties); a note cut at its start is silent
/// unless `keep_cut`.
fn extract(score: &Score, v: usize, t0: u32, t1: u32, keep_cut: bool) -> Piece {
    let mut out = Piece::new();
    let mut start = 0;
    for n in &score.voices[v].notes {
        let end = start + n.ticks();
        let key = score.bar_at(start).settings.key_fifths;
        let (a, b) = (start.max(t0), end.min(t1));
        if (a, b) == (start, end) {
            out.push((*n, key));
        } else if a < b {
            let mut part = rests(b - a, key);
            if start >= t0 || keep_cut {
                (part[0].0.step, part[0].0.alter, part[0].0.string) = (n.step, n.alter, n.string);
            }
            out.extend(part);
        }
        start = end;
    }
    out
}

/// The same pitch written in another key.
fn respell(n: Note, from: i8, to: i8) -> Note {
    match n.step {
        Some(step) if from != to => {
            let midi = step_to_midi(step, n.alter.unwrap_or_else(|| key_alter(step, from)));
            let (step, alter) = spell(midi, to, true);
            Note { step: Some(step), alter, ..n }
        }
        _ => n,
    }
}

/// Note `n` moved to another step of the key. A raised or lowered note stays so (or the other
/// way round if `flip`).
fn in_key(n: &Note, key: i8, step: i32, flip: bool) -> (i32, Option<i8>) {
    let off = n.alter.map_or(0, |a| a - key_alter(n.step.unwrap_or(0), key));
    let off = if flip { -off } else { off };
    (step, (off != 0).then(|| (key_alter(step, key) + off).clamp(-1, 1)))
}

fn playable(step: i32, alter: Option<i8>, key: i8) -> bool {
    let midi = step_to_midi(step, alter.unwrap_or_else(|| key_alter(step, key)));
    (MIDI_RANGE.0..=MIDI_RANGE.1).contains(&midi)
}

const OUT_OF_RANGE: &str = "Too high or too low for that";

impl Editor {
    /// Nothing covers the score.
    fn on_score(&self) -> bool {
        self.settings.is_none() && self.browser.is_none() && !self.chord_panel.open && self.tools.is_none()
    }

    // ---- input -----------------------------------------------------------

    /// Select works as a shift button. Returns what is left to handle normally.
    pub(crate) fn select_button(&mut self, input: Input) -> Option<Input> {
        match input {
            Input::Press(Button::Select) if self.on_score() => {
                self.select_held = true;
                self.select_used = false;
                self.message.clear();
                if self.learn {
                    self.callout = Some((Button::Select, "hold it and press another button, or let go".into()));
                }
                None
            }
            Input::Release(Button::Select) if self.select_held => {
                self.select_held = false;
                (!self.select_used).then_some(Input::Press(Button::Select))
            }
            Input::Release(_) => None,
            other => Some(other),
        }
    }

    /// Buttons of the tools panel, with Select held, and with notes selected. False: not used.
    pub(crate) fn tools_input(&mut self, b: Button, input: Input) -> bool {
        if let Some(row) = self.tools {
            match b {
                Button::Up => self.tools = Some(row.saturating_sub(1)),
                Button::Down => self.tools = Some((row + 1).min(Tool::ALL.len() - 1)),
                Button::A => {
                    self.tools = None;
                    self.run_tool(Tool::ALL[row]);
                }
                Button::B | Button::Fn1 | Button::Menu => self.tools = None,
                _ => {}
            }
            self.tools_row = row;
            if let Some(row) = self.tools {
                self.tools_row = row;
            }
            return true;
        }
        if self.select_held && self.on_score() {
            self.select_used = true;
            match b {
                Button::Left => self.extend_selection(-1),
                Button::Right => self.extend_selection(1),
                Button::Up => self.run_tool_here(Tool::OctaveUp),
                Button::Down => self.run_tool_here(Tool::OctaveDown),
                Button::A => self.run_tool(Tool::Paste),
                Button::B => self.run_tool(Tool::Undo),
                Button::X => self.select_bar(),
                Button::Y => self.open_tools(),
                Button::R1 => self.select_voices(true),
                Button::L1 => self.select_voices(false),
                _ => {}
            }
            return true;
        }
        if self.selection.is_none() || !self.on_score() {
            return false;
        }
        let held = matches!(input, Input::Repeat(_));
        match b {
            Button::Left => self.extend_selection(-1),
            Button::Right => self.extend_selection(1),
            Button::Up => self.move_selection(1),
            Button::Down => self.move_selection(-1),
            Button::A => self.run_tool(Tool::Copy),
            Button::B => self.run_tool(Tool::Cut),
            Button::X => self.run_tool(Tool::Clear),
            Button::Y => self.open_tools(),
            Button::L2 if !held => self.run_tool(Tool::Faster),
            Button::R2 if !held => self.run_tool(Tool::Longer),
            Button::R1 => self.select_voices(true),
            Button::L1 => self.select_voices(false),
            Button::Select => {
                self.selection = None;
                self.message = "Nothing selected".into();
            }
            Button::Start => return false, // plays the selection
            // the menu can change anything, so start afresh
            Button::Fn1 | Button::Fn2 => {
                self.selection = None;
                return false;
            }
            // quit only without a selection
            Button::Menu => self.selection = None,
            _ => {}
        }
        true
    }

    pub(crate) fn open_tools(&mut self) {
        self.settings = None;
        self.tools = Some(self.tools_row);
    }

    // ---- selection -------------------------------------------------------

    /// Selected time (start, end) and whether it is in all voices.
    pub fn selected(&self) -> Option<(u32, u32, bool)> {
        let sel = self.selection?;
        let voice = &self.score.voices[self.voice];
        let last = voice.notes.len().checked_sub(1)?;
        let (a, b) = (sel.anchor.min(last), self.cursor[self.voice].min(last));
        Some((voice.onset(a.min(b)), voice.onset(a.max(b) + 1), sel.all))
    }

    /// "4 notes" or "2 bars, all voices": what the tools work on.
    pub fn selection_text(&self) -> String {
        let Some((t0, t1, all)) = self.selected() else {
            return format!("bar {}", self.score.bar_at(self.cursor_tick()).index + 1);
        };
        let notes = plural(self.selected_notes().len(), "note");
        let (a, b) = (self.score.bar_at(t0), self.score.bar_at(t1 - 1));
        match (a.start == t0 && b.end() == t1, all) {
            (true, true) => format!("{}, all voices", plural((b.index - a.index + 1) as usize, "bar")),
            (false, true) => format!("{notes}, all voices"),
            (true, false) => plural((b.index - a.index + 1) as usize, "bar"),
            (false, false) => notes,
        }
    }

    /// Voice and index of every selected note and rest.
    fn selected_notes(&self) -> Vec<(usize, usize)> {
        let Some((t0, t1, all)) = self.selected() else { return Vec::new() };
        let mut out = Vec::new();
        for v in (0..4).filter(|&v| all || v == self.voice) {
            let mut t = 0;
            for (i, n) in self.score.voices[v].notes.iter().enumerate() {
                if (t0..t1).contains(&t) {
                    out.push((v, i));
                }
                t += n.ticks();
            }
        }
        out
    }

    fn select_range(&mut self, t0: u32, t1: u32, all: bool) {
        let voice = &self.score.voices[self.voice];
        if voice.notes.is_empty() {
            self.selection = None;
            self.cursor[self.voice] = 0;
            return;
        }
        let first = (0..voice.notes.len()).find(|&i| voice.onset(i) >= t0).unwrap_or(voice.notes.len() - 1);
        let last = voice.index_at(t1.saturating_sub(1)).max(first);
        self.selection = Some(Selection { anchor: first, all });
        self.cursor[self.voice] = last;
    }

    fn extend_selection(&mut self, d: i32) {
        let v = self.voice;
        let len = self.score.voices[v].notes.len();
        if len == 0 {
            self.message = "No notes in this voice yet".into();
            return;
        }
        if self.selection.is_none() {
            self.selection = Some(Selection { anchor: self.cursor[v], all: false });
        }
        self.cursor[v] = (self.cursor[v] as i32 + d).clamp(0, len as i32 - 1) as usize;
        self.preview_current();
    }

    /// Select the bar at the cursor; if whole bars are selected, add the next one.
    fn select_bar(&mut self) {
        let total = self.score.voices[self.voice].total();
        if total == 0 {
            self.message = "No notes in this voice yet".into();
            return;
        }
        let (t0, t1, all) = match self.selected() {
            Some((t0, t1, all)) => {
                let (a, b) = (self.score.bar_at(t0), self.score.bar_at(t1 - 1));
                let whole = a.start == t0 && t1 >= b.end().min(total);
                (a.start, if whole { self.score.bar_at(b.end()).end() } else { b.end() }, all)
            }
            None => {
                let b = self.score.bar_at(self.cursor_tick());
                (b.start, b.end(), false)
            }
        };
        self.select_range(t0, t1.min(total), all);
    }

    fn select_voices(&mut self, all: bool) {
        if self.selection.is_none() {
            self.select_bar();
        }
        if let Some(s) = &mut self.selection {
            s.all = all;
            self.message = if all { "All voices" } else { "One voice" }.into();
        }
    }

    // ---- undo ------------------------------------------------------------

    pub(crate) fn snapshot(&self) -> Snapshot {
        Snapshot { score: self.score.clone(), voice: self.voice, cursor: self.cursor }
    }

    /// After a button: if it changed the song, `before` is what Undo goes back to.
    pub(crate) fn remember(&mut self, mut before: Snapshot, input: Input) {
        before.score.updated = self.score.updated;
        if before.score == self.score {
            return;
        }
        let (b, held) = match input {
            Input::Repeat(b) => (b, true),
            Input::Press(b) | Input::Release(b) => (b, false),
        };
        let h = &mut self.history;
        h.redo.clear();
        if !(held && h.last == Some(b)) {
            h.undo.push(before);
            if h.undo.len() > UNDO_MAX {
                h.undo.remove(0);
            }
        }
        h.last = Some(b);
    }

    /// Changes when Undo or Redo ran, which are not changes to remember.
    pub(crate) fn history_len(&self) -> usize {
        self.history.undo.len()
    }

    /// Another song was opened: nothing to undo or select.
    pub(crate) fn forget_edits(&mut self) {
        self.history = History::default();
        self.selection = None;
    }

    fn undo(&mut self, back: bool) {
        let now = self.snapshot();
        let h = &mut self.history;
        h.last = None;
        let (from, to) = if back { (&mut h.undo, &mut h.redo) } else { (&mut h.redo, &mut h.undo) };
        let Some(s) = from.pop() else {
            self.message = if back { "Nothing to undo" } else { "Nothing to redo" }.into();
            return;
        };
        to.push(now);
        (self.score, self.voice, self.cursor) = (s.score, s.voice, s.cursor);
        if self.hidden[self.voice] {
            self.hidden[self.voice] = false;
        }
        self.selection = None;
        self.changed();
        self.message = if back { "Undone" } else { "Done again" }.into();
    }

    // ---- moving music around ---------------------------------------------

    /// The selected music. With all voices, every voice is filled up to the same length.
    fn grab(&self) -> Option<Clip> {
        let (t0, t1, all) = self.selected()?;
        let key = self.score.bar_at(t0).settings.key_fifths;
        let voices = (0..4)
            .filter(|&v| all || v == self.voice)
            .map(|v| {
                let mut p = extract(&self.score, v, t0, t1, true);
                p.extend(rests(t1 - t0 - ticks(&p), key));
                p
            })
            .collect();
        let inside = self.score.chords.iter().filter(|c| all && (t0..t1).contains(&c.tick));
        let chords = inside.map(|c| ChordMark { tick: c.tick - t0, ..c.clone() }).collect();
        Some(Clip { voices, chords, len: t1 - t0 })
    }

    /// Put a clip in place of the music from t0 to t1; what follows moves if the length differs.
    fn put(&mut self, clip: &Clip, t0: u32, t1: u32) {
        for (k, piece) in clip.voices.iter().enumerate() {
            let v = if clip.all() { k } else { self.voice };
            let total = self.score.voices[v].total();
            if total <= t0 && piece.iter().all(|(n, _)| n.step.is_none()) {
                continue; // no rests after the end
            }
            let mut notes = extract(&self.score, v, 0, t0, true);
            notes.extend(rests(t0 - ticks(&notes), 0));
            let mut t = t0;
            for &(n, key) in piece {
                let here = self.score.bar_at(t).settings.key_fifths;
                notes.push((respell(n, key, here), here));
                t += n.ticks();
            }
            notes.extend(extract(&self.score, v, t1, total.max(t1), false));
            self.score.voices[v].notes = notes.into_iter().map(|(n, _)| n).collect();
        }
        if clip.all() {
            let chords = &mut self.score.chords;
            chords.retain(|c| !(t0..t1).contains(&c.tick));
            for c in chords.iter_mut().filter(|c| c.tick >= t1) {
                c.tick = c.tick - t1 + t0 + clip.len;
            }
            chords.extend(clip.chords.iter().map(|c| ChordMark { tick: c.tick + t0, ..c.clone() }));
            chords.sort_by_key(|c| c.tick);
        }
        self.changed();
        for v in 0..4 {
            self.cursor[v] = self.cursor[v].min(self.score.voices[v].notes.len().saturating_sub(1));
        }
    }

    fn paste(&mut self, over: bool) {
        let Some(clip) = self.clip.clone() else {
            self.message = "Nothing copied yet".into();
            return;
        };
        let tick = self.cursor_tick();
        let (t0, t1) = match (self.selected(), self.current()) {
            (Some((t0, _, _)), _) if over => (t0, t0 + clip.len),
            (Some((t0, t1, _)), _) => (t0, t1),
            (None, Some(n)) if !over && n.step.is_some() => (tick + n.ticks(), tick + n.ticks()),
            _ => (tick, tick + clip.len),
        };
        self.put(&clip, t0, t1);
        self.selection = None;
        // on the last pasted note, so the next paste follows it
        self.cursor[self.voice] = self.score.voices[self.voice].index_at((t0 + clip.len).saturating_sub(1));
        self.message = "Pasted".into();
        self.preview_current();
    }

    /// Give each selected note a new pitch, or change nothing if one does not fit.
    fn map_pitches(&mut self, f: impl Fn(&Note, i32, i8, usize) -> (i32, Option<i8>)) -> bool {
        let mut new = Vec::new();
        for (v, i) in self.selected_notes() {
            let voice = &self.score.voices[v];
            let (n, tick) = (voice.notes[i], voice.onset(i));
            let Some(midi) = self.score.midi_at(&n, tick) else { continue };
            let key = self.score.bar_at(tick).settings.key_fifths;
            let (step, alter) = f(&n, midi as i32, key, v);
            if !playable(step, alter, key) {
                self.message = OUT_OF_RANGE.into();
                return false;
            }
            new.push((v, i, step, alter));
        }
        for &(v, i, step, alter) in &new {
            let n = &mut self.score.voices[v].notes[i];
            (n.step, n.alter, n.string) = (Some(step), alter, None);
        }
        if !new.is_empty() {
            self.changed();
        }
        true
    }

    /// Up and Down: all selected notes a half step, or a step of the key.
    fn move_selection(&mut self, d: i32) {
        let by_key = self.in_key;
        let moved = self.map_pitches(|n, midi, key, _| match n.step {
            Some(s) if by_key => in_key(n, key, s + d, false),
            // the range is checked with the result, which must be a real note
            _ => spell((midi + d).clamp(0, 127), key, d > 0),
        });
        if moved {
            self.preview_current();
        }
    }

    fn invert(&mut self, by_key: bool) -> bool {
        // each voice turns around its own first note
        let mut axis = [None; 4];
        for (v, i) in self.selected_notes() {
            let voice = &self.score.voices[v];
            let n = voice.notes[i];
            if let (None, Some(step), Some(midi)) = (axis[v], n.step, self.score.midi_at(&n, voice.onset(i))) {
                axis[v] = Some((step, midi as i32));
            }
        }
        self.map_pitches(|n, midi, key, v| {
            let (step0, midi0) = axis[v].unwrap_or((0, 60));
            match n.step {
                Some(s) if by_key => in_key(n, key, 2 * step0 - s, true),
                _ => spell((2 * midi0 - midi).clamp(0, 127), key, midi0 > midi),
            }
        })
    }

    /// The selection again right after it, `d` steps higher in the key.
    fn repeat(&mut self, d: i32) -> bool {
        let (Some((_, t1, all)), Some(mut clip)) = (self.selected(), self.grab()) else { return false };
        for (n, key) in clip.voices.iter_mut().flatten() {
            if let (Some(s), true) = (n.step, d != 0) {
                let (step, alter) = in_key(n, *key, s + d, false);
                if !playable(step, alter, *key) {
                    self.message = OUT_OF_RANGE.into();
                    return false;
                }
                (n.step, n.alter, n.string) = (Some(step), alter, None);
            }
        }
        if d != 0 {
            clip.chords.clear(); // they would not fit the moved notes
        }
        self.put(&clip, t1, t1);
        self.select_range(t1, t1 + clip.len, all);
        true
    }

    fn reverse(&mut self) -> bool {
        let (Some((t0, t1, all)), Some(mut clip)) = (self.selected(), self.grab()) else { return false };
        clip.voices.iter_mut().for_each(|p| p.reverse());
        self.put(&clip, t0, t1);
        self.select_range(t0, t1, all);
        true
    }

    fn stretch(&mut self, longer: bool) -> bool {
        let (Some((t0, t1, all)), Some(mut clip)) = (self.selected(), self.grab()) else { return false };
        for (n, _) in clip.voices.iter_mut().flatten() {
            let dur = if longer { n.dur.longer() } else { n.dur.shorter() };
            if dur == n.dur || (dur == Dur::Sixteenth && n.dotted) {
                self.message = if longer { "A note would get too long" } else { "A note would get too short" }.into();
                return false;
            }
            n.dur = dur;
        }
        let scale = |t: u32| if longer { t * 2 } else { t / 2 };
        clip.len = scale(clip.len);
        clip.chords.iter_mut().for_each(|c| c.tick = scale(c.tick));
        self.put(&clip, t0, t1);
        self.select_range(t0, t0 + clip.len, all);
        true
    }

    // ---- tools -----------------------------------------------------------

    /// Run a tool on the selection, or on the note at the cursor alone.
    fn run_tool_here(&mut self, tool: Tool) {
        let alone = self.selection.is_none() && self.current().is_some();
        if alone {
            self.selection = Some(Selection { anchor: self.cursor[self.voice], all: false });
        }
        self.run_tool(tool);
        if alone {
            self.selection = None;
        }
    }

    pub(crate) fn run_tool(&mut self, tool: Tool) {
        if self.selection.is_none() && !tool.needs_no_selection() {
            self.select_bar();
            if self.selection.is_none() {
                return; // empty voice, the message says so
            }
        }
        let what = self.selection_text();
        let done = match tool {
            Tool::Copy | Tool::Cut => {
                self.clip = self.grab();
                let range = self.selected();
                if let (Tool::Cut, Some((t0, t1, all))) = (tool, range) {
                    let gone = Clip { voices: vec![Piece::new(); if all { 4 } else { 1 }], chords: Vec::new(), len: 0 };
                    self.put(&gone, t0, t1);
                    self.cursor[self.voice] = self.score.voices[self.voice].index_at(t0);
                }
                self.selection = None;
                self.message = format!("{} {what}", if tool == Tool::Cut { "Cut" } else { "Copied" });
                return;
            }
            Tool::Paste | Tool::PasteOver => return self.paste(tool == Tool::PasteOver),
            Tool::Undo => return self.undo(true),
            Tool::Redo => return self.undo(false),
            Tool::SelectAll => {
                let total = self.score.voices[self.voice].total();
                self.select_range(0, total, false);
                self.message = if total == 0 { "No notes in this voice yet".into() } else { format!("Selected {}", self.selection_text()) };
                return;
            }
            Tool::Repeat => self.repeat(0),
            Tool::RepeatHigher => self.repeat(1),
            Tool::RepeatLower => self.repeat(-1),
            Tool::Reverse => self.reverse(),
            Tool::InvertInKey => self.invert(true),
            Tool::InvertExact => self.invert(false),
            Tool::Longer => self.stretch(true),
            Tool::Faster => self.stretch(false),
            Tool::OctaveUp | Tool::OctaveDown => {
                let d = if tool == Tool::OctaveUp { 7 } else { -7 };
                let done = self.map_pitches(|n, _, _, _| (n.step.unwrap_or(0) + d, n.alter));
                if done {
                    self.preview_current();
                }
                done
            }
            Tool::Clear => {
                for (v, i) in self.selected_notes() {
                    let n = &mut self.score.voices[v].notes[i];
                    (n.step, n.alter, n.string) = (None, None, None);
                }
                self.changed();
                true
            }
        };
        if done {
            self.message = tool.label().into();
        }
    }

    /// Learn mode: what a button did here. None: explained elsewhere.
    pub(crate) fn explain_tools(&self, b: Button, was_tools: bool, was_held: bool, was_selected: bool) -> Option<String> {
        if !(was_tools || was_held || was_selected && b != Button::Start) {
            return None;
        }
        if !self.message.is_empty() {
            return Some(self.message.clone());
        }
        let row = self.tools.map(|r| Tool::ALL[r].label());
        Some(match (b, row) {
            (_, Some(label)) if was_tools => format!("went to {label}"),
            (_, Some(_)) => "opened the tools".into(),
            (Button::Left | Button::Right | Button::X, _) if self.selection.is_some() => format!("selected {}", self.selection_text()),
            (Button::Up | Button::Down, _) if was_selected => "moved the selected notes".into(),
            (Button::B, _) if was_tools => "closed the tools".into(),
            (Button::Fn1, _) if self.settings.is_some() => "opened the menu".into(),
            (Button::Menu, _) => "nothing selected now".into(),
            _ => "does nothing here".into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::BarSettings;
    use brick_core::App;
    use Button::*;

    fn press(e: &mut Editor, buttons: &[Button]) {
        for &b in buttons {
            e.input(Input::Press(b));
            e.input(Input::Release(b));
        }
    }

    /// Press buttons while Select is held.
    fn with_select(e: &mut Editor, buttons: &[Button]) {
        e.input(Input::Press(Select));
        press(e, buttons);
        e.input(Input::Release(Select));
    }

    fn editor(notes: &[(i32, Dur)]) -> Editor {
        let mut e = Editor::new(Score::empty());
        e.score.voices[0].notes = notes.iter().map(|&(s, d)| Note::new(s, d)).collect();
        e
    }

    fn quarters(steps: &[i32]) -> Editor {
        editor(&steps.iter().map(|&s| (s, Dur::Quarter)).collect::<Vec<_>>())
    }

    /// Steps of a voice; rests are None.
    fn steps(e: &Editor, v: usize) -> Vec<Option<i32>> {
        e.score.voices[v].notes.iter().map(|n| n.step).collect()
    }

    fn some(s: &[i32]) -> Vec<Option<i32>> {
        s.iter().map(|&s| Some(s)).collect()
    }

    #[test]
    fn select_alone_still_toggles_rest() {
        let mut e = quarters(&[0, 1]);
        press(&mut e, &[Select]);
        assert_eq!(steps(&e, 0), [None, Some(1)]);
        // used as shift: no rest
        with_select(&mut e, &[Right]);
        assert_eq!((steps(&e, 0), e.selected()), (vec![None, Some(1)], Some((0, 8, false))));
        // let go and tapped: selection off, notes unchanged
        press(&mut e, &[Select]);
        assert_eq!((steps(&e, 0), e.selected()), (vec![None, Some(1)], None));
    }

    #[test]
    fn copy_cut_paste() {
        let mut e = quarters(&[0, 1, 2, 3]);
        with_select(&mut e, &[Right]);
        press(&mut e, &[A]);
        assert!(e.selection.is_none());
        // after the cursor note, twice
        press(&mut e, &[Right, Right]);
        with_select(&mut e, &[A, A]);
        assert_eq!(steps(&e, 0), some(&[0, 1, 2, 3, 0, 1, 0, 1]));
        // cut closes the gap; pasting on a selection replaces it
        e.cursor[0] = 2;
        with_select(&mut e, &[Right]);
        press(&mut e, &[B]);
        assert_eq!(steps(&e, 0), some(&[0, 1, 0, 1, 0, 1]));
        e.cursor[0] = 0;
        with_select(&mut e, &[Right, Right, Right, A]);
        assert_eq!(steps(&e, 0), some(&[2, 3, 0, 1]));
        // past the end: Right adds a rest, the paste starts there
        e.cursor[0] = 3;
        press(&mut e, &[Right]);
        with_select(&mut e, &[A]);
        assert_eq!(steps(&e, 0), some(&[2, 3, 0, 1, 2, 3]));
        // into another, empty voice, at the same time in the song
        press(&mut e, &[R1]);
        with_select(&mut e, &[A]);
        assert_eq!(steps(&e, 1), some(&[2, 3]));
    }

    #[test]
    fn paste_over_keeps_later_notes_in_place() {
        let mut e = editor(&[(0, Dur::Quarter), (1, Dur::Half), (2, Dur::Quarter)]);
        press(&mut e, &[Right]);
        e.clip = Some(Clip { voices: vec![vec![(Note::new(9, Dur::Quarter), 0)]], chords: vec![], len: 4 });
        e.run_tool(Tool::PasteOver);
        // the half note lost its first beat, the rest of it is silent
        assert_eq!(steps(&e, 0), [Some(0), Some(9), None, Some(2)]);
        assert_eq!(e.score.voices[0].total(), 16);
    }

    #[test]
    fn invert_and_reverse() {
        let mut e = editor(&[(0, Dur::Quarter), (2, Dur::Half), (4, Dur::Eighth)]); // C E G
        e.run_tool(Tool::SelectAll);
        e.run_tool(Tool::InvertInKey); // C A F
        assert_eq!(steps(&e, 0), some(&[0, -2, -4]));
        e.run_tool(Tool::InvertInKey);
        e.run_tool(Tool::InvertExact); // C Ab F
        let midi: Vec<u8> = (0..3).map(|i| e.score.midi_at(&e.score.voices[0].notes[i], 0).unwrap()).collect();
        assert_eq!(midi, [60, 56, 53]);
        e.run_tool(Tool::Reverse);
        assert_eq!(steps(&e, 0)[2], Some(0));
        assert_eq!(e.score.voices[0].notes[0].dur, Dur::Eighth);
        // a sharp becomes a flat the other way
        let mut e = quarters(&[0, 1]);
        e.score.voices[0].notes[1].alter = Some(1);
        e.run_tool(Tool::SelectAll);
        e.run_tool(Tool::InvertInKey);
        assert_eq!((e.score.voices[0].notes[1].step, e.score.voices[0].notes[1].alter), (Some(-1), Some(-1)));
    }

    #[test]
    fn sequence_and_stretch() {
        let mut e = quarters(&[0, 1]);
        e.run_tool(Tool::SelectAll);
        e.run_tool(Tool::RepeatHigher);
        e.run_tool(Tool::RepeatHigher); // works on the new copy
        assert_eq!(steps(&e, 0), some(&[0, 1, 1, 2, 2, 3]));
        assert_eq!(e.selected(), Some((16, 24, false)));
        press(&mut e, &[R2]);
        assert_eq!((e.score.voices[0].total(), e.selected()), (32, Some((16, 32, false))));
        press(&mut e, &[L2, L2, L2]);
        assert_eq!(e.score.voices[0].notes[5].dur, Dur::Sixteenth);
        press(&mut e, &[L2]);
        assert!(e.message.contains("too short"));
        assert_eq!(e.score.voices[0].notes[5].dur, Dur::Sixteenth);
    }

    #[test]
    fn moving_keeps_the_shape_or_does_nothing() {
        let mut e = quarters(&[0, 2, 24]); // C4, E4, F7 is above the range
        e.score.voices[0].notes[2].step = Some(21); // C7, the highest note
        e.run_tool(Tool::SelectAll);
        press(&mut e, &[Up]);
        assert_eq!((steps(&e, 0), e.message.as_str()), (some(&[0, 2, 21]), OUT_OF_RANGE));
        e.in_key = true;
        press(&mut e, &[Down]);
        assert_eq!(steps(&e, 0), some(&[-1, 1, 20]));
        // Select + Up: only the cursor note, without a selection
        press(&mut e, &[Select]);
        e.cursor[0] = 0;
        with_select(&mut e, &[Up]);
        assert_eq!((steps(&e, 0), e.selection), (some(&[6, 1, 20]), None));
    }

    #[test]
    fn all_voices() {
        let mut e = Editor::new(Score::demo()); // four voices, 4 halves each
        e.score.voices[3].notes = vec![Note::new(-7, Dur::Whole), Note::new(-4, Dur::Whole)];
        e.score.voices[2].notes.clear();
        let mark = |tick, name: &str| ChordMark { tick, name: name.into(), numeral: String::new() };
        e.score.chords = vec![mark(0, "C"), mark(16, "G")];
        let before = e.score.clone();
        with_select(&mut e, &[X, R1]);
        assert_eq!(e.selected(), Some((0, 16, true)));
        press(&mut e, &[A]);
        with_select(&mut e, &[A]); // after the second soprano note
        assert_eq!(steps(&e, 0), some(&[7, 7, 7, 7, 6, 7]));
        assert_eq!(steps(&e, 3), some(&[-7, -7, -4]));
        assert!(e.score.voices[2].notes.is_empty(), "no rests in an empty voice");
        assert_eq!(e.score.chords, [mark(0, "C"), mark(16, "C"), mark(32, "G")]);
        with_select(&mut e, &[B]);
        assert_eq!((&e.score.voices, &e.score.chords), (&before.voices, &before.chords));
        // half of a held bass note
        e.voice = 0;
        e.cursor[0] = 1;
        with_select(&mut e, &[Right, Left, R1]);
        assert_eq!(e.selected(), Some((8, 16, true)));
        press(&mut e, &[B]);
        assert_eq!(e.score.voices[3].notes[0].dur, Dur::Half);
        assert!(e.score.voices.iter().filter(|v| !v.notes.is_empty()).all(|v| v.total() == 24));
    }

    #[test]
    fn pasting_in_another_key_keeps_the_pitch() {
        let mut e = editor(&[(3, Dur::Whole), (0, Dur::Whole)]); // F, C
        e.score.set_settings(1, BarSettings { beats_per_bar: 4, beat_unit: 4, key_fifths: 1 });
        with_select(&mut e, &[Right, Left]);
        press(&mut e, &[A, Right]);
        with_select(&mut e, &[A]);
        let n = e.score.voices[0].notes[2];
        assert_eq!((n.step, n.alter, e.score.midi_at(&n, 32)), (Some(3), Some(0), Some(65)));
    }

    #[test]
    fn undo_and_redo() {
        let mut e = quarters(&[0, 1, 2]);
        let first = e.score.clone();
        press(&mut e, &[Up]);
        // held: one change
        e.input(Input::Press(Up));
        for _ in 0..5 {
            e.input(Input::Repeat(Up));
        }
        with_select(&mut e, &[B]);
        assert_eq!(e.current_midi(), Some(61));
        with_select(&mut e, &[B, B]);
        assert_eq!((&e.score, e.message.as_str()), (&first, "Nothing to undo"));
        e.run_tool(Tool::Redo);
        e.run_tool(Tool::Redo);
        assert_eq!(e.current_midi(), Some(67));
        // moving the cursor is not a change; a new change ends redo
        with_select(&mut e, &[B]);
        press(&mut e, &[Right, B]);
        e.run_tool(Tool::Redo);
        assert_eq!(e.message, "Nothing to redo");
    }

    #[test]
    fn panel_and_empty_voice() {
        let mut e = quarters(&[0, 1, 2, 3, 4]);
        with_select(&mut e, &[Y]);
        assert_eq!(e.tools, Some(0));
        let row = Tool::ALL.iter().position(|&t| t == Tool::Reverse).unwrap();
        press(&mut e, &vec![Down; row]);
        press(&mut e, &[A]);
        // no selection: the bar at the cursor
        assert_eq!((steps(&e, 0), e.tools), (some(&[3, 2, 1, 0, 4]), None));
        press(&mut e, &[Y]);
        assert_eq!(e.tools, Some(row), "opens where it was");
        press(&mut e, &[B, Select, R1]);
        // every tool on an empty voice and an empty song
        for t in Tool::ALL {
            e.run_tool(t);
        }
        let mut e = Editor::new(Score::empty());
        for t in Tool::ALL {
            e.run_tool(t);
            assert_eq!(e.score.total_ticks(), 0);
        }
    }

    #[test]
    fn tools_keep_the_music_whole() {
        // every tool, on every stretch, for one and all voices: nothing panics, notes stay in
        // range, and undo brings everything back
        let mut score = Score::demo();
        score.voices[1].notes = [(2, Dur::Quarter), (3, Dur::Whole), (1, Dur::Eighth), (2, Dur::Half)].iter().map(|&(s, d)| Note::new(s, d)).collect();
        score.voices[1].notes[0].dotted = true;
        score.voices[2].notes.truncate(1);
        for t in Tool::ALL {
            for (a, b) in [(0, 0), (0, 3), (1, 2), (3, 3)] {
                for all in [false, true] {
                    for v in 0..4 {
                        let mut e = Editor::new(score.clone());
                        e.voice = v;
                        let len = score.voices[v].notes.len();
                        e.cursor[v] = b.min(len - 1);
                        e.selection = Some(Selection { anchor: a.min(len - 1), all });
                        e.clip = e.grab();
                        let before = e.snapshot();
                        e.run_tool(t);
                        e.remember(before, Input::Press(A));
                        for u in 0..4 {
                            for (i, n) in e.score.voices[u].notes.iter().enumerate() {
                                let midi = e.score.midi_at(n, e.score.voices[u].onset(i));
                                assert!(midi.is_none_or(|m| (MIDI_RANGE.0..=MIDI_RANGE.1).contains(&(m as i32))));
                            }
                            assert!(e.cursor[u] <= e.score.voices[u].notes.len());
                        }
                        if e.score != score {
                            e.run_tool(Tool::Undo);
                            assert_eq!(e.score, score, "{t:?}");
                        }
                    }
                }
            }
        }
    }
}
