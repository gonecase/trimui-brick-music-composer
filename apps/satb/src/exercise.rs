//! Counterpoint exercises in the editor: writing a generated cantus firmus into a voice, and
//! solve mode, which marks mistakes on the score and explains the one at the cursor.

use crate::counterpoint::{self, analyse, bar_note, Issue, VOICES};
use crate::editor::Editor;
use crate::model::{Dur, Note};
use crate::names::Rng;
use serde::{Deserialize, Serialize};

/// How solve mode helps. Kept for all songs, in prefs.json.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct SolveOptions {
    /// Also show advice, not only broken rules.
    pub tips: bool,
    /// Say why and how to fix it (else only name the mistake).
    pub explain: bool,
    /// Check while writing (else only once every started voice reaches the end of the cantus).
    pub live: bool,
    /// Rings around the notes on the score.
    pub marks: bool,
    /// Interval numbers between the voice and the cantus, above the score.
    pub intervals: bool,
}

impl Default for SolveOptions {
    fn default() -> Self {
        Self { tips: true, explain: true, live: true, marks: true, intervals: false }
    }
}

/// What the solve panel shows.
pub struct Advice {
    /// None: no mistake at the cursor.
    pub error: Option<bool>,
    pub title: String,
    pub text: String,
}

impl Editor {
    /// Mistakes in the exercise (cached until the score changes); empty when solve mode is off.
    pub fn issues(&mut self) -> &[Issue] {
        if !self.score.exercise.solve || !self.score.bar_changes.is_empty() {
            return &[];
        }
        if self.issues.as_ref().is_none_or(|(rev, _)| *rev != self.rev) {
            let mut found = if self.solve.live || self.finished() { analyse(&self.score) } else { Vec::new() };
            found.retain(|x| x.error || self.solve.tips);
            self.issues = Some((self.rev, found));
        }
        &self.issues.as_ref().unwrap().1
    }

    /// Has every voice that was started reached the end of the cantus (and at least one)?
    fn finished(&self) -> bool {
        let cf = self.score.exercise.cantus;
        let end = self.score.voices[cf].total();
        let mut written = (0..4).filter(|&v| v != cf).map(|v| counterpoint::written(&self.score, v)).filter(|&t| t > 0).peekable();
        written.peek().is_some() && written.all(|t| t >= end)
    }

    /// Indexes of the issues of the note under the cursor.
    fn issues_here(&mut self) -> Vec<usize> {
        let (v, i) = (self.voice, self.cursor[self.voice]);
        self.issues().iter().enumerate().filter(|(_, x)| x.voice == v && x.note == i).map(|(k, _)| k).collect()
    }

    /// Go to the next mistake, first through those of the current note.
    pub(crate) fn next_issue(&mut self) {
        let here = self.issues_here();
        let count = self.issues().len();
        if count == 0 {
            let wait = !self.solve.live && !self.finished();
            self.message = if wait { "Checked when finished" } else { "No mistakes found" }.into();
            return;
        }
        let tick = self.cursor_tick();
        let next = match here.get(self.issue_focus) {
            Some(k) => (k + 1) % count,
            None => self.issues().iter().position(|x| x.tick >= tick).unwrap_or(0),
        };
        let (v, note) = {
            let x = &self.issues()[next];
            (x.voice, x.note)
        };
        self.hidden[v] = false;
        self.voice = v;
        self.cursor[v] = note;
        self.issue_focus = self.issues_here().iter().position(|&k| k == next).unwrap_or(0);
    }

