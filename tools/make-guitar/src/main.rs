//! Cuts the University of Iowa guitar recordings (one file per string and range, notes a
//! semitone apart) into single notes and writes the sample pack that the app plays.
//!
//!   cargo run --release -p make-guitar -- <folder with Guitar.mf.*.aif> assets/instruments/nylon.pack
//!
//! Pack, little endian: "MZPACK1\0", rate u32, note count u32, then per note: string u8 (0 = low
//! E), midi u8, two zero bytes, cents f32 (tuning error), gain f32, first sample u32, length
//! u32; then all samples as i16; then a u32 checksum of everything before it (FNV-1a).

use std::f64::consts::TAU;

/// Loudness of the recordings to use, best first. Later ones fill in for notes that were spoiled
/// by a noise; all notes are brought to the same level.
const LAYERS: [&str; 3] = ["mf", "ff", "pp"];
/// Longest note kept, in seconds.
const MAX_SECS: f64 = 4.8;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [dir, out] = &args[..] else {
        eprintln!("usage: make-guitar <folder with .aif files> <output.pack>");
        std::process::exit(2);
    };
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .expect("input folder")
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("Guitar.") && n.ends_with(".aif"))
        .collect();
    let layer = |n: &str| LAYERS.iter().position(|l| n.split('.').nth(1) == Some(l)).expect("layer");
    names.sort_by_key(|n| (layer(n), n.clone()));

    let mut notes: Vec<Note> = Vec::new();
    let mut rate = 0;
    for name in &names {
        let parts: Vec<&str> = name.split('.').collect();
        let string = ["sulE", "sulA", "sulD", "sulG", "sulB", "sul_E"].iter().position(|s| *s == parts[2]).expect("string") as u8;
        let (lo, hi) = range(parts[3]);
        let (r, x) = read_aiff(&std::fs::read(format!("{dir}/{name}")).unwrap());
        rate = r;
        let sounds: Vec<(Vec<f64>, u8)> = split(&x, r as f64, note_hz(lo))
            .into_iter()
            .map(|s| {
                let p = pitch(&s, r as f64, lo, hi);
                (s, p)
            })
            .collect();
        println!("{name}: {} sounds, {} notes expected", sounds.len(), hi - lo + 1);
        for midi in lo..=hi {
            if notes.iter().any(|n| (n.string, n.midi) == (string, midi)) {
                continue;
            }
            // the first take without a problem
            for (sound, _) in sounds.iter().filter(|s| s.1 == midi) {
                match problem(sound, r as f64) {
                    Some(why) => println!("  {midi} take left out: {why}"),
                    None => {
                        let n = cut(sound, r as f64, string, midi);
                        if (-60.0..=20.0).contains(&n.cents) {
                            notes.push(n);
                            break;
                        }
                        println!("  {midi} take left out: out of tune");
                    }
                }
            }
        }
    }
    notes.sort_by_key(|n| (n.string, n.midi));
    write(out, rate, &notes);
}

struct Note {
    string: u8,
    midi: u8,
    cents: f32,
    gain: f32,
    data: Vec<i16>,
}

/// "E2B2" -> (40, 47)
fn range(s: &str) -> (u8, u8) {
    let split = s.char_indices().skip(1).find(|(_, c)| c.is_ascii_uppercase()).map(|(i, _)| i);
    let (a, b) = s.split_at(split.unwrap_or(s.len()));
    let midi = |s: &str| {
        let pc = [9, 11, 0, 2, 4, 5, 7][(s.as_bytes()[0] - b'A') as usize];
        let flat = i32::from(s.as_bytes()[1] == b'b');
        let octave = s[s.len() - 1..].parse::<i32>().unwrap();
        (12 * (octave + 1) + pc - flat) as u8
    };
    (midi(a), midi(if b.is_empty() { a } else { b }))
}

