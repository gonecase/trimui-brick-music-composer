//! Notes without pitch: how long, how loud, and which lengths fill a stretch of time.

use crate::program::Level;
use satb::model::Dur;
use serde::{Deserialize, Serialize};

/// Ticks in a beat: holds dotted sixteenths and triplet sixteenths.
pub const BEAT: u32 = 24;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Note {
    pub dur: Dur,
    /// Not together with `triplet`, which wins.
    pub dotted: bool,
    /// Three in the time of two.
    pub triplet: bool,
    /// None is a rest.
    pub level: Option<Level>,
    /// Held on into the next note, which does not sound again.
    pub tie: bool,
}

impl Default for Note {
    fn default() -> Self {
        Self { dur: Dur::Quarter, dotted: false, triplet: false, level: Some(Level::Normal), tie: false }
    }
}

impl Note {
    pub fn ticks(&self) -> u32 {
        let t = self.dur.ticks() * 6;
        match (self.triplet, self.dotted) {
            (true, _) => t * 2 / 3,
            (_, true) => t * 3 / 2,
            _ => t,
        }
    }

    pub fn rest(self) -> Self {
        Self { level: None, tie: false, ..self }
    }

    /// "1/8 dotted".
    pub fn name(&self) -> String {
        let kind = if self.triplet { " triplet" } else if self.dotted { " dotted" } else { "" };
        format!("{}{kind}", self.dur.name())
    }
}

pub fn total(notes: &[Note]) -> u32 {
    notes.iter().map(Note::ticks).sum()
}

/// All lengths a note can have, the longest first; triplets apart.
fn lengths(triplet: bool) -> impl Iterator<Item = Note> {
    [Dur::Whole, Dur::Half, Dur::Quarter, Dur::Eighth, Dur::Sixteenth].into_iter().flat_map(move |dur| {
        let n = Note { dur, triplet, ..Note::default() };
        let dotted = (!triplet).then_some(Note { dotted: true, ..n });
        dotted.into_iter().chain([n])
    })
}

/// Lengths that fill `ticks` exactly, longest first. None if there are none, as for 5 ticks.
pub fn fill(ticks: u32) -> Option<Vec<Note>> {
    if ticks == 0 {
        return Some(Vec::new());
    }
    let odd = !ticks.is_multiple_of(3);
    let all: Vec<Note> = lengths(odd).chain(lengths(!odd)).collect();
    if let Some(n) = all.iter().find(|n| n.ticks() == ticks) {
        return Some(vec![*n]);
    }
    all.iter().filter(|n| n.ticks() < ticks).find_map(|n| {
        let mut rest = fill(ticks - n.ticks())?;
        rest.insert(0, *n);
        Some(rest)
    })
}

/// The nine rhythms of one beat that everything else is made of, in sixteenths; the last one is a triplet.
pub const NINE: [&[u32]; 9] = [&[4], &[2, 2], &[1, 1, 1, 1], &[2, 1, 1], &[1, 1, 2], &[3, 1], &[1, 3], &[1, 2, 1], &[]];
pub const TRIPLET: usize = 8;

/// The notes of one of the nine.
pub fn beat(i: usize) -> Vec<Note> {
    let note = |dur, dotted| Note { dur, dotted, ..Note::default() };
    if i == TRIPLET {
        return vec![Note { triplet: true, ..note(Dur::Eighth, false) }; 3];
    }
    let sixteenths = NINE[i].iter().map(|n| match n {
        1 => note(Dur::Sixteenth, false),
        2 => note(Dur::Eighth, false),
        3 => note(Dur::Eighth, true),
        _ => note(Dur::Quarter, false),
    });
    sixteenths.collect()
}

/// Which of the nine has these lengths.
pub fn which(notes: &[Note]) -> Option<usize> {
    let same = |a: &[Note]| a.len() == notes.len() && a.iter().zip(notes).all(|(a, b)| a.ticks() == b.ticks());
    (0..NINE.len()).find(|&i| same(&beat(i)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_fill_time() {
        for t in 0..400 {
            match fill(t) {
                Some(n) => assert_eq!(total(&n), t),
                None => assert!([1, 2, 3, 5, 7, 11].contains(&t), "{t}"),
            }
        }
        let names = |t| fill(t).unwrap().iter().map(Note::name).collect::<Vec<_>>().join(" ");
        assert_eq!((names(30), names(20)), ("1/4 1/16".into(), "1/4 triplet 1/16 triplet".into()));
    }

    #[test]
    fn the_nine_are_one_beat_each() {
        for i in 0..9 {
            assert_eq!((total(&beat(i)), which(&beat(i))), (BEAT, Some(i)));
        }
    }
}