    /// Text for the solve panel.
    pub fn advice(&mut self) -> Advice {
        let plain = |title: String, text: &str| Advice { error: None, title, text: text.into() };
        let ex = self.score.exercise;
        if !self.score.bar_changes.is_empty() {
            return plain("Not checked".into(), "Solve mode needs one key and one time signature for the whole song.");
        }
        if self.score.voices[ex.cantus].notes.iter().all(|n| n.step.is_none()) {
            return plain(format!("No cantus in the {}", VOICES[ex.cantus]), "FN1 > Counterpoint > Generate cantus writes one. You can also write your own, one note per bar.");
        }
        let count = self.issues().len();
        let here = self.issues_here();
        if let Some(&k) = here.get(self.issue_focus).or(here.first()) {
            let explain = self.solve.explain;
            let x = &self.issues()[k];
            let kind = if x.error { "Mistake" } else { "Tip" };
            return Advice { error: Some(x.error), title: format!("{kind} {} of {count}:  {}", k + 1, x.title), text: if explain { x.text.clone() } else { String::new() } };
        }
        let errors = self.issues().iter().filter(|x| x.error).count();
        let tips = count - errors;
        let s = |n: usize| if n == 1 { "" } else { "s" };
        // interval with the cantus at the cursor
        let mut text = String::new();
        if self.voice != ex.cantus {
            if let Some((n, _)) = counterpoint::interval_at(&self.score, self.voice, ex.cantus, self.cursor_tick()) {
                let name = match n {
                    1 => "a unison".to_string(),
                    8 => "an octave".to_string(),
                    2 => "a 2nd".to_string(),
                    3 => "a 3rd".to_string(),
                    n => format!("a {n}th"),
                };
                text = format!("This note is {name} from the cantus. ");
            }
        }
        if count > 0 {
            text += "FN2 goes to the next one.";
            let title = match (errors, tips) {
                (0, t) if self.finished() => format!("Solved, with {t} tip{}", s(t)),
                (0, t) => format!("No mistakes so far, {t} tip{}", s(t)),
                (e, 0) => format!("{e} mistake{}", s(e)),
                (e, t) => format!("{e} mistake{}, {t} tip{}", s(e), s(t)),
            };
            return plain(title, &text);
        }
        if (0..4).all(|v| v == ex.cantus || counterpoint::written(&self.score, v) == 0) {
            text += &format!("Choose another voice with L1 or R1 and add notes with A. Species {}.", ex.species);
            return plain(format!("Cantus in the {}", VOICES[ex.cantus]), &text);
        }
        if self.finished() {
            return plain("Solved: no mistakes".into(), &(text + "Start plays it."));
        }
        if !self.solve.live {
            return plain("Not checked yet".into(), &(text + "Mistakes show when you reach the end of the cantus."));
        }
        plain("No mistakes so far".into(), &(text + "Go on to the end of the cantus."))
    }

    /// Length and dot of a new note at `tick`: what the species asks for in solve mode, else
    /// the bar's beat unit.
    pub fn new_note_len(&self, voice: usize, tick: u32) -> (Dur, bool) {
        let ex = self.score.exercise;
        let beat = (self.default_dur_at(tick), false);
        if !ex.solve {
            return beat;
        }
        let bar = self.score.bar_at(tick);
        let end = self.score.voices[ex.cantus].total();
        let last = end > 0 && tick >= self.score.bar_at(end - 1).start;
        match ex.species {
            _ if voice == ex.cantus || last || ex.species == 1 => bar_note(bar.ticks()).unwrap_or(beat),
            2 => (Dur::Half, false),
            4 => (Dur::Whole, false),
            _ => (Dur::Quarter, false),
        }
    }

