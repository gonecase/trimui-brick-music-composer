//! Renders screens to PNG under target/snapshots/ for visual review (no window needed).

use brick_audio::{shared, SharedSynth};
use brick_core::{App, Button, Canvas, Input, SCREEN_H, SCREEN_W};
use sight::menu::Page;
use sight::music::{Choice, Meter, Request};
use sight::progress::Entry;
use sight::Trainer;

fn render(t: &mut Trainer, name: &str) {
    let mut c = Canvas::new(SCREEN_W, SCREEN_H);
    t.draw(&mut c);
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/snapshots");
    c.save_png(dir.join(format!("sight_{name}.png"))).unwrap();
    let mut colors = std::collections::HashSet::new();
    for p in c.pixels().chunks_exact(4).step_by(7) {
        colors.insert([p[0], p[1], p[2]]);
    }
    assert!(colors.len() > 8, "{name} is blank");
}

fn press(t: &mut Trainer, b: Button) {
    t.input(Input::Press(b));
}

fn at(level: f32, request: Request, seed: u64) -> Trainer {
    let mut t = Trainer::new(Some(seed));
    t.prefs.free = true;
    t.prefs.scan = 0;
    t.prefs.request = request;
    let track = sight::progress::track(request.position);
    t.progress.entries.push(Entry { track, level, after: level, ..Default::default() });
    t.new_piece();
    t
}

fn seconds(t: &mut Trainer, synth: &SharedSynth, s: f32) {
    let mut buf = vec![0.0f32; 4800 * 2];
    for _ in 0..(s * 10.0).max(1.0) as u32 {
        synth.lock().unwrap().render(&mut buf);
        t.update();
    }
}

#[test]
fn levels() {
    for (level, seed) in [(1, 1), (4, 2), (7, 3), (11, 4), (15, 5), (19, 6), (24, 7), (30, 8)] {
        let mut t = at(level as f32, Request::default(), seed);
        render(&mut t, &format!("level_{level:02}"));
    }
}

#[test]
fn hard_layouts() {
    let changes = Request { modulate: Choice::On, key: Some(4), bars: Some(8), ..Default::default() };
    let mut t = at(20.0, changes, 3);
    render(&mut t, "key_change");
    for b in 0..t.piece.bars.len() {
        if b > 0 && t.piece.bars[b].key != t.piece.bars[b - 1].key {
            t.bar = b;
            t.scroll_to_bar();
            render(&mut t, "key_change_2");
            break;
        }
    }
    let mut t = at(14.0, Request { position: Some(5), second: Some(9), bars: Some(8), ..Default::default() }, 4);
    press(&mut t, Button::Y);
    render(&mut t, "tab");
    t.prefs.line_bars = 2;
    render(&mut t, "tab_two_bars");
    let mut t = at(22.0, Request { meter: Some(Meter { beats: 12, unit: 8 }), key: Some(-6), ..Default::default() }, 5);
    render(&mut t, "twelve_eight");
    t.prefs.lines = 1;
    t.prefs.theme = "Paper".into();
    render(&mut t, "one_line");
    t.prefs.lines = 2;
    t.prefs.text_zoom = 160;
    t.prefs.learn = true;
    render(&mut t, "large_text");
}

#[test]
fn reading() {
    let synth = shared();
    let mut t = at(6.0, Request::default(), 8).with_synth(synth.clone());
    press(&mut t, Button::Start);
    seconds(&mut t, &synth, 1.0);
    render(&mut t, "count_in");
    seconds(&mut t, &synth, 9.0);
    render(&mut t, "reading");
    seconds(&mut t, &synth, 120.0);
    assert!(t.marking);
    press(&mut t, Button::Start);
    assert!(t.rating.is_some());
    render(&mut t, "rating");
    press(&mut t, Button::A);
    render(&mut t, "next");
}

#[test]
fn menus() {
    let mut t = at(6.0, Request::default(), 8);
    press(&mut t, Button::Fn1);
    render(&mut t, "menu_home");
    for _ in 0..Page::Home.rows().len() {
        press(&mut t, Button::Down);
    }
    render(&mut t, "menu_exit");
    for (i, row) in Page::Home.rows().iter().enumerate() {
        let sight::menu::Row::Page(p) = row else { continue };
        while t.menu.unwrap().row > 0 {
            press(&mut t, Button::Up);
        }
        for _ in 0..i {
            press(&mut t, Button::Down);
        }
        press(&mut t, Button::A);
        render(&mut t, &format!("menu_{}", p.name().to_lowercase()));
        if *p == Page::Help {
            press(&mut t, Button::Down);
            press(&mut t, Button::A);
            render(&mut t, "buttons");
            press(&mut t, Button::B);
        }
        press(&mut t, Button::B);
    }
    t.prefs.text_zoom = 160;
    render(&mut t, "menu_large");
}

