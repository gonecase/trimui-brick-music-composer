//! Writes a rhythm from the nine base rhythms: one or two bars that come back, answer each other,
//! change a little and end on a longer note.

use super::note::{beat, Note, NINE, TRIPLET};
use crate::program::Level;
use satb::names::Rng;

/// What to write.
#[derive(Clone, Copy, Debug)]
pub struct Wish {
    pub bars: u32,
    pub beats: u32,
    /// 1 to 7.
    pub level: u32,
    /// Which of the nine may be used.
    pub pool: [bool; 9],
}

/// What is new at each level; the last one adds rests and ties.
const NEW: [&[usize]; 7] = [&[0, 1], &[2], &[3, 4], &[5], &[6, 7], &[TRIPLET], &[]];
pub const LEVELS: u32 = NEW.len() as u32;

pub fn level_name(level: u32) -> &'static str {
    ["quarters, eighths", "four sixteenths", "2+1+1 and 1+1+2", "3+1", "1+3 and 1+2+1", "triplets", "rests and ties"][level as usize - 1]
}

/// Base rhythms up to a level.
pub fn pool(level: u32) -> [bool; 9] {
    std::array::from_fn(|i| NEW[..level as usize].iter().any(|n| n.contains(&i)))
}

/// How well each of the nine ends a phrase, the best first.
const LANDING: [usize; 9] = [0, 6, 1, 4, 8, 3, 5, 7, 2];

/// Bars that come back have the same letter; a small letter is that bar with another end.
fn form(bars: u32, rng: &mut Rng) -> &'static str {
    let forms: &[&str] = match bars {
        1 => &["A"],
        2 => &["Aa", "AB"],
        3 => &["AAB", "ABA"],
        4 => &["AABA", "ABAB", "AaBA", "ABAb"],
        5 => &["AABAB", "ABABa"],
        6 => &["AABAAB", "ABCABC", "AaBAaB"],
        7 => &["AABAABA", "ABABCAB"],
        _ => &["AABAAABA", "ABABCCAB", "ABACABAC", "AaBAAaBC"],
    };
    forms[rng.below(forms.len() as u64) as usize]
}

type Bar = Vec<Vec<Note>>;

struct Writer<'a> {
    rng: &'a mut Rng,
    /// What may be used, and the part of it that this level is about.
    all: Vec<usize>,
    own: Vec<usize>,
    /// How many of `own` are new here.
    new: usize,
}

impl Writer<'_> {
    fn below(&mut self, n: usize) -> usize {
        self.rng.below(n as u64) as usize
    }

    fn pick(&mut self, list: &[usize]) -> usize {
        list[self.below(list.len())]
    }

    /// Numbers of base rhythms for a bar; `turn` chooses which of the new ones it surely has.
    fn bar(&mut self, beats: usize, turn: usize) -> Vec<usize> {
        let mut out: Vec<usize> = Vec::new();
        for i in 0..beats {
            // something new in about half of the beats, but no rhythm three times in a row
            let from = if self.below(5) < 2 { self.own.clone() } else { self.all.clone() };
            let twice = i >= 2 && out[i - 1] == out[i - 2];
            let from = match from.iter().copied().filter(|r| !twice || *r != out[i - 1]).collect::<Vec<_>>() {
                f if f.is_empty() => self.all.clone(),
                f => f,
            };
            out.push(self.pick(&from));
        }
        // surely one or two of the new ones, each in its own half and not where the phrase may land
        let must = self.new.min(if beats > 2 { 2 } else { 1 });
        let free = beats - 1;
        let sure: Vec<usize> = (0..must).map(|k| self.own[(turn + k) % self.own.len()]).collect();
        if sure.iter().any(|r| !out[..free].contains(r)) {
            for (k, r) in sure.into_iter().enumerate() {
                let (from, to) = if must == 2 { (k * (beats / 2), ((k + 1) * (beats / 2)).min(free)) } else { (0, free) };
                out[from + self.below(to - from)] = r;
            }
        }
        out
    }

    /// One tie over a beat and one rest, if there is room before beat `free`.
    fn rests_and_ties(&mut self, bar: &mut Bar, free: usize) {
        let many: Vec<usize> = self.all.iter().copied().filter(|&r| r == TRIPLET || NINE[r].len() > 1).collect();
        if many.is_empty() {
            return;
        }
        if free < 2 {
            if bar[0].len() < 2 {
                bar[0] = beat(self.pick(&many));
            }
            let i = 1 + self.below(bar[0].len() - 1);
            bar[0][i] = bar[0][i].rest();
            return;
        }
        let k = self.below(free - 1);
        if bar[k + 1].len() < 2 {
            bar[k + 1] = beat(self.pick(&many));
        }
        if let Some(n) = bar[k].last_mut() {
            n.tie = true;
        }
        // a rest away from the tie and from the start of the bar
        let mut places = Vec::new();
        for (b, notes) in bar.iter().enumerate().take(free) {
            for i in 0..notes.len() {
                let tied = (b == k && i + 1 == notes.len()) || (b == k + 1 && i == 0);
                if !tied && (b, i) != (0, 0) {
                    places.push((b, i));
                }
            }
        }
        let (b, i) = places[self.below(places.len())];
        bar[b][i] = bar[b][i].rest();
    }
}

