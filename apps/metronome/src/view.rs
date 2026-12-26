//! Draws the main screen, and the panel with the settings over its lower part.

use crate::app::{App, Menu, Mode, TABS};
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
    /// The panel leaves less room for the picture.
    pub small: bool,
    /// Line of the feature's own page that is chosen, while that page is open.
    pub row: Option<usize>,
}

impl Look {
    fn new(app: &App) -> Self {
        let px = 28.0 * app.prefs.text as f32 / 100.0;
        Self { px, line_h: (px * 1.43).round(), theme: app.theme(), small: app.menu.is_some(), row: app.chosen_row() }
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
    let now = app.now(&s);
    let bottom = if look.small { panel_top(&look) } else { H - look.bar() };
    match app.feature() {
        None => plain(app, c, &look, &s, &now, top, bottom),
        Some(f) => {
            let big = if look.small { 60.0 } else { 84.0 };
            // a slow or fast stretch counts only while it plays
            let bpm = if s.playing { s.bpm.round() as u32 } else { app.bpm };
            let mut x = 28.0 + c.draw_text(ui_bold(), big, 28.0, top + 10.0, t.ink, &bpm.to_string()) + 20.0;
            let mid = top + 10.0 + big / 2.0;
            if app.mode == Mode::Phrase && !look.small {
                let (name, col) = if now.playing { ("PLAYING", t.accent) } else { ("WRITING", t.voices[2]) };
                let px = look.px * 0.85;
                let w = ui_bold().measure(px, name) + 28.0;
                c.rect(x, mid - look.line_h / 2.0, w, look.line_h, col);
                c.draw_text(ui_bold(), px, x + 14.0, mid - px * 0.62, t.bg, name);
                x += w + 20.0;
            } else if !look.small {
                x += text(c, x, mid + big * 0.3 - look.px * 0.8, look.px, t.dim, sight::view::tempo_word(bpm)) + 20.0;
            }
            chip(app, c, &look, &s, &now, x, mid);
            let y = top + big + if look.small { 20.0 } else { 28.0 };
            f.draw(c, (24.0, y, W - 48.0, bottom - y - 8.0), &look, &now);
        }
    }
    match app.menu {
        Some(m) => panel(app, c, &look, m),
        None => footer(app, c, &look, now.playing),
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
    let (line, col) = if !app.message.is_empty() {
        (app.message.clone(), t.accent)
    } else if let Some(h) = own {
        (h, t.dim)
    } else {
        let go = if playing { "stop" } else { "play" };
        (format!("Start {go}  \u{00B7}  Up/Down tempo  \u{00B7}  A tap  \u{00B7}  FN2 drone  \u{00B7}  FN1 menu"), t.dim)
    };
    let px = fit(c, look.px, W - 48.0, &line);
    text(c, 24.0, y + 10.0, px, col, &line);
}

/// What the practice settings do at the moment, at the right edge; nothing if none is on.
fn chip(app: &App, c: &mut Canvas, look: &Look, s: &Status, now: &Now, left: f32, mid: f32) {
    let t = look.theme;
    let mut parts = Vec::new();
    let mut strong = false;
    if now.lead {
        parts.push(format!("Count in {}", now.at as u32 + 1));
        strong = true;
    } else if !now.playing {
        parts = app.practice.names();
    } else {
        if now.silent {
            parts.push("Silent, keep going".into());
        }
        if let Some(v) = now.speed {
            // shortly before the change that is all to know
            if v.next != v.now && v.wait <= 2 {
                let word = if v.next > v.now { "faster" } else { "slower" };
                parts.push(format!("{word}, {}% in {}", v.next, v.wait));
                strong = true;
            } else {
                parts.push(format!("{}%", v.now));
                if v.of > 1 {
                    let what = if app.mode == Mode::Phrase { "bar" } else { "round" };
                    parts.push(format!("{what} {} of {}", v.nth, v.of));
                }
            }
        }
        if let Some(n) = app.climbs_in(now).filter(|_| !strong) {
            parts.push(format!("+{} {}", app.practice.climb, if n == 1 { "next round".into() } else { format!("in {n} rounds") }));
        }
        if let Some(n) = app.time_left(s).filter(|_| !strong) {
            parts.push(format!("{}:{:02} left", n / 60, n % 60));
        }
    }
    if parts.is_empty() {
        return;
    }
    let line = parts.join("  \u{00B7}  ");
    let px = fit(c, look.px * 0.95, W - 24.0 - left - 36.0, &line);
    let w = text_w(c, px, &line) + 36.0;
    let (x, y, h) = (W - 24.0 - w, mid - look.line_h / 2.0 - 2.0, look.line_h + 4.0);
    let (back, ink) = if strong { (t.accent, t.bg) } else { (t.panel, if now.silent { t.caution } else { t.ink }) };
    c.rect(x, y, w, h, back);
    c.rect(x, y, 5.0, h, t.accent);
    text(c, x + 20.0, mid - px * 0.65, px, ink, &line);
}

/// A pendulum and the tempo; above the panel the number stands beside it. It passes the middle on each beat, as a mechanical one does.
fn plain(app: &App, c: &mut Canvas, look: &Look, s: &Status, now: &Now, top: f32, bottom: f32) {
    let t = look.theme;
    let (px, py) = (W / 2.0, bottom - if look.small { 30.0 } else { 235.0 });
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
    c.circle(px + dx * long * up, py + dy * long * up, if lit { 34.0 } else { 28.0 } * if look.small { 0.75 } else { 1.0 }, col);
    c.circle(px, py, 12.0, t.dim);
    let mid = top + 40.0;
    if look.small {
        c.draw_text(ui_bold(), 60.0, 28.0, top + 10.0, t.ink, &app.bpm.to_string());
        return chip(app, c, look, s, now, px + 120.0, mid);
    }
    c.draw_text_aligned(ui_bold(), 170.0, W / 2.0, py + 8.0, Align::Center, t.ink, &app.bpm.to_string());
    chip(app, c, look, s, now, px + 60.0, mid);
    c.draw_text_aligned(ui(), look.px, W - 28.0, bottom - look.line_h - 10.0, Align::Right, t.dim, sight::view::tempo_word(app.bpm));
}

/// A row of dots, one for each beat; the groups stand apart. `chosen` is marked.
pub fn beat_row(
    c: &mut Canvas,
    area: (f32, f32, f32, f32),
    look: &Look,
    beats: &[Option<Level>],
    groups: &[u32],
    now: &Now,
    chosen: Option<usize>,
) {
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
        if chosen == Some(i) {
            c.rect(cx - step * 0.48, cy - step * 0.5, step * 0.96, step * 0.95 + look.px * 1.3 + 14.0, t.voices[2].mix(t.bg, 0.6));
        }
        match (here, level) {
            (true, _) => c.circle(cx, cy, r + 4.0, t.accent),
            (_, None) => c.ellipse(cx, cy, r, r, 0.0, t.line, Some(3.0)),
            (_, Some(Level::Accent)) => c.circle(cx, cy, r, t.ink),
            _ => c.circle(cx, cy, r, t.dim),
        }
        c.draw_text_aligned(ui(), look.px * 0.9, cx, cy + step * 0.45 + 10.0, Align::Center, if here || chosen == Some(i) { t.ink } else { t.dim }, &(i + 1).to_string());
        cx += step;
    }
}

/// Text size that makes `s` fit in `width`.
pub fn fit(c: &mut Canvas, px: f32, width: f32, s: &str) -> f32 {
    let w = text_w(c, px, s);
    if w > width { (px * width / w).max(px * 0.4) } else { px }
}

/// Lines that fit into the panel; large text gets fewer, so that the picture keeps its room.
fn shows(look: &Look) -> usize {
    if look.px > 36.0 { 3 } else { 5 }
}

fn row_h(look: &Look) -> f32 {
    look.line_h + 4.0
}

fn panel_top(look: &Look) -> f32 {
    H - look.bar() - row_h(look) * shows(look) as f32 - look.line_h - 26.0
}

fn panel(app: &App, c: &mut Canvas, look: &Look, m: Menu) {
    let t = look.theme;
    let top = panel_top(look);
    c.rect(0.0, top, W, H - top, t.panel);
    c.rect(0.0, top, W, 3.0, t.line);
    tabs(app, c, look, m, top);

    let lines = app.lines(m.page);
    let row = m.row.min(lines.len() - 1);
    let foot = H - look.bar();
    c.line(24.0, foot, W - 24.0, foot, 2.0, t.line);
    let (hint, col) = if app.message.is_empty() { (lines[row].hint.clone(), t.dim) } else { (app.message.clone(), t.accent) };
    let px = fit(c, look.px, W - 48.0, &hint);
    text(c, 24.0, foot + 10.0, px, col, &hint);

    let top = top + look.line_h + 18.0;
    let row_h = row_h(look);
    let shows = shows(look).min(lines.len());
    let first = row.saturating_sub(shows / 2).min(lines.len() - shows);
    let label = lines.iter().map(|l| text_w(c, look.px, &l.label)).fold(0.0, f32::max).min(W * 0.55);
    let vx = 40.0 + label + look.px;
    let room = W - 60.0 - look.px * 1.6 - vx;
    for (i, l) in lines.iter().enumerate().skip(first).take(shows) {
        let y = top + (i - first) as f32 * row_h;
        let here = i == row;
        if here {
            c.rect(16.0, y - 1.0, W - 32.0, row_h, t.panel.mix(t.voices[2], 0.3));
        }
        let ink = if here { t.ink } else { t.dim };
        let px = fit(c, look.px, if l.value.is_empty() { W - 120.0 } else { label }, &l.label);
        text(c, 40.0, y, px, ink, &l.label);
        let px = fit(c, look.px, room, &l.value);
        let turns = matches!(l.kind, Kind::Change | Kind::Pick);
        let vw = text(c, vx + look.px, y, px, if turns { t.ink } else { ink }, &l.value);
        if turns && here {
            c.draw_text(ui_bold(), look.px, vx, y, t.accent, "\u{2039}");
            c.draw_text(ui_bold(), look.px, vx + look.px * 1.4 + vw, y, t.accent, "\u{203A}");
        }
        if l.kind == Kind::Press && here {
            c.draw_text_aligned(ui_bold(), look.px, W - 60.0, y, Align::Right, t.accent, "A");
        }
    }
    for (more, y, d) in [(first > 0, top + 6.0, 1.0f32), (first + shows < lines.len(), foot - 10.0, -1.0)] {
        for i in 0..9 {
            if more {
                c.rect(W - 34.0 - i as f32, y + d * i as f32, 2.0 * i as f32 + 1.0, 1.0, t.accent);
            }
        }
    }
}

/// The names of the pages, or those near the open one if there is no room for all.
fn tabs(app: &App, c: &mut Canvas, look: &Look, m: Menu, top: f32) {
    let t = look.theme;
    let px = look.px * 0.88;
    let open = m.page.tab();
    let names = TABS.map(|p| if p.tab() == open { m.page.name() } else { p.name() });
    let wide = names.map(|n| ui_bold().measure(px, n));
    let edge = 24.0 + ui_bold().measure(px * 0.75, "L1");
    let room = W - 2.0 * edge;
    let (mut from, mut to) = (open, open + 1);
    let fits = |a: usize, b: usize| wide[a..b].iter().sum::<f32>() + (b - a) as f32 * 24.0 <= room;
    loop {
        let old = (from, to);
        if to < TABS.len() && fits(from, to + 1) {
            to += 1;
        }
        if from > 0 && fits(from - 1, to) {
            from -= 1;
        }
        if old == (from, to) {
            break;
        }
    }
    let gap = (room - wide[from..to].iter().sum::<f32>()) / (to - from) as f32;
    c.draw_text(ui_bold(), px * 0.75, 14.0, top + 14.0, t.dim, "L1");
    c.draw_text_aligned(ui_bold(), px * 0.75, W - 14.0, top + 14.0, Align::Right, t.dim, "R1");
    let mut x = edge;
    for i in from..to {
        // what plays is on the left, how it plays on the right
        if i > from && TABS[i].mode().is_none() && TABS[i - 1].mode().is_some() {
            c.rect(x - 1.0, top + 14.0, 2.0, look.line_h - 10.0, t.line);
        }
        let nx = x + gap / 2.0;
        if i == open {
            c.rect(nx - 10.0, top + 7.0, wide[i] + 20.0, look.line_h, t.accent);
        } else if TABS[i].mode() == Some(app.mode) {
            c.rect(nx, top + 4.0 + look.line_h, wide[i], 4.0, t.accent);
        }
        let (font, col) = if i == open { (ui_bold(), t.bg) } else { (ui(), t.dim) };
        c.draw_text(font, px, nx, top + 10.0, col, names[i]);
        x += wide[i] + gap;
    }
}
