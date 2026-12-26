//! Draws the main screen and the menu.

use crate::app::{App, Menu, MenuPage};
use crate::engine::Status;
use crate::page::{Kind, Now};
use crate::program::Level;
use brick_core::{ui, ui_bold, Align, Canvas, Theme, SCREEN_H, SCREEN_W};
use satb::view::{draw_ui_with_music as text, width_ui_with_music as text_w};

pub const W: f32 = SCREEN_W as f32;
pub const H: f32 = SCREEN_H as f32;
/// How long a beat stays lit, in seconds.
const LIT: f32 = 0.12;

/// Text size and colours.
#[derive(Clone, Copy)]
pub struct Look {
    pub px: f32,
    pub line_h: f32,
    pub theme: &'static Theme,
}

impl Look {
    fn new(app: &App) -> Self {
        let px = 28.0 * app.prefs.text as f32 / 100.0;
        Self { px, line_h: (px * 1.43).round(), theme: app.theme() }
    }

    fn bar(&self) -> f32 {
        self.line_h + 16.0
    }
}

pub fn draw(app: &App, c: &mut Canvas) {
    let look = Look::new(app);
    let t = look.theme;
    let s = app.status();
    c.clear(t.bg);
    header(app, c, &look, &s);
    let top = look.bar();
    let bottom = H - look.bar();
    let now = app.now(&s);
    match app.feature() {
        None => plain(app, c, &look, &s, &now, top, bottom),
        Some(f) => {
            let big = 84.0;
            // a slow or fast stretch counts only while it plays
            let bpm = if s.playing { s.bpm.round() as u32 } else { app.bpm };
            let w = c.draw_text(ui_bold(), big, 28.0, top + 10.0, t.ink, &bpm.to_string());
            text(c, 28.0 + w + 16.0, top + 10.0 + (big - look.px) * 0.8, look.px, t.dim, sight::view::tempo_word(app.bpm));
            state(c, &look, &now, W - 28.0, top + 10.0 + (big - look.px) * 0.8, Align::Right);
            let y = top + big + 28.0;
            f.draw(c, (24.0, y, W - 48.0, bottom - y - 8.0), &look, &now);
        }
    }
    footer(app, c, &look, now.playing);
    if let Some(m) = app.menu {
        menu(app, c, &look, m);
    }
}

fn header(app: &App, c: &mut Canvas, look: &Look, s: &Status) {
    let t = look.theme;
    c.rect(0.0, 0.0, W, look.bar(), t.panel);
    let title = app.feature().map_or("Metronome".into(), |f| f.title());
    let mut right = Vec::new();
    if app.drone_on() {
        right.push(format!("drone {}", app.prefs.drone.pitch()));
    }
    right.push(app.prefs.sound.name().to_string());
    if s.seconds >= 1.0 {
        right.push(format!("{}:{:02}", s.seconds as u32 / 60, s.seconds as u32 % 60));
    }
    let right = right.join("  \u{00B7}  ");
    let w = text_w(c, look.px, &right);
    text(c, W - 24.0 - w, 10.0, look.px, t.dim, &right);
    let px = fit(c, look.px, W - 24.0 - w - 64.0, &title);
    text(c, 24.0, 10.0, px, t.ink, &title);
}

fn footer(app: &App, c: &mut Canvas, look: &Look, playing: bool) {
    let t = look.theme;
    let y = H - look.bar();
    c.rect(0.0, y, W, look.bar(), t.panel);
    let own = app.feature().and_then(|f| f.hints(playing));
    let (line, col) = if !app.message.is_empty() && app.menu.is_none() {
        (app.message.clone(), t.accent)
    } else if let Some(h) = own {
        (h, t.dim)
    } else {
        let go = if playing { "stop" } else { "start" };
        (format!("Start {go}  \u{00B7}  Up/Down tempo  \u{00B7}  A tap  \u{00B7}  FN2 drone  \u{00B7}  FN1 menu"), t.dim)
    };
    let px = fit(c, look.px, W - 48.0, &line);
    text(c, 24.0, y + 10.0, px, col, &line);
}

