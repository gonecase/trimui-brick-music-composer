//! What stands around the notes: dynamics, articulation, slurs, words and repeats; and where
//! to put them in a new piece.

use super::{chance, pick, Note, Phrase, Piece, Style, Writer};
use satb::names::Rng;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Loud {
    P,
    Mp,
    Mf,
    F,
}

impl Loud {
    /// How hard to play, as a part of the usual volume.
    fn weight(self) -> f32 {
        [0.42, 0.62, 0.86, 1.15][self as usize]
    }

    /// Some steps louder or softer.
    fn by(self, d: i32) -> Loud {
        [Loud::P, Loud::Mp, Loud::Mf, Loud::F][(self as i32 + d).clamp(0, 3) as usize]
    }
}

/// How one note of the melody is played.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Touch {
    Staccato,
    Accent,
    Tenuto,
}

/// Louder or softer little by little, from one note to another.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hairpin {
    pub from: u32,
    pub to: u32,
    pub start: Loud,
    pub end: Loud,
}

/// Bars between repeat signs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Section {
    pub start: usize,
    /// The bar after the repeat sign.
    pub end: usize,
    /// The last bar is a first ending, and the bar after the sign the second one.
    pub endings: bool,
}

/// All ticks are written ones, at the start of a note.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Marks {
    pub style: Style,
    /// "dolce" and the like, at the start.
    pub character: Option<&'static str>,
    /// Name the tempo at the start.
    pub words: bool,
    pub dynamics: Vec<(u32, Loud)>,
    pub hairpins: Vec<Hairpin>,
    pub touches: Vec<(u32, Touch)>,
    /// First and last note of each slur.
    pub slurs: Vec<(u32, u32)>,
    /// Repeats, in order and apart.
    pub sections: Vec<Section>,
    /// "D.C. al Fine" at the end; this is the bar with the "Fine".
    pub fine: Option<usize>,
    /// Slower and slower from here to the end.
    pub rit: Option<u32>,
}

impl Marks {
    pub fn touch(&self, tick: u32) -> Option<Touch> {
        self.touches.iter().find(|x| x.0 == tick).map(|x| x.1)
    }

    /// How loud a note at a tick is; 1 without any dynamics.
    pub fn loudness(&self, tick: u32) -> f32 {
        if let Some(h) = self.hairpins.iter().find(|h| (h.from..h.to).contains(&tick)) {
            let part = (tick - h.from) as f32 / (h.to - h.from) as f32;
            return h.start.weight() + (h.end.weight() - h.start.weight()) * part;
        }
        let dynamic = self.dynamics.iter().rev().find(|d| d.0 <= tick).copied();
        let swell = self.hairpins.iter().rev().find(|h| h.to <= tick).map(|h| (h.to, h.end));
        dynamic.max(swell).map_or(1.0, |x| x.1.weight())
    }

    /// Strength, and length as a part of the written one, of a melody note.
    pub fn play(&self, tick: u32) -> (f32, f32) {
        let slurred = self.slurs.iter().find(|s| (s.0..=s.1).contains(&tick));
        let (strength, length) = match self.touch(tick) {
            Some(Touch::Staccato) => (1.0, 0.45),
            Some(Touch::Accent) => (1.35, 0.95),
            Some(Touch::Tenuto) => (1.08, 1.0),
            // the left hand plays the other notes of a slur, softer and without a gap
            None => match slurred {
                Some(s) => (if s.0 == tick { 1.0 } else { 0.82 }, if s.1 == tick { 0.9 } else { 1.0 }),
                None => (1.0, 0.95),
            },
        };
        (self.loudness(tick) * strength, length)
    }

    /// Move everything some bars later.
    pub(super) fn shift(&mut self, bars: usize) {
        for s in &mut self.sections {
            s.start += bars;
            s.end += bars;
        }
        self.fine = self.fine.map(|b| b + bars);
    }
}