/// 16-bit mono AIFF.
fn read_aiff(b: &[u8]) -> (u32, Vec<f64>) {
    let be32 = |i: usize| u32::from_be_bytes(b[i..i + 4].try_into().unwrap());
    let (mut i, mut rate) = (12, 0);
    while i + 8 <= b.len() {
        let len = be32(i + 4) as usize;
        match &b[i..i + 4] {
            b"COMM" => {
                assert_eq!((b[i + 9], b[i + 15]), (1, 16), "mono, 16 bits");
                // 80-bit float: exponent, then the top of the mantissa
                let exp = u16::from_be_bytes([b[i + 16], b[i + 17]]) as i32 - 16383;
                rate = be32(i + 18) >> (31 - exp);
            }
            b"SSND" => {
                let data = &b[i + 16..(i + 8 + len).min(b.len())];
                return (rate, data.chunks_exact(2).map(|s| i16::from_be_bytes([s[0], s[1]]) as f64 / 32768.0).collect());
            }
            _ => {}
        }
        i += 8 + len + len % 2;
    }
    panic!("no sound data");
}

fn rms(x: &[f64]) -> f64 {
    (x.iter().map(|v| v * v).sum::<f64>() / x.len().max(1) as f64).sqrt()
}

/// The recordings have silence between the notes: cut there. Each part starts just before its
/// attack.
fn split(x: &[f64], rate: f64, lowest_hz: f64) -> Vec<Vec<f64>> {
    let hop = (rate * 0.02) as usize;
    let mut out = Vec::new();
    let mut start = None;
    for i in 0..=x.len() / hop {
        let silent = i * hop >= x.len() || rms(&x[i * hop..((i + 1) * hop).min(x.len())]) < 1.2e-4;
        match (silent, start) {
            (false, None) => start = Some(i * hop),
            (true, Some(a)) => {
                let part = remove_rumble(&x[a..(i * hop).min(x.len())], rate, (lowest_hz * 0.75).min(85.0));
                start = None;
                if part.len() as f64 > rate {
                    let peak = part[..(rate * 0.3) as usize].iter().fold(0.0f64, |m, v| m.max(v.abs()));
                    let first = part.iter().position(|v| v.abs() > peak / 20.0).unwrap_or(0);
                    out.push(part[first.saturating_sub((rate * 0.003) as usize)..].to_vec());
                }
            }
            _ => {}
        }
    }
    out
}

/// The recordings have a loud rumble below the notes: 8th-order Butterworth high-pass.
fn remove_rumble(x: &[f64], rate: f64, hz: f64) -> Vec<f64> {
    let mut y = x.to_vec();
    let (sin, cos) = (TAU * hz / rate).sin_cos();
    for q in [0.5098, 0.6013, 0.9, 2.5629] {
        let alpha = sin / (2.0 * q);
        let (b, a0) = ((1.0 + cos) / 2.0, 1.0 + alpha);
        let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0);
        for v in &mut y {
            let out = (b * *v - 2.0 * b * x1 + b * x2 + 2.0 * cos * y1 - (1.0 - alpha) * y2) / a0;
            (x2, x1, y2, y1) = (x1, *v, y1, out);
            *v = out;
        }
    }
    y
}

/// Bumps and other noises: a plucked note is never louder later than at its start.
fn problem(x: &[f64], rate: f64) -> Option<String> {
    let at = |s: f64| ((s * rate) as usize).min(x.len());
    let start = rms(&x[..at(0.3)]);
    let later = x[at(0.4)..at(MAX_SECS)].chunks(at(0.05)).map(rms).fold(0.0, f64::max);
    if (x.len() as f64) < rate * 1.5 {
        Some("too short".into())
    } else if later > 1.4 * start {
        Some(format!("a noise {:.0} dB louder than the start", 20.0 * (later / start).log10()))
    } else {
        None
    }
}

/// Strength of frequency `hz` in x.
fn strength(x: &[f64], rate: f64, hz: f64) -> f64 {
    let c = 2.0 * (TAU * hz / rate).cos();
    let (mut a, mut b) = (0.0, 0.0);
    let n = x.len() as f64;
    for (i, v) in x.iter().enumerate() {
        let w = 0.5 - 0.5 * (TAU * i as f64 / n).cos();
        let s = v * w + c * a - b;
        b = a;
        a = s;
    }
    (a * a + b * b - c * a * b).max(0.0).sqrt()
}

