//! The coach: finds what is hard for you, brings back what you learned, and puts together what
//! to read today. Everything follows from the history and the time that is passed in.

use crate::app::TEMPO_RANGE;
use crate::course::{self, Place, STEPS, UNITS};
use crate::facts::{tags, Tag};
use crate::music::{position_name, tempo_for, Meter, Piece, Plan, Step, Texture, TPQ};
use crate::progress::{Entry, Progress};
use satb::names::Rng;
use std::collections::BTreeMap;

/// Names of the tracks in the history. None of them moves the place in the course.
pub const REVIEW: &str = "review";
pub const COLD: &str = "cold";
pub const WEAK: &str = "weak";
pub const EASY: &str = "easy";

pub const DAY: u64 = 86_400;
/// Something is due a few hours early, so the time of day does not matter.
const EARLY: u64 = 8 * 3600;

const MELODY: usize = 3;

/// Times of all entries. The clock of the device can be wrong: an entry from the future gets the
/// time of the next one that is not, or `now`.
fn times(progress: &Progress, now: u64) -> Vec<u64> {
    let mut next = now;
    let mut out: Vec<u64> = progress
        .entries
        .iter()
        .rev()
        .map(|e| {
            if e.time <= now.saturating_add(DAY) {
                next = e.time.min(now);
            }
            next
        })
        .collect();
    out.reverse();
    out
}

/// Bars that were read at least once. Outside rhythm pieces every bar has one position.
fn bars_read(e: &Entry) -> u32 {
    let placed = e.facts.iter().filter(|f| f.0.starts_with("pos:")).fold(0u32, |a, f| a.saturating_add(f.1[0]));
    let bars = if placed > 0 { placed } else { e.bars / e.tries.max(1) };
    bars.max(e.missed.len() as u32).min(MOST_BARS)
}

/// Bars that went wrong. Drills and tests have them only in the facts, and so does the first part
/// of a piece that was moved to another position.
fn missed_bars(e: &Entry) -> u32 {
    let placed = e.facts.iter().filter(|f| f.0.starts_with("pos:")).fold(0u32, |a, f| a.saturating_add(f.1[1]));
    placed.max(e.missed.len() as u32)
}

/// Part of the bars that was missed, if the user marked them.
fn missed_part(e: &Entry) -> Option<f32> {
    let bars = bars_read(e);
    (e.marked && bars > 0).then(|| (missed_bars(e) as f32 / bars as f32).min(1.0))
}

// ---- what is hard ----------------------------------------------------

/// Weight of a read halves in this many days.
const HALF_LIFE: f32 = 21.0;
/// Older reads weigh next to nothing.
const OLDEST: u64 = 180 * DAY;
/// No piece is longer; more is a damaged line.
const MOST_BARS: u32 = 64;
/// Every tag starts with this many bars at your average, so a few bad ones do not decide.
const PRIOR: f32 = 12.0;
/// Bars (recent ones count fully) before a tag says something.
const ENOUGH: f32 = 12.0;
/// The trend compares the last two weeks with the two months before.
const RECENT: u64 = 14 * DAY;
const BEFORE: u64 = 75 * DAY;
const TREND_BARS: f32 = 8.0;

/// How you do in bars with a tag.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Skill {
    pub tag: Tag,
    /// Bars read and missed in the last half year.
    pub seen: u32,
    pub missed: u32,
    /// Part of the bars that you miss now (0 to 1): recent ones count more, and with few bars it
    /// stays close to your average.
    pub rate: f32,
    /// Change of the rate in the last two weeks: below 0 is better. 0 if there is too little.
    pub trend: f32,
    /// There are enough bars to go by the rate.
    pub enough: bool,
    weight: f32,
}

#[derive(Clone, Copy, Default)]
struct Sum {
    seen: f32,
    missed: f32,
}

impl Sum {
    fn add(&mut self, seen: u32, missed: u32, weight: f32) {
        self.seen += seen as f32 * weight;
        self.missed += missed as f32 * weight;
    }

    /// Miss rate, pulled toward `to` as if there were `bars` more bars like that.
    fn rate(self, to: f32, bars: f32) -> f32 {
        (self.missed + to * bars) / (self.seen + bars)
    }
}

/// Reads that say which bars went wrong, with their times. Reads without marks are left out: their
/// rating is about the whole piece, so it would push all its tags the same way, and that says
/// nothing about which of them is hard.
fn marked(progress: &Progress, now: u64) -> impl Iterator<Item = (&Entry, u64)> {
    let all = progress.entries.iter().zip(times(progress, now));
    all.filter(move |(e, time)| e.marked && now - time <= OLDEST).map(move |(e, time)| (e, now - time))
}

fn weight(age: u64) -> f32 {
    0.5f32.powf(age as f32 / DAY as f32 / HALF_LIFE)
}

/// Part of all bars that you miss lately.
pub fn average(progress: &Progress, now: u64) -> f32 {
    let mut all = Sum::default();
    for (e, age) in marked(progress, now) {
        let bars = bars_read(e);
        all.add(bars, missed_bars(e).min(bars), weight(age));
    }
    all.rate(0.1, PRIOR)
}

/// Every tag you have read, worst first; those without enough bars at the end.
pub fn map(progress: &Progress, now: u64) -> Vec<Skill> {
    let usual = average(progress, now);
    #[derive(Default)]
    struct Count {
        raw: [u32; 2],
        all: Sum,
        recent: Sum,
        before: Sum,
    }
    let mut counts: BTreeMap<Tag, Count> = BTreeMap::new();
    for (e, age) in marked(progress, now) {
        for (id, &[seen, missed]) in &e.facts {
            let (Some(tag), 1..) = (Tag::parse(id), seen) else { continue };
            let seen = seen.min(MOST_BARS);
            let missed = missed.min(seen);
            let c = counts.entry(tag).or_default();
            c.raw = [c.raw[0].saturating_add(seen), c.raw[1].saturating_add(missed)];
            c.all.add(seen, missed, weight(age));
            match age {
                0..RECENT => c.recent.add(seen, missed, 1.0),
                RECENT..BEFORE => c.before.add(seen, missed, 1.0),
                _ => {}
            }
        }
    }
    let mut out: Vec<Skill> = counts
        .into_iter()
        .map(|(tag, c)| {
            let known = c.recent.seen >= TREND_BARS && c.before.seen >= TREND_BARS;
            Skill {
                tag,
                seen: c.raw[0],
                missed: c.raw[1],
                rate: c.all.rate(usual, PRIOR),
                trend: if known { c.recent.rate(usual, 4.0) - c.before.rate(usual, 4.0) } else { 0.0 },
                enough: c.all.seen >= ENOUGH,
                weight: c.all.seen,
            }
        })
        .collect();
    out.sort_by(|a, b| b.enough.cmp(&a.enough).then(b.rate.total_cmp(&a.rate)).then(a.tag.cmp(&b.tag)));
    out
}

