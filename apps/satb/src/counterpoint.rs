//! Counterpoint exercises: a cantus firmus generator, and an analysis that finds mistakes in
//! species counterpoint and says why each one is wrong and how to fix it.
//!
//! The rules are the usual textbook ones (Fux and later species teaching). `error` issues
//! break a rule; the others are advice. Ending rules wait until a voice reaches the end of
//! the cantus, so unfinished work only shows mistakes in what is already written.
//!
//! The model has no ties: a note held over a barline is one long note, so a species 4
//! suspension is a 1/1 note that starts on beat 3.

use crate::model::{key_alter, step_to_midi, Dur, Note, Score};
use crate::names::Rng;
use serde::{Deserialize, Serialize};

pub const VOICES: [&str; 4] = ["Soprano", "Alto", "Tenor", "Bass"];
/// Comfortable range of each voice (MIDI): C4-A5, F3-D5, C3-A4, E2-D4.
pub const RANGES: [(i32, i32); 4] = [(60, 81), (53, 74), (48, 69), (40, 62)];

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Major,
    Minor,
    Dorian,
    Phrygian,
    Mixolydian,
}

impl Mode {
    pub const ALL: [Mode; 5] = [Mode::Major, Mode::Minor, Mode::Dorian, Mode::Phrygian, Mode::Mixolydian];

    pub fn name(self) -> &'static str {
        match self {
            Mode::Major => "major",
            Mode::Minor => "minor",
            Mode::Dorian => "dorian",
            Mode::Phrygian => "phrygian",
            Mode::Mixolydian => "mixolydian",
        }
    }

    /// Steps from the major tonic of the key signature to this mode's tonic.
    fn offset(self) -> i32 {
        match self {
            Mode::Major => 0,
            Mode::Dorian => 1,
            Mode::Phrygian => 2,
            Mode::Mixolydian => 4,
            Mode::Minor => 5,
        }
    }

    /// May this scale degree (0 = tonic) be raised a semitone?
    fn may_raise(self, degree: i32) -> bool {
        match self {
            Mode::Minor => degree == 5 || degree == 6,
            Mode::Dorian | Mode::Mixolydian => degree == 6,
            Mode::Major | Mode::Phrygian => false,
        }
    }
}

/// The exercise a song holds. Saved with the song.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct Exercise {
    /// Solve mode: mark and explain mistakes.
    pub solve: bool,
    /// Voice with the cantus firmus.
    pub cantus: usize,
    pub mode: Mode,
    /// 1 to 5.
    pub species: u8,
    /// Length of a generated cantus; 0 = random.
    pub bars: u8,
}

impl Default for Exercise {
    fn default() -> Self {
        Self { solve: false, cantus: 3, mode: Mode::Major, species: 1, bars: 0 }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Issue {
    pub voice: usize,
    /// Index of the note in its voice.
    pub note: usize,
    pub tick: u32,
    /// Breaks a rule (else: advice).
    pub error: bool,
    pub title: String,
    /// Why it is wrong and how to fix it.
    pub text: String,
}

/// A sounding note.
#[derive(Clone, Copy, Debug)]
struct Ev {
    i: usize,
    start: u32,
    end: u32,
    step: i32,
    alter: i8,
    midi: i32,
}

struct Key {
    fifths: i8,
    mode: Mode,
    /// Letter of the tonic, 0 = C.
    tonic: i32,
}

impl Key {
    fn new(fifths: i8, mode: Mode) -> Self {
        Key { fifths, mode, tonic: (fifths as i32 * 4 + mode.offset()).rem_euclid(7) }
    }

    fn degree(&self, step: i32) -> i32 {
        (step - self.tonic).rem_euclid(7)
    }

    fn raised(&self, e: &Ev) -> bool {
        e.alter == key_alter(e.step, self.fifths) + 1
    }

    fn in_mode(&self, e: &Ev) -> bool {
        e.alter == key_alter(e.step, self.fifths) || (self.raised(e) && self.mode.may_raise(self.degree(e.step)))
    }

    /// The seventh degree as it must be before the final (raised where the mode asks for it).
    fn is_leading(&self, e: &Ev) -> bool {
        self.degree(e.step) == 6 && (self.raised(e) || !self.mode.may_raise(6))
    }

    /// Name of a scale degree near middle C, raised if it is the leading note.
    fn degree_name(&self, degree: i32) -> String {
        let step = self.tonic + degree;
        let raise = degree == 6 && self.mode.may_raise(6);
        letter(step, key_alter(step, self.fifths) + raise as i8)
    }
}

fn letter(step: i32, alter: i8) -> String {
    let l = ["C", "D", "E", "F", "G", "A", "B"][step.rem_euclid(7) as usize];
    let a = match alter {
        2 => "\u{266F}\u{266F}",
        1 => "\u{266F}",
        -1 => "\u{266D}",
        -2 => "\u{266D}\u{266D}",
        _ => "",
    };
    format!("{l}{a}")
}

fn name(e: &Ev) -> String {
    letter(e.step, e.alter)
}

/// (steps, semitones) from the lower to the higher of two notes.
fn interval(a: &Ev, b: &Ev) -> (i32, i32) {
    let (lo, hi) = if (a.midi, a.step) <= (b.midi, b.step) { (a, b) } else { (b, a) };
    (hi.step - lo.step, hi.midi - lo.midi)
}

fn consonant((steps, semis): (i32, i32)) -> bool {
    matches!((steps.rem_euclid(7), semis.rem_euclid(12)), (0, 0) | (2, 3) | (2, 4) | (4, 7) | (5, 8) | (5, 9))
}

/// Between two upper voices fourths and tritones are fine when both agree with the bass.
fn consonant_above_bass(i: (i32, i32)) -> bool {
    consonant(i) || matches!((i.0.rem_euclid(7), i.1.rem_euclid(12)), (3, 5) | (3, 6) | (4, 6))
}

/// 5 or 8 (or unison), or None when the interval is not perfect.
fn perfect((steps, semis): (i32, i32)) -> Option<&'static str> {
    match (steps.rem_euclid(7), semis.rem_euclid(12)) {
        (0, 0) if steps == 0 => Some("unisons"),
        (0, 0) => Some("octaves"),
        (4, 7) => Some("fifths"),
        _ => None,
    }
}

/// Octaves and unisons count as the same interval.
fn perfect_class(i: (i32, i32)) -> Option<i32> {
    perfect(i).map(|_| i.1.rem_euclid(12))
}

fn number(steps: i32) -> i32 {
    if steps == 0 {
        1
    } else {
        (steps - 1).rem_euclid(7) + 2
    }
}

fn interval_name(i: (i32, i32)) -> &'static str {
    let n = number(i.0);
    match (n, i.1.rem_euclid(12)) {
        (4, 6) | (5, 6) => "tritone",
        (2, 3) => "augmented 2nd",
        (1, 0) => "unison",
        _ => ["", "chromatic step", "2nd", "3rd", "4th", "5th", "6th", "7th", "octave"][n as usize],
    }
}

