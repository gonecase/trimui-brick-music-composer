//! Guitar fingering for the four voices on one guitar.
//!
//! The score is cut into slices at every note onset. For each slice we try every way to place
//! the sounding notes on strings and keep the cheapest few (beam search over the whole piece).
//! Costs prefer: small left-hand span, little hand movement, low frets, each voice staying on
//! the same string, and higher voices on higher strings (so S, A, T, B keep their own lanes).

#![allow(clippy::needless_range_loop)] // voices are indexed across parallel arrays

use crate::model::Score;

pub const MAX_FRET: u8 = 19;
/// Largest comfortable distance between the lowest and highest fretted note.
pub const MAX_SPAN: u8 = 4;
const BEAM: usize = 24;
/// Shapes wider than this are not even tried.
const HARD_SPAN: u8 = MAX_SPAN + 3;
const UNPLACED: f32 = 1000.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pos {
    /// 0 = lowest string.
    pub string: u8,
    pub fret: u8,
}

/// Every string/fret that plays `midi`, lowest string first.
pub fn positions(midi: u8, tuning: &[u8]) -> Vec<Pos> {
    tuning
        .iter()
        .enumerate()
        .filter_map(|(s, &open)| {
            let fret = midi.checked_sub(open)?;
            (fret <= MAX_FRET).then_some(Pos { string: s as u8, fret })
        })
        .collect()
}

#[derive(Clone, Debug, Default)]
pub struct Fingering {
    /// Per voice, per note: position, or `None` for rests and unplayable notes.
    pub pos: [Vec<Option<Pos>>; 4],
    /// Per voice, per note: pitch has a position but could not be placed (string conflict),
    /// or the pitch is outside the guitar's range.
    pub unplayable: [Vec<bool>; 4],
    /// Onset ticks where the chosen shape is wider than `MAX_SPAN`.
    pub stretch: Vec<u32>,
}

impl Fingering {
    pub fn get(&self, voice: usize, idx: usize) -> Option<Pos> {
        self.pos[voice].get(idx).copied().flatten()
    }

    pub fn is_unplayable(&self, voice: usize, idx: usize) -> bool {
        self.unplayable[voice].get(idx).copied().unwrap_or(false)
    }
}

struct N {
    start: u32,
    end: u32,
    midi: Option<u8>,
    forced: Option<u8>,
}

#[derive(Clone)]
struct State {
    /// Per voice: (note index, position) of the note sounding in this slice.
    held: [Option<(usize, Option<Pos>)>; 4],
    last_string: [Option<u8>; 4],
    center: Option<f32>,
    cost: f32,
    back: usize,
    span: u8,
}

fn span_of(held: &[Option<(usize, Option<Pos>)>; 4]) -> (u8, Option<f32>) {
    let frets: Vec<u8> = held.iter().flatten().filter_map(|(_, p)| *p).map(|p| p.fret).filter(|&f| f > 0).collect();
    if frets.is_empty() {
        return (0, None);
    }
    let (lo, hi) = (*frets.iter().min().unwrap(), *frets.iter().max().unwrap());
    (hi - lo, Some(frets.iter().map(|&f| f as f32).sum::<f32>() / frets.len() as f32))
}

pub fn solve(score: &Score) -> Fingering {
    let tuning = &score.tuning;
    let notes: Vec<Vec<N>> = score
        .voices
        .iter()
        .map(|v| {
            let mut t = 0;
            v.notes
                .iter()
                .map(|n| {
                    let start = t;
                    t += n.ticks();
                    N { start, end: t, midi: score.midi_at(n, start), forced: n.string }
                })
                .collect()
        })
        .collect();

    let mut out = Fingering::default();
    for v in 0..4 {
        out.pos[v] = vec![None; notes[v].len()];
        out.unplayable[v] = notes[v].iter().map(|n| n.midi.is_some_and(|m| positions(m, tuning).is_empty())).collect();
    }

    let mut slices: Vec<u32> =
        notes.iter().flatten().filter(|n| n.midi.is_some()).map(|n| n.start).collect();
    slices.sort_unstable();
    slices.dedup();
    if slices.is_empty() {
        return out;
    }

    let root = State { held: [None; 4], last_string: [None; 4], center: None, cost: 0.0, back: 0, span: 0 };
    let mut beams: Vec<Vec<State>> = Vec::with_capacity(slices.len());

    for &tick in &slices {
        // which note of each voice sounds now, and does it start now?
        let mut sounding: [Option<(usize, bool)>; 4] = [None; 4];
        for v in 0..4 {
            if let Some(i) = notes[v].iter().position(|n| n.start <= tick && tick < n.end && n.midi.is_some()) {
                sounding[v] = Some((i, notes[v][i].start == tick));
            }
        }
        // options for each new note
        let mut opts: Vec<(usize, usize, Vec<Option<Pos>>)> = Vec::new();
        for v in 0..4 {
            if let Some((i, true)) = sounding[v] {
                let n = &notes[v][i];
                let mut all = positions(n.midi.unwrap(), tuning);
                if let Some(s) = n.forced {
                    if all.iter().any(|p| p.string == s) {
                        all.retain(|p| p.string == s);
                    }
                }
                let mut o: Vec<Option<Pos>> = all.into_iter().map(Some).collect();
                o.push(None);
                opts.push((v, i, o));
            }
        }

        let prev: Vec<State> = beams.last().cloned().unwrap_or_else(|| vec![root.clone()]);
        let mut cand: Vec<State> = Vec::new();
        for (pi, p) in prev.iter().enumerate() {
            let mut base = p.clone();
            base.back = pi;
            for v in 0..4 {
                base.held[v] = match sounding[v] {
                    // held from the previous slice: same position as there
                    Some((i, false)) => p.held[v].filter(|(held_i, _)| *held_i == i).or(Some((i, None))),
                    _ => None,
                };
            }
            expand(&opts, 0, base, p, &mut cand);
        }
        cand.sort_by(|a, b| a.cost.total_cmp(&b.cost));
        cand.truncate(BEAM);
        beams.push(cand);
    }

    // walk back from the best final state
    let mut k = beams.len() - 1;
    let mut si = 0;
    loop {
        let st = &beams[k][si];
        for v in 0..4 {
            if let Some((i, p)) = st.held[v] {
                if notes[v][i].start == slices[k] {
                    out.pos[v][i] = p;
                    if p.is_none() {
                        out.unplayable[v][i] = true;
                    }
                }
            }
        }
        if st.span > MAX_SPAN {
            out.stretch.push(slices[k]);
        }
        if k == 0 {
            break;
        }
        si = st.back;
        k -= 1;
    }
    out.stretch.reverse();
    out
}

