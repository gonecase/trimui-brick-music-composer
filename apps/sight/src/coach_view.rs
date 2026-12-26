//! Two pages of the progress screen: what is hard for you, and the cold-read test over time.

use crate::app::Trainer;
use crate::coach::{self, Skill, DAY};
use crate::progress::{day, Progress};
use crate::view::{fit, Area, Metrics};
use brick_core::{ui, ui_bold, Align, Canvas, Theme};
use satb::view::{draw_ui_with_music as text, width_ui_with_music as text_w};

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// Bars you miss, for everything that music can have; worst first.
#[allow(dead_code)] // called from the progress screen
pub(crate) fn weak_page(e: &Trainer, c: &mut Canvas, m: &Metrics, area: Area) {
    draw_weak(e.theme(), &e.progress, satb::library::now(), c, m, area);
}

/// Results of the cold-read test, and when the next one is.
#[allow(dead_code)]
pub(crate) fn cold_page(e: &Trainer, c: &mut Canvas, m: &Metrics, area: Area) {
    draw_cold(e.theme(), &e.progress, satb::library::now(), c, m, area);
}

/// Lines of text, each made smaller if it is too wide. The first is the brightest.
fn lines(c: &mut Canvas, t: &Theme, m: &Metrics, (l, top, r, _): Area, list: &[&str]) {
    for (i, s) in list.iter().enumerate() {
        let px = fit(c, m.px, r - l, s);
        text(c, l, top + i as f32 * m.line_h, px, if i == 0 { t.ink } else { t.dim }, s);
    }
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

fn draw_weak(t: &Theme, p: &Progress, now: u64, c: &mut Canvas, m: &Metrics, (l, top, r, bottom): Area) {
    let skills = coach::map(p, now);
    if skills.is_empty() {
        let s = ["Nothing here yet.", "After reading, mark the bars that went wrong.", "Then you see here what is hard for you."];
        return lines(c, t, m, (l, top, r, bottom), &s);
    }
    let usual = coach::average(p, now);
    let weak = coach::weak_of(&skills, usual);
    let known = skills.iter().filter(|s| s.enough).count();
    let s = match weak.len() {
        0 if known == 0 => "Read a few more pieces to see what is hard.".to_string(),
        0 => "Nothing stands out. Keep going!".into(),
        1 => format!("Practise {}.", weak[0].name()),
        _ => format!("Practise {} and {}.", weak[0].name(), weak[1].name()),
    };
    lines(c, t, m, (l, top, r, bottom), &[&s]);

    // below the rows: what the line in the bars means
    let foot = bottom - m.line_h;
    let y0 = top + m.line_h * 1.25;
    let row_h = m.line_h + 2.0;
    let rows = ((foot - 6.0 - y0) / row_h).max(1.0) as usize;
    let shown = &skills[..rows.min(skills.len())];
    let names: Vec<String> = shown.iter().map(|s| capital(&s.tag.name())).collect();
    let name_w = names.iter().map(|s| text_w(c, m.px, s)).fold(0.0, f32::max).min((r - l) * 0.36);
    let changed = |s: &Skill| s.enough && s.trend.abs() >= 0.05;
    let count = |s: &Skill| format!("{} {}", s.seen, if s.seen == 1 { "bar" } else { "bars" });
    let count_w = shown.iter().map(|s| ui().measure(m.px, &count(s))).fold(0.0, f32::max);
    let part_w = ui_bold().measure(m.px, "100%");
    let x0 = l + name_w + m.px * 0.8;
    // room for an arrow after the bar
    let x1 = r - count_w - part_w - m.px * 1.9;
    // the longest bar ends at a round number
    let most = shown.iter().filter(|s| s.enough).map(|s| s.rate).fold(usual, f32::max);
    let scale = ((most * 10.0).ceil() / 10.0).clamp(0.2, 1.0);
    for (i, (s, name)) in shown.iter().zip(&names).enumerate() {
        let y = y0 + i as f32 * row_h;
        let px = fit(c, m.px, name_w, name);
        text(c, l, y, px, if s.enough { t.ink } else { t.dim }, name);
        c.draw_text_aligned(ui(), m.px, r, y, Align::Right, t.dim, &count(s));
        if !s.enough {
            let s = "not enough bars yet";
            let px = fit(c, m.px, x1 - x0, s);
            text(c, x0, y, px, t.dim.mix(t.panel, 0.25), s);
            continue;
        }
        let (bar_y, h) = (y + m.px * 0.35, m.px * 0.6);
        let hard = weak.contains(&s.tag);
        c.rect(x0, bar_y, x1 - x0, h, t.bg);
        c.rect(x0, bar_y, (x1 - x0) * s.rate / scale, h, if hard { t.caution } else { t.voices[2] });
        let x = x0 + (x1 - x0) * usual / scale;
        c.rect(x - 1.5, bar_y - 4.0, 3.0, h + 8.0, t.ink);
        // a triangle: down is better, up is worse
        if changed(s) {
            let (cx, half) = (x1 + m.px * 0.5, m.px * 0.24);
            for k in 0..=(2.0 * half) as i32 {
                let w = k as f32;
                let y = if s.trend > 0.0 { bar_y + h / 2.0 - half + w } else { bar_y + h / 2.0 + half - w };
                c.rect(cx - w / 2.0, y, w.max(1.0), 1.0, if s.trend > 0.0 { t.warn } else { t.voices[3] });
            }
        }
        let part = format!("{:.0}%", s.rate * 100.0);
        c.draw_text_aligned(ui_bold(), m.px, x1 + m.px + part_w, y, Align::Right, if hard { t.caution } else { t.ink }, &part);
    }
    let more = skills.len() - shown.len();
    let mut s = format!("Line: your average, {:.0}%.", usual * 100.0);
    if shown.iter().any(changed) {
        s += " Arrow: last two weeks.";
    }
    if more > 0 {
        s += &format!(" {more} more.");
    }
    let px = fit(c, m.px, r - l, &s);
    text(c, l, foot, px, t.dim, &s);
}

/// "today", "in 3 days".
fn until(next: u64, now: u64) -> String {
    match day(next) - day(now) {
        ..=0 => "today".into(),
        1 => "tomorrow".into(),
        n => format!("in {n} days"),
    }
}

fn date(time: u64) -> String {
    let (_, month, d) = satb::library::civil_from_days(day(time));
    format!("{d} {}", MONTHS[(month - 1).clamp(0, 11) as usize])
}

fn draw_cold(t: &Theme, p: &Progress, now: u64, c: &mut Canvas, m: &Metrics, (l, top, r, bottom): Area) {
    // a wrong clock must not matter here
    let now = now.min(DAY * 365 * 1000);
    let next = coach::cold_next(p, now);
    let results = coach::cold_results(p);
    let when = match (next, coach::cold_wait(p)) {
        (Some(t), _) => until(t, now),
        (None, 1) => "after 1 more piece".into(),
        (None, n) => format!("after {n} more pieces"),
    };
    let (Some(&(time, score)), Some((right, of))) = (results.last(), coach::cold_last(p)) else {
        let when = format!("Your first test: {when}.");
        let s = ["No test yet.", "New music at your level, read once, every week.", "The score shows how your reading grows.", &when];
        return lines(c, t, m, (l, top, r, bottom), &s);
    };

    let facts = [
        (format!("{score:.0}"), "last score"),
        (format!("{right} of {of}"), "bars right"),
        (date(time.min(now)), "last test"),
        (when, "next test"),
    ];
    let col = (r - l) / facts.len() as f32;
    for (i, (n, what)) in facts.iter().enumerate() {
        let x = l + i as f32 * col;
        let big = m.px * 1.3;
        let px = big * ((col - 18.0) / ui_bold().measure(big, n)).min(1.0);
        c.draw_text(ui_bold(), px, x, top + (big - px) * 0.8, t.accent, n);
        let px = fit(c, m.px, col - 12.0, what);
        c.draw_text(ui(), px, x, top + m.line_h * 1.25, t.dim, what);
    }

    let y0 = top + m.line_h * 2.6;
    c.draw_text(ui(), m.px, l, y0, t.ink, "Score over time");
    let best = results.iter().map(|x| x.1).fold(0.0, f32::max);
    if results.len() > 1 {
        c.draw_text_aligned(ui(), m.px, r, y0, Align::Right, t.dim, &format!("best {best:.0}"));
    }
    let line = &results[results.len().saturating_sub(104)..];
    let foot = bottom - m.line_h * 0.9;
    let (gy0, gy1) = (y0 + m.line_h + m.px * 0.7, foot - m.line_h - 6.0);
    let high = ((best / 10.0).floor() + 1.0).min(10.0) * 10.0;
    let axis = m.px * 1.8;
    let at = |i: usize| {
        let k = if line.len() > 1 { i as f32 / (line.len() - 1) as f32 } else { 0.5 };
        (l + axis + 14.0 + k * (r - l - axis - 28.0), gy1 - line[i].1 / high * (gy1 - gy0))
    };
    for v in [0.0, high / 2.0, high] {
        let y = gy1 - v / high * (gy1 - gy0);
        c.line(l + axis, y, r, y, 1.5, t.line);
        if v == high / 2.0 && gy1 - gy0 < m.px * 2.5 {
            continue; // no room for the number
        }
        c.draw_text_aligned(ui(), m.px * 0.85, l + axis - 8.0, y - m.px * 0.55, Align::Right, t.dim, &format!("{v}"));
    }
    for i in 1..line.len() {
        let (a, b) = (at(i - 1), at(i));
        c.line(a.0, a.1, b.0, b.1, 4.0, t.voices[2]);
    }
    for i in 0..line.len() {
        let (x, y) = at(i);
        let last = i + 1 == line.len();
        if last || line.len() <= 30 {
            c.circle(x, y, if last { 7.0 } else { 5.0 }, if last { t.accent } else { t.voices[2] });
        }
    }
    let px = m.px * 0.85;
    if line.len() > 1 {
        c.draw_text(ui(), px, l + axis, gy1 + 6.0, t.dim, &date(line[0].0.min(now)));
        c.draw_text_aligned(ui(), px, r, gy1 + 6.0, Align::Right, t.dim, &date(time.min(now)));
    }
    let s = "Harder music counts more. 100 is everything, without a mistake.";
    let px = fit(c, m.px, r - l, s);
    text(c, l, foot, px, t.dim, s);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coach::COLD;
    use crate::progress::Entry;
    use crate::view::dialog;
    use brick_core::{SCREEN_H, SCREEN_W, THEMES};

    const NOW: u64 = 1_790_000_000;

    /// Draw a page to target/snapshots/, for a look at it.
    fn render(p: Progress, cold: bool, zoom: u32, learn: bool, name: &str) {
        let mut e = Trainer::new(Some(1));
        e.prefs.text_zoom = zoom;
        e.prefs.learn = learn;
        let mut c = Canvas::new(SCREEN_W, SCREEN_H);
        c.clear(e.theme().bg);
        let m = Metrics::new(&e);
        let (x, _, w, _) = m.dialog();
        let title = if cold { "Cold-read test" } else { "What is hard for you" };
        let (top, bottom) = dialog(&mut c, &THEMES[0], &m, m.dialog(), title, "\u{2039} 3 of 6 \u{203A}  B close");
        let area = (x + 28.0, top, x + w - 28.0, bottom);
        if cold { draw_cold(e.theme(), &p, NOW, &mut c, &m, area) } else { draw_weak(e.theme(), &p, NOW, &mut c, &m, area) }
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/snapshots");
        c.save_png(dir.join(format!("sight_coach_{name}_{zoom}.png"))).unwrap();
        // nothing outside the dialog
        let bg = THEMES[0].bg;
        let outside = |x: usize, y: usize| !(36..=988).contains(&x) || y < 32 || y as f32 > bottom + 16.0;
        for (i, px) in c.pixels().chunks_exact(4).enumerate() {
            let (x, y) = (i % SCREEN_W as usize, i / SCREEN_W as usize);
            assert!(!outside(x, y) || (px[0], px[1], px[2]) == (bg.0, bg.1, bg.2), "{name} {zoom}: {x} {y}");
        }
    }

    fn weak_history(tags: &[(&str, u32, u32, u32)]) -> Progress {
        let mut p = Progress::default();
        for ago in [30, 20, 8, 3, 1] {
            let facts = tags.iter().map(|&(id, seen, old, new)| (id.to_string(), [seen, if ago > 14 { old } else { new }])).collect();
            p.entries.push(Entry { time: NOW - ago * DAY, track: "auto".into(), rating: 3, bars: 16, tries: 1, marked: true, missed: vec![1, 4], facts, ..Default::default() });
        }
        p
    }

    fn cold_history(tests: usize, pieces: usize) -> Progress {
        let mut p = Progress::default();
        p.entries = vec![Entry { time: NOW - DAY, track: "auto".into(), rating: 3, bars: 8, ..Default::default() }; pieces];
        for i in 0..tests {
            let level = (1.3 + i as f32 * 0.09).min(8.0);
            let time = NOW - (tests - i) as u64 * 7 * DAY + 3 * DAY;
            p.entries.push(Entry { time, track: COLD.into(), rating: 3, level, right: 11 + (i * 7 % 6) as u32, of: 16, ..Default::default() });
        }
        p
    }

    #[test]
    fn pages() {
        let many = [
            ("pos:0", 6, 1, 1), ("pos:5", 9, 4, 3), ("key:0", 8, 1, 1), ("key:-1", 6, 0, 1), ("key:2m", 1, 1, 1), ("dotted", 8, 5, 2),
            ("syncopation", 5, 1, 3), ("eighths", 14, 2, 2), ("rests", 4, 0, 0), ("leaps", 6, 1, 1), ("low", 7, 2, 2), ("ledger", 2, 1, 1),
            ("chords", 1, 0, 0), ("compound", 7, 1, 1), ("ties", 4, 1, 0), ("accidentals", 5, 1, 1),
        ];
        for zoom in [70, 100, 160] {
            render(weak_history(&many), false, zoom, false, "weak");
            render(weak_history(&many[..3]), false, zoom, false, "weak_few");
            render(weak_history(&many[4..5]), false, zoom, false, "weak_little");
            render(Progress::default(), false, zoom, false, "weak_empty");
            render(cold_history(0, 6), true, zoom, false, "cold_empty");
            render(cold_history(0, 12), true, zoom, false, "cold_ready");
            render(cold_history(1, 12), true, zoom, false, "cold_one");
            render(cold_history(12, 12), true, zoom, false, "cold");
            render(cold_history(75, 12), true, zoom, false, "cold_years");
        }
        render(weak_history(&many), false, 160, true, "weak_learn");
        render(cold_history(12, 12), true, 160, true, "cold_learn");
    }

    #[test]
    fn odd_times() {
        for time in [0, u64::MAX, NOW + 90 * DAY] {
            let mut p = cold_history(3, 12);
            p.entries.iter_mut().for_each(|e| e.time = time);
            p.entries.last_mut().unwrap().level = f32::NAN;
            for now in [0, NOW, u64::MAX] {
                let m = Metrics::new(&Trainer::new(Some(1)));
                let mut c = Canvas::new(SCREEN_W, SCREEN_H);
                draw_cold(&THEMES[0], &p, now, &mut c, &m, (68.0, 104.0, 956.0, 720.0));
                draw_weak(&THEMES[0], &p, now, &mut c, &m, (68.0, 104.0, 956.0, 720.0));
            }
        }
    }
}
