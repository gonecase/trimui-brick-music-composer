//! The menu (FN1): pages of settings, worked like the one in SATB.

use crate::course::{STEPS, UNITS};
use crate::drills::Kind;
use crate::app::{place_name, Guide, Mode, Trainer, TEMPO_RANGE, VOLUME_MAX, ZOOM_RANGE};
use crate::music::{key_title, position_name, unlock, Choice, Meter, Strings, MAX_LEVEL, Style};
use brick_core::{theme_index, Button, THEMES};
use satb::metronome::SoundName;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Home,
    Course,
    Drills,
    Practice,
    Music,
    Reading,
    Playback,
    Volume,
    View,
    Help,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Page(Page),
    Progress,
    Version,
    /// Saves and closes the app.
    Exit,
    Today,
    Free,
    // drills and test
    Drill(Kind),
    Cold,
    Aim,
    // course
    Unit,
    Step,
    // reading
    Tempo,
    Suggested,
    Target,
    Scan,
    LookAhead,
    Gaps,
    Mark,
    OtherPosition,
    // free practice
    Level,
    Position,
    Second,
    Strings,
    Bars,
    // music
    Key,
    Mode,
    Modulate,
    Meter,
    Accidentals,
    Doubles,
    Marks,
    Repeats,
    Style,
    // playback
    Guide,
    Instrument,
    OctaveUp,
    Click,
    CountIn,
    Accent,
    Subdivide,
    ClickSound,
    // volume
    MainVolume,
    MusicVolume,
    ClickVolume,
    // view
    Lines,
    LineBars,
    Tab,
    Playhead,
    TextZoom,
    NotationZoom,
    Theme,
    // help
    Learn,
    Controls,
}

impl Page {
    pub const ALL: [Page; 10] =
        [Page::Home, Page::Course, Page::Drills, Page::Practice, Page::Music, Page::Reading, Page::Playback, Page::Volume, Page::View, Page::Help];

    pub fn rows(self) -> &'static [Row] {
        match self {
            Page::Home => &[
                Row::Today,
                Row::Free,
                Row::Page(Page::Course),
                Row::Page(Page::Practice),
                Row::Page(Page::Drills),
                Row::Page(Page::Reading),
                Row::Progress,
                Row::Page(Page::Volume),
                Row::Page(Page::Playback),
                Row::Page(Page::View),
                Row::Page(Page::Help),
                Row::Version,
                Row::Exit,
            ],
            Page::Practice => &[Row::Level, Row::Position, Row::Second, Row::Strings, Row::Bars, Row::Page(Page::Music)],
            Page::Course => &[Row::Unit, Row::Step],
            Page::Drills => &[
                Row::Drill(Kind::Find),
                Row::Drill(Kind::Name),
                Row::Drill(Kind::Pattern),
                Row::Drill(Kind::Hear),
                Row::Cold,
                Row::Aim,
            ],
            Page::Reading => &[Row::Tempo, Row::Suggested, Row::Target, Row::Scan, Row::LookAhead, Row::Gaps, Row::Mark, Row::OtherPosition],
            Page::Music => &[Row::Key, Row::Mode, Row::Modulate, Row::Meter, Row::Accidentals, Row::Doubles, Row::Marks, Row::Repeats, Row::Style],
            Page::Playback => {
                &[Row::Guide, Row::Instrument, Row::OctaveUp, Row::Click, Row::CountIn, Row::Accent, Row::Subdivide, Row::ClickSound]
            }
            Page::Volume => &[Row::MainVolume, Row::MusicVolume, Row::ClickVolume],
            Page::View => &[Row::Lines, Row::LineBars, Row::Tab, Row::Playhead, Row::TextZoom, Row::NotationZoom, Row::Theme],
            Page::Help => &[Row::Learn, Row::Controls],
        }
    }

    /// Page that B goes back to.
    fn parent(self) -> Page {
        if self == Page::Music { Page::Practice } else { Page::Home }
    }

    pub fn name(self) -> &'static str {
        match self {
            Page::Home => "Menu",
            Page::Course => "Course",
            Page::Drills => "Drills and test",
            Page::Practice => "Free practice",
            Page::Music => "Keys and time",
            Page::Reading => "Reading",
            Page::Playback => "Playback",
            Page::Volume => "Volume",
            Page::View => "View",
            Page::Help => "Help",
        }
    }
}

