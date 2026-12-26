//! Drills: short rounds of cards that train one part of reading. The app cannot hear you, so
//! you play, the answer appears, and you say if it was right.
//!
//! A `Drill` knows nothing of the synth or the screen: `input` and `update` move it on, `sound`
//! says what to play, and `draw` (in `drills_view`) shows it.

use crate::app::place_name;
use crate::course::{self, Place};
use crate::facts::{self, Tag};
use crate::music::{compose, generate, tempo_for, Bar, Meter, Note, Piece, Pitch, Plan, Request, Step, Texture, MAX_LEVEL, MAX_POSITION};
use brick_audio::{NoteEvent, SAMPLE_RATE};
use brick_core::Button;
use satb::model::{key_alter, step_to_midi};
use satb::names::Rng;
use std::collections::{BTreeMap, VecDeque};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A note on the staff; find it on the neck.
    Find,
    /// A dot on the neck; name it and see it on the staff.
    Name,
    /// A bar that disappears; play it from memory.
    Pattern,
    /// A phrase to hear inside before it sounds.
    Hear,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Find, Kind::Name, Kind::Pattern, Kind::Hear];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Find => "Find the note",
            Kind::Name => "Name the note",
            Kind::Pattern => "Bar from memory",
            Kind::Hear => "Hear it first",
        }
    }

    /// What to do in it.
    pub fn about(self) -> &'static str {
        match self {
            Kind::Find => "See a note, play it before the answer shows",
            Kind::Name => "See the dot, name the note and picture it on the staff",
            Kind::Pattern => "Look at a bar until it is gone, then play it",
            Kind::Hear => "Hear the phrase in your head or sing it, then play it",
        }
    }

    /// Cards in a round.
    pub fn cards(self) -> usize {
        match self {
            Kind::Find | Kind::Name => 12,
            Kind::Pattern => 8,
            Kind::Hear => 6,
        }
    }

    /// One note, on the staff and on the neck.
    pub fn one_note(self) -> bool {
        matches!(self, Kind::Find | Kind::Name)
    }

    /// Times to choose from, in milliseconds: shortest, longest, step, and the first one.
    /// `None`: there is no clock.
    fn times(self) -> Option<(u32, u32, u32, u32)> {
        match self {
            Kind::Find | Kind::Name => Some((2000, 10_000, 1000, 4000)),
            Kind::Pattern => Some((1000, 5000, 500, 2000)),
            Kind::Hear => None,
        }
    }
}

/// What the cards are made of.
#[derive(Clone, Debug, PartialEq)]
pub struct Setup {
    pub positions: Vec<u8>,
    /// Sharps (or flats, negative) and minor.
    pub keys: Vec<(i8, bool)>,
    /// Lowest and highest string.
    pub strings: (u8, u8),
    pub meters: Vec<Meter>,
    /// Grade of the rhythms (1 to 7), and level of the leaps (1 to 30).
    pub rhythm: u32,
    pub leaps: u32,
    /// Notes outside the key too.
    pub chromatic: bool,
    /// Patterns are rhythms on one open string.
    pub rhythm_only: bool,
    /// Come up more often: notes (as they sound), and what bars can have.
    pub weak_notes: Vec<u8>,
    pub weak: Vec<Tag>,
}

impl Setup {
    /// What the unit at a place in the course works on.
    pub fn from_course(at: Place) -> Setup {
        // a unit does not say what it has, but its plans do; the seed is fixed, and there are
        // enough plans to meet every key
        let mut rng = Rng::new(at.unit as u64 + 1);
        let melody = Place { step: 3, ..at };
        let plans: Vec<Plan> = (0..200).map(|_| course::plan(melody, &mut rng)).collect();
        let one = &plans[0];
        Setup {
            positions: one.positions.clone(),
            keys: distinct(plans.iter().map(|p| (p.key, p.minor))),
            strings: one.strings,
            meters: distinct(plans.iter().map(|p| p.meter)),
            rhythm: one.rhythm,
            leaps: one.leaps,
            chromatic: one.chromatic,
            rhythm_only: at.step() == Step::Rhythm,
            weak_notes: Vec::new(),
            weak: Vec::new(),
        }
    }

