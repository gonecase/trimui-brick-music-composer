//! The course: units with one position and key each, and five steps in every unit. When a
//! position is new, rhythms and leaps get easier again, so only one thing is hard at a time.

use crate::music::{choose_style, compose_with, key_title, position_name, Extras, Meter, Piece, Plan, Step, Style, Texture};
use crate::progress::{Entry, Progress};
use satb::names::Rng;

/// Name of the course in the history.
pub const TRACK: &str = "course";

pub const STEPS: [Step; 5] = [Step::Scale, Step::Rhythm, Step::Pitches, Step::Melody, Step::Together];

impl Step {
    pub fn name(self) -> &'static str {
        match self {
            Step::Scale => "Scale",
            Step::Rhythm => "Rhythm",
            Step::Pitches => "Pitches",
            Step::Melody => "Melody",
            Step::Together => "Together",
        }
    }

    /// What to do in it.
    pub fn about(self) -> &'static str {
        match self {
            Step::Scale => "Learn where the notes are in this position",
            Step::Rhythm => "Clap it, or play it on one open string",
            Step::Pitches => "Even notes: only the pitches matter",
            Step::Melody => "Pitch and rhythm together. Keep going!",
            Step::Together => "Several notes at once. Drop some if you must",
        }
    }
}

pub struct Unit {
    /// Grade and number; kept in the history, so do not reuse one for something else.
    pub id: &'static str,
    /// Sharps (or flats, negative) and minor.
    keys: &'static [(i8, bool)],
    positions: &'static [u8],
    /// Only the three thin strings.
    high: bool,
    /// Grade of the rhythms, and level of the leaps.
    rhythm: u32,
    leaps: u32,
    /// What it is about, when that is not the key: in full, and for the map.
    topic: Option<(&'static str, &'static str)>,
}

const fn unit(id: &'static str, keys: &'static [(i8, bool)], positions: &'static [u8], high: bool, rhythm: u32, leaps: u32) -> Unit {
    Unit { id, keys, positions, high, rhythm, leaps, topic: None }
}

const fn about(topic: (&'static str, &'static str), u: Unit) -> Unit {
    Unit { topic: Some(topic), ..u }
}

const MAJ: bool = false;
const MIN: bool = true;
const ALL: &[u8] = &[0, 2, 4, 5, 7, 9];
const WIDE: &[u8] = &[0, 1, 2, 3, 4, 5, 7, 9, 10, 12];

