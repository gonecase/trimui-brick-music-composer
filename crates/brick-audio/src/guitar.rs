//! Recorded guitar notes (made by tools/make-guitar, which describes the file) and a small room.

use std::path::Path;

const MAGIC: &[u8; 8] = b"MZPACK1\0";
const HEADER: usize = 16;
const ENTRY: usize = 20;
/// Pitch of the open strings the recordings were made with, low E first.
const OPEN: [i32; 6] = [40, 45, 50, 55, 59, 64];

/// One recorded note.
#[derive(Clone, Copy, Debug)]
pub struct Recording {
    /// 0 = low E.
    pub string: u8,
    pub midi: u8,
    cents: f32,
    pub gain: f32,
    first: usize,
    len: usize,
}

/// All notes of a guitar, in memory.
pub struct Guitar {
    rate: u32,
    pub notes: Vec<Recording>,
    data: Vec<i16>,
}

impl Guitar {
    pub fn load(path: &Path) -> Result<Self, String> {
        Self::parse(&std::fs::read(path).map_err(|e| e.to_string())?)
    }

    pub fn parse(b: &[u8]) -> Result<Self, String> {
        let u32_at = |i: usize| b.get(i..i + 4).map(|s| u32::from_le_bytes(s.try_into().unwrap())).ok_or("the file is cut off");
        if b.get(..8) != Some(MAGIC) {
            return Err("not an instrument file".into());
        }
        // a damaged card or a stopped copy must not turn into noise
        let end = b.len() - 4;
        let sum = b[..end].iter().fold(0x811c_9dc5u32, |h, &v| (h ^ v as u32).wrapping_mul(0x0100_0193));
        if u32_at(end)? != sum {
            return Err("the file is damaged".into());
        }
        let (rate, count) = (u32_at(8)?, u32_at(12)? as usize);
        let samples = HEADER + count * ENTRY;
        let mut notes = Vec::with_capacity(count);
        for i in (HEADER..samples).step_by(ENTRY) {
            let (first, len) = (u32_at(i + 12)? as usize, u32_at(i + 16)? as usize);
            if len < 4 || samples + (first + len) * 2 > end {
                return Err("bad note".into());
            }
            let float = |i| u32_at(i).map(f32::from_bits);
            notes.push(Recording { string: b[i], midi: b[i + 1], cents: float(i + 4)?, gain: float(i + 8)?, first, len });
        }
        if notes.is_empty() {
            return Err("no notes".into());
        }
        let data = b[samples..end].chunks_exact(2).map(|s| i16::from_le_bytes([s[0], s[1]])).collect();
        Ok(Self { rate, notes, data })
    }

    /// The recording to use for a pitch: on `string` if given, else on a string that is not in
    /// `busy` (one bit per string), low on the neck.
    pub fn choose(&self, midi: u8, string: Option<u8>, busy: u8) -> usize {
        let cost = |n: &Recording| {
            let far = (n.midi as i32 - midi as i32).abs() * 100;
            let wrong = match string {
                Some(s) if s != n.string => 250,
                None if busy >> n.string & 1 == 1 => 150,
                _ => 0,
            };
            far + wrong + (n.midi as i32 - OPEN[n.string.min(5) as usize]).abs()
        };
        (0..self.notes.len()).min_by_key(|&i| cost(&self.notes[i])).unwrap_or(0)
    }

    /// How far to move through recording `i` for each output sample to sound at `midi`.
    pub fn step(&self, i: usize, midi: u8, out_rate: u32) -> f64 {
        let n = &self.notes[i];
        let semitones = midi as f64 - n.midi as f64 - n.cents as f64 / 100.0;
        2f64.powf(semitones / 12.0) * self.rate as f64 / out_rate as f64
    }

    /// Sample at a fractional position, or None after the end (cubic interpolation).
    #[inline]
    pub fn sample(&self, i: usize, pos: f64) -> Option<f32> {
        let n = &self.notes[i];
        let k = pos as usize;
        if k + 2 >= n.len {
            return None;
        }
        let d = &self.data[n.first..n.first + n.len];
        let t = (pos - k as f64) as f32;
        let (a, b, c, e) = (d[k.saturating_sub(1)] as f32, d[k] as f32, d[k + 1] as f32, d[k + 2] as f32);
        let v = b + 0.5 * t * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - e + t * (3.0 * (b - c) + e - a)));
        Some(v / 32768.0)
    }
}

struct Delay {
    buf: Vec<f32>,
    at: usize,
    low: f32,
}

impl Delay {
    fn new(len: usize) -> Self {
        Self { buf: vec![0.0; len], at: 0, low: 0.0 }
    }

