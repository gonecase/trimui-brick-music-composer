//! What a bar asks of the reader. Missed bars are counted by these tags, so the history can say
//! what is hard for you.

use crate::music::{key_title, position_name, Piece};
use std::collections::{BTreeMap, BTreeSet};

/// Something a bar can have. The order is the order of lists on screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Tag {
    /// Sharps (flats are negative) and minor.
    Key(i8, bool),
    Position(u8),
    /// The hand moves to another position at the start of the bar.
    Shift,
    /// Notes on the three low strings.
    LowStrings,
    /// More than one ledger line above or below the staff.
    Ledger,
    /// A fifth or more between two notes.
    Leaps,
    Accidentals,
    /// Two or more notes at once.
    Chords,
    /// Two voices.
    Bass,
    Rests,
    Eighths,
    Dotted,
    /// Long notes that start between the beats.
    Syncopation,
    Ties,
    Sixteenths,
    Triplets,
    /// 6/8, 9/8, 12/8.
    Compound,
    /// The music goes on somewhere else after the bar.
    Repeats,
}

const PLAIN: [(Tag, &str, &str); 16] = [
    (Tag::Shift, "shift", "position shifts"),
    (Tag::LowStrings, "low", "low strings"),
    (Tag::Ledger, "ledger", "ledger lines"),
    (Tag::Leaps, "leaps", "wide leaps"),
    (Tag::Accidentals, "accidentals", "accidentals"),
    (Tag::Chords, "chords", "notes together"),
    (Tag::Bass, "bass", "two voices"),
    (Tag::Rests, "rests", "rests"),
    (Tag::Eighths, "eighths", "eighth notes"),
    (Tag::Dotted, "dotted", "dotted rhythms"),
    (Tag::Syncopation, "syncopation", "syncopation"),
    (Tag::Ties, "ties", "ties"),
    (Tag::Sixteenths, "sixteenths", "sixteenths"),
    (Tag::Triplets, "triplets", "triplets"),
    (Tag::Compound, "compound", "6/8 and its kind"),
    (Tag::Repeats, "repeats", "repeats"),
];

impl Tag {
    /// Name in the history; do not change one.
    pub fn id(self) -> String {
        match self {
            Tag::Key(k, minor) => format!("key:{k}{}", if minor { "m" } else { "" }),
            Tag::Position(p) => format!("pos:{p}"),
            t => PLAIN.iter().find(|x| x.0 == t).map_or(String::new(), |x| x.1.into()),
        }
    }

    pub fn parse(id: &str) -> Option<Tag> {
        if let Some(k) = id.strip_prefix("key:") {
            let (k, minor) = k.strip_suffix('m').map_or((k, false), |k| (k, true));
            return k.parse().ok().filter(|k| (-7..=7).contains(k)).map(|k| Tag::Key(k, minor));
        }
        if let Some(p) = id.strip_prefix("pos:") {
            return p.parse().ok().filter(|&p| p <= crate::music::MAX_POSITION).map(Tag::Position);
        }
        PLAIN.iter().find(|x| x.1 == id).map(|x| x.0)
    }

    pub fn name(self) -> String {
        match self {
            Tag::Key(k, minor) => key_title(k, minor),
            Tag::Position(0) => "open position".into(),
            Tag::Position(p) => format!("position {}", position_name(p)),
            t => PLAIN.iter().find(|x| x.0 == t).map_or(String::new(), |x| x.2.into()),
        }
    }
}