pub const UNITS: &[Unit] = &[
    // open position: long notes, then the keys around C
    unit("1.1", &[(0, MAJ)], &[0], true, 1, 1),
    unit("1.2", &[(0, MAJ)], &[0], false, 1, 3),
    unit("1.3", &[(1, MAJ)], &[0], false, 1, 4),
    unit("1.4", &[(-1, MAJ)], &[0], false, 1, 5),
    // minor keys, 3/4, rests
    unit("2.1", &[(0, MIN)], &[0], false, 2, 5),
    unit("2.2", &[(-1, MIN)], &[0], false, 2, 6),
    unit("2.3", &[(1, MIN)], &[0], false, 2, 6),
    unit("2.4", &[(2, MAJ)], &[0], false, 2, 7),
    unit("2.5", &[(4, MAJ)], &[0], false, 2, 7),
    unit("2.6", &[(0, MAJ), (1, MAJ), (-1, MAJ), (0, MIN), (1, MIN), (-1, MIN)], &[0], false, 3, 8),
    // fifth and second position on the thin strings
    unit("3.1", &[(0, MAJ)], &[5], true, 1, 2),
    unit("3.2", &[(-1, MAJ)], &[5], true, 2, 4),
    unit("3.3", &[(0, MAJ), (-1, MAJ), (0, MIN)], &[5], true, 3, 7),
    unit("3.4", &[(3, MAJ)], &[2], true, 2, 4),
    unit("3.5", &[(2, MAJ)], &[2], true, 3, 6),
    unit("3.6", &[(2, MIN)], &[2], true, 3, 7),
    unit("3.7", &[(2, MAJ), (3, MAJ), (1, MAJ), (2, MIN)], &[2, 5], true, 3, 8),
    // fifth on all strings, fourth, and moving between them
    unit("4.1", &[(-1, MAJ)], &[5], false, 3, 8),
    unit("4.2", &[(-2, MAJ)], &[5], false, 4, 9),
    unit("4.3", &[(1, MAJ)], &[5], false, 4, 10),
    unit("4.4", &[(4, MAJ)], &[4], true, 2, 5),
    unit("4.5", &[(3, MAJ)], &[4], false, 3, 8),
    unit("4.6", &[(0, MIN)], &[4, 5], false, 4, 9),
    unit("4.7", &[(-1, MIN)], &[4, 5], false, 4, 10),
    // second on all strings, then second, fourth and fifth
    unit("5.1", &[(2, MAJ)], &[2], false, 4, 9),
    unit("5.2", &[(1, MAJ)], &[2], false, 5, 11),
    unit("5.3", &[(2, MIN)], &[2], false, 5, 12),
    unit("5.4", &[(2, MAJ), (1, MAJ), (3, MAJ), (-1, MAJ), (2, MIN), (0, MIN)], &[2, 4, 5], false, 5, 13),
    // seventh and ninth
    unit("6.1", &[(1, MAJ)], &[7], true, 2, 5),
    unit("6.2", &[(2, MAJ)], &[7], true, 4, 9),
    unit("6.3", &[(1, MAJ), (1, MIN), (2, MAJ)], &[7], false, 6, 13),
    unit("6.4", &[(3, MAJ)], &[9], true, 2, 5),
    unit("6.5", &[(4, MAJ)], &[9], true, 4, 9),
    unit("6.6", &[(3, MAJ), (4, MAJ), (3, MIN)], &[9], false, 6, 13),
    unit("6.7", &[(0, MAJ), (1, MAJ), (2, MAJ), (3, MAJ), (-1, MAJ), (0, MIN), (1, MIN)], ALL, false, 6, 15),
    // everything
    unit("7.1", &[(1, MAJ), (2, MAJ), (3, MAJ), (4, MAJ), (1, MIN), (2, MIN), (3, MIN)], ALL, false, 6, 17),
    unit("7.2", &[(-1, MAJ), (-2, MAJ), (-3, MAJ), (-1, MIN), (-2, MIN), (-3, MIN)], ALL, false, 7, 19),
    unit("7.3", &[(0, MAJ), (1, MAJ), (2, MAJ), (3, MAJ), (-1, MAJ), (-2, MAJ), (0, MIN), (2, MIN)], ALL, false, 7, 22),
    unit("7.4", &[(5, MAJ), (4, MAJ), (-4, MAJ), (-5, MAJ), (4, MIN), (-4, MIN), (3, MAJ), (-3, MAJ)], ALL, false, 7, 25),
    // what scores have besides the notes, and whole pieces
    about(("repeats and endings", "repeats"), unit("8.1", &[(1, MAJ), (2, MAJ), (-1, MAJ), (1, MIN), (2, MIN)], &[0, 2, 5], false, 6, 15)),
    about(("two moving voices", "voices"), unit("8.2", &[(0, MAJ), (1, MAJ), (-1, MAJ), (0, MIN), (1, MIN)], &[0, 2, 5], false, 6, 15)),
    about(("shifts within a phrase", "shifts"), unit("8.3", &[(1, MAJ), (2, MAJ), (3, MAJ), (2, MIN)], &[2, 4, 5, 7, 9], false, 5, 17)),
    about(("high positions", "high"), unit("8.4", &[(2, MAJ), (3, MAJ), (4, MAJ), (1, MIN), (3, MIN)], &[7, 9, 10, 12], false, 5, 18)),
    about(("whole pieces", "pieces"), unit("8.5", &[(0, MAJ), (1, MAJ), (2, MAJ), (3, MAJ), (4, MAJ), (-1, MAJ), (-2, MAJ), (-3, MAJ), (0, MIN), (1, MIN), (2, MIN), (-1, MIN)], WIDE, false, 7, 24)),
];

/// Grade of a unit, from 1.
pub fn grade(unit: usize) -> u32 {
    UNITS[unit].id.as_bytes()[0] as u32 - b'0' as u32
}

pub fn find(id: &str) -> Option<usize> {
    UNITS.iter().position(|u| u.id == id)
}

impl Unit {
    /// "C major, position V".
    pub fn title(&self) -> String {
        if let Some((topic, _)) = self.topic {
            return format!("{topic}, {}", self.place());
        }
        let key = if let [(k, minor)] = self.keys { key_title(*k, *minor) } else { "mixed keys".into() };
        format!("{key}, {}", self.place())
    }

