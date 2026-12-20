//! Chords: symbols, the progression library, four-part voicing, and writing a progression
//! into the score.
//!
//! The progressions come from "Building progressions"
//! (https://www.arjunashankar.com/log/progressions-explained), used with the author's
//! permission. They are written in C (major) or C minor and transposed to the key at the
//! insert point: major progressions to the major tonic, minor ones to the relative minor.

use crate::model::{key_alter, step_to_midi, Dur, Note, Score, Voice};
use serde::{Deserialize, Serialize};

/// A chord symbol on the chord line above the score.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ChordMark {
    pub tick: u32,
    /// Chord symbol with ASCII accidentals ("Bb7", "G/B", "Dm7b5").
    pub name: String,
    /// Roman numeral it was inserted as, if any ("V6", "♭VI").
    #[serde(default)]
    pub numeral: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Beginner,
    Intermediate,
    Advanced,
    AdvancedPlus,
}

impl Level {
    pub const ALL: [Level; 4] = [Level::Beginner, Level::Intermediate, Level::Advanced, Level::AdvancedPlus];

    pub fn name(self) -> &'static str {
        match self {
            Level::Beginner => "Beginner",
            Level::Intermediate => "Intermediate",
            Level::Advanced => "Advanced",
            Level::AdvancedPlus => "Advanced+",
        }
    }
}

/// One progression from the library, written in C or C minor.
#[derive(Clone, Copy, Debug)]
pub struct Progression {
    pub number: u32,
    pub numerals: &'static str,
    pub chords: &'static str,
    pub minor: bool,
    pub level: Level,
    /// Comma separated.
    pub tags: &'static str,
}

impl Progression {
    pub fn has_tag(&self, tag: &str) -> bool {
        self.tags.split(", ").any(|t| t == tag)
    }

    pub fn numerals(&self) -> Vec<&'static str> {
        self.numerals.split(' ').collect()
    }

    /// Chord symbols in the key `fifths` (major tonic, or relative minor for minor progressions).
    pub fn chords_in(&self, fifths: i8) -> Vec<String> {
        let to = tonic(fifths, self.minor);
        // written in C or C minor: move C to the tonic
        let from = Pitch { letter: 0, alter: 0 };
        self.chords.split(' ').map(|s| transpose_symbol(s, from, to)).collect()
    }
}

use Level::{Advanced as Adv, AdvancedPlus as AdvP, Beginner as Beg, Intermediate as Int};

const fn p(number: u32, numerals: &'static str, chords: &'static str, minor: bool, level: Level, tags: &'static str) -> Progression {
    Progression { number, numerals, chords, minor, level, tags }
}