/// What is really hard for you, worst first: missed clearly more often than your average, in
/// enough bars. What you do not miss often is never in it.
pub fn weak(progress: &Progress, now: u64) -> Vec<Tag> {
    weak_of(&map(progress, now), average(progress, now))
}

pub(crate) fn weak_of(skills: &[Skill], usual: f32) -> Vec<Tag> {
    let spread = usual * (1.0 - usual);
    let gap = |s: &Skill| s.rate - usual;
    let clear = |s: &&Skill| {
        // more than chance would give with this many bars
        let chance = 1.5 * (spread / (s.weight + PRIOR)).sqrt();
        s.enough && gap(s) >= (0.4 * spread).max(0.06).max(chance)
    };
    let worst = skills.iter().filter(clear).map(gap).fold(0.0, f32::max);
    // things that are in the same bars as the worst one look a bit weak too
    skills.iter().filter(clear).filter(|s| gap(s) >= 0.35 * worst).map(|s| s.tag).collect()
}

// ---- music with more of it -------------------------------------------

/// Pieces to choose from.
const CANDIDATES: usize = 8;
/// The chosen piece may be this much denser or harder than the usual one.
const HARDER: f32 = 1.35;

/// Notes, and care they need, for each quarter note of time.
fn load(p: &Piece) -> (f32, f32) {
    let time = (p.total() / TPQ).max(1) as f32;
    let (signs, bass_signs) = p.accidentals();
    let signs = signs.iter().chain(&bass_signs).flatten().flatten().count() as f32;
    let notes = p.all().filter(|n| !n.pitches.is_empty() && !n.tied).count() as f32;
    let extra: usize = p.all().map(|n| n.pitches.len().saturating_sub(1)).sum();
    let top: Vec<i32> = p.notes.iter().filter_map(|n| n.pitches.first()).map(|x| x.step).collect();
    let leaps: i32 = top.windows(2).map(|w| ((w[0] - w[1]).abs() - 2).max(0)).sum();
    (notes / time, (notes + 1.5 * signs + 0.5 * extra as f32 + 0.3 * leaps as f32) / time)
}

