//! Opens the drills from the app: sound, buttons and the history.

use crate::app::{Trainer, NOT_WRITTEN};
use crate::coach::Task;
use crate::drills::{Drill, Kind, Outcome, Setup, Summary};
use crate::facts::Tag;
use crate::progress::Entry;
use brick_core::Button;
use std::time::Instant;

/// Name of the drills in the history.
pub const TRACK: &str = "drill";
/// Missed notes that are kept for the next round.
const NOTES: usize = 12;

/// Name of a kind in the history and the preferences; do not change one.
pub fn id(kind: Kind) -> &'static str {
    match kind {
        Kind::Find => "find",
        Kind::Name => "name",
        Kind::Pattern => "pattern",
        Kind::Hear => "hear",
    }
}

impl Trainer {
    /// Open a drill that fits where you are; `task` if it belongs to today's list.
    pub(crate) fn open_drill(&mut self, kind: Kind, task: Option<Task>) {
        self.stop();
        self.menu = None;
        self.message.clear();
        self.apply_sound();
        let mut setup = match self.prefs.free {
            true => Setup::from_level(self.current_level() as u32, &self.prefs.request),
            false => Setup::from_course(self.current_place()),
        };
        if let Some(Task::Flash(p)) = task {
            setup.positions = vec![p];
        }
        let weak: Vec<Tag> = crate::coach::weak(&self.progress, satb::library::now());
        let setup = setup.with_weak(self.prefs.weak_notes.clone(), weak);
        let mut drill = Drill::new(kind, setup, self.seed());
        if let Some(&ms) = self.prefs.drill_times.get(id(kind)) {
            drill = drill.with_time(ms);
        }
        self.drill = Some(drill);
        self.drill_task = task;
        self.drill_finished = false;
        self.drill_sound();
    }

    pub(crate) fn drill_input(&mut self, b: Button) {
        let Some(drill) = &mut self.drill else { return };
        let outcome = drill.input(b);
        self.drill_sound();
        match outcome {
            Outcome::None => {}
            Outcome::Finished(s) => {
                self.drill_finished = true;
                if let Some(kind) = self.drill.as_ref().map(|d| d.kind) {
                    self.record_drill(kind, s);
                }
            }
            Outcome::Close => {
                let Some(drill) = self.drill.take() else { return };
                if drill.time() > 0 || drill.kind.one_note() {
                    self.prefs.drill_times.insert(id(drill.kind).into(), drill.time());
                }
                if let Some(s) = drill.partial() {
                    self.record_drill(drill.kind, s);
                }
                self.save();
                if self.progress.failed {
                    self.message = NOT_WRITTEN.into();
                }
                // from today's list, and done: back to it
                if let Some(task) = self.drill_task.take().filter(|_| self.drill_finished) {
                    self.task_done(task);
                }
            }
        }
    }

    pub(crate) fn drill_update(&mut self) -> bool {
        let redraw = self.drill.as_mut().is_some_and(|d| d.update(Instant::now()));
        self.drill_sound();
        redraw
    }

    /// Hand what the drill wants to be heard to the synth.
    fn drill_sound(&mut self) {
        let Some(sound) = self.drill.as_mut().and_then(|d| d.sound()) else { return };
        let events = sound.events(self.prefs.octave_up);
        self.play_events(events);
    }

    fn record_drill(&mut self, kind: Kind, s: Summary) {
        if kind.one_note() {
            // a note that went well leaves the list, a missed one comes to the front
            let notes = &mut self.prefs.weak_notes;
            notes.retain(|m| !s.work.iter().any(|w| w.pitch.midi == *m));
            for w in s.work.iter().filter(|w| w.missed).rev() {
                notes.insert(0, w.pitch.midi);
            }
            notes.dedup();
            notes.truncate(NOTES);
        }
        self.progress.add(Entry {
            time: satb::library::now(),
            track: TRACK.into(),
            unit: id(kind).into(),
            right: s.right,
            of: s.of,
            seconds: s.seconds,
            marked: true,
            facts: s.facts,
            ..Default::default()
        });
        self.save();
    }

    /// Last result of a drill, for the menu.
    pub(crate) fn drill_last(&self, kind: Kind) -> String {
        let mut all = self.progress.entries.iter().rev().filter(|e| e.track == TRACK && e.unit == id(kind));
        all.next().map_or("not yet".into(), |e| format!("last time {} of {}", e.right, e.of))
    }
}

/// Learn mode: what a button does in a drill.
pub(crate) fn explain(d: &Drill, b: Button) -> String {
    match b {
        Button::A => "shows the answer; then, A means you had it right".into(),
        Button::B => "with the answer in sight: it was wrong, and it comes back later".into(),
        Button::X => "hear it again".into(),
        Button::Up | Button::Down => match d.time() {
            0 => "no time limit".into(),
            ms => format!("{} seconds for each", ms as f32 / 1000.0),
        },
        Button::Menu => "leaves the drill".into(),
        _ => "does nothing here".into(),
    }
}