/// A phrase that fills `bars` bars exactly.
pub fn phrase(w: Wish, rng: &mut Rng) -> Vec<Note> {
    // the first numbers of similar seeds are alike
    (0..4).for_each(|_| {
        rng.below(2);
    });
    let mut all: Vec<usize> = (0..9).filter(|&i| w.pool[i]).collect();
    if all.is_empty() {
        all.push(0);
    }
    let mut own: Vec<usize> = NEW[w.level as usize - 1].iter().copied().filter(|r| all.contains(r)).collect();
    let new = own.len();
    if own.is_empty() {
        own = all.clone();
    }
    let landing = LANDING.into_iter().find(|r| all.contains(r)).unwrap_or(0);
    let beats = w.beats as usize;
    let form = form(w.bars, rng);
    let mut wr = Writer { rng, all, own, new };
    let mut motifs: Vec<(char, Bar)> = Vec::new();
    for (turn, name) in ['A', 'B', 'C'].into_iter().enumerate() {
        let mut bar: Bar = wr.bar(beats, turn).into_iter().map(beat).collect();
        if w.level == LEVELS {
            // in a phrase of one bar the last beat is for the landing
            wr.rests_and_ties(&mut bar, if w.bars == 1 { beats - 1 } else { beats });
        }
        motifs.push((name, bar));
    }
    let mut bars: Vec<Bar> = Vec::new();
    for c in form.chars() {
        let mut bar = motifs.iter().find(|m| m.0 == c.to_ascii_uppercase()).map(|m| m.1.clone()).unwrap_or_default();
        if c.is_ascii_lowercase() {
            let old = super::note::which(&bar[beats - 1]);
            let others: Vec<usize> = wr.all.iter().copied().filter(|r| Some(*r) != old).collect();
            if !others.is_empty() {
                bar[beats - 1] = beat(wr.pick(&others));
                untie(&mut bar);
            }
        }
        bars.push(bar);
    }
    if let Some(bar) = bars.last_mut() {
        bar[beats - 1] = beat(landing);
        untie(bar);
        if let Some(n) = bar[beats - 1].last_mut() {
            n.level = Some(Level::Accent);
        }
    }
    let mut notes: Vec<Note> = bars.into_iter().flatten().flatten().collect();
    notes[0].level = Some(Level::Accent);
    notes
}

/// The last beat is new: nothing is held into it.
fn untie(bar: &mut Bar) {
    let n = bar.len();
    if let Some(last) = bar[n - 2].last_mut() {
        last.tie = false;
    }
}

#[cfg(test)]
mod tests {
    use super::super::note::{total, which, BEAT};
    use super::*;

    fn shapes(notes: &[Note]) -> Vec<usize> {
        let (mut out, mut from, mut t) = (Vec::new(), 0, 0);
        for (i, n) in notes.iter().enumerate() {
            t += n.ticks();
            if t % BEAT == 0 {
                out.push(which(&notes[from..=i]).expect("one of the nine"));
                from = i + 1;
            }
        }
        out
    }

    #[test]
    fn every_level_fills_every_bar_with_its_own_rhythms() {
        for level in 1..=LEVELS {
            for (bars, beats) in (1..=8).flat_map(|b| (2..=7).map(move |n| (b, n))) {
                for seed in 1..=40 {
                    let w = Wish { bars, beats, level, pool: pool(level) };
                    let notes = phrase(w, &mut Rng::new(seed));
                    let at = format!("level {level}, {bars} bars of {beats}, seed {seed}");
                    assert_eq!(total(&notes), bars * beats * BEAT, "{at}");
                    let s = shapes(&notes);
                    assert_eq!(s.len() as u32, bars * beats, "{at}");
                    assert!(s.iter().all(|r| w.pool[*r]), "{at}");
                    let own = NEW[level as usize - 1];
                    let found = own.iter().filter(|r| s.contains(r)).count();
                    assert!(found >= own.len().min(if beats > 2 { 2 } else { 1 }), "{at}: {s:?}");
                    assert_eq!(s.last(), Some(&0), "{at}: lands on a quarter");
                    let (rests, ties) = (notes.iter().any(|n| n.level.is_none()), notes.iter().any(|n| n.tie));
                    assert_eq!(rests, level == LEVELS, "{at}");
                    assert_eq!(ties, level == LEVELS && bars * beats > 2, "{at}");
                    for p in notes.windows(2).filter(|p| p[0].tie) {
                        assert!(p[0].level.is_some() && p[1].level.is_some(), "{at}");
                    }
                    if bars >= 3 {
                        let bar = |i: u32| &s[(i * beats) as usize..((i + 1) * beats) as usize];
                        // the last beat may be a variation
                        let same = |a: u32, b: u32| bar(a)[..beats as usize - 1] == bar(b)[..beats as usize - 1];
                        assert!((0..bars).any(|a| (0..a).any(|b| same(a, b))), "{at}: no bar comes back");
                    }
                }
            }
        }
    }

    #[test]
    fn the_same_seed_writes_the_same() {
        let w = Wish { bars: 4, beats: 4, level: 7, pool: pool(7) };
        let write = |seed| phrase(w, &mut Rng::new(seed));
        assert_eq!(write(5), write(5));
        assert!((1..20).any(|s| write(s) != write(5)));
    }

    #[test]
    fn any_choice_of_rhythms_works() {
        for mask in 0..512u32 {
            let pool: [bool; 9] = std::array::from_fn(|i| mask >> i & 1 == 1);
            for level in [1, 4, 7] {
                let notes = phrase(Wish { bars: 2, beats: 3, level, pool }, &mut Rng::new(mask as u64 + 1));
                assert_eq!(total(&notes), 6 * BEAT);
                assert!(mask == 0 || shapes(&notes).iter().all(|r| pool[*r]));
            }
        }
    }
}
