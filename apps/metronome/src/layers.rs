//! Several rhythms in one cycle, such as 3 against 2. Each layer divides the whole cycle evenly.

mod draw;

use crate::beat::{level_name, softer, PICK};
use crate::page::{add, on_off, step, After, Feature, Line, Now, Page};
use crate::program::{Cycle, Hit, Level, Program};
use crate::sounds::Sound;
use crate::view::Look;
use crate::words;
use brick_core::Canvas;
use serde::{Deserialize, Serialize};

pub const COUNT: usize = 4;
const BEATS: std::ops::RangeInclusive<u32> = 1..=16;
const MOST: u32 = 32;
/// A layer can start late by these parts of a beat, in twelfths: quarters, thirds and halves.
const LATE: [u32; 6] = [0, 3, 4, 6, 8, 9];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layer {
    pub on: bool,
    /// Even hits in the cycle; 0 = one on every beat.
    pub hits: u32,
    /// None: the sound that is set for all clicks.
    pub sound: Option<Sound>,
    /// Percent.
    pub volume: u32,
    /// The layer starts late by so many twelfths of a beat; hits that pass the end come round.
    pub late: u32,
    /// Loudness of each hit, None is silent. Hits it does not name are normal, the first an accent.
    pub pattern: Vec<Option<Level>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layers {
    pub beats: u32,
    pub layers: Vec<Layer>,
    /// Layer and hit that the panel changes.
    #[serde(skip)]
    pub layer: usize,
    #[serde(skip)]
    pub hit: usize,
}

/// Name, beats, hits of the first layer, and which of them sound (empty: all).
type Ready = (&'static str, u32, u32, &'static [usize]);

/// Ready-made cycles; the second layer is always the beat.
const READY: [Ready; 17] = [
    ("3 : 2", 2, 3, &[]),
    ("2 : 3", 3, 2, &[]),
    ("4 : 3", 3, 4, &[]),
    ("3 : 4", 4, 3, &[]),
    ("5 : 2", 2, 5, &[]),
    ("5 : 3", 3, 5, &[]),
    ("5 : 4", 4, 5, &[]),
    ("4 : 5", 5, 4, &[]),
    ("7 : 4", 4, 7, &[]),
    ("Son clave 3-2", 4, 16, &[0, 3, 6, 10, 12]),
    ("Son clave 2-3", 4, 16, &[2, 4, 8, 11, 14]),
    ("Rumba clave 3-2", 4, 16, &[0, 3, 7, 10, 12]),
    ("Rumba clave 2-3", 4, 16, &[2, 4, 8, 11, 15]),
    ("Bossa nova", 4, 16, &[0, 3, 6, 10, 13]),
    ("Tresillo", 2, 8, &[0, 3, 6]),
    ("Cinquillo", 2, 8, &[0, 2, 3, 5, 6]),
    ("Bell pattern 12/8", 4, 12, &[0, 2, 4, 5, 7, 9, 11]),
];

fn plain_level(j: usize) -> Option<Level> {
    Some(if j == 0 { Level::Accent } else { Level::Normal })
}

fn ready(&(_, beats, hits, sounding): &Ready) -> Layers {
    let sound = |i| [None, Some(Sound::Wood), Some(Sound::Claves), Some(Sound::Beep)][i];
    let mut layers: Vec<Layer> = (0..COUNT).map(|i| Layer { on: i < 2, sound: sound(i), volume: 100, ..Layer::default() }).collect();
    layers[0].hits = hits;
    if !sounding.is_empty() {
        let first = sounding[0];
        let level = |j| sounding.contains(&j).then_some(if j == first { Level::Accent } else { Level::Normal });
        layers[0].pattern = (0..hits as usize).map(level).collect();
        // the pattern is the point, the beat only helps
        layers[1].volume = 60;
    }
    Layers { beats, layers, layer: 0, hit: 0 }.fixed()
}

impl Default for Layers {
    fn default() -> Self {
        ready(&READY[0])
    }
}

impl Layer {
    /// Number of hits in a cycle of `beats`.
    pub fn count(&self, beats: u32) -> usize {
        if self.hits == 0 { beats as usize } else { self.hits as usize }
    }

    /// Time of hit `j`.
    pub fn at(&self, j: usize, beats: u32) -> f64 {
        // in whole numbers: a hit on the end must be exactly on the start again
        let (n, twelfths) = (self.count(beats) as u32, beats * 12);
        let parts = (j as u32 * twelfths + self.late * n) % (twelfths * n);
        parts as f64 / (12 * n) as f64
    }

    /// A voice says "1 e & a" if the hits divide the beats, else it counts the hits.
    fn word(&self, sound: Sound, j: usize, beats: u32) -> u8 {
        let n = self.count(beats);
        let div = n / beats as usize;
        if n.is_multiple_of(beats as usize) && div <= 9 {
            words::said(sound, j / div, j % div, div)
        } else if sound == Sound::Konnakol {
            words::konnakol(j, n)
        } else {
            words::said(sound, j, 0, 1)
        }
    }
}

impl Layers {
    /// A copy with only values that can be played, whatever a file said.
    fn fixed(&self) -> Self {
        let mut s = self.clone();
        s.beats = s.beats.clamp(*BEATS.start(), *BEATS.end());
        s.layers.resize_with(COUNT, || Layer { volume: 100, ..Layer::default() });
        for l in &mut s.layers {
            l.hits = l.hits.min(MOST);
            l.volume = l.volume.min(150);
            l.late %= s.beats * 12;
            let n = l.count(s.beats);
            l.pattern.truncate(n);
            l.pattern.extend((l.pattern.len()..n).map(plain_level));
        }
        s.layer = s.layer.min(COUNT - 1);
        s.hit = s.hit.min(s.layers[s.layer].pattern.len() - 1);
        s
    }

    /// The ready-made cycle that this is, whatever its sounds are.
    fn known(&self) -> Option<usize> {
        let layer = |l: &Layer| (l.hits, l.late, l.pattern.clone());
        let rhythm = |s: &Layers| (s.beats, s.layers.iter().filter(|l| l.on).map(layer).collect::<Vec<_>>());
        let own = rhythm(self);
        READY.iter().position(|r| rhythm(&ready(r)) == own)
    }
}

impl Page for Layers {
    fn lines(&self) -> Vec<Line> {
        let s = self.fixed();
        let l = &s.layers[s.layer];
        let hits = if l.hits == 0 { "every beat".into() } else { format!("{} in the cycle", l.hits) };
        let late = match (l.late / 12, l.late % 12) {
            (0, 0) => "on beat 1".into(),
            (b, 0) => format!("on beat {}", b + 1),
            (b, r) => {
                let i = LATE.iter().rposition(|x| *x <= r).unwrap_or(0);
                format!("{} after beat {}", ["0", "1/4", "1/3", "1/2", "2/3", "3/4"][i], b + 1)
            }
        };
        vec![
            Line::change("Ready-made", s.known().map_or("your own", |i| READY[i].0), "Replaces all layers"),
            Line::change("Beats", s.beats.to_string(), "Length of the cycle; the tempo counts these beats"),
            Line::change("Layer", format!("{} of {COUNT}", s.layer + 1), "The lines below change this layer"),
            Line::change("On or off", on_off(l.on), "Does this layer play"),
            Line::change("Hits", hits, "Even hits from the start of the cycle to its end"),
            Line::change("Sound", l.sound.map_or("main sound", Sound::name), "Its own sound, or the main one from the Sound page"),
            Line::change("Volume", format!("{}%", l.volume), "Of this layer"),
            Line::change("Starts", late, "Moves the whole layer in time"),
            Line::pick("Accents", format!("hit {} of {}: {}", s.hit + 1, l.pattern.len(), level_name(l.pattern[s.hit])), PICK),
        ]
    }

    fn change(&mut self, row: usize, d: i32) {
        *self = self.fixed();
        let (beats, hit) = (self.beats, self.hit);
        let known = self.known();
        let l = &mut self.layers[self.layer];
        match row {
            0 => {
                let last = READY.len() as i32 - 1;
                *self = ready(&READY[known.map_or(0, |i| (i as i32 + d).clamp(0, last) as usize)]);
            }
            1 => {
                self.beats = add(beats, d, BEATS);
                // a longer cycle has new beats, not old ones again
                self.layers.iter_mut().filter(|l| l.hits == 0).for_each(|l| l.pattern.truncate(self.beats as usize));
            }
            2 => (self.layer, self.hit) = (add(self.layer as u32, d, 0..=COUNT as u32 - 1) as usize, 0),
            3 => l.on = !l.on,
            4 => {
                let hits = add(l.hits, d, 0..=MOST);
                if hits != l.hits {
                    (l.hits, l.pattern) = (hits, Vec::new());
                }
            }
            5 => {
                let all: Vec<Option<Sound>> = std::iter::once(None).chain(Sound::ALL.map(Some)).collect();
                l.sound = step(&all, l.sound, d);
            }
            6 => l.volume = add(l.volume, d * 10, 0..=150),
            7 => {
                let all: Vec<u32> = (0..beats).flat_map(|b| LATE.map(|x| b * 12 + x)).collect();
                l.late = step(&all, l.late, d);
            }
            8 => self.hit = add(hit as u32, d, 0..=l.pattern.len() as u32 - 1) as usize,
            _ => {}
        }
        *self = self.fixed();
    }

    fn press(&mut self, row: usize) -> After {
        *self = self.fixed();
        if row == 8 {
            let level = &mut self.layers[self.layer].pattern[self.hit];
            *level = softer(*level);
        }
        After::Stay
    }
}

impl Feature for Layers {
    fn title(&self) -> String {
        let s = self.fixed();
        if let Some(i) = s.known() {
            return READY[i].0.into();
        }
        let on: Vec<String> = s.layers.iter().filter(|l| l.on).map(|l| l.count(s.beats).to_string()).collect();
        if on.is_empty() { "All layers off".into() } else { on.join(" : ") }
    }

    fn program(&self, sound: Sound) -> Program {
        let s = self.fixed();
        let mut hits = Vec::new();
        for (i, l) in s.layers.iter().enumerate().filter(|(_, l)| l.on) {
            let sound = l.sound.unwrap_or(sound);
            for (j, level) in l.pattern.iter().enumerate() {
                if let Some(level) = level {
                    let (word, gain) = (l.word(sound, j, s.beats), l.volume as f32 / 100.0);
                    hits.push(Hit { word, gain, layer: i as u8, ..Hit::new(l.at(j, s.beats), sound, *level) });
                }
            }
        }
        Program::repeat(&Cycle::new(s.beats as f64, hits))
    }

    fn draw(&self, c: &mut Canvas, area: (f32, f32, f32, f32), look: &Look, now: &Now) {
        draw::draw(&self.fixed(), c, area, look, now);
    }
}
