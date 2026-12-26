//! Writing with the buttons, as in the SATB app: the cursor, selecting, copying, tools and undo.

use super::note::{beat, fill, total, which, Note, BEAT, NINE};
use super::Phrase;
use crate::page::on_off;
use crate::program::Level;
use brick_core::{Button, Input};
use satb::model::Dur;

const UNDO_MAX: usize = 100;
/// Longer phrases are not written.
pub const MAX_BARS: u32 = 32;
pub const MAX_NOTES: usize = 512;

/// The rhythm and the cursor before a change.
#[derive(Clone, Debug, PartialEq)]
struct Snapshot {
    notes: Vec<Note>,
    beats: u32,
    cursor: usize,
}

/// Something open over the score.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Tools,
    /// Which of the nine base rhythms are used.
    Nine,
}

/// What is not saved.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Edit {
    pub cursor: usize,
    /// Other end of the selection.
    pub anchor: Option<usize>,
    clip: Vec<Note>,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    /// Button of the last change; holding it down counts as one change.
    last: Option<Button>,
    /// Select is held down, and another button was pressed meanwhile.
    pub held: bool,
    used: bool,
    pub panel: Option<Panel>,
    pub tool: usize,
    pub cell: usize,
    pub message: String,
    /// Play the note at the cursor.
    pub hear: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Copy,
    Cut,
    Paste,
    PasteOver,
    Repeat,
    Reverse,
    Longer,
    Faster,
    Clear,
    Tie,
    SelectAll,
    New,
    Undo,
    Redo,
}

