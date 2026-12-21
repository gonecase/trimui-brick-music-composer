//! Settings screen (FN1): settings of the cursor's bar (time signature, key; apply from that
//! bar on), of the song (title, tempo, tuning), file actions (save, open, new), which voices
//! are shown, and of the app (view, sizes, theme, controls page).

use crate::editor::{Editor, ViewMode, ZOOM_RANGE, ZOOM_STEP};
use crate::model::{key_name, tuning_name, TUNINGS};
use brick_core::{Button, THEMES};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Beats,
    Unit,
    Key,
    Title,
    Tempo,
    Tuning,
    Save,
    Open,
    New,
    /// Show or hide voice 0..4.
    Voice(usize),
    Chords,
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
    Controls,
}

pub const ROWS: [Row; 30] = [
    Row::Beats,
    Row::Unit,
    Row::Key,
    Row::Title,
    Row::Tempo,
    Row::Tuning,
    Row::Save,
    Row::Open,
    Row::New,
    Row::Voice(0),
    Row::Voice(1),
    Row::Voice(2),
    Row::Voice(3),
    Row::Chords,
    Row::Click,
    Row::CountIn,
    Row::Accent,
    Row::Compound,
    Row::Subdivide,
    Row::ClickSound,
    Row::ClickVolume,
    Row::TapTempo,
    Row::MetronomeOnly,
    Row::View,
    Row::Staves,
    Row::TextZoom,
    Row::NotationZoom,
    Row::TabZoom,
    Row::Theme,
    Row::Controls,
];

/// Section headings: (first row, heading). The bar heading is drawn with the bar number.
pub const SECTIONS: [(usize, &str); 7] =
    [(0, "Bar"), (3, "Song"), (6, "File"), (9, "Voices"), (13, "Chords"), (14, "Metronome"), (23, "App")];

const UNITS: [u32; 4] = [2, 4, 8, 16];
const TITLE_CHARS: &str = " ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-'.!&";
pub const TITLE_MAX: usize = 28;

#[derive(Clone, Debug, Default)]
pub struct Settings {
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
        ROWS[self.row]
    }
}

impl Row {
    /// Rows that do something with A instead of holding a value.
    pub fn is_action(self) -> bool {
        matches!(self, Row::Save | Row::Open | Row::New | Row::Chords | Row::MetronomeOnly | Row::Controls)
    }

    pub fn label(self) -> &'static str {
        const VOICES: [&str; 4] = ["Soprano", "Alto", "Tenor", "Bass"];
        match self {
            Row::Beats => "Beats per bar",
            Row::Unit => "Beat unit",
            Row::Key => "Key",
            Row::Title => "Title",
            Row::Tempo => "Tempo",
            Row::Tuning => "Guitar tuning",
            Row::Save => "Save",
            Row::Open => "Open",
            Row::New => "New song",
            Row::Voice(v) => VOICES[v],
            Row::Chords => "Progressions",
            Row::Click => "Click",
            Row::CountIn => "Count-in",
            Row::Accent => "Accent",
            Row::Compound => "6/8, 9/8, 12/8",
            Row::Subdivide => "Subdivide",
            Row::ClickSound => "Sound",
            Row::ClickVolume => "Volume",
            Row::TapTempo => "Tap tempo",
            Row::MetronomeOnly => "Metronome only",
            Row::View => "View",
            Row::Staves => "Notation staves",
            Row::TextZoom => "Text size",
            Row::NotationZoom => "Notation size",
            Row::TabZoom => "Tab size",
            Row::Theme => "Colour theme",
            Row::Controls => "Controls",
        }
    }
}

impl Editor {
    pub fn open_settings(&mut self) {
        let bar = self.score.bar_at(self.cursor_tick()).index;
        self.settings = Some(Settings { row: 0, bar, title_pos: None, help: false, help_scroll: 0 });
    }

    /// Text shown for a row's value.
    pub fn setting_value(&self, row: Row) -> String {
        let bar = self.settings.as_ref().map(|s| s.bar).unwrap_or(0);
        let bs = self.score.settings_at(bar);
        match row {
            Row::Beats => bs.beats_per_bar.to_string(),
            Row::Unit => bs.beat_unit.to_string(),
            Row::Key => key_name(bs.key_fifths),
            Row::Title => self.score.title.clone(),
            Row::Tempo => format!("\u{2669} = {}", self.score.tempo),
            Row::Tuning => tuning_name(&self.score.tuning).to_string(),
            Row::Save => "A save now".to_string(),
            Row::Open => "A choose a song".to_string(),
            Row::New => "A start a new song".to_string(),
            Row::Chords => "A add chords".to_string(),
            Row::Click => if self.metronome.on { "on while playing" } else { "off" }.to_string(),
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
            Row::ClickVolume => format!("{}%", self.metronome.volume),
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
            Button::Fn1 | Button::B | Button::Menu => self.settings = None,
            Button::Up => self.set_row(st.row.saturating_sub(1)),
            Button::Down => self.set_row((st.row + 1).min(ROWS.len() - 1)),
            Button::Left => self.change_setting(st.row(), -1),
            Button::Right => self.change_setting(st.row(), 1),
            Button::A if st.row() == Row::Title => self.start_title_edit(),
            Button::A if st.row() == Row::Controls => self.settings.as_mut().unwrap().help = true,
            Button::A if st.row() == Row::Save => self.save_now(),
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
            Row::Save | Row::Open | Row::New | Row::Chords | Row::MetronomeOnly => return,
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
                    _ => m.volume = (m.volume as i32 + 10 * d).clamp(10, 100) as u32,
                }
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
