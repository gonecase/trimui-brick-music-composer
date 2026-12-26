//! The drone, the clicks and the loading of recordings. Writes what it hears to target/sounds/.

use brick_audio::{Source, SAMPLE_RATE};
use metronome::drone::{Drone, First};
use metronome::engine::Engine;
use metronome::program::{Hit, Level, Program, Segment};
use metronome::sounds::wave::{self, loudness, pitch};
use metronome::sounds::{load_from, Bank, Sound};
use metronome::words::word;
use std::f32::consts::TAU;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

const RATE: usize = SAMPLE_RATE as usize;

fn wav(channels: u16, bits: u16, float: bool, rate: u32, body: &[u8]) -> Vec<u8> {
    let frame = channels * bits / 8;
    let mut b = b"RIFF".to_vec();
    b.extend((36 + body.len() as u32).to_le_bytes());
    b.extend(b"WAVEfmt \x10\0\0\0");
    b.extend([if float { 3u16 } else { 1 }, channels].map(u16::to_le_bytes).concat());
    b.extend([rate, rate * frame as u32].map(u32::to_le_bytes).concat());
    b.extend([frame, bits].map(u16::to_le_bytes).concat());
    b.extend(b"data");
    b.extend((body.len() as u32).to_le_bytes());
    b.extend(body);
    b
}

fn wav16(channels: u16, rate: u32, x: &[f32]) -> Vec<u8> {
    wav(channels, 16, false, rate, &x.iter().flat_map(|s| ((s * 32767.0) as i16).to_le_bytes()).collect::<Vec<_>>())
}

fn save(name: &str, channels: u16, x: &[f32]) {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/sounds");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(format!("{name}.wav")), wav16(channels, SAMPLE_RATE, x)).unwrap();
}

fn drone(sa: u8, round: f32) -> Drone {
    let mut d = Drone::new();
    (d.set.sa, d.set.round, d.live) = (sa, round, true);
    d.wait_ready();
    d
}

/// Both sides as one.
fn mono(d: &mut Drone, secs: f32) -> Vec<f32> {
    let mut out = vec![0.0; (secs * RATE as f32) as usize * 2];
    d.render(&mut out);
    out.chunks(2).map(|f| (f[0] + f[1]) / 2.0).collect()
}

/// Strength of a tone in a stretch of sound.
fn tone(x: &[f32], hz: f32) -> f32 {
    let sum = x.iter().enumerate().fold((0.0, 0.0), |(re, im), (i, s)| {
        let w = s * (0.5 - 0.5 * (TAU * i as f32 / x.len() as f32).cos());
        let (a, b) = ((hz as f64 * i as f64 / RATE as f64).fract() as f32 * TAU).sin_cos();
        (re + w * b, im + w * a)
    });
    sum.0.hypot(sum.1) / x.len() as f32 * 4.0
}

/// Largest second difference: high at a click, low in a smooth sound.
fn roughest(x: &[f32]) -> f32 {
    x.windows(3).map(|w| (w[0] - 2.0 * w[1] + w[2]).abs()).fold(0.0, f32::max)
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|s| s * s).sum::<f32>() / x.len() as f32).sqrt()
}

#[test]
fn overtones_bloom_one_after_the_other() {
    // slow round: the first string is alone for almost two seconds
    let x = mono(&mut drone(48, 8.0), 1.9);
    let hz = 440.0 * 2f32.powf((43.0 - 69.0) / 12.0);
    // time of the loudest moment of a group of overtones
    let peak = |from: usize, to: usize| {
        let at = |i: usize| (from..=to).map(|h| tone(&x[i * 2400..][..4800], hz * h as f32).powi(2)).sum::<f32>();
        (0..36).max_by(|a, b| at(*a).total_cmp(&at(*b))).unwrap() as f32 * 0.05
    };
    let (high, middle, low) = (peak(24, 32), peak(12, 17), peak(6, 9));
    println!("bloom: overtones 24-32 at {high:.2} s, 12-17 at {middle:.2} s, 6-9 at {low:.2} s");
    assert!(high >= 0.1 && high < middle && middle < low, "{high} {middle} {low}");
}