    pub fn place(&self) -> String {
        match self.positions {
            [0] => "open position".into(),
            [p] => format!("position {}", position_name(*p)),
            ps if ps.len() > 3 => "all positions".into(),
            ps => format!("positions {}", ps.iter().map(|&p| position_name(p)).collect::<Vec<_>>().join(", ")),
        }
    }

    /// Two short lines for the map.
    pub fn short(&self) -> (String, String) {
        if let Some((_, topic)) = self.topic {
            return (topic.into(), String::new());
        }
        let key = match self.keys {
            [(k, minor)] => {
                let name = key_title(*k, *minor);
                let note = name.split(' ').next().unwrap_or_default().to_string();
                if *minor { note + "m" } else { note }
            }
            _ => "mix".into(),
        };
        let place = match self.positions {
            ps if ps.len() > 3 => "all".into(),
            ps => ps.iter().map(|&p| position_name(p)).collect::<Vec<_>>().join(" "),
        };
        (key, place)
    }
}

/// A unit and a step in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    pub unit: usize,
    pub step: usize,
}

impl Place {
    pub fn step(self) -> Step {
        STEPS[self.step]
    }

    fn index(self) -> usize {
        self.unit * STEPS.len() + self.step
    }

    /// Some steps further (or back), within the course.
    pub fn moved(self, by: i32) -> Place {
        let last = UNITS.len() * STEPS.len() - 1;
        let i = (self.index() as i32 + by).clamp(0, last as i32) as usize;
        Place { unit: i / STEPS.len(), step: i % STEPS.len() }
    }

    fn unit_later(self, n: usize) -> Place {
        if self.unit + n < UNITS.len() { Place { unit: self.unit + n, step: 0 } } else { Place { unit: UNITS.len() - 1, step: STEPS.len() - 1 } }
    }

    /// Place after an answer (1 too easy to 5 too hard). `easy`: "too easy" answers just before.
    pub fn after(self, rating: u8, easy: usize) -> Place {
        match (rating, easy) {
            (1, 0) => self.moved(2),
            (1, 1) => self.unit_later(1),
            (1, _) => self.unit_later(2),
            (2 | 3, _) => self.moved(1),
            (4, _) => self,
            // the step before, but not out of the unit
            _ => Place { step: self.step.saturating_sub(1), ..self },
        }
    }
}

/// Where the history says to go on.
pub fn place(progress: &Progress) -> Place {
    let next = |e: &Entry| Some(Place { unit: find(&e.next_unit)?, step: (e.next_step as usize).clamp(1, STEPS.len()) - 1 });
    progress.entries.iter().rev().filter(|e| e.track == TRACK).find_map(next).unwrap_or_default()
}

/// "Too easy" answers in a row at the end of the course's history.
pub fn easy_run(progress: &Progress) -> usize {
    progress.entries.iter().rev().filter(|e| e.track == TRACK).take_while(|e| e.rating == 1).count()
}

/// For each unit, which steps were read at least "Hard" or better.
pub fn done(progress: &Progress) -> Vec<[bool; 5]> {
    let mut out = vec![[false; 5]; UNITS.len()];
    for e in progress.pieces().filter(|e| e.track == TRACK && e.rating <= 3) {
        if let (Some(u), 1..=5) = (find(&e.unit), e.step) {
            out[u][e.step as usize - 1] = true;
        }
    }
    out
}

/// Units that are behind you: the last step was read, or skipped because it was easy.
pub fn finished(progress: &Progress) -> Vec<bool> {
    let mut out: Vec<bool> = done(progress).iter().map(|s| s[4]).collect();
    for e in progress.pieces().filter(|e| e.track == TRACK) {
        if let (Some(a), Some(b)) = (find(&e.unit), find(&e.next_unit)) {
            (a..b).for_each(|u| out[u] = true);
        }
    }
    out
}