impl Tool {
    /// Name, shortcut and hint.
    pub const ALL: [(Tool, &'static str, &'static str, &'static str); 14] = [
        (Tool::Copy, "Copy", "A", "To paste it elsewhere"),
        (Tool::Cut, "Cut", "B", "Copy, then remove and close the gap"),
        (Tool::Paste, "Paste", "Select + A", "After the note at the cursor; on a rest, from that rest on"),
        (Tool::PasteOver, "Paste over", "", "Replaces what is there, later notes keep their place"),
        (Tool::Repeat, "Repeat", "", "Once more, right after it"),
        (Tool::Reverse, "Reverse", "", "Last note first, with its length"),
        (Tool::Longer, "Twice as long", "R2", "Doubles every length; later notes move back"),
        (Tool::Faster, "Twice as fast", "L2", "Halves every length; later notes move up"),
        (Tool::Clear, "Clear to rests", "X", "Silence, with the same rhythm"),
        (Tool::Tie, "Tie on or off", "Select + R1, L1", "Holds the note at the cursor into the next one"),
        (Tool::SelectAll, "Select everything", "", "The whole phrase"),
        (Tool::New, "New rhythm", "Select + R2", "Writes one with the choices in the menu"),
        (Tool::Undo, "Undo", "Select + B", "Takes back the last change"),
        (Tool::Redo, "Redo", "", "Does again what Undo took back"),
    ];

    /// Works on selected notes; without any it takes the bar at the cursor.
    fn needs_selection(self) -> bool {
        use Tool::*;
        matches!(self, Copy | Cut | Repeat | Reverse | Longer | Faster | Clear)
    }
}

fn plural(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

const NOT_HERE: &str = "That does not fit here";

impl Phrase {
    pub fn onset(&self, i: usize) -> u32 {
        total(&self.notes[..i.min(self.notes.len())])
    }

    /// The note that sounds at `tick`, or the last one.
    pub fn index_at(&self, tick: u32) -> usize {
        let mut end = 0;
        let here = self.notes.iter().position(|n| {
            end += n.ticks();
            tick < end
        });
        here.unwrap_or(self.notes.len().saturating_sub(1))
    }

    fn current(&mut self) -> Option<&mut Note> {
        self.notes.get_mut(self.edit.cursor)
    }

    /// Selected notes, from and to.
    pub fn selected(&self) -> Option<(usize, usize)> {
        let last = self.notes.len().checked_sub(1)?;
        let (a, b) = (self.edit.anchor?.min(last), self.edit.cursor.min(last));
        Some((a.min(b), a.max(b) + 1))
    }

    fn say(&mut self, s: impl Into<String>) {
        self.edit.message = s.into();
    }

    // ---- input -----------------------------------------------------------

    /// A button, with Select as a shift button. True: used up.
    pub(super) fn handle(&mut self, input: Input, playing: bool) -> bool {
        let (b, held) = match input {
            Input::Release(Button::Select) => {
                let tap = std::mem::take(&mut self.edit.held) && !self.edit.used;
                if !tap || playing {
                    return false;
                }
                self.edit.message.clear();
                self.act(Some(Button::Select), false, |p| p.button_on_score(Button::Select, false));
                return true;
            }
            Input::Release(_) => return false,
            Input::Press(b) => (b, false),
            Input::Repeat(b) => (b, true),
        };
        // this panel is a page of its own, also while it plays
        if self.edit.panel == Some(Panel::Nine) {
            self.nine_button(b);
            return true;
        }
        if playing {
            return false;
        }
        self.edit.message.clear();
        if self.edit.panel.is_some() {
            self.act(Some(b), held, |p| p.tools_button(b));
        } else if b == Button::Select {
            (self.edit.held, self.edit.used) = (true, false);
        } else if self.edit.held {
            self.edit.used = true;
            self.act(Some(b), held, |p| p.shifted(b, held));
        } else if self.edit.anchor.is_some() {
            self.act(Some(b), held, |p| p.on_selection(b, held));
        } else {
            self.act(Some(b), held, |p| p.button_on_score(b, held));
        }
        true
    }

    /// Do something and keep what Undo needs.
    pub(super) fn act(&mut self, b: Option<Button>, held: bool, f: impl FnOnce(&mut Self)) {
        let before = self.snapshot();
        let steps = (self.edit.undo.len(), self.edit.redo.len());
        f(self);
        self.edit.cursor = self.edit.cursor.min(self.notes.len().saturating_sub(1));
        if self.notes.is_empty() {
            self.edit.anchor = None;
        }
        if steps != (self.edit.undo.len(), self.edit.redo.len()) {
            return; // that was Undo or Redo
        }
        self.tidy();
        if self.notes == before.notes && self.beats == before.beats {
            return;
        }
        let (now, then) = (total(&self.notes), total(&before.notes));
        let full = self.notes.len() > MAX_NOTES || now > MAX_BARS * self.beats * BEAT;
        if full && (now > then || self.notes.len() > before.notes.len()) {
            self.restore(before);
            return self.say("The phrase is full");
        }
        let e = &mut self.edit;
        e.redo.clear();
        if !(held && e.last == b) {
            e.undo.push(before);
            if e.undo.len() > UNDO_MAX {
                e.undo.remove(0);
            }
        }
        e.last = b;
    }

    /// Ties need a note after them.
    fn tidy(&mut self) {
        for i in 0..self.notes.len() {
            let next = self.notes.get(i + 1).is_some_and(|n| n.level.is_some());
            let n = &mut self.notes[i];
            n.tie &= next && n.level.is_some();
        }
    }

    fn button_on_score(&mut self, b: Button, held: bool) {
        let last = self.notes.len().saturating_sub(1);
        match b {
            Button::Left => self.edit.cursor = self.edit.cursor.saturating_sub(1),
            Button::Right if self.edit.cursor < last => self.edit.cursor += 1,
            // a held Right stops at the end instead of adding many rests
            Button::Right if held => {}
            Button::Right => {
                let n = self.notes.last().copied().unwrap_or_default();
                self.notes.push(n.rest());
                self.edit.cursor = self.notes.len() - 1;
            }
            Button::Up => self.louder(1),
            Button::Down => self.louder(-1),
            Button::L1 => self.next_beat_rhythm(-1),
            Button::R1 => self.next_beat_rhythm(1),
            Button::L2 | Button::R2 => {
                if let Some(n) = self.current() {
                    n.dur = if b == Button::R2 { n.dur.longer() } else { n.dur.shorter() };
                }
            }
            Button::A => self.insert(),
            Button::B => {
                let i = self.edit.cursor;
                if i < self.notes.len() {
                    self.notes.remove(i);
                    self.cut_tie(i);
                }
            }
            Button::X => {
                if let Some(n) = self.current() {
                    (n.triplet, n.dotted) = (!n.triplet, false);
                }
            }
            Button::Y => {
                if let Some(n) = self.current() {
                    (n.dotted, n.triplet) = (!n.dotted, false);
                }
            }
            Button::Select if self.edit.anchor.take().is_some() => self.say("Nothing selected"),
            Button::Select => {
                if let Some(n) = self.current() {
                    n.level = if n.level.is_some() { None } else { Some(Level::Normal) };
                }
            }
            _ => {}
        }
        self.edit.hear = true;
    }

    /// With Select held.
    fn shifted(&mut self, b: Button, held: bool) {
        match b {
            Button::Left => self.extend(-1),
            Button::Right => self.extend(1),
            Button::A => self.run(Tool::Paste),
            Button::B => self.run(Tool::Undo),
            Button::X => self.select_bar(),
            Button::Y => self.edit.panel = Some(Panel::Tools),
            Button::R1 => self.set_tie(true),
            Button::L1 => self.set_tie(false),
            Button::R2 if !held => self.run(Tool::New),
            _ => {}
        }
    }

    fn on_selection(&mut self, b: Button, held: bool) {
        match b {
            Button::Left => self.extend(-1),
            Button::Right => self.extend(1),
            Button::Up => self.louder(1),
            Button::Down => self.louder(-1),
            Button::A => self.run(Tool::Copy),
            Button::B => self.run(Tool::Cut),
            Button::X => self.run(Tool::Clear),
            Button::Y => self.edit.panel = Some(Panel::Tools),
            Button::L2 if !held => self.run(Tool::Faster),
            Button::R2 if !held => self.run(Tool::Longer),
            Button::R1 => self.set_tie(true),
            Button::L1 => self.set_tie(false),
            _ => {}
        }
    }

    fn tools_button(&mut self, b: Button) {
        match b {
            Button::Up => self.edit.tool = self.edit.tool.saturating_sub(1),
            Button::Down => self.edit.tool = (self.edit.tool + 1).min(Tool::ALL.len() - 1),
            Button::A => {
                self.edit.panel = None;
                self.run(Tool::ALL[self.edit.tool].0);
            }
            Button::B => self.edit.panel = None,
            _ => {}
        }
    }

    fn nine_button(&mut self, b: Button) {
        let c = self.edit.cell;
        self.edit.message.clear();
        match b {
            Button::Left if !c.is_multiple_of(3) => self.edit.cell -= 1,
            Button::Right if c % 3 < 2 => self.edit.cell += 1,
            Button::Up if c >= 3 => self.edit.cell -= 3,
            Button::Down if c < 6 => self.edit.cell += 3,
            Button::A => {
                self.nine[c] = !self.nine[c];
                if self.nine.iter().any(|on| *on) {
                    self.say(format!("This rhythm is {}", on_off(self.nine[c])));
                } else {
                    self.nine[c] = true;
                    self.say("One rhythm must stay on");
                }
            }
            Button::Y => self.new_rhythm(),
            Button::B => self.edit.panel = None,
            _ => {}
        }
    }

    // ---- one note --------------------------------------------------------

    /// The note before `i` is no longer held into what comes at `i`.
    fn cut_tie(&mut self, i: usize) {
        if let Some(n) = i.checked_sub(1).and_then(|i| self.notes.get_mut(i)) {
            n.tie = false;
        }
    }

    /// Add a note after the cursor: a beat long, or one more triplet until three are complete.
    fn insert(&mut self) {
        let at = if self.notes.is_empty() { 0 } else { self.edit.cursor + 1 };
        let triplets: u32 = self.notes.iter().take(at).rev().take_while(|n| n.triplet).map(Note::ticks).sum();
        let n = match self.notes.get(self.edit.cursor) {
            Some(n) if !triplets.is_multiple_of(BEAT / 2) => Note { level: Some(Level::Normal), tie: false, ..*n },
            _ => Note::default(),
        };
        self.notes.insert(at, n);
        self.cut_tie(at);
        self.edit.cursor = at;
    }

    /// Louder or softer; a rest becomes a note.
    fn louder(&mut self, d: i32) {
        let (mut a, b) = self.selected().unwrap_or((self.edit.cursor, self.edit.cursor + 1));
        // the loudness of tied notes is that of the first one
        while a > 0 && a < self.notes.len() && self.notes[a - 1].tie {
            a -= 1;
        }
        let many = self.edit.anchor.is_some();
        for n in self.notes.iter_mut().take(b).skip(a) {
            let list = [Level::Soft, Level::Normal, Level::Accent];
            n.level = match n.level {
                Some(l) => Some(crate::page::step(&list, l, d)),
                None if many => None,
                None => Some(Level::Normal),
            };
        }
        self.edit.hear = true;
    }

    fn set_tie(&mut self, on: bool) {
        let i = self.edit.cursor;
        let next = self.notes.get(i + 1).is_some_and(|n| n.level.is_some());
        match self.current() {
            Some(n) if !on || (next && n.level.is_some()) => {
                n.tie = on;
                self.say(if on { "Tied to the next note" } else { "Not tied" });
            }
            _ => self.say("A tie needs a note here and one after it"),
        }
    }

    /// Another of the nine for the beat at the cursor.
    fn next_beat_rhythm(&mut self, d: i32) {
        let t0 = self.onset(self.edit.cursor) / BEAT * BEAT;
        let (mut t, mut here) = (0, Vec::new());
        for n in &self.notes {
            if t >= t0 && t < t0 + BEAT {
                here.push(*n);
            }
            t += n.ticks();
        }
        let n = NINE.len() as i32;
        let i = match which(&here) {
            Some(i) => (i as i32 + d).rem_euclid(n),
            None if d > 0 => 0,
            None => n - 1,
        };
        let mut new = beat(i as usize);
        // the loudness at the start of the beat stays
        new[0].level = here.first().and_then(|n| n.level).or(new[0].level);
        if self.put(&new, t0, t0 + BEAT) {
            self.edit.cursor = self.index_at(t0);
        }
    }

    // ---- selection -------------------------------------------------------

    /// "4 notes" or "2 bars".
    pub fn selection_text(&self) -> String {
        let Some((a, b)) = self.selected() else { return String::new() };
        let (t0, t1, bar) = (self.onset(a), self.onset(b), self.beats * BEAT);
        if t0.is_multiple_of(bar) && t1.is_multiple_of(bar) { plural(((t1 - t0) / bar) as usize, "bar") } else { plural(b - a, "note") }
    }

    fn extend(&mut self, d: i32) {
        if self.notes.is_empty() {
            return self.say("No notes yet");
        }
        self.edit.anchor.get_or_insert(self.edit.cursor);
        self.edit.cursor = (self.edit.cursor as i32 + d).clamp(0, self.notes.len() as i32 - 1) as usize;
        self.edit.hear = true;
    }

    fn select(&mut self, t0: u32, t1: u32) {
        self.edit.anchor = Some(self.index_at(t0));
        self.edit.cursor = self.index_at(t1.max(t0 + 1) - 1);
    }

    /// Select the bar at the cursor; if whole bars are selected, add the next one.
    fn select_bar(&mut self) {
        if self.notes.is_empty() {
            return self.say("No notes yet");
        }
        let (bar, end) = (self.beats * BEAT, total(&self.notes));
        let (a, b) = self.selected().unwrap_or((self.edit.cursor, self.edit.cursor + 1));
        let (t0, t1) = (self.onset(a), self.onset(b));
        let up = t1.div_ceil(bar) * bar;
        let whole = self.edit.anchor.is_some() && t0.is_multiple_of(bar) && t1 >= up.min(end);
        self.select(t0 / bar * bar, (if whole { up + bar } else { up }).min(end));
    }

    // ---- moving notes around ---------------------------------------------

    /// Put notes in place of what is between two times; what follows moves if the length differs. Of a
    /// note that is cut the first part stays and rests fill the end. False, and nothing changes, if
    /// no lengths can fill what is left.
    fn put(&mut self, new: &[Note], t0: u32, t1: u32) -> bool {
        let (mut head, mut tail, mut t) = (Vec::new(), Vec::new(), 0);
        for n in &self.notes {
            let (a, b) = (t, t + n.ticks());
            t = b;
            if b <= t0 {
                head.push(*n);
                continue;
            }
            if a >= t1 {
                tail.push(*n);
                continue;
            }
            let (Some(before), Some(after)) = (fill(t0.saturating_sub(a)), fill(b.saturating_sub(t1))) else {
                self.say(NOT_HERE);
                return false;
            };
            let count = before.len();
            head.extend(before.into_iter().enumerate().map(|(i, p)| Note { level: n.level, tie: i + 1 < count, ..p }));
            tail.extend(after.into_iter().map(Note::rest));
        }
        if let Some(n) = head.last_mut() {
            n.tie &= new.is_empty();
        }
        head.extend_from_slice(new);
        head.extend(tail);
        self.notes = head;
        true
    }

    fn paste(&mut self, over: bool) {
        let clip = self.edit.clip.clone();
        if clip.is_empty() {
            return self.say("Nothing copied yet");
        }
        let (len, i) = (total(&clip), self.edit.cursor);
        let (t0, t1) = match (self.selected(), self.notes.get(i)) {
            (Some((a, _)), _) if over => (self.onset(a), self.onset(a) + len),
            (Some((a, b)), _) => (self.onset(a), self.onset(b)),
            (None, Some(n)) if !over && n.level.is_some() => (self.onset(i + 1), self.onset(i + 1)),
            _ => (self.onset(i), self.onset(i) + len),
        };
        if self.put(&clip, t0, t1) {
            self.edit.anchor = None;
            // on the last pasted note, so the next paste follows it
            self.edit.cursor = self.index_at(t0 + len - 1);
            self.say("Pasted");
        }
    }

    fn undo(&mut self, back: bool) {
        let now = self.snapshot();
        let e = &mut self.edit;
        e.last = None;
        let (from, to) = if back { (&mut e.undo, &mut e.redo) } else { (&mut e.redo, &mut e.undo) };
        let Some(s) = from.pop() else {
            return self.say(if back { "Nothing to undo" } else { "Nothing to redo" });
        };
        to.push(now);
        self.restore(s);
        self.say(if back { "Undone" } else { "Done again" });
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot { notes: self.notes.clone(), beats: self.beats, cursor: self.edit.cursor }
    }

    fn restore(&mut self, s: Snapshot) {
        (self.notes, self.beats, self.edit.cursor) = (s.notes, s.beats, s.cursor);
        self.edit.anchor = None;
    }

    fn run(&mut self, tool: Tool) {
        if self.edit.anchor.is_none() && tool.needs_selection() {
            self.select_bar();
        }
        let what = self.selection_text();
        let range = self.selected();
        match (tool, range) {
            (Tool::Paste | Tool::PasteOver, _) => return self.paste(tool == Tool::PasteOver),
            (Tool::Undo | Tool::Redo, _) => return self.undo(tool == Tool::Undo),
            (Tool::New, _) => return self.write_new(),
            (Tool::Tie, _) => {
                let on = self.notes.get(self.edit.cursor).is_some_and(|n| n.tie);
                return self.set_tie(!on);
            }
            (Tool::SelectAll, _) if !self.notes.is_empty() => {
                self.select(0, total(&self.notes));
                return self.say(format!("Selected {}", self.selection_text()));
            }
            (_, None) => return self.say("No notes yet"),
            (Tool::Copy | Tool::Cut, Some((a, b))) => {
                self.edit.clip = self.notes[a..b].to_vec();
                if tool == Tool::Cut {
                    self.notes.drain(a..b);
                    self.cut_tie(a);
                    self.edit.cursor = a;
                }
                self.edit.anchor = None;
                return self.say(format!("{} {what}", if tool == Tool::Cut { "Cut" } else { "Copied" }));
            }
            (Tool::Repeat, Some((a, b))) => {
                let mut again = self.notes[a..b].to_vec();
                // the last one is not held into the repeat
                if let Some(n) = again.last_mut() {
                    n.tie = false;
                }
                let n = again.len();
                self.notes.splice(b..b, again);
                (self.edit.anchor, self.edit.cursor) = (Some(b), b + n - 1);
            }
            (Tool::Reverse, Some((a, b))) => {
                self.cut_tie(a);
                let part = &mut self.notes[a..b];
                part.reverse();
                // a tie joins two notes: it now belongs to the other one
                let ties: Vec<bool> = part.iter().skip(1).map(|n| n.tie).chain([false]).collect();
                part.iter_mut().zip(ties).for_each(|(n, tie)| n.tie = tie);
            }
            (Tool::Clear, Some((a, b))) => self.notes[a..b].iter_mut().for_each(|n| *n = n.rest()),
            (Tool::Longer | Tool::Faster, Some((a, b))) => {
                let longer = tool == Tool::Longer;
                let stop = if longer { Dur::Whole } else { Dur::Sixteenth };
                if self.notes[a..b].iter().any(|n| n.dur == stop) {
                    return self.say(if longer { "A note would get too long" } else { "A note would get too short" });
                }
                for n in &mut self.notes[a..b] {
                    n.dur = if longer { n.dur.longer() } else { n.dur.shorter() };
                }
            }
            (Tool::SelectAll, _) => {}
        }
        if let Some(t) = Tool::ALL.iter().find(|t| t.0 == tool) {
            self.say(t.1);
        }
    }

    /// Replace everything with a generated rhythm.
    pub(super) fn new_rhythm(&mut self) {
        self.act(None, false, Self::write_new);
    }

    fn write_new(&mut self) {
        self.notes = super::generate::phrase(self.wish(), &mut satb::names::Rng::from_time());
        (self.edit.cursor, self.edit.anchor) = (0, None);
        self.say("New rhythm");
    }
}
