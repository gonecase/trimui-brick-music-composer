//! Pages of the menu. A feature describes its own; the menu draws all of them in the same way.

use crate::practice::Speed;
use crate::program::{Hit, Program};
use crate::sounds::Sound;
use crate::view::Look;
use brick_core::{Button, Canvas, Input};

/// A line of a page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    pub label: String,
    pub value: String,
    /// Said at the bottom while the line is chosen.
    pub hint: String,
    pub kind: Kind,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    /// Left and Right change it.
    #[default]
    Change,
    /// A does or opens it.
    Press,
    /// Left and Right choose one of several things on the screen, A changes it.
    Pick,
    /// Only to read.
    Info,
}

impl Line {
    pub fn change(label: &str, value: impl Into<String>, hint: &str) -> Self {
        Self { label: label.into(), value: value.into(), hint: hint.into(), kind: Kind::Change }
    }

    pub fn press(label: &str, value: impl Into<String>, hint: &str) -> Self {
        Self { kind: Kind::Press, ..Self::change(label, value, hint) }
    }

    pub fn pick(label: &str, value: impl Into<String>, hint: &str) -> Self {
        Self { kind: Kind::Pick, ..Self::change(label, value, hint) }
    }

    pub fn info(label: &str, value: impl Into<String>, hint: &str) -> Self {
        Self { kind: Kind::Info, ..Self::change(label, value, hint) }
    }
}

/// What the menu does after A.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum After {
    Stay,
    /// Back to the main screen.
    Close,
}

/// Settings, as lines that can change.
pub trait Page {
    fn lines(&self) -> Vec<Line>;
    /// Change line `row` one step up (1) or down (-1); A on a `Change` line is a step up too.
    fn change(&mut self, row: usize, d: i32);
    /// A on a `Press` or `Pick` line.
    fn press(&mut self, _row: usize) -> After {
        After::Stay
    }
}

/// Something the metronome can play instead of the plain click.
pub trait Feature: Page {
    /// Short name of what is set, for the top bar: "7/8, 2+2+3".
    fn title(&self) -> String;
    /// Hits in one round; `sound` is the click sound the user likes.
    fn program(&self, sound: Sound) -> Program;
    /// Draw it on the main screen, inside `area` (x, y, width, height). `now` counts the segments of
    /// `program`, from the start of a round.
    fn draw(&self, c: &mut Canvas, area: (f32, f32, f32, f32), look: &Look, now: &Now);
    /// A button on the main screen. True: it is used up, and the program may have changed.
    fn button(&mut self, _b: Button, _playing: bool) -> bool {
        false
    }
    /// For features that must know if a button is held, repeats or is let go; others need only `button`.
    /// Under the open menu only releases come here, with `playing` true so that they change nothing.
    fn input(&mut self, input: Input, playing: bool) -> bool {
        match input {
            Input::Press(b) | Input::Repeat(b) => self.button(b, playing),
            Input::Release(_) => false,
        }
    }
    /// Menu or FN1 on the main screen: close what is open first. True if there was something.
    fn back(&mut self, _b: Button) -> bool {
        false
    }
    /// Said in the bottom bar.
    fn hints(&self, _playing: bool) -> Option<String> {
        None
    }
    /// A sound to hear right after a button or a change, such as a new note; not while it plays.
    /// `main` is the click sound the user likes.
    fn preview(&mut self, _main: Sound) -> Option<Hit> {
        None
    }
}

/// The present moment, as a feature sees it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Now {
    pub playing: bool,
    /// Counting in; nothing of the feature sounds yet.
    pub lead: bool,
    /// A silent round: time goes on without clicks.
    pub silent: bool,
    pub segment: usize,
    /// Beats since the start of the segment.
    pub at: f64,
    /// Complete rounds since Start.
    pub round: u32,
    /// "Slow and fast", if it is on.
    pub speed: Option<Speed>,
}

/// The next of a list, stopping at its ends.
pub fn step<T: Copy + PartialEq>(list: &[T], now: T, d: i32) -> T {
    let i = list.iter().position(|&x| x == now).unwrap_or(0) as i32;
    list[(i + d).clamp(0, list.len() as i32 - 1) as usize]
}

/// A number one step further, within limits.
pub fn add(now: u32, d: i32, range: std::ops::RangeInclusive<u32>) -> u32 {
    (now as i32 + d).clamp(*range.start() as i32, *range.end() as i32) as u32
}

/// "1 beat", "2 beats".
pub fn count(n: u32, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

pub fn on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}