fn article(name: &str) -> &'static str {
    if name.starts_with(['a', 'o', 'e', 'i']) {
        "an"
    } else {
        "a"
    }
}

fn events(score: &Score, v: usize) -> Vec<Ev> {
    let mut t = 0;
    let mut out = Vec::new();
    for (i, n) in score.voices[v].notes.iter().enumerate() {
        if let Some(step) = n.step {
            let alter = n.alter.unwrap_or_else(|| key_alter(step, score.bar_at(t).settings.key_fifths));
            out.push(Ev { i, start: t, end: t + n.ticks(), step, alter, midi: step_to_midi(step, alter) });
        }
        t += n.ticks();
    }
    out
}

fn at(evs: &[Ev], tick: u32) -> Option<&Ev> {
    let i = evs.partition_point(|e| e.start <= tick);
    i.checked_sub(1).map(|i| &evs[i]).filter(|e| tick < e.end)
}

/// Single note value that fills a bar, if there is one.
pub fn bar_note(ticks: u32) -> Option<(Dur, bool)> {
    [Dur::Whole, Dur::Half, Dur::Quarter, Dur::Eighth, Dur::Sixteenth]
        .into_iter()
        .flat_map(|d| [(d, false), (d, true)])
        .find(|&(d, dotted)| Note { dotted, ..Note::new(0, d) }.ticks() == ticks && (!dotted || d != Dur::Sixteenth))
}

/// Name of the tonic of `mode` with key signature `fifths`.
pub fn tonic_name(fifths: i8, mode: Mode) -> String {
    Key::new(fifths, mode).degree_name(0)
}

/// Tick where the last sounding note of a voice ends: rests after it are still to be filled.
pub fn written(score: &Score, v: usize) -> u32 {
    events(score, v).last().map_or(0, |e| e.end)
}

/// Interval number between the notes of two voices sounding at `tick`, and whether it is a
/// consonance in two parts.
pub fn interval_at(score: &Score, a: usize, b: usize, tick: u32) -> Option<(i32, bool)> {
    let (ea, eb) = (events(score, a), events(score, b));
    let i = interval(at(&ea, tick)?, at(&eb, tick)?);
    Some((number(i.0), consonant(i)))
}

/// Interval numbers between voices `a` and `b` wherever one of them starts a note:
/// (tick, number, consonant).
pub fn intervals(score: &Score, a: usize, b: usize) -> Vec<(u32, i32, bool)> {
    let (ea, eb) = (events(score, a), events(score, b));
    let mut ticks: Vec<u32> = ea.iter().chain(&eb).map(|e| e.start).collect();
    ticks.sort_unstable();
    ticks.dedup();
    let pair = |t| Some((t, interval(at(&ea, t)?, at(&eb, t)?)));
    ticks.into_iter().filter_map(pair).map(|(t, i)| (t, number(i.0), consonant(i))).collect()
}

struct Checker {
    out: Vec<Issue>,
}

impl Checker {
    fn add(&mut self, error: bool, voice: usize, e: &Ev, title: impl Into<String>, text: impl Into<String>) {
        let title = title.into();
        // one report of a kind per note
        if !self.out.iter().any(|o| o.voice == voice && o.note == e.i && o.title == title) {
            self.out.push(Issue { voice, note: e.i, tick: e.start, error, title, text: text.into() });
        }
    }
}

/// Check the exercise in `score`. Issues are in time order, errors before advice.
pub fn analyse(score: &Score) -> Vec<Issue> {
    let ex = score.exercise;
    let key = Key::new(score.key_fifths, ex.mode);
    let evs: [Vec<Ev>; 4] = std::array::from_fn(|v| events(score, v));
    let mut c = Checker { out: Vec::new() };
    let active: Vec<usize> = (0..4).filter(|&v| !evs[v].is_empty()).collect();
    let end = score.voices[ex.cantus].total();

    for &v in &active {
        let done = v == ex.cantus || written(score, v) >= end;
        check_melody(&mut c, &key, v, &evs[v], v == ex.cantus || ex.species == 1, done && end > 0);
        if v == ex.cantus || end > 0 {
            check_rhythm(&mut c, score, v, end);
        }
    }
    if active.len() > 1 && !evs[ex.cantus].is_empty() {
        check_dissonance(&mut c, &evs, &active, score);
        check_motion(&mut c, &evs, &active, score);
        check_spacing(&mut c, &evs, &active, end);
        check_ends(&mut c, &key, &evs, &active, score, end);
    }
    c.out.sort_by_key(|i| (i.tick, !i.error, i.voice));
    c.out
}

// ---- one voice ---------------------------------------------------------------

