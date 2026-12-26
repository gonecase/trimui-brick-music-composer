//! Writes the music: a melody over simple chord progressions, in four-bar phrases. The level
//! (1 to 30) decides rhythms, leaps, keys, positions and so on; see `UNLOCKS`.

use satb::model::{key_alter, step_to_midi};
use satb::names::Rng;
use serde::{Deserialize, Serialize};

mod marks;
mod voices;
pub use marks::{Hairpin, Loud, Marks, Section, Touch};

/// Ticks per quarter note: fits sixteenths (3) and triplet eighths (4).
pub const TPQ: u32 = 12;
pub const MAX_LEVEL: u32 = 30;
/// Standard tuning, low E first.
pub const OPEN: [u8; 6] = [40, 45, 50, 55, 59, 64];
/// Highest position offered.
pub const MAX_POSITION: u8 = 12;

/// What is new at a level.
pub const UNLOCKS: &[(u32, &str)] = &[
    (1, "quarter, half and whole notes on three strings"),
    (2, "minor keys and dotted half notes"),
    (3, "3/4 time and F major"),
    (4, "eighth notes and a fourth string"),
    (5, "two sharps or flats"),
    (6, "second position and 2/4 time"),
    (7, "dotted quarter notes"),
    (8, "all six strings, three sharps or flats, longer pieces"),
    (9, "rests, dynamics and notes outside the key"),
    (10, "fifth position and 6/8 time"),
    (11, "ties and off-beat rhythms"),
    (12, "eighth rests on the beat"),
    (13, "key changes and four sharps or flats"),
    (14, "sixteenth notes, third and seventh position"),
    (15, "repeats, with first and second endings"),
    (16, "position shifts within a piece, 16 bars"),
    (17, "dotted eighth notes and shifts within a phrase"),
    (18, "two notes at once and 12/8 time"),
    (19, "triplets and five sharps or flats"),
    (20, "9/8 time and first, fourth and ninth position"),
    (21, "changes to distant keys"),
    (22, "off-beat sixteenths"),
    (23, "a second voice that moves with the melody"),
    (24, "chords, and every position up to the twelfth"),
    (25, "six sharps or flats"),
    (26, "5/4 time"),
];

/// The newest thing a level has.
pub fn unlock(level: u32) -> &'static str {
    UNLOCKS.iter().rev().find(|u| u.0 <= level).unwrap_or(&UNLOCKS[0]).1
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Meter {
    pub beats: u32,
    pub unit: u32,
}

impl Default for Meter {
    fn default() -> Self {
        m(4, 4)
    }
}

impl Meter {
    pub const ALL: [Meter; 7] = [m(4, 4), m(3, 4), m(2, 4), m(6, 8), m(9, 8), m(12, 8), m(5, 4)];

    pub fn ticks(self) -> u32 {
        self.beats * TPQ * 4 / self.unit
    }

    pub fn compound(self) -> bool {
        self.unit == 8
    }

    /// Length of the counted beat: a quarter, or a dotted quarter in 6/8.
    pub fn pulse(self) -> u32 {
        if self.compound() { 18 } else { TPQ }
    }

    pub fn name(self) -> String {
        format!("{}/{}", self.beats, self.unit)
    }
}

