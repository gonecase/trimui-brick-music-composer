//! Score model: four independent voices of notes and rests.
//!
//! Pitch is a diatonic step (0 = C4, 1 = D4, 7 = C5, -7 = C3) plus an optional explicit
//! accidental. With no explicit accidental the key signature of the note's bar applies.
//!
//! Time signature and key are set for bar 0 and can change at any later bar
//! (`bar_changes`); a change lasts until the next one.

use serde::{Deserialize, Serialize};

/// Ticks per quarter note. 1 tick = one sixteenth.
pub const TPQ: u32 = 4;

pub const VOICE_NAMES: [&str; 4] = ["S", "A", "T", "B"];
/// Step a new note gets when its voice is empty.
pub const DEFAULT_STEP: [i32; 4] = [7, 2, -3, -7]; // C5, E4, G3, C3
/// Lowest and highest MIDI note the editor allows.
pub const MIDI_RANGE: (i32, i32) = (28, 96);

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dur {
    Sixteenth,
    Eighth,
    Quarter,
    Half,
    Whole,
}

impl Dur {
    pub fn ticks(self) -> u32 {
        match self {
            Dur::Sixteenth => 1,
            Dur::Eighth => 2,
            Dur::Quarter => 4,
            Dur::Half => 8,
            Dur::Whole => 16,
        }
    }

    /// The note value of a time signature's lower number (4 = quarter).
    pub fn from_beat_unit(unit: u32) -> Dur {
        match unit {
            1 => Dur::Whole,
            2 => Dur::Half,
            8 => Dur::Eighth,
            16 => Dur::Sixteenth,
            _ => Dur::Quarter,
        }
    }

    pub fn shorter(self) -> Dur {
        match self {
            Dur::Whole => Dur::Half,
            Dur::Half => Dur::Quarter,
            Dur::Quarter => Dur::Eighth,
            _ => Dur::Sixteenth,
        }
    }