/// Counting in, or a silent round.
fn state(c: &mut Canvas, look: &Look, now: &Now, x: f32, y: f32, align: Align) {
    let t = look.theme;
    let (s, col) = if now.lead {
        (format!("Count in {}", now.at as u32 + 1), t.accent)
    } else if now.silent {
        ("Silent, keep going".into(), t.caution)
    } else {
        return;
    };
    c.draw_text_aligned(ui_bold(), look.px, x, y, align, col, &s);
}

/// A pendulum and the tempo. It passes the middle on each beat, as a mechanical one does.
fn plain(app: &App, c: &mut Canvas, look: &Look, s: &Status, now: &Now, top: f32, bottom: f32) {
    let t = look.theme;
    let (px, py) = (W / 2.0, bottom - 235.0);
    let long = py - top - 34.0;
    let angle = if s.playing { 0.42 * (std::f64::consts::PI * s.total).sin() as f32 } else { 0.0 };
    let (dx, dy) = (angle.sin(), -angle.cos());
    let lit = s.playing && s.since < LIT;
    // marks at the ends of the swing and in the middle
    for a in [-0.42f32, 0.0, 0.42] {
        let (ax, ay) = (a.sin(), -a.cos());
        c.line(px + ax * (long + 6.0), py + ay * (long + 6.0), px + ax * (long + 22.0), py + ay * (long + 22.0), 4.0, t.line);
    }
    c.line(px, py, px + dx * long, py + dy * long, 6.0, t.dim);
    // the weight sits higher for slow tempos
    let up = 0.85 - 0.55 * ((app.bpm as f32 - 20.0) / 280.0).sqrt();
    let col = if lit { t.accent } else { t.ink };
    c.circle(px + dx * long * up, py + dy * long * up, if lit { 34.0 } else { 28.0 }, col);
    c.circle(px, py, 12.0, t.dim);
    c.draw_text_aligned(ui_bold(), 170.0, W / 2.0, py + 8.0, Align::Center, t.ink, &app.bpm.to_string());
    if now.lead || now.silent {
        state(c, look, now, 28.0, top + 14.0, Align::Left);
    }
    c.draw_text_aligned(ui(), look.px, W - 28.0, bottom - look.line_h - 10.0, Align::Right, t.dim, sight::view::tempo_word(app.bpm));
}

/// A row of dots, one for each beat; the groups stand apart.
pub fn beat_row(c: &mut Canvas, area: (f32, f32, f32, f32), look: &Look, beats: &[Option<Level>], groups: &[u32], now: &Now) {
    let t = look.theme;
    let (x, y, w, h) = area;
    let gaps = groups.len().saturating_sub(1) as f32;
    let step = (w / (beats.len() as f32 + gaps * 0.5)).min(150.0);
    let wide = step * (beats.len() as f32 + gaps * 0.5);
    let (mut cx, cy) = (x + (w - wide) / 2.0 + step / 2.0, y + h / 2.0);
    let (mut left, mut g) = (groups.first().copied().unwrap_or(0), 0);
    for (i, level) in beats.iter().enumerate() {
        if left == 0 {
            g += 1;
            left = groups.get(g).copied().unwrap_or(u32::MAX);
            cx += step * 0.5;
        }
        left -= 1;
        let here = now.playing && !now.lead && now.at as usize == i;
        let r = step
            * match level {
                Some(Level::Accent) => 0.4,
                Some(Level::Normal) => 0.29,
                Some(Level::Soft) => 0.19,
                None => 0.19,
            };
        match (here, level) {
            (true, _) => c.circle(cx, cy, r + 4.0, t.accent),
            (_, None) => c.ellipse(cx, cy, r, r, 0.0, t.line, Some(3.0)),
            (_, Some(Level::Accent)) => c.circle(cx, cy, r, t.ink),
            _ => c.circle(cx, cy, r, t.dim),
        }
        c.draw_text_aligned(ui(), look.px * 0.9, cx, cy + step * 0.45 + 10.0, Align::Center, if here { t.ink } else { t.dim }, &(i + 1).to_string());
        cx += step;
    }
}