const fn m(beats: u32, unit: u32) -> Meter {
    Meter { beats, unit }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pitch {
    /// Diatonic step, 0 = C4 (as it sounds; written an octave higher).
    pub step: i32,
    pub alter: i8,
    pub midi: u8,
    /// 0 = low E.
    pub string: u8,
    pub fret: u8,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub start: u32,
    pub ticks: u32,
    /// Highest first; empty = rest.
    pub pitches: Vec<Pitch>,
    /// Held over from the note before.
    pub tied: bool,
    pub triplet: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bar {
    pub start: u32,
    /// Sharps (positive) or flats in the key signature.
    pub key: i8,
    pub minor: bool,
    /// 0 = open position.
    pub position: u8,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Piece {
    pub meter: Meter,
    pub bars: Vec<Bar>,
    pub notes: Vec<Note>,
    /// Second voice below the melody, if there is one: long notes that fill every bar too.
    pub bass: Vec<Note>,
    /// The first bar holds only an upbeat; its first rest is not printed.
    pub pickup: bool,
    /// Rhythm only: everything is on one line.
    pub rhythm: bool,
    /// Dynamics, articulation, words and repeats.
    pub marks: Marks,
}

impl Piece {
    pub fn total(&self) -> u32 {
        self.bars.len() as u32 * self.meter.ticks()
    }

    pub fn bar_at(&self, tick: u32) -> usize {
        ((tick / self.meter.ticks()) as usize).min(self.bars.len() - 1)
    }

    /// Notes and rests of one bar.
    pub fn in_bar(&self, bar: usize) -> &[Note] {
        self.slice(&self.notes, bar)
    }

    pub fn bass_in_bar(&self, bar: usize) -> &[Note] {
        self.slice(&self.bass, bar)
    }

    fn slice<'a>(&self, notes: &'a [Note], bar: usize) -> &'a [Note] {
        let start = self.bars[bar].start;
        let a = notes.partition_point(|n| n.start < start);
        let b = notes.partition_point(|n| n.start < start + self.meter.ticks());
        &notes[a..b]
    }

    /// Printed number of a bar; an upbeat is bar 0.
    pub fn number(&self, bar: usize) -> usize {
        bar + 1 - self.pickup as usize
    }

    /// Notes of both voices.
    pub fn all(&self) -> impl Iterator<Item = &Note> {
        self.notes.iter().chain(&self.bass)
    }

    /// The bar that needs the most care: many notes, signs, leaps.
    pub fn hardest(&self) -> usize {
        let (signs, _) = self.accidentals();
        let mut best = (0, 0);
        for b in 0..self.bars.len() {
            let first = self.notes.partition_point(|n| n.start < self.bars[b].start);
            let mut score = 0;
            let mut last: Option<i32> = None;
            for (i, n) in self.in_bar(b).iter().enumerate() {
                score += 2 + 3 * signs[first + i].iter().flatten().count() + n.pitches.len().saturating_sub(1);
                if let Some(p) = n.pitches.first() {
                    score += last.map_or(0, |l| ((p.step - l).unsigned_abs() as usize).saturating_sub(2));
                    last = Some(p.step);
                }
            }
            if score > best.0 {
                best = (score, b);
            }
        }
        best.1
    }

    /// The same music in another position, if every note can be played there. An octave higher
    /// or lower counts too.
    pub fn moved(&self, position: u8) -> Option<Piece> {
        if self.rhythm {
            return None;
        }
        [0, 7, -7].into_iter().find_map(|shift| {
            let mut p = self.clone();
            p.bars.iter_mut().for_each(|b| b.position = position);
            for i in 0..p.notes.len() + p.bass.len() {
                let bass = i >= p.notes.len();
                let n = if bass { &mut p.bass[i - self.notes.len()] } else { &mut p.notes[i] };
                // the two voices keep to their own strings
                let strings = if bass { (0, 2) } else if self.bass.is_empty() { (0, 5) } else { (3, 5) };
                let mut below = 6;
                for x in &mut n.pitches {
                    x.step += shift;
                    let midi = x.midi as i32 + shift / 7 * 12;
                    let (string, fret) = place(midi, position, strings, below)?;
                    below = string;
                    (x.midi, x.string, x.fret) = (midi as u8, string, fret);
                }
            }
            // a slur stays on one string
            let mut slurs = std::mem::take(&mut p.marks.slurs);
            slurs.retain(|s| p.slurs_well(s.0, s.1));
            p.marks.slurs = slurs;
            Some(p)
        })
    }

    pub fn modulates(&self) -> bool {
        self.bars.windows(2).any(|w| (w[0].key, w[0].minor) != (w[1].key, w[1].minor))
    }

    /// Accidentals to print for each note's pitches, for melody and bass: only where the bar
    /// does not already say so.
    pub fn accidentals(&self) -> (Signs, Signs) {
        let mut out = (Vec::with_capacity(self.notes.len()), Vec::with_capacity(self.bass.len()));
        for b in 0..self.bars.len() {
            let mut now: Vec<(i32, i8)> = Vec::new();
            let mut order: Vec<(&Note, bool)> = self.in_bar(b).iter().map(|n| (n, false)).collect();
            order.extend(self.bass_in_bar(b).iter().map(|n| (n, true)));
            order.sort_by_key(|x| x.0.start);
            for (n, bass) in order {
                let mut signs = Vec::new();
                for p in &n.pitches {
                    let known = now.iter().rev().find(|x| x.0 == p.step).map(|x| x.1);
                    let before = known.unwrap_or_else(|| key_alter(p.step, self.bars[b].key));
                    if n.tied || before == p.alter {
                        signs.push(None);
                    } else {
                        signs.push(Some(p.alter));
                        now.push((p.step, p.alter));
                    }
                }
                if bass { out.1.push(signs) } else { out.0.push(signs) }
            }
        }
        out
    }
}

/// Printed accidentals of each note, one for each of its pitches.
pub type Signs = Vec<Vec<Option<i8>>>;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Choice {
    /// The level decides.
    #[default]
    Auto,
    Off,
    On,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Strings {
    #[default]
    Auto,
    All,
    /// The three thin strings.
    High,
    /// The three thick strings.
    Low,
}

/// What to write. `None` leaves the choice to the level.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Request {
    /// Locked position (0 = open).
    pub position: Option<u8>,
    /// Second position to move to and back from, with a locked one.
    pub second: Option<u8>,
    pub strings: Strings,
    pub bars: Option<u32>,
    pub key: Option<i8>,
    pub minor: Option<bool>,
    pub modulate: Choice,
    pub meter: Option<Meter>,
    pub accidentals: Choice,
    pub doubles: Choice,
    /// Dynamics, articulation and words.
    pub marks: Choice,
    pub repeats: Choice,
    pub style: Option<Style>,
}

/// Name of a position: "open" or a Roman numeral.
pub fn position_name(p: u8) -> &'static str {
    ["open", "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "XI", "XII"][p.min(MAX_POSITION) as usize]
}

/// Step class (0 = C) of the tonic.
fn tonic(key: i8, minor: bool) -> i32 {
    (key as i32 * 4 + if minor { 5 } else { 0 }).rem_euclid(7)
}

/// "B♭ major".
pub fn key_title(key: i8, minor: bool) -> String {
    let t = tonic(key, minor);
    let sign = ["\u{266D}", "", "\u{266F}"][(key_alter(t, key) + 1) as usize];
    format!("{}{sign} {}", ["C", "D", "E", "F", "G", "A", "B"][t as usize], if minor { "minor" } else { "major" })
}

/// Suggested beats per minute.
pub fn tempo_for(level: u32, meter: Meter) -> u32 {
    let t = 56.0 + 1.6 * level as f32;
    (if meter.compound() { t * 0.7 } else { t }).round() as u32
}

struct Cell {
    level: u32,
    /// Grade of the course that brings it.
    grade: u32,
    weight: f32,
    /// Ticks; negative = rest.
    parts: &'static [i32],
}

const fn cell(level: u32, grade: u32, weight: f32, parts: &'static [i32]) -> Cell {
    Cell { level, grade, weight, parts }
}

const SIMPLE: &[Cell] = &[
    cell(1, 1, 5.0, &[12]),
    cell(1, 1, 3.0, &[24]),
    cell(2, 2, 0.8, &[36]),
    cell(4, 3, 3.0, &[6, 6]),
    cell(7, 3, 3.0, &[18, 6]),
    cell(9, 2, 0.8, &[-12]),
    cell(9, 4, 0.8, &[6, -6]),
    cell(11, 4, 2.0, &[6, 12, 6]),
    cell(12, 4, 1.0, &[-6, 6]),
    cell(14, 6, 2.0, &[3, 3, 3, 3]),
    cell(14, 6, 1.5, &[6, 3, 3]),
    cell(15, 6, 1.5, &[3, 3, 6]),
    cell(17, 4, 2.0, &[9, 3]),
    cell(19, 6, 2.0, &[4, 4, 4]),
    cell(22, 7, 1.2, &[3, 6, 3]),
    cell(23, 7, 0.6, &[3, 9]),
    cell(25, 7, 0.8, &[-3, 3, 3, 3]),
    cell(25, 5, 0.8, &[6, 18]),
];

const COMPOUND: &[Cell] = &[
    cell(1, 3, 3.0, &[18]),
    cell(1, 3, 4.0, &[12, 6]),
    cell(1, 3, 4.0, &[6, 6, 6]),
    cell(1, 2, 1.0, &[36]),
    cell(12, 5, 1.0, &[-6, 6, 6]),
    cell(13, 4, 1.2, &[6, 12]),
    cell(14, 6, 2.0, &[6, 6, 3, 3]),
    cell(14, 6, 2.0, &[6, 3, 3, 6]),
    cell(17, 4, 2.0, &[9, 3, 6]),
    cell(22, 7, 1.2, &[3, 3, 3, 3, 6]),
];

/// Chords of a phrase, as scale degrees (0 = I). Open phrases end on V, closed ones on I.
const OPENING: &[[i32; 4]] = &[[0, 3, 0, 4], [0, 5, 3, 4], [0, 5, 1, 4], [0, 0, 3, 4], [0, 3, 1, 4], [0, 4, 0, 4]];
const CLOSING: &[[i32; 4]] = &[[0, 3, 4, 0], [3, 0, 4, 0], [5, 1, 4, 0], [0, 1, 4, 0], [5, 3, 4, 0]];
/// More of them, from level 6: some leave the tonic at once, or stop on VI.
const MORE_OPENING: &[[i32; 4]] =
    &[[0, 2, 3, 4], [0, 4, 5, 4], [5, 3, 1, 4], [0, 3, 4, 5], [0, 5, 0, 4], [3, 0, 1, 4], [0, 4, 3, 4], [0, 2, 5, 4], [5, 2, 3, 4]];
const MORE_CLOSING: &[[i32; 4]] =
    &[[1, 4, 4, 0], [3, 1, 4, 0], [0, 5, 4, 0], [2, 5, 4, 0], [0, 4, 3, 0], [5, 4, 3, 0], [3, 3, 4, 0], [4, 5, 4, 0]];

struct Phrase {
    key: i8,
    minor: bool,
    /// Of each bar.
    positions: Vec<u8>,
    /// Of each bar, for its first and second half. Four bars, or five with a second ending.
    chords: Vec<[i32; 2]>,
    closed: bool,
    /// The last two bars are a first and a second ending.
    endings: bool,
    /// An earlier phrase that comes back here.
    like: Option<usize>,
}

impl Phrase {
    fn chord(&self, bar: usize, tick: u32, meter: Meter) -> i32 {
        self.chords[bar][(tick >= half(meter)) as usize]
    }

    /// Does a bar end on the tonic?
    fn closes(&self, bar: usize) -> bool {
        if self.endings { bar == 4 } else { bar == 3 && self.closed }
    }
}

/// Where the second chord of a bar begins: the second strong beat.
fn half(meter: Meter) -> u32 {
    (meter.ticks() / meter.pulse()).div_ceil(2) * meter.pulse()
}

/// String and fret for a pitch in a position (four frets, plus a stretch to a fifth), on a
/// string below `below`.
fn place(midi: i32, pos: u8, strings: (u8, u8), below: u8) -> Option<(u8, u8)> {
    let pos = pos as i32;
    [pos..=pos + 3, pos + 4..=pos + 4].iter().find_map(|frets| {
        let on = |s: &u8| frets.contains(&(midi - OPEN[*s as usize] as i32));
        (strings.0..=strings.1).rev().filter(|&s| s < below).find(on).map(|s| (s, (midi - OPEN[s as usize] as i32) as u8))
    })
}

fn weighted<T: Copy>(rng: &mut Rng, list: &[(T, f32)]) -> Option<T> {
    let sum: f32 = list.iter().map(|x| x.1).sum();
    let mut at = rng.below(1_000_000) as f32 / 1e6 * sum;
    for &(x, w) in list {
        at -= w;
        if at < 0.0 {
            return Some(x);
        }
    }
    list.last().map(|x| x.0)
}

fn pick<T: Copy>(rng: &mut Rng, list: &[T]) -> T {
    list[rng.below(list.len() as u64) as usize]
}

fn chance(rng: &mut Rng, p: f32) -> bool {
    (rng.below(10_000) as f32) < p * 10_000.0
}

/// Sharps or flats a level goes up to.
fn max_key(level: u32) -> i8 {
    [(25, 6), (19, 5), (13, 4), (8, 3), (5, 2)].iter().find(|x| level >= x.0).map_or(1, |x| x.1)
}

fn auto_positions(level: u32) -> Vec<u8> {
    match level {
        0..=5 => vec![0],
        6..=9 => vec![0, 2],
        10..=13 => vec![0, 2, 5],
        14..=19 => vec![0, 2, 3, 5, 7],
        20..=23 => vec![0, 1, 2, 3, 4, 5, 7, 9],
        _ => (0..=MAX_POSITION).collect(),
    }
}

/// How strongly the melody may use an interval, in steps.
fn interval_weight(steps: i32, level: u32) -> f32 {
    let l = level as f32;
    match steps.abs() {
        0 => 0.35,
        1 => 4.0,
        2 => 2.0,
        3 if level >= 4 => 0.3 + l * 0.03,
        4 if level >= 6 => 0.2 + l * 0.03,
        5 if level >= 10 => l * 0.025,
        6 if level >= 20 => l * 0.01,
        7 if level >= 12 => l * 0.015,
        _ => 0.0,
    }
}

/// Two or more notes at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Texture {
    Single,
    /// Thirds and sixths.
    Doubles,
    /// A held bass under the melody.
    Bass,
    /// Chords on the first beats.
    Chords,
}

/// The kind of music.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Style {
    #[default]
    Plain,
    /// One arpeggio pattern over changing chords.
    Study,
    Minuet,
    Waltz,
    March,
    /// Slow chords.
    Chorale,
    Lyrical,
    /// Syncopation, seventh chords and notes that slide into the next one.
    Jazz,
}

impl Style {
    pub const ALL: [Style; 8] =
        [Style::Plain, Style::Study, Style::Minuet, Style::Waltz, Style::March, Style::Chorale, Style::Lyrical, Style::Jazz];

    pub fn name(self) -> &'static str {
        ["melody", "study", "minuet", "waltz", "march", "chorale", "song", "jazz"][self as usize]
    }
}

