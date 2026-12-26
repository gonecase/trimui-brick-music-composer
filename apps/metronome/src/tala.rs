//! Carnatic talas: the 7 suladi talas in 5 jatis, and the chapu talas, in 5 nadais.
//!
//! One beat of the tempo is one count of the hand. With kalai 2 or 4 the hand makes each sign that
//! many times, so the tempo of the hand stays and the cycle gets longer. In a chapu tala one beat is
//! one of its short units; it has no kalai and no nadai here.

mod draw;

use crate::page::{on_off, step, Feature, Line, Now, Page};
use crate::program::{Cycle, Hit, Level, Program};
use crate::sounds::Sound;
use crate::view::Look;
use crate::words;
use brick_core::Canvas;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Family {
    Dhruva,
    Matya,
    Rupaka,
    Jhampa,
    Triputa,
    Ata,
    Eka,
    Chapu,
}

impl Family {
    pub const ALL: [Family; 8] = [
        Family::Dhruva,
        Family::Matya,
        Family::Rupaka,
        Family::Jhampa,
        Family::Triputa,
        Family::Ata,
        Family::Eka,
        Family::Chapu,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Family::Dhruva => "Dhruva",
            Family::Matya => "Matya",
            Family::Rupaka => "Rupaka",
            Family::Jhampa => "Jhampa",
            Family::Triputa => "Triputa",
            Family::Ata => "Ata",
            Family::Eka => "Eka",
            Family::Chapu => "Chapu",
        }
    }

    /// I laghu, O drutam, U anudrutam.
    pub fn angas(self) -> &'static str {
        match self {
            Family::Dhruva => "IOII",
            Family::Matya => "IOI",
            Family::Rupaka => "OI",
            Family::Jhampa => "IUO",
            Family::Triputa => "IOO",
            Family::Ata => "IIOO",
            Family::Eka => "I",
            Family::Chapu => "",
        }
    }

    /// The jati that is meant when none is named; for triputa the one of Adi.
    fn usual(self) -> u32 {
        match self {
            Family::Jhampa | Family::Chapu => 7,
            Family::Ata => 5,
            _ => 4,
        }
    }

    fn jatis(self) -> &'static [u32] {
        if self == Family::Chapu { &[3, 5, 7, 9] } else { &FIVE }
    }
}

/// Jatis and nadais.
pub const FIVE: [u32; 5] = [3, 4, 5, 7, 9];
const KALAIS: [u32; 3] = [1, 2, 4];

fn five_name(n: u32) -> &'static str {
    match n {
        3 => "tisra",
        4 => "chaturasra",
        5 => "khanda",
        7 => "misra",
        _ => "sankirna",
    }
}

/// What the hand does on an akshara.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Clap,
    Wave,
    /// 0 is the little finger, 4 the thumb.
    Finger(usize),
    /// A unit of a chapu tala without a sign.
    Rest,
}