fn expand(
    opts: &[(usize, usize, Vec<Option<Pos>>)],
    k: usize,
    st: State,
    prev: &State,
    cand: &mut Vec<State>,
) {
    if k == opts.len() {
        if let Some(s) = finish(st, prev) {
            cand.push(s);
        }
        return;
    }
    let (v, i, ref o) = opts[k];
    let free = |p: &Pos| !st.held.iter().flatten().any(|(_, q)| q.is_some_and(|q| q.string == p.string));
    let narrow = |p: &Pos| {
        let mut h = st.held;
        h[v] = Some((i, Some(*p)));
        p.fret == 0 || span_of(&h).0 <= HARD_SPAN
    };
    // skip very wide shapes, unless that would leave the note with nowhere to go
    let mut allowed: Vec<Option<Pos>> = o.iter().flatten().filter(|p| free(p) && narrow(p)).map(|p| Some(*p)).collect();
    if allowed.is_empty() {
        allowed = o.iter().flatten().filter(|p| free(p)).map(|p| Some(*p)).collect();
    }
    allowed.push(None);
    for p in &allowed {
        let mut s = st.clone();
        s.held[v] = Some((i, *p));
        s.cost += match p {
            None => UNPLACED,
            Some(p) => {
                let mut c = p.fret as f32 * 0.15;
                if let Some(ls) = prev.last_string[v] {
                    c += 0.8 * (p.string as f32 - ls as f32).abs();
                }
                c
            }
        };
        expand(opts, k + 1, s, prev, cand);
    }
}

fn finish(mut s: State, prev: &State) -> Option<State> {
    let (span, center) = span_of(&s.held);
    s.span = span;
    if span > MAX_SPAN {
        s.cost += 40.0 * (span - MAX_SPAN) as f32;
    }
    if let (Some(a), Some(b)) = (center, prev.center) {
        s.cost += 0.5 * (a - b).abs();
    }
    // keep lanes: a higher voice (lower index) on a lower string is an inversion
    for a in 0..4 {
        for b in (a + 1)..4 {
            let sa = s.held[a].and_then(|(_, p)| p).map(|p| p.string);
            let sb = s.held[b].and_then(|(_, p)| p).map(|p| p.string);
            if let (Some(sa), Some(sb)) = (sa, sb) {
                if sa < sb {
                    s.cost += 3.0;
                }
            }
        }
    }
    s.center = center.or(prev.center);
    for v in 0..4 {
        if let Some((_, Some(p))) = s.held[v] {
            s.last_string[v] = Some(p.string);
        }
    }
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Dur, Note, Score};

    #[test]
    fn positions_of_e4() {
        let t = crate::model::standard_tuning();
        let p = positions(64, &t);
        assert_eq!(p.first(), Some(&Pos { string: 1, fret: 19 }));
        assert!(p.contains(&Pos { string: 5, fret: 0 }));
        assert!(positions(39, &t).is_empty(), "below low E");
    }

    #[test]
    fn demo_is_playable_with_voices_in_lanes() {
        let s = Score::demo();
        let f = solve(&s);
        for v in 0..4 {
            for i in 0..s.voices[v].notes.len() {
                assert!(!f.is_unplayable(v, i), "voice {v} note {i} unplayable");
                let p = f.get(v, i).unwrap();
                // sounds the right pitch
                assert_eq!(s.tuning[p.string as usize] + p.fret, s.midi_at(&s.voices[v].notes[i], s.voices[v].onset(i)).unwrap());
            }
            // strings descend from S to B in every chord
            if v > 0 {
                for i in 0..4 {
                    assert!(f.get(v - 1, i).unwrap().string > f.get(v, i).unwrap().string);
                }
            }
        }
        assert!(f.stretch.is_empty());
    }

    #[test]
    fn out_of_range_bass_is_marked() {
        let mut s = Score::demo();
        s.voices[3].notes[0] = Note::new(-14, Dur::Half); // C2, below low E
        let f = solve(&s);
        assert!(f.is_unplayable(3, 0));
        assert!(f.get(0, 0).is_some());
    }

    #[test]
    fn forced_string_is_respected() {
        let mut s = Score::demo();
        s.voices[0].notes[0].string = Some(3); // C5 on the G string, fret 17
        let f = solve(&s);
        assert_eq!(f.get(0, 0), Some(Pos { string: 3, fret: 17 }));
    }
}
