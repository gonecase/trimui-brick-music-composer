//! A bar of beats: how many, how they are grouped, how loud each is, and the clicks between them.

use crate::page::{add, step, After, Feature, Line, Now, Page};
use crate::program::{Cycle, Hit, Level, Program};
use crate::sounds::Sound;
use crate::view::{beat_row, Look};
use crate::words;
use brick_core::Canvas;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Beat {
    /// Loudness of each beat; None is silent. Its length is the number of beats.
    pub beats: Vec<Option<Level>>,
    /// 4 or 8; only for the name.
    pub unit: u32,
    pub groups: Vec<u32>,
    /// Clicks in a beat.
    pub parts: u32,
    /// Where the second of two parts comes, in percent of the beat; 50 is even.
    pub swing: u32,
    /// Beat that "Accents" changes.
    #[serde(skip)]
    pub chosen: usize,
}

impl Default for Beat {
    fn default() -> Self {
        let mut b = Self { beats: vec![None; 4], unit: 4, groups: vec![4], parts: 1, swing: 50, chosen: 0 };
        b.accents();
        b
    }
}

/// Said for a line that sets the loudness of what is marked on the screen.
pub const PICK: &str = "Left/Right choose  \u{00B7}  A louder, softer, silent";

pub const LEVELS: [Option<Level>; 4] = [None, Some(Level::Soft), Some(Level::Normal), Some(Level::Accent)];

/// Accent, normal, soft, silent, and accent again.
pub fn softer(l: Option<Level>) -> Option<Level> {
    let i = LEVELS.iter().position(|x| *x == l).unwrap_or(0);
    LEVELS[(i + LEVELS.len() - 1) % LEVELS.len()]
}

pub fn level_name(l: Option<Level>) -> &'static str {
    match l {
        None => "silent",
        Some(Level::Soft) => "soft",
        Some(Level::Normal) => "normal",
        Some(Level::Accent) => "accent",
    }
}

/// All ways to split `n` into one group, or groups of 2, 3 and 4 with no more than two sizes.
fn groupings(n: u32) -> Vec<Vec<u32>> {
    fn split(n: u32, now: &mut Vec<u32>, out: &mut Vec<Vec<u32>>) {
        if n == 0 {
            let mut sizes = now.clone();
            sizes.sort();
            sizes.dedup();
            // twos and fours together say nothing that twos alone do not
            if now.len() > 1 && sizes.len() <= 2 && sizes != [2, 4] {
                out.push(now.clone());
            }
            return;
        }
        for g in 2..=4.min(n) {
            now.push(g);
            split(n - g, now, out);
            now.pop();
        }
    }
    let mut out = Vec::new();
    split(n, &mut Vec::new(), &mut out);
    out.sort_by_key(|g| g.len());
    out.insert(0, vec![n]);
    out.truncate(40);
    out
}

impl Beat {
    /// Values from a file, moved into their limits.
    pub fn fixed(mut self) -> Self {
        self.beats.truncate(16);
        if self.beats.is_empty() {
            return Self::default();
        }
        if self.groups.contains(&0) || self.groups.iter().map(|g| *g as u64).sum::<u64>() != self.beats.len() as u64 {
            self.groups = vec![self.beats.len() as u32];
        }
        (self.parts, self.swing) = (self.parts.clamp(1, 9), self.swing.clamp(50, 75));
        self
    }

    fn accents(&mut self) {
        let mut start = 0;
        self.beats.fill(Some(Level::Normal));
        for g in &self.groups {
            self.beats[start as usize] = Some(Level::Accent);
            start += g;
        }
    }

    fn sum(&self) -> String {
        self.groups.iter().map(u32::to_string).collect::<Vec<_>>().join("+")
    }
}

