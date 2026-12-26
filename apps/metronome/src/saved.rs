//! Setups that were saved on purpose. They never open by themselves.

use crate::app::Mode;
use crate::beat::Beat;
use crate::layers::Layers;
use crate::phrase::Phrase;
use crate::practice::Practice;
use crate::tala::Tala;
use serde::{Deserialize, Serialize};
use std::path::Path;

const FILE: &str = "saved.json";

/// Everything but the sounds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Setup {
    pub name: String,
    pub mode: Mode,
    pub bpm: u32,
    pub beat: Beat,
    pub layers: Layers,
    pub tala: Tala,
    pub phrase: Phrase,
    pub practice: Practice,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            name: String::new(),
            mode: Mode::Plain,
            bpm: 60,
            beat: Beat::default(),
            layers: Layers::default(),
            tala: Tala::default(),
            phrase: Phrase::default(),
            practice: Practice::default(),
        }
    }
}

/// The saved setups. A damaged file is put aside, not overwritten.
pub fn load(dir: &Path) -> Vec<Setup> {
    let path = dir.join(FILE);
    let Ok(s) = std::fs::read_to_string(&path) else { return Vec::new() };
    serde_json::from_str(&s).unwrap_or_else(|e| {
        log::error!("{}: {e}", path.display());
        let _ = std::fs::rename(&path, dir.join("saved.damaged.json"));
        Vec::new()
    })
}

pub fn store(dir: &Path, all: &[Setup]) -> std::io::Result<()> {
    write(dir, FILE, &serde_json::to_string_pretty(all)?)
}

/// Write next to it, then rename: never half a file.
pub fn write(dir: &Path, name: &str, text: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!("{name}.tmp"));
    std::fs::write(&tmp, text)?;
    std::fs::rename(tmp, dir.join(name))
}
