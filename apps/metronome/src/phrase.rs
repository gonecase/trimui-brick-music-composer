//! A rhythm to write, or to have written: it plays round and round, slow and fast in turns.

mod draw;
mod edit;
pub mod generate;
pub mod note;

use crate::page::{add, step, After, Feature, Line, Now, Page};
use crate::program::{Cycle, Hit, Level, Program};
use crate::sounds::Sound;
use crate::view::Look;
use crate::words;
use brick_core::{Button, Canvas, Input};
use edit::{Edit, Panel, Tool};
use generate::{Wish, LEVELS};
use note::{beat, total, Note, BEAT};
use serde::{Deserialize, Deserializer, Serialize};

/// A stretch at one speed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Block {
    /// How many beats, or bars; 0 is the whole phrase.
    pub count: u32,
    pub bars: bool,
    /// Percent of the tempo.
    pub speed: u32,
}

impl Default for Block {
    fn default() -> Self {
        Self { count: 0, bars: true, speed: 100 }
    }
}

/// Bars in a block.
const LONGEST: u32 = 8;
const SPEEDS: [u32; 18] = [25, 30, 33, 40, 50, 60, 67, 70, 75, 80, 90, 100, 110, 120, 125, 133, 150, 200];
/// If blocks and phrase take longer than this to meet again, in beats, the blocks start again with the phrase.
const MEET: u32 = 128;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Phrase {
    #[serde(deserialize_with = "not_too_many")]
    pub notes: Vec<Note>,
    /// Beats in a bar.
    #[serde(deserialize_with = "within::<_, 2, 7>")]
    pub beats: u32,
    /// Bars to generate, and how hard.
    #[serde(deserialize_with = "within::<_, 1, 8>")]
    pub bars: u32,
    #[serde(deserialize_with = "within::<_, 1, 7>")]
    pub level: u32,
    /// Which of the nine base rhythms to use.
    pub nine: [bool; 9],
    /// None: a voice if that is the main sound, else a woodblock.
    pub sound: Option<Sound>,
    /// Percent.
    #[serde(deserialize_with = "within::<_, 0, 150>")]
    pub volume: u32,
    /// Loudness of the click on the beats, in percent; 0 is off.
    #[serde(deserialize_with = "within::<_, 0, 150>")]
    pub click: u32,
    /// Rounds with only the click, to read the notes first.
    #[serde(deserialize_with = "within::<_, 0, 4>")]
    pub read: u32,
    /// How many of the blocks are used; 0 is off.
    #[serde(deserialize_with = "within::<_, 0, 6>")]
    pub parts: u32,
    pub blocks: [Block; 6],
    #[serde(skip)]
    pub(crate) edit: Edit,
}

impl Default for Phrase {
    fn default() -> Self {
        let mut notes: Vec<Note> = [1, 4, 1, 0, 1, 4, 5, 0].into_iter().flat_map(beat).collect();
        notes[0].level = Some(Level::Accent);
        let block = |i: usize| Block { speed: if i.is_multiple_of(2) { 50 } else { 100 }, ..Block::default() };
        Self {
            notes,
            beats: 4,
            bars: 2,
            level: 3,
            nine: generate::pool(3),
            sound: None,
            volume: 100,
            click: 50,
            read: 0,
            parts: 0,
            blocks: std::array::from_fn(block),
            edit: Edit::default(),
        }
    }
}

/// A number from a file, moved into its limits.
fn within<'de, D: Deserializer<'de>, const LOW: u32, const HIGH: u32>(d: D) -> Result<u32, D::Error> {
    Ok(u32::deserialize(d)?.clamp(LOW, HIGH))
}

fn not_too_many<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Note>, D::Error> {
    let mut v = Vec::<Note>::deserialize(d)?;
    v.truncate(edit::MAX_NOTES);
    while total(&v) > edit::MAX_BARS * 7 * BEAT {
        v.pop();
    }
    Ok(v)
}

/// Part of a round at one speed: from which beat of the round, and how long.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Stretch {
    from: u32,
    beats: u32,
    speed: u32,
}

fn meet(a: u32, b: u32) -> u32 {
    let (mut x, mut y) = (a, b);
    while y > 0 {
        (x, y) = (y, x % y);
    }
    a / x * b
}

impl Phrase {
    /// Whole bars, at least one; what is missing at the end is silent.
    pub fn loop_beats(&self) -> u32 {
        total(&self.notes).div_ceil(self.beats * BEAT).max(1) * self.beats
    }

