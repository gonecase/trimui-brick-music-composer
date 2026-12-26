//! The menu (FN1): a short first page that opens the others. Key and time apply from the
//! cursor's bar on; the other pages hold song, counterpoint, metronome and view settings.

use crate::counterpoint::{self, Mode};
use crate::editor::{Editor, ViewMode, VOLUME_MAX, ZOOM_RANGE, ZOOM_STEP};
use crate::model::{key_name, tuning_name, TUNINGS};
use brick_core::{Button, THEMES};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    /// Opens another page.
    Page(Page),
    Beats,
    Unit,
    Key,
    UpDown,
    Title,
    Tempo,
    Tuning,
    Save,
    Open,
    New,
    /// Show or hide voice 0..4.
    Voice(usize),
    Chords,
    /// The tools panel (copy, invert, reverse, ...).
    Tools,
    Solve,
    CantusVoice,
    Species,
    ExKey,
    ExMode,
    CantusBars,
    Generate,
    /// Solve settings.
    Tips,
    Explain,
    CheckWhen,
    Marks,
    Intervals,
    MainVolume,
    VoiceVolume(usize),
    Instrument,
    OctaveUp,
    Click,
    CountIn,
    Accent,
    Compound,
    Subdivide,
    ClickSound,
    ClickVolume,
    TapTempo,
    MetronomeOnly,
    View,
    Staves,
    TextZoom,
    NotationZoom,
    TabZoom,
    Theme,
    Learn,
    Controls,
    Version,
    /// Saves and closes the app.
    Exit,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Home,
    Song,
    KeyTime,
    Counterpoint,
    /// How solve mode helps; opened from Counterpoint.
    Solve,
    Volume,
    Playback,
    View,
    Help,
}

impl Page {
    pub const ALL: [Page; 9] = [Page::Home, Page::Song, Page::KeyTime, Page::Counterpoint, Page::Solve, Page::Volume, Page::Playback, Page::View, Page::Help];

    pub fn rows(self) -> &'static [Row] {
        match self {
            Page::Home => &[
                Row::Page(Page::Song),
                Row::Page(Page::KeyTime),
                Row::Tools,
                Row::Chords,
                Row::Page(Page::Counterpoint),
                Row::Page(Page::Volume),
                Row::Page(Page::Playback),
                Row::Page(Page::View),
                Row::Page(Page::Help),
                Row::Version,
                Row::Exit,
            ],
            Page::Song => &[Row::New, Row::Open, Row::Save, Row::Title, Row::Tempo, Row::TapTempo, Row::Tuning],
            Page::KeyTime => &[Row::Key, Row::Beats, Row::Unit, Row::UpDown],
            Page::Counterpoint => {
                &[Row::Solve, Row::Page(Page::Solve), Row::Generate, Row::CantusVoice, Row::CantusBars, Row::ExKey, Row::ExMode, Row::Species]
            }
            Page::Solve => &[Row::Tips, Row::Explain, Row::CheckWhen, Row::Marks, Row::Intervals],
            Page::Volume => &[
                Row::MainVolume,
                Row::VoiceVolume(0),
                Row::VoiceVolume(1),
                Row::VoiceVolume(2),
                Row::VoiceVolume(3),
                Row::ClickVolume,
            ],
            Page::Playback => &[
                Row::Instrument,
                Row::OctaveUp,
                Row::Click,
                Row::MetronomeOnly,
                Row::CountIn,
                Row::Accent,
                Row::Subdivide,
                Row::Compound,
                Row::ClickSound,
            ],
            Page::View => &[
                Row::View,
                Row::Staves,
                Row::Voice(0),
                Row::Voice(1),
                Row::Voice(2),
                Row::Voice(3),
                Row::TextZoom,
                Row::NotationZoom,
                Row::TabZoom,
                Row::Theme,
            ],
            Page::Help => &[Row::Learn, Row::Controls],
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Page::Home => "Menu",
            Page::Song => "Song",
            Page::KeyTime => "Key and time",
            Page::Counterpoint => "Counterpoint",
            Page::Solve => "Solve settings",
            Page::Volume => "Volume",
            Page::Playback => "Playback",
            Page::View => "View",
            Page::Help => "Help",
        }
    }

    /// The page B goes back to.
    pub fn parent(self) -> Page {
        match self {
            Page::Solve => Page::Counterpoint,
            _ => Page::Home,
        }
    }

    /// The page a row is on.
    pub fn of(row: Row) -> Page {
        Page::ALL.into_iter().find(|p| p.rows().contains(&row)).expect("every row is on a page")
    }
}

