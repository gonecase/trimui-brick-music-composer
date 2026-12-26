//! Setups that were saved on purpose. They never open by themselves.

use crate::app::Mode;
use crate::beat::Beat;
use crate::layers::Layers;
use crate::phrase::Phrase;
use crate::practice::Practice;
use crate::tala::Tala;
use serde::{Deserialize, Serialize};
use std::io::Write;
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

/// The setup of the last session, to go back to on purpose.
const LAST: &str = "last.json";

/// "Slow and fast" was once a part of the phrase.
fn moved(mut v: serde_json::Value) -> serde_json::Value {
    let old = |key| v["phrase"].get(key).cloned();
    if let (Some(parts), Some(blocks), None) = (old("parts"), old("blocks"), v["practice"].get("parts")) {
        if v["practice"].is_object() {
            (v["practice"]["parts"], v["practice"]["blocks"]) = (parts, blocks);
        }
    }
    v
}

fn parse(text: &str) -> Option<(Vec<Setup>, bool)> {
    let all: Vec<serde_json::Value> = serde_json::from_str(text).ok()?;
    let n = all.len();
    let good: Vec<Setup> = all.into_iter().filter_map(|v| serde_json::from_value(moved(v)).ok()).collect();
    let whole = good.len() == n;
    Some((good, whole))
}

/// The saved setups, and false if some could not be read. Then a copy of the file is put aside.
pub fn load(dir: &Path) -> (Vec<Setup>, bool) {
    let path = dir.join(FILE);
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (Vec::new(), true),
        Err(e) => {
            log::error!("{}: {e}", path.display());
            Vec::new()
        }
    };
    let (good, whole) = parse(&String::from_utf8_lossy(&bytes)).unwrap_or_default();
    // a wrong byte inside a name still reads, but the file is not what was written
    if whole && std::str::from_utf8(&bytes).is_ok() {
        return (good, true);
    }
    let aside = (1..).map(|n| dir.join(format!("saved.damaged-{n}.json"))).find(|p| !p.exists());
    if let Some(aside) = aside {
        log::error!("{} is damaged; {} setups read, kept as {}", path.display(), good.len(), aside.display());
        if let Err(e) = std::fs::rename(&path, &aside) {
            log::error!("{e}");
        } else if !good.is_empty() {
            let _ = store(dir, &good);
        }
    }
    (good, false)
}

pub fn load_last(dir: &Path) -> Option<Setup> {
    let v = serde_json::from_str(&std::fs::read_to_string(dir.join(LAST)).ok()?).ok()?;
    serde_json::from_value(moved(v)).ok()
}

pub fn store_last(dir: &Path, s: &Setup) -> std::io::Result<()> {
    write(dir, LAST, &serde_json::to_string_pretty(s)?)
}

pub fn store(dir: &Path, all: &[Setup]) -> std::io::Result<()> {
    write(dir, FILE, &serde_json::to_string_pretty(all)?)
}

/// Write next to it, then rename: never half a file.
pub fn write(dir: &Path, name: &str, text: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!("{name}.tmp"));
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(text.as_bytes())?;
    // on the card before the old one goes
    f.sync_all()?;
    std::fs::rename(tmp, dir.join(name))
}
