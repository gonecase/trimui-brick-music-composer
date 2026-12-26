//! Learn mode: after every button press, a line on the screen says what the button did.

use crate::editor::Editor;
use crate::counterpoint::VOICES;
use crate::model::{step_name, Note};
use crate::settings::{Page, Row, Settings};
use brick_core::Button;

/// The screen that gets the buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Screen {
    Score,
    Menu,
    Title,
    Controls,
    Chords,
    Open,
}

/// What was true before the button was handled.
pub struct Before {
    screen: Screen,
    note: Option<Note>,
    cursor: usize,
    len: usize,
    playing: bool,
    settings: Option<Settings>,
    /// Title of the song the library asks about deleting.
    deleting: Option<String>,
    /// Tools panel open, Select held, notes selected.
    tools: [bool; 3],
}

/// Button names as printed on the Brick, with the Menu combinations that do the same.
pub fn button_name(b: Button) -> &'static str {
    match b {
        Button::Up => "Up",
        Button::Down => "Down",
        Button::Left => "Left",
        Button::Right => "Right",
        Button::Select => "Select",
        Button::Start => "Start",
        Button::Menu => "Menu",
        b => b.name(),
    }
}

fn note_name(n: &Note) -> String {
    let dot = if n.dotted { " dotted" } else { "" };
    let Some(step) = n.step else { return format!("rest {}{dot}", n.dur.name()) };
    let name = step_name(step);
    let (letter, octave) = name.split_at(1);
    let acc = match n.alter {
        Some(1) => "\u{266F}",
        Some(-1) => "\u{266D}",
        Some(0) => "\u{266E}",
        _ => "",
    };
    format!("{letter}{acc}{octave} {}{dot}", n.dur.name())
}

impl Editor {
    fn screen(&self) -> Screen {
        match &self.settings {
            _ if self.browser.is_some() => Screen::Open,
            _ if self.chord_panel.open => Screen::Chords,
            Some(s) if s.title_pos.is_some() => Screen::Title,
            Some(s) if s.help => Screen::Controls,
            Some(_) => Screen::Menu,
            None => Screen::Score,
        }
    }

    pub(crate) fn before(&self) -> Before {
        Before {
            screen: self.screen(),
            note: self.current().copied(),
            cursor: self.cursor[self.voice],
            len: self.score.voices[self.voice].notes.len(),
            playing: self.play_from.is_some(),
            settings: self.settings.clone(),
            tools: [self.tools.is_some(), self.select_held && self.screen() == Screen::Score, self.selection.is_some()],
            deleting: self.browser.as_ref().filter(|b| b.confirm).and_then(|b| b.songs.get(b.sel)).map(|s| s.title.clone()),
        }
    }

    /// What `b` just did.
    pub(crate) fn callout_text(&self, b: Button, was: &Before) -> String {
        let [tools, held, selected] = was.tools;
        if let Some(text) = self.explain_tools(b, tools, held, selected) {
            return text;
        }
        match was.screen {
            Screen::Score => self.explain_score(b, was),
            Screen::Menu => self.explain_menu(b, was),
            Screen::Title => match b {
                Button::Up | Button::Down => "changed the letter".into(),
                Button::Left => "moved to the letter before".into(),
                Button::Right => "moved to the next letter, or added one".into(),
                Button::B => "deleted the letter".into(),
                Button::A | Button::Fn1 | Button::Menu => format!("finished the title: {}", self.score.title),
                _ => "does nothing here".into(),
            },
            Screen::Controls => match b {
                Button::Up | Button::Down => "scrolls the list".into(),
                Button::A | Button::B | Button::Fn1 | Button::Menu => "closed the list of buttons".into(),
                _ => "does nothing here".into(),
            },
            Screen::Open => match b {
                _ if was.deleting.is_some() => {
                    let title = was.deleting.as_deref().unwrap_or_default();
                    match b {
                        Button::A if self.browser.as_ref().is_some_and(|b| b.failed) => format!("could not delete {title}"),
                        Button::A => format!("deleted {title}"),
                        _ => format!("kept {title}"),
                    }
                }
                Button::X if self.browser.as_ref().is_some_and(|b| b.confirm) => "asks before deleting this song".into(),
                Button::Up | Button::Down => "chose another song".into(),
                Button::A => format!("opened {}", self.score.title),
                Button::B | Button::Fn1 | Button::Menu => "closed the song library".into(),
                _ => "does nothing here".into(),
            },
            Screen::Chords => {
                let row = self.chord_panel.row();
                match b {
                    Button::B | Button::Fn1 | Button::Menu => "back to the menu".into(),
                    Button::Up | Button::Down => format!("went to {}", row.label()),
                    Button::A if !self.chord_panel.open => "wrote the chords into the song".into(),
                    Button::A | Button::Left | Button::Right if !row.is_action() => format!("{}: {}", row.label(), self.chord_value(row)),
                    _ => "does nothing here".into(),
                }
            }
        }
    }