/// What music may have besides the notes; nothing by default.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Extras {
    /// Dynamics and articulation: 0 none, 1 a few, up to 3.
    pub marks: u32,
    /// Slows down at the end, sometimes.
    pub rit: bool,
    /// How often there are repeats (0 to 1), and what kinds.
    pub repeats: f32,
    pub endings: bool,
    pub da_capo: bool,
    /// How often the position changes within a phrase (0 to 1).
    pub shifts: f32,
    /// The bass moves; more and more, from 1 to 3.
    pub voices: u32,
    /// Phrases come back, as in a song.
    pub forms: bool,
    pub style: Style,
}

/// What a lesson of the course asks for.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub step: Step,
    pub key: i8,
    pub minor: bool,
    /// One, or several to move between.
    pub positions: Vec<u8>,
    /// Lowest and highest string.
    pub strings: (u8, u8),
    pub meter: Meter,
    pub bars: u32,
    /// Grade of the rhythms.
    pub rhythm: u32,
    /// Level (1 to 30) of the leaps.
    pub leaps: u32,
    pub chromatic: bool,
    pub modulate: bool,
    pub pickup: bool,
    pub texture: Texture,
}

/// The five steps of a lesson.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Scale,
    Rhythm,
    Pitches,
    Melody,
    Together,
}

#[derive(Clone, Copy)]
enum Rhythms {
    Level(u32),
    Grade(u32),
}

impl Rhythms {
    /// Levels since a rhythm was new; below 0 it is still to come.
    fn age(self, c: &Cell) -> i32 {
        match self {
            Rhythms::Level(l) => l as i32 - c.level as i32,
            Rhythms::Grade(g) => (g as i32 - c.grade as i32) * 4,
        }
    }

    /// About the same on the scale of levels.
    fn level(self) -> u32 {
        match self {
            Rhythms::Level(l) => l,
            Rhythms::Grade(g) => g * 3,
        }
    }
}

/// How the notes of a bar move. Reading gets fluent by seeing these at a glance.
#[derive(Clone, Copy)]
enum Pattern {
    Free,
    Run(i32),
    Arpeggio(i32),
    /// The shape of an earlier bar, some steps higher or lower.
    Sequence(usize, i32),
    /// Every note twice.
    Pairs,
}

struct Writer<'a> {
    level: u32,
    rhythms: Rhythms,
    /// Positions to move between (course only).
    positions: &'a [u8],
    leading: bool,
    chromatic: bool,
    ties: bool,
    pickup: bool,
    texture: Texture,
    even: bool,
    req: &'a Request,
    strings: (u8, u8),
    extras: Extras,
    rng: &'a mut Rng,
}