/// Version and build time. tools/build-stock.sh sets the time, so each build for the Brick
/// can be told apart.
pub fn version() -> String {
    match option_env!("SATB_BUILD") {
        Some(t) => format!("{}, built {t}", env!("CARGO_PKG_VERSION")),
        None => format!("{}, development", env!("CARGO_PKG_VERSION")),
    }
}

const UNITS: [u32; 4] = [2, 4, 8, 16];
const TITLE_CHARS: &str = " ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-'.!&";
pub const TITLE_MAX: usize = 28;

#[derive(Clone, Debug, Default)]
pub struct Settings {
    pub page: Page,
    /// Index in the page's rows.
    pub row: usize,
    /// Index of the bar being edited.
    pub bar: u32,
    /// Title editing: cursor position in the title.
    pub title_pos: Option<usize>,
    /// Controls page open.
    pub help: bool,
    /// First row shown on the controls page.
    pub help_scroll: usize,
}

impl Settings {
    pub fn row(&self) -> Row {
        self.page.rows()[self.row]
    }
}

impl Row {
    /// Rows that do something with A instead of holding a value.
    pub fn is_action(self) -> bool {
        matches!(self, Row::Page(_) | Row::Save | Row::Open | Row::New | Row::Chords | Row::Tools | Row::Generate | Row::MetronomeOnly | Row::Controls | Row::Version | Row::Exit)
    }

