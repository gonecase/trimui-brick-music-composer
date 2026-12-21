//! Editing state and button handling.

use crate::library;
use crate::model::{spell, step_to_midi, Dur, Note, Score, DEFAULT_STEP, MIDI_RANGE, TPQ};
use crate::settings::Settings;
use crate::tab::{self, Fingering};
use brick_audio::{ClickEvent, ClickLevel, NoteEvent, SharedSynth, SAMPLE_RATE};
use crate::metronome::Metronome;
use brick_core::{theme_index, App, Button, Canvas, Input, Theme, THEMES};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewMode {
    Notation,
    Both,
    Tab,
}

impl ViewMode {
    pub fn shows_tab(self) -> bool {
        self != ViewMode::Notation
    }

    pub fn name(self) -> &'static str {
        match self {
            ViewMode::Notation => "notation",
            ViewMode::Both => "both",
            ViewMode::Tab => "tab",
        }
    }

    pub const ALL: [ViewMode; 3] = [ViewMode::Notation, ViewMode::Both, ViewMode::Tab];

    fn from_name(s: &str) -> Self {
        Self::ALL.into_iter().find(|m| m.name() == s).unwrap_or(ViewMode::Notation)
    }
}

/// App preferences, kept apart from the score (prefs.json next to the score).
#[derive(Serialize, Deserialize, Default)]
struct Prefs {
    #[serde(default)]
    theme: String,
    #[serde(default)]
    view: String,
    #[serde(default)]
    two_staves: bool,
    #[serde(default = "full")]
    text_zoom: u32,
    #[serde(default = "full")]
    notation_zoom: u32,
    #[serde(default = "full")]
    tab_zoom: u32,
    #[serde(default)]
    hidden: [bool; 4],
    #[serde(default)]
    metronome: Metronome,
    /// File name of the open song in the songs folder.
    #[serde(default)]
    current: String,
}

fn full() -> u32 {
    100
}

/// Zoom steps in percent: text size, and notation and tab size and spacing.
pub const ZOOM_RANGE: (u32, u32) = (70, 160);
pub const ZOOM_STEP: u32 = 10;

const PAN: [f32; 4] = [0.35, 0.15, -0.15, -0.35];
const SAVE_AFTER: Duration = Duration::from_secs(2);

pub struct Editor {
    pub score: Score,
    /// Active voice 0..4 (S, A, T, B).
    pub voice: usize,
    /// Cursor note index per voice.
    pub cursor: [usize; 4],
    /// Horizontal scroll in layout pixels (managed by the view).
    pub view_x: f32,
    /// Tick where playback started (for the playhead).
    pub play_from: Option<u32>,
    pub message: String,
    pub mode: ViewMode,
    /// Open settings screen, if any.
    pub settings: Option<Settings>,
    /// Index into `THEMES`.
    pub theme: usize,
    /// Notation on a grand staff (split at middle C) instead of one octave-down treble staff.
    pub two_staves: bool,
    /// Zoom in percent (see ZOOM_RANGE).
    pub text_zoom: u32,
    pub notation_zoom: u32,
    pub tab_zoom: u32,
    /// Voices hidden from notation and tab (they still play).
    pub hidden: [bool; 4],
    /// Open screen, if shown.
    pub browser: Option<Browser>,
    /// Chords screen (Settings > Chords) and its choices.
    pub chord_panel: crate::chord_panel::ChordPanel,
    pub metronome: Metronome,
    /// Samples of count-in before the playhead starts moving.
    play_offset: u64,
    /// Recent taps of "Tap tempo".
    taps: Vec<Instant>,
    /// Show the desktop keyboard keys on the controls page.
    pub desktop_keys: bool,
    /// Bumped on every score change; invalidates the fingering cache.
    rev: u64,
    fingering: Option<((u64, [bool; 4]), Fingering)>,
    synth: Option<SharedSynth>,
    /// Data folder (`<data>/satb`): prefs.json and the songs folder.
    dir: Option<PathBuf>,
    /// File name of the open song in the songs folder.
    file: Option<String>,
    /// Score changed since the last save (prefs are saved every time).
    score_dirty: bool,
    changed_at: Option<Instant>,
    quit: bool,
}

impl Editor {
    pub fn new(score: Score) -> Self {
        Self {
            score,
            voice: 0,
            cursor: [0; 4],
            view_x: 0.0,
            play_from: None,
            message: String::new(),
            mode: ViewMode::Notation,
            settings: None,
            theme: 0,
            two_staves: false,
            text_zoom: 100,
            notation_zoom: 100,
            tab_zoom: 100,
            hidden: [false; 4],
            browser: None,
            chord_panel: Default::default(),
            metronome: Metronome::default(),
            play_offset: 0,
            taps: Vec::new(),
            desktop_keys: false,
            rev: 0,
            fingering: None,
            synth: None,
            dir: None,
            file: None,
            score_dirty: false,
            changed_at: None,
            quit: false,
        }
    }