impl Act {
    pub fn name(self) -> &'static str {
        match self {
            Act::Clap => "clap",
            Act::Wave => "wave",
            Act::Finger(f) => ["little finger", "ring finger", "middle finger", "index finger", "thumb"][f % 5],
            Act::Rest => "no sign",
        }
    }

    fn sound(self) -> (Level, f32) {
        match self {
            Act::Clap => (Level::Accent, 0.75),
            Act::Wave => (Level::Normal, 1.0),
            Act::Finger(_) => (Level::Normal, 0.65),
            Act::Rest => (Level::Soft, 0.6),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Anga {
    pub name: &'static str,
    pub acts: Vec<Act>,
}

/// The eduppu is kept in parts of a beat that all nadais, halves and quarters divide.
pub const PARTS: i32 = 1260;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tala {
    pub family: Family,
    pub jati: u32,
    pub nadai: u32,
    pub kalai: u32,
    /// The clicks between the beats sound.
    pub inner: bool,
    /// Where the song starts, after (or below 0: before) sam, in 1/1260 of a beat.
    pub eduppu: i32,
    /// It has a sound of its own.
    pub mark: bool,
}

impl Default for Tala {
    fn default() -> Self {
        Self { family: Family::Triputa, jati: 4, nadai: 4, kalai: 1, inner: true, eduppu: 0, mark: true }
    }
}

/// Lines of the page; some are there only when they mean something.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Row {
    Family,
    Jati,
    Nadai,
    Kalai,
    Inner,
    Eduppu,
    Mark,
    Length,
}

fn fraction(parts: i32) -> String {
    let (whole, rest) = (parts.abs() / PARTS, parts.abs() % PARTS);
    let gcd = |mut a: i32, mut b: i32| {
        while b != 0 {
            (a, b) = (b, a % b);
        }
        a
    };
    let g = gcd(rest, PARTS);
    match (whole, rest) {
        (_, 0) => whole.to_string(),
        (0, _) => format!("{}/{}", rest / g, PARTS / g),
        _ => format!("{whole} {}/{}", rest / g, PARTS / g),
    }
}

impl Tala {
    /// A copy with only values that exist, whatever a file said.
    fn fixed(&self) -> Self {
        let near = |list: &[u32], n: u32| list.iter().copied().min_by_key(|x| x.abs_diff(n)).unwrap_or(n);
        let mut t = self.clone();
        t.jati = near(t.family.jatis(), t.jati);
        t.nadai = near(&FIVE, t.nadai);
        t.kalai = near(&KALAIS, t.kalai);
        t.eduppu = t.starts().into_iter().min_by_key(|x| x.abs_diff(self.eduppu)).unwrap_or(0);
        t
    }

    fn chapu(&self) -> bool {
        self.family == Family::Chapu
    }

    /// Clicks in a beat, and beats on each akshara.
    fn split(&self) -> (usize, usize) {
        if self.chapu() { (1, 1) } else { (self.nadai as usize, self.kalai as usize) }
    }

    /// Places where a song can start: up to two beats from sam, on parts of the nadai and on halves.
    /// Chapu talas: up to three units, and halves.
    fn starts(&self) -> Vec<i32> {
        let mut v: Vec<i32> = if self.chapu() {
            // a whole cycle away would be sam again
            (0..=6).map(|i| i * PARTS / 2).filter(|x| *x < self.jati as i32 * PARTS).collect()
        } else {
            let n = self.nadai as i32;
            (0..=n).map(|i| i * PARTS / n).chain([PARTS / 2, PARTS * 3 / 2, PARTS * 2]).collect()
        };
        v.extend(v.clone().iter().map(|x| -x));
        v.sort();
        v.dedup();
        v
    }

    pub fn angas(&self) -> Vec<Anga> {
        let t = self.fixed();
        if t.chapu() {
            // claps as they are most often taught: at the start of each group, and inside the last one
            let (groups, claps): ([usize; 2], &[usize]) = match t.jati {
                3 => ([1, 2], &[0, 1]),
                5 => ([2, 3], &[0, 2, 3]),
                7 => ([3, 4], &[0, 3, 5]),
                _ => ([4, 5], &[0, 4, 6]),
            };
            let act = |i| if claps.contains(&i) { Act::Clap } else { Act::Rest };
            let group = |a: usize, n: usize| Anga { name: "group", acts: (a..a + n).map(act).collect() };
            return vec![group(0, groups[0]), group(groups[0], groups[1])];
        }
        let anga = |c| match c {
            'O' => Anga { name: "drutam", acts: vec![Act::Clap, Act::Wave] },
            'U' => Anga { name: "anudrutam", acts: vec![Act::Clap] },
            // after the thumb it goes on with the little finger
            _ => {
                let fingers = (0..t.jati as usize - 1).map(|f| Act::Finger(f % 5));
                Anga { name: "laghu", acts: std::iter::once(Act::Clap).chain(fingers).collect() }
            }
        };
        t.family.angas().chars().map(anga).collect()
    }

    pub fn aksharas(&self) -> usize {
        self.angas().iter().map(|a| a.acts.len()).sum()
    }

    /// Beats from the start of the cycle to where the song starts.
    pub fn song(&self) -> f64 {
        let t = self.fixed();
        let beats = (t.aksharas() * t.split().1) as i32;
        t.eduppu.rem_euclid(beats * PARTS) as f64 / PARTS as f64
    }

    /// Numbers of the aksharas, as shown and said: through the cycle, or in each anga if it is long.
    fn numbers(angas: &[Anga]) -> Vec<usize> {
        let all: usize = angas.iter().map(|a| a.acts.len()).sum();
        if all <= 16 { (0..all).collect() } else { angas.iter().flat_map(|a| 0..a.acts.len()).collect() }
    }

    fn eduppu_name(&self) -> String {
        match self.eduppu {
            0 => "on sam".into(),
            e => format!("{} {} sam", fraction(e), if e < 0 { "before" } else { "after" }),
        }
    }

    fn sum(&self) -> String {
        self.angas().iter().map(|a| a.acts.len().to_string()).collect::<Vec<_>>().join(" + ")
    }

    fn rows(&self) -> Vec<Row> {
        let mut v = vec![Row::Family, Row::Jati];
        if !self.chapu() {
            v.extend([Row::Nadai, Row::Kalai]);
        }
        v.extend([Row::Inner, Row::Eduppu]);
        if self.eduppu != 0 {
            v.push(Row::Mark);
        }
        v.push(Row::Length);
        v
    }

    fn line(&self, r: Row) -> Line {
        let five = |n| format!("{}, {n}", five_name(n));
        match r {
            Row::Family => {
                let signs = self.family.angas().chars().map(String::from).collect::<Vec<_>>().join(" ");
                let value = if self.chapu() { "Chapu".into() } else { format!("{}: {signs}", self.family.name()) };
                Line::change("Tala", value, "I laghu, O drutam (clap, wave), U anudrutam (clap)")
            }
            Row::Jati if self.chapu() => {
                let value = format!("{}, {}", five_name(self.jati), self.sum());
                Line::change("Kind", value, "How many short units, and their groups")
            }
            Row::Jati => {
                let adi = self.family == Family::Triputa && self.jati == 4;
                let hint = if adi { "This one is Adi tala" } else { "Aksharas in a laghu: a clap, then fingers from the little one" };
                Line::change("Jati", five(self.jati), hint)
            }
            Row::Nadai => Line::change("Nadai", five(self.nadai), "Parts of each beat, also called gati"),
            Row::Kalai => Line::change("Kalai", self.kalai.to_string(), "Beats on each akshara; the hand repeats its sign"),
            Row::Inner => Line::change(
                "Inner clicks",
                if self.inner { "soft" } else { "none" },
                if self.chapu() { "The units without a clap" } else { "The parts of the nadai between the beats" },
            ),
            Row::Eduppu => {
                let hint = match self.eduppu {
                    0 => "Where the song starts, counted in beats",
                    1.. => "The song starts after sam: anagata",
                    _ => "The song starts before sam: atita",
                };
                Line::change("Eduppu", self.eduppu_name(), hint)
            }
            Row::Mark => Line::change("Eduppu sound", on_off(self.mark), "Another sound where the song starts"),
            Row::Length => Line::info("Length", format!("{} = {}", self.sum(), self.aksharas()), "Aksharas in one cycle"),
        }
    }
}

impl Page for Tala {
    fn lines(&self) -> Vec<Line> {
        let t = self.fixed();
        t.rows().into_iter().map(|r| t.line(r)).collect()
    }

    fn change(&mut self, row: usize, d: i32) {
        *self = self.fixed();
        match self.rows().get(row) {
            Some(Row::Family) => {
                let family = step(&Family::ALL, self.family, d);
                if family != self.family {
                    (self.family, self.jati) = (family, family.usual());
                }
            }
            Some(Row::Jati) => self.jati = step(self.family.jatis(), self.jati, d),
            Some(Row::Nadai) => self.nadai = step(&FIVE, self.nadai, d),
            Some(Row::Kalai) => self.kalai = step(&KALAIS, self.kalai, d),
            Some(Row::Inner) => self.inner = !self.inner,
            Some(Row::Eduppu) => self.eduppu = step(&self.starts(), self.eduppu, d),
            Some(Row::Mark) => self.mark = !self.mark,
            Some(Row::Length) | None => {}
        }
        // another nadai has other places for the eduppu
        *self = self.fixed();
    }
}

impl Feature for Tala {
    fn title(&self) -> String {
        let t = self.fixed();
        let mut s = match (t.family, t.jati) {
            (Family::Triputa, 4) => "Adi".into(),
            (f, j) => {
                let jati = five_name(j);
                format!("{}{} {}", jati[..1].to_uppercase(), &jati[1..], if f == Family::Chapu { "chapu" } else { f.name() })
            }
        };
        let (nadai, kalai) = t.split();
        if nadai != 4 && !t.chapu() {
            s += &format!(", {} nadai", five_name(t.nadai));
        }
        if kalai > 1 {
            s += &format!(", {kalai} kalai");
        }
        s
    }

    fn program(&self, sound: Sound) -> Program {
        let t = self.fixed();
        let (nadai, kalai) = t.split();
        let angas = t.angas();
        let numbers = Self::numbers(&angas);
        let mut hits = Vec::new();
        let places = angas.iter().flat_map(|a| a.acts.iter().enumerate().map(|(k, act)| (k, a.acts.len(), *act)));
        for (i, (in_anga, anga, act)) in places.enumerate() {
            for part in 0..kalai * nadai {
                let (level, gain) = match (part, act) {
                    (0, Act::Clap) if i == 0 => (Level::Accent, 1.0),
                    (0, act) => act.sound(),
                    // the hand again, softer
                    (p, _) if p % nadai == 0 => (Level::Soft, 1.0),
                    _ => Act::Rest.sound(),
                };
                if !t.inner && (part % nadai != 0 || act == Act::Rest) {
                    continue;
                }
                // the units of a chapu tala are the syllables of its groups
                let word = match sound {
                    Sound::Konnakol if t.chapu() => words::konnakol(in_anga, anga),
                    _ => words::said(sound, numbers[i], part % nadai, nadai),
                };
                let at = (i * kalai) as f64 + part as f64 / nadai as f64;
                hits.push(Hit { gain, word, ..Hit::new(at, sound, level) });
            }
        }
        if t.mark && t.eduppu != 0 {
            let other = if sound == Sound::Beep { Sound::Wood } else { Sound::Beep };
            hits.push(Hit { layer: 1, ..Hit::new(t.song(), other, Level::Accent) });
        }
        Program::repeat(&Cycle::new((numbers.len() * kalai) as f64, hits))
    }

    fn draw(&self, c: &mut Canvas, area: (f32, f32, f32, f32), look: &Look, now: &Now) {
        draw::draw(&self.fixed(), c, area, look, now);
    }
}