    pub fn label(self) -> &'static str {
        const VOICES: [&str; 4] = ["Soprano", "Alto", "Tenor", "Bass"];
        match self {
            Row::Page(p) => p.name(),
            Row::Solve => "Solve mode",
            Row::CantusVoice => "Cantus voice",
            Row::Species => "Species",
            Row::ExKey => "Key",
            Row::ExMode => "Mode",
            Row::CantusBars => "Cantus length",
            Row::Generate => "Generate cantus",
            Row::UpDown => "Up / Down moves",
            Row::Version => "Version",
            Row::Exit => "Exit",
            Row::Learn => "Learn mode",
            Row::Beats => "Beats per bar",
            Row::Unit => "Beat unit",
            Row::Key => "Key",
            Row::Title => "Title",
            Row::Tempo => "Tempo",
            Row::Tuning => "Guitar tuning",
            Row::Save => "Save",
            Row::Open => "Song library",
            Row::New => "New song",
            Row::Voice(v) => VOICES[v],
            Row::Chords => "Chords",
            Row::Tools => "Tools",
            Row::Click => "Click with playback",
            Row::CountIn => "Count-in",
            Row::Accent => "Accent",
            Row::Compound => "6/8, 9/8, 12/8",
            Row::Subdivide => "Subdivide",
            Row::ClickSound => "Click sound",
            Row::ClickVolume => "Metronome",
            Row::MainVolume => "Everything",
            Row::VoiceVolume(v) => VOICES[v],
            Row::Tips => "Tips",
            Row::Explain => "Explanations",
            Row::CheckWhen => "Check",
            Row::Marks => "Marks on the score",
            Row::Intervals => "Interval numbers",
            Row::Instrument => "Instrument",
            Row::OctaveUp => "Octave",
            Row::TapTempo => "Tap tempo",
            Row::MetronomeOnly => "Metronome only",
            Row::View => "Show",
            Row::Staves => "Staves",
            Row::TextZoom => "Text size",
            Row::NotationZoom => "Notation size",
            Row::TabZoom => "Tab size",
            Row::Theme => "Colour theme",
            Row::Controls => "All buttons",
        }
    }

    /// One line under the list about the selected row.
    pub fn hint(self) -> &'static str {
        match self {
            Row::Page(Page::Song) => "New song, song library, save, title, tempo and guitar tuning",
            Row::Page(Page::KeyTime) => "Key, time signature, and how Up and Down move a note",
            Row::Page(Page::Counterpoint) => "Make a cantus firmus and check your counterpoint",
            Row::Page(Page::Solve) => "Tips, explanations, when to check and what to mark",
            Row::Page(Page::Volume) => "Everything, each voice and the metronome",
            Row::Page(Page::Playback) => "Instrument, octave up for the small speaker, metronome",
            Row::Page(Page::View) => "Notation or tab, voices shown, sizes and colours",
            Row::Page(_) => "Learn mode and the list of all buttons",
            Row::Tools => "Copy, paste, undo, reverse, invert. Shortcut: Select + Y",
            Row::Chords => "Insert a chord progression or a chord symbol",
            Row::New => "Saves this song first",
            Row::Open => "Open or delete your saved songs",
            Row::Save => "Songs also save by themselves after each change",
            Row::Title => "A edits the title",
            Row::Tempo => "Quarter notes per minute",
            Row::TapTempo => "Press A in time to set the tempo",
            Row::Tuning => "Used for the tab views",
            Row::Key => "Major / minor key signature from this bar on",
            Row::Beats | Row::Unit => "Time signature from this bar on",
            Row::Solve => "Marks mistakes and says why they are wrong. FN2: next one",
            Row::Generate => "Writes a new melody into the cantus voice",
            Row::CantusVoice => "The voice that holds the given melody",
            Row::CantusBars => "Number of bars of a new cantus",
            Row::ExKey => "Key of the whole exercise",
            Row::ExMode => "Scale of the exercise. Minor may raise the 6th and 7th",
            Row::Species => "How your notes move against each cantus note",
            Row::Instrument => "The guitar uses the strings of the tab. For all songs",
            Row::OctaveUp => "Up plays all voices an octave higher. The notes stay as written",
            Row::Click => "Clicks while the song plays",
            Row::MetronomeOnly => "Clicks without the song",
            Row::CountIn => "Bars of clicks before the song starts",
            Row::Accent => "Louder click on the first beat",
            Row::Subdivide => "Extra soft clicks inside each beat",
            Row::Compound => "How to count bars of eighths in threes",
            Row::ClickSound => "You hear each change",
            Row::MainVolume | Row::VoiceVolume(_) | Row::ClickVolume => "Start plays and stops, so you can set it while listening",
            Row::Tips => "Advice in orange, besides the mistakes in red",
            Row::Explain => "Off names the mistake and lets you find out why",
            Row::CheckWhen => "While writing, or only at the end of the cantus",
            Row::Marks => "Rings around the notes with mistakes and tips",
            Row::Intervals => "Between your voice and the cantus, above the score",
            Row::View => "Notation, guitar tab, or both",
            Row::Staves => "One treble staff, or treble and bass",
            Row::Voice(_) => "Hidden voices still play",
            Row::TextZoom => "All text on the screen",
            Row::NotationZoom | Row::TabZoom => "Size and spacing",
            Row::Theme => "Colours of the whole app",
            Row::UpDown => "Applies in every song. X still makes sharps and flats",
            Row::Version => "Compare the build time after copying a new version",
            Row::Exit => "Saves and closes the app, like Menu on the score",
            Row::Learn => "Says on screen what each button did",
            Row::Controls => "What every button does",
        }
    }
}

/// Names of the species, 1 to 5.
const SPECIES: [&str; 5] = ["1: note against note", "2: two notes", "3: four notes", "4: held notes", "5: mixed"];

fn percent(v: u32) -> String {
    if v == 0 { "silent".into() } else { format!("{v}%") }
}

/// One volume step up or down.
fn volume_step(v: u32, d: i32) -> u32 {
    (v as i32 + 10 * d).clamp(0, VOLUME_MAX as i32) as u32
}

/// "3 sharps" for a key signature.
fn signature(fifths: i8) -> String {
    match fifths {
        0 => "no \u{266F} or \u{266D}".into(),
        f if f > 0 => format!("{f}\u{266F}"),
        f => format!("{}\u{266D}", -f),
    }
}

impl Editor {
    pub fn open_settings(&mut self) {
        let bar = self.score.bar_at(self.cursor_tick()).index;
        self.settings = Some(Settings { row: self.menu_rows[Page::Home as usize], bar, ..Default::default() });
    }

