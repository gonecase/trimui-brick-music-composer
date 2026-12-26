//! The trainer: the piece on screen, reading and listening, rating, and what is saved.

use crate::course::{self, Place, STEPS, UNITS};
use crate::coach::{self, Task};
use crate::drills::Drill;
use crate::facts::{self, Tag};
use crate::menu::Menu;
use crate::music::{compose, generate, key_title, position_name, tempo_for, unlock, Piece, Request, MAX_LEVEL, MAX_POSITION, TPQ};
use crate::progress::{track, Entry, Progress, RATINGS};
use crate::today::{track_of, Today};
use brick_audio::{ClickEvent, ClickLevel, Instrument, NoteEvent, SharedSynth, SAMPLE_RATE};
use brick_core::{theme_index, App, Button, Canvas, Input, Theme, THEMES};
use satb::metronome::Metronome;
use satb::model::{BarSettings, Score};
use satb::names::Rng;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const PREFS: &str = "prefs.json";
pub const TEMPO_RANGE: (u32, u32) = (30, 200);
/// Most volumes go up to this, in percent.
pub const VOLUME_MAX: u32 = 200;
pub const ZOOM_RANGE: (u32, u32) = (70, 160);

/// Is the music heard while you read?
pub(crate) const NOT_WRITTEN: &str = "Could not write the history to the card";

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Guide {
    #[default]
    Off,
    Quiet,
    Full,
}

/// Choices, saved in prefs.json. Missing ones (from an older version) get their default.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Prefs {
    /// Free practice, instead of the course.
    pub free: bool,
    /// Unit and step (from 1) chosen by hand; otherwise the history says where to go on.
    pub place: Option<(String, usize)>,
    /// Seconds to look over a new piece before the count-in.
    pub scan: u32,
    /// Hide the bar that you are in.
    pub look_ahead: bool,
    /// And the one after it.
    pub look_next: bool,
    /// Leave some bars empty while you read: keep counting, and join in again.
    pub gaps: bool,
    /// After reading, mark the bars that went wrong.
    pub mark: bool,
    /// Now and then write music with what is hard for you.
    pub aim: bool,
    /// Drills: time for each card in ms, and missed notes for the next round.
    pub drill_times: BTreeMap<String, u32>,
    pub weak_notes: Vec<u8>,
    pub request: Request,
    /// Beats per minute; `None` follows the level.
    pub tempo: Option<u32>,
    pub theme: String,
    pub text_zoom: u32,
    pub notation_zoom: u32,
    /// Lines of music on screen.
    pub lines: u32,
    /// Most bars on a line.
    pub line_bars: u32,
    pub tab: bool,
    /// Show the line that moves with the beat.
    pub playhead: bool,
    pub metronome: Metronome,
    pub guitar: bool,
    pub guide: Guide,
    pub octave_up: bool,
    pub volume: u32,
    pub music_volume: u32,
    pub learn: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            free: false,
            place: None,
            scan: 10,
            look_ahead: false,
            look_next: false,
            gaps: false,
            mark: true,
            aim: true,
            drill_times: BTreeMap::new(),
            weak_notes: Vec::new(),
            request: Request::default(),
            tempo: None,
            theme: THEMES[0].name.into(),
            text_zoom: 100,
            notation_zoom: 100,
            lines: 2,
            line_bars: 4,
            tab: false,
            playhead: true,
            metronome: Metronome { on: true, count_in: 1, ..Default::default() },
            guitar: true,
            guide: Guide::Off,
            octave_up: false,
            volume: 100,
            music_volume: 100,
            learn: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// You play, the metronome counts.
    Read,
    /// The app plays.
    Listen,
}

/// How much longer the last beat of a "rit." is.
const SLOWER: f64 = 0.6;

/// Turns ticks into samples and back; at the end of a piece it can get slower and slower.
#[derive(Clone, Copy, Debug)]
struct Pace {
    samples_per_tick: f64,
    /// Played ticks where it starts to slow down, and where the music ends.
    rit: Option<(f64, f64)>,
}

impl Pace {
    /// Samples from tick 0 to a tick.
    fn samples(&self, tick: f64) -> f64 {
        let more = match self.rit {
            Some((a, b)) if tick > a => SLOWER * (tick.min(b) - a).powi(2) / (2.0 * (b - a)) + SLOWER * (tick - b).max(0.0),
            _ => 0.0,
        };
        (tick + more) * self.samples_per_tick
    }

    /// The tick at a number of samples.
    fn tick(&self, samples: f64) -> f64 {
        let even = samples / self.samples_per_tick;
        match self.rit {
            Some((a, b)) if even > a => {
                let (late, all) = (even - a, b - a);
                let t = a + ((1.0 + 2.0 * SLOWER * late / all).sqrt() - 1.0) * all / SLOWER;
                if t <= b { t } else { b + (even - self.samples(b) / self.samples_per_tick) / (1.0 + SLOWER) }
            }
            _ => even,
        }
    }
}

/// A run through the piece. Its times are played ones: they go on where the music on paper
/// jumps back to repeat something. `Piece::written` gives the place on paper.
#[derive(Clone, Copy, Debug)]
pub struct Run {
    pub mode: Mode,
    pub from: u32,
    /// Where it ends.
    pub to: u32,
    /// Samples before the music starts.
    offset: u64,
    /// Where the count-in starts, in ticks; before it you look over the piece.
    ready: f64,
    pace: Pace,
    /// Last known place, in ticks (below `from` during the count-in).
    pub at: f64,
}