    pub fn with_synth(mut self, synth: SharedSynth) -> Self {
        self.synth = Some(synth);
        self
    }

    /// Use the song library in `dir` (`<data>/satb`): opens the last song, or the newest,
    /// or keeps the current score as the first song.
    pub fn with_library(mut self, dir: PathBuf) -> Self {
        let prefs = std::fs::read_to_string(dir.join(PREFS)).ok().map(|s| serde_json::from_str::<Prefs>(&s));
        let mut current = String::new();
        match prefs {
            Some(Ok(p)) => {
                self.theme = theme_index(&p.theme);
                self.mode = ViewMode::from_name(&p.view);
                self.two_staves = p.two_staves;
                let z = |v: u32| v.clamp(ZOOM_RANGE.0, ZOOM_RANGE.1);
                (self.text_zoom, self.notation_zoom, self.tab_zoom) = (z(p.text_zoom), z(p.notation_zoom), z(p.tab_zoom));
                self.metronome = p.metronome;
                self.hidden = if p.hidden.iter().all(|&h| h) { [false; 4] } else { p.hidden };
                current = p.current;
            }
            Some(Err(e)) => log::warn!("prefs: {e}"),
            None => {}
        }
        self.dir = Some(dir.clone());
        migrate_single_file(&dir);

        let songs = library::list(&dir);
        let pick = songs.iter().find(|s| s.file == current).or(songs.first()).map(|s| s.file.clone());
        match pick {
            Some(file) => self.load_song(&file),
            None => {
                // first run: the score we have becomes the first song
                let t = library::now();
                self.score.created = t;
                self.file = Some(library::new_file_name(&dir, t));
                self.score_dirty = true;
                self.save();
            }
        }
        if self.hidden[self.voice] {
            self.voice = self.next_visible(self.voice, 1);
        }
        self
    }

    fn load_song(&mut self, file: &str) {
        let Some(dir) = &self.dir else { return };
        let path = library::songs_dir(dir).join(file);
        match library::load(&path) {
            Ok(score) => {
                log::info!("loaded {}", path.display());
                self.score = score;
                self.file = Some(file.to_string());
                self.cursor = [0; 4];
                self.view_x = 0.0;
                self.score_dirty = false;
                self.changed();
                self.score_dirty = false;
                self.message = format!("Opened {}", self.score.title);
                self.prefs_changed(); // remember which song is open
            }
            Err(e) => {
                log::error!("open {}: {e}", path.display());
                self.message = "Could not open".into();
            }
        }
    }

    /// Save the open song, then start a new empty one with an automatic name.
    pub fn new_song(&mut self) {
        self.save();
        let Some(dir) = self.dir.clone() else { return };
        let songs = library::list(&dir);
        let t = library::now();
        let mut score = Score::empty();
        let taken: Vec<&str> = songs.iter().map(|s| s.title.as_str()).collect();
        score.title = crate::names::unique_title(&mut crate::names::Rng::from_time(), &taken, crate::settings::TITLE_MAX);
        score.tuning = self.score.tuning.clone();
        score.created = t;
        self.score = score;
        self.file = Some(library::new_file_name(&dir, t));
        self.cursor = [0; 4];
        self.view_x = 0.0;
        self.changed();
        self.save();
        self.message = format!("New: {}", self.score.title);
    }

    /// Save the open song now (it is also saved 2 s after each change).
    pub fn save_now(&mut self) {
        self.score_dirty = true;
        self.save();
        if self.message.is_empty() {
            self.message = "Saved".into();
        }
    }

    /// Is `file` the song that is open now?
    pub fn is_open(&self, file: &str) -> bool {
        self.file.as_deref() == Some(file)
    }

    /// Show the open screen.
    pub fn open_browser(&mut self) {
        self.save();
        let Some(dir) = &self.dir else { return };
        let songs = library::list(dir);
        let sel = songs.iter().position(|s| Some(&s.file) == self.file.as_ref()).unwrap_or(0);
        self.browser = Some(Browser { songs, sel });
    }

    fn browser_input(&mut self, b: Button) {
        let Some(br) = &mut self.browser else { return };
        match b {
            Button::Up => br.sel = br.sel.saturating_sub(1),
            Button::Down => br.sel = (br.sel + 1).min(br.songs.len().saturating_sub(1)),
            Button::A => {
                let file = br.songs.get(br.sel).map(|s| s.file.clone());
                self.browser = None;
                if let Some(file) = file {
                    if Some(&file) != self.file.as_ref() {
                        self.load_song(&file);
                    }
                }
            }
            Button::B | Button::Fn1 | Button::Menu => self.browser = None,
            _ => {}
        }
    }