/// What to write for a step.
pub fn plan(at: Place, rng: &mut Rng) -> Plan {
    let u = &UNITS[at.unit];
    let g = grade(at.unit);
    let step = at.step();
    let mut pick = |n: usize| rng.below(n as u64) as usize;
    let (key, minor) = u.keys[pick(u.keys.len())];
    let m = |beats, unit| Meter { beats, unit };
    let meters: &[Meter] = match (step, u.rhythm) {
        (Step::Scale, _) | (_, 1) => &[m(4, 4)],
        (Step::Pitches, _) | (_, 2) => &[m(4, 4), m(3, 4)],
        (Step::Together, _) => &[m(4, 4), m(4, 4), m(3, 4), m(6, 8)],
        (_, 3 | 4) => &[m(4, 4), m(3, 4), m(6, 8)],
        (_, 5 | 6) => &[m(4, 4), m(3, 4), m(6, 8), m(2, 4)],
        _ => &[m(4, 4), m(3, 4), m(6, 8), m(2, 4), m(9, 8), m(12, 8)],
    };
    let textures: &[Texture] = match (g, u.high) {
        _ if u.id == "8.2" => &[Texture::Bass],
        (1, _) | (_, true) => &[Texture::Doubles],
        (2 | 3, _) => &[Texture::Doubles, Texture::Bass],
        _ => &[Texture::Doubles, Texture::Bass, Texture::Bass, Texture::Chords],
    };
    let together = step == Step::Together;
    Plan {
        step,
        key,
        minor,
        // a scale stays in one place
        positions: if step == Step::Scale { vec![u.positions[pick(u.positions.len())]] } else { u.positions.to_vec() },
        strings: if u.high { (3, 5) } else { (0, 5) },
        meter: meters[pick(meters.len())],
        bars: match step {
            Step::Melody | Step::Together if u.id == "8.5" => [16, 16, 24][pick(3)],
            Step::Melody if g >= 5 => 16,
            Step::Together if g >= 8 => 16,
            _ => 8,
        },
        // two things at once: simpler rhythms
        rhythm: if together { u.rhythm.div_ceil(2) } else { u.rhythm },
        leaps: u.leaps,
        chromatic: g >= 4 && step != Step::Rhythm,
        modulate: u.leaps >= 22 && step == Step::Melody,
        pickup: step == Step::Melody && u.rhythm >= 3 && pick(3) == 0,
        texture: if together { textures[pick(textures.len())] } else { Texture::Single },
    }
}

/// Dynamics, repeats, styles and so on for a step. They come little by little, and only where
/// pitch and rhythm come together.
pub fn extras(at: Place, plan: &Plan, rng: &mut Rng) -> Extras {
    let u = &UNITS[at.unit];
    let g = grade(at.unit);
    if !matches!(plan.step, Step::Melody | Step::Together) {
        return Extras::default();
    }
    let level = [1, 1, 8, 10, 14, 18, 24, 26][g as usize - 1];
    let style = if g < 3 { Style::Plain } else { choose_style(level, plan.meter, plan.texture, true, rng) };
    Extras {
        // not together with a new position and the first rhythms in it
        marks: if u.rhythm < 2 { 0 } else { [0, 0, 1, 1, 2, 2, 3, 3][g as usize - 1] },
        rit: g >= 5,
        repeats: match u.id {
            "8.1" => 1.0,
            "8.5" => 0.5,
            _ => [0.0, 0.0, 0.0, 0.0, 0.2, 0.25, 0.3, 0.2][g as usize - 1],
        },
        endings: g >= 5,
        da_capo: g >= 7,
        shifts: if u.id == "8.3" { 0.9 } else if g >= 6 { 0.5 } else { 0.0 },
        voices: [0, 0, 0, 0, 0, 1, 2, 3][g as usize - 1],
        forms: g >= 2,
        // the bass of a study stands still
        style: if u.id == "8.2" && style == Style::Study { Style::Plain } else { style },
    }
}

/// Level whose tempo suits a step.
pub fn tempo_level(at: Place) -> u32 {
    UNITS[at.unit].rhythm * 3
}