#[test]
fn progress() {
    let mut t = at(1.0, Request::default(), 8);
    press(&mut t, Button::Fn2);
    render(&mut t, "progress_empty");
    press(&mut t, Button::Fn2);
    press(&mut t, Button::Fn2);
    let now = satb::library::now();
    let mut level = 1.0f32;
    for i in 0..45u64 {
        let rating = [2, 3, 1, 3, 4, 2, 3, 5][(i % 8) as usize];
        let before = level;
        level = (level + [1.0, 0.6, 0.3, 0.0, -0.8][rating as usize - 1]).max(1.0);
        t.progress.entries.push(Entry {
            time: now - (45 - i) * 86_400 / 4,
            track: if i % 9 == 8 { "5".into() } else if i % 13 == 5 { "open".into() } else { "auto".into() },
            level: before,
            after: level,
            rating,
            key: (i % 9) as i8 - 4,
            minor: i % 4 == 0,
            meter: "4/4".into(),
            tempo: 72,
            bars: 8 + (i % 3) as u32 * 4,
            seconds: 35,
            tries: 1,
            ..Default::default()
        });
    }
    render(&mut t, "progress_1");
    press(&mut t, Button::Right);
    render(&mut t, "progress_2");
    press(&mut t, Button::Right);
    render(&mut t, "progress_3");
}

/// The music moves up a line as you read, and the picture is quick to draw.
#[test]
fn scrolling() {
    let synth = shared();
    let mut t = at(24.0, Request::default(), 7).with_synth(synth.clone());
    let mut c = Canvas::new(SCREEN_W, SCREEN_H);
    press(&mut t, Button::Start);
    let (mut frames, mut time) = (0, std::time::Duration::ZERO);
    while t.here() < t.piece.bars[8].start as f64 + 10.0 {
        seconds(&mut t, &synth, 0.1);
        let from = std::time::Instant::now();
        t.draw(&mut c);
        time += from.elapsed();
        frames += 1;
        if t.here() < t.piece.bars[8].start as f64 {
            std::thread::sleep(std::time::Duration::from_millis(4));
        }
    }
    println!("{:?} a picture", time / frames);
    for _ in 0..12 {
        std::thread::sleep(std::time::Duration::from_millis(35));
        t.draw(&mut c);
    }
    render(&mut t, "scrolled");
}

fn lesson(id: &str, step: usize, seed: u64) -> Trainer {
    let mut t = Trainer::new(Some(seed));
    t.prefs.place = Some((id.into(), step));
    t.new_piece();
    t
}

#[test]
fn course() {
    for (id, step, seed) in [("1.1", 1, 1), ("2.1", 2, 2), ("3.1", 3, 3), ("4.1", 4, 4), ("5.1", 5, 5), ("6.3", 5, 6), ("2.6", 5, 7), ("4.6", 5, 8), ("7.2", 4, 9), ("7.1", 2, 10), ("3.2", 5, 11), ("4.2", 4, 13)] {
        let mut t = lesson(id, step, seed);
        render(&mut t, &format!("course_{id}_{step}"));
    }
    // upbeat
    for seed in 0..60 {
        let mut t = lesson("4.3", 4, seed);
        if t.piece.pickup {
            render(&mut t, "upbeat");
            break;
        }
    }
    // bass, with tab
    for seed in 0..60 {
        let mut t = lesson("5.1", 5, seed);
        if !t.piece.bass.is_empty() {
            render(&mut t, "bass");
            press(&mut t, Button::Y);
            render(&mut t, "bass_tab");
            break;
        }
    }
    let synth = shared();
    let mut t = lesson("4.3", 4, 21).with_synth(synth.clone());
    t.prefs.look_ahead = true;
    press(&mut t, Button::Start);
    seconds(&mut t, &synth, 2.0);
    render(&mut t, "scan");
    press(&mut t, Button::Start);
    seconds(&mut t, &synth, 9.0);
    render(&mut t, "look_ahead");
    seconds(&mut t, &synth, 200.0);
    press(&mut t, Button::Start);
    render(&mut t, "course_rating");
    press(&mut t, Button::A);
    for _ in 0..13 {
        let at = t.lesson.unwrap();
        let next = at.moved(1);
        t.progress.entries.push(Entry {
            track: "course".into(),
            time: satb::library::now(),
            rating: 3,
            unit: sight::course::UNITS[at.unit].id.into(),
            step: at.step as u8 + 1,
            next_unit: sight::course::UNITS[next.unit].id.into(),
            next_step: next.step as u8 + 1,
            meter: "4/4".into(),
            tempo: 70,
            bars: 8,
            ..Default::default()
        });
        t.new_piece();
    }
    press(&mut t, Button::Fn2);
    render(&mut t, "course_map");
    t.prefs.text_zoom = 160;
    render(&mut t, "course_map_large");
    t.prefs.text_zoom = 100;
    press(&mut t, Button::Right);
    render(&mut t, "course_progress");
    press(&mut t, Button::Right);
    press(&mut t, Button::Right);
    render(&mut t, "course_list");
}

#[test]
fn marking() {
    let synth = shared();
    let mut t = lesson("4.3", 4, 21).with_synth(synth.clone());
    t.prefs.scan = 0;
    press(&mut t, Button::Start);
    seconds(&mut t, &synth, 200.0);
    assert!(t.marking);
    press(&mut t, Button::A);
    press(&mut t, Button::Right);
    press(&mut t, Button::Right);
    press(&mut t, Button::A);
    render(&mut t, "marking");
}