    pub fn with_desktop_keys(mut self, on: bool) -> Self {
        self.desktop_keys = on;
        self
    }

    pub fn theme(&self) -> &'static Theme {
        &THEMES[self.theme.min(THEMES.len() - 1)]
    }

    pub fn save(&mut self) {
        self.changed_at = None;
        let Some(dir) = self.dir.clone() else { return };
        if self.score_dirty {
            if let Some(file) = self.file.clone() {
                self.score.updated = library::now();
                match serde_json::to_string_pretty(&self.score) {
                    Ok(json) => self.write_file(&library::songs_dir(&dir).join(file), json),
                    Err(e) => log::error!("serialize: {e}"),
                }
            }
            self.score_dirty = false;
        }
        let prefs = Prefs {
            theme: self.theme().name.into(),
            view: self.mode.name().into(),
            two_staves: self.two_staves,
            text_zoom: self.text_zoom,
            notation_zoom: self.notation_zoom,
            tab_zoom: self.tab_zoom,
            hidden: self.hidden,
            metronome: self.metronome,
            current: self.file.clone().unwrap_or_default(),
        };
        match serde_json::to_string_pretty(&prefs) {
            Ok(json) => self.write_file(&dir.join(PREFS), json),
            Err(e) => log::error!("serialize: {e}"),
        }
    }

    /// Mark preferences (theme, view) as changed, to be saved with the score.
    pub(crate) fn prefs_changed(&mut self) {
        self.changed_at = Some(Instant::now());
    }

    fn write_file(&mut self, path: &std::path::Path, json: String) {
        let tmp = path.with_extension("tmp");
        let res = std::fs::create_dir_all(path.parent().unwrap_or(path))
            .and_then(|_| std::fs::write(&tmp, json))
            .and_then(|_| std::fs::rename(&tmp, path));
        match res {
            Ok(()) => log::debug!("saved {}", path.display()),
            Err(e) => {
                log::error!("save {}: {e}", path.display());
                self.message = "Save failed".into();
            }
        }
    }
}

const PREFS: &str = "prefs.json";

/// Earlier versions kept one score in `current.satb.json`: move it into the songs folder.
fn migrate_single_file(dir: &std::path::Path) {
    let old = dir.join("current.satb.json");
    if !old.exists() {
        return;
    }
    let mut score = match library::load(&old) {
        Ok(s) => s,
        Err(e) => return log::warn!("not migrating {}: {e}", old.display()),
    };
    let t = library::now();
    if score.created == 0 {
        score.created = t;
        score.updated = t;
    }
    let path = library::songs_dir(dir).join(library::new_file_name(dir, score.created));
    let res = std::fs::create_dir_all(library::songs_dir(dir))
        .and_then(|_| std::fs::write(&path, serde_json::to_string_pretty(&score).unwrap_or_default()))
        .and_then(|_| std::fs::rename(&old, dir.join("current.satb.json.migrated")));
    match res {
        Ok(()) => log::info!("moved {} to {}", old.display(), path.display()),
        Err(e) => log::error!("migrate: {e}"),
    }
}

/// The open screen: songs, most recently updated first.
#[derive(Clone, Debug)]
pub struct Browser {
    pub songs: Vec<library::SongInfo>,
    pub sel: usize,
}

impl Editor {

    // ---- helpers -------------------------------------------------------

    pub fn current(&self) -> Option<&Note> {
        self.score.voices[self.voice].notes.get(self.cursor[self.voice])
    }

    fn current_mut(&mut self) -> Option<&mut Note> {
        let v = self.voice;
        let i = self.cursor[v];
        self.score.voices[v].notes.get_mut(i)
    }

    pub fn cursor_tick(&self) -> u32 {
        self.score.voices[self.voice].onset(self.cursor[self.voice])
    }

    pub(crate) fn changed(&mut self) {
        self.changed_at = Some(Instant::now());
        self.score_dirty = true;
        self.rev += 1;
    }

    /// Guitar fingering for the current score (cached until the score changes).
    pub fn fingering(&mut self) -> &Fingering {
        let key = (self.rev, self.hidden);
        if self.fingering.as_ref().is_none_or(|(k, _)| *k != key) {
            // hidden voices are left out of the guitar part
            let mut shown = self.score.clone();
            for (v, voice) in shown.voices.iter_mut().enumerate() {
                if self.hidden[v] {
                    voice.notes.iter_mut().for_each(|n| n.step = None);
                }
            }
            self.fingering = Some((key, tab::solve(&shown)));
        }
        &self.fingering.as_ref().unwrap().1
    }