    /// Show a page of the menu, on the row it was left at.
    fn open_page(&mut self, page: Page) {
        let row = self.menu_rows[page as usize];
        if let Some(s) = &mut self.settings {
            (s.page, s.row) = (page, row);
        }
    }

    /// Text shown for a row's value.
    pub fn setting_value(&self, row: Row) -> String {
        let bar = self.settings.as_ref().map(|s| s.bar).unwrap_or(0);
        let bs = self.score.settings_at(bar);
        let ex = &self.score.exercise;
        let on = |b: bool| if b { "on" } else { "off" }.to_string();
        match row {
            Row::Page(Page::Song) => self.score.title.clone(),
            Row::Page(Page::KeyTime) => format!("{}/{}  {}", bs.beats_per_bar, bs.beat_unit, key_name(bs.key_fifths)),
            Row::Page(Page::Counterpoint) => format!("solve mode {}", on(ex.solve)),
            Row::Page(Page::Playback) => {
                let sound = if self.guitar { "guitar" } else { "simple tone" };
                format!("{sound}{}, click {}", if self.octave_up { ", octave up" } else { "" }, on(self.metronome.on))
            }
            Row::Page(Page::Solve) => if self.solve.tips { "mistakes and tips" } else { "mistakes only" }.to_string(),
            Row::Page(Page::Volume) => format!("{}%", self.volumes.all),
            Row::Tips => if self.solve.tips { "shown" } else { "hidden" }.to_string(),
            Row::Explain => if self.solve.explain { "why, and how to fix it" } else { "off" }.to_string(),
            Row::CheckWhen => if self.solve.live { "while writing" } else { "when finished" }.to_string(),
            Row::Marks => on(self.solve.marks),
            Row::Intervals => on(self.solve.intervals),
            Row::MainVolume => percent(self.volumes.all),
            Row::VoiceVolume(v) => percent(self.volumes.voices[v]),
            Row::Page(Page::View) => self.mode.name().to_string(),
            Row::Page(_) => format!("learn mode {}", on(self.learn)),
            Row::Solve => on(ex.solve),
            Row::CantusVoice => counterpoint::VOICES[ex.cantus].to_string(),
            Row::Species => SPECIES[ex.species.clamp(1, 5) as usize - 1].to_string(),
            Row::ExKey => {
                let k = self.score.key_fifths;
                format!("{} {}  ({})", counterpoint::tonic_name(k, ex.mode), ex.mode.name(), signature(k))
            }
            Row::ExMode => ex.mode.name().to_string(),
            Row::CantusBars => if ex.bars == 0 { "random, 8 to 12 bars".to_string() } else { format!("{} bars", ex.bars) },
            Row::Generate => "A write it".to_string(),
            Row::UpDown => if self.in_key { "in the key" } else { "half steps" }.to_string(),
            Row::Version => version(),
            Row::Exit => "A save and close".to_string(),
            Row::Learn => on(self.learn),
            Row::Beats => bs.beats_per_bar.to_string(),
            Row::Unit => bs.beat_unit.to_string(),
            Row::Key => key_name(bs.key_fifths),
            Row::Title => self.score.title.clone(),
            Row::Tempo => format!("\u{2669} = {}", self.score.tempo),
            Row::Tuning => tuning_name(&self.score.tuning).to_string(),
            Row::Save => "A save now".to_string(),
            Row::Open => "A choose a song".to_string(),
            Row::New => "A start a new song".to_string(),
            Row::Tools => "copy, reverse, invert".to_string(),
            Row::Chords => if self.score.chords.is_empty() { "none yet".to_string() } else { format!("{} in the song", self.score.chords.len()) },
            Row::Instrument => self.instrument_name(),
            Row::OctaveUp => if self.octave_up { "up an octave" } else { "as written" }.to_string(),
            Row::Click => on(self.metronome.on),
            Row::CountIn => match self.metronome.count_in {
                0 => "none".to_string(),
                1 => "1 bar".to_string(),
                n => format!("{n} bars"),
            },
            Row::Accent => if self.metronome.accent { "first beat" } else { "off" }.to_string(),
            Row::Compound => if self.metronome.compound { "count dotted beats" } else { "count every eighth" }.to_string(),
            Row::Subdivide => match self.metronome.subdivide {
                1 => "off".to_string(),
                n => format!("{n} per beat"),
            },
            Row::ClickSound => self.metronome.sound.name().to_string(),
            Row::ClickVolume => percent(self.metronome.volume),
            Row::TapTempo => format!("\u{2669} = {}  \u{00B7}  tap A", self.score.tempo),
            Row::MetronomeOnly => "A start (Start stops)".to_string(),
            Row::Voice(v) => if self.hidden[v] { "hidden" } else { "shown" }.to_string(),
            Row::View => self.mode.name().to_string(),
            Row::Staves => if self.two_staves { "two, split at C4" } else { "one, 8vb" }.to_string(),
            Row::TextZoom => format!("{}%", self.text_zoom),
            Row::NotationZoom => format!("{}%", self.notation_zoom),
            Row::TabZoom => format!("{}%", self.tab_zoom),
            Row::Theme => self.theme().name.to_string(),
            Row::Controls => "A show all buttons".to_string(),
        }
    }