#[test]
fn in_tune_and_heard_on_a_small_speaker() {
    for sa in [41, 48, 60] {
        let mut d = drone(sa, 8.0);
        let x = mono(&mut d, 1.9);
        let want = 440.0 * 2f64.powf((sa as f64 - 5.0 - 69.0) / 12.0) / RATE as f64;
        // a string is a little sharp just after the pluck, a real one too
        let cents = 1200.0 * (pitch(&x[RATE * 3 / 5..], want).unwrap() / want).log2();
        let whole = mono(&mut d, 16.0);
        // `loudness` leaves out what is below 300 Hz
        let (all, high) = (rms(&whole), loudness(&whole, 16.0));
        println!("Sa {sa}: {cents:+.1} cents, rms {all:.3}, above 300 Hz {high:.3}");
        assert!(cents.abs() < 4.0, "Sa {sa}: {cents}");
        assert!(high > 0.02 && high > all * 0.4, "Sa {sa}: {high} of {all}");
    }
}

#[test]
fn settings_change_without_clicks() {
    let mut d = drone(48, 2.0);
    let steady = roughest(&mono(&mut d, 6.0));
    let mut x = Vec::new();
    // strings take long to make without optimization
    for i in 0..if cfg!(debug_assertions) { 4 } else { 12 } {
        match i % 4 {
            0 => d.set.sa = 45 + i,
            1 => d.set.cents = i as i32 * 5 - 30,
            2 => d.set.first = [First::Pa, First::Ma, First::Ni][i as usize / 4],
            _ => (d.set.round, d.set.volume) = (2.0 + i as f32 / 2.0, 40 + i as u32 * 5),
        }
        x.extend(mono(&mut d, 0.1));
        d.wait_ready();
        x.extend(mono(&mut d, 0.5));
    }
    d.live = false;
    x.extend(mono(&mut d, 1.5));
    assert!(x[x.len() - 100..].iter().all(|s| *s == 0.0), "fades out to silence");
    d.live = true;
    x.extend(mono(&mut d, 1.0));
    println!("roughest: steady {steady:.4}, changing {:.4}", roughest(&x));
    assert!(roughest(&x) < steady * 1.6);
    save("tanpura-changes", 1, &x);
}

#[test]
fn plays_on_for_ten_minutes() {
    let mut d = drone(48, 4.0);
    let minutes = if cfg!(debug_assertions) { 1 } else { 10 };
    let mut out = vec![0.0; RATE * 2 * 4];
    let start = std::time::Instant::now();
    let (mut quiet, mut loud, mut peak, mut shift, mut rounds) = (1.0f32, 0.0f32, 0.0f32, 0.0f32, Vec::new());
    for i in 0..minutes * 15 {
        d.render(&mut out);
        if i > 1 {
            let r = rms(&out);
            (quiet, loud) = (quiet.min(r), loud.max(r));
            peak = out.iter().fold(peak, |p, s| p.max(s.abs()));
            shift = shift.max((out.iter().sum::<f32>() / out.len() as f32).abs());
            rounds.push(out[..RATE].to_vec());
        }
    }
    let cost = start.elapsed().as_secs_f64() / (minutes * 60) as f64;
    println!("{minutes} min: rms {quiet:.3}..{loud:.3}, peak {peak:.2}, DC {shift:.5}, {:.4}% of a core", cost * 100.0);
    assert!(quiet > 0.6 * loud && peak < 0.4 && shift < 0.0005);
    assert!(rounds.windows(2).all(|w| w[0] != w[1]));
}

#[test]
fn drone_and_clicks_do_not_clip() {
    let mut e = Engine::new();
    e.drone.live = true;
    e.drone.wait_ready();
    e.bpm = 90.0;
    let hits = (0..8).map(|i| {
        let level = [Level::Accent, Level::Soft, Level::Normal, Level::Soft][i % 4];
        Hit::new(i as f64 / 2.0, Sound::Wood, level)
    });
    e.set(Program { segments: vec![Segment { beats: 4.0, speed: 1.0, hits: hits.collect() }], again: 0, bar: None });
    e.start();
    let mut out = vec![0.0; RATE * 2 * 24];
    e.render(&mut out);
    let peak = out.iter().fold(0.0f32, |p, s| p.max(s.abs()));
    println!("drone and woodblock: peak {peak:.2}");
    assert!(peak < 0.95);
    save("tanpura-with-woodblock", 2, &out);
    let mut d = drone(48, 4.0);
    let mut out = vec![0.0; RATE * 2 * 40];
    d.render(&mut out);
    save("tanpura-C", 2, &out);
}