    /// Cycle the current note's string: auto, then each string that can play it.
    fn cycle_string(&mut self) {
        if !self.mode.shows_tab() {
            return;
        }
        let Some(midi) = self.current_midi() else { return };
        let strings: Vec<u8> = tab::positions(midi, &self.score.tuning).iter().map(|p| p.string).collect();
        if strings.is_empty() {
            self.message = "Out of guitar range".into();
            return;
        }
        let next = match self.current().and_then(|n| n.string) {
            None => Some(strings[0]),
            Some(s) => strings.iter().position(|&x| x == s).and_then(|i| strings.get(i + 1)).copied(),
        };
        if let Some(n) = self.current_mut() {
            n.string = next;
        }
        self.message = match next {
            Some(s) => format!("String {} set", 6 - s),
            None => "String: auto".into(),
        };
        self.changed();
    }

    /// Sounding pitch of the note under the cursor.
    pub fn current_midi(&self) -> Option<u8> {
        self.current().and_then(|n| self.score.midi_at(n, self.cursor_tick()))
    }

    /// Length new notes get: the beat unit of the bar where they start.
    pub fn default_dur_at(&self, tick: u32) -> Dur {
        Dur::from_beat_unit(self.score.bar_at(tick).settings.beat_unit)
    }

    fn preview_current(&mut self) {
        let midi = self.current_midi();
        if let (Some(m), Some(s)) = (midi, &self.synth) {
            if let Ok(mut s) = s.lock() {
                if !s.is_playing() {
                    s.preview(m, 350);
                }
            }
        }
    }

    /// Next shown voice from `v` in direction `d` (+1 or -1); `v` itself if it is the only one.
    pub(crate) fn next_visible(&self, v: usize, d: i32) -> usize {
        (1..=4).map(|k| (v as i32 + d * k).rem_euclid(4) as usize).find(|&u| !self.hidden[u]).unwrap_or(v)
    }

    /// Show or hide a voice. The last shown voice cannot be hidden.
    pub(crate) fn set_hidden(&mut self, v: usize, hide: bool) {
        if hide && self.hidden.iter().enumerate().all(|(u, &h)| u == v || h) {
            self.message = "One voice must stay shown".into();
            return;
        }
        self.hidden[v] = hide;
        if hide && self.voice == v {
            let next = self.next_visible(v, 1);
            self.switch_voice(next);
        }
        self.prefs_changed();
    }

    /// Right on the last note of a voice: add a rest with that note's length and go to it.
    fn advance_or_add_rest(&mut self) {
        let v = self.voice;
        let len = self.score.voices[v].notes.len();
        if self.cursor[v] + 1 < len {
            self.cursor[v] += 1;
            return;
        }
        let (dur, dotted) = match self.current() {
            Some(n) => (n.dur, n.dotted),
            None => (self.default_dur_at(0), false),
        };
        let rest = Note { step: None, alter: None, dur, dotted, string: None };
        self.score.voices[v].notes.push(rest);
        self.cursor[v] = self.score.voices[v].notes.len() - 1;
        self.changed();
    }

    fn switch_voice(&mut self, v: usize) {
        let tick = self.cursor_tick();
        self.voice = v;
        self.cursor[v] = self.score.voices[v].index_at(tick);
    }

    /// Add a note after the cursor (same pitch as the cursor note), with the bar's beat length.
    fn insert(&mut self) {
        let v = self.voice;
        let notes = &self.score.voices[v].notes;
        let cur = notes.get(self.cursor[v]);
        let step = cur
            .and_then(|n| n.step)
            .or_else(|| notes.iter().rev().find_map(|n| n.step))
            .unwrap_or(DEFAULT_STEP[v]);
        let alter = cur.filter(|n| n.step.is_some()).and_then(|n| n.alter);
        let at = if notes.is_empty() { 0 } else { self.cursor[v] + 1 };
        let start = self.score.voices[v].onset(at);
        let mut n = Note::new(step, self.default_dur_at(start));
        n.alter = alter;
        self.score.voices[v].notes.insert(at, n);
        self.cursor[v] = at;
        self.changed();
        self.preview_current();
    }

    fn delete(&mut self) {
        let v = self.voice;
        let notes = &mut self.score.voices[v].notes;
        if self.cursor[v] < notes.len() {
            notes.remove(self.cursor[v]);
            self.cursor[v] = self.cursor[v].min(notes.len().saturating_sub(1));
            self.changed();
        }
    }