fn check_melody(c: &mut Checker, key: &Key, v: usize, evs: &[Ev], slow: bool, done: bool) {
    let (lo, hi) = RANGES[v];
    for e in evs {
        if !key.in_mode(e) {
            c.add(true, v, e, format!("{} is not in the mode", name(e)), match key.mode {
                Mode::Minor => "Use the notes of the key signature. Only the 6th and 7th degrees may be raised, on the way up to the tonic.",
                Mode::Dorian | Mode::Mixolydian => "Use the notes of the key signature. Only the 7th degree may be raised, to lead up to the tonic.",
                _ => "Use only the notes of the key signature in this mode.",
            });
        }
        if e.midi < lo || e.midi > hi {
            let side = if e.midi < lo { "low" } else { "high" };
            c.add(false, v, e, format!("Too {side} for the {}", VOICES[v]), "This is outside the voice's comfortable range. Bring the line closer to its middle.");
        }
    }
    for (k, w) in evs.windows(2).enumerate() {
        let (a, b) = (&w[0], &w[1]);
        let (steps, semis) = interval(a, b);
        let up = b.midi > a.midi;
        let leap = steps >= 2;
        if steps == 0 && semis == 0 {
            if !slow {
                c.add(true, v, b, "Repeated note", "Keep the line moving: this species has no repeated notes. Move by step or by a small leap.");
            } else if evs.get(k + 2).is_some_and(|d| d.midi == b.midi) {
                c.add(true, v, b, "Note repeated twice", "Three equal notes stop the line. Change at least one of them.");
            } else {
                c.add(false, v, b, "Repeated note", "One repeat is tolerated, but a moving line is better. Try a step up or down.");
            }
        } else if steps == 0 && semis != 12 {
            c.add(true, v, b, "Chromatic step", format!("{} to {} changes the same letter by a semitone. Move to the next scale note instead.", name(a), name(b)));
        } else if matches!((steps, semis), (1, 3) | (3, 6) | (4, 6) | (2, 2)) || (steps, semis) == (4, 8) || (steps, semis) == (3, 4) {
            let n = interval_name((steps, semis));
            c.add(true, v, b, format!("Leap of {} {n}", article(n)), format!("{} to {} is hard to sing. Fill the gap with steps or choose another note.", name(a), name(b)));
        } else if steps == 6 || steps > 7 {
            c.add(true, v, b, format!("Leap of {}", if steps == 6 { "a 7th" } else { "more than an octave" }), "Leaps may be up to a 5th, a minor 6th upwards or an octave. Choose a closer note.");
        } else if steps == 5 && !(up && semis == 8) {
            c.add(false, v, b, if up { "Leap of a major 6th" } else { "Leap down a 6th" }, "Of the 6ths only the minor 6th upwards is usual. A 3rd, 5th or octave is easier to sing.");
        }
        let Some(d) = evs.get(k + 2) else { continue };
        let next = interval(b, d);
        let same = (d.midi > b.midi) == up && d.midi != b.midi;
        if leap && next.0 >= 2 && same {
            let outer = interval(a, d);
            let third = evs.get(k + 3).is_some_and(|f| interval(d, f).0 >= 2 && (f.midi > d.midi) == up);
            if third {
                c.add(true, v, d, "Three leaps one way", "After two leaps in the same direction, turn back by step.");
            } else if !(consonant(outer) || matches!(outer, (3, 5))) {
                let n = interval_name(outer);
                c.add(true, v, d, format!("Leaps outline {} {n}", article(n)), "Two leaps in one direction must add up to a consonance. Change one of them.");
            } else if steps + next.0 > 4 && outer.0 != 7 {
                c.add(false, v, d, "Two large leaps one way", "Keep two leaps in one direction within a 5th, or turn back after the first.");
            }
        } else if leap && semis > 5 && (same || next.0 != 1) && d.midi != b.midi {
            c.add(false, v, d, "Large leap not balanced", format!("After the leap from {} to {}, move back by step in the other direction.", name(a), name(b)));
        }
        if key.raised(b) && key.mode.may_raise(6) && key.degree(b.step) == 6 && d.step != b.step + 1 {
            c.add(true, v, d, "Leading note does not rise", format!("{} is raised to lead to {}. Go up to {} next.", name(b), key.degree_name(0), key.degree_name(0)));
        }
    }
    if let (Some(lowest), Some(highest)) = (evs.iter().min_by_key(|e| e.midi), evs.iter().max_by_key(|e| e.midi)) {
        if highest.step - lowest.step > 9 {
            let last = if highest.start > lowest.start { highest } else { lowest };
            c.add(false, v, last, "Range over a 10th", "Keep the whole line within a 10th so that it is easy to sing.");
        }
        let peaks: Vec<&Ev> = evs.iter().filter(|e| e.midi == highest.midi).collect();
        if done && peaks.len() > 1 && evs.len() > 4 && highest.midi > lowest.midi {
            c.add(false, v, peaks[1], "High point comes twice", format!("A line has more shape with one highest note. Lower one of the {}s.", name(highest)));
        }
    }
}

/// Note values the species asks for. Only finished bars are checked.
fn check_rhythm(c: &mut Checker, score: &Score, v: usize, end: u32) {
    let ex = score.exercise;
    let cantus = v == ex.cantus;
    let total = written(score, v);
    // (index, start, note)
    let mut t = 0;
    let notes: Vec<(usize, u32, Note)> = score.voices[v].notes.iter().enumerate().map(|(i, n)| {
        let s = t;
        t += n.ticks();
        (i, s, *n)
    }).collect();
    let mark = |c: &mut Checker, i: usize, start: u32, title: &str, text: String| {
        let e = Ev { i, start, end: start, step: 0, alter: 0, midi: 0 };
        c.add(true, v, &e, title, text);
    };
    let last_bar = if end > 0 { score.bar_at(end - 1).index } else { 0 };
    if !cantus && total > end {
        if let Some(&(i, s, _)) = notes.iter().find(|n| n.1 + n.2.ticks() > end) {
            mark(c, i, s, "Goes past the cantus", format!("The cantus ends after bar {}. End together with it.", last_bar + 1));
        }
    }
    for b in 0..=last_bar {
        let bar = score.bar(b);
        if bar.end() > total {
            break;
        }
        let four = bar.ticks() == 16;
        let inside: Vec<&(usize, u32, Note)> = notes.iter().filter(|n| n.1 >= bar.start && n.1 < bar.end()).collect();
        let held = notes.iter().any(|n| n.1 < bar.start && n.1 + n.2.ticks() > bar.start);
        let Some(&&(i, s, _)) = inside.first() else {
            // nothing starts here: a note held through the whole bar
            if let Some(n) = notes.iter().rev().find(|n| n.1 < bar.start) {
                mark(c, n.0, n.1, "Note too long", "Shorten it with L2 so that every bar has its own note.".into());
            }
            continue;
        };
        // shape: ticks, negative for rests
        let shape: Vec<i32> = inside.iter().map(|n| n.2.ticks() as i32 * if n.2.step.is_some() { 1 } else { -1 }).collect();
        let whole = shape == [bar.ticks() as i32] && !held;
        if cantus || ex.species == 1 {
            if !whole {
                let who = if cantus { "The cantus has" } else { "Species 1 has" };
                mark(c, i, s, "One note per bar", format!("{who} one note filling each bar. Set the length with L2 and R2 (Y adds a dot)."));
            }
            continue;
        }
        if !four {
            mark(c, i, s, "Use 4/4 or 2/2", format!("Species {} is checked in 4/4 or 2/2. Set it in FN1 > Key and time.", ex.species));
            break;
        }
        if b == last_bar {
            if !whole {
                mark(c, i, s, "End on one long note", "The last bar holds a single 1/1 note, together with the cantus.".into());
            }
            continue;
        }
        let near_end = b + 1 == last_bar;
        let (ok, text) = match ex.species {
            2 => (
                !held && (shape == [8, 8] || (b == 0 && shape == [-8, 8]) || (near_end && whole)),
                "Species 2 has two 1/2 notes in each bar. The first bar may start with a 1/2 rest.",
            ),
            3 => (
                !held && (shape == [4, 4, 4, 4] || (b == 0 && shape == [-4, 4, 4, 4])),
                "Species 3 has four 1/4 notes in each bar. The first bar may start with a 1/4 rest.",
            ),
            4 => {
                let tail = if near_end { 8 } else { 16 };
                let ok = if held { shape == [tail] || shape == [8] } else { shape == [8, tail] || shape == [8, 8] || (b == 0 && shape == [-8, tail]) };
                (ok, "Species 4 starts a 1/1 note on beat 3 and holds it over the barline. Start with a 1/2 rest.")
            }
            _ => {
                let sixteenth = inside.iter().any(|n| n.2.ticks() < 2);
                let rest = inside.iter().any(|n| n.2.step.is_none() && !(b == 0 && n.1 == 0));
                // 1/8 notes come in pairs that start on a beat
                let lone = inside.iter().any(|n| n.2.ticks() == 2 && {
                    let first = n.1 % 4 == 0;
                    let mate = if first { n.1 + 2 } else { n.1.wrapping_sub(2) };
                    !notes.iter().any(|m| m.1 == mate && m.2.ticks() == 2 && m.2.step.is_some())
                });
                (!sixteenth && !rest && !lone, "Species 5 mixes 1/2, 1/4 and tied notes. 1/8 notes come in pairs on one beat; no 1/16 notes or rests.")
            }
        };
        if !ok {
            mark(c, i, s, "Wrong rhythm for the species", text.into());
        } else if ex.species == 4 && b > 0 && !held {
            mark_advice(c, v, i, s, "Barline without a tie", "Species 4 wants a note held into this bar. Without it, only do this when nothing else fits.");
        }
    }
}