/// All 81 progressions from the post, in its order.
pub const PROGRESSIONS: &[Progression] = &[
    p(1, "I IV V I", "C F G C", false, Beg, "diatonic triads"),
    p(2, "I V vi IV", "C G Am F", false, Beg, "diatonic triads"),
    p(3, "I vi V I", "C Am G C", false, Beg, "diatonic triads"),
    p(4, "I ii V I", "C Dm G C", false, Beg, "diatonic triads"),
    p(5, "I IV ii V", "C F Dm G", false, Beg, "diatonic triads"),
    p(6, "I vi ii V", "C Am Dm G", false, Beg, "diatonic triads"),
    p(7, "I ii V vi", "C Dm G Am", false, Beg, "diatonic triads"),
    p(8, "I IV vi V", "C F Am G", false, Beg, "diatonic triads"),
    p(9, "I ii IV V", "C Dm F G", false, Beg, "diatonic triads"),
    p(10, "I iii ii V", "C Em Dm G", false, Beg, "diatonic triads"),
    p(11, "I iii IV V", "C Em F G", false, Beg, "diatonic triads"),
    p(12, "I iii vi V", "C Em Am G", false, Beg, "diatonic triads"),
    p(13, "I vi iii V", "C Am Em G", false, Beg, "diatonic triads"),
    p(14, "I ii7 V I", "C Dm7 G C", false, Beg, "7th chords"),
    p(15, "I vi iii IV V I", "C Am Em F G C", false, Beg, "long"),
    p(16, "I vi ii IV V I", "C Am Dm F G C", false, Beg, "long"),
    p(17, "I iii vi ii V I", "C Em Am Dm G C", false, Beg, "long"),
    p(18, "I IV iii IV V I", "C F Em F G C", false, Beg, "long"),
    p(19, "i iv V i", "Cm Fm G Cm", true, Beg, "minor key"),
    p(20, "i ♭VI V i", "Cm Ab G Cm", true, Beg, "minor key"),
    p(21, "i ♭VI ♭III V i", "Cm Ab Eb G Cm", true, Beg, "minor key"),
    p(22, "I I6 IV V I", "C C/E F G C", false, Int, "inversions"),
    p(23, "I V6 vi V I", "C G/B Am G C", false, Int, "inversions"),
    p(24, "I V/V V I", "C D G C", false, Int, "secondary dominant"),
    p(25, "I vi V/V V I", "C Am D G C", false, Int, "secondary dominant"),
    p(26, "I V/ii ii V I", "C A Dm G C", false, Int, "secondary dominant"),
    p(27, "I V/vi vi V I", "C E Am G C", false, Int, "secondary dominant"),
    p(28, "I IV iv I", "C F Fm C", false, Int, "borrowed"),
    p(29, "I iv V I", "C Fm G C", false, Int, "borrowed"),
    p(30, "I IV v I", "C F Gm C", false, Int, "borrowed"),
    p(31, "i ♭VI ♭III ♭VII V i", "Cm Ab Eb Bb G Cm", true, Int, "minor key, long"),
    p(32, "i ♭VII ♭III ♭VI V i", "Cm Bb Eb Ab G Cm", true, Int, "minor key, long"),
    p(33, "i ♭VImaj7 ♭III V i", "Cm Abmaj7 Eb G Cm", true, Int, "minor key, 7th chords"),
    p(34, "I vi vii°7 V", "C Am Bdim7 G", false, Int, "7th chords, diminished"),
    p(35, "I ii vii°7 V", "C Dm Bdim7 G", false, Int, "7th chords, diminished"),
    p(36, "I V6 vi IV V I", "C G/B Am F G C", false, Int, "long, inversions"),
    p(37, "I IV6 iii ii6 V I", "C F/A Em Dm/F G C", false, Int, "long, inversions"),
    p(38, "I IV6 V I6 IV V I", "C F/A G C/E F G C", false, Int, "long, inversions"),
    p(39, "I V6 vi IV V V6 I", "C G/B Am F G G/B C", false, Int, "long, inversions"),
    p(40, "I V64 I6 IV V V6 I", "C G/D C/E F G G/B C", false, Int, "long, inversions"),
    p(41, "I V6 vi ii6 V IV6 V6 I", "C G/B Am Dm/F G F/A G/B C", false, Int, "long, inversions"),
    p(42, "I V6 vi I64 V I", "C G/B Am C/G G C", false, Int, "long, inversions"),
    p(43, "I vi V/iii iii IV V I", "C Am B Em F G C", false, Int, "long, secondary dominant"),
    p(44, "i ♭VI iv iiø7 V i", "Cm Ab Fm Dm7b5 G Cm", true, Int, "minor key, long, 7th chords"),
    p(45, "i IV i V i", "Cm F Cm G Cm", true, Int, "minor key, borrowed"),
    p(46, "i iv7 ♭VIIsus4 ♭VII i", "Cm Fm7 Bbsus4 Bb Cm", true, Int, "minor key, 7th chords, suspension"),
    p(47, "I/2 IV/2 V64 I/2", "C/D F/D G/D C/D", false, Int, "inversions, pedal tone"),
    p(48, "I/6 IV6 V/6 I/6", "C/A F/A G/A C/A", false, Int, "inversions, pedal tone"),
    p(49, "I I6 IV v I", "C C/E F Gm C", false, Int, "inversions, borrowed"),
    p(50, "I I6 iv V I", "C C/E Fm G C", false, Int, "inversions, borrowed"),
    p(51, "i ♭VImaj7 iv v7", "Cm Abmaj7 Fm Gm7", true, Int, "minor key, 7th chords, borrowed"),
    p(52, "i V6 ♭III64 ♭VI V i", "Cm G/B Eb/Bb Ab G Cm", true, Int, "minor key, long, inversions"),
    p(53, "I ♯i°7 ii V", "C C#dim7 Dm G", false, Adv, "7th chords, borrowed, diminished"),
    p(54, "I IV ♯iv°7 V", "C F F#dim7 G", false, Adv, "7th chords, borrowed, diminished"),
    p(55, "I iii°7 IV V", "C Edim7 F G", false, Adv, "7th chords, borrowed, diminished"),
    p(56, "I i°7 ii°7 V", "C Cdim7 Ddim7 G", false, Adv, "7th chords, borrowed, diminished"),
    p(57, "I ii42 V/1 I", "C Dm7/C G/C C", false, Adv, "7th chords, inversions, pedal tone"),
    p(58, "I V6 vi IV iv I", "C G/B Am F Fm C", false, Adv, "long, inversions, borrowed"),
    p(59, "i ii°6 V i", "Cm Ddim/F G Cm", true, Adv, "minor key, inversions, diminished"),
    p(60, "i V/♭VII ♭VII Vsus4 V i", "Cm F Bb Gsus4 G Cm", true, Adv, "minor key, long, suspension, secondary dominant"),
    p(61, "i ♭VII ♭III ii°6 V i", "Cm Bb Eb Ddim/F G Cm", true, Adv, "minor key, long, inversions, diminished"),
    p(62, "i V65/iv iv V i", "Cm C7/E Fm G Cm", true, Adv, "minor key, 7th chords, inversions, secondary dominant"),
    p(63, "i ♯i°7 ii° V i", "Cm C#dim7 Ddim G Cm", true, Adv, "minor key, 7th chords, borrowed, diminished"),
    p(64, "i ♯i°7 ii°7 V i", "Cm C#dim7 Ddim7 G Cm", true, Adv, "minor key, 7th chords, borrowed, diminished"),
    p(65, "i ♭VII ♭III iii°7 iv V i", "Cm Bb Eb Edim7 Fm G Cm", true, Adv, "minor key, long, 7th chords, borrowed, diminished"),
    p(66, "i ♯i°7 iv ♯iv° Vsus4 V i", "Cm C#dim7 Fm F#dim Gsus4 G Cm", true, Adv, "minor key, long, 7th chords, suspension, borrowed, diminished"),
    p(67, "I ♭IIImaj7 ♭VImaj7 ♭IImaj7 I", "C Ebmaj7 Abmaj7 Dbmaj7 C", false, AdvP, "7th chords, borrowed, chromatic mediant"),
    p(68, "i ♭VI7 V i", "Cm Ab7 G Cm", true, AdvP, "minor key, 7th chords, augmented sixth"),
    p(69, "I ♭VI7 V I", "C Ab7 G C", false, AdvP, "7th chords, borrowed, augmented sixth"),
    p(70, "I ii7 ♭II7 I", "C Dm7 Db7 C", false, AdvP, "7th chords, borrowed, tritone substitution"),
    p(71, "I iv7 ♭VII7 I", "C Fm7 Bb7 C", false, AdvP, "7th chords, borrowed, backdoor dominant"),
    p(72, "I V/V/V V/V V I", "C A D G C", false, AdvP, "secondary dominant, modulating, chained dominants"),
    p(73, "I ♭II6 V I", "C Db/F G C", false, AdvP, "inversions, borrowed, neapolitan"),
    p(74, "I V/V/ii V/ii ii V I", "C E A Dm G C", false, AdvP, "long, secondary dominant, modulating, chained dominants"),
    p(75, "i ♭II6 V i", "Cm Db/F G Cm", true, AdvP, "minor key, inversions, borrowed, neapolitan"),
    p(76, "i iv7 V7/♭III ♭IIImaj7 iiø7 V7 i", "Cm Fm7 Bb7 Ebmaj7 Dm7b5 G7 Cm", true, AdvP, "minor key, long, 7th chords, secondary dominant, applied ii-V"),
    p(77, "I V7/V/V/V V7/V/V V7/V V7 I", "C E7 A7 D7 G7 C", false, AdvP, "long, 7th chords, secondary dominant, chained dominants"),
    p(78, "I V7/♭VI ♭VI V7/III III V7 I", "C Eb7 Ab B7 E G7 C", false, AdvP, "long, 7th chords, borrowed, secondary dominant, modulating"),
    p(79, "i iv ♭IImaj7 i7 iv ♭viiadd9 V6 i", "Cm Fm Dbmaj7 Cm7 Fm Bbmadd9 G/B Cm", true, AdvP, "minor key, long, 7th chords, inversions, borrowed, chromatic mediant"),
    p(80, "i V7/♭II ♭II6 V i", "Cm Ab7 Db/F G Cm", true, AdvP, "minor key, 7th chords, inversions, borrowed, secondary dominant, neapolitan"),
    p(81, "I Imaj7 V7/IV IVmaj7 ♯iv°7 I64 V7/ii ii7 V7 I", "C Cmaj7 C7 Fmaj7 F#dim7 C/G A7 Dm7 G7 C", false, AdvP, "long, 7th chords, inversions, borrowed, diminished, secondary dominant, modulating"),
];

