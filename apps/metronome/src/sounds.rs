//! The sounds of the clicks, ready to play.

mod clicks;
mod load;
pub mod wave;

pub use load::{load, load_from};

use crate::program::Level;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sound {
    #[default]
    Click,
    Wood,
    Beep,
    Claves,
    /// A stick on the edge of a drum.
    Rim,
    Shaker,
    /// The strokes dhin, nam and ta.
    Mridangam,
    /// Says "1 e & a".
    Count,
    /// Says "tha ka dhi mi".
    Konnakol,
}

impl Sound {
    pub const ALL: [Sound; 9] = [
        Sound::Click,
        Sound::Wood,
        Sound::Beep,
        Sound::Claves,
        Sound::Rim,
        Sound::Shaker,
        Sound::Mridangam,
        Sound::Count,
        Sound::Konnakol,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Sound::Click => "click",
            Sound::Wood => "woodblock",
            Sound::Beep => "beep",
            Sound::Claves => "claves",
            Sound::Rim => "rim",
            Sound::Shaker => "shaker",
            Sound::Mridangam => "mridangam",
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
                made.insert((s, level as u8), clicks::make(s, level).into());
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