fn mark_advice(c: &mut Checker, v: usize, i: usize, start: u32, title: &str, text: &str) {
    let e = Ev { i, start, end: start, step: 0, alter: 0, midi: 0 };
    c.add(false, v, &e, title, text);
}

// ---- between voices ----------------------------------------------------------

/// Ticks where any voice starts a note.
fn attacks(evs: &[Vec<Ev>; 4], active: &[usize]) -> Vec<u32> {
    let mut t: Vec<u32> = active.iter().flat_map(|&v| evs[v].iter().map(|e| e.start)).collect();
    t.sort_unstable();
    t.dedup();
    t
}

/// Is the pair a consonance here, given the lowest sounding note?
fn pair_ok(evs: &[Vec<Ev>; 4], active: &[usize], t: u32, a: &Ev, b: &Ev) -> bool {
    let low = active.iter().filter_map(|&v| at(&evs[v], t)).map(|e| e.midi).min().unwrap_or(0);
    let i = interval(a, b);
    if a.midi == low || b.midi == low {
        consonant(i)
    } else {
        consonant_above_bass(i)
    }
}

enum Weak {
    Fine,
    /// Problem: (title, how to fix).
    Bad(&'static str, String),
}

/// A dissonance that starts on a weak beat must be a passing or neighbour note.
fn weak_dissonance(evs: &[Ev], e: &Ev, species: u8) -> Weak {
    let k = evs.iter().position(|x| x.i == e.i).unwrap_or(0);
    let Some(prev) = k.checked_sub(1).map(|k| &evs[k]) else {
        return Weak::Bad("Starts on a dissonance", "The first note must be a consonance with the cantus.".into());
    };
    let into = e.step - prev.step;
    let Some(next) = evs.get(k + 1) else {
        return if into.abs() == 1 { Weak::Fine } else { Weak::Bad("Leap to a dissonance", format!("A dissonance must be reached by step. Come to {} from the note next to it.", name(e))) };
    };
    let out = next.step - e.step;
    if into.abs() == 1 && out == into {
        return Weak::Fine; // passing
    }
    if species >= 3 {
        if into.abs() == 1 && out == -into {
            return Weak::Fine; // neighbour
        }
        let after = evs.get(k + 2).map(|n| n.step - next.step);
        // cambiata: step down, skip down a 3rd, step up
        if into == -1 && out == -2 && after.is_none_or(|a| a == 1) {
            return Weak::Fine;
        }
        // double neighbour: both sides of a note
        if into.abs() == 1 && out == -2 * into && after.is_none_or(|a| a == into) {
            return Weak::Fine;
        }
    }
    if into.abs() != 1 {
        Weak::Bad("Leap to a dissonance", format!("A dissonance must be reached by step. Come to {} from the note next to it, or choose a consonance.", name(e)))
    } else if out.abs() != 1 {
        Weak::Bad("Leap from a dissonance", format!("{} must be left by step. Go on in the same direction to the next note.", name(e)))
    } else {
        Weak::Bad("Dissonance does not pass", format!("In species 2 a dissonance only passes: after {} go on in the same direction instead of turning back.", name(e)))
    }
}

fn check_dissonance(c: &mut Checker, evs: &[Vec<Ev>; 4], active: &[usize], score: &Score) {
    let species = score.exercise.species;
    let cantus = score.exercise.cantus;
    for t in attacks(evs, active) {
        let strong = score.bar_at(t).start == t;
        for (k, &v) in active.iter().enumerate() {
            for &w in &active[k + 1..] {
                let (Some(a), Some(b)) = (at(&evs[v], t), at(&evs[w], t)) else { continue };
                if (a.start != t && b.start != t) || pair_ok(evs, active, t, a, b) {
                    continue;
                }
                let n = interval_name(interval(a, b));
                // report on the voice the user writes, not on the cantus
                let (mine, me, theirs) = if v == cantus { (w, b, v) } else { (v, a, w) };
                let held = [(v, a), (w, b)].into_iter().find(|(_, e)| e.start < t);
                match held {
                    Some((hv, h)) if strong => check_suspension(c, evs, active, t, hv, h, if hv == v { w } else { v }),
                    Some((hv, _)) => {
                        // the note that starts now is the dissonant one
                        let (xv, x) = if hv == v { (w, b) } else { (v, a) };
                        if let Weak::Bad(title, text) = weak_dissonance(&evs[xv], x, species) {
                            c.add(true, xv, x, format!("{title}: {n}"), text);
                        }
                    }
                    None => {
                        let passing = !strong && [(v, a), (w, b)].into_iter().any(|(xv, x)| matches!(weak_dissonance(&evs[xv], x, species), Weak::Fine));
                        if !passing {
                            let fourth = n == "4th";
                            let text = if fourth {
                                "A 4th above the lowest voice counts as a dissonance. Use a 3rd, 5th, 6th or octave here.".to_string()
                            } else {
                                format!("{} against {} clashes. Use a 3rd, 5th, 6th or octave with the {} here.", name(me), name(if mine == v { b } else { a }), VOICES[theirs])
                            };
                            c.add(true, mine, me, format!("Dissonance on the beat: {n}"), text);
                        }
                    }
                }
            }
        }
    }
}

/// `h` is held over the barline at `t` and clashes with voice `other`.
fn check_suspension(c: &mut Checker, evs: &[Vec<Ev>; 4], active: &[usize], t: u32, hv: usize, h: &Ev, other: usize) {
    let o = at(&evs[other], t).unwrap();
    let n = interval_name(interval(h, o));
    if let Some(p) = at(&evs[other], h.start) {
        if !pair_ok(evs, active, h.start, h, p) {
            c.add(true, hv, h, "Suspension not prepared", format!("{} must be a consonance when it starts, before it is held into the next bar.", name(h)));
            return;
        }
    }
    let k = evs[hv].iter().position(|e| e.i == h.i).unwrap_or(0);
    let Some(r) = evs[hv].get(k + 1) else { return };
    let target = letter(h.step - 1, key_alter(h.step - 1, 0)); // letter only
    if r.step != h.step - 1 {
        let how = if r.step == h.step + 1 { "It goes up" } else { "It leaps away" };
        c.add(true, hv, r, "Suspension resolves wrongly", format!("The held {} is a {n}. {how}, but it must fall by step, to {}.", name(h), &target[..1]));
        return;
    }
    let good = at(&evs[other], r.start).is_none_or(|p| pair_ok(evs, active, r.start, r, p));
    if !good {
        c.add(true, hv, r, "Resolves to a dissonance", format!("{} falls by step as it should, but {} still clashes with the {}. Prepare a different suspension.", name(h), name(r), VOICES[other]));
        return;
    }
    let below = h.midi < o.midi;
    let num = number(interval(h, o).0);
    if below && num != 2 {
        c.add(false, hv, h, "Weak suspension", "In the lower voice the 2-3 suspension works best.");
    } else if !below && num == 2 {
        c.add(false, hv, h, "Weak suspension", "9-8 resolves to an octave and sounds empty. Prefer 7-6 or 4-3.");
    }
}

fn check_motion(c: &mut Checker, evs: &[Vec<Ev>; 4], active: &[usize], score: &Score) {
    let (species, cantus) = (score.exercise.species, score.exercise.cantus);
    let two = active.len() == 2;
    let ticks = attacks(evs, active);
    for (k, &v) in active.iter().enumerate() {
        for &w in &active[k + 1..] {
            let outer = v == active[0] && w == *active.last().unwrap();
            let mine = if v == cantus { w } else { v };
            let with = VOICES[if mine == v { w } else { v }];
            let mut run = 0; // parallel 3rds or 6ths so far
            for p in ticks.windows(2) {
                let (Some(a0), Some(b0), Some(a1), Some(b1)) = (at(&evs[v], p[0]), at(&evs[w], p[0]), at(&evs[v], p[1]), at(&evs[w], p[1])) else { continue };
                let (da, db) = (a1.midi - a0.midi, b1.midi - b0.midi);
                if da == 0 || db == 0 {
                    run = 0;
                    continue;
                }
                let me = if mine == v { a1 } else { b1 };
                let (i0, i1) = (interval(a0, b0), interval(a1, b1));
                let similar = (da > 0) == (db > 0);
                if let Some(kind) = perfect(i1) {
                    if perfect_class(i0) == perfect_class(i1) {
                        let how = if similar { "Parallel" } else { "Consecutive" };
                        c.add(true, mine, me, format!("{how} {kind} with the {with}"), format!(
                            "{} and {} move from one {} to the next, so the voices lose their independence. Use a 3rd or 6th in between.",
                            name(if mine == v { a0 } else { b0 }), name(if mine == v { b0 } else { a0 }), &kind[..kind.len() - 1]));
                    } else if similar {
                        let leap = da.abs() > 2;
                        let one = &kind[..kind.len() - 1];
                        if two || (outer && leap) {
                            let text = format!("Both voices move the same way into {} {one}. Let one go up while the other goes down, or use a 3rd or 6th.", article(one));
                            c.add(two && leap, mine, me, format!("Direct {kind} with the {with}"), text);
                        }
                    }
                }
                let imperfect = |i: (i32, i32)| consonant(i) && perfect(i).is_none();
                run = if similar && imperfect(i0) && imperfect(i1) && number(i0.0) == number(i1.0) { run + 1 } else { 0 };
                if run == 3 {
                    let n = if number(i1.0) == 3 { "3rds" } else { "6ths" };
                    c.add(false, mine, me, format!("Four {n} in a row"), "Three are enough, or one voice just shadows the other. Change direction here.");
                }
            }
            // strong beat to strong beat, when the notes in between do not hide it
            if matches!(species, 2 | 3 | 5) {
                let end = score.voices[cantus].total();
                let bars = if end > 0 { score.bar_at(end - 1).index } else { 0 };
                for b in 0..bars {
                    let (t0, t1) = (score.bar(b).start, score.bar(b + 1).start);
                    let (Some(a0), Some(b0), Some(a1), Some(b1)) = (at(&evs[v], t0), at(&evs[w], t0), at(&evs[v], t1), at(&evs[w], t1)) else { continue };
                    let (i0, i1) = (interval(a0, b0), interval(a1, b1));
                    let same = perfect_class(i1).is_some() && perfect_class(i0) == perfect_class(i1);
                    if same && a0.midi != a1.midi && b0.midi != b1.midi {
                        let me = if mine == v { a1 } else { b1 };
                        let kind = perfect(i1).unwrap();
                        if !c.out.iter().any(|o| o.voice == mine && o.note == me.i && o.title.contains(kind)) {
                            c.add(false, mine, me, format!("{} on two strong beats", capital(kind)), "The ear still connects the first beats of two bars. Use another interval on one of them.");
                        }
                    }
                }
            }
        }
    }
}

fn capital(s: &str) -> String {
    let mut ch = s.chars();
    ch.next().map(|f| f.to_uppercase().collect::<String>() + ch.as_str()).unwrap_or_default()
}

fn check_spacing(c: &mut Checker, evs: &[Vec<Ev>; 4], active: &[usize], end: u32) {
    let ticks = attacks(evs, active);
    let last_start = active.iter().filter_map(|&v| evs[v].last()).map(|e| e.start).max().unwrap_or(0);
    for (k, &v) in active.iter().enumerate() {
        let Some(&w) = active.get(k + 1) else { break };
        // the voice that is written: the one that starts a note, the upper one if both do
        let mut crossed = false;
        for (j, &t) in ticks.iter().enumerate() {
            let (Some(a), Some(b)) = (at(&evs[v], t), at(&evs[w], t)) else { continue };
            let (mine, me) = if a.start == t { (v, a) } else { (w, b) };
            if a.midi < b.midi {
                if !crossed {
                    c.add(true, mine, me, "Voices cross", format!("The {} is below the {} here. Keep the voices in order.", VOICES[v], VOICES[w]));
                }
                crossed = true;
                continue;
            }
            crossed = false;
            let ends = j == 0 || (t == last_start && t < end);
            if a.midi == b.midi && !ends && active.len() == 2 {
                let both = a.start == t && b.start == t;
                c.add(both, mine, me, "Unison in the middle", "Two voices on one note sound like one. Keep unisons for the first and last bar.");
            }
            let gap = a.midi - b.midi;
            let (limit, text) = if active.len() == 2 { (19, "more than a 12th") } else { (12, "more than an octave") };
            if gap > limit && (w < 3 || active.len() == 2) {
                c.add(false, mine, me, "Voices far apart", format!("They are {text} apart. Bring them closer so that they sound together."));
            }
            if let (Some(&t0), true) = (j.checked_sub(1).and_then(|j| ticks.get(j)), a.start == t && b.start == t) {
                if let (Some(a0), Some(b0)) = (at(&evs[v], t0), at(&evs[w], t0)) {
                    if a.midi < b0.midi || b.midi > a0.midi {
                        c.add(false, mine, me, "Voices overlap", "One voice moves past the note the other has just left. Keep each voice in its own space.");
                    }
                }
            }
        }
    }
}

fn check_ends(c: &mut Checker, key: &Key, evs: &[Vec<Ev>; 4], active: &[usize], score: &Score, end: u32) {
    let cantus = score.exercise.cantus;
    let others: Vec<usize> = active.iter().copied().filter(|&v| v != cantus).collect();
    let tonic = key.degree_name(0);
    let lowest = *active.last().unwrap();
    // ---- start
    for &v in &others {
        let e = &evs[v][0];
        let Some(cf) = at(&evs[cantus], e.start) else { continue };
        let i = interval(e, cf);
        if active.len() == 2 {
            let ok = matches!(perfect_class(i), Some(0)) || (v < cantus && perfect_class(i) == Some(7));
            if !ok {
                let text = if v < cantus {
                    format!("Above the cantus, start on an octave, a unison or a 5th: {tonic} or {}.", key.degree_name(4))
                } else {
                    format!("Below the cantus, start on an octave or unison: {tonic}. A 5th below would hide the key.")
                };
                c.add(true, v, e, "Start on a perfect interval", text);
            }
        } else if v == lowest && key.degree(e.step) != 0 {
            c.add(true, v, e, "Bass must start on the tonic", format!("The lowest voice makes the key clear: start on {tonic}."));
        } else if !matches!(key.degree(e.step), 0 | 2 | 4) {
            c.add(true, v, e, "Start on the tonic chord", format!("Use {tonic}, {} or {} in the first chord.", key.degree_name(2), key.degree_name(4)));
        }
    }
    // ---- end: once every voice is complete
    if others.iter().any(|&v| written(score, v) < end) {
        return;
    }
    let final_of = |v: usize| at(&evs[v], end.saturating_sub(1));
    for &v in &others {
        let Some(e) = final_of(v) else { continue };
        if active.len() == 2 || v == lowest {
            if key.degree(e.step) != 0 {
                c.add(true, v, e, "End on the tonic", format!("The last bar needs rest: end on {tonic}, an octave or unison with the cantus."));
            }
        } else if !matches!(key.degree(e.step), 0 | 2 | 4) {
            c.add(true, v, e, "End on the tonic chord", format!("Use {tonic}, {} or {} in the last chord.", key.degree_name(2), key.degree_name(4)));
        }
    }
    let penult = |v: usize| evs[v].len().checked_sub(2).map(|k| evs[v][k]);
    let leads = |v: usize| penult(v).is_some_and(|e| key.is_leading(&e));
    if !active.iter().any(|&v| leads(v)) {
        let cantus_second = penult(cantus).is_some_and(|e| key.degree(e.step) == 1);
        let v = others[0];
        if let (Some(e), true) = (penult(v), cantus_second) {
            let lead = key.degree_name(6);
            let raise = if key.mode.may_raise(6) { " (raise it with X)" } else { "" };
            c.add(true, v, &e, "No leading note before the end", format!("The cantus falls by step to {tonic}. Answer with {lead}{raise} just before the last note, then step up to {tonic}."));
        }
    } else if active.len() == 2 && penult(cantus).is_some_and(|e| key.is_leading(&e)) {
        let v = others[0];
        if let Some(e) = penult(v).filter(|e| key.degree(e.step) != 1) {
            c.add(true, v, &e, "Close by step", format!("The cantus rises to {tonic}. Come down to it from {}.", key.degree_name(1)));
        }
    }
    for &v in &others {
        if let (Some(p), Some(e)) = (penult(v), final_of(v)) {
            if key.is_leading(&p) && e.step != p.step + 1 && !key.mode.may_raise(6) {
                c.add(true, v, e, "Leading note does not rise", format!("{} pulls up to {tonic}. End on the {tonic} just above it.", name(&p)));
            }
        }
    }
}

// ---- cantus firmus -----------------------------------------------------------

/// A random cantus firmus for `voice`: one step per bar. It starts and ends on the tonic,
/// closes 2-1, moves mostly by step and has one high point.
pub fn generate_cantus(rng: &mut Rng, fifths: i8, mode: Mode, voice: usize, bars: u8) -> Option<Vec<i32>> {
    // moves in steps, repeated by weight
    const MOVES: [i32; 32] = [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 2, 2, 2, -2, -2, -2, 3, 4, -3, 7];
    let key = Key::new(fifths, mode);
    let (lo, hi) = RANGES[voice];
    for _ in 0..200_000 {
        let len = if bars == 0 { 8 + rng.below(5) as usize } else { bars.clamp(6, 16) as usize };
        let mut line = vec![0i32];
        while line.len() < len - 2 {
            line.push(line[line.len() - 1] + MOVES[rng.below(32) as usize]);
        }
        line.extend([1, 0]);
        let (min, max) = (*line.iter().min().unwrap(), *line.iter().max().unwrap());
        let gap = (line[len - 2] - line[len - 3]).abs();
        let leaps = line.windows(2).filter(|w| (w[1] - w[0]).abs() > 1).count();
        let busy = (min..=max).any(|s| line.iter().filter(|&&x| x == s).count() > 3);
        if gap == 0 || gap > 2 || !(3..=9).contains(&max) || max - min > 9 || leaps < 1 || leaps > len / 3 || busy {
            continue;
        }
        if line.iter().filter(|&&s| s == max).count() > 1 {
            continue;
        }
        // tonic octave that keeps the line in range, nearest to the middle
        let midi = |s: i32| step_to_midi(s, key_alter(s, fifths));
        let base = (-3..3)
            .map(|o| key.tonic + 7 * o)
            .filter(|&b| midi(b + min) >= lo && midi(b + max) <= hi)
            .min_by_key(|&b| (midi(b + min) + midi(b + max) - lo - hi).abs());
        let Some(base) = base else { continue };
        let evs: Vec<Ev> = line
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let step = base + s;
                let alter = key_alter(step, fifths);
                Ev { i, start: i as u32, end: i as u32 + 1, step, alter, midi: step_to_midi(step, alter) }
            })
            .collect();
        let mut c = Checker { out: Vec::new() };
        check_melody(&mut c, &key, voice, &evs, true, true);
        if c.out.is_empty() {
            return Some(evs.iter().map(|e| e.step).collect());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cantus in one voice, the counterpoint as (step, alter) with one duration each.
    fn exercise(cantus: usize, cf: &[i32], v: usize, cp: &[(Option<i32>, Dur)], species: u8) -> Score {
        let mut s = Score::empty();
        s.exercise = Exercise { cantus, species, ..Default::default() };
        s.voices[cantus].notes = cf.iter().map(|&x| Note::new(x, Dur::Whole)).collect();
        s.voices[v].notes = cp.iter().map(|&(x, d)| Note { step: x, ..Note::new(0, d) }).collect();
        s
    }

    fn whole(steps: &[i32]) -> Vec<(Option<i32>, Dur)> {
        steps.iter().map(|&s| (Some(s), Dur::Whole)).collect()
    }

    fn has(s: &Score, title: &str) -> bool {
        analyse(s).iter().any(|i| i.title.contains(title))
    }

    fn errors(s: &Score) -> Vec<String> {
        analyse(s).into_iter().filter(|i| i.error).map(|i| format!("{}:{} {}", i.voice, i.note, i.title)).collect()
    }

    // D dorian, Fux's first example: cantus D F E D G F A G F E D
    const FUX: [i32; 11] = [1, 3, 2, 1, 4, 3, 5, 4, 3, 2, 1];

    fn fux(cp: &[i32], raise: bool) -> Score {
        let mut s = exercise(3, &FUX.map(|x| x - 7), 1, &whole(cp), 1);
        s.exercise.mode = Mode::Dorian;
        if raise {
            s.voices[1].notes[9].alter = Some(1);
        }
        s
    }

    #[test]
    fn textbook_solution_is_clean() {
        // Fux's answer: A A G A B C C B D C# D
        let s = fux(&[5, 5, 4, 5, 6, 7, 7, 6, 8, 7, 8], true);
        assert_eq!(errors(&s), Vec::<String>::new());
        // without the raised leading note
        assert!(has(&fux(&[5, 5, 4, 5, 6, 7, 7, 6, 8, 7, 8], false), "No leading note"));
    }

    #[test]
    fn unfinished_work_has_no_ending_errors() {
        let s = fux(&[5, 5, 4], false);
        assert_eq!(errors(&s), Vec::<String>::new());
        // a rest waiting to be filled is not a mistake
        let mut s = s;
        s.voices[1].notes.push(Note { step: None, ..Note::new(0, Dur::Whole) });
        assert_eq!(errors(&s), Vec::<String>::new());
    }

    #[test]
    fn parallels_and_dissonances() {
        let cf = [-7, -6, -5, -6, -7]; // C D E D C
        let s = exercise(3, &cf, 0, &whole(&[4, 5, 6, 6, 7]), 1); // G A B: parallel fifths
        assert!(has(&s, "Parallel fifths"));
        let s = exercise(3, &cf, 0, &whole(&[7, 8, 9, 6, 7]), 1);
        assert!(has(&s, "Parallel octaves"));
        let s = exercise(3, &cf, 0, &whole(&[7, 7, 9, 6, 7]), 1); // C over D: 7th
        assert!(has(&s, "Dissonance on the beat: 7th"));
        let s = exercise(3, &cf, 0, &whole(&[7, 4, 7, 6, 7]), 1); // G over D: 4th
        assert!(has(&s, "Dissonance on the beat: 4th"));
        // the fourth is only wrong against the bass
        let s = exercise(3, &cf, 0, &whole(&[9, 8, 7, 6, 7]), 1);
        assert!(has(&s, "Start on a perfect"));
        let s = exercise(3, &cf, 0, &whole(&[7, 6, 4, 6, 9]), 1);
        assert!(has(&s, "End on the tonic"));
    }

    #[test]
    fn interval_numbers() {
        // C D E below C C E: 8, 7, 8; a held note is counted at each cantus note
        let s = exercise(3, &[-7, -6, -5], 0, &whole(&[7, 7, 9]), 1);
        assert_eq!(intervals(&s, 0, 3), [(0, 8, true), (16, 7, false), (32, 8, true)]);
        let s = exercise(3, &[-7, -6], 0, &[(Some(4), Dur::Half), (Some(5), Dur::Whole)], 4);
        assert_eq!(intervals(&s, 3, 0), [(0, 5, true), (8, 6, true), (16, 5, true)]);
    }

    #[test]
    fn crossing_unison_and_direct() {
        let cf = [0, 1, 2, 1, 0];
        assert!(has(&exercise(1, &cf, 0, &whole(&[4, 3, 0, 6, 7]), 1), "Voices cross"));
        assert!(has(&exercise(1, &cf, 0, &whole(&[4, 3, 2, 6, 7]), 1), "Unison in the middle"));
        // C-E up to D-A: both rise into a fifth, the soprano leaps
        assert!(has(&exercise(1, &cf, 0, &whole(&[2, 5, 7, 6, 7]), 1), "Direct fifths"));
    }

    #[test]
    fn melody_rules() {
        let one = |steps: &[i32]| exercise(0, steps, 1, &[], 1);
        assert!(has(&one(&[3, 6, 7, 8, 7]), "Leap of a tritone"));
        assert!(has(&one(&[0, 6, 5, 4, 3]), "Leap of a 7th"));
        assert!(has(&one(&[0, 4, 5, 4, 3]), "not balanced"));
        assert!(has(&one(&[0, 0, 0, 1, 0]), "Note repeated twice"));
        assert!(has(&one(&[0, 2, 4, 6, 7]), "Three leaps one way"));
        let mut s = one(&[0, 1, 2, 1, 0]);
        s.voices[0].notes[1].alter = Some(1);
        assert!(has(&s, "not in the mode"));
    }

    #[test]
    fn species_two_passing_notes() {
        let h = |x: i32| (Some(x), Dur::Half);
        let cf = [-7, -5, -7]; // C E C
        // C5 B4 | G4 .. : B passes? C-B-G leaves the 7th by leap
        let bad = exercise(3, &cf, 0, &[h(7), h(6), h(4), h(5)], 2);
        assert!(has(&bad, "Leap from a dissonance: 7th"), "{:?}", analyse(&bad));
        let good = exercise(3, &cf, 0, &[h(9), h(8), h(7), h(6)], 2); // E D | C B : 9 passes
        assert!(!analyse(&good).iter().any(|i| i.title.contains("dissonance")), "{:?}", analyse(&good));
        let turn = exercise(3, &cf, 0, &[h(9), h(8), h(9), h(8)], 2);
        assert!(has(&turn, "does not pass"));
        // turning back is fine in species 3
        let q = |x: i32| (Some(x), Dur::Quarter);
        let third = exercise(3, &cf, 0, &[q(9), q(8), q(9), q(7)], 3);
        assert!(!has(&third, "issonance"), "{:?}", analyse(&third));
        // wrong note values
        let slow = exercise(3, &cf, 0, &whole(&[7, 9]), 2);
        assert!(has(&slow, "Wrong rhythm"));
    }

    #[test]
    fn species_four_suspensions() {
        let cf = [-6, -5, -6, -7]; // D E D C
        let rest = (None, Dur::Half);
        // D held over E is a 7th, falls to C (6th): good. C held over D (7th) falls to B.
        let good = [rest, (Some(8), Dur::Whole), (Some(7), Dur::Whole), (Some(6), Dur::Half), (Some(7), Dur::Whole)];
        let s = exercise(3, &cf, 0, &good, 4);
        assert_eq!(errors(&s), Vec::<String>::new());
        let up = [rest, (Some(8), Dur::Whole), (Some(9), Dur::Half)];
        let s = exercise(3, &cf, 0, &up, 4);
        let i = analyse(&s).into_iter().find(|i| i.title == "Suspension resolves wrongly").expect("found");
        assert!(i.text.contains("goes up") && i.text.contains("to C"), "{}", i.text);
        // G held from D (4th): not prepared
        let s = exercise(3, &cf, 0, &[rest, (Some(4), Dur::Whole), (Some(3), Dur::Half)], 4);
        assert!(has(&s, "Starts on a dissonance") || has(&s, "not prepared"));
    }

    #[test]
    fn generated_cantus_is_clean_everywhere() {
        let mut rng = Rng::new(7);
        for voice in 0..4 {
            for mode in Mode::ALL {
                for bars in [0u8, 6, 8, 11, 14, 16] {
                    for fifths in [-7i8, -3, 0, 2, 7] {
                        let line = generate_cantus(&mut rng, fifths, mode, voice, bars).unwrap_or_else(|| panic!("{voice} {mode:?} {bars} {fifths}"));
                        if bars > 0 {
                            assert_eq!(line.len(), bars as usize);
                        }
                        let mut s = Score::empty();
                        s.key_fifths = fifths;
                        s.exercise = Exercise { cantus: voice, mode, ..Default::default() };
                        s.voices[voice].notes = line.iter().map(|&x| Note::new(x, Dur::Whole)).collect();
                        assert!(analyse(&s).is_empty(), "{:?}", analyse(&s));
                    }
                }
            }
        }
    }

    /// Depth-first search for a first-species answer with no errors.
    fn solve(s: &mut Score, v: usize, budget: &mut u32) -> bool {
        let cf = s.exercise.cantus;
        let i = s.voices[v].notes.len();
        if i == s.voices[cf].notes.len() {
            return true;
        }
        let (fifths, mode) = (s.key_fifths, s.exercise.mode);
        let last = s.voices[v].notes.last().and_then(|n| n.step).unwrap_or(s.voices[cf].notes[0].step.unwrap() + if v < cf { 7 } else { -7 });
        for d in [0, 1, -1, 2, -2, 3, -3, 4, -4] {
            for raise in [false, true] {
                if *budget == 0 {
                    return false;
                }
                let step = last + d;
                let alter = raise.then(|| key_alter(step, fifths) + 1).filter(|_| mode.may_raise(6));
                if raise && alter.is_none() {
                    continue;
                }
                *budget -= 1;
                s.voices[v].notes.push(Note { alter, ..Note::new(step, Dur::Whole) });
                if !analyse(s).iter().any(|x| x.error) && solve(s, v, budget) {
                    return true;
                }
                s.voices[v].notes.pop();
            }
        }
        false
    }

    #[test]
    fn generated_exercises_can_be_solved() {
        let mut rng = Rng::new(99);
        for (cf, v) in [(3, 2), (3, 0), (1, 0), (0, 1), (2, 3)] {
            for mode in Mode::ALL {
                for _ in 0..4 {
                    let line = generate_cantus(&mut rng, 0, mode, cf, 9).unwrap();
                    let mut s = Score::empty();
                    s.exercise = Exercise { cantus: cf, mode, ..Default::default() };
                    s.voices[cf].notes = line.iter().map(|&x| Note::new(x, Dur::Whole)).collect();
                    assert!(solve(&mut s, v, &mut 60_000), "no answer: {mode:?} {cf} {v} {line:?}");
                }
            }
        }
    }
}