impl Row {
    pub fn label(self) -> &'static str {
        match self {
            Row::Page(p) => p.name(),
            Row::Today => "Today",
            Row::Drill(k) => k.name(),
            Row::Cold => "Cold-read test",
            Row::Aim => "Use my weak spots",
            Row::Target => "Fluent tempo",
            Row::Free => "Mode",
            Row::Unit => "Unit",
            Row::Step => "Step",
            Row::Scan => "Look it over",
            Row::LookAhead => "Look ahead",
            Row::Gaps => "Empty bars",
            Row::Mark => "Mark missed bars",
            Row::OtherPosition => "Same music in",
            Row::Progress => "Progress",
            Row::Version => "Version",
            Row::Exit => "Exit",
            Row::Level => "Level",
            Row::Position => "Position",
            Row::Second => "Shift to",
            Row::Strings => "Strings",
            Row::Bars => "Length",
            Row::Tempo => "Tempo",
            Row::Suggested => "Suggested tempo",
            Row::Key => "Key",
            Row::Mode => "Major / minor",
            Row::Modulate => "Key changes",
            Row::Meter => "Time",
            Row::Accidentals => "Accidentals",
            Row::Doubles => "Chords",
            Row::Marks => "Dynamics",
            Row::Repeats => "Repeats",
            Row::Style => "Style",
            Row::Guide => "While you read",
            Row::Instrument => "Instrument",
            Row::OctaveUp => "Octave",
            Row::Click => "Metronome",
            Row::CountIn => "Count-in",
            Row::Accent => "Accent",
            Row::Subdivide => "Subdivide",
            Row::ClickSound => "Click sound",
            Row::MainVolume => "Everything",
            Row::MusicVolume => "Music",
            Row::ClickVolume => "Metronome",
            Row::Lines => "Lines",
            Row::LineBars => "Bars per line",
            Row::Tab => "Tab",
            Row::Playhead => "Moving line",
            Row::TextZoom => "Text size",
            Row::NotationZoom => "Notation size",
            Row::Theme => "Colour theme",
            Row::Learn => "Learn mode",
            Row::Controls => "All buttons",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Row::Today => "Ten minutes, chosen for you. On the score: Select",
            Row::Drill(k) => k.about(),
            Row::Cold => "Once a week: one new piece, one try, and a score",
            Row::Aim => "One piece in three has more of what you miss",
            Row::Target => "Read a melody this fast and the unit is fluent. A: use it",
            Row::Page(Page::Drills) => "Short exercises, and the weekly cold read",
            Row::Page(Page::Course) => "Which unit and step you are at",
            Row::Page(Page::Practice) => "Level, position, strings, length, keys",
            Row::Page(Page::Reading) => "Tempo, looking over and ahead, other positions",
            Row::Free => "Step by step, or any music at your level",
            Row::Unit => "One key and position, in five steps",
            Row::Step => "What to practise in the unit. On the score: L1 / R1",
            Row::Scan => "Time to scan a new piece before the count-in",
            Row::LookAhead => "Hides the bar you are playing, so you read ahead",
            Row::Gaps => "Some bars stay empty: keep counting, and join in again",
            Row::Mark => "After reading. The app learns what is hard for you",
            Row::OtherPosition => "The piece on screen, moved to another position",
            Row::Page(Page::Music) => "Keys, key changes, time signature, accidentals",
            Row::Page(Page::Playback) => "Instrument, metronome and count-in",
            Row::Page(Page::Volume) => "How loud everything is",
            Row::Page(Page::View) => "Lines, bars, tab, sizes and colours",
            Row::Page(_) => "Learn mode and all buttons",
            Row::Progress => "Your levels, days and pieces. Shortcut: FN2",
            Row::Version => "Shows whether a new copy of the app is running",
            Row::Exit => "A saves and closes the app, like Menu on the score",
            Row::Level => "Your answers change it; each position has its own",
            Row::Position => "Lock it to stay there. Shortcut: L1 / R1",
            Row::Second => "With a locked position: every four bars, go there or back",
            Row::Strings => "Which strings the notes are on",
            Row::Bars => "Bars in a new piece",
            Row::Tempo => "Beats per minute. On the score: L2 / R2",
            Row::Suggested => "For the music on screen. A: use the suggested tempo",
            Row::Key => "The key a piece starts in",
            Row::Mode => "Major or minor keys",
            Row::Modulate => "Move to another key and back within the piece",
            Row::Meter => "The time signature",
            Row::Accidentals => "Sharps, flats and naturals outside the key",
            Row::Doubles => "Two or more notes at once",
            Row::Marks => "Loud and soft, short notes, accents and slurs",
            Row::Repeats => "Repeat signs, two endings, D.C. al Fine",
            Row::Style => "Study, dances, chorale, song or jazz",
            Row::Guide => "Hear the music while you read, or only the click",
            Row::Instrument => "What plays the music",
            Row::OctaveUp => "Up an octave is easier to hear on the small speaker",
            Row::Click => "Clicks after the count-in",
            Row::CountIn => "Bars of clicks before you read",
            Row::Accent => "A stronger click on the first beat",
            Row::Subdivide => "Extra clicks between the beats",
            Row::ClickSound => "What the metronome sounds like",
            Row::MainVolume => "Music and metronome together",
            Row::MusicVolume => "The notes",
            Row::ClickVolume => "The click",
            Row::Lines => "Two lines let you look ahead, one is larger",
            Row::LineBars => "At most; busy bars get more room",
            Row::Tab => "Strings and frets, one line at a time. Shortcut: Y",
            Row::Playhead => "Shows where you should be",
            Row::TextZoom => "Size of all text",
            Row::NotationZoom => "Size of the notes, as far as they fit",
            Row::Theme => "Colours of everything",
            Row::Learn => "Says on screen what every button does",
            Row::Controls => "A list of all buttons",
        }
    }

    fn is_page(self) -> bool {
        matches!(self, Row::Page(_) | Row::Today | Row::Cold | Row::Drill(_) | Row::Progress | Row::Controls)
    }

    /// A setting of free practice; needs a new piece when it changes.
    fn is_free(self) -> bool {
        [Page::Practice, Page::Music].iter().any(|p| p.rows().contains(&self)) && !self.is_page()
    }

    pub fn opens(self) -> bool {
        self.is_page()
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Menu {
    pub page: Page,
    pub row: usize,
    /// The list of buttons is open, scrolled to this row.
    pub controls: Option<usize>,
}

impl Menu {
    pub fn row(&self) -> Row {
        self.page.rows()[self.row]
    }
}

/// Version and build time (set by tools/build-stock.sh).
pub fn version() -> String {
    match option_env!("SIGHT_BUILD") {
        Some(t) => format!("{}, built {t}", env!("CARGO_PKG_VERSION")),
        None => format!("{}, development", env!("CARGO_PKG_VERSION")),
    }
}

/// The next of a list, stopping at its ends.
fn step<T: Copy + PartialEq>(list: &[T], now: T, d: i32) -> T {
    let i = list.iter().position(|&x| x == now).unwrap_or(0) as i32;
    list[(i + d).clamp(0, list.len() as i32 - 1) as usize]
}

fn on_off(on: bool) -> String {
    if on { "on" } else { "off" }.into()
}

fn choice(c: Choice) -> String {
    match c {
        Choice::Auto => "by level",
        Choice::Off => "off",
        Choice::On => "on",
    }
    .into()
}

const BY_LEVEL: &str = "by level";

impl Trainer {
    pub(crate) fn open_menu(&mut self) {
        self.menu = Some(Menu { row: self.menu_rows[0], ..Default::default() });
    }

    fn open_page(&mut self, page: Page) {
        self.menu = Some(Menu { page, row: self.menu_rows[page as usize], controls: None });
    }

    fn close_menu(&mut self) {
        self.menu = None;
        self.keep_level();
        self.save();
        if self.stale {
            self.leave();
            self.new_piece();
            self.message = match self.lesson {
                Some(at) => format!("Unit {}, {}", UNITS[at.unit].id, at.step().name().to_lowercase()),
                None => format!("Free practice, level {}", self.level as u32),
            };
        }
    }

    /// Write down a level that was chosen in the menu.
    fn keep_level(&mut self) {
        if let Some(l) = self.level_edit.take() {
            self.set_level(l);
        }
    }

    /// Current value of a row.
    pub fn value(&self, row: Row) -> String {
        let (p, r) = (&self.prefs, &self.prefs.request);
        let percent = |v: u32| format!("{v}%");
        match row {
            Row::Today => match self.today.items.iter().filter(|i| i.done).count() {
                0 => "ten minutes for you".into(),
                n => format!("{n} of {} done", self.today.items.len()),
            },
            Row::Page(Page::Drills) => format!("cold read {}", self.cold_when()),
            Row::Drill(k) => self.drill_last(k),
            Row::Cold => self.cold_when(),
            Row::Aim => on_off(p.aim),
            Row::Target => self.target().map_or("in the course only".into(), |t| t.to_string()),
            Row::Free => if p.free { "free practice" } else { "course" }.into(),
            Row::Page(Page::Course) => {
                let at = self.current_place();
                format!("unit {}, {}", UNITS[at.unit].id, at.step().name().to_lowercase())
            }
            Row::Page(Page::Reading) => format!("{} bpm, look ahead {}", self.tempo, on_off(p.look_ahead)),
            Row::Unit => {
                let unit = &UNITS[self.current_place().unit];
                format!("{} {}", unit.id, unit.title())
            }
            Row::Step => {
                let at = self.current_place();
                format!("{} of {}, {}", at.step + 1, STEPS.len(), at.step().name().to_lowercase())
            }
            Row::Scan => if p.scan == 0 { "no".into() } else { format!("{} seconds", p.scan) },
            Row::LookAhead => match (p.look_ahead, p.look_next) {
                (false, _) => "off",
                (true, false) => "hides the bar you play",
                _ => "hides that and the next",
            }
            .into(),
            Row::Gaps => on_off(p.gaps),
            Row::Mark => on_off(p.mark),
            Row::OtherPosition => place_name(self.piece.bars[0].position),
            Row::Page(Page::Practice) => {
                let place = match r.position {
                    None => "positions by level".into(),
                    Some(0) => "open position".into(),
                    Some(x) => format!("position {}", position_name(x)),
                };
                format!("level {}, {place}", self.current_level() as u32)
            }
            Row::Page(Page::Music) => match r.key {
                Some(k) => key_title(k, r.minor.unwrap_or(false)),
                None => format!("keys {BY_LEVEL}"),
            },
            Row::Page(Page::Playback) => format!("{}, click {}", if p.guitar { "guitar" } else { "tone" }, on_off(p.metronome.on)),
            Row::Page(Page::Volume) => percent(p.volume),
            Row::Page(Page::View) => format!("{} line{}, {} bars", p.lines, if p.lines == 1 { "" } else { "s" }, p.line_bars),
            Row::Page(_) => format!("learn mode {}", on_off(p.learn)),
            Row::Progress => match self.progress.pieces().count() {
                0 => "nothing yet".into(),
                1 => "1 piece".into(),
                n => format!("{n} pieces"),
            },
            Row::Version => version(),
            Row::Exit => "save and close".into(),
            Row::Level => {
                let l = self.level_edit.unwrap_or_else(|| self.current_level());
                format!("{} of {MAX_LEVEL}", l as u32)
            }
            Row::Position => r.position.map_or(BY_LEVEL.into(), |x| if x == 0 { "open".into() } else { format!("{} (fret {x})", position_name(x)) }),
            Row::Second => match (r.position, r.second) {
                (None, _) => "lock a position first".into(),
                (_, None) => "nowhere".into(),
                (_, Some(x)) => position_name(x).into(),
            },
            Row::Strings => match r.strings {
                Strings::Auto => BY_LEVEL,
                Strings::All => "all six",
                Strings::High => "the three thin ones",
                Strings::Low => "the three thick ones",
            }
            .into(),
            Row::Bars => r.bars.map_or(BY_LEVEL.into(), |b| format!("{b} bars")),
            Row::Tempo => match p.tempo {
                Some(t) => format!("{t} for all music"),
                None if self.tempo == self.suggested_tempo() => format!("{}, as suggested", self.tempo),
                None => format!("{} for this music", self.tempo),
            },
            Row::Suggested => self.suggested_tempo().to_string(),
            Row::Key => r.key.map_or(BY_LEVEL.into(), |k| {
                let name = |minor| key_title(k, minor);
                match r.minor {
                    Some(minor) => name(minor),
                    None => format!("{} or {}", name(false), name(true)),
                }
            }),
            Row::Mode => match r.minor {
                None => "both",
                Some(false) => "major",
                Some(true) => "minor",
            }
            .into(),
            Row::Modulate => choice(r.modulate),
            Row::Meter => r.meter.map_or(BY_LEVEL.into(), Meter::name),
            Row::Accidentals => choice(r.accidentals),
            Row::Doubles => choice(r.doubles),
            Row::Marks => choice(r.marks),
            Row::Repeats => choice(r.repeats),
            Row::Style => r.style.map_or(BY_LEVEL.into(), |s| s.name().into()),
            Row::Guide => match p.guide {
                Guide::Off => "only the click",
                Guide::Quiet => "quiet music",
                Guide::Full => "full music",
            }
            .into(),
            Row::Instrument => if p.guitar { "nylon guitar" } else { "simple tone" }.into(),
            Row::OctaveUp => if p.octave_up { "up an octave" } else { "as a guitar sounds" }.into(),
            Row::Click => on_off(p.metronome.on),
            Row::CountIn => format!("{} bar{}", p.metronome.count_in.max(1), if p.metronome.count_in > 1 { "s" } else { "" }),
            Row::Accent => if p.metronome.accent { "first beat" } else { "off" }.into(),
            Row::Subdivide => match p.metronome.subdivide {
                0 | 1 => "off".into(),
                n => format!("{n} per beat"),
            },
            Row::ClickSound => p.metronome.sound.name().into(),
            Row::MainVolume => percent(p.volume),
            Row::MusicVolume => percent(p.music_volume),
            Row::ClickVolume => percent(p.metronome.volume),
            Row::Lines => p.lines.to_string(),
            Row::LineBars => format!("up to {}", p.line_bars),
            Row::Tab => if p.tab { "shown" } else { "hidden" }.into(),
            Row::Playhead => if p.playhead { "shown" } else { "hidden" }.into(),
            Row::TextZoom => percent(p.text_zoom),
            Row::NotationZoom => percent(p.notation_zoom),
            Row::Theme => self.theme().name.into(),
            Row::Learn => on_off(p.learn),
            Row::Controls => "show them".into(),
        }
    }

    fn set_row(&mut self, row: usize) {
        if let Some(m) = &mut self.menu {
            m.row = row;
            self.menu_rows[m.page as usize] = row;
        }
    }

    pub(crate) fn menu_input(&mut self, b: Button) {
        let Some(m) = self.menu else { return };
        if let Some(scroll) = m.controls {
            let scroll = match b {
                Button::Up => Some(scroll.saturating_sub(1)),
                Button::Down => Some(scroll + 1), // the view stops at the end
                Button::A | Button::B | Button::Fn1 | Button::Menu => None,
                _ => Some(scroll),
            };
            self.menu = Some(Menu { controls: scroll, ..m });
            return;
        }
        match (b, m.row()) {
            (Button::B, _) if m.page != Page::Home => self.open_page(m.page.parent()),
            (Button::B | Button::Fn1 | Button::Menu, _) => self.close_menu(),
            (Button::Up, _) => self.set_row(m.row.saturating_sub(1)),
            (Button::Down, _) => self.set_row((m.row + 1).min(m.page.rows().len() - 1)),
            // hear the volumes and sounds while changing them
            (Button::Start, _) if matches!(m.page, Page::Volume | Page::Playback) => match self.run {
                Some(_) => self.stop(),
                None => self.start(Mode::Listen),
            },
            (Button::A | Button::Right, Row::Page(p)) => self.open_page(p),
            (Button::A | Button::Right, Row::Today) => {
                self.close_menu();
                self.open_today();
            }
            (Button::A | Button::Right, Row::Drill(kind)) => {
                self.close_menu();
                self.open_drill(kind, None);
            }
            (Button::A | Button::Right, Row::Cold) => {
                if crate::coach::cold_wait(&self.progress) == 0 {
                    self.close_menu();
                }
                self.start_cold();
            }
            (Button::A | Button::Right, Row::Progress) => {
                self.close_menu();
                self.open_stats();
            }
            (Button::A | Button::Right, Row::Controls) => self.menu = Some(Menu { controls: Some(0), ..m }),
            (Button::A, Row::Exit) => self.exit(),
            (Button::Left, row) => self.change(row, -1),
            (Button::A | Button::Right, row) => self.change(row, 1),
            _ => {}
        }
    }

    fn change(&mut self, row: Row, d: i32) {
        if row == Row::Position {
            self.keep_level(); // it belongs to the old position
        }
        let level = self.level_edit.unwrap_or_else(|| self.current_level());
        let suggested = self.suggested_tempo();
        let at = self.current_place();
        let (r_old, tempo_old) = (self.prefs.request, self.prefs.tempo);
        let p = &mut self.prefs;
        let r = &mut p.request;
        let volume = |v: u32| (v as i32 + 10 * d).clamp(0, VOLUME_MAX as i32) as u32;
        let zoom = |v: u32| (v as i32 + 10 * d).clamp(ZOOM_RANGE.0 as i32, ZOOM_RANGE.1 as i32) as u32;
        const CHOICES: [Choice; 3] = [Choice::Auto, Choice::Off, Choice::On];
        match row {
            Row::OtherPosition => return self.other_position(d),
            Row::Target => {
                if let Some(t) = self.lesson.map(|at| crate::coach::target_tempo(at.unit, self.piece.meter)) {
                    p.tempo = None;
                    self.tempo = t;
                    self.message = format!("Tempo is {t} for this music");
                }
                return;
            }
            Row::Suggested => {
                p.tempo = None;
                self.tempo = suggested;
                self.message = format!("Tempo is {suggested}, and follows what is suggested");
                return;
            }
            Row::Unit => {
                let unit = (at.unit as i32 + d).clamp(0, UNITS.len() as i32 - 1) as usize;
                if unit != at.unit || self.prefs.free {
                    self.go_to(crate::course::Place { unit, step: 0 });
                    self.stale = true;
                }
                return;
            }
            Row::Step => {
                let step = (at.step as i32 + d).clamp(0, STEPS.len() as i32 - 1) as usize;
                self.go_to(crate::course::Place { step, ..at });
                self.message = STEPS[step].about().into();
                self.stale = true;
                return;
            }
            Row::Free => p.free = !p.free,
            Row::Scan => p.scan = step(&[0, 5, 10, 20, 30], p.scan, d),
            Row::LookAhead => {
                (p.look_ahead, p.look_next) = step(&[(false, false), (true, false), (true, true)], (p.look_ahead, p.look_ahead && p.look_next), d);
            }
            Row::Gaps => p.gaps = !p.gaps,
            Row::Mark => p.mark = !p.mark,
            Row::Aim => p.aim = !p.aim,
            Row::Level => {
                let l = (level.floor() + d as f32).clamp(1.0, MAX_LEVEL as f32);
                self.level_edit = Some(l);
                p.free = true;
                self.stale = true;
                self.message = format!("Level {}: {}", l as u32, unlock(l as u32));
                return;
            }
            Row::Position => r.position = Trainer::step_position(r.position, d),
            Row::Second if r.position.is_some() => r.second = Trainer::step_position(r.second, d),
            Row::Strings => r.strings = step(&[Strings::Auto, Strings::All, Strings::High, Strings::Low], r.strings, d),
            Row::Bars => r.bars = step(&[None, Some(4), Some(8), Some(12), Some(16), Some(24), Some(32)], r.bars, d),
            Row::Tempo => {
                let t = p.tempo.unwrap_or(self.tempo) as i32 + 2 * d;
                p.tempo = Some(t.clamp(TEMPO_RANGE.0 as i32, TEMPO_RANGE.1 as i32) as u32);
            }
            Row::Key => {
                let list: Vec<Option<i8>> = std::iter::once(None).chain((-6..=6).map(Some)).collect();
                // from "by level", the first key is C
                r.key = if r.key.is_none() { Some(0) } else { step(&list, r.key, d) };
            }
            Row::Mode => r.minor = step(&[None, Some(false), Some(true)], r.minor, d),
            Row::Modulate => r.modulate = step(&CHOICES, r.modulate, d),
            Row::Meter => {
                let list: Vec<Option<Meter>> = std::iter::once(None).chain(Meter::ALL.map(Some)).collect();
                r.meter = step(&list, r.meter, d);
            }
            Row::Accidentals => r.accidentals = step(&CHOICES, r.accidentals, d),
            Row::Doubles => r.doubles = step(&CHOICES, r.doubles, d),
            Row::Marks => r.marks = step(&CHOICES, r.marks, d),
            Row::Repeats => r.repeats = step(&CHOICES, r.repeats, d),
            Row::Style => {
                let list: Vec<Option<Style>> = std::iter::once(None).chain(Style::ALL.map(Some)).collect();
                r.style = step(&list, r.style, d);
            }
            Row::Guide => p.guide = step(&[Guide::Off, Guide::Quiet, Guide::Full], p.guide, d),
            Row::Instrument => p.guitar = !p.guitar,
            Row::OctaveUp => p.octave_up = !p.octave_up,
            Row::Click => p.metronome.on = !p.metronome.on,
            Row::CountIn => p.metronome.count_in = (p.metronome.count_in.max(1) as i32 + d).clamp(1, 2) as u32,
            Row::Accent => p.metronome.accent = !p.metronome.accent,
            Row::Subdivide => p.metronome.subdivide = (p.metronome.subdivide.max(1) as i32 + d).clamp(1, 4) as u32,
            Row::ClickSound => p.metronome.sound = step(&SoundName::ALL, p.metronome.sound, d),
            Row::MainVolume => p.volume = volume(p.volume),
            Row::MusicVolume => p.music_volume = volume(p.music_volume),
            Row::ClickVolume => p.metronome.volume = volume(p.metronome.volume),
            Row::Lines => p.lines = (p.lines as i32 + d).clamp(1, 2) as u32,
            Row::LineBars => p.line_bars = (p.line_bars as i32 + d).clamp(2, 4) as u32,
            Row::Tab => p.tab = !p.tab,
            Row::Playhead => p.playhead = !p.playhead,
            Row::TextZoom => p.text_zoom = zoom(p.text_zoom),
            Row::NotationZoom => p.notation_zoom = zoom(p.notation_zoom),
            Row::Theme => {
                let n = THEMES.len() as i32;
                p.theme = THEMES[(theme_index(&p.theme) as i32 + d).rem_euclid(n) as usize].name.into();
            }
            Row::Learn => p.learn = !p.learn,
            _ => {}
        }
        if row.is_free() && self.prefs.request != r_old {
            self.prefs.free = true;
        }
        if self.prefs.request != r_old || row == Row::Free {
            self.stale = true;
        }
        if self.prefs.tempo != tempo_old {
            self.tempo = self.prefs.tempo.unwrap_or(suggested);
        }
        if row == Row::Tab {
            self.tab = self.prefs.tab && !self.piece.rhythm;
        }
        self.apply_sound();
        match row {
            Row::ClickSound | Row::ClickVolume => self.preview_click(),
            Row::Instrument | Row::OctaveUp | Row::MainVolume | Row::MusicVolume => self.preview_note(),
            _ => {}
        }
    }
}