/// Every tag, in the order they first appear.
pub fn all_tags() -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for p in PROGRESSIONS {
        for t in p.tags.split(", ") {
            if !out.contains(&t) {
                out.push(t);
            }
        }
    }
    out
}

/// Chords for "Chord here": common chords of the key, as (numeral, symbol in C / C minor).
pub const KEY_CHORDS_MAJOR: &[(&str, &str)] = &[
    ("I", "C"), ("ii", "Dm"), ("iii", "Em"), ("IV", "F"), ("V", "G"), ("vi", "Am"), ("vii°", "Bdim"),
    ("Imaj7", "Cmaj7"), ("ii7", "Dm7"), ("iii7", "Em7"), ("IVmaj7", "Fmaj7"), ("V7", "G7"), ("vi7", "Am7"),
    ("viiø7", "Bm7b5"), ("I6", "C/E"), ("V6", "G/B"), ("I64", "C/G"), ("Vsus4", "Gsus4"),
    ("V/V", "D"), ("V7/V", "D7"), ("V/vi", "E"), ("V/ii", "A"), ("V7/IV", "C7"),
    ("iv", "Fm"), ("♭VI", "Ab"), ("♭VII", "Bb"), ("♭III", "Eb"), ("♭II6", "Db/F"),
];
pub const KEY_CHORDS_MINOR: &[(&str, &str)] = &[
    ("i", "Cm"), ("ii°", "Ddim"), ("♭III", "Eb"), ("iv", "Fm"), ("v", "Gm"), ("V", "G"), ("♭VI", "Ab"),
    ("♭VII", "Bb"), ("vii°7", "Bdim7"), ("i7", "Cm7"), ("iiø7", "Dm7b5"), ("♭IIImaj7", "Ebmaj7"),
    ("iv7", "Fm7"), ("V7", "G7"), ("♭VImaj7", "Abmaj7"), ("Vsus4", "Gsus4"), ("V6", "G/B"), ("♭II6", "Db/F"),
];