    fn explain_score(&self, b: Button, was: &Before) -> String {
        let now = self.current().map(note_name).unwrap_or_default();
        let len = self.score.voices[self.voice].notes.len();
        let same = self.current().copied() == was.note;
        let empty = "no note here yet, A adds one".to_string();
        match b {
            Button::Left if was.cursor == 0 => "already at the first note".into(),
            Button::Left => format!("went to the note before: {now}"),
            Button::Right if len > was.len => format!("past the last note: added a {now}"),
            Button::Right if was.cursor + 1 >= was.len => "already at the last note".into(),
            Button::Right => format!("went to the next note: {now}"),
            Button::A => format!("added a note: {now}"),
            Button::L1 | Button::R1 => format!("went to the {}", VOICES[self.voice]),
            Button::Start if was.playing => "stopped".into(),
            Button::Start if self.selection.is_some() => "plays the selected notes".into(),
            Button::Start => format!("plays from bar {}, press again to stop", self.score.bar_at(self.cursor_tick()).index + 1),
            Button::Fn1 => "opened the menu".into(),
            Button::Fn2 if self.score.exercise.solve => "went to the next mistake".into(),
            Button::Fn2 if self.mode.shows_tab() => "changed the guitar string for this note".into(),
            Button::Fn2 => "chooses the guitar string, in the tab views".into(),
            Button::Menu => "saves and quits: press Menu again to do it".into(),
            _ if was.note.is_none() => empty,
            Button::B => "deleted the note".into(),
            Button::Up | Button::Down if was.note.is_some_and(|n| n.step.is_none()) => format!("started a note here: {now}"),
            Button::Up | Button::Down if same => "that is as far as it goes".into(),
            Button::Up | Button::Down => {
                let way = if b == Button::Up { "up" } else { "down" };
                format!("{} {way}: {now}", if self.in_key { "to the next note of the key," } else { "a half step" })
            }
            Button::L2 | Button::R2 if same => format!("no {} notes than this", if b == Button::L2 { "shorter" } else { "longer" }),
            Button::L2 => format!("made it shorter: {now}"),
            Button::R2 => format!("made it longer: {now}"),
            Button::X if same => "a rest has no sharp or flat".into(),
            Button::X => format!("sharp, flat, natural or as in the key: {now}"),
            Button::Y if self.current().is_some_and(|n| n.dotted) => format!("added a dot, half as long again: {now}"),
            Button::Y => format!("removed the dot: {now}"),
            Button::Select if self.current().is_some_and(|n| n.step.is_none()) => "turned the note into a rest".into(),
            Button::Select => format!("turned the rest into a note: {now}"),
        }
    }

    fn explain_menu(&self, b: Button, was: &Before) -> String {
        let old = was.settings.as_ref().expect("menu was open");
        let row = old.row();
        let value = || format!("{}: {}", row.label(), self.setting_value(row));
        match b {
            Button::Fn1 | Button::Menu => "closed the menu".into(),
            Button::B if old.page == Page::Home => "closed the menu".into(),
            Button::B => format!("back to {}", old.page.parent().name()),
            Button::Start if matches!(old.page, Page::Volume | Page::Playback) => if was.playing { "stopped" } else { "plays the song" }.into(),
            Button::Up | Button::Down => match &self.settings {
                Some(s) => format!("went to {}", s.row().label()),
                None => String::new(),
            },
            Button::A | Button::Right if matches!(row, Row::Page(_) | Row::Chords | Row::Tools | Row::Controls) => format!("opened {}", row.label()),
            Button::Left | Button::Right if row.is_action() => "does nothing here, A does it".into(),
            Button::Left | Button::Right if row == Row::Title && b == Button::Left => "Right or A changes the title".into(),
            Button::A | Button::Right if row == Row::Title => "change the letters with Up and Down".into(),
            Button::A if row.is_action() => match row {
                Row::Generate if self.settings.is_some() => "asks first, see the message".into(),
                Row::Generate => "wrote a new cantus, now add your own voice".into(),
                Row::Save => "saved the song".into(),
                Row::Exit => "saves and closes the app".into(),
                Row::New => format!("saved the song and started {}", self.score.title),
                Row::Open => "opened the song library".into(),
                Row::MetronomeOnly => "started the click, Start stops it".into(),
                _ => value(),
            },
            Button::A | Button::Left | Button::Right => value(),
            _ => "does nothing here".into(),
        }
    }
}
