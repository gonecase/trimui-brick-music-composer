//! Work on samples: read WAV files, resample, measure loudness and pitch.

use brick_audio::SAMPLE_RATE;
use std::f64::consts::{PI, TAU};
use std::path::Path;

/// Bigger files are not what we look for: 30 seconds in stereo with 24 bits at 96 kHz is 17 MB.
const BIGGEST: u64 = 20_000_000;
const LONGEST: usize = 30;

/// A recording with one channel.
pub struct Wave {
    pub rate: u32,
    pub data: Vec<f32>,
}

/// Read a WAV file: 16, 24 or 32 bits, or 32 bit float.
pub fn read(path: &Path) -> Result<Wave, String> {
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > BIGGEST {
        return Err(format!("too big, {} MB", size / 1_000_000));
    }
    parse(&std::fs::read(path).map_err(|e| e.to_string())?)
}

pub fn parse(b: &[u8]) -> Result<Wave, String> {
    if b.get(..4) != Some(b"RIFF") || b.get(8..12) != Some(b"WAVE") {
        return Err("not a WAV file".into());
    }
    let mut format = None;
    let mut at = 12;
    while let Some(head) = b.get(at..at + 8) {
        let len = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
        // some recorders do not fill in the length: take what is there
        let body = &b[at + 8..(at + 8).saturating_add(len).min(b.len())];
        match &head[..4] {
            b"fmt " if body.len() >= 16 => {
                let u16_at = |i: usize| u16::from_le_bytes([body[i], body[i + 1]]);
                let kind = if u16_at(0) == 0xfffe && body.len() >= 26 { u16_at(24) } else { u16_at(0) };
                let rate = u32::from_le_bytes([body[4], body[5], body[6], body[7]]);
                format = Some((kind, u16_at(2) as usize, rate, u16_at(14)));
            }
            b"data" => {
                let (kind, channels, rate, bits) = format.ok_or("no format")?;
                return samples(body, kind, channels, rate, bits);
            }
            _ => {}
        }
        at = (at + 8).saturating_add(len).saturating_add(len & 1);
    }
    Err("no sound in it".into())
}

fn samples(b: &[u8], kind: u16, channels: usize, rate: u32, bits: u16) -> Result<Wave, String> {
    if !(8000..=192_000).contains(&rate) || !(1..=8).contains(&channels) {
        return Err(format!("odd format: {rate} Hz, {channels} channels"));
    }
    let one: fn(&[u8]) -> f32 = match (kind, bits) {
        (1, 16) => |s| i16::from_le_bytes([s[0], s[1]]) as f32 / 32768.0,
        (1, 24) => |s| i32::from_le_bytes([0, s[0], s[1], s[2]]) as f32 / 2_147_483_648.0,
        (1, 32) => |s| i32::from_le_bytes([s[0], s[1], s[2], s[3]]) as f32 / 2_147_483_648.0,
        (3, 32) => |s| f32::from_le_bytes([s[0], s[1], s[2], s[3]]),
        _ => return Err(format!("format {kind} with {bits} bits; save it as WAV with 16 bits")),
    };
    let bytes = bits as usize / 8;
    let data: Vec<f32> =
        b.chunks_exact(bytes * channels).map(|f| f.chunks_exact(bytes).map(one).sum::<f32>() / channels as f32).collect();
    if data.len() > rate as usize * LONGEST {
        return Err(format!("longer than {LONGEST} seconds"));
    }
    if data.iter().any(|s| !s.is_finite() || s.abs() > 100.0) {
        return Err("damaged samples".into());
    }
    if data.len() < rate as usize / 50 || data.iter().all(|s| s.abs() < 0.001) {
        return Err("silent or too short".into());
    }
    Ok(Wave { rate, data })
}