// ---- pitch spelling ------------------------------------------------------

const SEMIS: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
const LETTERS: [char; 7] = ['C', 'D', 'E', 'F', 'G', 'A', 'B'];

/// A spelled pitch class: letter (C = 0 .. B = 6) and accidental.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pitch {
    pub letter: i32,
    pub alter: i32,
}

impl Pitch {
    fn pc(self) -> i32 {
        (SEMIS[self.letter as usize] + self.alter).rem_euclid(12)
    }

    /// The pitch `letters` letter names and `semis` semitones above.
    fn up(self, letters: i32, semis: i32) -> Pitch {
        let letter = (self.letter + letters).rem_euclid(7);
        let alter = norm(self.pc() + semis - SEMIS[letter as usize]);
        Pitch { letter, alter }.simplified()
    }

    /// Double sharps and flats become the plain enharmonic note.
    fn simplified(self) -> Pitch {
        if self.alter.abs() <= 1 {
            return self;
        }
        let pc = self.pc();
        let natural = (0..7).find(|&l| SEMIS[l as usize] == pc);
        match natural {
            Some(l) => Pitch { letter: l, alter: 0 },
            None => {
                let l = if self.alter > 0 { self.letter + 1 } else { self.letter - 1 }.rem_euclid(7);
                Pitch { letter: l, alter: norm(pc - SEMIS[l as usize]) }
            }
        }
    }

    pub fn name(self) -> String {
        let acc = match self.alter {
            1 => "#",
            -1 => "b",
            2 => "##",
            -2 => "bb",
            _ => "",
        };
        format!("{}{acc}", LETTERS[self.letter as usize])
    }
}

/// Semitone difference folded into -6..=5.
fn norm(d: i32) -> i32 {
    (d + 6).rem_euclid(12) - 6
}

/// Tonic of the key with `fifths` sharps (or flats): the major tonic, or the relative minor.
pub fn tonic(fifths: i8, minor: bool) -> Pitch {
    let f = fifths as i32;
    let major = Pitch { letter: (f * 4).rem_euclid(7), alter: 0 };
    let major = Pitch { alter: norm((f * 7).rem_euclid(12) - SEMIS[major.letter as usize]), ..major };
    if minor {
        major.up(5, 9)
    } else {
        major
    }
}

// ---- chord symbols -------------------------------------------------------

/// A parsed chord symbol.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chord {
    pub root: Pitch,
    /// Suffix as written after the root ("m7", "dim7", "sus4", "").
    pub quality: String,
    pub bass: Option<Pitch>,
}

fn parse_pitch(s: &str) -> Option<(Pitch, &str)> {
    let mut chars = s.chars();
    let first = chars.next()?;
    let letter = LETTERS.iter().position(|&l| l == first)? as i32;
    let rest = chars.as_str();
    let (alter, rest) = if let Some(r) = rest.strip_prefix('#') {
        (1, r)
    } else if let Some(r) = rest.strip_prefix('b') {
        (-1, r)
    } else {
        (0, rest)
    };
    Some((Pitch { letter, alter }, rest))
}

impl Chord {
    pub fn parse(s: &str) -> Option<Chord> {
        let (main, bass) = match s.split_once('/') {
            Some((m, b)) => (m, Some(parse_pitch(b)?.0)),
            None => (s, None),
        };
        let (root, quality) = parse_pitch(main)?;
        let quality = if quality == "Maj7" { "maj7" } else { quality };
        Some(Chord { root, quality: quality.to_string(), bass })
    }