    pub(crate) fn settings_input(&mut self, b: Button) {
        let Some(st) = self.settings.clone() else { return };
        if st.title_pos.is_some() {
            return self.title_input(b);
        }
        if st.help {
            let s = self.settings.as_mut().unwrap();
            match b {
                Button::A | Button::B | Button::Fn1 | Button::Menu => s.help = false,
                // the view clamps the scroll to what fits
                Button::Down => s.help_scroll += 1,
                Button::Up => s.help_scroll = s.help_scroll.saturating_sub(1),
                _ => {}
            }
            return;
        }
        match b {
            Button::B if st.page != Page::Home => self.open_page(st.page.parent()),
            Button::Start if matches!(st.page, Page::Volume | Page::Playback) => self.toggle_play(),
            Button::Fn1 | Button::B | Button::Menu => self.settings = None,
            Button::Up => self.set_row(st.row.saturating_sub(1)),
            Button::Down => self.set_row((st.row + 1).min(st.page.rows().len() - 1)),
            Button::A | Button::Right if matches!(st.row(), Row::Page(_)) => {
                if let Row::Page(p) = st.row() {
                    self.open_page(p);
                }
            }
            Button::Right | Button::A if st.row() == Row::Tools => self.open_tools(),
            Button::Right if st.row() == Row::Chords => self.open_chords(),
            Button::A if st.row() == Row::Generate => {
                let done = self.generate_cantus();
                self.settings = self.settings.take().filter(|_| !done);
            }
            Button::Left => self.change_setting(st.row(), -1),
            Button::Right => self.change_setting(st.row(), 1),
            Button::A if st.row() == Row::Title => self.start_title_edit(),
            Button::A if st.row() == Row::Controls => self.settings.as_mut().unwrap().help = true,
            Button::A if st.row() == Row::Save => self.save_now(),
            Button::A if st.row() == Row::Exit => self.exit(),
            Button::A if st.row() == Row::Chords => self.open_chords(),
            Button::A if st.row() == Row::TapTempo => self.tap_tempo(),
            Button::A if st.row() == Row::MetronomeOnly => {
                self.settings = None;
                self.start_metronome_only();
            }
            Button::A if st.row() == Row::Open => {
                self.settings = None;
                self.open_browser();
            }
            Button::A if st.row() == Row::New => {
                self.settings = None;
                self.new_song();
            }
            Button::A => self.change_setting(st.row(), 1),
            _ => {}
        }
    }

    fn set_row(&mut self, row: usize) {
        if let Some(s) = &mut self.settings {
            s.row = row;
            self.menu_rows[s.page as usize] = row;
        }
    }