impl Writer<'_> {
    fn alter(&self, step: i32, ph: &Phrase, chord: i32) -> i8 {
        let a = key_alter(step, ph.key);
        // the leading note of a minor key
        let leading = ph.minor && (step - tonic(ph.key, true)).rem_euclid(7) == 6 && matches!(chord, 4 | 6);
        if leading && a < 1 && self.leading { a + 1 } else { a }
    }

    fn pitch(&self, step: i32, alter: i8, pos: u8, below: u8) -> Option<Pitch> {
        let midi = step_to_midi(step, alter);
        let (string, fret) = place(midi, pos, self.strings, below)?;
        Some(Pitch { step, alter, midi: midi as u8, string, fret })
    }

    fn phrases(&mut self, count: usize) -> Vec<Phrase> {
        let limit = max_key(self.level);
        let key = self.req.key.unwrap_or_else(|| {
            let low = if self.level < 3 { 0 } else { -limit };
            // the newest key signatures come up more often
            let list: Vec<(i8, f32)> = (low..=limit).map(|k| (k, if k.abs() == limit { 2.0 } else { 1.0 })).collect();
            weighted(self.rng, &list).unwrap_or(0)
        });
        let minor = self.req.minor.unwrap_or_else(|| self.level >= 2 && chance(self.rng, 0.35));

        // home key, a visit elsewhere, and back if there is room
        let modulates = count > 1
            && match self.req.modulate {
                Choice::Auto => self.level >= 13 && chance(self.rng, 0.65),
                c => c == Choice::On,
            };
        let mut away = |from: (i8, bool)| -> (i8, bool) {
            let (k, mi) = from;
            let mut to = vec![(k - 1, mi), (k + 1, mi)];
            if self.level >= 21 {
                to.extend([(k - 2, mi), (k + 2, mi), (k - 3, mi), (k + 3, mi), (if mi { k + 3 } else { k - 3 }, !mi)]);
            }
            let fits = |x: &(i8, bool)| x.0.abs() <= limit.max(k.abs()).clamp(2, 6);
            let near: Vec<_> = to.iter().copied().filter(fits).collect();
            pick(self.rng, if near.is_empty() { &to[..1] } else { &near })
        };
        let home = (key, minor);
        let mut keys = vec![home; count];
        if modulates {
            let first = away(home);
            let start = if count < 3 { 1 } else { count.div_ceil(3) };
            let back = if count < 3 { count } else { count - (count / 4).max(1) };
            for (i, k) in keys.iter_mut().enumerate().take(back).skip(start) {
                *k = if self.level >= 21 && i > start { away(first) } else { first };
            }
        }

        let list = auto_positions(self.level);
        let mut position = self.req.position.unwrap_or_else(|| pick(self.rng, &list));
        let form = self.form(count);
        let mut out: Vec<Phrase> = Vec::new();
        for (i, &(key, minor)) in keys.iter().enumerate() {
            if i > 0 && self.positions.len() > 1 {
                let other: Vec<u8> = self.positions.iter().copied().filter(|&p| p != position).collect();
                position = pick(self.rng, &other);
            }
            match (self.req.position, self.req.second) {
                (Some(a), Some(b)) => position = if i % 2 == 0 { a } else { b },
                (None, _) if self.level >= 16 && i > 0 && chance(self.rng, 0.5) => position = pick(self.rng, &list),
                _ => {}
            }
            let closed = i % 2 == 1 || i + 1 == count || keys[i + 1] != (key, minor);
            let like = Some(form[i]).filter(|&j| j < i && keys[j] == (key, minor));
            let mut chords = match like {
                Some(j) => {
                    if self.req.second.is_none() && chance(self.rng, 0.5) {
                        position = out[j].positions[0];
                    }
                    let mut c = out[j].chords[..3].to_vec();
                    if closed {
                        c[2][1] = 4;
                    }
                    c.push(if closed { [0, 0] } else { [4, 4] });
                    c
                }
                None => {
                    let (few, more) = if closed { (CLOSING, MORE_CLOSING) } else { (OPENING, MORE_OPENING) };
                    let more = if self.level >= 6 && self.extras.forms { more } else { &[] };
                    let k = self.rng.below((few.len() + more.len()) as u64) as usize;
                    few.iter().chain(more).nth(k).unwrap_or(&few[0]).map(|c| [c, c]).to_vec()
                }
            };
            // a preparation in the first half of the bar with the dominant
            if self.level >= 12 && self.extras.forms && closed && chords[2] == [4, 4] && chords[1][1] == 0 && chance(self.rng, 0.5) {
                chords[2][0] = pick(self.rng, &[1, 3]);
            }
            out.push(Phrase { key, minor, positions: vec![position; 4], chords, closed, endings: false, like });
        }
        out
    }

    /// Which earlier phrase each phrase is like; its own number if it is new.
    fn form(&mut self, count: usize) -> Vec<usize> {
        let mut out: Vec<usize> = (0..count).collect();
        if !self.extras.forms || chance(self.rng, 0.3) {
            return out;
        }
        let head: &[usize] = match count {
            0 | 1 => return out,
            2 => &[0, 0],
            3 => pick(self.rng, &[&[0, 1, 0], &[0, 0, 2]]),
            // AABA, ABAC, ABAB, AABB
            _ => pick(self.rng, &[&[0, 0, 2, 0], &[0, 1, 0, 3], &[0, 1, 0, 1], &[0, 0, 2, 2]]),
        };
        out[..head.len()].copy_from_slice(head);
        if count > 5 {
            // the beginning comes back at the end
            out[count - 2] = 0;
        }
        out
    }

    /// Repeat signs: sections with their first and last phrase, and the phrase with the "Fine".
    fn repeats(&mut self, phrases: &mut [Phrase]) -> (Vec<(usize, usize)>, Option<usize>) {
        if !chance(self.rng, self.extras.repeats) {
            return (Vec::new(), None);
        }
        let n = phrases.len();
        let same = |a: usize, b: usize| (phrases[a].key, phrases[a].minor) == (phrases[b].key, phrases[b].minor);
        if n >= 4 && self.extras.da_capo && same(0, 1) && chance(self.rng, 0.35) {
            return (Vec::new(), Some(1));
        }
        let ways: &[&[(usize, usize)]] = match n {
            1 => &[&[(0, 0)]],
            2 => &[&[(0, 1)], &[(0, 0), (1, 1)], &[(0, 0)]],
            3 => &[&[(0, 0)], &[(0, 1)], &[(1, 2)]],
            4 => &[&[(0, 1), (2, 3)], &[(0, 1)], &[(0, 1)], &[(0, 0)]],
            _ => &[&[(0, 1)], &[(0, 1), (2, 3)]],
        };
        // back to the same key only
        let sections: Vec<_> = pick(self.rng, ways).iter().copied().filter(|&(a, b)| (a..b).all(|i| same(i, i + 1))).collect();
        for &(_, b) in &sections {
            let ph = &mut phrases[b];
            if self.extras.endings && self.req.bars.is_none() && chance(self.rng, 0.6) {
                ph.endings = true;
                ph.chords[3] = [4, 4];
                ph.chords.push([0, 0]);
                ph.positions.push(ph.positions[3]);
            }
        }
        (sections, None)
    }

    /// Note lengths that fill `room` ticks from tick `at` of the bar.
    fn fill(&mut self, meter: Meter, mut at: u32, end: u32) -> Vec<(i32, bool)> {
        if self.even {
            return vec![(TPQ as i32, false); ((end - at) / TPQ) as usize];
        }
        let cells = if meter.compound() { COMPOUND } else { SIMPLE };
        let pulse = meter.pulse();
        let mut out = Vec::new();
        while at < end {
            let list: Vec<(usize, f32)> = cells
                .iter()
                .enumerate()
                .filter_map(|(i, c)| {
                    let len: u32 = c.parts.iter().map(|p| p.unsigned_abs()).sum();
                    // two beats at once start on a strong beat, so the bar stays easy to see
                    let strong = meter.beats != 4 || at.is_multiple_of(2 * pulse);
                    let taste = self.taste(c, at);
                    let fits = taste > 0.0 && at + len <= end && (len <= pulse || (strong && (len < 3 * pulse || at == 0)));
                    let resting = c.parts.iter().all(|&p| p < 0);
                    let just_rested = out.last().is_some_and(|x: &(i32, bool)| x.0 < 0);
                    let age = self.rhythms.age(c);
                    if age < 0 || !fits || (resting && just_rested) {
                        return None;
                    }
                    // new rhythms often, long notes less and less
                    let new = c.level > 1 && age < 4;
                    let fresh = if !new { 1.0 } else if c.parts.iter().any(|&p| p < 0) { 1.4 } else { 2.5 };
                    let fade = if c.level <= 2 && c.parts.len() == 1 { (1.0 - self.rhythms.level() as f32 * 0.03).max(0.2) } else { 1.0 };
                    Some((i, c.weight * fresh * fade * taste))
                })
                .collect();
            let Some(i) = weighted(self.rng, &list) else {
                out.push(((end - at) as i32, false)); // cannot happen: one beat always fits
                break;
            };
            let parts = cells[i].parts;
            out.extend(parts.iter().map(|&p| (p, p == 4)));
            at += parts.iter().map(|p| p.unsigned_abs()).sum::<u32>();
        }
        out
    }

    /// How much a style likes a rhythm at tick `at` of a bar.
    fn taste(&self, c: &Cell, at: u32) -> f32 {
        let p = c.parts;
        let rest = p.iter().any(|&x| x < 0);
        let short = p.iter().any(|&x| x.abs() < 6);
        let long = p.len() == 1 && !rest;
        // starts between beats and holds over the next one
        let off = matches!(p, [6, 12, 6] | [-6, 6] | [6, -6] | [6, 18] | [3, 6, 3]);
        match self.extras.style {
            // single beats always stay possible, so a bar can be filled
            Style::Chorale => if long { 1.0 } else if short || rest || off { 0.0 } else { 0.15 },
            Style::Lyrical => if long { 2.0 } else if rest || short || off { 0.3 } else { 1.0 },
            Style::March => match p {
                [9, 3] => 4.0,
                [12] | [18, 6] => 2.0,
                _ if off || p.contains(&4) => 0.2,
                _ => 1.0,
            },
            Style::Minuet => match p {
                [12] | [6, 6] => 2.5,
                _ if off || short => 0.3,
                _ => 1.0,
            },
            Style::Waltz => match p {
                [24] | [36] if at == 0 => 4.0,
                [12] => 2.0,
                _ if off || short => 0.3,
                _ => 1.0,
            },
            Style::Jazz => if off { 4.0 } else { 1.0 },
            Style::Plain | Style::Study => 1.0,
        }
    }

    /// The last bar of a phrase ends with a long note.
    fn ending(&mut self, meter: Meter, last: bool) -> Vec<(i32, bool)> {
        let bar = meter.ticks();
        let long = match bar {
            24 | 36 | 48 if last || (self.rhythms.level() < 4 && !self.even) => bar,
            24 => 12,
            36 if meter.compound() => 18,
            54 | 72 => 36,
            _ => 24,
        };
        let mut out = self.fill(meter, 0, bar - long);
        out.push((long as i32, false));
        out
    }

    fn write(&mut self, meter: Meter, bars: u32) -> Piece {
        let mut phrases = self.phrases((bars / 4) as usize);
        let (sections, fine) = self.repeats(&mut phrases);
        let mut piece = Piece { meter, ..Default::default() };
        // first bar of each phrase
        let mut starts: Vec<usize> = Vec::new();
        for ph in &phrases {
            starts.push(starts.last().map_or(0, |a| a + phrases[starts.len() - 1].chords.len()));
            debug_assert_eq!(ph.chords.len(), ph.positions.len());
        }
        let end = |ph: usize| starts[ph] + phrases[ph].chords.len();
        piece.marks.sections = sections
            .iter()
            .map(|&(a, b)| Section { start: starts[a], end: end(b) - phrases[b].endings as usize, endings: phrases[b].endings })
            .collect();
        piece.marks.fine = fine.map(|f| end(f) - 1);
        if fine.is_some() {
            self.pickup = false; // it would come too late after the "Fine"
        }
        if self.extras.style != Style::Study || !self.arpeggios(&mut piece, &mut phrases) {
            if self.extras.style == Style::Study {
                self.extras.style = Style::Plain;
            }
            self.melody(&mut piece, &mut phrases, &starts);
            self.chromatic(&mut piece);
            match self.texture {
                Texture::Bass => self.accompany(&mut piece, &phrases),
                _ => self.thicken(&mut piece, &phrases),
            }
        }
        piece.marks.style = self.extras.style;
        if self.pickup {
            self.upbeat(&mut piece, &phrases[0]);
        }
        if piece.pickup {
            starts.iter_mut().for_each(|b| *b += 1);
        }
        self.mark(&mut piece, &phrases, &starts);
        piece
    }

    /// A bar where the melody holds and the bass can move.
    fn held(&mut self, meter: Meter) -> Vec<(i32, bool)> {
        let bar = meter.ticks() as i32;
        let a = half(meter) as i32;
        let whole = matches!(bar, 24 | 36 | 48);
        if whole && chance(self.rng, 0.4) { vec![(bar, false)] } else { vec![(a, false), (bar - a, false)] }
    }

    /// Move to another position within the phrase, after a long note or a rest: the hand has
    /// time there.
    fn shift(&mut self, ph: &mut Phrase, rhythm: &[Vec<(i32, bool)>]) {
        let ways: Vec<usize> = (1..=3 - ph.endings as usize)
            .filter(|&k| rhythm[k - 1].last().is_some_and(|x| x.0 < 0 || x.0 >= TPQ as i32))
            .collect();
        let list = if self.positions.is_empty() { auto_positions(self.level) } else { self.positions.to_vec() };
        let from = ph.positions[0];
        let near: Vec<u8> = list.into_iter().filter(|&p| (1..=5).contains(&p.abs_diff(from))).collect();
        if !ways.is_empty() && !near.is_empty() {
            let k = pick(self.rng, &ways);
            ph.positions[k..].fill(pick(self.rng, &near));
        }
    }

    fn melody(&mut self, piece: &mut Piece, phrases: &mut [Phrase], starts: &[usize]) {
        let meter = piece.meter;
        let mut theme: Vec<(i32, bool)> = Vec::new();
        let mut rhythms: Vec<Vec<Vec<(i32, bool)>>> = Vec::new();
        let mut last: Option<Pitch> = None;
        let mut before: i32 = 0; // interval that led to `last`
        let count = phrases.len();
        for (pi, ph) in phrases.iter_mut().enumerate() {
            let final_phrase = pi + 1 == count;
            // two different bars and an ending; the first bar comes back
            let mut rhythm: Vec<Vec<(i32, bool)>>;
            // bars that sound like an earlier one
            let mut echo: Vec<Option<usize>> = vec![None; ph.chords.len()];
            if let Some(j) = ph.like {
                rhythm = rhythms[j][..3].to_vec();
                for (k, e) in echo.iter_mut().enumerate().take(3) {
                    *e = Some(starts[j] + k);
                }
                // with a small change now and then
                if chance(self.rng, 0.4) {
                    let k = pick(self.rng, &[1, 2]);
                    rhythm[k] = self.fill(meter, 0, meter.ticks());
                    echo[k] = None;
                }
            } else {
                let again = if self.extras.forms { 0.35 } else { 0.6 };
                let a = if pi > 0 && chance(self.rng, again) { theme.clone() } else { self.fill(meter, 0, meter.ticks()) };
                let mut b = self.fill(meter, 0, meter.ticks());
                let c = if chance(self.rng, 0.55) { a.clone() } else { self.fill(meter, 0, meter.ticks()) };
                if self.extras.voices > 0 && self.texture == Texture::Bass && chance(self.rng, 0.6) {
                    b = self.held(meter);
                }
                rhythm = vec![a, b, c];
            }
            if pi == 0 {
                theme = rhythm[0].clone();
            }
            let endings = ph.endings;
            let first = self.ending(meter, final_phrase && !endings);
            rhythm.push(first);
            if endings {
                let second = self.ending(meter, final_phrase);
                rhythm.push(second);
            }
            if chance(self.rng, self.extras.shifts) {
                self.shift(ph, &rhythm);
            }
            let ph = &*ph;
            let phrase_bar = piece.bars.len();
            let up = chance(self.rng, 0.7);
            let mut turn = (last, before);
            for (bi, rh) in rhythm.iter().enumerate() {
                let position = ph.positions[bi];
                let start = piece.bars.len() as u32 * meter.ticks();
                piece.bars.push(Bar { start, key: ph.key, minor: ph.minor, position });
                // the second ending follows the bar before the first one
                if bi == 3 {
                    turn = (last, before);
                } else if bi == 4 {
                    (last, before) = turn;
                }
                let moved = bi > 0 && position != ph.positions[bi - 1];
                // the steps that can be played here
                let pool: Vec<i32> =
                    (-14..=22).filter(|&s| self.pitch(s, key_alter(s, ph.key), position, 6).is_some()).collect();
                let (low, high) = (pool[0] as f32, pool[pool.len() - 1] as f32);
                // the same rhythm as an earlier bar invites the same shape
                let alike = (0..bi).rev().find(|&k| rhythm[k] == *rh).map(|k| phrase_bar + k);
                let up_or_down = |rng: &mut Rng| if chance(rng, 0.5) { 1 } else { -1 };
                let mut pattern = match (alike, self.rng.below(100)) {
                    (Some(k), 0..=54) if bi < 3 => Pattern::Sequence(k, pick(self.rng, &[-2, -1, 1, 2])),
                    (_, 55..=69) => Pattern::Run(up_or_down(self.rng)),
                    (_, 70..=84) if self.level >= 3 => Pattern::Arpeggio(up_or_down(self.rng)),
                    (_, 85..=89) => Pattern::Pairs,
                    _ => Pattern::Free,
                };
                let leaps = if self.extras.style == Style::Lyrical { self.level.min(9) } else { self.level };
                let mut at = 0;
                for (ni, &(len, triplet)) in rh.iter().enumerate() {
                    let ticks = len.unsigned_abs();
                    let onset = start + at;
                    let end = ni + 1 == rh.len();
                    let mut note = Note { start: onset, ticks, pitches: Vec::new(), tied: false, triplet };
                    at += ticks;
                    if len < 0 {
                        piece.notes.push(note);
                        continue;
                    }
                    let chord = ph.chord(bi, at - ticks, meter);
                    // a tie over the barline, within a phrase
                    let straight = !moved && (bi < 3 || !ph.endings);
                    if ni == 0 && bi > 0 && straight && !(end && bi == 3) && !triplet && self.ties && chance(self.rng, 0.15) {
                        if let (Some(prev), Some(p)) = (piece.notes.last(), last) {
                            let held = self.alter(p.step, ph, chord) == p.alter;
                            if prev.pitches.len() == 1 && !prev.triplet && held {
                                note.pitches = vec![p];
                                note.tied = true;
                                piece.notes.push(note);
                                continue;
                            }
                        }
                    }
                    let place_in_bar = at - ticks;
                    let on_beat = place_in_bar.is_multiple_of(meter.pulse());
                    let phrase_end = end && bi >= 3;
                    let progress = (bi.min(3) as f32 + place_in_bar as f32 / meter.ticks() as f32) / 4.0;
                    let arch = (progress * std::f32::consts::PI).sin();
                    let middle = (low + high) / 2.0;
                    let reach = (high - low) * 0.28;
                    let target = middle + if up { reach } else { -reach } * (arch * 1.6 - 0.6);
                    let seventh = self.extras.style == Style::Jazz && !phrase_end;
                    let chordal = move |degree: i32| matches!(degree, 0 | 2 | 4) || (seventh && degree == 6);
                    let tone = |step: i32| chordal((step - tonic(ph.key, ph.minor) - chord).rem_euclid(7));
                    let follow = |l: i32, dir: i32, only_chord: bool| {
                        let next = |d: i32| (1..=4).map(|k| l + k * d).find(|&s| (!only_chord || tone(s)) && pool.contains(&s));
                        next(dir).map(|s| (s, dir)).or_else(|| next(-dir).map(|s| (s, -dir)))
                    };
                    let known = echo.get(bi).copied().flatten().and_then(|k| piece.in_bar(k).get(ni)?.pitches.first().copied());
                    let known = known.and_then(|p| [0, 7, -7].map(|d| p.step + d).into_iter().find(|s| pool.contains(s)));
                    let wish: Option<i32> = if known.is_some() { known } else { match (pattern, last) {
                        (Pattern::Run(d), Some(l)) if ni > 0 => follow(l.step, d, false).map(|(s, d)| {
                            pattern = Pattern::Run(d);
                            s
                        }),
                        (Pattern::Arpeggio(d), Some(l)) if ni > 0 => follow(l.step, d, true).map(|(s, d)| {
                            pattern = Pattern::Arpeggio(d);
                            s
                        }),
                        (Pattern::Sequence(k, by), _) => piece.in_bar(k).get(ni).and_then(|n| n.pitches.first()).map(|p| p.step + by),
                        (Pattern::Pairs, Some(l)) if ni % 2 == 1 => Some(l.step),
                        _ => None,
                    } };
                    let list: Vec<(Pitch, f32)> = pool
                        .iter()
                        .filter_map(|&step| {
                            let p = self.pitch(step, self.alter(step, ph, chord), position, 6)?;
                            let degree = (step - tonic(ph.key, ph.minor) - chord).rem_euclid(7);
                            let in_chord = chordal(degree);
                            let far = (step as f32 - target) / ((high - low) * 0.33).max(2.0);
                            let mut w = (-0.5 * far * far).exp() + 0.02;
                            if let Some(l) = last {
                                let d = step - l.step;
                                // any distance as a last resort (a new position can be far away)
                                w *= interval_weight(d, leaps) + 0.0001 / (1.0 + d.abs() as f32);
                                let semis = (p.midi as i32 - l.midi as i32).abs();
                                if (d.abs() == 1 && semis == 3) || (semis == 6 && self.level < 22) {
                                    w *= 0.03;
                                }
                                if d.abs() >= 3 && !in_chord {
                                    w *= 0.15;
                                }
                                if before.abs() >= 3 {
                                    // turn back after a leap
                                    w *= if d.signum() == -before.signum() { 2.5 } else { 0.3 };
                                }
                                if d == 0 && before == 0 {
                                    w *= 0.1;
                                }
                            }
                            w *= match (on_beat, in_chord) {
                                (true, true) => 4.0,
                                (true, false) if place_in_bar == 0 => 0.1,
                                (true, false) => 0.5,
                                _ => 1.0,
                            };
                            if wish == Some(step) {
                                w = w.max(0.01) * if known.is_some() { 5000.0 } else { 60.0 };
                            }
                            if phrase_end {
                                // rest on the chord; a closing phrase on its root
                                w *= if ph.closes(bi) { (degree == 0) as u8 as f32 } else { in_chord as u8 as f32 };
                                w += 1e-9 * (degree == 0) as u8 as f32;
                            }
                            Some((p, w))
                        })
                        .collect();
                    let Some(p) = weighted(self.rng, &list) else {
                        piece.notes.push(note);
                        continue;
                    };
                    before = last.map_or(0, |l| p.step - l.step);
                    last = Some(p);
                    note.pitches.push(p);
                    piece.notes.push(note);
                }
            }
            rhythms.push(rhythm);
            // the next phrase may be far away: do not count that as a leap
            before = 0;
        }
    }

    /// One or two notes before the first bar that lead to it.
    fn upbeat(&mut self, piece: &mut Piece, ph: &Phrase) {
        let Some(first) = piece.notes[0].pitches.first().copied() else { return };
        let bar = piece.meter.ticks();
        let eighths = self.rhythms.level() >= 4;
        let parts: &[u32] = if piece.meter.compound() { &[6] } else if eighths && chance(self.rng, 0.5) { &[6, 6] } else { &[12] };
        let n = parts.len() as i32;
        // by step from below or above, or a leap up from the fifth of the key
        let fifth = (1..=4).map(|d| first.step - d).find(|s| (s - tonic(ph.key, ph.minor)).rem_euclid(7) == 4);
        let mut ways: Vec<Vec<i32>> = vec![(1..=n).rev().map(|d| first.step - d).collect(), (1..=n).rev().map(|d| first.step + d).collect()];
        ways.extend(fifth.map(|s| vec![s; n as usize]));
        let found: Vec<Vec<Pitch>> = ways
            .iter()
            .filter_map(|w| w.iter().map(|&s| self.pitch(s, self.alter(s, ph, 4), ph.positions[0], 6)).collect())
            .collect();
        if found.is_empty() {
            return;
        }
        let way = &found[self.rng.below(found.len() as u64) as usize];
        let shift = |n: &mut Note| n.start += bar;
        piece.notes.iter_mut().for_each(shift);
        piece.bass.iter_mut().for_each(shift);
        piece.bars.iter_mut().for_each(|b| b.start += bar);
        piece.bars.insert(0, Bar { start: 0, ..piece.bars[0] });
        let rest = |ticks| Note { start: 0, ticks, pitches: Vec::new(), tied: false, triplet: false };
        let mut at = bar - parts.iter().sum::<u32>();
        let mut lead = vec![rest(at)];
        for (p, &ticks) in way.iter().zip(parts) {
            lead.push(Note { start: at, ticks, pitches: vec![*p], tied: false, triplet: false });
            at += ticks;
        }
        piece.notes.splice(0..0, lead);
        if !piece.bass.is_empty() {
            piece.bass.insert(0, rest(bar));
        }
        piece.pickup = true;
        piece.marks.shift(1);
    }

    /// Every note of the key in one position: up, down, and back to the tonic.
    fn scale(&mut self, meter: Meter) -> Piece {
        let ph = self.phrases(1).remove(0);
        // minor scales have the raised seventh that the music uses
        let pool: Vec<Pitch> = (-14..=22).filter_map(|s| self.pitch(s, self.alter(s, &ph, 4), ph.positions[0], 6)).collect();
        let is_tonic = |p: &Pitch| (p.step - tonic(ph.key, ph.minor)).rem_euclid(7) == 0;
        let first = pool.iter().position(is_tonic).unwrap_or(0);
        let mut order: Vec<Pitch> = pool[first..].to_vec();
        order.extend(pool[..pool.len() - 1].iter().rev());
        order.extend(&pool[1.min(first)..=first]);
        order.dedup();
        let bar = meter.ticks();
        let count = (order.len() as u32 * TPQ).div_ceil(bar);
        let bars = (0..count).map(|b| Bar { start: b * bar, key: ph.key, minor: ph.minor, position: ph.positions[0] }).collect();
        let last = order.len() - 1;
        let notes = order
            .into_iter()
            .enumerate()
            .map(|(i, p)| {
                let start = i as u32 * TPQ;
                Note { start, ticks: if i == last { count * bar - start } else { TPQ }, pitches: vec![p], tied: false, triplet: false }
            })
            .collect();
        Piece { meter, bars, notes, ..Default::default() }
    }

    /// A rhythm on one open string.
    fn rhythm(&mut self, meter: Meter, bars: u32) -> Piece {
        // B on the staff is the middle line; the sound is the open third string
        let tap = Pitch { step: -1, alter: 0, midi: OPEN[3], string: 3, fret: 0 };
        let mut piece = Piece { meter, rhythm: true, ..Default::default() };
        let mut theme = Vec::new();
        for b in 0..bars {
            let start = b * meter.ticks();
            piece.bars.push(Bar { start, key: 0, minor: false, position: 0 });
            let cells = match b % 4 {
                3 => self.ending(meter, b + 1 == bars),
                2 if chance(self.rng, 0.4) => theme.clone(),
                _ => self.fill(meter, 0, meter.ticks()),
            };
            if b % 4 == 0 {
                theme = cells.clone();
            }
            let mut at = start;
            for (i, (len, triplet)) in cells.into_iter().enumerate() {
                let tied = i == 0 && b % 4 > 0 && len > 0 && !triplet && self.ties && chance(self.rng, 0.25)
                    && piece.notes.last().is_some_and(|n| !n.pitches.is_empty() && !n.triplet);
                let pitches = if len > 0 { vec![tap] } else { Vec::new() };
                piece.notes.push(Note { start: at, ticks: len.unsigned_abs(), pitches, tied, triplet });
                at += len.unsigned_abs();
            }
        }
        piece
    }

    /// Notes outside the key: a weak note becomes a half step below the note it leads to.
    fn chromatic(&mut self, piece: &mut Piece) {
        if !self.chromatic {
            return;
        }
        let p = if self.extras.style == Style::Jazz { 0.45 } else { 0.08 + self.level as f32 * 0.005 };
        for i in 1..piece.notes.len().saturating_sub(1) {
            let (n, next) = (&piece.notes[i], &piece.notes[i + 1]);
            let free = |n: &Note| n.pitches.len() == 1 && !n.tied;
            let on_beat = n.start.is_multiple_of(piece.meter.pulse()) && n.ticks >= piece.meter.pulse();
            let bar = piece.bars[piece.bar_at(n.start)];
            let next_bar = piece.bars[piece.bar_at(next.start)];
            if !free(n) || !free(next) || on_beat || bar != (Bar { start: bar.start, ..next_bar }) {
                continue;
            }
            let (was, goal) = (n.pitches[0], next.pitches[0]);
            if !matches!(goal.step - was.step, -1..=2) || !chance(self.rng, p) {
                continue;
            }
            let step = goal.step - 1;
            let alter = goal.midi as i32 - 1 - step_to_midi(step, 0);
            if !(-1..=1).contains(&alter) || alter as i8 == key_alter(step, bar.key) {
                continue;
            }
            if let Some(new) = self.pitch(step, alter as i8, bar.position, 6) {
                if new.midi != piece.notes[i - 1].pitches.first().map_or(0, |p| p.midi) {
                    piece.notes[i].pitches = vec![new];
                }
            }
        }
    }

    /// Thirds and sixths below longer notes, and chords at the ends of phrases.
    fn thicken(&mut self, piece: &mut Piece, phrases: &[Phrase]) {
        // a lesson on two notes or chords has many of them; in other music they are now and then
        let lesson = matches!(self.texture, Texture::Doubles | Texture::Chords) && !self.positions.is_empty();
        let p = match self.texture {
            Texture::Single | Texture::Bass => return,
            Texture::Chords if lesson => 0.0,
            Texture::Doubles if lesson => 0.85,
            _ => (self.level as f32 * 0.012).clamp(0.15, 0.4),
        };
        let chorale = self.extras.style == Style::Chorale;
        let chords = self.texture == Texture::Chords;
        let whose = whose(phrases);
        for i in 0..piece.notes.len() {
            let next_tied = piece.notes.get(i + 1).is_some_and(|n| n.tied);
            let n = &piece.notes[i];
            if n.pitches.len() != 1 || n.tied || next_tied || n.ticks < 12 {
                continue;
            }
            let bar = piece.bar_at(n.start);
            let (ph, bi) = (&phrases[whose[bar].0], whose[bar].1);
            let position = piece.bars[bar].position;
            let chord = ph.chord(bi, n.start - piece.bars[bar].start, piece.meter);
            let top = n.pitches[0];
            let ends = bi >= 3 && n.start + n.ticks == piece.bars[bar].start + piece.meter.ticks();
            let tone = |step: i32| matches!((step - tonic(ph.key, ph.minor) - chord).rem_euclid(7), 0 | 2 | 4);
            let first = n.start == piece.bars[bar].start;
            let want = if chorale { 2 } else if chords && (ends || (lesson && first)) { 3 } else if chance(self.rng, p) { 1 } else { continue };
            let mut notes = vec![top];
            for d in 2..=10 {
                let low = *notes.last().unwrap();
                let step = top.step - d;
                let good = if want > 1 && (tone(top.step) || !chorale) { tone(step) && tone(top.step) } else { d == 2 || d == 5 };
                if notes.len() > want || !good || low.step - step < 2 {
                    continue;
                }
                if let Some(x) = self.pitch(step, self.alter(step, ph, chord), position, low.string) {
                    // tritones and augmented intervals sound wrong as a pair
                    if (want > 1 && tone(top.step)) || matches!(top.midi - x.midi, 3 | 4 | 8 | 9) {
                        notes.push(x);
                    }
                }
            }
            piece.notes[i].pitches = notes;
        }
    }
}

