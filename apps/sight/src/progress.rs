//! Practice history. Every piece you rate becomes one line in `history.jsonl`, and lines are
//! only ever added. So a new version of the app, or a power cut, cannot lose what is there:
//! unknown fields are ignored, missing ones get a default, and unreadable lines are skipped but
//! left in the file. Levels are not stored apart; they follow from the lines.

use crate::music::MAX_LEVEL;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

pub const FILE: &str = "history.jsonl";

/// Answers to "How was it?", easiest first.
pub const RATINGS: [&str; 5] = ["Too easy", "Easy", "Just right", "Hard", "Too hard"];

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Entry {
    /// Seconds since 1970 (UTC).
    pub time: u64,
    /// What the level is kept for: "auto", "open", a position number, or "course".
    pub track: String,
    /// Level of the piece and level after it.
    pub level: f32,
    pub after: f32,
    /// 1 (too easy) to 5 (too hard); 0 = the level was set by hand, nothing was played.
    pub rating: u8,
    pub key: i8,
    pub minor: bool,
    pub meter: String,
    pub tempo: u32,
    pub key_changes: bool,
    /// Positions used, lowest first.
    pub positions: Vec<u8>,
    /// Bars read, counting every try, and the time it took.
    pub bars: u32,
    pub seconds: u32,
    pub tries: u32,
    /// Lessons of the course (track "course"): unit and step (from 1), and where to go on.
    pub unit: String,
    pub step: u8,
    pub next_unit: String,
    pub next_step: u8,
    /// The missed bars were marked (or there were none); without it, `missed` says nothing.
    pub marked: bool,
    /// Missed bars, from 0.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub missed: Vec<u16>,
    /// By tag (see `facts`): bars read that have it, and how many of those were missed.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub facts: BTreeMap<String, [u32; 2]>,
    /// Drills and tests: right answers, and how many there were.
    #[serde(skip_serializing_if = "is_zero")]
    pub right: u32,
    #[serde(skip_serializing_if = "is_zero")]
    pub of: u32,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

#[derive(Default)]
pub struct Progress {
    path: Option<PathBuf>,
    pub entries: Vec<Entry>,
    /// The last line could not be written.
    pub failed: bool,
}

/// Name of the track for a locked position.
pub fn track(position: Option<u8>) -> String {
    match position {
        None => "auto".into(),
        Some(0) => "open".into(),
        Some(p) => p.to_string(),
    }
}

/// Is it a track of free practice? Only those have a level.
pub fn is_free(track: &str) -> bool {
    matches!(track, "auto" | "open") || track.parse::<u8>().is_ok()
}

/// Day number in local time.
pub fn day(time: u64) -> i64 {
    (time as i64 + satb::library::local_offset(time)).div_euclid(86_400)
}

impl Progress {
    pub fn load(dir: &Path) -> Self {
        let path = dir.join(FILE);
        let bytes = std::fs::read(&path).unwrap_or_default();
        let mut entries = Vec::new();
        for line in String::from_utf8_lossy(&bytes).lines().filter(|l| !l.trim().is_empty()) {
            match serde_json::from_str::<Entry>(line) {
                Ok(e) => entries.push(e),
                Err(e) => log::warn!("{}: line skipped: {e}", path.display()),
            }
        }
        log::info!("{}: {} entries", path.display(), entries.len());
        Self { path: Some(path), entries, failed: false }
    }

    pub fn add(&mut self, e: Entry) {
        if let Some(path) = &self.path {
            let done = append(path, &e);
            if let Err(err) = &done {
                log::error!("{}: {err}", path.display());
            }
            self.failed = done.is_err();
        }
        self.entries.push(e);
    }

    /// Level of a track. A new track starts a bit below your best one.
    pub fn level(&self, track: &str) -> f32 {
        let last = self.entries.iter().rev().find(|e| e.track == track).map(|e| e.after);
        let best = self.tracks().values().fold(1.0f32, |a, &b| a.max(b));
        last.unwrap_or(best * 0.6).clamp(1.0, MAX_LEVEL as f32)
    }

    /// Current level of each track of free practice; other ones (course, drills) have none.
    pub fn tracks(&self) -> BTreeMap<String, f32> {
        self.entries.iter().filter(|e| is_free(&e.track)).map(|e| (e.track.clone(), e.after)).collect()
    }

    /// Level after rating a piece (rating 1 to 5).
    pub fn next_level(&self, track: &str, rating: u8) -> f32 {
        let now = self.level(track);
        // several "too easy" in a row: larger and larger steps, to find your level fast
        let easy = self.entries.iter().rev().filter(|e| e.track == track).take_while(|e| e.rating == 1).count();
        let step = match rating {
            1 => 2.0 + easy.min(2) as f32,
            2 => 1.0,
            3 => 0.4,
            4 => -0.5,
            _ => -1.5,
        };
        (now + step).clamp(1.0, MAX_LEVEL as f32)
    }

    /// Pieces that were played.
    pub fn pieces(&self) -> impl DoubleEndedIterator<Item = &Entry> {
        self.entries.iter().filter(|e| e.rating > 0)
    }

    /// Days in a row with practice, up to today (or yesterday, if not yet today).
    pub fn streak(&self, now: u64) -> u32 {
        let today = day(now);
        let mut days: Vec<i64> = self.pieces().map(|e| day(e.time)).filter(|&d| d <= today).collect();
        days.dedup();
        let mut want = if days.last() == Some(&today) { today } else { today - 1 };
        let mut n = 0;
        for d in days.into_iter().rev() {
            if d == want {
                n += 1;
                want -= 1;
            } else if d < want {
                break;
            }
        }
        n
    }

    /// Bars read on each of the last `n` days, today last.
    pub fn last_days(&self, now: u64, n: usize) -> Vec<u32> {
        let first = day(now) - n as i64 + 1;
        let mut out = vec![0; n];
        for e in self.pieces() {
            if let Some(x) = usize::try_from(day(e.time) - first).ok().and_then(|i| out.get_mut(i)) {
                *x += e.bars;
            }
        }
        out
    }
}

/// Add one line. If the last write was cut off, start on a new line, so only that one is lost.
fn append(path: &Path, e: &Entry) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut f = std::fs::OpenOptions::new().read(true).append(true).create(true).open(path)?;
    let mut line = serde_json::to_string(e)?;
    line.push('\n');
    if f.metadata()?.len() > 0 {
        let mut last = [0];
        f.seek(SeekFrom::End(-1))?;
        f.read_exact(&mut last)?;
        if last[0] != b'\n' {
            line.insert(0, '\n');
        }
    }
    f.write_all(line.as_bytes())?;
    f.sync_data()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sight-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn piece(track: &str, after: f32, rating: u8, time: u64) -> Entry {
        Entry { track: track.into(), level: 1.0, after, rating, time, bars: 8, ..Default::default() }
    }

    #[test]
    fn history_survives_other_versions_and_cut_lines() {
        let d = dir("history");
        std::fs::create_dir_all(&d).unwrap();
        // an old line without most fields, one from a newer version, and one cut off
        let old = "{\"time\":5,\"track\":\"auto\",\"after\":3.5,\"rating\":3}\n{\"time\":6,\"track\":\"5\",\"after\":7,\"rating\":2,\"new_field\":[1,2]}\n{\"time\":7,\"tra";
        std::fs::write(d.join(FILE), old).unwrap();
        let mut p = Progress::load(&d);
        assert_eq!(p.entries.len(), 2);
        assert_eq!((p.level("auto"), p.level("5")), (3.5, 7.0));
        p.add(piece("auto", 4.0, 3, 8));
        assert!(!p.failed);
        // nothing that was there has changed, and the new line is readable
        let text = std::fs::read_to_string(d.join(FILE)).unwrap();
        assert!(text.starts_with(old));
        let p = Progress::load(&d);
        assert_eq!((p.entries.len(), p.level("auto")), (3, 4.0));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn levels_follow_ratings() {
        let mut p = Progress::default();
        assert_eq!(p.level("auto"), 1.0);
        for want in [3.0, 6.0, 10.0, 14.0] {
            let after = p.next_level("auto", 1);
            assert_eq!(after, want);
            p.add(piece("auto", after, 1, 0));
        }
        assert_eq!((p.next_level("auto", 3), p.next_level("auto", 5)), (14.4, 12.5));
        assert!((p.level("7") - 8.4).abs() < 1e-4, "a new position starts lower");
        p.add(piece("auto", 1.0, 0, 0));
        assert_eq!(p.next_level("auto", 5), 1.0);
    }

    #[test]
    fn days() {
        let mut p = Progress::default();
        let d = 86_400;
        let now = 1_000 * d + 40_000;
        assert_eq!(p.streak(now), 0);
        for t in [now - 4 * d, now - 2 * d, now - d, now - d] {
            p.add(piece("auto", 1.0, 3, t));
        }
        assert_eq!(p.streak(now), 2);
        p.add(piece("auto", 1.0, 3, now));
        assert_eq!(p.streak(now), 3);
        assert_eq!(p.last_days(now, 5), [8, 0, 8, 16, 8]);
    }
}