pub struct Trainer {
    pub prefs: Prefs,
    pub progress: Progress,
    pub piece: Piece,
    /// Level the piece was written for, and what it is counted for.
    pub level: f32,
    /// Place in the course the piece is for; none in free practice.
    pub lesson: Option<Place>,
    /// Task of today's list that the piece is for.
    pub task: Option<Task>,
    pub today: Today,
    /// A drill, which has the whole screen; its task, and if a round was finished.
    pub drill: Option<Drill>,
    pub(crate) drill_task: Option<Task>,
    pub(crate) drill_finished: bool,
    /// The piece is a cold read, at this grade.
    pub cold: Option<f32>,
    /// Weak spot that the piece has more of.
    pub aimed: Option<Tag>,
    /// Level whose tempo suits the piece.
    pace: u32,
    /// Tab is on screen.
    pub tab: bool,
    track: String,
    pub tempo: u32,
    /// Bar where Start and A begin.
    pub bar: usize,
    pub run: Option<Run>,
    /// Bars, time and tries of this piece so far.
    bars_read: u32,
    seconds: f32,
    pub tries: u32,
    /// Bars that were read, and those that went wrong.
    pub read: Vec<bool>,
    pub missed: Vec<bool>,
    /// What was marked in this music before it moved to another position, and the positions read.
    kept: (BTreeMap<String, [u32; 2]>, Vec<u8>),
    /// Most bars read in one go, and the tempo of it: what counts is how it was read.
    read_at: (u32, u32),
    /// Bars that are left empty this time.
    pub blank: Vec<bool>,
    /// Marking the missed bars, after reading.
    pub marking: bool,
    marked: bool,
    /// Chosen answer, while asking how it was.
    pub rating: Option<usize>,
    pub menu: Option<Menu>,
    /// Page of the progress screen, if open.
    pub stats: Option<usize>,
    pub message: String,
    pub callout: Option<(Button, String)>,
    /// First line of music shown; glides when it changes.
    pub(crate) scroll: f32,
    pub(crate) scrolling: bool,
    pub(crate) last_draw: Option<Instant>,
    /// Size of the music on screen; finding it takes longer than drawing a line.
    pub(crate) sized: Option<crate::view::Fitted>,
    pub(crate) desktop_keys: bool,
    pub(crate) menu_rows: [usize; crate::menu::Page::ALL.len()],
    /// Level chosen in the menu; counts when the menu closes.
    pub(crate) level_edit: Option<f32>,
    /// The menu changed what should be written.
    pub(crate) stale: bool,
    rng: Rng,
    synth: Option<SharedSynth>,
    dir: Option<PathBuf>,
    last_frame: Instant,
    quit: bool,
}

impl Trainer {
    pub fn new(seed: Option<u64>) -> Self {
        let mut rng = seed.map_or_else(Rng::from_time, Rng::new);
        let piece = generate(1, &Request::default(), &mut rng);
        let mut t = Self {
            prefs: Prefs::default(),
            progress: Progress::default(),
            piece,
            level: 1.0,
            lesson: None,
            task: None,
            today: Today::default(),
            drill: None,
            drill_task: None,
            drill_finished: false,
            cold: None,
            aimed: None,
            pace: 1,
            tab: false,
            track: track(None),
            tempo: 60,
            bar: 0,
            run: None,
            bars_read: 0,
            seconds: 0.0,
            tries: 0,
            read: Vec::new(),
            missed: Vec::new(),
            kept: Default::default(),
            read_at: (0, 0),
            blank: Vec::new(),
            marking: false,
            marked: false,
            rating: None,
            menu: None,
            stats: None,
            message: String::new(),
            callout: None,
            scroll: 0.0,
            scrolling: false,
            last_draw: None,
            sized: None,
            desktop_keys: false,
            menu_rows: Default::default(),
            level_edit: None,
            stale: false,
            rng,
            synth: None,
            dir: None,
            last_frame: Instant::now(),
            quit: false,
        };
        t.new_piece();
        t
    }

    pub fn with_synth(mut self, synth: SharedSynth) -> Self {
        self.synth = Some(synth);
        self.apply_sound();
        self
    }

    /// Load preferences and history from `dir` (`<data>/sight`).
    pub fn with_data(mut self, dir: PathBuf) -> Self {
        let path = dir.join(PREFS);
        if let Ok(text) = std::fs::read_to_string(&path) {
            match serde_json::from_str::<Prefs>(&text) {
                Ok(p) => self.prefs = p,
                Err(e) => {
                    log::warn!("prefs: {e}; starting with the defaults, the old file is kept");
                    let _ = std::fs::copy(&path, dir.join("prefs.json.old"));
                }
            }
        }
        let p = &mut self.prefs;
        p.text_zoom = p.text_zoom.clamp(ZOOM_RANGE.0, ZOOM_RANGE.1);
        p.notation_zoom = p.notation_zoom.clamp(ZOOM_RANGE.0, ZOOM_RANGE.1);
        p.lines = p.lines.clamp(1, 2);
        p.scan = p.scan.min(60);
        p.line_bars = p.line_bars.clamp(2, 4);
        p.tempo = p.tempo.map(|t| t.clamp(TEMPO_RANGE.0, TEMPO_RANGE.1));
        p.volume = p.volume.min(VOLUME_MAX);
        p.music_volume = p.music_volume.min(VOLUME_MAX);
        p.metronome.volume = p.metronome.volume.min(VOLUME_MAX);
        p.request.position = p.request.position.map(|x| x.min(MAX_POSITION));
        p.request.second = p.request.second.map(|x| x.min(MAX_POSITION));
        p.request.key = p.request.key.map(|k| k.clamp(-7, 7));
        p.request.bars = p.request.bars.map(|b| b.clamp(4, 32));
        // a time signature from another version that this one cannot write
        p.request.meter = p.request.meter.filter(|m| crate::music::Meter::ALL.contains(m));
        self.progress = Progress::load(&dir);
        self.dir = Some(dir);
        self.apply_sound();
        self.new_piece();
        if self.progress.entries.is_empty() {
            self.message = "Welcome! Start: read along. FN1: menu".into();
        } else {
            self.message = "Select: practice for today".into();
        }
        self
    }