    pub fn name(&self) -> String {
        let bass = self.bass.map(|b| format!("/{}", b.name())).unwrap_or_default();
        format!("{}{}{bass}", self.root.name(), self.quality)
    }

    /// Chord tones above the root as (letter steps, semitones). The first is the root,
    /// the second the third (or the fourth of a sus chord).
    fn intervals(&self) -> &'static [(i32, i32)] {
        match self.quality.as_str() {
            "m" => &[(0, 0), (2, 3), (4, 7)],
            "dim" => &[(0, 0), (2, 3), (4, 6)],
            "dim7" => &[(0, 0), (2, 3), (4, 6), (6, 9)],
            "7" => &[(0, 0), (2, 4), (4, 7), (6, 10)],
            "maj7" => &[(0, 0), (2, 4), (4, 7), (6, 11)],
            "m7" => &[(0, 0), (2, 3), (4, 7), (6, 10)],
            "m7b5" => &[(0, 0), (2, 3), (4, 6), (6, 10)],
            "sus4" => &[(0, 0), (3, 5), (4, 7)],
            "madd9" => &[(0, 0), (2, 3), (4, 7), (1, 2)],
            _ => &[(0, 0), (2, 4), (4, 7)],
        }
    }

    /// Spelled chord tones: root, third, fifth, then seventh or added note.
    pub fn tones(&self) -> Vec<Pitch> {
        self.intervals().iter().map(|&(l, s)| self.root.up(l, s)).collect()
    }
}

/// Transpose symbol `s` by the interval from `from` to `to`.
pub fn transpose_symbol(s: &str, from: Pitch, to: Pitch) -> String {
    let Some(mut c) = Chord::parse(s) else { return s.to_string() };
    let letters = to.letter - from.letter;
    let semis = to.pc() - from.pc();
    c.root = c.root.up(letters, semis);
    c.bass = c.bass.map(|b| b.up(letters, semis));
    c.name()
}

/// Symbol for display: real sharp and flat signs ("B♭7", "Dm7♭5").
pub fn display_name(s: &str) -> String {
    let mut out = String::new();
    let mut prev = ' ';
    for ch in s.chars() {
        let shown = match ch {
            '#' => '\u{266F}',
            'b' if prev.is_ascii_digit() || ('A'..='G').contains(&prev) => '\u{266D}',
            c => c,
        };
        out.push(shown);
        prev = ch;
    }
    out
}

// ---- voicing -------------------------------------------------------------

/// Which voices an insert writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InsertWhat {
    /// Soprano, alto, tenor and bass.
    All,
    /// Bass voice only, chord roots.
    BassRoots,
    /// Bass voice only, with inversions and pedal tones as written.
    BassLine,
    /// Soprano, alto and tenor; the bass voice is left alone.
    Upper,
    /// Only the chord symbols.
    SymbolsOnly,
}

impl InsertWhat {
    pub const ALL: [InsertWhat; 5] =
        [InsertWhat::All, InsertWhat::BassRoots, InsertWhat::BassLine, InsertWhat::Upper, InsertWhat::SymbolsOnly];

    pub fn name(self) -> &'static str {
        match self {
            InsertWhat::All => "all four voices",
            InsertWhat::BassRoots => "bass: roots only",
            InsertWhat::BassLine => "bass: as written",
            InsertWhat::Upper => "S, A, T (keep bass)",
            InsertWhat::SymbolsOnly => "chord symbols only",
        }
    }

    fn voices(self) -> [bool; 4] {
        match self {
            InsertWhat::All => [true; 4],
            InsertWhat::BassRoots | InsertWhat::BassLine => [false, false, false, true],
            InsertWhat::Upper => [true, true, true, false],
            InsertWhat::SymbolsOnly => [false; 4],
        }
    }
}

/// How long each chord lasts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChordLength {
    TwoBars,
    Bar,
    HalfBar,
    Beat,
}

impl ChordLength {
    pub const ALL: [ChordLength; 4] = [ChordLength::TwoBars, ChordLength::Bar, ChordLength::HalfBar, ChordLength::Beat];

    pub fn name(self) -> &'static str {
        match self {
            ChordLength::TwoBars => "2 bars",
            ChordLength::Bar => "1 bar",
            ChordLength::HalfBar => "half a bar",
            ChordLength::Beat => "1 beat",
        }
    }

    fn ticks_at(self, score: &Score, tick: u32) -> u32 {
        let bar = score.bar_at(tick);
        match self {
            ChordLength::TwoBars => bar.ticks() + score.bar(bar.index + 1).ticks(),
            ChordLength::Bar => bar.ticks(),
            ChordLength::HalfBar => (bar.ticks() / 2).max(1),
            ChordLength::Beat => Dur::from_beat_unit(bar.settings.beat_unit).ticks(),
        }
    }
}

