//! Months of practice with the coach, for a reader who is bad at one thing.

use satb::names::Rng;
use sight::coach::{self, Task, DAY};
use sight::course::{self, Place, UNITS};
use sight::facts::{count, tags, Tag};
use sight::music::{compose, Piece};
use sight::progress::{Entry, Progress};

/// Part of the bars missed: with the hard thing, and without.
struct Reader {
    hard: Tag,
    with: f32,
    without: f32,
}

/// Read a piece once and mark the bars, as the app records it.
fn read(p: &Progress, piece: &Piece, task: Task, time: u64, reader: &Reader, rng: &mut Rng) -> Entry {
    let missed: Vec<bool> = (0..piece.bars.len())
        .map(|b| {
            let chance = if tags(piece, b).contains(&reader.hard) { reader.with } else { reader.without };
            (rng.below(1000) as f32) < chance * 1000.0
        })
        .collect();
    let n = missed.iter().filter(|&&m| m).count();
    let rating = [2, 3, 4, 5][(n * 6 / piece.bars.len()).min(3)];
    let id = |at: Place| (UNITS[at.unit].id.to_string(), at.step as u8 + 1);
    let mut e = Entry {
        time,
        track: task.track().unwrap().into(),
        rating,
        meter: piece.meter.name(),
        tempo: 60,
        bars: piece.bars.len() as u32,
        tries: 1,
        marked: true,
        missed: (0..missed.len()).filter(|&b| missed[b]).map(|b| b as u16).collect(),
        facts: count(piece, &vec![true; missed.len()], &missed),
        ..Default::default()
    };
    if let Task::Course(at) | Task::Review(at) | Task::Easy(at) = task {
        (e.unit, e.step) = id(at);
    }
    if let Task::Course(at) = task {
        (e.next_unit, e.next_step) = id(at.after(rating, course::easy_run(p)));
    }
    e
}

/// Practise each day; returns the weak spots found on each of them.
fn practise(p: &mut Progress, days: std::ops::Range<u64>, reader: &Reader, rng: &mut Rng) -> Vec<Vec<Tag>> {
    let mut out = Vec::new();
    for day in days {
        let now = (20_000 + day) * DAY + 50_000;
        let list = coach::session(p, now);
        assert!(list.len() <= 5 && list.iter().any(|t| matches!(t, Task::Course(_))));
        out.push(coach::weak(p, now));
        for task in list {
            if coach::plan_for(p, task, rng).is_none() {
                continue;
            }
            let write = |rng: &mut Rng| compose(&coach::plan_for(p, task, rng).unwrap(), rng);
            let piece = match task {
                Task::Weak(t) => coach::aim_at(write, &[t], rng).0,
                _ => coach::aim(write, out.last().unwrap(), rng).0,
            };
            let before = course::place(p);
            let e = read(p, &piece, task, now, reader, rng);
            p.entries.push(e);
            assert!(matches!(task, Task::Course(_)) || course::place(p) == before, "{task:?} moved the course");
        }
        if coach::cold_due(p, now) {
            let level = coach::cold_level(p);
            let piece = compose(&coach::cold_plan(p, rng), rng);
            let mut e = read(p, &piece, Task::Easy(Place::default()), now, reader, rng);
            (e.track, e.level, e.of) = (coach::COLD.into(), level, e.bars);
            e.right = e.of - e.missed.len() as u32;
            p.entries.push(e);
        }
    }
    out
}

#[test]
fn months_of_practice() {
    let (mut found, mut false_alarms, mut days) = (0, 0, 0);
    for (seed, hard) in [(1, Tag::Dotted), (2, Tag::Eighths), (3, Tag::Accidentals), (4, Tag::Position(5)), (5, Tag::Dotted), (6, Tag::LowStrings)] {
        let mut rng = Rng::new(seed);
        let mut p = Progress::default();
        let bad = Reader { hard, with: 0.4, without: 0.07 };
        let list = practise(&mut p, 0..120, &bad, &mut rng);
        let last = &list[90..];
        let hits = last.iter().filter(|w| w.contains(&hard)).count();
        let first = last.iter().filter(|w| w.first() == Some(&hard)).count();
        let others: usize = last.iter().map(|w| w.iter().filter(|&&t| t != hard).count()).sum();
        println!("{hard:?}: found on {hits}, first on {first} of 30 days; {others} others; at {:?}", course::place(&p));
        found += hits;
        false_alarms += others;
        days += 30;

        // then it is no longer hard
        let good = Reader { hard, with: 0.07, without: 0.07 };
        let list = practise(&mut p, 120..200, &good, &mut rng);
        let gone = list.iter().rposition(|w| w.contains(&hard)).map_or(0, |d| d + 1);
        println!("  gone after {gone} days");
        assert!(gone < 70, "{hard:?} is still listed after {gone} days");

        let tests = coach::cold_results(&p);
        println!("  {} tests: {:?}", tests.len(), tests.iter().map(|t| t.1 as u32).collect::<Vec<_>>());
        assert!((22..=30).contains(&tests.len()));
        let mean = |x: &[(u64, f32)]| x.iter().map(|t| t.1).sum::<f32>() / x.len() as f32;
        assert!(mean(&tests[tests.len() - 5..]) > mean(&tests[..5]) + 5.0, "scores rise with the level");
    }
    println!("{found} of {days}, {false_alarms} others");
    assert!(found * 10 >= days * 8, "{found} of {days}");
}

#[test]
fn nobody_is_weak_by_chance() {
    let mut rng = Rng::new(11);
    let mut p = Progress::default();
    let even = Reader { hard: Tag::Dotted, with: 0.12, without: 0.12 };
    let list = practise(&mut p, 0..150, &even, &mut rng);
    let n: usize = list.iter().map(|w| w.len()).sum();
    println!("{n} false alarms in 150 days");
    assert!(n < 75);
}

/// A drill or another day does not stop the coach: every task has music that can be read.
#[test]
fn years_of_reviews() {
    let mut rng = Rng::new(3);
    let mut p = Progress::default();
    practise(&mut p, 0..420, &Reader { hard: Tag::Ties, with: 0.1, without: 0.02 }, &mut rng);
    let reviews = p.entries.iter().filter(|e| e.track == coach::REVIEW).count();
    let units: std::collections::HashSet<_> = p.entries.iter().filter(|e| e.track == coach::REVIEW).map(|e| &e.unit).collect();
    println!("{reviews} reviews of {} units, at {:?}", units.len(), course::place(&p));
    assert!(units.len() > 20 && reviews > 80);
}