    /// Move the current note by `delta` semitones and respell it for the bar's key.
    fn move_pitch(&mut self, delta: i32) {
        let v = self.voice;
        let tick = self.cursor_tick();
        let key = self.score.bar_at(tick).settings.key_fifths;
        let Some(n) = self.current() else { return };
        let midi = match n.step {
            Some(_) => self.current_midi().map(i32::from),
            None => Some(step_to_midi(DEFAULT_STEP[v], 0) - delta), // rest: start at default
        };
        let Some(midi) = midi else { return };
        let target = (midi + delta).clamp(MIDI_RANGE.0, MIDI_RANGE.1);
        let (step, alter) = spell(target, key, delta > 0);
        if let Some(n) = self.current_mut() {
            n.step = Some(step);
            n.alter = alter;
            n.string = None;
        }
        self.changed();
        self.preview_current();
    }

    fn cycle_accidental(&mut self) {
        if let Some(n) = self.current_mut() {
            if n.step.is_none() {
                return;
            }
            n.alter = match n.alter {
                None => Some(1),
                Some(1) => Some(-1),
                Some(-1) => Some(0),
                _ => None,
            };
            self.changed();
            self.preview_current();
        }
    }

    fn set_duration(&mut self, longer: bool) {
        if let Some(n) = self.current_mut() {
            n.dur = if longer { n.dur.longer() } else { n.dur.shorter() };
            self.changed();
        }
    }

    fn toggle_dot(&mut self) {
        if let Some(n) = self.current_mut() {
            n.dotted = !n.dotted;
            self.changed();
        }
    }

    fn toggle_rest(&mut self) {
        let v = self.voice;
        let last = self.score.voices[v].notes.iter().rev().find_map(|n| n.step);
        if let Some(n) = self.current_mut() {
            n.step = match n.step {
                Some(_) => None,
                None => Some(last.unwrap_or(DEFAULT_STEP[v])),
            };
            n.alter = None;
            self.changed();
        }
    }

    fn toggle_play(&mut self) {
        if self.stop_playing() {
            return;
        }
        // start at the beginning of the cursor's bar
        let from = self.score.bar_at(self.cursor_tick()).start;
        let spt = self.samples_per_tick();
        let mut events = Vec::new();
        for (v, voice) in self.score.voices.iter().enumerate() {
            let mut t = 0;
            for n in &voice.notes {
                if t >= from {
                    if let Some(midi) = self.score.midi_at(n, t) {
                        let len = (n.ticks() as f64 * spt * 0.95) as u64;
                        events.push(NoteEvent {
                            start: ((t - from) as f64 * spt) as u64,
                            len,
                            midi,
                            velocity: 0.8,
                            pan: PAN[v],
                        });
                    }
                }
                t += n.ticks();
            }
        }
        // clicks to the end of the last bar with notes
        let clicks = if self.metronome.on {
            let end = self.score.total_ticks().max(from + 1);
            let last = self.score.bar_at(end - 1);
            self.metronome.clicks(&self.score, from, last.end())
        } else {
            Vec::new()
        };
        self.start_sequence(from, events, clicks);
    }

    /// Clicks only, from the cursor's bar, for ten minutes or until Start.
    pub fn start_metronome_only(&mut self) {
        self.stop_playing();
        let from = self.score.bar_at(self.cursor_tick()).start;
        let ticks = (600.0 * SAMPLE_RATE as f64 / self.samples_per_tick()) as u32;
        let clicks = self.metronome.clicks(&self.score, from, from + ticks);
        self.start_sequence(from, Vec::new(), clicks);
        self.message = "Metronome: Start stops".into();
    }

    /// Stop playback if it is running; true if it was.
    fn stop_playing(&mut self) -> bool {
        let Some(synth) = self.synth.clone() else { return false };
        let Ok(mut s) = synth.lock() else { return false };
        if s.is_playing() {
            s.stop();
            self.play_from = None;
            return true;
        }
        false
    }

    /// Play notes and clicks from tick `from`, after the count-in.
    fn start_sequence(&mut self, from: u32, mut events: Vec<NoteEvent>, clicks: Vec<(f64, ClickLevel)>) {
        let Some(synth) = self.synth.clone() else { return };
        let Ok(mut s) = synth.lock() else { return };
        let spt = self.samples_per_tick();
        let (count_ticks, count_clicks) = self.metronome.count_in_clicks(&self.score, from);
        let offset = (count_ticks as f64 * spt) as u64;
        for e in &mut events {
            e.start += offset;
        }
        let mut all: Vec<ClickEvent> =
            count_clicks.into_iter().map(|(t, level)| ClickEvent { start: (t * spt) as u64, level }).collect();
        all.extend(clicks.into_iter().map(|(t, level)| ClickEvent { start: offset + ((t - from as f64) * spt) as u64, level }));
        s.click_sound = self.metronome.sound.sound();
        s.click_volume = self.metronome.volume as f32 / 100.0;
        s.play_with_clicks(events, all);
        self.play_from = Some(from);
        self.play_offset = offset;
    }