/// Voice ranges as MIDI numbers (soprano, alto, tenor, bass).
const RANGES: [(i32, i32); 4] = [(60, 79), (55, 74), (48, 67), (40, 62)];
/// Where the first chord's voices aim for.
const CENTRES: [i32; 4] = [69, 62, 55, 48];

/// A pitch on the staff: diatonic step (0 = C4) and accidental.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Placed {
    step: i32,
    alter: i32,
    midi: i32,
}

/// Every placement of the pitch classes `tones` inside `range`.
fn placements(tones: &[Pitch], range: (i32, i32)) -> Vec<(Placed, usize)> {
    let mut out = Vec::new();
    for (ti, t) in tones.iter().enumerate() {
        for octave in -3..=3 {
            let step = t.letter + 7 * octave;
            let midi = step_to_midi(step, t.alter as i8);
            if (range.0..=range.1).contains(&midi) {
                out.push((Placed { step, alter: t.alter, midi }, ti));
            }
        }
    }
    out
}

fn closest(cands: &[(Placed, usize)], target: i32) -> Option<(Placed, usize)> {
    cands.iter().copied().min_by_key(|(p, _)| (p.midi - target).abs())
}

/// Voice one chord in four parts, moving as little as possible from `prev`.
/// Returns pitches for soprano, alto, tenor, bass.
fn voice_chord(chord: &Chord, prev: Option<[i32; 4]>, roots_in_bass: bool) -> [Placed; 4] {
    let tones = chord.tones();
    let bass_pitch = if roots_in_bass { chord.root } else { chord.bass.unwrap_or(chord.root) };
    let bass_target = prev.map(|p| p[3]).unwrap_or(CENTRES[3]);
    let bass_cands = placements(&[bass_pitch], RANGES[3]);
    let bass = closest(&bass_cands, bass_target).map(|b| b.0).unwrap_or(Placed { step: -7, alter: 0, midi: 48 });

    let has_seventh = tones.len() > 3;
    let cands: Vec<Vec<(Placed, usize)>> = (0..3).map(|v| placements(&tones, RANGES[v])).collect();
    let target = prev.unwrap_or(CENTRES);
    let bass_ti = tones.iter().position(|t| t.pc() == bass.midi.rem_euclid(12));
    let mut best: Option<(i32, [Placed; 4])> = None;
    for &(t, ti_t) in &cands[2] {
        if t.midi < bass.midi {
            continue;
        }
        for &(a, ti_a) in &cands[1] {
            if a.midi < t.midi || a.midi - t.midi > 12 {
                continue;
            }
            for &(s, ti_s) in &cands[0] {
                if s.midi < a.midi || s.midi - a.midi > 12 {
                    continue;
                }
                let used = [ti_s, ti_a, ti_t];
                let has = |i: usize| used.contains(&i) || bass_ti == Some(i);
                // root and third always; the seventh (or added note) when the chord has one
                let mut cost = 0;
                if !has(0) || !has(1) {
                    cost += 1000;
                }
                if has_seventh && !has(3) {
                    cost += 300;
                }
                if !has(2) {
                    cost += 3;
                }
                // a doubled third (or seventh) sounds heavy
                let count = |i: usize| used.iter().filter(|&&u| u == i).count() + usize::from(bass_ti == Some(i));
                if count(1) > 1 {
                    cost += 6;
                }
                if count(3) > 1 {
                    cost += 20;
                }
                let new = [s.midi, a.midi, t.midi, bass.midi];
                cost += (0..3).map(|v| (new[v] - target[v]).abs()).sum::<i32>();
                if let Some(p) = prev {
                    cost += 8 * parallels(&p, &new);
                }
                if s.midi - t.midi > 19 {
                    cost += 2;
                }
                if best.as_ref().is_none_or(|(c, _)| cost < *c) {
                    best = Some((cost, [s, a, t, bass]));
                }
            }
        }
    }
    best.map(|b| b.1).unwrap_or([bass; 4])
}

/// Number of voice pairs moving in parallel fifths or octaves.
fn parallels(prev: &[i32; 4], new: &[i32; 4]) -> i32 {
    let mut n = 0;
    for i in 0..4 {
        for j in i + 1..4 {
            let (a0, a1) = (prev[i] - prev[j], new[i] - new[j]);
            let perfect = |d: i32| d.rem_euclid(12) == 0 || d.rem_euclid(12) == 7;
            if perfect(a0) && perfect(a1) && a0.rem_euclid(12) == a1.rem_euclid(12) && prev[i] != new[i] {
                n += 1;
            }
        }
    }
    n
}

// ---- writing into the score ----------------------------------------------