fn median(values: impl Iterator<Item = f32>) -> f32 {
    let mut v: Vec<f32> = values.collect();
    v.sort_by(f32::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(0.0)
}

/// Write a piece; about one in three has more of what is hard for you. Also says what that is.
pub fn aim<F: FnMut(&mut Rng) -> Piece>(mut write: F, weak: &[Tag], rng: &mut Rng) -> (Piece, Option<Tag>) {
    if weak.is_empty() || rng.below(3) > 0 {
        return (write(rng), None);
    }
    aim_at(write, weak, rng)
}

/// Like `aim`, but for every piece: write some, and take the one with most bars that have the
/// first tag (or the next one, if the first does not come up).
pub fn aim_at<F: FnMut(&mut Rng) -> Piece>(mut write: F, weak: &[Tag], rng: &mut Rng) -> (Piece, Option<Tag>) {
    let mut pieces: Vec<Piece> = (0..if weak.is_empty() { 1 } else { CANDIDATES }).map(|_| write(rng)).collect();
    let loads: Vec<(f32, f32)> = pieces.iter().map(load).collect();
    let (dense, hard) = (median(loads.iter().map(|l| l.0)), median(loads.iter().map(|l| l.1)));
    let fine: Vec<usize> = (0..pieces.len()).filter(|&i| loads[i].0 <= dense * HARDER && loads[i].1 <= hard * HARDER).collect();
    let has: Vec<Vec<_>> = pieces.iter().map(|p| (0..p.bars.len()).map(|b| tags(p, b)).collect()).collect();
    let count = |i: usize, t: &Tag| has[i].iter().filter(|b| b.contains(t)).count();
    let best = |t: &Tag| {
        let better = |&a: &usize, &b: &usize| count(a, t).cmp(&count(b, t)).then(loads[b].1.total_cmp(&loads[a].1));
        fine.iter().copied().max_by(better).filter(|&i| count(i, t) >= 2)
    };
    // a tag that all pieces have anyway (the key of the lesson) leaves nothing to choose
    let choice = |t: &&Tag| fine.iter().any(|&i| count(i, t) != count(fine[0], t));
    let found = weak.iter().filter(choice).chain(weak).find_map(|t| Some((best(t)?, *t)));
    match found {
        Some((i, t)) => (pieces.swap_remove(i), Some(t)),
        None => (pieces.swap_remove(0), None),
    }
}

/// "More dotted rhythms".
pub fn more(tag: Tag) -> String {
    match tag {
        Tag::Position(_) => format!("More in {}", tag.name()),
        Tag::Compound => "More 6/8 time".into(),
        _ => format!("More {}", tag.name()),
    }
}

// ---- reviews ---------------------------------------------------------

/// Days until a unit comes back, longer after each good review.
const GAPS: [u64; 5] = [2, 7, 21, 60, 120];
/// A unit that you skipped comes back once, after this many days.
const SKIPPED_GAP: u64 = 45;
const MOST_DUE: usize = 3;

#[derive(Clone, Copy)]
struct Review {
    last: u64,
    /// Index in GAPS; `None` for a skipped unit.
    stage: Option<usize>,
    /// The last review went badly.
    hard: bool,
}

impl Review {
    fn gap(&self) -> u64 {
        self.stage.map_or(SKIPPED_GAP, |s| GAPS[s]) * DAY
    }

    /// How late it is, in gaps: due from about 1.
    fn late(&self, now: u64) -> f32 {
        now.saturating_sub(self.last).saturating_add(EARLY) as f32 / self.gap() as f32
    }

    /// The review after this one; none if a skipped unit went well.
    fn after(self, e: &Entry, time: u64) -> Option<Review> {
        let missed = missed_part(e).unwrap_or(0.0);
        let hard = e.rating >= 4 || missed > 0.4;
        let stage = match self.stage {
            _ if hard => 0,
            None => return None,
            // too soon, or not quite right: the same gap again
            Some(s) if self.late(time) < 0.5 || missed > 0.2 => s,
            Some(s) => (s + if e.rating == 1 { 2 } else { 1 }).min(GAPS.len() - 1),
        };
        Some(Review { last: time, stage: Some(stage), hard })
    }
}

/// The next review of each unit that is behind you.
fn reviews(progress: &Progress, now: u64) -> Vec<Option<Review>> {
    let mut out: Vec<Option<Review>> = vec![None; UNITS.len()];
    let mut finished = vec![false; UNITS.len()];
    let mut read = vec![false; UNITS.len()]; // melody or later: the unit was not just skipped
    for (e, time) in progress.entries.iter().zip(times(progress, now)).filter(|x| x.0.rating > 0) {
        let Some(unit) = course::find(&e.unit) else { continue };
        if e.track == REVIEW {
            if let Some(r) = out[unit] {
                out[unit] = r.after(e, time);
            }
        }
        if e.track != course::TRACK {
            continue;
        }
        read[unit] |= e.rating <= 3 && e.step > MELODY as u8;
        let end = if e.rating <= 3 && e.step == STEPS.len() as u8 { unit + 1 } else { unit };
        // the same units as in `course::finished`
        for u in unit..end.max(course::find(&e.next_unit).unwrap_or(0)) {
            if !finished[u] || (u == unit && out[u].is_some_and(|r| r.stage.is_none())) {
                out[u] = Some(Review { last: time, stage: read[u].then_some(0), hard: false });
            }
            finished[u] = true;
        }
        if let Some(r) = &mut out[unit] {
            r.last = time; // read again by hand
        }
    }
    out
}

/// How hard each step of a unit was for you (1 to 5, more with missed bars); the latest reads
/// count most. 0 = not read.
fn step_marks(progress: &Progress, unit: usize) -> [f32; 5] {
    let mut out = [0.0f32; 5];
    let ours = |e: &&Entry| (e.track == course::TRACK || e.track == REVIEW) && e.unit == UNITS[unit].id;
    for e in progress.pieces().filter(ours) {
        let Some(mark) = out.get_mut((e.step as usize).wrapping_sub(1)) else { continue };
        let new = e.rating.min(5) as f32 + 2.0 * missed_part(e).unwrap_or(0.0);
        *mark = if *mark == 0.0 { new } else { (*mark + new) / 2.0 };
    }
    out
}

/// The step that was hardest for you, if one was clearly hard; otherwise the melody.
fn review_step(progress: &Progress, unit: usize) -> usize {
    let marks = step_marks(progress, unit);
    let hard = (0..STEPS.len()).max_by(|&a, &b| marks[a].total_cmp(&marks[b])).unwrap_or(MELODY);
    if marks[hard] > 3.3 && marks[hard] > marks[MELODY] + 0.4 { hard } else { MELODY }
}

/// Units to read again now: the latest first, and sooner if it went badly the last time.
pub fn due(progress: &Progress, now: u64) -> Vec<Place> {
    let here = course::place(progress).unit;
    let mut list: Vec<(f32, usize)> = reviews(progress, now)
        .iter()
        .enumerate()
        .filter(|x| x.0 != here)
        .filter_map(|(u, r)| Some((u, r.as_ref()?)))
        .filter(|(_, r)| r.late(now) >= 1.0)
        .map(|(u, r)| (r.late(now) * if r.hard { 1.5 } else { 1.0 }, u))
        .collect();
    list.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    list.iter().take(MOST_DUE).map(|&(_, unit)| Place { unit, step: review_step(progress, unit) }).collect()
}

// ---- today -----------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Task {
    /// Find notes on the fretboard, in a position.
    Flash(u8),
    Review(Place),
    Course(Place),
    Weak(Tag),
    /// Something easy, to end with.
    Easy(Place),
}

/// Units that you know: finished, or before the one you are in.
fn known(progress: &Progress) -> Vec<usize> {
    let here = course::place(progress).unit;
    course::finished(progress).iter().enumerate().filter(|&(u, &done)| done || u < here).map(|x| x.0).collect()
}

fn melody(unit: usize, rng: &mut Rng) -> Plan {
    course::plan(Place { unit, step: MELODY }, rng)
}

/// Positions of a unit.
fn positions(unit: usize) -> Vec<u8> {
    melody(unit, &mut Rng::new(1)).positions
}

/// About ten minutes for today. Ask once and keep the list: it changes when a task is done.
pub fn session(progress: &Progress, now: u64) -> Vec<Task> {
    let here = course::place(progress);
    let day = (now / DAY) as usize;
    let weak = weak(progress, now);
    let known = known(progress);
    let of_unit = positions(here.unit);

    // the position that is hard, or else the one you are learning
    let hard = weak.iter().find_map(|t| if let Tag::Position(p) = t { Some(*p) } else { None });
    let mut out = vec![Task::Flash(hard.unwrap_or(of_unit[day % of_unit.len()]))];
    let review = due(progress, now).first().copied();
    out.extend(review.map(Task::Review));
    out.push(Task::Course(here));

    // what the lesson has in every bar anyway comes second
    let key = {
        let p = melody(here.unit, &mut Rng::new(1));
        Tag::Key(p.key, p.minor)
    };
    let other = |t: &&Tag| **t != key && !matches!(t, Tag::Position(p) if of_unit == [*p]);
    out.extend(weak.iter().find(other).or(weak.first()).map(|&t| Task::Weak(t)));

    // something well behind you, and not hard; another one each day
    let free = known.iter().copied().filter(|&u| u != here.unit && review.is_none_or(|r| r.unit != u));
    let free: Vec<usize> = free.collect();
    let good: Vec<usize> = free.iter().copied().filter(|&u| u + 2 <= here.unit && step_marks(progress, u)[MELODY] <= 3.3).collect();
    let from = if good.is_empty() { &free } else { &good };
    if !from.is_empty() {
        out.push(Task::Easy(Place { unit: from[day % from.len()], step: MELODY }));
    }
    out
}