pub fn write(at: Place, rng: &mut Rng) -> Piece {
    let plan = plan(at, rng);
    let extras = extras(at, &plan, rng);
    compose_with(&plan, extras, rng)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::music::tests::check;

    #[test]
    fn every_step_writes_correct_music() {
        let mut rng = Rng::new(3);
        let mut seen = std::collections::HashSet::new();
        for (unit, u) in UNITS.iter().enumerate() {
            for (step, name) in STEPS.iter().enumerate() {
                for _ in 0..25 {
                    let at = Place { unit, step };
                    let p = write(at, &mut rng);
                    let what = format!("{} {name:?}", u.id);
                    if p.rhythm {
                        assert_eq!(p.notes.iter().map(|n| n.ticks).sum::<u32>(), p.total(), "{what}");
                        continue;
                    }
                    check(&p, &what);
                    for b in &p.bars {
                        assert!(u.positions.contains(&b.position), "{what}");
                    }
                    if step == 4 {
                        assert!(!p.bass.is_empty() || p.notes.iter().any(|n| n.pitches.len() > 1), "{what}: several notes");
                        seen.insert((p.bass.is_empty(), p.notes.iter().any(|n| n.pitches.len() > 2)));
                    } else {
                        assert!(p.bass.is_empty() && p.notes.iter().all(|n| n.pitches.len() <= 1), "{what}");
                    }
                    if step == 2 {
                        let lead = &p.notes[..p.notes.len() - 1];
                        assert!(lead.iter().all(|n| n.ticks >= 12), "{what}: even notes");
                    }
                }
            }
        }
        // the last grade brings what it promises
        let mut some = |id: &str, step: usize, has: &dyn Fn(&Piece) -> bool| {
            let at = Place { unit: find(id).unwrap(), step };
            (0..60).filter(|_| has(&write(at, &mut rng))).count()
        };
        assert_eq!(some("8.1", 3, &|p| p.played() > p.total()), 60);
        assert_eq!(some("8.2", 4, &|p| !p.bass.is_empty()), 60);
        assert!(some("8.2", 4, &|p| (0..p.bars.len()).any(|b| p.bass_in_bar(b).len() > 2)) > 30);
        assert!(some("8.3", 3, &|p| p.bars.windows(2).filter(|w| w[0].position != w[1].position).count() > 3) > 30);
        assert!(some("8.5", 3, &|p| p.bars.len() >= 24) > 8);
        for (id, _) in [("1.1", 0), ("2.6", 0), ("3.1", 0)] {
            assert_eq!(some(id, 3, &|p| !p.marks.dynamics.is_empty() || p.played() > p.total()), 0, "{id}");
        }
        assert_eq!(some("8.5", 3, &|p| p.marks.dynamics.is_empty()), 0);
        for step in 0..3 {
            assert_eq!(some("8.5", step, &|p| p.marks != Default::default()), 0, "nothing extra in step {step}");
        }
        assert_eq!(seen.len(), 3, "pairs, chords and bass: {seen:?}");
    }

    #[test]
    fn ids_are_unique_and_in_order() {
        for (i, w) in UNITS.windows(2).enumerate() {
            assert!(w[0].id < w[1].id && grade(i + 1) - grade(i) <= 1, "{}", w[1].id);
        }
        assert_eq!(UNITS[find("3.1").unwrap()].title(), "C major, position V");
    }

    #[test]
    fn answers_move_you() {
        let at = Place { unit: 1, step: 3 };
        assert_eq!(at.after(3, 0), Place { unit: 1, step: 4 });
        assert_eq!(at.after(1, 0), Place { unit: 2, step: 0 });
        assert_eq!(at.after(1, 1), Place { unit: 2, step: 0 });
        assert_eq!(at.after(1, 2), Place { unit: 3, step: 0 });
        assert_eq!(at.after(4, 0), at);
        assert_eq!(at.after(5, 0), Place { unit: 1, step: 2 });
        assert_eq!(Place { unit: 1, step: 0 }.after(5, 0), Place { unit: 1, step: 0 });
        let end = Place { unit: UNITS.len() - 1, step: 4 };
        for r in 1..=3 {
            assert_eq!(end.after(r, 3), end);
        }
    }

    #[test]
    fn place_comes_from_the_history() {
        let mut p = Progress::default();
        assert_eq!(place(&p), Place::default());
        let e = |unit: &str, step, rating, next: &str, next_step| Entry {
            track: TRACK.into(),
            unit: unit.into(),
            step,
            rating,
            next_unit: next.into(),
            next_step,
            ..Default::default()
        };
        p.entries = vec![e("1.1", 1, 3, "1.1", 2), e("1.1", 2, 1, "1.2", 1), Entry { track: "auto".into(), rating: 3, ..Default::default() }];
        assert_eq!(place(&p), Place { unit: 1, step: 0 });
        assert_eq!(easy_run(&p), 1);
        assert!(finished(&p)[0] && !finished(&p)[1]);
        assert_eq!(done(&p)[0], [true, true, false, false, false]);
        // a unit from another version: go by the entry before it
        p.entries.push(e("9.9", 1, 3, "9.9", 2));
        assert_eq!(place(&p), Place { unit: 1, step: 0 });
    }
}