#[test]
fn today() {
    for zoom in [100, 160] {
        let mut t = lesson("2.3", 4, 3);
        t.prefs.text_zoom = zoom;
        let now = satb::library::now();
        // three weeks of reading, bad at dotted rhythms
        for i in 0..60u64 {
            let at = sight::course::Place::default().moved(i as i32 % 28);
            let facts = [("dotted", [4, 3]), ("pos:0", [8, 3]), ("rests", [4, 0]), ("eighths", [6, 1])];
            t.progress.entries.push(Entry {
                track: if i % 15 == 14 { "cold" } else { "course" }.into(),
                time: now - (60 - i) * 30_000,
                level: 1.0 + i as f32 / 40.0,
                rating: 3,
                bars: 8,
                right: 5 + i as u32 / 20,
                of: 8,
                marked: true,
                facts: facts.into_iter().map(|(k, v)| (k.to_string(), v)).collect(),
                unit: sight::course::UNITS[at.unit].id.into(),
                step: at.step as u8 + 1,
                next_unit: sight::course::UNITS[at.moved(1).unit].id.into(),
                next_step: at.moved(1).step as u8 + 1,
                meter: "4/4".into(),
                tempo: 90,
                ..Default::default()
            });
        }
        press(&mut t, Button::Select);
        t.today.items[0].done = true;
        press(&mut t, Button::Down);
        render(&mut t, &format!("today_{zoom}"));
        press(&mut t, Button::B);
        press(&mut t, Button::Fn2);
        for i in 0..6 {
            render(&mut t, &format!("stats{i}_{zoom}"));
            press(&mut t, Button::Right);
        }
        press(&mut t, Button::B);
        press(&mut t, Button::Fn1);
        render(&mut t, &format!("home_{zoom}"));
        press(&mut t, Button::B);
        for _ in 0..40 {
            press(&mut t, Button::X);
            t.message.clear();
            if t.aimed.is_some() {
                break;
            }
        }
        render(&mut t, &format!("aimed_{zoom}"));
    }
}

/// Pieces with something special: dynamics, endings, two moving voices, in all sizes.
#[test]
fn marks() {
    let find = |id: &str, step: usize, good: &dyn Fn(&sight::music::Piece) -> bool| {
        (0..400).map(|seed| lesson(id, step, seed)).find(|t| good(&t.piece)).unwrap_or_else(|| panic!("{id}"))
    };
    let mut t = find("8.1", 4, &|p| p.marks.sections.first().is_some_and(|s| s.endings && s.end == 8) && !p.marks.slurs.is_empty());
    render(&mut t, "marks_repeat");
    t.bar = 7;
    t.scroll_to_bar();
    render(&mut t, "marks_endings");
    let mut t = find("8.2", 5, &|p| p.bass.iter().filter(|n| n.pitches.is_empty()).count() > 1 && !p.marks.hairpins.is_empty());
    render(&mut t, "marks_voices");
    for zoom in [70, 160] {
        t.prefs.notation_zoom = zoom;
        render(&mut t, &format!("marks_voices_{zoom}"));
    }
    t.prefs.notation_zoom = 100;
    t.prefs.text_zoom = 160;
    render(&mut t, "marks_voices_text");
    t.prefs.text_zoom = 100;
    press(&mut t, Button::Y);
    render(&mut t, "marks_voices_tab");
    let mut t = find("8.5", 4, &|p| p.marks.fine.is_some());
    t.prefs.lines = 1;
    render(&mut t, "marks_one_line");
    t.prefs.lines = 2;
    t.bar = t.piece.bars.len() - 1;
    t.scroll_to_bar();
    render(&mut t, "marks_da_capo");
    // the start of a repeat is in sight before the music goes back to it
    let synth = shared();
    let mut t = find("8.1", 4, &|p| p.marks.sections.first().is_some_and(|s| s.start == 0 && s.end == 8) && p.meter.beats == 4).with_synth(synth.clone());
    t.prefs.scan = 0;
    press(&mut t, Button::Start);
    let bar = t.piece.meter.ticks() as f64;
    while t.here() < 8.0 * bar - 4.0 {
        seconds(&mut t, &synth, 0.05);
    }
    render(&mut t, "marks_before_jump");
    while t.here() > bar {
        seconds(&mut t, &synth, 0.05);
    }
    assert!(t.repeating());
    // what you play is hidden, with all its marks
    let synth = shared();
    let mut t = find("8.1", 4, &|p| !p.marks.hairpins.is_empty() && p.marks.hairpins[0].from < p.bars[1].start && !p.pickup).with_synth(synth.clone());
    t.prefs.look_ahead = true;
    t.prefs.scan = 0;
    press(&mut t, Button::Start);
    while t.here() < t.piece.bars[1].start as f64 + 3.0 {
        seconds(&mut t, &synth, 0.1);
    }
    render(&mut t, "marks_hidden");
}