    pub fn with_desktop_keys(mut self, on: bool) -> Self {
        self.desktop_keys = on;
        self
    }

    pub fn theme(&self) -> &'static Theme {
        &THEMES[theme_index(&self.prefs.theme)]
    }

    pub fn save(&self) {
        let Some(dir) = &self.dir else { return };
        // write next to it, then rename: never half a file
        let write = || -> std::io::Result<()> {
            std::fs::create_dir_all(dir)?;
            let tmp = dir.join("prefs.json.tmp");
            std::fs::write(&tmp, serde_json::to_string_pretty(&self.prefs)?)?;
            std::fs::rename(tmp, dir.join(PREFS))
        };
        if let Err(e) = write() {
            log::error!("prefs: {e}");
        }
    }

    // ---- pieces ----------------------------------------------------------

    /// Level for the chosen position, from the history.
    pub fn current_level(&self) -> f32 {
        self.progress.level(&track(self.prefs.request.position))
    }

    /// Place in the course: chosen by hand, or from the history.
    pub fn current_place(&self) -> Place {
        let chosen = self.prefs.place.as_ref().and_then(|(id, step)| {
            Some(Place { unit: course::find(id)?, step: (*step).clamp(1, STEPS.len()) - 1 })
        });
        chosen.unwrap_or_else(|| course::place(&self.progress))
    }

    /// Other music of the same kind; the piece on screen is not rated.
    pub(crate) fn new_music(&mut self) {
        self.new_piece();
        self.message = if self.lesson.is_some() { "New music, same step" } else { "New music, same level" }.into();
    }

    pub(crate) fn go_to(&mut self, at: Place) {
        self.prefs.place = Some((UNITS[at.unit].id.into(), at.step + 1));
        self.prefs.free = false;
    }

    /// Tempo that suits the piece.
    pub(crate) fn suggested_tempo(&self) -> u32 {
        tempo_for(self.pace, self.piece.meter)
    }

    pub fn new_piece(&mut self) {
        self.stop();
        let now = satb::library::now();
        let weak = if self.prefs.aim && self.cold.is_none() { coach::weak(&self.progress, now) } else { Vec::new() };
        let planned = self.task.filter(|t| !matches!(t, Task::Course(_) | Task::Flash(_))).and_then(|t| Some((t, coach::plan_for(&self.progress, t, &mut self.rng)?)));
        self.aimed = None;
        if self.cold.is_some() {
            let plan = coach::cold_plan(&self.progress, &mut self.rng);
            self.lesson = None;
            self.pace = plan.rhythm * 3;
            self.piece = compose(&plan, &mut self.rng);
        } else if let Some((task, plan)) = planned {
            self.lesson = match task {
                Task::Review(at) | Task::Easy(at) => Some(at),
                _ => None,
            };
            self.track = track_of(self.task).into();
            self.level = 0.0;
            self.pace = plan.rhythm * 3;
            self.piece = match task {
                Task::Weak(tag) => coach::aim_at(|r| compose(&plan, r), &[tag], &mut self.rng).0,
                Task::Review(at) | Task::Easy(at) => course::write(at, &mut self.rng),
                _ => compose(&plan, &mut self.rng),
            };
        } else if self.prefs.free && self.task.is_none() {
            self.lesson = None;
            self.track = track(self.prefs.request.position);
            self.level = self.current_level();
            self.pace = self.level as u32;
            let (level, request) = (self.pace, &self.prefs.request);
            (self.piece, self.aimed) = coach::aim(|r| generate(level, request, r), &weak, &mut self.rng);
        } else {
            let at = self.current_place();
            self.lesson = Some(at);
            self.track = course::TRACK.into();
            self.level = 0.0;
            self.pace = course::tempo_level(at);
            // a scale is a scale
            let weak = if at.step == 0 { &[] } else { &weak[..] };
            (self.piece, self.aimed) = coach::aim(|r| course::write(at, r), weak, &mut self.rng);
        }
        self.tempo = self.prefs.tempo.filter(|_| self.cold.is_none()).unwrap_or_else(|| self.suggested_tempo());
        // a test is read from the notes alone
        self.tab = self.prefs.tab && !self.piece.rhythm && self.cold.is_none();
        self.kept = Default::default();
        self.read_at = (0, 0);
        self.bar = 0;
        self.scroll = 0.0;
        (self.bars_read, self.seconds, self.tries) = (0, 0.0, 0);
        self.read = vec![false; self.piece.bars.len()];
        self.missed = self.read.clone();
        self.blank = self.read.clone();
        (self.marking, self.marked) = (false, false);
        self.rating = None;
        self.stale = false;
    }

    /// The same music in the next position where it can be played.
    pub(crate) fn other_position(&mut self, d: i32) {
        let n = MAX_POSITION as i32 + 1;
        let now = self.piece.bars[self.bar].position as i32;
        let found = (1..n).map(|i| (now + d * i).rem_euclid(n) as u8).find_map(|p| self.piece.moved(p));
        self.message = match found {
            Some(p) => {
                // what was read so far belongs to the old position
                if self.read.contains(&true) {
                    let here = self.positions();
                    self.kept.1.extend(here);
                    if self.marked {
                        add_facts(&mut self.kept.0, facts::count(&self.piece, &self.read, &self.missed));
                    }
                }
                self.piece = p;
                self.read.fill(false);
                self.missed.fill(false);
                self.marked = false;
                self.bar = 0;
                format!("Same music, {}", place_name(self.piece.bars[0].position))
            }
            None if self.piece.rhythm => "A rhythm has no position".into(),
            None => "This music fits in no other position".into(),
        };
    }

    /// Set the level by hand; kept in the history like a rated piece.
    pub(crate) fn set_level(&mut self, level: f32) {
        let track = track(self.prefs.request.position);
        let before = self.progress.level(&track);
        let after = level.clamp(1.0, MAX_LEVEL as f32).floor();
        if after == before.floor() {
            return;
        }
        self.progress.add(Entry { time: satb::library::now(), track, level: before, after, ..Default::default() });
        self.stale = true;
    }

    fn positions(&self) -> Vec<u8> {
        self.piece.bars.iter().map(|b| b.position).collect()
    }

    /// Facts about the piece and the reading, for the history.
    pub(crate) fn entry(&self) -> Entry {
        let mut positions = self.kept.1.clone();
        if positions.is_empty() || self.read.contains(&true) {
            positions.extend(self.positions());
        }
        positions.sort_unstable();
        positions.dedup();
        Entry {
            time: satb::library::now(),
            track: self.track.clone(),
            level: self.level,
            key: self.piece.bars[0].key,
            minor: self.piece.bars[0].minor,
            meter: self.piece.meter.name(),
            tempo: if self.read_at.0 > 0 { self.read_at.1 } else { self.tempo },
            key_changes: self.piece.modulates(),
            positions,
            bars: self.bars_read,
            seconds: self.seconds.round() as u32,
            tries: self.tries,
            ..Default::default()
        }
    }

    /// Where an answer leads in the course; only its own lessons move you.
    pub(crate) fn next_place_after(&self, rating: u8) -> Option<Place> {
        let at = self.lesson.filter(|_| self.track == course::TRACK)?;
        Some(at.after(rating, course::easy_run(&self.progress)))
    }

    fn rate(&mut self, answer: usize) {
        let rating = answer as u8 + 1;
        let next = self.next_place_after(rating);
        let after = if crate::progress::is_free(&self.track) { self.progress.next_level(&self.track, rating) } else { 0.0 };
        // marks from before the music moved to another position count too
        let mut counted = std::mem::take(&mut self.kept.0);
        let marked = self.marked || !counted.is_empty();
        if self.marked || !marked {
            add_facts(&mut counted, facts::count(&self.piece, &self.read, &self.missed));
        }
        let id = |p: Option<Place>| p.map_or(String::new(), |p| UNITS[p.unit].id.into());
        let step = |p: Option<Place>| p.map_or(0, |p| p.step as u8 + 1);
        let e = Entry {
            after,
            rating,
            unit: id(self.lesson),
            step: step(self.lesson),
            next_unit: id(next),
            next_step: step(next),
            marked,
            missed: (0..self.missed.len()).filter(|&b| self.missed[b]).map(|b| b as u16).collect(),
            facts: counted,
            ..self.entry()
        };
        self.progress.add(e);
        let before = self.level;
        let lesson = self.lesson;
        if next.is_some() {
            // from here on the history knows the place
            self.prefs.place = None;
            self.save();
        }
        if let Some(task) = self.task.take() {
            self.new_piece();
            return self.task_done(task);
        }
        self.new_piece();
        let (was, now) = (before as u32, after as u32);
        self.message = if self.progress.failed {
            NOT_WRITTEN.into()
        } else if let (Some(from), Some(to)) = (lesson, next) {
            if from.unit != to.unit {
                format!("Unit {}: {}", UNITS[to.unit].id, UNITS[to.unit].title())
            } else if from == to {
                format!("Once more: {}", to.step().name())
            } else {
                format!("{}: {}", to.step().name(), to.step().about())
            }
        } else if now > was {
            format!("Level {now}: {}", unlock(now))
        } else if now < was {
            format!("Back to level {now}, take your time")
        } else {
            format!("Level {after:.1}, next piece")
        };
    }

    // ---- sound -----------------------------------------------------------

    /// Hand instrument and volumes to the synth.
    pub(crate) fn apply_sound(&self) {
        let Some(mut s) = self.synth.as_ref().and_then(|s| s.lock().ok()) else { return };
        s.instrument = if self.prefs.guitar { Instrument::Guitar } else { Instrument::Tone };
        s.master = self.prefs.volume as f32 / 100.0;
        s.volumes = [self.prefs.music_volume as f32 / 100.0; brick_audio::CHANNELS];
        s.click_volume = self.prefs.metronome.volume as f32 / 100.0;
        s.click_sound = self.prefs.metronome.sound.sound();
    }

    pub(crate) fn play_events(&self, events: Vec<NoteEvent>) {
        let Some(mut s) = self.synth.as_ref().and_then(|s| s.lock().ok()) else { return };
        if events.is_empty() { s.stop() } else { s.play(events) }
    }

    /// A random number to start a drill with.
    pub(crate) fn seed(&mut self) -> u64 {
        self.rng.below(u64::MAX)
    }

    pub(crate) fn preview_click(&self) {
        let Some(mut s) = self.synth.as_ref().and_then(|s| s.lock().ok()) else { return };
        if !s.is_playing() {
            s.play_with_clicks(Vec::new(), vec![ClickEvent { start: 0, level: ClickLevel::Accent }]);
        }
    }

    pub(crate) fn preview_note(&self) {
        let Some(mut s) = self.synth.as_ref().and_then(|s| s.lock().ok()) else { return };
        let first = self.piece.notes.iter().find_map(|n| n.pitches.first());
        if let (false, Some(p)) = (s.is_playing(), first) {
            s.preview(self.sounding(p.midi), 350, 0, None);
        }
    }

    fn sounding(&self, midi: u8) -> u8 {
        if self.prefs.octave_up { midi + 12 } else { midi }
    }

    pub fn start(&mut self, mode: Mode) {
        // look over a piece before you read it for the first time
        let scan = if mode == Mode::Read && self.tries == 0 { self.prefs.scan } else { 0 };
        self.blank = match mode {
            Mode::Read if self.prefs.gaps && self.cold.is_none() => crate::drills::gaps(&self.piece, &mut self.rng),
            _ => vec![false; self.piece.bars.len()],
        };
        // you need notes to get in
        self.blank.iter_mut().skip(self.bar).take(2).for_each(|b| *b = false);
        self.run_after(mode, scan, self.piece.played());
    }

    /// Play only the chosen bar.
    fn hear_bar(&mut self) {
        let end = self.piece.first_played(self.bar) + self.piece.meter.ticks();
        self.run_after(Mode::Listen, 0, end);
    }

    /// Start at the chosen bar, where it is played first, and go on to the played tick `to`.
    fn run_after(&mut self, mode: Mode, scan: u32, to: u32) {
        self.stop();
        self.message.clear();
        let Some(synth) = self.synth.clone() else { return };
        let order = self.piece.order();
        let first = self.piece.first_played(self.bar);
        // to listen, do not wait for the upbeat
        let upbeat = mode == Mode::Listen && self.bar == 0 && self.piece.pickup;
        let from = if upbeat { self.piece.notes[1].start } else { first };
        let meter = self.piece.meter;
        let spt = SAMPLE_RATE as f64 * 60.0 / (self.tempo as f64 * meter.pulse() as f64);
        let played = self.piece.played();
        let rit = self.piece.marks.rit.map(|t| ((played - (self.piece.total() - t)) as f64, played as f64));
        let pace = Pace { samples_per_tick: spt, rit };
        // samples from the first note to a played tick
        let after = |t: f64| pace.samples(t) - pace.samples(from as f64);

        // clicks come from the shared metronome, which counts in ticks of a sixteenth
        let scale = TPQ as f64 / satb::model::TPQ as f64;
        let mut grid = Score::empty();
        grid.set_settings(0, BarSettings { beats_per_bar: meter.beats, beat_unit: meter.unit, key_fifths: 0 });
        let metronome = &self.prefs.metronome;
        // when you read you always get a count-in, to know when to begin
        let count_in = if mode == Mode::Read { metronome.count_in.max(1) } else { 0 };
        let (count, before) = Metronome { count_in, ..*metronome }.count_in_clicks(&grid, 0);
        let scan = scan as f64 * SAMPLE_RATE as f64 / spt; // in ticks
        let lead = scan + count as f64 * scale;
        let offset = (lead * spt) as u64;
        let click = |t: f64, level| ClickEvent { start: (t * spt).max(0.0) as u64, level };
        let mut clicks: Vec<ClickEvent> = before.into_iter().map(|(t, l)| click(scan + t * scale, l)).collect();
        if metronome.on {
            let end = (to - first) as f64 / scale;
            let skip = (from - first) as f64;
            let all = metronome.clicks(&grid, 0, end as u32).into_iter().map(|(t, l)| (t * scale - skip, l));
            clicks.extend(all.filter(|x| x.0 > -0.01).map(|(t, l)| ClickEvent { start: offset + after(from as f64 + t).max(0.0) as u64, level: l }));
        }

        let velocity = match (mode, self.prefs.guide) {
            (Mode::Read, _) if self.cold.is_some() => 0.0,
            (Mode::Listen, _) | (_, Guide::Full) => 0.8,
            (_, Guide::Quiet) => 0.25,
            _ => 0.0,
        };
        let mut events: Vec<NoteEvent> = Vec::new();
        if velocity > 0.0 {
            let marks = &self.piece.marks;
            for (k, &bar) in order.iter().enumerate() {
                // played minus written time in this bar
                let late = k as i64 * meter.ticks() as i64 - self.piece.bars[bar].start as i64;
                for (voice, notes) in [(&self.piece.notes, self.piece.in_bar(bar)), (&self.piece.bass, self.piece.bass_in_bar(bar))] {
                    let melody = std::ptr::eq(voice, &self.piece.notes);
                    for n in notes.iter().filter(|n| !n.tied && !n.pitches.is_empty()) {
                        let start = (n.start as i64 + late) as u32;
                        if start < from || start >= to {
                            continue;
                        }
                        let i = voice.partition_point(|m| m.start <= n.start);
                        let held: u32 = voice[i..].iter().take_while(|n| n.tied).map(|n| n.ticks).sum();
                        let (strength, part) = if melody { marks.play(n.start) } else { (if marks.dynamics.is_empty() { 1.0 } else { 0.85 * marks.loudness(n.start) }, 0.95) };
                        let begin = after(start as f64);
                        let len = after((start + n.ticks + held) as f64) - begin;
                        for p in &n.pitches {
                            events.push(NoteEvent {
                                start: offset + begin as u64,
                                len: (len * part as f64) as u64,
                                midi: self.sounding(p.midi),
                                velocity: velocity * strength,
                                pan: 0.0,
                                channel: 0,
                                string: (!self.prefs.octave_up).then_some(p.string),
                            });
                        }
                    }
                }
            }
        }
        // a silent note at the end keeps the clock running to the last beat
        let end = offset + after(to as f64) as u64;
        events.push(NoteEvent { start: end, len: 1, midi: 60, velocity: 0.0, pan: 0.0, channel: 0, string: None });
        self.apply_sound();
        if let Ok(mut s) = synth.lock() {
            s.play_with_clicks(events, clicks);
        }
        if mode == Mode::Read {
            self.tries += 1;
        }
        let ready = from as f64 - count as f64 * scale;
        self.run = Some(Run { mode, from, to, offset, ready, pace, at: from as f64 - lead });
    }

    /// Stop playing, and count what was read.
    pub fn stop(&mut self) {
        let Some(run) = self.run.take() else { return };
        if let Some(mut s) = self.synth.as_ref().and_then(|s| s.lock().ok()) {
            s.stop();
        }
        if run.mode == Mode::Read {
            let at = run.at.min(run.to as f64);
            let bar = self.piece.meter.ticks();
            for (k, &b) in self.piece.order().iter().enumerate() {
                let start = k as u32 * bar;
                self.read[b] |= start >= run.from && (start + bar) as f64 <= at + 1.0 && !self.blank[b];
            }
            let from = run.from as f64;
            let bars = ((at - from).max(0.0) / bar as f64).round() as u32;
            self.bars_read += bars;
            if bars > 0 && bars >= self.read_at.0 {
                self.read_at = (bars, self.tempo);
            }
            if at <= from {
                // stopped before the first note: that was no try
                self.tries = self.tries.saturating_sub(1);
            }
            self.seconds += ((run.pace.samples(at.max(from)) - run.pace.samples(from)) / SAMPLE_RATE as f64) as f32;
        }
    }

    /// Follow the sound; at the end, ask how it was.
    fn follow(&mut self) {
        let Some(run) = &mut self.run else { return };
        let position = self.synth.as_ref().and_then(|s| s.lock().ok()).and_then(|s| s.position());
        let end = run.to as f64;
        match position {
            Some(p) if p < run.offset => run.at = run.from as f64 - (run.offset - p) as f64 / run.pace.samples_per_tick,
            Some(p) => run.at = run.pace.tick(run.pace.samples(run.from as f64) + (p - run.offset) as f64),
            None => run.at = end,
        }
        if run.at >= end {
            let mode = run.mode;
            self.stop();
            if self.marking {
                return; // the bar was heard, go on marking
            }
            self.bar = 0;
            if mode == Mode::Read {
                self.finish();
            }
        }
    }

    /// After reading: first the missed bars, then how it was.
    fn finish(&mut self) {
        self.menu = None;
        self.stats = None;
        if self.cold.is_some() && !self.read.contains(&true) {
            self.message = "Not one full bar yet. Start: try again".into();
            self.tries = 0;
        } else if (self.prefs.mark || self.cold.is_some()) && self.read.contains(&true) {
            self.marking = true;
            self.bar = self.read.iter().position(|&r| r).unwrap_or(0);
        } else {
            self.ask();
        }
    }

    fn ask(&mut self) {
        self.menu = None;
        self.stats = None;
        self.marking = false;
        // the more bars were missed, the harder it was
        let count = |v: &[bool]| v.iter().filter(|&&x| x).count();
        let (read, missed) = (count(&self.read).max(1), count(&self.missed));
        self.rating = Some(match missed * 100 / read {
            0..=20 => 2,
            21..=50 => 3,
            _ => 4,
        });
    }

    /// Buttons while marking the missed bars.
    fn mark_input(&mut self, b: Button) {
        match b {
            Button::Left => self.move_bar(-1),
            Button::Right => self.move_bar(1),
            Button::Up => self.move_bar(-(self.prefs.line_bars as i32)),
            Button::Down => self.move_bar(self.prefs.line_bars as i32),
            Button::A if self.read[self.bar] => self.missed[self.bar] ^= true,
            Button::A => self.message = "You did not read this bar, so it does not count".into(),
            Button::X => self.hear_bar(),
            Button::Start | Button::Select => {
                self.marked = true;
                self.bar = 0;
                if self.cold.is_some() {
                    return self.cold_done();
                }
                self.ask();
            }
            Button::B | Button::Menu if self.cold.is_some() => self.message = "Mark the bars, then Start".into(),
            Button::B | Button::Menu => (self.marking, self.bar) = (false, 0),
            _ => {}
        }
    }

    /// Place to show, on paper: the running position, or the chosen bar.
    pub fn here(&self) -> f64 {
        match &self.run {
            Some(r) => self.piece.written(r.at.max(r.from as f64)),
            None => self.piece.bars[self.bar].start as f64,
        }
    }

    /// While it plays: the bar before the next jump to an earlier one, where that goes, and
    /// whether it is less than half a beat away.
    pub(crate) fn next_jump(&self) -> Option<(usize, usize, bool)> {
        let at = self.run.as_ref()?.at.max(0.0);
        let (order, ticks) = (self.piece.order(), self.piece.meter.ticks() as f64);
        let k = (at / ticks) as usize;
        let i = (k..order.len() - 1).find(|&i| order[i + 1] <= order[i])?;
        Some((order[i], order[i + 1], (i + 1) as f64 * ticks - at < self.piece.meter.pulse() as f64 / 2.0))
    }

    /// Playing a bar for the second time, because of a repeat.
    pub fn repeating(&self) -> bool {
        let Some(r) = self.run.as_ref().filter(|r| r.at >= r.from as f64) else { return false };
        let order = self.piece.order();
        let k = ((r.at / self.piece.meter.ticks() as f64) as usize).min(order.len() - 1);
        order[..k].contains(&order[k])
    }

    /// Show the chosen bar at once, without gliding.
    pub fn scroll_to_bar(&mut self) {
        self.scroll = f32::MAX;
    }

    /// Seconds left to look over the piece.
    pub fn scanning(&self) -> Option<u32> {
        let r = self.run.as_ref().filter(|r| r.at < r.ready - 0.01)?;
        Some(((r.ready - r.at) * r.pace.samples_per_tick / SAMPLE_RATE as f64).ceil() as u32)
    }

    /// Look-ahead hides the bar you are in. It comes back after it, to check what you played.
    pub fn hidden(&self, bar: usize) -> bool {
        let Some(r) = self.run.as_ref().filter(|r| r.mode == Mode::Read && r.at >= r.ready - 0.01) else { return false };
        if self.blank.get(bar) == Some(&true) {
            return true;
        }
        let at = |t: f64| t < self.piece.played() as f64 && self.piece.bar_at(self.piece.written(t) as u32) == bar;
        let next = self.prefs.look_next && at(r.at + self.piece.meter.ticks() as f64);
        self.prefs.look_ahead && self.cold.is_none() && r.at >= r.from as f64 && (at(r.at) || next)
    }

    /// Beats left of the count-in.
    pub fn count_in(&self) -> Option<u32> {
        let r = self.run.as_ref().filter(|r| r.at >= r.ready - 0.01 && r.at < r.from as f64)?;
        Some(((r.from as f64 - r.at) / self.piece.meter.pulse() as f64).ceil() as u32)
    }

    // ---- buttons ---------------------------------------------------------

    fn move_bar(&mut self, d: i32) {
        self.bar = (self.bar as i32 + d).clamp(0, self.piece.bars.len() as i32 - 1) as usize;
    }

    fn change_tempo(&mut self, d: i32) {
        self.tempo = ((self.tempo as i32 + d).clamp(TEMPO_RANGE.0 as i32, TEMPO_RANGE.1 as i32)) as u32;
        // with a fixed tempo, this is the new one
        if self.prefs.tempo.is_some() {
            self.prefs.tempo = Some(self.tempo);
        }
        self.message = format!("{} beats per minute", self.tempo);
    }

    /// Positions in the order of L1 and R1: by level, open, I to XII.
    pub(crate) fn step_position(now: Option<u8>, d: i32) -> Option<u8> {
        let i = now.map_or(0, |p| p as i32 + 1) + d;
        let i = i.rem_euclid(MAX_POSITION as i32 + 2);
        (i > 0).then_some((i - 1) as u8)
    }

    /// L1 and R1: another step of the course, or another position in free practice.
    fn next_place(&mut self, d: i32) {
        if self.prefs.free {
            return self.lock_position(d);
        }
        self.leave();
        let at = self.current_place().moved(d);
        self.go_to(at);
        self.new_piece();
        let unit = &UNITS[at.unit];
        self.message = format!("{} {}: {}", unit.id, at.step().name(), unit.title());
    }

    fn lock_position(&mut self, d: i32) {
        self.leave();
        self.prefs.request.position = Self::step_position(self.prefs.request.position, d);
        self.new_piece();
        self.message = match self.prefs.request.position {
            None => format!("Positions by level, level {}", self.level as u32),
            Some(p) => format!("Locked to {}, level {}", place_name(p), self.level as u32),
        };
    }

    /// Progress, with the map of the course first when you are in it.
    pub(crate) fn open_stats(&mut self) {
        self.stats = Some(self.prefs.free as usize);
    }

    fn handle(&mut self, b: Button) {
        if let Some(sel) = self.rating {
            match b {
                Button::Up => self.rating = Some(sel.saturating_sub(1)),
                Button::Down => self.rating = Some((sel + 1).min(RATINGS.len() - 1)),
                Button::A => self.rate(sel),
                Button::B | Button::Menu => self.rating = None,
                Button::X => {
                    self.rating = None;
                    self.start(Mode::Listen);
                }
                Button::Select => self.new_music(),
                Button::Y => {
                    self.rating = None;
                    self.other_position(1);
                }
                Button::Start => {
                    self.rating = None;
                    self.start(Mode::Read);
                }
                _ => {}
            }
            return;
        }
        if let Some(page) = self.stats {
            match b {
                Button::Left | Button::L1 => self.stats = Some(page.saturating_sub(1)),
                Button::Right | Button::R1 => self.stats = Some((page + 1).min(crate::view::STATS_PAGES - 1)),
                Button::A | Button::B | Button::Fn1 | Button::Fn2 | Button::Menu => self.stats = None,
                _ => {}
            }
            return;
        }
        if self.menu.is_some() {
            return self.menu_input(b);
        }
        if self.today.row.is_some() {
            return self.today_input(b);
        }
        if self.marking && self.run.is_none() {
            return self.mark_input(b);
        }
        if let Some(mode) = self.run.map(|r| r.mode) {
            match b {
                Button::Start if self.scanning().is_some() => {
                    // seen enough: count in now
                    self.stop();
                    self.run_after(Mode::Read, 0, self.piece.played());
                    return;
                }
                Button::X if self.scanning().is_some() && self.cold.is_none() => {
                    // looked too long: other music, and the time to look starts again
                    self.new_music();
                    let message = std::mem::take(&mut self.message);
                    self.start(Mode::Read);
                    self.message = message;
                    return;
                }
                _ if self.marking => return self.stop(),
                // one try: stopping ends the test
                Button::Start if self.cold.is_some() => {
                    self.stop();
                    return self.finish();
                }
                _ if self.cold.is_some() => return,
                Button::Start | Button::A | Button::B => {
                    self.stop();
                    self.message = if mode == Mode::Read && self.tries > 0 { "Stopped. Select: rate it" } else { "Stopped" }.into();
                    return;
                }
                // a slip on the other buttons does not disturb you
                Button::Menu | Button::Fn1 | Button::Fn2 | Button::X => self.stop(),
                _ => return,
            }
        }
        if self.cold.is_some() {
            return self.cold_input(b);
        }
        match b {
            Button::Start => self.start(Mode::Read),
            Button::A => self.start(Mode::Listen),
            Button::B => self.bar = 0,
            Button::X => self.new_music(),
            Button::Y if self.piece.rhythm => self.message = "A rhythm has no tab".into(),
            Button::Y => {
                self.tab = !self.tab;
                self.prefs.tab = self.tab;
            }
            Button::Left => self.move_bar(-1),
            Button::Right => self.move_bar(1),
            Button::Up => self.move_bar(-(self.prefs.line_bars as i32)),
            Button::Down => self.move_bar(self.prefs.line_bars as i32),
            Button::L1 => self.next_place(-1),
            Button::R1 => self.next_place(1),
            Button::L2 => self.change_tempo(-4),
            Button::R2 => self.change_tempo(4),
            Button::Select if self.tries > 0 => self.finish(),
            Button::Select => self.open_today(),
            Button::Fn1 => self.open_menu(),
            Button::Fn2 => self.open_stats(),
            Button::Menu => self.exit(),
        }
    }

    /// Save and close the app.
    pub(crate) fn exit(&mut self) {
        self.save();
        self.quit = true;
    }

    /// Learn mode: what the last button did.
    fn explain(&self, b: Button, was: &Before) -> String {
        if !self.message.is_empty() {
            return self.message.clone();
        }
        if was.rating {
            return match b {
                Button::Up | Button::Down => format!("your answer: {}", RATINGS[self.rating.unwrap_or(2)]),
                Button::B => "back to the piece, not rated".into(),
                Button::X => "plays it so you can compare".into(),
                Button::Start => "read it once more before you rate it".into(),
                _ => "does nothing here".into(),
            };
        }
        if was.stats {
            return if self.stats.is_some() { "another page of your progress" } else { "closed your progress" }.into();
        }
        if let Some(m) = &self.menu {
            let row = m.row();
            return format!("{}: {}", row.label(), self.value(row));
        }
        if let Some(i) = self.today.row.and_then(|r| self.today.items.get(r)) {
            return format!("{}. A starts it", i.title);
        }
        if was.today {
            return "closed today's list".into();
        }
        if was.menu {
            return "closed the menu".into();
        }
        let bar = self.piece.number(self.bar);
        if was.marking {
            return match b {
                Button::A if self.missed[self.bar] => format!("bar {bar} went wrong"),
                Button::A => format!("bar {bar} was fine"),
                Button::X => format!("plays bar {bar}"),
                Button::Start | Button::Select => "done marking, now say how it was".into(),
                Button::B | Button::Menu => "back to the piece, not rated".into(),
                _ => format!("bar {bar}: A marks it if it went wrong"),
            };
        }
        if self.cold.is_some() && was.run {
            return match b {
                Button::Start if self.run.is_some() => "counts in now".into(),
                Button::Start => "ends the test: mark the bars that went wrong".into(),
                _ => "does nothing during the test".into(),
            };
        }
        match b {
            Button::Start if self.scanning().is_some() => "look the music over; Start again to begin now".into(),
            Button::Start => format!("read from bar {bar}: count-in first, then play along"),
            Button::A => format!("plays from bar {bar}, press again to stop"),
            Button::Left | Button::Right | Button::Up | Button::Down if was.run => "stop first".into(),
            Button::Left | Button::Right => format!("bar {bar}, reading starts here"),
            Button::Up | Button::Down => format!("one line {}, bar {bar}", if b == Button::Up { "up" } else { "down" }),
            Button::B => "back to the first bar".into(),
            Button::Y => if self.tab { "shows the tab" } else { "hides the tab" }.into(),
            Button::Select => "mark the missed bars, then say how it was".into(),
            Button::Fn2 => "your progress".into(),
            Button::Menu => "saves and quits: press Menu again to do it".into(),
            _ => "stop first".into(),
        }
    }
}

