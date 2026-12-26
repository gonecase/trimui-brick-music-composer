//! The app: what is set, what the buttons do, and the panel with the settings.

use crate::beat::Beat;
use crate::drone::DroneSet;
use crate::engine::{SharedEngine, Status, BPM};
use crate::layers::Layers;
use crate::page::{add, count, step, After, Feature, Kind, Line, Now, Page};
use crate::phrase::{Phrase, WRITING};
use crate::practice::{Place, Practice};
use crate::program::{Cycle, Hit, Level, Program};
use crate::saved::{self, Setup};
use crate::sounds::Sound;
use crate::tala::Tala;
use crate::view;
use crate::words;
use brick_core::{theme_index, Button, Canvas, Input, Theme, THEMES};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const PREFS: &str = "prefs.json";

/// Markings of a mechanical metronome, with a few beyond its ends.
const MARKS: [u32; 53] = [
    20, 25, 30, 35, 40, 42, 44, 46, 48, 50, 52, 54, 56, 58, 60, 63, 66, 69, 72, 76, 80, 84, 88, 92, 96, 100, 104, 108, 112, 116, 120, 126,
    132, 138, 144, 152, 160, 168, 176, 184, 192, 200, 208, 216, 224, 232, 240, 250, 260, 270, 280, 290, 300,
];

pub fn version() -> String {
    match option_env!("METRONOME_BUILD") {
        Some(t) => format!("{}, built {t}", env!("CARGO_PKG_VERSION")),
        None => format!("{}, development", env!("CARGO_PKG_VERSION")),
    }
}

/// What is remembered: the sounds, and how the screen looks. Nothing of what was played.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub sound: Sound,
    /// Percent.
    pub volume: u32,
    pub drone: DroneSet,
    pub theme: String,
    /// Percent.
    pub text: u32,
}

impl Default for Prefs {
    fn default() -> Self {
        Self { sound: Sound::Click, volume: 100, drone: DroneSet::default(), theme: THEMES[0].name.into(), text: 100 }
    }
}

/// What plays.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Plain,
    Beat,
    Layers,
    Tala,
    Phrase,
}

/// A page of the panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuPage {
    Click,
    Beat,
    Layers,
    Tala,
    Phrase,
    Practice,
    Sound,
    Drone,
    More,
    /// These two open from `More`.
    Saved,
    Buttons,
}

/// The pages that L1 and R1 go through: what plays, then how.
pub const TABS: [MenuPage; 9] = [
    MenuPage::Click,
    MenuPage::Beat,
    MenuPage::Layers,
    MenuPage::Tala,
    MenuPage::Phrase,
    MenuPage::Practice,
    MenuPage::Sound,
    MenuPage::Drone,
    MenuPage::More,
];

impl MenuPage {
    pub fn name(self) -> &'static str {
        match self {
            MenuPage::Click => "Click",
            MenuPage::Beat => "Beats",
            MenuPage::Layers => "Layers",
            MenuPage::Tala => "Tala",
            MenuPage::Phrase => "Rhythm",
            MenuPage::Practice => "Practice",
            MenuPage::Sound => "Sound",
            MenuPage::Drone => "Drone",
            MenuPage::More => "More",
            MenuPage::Saved => "Saved setups",
            MenuPage::Buttons => "Buttons",
        }
    }

    /// The tab that is marked while this page is open.
    pub fn tab(self) -> usize {
        TABS.iter().position(|t| *t == self).unwrap_or(TABS.len() - 1)
    }

    /// What plays by this page; None for pages that work with everything.
    pub fn mode(self) -> Option<Mode> {
        match self {
            MenuPage::Click => Some(Mode::Plain),
            MenuPage::Beat => Some(Mode::Beat),
            MenuPage::Layers => Some(Mode::Layers),
            MenuPage::Tala => Some(Mode::Tala),
            MenuPage::Phrase => Some(Mode::Phrase),
            _ => None,
        }
    }

    fn hint(self) -> &'static str {
        match self {
            MenuPage::Beat => "A bar with accents, groups, clicks between beats and swing",
            MenuPage::Layers => "Several rhythms in one cycle, such as 3 against 2",
            MenuPage::Tala => "All 35 talas in 5 nadais, and the chapu talas",
            MenuPage::Phrase => "Write or generate a rhythm",
            _ => "",
        }
    }
}