/// Note values (with dots) that add up to `ticks`, longest first.
pub fn split_ticks(mut ticks: u32) -> Vec<(Dur, bool)> {
    const VALUES: [(Dur, bool); 9] = [
        (Dur::Whole, true),
        (Dur::Whole, false),
        (Dur::Half, true),
        (Dur::Half, false),
        (Dur::Quarter, true),
        (Dur::Quarter, false),
        (Dur::Eighth, true),
        (Dur::Eighth, false),
        (Dur::Sixteenth, false),
    ];
    let mut out = Vec::new();
    while ticks > 0 {
        let &(d, dot) = VALUES
            .iter()
            .find(|(d, dot)| {
                let t = d.ticks() + if *dot { d.ticks() / 2 } else { 0 };
                t <= ticks
            })
            .unwrap();
        ticks -= d.ticks() + if dot { d.ticks() / 2 } else { 0 };
        out.push((d, dot));
    }
    out
}

/// Notes (or rests when `step` is None) filling `ticks`.
fn notes_for(step: Option<i32>, alter: Option<i8>, ticks: u32) -> Vec<Note> {
    split_ticks(ticks).into_iter().map(|(dur, dotted)| Note { step, alter, dur, dotted, string: None }).collect()
}

/// Replace what voice `v` has between `start` and `end` with `new`. Notes cut at either
/// edge keep their pitch for the part outside; a voice ending before `start` is padded
/// with rests.
pub fn replace_range(voice: &mut Voice, start: u32, end: u32, new: Vec<Note>) {
    let mut out = Vec::new();
    let mut t = 0;
    let mut after = Vec::new();
    for n in &voice.notes {
        let (s, e) = (t, t + n.ticks());
        if e <= start {
            out.push(*n);
        } else if s >= end {
            after.push(*n);
        } else {
            if s < start {
                out.extend(notes_for(n.step, n.alter, start - s));
            }
            if e > end {
                after.extend(notes_for(n.step, n.alter, e - end));
            }
        }
        t = e;
    }
    if t < start {
        out.extend(notes_for(None, None, start - t));
    }
    out.extend(new);
    out.extend(after);
    voice.notes = out;
}

/// What an insert did, for the message line.
pub struct Inserted {
    pub start: u32,
    pub end: u32,
    pub chords: Vec<String>,
}

/// Write progression `prog` from `start`: chord symbols, and notes for the voices `what`
/// selects. Each chord lasts `length`.
pub fn insert_progression(score: &mut Score, prog: &Progression, start: u32, length: ChordLength, what: InsertWhat) -> Inserted {
    let key = score.bar_at(start).settings.key_fifths;
    let names = prog.chords_in(key);
    let numerals = prog.numerals();
    let mut spans = Vec::new();
    let mut t = start;
    for _ in &names {
        let len = length.ticks_at(score, t);
        spans.push((t, len));
        t += len;
    }
    let end = t;

    // chord symbols
    score.chords.retain(|c| c.tick < start || c.tick >= end);
    for (i, name) in names.iter().enumerate() {
        score.chords.push(ChordMark { tick: spans[i].0, name: name.clone(), numeral: numerals.get(i).unwrap_or(&"").to_string() });
    }
    score.chords.sort_by_key(|c| c.tick);

    // notes
    let write = what.voices();
    if write.iter().any(|&w| w) {
        let mut new: [Vec<Note>; 4] = Default::default();
        let mut prev: Option<[i32; 4]> = None;
        for (i, name) in names.iter().enumerate() {
            let Some(chord) = Chord::parse(name) else { continue };
            let (tick, len) = spans[i];
            let placed = voice_chord(&chord, prev, what == InsertWhat::BassRoots);
            let key = score.bar_at(tick).settings.key_fifths;
            for v in 0..4 {
                let p = placed[v];
                let alter = if p.alter as i8 == key_alter(p.step, key) { None } else { Some(p.alter as i8) };
                new[v].extend(notes_for(Some(p.step), alter, len));
            }
            prev = Some(placed.map(|p| p.midi));
        }
        for (v, notes) in new.into_iter().enumerate() {
            if write[v] {
                replace_range(&mut score.voices[v], start, end, notes);
            }
        }
    }
    Inserted { start, end, chords: names }
}

