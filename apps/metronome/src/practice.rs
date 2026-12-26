//! Ways to practise with anything the metronome plays: count in, silent rounds, fewer clicks,
//! stretches at other speeds, a tempo that climbs, and a timer.

use crate::engine::Status;
use crate::page::{add, count, step, Line, Now};
use crate::program::{Cycle, Hit, Level, Program, Segment};
use crate::sounds::Sound;
use crate::words;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Keep {
    #[default]
    All,
    /// Only what falls on a beat.
    Beats,
    /// Every second beat, from the second: like a snare drum.
    Backbeat,
    First,
}

/// A stretch at one speed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Block {
    /// How many beats, or bars; 0 is a whole round.
    pub count: u32,
    /// Bars of a written rhythm; rounds of everything else.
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
/// If blocks and rounds take longer than this to meet again, in beats, the blocks start again with the round.
const MEET: u32 = 128;

/// Part of a round at one speed: from which beat of the round, and how long.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Stretch {
    from: u32,
    beats: u32,
    speed: u32,
}

/// What a segment of the finished program is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place {
    lead: bool,
    silent: bool,
    /// Segment of the feature, its length, and the beat of it where this begins.
    segment: usize,
    length: u32,
    from: u32,
    /// Beats in here.
    beats: u32,
    /// Rounds since the first segment that repeats.
    round: u32,
    speed: Option<Speed>,
}

/// A stretch of "slow and fast".
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Speed {
    /// Percent of the tempo.
    pub now: u32,
    /// Bar or round of this stretch, from 1, and how many there are.
    pub nth: u32,
    pub of: u32,
    /// The next other speed, and the beats until then.
    pub next: u32,
    pub wait: u32,
}

