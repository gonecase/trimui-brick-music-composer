//! Editing state and button handling.

use crate::library;
use crate::model::{spell, step_to_midi, Dur, Note, Score, DEFAULT_STEP, MIDI_RANGE, TPQ};
use crate::exercise::SolveOptions;
use crate::settings::Settings;
use crate::tools::{Clip, History, Selection};
use crate::tab::{self, Fingering};
use brick_audio::{ClickEvent, ClickLevel, GuitarState, Instrument, NoteEvent, SharedSynth, SAMPLE_RATE};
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
    #[serde(default)]
    learn: bool,
    #[serde(default)]
    octave_up: bool,
    #[serde(default)]
    in_key: bool,
    #[serde(default = "yes")]
    guitar: bool,
    #[serde(default)]
    volumes: Volumes,
    #[serde(default)]
    solve: SolveOptions,
}

/// Playback volumes in percent (0 = silent). The metronome keeps its own.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct Volumes {
    pub all: u32,
    pub voices: [u32; 4],
}

impl Default for Volumes {
    fn default() -> Self {
        Self { all: 100, voices: [100; 4] }
    }
}

pub const VOLUME_MAX: u32 = 200;

fn yes() -> bool {
    true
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
    /// Open menu, if any.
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
    /// Chords screen (menu > Chords) and its choices.
    pub chord_panel: crate::chord_panel::ChordPanel,
    pub metronome: Metronome,
    /// Samples of count-in before the playhead starts moving.
    play_offset: u64,
    /// Recent taps of "Tap tempo".
    taps: Vec<Instant>,
    /// Show the desktop keyboard keys on the controls page.
    pub desktop_keys: bool,
    /// Row last used on each page of the menu.
    pub(crate) menu_rows: [usize; crate::settings::Page::ALL.len()],
    /// Play everything an octave higher than written (small speakers lose low notes).
    pub octave_up: bool,
    /// Up and Down move to the next note of the key instead of a half step.
    pub in_key: bool,
    pub volumes: Volumes,
    /// What solve mode shows.
    pub solve: SolveOptions,
    /// Play the recorded nylon guitar instead of the simple tone.
    pub guitar: bool,
    /// Selected notes, from the anchor to the cursor.
    pub selection: Option<Selection>,
    /// Copied notes; kept when another song is opened.
    pub(crate) clip: Option<Clip>,
    pub(crate) history: History,
    /// Select is held down (as a shift button), and another button was pressed meanwhile.
    pub(crate) select_held: bool,
    pub(crate) select_used: bool,
    /// Selected row of the tools panel, if open, and the row it was left at.
    pub tools: Option<usize>,
    pub(crate) tools_row: usize,
    /// Learn mode: say on screen what each button did.
    pub learn: bool,
    /// Last button and what it did, in learn mode.
    pub callout: Option<(Button, String)>,
    /// Solve mode: mistakes found at `rev`, and which of the cursor note's is shown.
    pub(crate) issues: Option<(u64, Vec<crate::counterpoint::Issue>)>,
    pub(crate) issue_focus: usize,
    /// Voice and notes of the last generated cantus.
    pub(crate) last_cantus: Option<(usize, Vec<Note>)>,
    /// The next "Generate cantus" may replace the user's notes.
    pub(crate) confirm_cantus: bool,
    /// Bumped on every score change; invalidates the fingering and mistakes caches.
    pub(crate) rev: u64,
    /// Counts opened and new songs, so undo never mixes two.
    song: u64,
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
            menu_rows: Default::default(),
            octave_up: false,
            in_key: false,
            guitar: true,
            volumes: Volumes::default(),
            solve: SolveOptions::default(),
            selection: None,
            clip: None,
            history: History::default(),
            select_held: false,
            select_used: false,
            tools: None,
            tools_row: 0,
            learn: false,
            callout: None,
            issues: None,
            issue_focus: 0,
            last_cantus: None,
            confirm_cantus: false,
            rev: 0,
            song: 0,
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

    /// Use the song library in `dir` (`<data>/satb`): loads the preferences and starts with a
    /// new empty song. Earlier songs are in the open screen.
    pub fn with_library(mut self, dir: PathBuf) -> Self {
        let prefs = std::fs::read_to_string(dir.join(PREFS)).ok().map(|s| serde_json::from_str::<Prefs>(&s));
        match prefs {
            Some(Ok(p)) => {
                self.theme = theme_index(&p.theme);
                self.mode = ViewMode::from_name(&p.view);
                self.two_staves = p.two_staves;
                let z = |v: u32| v.clamp(ZOOM_RANGE.0, ZOOM_RANGE.1);
                (self.text_zoom, self.notation_zoom, self.tab_zoom) = (z(p.text_zoom), z(p.notation_zoom), z(p.tab_zoom));
                self.metronome = p.metronome;
                self.learn = p.learn;
                self.octave_up = p.octave_up;
                self.in_key = p.in_key;
                self.guitar = p.guitar;
                self.solve = p.solve;
                self.volumes = p.volumes;
                self.volumes.all = self.volumes.all.min(VOLUME_MAX);
                self.volumes.voices = self.volumes.voices.map(|v| v.min(VOLUME_MAX));
                self.metronome.volume = self.metronome.volume.min(VOLUME_MAX);
                self.apply_volumes();
                self.hidden = if p.hidden.iter().all(|&h| h) { [false; 4] } else { p.hidden };
            }
            Some(Err(e)) => log::warn!("prefs: {e}"),
            None => {}
        }
        self.apply_instrument();
        self.dir = Some(dir.clone());
        migrate_single_file(&dir);

        self.start_empty_song();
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
                self.forget_edits();
                self.song += 1;
                self.file = Some(file.to_string());
                self.cursor = [0; 4];
                self.view_x = 0.0;
                self.score_dirty = false;
                self.changed();
                self.score_dirty = false;
                self.message = format!("Opened {}", self.score.title);
            }
            Err(e) => {
                log::error!("open {}: {e}", path.display());
                self.message = "Could not open".into();
            }
        }
    }

    /// Save the open song, then start a new empty one.
    pub fn new_song(&mut self) {
        self.save();
        self.start_empty_song();
        self.message = format!("New: {}", self.score.title);
    }

    /// Replace the open song with an empty one that has an automatic name. Its file is first
    /// written when the song changes, so unused empty songs do not fill the library.
    fn start_empty_song(&mut self) {
        let Some(dir) = self.dir.clone() else { return };
        let songs = library::list(&dir);
        let t = library::now();
        let mut score = Score::empty();
        let taken: Vec<&str> = songs.iter().map(|s| s.title.as_str()).collect();
        score.title = crate::names::unique_title(&mut crate::names::Rng::from_time(), &taken, crate::settings::TITLE_MAX);
        score.tuning = self.score.tuning.clone();
        score.created = t;
        self.score = score;
        self.forget_edits();
        self.song += 1;
        self.file = Some(library::new_file_name(&dir, t));
        self.cursor = [0; 4];
        self.view_x = 0.0;
        self.changed();
        self.score_dirty = false;
        self.changed_at = None;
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

    /// Show the song library.
    pub fn open_browser(&mut self) {
        self.save();
        let Some(dir) = &self.dir else { return };
        let songs = library::list(dir);
        let sel = songs.iter().position(|s| Some(&s.file) == self.file.as_ref()).unwrap_or(0);
        self.browser = Some(Browser { songs, sel, ..Default::default() });
    }

    /// Delete the song selected in the library. If it is the open one, start a new empty song.
    fn delete_selected_song(&mut self) {
        let (Some(dir), Some(br)) = (&self.dir, &mut self.browser) else { return };
        let Some(song) = br.songs.get(br.sel).cloned() else { return };
        if let Err(e) = library::delete(dir, &song.file) {
            log::error!("delete {e}");
            br.failed = true;
            return;
        }
        log::info!("deleted {}", song.file);
        br.songs.remove(br.sel);
        br.sel = br.sel.min(br.songs.len().saturating_sub(1));
        if self.is_open(&song.file) {
            self.stop_playing();
            self.start_empty_song();
        }
        self.message = format!("Deleted {}", song.title);
    }

    fn browser_input(&mut self, b: Button) {
        let Some(br) = &mut self.browser else { return };
        br.failed = false;
        if br.confirm {
            // only A deletes; every other button keeps the song
            br.confirm = false;
            if b == Button::A {
                self.delete_selected_song();
            }
            return;
        }
        match b {
            Button::X => br.confirm = !br.songs.is_empty(),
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
            learn: self.learn,
            octave_up: self.octave_up,
            in_key: self.in_key,
            guitar: self.guitar,
            volumes: self.volumes,
            solve: self.solve,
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

/// The song library: songs, most recently updated first.
#[derive(Clone, Debug, Default)]
pub struct Browser {
    pub songs: Vec<library::SongInfo>,
    pub sel: usize,
    /// Asking whether to delete the selected song.
    pub confirm: bool,
    /// The last delete did not work.
    pub failed: bool,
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

    pub(crate) fn apply_instrument(&self) {
        if let Some(mut s) = self.synth.as_ref().and_then(|s| s.lock().ok()) {
            s.instrument = if self.guitar { Instrument::Guitar } else { Instrument::Tone };
        }
    }

    /// Name of the sound, and whether the guitar can be used.
    pub(crate) fn instrument_name(&self) -> String {
        if !self.guitar {
            return "simple tone".into();
        }
        let state = self.synth.as_ref().and_then(|s| s.lock().ok()).map(|s| s.guitar.clone());
        match state {
            Some(GuitarState::Loading) => "nylon guitar (loading)",
            Some(GuitarState::Missing) => "nylon guitar (file missing)",
            _ => "nylon guitar",
        }
        .into()
    }

    /// Hand the volumes to the synth; heard at once, also while playing.
    pub(crate) fn apply_volumes(&self) {
        let Some(mut s) = self.synth.as_ref().and_then(|s| s.lock().ok()) else { return };
        s.master = self.volumes.all as f32 / 100.0;
        s.volumes = self.volumes.voices.map(|v| v as f32 / 100.0);
        s.click_volume = self.metronome.volume as f32 / 100.0;
    }

    /// Play a short note of voice `v`, to hear its volume (not while playing).
    pub(crate) fn preview_voice(&self, v: usize) {
        let tick = self.cursor_tick();
        let voice = &self.score.voices[v];
        let i = voice.index_at(tick);
        let midi = voice.notes.get(i).and_then(|n| self.score.midi_at(n, voice.onset(i)));
        let midi = self.sounding(midi.unwrap_or(step_to_midi(DEFAULT_STEP[v], 0) as u8));
        if let Some(mut s) = self.synth.as_ref().and_then(|s| s.lock().ok()) {
            if !s.is_playing() {
                s.preview(midi, 350, v, None);
            }
        }
    }

    /// Pitch to play for a written pitch.
    fn sounding(&self, midi: u8) -> u8 {
        if self.octave_up { midi.saturating_add(12).min(127) } else { midi }
    }

    pub(crate) fn preview_current(&mut self) {
        let midi = self.current_midi().map(|m| self.sounding(m));
        let (v, i) = (self.voice, self.cursor[self.voice]);
        // with tab on screen, use the string shown
        let string = (self.mode.shows_tab() && !self.octave_up).then(|| self.fingering().get(v, i)).flatten().map(|p| p.string);
        if let (Some(m), Some(s)) = (midi, &self.synth) {
            if let Ok(mut s) = s.lock() {
                if !s.is_playing() {
                    s.preview(m, 350, v, string);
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
            None => self.new_note_len(v, 0),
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

    /// Pitch (step, accidental) for a new note at index `at` of a voice: that of the note
    /// before it, or else of the first one after it, spelled for the key at `tick`.
    fn nearby_pitch(&self, v: usize, at: usize, tick: u32) -> Option<(i32, Option<i8>)> {
        let voice = &self.score.voices[v];
        let at = at.min(voice.notes.len());
        let i = (0..at).rev().chain(at..voice.notes.len()).find(|&i| voice.notes[i].step.is_some())?;
        let midi = self.score.midi_at(&voice.notes[i], voice.onset(i))?;
        // same key: keep the spelling as written
        let key = |t: u32| self.score.bar_at(t).settings.key_fifths;
        if key(voice.onset(i)) == key(tick) {
            return Some((voice.notes[i].step?, voice.notes[i].alter));
        }
        Some(spell(midi as i32, key(tick), true))
    }

    /// Add a note after the cursor (same pitch as the cursor note), with the bar's beat length.
    fn insert(&mut self) {
        let v = self.voice;
        let notes = &self.score.voices[v].notes;
        let cur = notes.get(self.cursor[v]);
        let from_cur = cur.and_then(|n| n.step.map(|s| (s, n.alter)));
        let at = if notes.is_empty() { 0 } else { self.cursor[v] + 1 };
        let start = self.score.voices[v].onset(at);
        let (step, alter) = from_cur.or_else(|| self.nearby_pitch(v, at, start)).unwrap_or((DEFAULT_STEP[v], None));
        let (dur, dotted) = self.new_note_len(v, start);
        let n = Note { alter, dotted, ..Note::new(step, dur) };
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

    /// Move the current note up (`delta` 1) or down (-1): a half step, respelled for the bar's
    /// key, or to the next note of the key.
    fn move_pitch(&mut self, delta: i32) {
        let v = self.voice;
        let tick = self.cursor_tick();
        let key = self.score.bar_at(tick).settings.key_fifths;
        let Some(n) = self.current() else { return };
        // a rest becomes a note at the pitch of the note before it
        if let (None, Some((step, alter))) = (n.step, self.nearby_pitch(v, self.cursor[v], tick)) {
            return self.start_note_here(step, alter);
        }
        let midi = match n.step {
            Some(_) => self.current_midi().map(i32::from),
            None => Some(step_to_midi(DEFAULT_STEP[v], 0) - delta), // rest: start at default
        };
        let Some(midi) = midi else { return };
        let mut target = (midi + delta).clamp(MIDI_RANGE.0, MIDI_RANGE.1);
        if self.in_key {
            // notes of the key need no accidental
            while spell(target, key, delta > 0).1.is_some() {
                target += delta;
            }
            if target < MIDI_RANGE.0 || target > MIDI_RANGE.1 {
                return;
            }
        }
        let (step, alter) = spell(target, key, delta > 0);
        self.start_note_here(step, alter);
    }

    /// Give the note or rest under the cursor this pitch.
    fn start_note_here(&mut self, step: i32, alter: Option<i8>) {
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
        let (step, alter) = self.nearby_pitch(v, self.cursor[v], self.cursor_tick()).unwrap_or((DEFAULT_STEP[v], None));
        if let Some(n) = self.current_mut() {
            (n.step, n.alter) = match n.step {
                Some(_) => (None, None),
                None => (Some(step), alter),
            };
            self.changed();
        }
    }

    pub(crate) fn toggle_play(&mut self) {
        if self.stop_playing() {
            return;
        }
        // the guitar uses the strings of the tab, unless it plays an octave higher
        let fingering = (self.guitar && !self.octave_up).then(|| self.fingering().clone());
        // the selection, or from the beginning of the cursor's bar
        let selected = self.selected();
        let (from, to) = match selected {
            Some((t0, t1, _)) => (t0, t1),
            None => (self.score.bar_at(self.cursor_tick()).start, u32::MAX),
        };
        let silent = |v: usize| selected.is_some_and(|(_, _, all)| !all && v != self.voice);
        let spt = self.samples_per_tick();
        let mut events = Vec::new();
        for (v, voice) in self.score.voices.iter().enumerate().filter(|(v, _)| !silent(*v)) {
            let mut t = 0;
            for (i, n) in voice.notes.iter().enumerate() {
                if t >= from && t < to {
                    if let Some(midi) = self.score.midi_at(n, t) {
                        let len = (n.ticks() as f64 * spt * 0.95) as u64;
                        events.push(NoteEvent {
                            start: ((t - from) as f64 * spt) as u64,
                            len,
                            midi: self.sounding(midi),
                            velocity: 0.8,
                            pan: PAN[v],
                            channel: v,
                            string: fingering.as_ref().and_then(|f| f.get(v, i)).map(|p| p.string),
                        });
                    }
                }
                t += n.ticks();
            }
        }
        // clicks to the end of the last bar with notes
        let clicks = if self.metronome.on && selected.is_none() {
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
        // a selection starts right away
        let (count_ticks, count_clicks) =
            if self.selection.is_some() { (0, Vec::new()) } else { self.metronome.count_in_clicks(&self.score, from) };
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

impl Editor {
    /// Handle a button and keep what Undo needs.
    fn act(&mut self, b: Button, input: Input) {
        let (before, rev, song) = (self.snapshot(), self.rev, self.song);
        let undone = self.history_len();
        self.handle(b, input);
        if self.rev != rev && self.song == song && self.history_len() == undone {
            self.remember(before, input);
        }
    }

    fn handle(&mut self, b: Button, input: Input) {
        let confirm = std::mem::take(&mut self.confirm_cantus);
        if b == Button::A {
            self.confirm_cantus = confirm;
        }
        if self.browser.is_some() {
            return self.browser_input(b);
        }
        if self.chord_panel.open {
            return self.chord_panel_input(b);
        }
        if self.settings.is_some() {
            return self.settings_input(b);
        }
        if b != Button::Fn2 {
            self.issue_focus = 0;
        }
        if self.tools_input(b, input) {
            return;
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
            Button::Fn2 if self.score.exercise.solve => self.next_issue(),
            Button::Fn2 => self.cycle_string(),
            Button::Menu => self.exit(),
        }
        if matches!(b, Button::Left | Button::Right | Button::L1 | Button::R1) {
            self.preview_current();
        }
    }
}

impl Editor {
    /// Save and close the app.
    pub(crate) fn exit(&mut self) {
        self.save();
        self.quit = true;
    }
}

impl App for Editor {
    fn input(&mut self, input: Input) {
        let Some(input) = self.select_button(input) else { return };
        let (Input::Press(b) | Input::Repeat(b) | Input::Release(b)) = input;
        self.message.clear();
        if !self.learn {
            self.callout = None;
            self.act(b, input);
            if self.learn {
                self.callout = Some((b, "learn mode is on, now press any button".into()));
            }
            return;
        }
        let before = self.before();
        // Menu quits the app: explain it first, do it on the second press
        let explained = matches!(self.callout, Some((Button::Menu, _)));
        if b != Button::Menu || explained || self.settings.is_some() || self.browser.is_some() || self.tools.is_some() || self.selection.is_some() {
            self.act(b, input);
        }
        self.callout = self.learn.then(|| (b, self.callout_text(b, &before)));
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
    use crate::settings::{Page, Row};

    /// Move to a row of the open menu with the buttons.
    fn go(e: &mut Editor, row: Row) {
        while e.settings.as_ref().unwrap().page != Page::Home {
            e.input(Press(Button::B));
        }
        open(e, Page::of(row));
        pick(e, row);
    }

    /// Open a page from the first one, through the page it is on.
    fn open(e: &mut Editor, page: Page) {
        if page != Page::Home {
            open(e, page.parent());
            pick(e, Row::Page(page));
            e.input(Press(Button::A));
        }
    }

    fn pick(e: &mut Editor, row: Row) {
        for _ in 0..20 {
            e.input(Press(Button::Up));
        }
        while e.settings.as_ref().unwrap().row() != row {
            e.input(Press(Button::Down));
        }
    }

    #[test]
    fn new_notes_start_at_the_previous_pitch() {
        let quarter = |s: i32| Note::new(s, Dur::Quarter);
        let rest = || Note { step: None, ..Note::new(0, Dur::Quarter) };
        let setup = |notes: Vec<Note>, cursor: usize| {
            let mut e = Editor::new(Score::empty());
            e.score.voices[0].notes = notes;
            e.cursor[0] = cursor;
            e
        };
        let pitch = |e: &Editor| e.current().map(|n| (n.step, n.alter)).unwrap();
        // past the end, then Up or Down: same pitch first, then it moves
        for (b, moved) in [(Button::Up, 66), (Button::Down, 64)] {
            for in_key in [false, true] {
                let mut e = setup(vec![quarter(9), quarter(3)], 1); // E5 F4
                e.in_key = in_key;
                e.input(Press(Button::Right));
                e.input(Press(b));
                assert_eq!(pitch(&e), (Some(3), None));
                e.input(Press(b));
                assert_eq!(e.current_midi(), Some(if in_key && b == Button::Up { 67 } else { moved }));
            }
        }
        // over several rests, and not the last note of the voice; Select and A do the same
        let notes = || vec![quarter(3), rest(), rest(), quarter(9)];
        for b in [Button::Up, Button::Select, Button::A] {
            let mut e = setup(notes(), 2);
            e.input(Press(b));
            e.input(Input::Release(b));
            assert_eq!(pitch(&e), (Some(3), None), "{b:?}");
        }
        // sharps are kept, and respelled when the key changes
        let sharp = Note { alter: Some(1), ..quarter(3) };
        let mut e = setup(vec![sharp, rest()], 1);
        e.input(Press(Button::Down));
        assert_eq!(pitch(&e), (Some(3), Some(1)));
        let mut e = setup(vec![Note { alter: Some(1), ..Note::new(3, Dur::Whole) }, rest()], 1);
        let bs = crate::model::BarSettings { beats_per_bar: 4, beat_unit: 4, key_fifths: 1 };
        e.score.set_settings(1, bs);
        e.input(Press(Button::Up));
        assert_eq!((pitch(&e), e.current_midi()), ((Some(3), None), Some(66)));
        // nothing before: the first note after it; empty voice: the voice's usual start
        let mut e = setup(vec![rest(), quarter(3)], 0);
        e.input(Press(Button::Up));
        assert_eq!(pitch(&e), (Some(3), None));
        let mut e = setup(vec![rest()], 0);
        e.input(Press(Button::Up));
        assert_eq!(pitch(&e), (Some(DEFAULT_STEP[0]), None));
    }

    #[test]
    fn start_plays_the_selection() {
        let synth = brick_audio::shared();
        let mut e = Editor::new(Score::demo()).with_synth(synth.clone());
        e.cursor[0] = 2;
        e.selection = Some(Selection { anchor: 2, all: false });
        e.input(Press(Button::Start));
        assert_eq!((e.play_from, e.selection.is_some()), (Some(16), true));
        // one half note, not the rest of the song
        let secs = 8.0 * e.samples_per_tick();
        synth.lock().unwrap().render(&mut vec![0.0; 2 * (secs as usize + 9600)]);
        assert!(!synth.lock().unwrap().is_playing());
    }

    #[test]
    fn undo_stays_in_its_song() {
        let dir = temp_dir("undo");
        let mut e = Editor::new(Score::empty()).with_library(dir.clone());
        e.input(Press(Button::A));
        assert!(e.score.total_ticks() > 0);
        e.input(Press(Button::Fn1));
        go(&mut e, Row::New);
        e.input(Press(Button::A));
        let title = e.score.title.clone();
        e.input(Press(Button::Select));
        e.input(Press(Button::B));
        assert_eq!((e.message.as_str(), &e.score.title), ("Nothing to undo", &title));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn up_down_in_key() {
        let mut e = Editor::new(Score::demo());
        e.score.key_fifths = 1; // G major
        e.in_key = true;
        e.input(Press(Button::R1)); // alto E4
        let mut seen = Vec::new();
        for b in [Button::Up, Button::Up, Button::Down, Button::Down, Button::Down] {
            e.input(Press(b));
            assert_eq!(e.current().unwrap().alter, None);
            seen.push(e.current_midi().unwrap());
        }
        assert_eq!(seen, [66, 67, 66, 64, 62]); // F# G F# E D
        // from a note outside the key to the nearest one of the key
        e.input(Press(Button::X)); // D#
        assert_eq!(e.current_midi(), Some(63));
        e.input(Press(Button::Up));
        assert_eq!((e.current_midi(), e.current().unwrap().alter), (Some(64), None));
        // in every key it stays in the key and in range, both ways
        for key in -7..=7 {
            e.score.key_fifths = key;
            for b in [Button::Up, Button::Down] {
                for _ in 0..60 {
                    e.input(Press(b));
                    let n = *e.current().unwrap();
                    let midi = e.current_midi().unwrap() as i32;
                    assert!(n.alter.is_none() && (MIDI_RANGE.0..=MIDI_RANGE.1).contains(&midi), "key {key}: {n:?}");
                }
            }
        }
        // the menu switches it; half steps are the default
        let mut e = Editor::new(Score::demo());
        assert!(!e.in_key);
        e.input(Press(Button::Fn1));
        go(&mut e, Row::UpDown);
        e.input(Press(Button::Right));
        assert!(e.in_key);
    }

    #[test]
    fn volumes_reach_the_synth_and_are_kept() {
        let dir = temp_dir("volumes");
        let synth = brick_audio::shared();
        let mut e = Editor::new(Score::demo()).with_synth(synth.clone()).with_library(dir.clone());
        e.score = Score::demo();
        e.input(Press(Button::Fn1));
        go(&mut e, Row::VoiceVolume(3));
        for _ in 0..5 {
            e.input(Press(Button::Right));
        }
        go(&mut e, Row::VoiceVolume(0));
        for _ in 0..30 {
            e.input(Press(Button::Left)); // stops at 0
        }
        go(&mut e, Row::MainVolume);
        e.input(Press(Button::Left));
        go(&mut e, Row::ClickVolume);
        e.input(Press(Button::Right));
        {
            let s = synth.lock().unwrap();
            assert_eq!((s.master, s.volumes, s.click_volume), (0.9, [0.0, 1.0, 1.0, 1.5], 0.8));
        }
        // let the sample click end
        synth.lock().unwrap().render(&mut vec![0.0; 48_000]);
        // Start plays and stops from this page, and the menu stays open
        e.input(Press(Button::Start));
        assert!(synth.lock().unwrap().is_playing() && e.settings.is_some());
        e.input(Press(Button::Start));
        assert!(!synth.lock().unwrap().is_playing());
        // solve options are kept too
        go(&mut e, Row::Tips);
        e.input(Press(Button::Right));
        assert!(!e.solve.tips);
        e.save();
        let synth = brick_audio::shared();
        let again = Editor::new(Score::empty()).with_synth(synth.clone()).with_library(dir.clone());
        assert_eq!((again.volumes, again.solve), (e.volumes, e.solve));
        assert_eq!(synth.lock().unwrap().volumes[3], 1.5);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn instrument_setting() {
        let dir = temp_dir("instrument");
        let synth = brick_audio::shared();
        let mut e = Editor::new(Score::empty()).with_synth(synth.clone()).with_library(dir.clone());
        assert_eq!(synth.lock().unwrap().instrument, Instrument::Guitar);
        e.input(Press(Button::Fn1));
        go(&mut e, Row::Instrument);
        assert_eq!(e.setting_value(Row::Instrument), "nylon guitar (file missing)");
        e.input(Press(Button::Right));
        assert_eq!(e.setting_value(Row::Instrument), "simple tone");
        assert_eq!(synth.lock().unwrap().instrument, Instrument::Tone);
        e.save();
        let e = Editor::new(Score::empty()).with_synth(synth).with_library(dir.clone());
        assert!(!e.guitar);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn octave_up_changes_sound_not_score() {
        let dir = temp_dir("octave");
        let mut e = Editor::new(Score::demo()).with_library(dir.clone());
        e.score = Score::demo();
        let written = e.score.voices.clone();
        let midi = e.current_midi().unwrap();
        assert_eq!(e.sounding(midi), midi, "off by default");
        e.input(Press(Button::Fn1));
        go(&mut e, Row::OctaveUp);
        e.input(Press(Button::Right));
        assert_eq!(e.sounding(midi), midi + 12);
        assert_eq!(e.sounding(120), 127);
        assert_eq!((e.current_midi(), &e.score.voices), (Some(midi), &written));
        // kept between runs
        e.save();
        let again = Editor::new(Score::empty()).with_library(dir.clone());
        assert!(again.octave_up);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn menu_pages_and_memory() {
        let mut e = Editor::new(Score::demo());
        e.input(Press(Button::Fn1));
        // every row can be reached and has a value and a hint
        for page in Page::ALL {
            for &row in page.rows() {
                go(&mut e, row);
                assert!(!e.setting_value(row).is_empty() && !row.hint().is_empty());
            }
        }
        go(&mut e, Row::Staves);
        e.input(Press(Button::Fn1)); // closes from any page
        assert!(e.settings.is_none());
        // opens on the first page, at the page used last
        e.input(Press(Button::Fn1));
        assert_eq!(e.settings.as_ref().unwrap().row(), Row::Page(Page::View));
        e.input(Press(Button::Right));
        assert_eq!(e.settings.as_ref().unwrap().row(), Row::Staves);
    }

    #[test]
    fn learn_mode_explains_buttons() {
        let said = |e: &mut Editor, b: Button| {
            e.input(Press(b));
            e.callout.clone().map(|c| c.1).unwrap_or_default()
        };
        let mut e = Editor::new(Score::empty());
        assert_eq!(said(&mut e, Button::A), "", "off by default");
        e.input(Press(Button::Fn1));
        go(&mut e, Row::Learn);
        assert!(said(&mut e, Button::A).contains("learn mode is on"));
        assert_eq!(said(&mut e, Button::Fn1), "closed the menu");
        assert!(said(&mut e, Button::Up).starts_with("a half step up: C\u{266F}5"));
        assert!(said(&mut e, Button::Right).starts_with("past the last note"));
        assert!(said(&mut e, Button::X).contains("no sharp or flat"));
        assert_eq!(said(&mut e, Button::R1), "went to the Alto");
        assert!(said(&mut e, Button::Up).contains("no note here yet"));
        // every button says something on every page
        e.input(Press(Button::Fn1));
        for page in Page::ALL {
            for &row in page.rows() {
                for b in [Button::X, Button::Left, Button::Right, Button::Up, Button::Down, Button::B] {
                    if e.tools.is_some() {
                        assert_eq!(said(&mut e, Button::B), "closed the tools");
                    }
                    if e.settings.is_none() {
                        e.input(Press(Button::Fn1));
                    }
                    if !matches!(row, Row::Learn | Row::Page(_) | Row::Chords | Row::Tools | Row::Title | Row::Controls) {
                        go(&mut e, row);
                    }
                    assert!(!said(&mut e, b).is_empty(), "{row:?} {b:?}");
                }
            }
        }
        while e.settings.is_some() || e.chord_panel.open || e.tools.is_some() {
            e.input(Press(Button::B));
        }
        // with Select held, and with notes selected
        for b in [Button::Left, Button::Right, Button::X, Button::R1, Button::L1, Button::Up, Button::Down, Button::B, Button::A, Button::Y] {
            assert!(said(&mut e, Button::Select).starts_with("hold it"));
            assert!(!said(&mut e, b).is_empty(), "Select + {b:?}");
            e.input(Input::Release(Button::Select));
            if e.tools.is_some() {
                e.input(Press(Button::B));
            }
            if e.selection.is_some() {
                assert!(!said(&mut e, Button::R2).is_empty());
                assert_eq!(said(&mut e, Button::Menu), "nothing selected now");
            }
        }
        // Menu explains first, then quits
        e.input(Press(Button::Left));
        assert!(said(&mut e, Button::Menu).contains("quits"));
        assert!(!e.should_quit());
        e.input(Press(Button::Menu));
        assert!(e.should_quit());
    }

    #[test]
    fn exit_in_the_menu_closes_the_app() {
        let mut e = Editor::new(Score::empty());
        e.input(Press(Button::Fn1));
        go(&mut e, Row::Exit);
        for b in [Button::Left, Button::Right] {
            e.input(Press(b));
        }
        assert!(!e.should_quit(), "only A closes it");
        e.input(Press(Button::A));
        assert!(e.should_quit());
    }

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
        go(&mut e, Row::Beats);
        e.input(Press(Button::Left)); // beats 4 -> 3, from bar 2 on
        assert_eq!(e.score.settings_at(1).beats_per_bar, 3);
        assert_eq!(e.score.settings_at(0).beats_per_bar, 4);
        // title: go to Title row, edit, delete to one letter, set it
        go(&mut e, Row::Title);
        e.input(Press(Button::A));
        for _ in 0..10 {
            e.input(Press(Button::B));
        }
        e.input(Press(Button::Up)); // ' ' -> 'A'
        e.input(Press(Button::Right)); // adds 'A'
        e.input(Press(Button::Up)); // 'B'
        e.input(Press(Button::A));
        assert_eq!(e.score.title, "AB");
        e.input(Press(Button::B)); // back to the first page
        assert_eq!(e.settings.as_ref().unwrap().page, Page::Home);
        e.input(Press(Button::B));
        assert!(e.settings.is_none());
    }

    #[test]
    fn theme_setting_cycles() {
        let mut e = Editor::new(Score::demo());
        e.input(Press(Button::Fn1));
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
        let mut e = Editor::new(Score::empty()).with_library(dir.clone());
        assert!(e.score.voices.iter().all(|v| v.notes.is_empty()), "starts empty");
        e.save();
        e.new_song();
        e.save();
        assert!(library::list(&dir).is_empty(), "untouched empty songs are not written");

        e.score.title = "Sketch".into();
        e.score.voices = Score::demo().voices;
        e.changed();
        e.new_song();
        assert_eq!(library::list(&dir).len(), 1, "New song saves the one that was open");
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

        // a new editor starts empty and leaves the saved songs alone
        e.save();
        let mut e2 = Editor::new(Score::empty()).with_library(dir.clone());
        assert!(e2.score.voices.iter().all(|v| v.notes.is_empty()));
        assert!(e2.score.title != "Sketch" && e2.score.title != first_new);
        e2.save();
        assert_eq!(library::list(&dir).len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn library_delete() {
        let dir = temp_dir("delete");
        std::fs::create_dir_all(library::songs_dir(&dir)).unwrap();
        for (i, title) in ["Old", "Middle", "New"].iter().enumerate() {
            let mut s = Score::demo();
            (s.title, s.updated) = (title.to_string(), 100 + i as u64);
            std::fs::write(library::songs_dir(&dir).join(format!("{title}.satb.json")), serde_json::to_string(&s).unwrap()).unwrap();
        }
        let titles = || library::list(&dir).into_iter().map(|s| s.title).collect::<Vec<_>>();
        let mut e = Editor::new(Score::empty()).with_library(dir.clone());
        e.open_browser();
        e.input(Press(Button::Down)); // Middle
        // every button but A keeps the song and only closes the question
        for b in [Button::B, Button::X, Button::Up, Button::Down, Button::Start, Button::Fn1, Button::Menu] {
            e.input(Press(Button::X));
            assert!(e.browser.as_ref().unwrap().confirm);
            e.input(Press(b));
            let br = e.browser.as_ref().unwrap();
            assert!(!br.confirm && br.sel == 1, "{b:?}");
        }
        assert_eq!(titles(), ["New", "Middle", "Old"]);

        // open Middle, then delete another song: Middle stays open
        e.input(Press(Button::A));
        assert_eq!(e.score.title, "Middle");
        e.open_browser();
        e.input(Press(Button::Down));
        e.input(Press(Button::X));
        e.input(Press(Button::A));
        assert_eq!(titles(), ["New", "Middle"]);
        assert_eq!((e.browser.as_ref().unwrap().sel, e.score.title.as_str()), (1, "Middle"));

        // delete the open song: a new empty one takes its place, and saving does not bring it back
        e.input(Press(Button::X));
        e.input(Press(Button::A));
        assert!(e.score.title != "Middle" && e.score.voices.iter().all(|v| v.notes.is_empty()));
        e.save();
        assert_eq!(titles(), ["New"]);

        // a file that is already gone: say so, keep the list
        std::fs::remove_file(library::songs_dir(&dir).join("New.satb.json")).unwrap();
        e.input(Press(Button::X));
        e.input(Press(Button::A));
        let br = e.browser.as_ref().unwrap();
        assert!(br.failed && br.songs.len() == 1);

        // nothing to delete in an empty library
        e.open_browser();
        e.input(Press(Button::X));
        assert!(!e.browser.as_ref().unwrap().confirm);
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
        assert!(e.score.voices.iter().all(|v| v.notes.is_empty()));
        assert_eq!(library::list(&dir)[0].title, "Old one");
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