/// The open panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Menu {
    pub page: MenuPage,
    pub row: usize,
}

pub struct App {
    engine: SharedEngine,
    pub prefs: Prefs,
    pub bpm: u32,
    pub mode: Mode,
    pub beat: Beat,
    pub layers: Layers,
    pub tala: Tala,
    pub phrase: Phrase,
    pub practice: Practice,
    pub menu: Option<Menu>,
    /// Where the panel was open the last time.
    tab: Option<Menu>,
    pub message: String,
    pub saved: Vec<Setup>,
    /// X was pressed once on this saved setup; again deletes it.
    delete: Option<usize>,
    dir: Option<PathBuf>,
    /// What each segment that plays is.
    places: Vec<Place>,
    /// Tempo that was set by hand; "speed up" goes back to it at the end.
    base: u32,
    /// Tempo and round from which "speed up" counts, and `Status::swaps` then.
    from: (u32, u32, u32),
    /// Second of playing from which the timer counts.
    timer: f32,
    /// What was set up in the last session.
    pub last: Option<Setup>,
    /// What is in the file for the next session.
    kept: Option<Setup>,
    taps: Vec<Instant>,
    last_frame: Instant,
    was_playing: bool,
    quit: bool,
    pub desktop_keys: bool,
}

impl App {
    pub fn new(engine: SharedEngine) -> Self {
        let mut app = Self {
            engine,
            prefs: Prefs::default(),
            bpm: 60,
            mode: Mode::Plain,
            beat: Beat::default(),
            layers: Layers::default(),
            tala: Tala::default(),
            phrase: Phrase::default(),
            practice: Practice::default(),
            menu: None,
            tab: None,
            message: String::new(),
            saved: Vec::new(),
            delete: None,
            dir: None,
            places: Vec::new(),
            base: 60,
            from: (60, 0, 0),
            timer: 0.0,
            last: None,
            kept: None,
            taps: Vec::new(),
            last_frame: Instant::now(),
            was_playing: false,
            quit: false,
            desktop_keys: false,
        };
        app.apply();
        app
    }

    /// Read what was remembered in `dir`, and keep it there.
    pub fn with_data(mut self, dir: PathBuf) -> Self {
        if let Ok(s) = std::fs::read_to_string(dir.join(PREFS)) {
            match serde_json::from_str(&s) {
                Ok(p) => self.prefs = p,
                Err(e) => log::error!("prefs: {e}"),
            }
        }
        let (saved, whole) = saved::load(&dir);
        self.saved = saved;
        if !whole {
            self.message = "Some saved setups are damaged; a copy of the file is kept".into();
        }
        self.last = saved::load_last(&dir);
        self.dir = Some(dir);
        self.apply();
        self
    }

    pub fn with_desktop_keys(mut self, on: bool) -> Self {
        self.desktop_keys = on;
        self
    }

    pub fn save(&mut self) {
        self.keep_last();
        let Some(dir) = &self.dir else { return };
        let write = || saved::write(dir, PREFS, &serde_json::to_string_pretty(&self.prefs)?);
        if let Err(e) = write() {
            log::error!("prefs: {e}");
        }
    }

    /// Keep what is set up, so that a written rhythm is not lost.
    fn keep_last(&mut self) {
        let Some(dir) = &self.dir else { return };
        let now = self.setup("Last session".into());
        if self.mode != Mode::Plain && self.kept.as_ref() != Some(&now) {
            match saved::store_last(dir, &now) {
                Ok(()) => self.kept = Some(now),
                Err(e) => log::error!("last session: {e}"),
            }
        }
    }

    fn setup(&self, name: String) -> Setup {
        Setup {
            name,
            mode: self.mode,
            bpm: self.base,
            beat: self.beat.clone(),
            layers: self.layers.clone(),
            tala: self.tala.clone(),
            phrase: self.phrase.clone(),
            practice: self.practice.clone(),
        }
    }

