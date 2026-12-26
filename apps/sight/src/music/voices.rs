//! More than one line: a second voice under the melody, and arpeggios over chords.

use super::{chance, half, pick, place, tonic, weighted, whose, Bar, Note, Phrase, Piece, Pitch, Style, Texture, Writer, OPEN, SIMPLE, TPQ};
use satb::model::step_to_midi;

/// How the bass moves for some bars.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Line {
    /// One note for a bar, or two.
    Held,
    Halves,
    /// It moves while the melody holds, and holds while the melody moves.
    Answer,
    /// Every beat.
    Walk,
    /// A short note on the first beat.
    First,
}

fn sounding(notes: &[Note], tick: u32) -> Option<&Note> {
    notes[..notes.partition_point(|n| n.start <= tick)].last().filter(|n| tick < n.start + n.ticks)
}

/// Do two notes sound well together? The lower one is the bass, so a fourth does not.
pub(super) fn consonant(low: &Pitch, high: &Pitch) -> bool {
    matches!((high.midi as i32 - low.midi as i32).rem_euclid(12), 0 | 3 | 4 | 7 | 8 | 9)
}

/// Two voices that move together from one fifth or octave to another.
pub(super) fn parallel(before: (&Pitch, &Pitch), after: (&Pitch, &Pitch)) -> bool {
    let apart = |x: (&Pitch, &Pitch)| (x.1.midi as i32 - x.0.midi as i32).rem_euclid(12);
    before.0.midi != after.0.midi && before.1.midi != after.1.midi && apart(before) == apart(after) && matches!(apart(after), 0 | 7)
}

/// Lengths that can be printed for `ticks`, longest first.
fn printed(mut ticks: u32, pulse: u32) -> Vec<u32> {
    let mut out = Vec::new();
    while ticks > 0 {
        let sizes: &[u32] = if pulse == TPQ { &[48, 36, 24, 12, 6] } else { &[36, 18] };
        let n = sizes.iter().copied().find(|&n| n <= ticks).unwrap_or(ticks);
        out.push(n);
        ticks -= n;
    }
    out
}