/// Phrase, and bar in the phrase, of each bar.
fn whose(phrases: &[Phrase]) -> Vec<(usize, usize)> {
    phrases.iter().enumerate().flat_map(|(i, ph)| (0..ph.chords.len()).map(move |k| (i, k))).collect()
}

/// Write a piece for a level.
pub fn generate(level: u32, req: &Request, rng: &mut Rng) -> Piece {
    let level = level.clamp(1, MAX_LEVEL);
    let meter = req.meter.unwrap_or_else(|| {
        let from = [(1, m(4, 4), 4.0), (3, m(3, 4), 2.0), (6, m(2, 4), 1.0), (10, m(6, 8), 2.0), (18, m(12, 8), 1.0), (20, m(9, 8), 1.0), (26, m(5, 4), 1.0)];
        let list: Vec<(Meter, f32)> = from.iter().filter(|x| level >= x.0).map(|x| (x.1, x.2)).collect();
        weighted(rng, &list).unwrap_or(m(4, 4))
    });
    let bars = req.bars.unwrap_or(match level {
        0..=7 => 8,
        8..=15 => 12,
        _ => 16,
    });
    let mut strings = match req.strings {
        Strings::High => (3, 5),
        Strings::Low => (0, 2),
        Strings::All => (0, 5),
        Strings::Auto if level < 4 => (3, 5),
        Strings::Auto if level < 8 => (2, 5),
        Strings::Auto => (0, 5),
    };
    let wants = |c: Choice, from: u32| if c == Choice::Auto { level >= from } else { c == Choice::On };
    let mut texture = if !wants(req.doubles, 18) {
        Texture::Single
    } else if level >= 20 && strings == (0, 5) && has_bass(meter) && chance(rng, 0.35) {
        strings = (3, 5);
        Texture::Bass
    } else if level >= 24 {
        Texture::Chords
    } else {
        Texture::Doubles
    };
    let style = req.style.unwrap_or_else(|| choose_style(level, meter, texture, false, rng));
    match style {
        Style::Study if texture != Texture::Bass => texture = Texture::Single,
        Style::Chorale => {
            // chords on all strings, also instead of a second voice
            if texture == Texture::Bass {
                strings = (0, 5);
            }
            texture = Texture::Chords;
        }
        _ => {}
    }
    let extras = Extras {
        marks: if wants(req.marks, 9) { [(20, 3), (14, 2)].iter().find(|x| level >= x.0).map_or(1, |x| x.1) } else { 0 },
        rit: level >= 14 && wants(req.marks, 9),
        repeats: match req.repeats {
            Choice::On => 1.0,
            Choice::Auto if level >= 15 => 0.25,
            _ => 0.0,
        },
        endings: true,
        da_capo: level >= 20,
        shifts: if level >= 17 && req.position.is_none() { 0.5 } else { 0.0 },
        voices: [(28, 3), (25, 2), (23, 1)].iter().find(|x| level >= x.0).map_or(0, |x| x.1),
        forms: level >= 3,
        style,
    };
    let mut w = Writer {
        level,
        rhythms: Rhythms::Level(level),
        positions: &[],
        leading: wants(req.accidentals, 5),
        chromatic: wants(req.accidentals, 9),
        ties: level >= 11,
        pickup: level >= 12 && chance(rng, 0.25),
        texture,
        even: false,
        req,
        strings,
        extras,
        rng,
    };
    w.write(meter, (bars / 4).max(1) * 4)
}