/// Everything in one bar.
pub fn tags(p: &Piece, bar: usize) -> BTreeSet<Tag> {
    let mut out = BTreeSet::new();
    let b = p.bars[bar];
    let notes = p.in_bar(bar);
    if p.meter.compound() {
        out.insert(Tag::Compound);
    }
    if p.jump(bar).is_some() {
        out.insert(Tag::Repeats);
    }
    let pulse = p.meter.pulse();
    for (i, n) in notes.iter().enumerate() {
        if n.pitches.is_empty() {
            if !(p.pickup && bar == 0 && i == 0) {
                out.insert(Tag::Rests);
            }
            continue;
        }
        match n.ticks {
            _ if n.triplet => out.insert(Tag::Triplets),
            3 => out.insert(Tag::Sixteenths),
            6 => out.insert(Tag::Eighths),
            9 => out.insert(Tag::Dotted) | out.insert(Tag::Sixteenths),
            // in 6/8 a dotted quarter is one beat, and easy
            18 | 36 if !p.meter.compound() => out.insert(Tag::Dotted),
            _ => false,
        };
        if n.tied {
            out.insert(Tag::Ties);
        }
        let at = (n.start - b.start) % pulse;
        if at > 0 && at + n.ticks > pulse {
            out.insert(Tag::Syncopation);
        }
    }
    if p.rhythm {
        return out;
    }
    out.insert(Tag::Key(b.key, b.minor));
    out.insert(Tag::Position(b.position));
    if bar > 0 && p.bars[bar - 1].position != b.position {
        out.insert(Tag::Shift);
    }
    let bass = p.bass_in_bar(bar);
    if bass.iter().any(|n| !n.pitches.is_empty()) {
        out.insert(Tag::Bass);
    }
    if notes.iter().chain(bass).any(|n| n.pitches.len() > 1) {
        out.insert(Tag::Chords);
    }
    for x in notes.iter().chain(bass).flat_map(|n| &n.pitches) {
        if x.string < 3 {
            out.insert(Tag::LowStrings);
        }
        // written an octave higher: middle C is 0, the staff goes from 2 to 10
        if !(-2..=14).contains(&(x.step + 7)) {
            out.insert(Tag::Ledger);
        }
        if x.alter != satb::model::key_alter(x.step, b.key) {
            out.insert(Tag::Accidentals);
        }
    }
    let top: Vec<i32> = notes.iter().filter_map(|n| n.pitches.last()).map(|x| x.step).collect();
    if top.windows(2).any(|w| (w[0] - w[1]).abs() >= 4) {
        out.insert(Tag::Leaps);
    }
    out
}

/// For each tag: bars read that have it, and how many of those were missed.
pub fn count(p: &Piece, read: &[bool], missed: &[bool]) -> BTreeMap<String, [u32; 2]> {
    let mut out: BTreeMap<String, [u32; 2]> = BTreeMap::new();
    for bar in (0..p.bars.len()).filter(|&b| read.get(b) == Some(&true)) {
        for t in tags(p, bar) {
            let e = out.entry(t.id()).or_default();
            e[0] += 1;
            e[1] += (missed.get(bar) == Some(&true)) as u32;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::music::{generate, Request};
    use satb::names::Rng;

    #[test]
    fn ids_come_back() {
        let mut all: Vec<Tag> = PLAIN.iter().map(|x| x.0).collect();
        all.extend([Tag::Key(-3, true), Tag::Key(0, false), Tag::Position(0), Tag::Position(12)]);
        for t in all {
            assert_eq!(Tag::parse(&t.id()), Some(t));
            assert!(!t.name().is_empty());
        }
        assert_eq!(Tag::parse("key:99"), None);
        assert_eq!(Tag::parse("later"), None);
    }

    #[test]
    fn counts_only_what_was_read() {
        let mut rng = Rng::new(2);
        for level in 1..=30 {
            let p = generate(level, &Request::default(), &mut rng);
            let n = p.bars.len();
            let read: Vec<bool> = (0..n).map(|b| b >= 2).collect();
            let missed: Vec<bool> = (0..n).map(|b| b <= 3).collect();
            let c = count(&p, &read, &missed);
            let positions = c.iter().filter(|(k, _)| k.starts_with("pos:"));
            let sum = positions.fold([0, 0], |a, (_, v)| [a[0] + v[0], a[1] + v[1]]);
            assert_eq!(sum, [n as u32 - 2, 2]);
        }
    }

    #[test]
    fn harder_music_has_more_in_it() {
        let mut rng = Rng::new(7);
        let mut mean = |level| {
            let p: Vec<_> = (0..20).map(|_| generate(level, &Request::default(), &mut rng)).collect();
            let bars: usize = p.iter().map(|p| p.bars.len()).sum();
            p.iter().flat_map(|p| (0..p.bars.len()).map(|b| tags(p, b).len())).sum::<usize>() as f32 / bars as f32
        };
        let (a, b, c) = (mean(1), mean(12), mean(28));
        assert!(a < b && b < c, "{a} {b} {c}");
    }
}
