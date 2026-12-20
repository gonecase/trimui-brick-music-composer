//! Chords screen (Settings > Chords): find a progression by mode, level and tag, insert it
//! (or a random one) at the cursor's bar, and set the chord symbol at the cursor.

use crate::chords::{
    all_tags, insert_progression, set_chord_at, tonic, transpose_symbol, ChordLength, InsertWhat, Level, Pitch,
    Progression, KEY_CHORDS_MAJOR, KEY_CHORDS_MINOR, PROGRESSIONS,
};
use crate::editor::Editor;
use crate::names::Rng;
use brick_core::Button;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CRow {
    Mode,
    Level,
    Tag,
    Progression,
    Length,
    What,
    Insert,
    InsertRandom,
    ChordHere,
}

pub const CROWS: [CRow; 9] = [
    CRow::Mode,
    CRow::Level,
    CRow::Tag,
    CRow::Progression,
    CRow::Length,
    CRow::What,
    CRow::Insert,
    CRow::InsertRandom,
    CRow::ChordHere,
];

/// Section headings: (first row, heading).
pub const CSECTIONS: [(usize, &str); 3] = [(0, "Find"), (3, "Progression"), (8, "Chord at the cursor")];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModeFilter {
    Any,
    Major,
    Minor,
}

/// Choices on the chords screen; kept while the app runs.
#[derive(Clone, Debug)]
pub struct ChordPanel {
    pub open: bool,
    pub row: usize,
    pub mode: ModeFilter,
    /// None = any level.
    pub level: Option<Level>,
    /// None = any tag.
    pub tag: Option<&'static str>,
    /// Selected progression (index into PROGRESSIONS).
    pub prog: usize,
    pub length: ChordLength,
    pub what: InsertWhat,
}

impl Default for ChordPanel {
    fn default() -> Self {
        Self {
            open: false,
            row: 0,
            mode: ModeFilter::Any,
            level: None,
            tag: None,
            prog: 0,
            length: ChordLength::Bar,
            what: InsertWhat::All,
        }
    }
}

impl CRow {
    pub fn label(self) -> &'static str {
        match self {
            CRow::Mode => "Mode",
            CRow::Level => "Level",
            CRow::Tag => "Uses",
            CRow::Progression => "Progression",
            CRow::Length => "Each chord",
            CRow::What => "Write",
            CRow::Insert => "Insert",
            CRow::InsertRandom => "Random",
            CRow::ChordHere => "Chord here",
        }
    }

    pub fn is_action(self) -> bool {
        matches!(self, CRow::Insert | CRow::InsertRandom)
    }
}

fn cycle<T: Copy + PartialEq>(list: &[T], cur: T, d: i32) -> T {
    let i = list.iter().position(|&x| x == cur).unwrap_or(0) as i32;
    list[(i + d).rem_euclid(list.len() as i32) as usize]
}

impl ChordPanel {
    fn matches(&self, p: &Progression) -> bool {
        let mode_ok = match self.mode {
            ModeFilter::Any => true,
            ModeFilter::Major => !p.minor,
            ModeFilter::Minor => p.minor,
        };
        mode_ok && self.level.is_none_or(|l| p.level == l) && self.tag.is_none_or(|t| p.has_tag(t))
    }

    /// Indexes of the progressions the filters let through.
    pub fn filtered(&self) -> Vec<usize> {
        (0..PROGRESSIONS.len()).filter(|&i| self.matches(&PROGRESSIONS[i])).collect()
    }

    /// The selected progression, if it passes the filters.
    pub fn selected(&self) -> Option<&'static Progression> {
        let p = &PROGRESSIONS[self.prog];
        self.matches(p).then_some(p)
    }

    /// After a filter change: keep the selection if it still passes, else take the first.
    fn refilter(&mut self) {
        if self.selected().is_none() {
            if let Some(&first) = self.filtered().first() {
                self.prog = first;
            }
        }
    }

    pub fn row(&self) -> CRow {
        CROWS[self.row]
    }
}

impl Editor {
    pub fn open_chords(&mut self) {
        self.chord_panel.open = true;
        self.chord_panel.refilter();
    }