/// Written and played music differ where bars are repeated. Played time is counted in ticks as
/// if everything were written out.
impl Piece {
    /// Written bars in the order they are played.
    pub fn order(&self) -> Vec<usize> {
        let mut out = Vec::with_capacity(self.bars.len());
        let mut at = 0;
        for s in &self.marks.sections {
            out.extend(at..s.end);
            out.extend(s.start..s.end - s.endings as usize);
            at = s.end;
        }
        out.extend(at..self.bars.len());
        out.extend(0..self.marks.fine.map_or(0, |f| f + 1));
        out
    }

    /// Length with all repeats.
    pub fn played(&self) -> u32 {
        self.order().len() as u32 * self.meter.ticks()
    }

    /// Written tick at a moment of played time.
    pub fn written(&self, played: f64) -> f64 {
        let ticks = self.meter.ticks() as f64;
        let order = self.order();
        let k = ((played.max(0.0) / ticks) as usize).min(order.len() - 1);
        self.bars[order[k]].start as f64 + played - k as f64 * ticks
    }

    /// Played time where a written bar comes first.
    pub fn first_played(&self, bar: usize) -> u32 {
        self.order().iter().position(|&b| b == bar).unwrap_or(0) as u32 * self.meter.ticks()
    }

    /// Can the left hand play the melody from one tick to another after one stroke?
    pub(super) fn slurs_well(&self, from: u32, to: u32) -> bool {
        let a = self.notes.partition_point(|n| n.start < from);
        let b = self.notes.partition_point(|n| n.start <= to);
        slurs_well(&self.notes[a..b])
    }

    /// Bar that is played after the last bar of a section or of the piece, if it is not the
    /// next one on paper.
    pub fn jump(&self, bar: usize) -> Option<usize> {
        let back = self.marks.sections.iter().find(|s| s.end == bar + 1).map(|s| s.start);
        back.or_else(|| self.marks.fine.filter(|_| bar + 1 == self.bars.len()).map(|_| 0))
    }
}

/// Articulation of a bar, for its rhythm: the same rhythm is played the same way each time.
struct Manner {
    rhythm: Vec<(u32, bool)>,
    touches: Vec<(usize, Touch)>,
    /// First and last note.
    slurs: Vec<(usize, usize)>,
}