impl Task {
    /// Name for the history; a drill has its own.
    pub fn track(self) -> Option<&'static str> {
        match self {
            Task::Flash(_) => None,
            Task::Review(_) => Some(REVIEW),
            Task::Course(_) => Some(course::TRACK),
            Task::Weak(_) => Some(WEAK),
            Task::Easy(_) => Some(EASY),
        }
    }

    pub fn title(self) -> String {
        let name = |at: Place| format!("{} {}", UNITS[at.unit].id, at.step().name());
        match self {
            Task::Flash(0) => "Warm-up: notes in open position".into(),
            Task::Flash(p) => format!("Warm-up: notes in position {}", position_name(p)),
            Task::Review(at) => format!("Review: {}", name(at)),
            Task::Course(at) => format!("Course: {}", name(at)),
            Task::Weak(t) => more(t),
            Task::Easy(at) => format!("Easy read: {}", name(at)),
        }
    }

    /// One line that says why it is there.
    pub fn why(self, progress: &Progress, now: u64) -> String {
        let why = match self {
            Task::Flash(p) if weak(progress, now).contains(&Tag::Position(p)) => "this position is hard for you".into(),
            Task::Flash(_) => "know the notes before you read them".into(),
            Task::Review(at) => match reviews(progress, now)[at.unit] {
                Some(r) if r.hard => "it was hard the last time".into(),
                Some(Review { stage: None, .. }) => "you skipped it, so check that it is easy".into(),
                Some(r) => match now.saturating_sub(r.last).saturating_add(EARLY) / DAY {
                    0 | 1 => "keep it fresh".into(),
                    d => format!("last read {d} days ago"),
                },
                None => "keep it fresh".into(),
            },
            Task::Course(at) if at == Place::default() => "the course starts here".into(),
            Task::Course(at) => format!("your next step, {}", UNITS[at.unit].title()),
            Task::Weak(tag) => match map(progress, now).iter().find(|s| s.tag == tag) {
                Some(s) => {
                    format!("you miss {:.0}% of these bars, {:.0}% of all", s.rate * 100.0, average(progress, now) * 100.0)
                }
                None => "extra practice".into(),
            },
            Task::Easy(_) => "end with music that flows".into(),
        };
        format!("Why: {why}")
    }
}

/// What to write for a task; a drill has no music. For `Weak`, give the tag to `aim_at` too.
pub fn plan_for(progress: &Progress, task: Task, rng: &mut Rng) -> Option<Plan> {
    match task {
        Task::Flash(_) => None,
        Task::Review(at) | Task::Course(at) | Task::Easy(at) => Some(course::plan(at, rng)),
        Task::Weak(tag) => Some(weak_plan(progress, tag, rng)),
    }
}

/// A short melody from the latest unit that you know, with the tag in as many bars as possible,
/// and the rest a bit easier: one thing is hard at a time.
fn weak_plan(progress: &Progress, tag: Tag, rng: &mut Rng) -> Plan {
    let here = course::place(progress).unit;
    let known = known(progress);
    // the latest unit you know that is like this
    let mut find = |like: &dyn Fn(&Plan) -> bool| known.iter().rev().map(|&u| melody(u, rng)).find(|p| like(p));
    let found = match tag {
        Tag::Position(p) => find(&|x| x.positions.contains(&p)),
        Tag::Shift => find(&|x| x.positions.len() > 1),
        Tag::Ledger => find(&|x| x.positions.iter().any(|&p| p >= 9)).or_else(|| find(&|x| x.positions[0] <= 2 && x.strings.0 == 0)),
        Tag::LowStrings | Tag::Bass | Tag::Leaps => find(&|x| x.strings.0 == 0),
        Tag::Accidentals => find(&|x| x.minor),
        _ => None,
    };
    let mut p = found.or_else(|| find(&|_| true)).unwrap_or_else(|| melody(here, rng));
    p.bars = 8;
    p.pickup = false;
    p.modulate = false;
    let full = p.rhythm;
    let common = Meter { beats: 4, unit: 4 };
    // a rhythm comes up most in the grade that brings it
    let rhythm = |p: &mut Plan, grade: u32| {
        p.rhythm = full.clamp(grade, grade + 1);
        p.leaps = p.leaps.min(8);
        p.chromatic = false;
        if p.meter.compound() {
            p.meter = common;
        }
    };
    let pitches = |p: &mut Plan| p.rhythm = full.div_ceil(2);
    match tag {
        Tag::Rests | Tag::Syncopation => rhythm(&mut p, 4),
        Tag::Eighths | Tag::Dotted => rhythm(&mut p, 3),
        Tag::Ties => {
            rhythm(&mut p, 5);
            // melodies have few of them
            p.step = Step::Rhythm;
        }
        Tag::Sixteenths | Tag::Triplets => rhythm(&mut p, 6),
        Tag::Compound => {
            rhythm(&mut p, 3);
            p.meter = Meter { beats: 6, unit: 8 };
        }
        Tag::Key(key, minor) => {
            pitches(&mut p);
            (p.key, p.minor) = (key, minor);
        }
        Tag::Position(at) => {
            pitches(&mut p);
            p.positions = vec![at];
        }
        Tag::Shift => {
            pitches(&mut p);
            p.bars = 16;
            if let [at] = p.positions[..] {
                p.positions.push(if at < 2 { 2 } else { at - 2 });
            }
        }
        Tag::LowStrings => {
            pitches(&mut p);
            p.strings = (0, 2);
        }
        Tag::Ledger => {
            pitches(&mut p);
            // above the staff in high positions, or below it on the sixth string
            match p.positions.iter().copied().filter(|&x| x >= 9).max() {
                Some(high) => (p.positions, p.strings) = (vec![high], (3, 5)),
                None => (p.positions, p.strings) = (vec![0], (0, 2)),
            }
        }
        Tag::Leaps => {
            pitches(&mut p);
            p.step = Step::Pitches; // even notes, nothing else to think about
            p.meter = common;
            p.leaps = (p.leaps + 8).clamp(14, 24);
        }
        Tag::Accidentals => {
            pitches(&mut p);
            // weak notes become accidentals, so there must be some
            p.rhythm = p.rhythm.max(3);
            (p.minor, p.chromatic) = (true, true);
        }
        Tag::Chords | Tag::Bass => {
            pitches(&mut p);
            p.step = Step::Together;
            p.texture = if tag == Tag::Bass { Texture::Bass } else { Texture::Doubles };
            p.meter = common;
        }
    }
    if p.meter.compound() {
        p.rhythm = p.rhythm.max(3); // below there are no rhythms for it
    }
    p
}