    pub fn longer(self) -> Dur {
        match self {
            Dur::Sixteenth => Dur::Eighth,
            Dur::Eighth => Dur::Quarter,
            Dur::Quarter => Dur::Half,
            _ => Dur::Whole,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Dur::Sixteenth => "1/16",
            Dur::Eighth => "1/8",
            Dur::Quarter => "1/4",
            Dur::Half => "1/2",
            Dur::Whole => "1/1",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Note {
    /// `None` = rest.
    pub step: Option<i32>,
    /// Explicit accidental: -1 flat, 0 natural, 1 sharp. `None` = follow key signature.
    pub alter: Option<i8>,
    pub dur: Dur,
    pub dotted: bool,
    /// Guitar string chosen by the user (0 = low E). `None` = automatic fingering.
    #[serde(default)]
    pub string: Option<u8>,
}

impl Note {
    pub fn new(step: i32, dur: Dur) -> Self {
        Self { step: Some(step), alter: None, dur, dotted: false, string: None }
    }

    pub fn ticks(&self) -> u32 {
        let t = self.dur.ticks();
        if self.dotted {
            t + t / 2
        } else {
            t
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Voice {
    pub notes: Vec<Note>,
}

impl Voice {
    /// Start tick of note `idx` (or end of voice if `idx == len`).
    pub fn onset(&self, idx: usize) -> u32 {
        self.notes.iter().take(idx).map(Note::ticks).sum()
    }

    pub fn total(&self) -> u32 {
        self.onset(self.notes.len())
    }

    /// Index of the note sounding at `tick` (or the last note if past the end).
    pub fn index_at(&self, tick: u32) -> usize {
        let mut t = 0;
        for (i, n) in self.notes.iter().enumerate() {
            if tick < t + n.ticks() {
                return i;
            }
            t += n.ticks();
        }
        self.notes.len().saturating_sub(1)
    }
}

/// Time signature and key that apply from one bar on.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct BarSettings {
    pub beats_per_bar: u32,
    /// 4 = quarter-note beat.
    pub beat_unit: u32,
    /// Positive = sharps, negative = flats.
    pub key_fifths: i8,
}

impl BarSettings {
    pub fn bar_ticks(&self) -> u32 {
        (self.beats_per_bar * TPQ * 4 / self.beat_unit.max(1)).max(1)
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct BarChange {
    pub bar: u32,
    #[serde(flatten)]
    pub settings: BarSettings,
}

/// A bar's position and settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bar {
    pub index: u32,
    pub start: u32,
    pub settings: BarSettings,
}

impl Bar {
    pub fn ticks(&self) -> u32 {
        self.settings.bar_ticks()
    }

    pub fn end(&self) -> u32 {
        self.start + self.ticks()
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Score {
    pub title: String,
    /// Settings of bar 1 (index 0).
    pub key_fifths: i8,
    pub beats_per_bar: u32,
    pub beat_unit: u32,
    /// Changes at later bars, sorted by bar.
    #[serde(default)]
    pub bar_changes: Vec<BarChange>,
    /// Quarter notes per minute.
    pub tempo: u32,
    pub voices: [Voice; 4],
    /// Guitar tuning as MIDI numbers, lowest string first.
    #[serde(default = "standard_tuning")]
    pub tuning: Vec<u8>,
    /// Seconds since 1970 (UTC); 0 = unknown.
    #[serde(default)]
    pub created: u64,
    #[serde(default)]
    pub updated: u64,
    /// Chord symbols on the line above the score, sorted by tick.
    #[serde(default)]
    pub chords: Vec<crate::chords::ChordMark>,
    /// Counterpoint exercise: cantus voice, mode and species.
    #[serde(default)]
    pub exercise: crate::counterpoint::Exercise,
}

pub fn standard_tuning() -> Vec<u8> {
    vec![40, 45, 50, 55, 59, 64] // E2 A2 D3 G3 B3 E4
}

/// Named tunings offered in settings, lowest string first.
pub const TUNINGS: [(&str, [u8; 6]); 6] = [
    ("Standard EADGBE", [40, 45, 50, 55, 59, 64]),
    ("Drop D", [38, 45, 50, 55, 59, 64]),
    ("Half step down", [39, 44, 49, 54, 58, 63]),
    ("DADGAD", [38, 45, 50, 55, 57, 62]),
    ("Open G", [38, 43, 50, 55, 59, 62]),
    ("Open D", [38, 45, 50, 54, 57, 62]),
];

pub fn tuning_name(t: &[u8]) -> &'static str {
    TUNINGS.iter().find(|(_, x)| x[..] == *t).map(|(n, _)| *n).unwrap_or("Custom")
}

impl Score {
    pub fn empty() -> Self {
        Self {
            title: "Untitled".into(),
            key_fifths: 0,
            beats_per_bar: 4,
            beat_unit: 4,
            bar_changes: Vec::new(),
            tempo: 72,
            voices: Default::default(),
            tuning: standard_tuning(),
            created: 0,
            updated: 0,
            chords: Vec::new(),
            exercise: Default::default(),
        }
    }

    /// I - IV - V - I in C major, for tests and snapshots.
    pub fn demo() -> Self {
        let h = Dur::Half;
        let mut s = Score::empty();
        s.title = "Sketch".into();
        let parts: [[i32; 4]; 4] = [
            [7, 7, 6, 7],      // S: C5 C5 B4 C5
            [2, 3, 1, 2],      // A: E4 F4 D4 E4
            [-3, -2, -3, -3],  // T: G3 A3 G3 G3
            [-7, -4, -10, -7], // B: C3 F3 G2 C3
        ];
        for (v, steps) in parts.iter().enumerate() {
            s.voices[v].notes = steps.iter().map(|&st| Note::new(st, h)).collect();
        }
        s
    }

    // ---- bars ------------------------------------------------------------

    fn base_settings(&self) -> BarSettings {
        BarSettings { beats_per_bar: self.beats_per_bar, beat_unit: self.beat_unit, key_fifths: self.key_fifths }
    }

    /// Settings in force at bar `index`.
    pub fn settings_at(&self, index: u32) -> BarSettings {
        let mut s = self.base_settings();
        for c in &self.bar_changes {
            if c.bar <= index {
                s = c.settings;
            }
        }
        s
    }

    /// Change the settings from bar `index` on. Redundant changes are removed.
    pub fn set_settings(&mut self, index: u32, s: BarSettings) {
        if index == 0 {
            self.beats_per_bar = s.beats_per_bar;
            self.beat_unit = s.beat_unit;
            self.key_fifths = s.key_fifths;
        } else {
            self.bar_changes.retain(|c| c.bar != index);
            self.bar_changes.push(BarChange { bar: index, settings: s });
            self.bar_changes.sort_by_key(|c| c.bar);
        }
        // drop changes that repeat what is already in force
        let mut prev = self.base_settings();
        self.bar_changes.retain(|c| {
            let keep = c.settings != prev;
            prev = c.settings;
            keep
        });
    }

    /// Bar number `index` (0-based).
    pub fn bar(&self, index: u32) -> Bar {
        let mut start = 0;
        let mut seg_bar = 0;
        let mut seg = self.base_settings();
        for c in &self.bar_changes {
            if c.bar > index {
                break;
            }
            start += (c.bar - seg_bar) * seg.bar_ticks();
            seg_bar = c.bar;
            seg = c.settings;
        }
        Bar { index, start: start + (index - seg_bar) * seg.bar_ticks(), settings: seg }
    }

    /// The bar that contains `tick`.
    pub fn bar_at(&self, tick: u32) -> Bar {
        let mut start = 0;
        let mut seg_bar = 0;
        let mut seg = self.base_settings();
        for c in &self.bar_changes {
            let c_start = start + (c.bar - seg_bar) * seg.bar_ticks();
            if c_start > tick {
                break;
            }
            start = c_start;
            seg_bar = c.bar;
            seg = c.settings;
        }
        let n = (tick - start) / seg.bar_ticks();
        Bar { index: seg_bar + n, start: start + n * seg.bar_ticks(), settings: seg }
    }

    pub fn total_ticks(&self) -> u32 {
        self.voices.iter().map(Voice::total).max().unwrap_or(0)
    }

    // ---- pitch -----------------------------------------------------------

    /// MIDI number of a note starting at `tick`, applying that bar's key signature when the
    /// note has no explicit accidental.
    pub fn midi_at(&self, note: &Note, tick: u32) -> Option<u8> {
        let step = note.step?;
        let key = self.bar_at(tick).settings.key_fifths;
        let alter = note.alter.unwrap_or_else(|| key_alter(step, key));
        Some(step_to_midi(step, alter).clamp(0, 127) as u8)
    }
}

pub fn step_to_midi(step: i32, alter: i8) -> i32 {
    const SEMIS: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
    60 + step.div_euclid(7) * 12 + SEMIS[step.rem_euclid(7) as usize] + alter as i32
}

/// Accidental the key signature gives to a step.
pub fn key_alter(step: i32, fifths: i8) -> i8 {
    // step classes: C=0 D=1 E=2 F=3 G=4 A=5 B=6
    const SHARPS: [i32; 7] = [3, 0, 4, 1, 5, 2, 6]; // F C G D A E B
    const FLATS: [i32; 7] = [6, 2, 5, 1, 4, 0, 3]; // B E A D G C F
    let pc = step.rem_euclid(7);
    if fifths > 0 && SHARPS[..fifths.min(7) as usize].contains(&pc) {
        1
    } else if fifths < 0 && FLATS[..(-fifths).min(7) as usize].contains(&pc) {
        -1
    } else {
        0
    }
}

/// Spell MIDI note `midi` in key `fifths`: a note of the key if possible, else a natural,
/// else sharp in sharp keys / flat in flat keys (in C: sharp going up, flat going down).
/// Returns (step, explicit accidental or None when the key already gives it).
pub fn spell(midi: i32, fifths: i8, going_up: bool) -> (i32, Option<i8>) {
    let guess = (midi - 60).div_euclid(12) * 7;
    let mut cands: Vec<(i32, i8)> = Vec::new();
    for step in guess - 2..guess + 9 {
        for alter in -1..=1i8 {
            if step_to_midi(step, alter) == midi {
                cands.push((step, alter));
            }
        }
    }
    if let Some(&(s, _)) = cands.iter().find(|(s, a)| *a == key_alter(*s, fifths)) {
        return (s, None);
    }
    if let Some(&(s, _)) = cands.iter().find(|(_, a)| *a == 0) {
        return (s, Some(0));
    }
    let want = if fifths > 0 || (fifths == 0 && going_up) { 1 } else { -1 };
    let &(s, a) = cands.iter().find(|(_, a)| *a == want).or(cands.first()).expect("spelling");
    (s, Some(a))
}

pub fn step_name(step: i32) -> String {
    const NAMES: [&str; 7] = ["C", "D", "E", "F", "G", "A", "B"];
    format!("{}{}", NAMES[step.rem_euclid(7) as usize], 4 + step.div_euclid(7))
}

/// "G major (1#)" style name for a key signature.
pub fn key_name(fifths: i8) -> String {
    const MAJ: [&str; 15] = ["Cb", "Gb", "Db", "Ab", "Eb", "Bb", "F", "C", "G", "D", "A", "E", "B", "F#", "C#"];
    const MIN: [&str; 15] = ["ab", "eb", "bb", "f", "c", "g", "d", "a", "e", "b", "f#", "c#", "g#", "d#", "a#"];
    let i = (fifths.clamp(-7, 7) + 7) as usize;
    let acc = match fifths {
        0 => String::new(),
        f if f > 0 => format!(" ({f}\u{266F})"),
        f => format!(" ({}\u{266D})", -f),
    };
    // letter names with real sharp and flat signs: "B♭ / g (2♭)"
    let sign = |s: &str| {
        let mut c = s.chars();
        let first: String = c.next().into_iter().collect();
        let rest: String = c.as_str().replace('#', "\u{266F}").replace('b', "\u{266D}");
        first + &rest
    };
    format!("{} / {}{}", sign(MAJ[i]), sign(MIN[i]), acc)
}

/// Name of a MIDI pitch class, for tuning labels.
pub fn pitch_class_name(midi: u8) -> &'static str {
    ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"][midi as usize % 12]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pitches() {
        assert_eq!(step_to_midi(0, 0), 60);
        assert_eq!(step_to_midi(5, 0), 69); // A4
        assert_eq!(step_to_midi(-7, 0), 48); // C3
        assert_eq!(step_to_midi(3, 1), 66); // F#4
        assert_eq!(step_name(-10), "G2");
    }

    #[test]
    fn key_signatures() {
        assert_eq!(key_alter(3, 1), 1); // G major: F#
        assert_eq!(key_alter(0, 1), 0);
        assert_eq!(key_alter(6, -1), -1); // F major: Bb
        assert_eq!(key_alter(2, -3), -1); // Eb major: Eb
        assert_eq!(key_name(1), "G / e (1\u{266F})");
        assert_eq!(key_name(-2), "B\u{266D} / g (2\u{266D})");
        assert_eq!(key_name(6), "F\u{266F} / d\u{266F} (6\u{266F})");
    }

    #[test]
    fn spelling() {
        assert_eq!(spell(61, 0, true), (0, Some(1))); // C#4 going up in C
        assert_eq!(spell(61, 0, false), (1, Some(-1))); // Db4 going down in C
        assert_eq!(spell(66, 1, true), (3, None)); // F#4 in G: key gives it
        assert_eq!(spell(65, 1, false), (3, Some(0))); // F natural in G
        assert_eq!(spell(70, -1, true), (6, None)); // Bb4 in F
        assert_eq!(spell(63, 2, true), (1, Some(1))); // D#4 in D major
        assert_eq!(spell(48, 0, true), (-7, None)); // C3
    }

    #[test]
    fn bars_with_changes() {
        let mut s = Score::demo();
        assert_eq!(s.bar(1).start, 16);
        s.set_settings(2, BarSettings { beats_per_bar: 3, beat_unit: 4, key_fifths: 1 });
        assert_eq!(s.bar(2).start, 32);
        assert_eq!(s.bar(3).start, 44); // 3/4 bar = 12 ticks
        assert_eq!(s.bar_at(43).index, 2);
        assert_eq!(s.bar_at(44).index, 3);
        assert_eq!(s.bar_at(15).index, 0);
        assert_eq!(s.settings_at(5).key_fifths, 1);
        // setting it back to the previous values removes the change
        s.set_settings(2, s.settings_at(1));
        assert!(s.bar_changes.is_empty());
    }

    #[test]
    fn key_applies_per_bar() {
        let mut s = Score::empty();
        s.set_settings(1, BarSettings { beats_per_bar: 4, beat_unit: 4, key_fifths: 1 });
        let f = Note::new(3, Dur::Quarter);
        assert_eq!(s.midi_at(&f, 0), Some(65)); // F in C
        assert_eq!(s.midi_at(&f, 16), Some(66)); // F# in G
    }

    #[test]
    fn onsets() {
        let s = Score::demo();
        assert_eq!(s.voices[0].onset(2), 16);
        assert_eq!(s.voices[0].index_at(17), 2);
        assert_eq!(s.total_ticks(), 32);
    }
}