    fn block_beats(&self, b: &Block) -> u32 {
        match b {
            Block { count: 0, .. } => self.loop_beats(),
            Block { bars: true, .. } => b.count.min(LONGEST) * self.beats,
            _ => b.count.min(LONGEST * self.beats),
        }
    }

    /// One round: the phrase as often as it takes for the blocks to end with it.
    fn route(&self) -> Vec<Stretch> {
        let phrase = self.loop_beats();
        let blocks = &self.blocks[..self.parts as usize];
        let sum: u32 = blocks.iter().map(|b| self.block_beats(b)).sum();
        if sum == 0 {
            return vec![Stretch { from: 0, beats: phrase, speed: 100 }];
        }
        let mut span = meet(phrase, sum);
        if span > MEET {
            span = phrase * sum.div_ceil(phrase);
        }
        let (mut out, mut from) = (Vec::new(), 0);
        for b in blocks.iter().cycle() {
            if from >= span {
                break;
            }
            let beats = self.block_beats(b).min(span - from);
            out.push(Stretch { from, beats, speed: b.speed.clamp(10, 400) });
            from += beats;
        }
        out
    }

    /// The word for note `i`: its place in the beat, or its number among the notes of the beat.
    fn word(&self, i: usize, sound: Sound) -> u8 {
        let at = self.onset(i);
        let place = at % BEAT;
        if sound == Sound::Konnakol {
            let (mut t, mut before, mut all) = (0, 0, 0);
            for (k, n) in self.notes.iter().enumerate() {
                if t / BEAT == at / BEAT && self.strikes(k) {
                    before += (k < i) as usize;
                    all += 1;
                }
                t += n.ticks();
            }
            return words::said(sound, 0, before, all.max(1));
        }
        let beat = (at / BEAT % self.beats) as usize;
        // sixteenths, eighth triplets, or sixteenth triplets
        let Some(div) = [4, 3, 6].into_iter().find(|d| place.is_multiple_of(BEAT / d)) else { return 0 };
        words::said(sound, beat, (place / (BEAT / div)) as usize, div as usize)
    }

    /// Note `i` sounds, and is not held from the one before it.
    fn strikes(&self, i: usize) -> bool {
        self.notes[i].level.is_some() && !(i > 0 && self.notes[i - 1].tie && self.notes[i - 1].level.is_some())
    }

    /// Sound of the rhythm, when the click has the sound `main`.
    fn own_sound(&self, main: Sound) -> Sound {
        self.sound.unwrap_or(if main.speaks() { main } else { Sound::Wood })
    }

    fn hit(&self, i: usize, at: f64, sound: Sound) -> Hit {
        let level = self.notes[i].level.unwrap_or_default();
        Hit { gain: self.volume as f32 / 100.0, word: self.word(i, sound), written: true, ..Hit::new(at, sound, level) }
    }

    /// Hits of the phrase by beat, each with its place in the beat.
    fn hits(&self, sound: Sound) -> Vec<Vec<Hit>> {
        let mut out = vec![Vec::new(); self.loop_beats() as usize];
        let mut t = 0;
        for (i, n) in self.notes.iter().enumerate() {
            if self.strikes(i) {
                out[(t / BEAT) as usize].push(self.hit(i, (t % BEAT) as f64 / BEAT as f64, sound));
            }
            t += n.ticks();
        }
        out
    }

    fn wish(&self) -> Wish {
        Wish { bars: self.bars, beats: self.beats, level: self.level, pool: self.nine }
    }

    fn length_name(&self, b: &Block) -> String {
        match (b.count, b.bars) {
            (0, _) => "the whole phrase".into(),
            (1, true) => "1 bar".into(),
            (n, true) => format!("{n} bars"),
            (1, false) => "1 beat".into(),
            (n, false) => format!("{n} beats"),
        }
    }

    /// "2 bars at 50%, 2 bars at 100%".
    fn routine(&self) -> String {
        let one = |b: &Block| format!("{} at {}%", self.length_name(b), b.speed);
        self.blocks[..self.parts as usize].iter().map(one).collect::<Vec<_>>().join(", ")
    }

    fn rows(&self) -> Vec<Row> {
        use Row::*;
        let mut v = vec![New, Bars, Beats, Level, Nine, Sound, Volume, Click, Read, Parts];
        v.extend((0..self.parts as usize).flat_map(|i| [Length(i), Speed(i)]));
        v.extend((0..WRITING.len()).map(Help));
        v
    }