// ---- cold-read test --------------------------------------------------

const COLD_DAYS: u64 = 7;
const COLD_PIECES: usize = 10;
/// Level when all grades of the course are done.
const COLD_TOP: f32 = 9.0;

/// Level for the test, from 1 to 9: the grade, and how much of it is done.
pub fn cold_level(progress: &Progress) -> f32 {
    let Some(&last) = known(progress).last() else { return 1.0 };
    let grade = course::grade(last);
    let units: Vec<usize> = (0..UNITS.len()).filter(|&u| course::grade(u) == grade).collect();
    let done = units.iter().filter(|&&u| u <= last).count();
    grade as f32 + done as f32 / units.len() as f32
}

/// Music for the test: any key and position from the last grades that you know, with rhythms and
/// leaps close to the hardest you had, so all tests at a level are about equally hard.
pub fn cold_plan(progress: &Progress, rng: &mut Rng) -> Plan {
    let known = known(progress);
    let grade = known.last().map_or(1, |&u| course::grade(u));
    let mut pool: Vec<usize> = known.into_iter().filter(|&u| course::grade(u) + 2 >= grade).collect();
    if pool.is_empty() {
        pool.push(course::place(progress).unit);
    }
    let n = pool.len() as u64;
    // later units a bit more often
    let unit = pool[rng.below(n).max(rng.below(n)) as usize];
    let all: Vec<Plan> = pool.iter().map(|&u| melody(u, rng)).collect();
    let top = all.iter().max_by_key(|p| (p.rhythm, p.leaps)).unwrap_or(&all[0]);
    let mut p = melody(unit, rng);
    p.rhythm = p.rhythm.max(top.rhythm - 1).max(1);
    p.leaps = p.leaps.max(top.leaps * 2 / 3);
    p.meter = top.meter;
    if p.meter.compound() {
        p.rhythm = p.rhythm.max(3);
    }
    // two places, once you know how to move between them
    if all.iter().any(|p| p.positions.len() > 1) {
        let other = &all[rng.below(n) as usize];
        p.positions.extend(&other.positions);
        p.positions.sort_unstable();
        p.positions.dedup();
        p.strings.0 = p.strings.0.max(other.strings.0);
    }
    p.bars = if grade > 1 { 16 } else { 8 };
    p.chromatic = grade >= 4;
    p.pickup = false; // every bar counts
    p
}

/// Tempo for the test: always the suggested one, so that results compare.
pub fn cold_tempo(plan: &Plan) -> u32 {
    tempo_for(plan.rhythm * 3, plan.meter)
}

fn cold(progress: &Progress) -> impl Iterator<Item = (usize, &Entry)> {
    progress.entries.iter().enumerate().filter(|(_, e)| e.track == COLD && e.of > 0)
}

/// Pieces to read before the first test makes sense.
pub fn cold_wait(progress: &Progress) -> usize {
    COLD_PIECES.saturating_sub(progress.pieces().filter(|e| e.bars > 0).count())
}

/// When the next test is due (maybe in the past); none before you read enough.
pub fn cold_next(progress: &Progress, now: u64) -> Option<u64> {
    if cold_wait(progress) > 0 {
        return None;
    }
    let last = cold(progress).last().map(|x| times(progress, now)[x.0]);
    Some(last.map_or(now, |t| t.saturating_add(COLD_DAYS * DAY - EARLY)))
}

pub fn cold_due(progress: &Progress, now: u64) -> bool {
    cold_next(progress, now).is_some_and(|t| t <= now)
}

/// Result of a test, 0 to 100: how far you are in the course (level 1 to 9, so everything is
/// 100), times the part of the bars that was right to the power 1.5. So it goes up when you read
/// the same level more cleanly and when you read harder music about as well: 90% right halfway
/// through grade 4 is 43, all right halfway through grade 3 is 39. The power makes guessing at a
/// high level worth little: half of the bars right gives only a third of the points.
pub fn cold_score(level: f32, right: u32, of: u32) -> f32 {
    let level = if level.is_nan() { 1.0 } else { level.clamp(1.0, COLD_TOP) };
    let part = right.min(of) as f32 / of.max(1) as f32;
    100.0 * level / COLD_TOP * part.powf(1.5)
}

/// Time and score of all tests, in the order they were made.
pub fn cold_results(progress: &Progress) -> Vec<(u64, f32)> {
    cold(progress).map(|(_, e)| (e.time, cold_score(e.level, e.right, e.of))).collect()
}

/// The last test: bars right, and bars read.
pub fn cold_last(progress: &Progress) -> Option<(u32, u32)> {
    cold(progress).last().map(|(_, e)| (e.right.min(e.of), e.of))
}

// ---- tempo -----------------------------------------------------------

/// Beats per minute at which a unit is fluent: a quarter faster than suggested.
pub fn target_tempo(unit: usize, meter: Meter) -> u32 {
    let suggested = tempo_for(course::tempo_level(Place { unit, step: MELODY }), meter);
    (suggested * 5).div_ceil(4).min(TEMPO_RANGE.1)
}