    fn change_setting(&mut self, row: Row, d: i32) {
        let bar = self.settings.as_ref().map(|s| s.bar).unwrap_or(0);
        let mut bs = self.score.settings_at(bar);
        match row {
            Row::Beats => bs.beats_per_bar = (bs.beats_per_bar as i32 + d).clamp(1, 16) as u32,
            Row::Unit => {
                let i = UNITS.iter().position(|&u| u == bs.beat_unit).unwrap_or(1) as i32;
                bs.beat_unit = UNITS[(i + d).clamp(0, UNITS.len() as i32 - 1) as usize];
            }
            Row::Key => bs.key_fifths = (bs.key_fifths as i32 + d).clamp(-7, 7) as i8,
            Row::Title => {
                if d > 0 {
                    self.start_title_edit();
                }
                return;
            }
            Row::Tempo => {
                self.score.tempo = (self.score.tempo as i32 + d).clamp(20, 300) as u32;
                self.changed();
                return;
            }
            Row::Tuning => {
                let i = TUNINGS.iter().position(|(_, t)| t[..] == self.score.tuning[..]).map(|i| i as i32).unwrap_or(-1);
                let n = (i + d).rem_euclid(TUNINGS.len() as i32) as usize;
                self.score.tuning = TUNINGS[n].1.to_vec();
                self.changed();
                return;
            }
            Row::View => {
                let modes = ViewMode::ALL;
                let i = modes.iter().position(|&m| m == self.mode).unwrap_or(0) as i32;
                self.mode = modes[(i + d).rem_euclid(modes.len() as i32) as usize];
                self.prefs_changed();
                return;
            }
            Row::Staves => {
                self.two_staves = !self.two_staves;
                self.prefs_changed();
                return;
            }
            Row::TextZoom | Row::NotationZoom | Row::TabZoom => {
                let z = match row {
                    Row::TextZoom => &mut self.text_zoom,
                    Row::NotationZoom => &mut self.notation_zoom,
                    _ => &mut self.tab_zoom,
                };
                let (lo, hi) = ZOOM_RANGE;
                *z = (*z as i32 + d * ZOOM_STEP as i32).clamp(lo as i32, hi as i32) as u32;
                self.prefs_changed();
                return;
            }
            // file actions only run with A
            Row::Page(_) | Row::Save | Row::Open | Row::New | Row::Chords | Row::Tools | Row::Generate | Row::MetronomeOnly | Row::Version | Row::Exit => return,
            Row::MainVolume | Row::VoiceVolume(_) => {
                let v = if let Row::VoiceVolume(v) = row { Some(v) } else { None };
                let vol = v.map_or(&mut self.volumes.all, |v| &mut self.volumes.voices[v]);
                *vol = volume_step(*vol, d);
                self.apply_volumes();
                self.preview_voice(v.unwrap_or(self.voice));
                self.prefs_changed();
                return;
            }
            Row::Tips | Row::Explain | Row::CheckWhen | Row::Marks | Row::Intervals => {
                let o = &mut self.solve;
                let flag = match row {
                    Row::Tips => &mut o.tips,
                    Row::Explain => &mut o.explain,
                    Row::CheckWhen => &mut o.live,
                    Row::Marks => &mut o.marks,
                    _ => &mut o.intervals,
                };
                *flag = !*flag;
                self.issues = None; // look again with the new settings
                self.issue_focus = 0;
                self.prefs_changed();
                return;
            }
            Row::UpDown => {
                self.in_key = !self.in_key;
                self.prefs_changed();
                return;
            }
            Row::Instrument => {
                self.guitar = !self.guitar;
                self.apply_instrument();
                self.preview_voice(self.voice);
                self.prefs_changed();
                return;
            }
            Row::OctaveUp => {
                self.octave_up = !self.octave_up;
                self.preview_current();
                self.prefs_changed();
                return;
            }
            Row::Learn => {
                self.learn = !self.learn;
                self.prefs_changed();
                return;
            }
            Row::Solve | Row::CantusVoice | Row::Species | Row::ExMode | Row::CantusBars => {
                let ex = &mut self.score.exercise;
                match row {
                    Row::Solve => ex.solve = !ex.solve,
                    Row::CantusVoice => ex.cantus = (ex.cantus as i32 + d).rem_euclid(4) as usize,
                    Row::Species => ex.species = (ex.species as i32 + d).clamp(1, 5) as u8,
                    Row::ExMode => {
                        let i = Mode::ALL.iter().position(|&m| m == ex.mode).unwrap_or(0) as i32;
                        ex.mode = Mode::ALL[(i + d).rem_euclid(Mode::ALL.len() as i32) as usize];
                    }
                    // 0 (random), then 6 to 16
                    _ => ex.bars = match (ex.bars, d > 0) {
                        (0, true) => 6,
                        (0, false) => 0,
                        (6, false) => 0,
                        (n, _) => (n as i32 + d).clamp(6, 16) as u8,
                    },
                }
                self.changed();
                return;
            }
            Row::ExKey => {
                self.score.key_fifths = (self.score.key_fifths as i32 + d).clamp(-7, 7) as i8;
                self.changed();
                return;
            }
            Row::Click | Row::CountIn | Row::Accent | Row::Compound | Row::Subdivide | Row::ClickSound | Row::ClickVolume => {
                let m = &mut self.metronome;
                match row {
                    Row::Click => m.on = !m.on,
                    Row::CountIn => m.count_in = (m.count_in as i32 + d).rem_euclid(3) as u32,
                    Row::Accent => m.accent = !m.accent,
                    Row::Compound => m.compound = !m.compound,
                    Row::Subdivide => m.subdivide = (m.subdivide as i32 - 1 + d).rem_euclid(4) as u32 + 1,
                    Row::ClickSound => {
                        let all = crate::metronome::SoundName::ALL;
                        let i = all.iter().position(|&s| s == m.sound).unwrap_or(0) as i32;
                        m.sound = all[(i + d).rem_euclid(all.len() as i32) as usize];
                    }
                    _ => m.volume = volume_step(m.volume, d),
                }
                self.apply_volumes();
                if matches!(row, Row::ClickSound | Row::ClickVolume | Row::Accent) {
                    self.preview_click();
                }
                self.prefs_changed();
                return;
            }
            Row::TapTempo => {
                self.score.tempo = (self.score.tempo as i32 + d).clamp(20, 300) as u32;
                self.changed();
                return;
            }
            Row::Voice(v) => {
                self.set_hidden(v, !self.hidden[v]);
                return;
            }
            Row::Theme => {
                self.theme = (self.theme as i32 + d).rem_euclid(THEMES.len() as i32) as usize;
                self.prefs_changed();
                return;
            }
            Row::Controls => {
                if d > 0 {
                    self.settings.as_mut().unwrap().help = true;
                }
                return;
            }
        }
        self.score.set_settings(bar, bs);
        self.changed();
    }