/// Bars that one bass note can fill.
fn has_bass(meter: Meter) -> bool {
    matches!(meter.ticks(), 24 | 36 | 48)
}

/// A style that suits a level, a meter and the number of voices. In a lesson on several notes
/// at once (`strict`) it has to keep them.
pub fn choose_style(level: u32, meter: Meter, texture: Texture, strict: bool, rng: &mut Rng) -> Style {
    let bass = texture == Texture::Bass;
    let three = meter == m(3, 4);
    let list = [
        (Style::Plain, 0, true, 3.0),
        (Style::Minuet, 6, three, 2.0),
        (Style::Waltz, 6, three, 1.5),
        (Style::March, 6, matches!(meter.ticks(), 24 | 48) && !meter.compound(), 1.0),
        (Style::Lyrical, 7, true, 1.5),
        (Style::Study, 8, bass || texture == Texture::Single || !strict, 1.5),
        (Style::Chorale, 20, texture == Texture::Chords, 2.0),
        (Style::Jazz, 22, !meter.compound(), 1.8),
    ];
    let list: Vec<(Style, f32)> = list.iter().filter(|x| level >= x.1 && x.2).map(|x| (x.0, x.3)).collect();
    weighted(rng, &list).unwrap_or_default()
}

/// Write the music for a step of a lesson.
pub fn compose(plan: &Plan, rng: &mut Rng) -> Piece {
    compose_with(plan, Extras::default(), rng)
}

