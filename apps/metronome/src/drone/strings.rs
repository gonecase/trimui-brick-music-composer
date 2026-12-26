//! The four strings of a tuning, ready to play, and the thread that makes them.

use super::string::{pluck, Finger};
use super::{DroneSet, First};
use crate::sounds::wave::{loudness, resample};
use brick_audio::SAMPLE_RATE;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{JoinHandle, Thread};
use std::time::Duration;

/// Seconds that a pluck rings: longer than the slowest round.
const RING: f64 = 9.5;
/// Ways to pluck each string, so that the rounds are not all the same.
const TAKES: usize = 2;
/// Loudness of every string, see `loudness`.
const LEVEL: f32 = 0.05;

/// All that decides which strings are needed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tuning {
    sa: u8,
    cents: i32,
    first: First,
}

impl From<&DroneSet> for Tuning {
    fn from(s: &DroneSet) -> Self {
        Self { sa: s.sa, cents: s.cents, first: s.first }
    }
}

impl Tuning {
    /// Pitch of the four strings: the first one, Sa twice, and Sa an octave below.
    pub fn hz(&self) -> [f64; 4] {
        let first = match self.first {
            First::Pa => -5.0,
            First::Ma => -7.0,
            First::Ni => -1.0,
        };
        let sa = 440.0 * 2f64.powf((self.sa as f64 - 69.0 + self.cents as f64 / 100.0) / 12.0);
        // two strings are never quite the same, which makes them float
        [first, 0.006, -0.006, -12.0].map(|semitones: f64| sa * 2f64.powf(semitones / 12.0))
    }
}

/// A recorded pluck.
pub struct Recording {
    pub midi: u8,
    /// Swings for each sample.
    pub pitch: f64,
    pub data: Vec<f32>,
}

pub struct Strings {
    pub tuning: Tuning,
    /// Number of the recordings they were made from; 0 is the computed string.
    pub recorded: usize,
    /// All takes are there.
    pub complete: bool,
    takes: [Vec<Arc<[f32]>>; 4],
}

impl Strings {
    pub fn take(&self, string: usize, n: usize) -> &[f32] {
        let t = &self.takes[string];
        &t[n % t.len()]
    }
}

/// One take of a string, from a recording if there is one.
fn make(hz: f64, string: usize, take: usize, recordings: &[Recording]) -> Vec<f32> {
    let length = (RING * SAMPLE_RATE as f64) as usize;
    let per_sample = hz / SAMPLE_RATE as f64;
    let mut out = if recordings.is_empty() {
        let k = (string * TAKES + take) as f64;
        pluck(hz, Finger { place: 0.36 + 0.013 * k, push: 0.6 + 0.07 * take as f64 }, length)
    } else {
        // the nearest note; several recordings of it take turns
        let far = |r: &Recording| (per_sample / r.pitch).log2().abs();
        let near = recordings.iter().min_by(|a, b| far(a).total_cmp(&far(b))).map_or(0, |r| r.midi);
        let same: Vec<_> = recordings.iter().filter(|r| r.midi == near).collect();
        let r = same[(string + take) % same.len()];
        resample(&r.data, per_sample / r.pitch, length)
    };
    let gain = LEVEL / loudness(&out[..out.len().min(SAMPLE_RATE as usize * 2)], 2.0).max(1e-6);
    let (n, end) = (out.len(), SAMPLE_RATE as usize);
    for (i, s) in out.iter_mut().enumerate() {
        *s *= gain * ((n - i) as f32 / end as f32).min(1.0);
    }
    out
}

/// A tuning, and the recordings to make it from with their number.
type Job = (Tuning, usize, Arc<Vec<Recording>>);

#[derive(Default)]
struct Bench {
    wanted: Mutex<Option<Job>>,
    done: Mutex<Option<Arc<Strings>>>,
    closed: AtomicBool,
}

/// Makes strings in a thread of its own. The sound thread never waits for it and never frees memory.
pub(super) struct Workshop {
    bench: Arc<Bench>,
    worker: Option<Thread>,
    asked: Option<(Tuning, usize)>,
    recordings: Arc<Vec<Recording>>,
    recorded: usize,
}

impl Workshop {
    pub fn open() -> Self {
        let bench = Arc::new(Bench::default());
        let b = bench.clone();
        let worker = std::thread::Builder::new().name("tanpura".into()).spawn(move || work(&b));
        if let Err(e) = &worker {
            log::error!("no drone: {e}");
        }
        let worker = worker.ok().map(|w: JoinHandle<()>| w.thread().clone());
        Self { bench, worker, asked: None, recordings: Arc::default(), recorded: 0 }
    }

    pub fn use_recordings(&mut self, r: Vec<Recording>) {
        (self.recordings, self.recorded) = (Arc::new(r), self.recorded + 1);
    }

    pub fn ask(&mut self, t: Tuning) {
        if self.asked == Some((t, self.recorded)) {
            return;
        }
        // busy: the next block asks again
        let (Ok(mut w), Some(worker)) = (self.bench.wanted.try_lock(), &self.worker) else { return };
        *w = Some((t, self.recorded, self.recordings.clone()));
        self.asked = Some((t, self.recorded));
        worker.unpark();
    }

    /// Strings that are done, if they are still the ones asked for.
    pub fn take(&mut self) -> Option<Arc<Strings>> {
        let mut done = self.bench.done.try_lock().ok()?;
        done.as_ref().is_some_and(|s| self.asked == Some((s.tuning, s.recorded))).then(|| done.take())?
    }
}

impl Drop for Workshop {
    fn drop(&mut self) {
        self.bench.closed.store(true, Ordering::Relaxed);
        if let Some(w) = &self.worker {
            w.unpark();
        }
    }
}

fn work(bench: &Bench) {
    // a second hold on everything made, so that memory is freed here
    let mut kept: Vec<Arc<Strings>> = Vec::new();
    let mut from: Vec<Arc<Vec<Recording>>> = Vec::new();
    let waits = || bench.closed.load(Ordering::Relaxed) || bench.wanted.lock().is_ok_and(|w| w.is_some());
    while !bench.closed.load(Ordering::Relaxed) {
        kept.retain(|s| Arc::strong_count(s) > 1);
        from.retain(|r| Arc::strong_count(r) > 1);
        let job = bench.wanted.lock().ok().and_then(|mut w| w.take());
        let Some((tuning, recorded, recordings)) = job else {
            if kept.len() + from.len() > 1 {
                std::thread::park_timeout(Duration::from_secs(2));
            } else {
                std::thread::park();
            }
            continue;
        };
        from.push(recordings.clone());
        let start = std::time::Instant::now();
        let mut takes: [Vec<Arc<[f32]>>; 4] = Default::default();
        // one take of each is enough to begin with
        'made: for take in 0..TAKES {
            for (string, hz) in tuning.hz().into_iter().enumerate() {
                takes[string].push(make(hz, string, take, &recordings).into());
                if waits() {
                    break 'made;
                }
            }
            let s = Arc::new(Strings { tuning, recorded, complete: take + 1 == TAKES, takes: takes.clone() });
            kept.push(s.clone());
            if let Ok(mut done) = bench.done.lock() {
                *done = Some(s);
            }
            log::debug!("tanpura: take {} after {} ms", take + 1, start.elapsed().as_millis());
        }
    }
}