    pub fn theme(&self) -> &'static Theme {
        &THEMES[theme_index(&self.prefs.theme)]
    }

    fn with_engine<T>(&self, f: impl FnOnce(&mut crate::engine::Engine) -> T) -> T {
        f(&mut self.engine.lock().unwrap_or_else(|e| e.into_inner()))
    }

    pub fn status(&self) -> Status {
        self.with_engine(|e| e.status())
    }

    pub fn drone_on(&self) -> bool {
        self.with_engine(|e| e.drone.live)
    }

    /// The present moment for the feature on the screen.
    pub fn now(&self, s: &Status) -> Now {
        self.practice.now(s, &self.places)
    }

    /// What plays instead of the plain click.
    pub fn feature(&self) -> Option<&dyn Feature> {
        self.feature_of(self.mode)
    }

    fn feature_of(&self, m: Mode) -> Option<&dyn Feature> {
        match m {
            Mode::Plain => None,
            Mode::Beat => Some(&self.beat),
            Mode::Layers => Some(&self.layers),
            Mode::Tala => Some(&self.tala),
            Mode::Phrase => Some(&self.phrase),
        }
    }

    fn feature_mut(&mut self) -> Option<&mut dyn Feature> {
        match self.mode {
            Mode::Plain => None,
            Mode::Beat => Some(&mut self.beat),
            Mode::Layers => Some(&mut self.layers),
            Mode::Tala => Some(&mut self.tala),
            Mode::Phrase => Some(&mut self.phrase),
        }
    }

    fn plain(&self) -> Program {
        // a voice needs numbers to say, and practice needs bars
        let n = if self.prefs.sound == Sound::Count || self.practice.is_on() { 4 } else { 1 };
        let hit = |i| Hit { word: words::said(self.prefs.sound, i, 0, 1), ..Hit::new(i as f64, self.prefs.sound, Level::Normal) };
        Program::repeat(&Cycle::new(n as f64, (0..n).map(hit).collect()))
    }

    /// Give the engine everything that is set.
    fn apply(&mut self) {
        let p = self.feature().map_or_else(|| self.plain(), |f| f.program(self.prefs.sound));
        let (p, places) = self.practice.plan(&p, self.prefs.sound);
        self.places = places;
        let (bpm, volume, drone) = (self.bpm as f64, self.prefs.volume as f32 / 100.0, self.prefs.drone);
        self.with_engine(|e| {
            (e.bpm, e.volume, e.drone.set) = (bpm, volume, drone);
            e.set(p);
        });
    }

    pub fn set_bpm(&mut self, bpm: u32) {
        self.bpm = bpm.clamp(*BPM.start() as u32, *BPM.end() as u32);
        self.base = self.bpm;
        self.climb_from_here();
        let bpm = self.bpm as f64;
        self.with_engine(|e| e.bpm = bpm);
    }

    /// "Speed up" counts its rounds from now on.
    fn climb_from_here(&mut self) {
        let s = self.status();
        self.from = (self.bpm, self.now(&s).round, s.swaps);
    }

    pub fn start(&mut self) {
        self.keep_last();
        self.apply();
        self.from = (self.bpm, 0, 0);
        self.timer = 0.0;
        let drone = self.prefs.drone.on;
        self.with_engine(|e| {
            e.drone.live |= drone;
            e.start();
        });
        self.was_playing = true;
    }

    pub fn stop(&mut self) {
        self.with_engine(|e| e.stop());
        self.was_playing = false;
        // next time it climbs from the same tempo
        self.set_bpm(self.base);
    }

    fn drone(&mut self) {
        let on = !self.drone_on();
        self.prefs.drone.on = on;
        self.with_engine(|e| e.drone.live = on);
        self.message = if on { "Drone on" } else { "Drone off" }.into();
        self.save();
    }

    fn tap(&mut self, now: Instant) {
        if self.taps.last().is_some_and(|t| now - *t > Duration::from_millis(3000)) {
            self.taps.clear();
        }
        self.taps.push(now);
        let n = self.taps.len();
        if n > 6 {
            self.taps.remove(0);
        }
        let n = self.taps.len();
        if n < 2 {
            self.message = "Tap A again in time".into();
            return;
        }
        let beat = (now - self.taps[0]).as_secs_f64() / (n - 1) as f64;
        self.set_bpm((60.0 / beat.max(0.05)).round() as u32);
    }

    fn preview(&mut self) {
        let main = self.prefs.sound;
        let hit = self.feature_mut().and_then(|f| f.preview(main));
        if let Some(h) = hit {
            self.with_engine(|e| {
                if !e.status().playing {
                    e.preview(h);
                }
            });
        }
    }

    /// Hear the sound that was just chosen, unless it plays anyway.
    fn sample(&mut self) {
        let sound = self.prefs.sound;
        let word = words::said(sound, 0, 0, 1);
        self.with_engine(|e| {
            if !e.status().playing {
                e.preview(Hit { word, ..Hit::new(0.0, sound, Level::Normal) });
            }
        });
    }

    /// Save and close the app.
    fn exit(&mut self) {
        self.save();
        self.quit = true;
    }

    fn main_button(&mut self, b: Button, input: Input) {
        let playing = self.status().playing;
        match b {
            Button::Menu | Button::Fn1 if self.feature_mut().is_some_and(|f| f.back(b)) => return,
            Button::Menu => return self.exit(),
            Button::Fn1 => {
                return self.open_panel();
            }
            Button::Fn2 => return self.drone(),
            Button::Start => return if playing { self.stop() } else { self.start() },
            _ => {}
        }
        if self.feature_mut().is_some_and(|f| f.input(input, playing)) {
            self.apply();
            return self.preview();
        }
        match b {
            Button::Up => self.set_bpm(self.bpm + 1),
            Button::Down => self.set_bpm(self.bpm - 1),
            Button::R2 => self.set_bpm(self.bpm + 5),
            Button::L2 => self.set_bpm(self.bpm.saturating_sub(5)),
            Button::Right => self.set_bpm(MARKS.into_iter().find(|m| *m > self.bpm).unwrap_or(300)),
            Button::Left => self.set_bpm(MARKS.into_iter().rev().find(|m| *m < self.bpm).unwrap_or(20)),
            Button::A => self.tap(Instant::now()),
            Button::L1 | Button::R1 => {
                self.prefs.volume = add(self.prefs.volume, if b == Button::R1 { 10 } else { -10 }, 0..=150);
                self.message = format!("Click volume {}%", self.prefs.volume);
                self.apply();
                self.save();
            }
            Button::X => {
                let i = Sound::ALL.iter().position(|s| *s == self.prefs.sound).unwrap_or(0);
                self.set_sound(Sound::ALL[(i + 1) % Sound::ALL.len()]);
                self.message = format!("Sound: {}", self.prefs.sound.name());
            }
            _ => {}
        }
    }

    fn open_panel(&mut self) {
        let page = TABS.into_iter().find(|t| t.mode() == Some(self.mode)).unwrap_or(MenuPage::Click);
        self.menu = Some(self.tab.unwrap_or(Menu { page, row: 0 }));
        self.message = "L1/R1 next page  \u{00B7}  L2/R2 tempo  \u{00B7}  Start plays  \u{00B7}  B closes".into();
    }

    fn close_panel(&mut self) {
        self.tab = self.menu.take();
    }

    /// Seconds until the timer stops it.
    pub fn time_left(&self, s: &Status) -> Option<u32> {
        let all = self.practice.minutes as f32 * 60.0;
        (s.playing && all > 0.0).then(|| (all - (s.seconds - self.timer)).max(0.0).ceil() as u32)
    }

    /// Rounds until "speed up" adds the next step.
    pub fn climbs_in(&self, now: &Now) -> Option<u32> {
        let p = &self.practice;
        let every = p.every.max(1);
        let on = now.playing && !now.lead && p.climb > 0 && self.bpm < p.top;
        on.then(|| every - now.round.saturating_sub(self.from.1) % every)
    }

    /// Beats in a bar, if a rhythm with bars is set.
    fn bar(&self) -> Option<u32> {
        (self.mode == Mode::Phrase).then_some(self.phrase.beats)
    }

    fn set_sound(&mut self, s: Sound) {
        self.prefs.sound = s;
        self.apply();
        self.sample();
        self.save();
    }

    // ---- panel --------------------------------------------------------------

    /// This page sets something else than what plays now.
    fn is_other(&self, page: MenuPage) -> bool {
        page != MenuPage::Click && page.mode().is_some_and(|m| m != self.mode)
    }

    /// The feature's own line that is chosen, if the panel shows what plays.
    pub fn chosen_row(&self) -> Option<usize> {
        self.menu.filter(|m| m.page != MenuPage::Click && m.page.mode() == Some(self.mode)).map(|m| m.row)
    }

    pub fn lines(&self, page: MenuPage) -> Vec<Line> {
        let own = |lines: Vec<Line>| {
            let first = self.is_other(page).then(|| Line::press("Play this", "", page.hint()));
            first.into_iter().chain(lines).collect()
        };
        match page {
            MenuPage::Click => {
                let now = if self.mode == Mode::Plain { "on" } else { "off, A goes back to it" };
                vec![
                    Line::press("Plain click", now, "A simple metronome, without the practice settings"),
                    Line::change("Tempo", self.bpm.to_string(), "Beats per minute; L2 and R2 change it on every page"),
                ]
            }
            MenuPage::Beat => own(self.beat.lines()),
            MenuPage::Layers => own(self.layers.lines()),
            MenuPage::Tala => own(self.tala.lines()),
            MenuPage::Phrase => own(self.phrase.lines()),
            MenuPage::Practice => self.practice.lines_for(self.bar()),
            MenuPage::Drone => {
                let mut v = self.prefs.drone.lines();
                v[0].value = self.drone_state().into();
                v
            }
            MenuPage::Sound => {
                let mut v = vec![
                    Line::change("Sound", self.prefs.sound.name(), "Clicks and drums, or a voice that counts what is played"),
                    Line::change("Volume", format!("{}%", self.prefs.volume), "Of the clicks; the drone has its own"),
                ];
                if self.prefs.sound.speaks() && !self.with_engine(|e| e.bank.has_voice(self.prefs.sound)) {
                    v.push(Line::info("Voice", "not recorded yet", "Claves play until there is a recording"));
                }
                v
            }
            MenuPage::Saved => {
                let mut v = vec![Line::press("Save this setup", "", "Keeps the tempo, the rhythm and the practice settings")];
                v.extend(self.last.iter().map(|s| Line::press("Last session", self.title_of(s), "What was set up when you quit the last time")));
                v.extend(self.saved.iter().map(|s| Line::press(&s.name, "", "A opens it, X deletes it")));
                v
            }
            MenuPage::More => vec![
                Line::press("Saved setups", self.saved.len().to_string(), "Keep this setup, or open one you kept"),
                Line::change("Colours", self.prefs.theme.clone(), "Colour theme"),
                Line::change("Text size", format!("{}%", self.prefs.text), "Size of the panel and the bars"),
                Line::press("Buttons", "", "What each button does"),
                Line::info("Version", version(), "Which build this is"),
                Line::press("Exit", "", "Saves and closes the app, like Menu with the panel closed"),
            ],
            MenuPage::Buttons => {
                let main = BUTTONS.iter().map(|(b, s)| Line::info(b, *s, "On the main screen, while the panel is closed"));
                let writing = WRITING.iter().map(|(b, s)| Line::info(b, *s, "Writing a rhythm, on the main screen while it is stopped"));
                main.chain(writing).collect()
            }
        }
    }

    fn change(&mut self, page: MenuPage, row: usize, d: i32) {
        match page {
            MenuPage::Beat => self.beat.change(row, d),
            MenuPage::Layers => self.layers.change(row, d),
            MenuPage::Tala => self.tala.change(row, d),
            MenuPage::Phrase => self.phrase.change(row, d),
            MenuPage::Practice => {
                let climb = |p: &Practice| (p.climb, p.every, p.top);
                let before = self.practice.clone();
                self.practice.change_for(row, d, self.bar());
                if climb(&self.practice) != climb(&before) {
                    self.climb_from_here();
                }
                if self.practice.minutes != before.minutes {
                    self.timer = self.status().seconds;
                }
            }
            MenuPage::Click => return self.set_bpm(add(self.bpm, d, 20..=300)),
            MenuPage::Drone if row == 0 => return self.drone(),
            MenuPage::Drone => self.prefs.drone.change(row, d),
            MenuPage::Sound if row == 0 => return self.set_sound(step(&Sound::ALL, self.prefs.sound, d)),
            MenuPage::Sound if row == 1 => self.prefs.volume = add(self.prefs.volume, d * 10, 0..=150),
            MenuPage::More if row == 1 => {
                let n = THEMES.len() as i32;
                self.prefs.theme = THEMES[(theme_index(&self.prefs.theme) as i32 + d).rem_euclid(n) as usize].name.into();
            }
            MenuPage::More if row == 2 => self.prefs.text = add(self.prefs.text, d * 10, 80..=160),
            _ => return,
        }
        self.apply();
        if page.mode().is_some() {
            self.preview();
        } else {
            self.save();
        }
    }

    /// Play what this page sets. True if something else played before.
    fn play_page(&mut self, page: MenuPage) -> bool {
        let other = self.is_other(page);
        if let (true, Some(mode)) = (other, page.mode()) {
            self.mode = mode;
            self.apply();
        }
        other
    }

    /// Practice settings and the feature start fresh with the plain click.
    fn go_plain(&mut self) {
        self.mode = Mode::Plain;
        self.practice = Practice::default();
        self.apply();
    }

    fn keep(&mut self) {
        let now = self.setup(String::new());
        let title = self.title_of(&now);
        let mut name = title.clone();
        let mut n = 2;
        while self.saved.iter().any(|s| s.name == name) {
            name = format!("{title} ({n})");
            n += 1;
        }
        self.saved.push(Setup { name: name.clone(), ..now });
        self.message = if self.store() { format!("Saved as {name}") } else { "Could not write to the card".into() };
    }

    /// The drone comes on with Start if it was on the last time.
    fn drone_state(&self) -> &'static str {
        match (self.drone_on(), self.prefs.drone.on) {
            (false, true) => "on with Start",
            (on, _) => on_off(on),
        }
    }

    fn title_of(&self, s: &Setup) -> String {
        let title = match s.mode {
            Mode::Plain => "Plain click".into(),
            Mode::Beat => s.beat.title(),
            Mode::Layers => s.layers.title(),
            Mode::Tala => s.tala.title(),
            Mode::Phrase => s.phrase.title(),
        };
        format!("{title}, {}", s.bpm)
    }

    /// Lines of the page before the first saved setup.
    fn before_saved(&self) -> usize {
        1 + self.last.is_some() as usize
    }

    fn store(&self) -> bool {
        let Some(dir) = &self.dir else { return true };
        saved::store(dir, &self.saved).inspect_err(|e| log::error!("saved: {e}")).is_ok()
    }

    pub fn open(&mut self, s: Setup) {
        (self.mode, self.bpm) = (s.mode, s.bpm.clamp(20, 300));
        (self.beat, self.layers, self.tala, self.phrase, self.practice) = (s.beat.fixed(), s.layers, s.tala, s.phrase, s.practice.fixed());
        self.apply();
        self.set_bpm(self.bpm);
        self.timer = self.status().seconds;
    }

    /// A on a line that opens or does something; returns where the panel is after it.
    fn press(&mut self, m: Menu) -> Option<Menu> {
        match (m.page, m.row) {
            (MenuPage::Click, _) => self.go_plain(),
            (MenuPage::More, 0) => return Some(Menu { page: MenuPage::Saved, row: 0 }),
            (MenuPage::More, 5) => self.exit(),
            (MenuPage::More, _) => return Some(Menu { page: MenuPage::Buttons, row: 0 }),
            (MenuPage::Saved, 0) => self.keep(),
            (MenuPage::Saved, row) => {
                let s = if row < self.before_saved() { self.last.clone() } else { self.saved.get(row - self.before_saved()).cloned() };
                if let Some(s) = s {
                    self.open(s);
                }
                // next time it opens on the page of what plays
                self.tab = None;
                return None;
            }
            _ => {
                let after = self.feature_mut().map_or(After::Stay, |f| f.press(m.row));
                self.apply();
                self.preview();
                if after == After::Close {
                    self.tab = Some(m);
                    return None;
                }
            }
        }
        Some(m)
    }

    fn menu_button(&mut self, b: Button) {
        let Some(mut m) = self.menu else { return };
        let lines = self.lines(m.page);
        m.row = m.row.min(lines.len() - 1);
        let kind = lines[m.row].kind;
        let delete = self.delete.take();
        let turn = match (b, kind) {
            (Button::Right, Kind::Change | Kind::Pick) | (Button::A, Kind::Change) => 1,
            (Button::Left, Kind::Change | Kind::Pick) => -1,
            _ => 0,
        };
        let press = b == Button::A && matches!(kind, Kind::Press | Kind::Pick);
        if (turn != 0 || press) && self.play_page(m.page) {
            // the line "Play this" is gone now
            if m.row == 0 {
                self.menu = Some(m);
                return;
            }
            m.row -= 1;
        }
        match b {
            _ if turn != 0 => self.change(m.page, m.row, turn),
            _ if press => {
                self.menu = self.press(m);
                return;
            }
            Button::Up => m.row = (m.row + lines.len() - 1) % lines.len(),
            Button::Down => m.row = (m.row + 1) % lines.len(),
            Button::L1 | Button::R1 => {
                let on = if b == Button::R1 { 1 } else { TABS.len() - 1 };
                m = Menu { page: TABS[(m.page.tab() + on) % TABS.len()], row: 0 };
            }
            Button::L2 => self.set_bpm(self.bpm.saturating_sub(5)),
            Button::R2 => self.set_bpm(self.bpm + 5),
            Button::X if m.page == MenuPage::Saved && m.row >= self.before_saved() => {
                if delete == Some(m.row) {
                    let gone = self.saved.remove(m.row - self.before_saved());
                    m.row -= 1;
                    self.message = if self.store() { format!("Deleted {}", gone.name) } else { "Could not write to the card".into() };
                } else {
                    self.delete = Some(m.row);
                    self.message = "Press X again to delete it".into();
                }
            }
            Button::B if matches!(m.page, MenuPage::Saved | MenuPage::Buttons) => {
                m = Menu { page: MenuPage::More, row: if m.page == MenuPage::Saved { 0 } else { 3 } };
            }
            Button::B | Button::Fn1 | Button::Menu => {
                self.menu = Some(m);
                return self.close_panel();
            }
            Button::Fn2 => self.drone(),
            Button::Start => {
                if self.status().playing {
                    self.stop()
                } else {
                    self.start()
                }
            }
            _ => {}
        }
        // a change can take lines away
        m.row = m.row.min(self.lines(m.page).len() - 1);
        self.menu = Some(m);
    }
}