    /// Chords offered for "Chord here", in the key at `tick`: (symbol, numeral).
    pub fn key_chords(&self, tick: u32) -> Vec<(String, &'static str)> {
        let key = self.score.bar_at(tick).settings.key_fifths;
        let c = Pitch { letter: 0, alter: 0 };
        let lists: Vec<(&[(&str, &str)], bool)> = match self.chord_panel.mode {
            ModeFilter::Major => vec![(KEY_CHORDS_MAJOR, false)],
            ModeFilter::Minor => vec![(KEY_CHORDS_MINOR, true)],
            ModeFilter::Any => vec![(KEY_CHORDS_MAJOR, false), (KEY_CHORDS_MINOR, true)],
        };
        let mut out: Vec<(String, &'static str)> = Vec::new();
        for (list, minor) in lists {
            for &(numeral, sym) in list {
                let name = transpose_symbol(sym, c, tonic(key, minor));
                if !out.iter().any(|(n, _)| *n == name) {
                    out.push((name, numeral));
                }
            }
        }
        out
    }

    /// Tick the chord-here row works on: the onset of the selected note.
    fn chord_tick(&self) -> u32 {
        self.cursor_tick()
    }

    pub fn chord_value(&self, row: CRow) -> String {
        let p = &self.chord_panel;
        match row {
            CRow::Mode => match p.mode {
                ModeFilter::Any => "major and minor",
                ModeFilter::Major => "major",
                ModeFilter::Minor => "minor",
            }
            .into(),
            CRow::Level => p.level.map(Level::name).unwrap_or("any").into(),
            CRow::Tag => p.tag.unwrap_or("anything").into(),
            CRow::Progression => {
                let list = p.filtered();
                match list.iter().position(|&i| i == p.prog) {
                    Some(pos) if p.selected().is_some() => format!("{} of {}", pos + 1, list.len()),
                    _ => "none match".into(),
                }
            }
            CRow::Length => p.length.name().into(),
            CRow::What => p.what.name().into(),
            CRow::Insert => "A at the cursor's bar".into(),
            CRow::InsertRandom => "A insert a random match".into(),
            CRow::ChordHere => {
                let tick = self.chord_tick();
                match self.score.chords.iter().find(|c| c.tick == tick) {
                    Some(c) if c.numeral.is_empty() => crate::chords::display_name(&c.name),
                    Some(c) => format!("{}  ({})", crate::chords::display_name(&c.name), c.numeral),
                    None => "none".into(),
                }
            }
        }
    }

    pub(crate) fn chord_panel_input(&mut self, b: Button) {
        let row = self.chord_panel.row();
        match b {
            Button::B | Button::Fn1 | Button::Menu => self.chord_panel.open = false,
            Button::Up => self.chord_panel.row = self.chord_panel.row.saturating_sub(1),
            Button::Down => self.chord_panel.row = (self.chord_panel.row + 1).min(CROWS.len() - 1),
            Button::Left => self.change_chord_row(row, -1),
            Button::Right => self.change_chord_row(row, 1),
            Button::A if row == CRow::Insert => self.insert_selected(false),
            Button::A if row == CRow::InsertRandom => self.insert_selected(true),
            Button::A => self.change_chord_row(row, 1),
            _ => {}
        }
    }

    fn change_chord_row(&mut self, row: CRow, d: i32) {
        let p = &mut self.chord_panel;
        match row {
            CRow::Mode => {
                p.mode = cycle(&[ModeFilter::Any, ModeFilter::Major, ModeFilter::Minor], p.mode, d);
                p.refilter();
            }
            CRow::Level => {
                let levels: Vec<Option<Level>> = std::iter::once(None).chain(Level::ALL.map(Some)).collect();
                p.level = cycle(&levels, p.level, d);
                p.refilter();
            }
            CRow::Tag => {
                let tags: Vec<Option<&'static str>> = std::iter::once(None).chain(all_tags().into_iter().map(Some)).collect();
                p.tag = cycle(&tags, p.tag, d);
                p.refilter();
            }
            CRow::Progression => {
                let list = p.filtered();
                if !list.is_empty() {
                    p.prog = cycle(&list, p.prog, d);
                }
            }
            CRow::Length => p.length = cycle(&ChordLength::ALL, p.length, d),
            CRow::What => p.what = cycle(&InsertWhat::ALL, p.what, d),
            CRow::Insert | CRow::InsertRandom => {}
            CRow::ChordHere => {
                let tick = self.chord_tick();
                let options = self.key_chords(tick);
                let cur = self.score.chords.iter().find(|c| c.tick == tick).map(|c| c.name.clone());
                // "none" sits before the first chord
                let pos = cur.and_then(|n| options.iter().position(|(o, _)| *o == n)).map(|i| i as i32 + 1).unwrap_or(0);
                let next = (pos + d).rem_euclid(options.len() as i32 + 1);
                let mark = (next > 0).then(|| {
                    let (name, numeral) = &options[next as usize - 1];
                    (name.clone(), numeral.to_string())
                });
                set_chord_at(&mut self.score, tick, mark);
                self.changed();
            }
        }
    }

    fn insert_selected(&mut self, random: bool) {
        if random {
            let list = self.chord_panel.filtered();
            if list.is_empty() {
                self.message = "No progression matches".into();
                return;
            }
            let mut rng = Rng::from_time();
            let pick = list[(rng.below(list.len() as u64)) as usize];
            self.chord_panel.prog = pick;
        }
        let Some(prog) = self.chord_panel.selected() else {
            self.message = "No progression matches".into();
            return;
        };
        let start = self.score.bar_at(self.cursor_tick()).start;
        let (length, what) = (self.chord_panel.length, self.chord_panel.what);
        let done = insert_progression(&mut self.score, prog, start, length, what);
        // cursor to the start of the inserted chords in every voice
        for v in 0..4 {
            let voice = &self.score.voices[v];
            self.cursor[v] = if voice.notes.is_empty() { 0 } else { voice.index_at(done.start) };
        }
        self.changed();
        self.chord_panel.open = false;
        self.settings = None;
        let names: Vec<String> = done.chords.iter().map(|c| crate::chords::display_name(c)).collect();
        self.message = format!("{}: {}", prog.numerals, names.join(" "));
    }
}