fn note_hz(midi: u8) -> f64 {
    440.0 * 2f64.powf((midi as f64 - 69.0) / 12.0)
}

/// The note from lo - 1 to hi + 1 that a sound has.
fn pitch(x: &[f64], rate: f64, lo: u8, hi: u8) -> u8 {
    let at = |s: f64| ((s * rate) as usize).min(x.len());
    let part = &x[at(0.1)..at(0.6)];
    // the guitar is about 20 cents flat
    let score = |m: u8| {
        [-40.0, -20.0, 0.0].iter().map(|c| (1..=3).map(|h| strength(part, rate, h as f64 * note_hz(m) * 2f64.powf(c / 1200.0))).sum::<f64>()).fold(0.0, f64::max)
    };
    (lo - 1..=hi + 1).max_by(|&a, &b| score(a).total_cmp(&score(b))).unwrap()
}

fn cut(x: &[f64], rate: f64, string: u8, midi: u8) -> Note {
    let at = |s: f64| ((s * rate) as usize).min(x.len());
    let hz = note_hz(midi);
    let part = &x[at(0.1)..at(0.9)];
    let score = |cents: f64| (1..=3).map(|h| strength(part, rate, h as f64 * hz * 2f64.powf(cents / 1200.0))).sum::<f64>();
    let best = |from: i32, to: i32, step: usize| (from..=to).step_by(step).max_by(|&a, &b| score(a as f64).total_cmp(&score(b as f64))).unwrap();
    let coarse = best(-160, 160, 10);
    let cents = best(coarse - 9, coarse + 9, 1);

    let loud = rms(&x[..at(0.4)]);
    // keep until 50 dB below the start, then fade out
    let win = at(0.05);
    let quiet = x.chunks(win).position(|c| rms(c) < loud * 0.00316).map_or(x.len(), |i| i * win);
    let len = quiet.max(at(0.5)).min(at(MAX_SECS)).min(x.len());
    let fade = (rate * 0.25).min(len as f64 / 3.0);
    let peak = x[..len].iter().fold(0.0f64, |m, v| m.max(v.abs()));
    let data: Vec<i16> = x[..len]
        .iter()
        .enumerate()
        .map(|(i, v)| (v / peak * 32000.0 * ((len - i) as f64 / fade).min(1.0) * (i as f64 / (rate * 0.001)).min(1.0)).round() as i16)
        .collect();
    // equal loudness for all notes
    let gain = (0.2 * peak / loud) as f32;
    println!("  {midi} cents {cents:4} secs {:.2} level {:.1} dB peak/rms {:.1}", len as f64 / rate, 20.0 * loud.log10(), peak / loud);
    Note { string, midi, cents: cents as f32, gain, data }
}

fn write(out: &str, rate: u32, notes: &[Note]) {
    let mut b = b"MZPACK1\0".to_vec();
    b.extend(rate.to_le_bytes());
    b.extend((notes.len() as u32).to_le_bytes());
    let mut first = 0u32;
    for n in notes {
        b.extend([n.string, n.midi, 0, 0]);
        b.extend(n.cents.to_le_bytes());
        b.extend(n.gain.to_le_bytes());
        b.extend(first.to_le_bytes());
        b.extend((n.data.len() as u32).to_le_bytes());
        first += n.data.len() as u32;
    }
    for s in notes.iter().flat_map(|n| &n.data) {
        b.extend(s.to_le_bytes());
    }
    let sum = b.iter().fold(0x811c_9dc5u32, |h, &v| (h ^ v as u32).wrapping_mul(0x0100_0193));
    b.extend(sum.to_le_bytes());
    std::fs::write(out, &b).expect("write");
    for (string, open) in [40, 45, 50, 55, 59, 64].iter().enumerate() {
        let has: Vec<String> = notes.iter().filter(|n| n.string as usize == string).map(|n| (n.midi - open).to_string()).collect();
        println!("string {string}, frets: {}", has.join(" "));
    }
    println!("{} notes, {:.1} MB", notes.len(), b.len() as f64 / 1e6);
}