impl Page for Beat {
    fn lines(&self) -> Vec<Line> {
        let parts = match self.parts {
            1 => "beats only".into(),
            n => format!("{n} in a beat"),
        };
        let swing = match self.swing {
            _ if self.parts != 2 => "needs 2 in a beat".into(),
            50 => "even".into(),
            67 => "67%, triplet swing".into(),
            s => format!("{s}%"),
        };
        vec![
            Line::pick("Accents", format!("beat {}: {}", self.chosen + 1, level_name(self.beats[self.chosen.min(self.beats.len() - 1)])), PICK),
            Line::change("Beats", self.beats.len().to_string(), "How many beats before it starts again"),
            Line::change("Written as", format!("{}/{}", self.beats.len(), self.unit), "Only the name; the tempo always counts beats"),
            Line::change("Groups", self.sum(), "The first beat of each group gets an accent"),
            Line::change("Clicks", parts, "Softer clicks between the beats"),
            Line::change("Swing", swing, "How late the click between two beats comes"),
        ]
    }

    fn change(&mut self, row: usize, d: i32) {
        let n = self.beats.len() as u32;
        match row {
            0 => self.chosen = add(self.chosen as u32, d, 0..=n - 1) as usize,
            1 => {
                let n = add(n, d, 1..=16);
                self.beats = vec![None; n as usize];
                self.groups = vec![n];
                self.chosen = self.chosen.min(n as usize - 1);
                self.accents();
            }
            2 => self.unit = step(&[2, 4, 8, 16], self.unit, d),
            3 => {
                let all = groupings(n);
                let i = all.iter().position(|g| *g == self.groups).unwrap_or(0) as i32;
                self.groups = all[(i + d).clamp(0, all.len() as i32 - 1) as usize].clone();
                self.accents();
            }
            4 => self.parts = add(self.parts, d, 1..=9),
            5 if self.parts == 2 => self.swing = step(&[50, 54, 58, 62, 67, 71, 75], self.swing, d),
            _ => {}
        }
    }

    fn press(&mut self, row: usize) -> After {
        if row == 0 {
            self.beats[self.chosen] = softer(self.beats[self.chosen]);
        }
        After::Stay
    }
}

impl Feature for Beat {
    fn title(&self) -> String {
        let name = format!("{}/{}", self.beats.len(), self.unit);
        if self.groups.len() > 1 { format!("{name}, {}", self.sum()) } else { name }
    }

    fn program(&self, sound: Sound) -> Program {
        let mut hits = Vec::new();
        for (i, level) in self.beats.iter().enumerate() {
            for k in 0..self.parts as usize {
                let level = if k == 0 { *level } else { Some(Level::Soft) };
                let part = if self.parts == 2 && k == 1 { self.swing as f64 / 100.0 } else { k as f64 / self.parts as f64 };
                if let Some(level) = level {
                    hits.push(Hit { word: words::said(sound, i, k, self.parts as usize), ..Hit::new(i as f64 + part, sound, level) });
                }
            }
        }
        Program::repeat(&Cycle::new(self.beats.len() as f64, hits))
    }

    fn draw(&self, c: &mut Canvas, area: (f32, f32, f32, f32), look: &Look, now: &Now) {
        beat_row(c, area, look, &self.beats, &self.groups, now, (look.row == Some(0)).then_some(self.chosen));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_add_up() {
        assert!(groupings(7).contains(&vec![2, 2, 3]));
        assert!(groupings(12).contains(&vec![3, 3, 2, 2, 2]));
        for n in 1..=16 {
            assert!(groupings(n).iter().all(|g| g.iter().sum::<u32>() == n));
        }
    }

    #[test]
    fn a_page_makes_a_bar() {
        let mut b = Beat::default();
        (0..3).for_each(|_| b.change(1, 1));
        b.change(3, 1);
        b.change(4, 1);
        b.change(5, 1);
        let p = b.program(Sound::Click);
        assert_eq!(p.segments[0].beats, 7.0);
        assert_eq!(p.segments[0].hits.len(), 14);
        assert!((p.segments[0].hits[1].at - 0.54).abs() < 1e-9);
        assert_eq!(p.segments[0].hits.iter().filter(|h| h.level == Level::Accent).count(), b.groups.len());
    }
}
