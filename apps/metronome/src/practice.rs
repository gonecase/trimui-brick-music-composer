//! Ways to practise with anything the metronome plays: count in, silent rounds, fewer clicks,
//! a tempo that climbs, and a timer.

use crate::engine::Status;
use crate::page::{add, count, step, Line, Now, Page};
use crate::program::{Hit, Level, Program, Segment};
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
}

impl Default for Practice {
    fn default() -> Self {
        Self { count_in: 0, sounding: 2, silent: 0, keep: Keep::All, climb: 0, every: 4, top: 120, minutes: 0 }
    }
}

impl Practice {
    pub fn is_on(&self) -> bool {
        let plain = Self::default();
        (self.count_in, self.silent, self.keep, self.climb, self.minutes) != (plain.count_in, 0, plain.keep, 0, 0)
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
        }
    }

    fn lead(&self) -> usize {
        (self.count_in > 0) as usize
    }

    /// The program with these changes made to it.
    pub fn apply(&self, p: &Program, sound: Sound) -> Program {
        let mut segments = Vec::new();
        if self.count_in > 0 {
            let hits = (0..self.count_in as usize)
                .map(|i| Hit { word: words::said(sound, i, 0, 1), ..Hit::new(i as f64, sound, if i == 0 { Level::Accent } else { Level::Normal }) })
                .collect();
            let speed = p.segments[0].speed;
            segments.push(Segment { beats: self.count_in as f64, speed, hits });
        }
        let (once, rounds) = p.segments.split_at(p.once());
        let again = segments.len() + once.len();
        let round = if self.silent > 0 { self.sounding + self.silent } else { 1 };
        for (i, part) in std::iter::once((0, once)).chain((0..round).map(|i| (i, rounds))) {
            for s in part {
                let keep = |h: &&Hit| {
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
                };
                let quiet = self.silent > 0 && i >= self.sounding;
                let hits = s.hits.iter().filter(|h| !quiet && keep(h)).copied().collect();
                segments.push(Segment { hits, ..s.clone() });
            }
        }
        Program { segments, again }
    }

    /// Where a program of `n` segments is, inside the one that `apply` made. The first `once` of them
    /// play only once.
    pub fn now(&self, s: &Status, n: usize, once: usize) -> Now {
        let lead = self.lead();
        if s.segment < lead {
            return Now { playing: s.playing, lead: s.playing, at: s.at, ..Now::default() };
        }
        let i = s.segment - lead;
        if i < once {
            return Now { playing: s.playing, segment: i, at: s.at, ..Now::default() };
        }
        let (i, n) = (i - once, (n - once).max(1));
        let round = if self.silent > 0 { self.sounding + self.silent } else { 1 };
        let here = (i / n) as u32;
        Now {
            playing: s.playing,
            lead: false,
            silent: s.playing && self.silent > 0 && here >= self.sounding,
            segment: once + i % n,
            at: s.at,
            round: s.rounds * round + here,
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

impl Page for Practice {
    fn lines(&self) -> Vec<Line> {
        let off = |on: bool, s: String| if on { s } else { "off".into() };
        let keep = match self.keep {
            Keep::All => "all",
            Keep::Beats => "only on beats",
            Keep::Backbeat => "beats 2 and 4",
            Keep::First => "only beat 1",
        };
        vec![
            Line::change("Count in", off(self.count_in > 0, count(self.count_in, "beat")), "Clicks before it starts"),
            Line::change("Silent rounds", off(self.silent > 0, self.silent.to_string()), "Time goes on without clicks. A round is a bar, a cycle or a phrase"),
            Line::change("After", format!("{} with clicks", self.sounding), "Rounds with clicks before the silent ones"),
            Line::change("Clicks left", keep, "Fewer clicks make you keep the time yourself"),
            Line::change("Speed up", off(self.climb > 0, format!("+{} bpm", self.climb)), "The tempo climbs while you play"),
            Line::change("Every", count(self.every, "round"), "A round is a bar, a cycle or a phrase; four beats of the plain click"),
            Line::change("Up to", format!("{} bpm", self.top), "It stays at this tempo; begin below it"),
            Line::change("Stop after", off(self.minutes > 0, count(self.minutes, "minute")), "A timer for the practice"),
        ]
    }

    fn change(&mut self, row: usize, d: i32) {
        match row {
            0 => self.count_in = add(self.count_in, d, 0..=16),
            1 => self.silent = add(self.silent, d, 0..=8),
            2 => self.sounding = add(self.sounding, d, 1..=16),
            3 => self.keep = step(&[Keep::All, Keep::Beats, Keep::Backbeat, Keep::First], self.keep, d),
            4 => self.climb = step(&[0, 1, 2, 3, 4, 5, 10], self.climb, d),
            5 => self.every = step(&[1, 2, 4, 8, 16, 32], self.every, d),
            6 => self.top = add(self.top, d * 5, 40..=300),
            7 => self.minutes = step(&[0, 1, 2, 3, 5, 10, 15, 20, 30], self.minutes, d),
            _ => {}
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
        let q = p.apply(&Beat::default().program(Sound::Click), Sound::Click);
        assert_eq!((q.segments.len(), q.again), (4, 1));
        assert!(q.segments[3].hits.is_empty() && !q.segments[2].hits.is_empty());
        let at = |segment, rounds| p.now(&Status { playing: true, segment, rounds, ..Default::default() }, 1, 0);
        assert!(at(0, 0).lead && at(3, 0).silent && !at(1, 1).silent);
        assert_eq!((at(1, 1).round, at(3, 1).round), (3, 5));
    }

    #[test]
    fn the_tempo_climbs_to_the_top() {
        let p = Practice { climb: 5, every: 2, top: 72, ..Default::default() };
        let got: Vec<u32> = (0..8).map(|r| p.tempo(60, r)).collect();
        assert_eq!(got, [60, 60, 65, 65, 70, 70, 72, 72]);
        assert_eq!(p.tempo(90, 8), 90);
    }
}