    /// What free practice would write.
    pub fn from_level(level: u32, request: &Request) -> Setup {
        let mut rng = Rng::new(level as u64 + 1);
        let pieces: Vec<Piece> = (0..24).map(|_| generate(level, request, &mut rng)).collect();
        let bars = || pieces.iter().flat_map(|p| &p.bars);
        let strings = || pieces.iter().flat_map(|p| p.all()).flat_map(|n| &n.pitches).map(|p| p.string);
        Setup {
            positions: distinct(bars().map(|b| b.position)),
            keys: distinct(bars().map(|b| (b.key, b.minor))),
            strings: (strings().min().unwrap_or(0), strings().max().unwrap_or(5)),
            meters: distinct(pieces.iter().map(|p| p.meter)),
            rhythm: level.div_ceil(4),
            leaps: level,
            chromatic: level >= 9 && request.accidentals != crate::music::Choice::Off,
            rhythm_only: false,
            weak_notes: Vec::new(),
            weak: Vec::new(),
        }
    }

    pub fn with_weak(mut self, notes: Vec<u8>, tags: Vec<Tag>) -> Setup {
        (self.weak_notes, self.weak) = (notes, tags);
        self
    }

    /// Only values that music can be written for.
    fn checked(mut self) -> Setup {
        self.positions.iter_mut().for_each(|p| *p = (*p).min(MAX_POSITION));
        self.keys.iter_mut().for_each(|k| k.0 = k.0.clamp(-7, 7));
        self.meters.retain(|m| Meter::ALL.contains(m));
        if self.positions.is_empty() {
            self.positions.push(0);
        }
        if self.keys.is_empty() {
            self.keys.push((0, false));
        }
        if self.meters.is_empty() {
            self.meters.push(Meter { beats: 4, unit: 4 });
        }
        let (a, b) = (self.strings.0.min(5), self.strings.1.min(5));
        self.strings = (a.min(b), a.max(b));
        self.rhythm = self.rhythm.clamp(1, 7);
        self.leaps = self.leaps.clamp(1, MAX_LEVEL);
        self
    }
}

fn distinct<T: PartialEq>(list: impl Iterator<Item = T>) -> Vec<T> {
    let mut out = Vec::new();
    for x in list {
        if !out.contains(&x) {
            out.push(x);
        }
    }
    out
}

/// Something for the synth to play instead of what it plays now. No tones: be silent.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sound {
    pub tones: Vec<Tone>,
}

/// Times are in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tone {
    pub midi: u8,
    /// Guitar string, 0 = low E, if it matters.
    pub string: Option<u8>,
    pub start: f32,
    pub len: f32,
}

impl Sound {
    /// Ready for `Synth::play`.
    pub fn events(&self, octave_up: bool) -> Vec<NoteEvent> {
        let samples = |s: f32| (s * SAMPLE_RATE as f32) as u64;
        let event = |t: &Tone| NoteEvent {
            start: samples(t.start),
            len: samples(t.len),
            midi: if octave_up { t.midi + 12 } else { t.midi },
            velocity: 0.8,
            pan: 0.0,
            channel: 0,
            string: t.string.filter(|_| !octave_up),
        };
        self.tones.iter().map(event).collect()
    }

    /// A piece at a tempo.
    fn piece(p: &Piece, tempo: u32) -> Sound {
        let tick = 60.0 / (tempo * p.meter.pulse()) as f32;
        let mut tones = Vec::new();
        for (i, n) in p.notes.iter().enumerate().filter(|(_, n)| !n.tied) {
            let held: u32 = p.notes[i + 1..].iter().take_while(|n| n.tied).map(|n| n.ticks).sum();
            let (start, len) = (n.start as f32 * tick, (n.ticks + held) as f32 * tick * 0.95);
            tones.extend(n.pitches.iter().map(|x| Tone { midi: x.midi, string: Some(x.string), start, len }));
        }
        Sound { tones }
    }
}

/// One question. For a single note the piece is one bar with that note in it.
#[derive(Clone, Debug)]
pub struct Card {
    pub piece: Piece,
    /// Right or wrong at the first try, and seconds until the answer showed.
    pub first: Option<bool>,
    pub seconds: f32,
    /// It was wrong at first, then right.
    pub fixed: bool,
    tries: u32,
}