#[test]
fn clicks_are_even_and_different() {
    let bank = Bank::new();
    let mut row = Vec::new();

    for s in Sound::ALL.into_iter().filter(|s| !s.speaks()) {
        for level in [Level::Accent, Level::Normal, Level::Soft] {
            let x = bank.get(s, level, 0).unwrap().0;
            let peak = x.iter().fold(0.0f32, |p, v| p.max(v.abs()));
            let first = x.iter().position(|v| v.abs() > peak * 0.2).unwrap() as f32 / 48.0;
            // where the energy is, in steps of 20 Hz
            let bins: Vec<(f32, f32)> = (1..500).map(|i| (i as f32 * 20.0, tone_flat(&x, i as f32 * 20.0).powi(2))).collect();
            let all: f32 = bins.iter().map(|b| b.1).sum();
            let centre = bins.iter().map(|b| b.0 * b.1).sum::<f32>() / all;
            let good = bins.iter().filter(|b| (800.0..=5000.0).contains(&b.0)).map(|b| b.1).sum::<f32>() / all;
            let loud = loudness(&x, 0.05);
            println!(
                "{:10} {level:?}: loudness {loud:.3} peak {peak:.2} starts {first:.1} ms centre {centre:.0} Hz, 0.8-5 kHz {good:.2}",
                s.name()
            );
            // dry strokes are quieter than their peak
            assert!(peak <= 0.66 && first < 3.0 && (0.055..0.101).contains(&loud) && good > 0.35, "{s:?} {level:?}");
        }
        for i in 0..8 {
            let level = [Level::Accent, Level::Normal, Level::Soft, Level::Normal][i % 4];
            let (x, at) = (bank.get(s, level, 0).unwrap().0, row.len());
            row.resize(at + RATE / 3, 0.0);
            x.iter().take(RATE / 3).enumerate().for_each(|(k, v)| row[at + k] = v * level.gain());
        }
        row.resize(row.len() + RATE / 2, 0.0);
    }
    save("clicks", 1, &row);
}

fn tone_flat(x: &[f32], hz: f32) -> f32 {
    let turn = |i: usize| (hz * i as f32 / RATE as f32).fract() * TAU;
    let sum = x.iter().enumerate().fold((0.0, 0.0), |(a, b), (i, s)| (a + s * turn(i).cos(), b + s * turn(i).sin()));
    f32::hypot(sum.0, sum.1)
}

/// A made-up word: silence, a swell, silence.
fn blip(rate: usize, hz: f32, before: f32, secs: f32) -> Vec<f32> {
    let n = (rate as f32 * (before + secs + 0.4)) as usize;
    (0..n)
        .map(|i| {
            let t = i as f32 / rate as f32 - before;
            if (0.0..secs).contains(&t) { 0.2 * (TAU * hz * t).sin() * (t * 100.0).min(1.0) } else { 0.0 }
        })
        .collect()
}