    /// Write a new cantus into the chosen voice. Notes that were not generated are only
    /// replaced on a second press. True when done.
    pub(crate) fn generate_cantus(&mut self) -> bool {
        let ex = self.score.exercise;
        if !self.score.bar_changes.is_empty() {
            self.message = "Needs one key and time".into();
            return false;
        }
        let Some((dur, dotted)) = bar_note(self.score.bar(0).ticks()) else {
            self.message = "Use 4/4, 3/4 or 2/2".into();
            return false;
        };
        let v = ex.cantus;
        let own = |e: &Editor, v: usize| e.last_cantus.as_ref().is_some_and(|(u, n)| *u == v && *n == e.score.voices[v].notes);
        if !self.score.voices[v].notes.is_empty() && !own(self, v) && !self.confirm_cantus {
            self.confirm_cantus = true;
            self.message = format!("Replaces the {}: A again", VOICES[v]);
            return false;
        }
        let Some(line) = counterpoint::generate_cantus(&mut Rng::from_time(), self.score.key_fifths, ex.mode, v, ex.bars) else {
            self.message = "No cantus found, try again".into();
            return false;
        };
        // an untouched cantus moves with the voice choice
        if let Some((old, _)) = self.last_cantus.clone().filter(|(old, _)| *old != v && own(self, *old)) {
            self.score.voices[old].notes.clear();
        }
        let notes: Vec<Note> = line.iter().map(|&s| Note { dotted, ..Note::new(s, dur) }).collect();
        self.score.voices[v].notes = notes.clone();
        self.last_cantus = Some((v, notes));
        // go to the voice next to it, at the start
        self.voice = if v > 0 { v - 1 } else { 1 };
        self.hidden[v] = false;
        self.hidden[self.voice] = false;
        for u in 0..4 {
            let len = self.score.voices[u].notes.len();
            self.cursor[u] = self.cursor[u].min(len.saturating_sub(1));
        }
        self.cursor[self.voice] = 0;
        self.cursor[v] = 0;
        self.view_x = 0.0;
        self.changed();
        self.message = format!("New cantus: {}", VOICES[v]);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Score;
    use brick_core::{App, Button, Input::Press};

    fn editor() -> Editor {
        let mut e = Editor::new(Score::empty());
        e.score.exercise.solve = true;
        e
    }

    #[test]
    fn cantus_goes_to_the_chosen_voice_and_moves_with_it() {
        let mut e = editor();
        e.score.exercise.bars = 9;
        assert!(e.generate_cantus());
        assert_eq!(e.score.voices[3].notes.len(), 9);
        assert_eq!(e.voice, 2);
        e.score.exercise.cantus = 1;
        assert!(e.generate_cantus());
        assert_eq!((e.score.voices[3].notes.len(), e.score.voices[1].notes.len()), (0, 9));
        // 3/4: dotted halves; 5/4 has no single note
        e.score.beats_per_bar = 3;
        assert!(e.generate_cantus());
        assert!(e.score.voices[1].notes.iter().all(|n| n.ticks() == 12));
        e.score.beats_per_bar = 5;
        assert!(!e.generate_cantus());
    }

    #[test]
    fn own_notes_need_a_second_press() {
        let mut e = Editor::new(Score::demo());
        let before = e.score.voices[3].notes.clone();
        assert!(!e.generate_cantus());
        assert_eq!(e.score.voices[3].notes, before);
        assert!(e.generate_cantus());
        // the other voices are kept
        assert_eq!(e.score.voices[0].notes, Score::demo().voices[0].notes);
    }

    #[test]
    fn solving_by_buttons() {
        let mut e = editor();
        assert!(e.advice().title.starts_with("No cantus"));
        // C D E D C in the alto
        e.score.exercise.cantus = 1;
        e.score.voices[1].notes = [0, 1, 2, 1, 0].iter().map(|&s| Note::new(s, Dur::Whole)).collect();
        e.changed();
        assert!(e.advice().title.starts_with("Cantus in"));
        e.input(Press(Button::A)); // soprano C5, a whole note
        assert_eq!(e.current().unwrap().dur, Dur::Whole);
        assert_eq!(e.advice().title, "No mistakes so far");
        assert!(e.advice().text.contains("an octave from the cantus"));
        e.input(Press(Button::A)); // C5 over D: a 7th
        let a = e.advice();
        assert_eq!(a.error, Some(true));
        assert!(a.title.contains("7th"), "{}", a.title);
        // FN2 finds it from elsewhere
        e.input(Press(Button::Left));
        assert_eq!(e.advice().error, None);
        e.input(Press(Button::Fn2));
        assert_eq!((e.voice, e.cursor[0]), (0, 1));
        // off: nothing is checked
        e.score.exercise.solve = false;
        assert!(e.issues().is_empty());
    }

    #[test]
    fn options_filter_what_is_shown() {
        // C D E D C in the alto; soprano two octaves up: only a tip. Then a 7th: a mistake.
        let mut e = editor();
        e.score.exercise.cantus = 1;
        e.score.voices[1].notes = [0, 1, 2, 1, 0].iter().map(|&s| Note::new(s, Dur::Whole)).collect();
        e.score.voices[0].notes = [14, 7].iter().map(|&s| Note::new(s, Dur::Whole)).collect();
        e.changed();
        let kinds = |e: &mut Editor| {
            e.issues = None;
            let errors = e.issues().iter().filter(|x| x.error).count();
            (errors, e.issues().len() - errors)
        };
        let (errors, tips) = kinds(&mut e);
        assert!(errors > 0 && tips > 0);
        e.solve.tips = false;
        assert_eq!(kinds(&mut e), (errors, 0));
        // mistakes only by name
        e.cursor[0] = 1;
        assert!(!e.advice().text.is_empty());
        e.solve.explain = false;
        assert!(e.advice().text.is_empty() && e.advice().error == Some(true));
        // only when finished
        e.solve.live = false;
        assert_eq!(kinds(&mut e), (0, 0));
        assert_eq!(e.advice().title, "Not checked yet");
        e.score.voices[0].notes = [7, 7, 9, 6, 7].iter().map(|&s| Note::new(s, Dur::Whole)).collect();
        assert!(kinds(&mut e).0 > 0);
    }

    #[test]
    fn next_mistake_visits_every_issue() {
        let mut e = editor();
        e.score.voices[3].notes = [-7, -6, -5, -6, -7].iter().map(|&s| Note::new(s, Dur::Whole)).collect();
        e.score.voices[0].notes = [4, 5, 6, 3, 9].iter().map(|&s| Note::new(s, Dur::Whole)).collect();
        e.changed();
        let n = e.issues().len();
        assert!(n > 3);
        let mut seen = std::collections::HashSet::new();
        for _ in 0..n {
            e.input(Press(Button::Fn2));
            seen.insert(e.advice().title);
        }
        assert_eq!(seen.len(), n);
    }
}