/// Set (or with `None` remove) the chord symbol at `tick`.
pub fn set_chord_at(score: &mut Score, tick: u32, mark: Option<(String, String)>) {
    score.chords.retain(|c| c.tick != tick);
    if let Some((name, numeral)) = mark {
        score.chords.push(ChordMark { tick, name, numeral });
        score.chords.sort_by_key(|c| c.tick);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn library_is_complete_and_parses() {
        assert_eq!(PROGRESSIONS.len(), 81);
        for (i, p) in PROGRESSIONS.iter().enumerate() {
            assert_eq!(p.number as usize, i + 1);
            let chords: Vec<&str> = p.chords.split(' ').collect();
            assert_eq!(chords.len(), p.numerals().len(), "progression {}", p.number);
            for c in chords {
                let parsed = Chord::parse(c).unwrap_or_else(|| panic!("{c}"));
                assert!(parsed.tones().len() >= 3, "{c}");
            }
        }
        assert_eq!(PROGRESSIONS.iter().filter(|p| p.minor).count(), 24);
    }

    #[test]
    fn keys_and_transposition() {
        assert_eq!(tonic(0, false).name(), "C");
        assert_eq!(tonic(0, true).name(), "A");
        assert_eq!(tonic(-2, false).name(), "Bb");
        assert_eq!(tonic(-2, true).name(), "G");
        assert_eq!(tonic(3, true).name(), "F#");
        let p = &PROGRESSIONS[1]; // I V vi IV
        assert_eq!(p.chords_in(1), ["G", "D", "Em", "C"]);
        assert_eq!(p.chords_in(-3), ["Eb", "Bb", "Cm", "Ab"]);
        let m = &PROGRESSIONS[20]; // i ♭VI ♭III V i
        assert_eq!(m.chords_in(0), ["Am", "F", "C", "E", "Am"]);
        assert_eq!(m.chords_in(-2), ["Gm", "Eb", "Bb", "D", "Gm"]);
        assert_eq!(PROGRESSIONS[22].chords_in(2), ["D", "A/C#", "Bm", "A", "D"]);
        assert_eq!(display_name("Bbm7b5/Ab"), "B\u{266D}m7\u{266D}5/A\u{266D}");
        assert_eq!(display_name("F#dim7"), "F\u{266F}dim7");
    }

    #[test]
    fn chord_tones_are_spelled() {
        let names = |s: &str| Chord::parse(s).unwrap().tones().iter().map(|p| p.name()).collect::<Vec<_>>();
        assert_eq!(names("Dm7b5"), ["D", "F", "Ab", "C"]);
        assert_eq!(names("Bdim7"), ["B", "D", "F", "Ab"]);
        assert_eq!(names("E7"), ["E", "G#", "B", "D"]);
        assert_eq!(names("Bbsus4"), ["Bb", "Eb", "F"]);
    }

    #[test]
    fn insert_writes_chords_and_voices() {
        let mut score = Score::empty();
        let r = insert_progression(&mut score, &PROGRESSIONS[0], 0, ChordLength::Bar, InsertWhat::All);
        assert_eq!((r.start, r.end), (0, 64));
        assert_eq!(score.chords.len(), 4);
        for (v, voice) in score.voices.iter().enumerate() {
            assert_eq!(voice.total(), 64, "voice {v}");
        }
        // each chord: bass has the root, voices stay in order
        for bar in 0..4 {
            let midi: Vec<i32> = (0..4)
                .map(|v| {
                    let n = &score.voices[v].notes[bar];
                    score.midi_at(n, bar as u32 * 16).unwrap() as i32
                })
                .collect();
            assert!(midi[0] >= midi[1] && midi[1] >= midi[2] && midi[2] >= midi[3], "{midi:?}");
        }
        let roots: [i32; 4] = [48, 53, 55, 48];
        for (bar, r) in roots.iter().enumerate() {
            let m = score.midi_at(&score.voices[3].notes[bar], 0).unwrap() as i32;
            assert_eq!(m.rem_euclid(12), r.rem_euclid(12));
        }
    }

    #[test]
    fn bass_only_keeps_other_voices_and_cuts_cleanly() {
        let mut score = Score::demo();
        let before = score.voices[0].clone();
        insert_progression(&mut score, &PROGRESSIONS[22], 16, ChordLength::HalfBar, InsertWhat::BassLine);
        assert_eq!(score.voices[0], before);
        // G/B: B in the bass on the second chord
        let n = score.voices[3].notes[score.voices[3].index_at(24)];
        assert_eq!(score.midi_at(&n, 24).unwrap() % 12, 11);
        assert_eq!(score.voices[3].onset(score.voices[3].index_at(16)), 16);
    }

    #[test]
    fn replace_keeps_surrounding_notes() {
        let mut v = Voice { notes: vec![Note::new(0, Dur::Whole), Note::new(2, Dur::Whole)] };
        replace_range(&mut v, 4, 20, vec![Note::new(4, Dur::Whole)]);
        assert_eq!(v.total(), 32);
        assert_eq!(v.notes[0].step, Some(0));
        assert_eq!(v.onset(1), 4);
        assert_eq!(v.notes.last().unwrap().step, Some(2));
        assert_eq!(split_ticks(20), [(Dur::Whole, false), (Dur::Quarter, false)]);
        assert_eq!(split_ticks(12), [(Dur::Half, true)]);
    }
}