impl Writer<'_> {
    /// Dynamics, articulation and words. `starts` has the first bar of each phrase.
    pub(super) fn mark(&mut self, piece: &mut Piece, phrases: &[Phrase], starts: &[usize]) {
        let density = self.extras.marks.min(3) as usize;
        if density == 0 {
            return;
        }
        piece.marks.words = true;
        let style = piece.marks.style;
        let words: &[&'static str] = match style {
            Style::Lyrical => &["cantabile", "dolce", "espressivo"],
            Style::Chorale => &["sostenuto", "tranquillo"],
            Style::March => &["marcato", "risoluto"],
            Style::Minuet => &["grazioso"],
            Style::Waltz => &["grazioso", "leggiero"],
            Style::Study => &["legato"],
            Style::Jazz => &["con moto", "giocoso"],
            Style::Plain => &["dolce", "semplice", "con moto"],
        };
        if density > 1 && chance(self.rng, 0.6) {
            piece.marks.character = Some(pick(self.rng, words));
        }
        self.dynamics(piece, phrases, starts, density);
        self.articulation(piece, density);
        let repeated = piece.marks.fine.is_some() || piece.marks.sections.last().is_some_and(|s| s.end + s.endings as usize >= piece.bars.len());
        if self.extras.rit && !repeated && piece.bars.len() > 4 && chance(self.rng, 0.4) {
            piece.marks.rit = Some(piece.bars[piece.bars.len() - 2].start);
        }
    }

    fn dynamics(&mut self, piece: &mut Piece, phrases: &[Phrase], starts: &[usize], density: usize) {
        let first = match piece.marks.style {
            Style::March => pick(self.rng, &[Loud::Mf, Loud::F]),
            Style::Lyrical | Style::Chorale => pick(self.rng, &[Loud::P, Loud::Mp]),
            _ => pick(self.rng, &[Loud::Mp, Loud::Mf]),
        };
        let mut now: Option<Loud> = None;
        // starts of sounding notes in some bars
        let onsets = |piece: &Piece, from: usize, to: usize| -> Vec<u32> {
            let voices = (from..to).flat_map(|b| piece.in_bar(b).iter().chain(piece.bass_in_bar(b)));
            let mut out: Vec<u32> = voices.filter(|n| !n.pitches.is_empty() && !n.tied).map(|n| n.start).collect();
            out.sort_unstable();
            out.dedup();
            out
        };
        for (i, ph) in phrases.iter().enumerate() {
            let a = starts[i];
            // an upbeat belongs to the first phrase; endings stay without hairpins
            let notes = onsets(piece, if i == 0 { 0 } else { a }, a + 3 + !ph.endings as usize);
            if notes.len() < 3 {
                continue;
            }
            let section = piece.marks.sections.iter().any(|s| s.start == a);
            let want = match now {
                None => first,
                // heard before: an echo
                Some(_) if ph.like.is_some() && i + 1 < phrases.len() => first.by(-1),
                Some(l) if i + 1 == phrases.len() => pick(self.rng, &[Loud::F, l.by(1), l.by(-1), Loud::P]),
                Some(l) => l.by(pick(self.rng, &[-1, 1, 1])),
            };
            if now != Some(want) || section {
                piece.marks.dynamics.push((notes[0], want));
            }
            now = Some(want);
            if !chance(self.rng, [0.0, 0.25, 0.5, 0.7][density]) {
                continue;
            }
            // up to the third bar, away from it, or both
            let bar = |k: usize| onsets(piece, a + k, a + k + 1).first().copied();
            let peak = bar(2).or(bar(1));
            let (lead, tail) = (notes[0], *notes.last().unwrap());
            let shape = pick(self.rng, &[0, 1, 2, 2]);
            let mut at = want;
            if let Some(peak) = peak {
                let from = bar(1).filter(|&b| b > lead && b < peak && chance(self.rng, 0.6)).unwrap_or(lead);
                if shape != 1 && want < Loud::F && peak >= from + piece.meter.ticks() / 2 {
                    at = want.by(1);
                    piece.marks.hairpins.push(Hairpin { from, to: peak, start: want, end: at });
                    piece.marks.dynamics.push((peak, at));
                }
                if shape != 0 && at > Loud::P && tail >= peak + piece.meter.ticks() / 2 {
                    let end = at.by(-1);
                    piece.marks.hairpins.push(Hairpin { from: peak, to: tail, start: at, end });
                    at = end;
                }
            }
            now = Some(at);
        }
        piece.marks.dynamics.sort_unstable();
    }

    fn articulation(&mut self, piece: &mut Piece, density: usize) {
        let mut manners: Vec<Manner> = Vec::new();
        let mut marks = (Vec::new(), Vec::new());
        for b in 0..piece.bars.len() {
            let notes = piece.in_bar(b);
            let rhythm: Vec<(u32, bool)> = notes.iter().map(|n| (n.ticks, n.pitches.is_empty())).collect();
            let known = manners.iter().position(|m| m.rhythm == rhythm);
            let k = known.unwrap_or_else(|| {
                let p = [0.0, 0.35, 0.6, 0.75][density];
                let mut m = Manner { rhythm, touches: Vec::new(), slurs: Vec::new() };
                if chance(self.rng, p) {
                    manner(self.rng, piece, b, &mut m);
                }
                manners.push(m);
                manners.len() - 1
            });
            let m = &manners[k];
            let held = |i: usize| notes[i].tied || notes.get(i + 1).is_some_and(|n| n.tied) || (i + 1 == notes.len() && next_tied(piece, b));
            let mut slurred = vec![false; notes.len()];
            for &(i, j) in &m.slurs {
                if (i..=j).all(|k| !held(k)) && slurs_well(&notes[i..=j]) {
                    slurred[i..=j].fill(true);
                    marks.1.push((notes[i].start, notes[j].start));
                }
            }
            marks.0.extend(m.touches.iter().filter(|t| !held(t.0) && !slurred[t.0]).map(|t| (notes[t.0].start, t.1)));
        }
        (piece.marks.touches, piece.marks.slurs) = marks;
    }
}