/// Text size that makes `s` fit in `width`.
pub fn fit(c: &mut Canvas, px: f32, width: f32, s: &str) -> f32 {
    let w = text_w(c, px, s);
    if w > width { (px * width / w).max(px * 0.4) } else { px }
}

fn menu(app: &App, c: &mut Canvas, look: &Look, m: Menu) {
    let t = look.theme;
    let (x, y, w, h) = (56.0, look.bar() + 14.0, W - 112.0, H - 2.0 * look.bar() - 28.0);
    c.rect(x - 3.0, y - 3.0, w + 6.0, h + 6.0, t.line);
    c.rect(x, y, w, h, t.panel);
    c.draw_text(ui_bold(), look.px, x + 28.0, y + 16.0, t.ink, m.page.name());
    let keys = if m.page == MenuPage::Home { "A open  B close" } else { "B back  FN1 close" };
    c.draw_text_aligned(ui(), look.px, x + w - 28.0, y + 16.0, Align::Right, t.dim, keys);
    let lines = app.lines(m.page);
    let row = m.row.min(lines.len() - 1);

    let foot = y + h - look.line_h - 10.0;
    c.line(x + 28.0, foot - 8.0, x + w - 28.0, foot - 8.0, 2.0, t.line);
    let (hint, col) = if app.message.is_empty() { (lines[row].hint.clone(), t.dim) } else { (app.message.clone(), t.accent) };
    let px = fit(c, look.px, w - 56.0, &hint);
    text(c, x + 28.0, foot, px, col, &hint);

    let top = y + 16.0 + look.line_h + 10.0;
    let row_h = look.line_h + 4.0;
    let shows = (((foot - 14.0 - top) / row_h) as usize).clamp(1, lines.len());
    let first = row.saturating_sub(shows / 2).min(lines.len() - shows);
    let label = lines.iter().map(|l| text_w(c, look.px, &l.label)).fold(0.0, f32::max).min(w * 0.62);
    let vx = x + 44.0 + label + look.px * 1.2;
    let room = x + w - 32.0 - look.px * 1.6 - vx;
    for (i, l) in lines.iter().enumerate().skip(first).take(shows) {
        let ly = top + (i - first) as f32 * row_h;
        let here = i == row;
        if here {
            c.rect(x + 16.0, ly - 2.0, w - 32.0, row_h, t.panel.mix(t.voices[2], 0.3));
        }
        let ink = if here { t.ink } else { t.dim };
        let px = fit(c, look.px, if l.value.is_empty() { w - 100.0 } else { label }, &l.label);
        text(c, x + 44.0, ly, px, ink, &l.label);
        let px = fit(c, look.px, room, &l.value);
        let vw = text(c, vx + look.px, ly, px, if l.kind == Kind::Change { t.ink } else { ink }, &l.value);
        match l.kind {
            Kind::Change if here => {
                c.draw_text(ui_bold(), look.px, vx, ly, t.accent, "\u{2039}");
                c.draw_text(ui_bold(), look.px, vx + look.px * 1.4 + vw, ly, t.accent, "\u{203A}");
            }
            Kind::Press => {
                c.draw_text_aligned(ui_bold(), look.px, x + w - 32.0, ly, Align::Right, t.accent, "\u{203A}");
            }
            _ => {}
        }
    }
    for (more, my, d) in [(first > 0, top - 8.0, 1.0f32), (first + shows < lines.len(), foot - 12.0, -1.0)] {
        for i in 0..9 {
            if more {
                c.rect(x + w / 2.0 - i as f32, my + d * i as f32, 2.0 * i as f32 + 1.0, 1.0, t.accent);
            }
        }
    }
}