fn meet(a: u32, b: u32) -> u32 {
    let (mut x, mut y) = (a, b);
    while y > 0 {
        (x, y) = (y, x % y);
    }
    a / x * b
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Practice {
    /// Beats of counting before it starts.
    pub count_in: u32,
    /// Rounds with sound, then `silent` rounds without.
    pub sounding: u32,
    pub silent: u32,
    pub keep: Keep,
    /// Add this many beats per minute each time; 0 = off.
    pub climb: u32,
    pub every: u32,
    pub top: u32,
    /// Stop after so many minutes; 0 = never.
    pub minutes: u32,
    /// How many of the blocks are used, "slow and fast"; 0 is off.
    pub parts: u32,
    pub blocks: [Block; 6],
}

impl Default for Practice {
    fn default() -> Self {
        let block = |i: usize| Block { speed: if i.is_multiple_of(2) { 50 } else { 100 }, ..Block::default() };
        Self {
            count_in: 0,
            sounding: 2,
            silent: 0,
            keep: Keep::All,
            climb: 0,
            every: 4,
            top: 120,
            minutes: 0,
            parts: 0,
            blocks: std::array::from_fn(block),
        }
    }
}

impl Practice {
    pub fn is_on(&self) -> bool {
        let plain = Self::default();
        (self.count_in, self.silent, self.keep, self.climb, self.minutes, self.parts) != (plain.count_in, 0, plain.keep, 0, 0, 0)
    }

    /// Values from a file, moved into their limits.
    pub fn fixed(self) -> Self {
        Self {
            count_in: self.count_in.min(16),
            sounding: self.sounding.clamp(1, 16),
            silent: self.silent.min(8),
            climb: self.climb.min(10),
            every: self.every.clamp(1, 32),
            top: self.top.clamp(40, 300),
            minutes: self.minutes.min(30),
            keep: self.keep,
            parts: self.parts.min(6),
            blocks: self.blocks.map(|b| Block { count: b.count.min(64), speed: b.speed.clamp(10, 400), ..b }),
        }
    }

    fn used(&self) -> &[Block] {
        &self.blocks[..(self.parts as usize).min(6)]
    }

    /// A round of so many beats in stretches: it comes as often as it takes for the blocks to end with it.
    fn route(&self, round: u32, bar: Option<u32>) -> Vec<Stretch> {
        let bar = bar.unwrap_or(round);
        let beats = |b: &Block| match b {
            Block { count: 0, .. } => round,
            Block { bars: true, .. } => b.count.min(LONGEST) * bar,
            _ => b.count.min(LONGEST * bar),
        };
        let sum: u32 = self.used().iter().map(beats).sum();
        if sum == 0 {
            return vec![Stretch { from: 0, beats: round, speed: 100 }];
        }
        let mut span = meet(round, sum);
        if span > MEET {
            span = round * sum.div_ceil(round);
        }
        let (mut out, mut from) = (Vec::new(), 0);
        for b in self.used().iter().cycle() {
            if from >= span {
                break;
            }
            let beats = beats(b).min(span - from);
            out.push(Stretch { from, beats, speed: b.speed.clamp(10, 400) });
            from += beats;
        }
        out
    }

    /// The program with these changes made to it.
    pub fn apply(&self, p: &Program, sound: Sound) -> Program {
        self.plan(p, sound).0
    }

    /// The program with these changes made to it, and what each of its segments is.
    pub fn plan(&self, p: &Program, sound: Sound) -> (Program, Vec<Place>) {
        let (mut segments, mut places) = (Vec::new(), Vec::new());
        let once = p.once();
        // a cue must not sound like the rhythm
        let beeps = p.segments.iter().any(|s| s.hits.iter().any(|h| h.sound == Sound::Beep));
        let bell = if beeps { Sound::Claves } else { Sound::Beep };
        if self.count_in > 0 {
            let hits = (0..self.count_in as usize)
                .map(|i| Hit { word: words::said(sound, i, 0, 1), ..Hit::new(i as f64, sound, if i == 0 { Level::Accent } else { Level::Normal }) })
                .collect();
            let first = &p.segments[0];
            let speed = first.speed * self.route(whole(first.beats), p.bar)[0].speed as f64 / 100.0;
            segments.push(Segment { beats: self.count_in as f64, speed, hits });
            places.push(Place { lead: true, ..Place::default() });
        }
        let mut again = 0;
        for i in 0..self.rounds() {
            let quiet = self.silent > 0 && i >= self.sounding;
            let from = if i == 0 { 0 } else { once };
            for (k, s) in p.segments.iter().enumerate().skip(from) {
                if (i, k) == (0, once) {
                    again = segments.len();
                }
                let hits: Vec<Hit> = s.hits.iter().filter(|h| !(quiet && k >= once) && self.keeps(h)).copied().collect();
                let place = Place { silent: quiet && k >= once, segment: k, length: whole(s.beats), round: i, ..Place::default() };
                let route = self.route(place.length, p.bar);
                for (j, r) in route.iter().enumerate() {
                    let next = route[(j + 1) % route.len()].speed;
                    let mut here = slice(&hits, place.length, r);
                    if next != r.speed && !place.silent {
                        here.extend(cue(r.beats, next > r.speed, bell));
                    }
                    segments.push(Cycle::new(r.beats as f64, here).segment(s.speed * r.speed as f64 / 100.0));
                    let speed = (self.parts > 0).then(|| self.speed(&route, j, p.bar.unwrap_or(place.length)));
                    places.push(Place { from: r.from, beats: r.beats, speed, ..place });
                }
            }
        }
        (Program { segments, again, bar: p.bar }, places)
    }

    /// Rounds until the silent ones have been.
    fn rounds(&self) -> u32 {
        if self.silent > 0 { self.sounding + self.silent } else { 1 }
    }

    /// "Clicks left" leaves this one.
    fn keeps(&self, h: &Hit) -> bool {
        let beat = (h.at + 1e-6).floor();
        let on = (h.at - beat).abs() < 1e-6;
        let beat = h.beat.unwrap_or(beat as u32);
        match self.keep {
            _ if h.written => true,
            Keep::All => true,
            Keep::Beats => on,
            Keep::Backbeat => on && beat % 2 == 1,
            Keep::First => beat == 0 && on,
        }
    }

    /// Stretch `j` as it begins.
    fn speed(&self, route: &[Stretch], j: usize, bar: u32) -> Speed {
        let here = route[j];
        let mut wait = here.beats;
        let next = (1..route.len()).map(|k| route[(j + k) % route.len()]).find(|s| {
            let other = s.speed != here.speed;
            wait += if other { 0 } else { s.beats };
            other
        });
        Speed { now: here.speed, nth: 1, of: here.beats.div_ceil(bar), next: next.map_or(here.speed, |s| s.speed), wait }
    }

    /// Where the feature is, inside the program that `plan` made with these places.
    pub fn now(&self, s: &Status, places: &[Place]) -> Now {
        let p = places.get(s.segment).copied().unwrap_or_default();
        if p.lead {
            return Now { playing: s.playing, lead: s.playing, at: s.at, ..Now::default() };
        }
        // the engine may still play what was set before a change
        let at = if p.beats > 0 { s.at.min(p.beats as f64) } else { s.at };
        let long = p.length.max(1) as f64;
        let speed = p.speed.map(|v| {
            let bar = (p.beats as f64 / v.of.max(1) as f64).max(1.0);
            let nth = (at / bar) as u32 + 1;
            Speed { nth: nth.min(v.of), wait: (v.wait as f64 - at).ceil().max(1.0) as u32, ..v }
        });
        Now {
            playing: s.playing,
            lead: false,
            silent: s.playing && p.silent,
            segment: p.segment,
            at: if p.length > 0 { (p.from as f64 + at) % long } else { at },
            round: s.rounds * self.rounds() + p.round,
            speed,
        }
    }

    /// Tempo after so many rounds, when it began at `from`.
    pub fn tempo(&self, from: u32, rounds: u32) -> u32 {
        if self.climb == 0 || from >= self.top {
            return from;
        }
        (from + rounds / self.every.max(1) * self.climb).min(self.top)
    }
}

fn whole(beats: f64) -> u32 {
    beats.round().max(1.0) as u32
}

/// The hits of a round of `length` beats that fall into `r`; the round comes again and again.
fn slice(hits: &[Hit], length: u32, r: &Stretch) -> Vec<Hit> {
    let (from, to) = (r.from as f64 - 1e-6, (r.from + r.beats) as f64 - 1e-6);
    let mut out = Vec::new();
    for k in r.from / length..(r.from + r.beats).div_ceil(length) {
        let shift = (k * length) as f64;
        let here = hits.iter().filter(|h| (from..to).contains(&(h.at + shift)));
        out.extend(here.map(|h| Hit { at: (h.at + shift - r.from as f64).max(0.0), ..*h }));
    }
    out
}

/// Two soft notes in the last beat before another speed: up for faster, down for slower.
fn cue(beats: u32, faster: bool, bell: Sound) -> [Hit; 2] {
    let (high, low) = ((Level::Accent, 0.22), (Level::Normal, 0.3));
    let two = if faster { [low, high] } else { [high, low] };
    let at = (beats - 1) as f64;
    [0, 1].map(|k| Hit { gain: two[k].1, written: true, ..Hit::new(at + k as f64 * 0.5, bell, two[k].0) })
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Row {
    Parts,
    Length(usize),
    Speed(usize),
    Climb,
    Every,
    Top,
    Silent,
    Sounding,
    CountIn,
    Keep,
    Minutes,
}

/// "2 rounds"; a written rhythm has bars, so there `bar` is the beats in one.
fn length_name(b: &Block, bar: Option<u32>) -> String {
    match (b.count, b.bars) {
        (0, _) if bar.is_some() => "the whole phrase".into(),
        (n, true) => count(n.max(1), if bar.is_some() { "bar" } else { "round" }),
        (0, _) => "1 round".into(),
        (n, false) => count(n, "beat"),
    }
}

impl Practice {
    fn rows(&self) -> Vec<Row> {
        use Row::*;
        let mut v = vec![Parts];
        v.extend((0..self.used().len()).flat_map(|i| [Length(i), Speed(i)]));
        v.extend([Climb, Every, Top, Silent, Sounding, CountIn, Keep, Minutes]);
        v
    }

    /// Short names of what is on, for the main screen.
    pub fn names(&self) -> Vec<String> {
        let all = [
            (self.parts > 0, "Slow and fast".to_string()),
            (self.climb > 0, "Speed up".into()),
            (self.silent > 0, "Silent rounds".into()),
            (self.count_in > 0, format!("Count in {}", self.count_in)),
            (self.keep != Keep::All, "Fewer clicks".into()),
            (self.minutes > 0, format!("{} min", self.minutes)),
        ];
        all.into_iter().filter(|(on, _)| *on).map(|(_, s)| s).collect()
    }

    /// `bar`: beats in a bar of a written rhythm.
    pub fn lines_for(&self, bar: Option<u32>) -> Vec<Line> {
        let off = |on: bool, s: String| if on { s } else { "off".into() };
        let line = |r| match r {
            Row::Parts => {
                let one = |b: &Block| format!("{} at {}%", length_name(b, bar), b.speed);
                let v = match self.used() {
                    [] => "off".into(),
                    [a, b] => format!("{}, {}", one(a), one(b)),
                    all => format!("{} blocks", all.len()),
                };
                Line::change("Slow and fast", v, "Speeds in turn, to train bursts; a soft cue comes before each change")
            }
            Row::Length(i) => Line::change(&format!("Block {}", i + 1), length_name(&self.blocks[i], bar), "How long at this speed, from one beat up"),
            Row::Speed(i) => Line::change(&format!("Block {} speed", i + 1), format!("{}%", self.blocks[i].speed), "50% is half the tempo"),
            Row::Climb => Line::change("Speed up", off(self.climb > 0, format!("+{} bpm", self.climb)), "The tempo climbs while you play"),
            Row::Every => Line::change("Every", count(self.every, "round"), "A round is a bar, a cycle or a phrase; four beats of the plain click"),
            Row::Top => Line::change("Up to", format!("{} bpm", self.top), "It stays at this tempo; begin below it"),
            Row::Silent => {
                let v = off(self.silent > 0, self.silent.to_string());
                Line::change("Silent rounds", v, "Time goes on without clicks. A round is a bar, a cycle or a phrase")
            }
            Row::Sounding => Line::change("After", format!("{} with clicks", self.sounding), "Rounds with clicks before the silent ones"),
            Row::CountIn => Line::change("Count in", off(self.count_in > 0, count(self.count_in, "beat")), "Clicks before it starts"),
            Row::Keep => {
                let v = match self.keep {
                    Keep::All => "all",
                    Keep::Beats => "only on beats",
                    Keep::Backbeat => "beats 2 and 4",
                    Keep::First => "only beat 1",
                };
                Line::change("Clicks left", v, "Fewer clicks make you keep the time yourself")
            }
            Row::Minutes => Line::change("Stop after", off(self.minutes > 0, count(self.minutes, "minute")), "A timer for the practice"),
        };
        self.rows().into_iter().map(line).collect()
    }

    pub fn change_for(&mut self, row: usize, d: i32, bar: Option<u32>) {
        let Some(row) = self.rows().get(row).copied() else { return };
        match row {
            // one block alone would be another tempo
            Row::Parts => self.parts = step(&[0, 2, 3, 4, 5, 6], self.parts, d),
            Row::Length(i) => {
                let b = Block { bars: false, count: 1, speed: self.blocks[i].speed };
                let beats = (1..bar.unwrap_or(4)).map(|count| Block { count, ..b });
                let whole = |count| Block { count, bars: true, ..b };
                let mut all: Vec<Block> = beats.chain((1..=LONGEST).map(whole)).collect();
                if bar.is_some() {
                    all.push(whole(0));
                } else if self.blocks[i].count == 0 {
                    self.blocks[i] = whole(1);
                }
                self.blocks[i] = step(&all, self.blocks[i], d);
            }
            Row::Speed(i) => self.blocks[i].speed = step(&SPEEDS, self.blocks[i].speed, d),
            Row::Climb => self.climb = step(&[0, 1, 2, 3, 4, 5, 10], self.climb, d),
            Row::Every => self.every = step(&[1, 2, 4, 8, 16, 32], self.every, d),
            Row::Top => self.top = add(self.top, d * 5, 40..=300),
            Row::Silent => self.silent = add(self.silent, d, 0..=8),
            Row::Sounding => self.sounding = add(self.sounding, d, 1..=16),
            Row::CountIn => self.count_in = add(self.count_in, d, 0..=16),
            Row::Keep => self.keep = step(&[Keep::All, Keep::Beats, Keep::Backbeat, Keep::First], self.keep, d),
            Row::Minutes => self.minutes = step(&[0, 1, 2, 3, 5, 10, 15, 20, 30], self.minutes, d),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::beat::Beat;
    use crate::page::Feature;

    #[test]
    fn silent_rounds_and_count_in() {
        let p = Practice { count_in: 2, silent: 1, sounding: 2, ..Default::default() };
        let (q, places) = p.plan(&Beat::default().program(Sound::Click), Sound::Click);
        assert_eq!((q.segments.len(), q.again), (4, 1));
        assert!(q.segments[3].hits.is_empty() && !q.segments[2].hits.is_empty());
        let at = |segment, rounds| p.now(&Status { playing: true, segment, rounds, ..Default::default() }, &places);
        assert!(at(0, 0).lead && at(3, 0).silent && !at(1, 1).silent);
        assert_eq!((at(1, 1).round, at(3, 1).round), (3, 5));
    }

    #[test]
    fn slow_and_fast_for_any_cycle() {
        let mut p = Practice { parts: 2, ..Default::default() };
        p.blocks[0] = Block { count: 2, bars: true, speed: 50 };
        p.blocks[1] = Block { count: 3, bars: false, speed: 100 };
        let bar = Beat::default().program(Sound::Click);
        let (q, places) = p.plan(&bar, Sound::Click);
        // 8 beats and 3 beats, until the blocks end with the bar
        assert_eq!(q.segments.iter().map(|s| s.beats).sum::<f64>(), 44.0);
        assert_eq!((q.segments[0].speed, q.segments[1].speed), (0.5, 1.0));
        // the accents stay on the first beat of the bar
        let accents: Vec<f64> = q.segments[2].hits.iter().filter(|h| h.level == Level::Accent && !h.written).map(|h| h.at).collect();
        assert_eq!(accents, [1.0, 5.0]);
        let now = p.now(&Status { playing: true, segment: 0, at: 4.5, ..Default::default() }, &places);
        assert_eq!((now.at, now.speed), (0.5, Some(Speed { now: 50, nth: 2, of: 2, next: 100, wait: 4 })));
    }

    #[test]
    fn the_tempo_climbs_to_the_top() {
        let p = Practice { climb: 5, every: 2, top: 72, ..Default::default() };
        let got: Vec<u32> = (0..8).map(|r| p.tempo(60, r)).collect();
        assert_eq!(got, [60, 60, 65, 65, 70, 70, 72, 72]);
        assert_eq!(p.tempo(90, 8), 90);
    }
}