/// The same with dynamics, repeats, styles and so on.
pub fn compose_with(plan: &Plan, extras: Extras, rng: &mut Rng) -> Piece {
    // a melody that stays very low has no room for notes below it: try another one
    let good = |p: &Piece| plan.step != Step::Together || p.all().any(|n| n.pitches.len() > 1) || !p.bass.is_empty();
    let mut p = compose_once(plan, extras, rng);
    for _ in 0..5 {
        if good(&p) {
            break;
        }
        p = compose_once(plan, extras, rng);
    }
    p
}

fn compose_once(plan: &Plan, extras: Extras, rng: &mut Rng) -> Piece {
    let bass = plan.texture == Texture::Bass && has_bass(plan.meter);
    let req = Request {
        position: Some(if plan.positions.len() > 1 { pick(rng, &plan.positions) } else { plan.positions[0] }),
        key: Some(plan.key),
        minor: Some(plan.minor),
        modulate: if plan.modulate { Choice::On } else { Choice::Off },
        ..Default::default()
    };
    let mut w = Writer {
        level: plan.leaps.clamp(1, MAX_LEVEL),
        rhythms: Rhythms::Grade(plan.rhythm),
        positions: &plan.positions,
        leading: true,
        chromatic: plan.chromatic,
        ties: plan.rhythm >= 5,
        pickup: plan.pickup,
        texture: match plan.texture {
            Texture::Bass if !bass => Texture::Doubles,
            t => t,
        },
        even: plan.step == Step::Pitches,
        req: &req,
        strings: if bass { (3, 5) } else { plan.strings },
        extras,
        rng,
    };
    let bars = (plan.bars / 4).max(1) * 4;
    match plan.step {
        Step::Scale => w.scale(plan.meter),
        Step::Rhythm => w.rhythm(plan.meter, bars),
        _ => w.write(plan.meter, bars),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn check(p: &Piece, what: &str) {
        let mut t = 0;
        for (i, n) in p.notes.iter().enumerate() {
            assert_eq!(n.start, t, "{what}: no gaps");
            let hidden = p.pickup && i == 0;
            assert!(hidden || [3, 4, 6, 9, 12, 18, 24, 36, 48].contains(&n.ticks), "{what}: {}", n.ticks);
            t += n.ticks;
            let pos = p.bars[p.bar_at(n.start)].position;
            for (k, x) in n.pitches.iter().enumerate() {
                assert_eq!(x.midi, OPEN[x.string as usize] + x.fret, "{what}");
                assert_eq!(x.midi as i32, step_to_midi(x.step, x.alter), "{what}");
                assert!((pos..=pos + 4).contains(&x.fret), "{what}: fret {} in position {pos}", x.fret);
                assert!(k == 0 || x.string < n.pitches[k - 1].string, "{what}: one note per string");
            }
        }
        assert_eq!(t, p.total(), "{what}");
        for b in 0..p.bars.len() {
            let sum: u32 = p.in_bar(b).iter().map(|n| n.ticks).sum();
            assert_eq!(sum, p.meter.ticks(), "{what}: bar {b}");
        }
        for w in p.notes.windows(2).filter(|w| w[1].tied) {
            assert_eq!(w[0].pitches, w[1].pitches, "{what}: tie");
        }
        if !p.bass.is_empty() {
            assert_eq!(p.bass.iter().map(|n| n.ticks).sum::<u32>(), p.total(), "{what}: bass");
            for b in &p.bass {
                for x in &b.pitches {
                    assert_eq!(x.midi, OPEN[x.string as usize] + x.fret, "{what}: bass");
                    let sounding = p.notes.iter().filter(|n| n.start < b.start + b.ticks && b.start < n.start + n.ticks);
                    for y in sounding.flat_map(|n| &n.pitches) {
                        assert!(y.string > x.string && y.step >= x.step + 2, "{what}: voices are apart");
                    }
                }
            }
        }
        check_voices(p, what);
        check_marks(p, what);
        // ends on the tonic
        let (last, bar) = (p.notes.last().unwrap(), p.bars.last().unwrap());
        assert_eq!(last.pitches[0].step.rem_euclid(7), tonic(bar.key, bar.minor), "{what}: ending");
    }

    fn sounding(notes: &[Note], tick: u32) -> Option<&Note> {
        notes.iter().find(|n| n.start <= tick && tick < n.start + n.ticks).filter(|n| !n.pitches.is_empty())
    }

    /// The bass has no gaps, is in reach, and moves well with the melody.
    fn check_voices(p: &Piece, what: &str) {
        let mut t = 0;
        let mut struck: Vec<u32> = Vec::new();
        for (i, n) in p.bass.iter().enumerate() {
            assert_eq!(n.start, t, "{what}: no gaps in the bass");
            assert!((p.pickup && i == 0) || [6, 12, 18, 24, 36, 48].contains(&n.ticks), "{what}: bass {}", n.ticks);
            t += n.ticks;
            assert_eq!(p.bar_at(n.start), p.bar_at(t - 1), "{what}: the bass stays in its bar");
            let pos = p.bars[p.bar_at(n.start)].position;
            for x in &n.pitches {
                assert!((pos..=pos + 4).contains(&x.fret), "{what}: bass fret {}", x.fret);
                struck.push(n.start);
            }
        }
        for t in struck {
            let low = &sounding(&p.bass, t).unwrap().pitches[0];
            let Some(high) = sounding(&p.notes, t) else { continue };
            let at = t % p.meter.ticks();
            if at == 0 || at == half(p.meter) {
                assert!(voices::consonant(low, &high.pitches[0]), "{what}: {low:?} {high:?}");
            }
            if high.start == t && t > 0 {
                if let (Some(a), Some(b)) = (sounding(&p.bass, t - 1), sounding(&p.notes, t - 1)) {
                    assert!(!voices::parallel((&a.pitches[0], &b.pitches[0]), (low, &high.pitches[0])), "{what}: parallel at {t}");
                }
            }
        }
    }

    /// Marks stand at notes, and repeats can be played.
    fn check_marks(p: &Piece, what: &str) {
        let k = &p.marks;
        let any = |t: u32| p.all().any(|n| n.start == t && !n.pitches.is_empty() && !n.tied);
        let note = |t: u32| p.notes.iter().find(|n| n.start == t).filter(|n| !n.pitches.is_empty() && !n.tied);
        for t in k.dynamics.iter().map(|d| d.0).chain(k.hairpins.iter().flat_map(|h| [h.from, h.to])).chain(k.slurs.iter().flat_map(|s| [s.0, s.1])) {
            assert!(any(t), "{what}: a mark without a note at {t}");
        }
        assert!(k.dynamics.windows(2).all(|w| w[0].0 < w[1].0), "{what}: {:?}", k.dynamics);
        assert!(k.dynamics.is_empty() || Some(k.dynamics[0].0) == p.all().filter(|n| !n.pitches.is_empty()).map(|n| n.start).min(), "{what}: starts with a dynamic");
        for h in &k.hairpins {
            assert!(h.from < h.to && h.start != h.end, "{what}: {h:?}");
        }
        assert!(k.hairpins.windows(2).all(|w| w[0].to <= w[1].from), "{what}");
        for &(t, touch) in &k.touches {
            let n = note(t).unwrap_or_else(|| panic!("{what}: touch"));
            assert!((n.ticks <= 24 || touch == Touch::Accent) && !k.slurs.iter().any(|s| (s.0..=s.1).contains(&t)), "{what}");
        }
        for &(a, b) in &k.slurs {
            assert!(a < b && p.bar_at(a) == p.bar_at(b) && p.slurs_well(a, b), "{what}: slur");
        }
        let order = p.order();
        assert!((0..p.bars.len()).all(|b| order.contains(&b)), "{what}: every bar is played");
        let mut at = 0;
        for s in &k.sections {
            assert!(at <= s.start && s.start < s.end && s.end + s.endings as usize <= p.bars.len(), "{what}: {s:?}");
            at = s.end;
        }
        // nothing is held into a bar that can come after another one
        for w in order.windows(2).filter(|w| w[1] != w[0] + 1) {
            assert!(!p.in_bar(w[1])[0].tied, "{what}: tied over a jump");
        }
        for b in 0..p.bars.len() {
            assert_eq!(p.written(p.first_played(b) as f64 + 1.0), p.bars[b].start as f64 + 1.0, "{what}");
        }
        if let Some(f) = k.fine {
            let last = p.in_bar(f).last().unwrap();
            assert_eq!(last.pitches[0].step.rem_euclid(7), tonic(p.bars[f].key, p.bars[f].minor), "{what}: Fine");
        }
        // the hand has time for a shift within a phrase
        for b in 1..p.bars.len() {
            assert!(p.bars[b].position == p.bars[b - 1].position || !p.in_bar(b)[0].tied, "{what}");
        }
    }

    /// Every style, form and extra, in all meters, keys and positions.
    #[test]
    fn extras_write_correct_music() {
        let mut rng = Rng::new(11);
        let mut seen: std::collections::BTreeMap<String, usize> = Default::default();
        let mut silent = 0;
        let mut bars = 0;
        for i in 0..6000 {
            let texture = [Texture::Single, Texture::Doubles, Texture::Bass, Texture::Chords][i % 4];
            let meter = pick(&mut rng, &Meter::ALL);
            let grade = if meter.compound() { rng.below(5) as u32 + 3 } else { rng.below(7) as u32 + 1 };
            let positions = pick(&mut rng, &[&[0u8][..], &[5], &[2, 5, 7], &[0, 2, 4, 5, 7, 9, 12]]).to_vec();
            let plan = Plan {
                step: Step::Together,
                key: rng.below(13) as i8 - 6,
                minor: chance(&mut rng, 0.4),
                positions,
                strings: if chance(&mut rng, 0.2) { (3, 5) } else { (0, 5) },
                meter,
                bars: pick(&mut rng, &[4, 8, 12, 16, 24]),
                rhythm: grade,
                leaps: grade * 4,
                chromatic: grade > 3,
                modulate: chance(&mut rng, 0.2),
                pickup: chance(&mut rng, 0.3),
                texture,
            };
            let style = Style::ALL[i / 4 % 8];
            let extras = Extras {
                marks: rng.below(4) as u32,
                rit: true,
                repeats: 0.5,
                endings: chance(&mut rng, 0.5),
                da_capo: chance(&mut rng, 0.5),
                shifts: pick(&mut rng, &[0.0, 0.7]),
                voices: rng.below(4) as u32,
                forms: chance(&mut rng, 0.7),
                style,
            };
            let p = compose_with(&plan, extras, &mut rng);
            check(&p, &format!("{i} {plan:?} {extras:?}"));
            let mut count = |k: &str, yes: bool| *seen.entry(k.into()).or_default() += yes as usize;
            count(p.marks.style.name(), true);
            count("fine", p.marks.fine.is_some());
            count("sections", !p.marks.sections.is_empty());
            count("endings", p.marks.sections.iter().any(|s| s.endings));
            count("rit", p.marks.rit.is_some());
            count("slurs", !p.marks.slurs.is_empty());
            count("staccato", p.marks.touches.iter().any(|t| t.1 == Touch::Staccato));
            count("tenuto", p.marks.touches.iter().any(|t| t.1 == Touch::Tenuto));
            count("accent", p.marks.touches.iter().any(|t| t.1 == Touch::Accent));
            count("hairpins", !p.marks.hairpins.is_empty());
            let first = if p.pickup { 1 } else { 0 };
            count("shift in a phrase", first == 0 && p.marks.sections.is_empty() && (1..p.bars.len()).any(|b| b % 4 > 0 && p.bars[b].position != p.bars[b - 1].position));
            count("moving bass", (0..p.bars.len()).any(|b| p.bass_in_bar(b).len() > 2));
            if !p.bass.is_empty() && p.marks.style != Style::Waltz {
                bars += p.bars.len() - first;
                silent += (first..p.bars.len()).filter(|&b| p.bass_in_bar(b)[0].pitches.is_empty()).count();
                assert!(!p.bass.last().unwrap().pitches.is_empty(), "{i}: the last bass note");
            }
        }
        println!("{seen:?}, {silent} of {bars} bars start without a bass");
        assert_eq!(seen.len(), 19);
        assert!(seen.values().all(|&n| n > 60), "{seen:?}");
        assert!(silent * 20 < bars, "{silent} of {bars}");
    }

    #[test]
    fn every_level_writes_correct_music() {
        let mut rng = Rng::new(7);
        for level in 1..=MAX_LEVEL {
            for _ in 0..150 {
                check(&generate(level, &Request::default(), &mut rng), &format!("level {level}"));
            }
        }
    }

    #[test]
    fn every_choice_is_kept() {
        let mut rng = Rng::new(8);
        for level in [1, 12, 30] {
            for pos in 0..=MAX_POSITION {
                for strings in [Strings::High, Strings::Low, Strings::All] {
                    for meter in Meter::ALL {
                        let key = rng.below(13) as i8 - 6;
                        let req = Request { position: Some(pos), strings, meter: Some(meter), key: Some(key), bars: Some(8), modulate: Choice::On, ..Default::default() };
                        let p = generate(level, &req, &mut rng);
                        check(&p, &format!("{req:?}"));
                        assert_eq!((p.meter, p.bars.len() - p.pickup as usize, p.bars[0].key), (meter, 8, key));
                        assert!(p.bars.iter().all(|b| b.position == pos));
                        assert!(p.modulates());
                    }
                }
            }
        }
        let req = Request { position: Some(2), second: Some(7), bars: Some(16), ..Default::default() };
        let p = generate(9, &req, &mut rng);
        assert_eq!([0, 4, 8, 12].map(|i| p.bars[i].position), [2, 7, 2, 7]);
    }

    #[test]
    fn harder_levels_are_harder() {
        let mut rng = Rng::new(9);
        // notes per beat, leaps, signs, sizes of key
        let mut measure = |level| {
            let (mut notes, mut beats, mut signs, mut changes) = (0, 0, 0, 0);
            for _ in 0..80 {
                let p = generate(level, &Request::default(), &mut rng);
                notes += p.notes.len();
                beats += p.total() / p.meter.pulse();
                signs += p.accidentals().0.iter().flatten().flatten().count();
                changes += p.modulates() as usize;
            }
            (notes as f32 / beats as f32, signs as f32 / notes as f32, changes)
        };
        let (a, b, c) = (measure(1), measure(10), measure(25));
        assert!(a.0 < b.0 && b.0 < c.0, "{a:?} {b:?} {c:?}");
        assert_eq!((a.1, a.2, b.2), (0.0, 0, 0));
        assert!(b.1 > 0.01 && c.1 > b.1 && c.2 > 20, "{b:?} {c:?}");
    }

    #[test]
    fn accidentals_last_for_the_bar() {
        let p = |step, alter| vec![Pitch { step, alter, midi: 60, string: 0, fret: 0 }];
        let n = |i, pitches| Note { start: i * 12, ticks: 12, pitches, tied: false, triplet: false };
        let bar = |i: u32| Bar { start: i * 48, key: 1, minor: false, position: 0 };
        let steps = [(3, 1), (3, 0), (3, 0), (3, 1), (3, 1)]; // F# F F F# | F#
        let piece = Piece { meter: m(4, 4), bars: vec![bar(0), bar(1)], notes: steps.iter().enumerate().map(|(i, &(s, a))| n(i as u32, p(s, a))).collect(), ..Default::default() };
        let signs: Vec<_> = piece.accidentals().0.into_iter().map(|s| s[0]).collect();
        assert_eq!(signs, [None, Some(0), None, Some(1), None]);
    }

    #[test]
    fn moves_to_other_positions() {
        let mut rng = Rng::new(4);
        let mut moved = 0;
        for level in [2, 8, 15, 25] {
            for _ in 0..40 {
                let p = generate(level, &Request { position: Some(5), modulate: Choice::Off, ..Default::default() }, &mut rng);
                for to in (0..=MAX_POSITION).filter(|&x| x != 5) {
                    if let Some(q) = p.moved(to) {
                        check(&q, "moved");
                        moved += 1;
                        assert_eq!(q.accidentals(), p.accidentals());
                    }
                }
            }
        }
        assert!(moved > 80, "{moved}");
    }

    #[test]
    fn names() {
        assert_eq!(key_title(0, true), "A minor");
        assert_eq!(key_title(-2, false), "B\u{266D} major");
        assert_eq!(key_title(6, true), "D\u{266F} minor");
        assert_eq!(position_name(5), "V");
    }
}