    fn line(&self, row: Row) -> Line {
        let percent = |n: u32| if n == 0 { "off".into() } else { format!("{n}%") };
        match row {
            Row::New => Line::press("New rhythm", "", "Writes one with the next four lines; Select + B takes it back"),
            Row::Bars => Line::change("Bars to write", self.bars.to_string(), "For the next new rhythm"),
            Row::Beats => Line::change("Beats in a bar", self.beats.to_string(), "Moves the barlines of what is written, too"),
            Row::Level => {
                let new = format!("{}: {}", self.level, generate::level_name(self.level));
                Line::change("Complexity", new, "What is new at this level; easier rhythms stay in")
            }
            Row::Nine => {
                let on = self.nine.iter().filter(|on| **on).count();
                Line::press("Rhythms to use", format!("{on} of 9"), "Turn each of the nine base rhythms on or off")
            }
            Row::Sound => Line::change("Its sound", self.sound.map_or("automatic", Sound::name), "Automatic: a voice says the rhythm if you chose one as the sound"),
            Row::Volume => Line::change("Its volume", percent(self.volume), "Of the rhythm"),
            Row::Click => Line::change("Click on beats", percent(self.click), "How loud the plain click is under the rhythm"),
            Row::Read => {
                let v = match self.read {
                    0 => "off".into(),
                    1 => "1 round".into(),
                    n => format!("{n} rounds"),
                };
                Line::change("Read first", v, "Only clicks while you read; then the rhythm plays")
            }
            Row::Parts => {
                let v = if self.parts == 0 { "off".into() } else { format!("{} blocks", self.parts) };
                Line::change("Slow and fast", v, "Speeds in turn. Practice > Speed up makes 100% climb")
            }
            Row::Length(i) => {
                Line::change(&format!("Block {}", i + 1), self.length_name(&self.blocks[i]), "How long at this speed, from one beat up")
            }
            Row::Speed(i) => Line::change(&format!("Block {} speed", i + 1), format!("{}%", self.blocks[i].speed), "50% is half the tempo"),
            Row::Help(i) => Line::info(WRITING[i].0, WRITING[i].1, "Writing, on the main screen while it is stopped"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Row {
    New,
    Bars,
    Beats,
    Level,
    Nine,
    Sound,
    Volume,
    Click,
    Read,
    Parts,
    Length(usize),
    Speed(usize),
    Help(usize),
}

/// Buttons for writing, shown in the menu.
const WRITING: [(&str, &str); 14] = [
    ("Left, Right", "note before, after; adds a rest"),
    ("Up, Down", "louder, softer"),
    ("A, B", "add, delete a note"),
    ("L2, R2", "shorter, longer"),
    ("L1, R1", "other rhythm for this beat"),
    ("X, Y", "triplet, dot"),
    ("Select", "note or rest"),
    ("Hold Select", "and press:"),
    ("  Left, Right", "select notes"),
    ("  X", "select the bar"),
    ("  A, B", "paste, undo"),
    ("  R1, L1", "tie, no tie"),
    ("  R2", "new rhythm"),
    ("  Y", "tools: copy, reverse and so on"),
];

impl Page for Phrase {
    fn lines(&self) -> Vec<Line> {
        self.rows().into_iter().map(|r| self.line(r)).collect()
    }

    fn change(&mut self, row: usize, d: i32) {
        let Some(row) = self.rows().get(row).copied() else { return };
        match row {
            Row::Bars => self.bars = add(self.bars, d, 1..=8),
            Row::Beats => self.act(None, false, |p| p.beats = add(p.beats, d, 2..=7)),
            Row::Level => {
                self.level = add(self.level, d, 1..=LEVELS);
                self.nine = generate::pool(self.level);
            }
            Row::Sound => {
                let all: Vec<_> = std::iter::once(None).chain(Sound::ALL.map(Some)).collect();
                self.sound = step(&all, self.sound, d);
                self.edit.hear = true;
            }
            Row::Volume => {
                self.volume = add(self.volume, d * 10, 0..=150);
                self.edit.hear = true;
            }
            Row::Click => self.click = add(self.click, d * 10, 0..=150),
            Row::Read => self.read = add(self.read, d, 0..=4),
            // one block alone would be another tempo
            Row::Parts => self.parts = step(&[0, 2, 3, 4, 5, 6], self.parts, d),
            Row::Length(i) => {
                let b = Block { bars: false, count: 1, speed: self.blocks[i].speed };
                let beats = (1..self.beats).map(|count| Block { count, ..b });
                let bars = (1..=LONGEST).chain([0]).map(|count| Block { count, bars: true, ..b });
                let all: Vec<Block> = beats.chain(bars).collect();
                self.blocks[i] = step(&all, self.blocks[i], d);
            }
            Row::Speed(i) => self.blocks[i].speed = step(&SPEEDS, self.blocks[i].speed, d),
            Row::New | Row::Nine | Row::Help(_) => {}
        }
    }

    fn press(&mut self, row: usize) -> After {
        match self.rows().get(row) {
            Some(Row::New) => {
                self.edit.panel = None;
                self.new_rhythm();
            }
            Some(Row::Nine) => self.edit.panel = Some(Panel::Nine),
            _ => return After::Stay,
        }
        After::Close
    }
}

impl Feature for Phrase {
    fn title(&self) -> String {
        let bars = self.loop_beats() / self.beats;
        format!("Rhythm, {bars} bar{} of {}/4", if bars == 1 { "" } else { "s" }, self.beats)
    }

    fn program(&self, sound: Sound) -> Program {
        let own = self.own_sound(sound);
        let hits = self.hits(own);
        // two voices at once cannot be understood: the rhythm speaks, the beats click
        let sound = if own.speaks() && sound.speaks() { Sound::Click } else { sound };
        let route = self.route();
        // a cue must not sound like the rhythm
        let bell = if own == Sound::Beep { Sound::Claves } else { Sound::Beep };
        let mut segments = Vec::new();
        for reading in (0..self.read).map(|_| true).chain([false]) {
            for (i, s) in route.iter().enumerate() {
                let mut now = Vec::new();
                for b in 0..s.beats {
                    let in_bar = (s.from + b) % self.beats;
                    let gain = match self.click {
                        // there must be something to read with
                        0 if reading => 0.5,
                        c => c as f32 / 100.0,
                    };
                    if gain > 0.0 {
                        let level = if in_bar == 0 { Level::Accent } else { Level::Normal };
                        let word = words::said(sound, in_bar as usize, 0, 1);
                        now.push(Hit { gain, word, layer: 1, beat: Some(in_bar), ..Hit::new(b as f64, sound, level) });
                    }
                    if !reading {
                        let here = &hits[((s.from + b) as usize) % hits.len()];
                        now.extend(here.iter().map(|h| Hit { at: b as f64 + h.at, ..*h }));
                    }
                }
                let next = route[(i + 1) % route.len()].speed;
                if next != s.speed {
                    // two soft notes in the last beat: up for faster, down for slower
                    let (high, low) = ((Level::Accent, 0.22), (Level::Normal, 0.3));
                    let two = if next > s.speed { [low, high] } else { [high, low] };
                    for (k, (level, gain)) in two.into_iter().enumerate() {
                        now.push(Hit { gain, written: true, ..Hit::new((s.beats - 1) as f64 + k as f64 * 0.5, bell, level) });
                    }
                }
                segments.push(Cycle::new(s.beats as f64, now).segment(s.speed as f64 / 100.0));
            }
        }
        Program { segments, again: self.read as usize * route.len() }
    }

    fn draw(&self, c: &mut Canvas, area: (f32, f32, f32, f32), look: &Look, now: &Now) {
        draw::draw(self, c, area, look, now);
    }

    fn input(&mut self, input: Input, playing: bool) -> bool {
        self.handle(input, playing)
    }

    fn back(&mut self, b: Button) -> bool {
        // as in SATB: FN1 closes a panel, Menu ends a selection too
        let open = self.edit.panel.take().is_some();
        open || (b == Button::Menu && self.edit.anchor.take().is_some())
    }

    fn hints(&self, playing: bool) -> Option<String> {
        let e = &self.edit;
        let nine = e.panel == Some(Panel::Nine);
        if !e.message.is_empty() && (nine || !playing) {
            return Some(e.message.clone());
        }
        let s = match e.panel {
            Some(Panel::Nine) => "A on or off . Y new rhythm . B close",
            _ if playing => return None,
            Some(Panel::Tools) => Tool::ALL[e.tool].3,
            None if e.held => "Left/Right select . X bar . A paste . B undo . R2 new . Y tools",
            None if e.anchor.is_some() => "A copy . B cut . X to rests . L2/R2 faster, longer . Y tools",
            None => "A add . B delete . L2/R2 length . L1/R1 beat . Select rest, more",
        };
        Some(s.replace(" . ", "  \u{00B7}  "))
    }

    fn preview(&mut self, main: Sound) -> Option<Hit> {
        let i = self.edit.cursor;
        let hear = std::mem::take(&mut self.edit.hear) && self.notes.get(i).is_some_and(|n| n.level.is_some());
        hear.then(|| self.hit(i, 0.0, self.own_sound(main)))
    }
}