fn add_facts(to: &mut BTreeMap<String, [u32; 2]>, more: BTreeMap<String, [u32; 2]>) {
    for (tag, n) in more {
        let e = to.entry(tag).or_default();
        *e = [e[0] + n[0], e[1] + n[1]];
    }
}

struct Before {
    rating: bool,
    stats: bool,
    menu: bool,
    today: bool,
    marking: bool,
    run: bool,
}

impl App for Trainer {
    fn input(&mut self, input: Input) {
        let b = match input {
            // held down, only these go on in a drill
            Input::Repeat(b) if self.drill.is_some() && !matches!(b, Button::Up | Button::Down) => return,
            Input::Press(b) | Input::Repeat(b) => b,
            Input::Release(_) => return,
        };
        self.message.clear();
        if self.drill.is_some() {
            self.drill_input(b);
            let said = |d: &Drill| crate::drill_run::explain(d, b);
            self.callout = self.prefs.learn.then(|| (b, self.drill.as_ref().map_or("left the drill".into(), said)));
            return;
        }
        let was = Before { rating: self.rating.is_some(), stats: self.stats.is_some(), menu: self.menu.is_some(), today: self.today.row.is_some(), marking: self.marking, run: self.run.is_some() };
        // in learn mode the first press on Menu only explains it
        let on_score = !(was.rating || was.stats || was.menu || was.today || was.marking) && self.cold.is_none();
        let explained = matches!(self.callout, Some((Button::Menu, _)));
        if !(self.prefs.learn && on_score && b == Button::Menu && !explained) {
            self.handle(b);
        }
        self.callout = self.prefs.learn.then(|| (b, self.explain(b, &was)));
    }