    fn put(&mut self, v: f32) {
        // tiny values are slow on some processors
        self.buf[self.at] = if v.abs() < 1e-9 { 0.0 } else { v };
        self.at = (self.at + 1) % self.buf.len();
    }

    fn comb(&mut self, x: f32) -> f32 {
        let y = self.buf[self.at];
        self.low += (y - self.low) * 0.6; // high tones fade first
        self.put(x + self.low * 0.72);
        y
    }

    fn allpass(&mut self, x: f32) -> f32 {
        let y = self.buf[self.at];
        self.put(x + y * 0.5);
        y - x * 0.5
    }
}

/// A small room. The recordings were made in a room without any echo, which sounds unnatural.
pub struct Room {
    combs: [[Delay; 4]; 2],
    alls: [[Delay; 2]; 2],
}

impl Room {
    pub fn new() -> Self {
        // prime lengths, slightly different left and right, about 25 to 40 ms
        let combs = [[1187, 1361, 1531, 1709], [1213, 1381, 1559, 1741]];
        let alls = [[241, 607], [257, 631]];
        Self { combs: combs.map(|c| c.map(Delay::new)), alls: alls.map(|a| a.map(Delay::new)) }
    }

    /// Echo (left, right) for one sample.
    pub fn process(&mut self, x: f32) -> (f32, f32) {
        let mut out = [0.0; 2];
        for (side, o) in out.iter_mut().enumerate() {
            let sum: f32 = self.combs[side].iter_mut().map(|c| c.comb(x)).sum();
            *o = self.alls[side].iter_mut().fold(sum * 0.25, |v, a| a.allpass(v));
        }
        (out[0], out[1])
    }
}

impl Default for Room {
    fn default() -> Self {
        Self::new()
    }
}

/// A pack with sine notes, for tests: (string, midi) each.
#[cfg(test)]
pub(crate) fn test_pack(notes: &[(u8, u8)]) -> Vec<u8> {
    let rate = 44_100u32;
    let len = rate; // one second
    let mut b = MAGIC.to_vec();
    b.extend(rate.to_le_bytes());
    b.extend((notes.len() as u32).to_le_bytes());
    for (i, &(string, midi)) in notes.iter().enumerate() {
        b.extend([string, midi, 0, 0]);
        b.extend(0f32.to_le_bytes());
        b.extend(1f32.to_le_bytes());
        b.extend((i as u32 * len).to_le_bytes());
        b.extend(len.to_le_bytes());
    }
    for &(_, midi) in notes {
        let w = std::f64::consts::TAU * crate::midi_to_hz(midi) / rate as f64;
        b.extend((0..len).flat_map(|i| (((i as f64 * w).sin() * 8000.0) as i16).to_le_bytes()));
    }
    let sum = b.iter().fold(0x811c_9dc5u32, |h, &v| (h ^ v as u32).wrapping_mul(0x0100_0193));
    b.extend(sum.to_le_bytes());
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chooses_strings() {
        let g = Guitar::parse(&test_pack(&[(4, 64), (5, 64), (3, 64), (1, 47), (0, 48)])).unwrap();
        let at = |i: usize| (g.notes[i].string, g.notes[i].midi);
        assert_eq!(at(g.choose(64, None, 0)), (5, 64), "open string first");
        assert_eq!(at(g.choose(64, None, 1 << 5)), (4, 64), "not a string that sounds");
        assert_eq!(at(g.choose(64, Some(3), 0)), (3, 64), "the asked string");
        assert_eq!(at(g.choose(48, Some(1), 0)), (1, 47), "missing fret: the next one on that string");
        assert_eq!(at(g.choose(28, None, 0)), (1, 47), "far away: the nearest");
    }

    #[test]
    fn damaged_files_are_refused() {
        let good = test_pack(&[(0, 40)]);
        assert!(Guitar::parse(&good).is_ok());
        assert!(Guitar::parse(&good[..good.len() / 2]).is_err());
        assert!(Guitar::parse(b"").is_err());
        assert!(Guitar::parse(&good[..8]).is_err());
        let mut bad = good.clone();
        bad[5000] ^= 1;
        assert!(Guitar::parse(&bad).is_err());
    }

    #[test]
    fn room_fades_out() {
        let mut r = Room::new();
        r.process(1.0);
        let e: Vec<f32> = (0..96_000).map(|_| r.process(0.0).0.abs()).collect();
        assert!(e[..4800].iter().any(|v| *v > 0.01));
        assert!(e[72_000..].iter().all(|v| *v < 1e-3));
    }
}