#[test]
fn recordings_replace_sounds_and_bad_files_are_skipped() {
    let dir = std::env::temp_dir().join(format!("metronome-sounds-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (first, last): (PathBuf, PathBuf) = (dir.join("app"), dir.join("user"));
    std::fs::create_dir_all(first.join("voice")).unwrap();
    std::fs::create_dir_all(last.join("voice")).unwrap();
    let put = |p: PathBuf, b: &[u8]| std::fs::write(p, b).unwrap();
    let one = blip(44_100, 500.0, 0.3, 0.25);
    put(first.join("voice/one.wav"), &wav16(1, 44_100, &one));
    let both: Vec<f32> = blip(48_000, 700.0, 0.1, 0.3).iter().flat_map(|s| [*s, 0.5 * *s]).collect();
    let b24: Vec<u8> = both.iter().flat_map(|s| ((s * 8_388_607.0) as i32).to_le_bytes()[..3].to_vec()).collect();
    put(first.join("voice/two.wav"), &wav(2, 24, false, 48_000, &b24));
    let float: Vec<u8> = one.iter().flat_map(|s| s.to_le_bytes()).collect();
    put(first.join("voice/three.wav"), &wav(1, 32, true, 44_100, &float));
    // the user's own is broken, so the one of the app stays
    put(last.join("voice/one.wav"), b"RIFF");
    put(last.join("voice/four.wav"), b"");
    put(last.join("voice/five.wav"), &wav16(1, 44_100, &[0.0; 20_000]));
    put(last.join("voice/six.wav"), &wav(1, 32, true, 44_100, &f32::NAN.to_le_bytes().repeat(5000)));
    put(last.join("voice/seven.wav"), &wav(0, 16, false, 0, &[1; 5000]));
    put(last.join("voice/eight.wav"), &wav(1, 4, false, 44_100, &[1; 5000]));
    std::fs::create_dir(last.join("voice/nine.wav")).unwrap();
    std::fs::File::create(last.join("voice/ten.wav")).unwrap().set_len(3_000_000_000).unwrap();
    let mut cut = wav16(1, 44_100, &one);
    cut.truncate(40_000);
    put(last.join("voice/eleven.wav"), &cut);
    // a pluck 20 cents too high, and one without a name
    let hz = 130.813 * 2f32.powf(20.0 / 1200.0);
    let string: Vec<f32> = (0..44_100 * 4)
        .map(|i| {
            let t = i as f32 / 44_100.0;
            (1..8).map(|h| (TAU * (hz * h as f32 * t).fract()).sin() / h as f32).sum::<f32>() * 0.2 * (-t * 0.8).exp()
        })
        .collect();
    put(last.join("tanpura-C3.wav"), &wav16(1, 44_100, &string));
    put(last.join("tanpura-X.wav"), &wav16(1, 44_100, &string));
    put(last.join("tanpura-D3.wav"), b"RIFFxxxxWAVEfmt ");

    let e = Arc::new(Mutex::new(Engine::new()));
    load_from(&e, &[dir.join("missing"), first, last]);
    std::fs::remove_dir_all(&dir).unwrap();
    let mut e = e.lock().unwrap();
    let mut got: Vec<u8> = e.bank.words.keys().copied().collect();
    got.sort();
    assert_eq!(got, ["one", "two", "three", "eleven"].map(word));
    assert!(e.bank.has_voice(Sound::Count) && !e.bank.has_voice(Sound::Konnakol));
    let w = &e.bank.words[&word("one")];
    let begins = w.iter().position(|s| s.abs() > 0.05).unwrap();
    assert!(begins < RATE / 100 && (11_500..13_500).contains(&w.len()), "{begins} {}", w.len());
    let want = 500.0 / RATE as f64;
    assert!((pitch(w, want).unwrap() / want - 1.0).abs() < 0.002);

    e.drone.set.round = 8.0;
    e.drone.live = true;
    e.drone.wait_ready();
    let x = mono(&mut e.drone, 1.9);
    let want = 440.0 * 2f64.powf((43.0 - 69.0) / 12.0) / RATE as f64;
    let cents = 1200.0 * (pitch(&x, want).unwrap() / want).log2();
    assert!(cents.abs() < 1.5, "tuned by its sound, not its name: {cents}");
    assert!(tone(&x[RATE..], 98.0 * 20.0) < 0.001, "the recording has no 20th overtone");
}

#[test]
fn wav_files_with_odd_chunks() {
    let good = wav16(1, 44_100, &blip(44_100, 300.0, 0.0, 0.2));
    let mut odd = good[..12].to_vec();
    odd.extend(b"LIST\x03\0\0\0abc\0");
    odd.extend(&good[12..]);
    assert_eq!(wave::parse(&odd).unwrap().data, wave::parse(&good).unwrap().data);
    // every way to cut or damage the head must give an answer
    for i in 0..60 {
        let _ = wave::parse(&good[..i]);
        for v in [0, 1, 0xff] {
            let mut bad = good.clone();
            bad[i] = v;
            let _ = wave::parse(&bad);
        }
    }
}