/// For each unit: was its melody read at the target tempo or faster, with hardly a bar missed?
pub fn fluent(progress: &Progress) -> Vec<bool> {
    let mut out = vec![false; UNITS.len()];
    let read = |e: &&Entry| (e.track == course::TRACK || e.track == REVIEW) && e.step == MELODY as u8 + 1 && e.rating <= 3;
    // at least the length of a short piece, not a bar or two
    for e in progress.pieces().filter(read).filter(|e| e.bars >= 7 && e.tempo <= TEMPO_RANGE.1) {
        let (Some(unit), Some(meter)) = (course::find(&e.unit), Meter::ALL.into_iter().find(|m| m.name() == e.meter)) else {
            continue;
        };
        // one bar in eight; without marks the rating has to do
        let clean = missed_part(e).is_none_or(|m| m <= 0.125);
        out[unit] |= clean && e.tempo >= target_tempo(unit, meter);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::music::{compose, generate, tests::check, Request};

    const NOW: u64 = 2_000 * DAY;

    fn read(unit: &str, step: u8, rating: u8, days_ago: u64) -> Entry {
        let at = Place { unit: course::find(unit).unwrap(), step: step as usize - 1 };
        let next = at.after(rating, 0);
        Entry {
            time: NOW - days_ago * DAY,
            track: course::TRACK.into(),
            unit: unit.into(),
            step,
            rating,
            next_unit: UNITS[next.unit].id.into(),
            next_step: next.step as u8 + 1,
            meter: "4/4".into(),
            tempo: 60,
            bars: 8,
            tries: 1,
            marked: true,
            ..Default::default()
        }
    }

    fn review(unit: &str, rating: u8, days_ago: u64) -> Entry {
        Entry { track: REVIEW.into(), next_unit: String::new(), next_step: 0, ..read(unit, 4, rating, days_ago) }
    }

    fn history(entries: Vec<Entry>) -> Progress {
        let mut p = Progress::default();
        p.entries = entries;
        p
    }

    fn facts(list: &[(&str, u32, u32)]) -> BTreeMap<String, [u32; 2]> {
        list.iter().map(|x| (x.0.to_string(), [x.1, x.2])).collect()
    }

    fn all_tags() -> Vec<Tag> {
        let ids = "shift low ledger leaps accidentals chords bass rests eighths dotted syncopation ties sixteenths triplets compound";
        let mut out: Vec<Tag> = ids.split(' ').map(|t| Tag::parse(t).unwrap()).collect();
        out.extend((-7..=7).flat_map(|k| [Tag::Key(k, false), Tag::Key(k, true)]));
        out.extend((0..=12).map(Tag::Position));
        out
    }

    /// Everything up to a unit was read, one unit a day, ending `ago` days ago.
    fn course_until(unit: &str, ago: u64) -> Vec<Entry> {
        let last = course::find(unit).unwrap();
        let steps = |u: usize| (1..=5).map(move |s| (u, s));
        (0..=last).flat_map(steps).map(|(u, s)| read(UNITS[u].id, s, 3, ago + (last - u) as u64)).collect()
    }

    #[test]
    fn a_few_bars_do_not_decide() {
        let e = |ago, f: &[(&str, u32, u32)], missed: u16| Entry { facts: facts(f), missed: (0..missed).collect(), ..read("1.1", 4, 3, ago) };
        let mut p = history(vec![e(1, &[("pos:0", 8, 1), ("ties", 2, 2), ("dotted", 4, 1)], 1); 4]);
        let m = map(&p, NOW);
        let ties = m.iter().find(|s| s.tag == Tag::Ties).unwrap();
        assert!(!ties.enough && ties.rate < 0.6, "{ties:?}");
        assert!(weak(&p, NOW).is_empty());
        // the same again: now it is clear
        p.entries.extend(p.entries.clone());
        assert_eq!(weak(&p, NOW), [Tag::Ties]);
        // half a year later nobody knows
        assert!(weak(&p, NOW + 200 * DAY).is_empty() && map(&p, NOW + 200 * DAY).is_empty());
        // without marks the facts say nothing
        p.entries.iter_mut().for_each(|e| e.marked = false);
        assert!(map(&p, NOW).is_empty());
    }

    #[test]
    fn new_reads_count_more_and_show_a_trend() {
        let e = |ago, missed| Entry { facts: facts(&[("pos:0", 16, 3), ("leaps", 16, missed)]), missed: vec![0, 1, 2], bars: 16, ..read("1.1", 4, 3, ago) };
        let better = history(vec![e(45, 10), e(40, 10), e(3, 2), e(1, 2)]);
        let worse = history(vec![e(45, 2), e(40, 2), e(3, 10), e(1, 10)]);
        let leaps = |p: &Progress| *map(p, NOW).iter().find(|s| s.tag == Tag::Leaps).unwrap();
        let (a, b) = (leaps(&better), leaps(&worse));
        assert_eq!((a.seen, a.missed), (b.seen, b.missed));
        assert!(a.rate < b.rate && a.trend < -0.1 && b.trend > 0.1, "{a:?} {b:?}");
        assert!(weak(&better, NOW).is_empty());
        assert_eq!(weak(&worse, NOW), [Tag::Leaps]);
    }

    #[test]
    fn aims_only_when_it_can() {
        let mut rng = Rng::new(5);
        let write = |rng: &mut Rng| generate(8, &Request::default(), rng);
        let bars = |p: &Piece, t: &Tag| (0..p.bars.len()).filter(|&b| tags(p, b).contains(t)).count() as f32;
        let (mut aimed, mut with, mut plain, mut heavy, mut heavy_plain) = (0, 0.0, 0.0, 0.0, 0.0);
        for _ in 0..600 {
            let (p, t) = aim(write, &[Tag::Dotted], &mut rng);
            if let Some(t) = t {
                assert_eq!(t, Tag::Dotted);
                assert!(bars(&p, &t) >= 2.0);
                aimed += 1;
                with += bars(&p, &t);
                heavy += load(&p).1;
                let q = write(&mut rng);
                plain += bars(&q, &t);
                heavy_plain += load(&q).1;
            }
        }
        assert!((150..260).contains(&aimed), "{aimed}");
        assert!(with > 1.3 * plain, "{with} {plain}");
        assert!(heavy < 1.2 * heavy_plain, "{heavy} {heavy_plain}");
        // never there: some music all the same, and the next weak spot gets its turn
        let mut n = 0;
        let mut count = |rng: &mut Rng| {
            n += 1;
            generate(1, &Request::default(), rng)
        };
        assert_eq!(aim_at(&mut count, &[Tag::Triplets], &mut rng).1, None);
        assert_eq!(aim_at(&mut count, &[Tag::Triplets, Tag::Position(0)], &mut rng).1, Some(Tag::Position(0)));
        assert_eq!(aim_at(&mut count, &[], &mut rng).1, None);
        assert_eq!(n, 2 * CANDIDATES + 1);
    }

    #[test]
    fn reviews_come_back_later_and_later() {
        let base = course_until("1.2", 0); // 1.1 was finished yesterday
        let unit = |i| Place { unit: i, step: MELODY };
        let mut p = history(base);
        let end = NOW - DAY;
        let day_due = |p: &Progress, from: u64| (0..400).find(|d| due(p, from + d * DAY).contains(&unit(0))).unwrap();
        assert_eq!(day_due(&p, end), 2);
        assert_eq!(course::place(&p), Place { unit: 2, step: 0 });
        let mut time = end;
        for (i, gap) in [2, 7, 21, 60, 120, 120].into_iter().enumerate() {
            assert_eq!(day_due(&p, time), gap, "review {i}");
            time += gap * DAY;
            p.entries.push(Entry { time, ..review("1.1", 3, 0) });
        }
        // a review does not move the course
        assert_eq!(course::place(&p), Place { unit: 2, step: 0 });
        // a hard one starts again
        time += 120 * DAY;
        p.entries.push(Entry { time, ..review("1.1", 4, 0) });
        assert_eq!(day_due(&p, time), 2);
        // so does one with many missed bars, whatever the answer
        time += 2 * DAY;
        p.entries.push(Entry { time, missed: vec![0, 1, 2, 3], ..review("1.1", 2, 0) });
        assert_eq!(day_due(&p, time), 2);
        // too easy: skip a gap
        time += 2 * DAY;
        p.entries.push(Entry { time, ..review("1.1", 1, 0) });
        assert_eq!(day_due(&p, time), 21);
    }

    #[test]
    fn skipped_units_come_back_once() {
        let mut p = history(vec![read("1.1", 1, 1, 0), read("1.1", 3, 1, 0), read("1.2", 1, 3, 0)]);
        p.entries[1].next_unit = "1.2".into();
        p.entries[1].next_step = 1;
        assert!(due(&p, NOW + 30 * DAY).is_empty());
        assert_eq!(due(&p, NOW + 45 * DAY), [Place { unit: 0, step: MELODY }]);
        let good = Entry { time: NOW + 45 * DAY, ..review("1.1", 2, 0) };
        p.entries.push(good.clone());
        assert!(due(&p, NOW + 900 * DAY).is_empty());
        *p.entries.last_mut().unwrap() = Entry { rating: 5, ..good };
        assert_eq!(due(&p, NOW + 47 * DAY).len(), 1);
    }

    #[test]
    fn only_a_few_reviews_and_the_hard_ones_first() {
        let mut p = history(course_until("2.4", 10));
        assert_eq!(due(&p, NOW).len(), MOST_DUE);
        assert_eq!(due(&p, NOW)[0].unit, 0, "the oldest");
        // a hard step comes back instead of the melody
        let hard = |s| Entry { missed: vec![1, 2, 3], ..read("1.1", s, 4, 9) };
        p.entries.insert(0, hard(2));
        p.entries.insert(1, hard(2));
        let ones = |p: &mut Progress| p.entries.iter_mut().filter(|e| e.unit == "1.1" && e.step == 2).for_each(|e| e.rating = 5);
        ones(&mut p);
        assert_eq!(due(&p, NOW)[0], Place { unit: 0, step: 1 });
        // the unit you are in is not a review
        let here = course::place(&p).unit;
        assert!((0..100).all(|d| due(&p, NOW + d * DAY).iter().all(|x| x.unit != here)));
    }

    #[test]
    fn sessions() {
        let p = Progress::default();
        assert_eq!(session(&p, NOW), [Task::Flash(0), Task::Course(Place::default())]);
        let mut p = history(course_until("3.3", 3));
        for e in p.entries.iter_mut().filter(|e| e.step == 4) {
            e.facts = facts(&[("pos:0", 8, 1), ("dotted", 4, 3)]);
            e.missed = vec![2];
        }
        let s = session(&p, NOW);
        let here = course::place(&p);
        assert!(matches!(s[..], [Task::Flash(2), Task::Review(_), Task::Course(at), Task::Weak(Tag::Dotted), Task::Easy(_)] if at == here), "{s:?}");
        let (Task::Review(a), Task::Easy(b)) = (s[1], s[4]) else { unreachable!() };
        assert_ne!(a.unit, b.unit);
        let mut rng = Rng::new(1);
        for t in s {
            assert!(!t.title().is_empty() && t.title().chars().count() < 48, "{}", t.title());
            let why = t.why(&p, NOW);
            assert!(why.starts_with("Why: ") && why.chars().count() < 60, "{why}");
            assert_eq!(plan_for(&p, t, &mut rng).is_none(), matches!(t, Task::Flash(_)));
        }
    }

    #[test]
    fn weak_plans_have_the_tag_and_are_correct() {
        let mut rng = Rng::new(9);
        for unit in [None, Some("1.1"), Some("2.6"), Some("3.3"), Some("4.6"), Some("5.4"), Some("6.7"), Some("7.4")] {
            let p = history(unit.map_or(Vec::new(), |u| course_until(u, 1)));
            for tag in all_tags() {
                let what = format!("{unit:?} {tag:?}");
                let (mut bars, mut with, mut aimed) = (0, 0, 0);
                for _ in 0..8 {
                    let write = |rng: &mut Rng| compose(&plan_for(&p, Task::Weak(tag), rng).unwrap(), rng);
                    let (piece, t) = aim_at(write, &[tag], &mut rng);
                    if !piece.rhythm {
                        check(&piece, &what);
                    }
                    aimed += t.is_some() as u32;
                    bars += piece.bars.len();
                    with += (0..piece.bars.len()).filter(|&b| tags(&piece, b).contains(&tag)).count();
                }
                let part = with as f32 / bars as f32;
                // a shift is only every four bars; ties and leaps are never in most bars
                let want = match tag {
                    Tag::Shift | Tag::Leaps => 0.17,
                    Tag::Ties => 0.22,
                    Tag::Accidentals => 0.3,
                    _ => 0.4,
                };
                assert!(part >= want && aimed >= 6, "{what}: {part:.2} {aimed}");
            }
        }
    }

    #[test]
    fn cold_tests() {
        let mut rng = Rng::new(4);
        let mut last = 0.0;
        for u in UNITS {
            let p = history(course_until(u.id, 1));
            let level = cold_level(&p);
            assert!(level > last && level <= COLD_TOP, "{} {level}", u.id);
            last = level;
            let mut places = std::collections::HashSet::new();
            for _ in 0..20 {
                let plan = cold_plan(&p, &mut rng);
                places.insert((plan.key, plan.minor, plan.positions.clone()));
                check(&compose(&plan, &mut rng), u.id);
                assert!((40..=120).contains(&cold_tempo(&plan)));
            }
            assert!(places.len() > 1 || u.id < "1.3", "{}: a mix", u.id);
        }
        compose(&cold_plan(&Progress::default(), &mut rng), &mut rng);
        assert_eq!((last, cold_score(COLD_TOP, 16, 16)), (COLD_TOP, 100.0));

        let mut p = history(course_until("1.1", 1));
        assert!(!cold_due(&p, NOW));
        assert_eq!(cold_wait(&p), 5);
        p.entries.extend(course_until("1.2", 1));
        assert!(cold_due(&p, NOW));
        let test = |ago, right| Entry { time: NOW - ago * DAY, track: COLD.into(), rating: 3, level: 2.0, right, of: 16, ..Default::default() };
        p.entries.push(test(7, 16));
        assert!(cold_due(&p, NOW));
        p.entries.push(test(6, 8));
        assert!(!cold_due(&p, NOW));
        let r = cold_results(&p);
        assert!(r.len() == 2 && r[0].1 == cold_score(2.0, 16, 16) && r[1].1 < r[0].1 / 2.0, "{r:?}");
        assert_eq!(cold_last(&p), Some((8, 16)));
        // cleaner is better, and so is harder music read about as well
        assert!(cold_score(4.5, 90, 100) > cold_score(3.5, 100, 100));
        assert!(cold_score(6.0, 50, 100) < cold_score(3.0, 100, 100));
    }

    #[test]
    fn drills_and_tests_count_in_the_average() {
        let mut p = history(course_until("1.1", 1));
        p.entries.clear();
        for _ in 0..20 {
            let facts = [("pos:0".to_string(), [12, 6])].into();
            p.entries.push(Entry { time: NOW, track: "drill".into(), marked: true, right: 6, of: 12, facts, ..Default::default() });
        }
        assert!((average(&p, NOW) - 0.5).abs() < 0.1, "{}", average(&p, NOW));
        assert!(weak(&p, NOW).is_empty(), "as bad as everything else is not a weak spot");
    }

    #[test]
    fn tempo_targets() {
        let four = Meter { beats: 4, unit: 4 };
        for unit in 0..UNITS.len() {
            for meter in Meter::ALL {
                let suggested = tempo_for(course::tempo_level(Place { unit, step: 3 }), meter);
                assert!(target_tempo(unit, meter) >= suggested + 8);
            }
        }
        let fast = target_tempo(0, four);
        let e = |tempo, rating, missed: usize| Entry { tempo, missed: vec![0; missed], ..read("1.1", 4, rating, 1) };
        let one = |e: Entry| fluent(&history(vec![e]))[0];
        assert!(one(e(fast, 3, 1)) && one(Entry { track: REVIEW.into(), ..e(fast + 9, 1, 0) }));
        assert!(!one(e(fast - 1, 3, 0)) && !one(e(fast, 4, 0)) && !one(e(fast, 3, 2)));
        assert!(!one(Entry { step: 3, ..e(fast, 3, 0) }) && !one(Entry { bars: 2, ..e(fast, 3, 0) }));
    }

    #[test]
    fn odd_histories_do_no_harm() {
        let mut rng = Rng::new(8);
        let text = ["", "1.1", "7.4", "9.9", "\u{266D}"];
        let tracks = [course::TRACK, REVIEW, COLD, WEAK, "auto", "later", ""];
        let numbers = [0, 1, 7, 200, u32::MAX];
        let mut p = Progress::default();
        for _ in 0..1000 {
            let mut n = |k: usize| rng.below(k as u64) as usize;
            p.entries.push(Entry {
                time: [0, NOW - DAY, NOW, NOW + 40 * DAY, u64::MAX][n(5)],
                track: tracks[n(7)].into(),
                level: [0.0, f32::INFINITY, f32::NAN, -5.0, 3.0][n(5)],
                rating: [0, 1, 3, 5, 255][n(5)],
                meter: ["4/4", "", "0/0"][n(3)].into(),
                tempo: numbers[n(5)],
                bars: numbers[n(5)],
                tries: numbers[n(5)],
                unit: text[n(5)].into(),
                next_unit: text[n(5)].into(),
                step: [0, 1, 4, 5, 255][n(5)],
                next_step: [0, 1, 5, 255][n(4)],
                marked: n(4) > 0,
                missed: vec![u16::MAX; n(100)],
                facts: facts(&[(["pos:0", "pos:77", "ties", "key:1m", "?"][n(5)], numbers[n(5)], numbers[n(5)])]),
                right: numbers[n(5)],
                of: numbers[n(5)],
                ..Default::default()
            });
            let now = [0, 5, NOW, u64::MAX][n(4)];
            for s in map(&p, now) {
                assert!((0.0..=1.0).contains(&s.rate) && s.trend.is_finite(), "{s:?}");
            }
            for t in session(&p, now) {
                t.why(&p, now);
                if let Some(plan) = plan_for(&p, t, &mut rng) {
                    compose(&plan, &mut rng);
                }
            }
            due(&p, now);
            cold_due(&p, now);
            compose(&cold_plan(&p, &mut rng), &mut rng);
            assert!(cold_results(&p).iter().all(|r| (0.0..=100.0).contains(&r.1)));
            cold_last(&p);
            fluent(&p);
            if p.entries.len() > 60 {
                p.entries.clear();
            }
        }
    }
}
