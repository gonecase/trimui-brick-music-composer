//! The sounds of the clicks, ready to play.

use crate::engine::SharedEngine;
use crate::program::Level;
use brick_audio::SAMPLE_RATE;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sound {
    #[default]
    Click,
    Wood,
    Beep,
    Claves,
    /// Says "1 e & a".
    Count,
    /// Says "tha ka dhi mi".
    Konnakol,
}

impl Sound {
    pub const ALL: [Sound; 6] = [Sound::Click, Sound::Wood, Sound::Beep, Sound::Claves, Sound::Count, Sound::Konnakol];

    pub fn name(self) -> &'static str {
        match self {
            Sound::Click => "click",
            Sound::Wood => "woodblock",
            Sound::Beep => "beep",
            Sound::Claves => "claves",
            Sound::Count => "1 e & a",
            Sound::Konnakol => "konnakol",
        }
    }

    pub fn speaks(self) -> bool {
        matches!(self, Sound::Count | Sound::Konnakol)
    }
}

/// All sounds as samples.
pub struct Bank {
    made: HashMap<(Sound, u8), Arc<[f32]>>,
    /// Recordings of words, by number (see `words`).
    pub words: HashMap<u8, Arc<[f32]>>,
}

impl Default for Bank {
    fn default() -> Self {
        Self::new()
    }
}

impl Bank {
    pub fn new() -> Self {
        let mut made = HashMap::new();
        for s in Sound::ALL.into_iter().filter(|s| !s.speaks()) {
            for level in [Level::Accent, Level::Normal, Level::Soft] {
                made.insert((s, level as u8), make(s, level).into());
            }
        }
        Self { made, words: HashMap::new() }
    }

    /// Samples of a sound, and if it is a word. Claves stand in for words that nobody recorded.
    pub fn get(&self, sound: Sound, level: Level, word: u8) -> Option<(Arc<[f32]>, bool)> {
        if sound.speaks() {
            if let Some(w) = self.words.get(&word) {
                return Some((w.clone(), true));
            }
        }
        let sound = if sound.speaks() { Sound::Claves } else { sound };
        self.made.get(&(sound, level as u8)).map(|d| (d.clone(), false))
    }

    /// The voice for a sound is there.
    pub fn has_voice(&self, sound: Sound) -> bool {
        let first = if sound == Sound::Konnakol { "tha" } else { "one" };
        self.words.contains_key(&crate::words::word(first))
    }
}

fn make(sound: Sound, level: Level) -> Vec<f32> {
    let up = level == Level::Accent;
    let n = SAMPLE_RATE as usize / 5;
    let mut noise = 0x1234_5678u32;
    (0..n)
        .map(|i| {
            let t = i as f32 / SAMPLE_RATE as f32;
            let tone = |hz: f32| (TAU * hz * t).sin();
            let v = match sound {
                Sound::Wood => {
                    let hz = if up { 1250.0 } else { 900.0 };
                    (tone(hz) + 0.5 * tone(hz * 2.76)) * (-t * 70.0).exp()
                }
                Sound::Beep => {
                    let hz = if up { 1320.0 } else { 880.0 };
                    tone(hz) * (t / 0.002).min(1.0) * (-t * 35.0).exp()
                }
                Sound::Claves => {
                    let hz = if up { 2900.0 } else { 2500.0 };
                    tone(hz) * (-t * 55.0).exp()
                }
                _ => {
                    noise ^= noise << 13;
                    noise ^= noise >> 17;
                    noise ^= noise << 5;
                    let hiss = noise as f32 / u32::MAX as f32 * 2.0 - 1.0;
                    0.5 * hiss * (-t * 900.0).exp() + tone(if up { 2600.0 } else { 2000.0 }) * (-t * 160.0).exp()
                }
            };
            // no step at the end
            let end = ((n - i) as f32 / 480.0).min(1.0);
            v * end * 0.5
        })
        .collect()
}

/// Load recordings in the background.
pub fn load(_engine: SharedEngine) {}