    /// One click so a sound or volume change can be heard (not while playing).
    pub(crate) fn preview_click(&mut self) {
        let Some(synth) = self.synth.clone() else { return };
        let Ok(mut s) = synth.lock() else { return };
        if s.is_playing() {
            return;
        }
        s.click_sound = self.metronome.sound.sound();
        s.click_volume = self.metronome.volume as f32 / 100.0;
        s.play_with_clicks(Vec::new(), vec![ClickEvent { start: 0, level: ClickLevel::Accent }]);
    }

    /// Tap tempo: the beat is the metronome's beat at the cursor; taps more than 2 s apart
    /// start over. Sets the song tempo from the last few taps.
    pub(crate) fn tap_tempo(&mut self) {
        let now = Instant::now();
        if self.taps.last().is_some_and(|t| now.duration_since(*t) > Duration::from_secs(2)) {
            self.taps.clear();
        }
        self.taps.push(now);
        if self.taps.len() > 6 {
            self.taps.remove(0);
        }
        if self.taps.len() < 2 {
            self.message = "Keep tapping".into();
            return;
        }
        let span = now.duration_since(self.taps[0]).as_secs_f64() / (self.taps.len() - 1) as f64;
        let (beat, _) = self.metronome.pulse(&self.score.bar_at(self.cursor_tick()).settings);
        let quarter_bpm = 60.0 / span * beat as f64 / TPQ as f64;
        self.score.tempo = (quarter_bpm.round() as u32).clamp(20, 300);
        self.changed();
    }

    pub fn samples_per_tick(&self) -> f64 {
        SAMPLE_RATE as f64 * 60.0 / (self.score.tempo.max(1) as f64 * TPQ as f64)
    }

    /// Current playhead tick, if playing.
    pub fn playhead(&self) -> Option<f64> {
        let from = self.play_from?;
        let pos = self.synth.as_ref()?.lock().ok()?.position()?;
        // during the count-in the playhead waits at the start
        Some(from as f64 + pos.saturating_sub(self.play_offset) as f64 / self.samples_per_tick())
    }
}

impl App for Editor {
    fn input(&mut self, input: Input) {
        let b = match input {
            Input::Press(b) | Input::Repeat(b) => b,
            Input::Release(_) => return,
        };
        self.message.clear();
        if self.browser.is_some() {
            return self.browser_input(b);
        }
        if self.chord_panel.open {
            return self.chord_panel_input(b);
        }
        if self.settings.is_some() {
            return self.settings_input(b);
        }
        let v = self.voice;
        let held = matches!(input, Input::Repeat(_));
        match b {
            Button::Left => self.cursor[v] = self.cursor[v].saturating_sub(1),
            // a held Right stops at the end instead of adding many rests
            Button::Right if held => {
                let len = self.score.voices[v].notes.len();
                self.cursor[v] = (self.cursor[v] + 1).min(len.saturating_sub(1));
            }
            Button::Right => self.advance_or_add_rest(),
            Button::Up => self.move_pitch(1),
            Button::Down => self.move_pitch(-1),
            Button::L1 => self.switch_voice(self.next_visible(v, -1)),
            Button::R1 => self.switch_voice(self.next_visible(v, 1)),
            Button::L2 => self.set_duration(false),
            Button::R2 => self.set_duration(true),
            Button::A => self.insert(),
            Button::B => self.delete(),
            Button::X => self.cycle_accidental(),
            Button::Y => self.toggle_dot(),
            Button::Select => self.toggle_rest(),
            Button::Start => self.toggle_play(),
            Button::Fn1 => self.open_settings(),
            Button::Fn2 => self.cycle_string(),
            Button::Menu => {
                self.save();
                self.quit = true;
            }
        }
        if matches!(b, Button::Left | Button::Right | Button::L1 | Button::R1) {
            self.preview_current();
        }
    }

    fn update(&mut self) -> bool {
        if self.changed_at.is_some_and(|t| t.elapsed() > SAVE_AFTER) {
            self.save();
        }
        if self.play_from.is_some() {
            let playing = self.synth.as_ref().and_then(|s| s.lock().ok()).is_some_and(|s| s.is_playing());
            if !playing {
                self.play_from = None;
            }
            return true; // move playhead / clear it
        }
        false
    }

    fn draw(&mut self, canvas: &mut Canvas) {
        crate::view::draw(self, canvas);
    }

