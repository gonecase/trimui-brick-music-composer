//! Recordings that replace made sounds: `tanpura-C3.wav` (single plucks) and `voice/<word>.wav`.
//! A computer voice in `voice-computer/` speaks the words that nobody recorded.

use super::wave::{loudness, pitch, read, resample, Wave};
use crate::drone::strings::Recording;
use crate::engine::SharedEngine;
use crate::words::{word, WORDS};
use brick_audio::SAMPLE_RATE;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// More plucks than this only fill the memory.
const PLUCKS: usize = 12;
/// Loudness and highest peak of a word; the clicks have the same loudness.
const LEVEL: f32 = 0.1;
const PEAK: f32 = 0.8;
/// Seconds of a word at most.
const WORD: f32 = 1.5;

/// Load recordings in the background.
pub fn load(engine: SharedEngine) {
    let data = std::env::var_os("MZ_DATA").map(PathBuf::from).unwrap_or_else(|| "data".into());
    // beside the app on the device, in the project on the desktop; the user's own ones win
    let places = ["sounds".into(), "assets/metronome".into(), data.join("metronome/sounds")];
    let run = move || {
        load_from(&engine, &places);
        engine.lock().unwrap_or_else(|e| e.into_inner()).drone.early = true;
    };
    if let Err(e) = std::thread::Builder::new().name("sounds".into()).spawn(run) {
        log::error!("no recordings: {e}");
    }
}

/// Load what is in these folders; a later folder goes before an earlier one.
pub fn load_from(engine: &SharedEngine, places: &[PathBuf]) {
    let found = |path: &Path, what: Result<(), String>| match what {
        Ok(()) => log::info!("{}", path.display()),
        Err(e) => log::warn!("{} skipped: {e}", path.display()),
    };
    let mut words = Vec::new();
    for w in WORDS {
        let files = ["voice", "voice-computer"].into_iter().flat_map(|d| places.iter().rev().map(move |p| p.join(d).join(format!("{w}.wav"))));
        for path in files.filter(|p| p.exists()) {
            let got = read(&path).and_then(|wave| speech(&wave)).map(|data| words.push((word(w), Arc::from(data))));
            let good = got.is_ok();
            found(&path, got);
            if good {
                break;
            }
        }
    }
    let mut plucks = Vec::new();
    for dir in places.iter().rev() {
        let mut files: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|f| f.path()).collect();
        files.sort();
        for path in files {
            let Some(name) = path.file_name().and_then(|n| n.to_str()).map(str::to_lowercase) else { continue };
            let Some(name) = name.strip_prefix("tanpura-").and_then(|n| n.strip_suffix(".wav")) else { continue };
            if plucks.len() < PLUCKS {
                let got = note(name).ok_or("no note in the name, such as C3 or F#2".into());
                found(&path, got.and_then(|midi| read(&path).map(|wave| plucks.push(string(&wave, midi)))));
            }
        }
        // do not mix different instruments
        if !plucks.is_empty() {
            break;
        }
    }
    // all the work is done, so the sound waits for a moment only
    let mut e = engine.lock().unwrap_or_else(|e| e.into_inner());
    e.bank.words.extend(words);
    if !plucks.is_empty() {
        e.drone.use_recordings(plucks);
    }
}

/// MIDI number of a name such as "c3", "f#2", "bb2-soft"; C3 is 48.
fn note(name: &str) -> Option<u8> {
    let mut c = name.chars().peekable();
    let base = [9, 11, 0, 2, 4, 5, 7][(c.next()? as usize).checked_sub('a' as usize).filter(|i| *i < 7)?];
    let sharp = match c.peek()? {
        '#' | 's' | '\u{266F}' => 1,
        'b' | '\u{266D}' => -1,
        _ => 0,
    };
    if sharp != 0 {
        c.next();
    }
    let octave = c.next()?.to_digit(10)? as i32;
    // "c33" is a mistake, "c3-2" is the second one
    if c.next().is_some_and(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    u8::try_from(12 + octave * 12 + base + sharp).ok().filter(|n| (24..=84).contains(n))
}

/// First and last sample that belong to the sound, by its loudness in steps of a millisecond.
fn ends(w: &Wave, start: f32, end: f32) -> (usize, usize) {
    let step = (w.rate as usize / 1000).max(1);
    let loud: Vec<f32> = w.data.chunks(step).map(|c| (c.iter().map(|s| s * s).sum::<f32>() / c.len() as f32).sqrt()).collect();
    let most = loud.iter().fold(0.0f32, |a, b| a.max(*b));
    // two in a row, so that a tick of the switch is not the start
    let first = loud.windows(2).position(|l| l[0].min(l[1]) > most * start).unwrap_or(0);
    let last = loud.iter().rposition(|l| *l > most * end).unwrap_or(loud.len());
    (first * step, ((last + 1) * step).min(w.data.len()))
}

/// Remove a constant shift, which would click at the ends.
fn centre(data: &[f32]) -> Vec<f32> {
    let mean = data.iter().sum::<f32>() / data.len().max(1) as f32;
    data.iter().map(|s| s - mean).collect()
}

fn fade_ends(data: &mut [f32], rise: usize, fall: usize) {
    let n = data.len();
    for (i, s) in data.iter_mut().enumerate() {
        *s *= (i as f32 / rise as f32).min((n - 1 - i) as f32 / fall as f32).min(1.0);
    }
}

fn speech(w: &Wave) -> Result<Vec<f32>, String> {
    let w = Wave { rate: w.rate, data: centre(&w.data) };
    let (from, to) = ends(&w, 0.05, 0.01);
    let from = from.saturating_sub(w.rate as usize / 500);
    let ms = |n: usize| n * SAMPLE_RATE as usize / 1000;
    let mut out = resample(&w.data[from..to], w.rate as f64 / SAMPLE_RATE as f64, (WORD * SAMPLE_RATE as f32) as usize);
    if out.len() < ms(30) {
        return Err("too short for a word".into());
    }
    fade_ends(&mut out, ms(2), ms(12));
    let peak = out.iter().fold(0.0f32, |p, s| p.max(s.abs()));
    let gain = (LEVEL / loudness(&out, 0.05).max(1e-6)).min(PEAK / peak.max(1e-6));
    out.iter_mut().for_each(|s| *s *= gain);
    Ok(out)
}

fn string(w: &Wave, midi: u8) -> Recording {
    let w = Wave { rate: w.rate, data: centre(&w.data) };
    let (from, to) = ends(&w, 0.05, 0.001);
    let mut data = w.data[from.saturating_sub(w.rate as usize / 200)..to].to_vec();
    fade_ends(&mut data, w.rate as usize / 300, w.rate as usize / 5);
    // the name says the note, the sound says how well it was tuned
    let named = 440.0 * 2f64.powf((midi as f64 - 69.0) / 12.0) / w.rate as f64;
    Recording { midi, pitch: pitch(&data, named).unwrap_or(named), data }
}

#[cfg(test)]
mod tests {
    use super::note;

    #[test]
    fn names_of_notes() {
        assert_eq!(["c3", "f#2", "bb2-soft", "gs2-2", "a4"].map(note), [Some(48), Some(42), Some(46), Some(44), Some(69)]);
        assert_eq!(["", "c", "h3", "c33", "c#", "\u{e9}3"].map(note), [None; 6]);
    }
}
