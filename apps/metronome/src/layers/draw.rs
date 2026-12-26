//! A row for each layer, with time from left to right.

use super::Layers;
use crate::page::Now;
use crate::program::Level;
use crate::sounds::Sound;
use crate::view::{fit, Look};
use brick_core::{ui, ui_bold, Align, Canvas};

pub fn draw(s: &Layers, c: &mut Canvas, area: (f32, f32, f32, f32), look: &Look, now: &Now) {
    let t = look.theme;
    let (x, y, w, h) = area;
    let on: Vec<_> = s.layers.iter().enumerate().filter(|(_, l)| l.on).collect();
    let beats = s.beats as f32;
    let names = (look.px * 5.0).min(210.0);
    let (x0, wide) = (x + names + 44.0, w - names - 68.0);
    let to_x = |at: f32| x0 + at / beats * wide;
    let live = now.playing && !now.lead;
    let at = now.at.min(s.beats as f64);

    // the beats, with numbers above them
    let top = y + look.line_h + 6.0;
    let bottom = y + h;
    // large text and many beats: not each number has room
    let room = ui().measure(look.px, "16") + 10.0;
    let every = (room / (wide / beats)).ceil().max(1.0) as u32;
    for b in 0..=s.beats {
        let bx = to_x(b as f32);
        c.line(bx, top, bx, bottom, if b % s.beats == 0 { 4.0 } else { 2.0 }, t.bg.mix(t.line, 0.6));
        if b < s.beats && b % every == 0 {
            let here = live && at as u32 == b;
            c.draw_text_aligned(ui(), look.px, bx, y, Align::Center, if here { t.ink } else { t.dim }, &(b + 1).to_string());
        }
    }
    if on.is_empty() {
        c.draw_text_aligned(ui(), look.px, x0 + wide / 2.0, y + h / 2.0, Align::Center, t.ink, "Turn a layer on in the menu");
        return;
    }

    let row = ((bottom - top) / on.len() as f32).min(190.0);
    let start = top + (bottom - top - row * on.len() as f32) / 2.0;
    for (r, (i, l)) in on.iter().enumerate() {
        let cy = start + (r as f32 + 0.5) * row;
        let col = t.voices[*i];
        let n = l.count(s.beats);
        let big = (look.px * 1.5).min(row * 0.45);
        let small = look.px.min(row * 0.32);
        c.draw_text(ui_bold(), big, x, cy - big * 1.05, col, &n.to_string());
        let name = l.sound.map_or("main sound", Sound::name);
        let px = fit(c, small, names, name);
        c.draw_text(ui(), px, x, cy + 4.0, t.dim, name);
        c.line(x0, cy, x0 + wide, cy, 3.0, t.line);
        let gap = wide / n as f32;
        for (j, level) in l.pattern.iter().enumerate() {
            let hit = l.at(j, s.beats);
            // lit until shortly before the next hit
            let since = (at - hit).rem_euclid(s.beats as f64);
            let sounded = !now.silent && level.is_some() && (now.round > 0 || hit <= at);
            let lit = live && sounded && since < (s.beats as f64 / n as f64 * 0.7).min(0.4);
            let size = match level {
                Some(Level::Accent) => 0.46,
                Some(Level::Normal) => 0.36,
                Some(Level::Soft) => 0.24,
                None => 0.2,
            };
            let hx = to_x(hit as f32);
            let rad = size * gap.min(row * 0.75).min(76.0);
            if look.row == Some(8) && (s.layer, s.hit) == (*i, j) {
                let half = (gap * 0.48).max(rad + 6.0);
                c.rect(hx - half, cy - row * 0.46, half * 2.0, row * 0.92, t.voices[2].mix(t.bg, 0.6));
            }
            if lit {
                c.circle(hx, cy, rad + 5.0, t.ink);
            }
            c.circle(hx, cy, rad, if level.is_some() { col } else { t.bg });
            if level.is_none() {
                c.ellipse(hx, cy, rad, rad, 0.0, t.dim, Some(2.0));
            }
        }
    }
    if live {
        let px = to_x(at as f32);
        c.line(px, top - 2.0, px, bottom, 4.0, t.accent);
    }
}