    fn should_quit(&self) -> bool {
        self.quit
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use brick_core::Input::Press;

    #[test]
    fn insert_delete_and_voice_switch() {
        let mut e = Editor::new(Score::demo());
        e.input(Press(Button::Right)); // S note 1
        e.input(Press(Button::A)); // insert quarter after it
        assert_eq!(e.score.voices[0].notes.len(), 5);
        assert_eq!(e.cursor[0], 2);
        assert_eq!(e.current().unwrap().dur, Dur::Quarter);
        e.input(Press(Button::Up)); // C5 -> C#5, chromatic
        assert_eq!(e.current().unwrap().step, Some(7));
        assert_eq!(e.current().unwrap().alter, Some(1));
        assert_eq!(e.current_midi(), Some(73));
        e.input(Press(Button::R1)); // to alto, same time position (tick 16)
        assert_eq!(e.voice, 1);
        assert_eq!(e.cursor[1], 2);
        e.input(Press(Button::B));
        assert_eq!(e.score.voices[1].notes.len(), 3);
    }

    #[test]
    fn chromatic_moves_follow_key() {
        let mut e = Editor::new(Score::demo());
        e.score.key_fifths = 1; // G major
        // alto E4: up -> F natural (needs a natural sign in G), up -> F# (in key, no sign)
        e.input(Press(Button::R1));
        e.input(Press(Button::Up));
        assert_eq!((e.current().unwrap().step, e.current().unwrap().alter), (Some(3), Some(0)));
        assert_eq!(e.current_midi(), Some(65));
        e.input(Press(Button::Up));
        assert_eq!((e.current().unwrap().step, e.current().unwrap().alter), (Some(3), None));
        assert_eq!(e.current_midi(), Some(66));
        e.input(Press(Button::Down));
        e.input(Press(Button::Down)); // back to E4
        assert_eq!(e.current_midi(), Some(64));
    }

    #[test]
    fn new_notes_use_bar_beat_unit() {
        let mut e = Editor::new(Score::empty());
        e.score.beats_per_bar = 6;
        e.score.beat_unit = 8;
        e.input(Press(Button::A));
        assert_eq!(e.current().unwrap().dur, Dur::Eighth);
        e.input(Press(Button::R2)); // longer: only this note
        assert_eq!(e.current().unwrap().dur, Dur::Quarter);
        e.input(Press(Button::A));
        assert_eq!(e.current().unwrap().dur, Dur::Eighth);
    }

    #[test]
    fn settings_change_bar_and_title() {
        let mut e = Editor::new(Score::demo());
        e.input(Press(Button::Right));
        e.input(Press(Button::Right)); // bar 2
        e.input(Press(Button::Fn1));
        assert_eq!(e.settings.as_ref().unwrap().bar, 1);
        e.input(Press(Button::Left)); // beats 4 -> 3, from bar 2 on
        assert_eq!(e.score.settings_at(1).beats_per_bar, 3);
        assert_eq!(e.score.settings_at(0).beats_per_bar, 4);
        // title: go to Title row, edit, delete to one letter, set it
        for _ in 0..3 {
            e.input(Press(Button::Down));
        }
        e.input(Press(Button::A));
        for _ in 0..10 {
            e.input(Press(Button::B));
        }
        e.input(Press(Button::Up)); // ' ' -> 'A'
        e.input(Press(Button::Right)); // adds 'A'
        e.input(Press(Button::Up)); // 'B'
        e.input(Press(Button::A));
        assert_eq!(e.score.title, "AB");
        e.input(Press(Button::B));
        assert!(e.settings.is_none());
    }

    #[test]
    fn theme_setting_cycles() {
        use crate::settings::{Row, ROWS};
        let row = |r: Row| ROWS.iter().position(|&x| x == r).unwrap();
        let mut e = Editor::new(Score::demo());
        e.input(Press(Button::Fn1));
        let go = |e: &mut Editor, r: Row| {
            while e.settings.as_ref().unwrap().row < row(r) {
                e.input(Press(Button::Down));
            }
            while e.settings.as_ref().unwrap().row > row(r) {
                e.input(Press(Button::Up));
            }
        };
        go(&mut e, Row::Theme);
        e.input(Press(Button::Right));
        assert_eq!(e.theme().name, "Dracula");
        e.input(Press(Button::Left));
        e.input(Press(Button::Left));
        assert_eq!(e.theme().name, brick_core::THEMES.last().unwrap().name);

        go(&mut e, Row::Staves);
        assert!(!e.two_staves, "one staff is the default");
        e.input(Press(Button::Right));
        assert!(e.two_staves);

        go(&mut e, Row::TextZoom);
        for _ in 0..20 {
            e.input(Press(Button::Right));
        }
        assert_eq!(e.text_zoom, ZOOM_RANGE.1);
        go(&mut e, Row::TabZoom);
        e.input(Press(Button::Left));
        assert_eq!(e.tab_zoom, 90);
    }

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("satb-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn right_at_end_adds_rest() {
        let mut e = Editor::new(Score::demo());
        let len = e.score.voices[0].notes.len();
        for _ in 0..len - 1 {
            e.input(Press(Button::Right));
        }
        assert_eq!(e.score.voices[0].notes.len(), len, "moving inside the voice adds nothing");
        e.input(Press(Button::Y)); // dot the last note
        e.input(Press(Button::Right));
        let n = e.current().unwrap();
        assert_eq!((n.step, n.dur, n.dotted), (None, Dur::Half, true));
        assert_eq!(e.score.voices[0].notes.len(), len + 1);
        e.input(Input::Repeat(Button::Right)); // held: no more rests
        assert_eq!(e.score.voices[0].notes.len(), len + 1);
    }

    #[test]
    fn hidden_voices_are_skipped() {
        let mut e = Editor::new(Score::demo());
        e.set_hidden(1, true);
        e.input(Press(Button::R1));
        assert_eq!(e.voice, 2, "alto is hidden");
        e.set_hidden(2, true);
        assert_eq!(e.voice, 3, "hiding the current voice moves on");
        e.set_hidden(0, true);
        e.set_hidden(3, true);
        assert!(!e.hidden[3], "the last shown voice stays");
        assert!(e.fingering().get(1, 0).is_none(), "hidden voices have no tab");
    }

    #[test]
    fn library_new_open_save() {
        let dir = temp_dir("library");
        let mut e = Editor::new(Score::demo()).with_library(dir.clone());
        assert_eq!(library::list(&dir).len(), 1, "first run keeps the score as a song");
        assert_eq!(e.score.title, "Sketch");
        e.new_song();
        let first_new = e.score.title.clone();
        assert!(first_new != "Sketch" && !first_new.is_empty());
        assert!(e.score.voices.iter().all(|v| v.notes.is_empty()));
        e.input(Press(Button::A));
        e.save();
        let songs = library::list(&dir);
        assert_eq!(songs.len(), 2);
        assert!(songs.iter().all(|s| s.created > 0 && s.updated >= s.created));

        e.open_browser();
        let other = e.browser.as_ref().unwrap().songs.iter().position(|s| s.title == "Sketch").unwrap();
        e.browser.as_mut().unwrap().sel = other;
        e.input(Press(Button::A));
        assert!(e.browser.is_none());
        assert_eq!(e.score.title, "Sketch");

        // a new editor opens the last song again
        e.save();
        let e2 = Editor::new(Score::empty()).with_library(dir.clone());
        assert_eq!(e2.score.title, "Sketch");
        let mut e3 = e2;
        e3.new_song();
        assert_ne!(e3.score.title, first_new);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn migrates_single_file() {
        let dir = temp_dir("migrate");
        std::fs::create_dir_all(&dir).unwrap();
        let mut old = Score::demo();
        old.title = "Old one".into();
        std::fs::write(dir.join("current.satb.json"), serde_json::to_string(&old).unwrap()).unwrap();
        let e = Editor::new(Score::empty()).with_library(dir.clone());
        assert_eq!(e.score.title, "Old one");
        assert!(!dir.join("current.satb.json").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn chord_here_cycles_key_chords() {
        let mut e = Editor::new(Score::demo());
        e.open_chords();
        e.chord_panel.row = crate::chord_panel::CROWS.len() - 1;
        e.input(Press(Button::Right));
        assert_eq!(e.score.chords[0].name, "C");
        e.input(Press(Button::Right));
        assert_eq!((e.score.chords[0].name.as_str(), e.score.chords[0].numeral.as_str()), ("Dm", "ii"));
        e.input(Press(Button::Left));
        e.input(Press(Button::Left));
        assert!(e.score.chords.is_empty(), "back to none");
    }

    #[test]
    fn metronome_prefs_and_tap_tempo() {
        let dir = temp_dir("metronome");
        let mut e = Editor::new(Score::demo()).with_library(dir.clone());
        e.metronome.on = true;
        e.metronome.count_in = 2;
        e.metronome.sound = crate::metronome::SoundName::Wood;
        e.save();
        let e2 = Editor::new(Score::empty()).with_library(dir.clone());
        assert_eq!(e2.metronome, e.metronome);
        let _ = std::fs::remove_dir_all(&dir);

        // two taps half a second apart in 4/4: about 120
        let t0 = Instant::now() - Duration::from_millis(500);
        e.taps = vec![t0];
        e.tap_tempo();
        assert!((118..=122).contains(&e.score.tempo), "{}", e.score.tempo);
    }

    #[test]
    fn empty_voice_insert_uses_default_pitch() {
        let mut e = Editor::new(Score::empty());
        e.input(Press(Button::R1));
        e.input(Press(Button::R1));
        e.input(Press(Button::A));
        assert_eq!(e.score.voices[2].notes[0].step, Some(DEFAULT_STEP[2]));
    }
}