impl Card {
    fn new(piece: Piece) -> Card {
        Card { piece, first: None, seconds: 0.0, fixed: false, tries: 0 }
    }

    pub fn bar(&self) -> &Bar {
        &self.piece.bars[0]
    }

    /// The note of a one-note card, or the first one.
    pub fn pitch(&self) -> Pitch {
        let open = Pitch { step: -1, alter: 0, midi: 59, string: 4, fret: 0 };
        self.piece.notes.iter().find_map(|n| n.pitches.first()).copied().unwrap_or(open)
    }

    fn place(&self) -> (u8, i8, bool) {
        (self.bar().position, self.bar().key, self.bar().minor)
    }
}

/// A note that was wrong, or right but slow.
#[derive(Clone, Debug, PartialEq)]
pub struct Work {
    pub pitch: Pitch,
    pub position: u8,
    pub missed: bool,
}

/// How a round went. Only first tries count.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    pub right: u32,
    /// Cards answered.
    pub of: u32,
    /// Length of the round, for the practice time.
    pub seconds: u32,
    /// Mean seconds until the answer showed.
    pub average: f32,
    /// By tag (see `facts`): bars seen that have it, and how many were missed.
    pub facts: BTreeMap<String, [u32; 2]>,
    /// Notes to work on, missed ones first (one-note cards only).
    pub work: Vec<Work>,
}

impl Summary {
    /// What missed bars had more often than the others, the worst first.
    pub fn hard(&self) -> Vec<Tag> {
        let mut all: Vec<(Tag, [u32; 2])> = self.facts.iter().filter_map(|(id, &n)| Some((Tag::parse(id)?, n))).collect();
        let missed = self.of - self.right;
        all.retain(|(_, n)| n[1] > 0 && n[1] * self.of > missed * n[0]);
        all.sort_by(|a, b| (b.1[1] * a.1[0]).cmp(&(a.1[1] * b.1[0])).then(b.1[1].cmp(&a.1[1])));
        all.into_iter().map(|x| x.0).collect()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    None,
    /// Leave the drill.
    Close,
    /// The last card was answered. The drill goes on with its summary screen.
    Finished(Summary),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Before the first card, and before the hand moves to another place.
    Ready,
    Ask,
    /// The bar is gone (patterns only).
    Hidden,
    /// Waiting for right or wrong.
    Answer,
    /// The summary.
    Done,
}

/// A button pressed this soon after the picture changed was meant for the one before.
const SETTLE: Duration = Duration::from_millis(250);
/// A card that is wrong comes back this many times at most.
const RETURNS: u32 = 2;

pub struct Drill {
    pub kind: Kind,
    setup: Setup,
    rng: Rng,
    pub(crate) cards: Vec<Card>,
    /// Cards to come; the first one is on screen.
    queue: VecDeque<usize>,
    phase: Phase,
    /// Time to look or to answer, in milliseconds; 0 = no limit.
    limit: u32,
    /// Right answers in a row.
    streak: u32,
    /// Notes missed in the round before.
    recent: Vec<u8>,
    last: Option<Instant>,
    /// Time in this drill, and when the phase began and the card was shown.
    clock: Duration,
    since: Duration,
    shown: Duration,
    /// Length of the round, without long breaks.
    active: Duration,
    /// How long "Get ready" stays.
    wait: Duration,
    sound: Option<Sound>,
    sounding: bool,
    done: Option<Summary>,
}

impl Drill {
    pub fn new(kind: Kind, setup: Setup, seed: u64) -> Drill {
        let mut d = Drill {
            kind,
            setup: setup.checked(),
            rng: Rng::new(seed),
            cards: Vec::new(),
            queue: VecDeque::new(),
            phase: Phase::Ready,
            limit: kind.times().map_or(0, |t| t.3),
            streak: 0,
            recent: Vec::new(),
            last: None,
            clock: Duration::ZERO,
            since: Duration::ZERO,
            shown: Duration::ZERO,
            active: Duration::ZERO,
            wait: Duration::ZERO,
            sound: None,
            sounding: false,
            done: None,
        };
        d.deal();
        d
    }