impl Writer<'_> {
    /// A bass on the three low strings. The melody is on the others, so both can sound together.
    pub(super) fn accompany(&mut self, piece: &mut Piece, phrases: &[Phrase]) {
        let strings = std::mem::replace(&mut self.strings, (0, 2));
        let whose = whose(phrases);
        let mut kind = Line::Held;
        // rhythm first, then the pitches
        let mut slots: Vec<(usize, u32, u32, bool)> = Vec::new();
        for (b, &(_, bi)) in whose.iter().enumerate() {
            if bi % 2 == 0 {
                kind = self.line();
            }
            let mut at = piece.bars[b].start;
            for (ticks, rest) in self.bass_rhythm(piece, b, bi, kind) {
                slots.push((b, at, ticks, rest));
                at += ticks;
            }
        }
        let mut last: Option<Pitch> = None;
        for (i, &(b, start, ticks, rest)) in slots.iter().enumerate() {
            let ph = &phrases[whose[b].0];
            let mut note = Note { start, ticks, pitches: Vec::new(), tied: false, triplet: false };
            if !rest {
                let next = slots[i + 1..].iter().find(|s| !s.3);
                let goal = next.map(|n| {
                    let ph = &phrases[whose[n.0].0];
                    (ph.chord(whose[n.0].1, n.1 - piece.bars[n.0].start, piece.meter) + tonic(ph.key, ph.minor), n.0 + 1 == piece.bars.len())
                });
                let mut p = self.bass_note(piece, ph, whose[b].1, b, &note, last, goal);
                if p.is_none() && b + 1 == piece.bars.len() {
                    // the last bar needs its root: silence before it is the smaller evil
                    if let Some(n) = piece.bass.last_mut() {
                        n.pitches.clear();
                    }
                    p = self.bass_note(piece, ph, whose[b].1, b, &note, last, goal);
                }
                note.pitches.extend(p);
                last = p.or(last);
            }
            piece.bass.push(note);
        }
        self.strings = strings;
    }

    fn line(&mut self) -> Line {
        if self.extras.style == Style::Waltz && self.extras.voices > 0 && chance(self.rng, 0.6) {
            return Line::First;
        }
        let list: &[(Line, f32)] = match self.extras.voices {
            0 if self.rhythms.level() >= 9 => &[(Line::Held, 3.0), (Line::Halves, 2.0)],
            0 => &[(Line::Held, 1.0)],
            1 => &[(Line::Held, 2.0), (Line::Halves, 2.0), (Line::Answer, 4.0)],
            2 => &[(Line::Held, 1.0), (Line::Halves, 1.5), (Line::Answer, 4.0), (Line::Walk, 1.0)],
            _ => &[(Line::Held, 0.6), (Line::Halves, 1.0), (Line::Answer, 4.0), (Line::Walk, 2.5)],
        };
        weighted(self.rng, list).unwrap_or(Line::Held)
    }

    /// Note lengths of the bass in a bar, and which of them are rests.
    fn bass_rhythm(&mut self, piece: &Piece, b: usize, bi: usize, kind: Line) -> Vec<(u32, bool)> {
        let meter = piece.meter;
        let (bar, pulse) = (meter.ticks(), meter.pulse());
        let start = piece.bars[b].start;
        let beats = bar / pulse;
        let mut on = vec![false; beats as usize];
        on[0] = true;
        let last = b + 1 == piece.bars.len();
        if !last {
            // is there a new melody note in a beat?
            let busy = |k: u32| piece.in_bar(b).iter().any(|n| !n.tied && !n.pitches.is_empty() && (start + k * pulse..start + (k + 1) * pulse).contains(&n.start));
            for k in 1..beats {
                on[k as usize] = match kind {
                    Line::Held | Line::First => false,
                    Line::Halves => k * pulse == half(meter) && bi < 3,
                    Line::Answer => !busy(k) || (k * pulse == half(meter) && chance(self.rng, 0.4)),
                    Line::Walk => true,
                };
            }
        }
        if kind == Line::First && !last && pulse == TPQ && beats == 3 {
            return vec![(TPQ, false), (TPQ, true), (TPQ, true)];
        }
        let mut out: Vec<(u32, bool)> = Vec::new();
        let mut k = 0;
        while k < beats {
            let n = 1 + (k + 1..beats).take_while(|&j| !on[j as usize]).count() as u32;
            // two eighths where the melody holds
            let free = sounding(&piece.notes, start + k * pulse).is_some_and(|m| m.start <= start + k * pulse && m.start + m.ticks >= start + (k + 1) * pulse);
            if n == 1 && k > 0 && free && pulse == TPQ && self.extras.voices > 2 && chance(self.rng, 0.3) {
                out.extend([(6, false), (6, false)]);
            } else {
                out.extend(printed(n * pulse, pulse).into_iter().map(|t| (t, false)));
            }
            k += n;
        }
        out
    }

    /// A pitch for one note of the bass. `goal`: root (as a step class) of the chord that
    /// follows, and whether that is the end of the piece.
    #[allow(clippy::too_many_arguments)]
    fn bass_note(&mut self, piece: &Piece, ph: &Phrase, bi: usize, b: usize, note: &Note, last: Option<Pitch>, goal: Option<(i32, bool)>) -> Option<Pitch> {
        let bar: Bar = piece.bars[b];
        let at = note.start - bar.start;
        let chord = ph.chord(bi, at, piece.meter);
        let strong = at == 0 || at == half(piece.meter);
        let end = b + 1 == piece.bars.len();
        let over = || piece.notes[piece.notes.partition_point(|n| n.start + n.ticks <= note.start)..].iter().take_while(|n| n.start < note.start + note.ticks);
        let lowest = over().flat_map(|n| &n.pitches).map(|p| p.step).min().unwrap_or(16);
        let top = |t: u32| sounding(&piece.notes, t).and_then(|n| Some((n.pitches.first()?, n.start == t && !n.tied)));
        let now = top(note.start);
        let earlier = note.start.checked_sub(1).and_then(|t| Some((piece.bass.last()?.pitches.first()?, top(t)?.0)));
        // the melody note that sounds when this one stops, and the one after it
        let leave = top(note.start + note.ticks - 1).map(|x| x.0);
        let list: Vec<(Pitch, f32)> = (-14..=lowest - 2)
            .filter_map(|step| {
                let p = self.pitch(step, self.alter(step, ph, chord), bar.position, 6)?;
                let degree = (step - tonic(ph.key, ph.minor) - chord).rem_euclid(7);
                let by = last.map_or(0, |l| step - l.step);
                let mut w = match degree {
                    0 if at == 0 => 8.0,
                    0 => 2.0,
                    _ if end => return None,
                    4 if at == 0 => 0.3,
                    4 => 3.0,
                    2 => 1.2,
                    // passing notes
                    _ if !strong && by.abs() == 1 => 2.5,
                    _ => return None,
                };
                if let Some((high, struck)) = now {
                    if !consonant(&p, high) {
                        if strong {
                            return None;
                        }
                        w *= if struck { 0.1 } else { 0.5 };
                    }
                    if struck && earlier.is_some_and(|e| parallel(e, (&p, high))) {
                        return None;
                    }
                }
                // no octave right before the last one
                if goal.is_some_and(|g| g.1) && leave.is_some_and(|m| (m.midi - p.midi).is_multiple_of(12)) {
                    w *= 0.001;
                }
                w *= match by.abs() {
                    0 => 0.35,
                    1 => 1.6,
                    2..=4 => 1.0,
                    7 => 0.5,
                    _ => 0.25,
                };
                // quick notes go by step; no hard leaps, such as an augmented second
                if note.ticks < TPQ && by.abs() > 2 {
                    w *= 0.05;
                }
                match (by.abs(), last.map_or(0, |l| p.midi.abs_diff(l.midi))) {
                    (1, 3) => w *= 0.03,
                    (_, 6) => w *= 0.2,
                    _ => {}
                }
                // lead into the next root by step
                if !strong && goal.is_some_and(|g| matches!((step - g.0).rem_euclid(7), 1 | 6)) {
                    w *= 2.0;
                }
                Some((p, w))
            })
            .collect();
        weighted(self.rng, &list)
    }

    /// Chord tones on neighbouring strings: a low one (if there are strings for it) and three
    /// high ones, near those of the chord before.
    fn voicing(&mut self, ph: &Phrase, chord: i32, position: u8, before: &[Pitch]) -> Option<Vec<Pitch>> {
        let (lo, hi) = self.strings;
        let top = [hi - 2, hi - 1, hi];
        let base = tonic(ph.key, ph.minor);
        // the seventh only where a string has nothing else in reach
        let on = |s: u8| -> Vec<Pitch> {
            let all: Vec<(Pitch, i32)> = (-14..=22)
                .filter_map(|step| {
                    let degree = (step - base - chord).rem_euclid(7);
                    let alter = self.alter(step, ph, chord);
                    let fret = step_to_midi(step, alter) - OPEN[s as usize] as i32;
                    let ok = matches!(degree, 0 | 2 | 4 | 6) && (position as i32..=position as i32 + 4).contains(&fret);
                    ok.then(|| (Pitch { step, alter, midi: (OPEN[s as usize] as i32 + fret) as u8, string: s, fret: fret as u8 }, degree))
                })
                .collect();
            let triad: Vec<Pitch> = all.iter().filter(|x| x.1 != 6).map(|x| x.0).collect();
            if triad.is_empty() { all.into_iter().map(|x| x.0).collect() } else { triad }
        };
        let degree = |p: &Pitch| (p.step - base - chord).rem_euclid(7);
        let skip = before.len().saturating_sub(3);
        let mut best: Option<(f32, [Pitch; 3])> = None;
        let sets = top.map(&on);
        let two = self.texture == Texture::Bass;
        let lows: Vec<Pitch> = if two { (0..=2).flat_map(&on).collect() } else if hi - lo >= 3 { (lo..=hi - 3).flat_map(&on).collect() } else { Vec::new() };
        for &a in &sets[0] {
            for &b in sets[1].iter().filter(|b| b.step > a.step) {
                for &c in sets[2].iter().filter(|c| c.step > b.step) {
                    let tones = [a, b, c];
                    let way: i32 = tones.iter().zip(before.iter().skip(skip)).map(|(x, y)| (x.step - y.step).abs()).sum();
                    let missing = [0, 2].iter().filter(|&&d| !tones.iter().any(|t| degree(t) == d)).count();
                    let stretch = tones.iter().filter(|t| t.fret > position + 3).count();
                    let cost = way as f32 + 3.0 * missing as f32 + stretch as f32 + self.rng.below(100) as f32 / 60.0;
                    if best.as_ref().is_none_or(|x| cost < x.0) {
                        best = Some((cost, tones));
                    }
                }
            }
        }
        let high = best?.1;
        let mut out = Vec::new();
        if two || hi - lo >= 3 {
            let old = (before.len() == 4).then(|| before[0].step);
            let list: Vec<(Pitch, f32)> = lows
                .into_iter()
                .filter(|p| p.step <= high[0].step - 2)
                .map(|p| (p, [6.0, 0.0, 1.0, 0.0, 0.25, 0.0, 0.02][degree(&p) as usize] / (1.0 + old.map_or(0, |o| (o - p.step).abs()) as f32 * 0.3)))
                .collect();
            out.push(weighted(self.rng, &list)?);
        }
        out.extend(high);
        Some(out)
    }

    /// A study: one arpeggio pattern over the chords. False if the hand cannot reach them.
    pub(super) fn arpeggios(&mut self, piece: &mut Piece, phrases: &mut [Phrase]) -> bool {
        let meter = piece.meter;
        let bar = meter.ticks();
        let known = |parts: &[i32]| SIMPLE.iter().any(|c| c.parts == parts && self.rhythms.age(c) >= 0);
        let (eighths, sixteenths) = (known(&[6, 6]), known(&[3, 3, 3, 3]));
        let unit = if sixteenths && chance(self.rng, 0.4) { 3 } else if eighths || meter.compound() { 6 } else { TPQ };
        // which finger plays: thumb (0), index, middle, ring
        let group = match bar / unit {
            n if meter.compound() => if n.is_multiple_of(6) { 6 } else { 3 },
            n if n.is_multiple_of(4) || n == 2 => 4,
            n if n.is_multiple_of(3) => n.min(6),
            _ => 5,
        };
        let pattern: &[usize] = match group {
            4 => pick(self.rng, &[&[0, 1, 2, 3], &[0, 3, 2, 1], &[0, 2, 1, 3], &[0, 1, 3, 2]]),
            6 => pick(self.rng, &[&[0, 1, 2, 3, 2, 1], &[0, 3, 2, 1, 2, 3], &[0, 1, 2, 1, 3, 2]]),
            3 => pick(self.rng, &[&[0, 2, 3], &[0, 1, 2], &[0, 3, 2]]),
            _ => &[0, 1, 2, 3, 2],
        };
        let len = pattern.len() as u32 * unit;
        let two = self.texture == Texture::Bass;
        if two && !matches!(len, 12 | 18 | 24 | 36) {
            return false;
        }
        let count: usize = phrases.iter().map(|p| p.chords.len()).sum();
        let mut before: Vec<Pitch> = Vec::new();
        let (mut bars, mut notes, mut bass) = (Vec::new(), Vec::new(), Vec::new());
        let note = |start, ticks, p: Option<Pitch>| Note { start, ticks, pitches: p.into_iter().collect(), tied: false, triplet: false };
        for ph in phrases.iter_mut() {
            if chance(self.rng, self.extras.shifts * 0.8) {
                // the thumb's open string or a new chord gives time to move
                let any = vec![vec![(TPQ as i32, false)]; 5];
                self.shift(ph, &any);
            }
            for bi in 0..ph.chords.len() {
                let start = bars.len() as u32 * bar;
                let position = ph.positions[bi];
                bars.push(Bar { start, key: ph.key, minor: ph.minor, position });
                let rest = bars.len() == count || piece.marks.fine == Some(bars.len() - 1);
                let long = if rest { self.ending(meter, true).last().map_or(TPQ, |x| x.0 as u32) } else { 0 };
                let [one, other] = ph.chords[bi];
                let cut = half(meter);
                let parts = if one != other && cut.is_multiple_of(len) && (bar - cut).is_multiple_of(len) && long == 0 {
                    vec![(0, cut, one), (cut, bar - cut, other)]
                } else {
                    vec![(0, bar - long, other)]
                };
                for (at, room, chord) in parts {
                    if room == 0 {
                        continue;
                    }
                    let Some(v) = self.voicing(ph, chord, position, &before) else { return false };
                    for k in 0..room / unit {
                        let tick = start + at + k * unit;
                        let finger = pattern[k as usize % pattern.len()];
                        if two && finger == 0 {
                            let ticks = len.min(room - k * unit);
                            bass.push(note(tick, ticks, Some(v[0])));
                            notes.push(note(tick, unit, None));
                            continue;
                        }
                        // three strings: the fingers go there and back
                        let p = if v.len() == 4 { v[finger] } else { v[[0, 1, 2, 1][finger]] };
                        notes.push(note(tick, unit, Some(p)));
                    }
                    before = v;
                }
                if long > 0 {
                    let near = before.last().map_or(5, |p| p.step);
                    let home = |s: &i32| (s - tonic(ph.key, ph.minor)).rem_euclid(7) == 0;
                    let find = |w: &Self, strings: (u8, u8)| -> Vec<Pitch> {
                        let at = |s: i32| {
                            let alter = w.alter(s, ph, 0);
                            let midi = step_to_midi(s, alter);
                            place(midi, position, strings, 6).map(|(string, fret)| Pitch { step: s, alter, midi: midi as u8, string, fret })
                        };
                        (-14..=22).filter(home).filter_map(at).collect()
                    };
                    let Some(top) = find(self, self.strings).into_iter().min_by_key(|p| (p.step - near).abs()) else { return false };
                    let tick = start + bar - long;
                    // two voices in octaves must not go on to the next octave
                    if let (Some(b), Some(n)) = (bass.last().and_then(|n: &Note| n.pitches.first()), notes.last_mut()) {
                        let octave = |p: &Pitch| (p.midi - b.midi).is_multiple_of(12);
                        if n.pitches.first().is_some_and(octave) {
                            n.pitches = before[1..].iter().rfind(|p| !octave(p)).copied().into_iter().collect();
                        }
                    }
                    notes.push(note(tick, long, Some(top)));
                    if two {
                        let Some(low) = find(self, (0, 2)).into_iter().rfind(|p| p.step <= top.step - 2) else { return false };
                        bass.push(note(tick, long, Some(low)));
                    }
                }
            }
        }
        if two && bass.iter().any(|n| !matches!(n.ticks, 6 | 12 | 18 | 24 | 36 | 48)) {
            return false;
        }
        (piece.bars, piece.notes, piece.bass) = (bars, notes, bass);
        true
    }
}