fn next_tied(piece: &Piece, bar: usize) -> bool {
    bar + 1 < piece.bars.len() && piece.in_bar(bar + 1)[0].tied
}

/// Can the left hand play these after one stroke? All on one string, each one different from
/// the one before.
fn slurs_well(notes: &[Note]) -> bool {
    let single = notes.iter().all(|n| n.pitches.len() == 1);
    single && notes.windows(2).all(|w| {
        let (a, b) = (w[0].pitches[0], w[1].pitches[0]);
        a.string == b.string && a.step != b.step
    })
}

/// Choose how a bar is played.
fn manner(rng: &mut Rng, piece: &Piece, bar: usize, m: &mut Manner) {
    let notes = piece.in_bar(bar);
    let pulse = piece.meter.pulse();
    let start = piece.bars[bar].start;
    let at = |i: usize| notes[i].start - start;
    let sounds = |i: usize| !notes[i].pitches.is_empty();
    // short notes of the same beat
    let mut groups: Vec<(usize, usize)> = Vec::new();
    for i in 0..notes.len() {
        if !sounds(i) || notes[i].ticks > 6 {
            continue;
        }
        match groups.last_mut() {
            Some(g) if g.1 + 1 == i && at(g.0) / pulse == at(i) / pulse => g.1 = i,
            _ => groups.push((i, i)),
        }
    }
    groups.retain(|g| g.1 > g.0);
    let short: Vec<usize> = (0..notes.len()).filter(|&i| sounds(i) && notes[i].ticks <= 12).collect();
    let study = piece.marks.style == Style::Study;
    let ways: &[u32] = match piece.marks.style {
        Style::Study => &[0],
        Style::Lyrical | Style::Chorale => &[0, 0, 3],
        Style::March | Style::Minuet | Style::Waltz => &[0, 1, 1, 2, 2],
        _ => &[0, 0, 1, 2, 3],
    };
    match pick(rng, ways) {
        // slurs in twos or over the beat, now and then with short notes after them
        0 if !study => {
            let whole = chance(rng, 0.4);
            for &(i, j) in &groups {
                let last = if whole { j.min(i + 3) } else { i + 1 };
                m.slurs.push((i, last));
                if j > last && !whole && notes[i].ticks == 6 && chance(rng, 0.5) {
                    m.touches.extend((last + 1..=j).map(|k| (k, Touch::Staccato)));
                }
            }
        }
        1 if short.len() > 1 => m.touches.extend(short.iter().filter(|&&i| notes[i].ticks >= 6).map(|&i| (i, Touch::Staccato))),
        // long notes between the beats, or the first beat
        2 => {
            let off = (0..notes.len()).filter(|&i| sounds(i) && at(i) % pulse > 0 && at(i) % pulse + notes[i].ticks > pulse);
            m.touches.extend(off.map(|i| (i, Touch::Accent)));
            if m.touches.is_empty() && sounds(0) && notes.len() > 2 {
                m.touches.push((0, Touch::Accent));
            }
        }
        3 => m.touches.extend((0..notes.len()).filter(|&i| sounds(i) && (12..=24).contains(&notes[i].ticks) && notes.len() > 2).map(|i| (i, Touch::Tenuto))),
        _ => {}
    }
}