    fn start_title_edit(&mut self) {
        if self.score.title.is_empty() {
            self.score.title.push('A');
        }
        let pos = self.score.title.chars().count() - 1;
        if let Some(s) = &mut self.settings {
            s.title_pos = Some(pos);
        }
    }

    /// Arcade-style name entry: Up/Down change the letter, Left/Right move (Right past the
    /// end adds a letter), B deletes, A or FN1 finishes.
    fn title_input(&mut self, b: Button) {
        let Some(pos) = self.settings.as_ref().and_then(|s| s.title_pos) else { return };
        let mut chars: Vec<char> = self.score.title.chars().collect();
        let mut pos = pos.min(chars.len().saturating_sub(1));
        let set: Vec<char> = TITLE_CHARS.chars().collect();
        let mut done = false;
        match b {
            Button::Up | Button::Down => {
                let i = set.iter().position(|&c| c == chars[pos]).unwrap_or(0) as i32;
                let d = if b == Button::Up { 1 } else { -1 };
                chars[pos] = set[(i + d).rem_euclid(set.len() as i32) as usize];
            }
            Button::Left => pos = pos.saturating_sub(1),
            Button::Right => {
                if pos + 1 == chars.len() && chars.len() < TITLE_MAX {
                    // new letter: same case as the previous one
                    chars.push(if chars[pos].is_lowercase() { 'a' } else { 'A' });
                }
                pos = (pos + 1).min(chars.len() - 1);
            }
            Button::B => {
                if chars.len() > 1 {
                    chars.remove(pos);
                    pos = pos.min(chars.len() - 1);
                } else {
                    chars[0] = ' ';
                }
            }
            Button::A | Button::Fn1 | Button::Menu => done = true,
            _ => {}
        }
        let title: String = chars.into_iter().collect();
        if done {
            let t = title.trim().to_string();
            self.score.title = if t.is_empty() { "Untitled".into() } else { t };
        } else {
            self.score.title = title;
        }
        if let Some(s) = &mut self.settings {
            s.title_pos = (!done).then_some(pos);
        }
        self.changed();
    }
}