fn on_off(on: bool) -> &'static str {
    crate::page::on_off(on)
}

/// Shown in the panel.
pub const BUTTONS: [(&str, &str); 10] = [
    ("Start", "start and stop"),
    ("Up, Down", "tempo, one at a time"),
    ("L2, R2", "tempo, five at a time"),
    ("Left, Right", "tempo, next marking"),
    ("A", "tap the tempo"),
    ("L1, R1", "click volume"),
    ("X", "next sound"),
    ("FN2 or Menu + Y", "drone"),
    ("FN1 or Menu + X", "this menu"),
    ("Menu", "quit"),
];

impl brick_core::App for App {
    fn input(&mut self, input: Input) {
        let b = match input {
            Input::Press(b) | Input::Repeat(b) => b,
            Input::Release(_) => {
                let busy = self.menu.is_some() || self.status().playing;
                if self.feature_mut().is_some_and(|f| f.input(input, busy)) {
                    self.apply();
                    self.preview();
                }
                return;
            }
        };
        self.message.clear();
        if self.menu.is_some() {
            self.menu_button(b);
        } else {
            self.main_button(b, input);
        }
    }

    fn update(&mut self) -> bool {
        let s = self.status();
        if self.was_playing && !s.playing {
            self.stop();
            return true;
        }
        if s.playing && self.practice.climb > 0 {
            if s.swaps != self.from.2 {
                self.from = (self.bpm, 0, s.swaps);
            }
            let round = self.now(&s).round;
            let bpm = self.practice.tempo(self.from.0, round.saturating_sub(self.from.1));
            if !s.waiting && bpm != self.bpm {
                self.bpm = bpm;
                self.with_engine(|e| e.bpm = bpm as f64);
            }
        }
        if s.playing && self.practice.minutes > 0 && s.seconds - self.timer >= self.practice.minutes as f32 * 60.0 {
            self.stop();
            self.with_engine(|e| e.drone.live = false);
            self.message = format!("{} done", count(self.practice.minutes, "minute"));
            return true;
        }
        // 30 pictures a second are enough, and leave the processor time for the sound
        if !s.playing || self.last_frame.elapsed() < Duration::from_millis(30) {
            return false;
        }
        self.last_frame = Instant::now();
        true
    }

    fn draw(&mut self, c: &mut Canvas) {
        view::draw(self, c);
    }

    fn should_quit(&self) -> bool {
        self.quit
    }
}