/// Read `x` at `step` samples for each sample out, at most `most` of them.
pub fn resample(x: &[f32], step: f64, most: usize) -> Vec<f32> {
    // a smooth low-pass (windowed sinc), so that nothing folds back when the pitch goes up
    const SIDE: f64 = 16.0;
    const FINE: usize = 256;
    let cut = (1.0 / step).min(1.0) * 0.97;
    let kernel: Vec<f32> = (0..=SIDE as usize * FINE + 1)
        .map(|i| {
            let t = i as f64 / FINE as f64;
            let sinc = if i == 0 { 1.0 } else { (PI * t).sin() / (PI * t) };
            (sinc * cut * (0.5 + 0.5 * (PI * (t / SIDE).min(1.0)).cos())) as f32
        })
        .collect();
    let wide = SIDE / cut;
    let n = ((x.len() as f64 / step) as usize).min(most);
    (0..n)
        .map(|i| {
            let at = i as f64 * step;
            let from = (at - wide).ceil().max(0.0) as usize;
            let to = ((at + wide) as usize + 1).min(x.len());
            let sum = |(k, s): (usize, &f32)| {
                let t = ((from + k) as f64 - at).abs() * cut * FINE as f64;
                let (j, part) = (t as usize, t.fract() as f32);
                kernel.get(j + 1).map_or(0.0, |next| s * (kernel[j] + (next - kernel[j]) * part))
            };
            x[from.min(to)..to].iter().enumerate().map(sum).sum()
        })
        .collect()
}

/// The loudest stretch of `secs` (mean of squares, root), without the low tones that the small
/// speaker cannot play.
pub fn loudness(x: &[f32], secs: f32) -> f32 {
    let window = ((secs * SAMPLE_RATE as f32) as usize).max(4);
    let (mut a, mut b) = (0.0f32, 0.0f32);
    let mut parts = Vec::with_capacity(x.len() * 4 / window + 1);
    for part in x.chunks(window / 4) {
        let mut sum = 0.0;
        for &s in part {
            // twice a simple high-pass at 300 Hz
            a += (s - a) * 0.0385;
            b += (s - a - b) * 0.0385;
            sum += (s - a - b).powi(2);
        }
        parts.push(sum);
    }
    let most = (0..parts.len()).map(|i| parts[i.saturating_sub(3)..=i].iter().sum::<f32>()).fold(0.0, f32::max);
    (most / window.min(x.len().max(1)) as f32).sqrt()
}

/// Exact pitch of a tone, as swings for each sample, looked for near `guess`.
pub fn pitch(x: &[f32], guess: f64) -> Option<f64> {
    // skip the pluck; every 4th sample is enough for the first overtones
    let x: Vec<f64> = x.chunks_exact(4).map(|c| c.iter().sum::<f32>() as f64).collect();
    let from = (x.len() / 10).min(SAMPLE_RATE as usize / 16);
    let x = &x[from..(from + SAMPLE_RATE as usize / 3).min(x.len())];
    if (x.len() as f64) * guess * 4.0 < 30.0 {
        return None;
    }
    let power = |f: f64| {
        let (mut re, mut im) = (0.0, 0.0);
        let turn = (TAU * f).sin_cos();
        let (mut s, mut c) = (0.0, 1.0);
        for (i, v) in x.iter().enumerate() {
            let w = v * (0.5 - 0.5 * (TAU * i as f64 / x.len() as f64).cos());
            (re, im) = (re + w * c, im + w * s);
            (s, c) = (s * turn.1 + c * turn.0, c * turn.1 - s * turn.0);
        }
        (re * re + im * im).sqrt()
    };
    let at = |cents: f64| guess * 2f64.powf(cents / 1200.0);
    let fit = |cents: f64| (1..=6).map(|h| h as f64 * at(cents) * 4.0).filter(|f| *f < 0.2).map(power).sum::<f64>();
    let best = |from: f64, step: f64, n: usize| {
        (0..n).map(|i| from + i as f64 * step).map(|c| (fit(c), c)).max_by(|a, b| a.0.total_cmp(&b.0)).unwrap_or((0.0, 0.0))
    };
    let rough = best(-80.0, 4.0, 41);
    let fine = best(rough.1 - 4.0, 0.5, 17);
    // no clear tone there: believe the name
    (fine.0 > 3.0 * fit(fine.1 + 150.0) && fine.1.abs() < 80.0).then(|| at(fine.1))
}
