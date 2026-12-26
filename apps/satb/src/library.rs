//! Song library: one JSON file per song in `<data>/satb/songs/`.

use crate::model::Score;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const SONGS_DIR: &str = "songs";
const EXT: &str = ".satb.json";

/// What the song library shows for one song.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SongInfo {
    /// File name inside the songs folder.
    pub file: String,
    pub title: String,
    pub created: u64,
    pub updated: u64,
}

/// Seconds since 1970 (UTC).
pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub fn songs_dir(data: &Path) -> PathBuf {
    data.join(SONGS_DIR)
}

pub fn load(path: &Path) -> Result<Score, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

/// Delete a song's file for good.
pub fn delete(data: &Path, file: &str) -> Result<(), String> {
    let path = songs_dir(data).join(file);
    std::fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))
}

/// All songs, most recently updated first. Files that do not parse are skipped.
pub fn list(data: &Path) -> Vec<SongInfo> {
    let Ok(dir) = std::fs::read_dir(songs_dir(data)) else { return Vec::new() };
    let mut out: Vec<SongInfo> = dir
        .flatten()
        .filter_map(|entry| {
            let file = entry.file_name().to_string_lossy().into_owned();
            if !file.ends_with(EXT) {
                return None;
            }
            match load(&entry.path()) {
                Ok(s) => Some(SongInfo { file, title: s.title, created: s.created, updated: s.updated }),
                Err(e) => {
                    log::warn!("skipping {file}: {e}");
                    None
                }
            }
        })
        .collect();
    out.sort_by(|a, b| b.updated.cmp(&a.updated).then_with(|| a.title.cmp(&b.title)));
    out
}

/// A file name that is not used yet, from the creation time.
pub fn new_file_name(data: &Path, created: u64) -> String {
    let dir = songs_dir(data);
    (0..)
        .map(|i| if i == 0 { format!("song-{created}{EXT}") } else { format!("song-{created}-{i}{EXT}") })
        .find(|name| !dir.join(name).exists())
        .unwrap()
}

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// "21 Dec 2026 14:05" in local time ("-" for unknown).
pub fn format_time(secs: u64) -> String {
    if secs == 0 {
        return "-".into();
    }
    let local = secs as i64 + local_offset(secs);
    let days = local.div_euclid(86_400);
    let rem = local.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!("{d} {} {y} {:02}:{:02}", MONTHS[(m - 1) as usize], rem / 3600, rem % 3600 / 60)
}

/// Seconds east of UTC for the local time zone at `secs`.
pub fn local_offset(secs: u64) -> i64 {
    let t = secs as libc::time_t;
    // SAFETY: localtime_r only writes the tm struct we pass, and t is a valid time_t.
    unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&t, &mut tm).is_null() {
            return 0;
        }
        tm.tm_gmtoff
    }
}

/// Year, month (1-12), day from days since 1970-01-01 (Howard Hinnant's algorithm).
pub fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(20_807), (2026, 12, 20));
        assert_eq!(civil_from_days(-1), (1969, 12, 31));
        assert_eq!(format_time(0), "-");
    }

}