    /// Start with this time for a card, for example the one from last time (see `time`).
    pub fn with_time(mut self, ms: u32) -> Drill {
        if let Some((least, most, ..)) = self.kind.times() {
            self.limit = if ms == 0 && self.kind.one_note() { 0 } else { ms.clamp(least, most) };
        }
        self
    }

    /// Time for a card in milliseconds; 0 = no limit.
    pub fn time(&self) -> u32 {
        self.limit
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// The card on screen; none on the summary.
    pub fn card(&self) -> Option<&Card> {
        self.queue.front().map(|&i| &self.cards[i])
    }

    /// Its place among the cards of the round.
    pub(crate) fn index(&self) -> Option<usize> {
        self.queue.front().copied()
    }

    pub(crate) fn done(&self) -> Option<&Summary> {
        self.done.as_ref()
    }

    /// "Get ready" is for another place or key, not for the start of the round.
    pub(crate) fn moving(&self) -> bool {
        self.cards.iter().any(|c| c.first.is_some())
    }

    fn elapsed(&self) -> Duration {
        self.clock - self.since
    }

    /// Part of the time that is left (1 to 0), while there is a limit.
    pub(crate) fn left(&self) -> Option<f32> {
        let on = self.phase == Phase::Ask && self.limit > 0;
        on.then(|| (1.0 - self.elapsed().as_millis() as f32 / self.limit as f32).clamp(0.0, 1.0))
    }

    /// Seconds until the first card.
    pub(crate) fn count(&self) -> u32 {
        self.wait.saturating_sub(self.elapsed()).as_millis().div_ceil(1000) as u32
    }

    /// Whole number of tenths since the phase began: the picture changes with it.
    fn tenths(&self) -> u128 {
        match self.phase {
            Phase::Ready => self.count() as u128,
            Phase::Ask if self.limit > 0 => self.elapsed().as_millis() / 100,
            _ => 0,
        }
    }

    // ---- time and buttons ------------------------------------------------

    /// Call it about every 16 ms; `true` when the screen must be drawn again.
    pub fn update(&mut self, now: Instant) -> bool {
        // a long gap means that the app was asleep
        let step = self.last.map_or(Duration::ZERO, |l| now.saturating_duration_since(l)).min(Duration::from_secs(1));
        self.last = Some(now);
        let before = (self.phase, self.tenths());
        self.clock += step;
        if self.phase != Phase::Done && self.elapsed() < Duration::from_secs(60) {
            self.active += step;
        }
        match self.phase {
            Phase::Ready if self.elapsed() >= self.wait => self.ask(),
            Phase::Ask if self.left() == Some(0.0) => self.time_is_up(),
            _ => {}
        }
        before != (self.phase, self.tenths())
    }

    /// A button went down (or repeats, for Up and Down).
    pub fn input(&mut self, b: Button) -> Outcome {
        let settled = self.elapsed() >= SETTLE;
        match b {
            Button::Menu => return self.close(),
            Button::Up | Button::R2 => self.change_time(1),
            Button::Down | Button::L2 => self.change_time(-1),
            _ if !settled => {}
            Button::B if self.phase != Phase::Answer => return self.close(),
            Button::X => match (self.phase, self.kind) {
                (Phase::Answer, _) => self.play_answer(),
                (Phase::Ask, Kind::Hear) => self.play_start(),
                _ => {}
            },
            Button::A => match self.phase {
                Phase::Ready => self.ask(),
                Phase::Ask if self.kind == Kind::Pattern => self.enter(Phase::Hidden),
                Phase::Ask | Phase::Hidden => self.reveal(),
                Phase::Answer => return self.answer(true),
                Phase::Done => self.deal(),
            },
            Button::B => return self.answer(false),
            _ => {}
        }
        Outcome::None
    }

    /// What the synth should play now, if that has changed.
    pub fn sound(&mut self) -> Option<Sound> {
        self.sound.take()
    }

    /// The answers so far, of a round that is not finished. To keep them when the drill closes.
    pub fn partial(&self) -> Option<Summary> {
        let some = self.done.is_none() && self.cards.iter().any(|c| c.first.is_some());
        some.then(|| self.summary())
    }

    fn close(&mut self) -> Outcome {
        self.quiet();
        Outcome::Close
    }

    fn change_time(&mut self, d: i32) {
        let Some((least, most, step, _)) = self.kind.times() else { return };
        if self.phase == Phase::Done {
            return;
        }
        // for one note, "no limit" comes after the longest time
        let now = if self.limit == 0 { most + step } else { self.limit };
        let top = if self.kind.one_note() { most + step } else { most };
        // times that a round made in between go to the next step
        let to = if d > 0 { (now / step + 1) * step } else { (now.div_ceil(step) - 1) * step }.clamp(least, top);
        self.limit = if to > most { 0 } else { to };
    }

    // ---- a round ---------------------------------------------------------

    fn enter(&mut self, phase: Phase) {
        self.phase = phase;
        self.since = self.clock;
    }

    fn ready(&mut self, ms: u64) {
        self.wait = Duration::from_millis(ms);
        self.enter(Phase::Ready);
    }

    fn ask(&mut self) {
        self.shown = self.clock;
        self.enter(Phase::Ask);
        if self.kind == Kind::Hear {
            self.play_start();
        }
    }

    fn time_is_up(&mut self) {
        match self.kind {
            Kind::Pattern => self.enter(Phase::Hidden),
            _ => self.reveal(),
        }
    }

    fn reveal(&mut self) {
        let seconds = (self.clock - self.shown).as_secs_f32();
        if let Some(i) = self.index().filter(|&i| self.cards[i].first.is_none()) {
            self.cards[i].seconds = seconds;
        }
        self.enter(Phase::Answer);
        self.play_answer();
    }

    fn answer(&mut self, right: bool) -> Outcome {
        self.quiet();
        let Some(i) = self.queue.pop_front() else { return Outcome::None };
        let card = &mut self.cards[i];
        card.tries += 1;
        match card.first {
            None => card.first = Some(right),
            Some(false) => card.fixed = right,
            _ => {}
        }
        let (place, again) = (card.place(), !right && card.tries <= RETURNS);
        if again {
            // after some other cards, where the hand does not have to move for it
            let near = (3..=self.queue.len()).find(|&k| self.cards[self.queue[k - 1]].place() == place);
            self.queue.insert(near.unwrap_or(self.queue.len()), i);
        }
        if self.kind == Kind::Pattern {
            self.adapt(right);
        }
        if let Some(next) = self.card().map(Card::place) {
            if next == place { self.ask() } else { self.ready(2500) }
            return Outcome::None;
        }
        let summary = self.summary();
        self.recent = summary.work.iter().map(|w| w.pitch.midi).collect();
        self.done = Some(summary.clone());
        self.enter(Phase::Done);
        Outcome::Finished(summary)
    }

    /// Less time to look after three right answers in a row, more after a wrong one.
    fn adapt(&mut self, right: bool) {
        let Some((least, most, ..)) = self.kind.times() else { return };
        self.streak = if right { self.streak + 1 } else { 0 };
        if !right {
            self.limit = (self.limit + 500).min(most);
        } else if self.streak == 3 {
            self.streak = 0;
            self.limit = (self.limit - 250).max(least);
        }
    }

    fn summary(&self) -> Summary {
        let cards: Vec<&Card> = self.cards.iter().filter(|c| c.first.is_some()).collect();
        let of = cards.len() as u32;
        let average = cards.iter().map(|c| c.seconds).sum::<f32>() / of.max(1) as f32;
        let mut facts: BTreeMap<String, [u32; 2]> = BTreeMap::new();
        for c in &cards {
            let bars = c.piece.bars.len();
            for (id, n) in facts::count(&c.piece, &vec![true; bars], &vec![c.first == Some(false); bars]) {
                let sum = facts.entry(id).or_default();
                (sum[0], sum[1]) = (sum[0] + n[0], sum[1] + n[1]);
            }
        }
        let mut work: Vec<Work> = Vec::new();
        if self.kind.one_note() {
            let slow = |c: &&&Card| c.first == Some(true) && c.seconds > (average * 1.5).max(2.0);
            let missed = cards.iter().filter(|c| c.first == Some(false)).map(|c| (c, true));
            for (c, missed) in missed.chain(cards.iter().filter(slow).map(|c| (c, false))) {
                let (pitch, position) = (c.pitch(), c.bar().position);
                if !work.iter().any(|w| (w.pitch, w.position) == (pitch, position)) {
                    work.push(Work { pitch, position, missed });
                }
            }
        }
        let right = cards.iter().filter(|c| c.first == Some(true)).count() as u32;
        Summary { right, of, seconds: self.active.as_secs() as u32, average, facts, work }
    }

    // ---- sound -----------------------------------------------------------

    fn play(&mut self, sound: Sound) {
        self.sound = Some(sound);
        self.sounding = true;
    }

    fn quiet(&mut self) {
        if std::mem::take(&mut self.sounding) {
            self.sound = Some(Sound::default());
        }
    }

    fn play_answer(&mut self) {
        let Some(card) = self.card() else { return };
        let sound = if self.kind.one_note() {
            let p = card.pitch();
            Sound { tones: vec![Tone { midi: p.midi, string: Some(p.string), start: 0.0, len: 1.5 }] }
        } else {
            Sound::piece(&card.piece, tempo_for(self.setup.rhythm * 3, card.piece.meter))
        };
        self.play(sound);
    }

    /// The chord of the key, then the first note of the phrase.
    fn play_start(&mut self) {
        let Some(card) = self.card() else { return };
        let (bar, first) = (card.bar(), card.pitch());
        let tonic = (bar.key as i32 * 4 + if bar.minor { 5 } else { 0 }).rem_euclid(7) - 7;
        let mut tones: Vec<Tone> = [0, 2, 4]
            .iter()
            .enumerate()
            .map(|(i, d)| {
                let step = tonic + d;
                let start = i as f32 * 0.04;
                Tone { midi: step_to_midi(step, key_alter(step, bar.key)) as u8, string: None, start, len: 1.2 }
            })
            .collect();
        tones.push(Tone { midi: first.midi, string: Some(first.string), start: 1.5, len: 1.2 });
        self.play(Sound { tones });
    }

    // ---- cards -----------------------------------------------------------

    /// A new round.
    fn deal(&mut self) {
        let count = self.kind.cards();
        self.cards.clear();
        let mut last = None;
        while self.cards.len() < count {
            // some cards in one place before the hand moves
            let place = self.pick_place(last);
            last = Some(place);
            let block = (count - self.cards.len()).min(if self.kind.one_note() { 4 } else { 2 });
            for _ in 0..block {
                let piece = match self.kind {
                    Kind::Find | Kind::Name => self.note(place),
                    Kind::Pattern => self.bar(place),
                    Kind::Hear => self.phrase(place),
                };
                self.cards.push(Card::new(piece));
            }
        }
        self.queue = (0..count).collect();
        self.done = None;
        self.streak = 0;
        self.active = Duration::ZERO;
        self.ready(4000);
    }

    fn pick_place(&mut self, last: Option<(u8, i8, bool)>) -> (u8, i8, bool) {
        let s = &self.setup;
        let mut all: Vec<((u8, i8, bool), u32)> = Vec::new();
        for &p in &s.positions {
            for &(k, minor) in &s.keys {
                let weak = s.weak.contains(&Tag::Position(p)) as u32 + s.weak.contains(&Tag::Key(k, minor)) as u32;
                all.push(((p, k, minor), 1 + 2 * weak));
            }
        }
        if all.len() > 1 {
            all.retain(|x| Some(x.0) != last);
        }
        weighted(&mut self.rng, &all).unwrap_or((0, 0, false))
    }

    /// One note, not one that was just there.
    fn note(&mut self, place: (u8, i8, bool)) -> Piece {
        let outside = self.setup.chromatic && self.rng.below(4) == 0;
        let mut pool = if outside { self.outside(place) } else { Vec::new() };
        if pool.is_empty() {
            pool = self.scale(place);
        }
        let had = |p: &Pitch| self.cards.iter().filter(|c| c.place() == place && c.pitch() == *p).count();
        let least = pool.iter().map(had).min().unwrap_or(0);
        let just = self.cards.last().map(Card::pitch);
        let needed = |p: &Pitch| self.setup.weak_notes.contains(&p.midi) || self.recent.contains(&p.midi);
        // a note that needs work may be there twice
        let fresh = |p: &Pitch| had(p) <= least + needed(p) as usize && (pool.len() < 2 || Some(*p) != just);
        let weak = |p: &Pitch| {
            let s = &self.setup;
            let tags = facts::tags(&one_note(place, *p), 0);
            1 + 3 * needed(p) as u32 + s.weak.iter().any(|t| !matches!(t, Tag::Key(..) | Tag::Position(_)) && tags.contains(t)) as u32
        };
        let mut list: Vec<(Pitch, u32)> = pool.iter().filter(|p| fresh(p)).map(|p| (*p, weak(p))).collect();
        if list.is_empty() {
            list = pool.iter().map(|p| (*p, 1)).collect();
        }
        // a position always has notes of the key; the open string is only for the compiler
        let pitch = weighted(&mut self.rng, &list).unwrap_or(Pitch { step: 2, alter: 0, midi: 64, string: 5, fret: 0 });
        one_note(place, pitch)
    }

    /// Every note of the key in a place.
    fn scale(&mut self, place: (u8, i8, bool)) -> Vec<Pitch> {
        let plan = Plan { step: Step::Scale, meter: Meter { beats: 4, unit: 4 }, ..self.plan(place) };
        let mut out = distinct(compose(&plan, &mut self.rng).notes.iter().flat_map(|n| n.pitches.clone()));
        out.sort_by_key(|p| p.midi);
        out
    }

    /// Notes outside the key that are written with one sign.
    fn outside(&mut self, place: (u8, i8, bool)) -> Vec<Pitch> {
        let (position, key, _) = place;
        let (low, high) = self.setup.strings;
        let find = |p: &Pitch| {
            let alter = match key_alter(p.step, key) {
                0 if key < 0 => -1,
                0 => 1,
                _ => 0,
            };
            // no E sharp, B sharp, C flat or F flat
            if matches!((p.step.rem_euclid(7), alter), (2 | 6, 1) | (0 | 3, -1)) {
                return None;
            }
            let q = Pitch { alter, midi: step_to_midi(p.step, alter) as u8, ..*p };
            // `moved` finds string and fret
            let q = one_note(place, q).moved(position)?.notes[0].pitches[0];
            (q.step == p.step && (low..=high).contains(&q.string)).then_some(q)
        };
        let scale = self.scale(place);
        scale.iter().filter_map(find).filter(|q| !scale.contains(q)).collect()
    }

    fn plan(&mut self, (position, key, minor): (u8, i8, bool)) -> Plan {
        let s = &self.setup;
        Plan {
            step: Step::Melody,
            key,
            minor,
            positions: vec![position],
            strings: s.strings,
            meter: s.meters[self.rng.below(s.meters.len() as u64) as usize],
            bars: 4,
            rhythm: s.rhythm,
            leaps: s.leaps,
            chromatic: s.chromatic,
            modulate: false,
            pickup: false,
            texture: Texture::Single,
        }
    }

    /// One bar that is worth remembering.
    fn bar(&mut self, place: (u8, i8, bool)) -> Piece {
        let step = if self.setup.rhythm_only { Step::Rhythm } else { Step::Melody };
        let mut best: Option<(usize, Piece)> = None;
        for _ in 0..4 {
            let plan = Plan { step, ..self.plan(place) };
            let p = compose(&plan, &mut self.rng);
            for b in 0..p.bars.len() {
                let one = cut(&p, b, 1);
                let notes = one.notes.iter().filter(|n| !n.pitches.is_empty()).count();
                let tags = facts::tags(&one, 0);
                let weak = self.setup.weak.iter().filter(|t| tags.contains(t)).count();
                let old = self.cards.iter().any(|c| c.piece.notes == one.notes);
                // three notes are enough; the rest is luck
                let score = 100 * !old as usize + 20 * notes.min(3) + 6 * weak + self.rng.below(12) as usize;
                if best.as_ref().is_none_or(|x| score > x.0) {
                    best = Some((score, one));
                }
            }
        }
        best.map_or_else(|| one_note(place, Pitch { step: 2, alter: 0, midi: 64, string: 5, fret: 0 }), |x| x.1)
    }

    /// Two bars that end on the first note of the key, and that can be sung.
    fn phrase(&mut self, place: (u8, i8, bool)) -> Piece {
        let plan = self.plan(place);
        let plan = Plan { rhythm: plan.rhythm.min(5), leaps: plan.leaps.min(10), chromatic: false, ..plan };
        // the longest of a few: two notes are no phrase
        let mut best: Option<Piece> = None;
        for _ in 0..4 {
            let p = compose(&plan, &mut self.rng);
            let p = cut(&p, p.bars.len().saturating_sub(2), 2);
            if best.as_ref().is_none_or(|b| p.notes.len() > b.notes.len()) {
                best = Some(p);
            }
        }
        best.expect("a phrase was written")
    }
}

/// A bar with one long note.
fn one_note((position, key, minor): (u8, i8, bool), pitch: Pitch) -> Piece {
    let meter = Meter { beats: 4, unit: 4 };
    let note = Note { start: 0, ticks: meter.ticks(), pitches: vec![pitch], tied: false, triplet: false };
    Piece { meter, bars: vec![Bar { start: 0, key, minor, position }], notes: vec![note], bass: Vec::new(), pickup: false, rhythm: false, ..Default::default() }
}

/// Some bars of a piece as a piece of their own. A note held into the first bar is played there.
pub fn cut(p: &Piece, first: usize, count: usize) -> Piece {
    let from = p.bars[first].start;
    let to = from + count as u32 * p.meter.ticks();
    let voice = |notes: &[Note]| {
        let mut out: Vec<Note> = notes.iter().filter(|n| (from..to).contains(&n.start)).cloned().collect();
        out.iter_mut().for_each(|n| n.start -= from);
        if let Some(n) = out.first_mut() {
            n.tied = false;
        }
        out
    };
    let bars = p.bars[first..].iter().take(count).map(|b| Bar { start: b.start - from, ..*b }).collect();
    Piece { meter: p.meter, bars, notes: voice(&p.notes), bass: voice(&p.bass), pickup: p.pickup && first == 0, rhythm: p.rhythm, ..Default::default() }
}

/// Name of a note, "F♯".
pub fn note_name(p: &Pitch) -> String {
    let sign = ["\u{266D}", "", "\u{266F}"][(p.alter.clamp(-1, 1) + 1) as usize];
    format!("{}{sign}", ["C", "D", "E", "F", "G", "A", "B"][p.step.rem_euclid(7) as usize])
}

/// "string 2, fret 5", as guitarists count: string 1 is the thinnest.
pub fn where_it_is(p: &Pitch) -> String {
    let string = 6 - p.string;
    if p.fret == 0 { format!("open string {string}") } else { format!("string {string}, fret {}", p.fret) }
}

/// "Open position" or "Position V".
pub(crate) fn place_title(position: u8) -> String {
    let s = place_name(position);
    s[..1].to_uppercase() + &s[1..]
}

/// Bars to blank while reading, to learn to come back in: about a quarter of them, one or two
/// in a row, but never the first two or the last.
pub fn gaps(piece: &Piece, rng: &mut Rng) -> Vec<bool> {
    let n = piece.bars.len();
    let mut out = vec![false; n];
    // an upbeat is not one of the first two
    let first = 2 + piece.pickup as usize;
    let mut left = (n.saturating_sub(piece.pickup as usize) / 4).min(8);
    let mut starts: Vec<usize> = (first..n.saturating_sub(1)).collect();
    while left > 0 && !starts.is_empty() {
        let b = starts.swap_remove(rng.below(starts.len() as u64) as usize);
        let two = left > 1 && b + 2 < n && rng.below(5) < 2;
        let end = b + 1 + two as usize;
        // music on both sides of a gap
        if out[b - 1..(end + 1).min(n)].contains(&true) {
            continue;
        }
        out[b..end].fill(true);
        left -= end - b;
    }
    out
}

fn weighted<T: Copy>(rng: &mut Rng, list: &[(T, u32)]) -> Option<T> {
    let mut at = rng.below(list.iter().map(|x| x.1 as u64).sum());
    for &(x, w) in list {
        if at < w as u64 {
            return Some(x);
        }
        at -= w as u64;
    }
    None
}