    fn update(&mut self) -> bool {
        if self.drill.is_some() {
            return self.drill_update();
        }
        let running = self.run.is_some();
        self.follow();
        if running && self.run.is_none() {
            return true; // it just ended
        }
        // 30 pictures a second are enough, and leave the processor time for the sound
        if !(running || self.scrolling) || self.last_frame.elapsed() < Duration::from_millis(30) {
            return false;
        }
        self.last_frame = Instant::now();
        true
    }

    fn draw(&mut self, canvas: &mut Canvas) {
        crate::view::draw(self, canvas);
    }

    fn should_quit(&self) -> bool {
        self.quit
    }
}

/// "open position" or "position V".
pub fn place_name(p: u8) -> String {
    if p == 0 { "open position".into() } else { format!("position {}", position_name(p)) }
}

/// Title of the piece's key at a bar.
pub fn key_at(p: &Piece, bar: usize) -> String {
    key_title(p.bars[bar].key, p.bars[bar].minor)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slowing_down_goes_both_ways() {
        let even = Pace { samples_per_tick: 100.0, rit: None };
        let slow = Pace { samples_per_tick: 100.0, rit: Some((96.0, 192.0)) };
        for t in 0..220 {
            let t = t as f64;
            assert_eq!(even.samples(t), t * 100.0);
            assert!((slow.tick(slow.samples(t)) - t).abs() < 1e-6, "{t}");
        }
        assert_eq!(slow.samples(96.0), 9600.0);
        let step = |t: f64| slow.samples(t + 1.0) - slow.samples(t);
        assert!(step(100.0) < step(150.0) && step(150.0) < step(190.0));
        assert!((step(191.0) - 100.0 * (1.0 + SLOWER)).abs() < 1.0);
    }
}
