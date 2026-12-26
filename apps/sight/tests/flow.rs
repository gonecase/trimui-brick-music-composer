//! Uses the app through its buttons, with the synth driven by hand.

use brick_audio::{shared, SharedSynth};
use brick_core::{App, Button, Input};
use sight::app::Mode;
use sight::course::Place;
use sight::menu::Row;
use sight::progress::Entry;
use sight::Trainer;
use std::path::PathBuf;

fn press(t: &mut Trainer, b: Button) {
    t.input(Input::Press(b));
    t.input(Input::Release(b));
}

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sight-flow-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn trainer(d: &std::path::Path) -> (Trainer, SharedSynth) {
    let synth = shared();
    let mut t = Trainer::new(Some(5)).with_synth(synth.clone()).with_data(d.to_path_buf());
    t.prefs.mark = false;
    (t, synth)
}

/// In free practice, and without the time to look a piece over.
fn free(d: &std::path::Path) -> (Trainer, SharedSynth) {
    let (mut t, synth) = trainer(d);
    t.prefs.free = true;
    t.prefs.scan = 0;
    t.new_piece();
    t.message.clear();
    (t, synth)
}

/// Let the sound run until the app stops, at most two minutes; returns the seconds and loudest sample.
fn run_out(t: &mut Trainer, synth: &SharedSynth) -> (f32, f32) {
    let mut buf = vec![0.0f32; 4800 * 2];
    let mut peak = 0.0f32;
    for i in 0..2400 {
        synth.lock().unwrap().render(&mut buf);
        peak = buf.iter().fold(peak, |a, b| a.max(b.abs()));
        t.update();
        if t.run.is_none() {
            return (i as f32 / 10.0, peak);
        }
    }
    panic!("never ended");
}

#[test]
fn read_rate_and_come_back() {
    let d = dir("read");
    let (mut t, synth) = free(&d);
    assert_eq!(t.level, 1.0);
    let bars = t.piece.bars.len() as u32;
    press(&mut t, Button::Start);
    assert_eq!(t.run.unwrap().mode, Mode::Read);
    assert!(t.count_in().is_some(), "counts in first");
    let beats = (t.piece.total() / t.piece.meter.pulse() + t.piece.meter.ticks() / t.piece.meter.pulse()) as f32;
    let want = beats * 60.0 / t.tempo as f32;
    let (seconds, _) = run_out(&mut t, &synth);
    assert!((seconds - want).abs() < 0.5, "{seconds} s, not {want}");
    assert_eq!(t.rating, Some(2), "asks how it was");

    // very easy
    press(&mut t, Button::Up);
    press(&mut t, Button::Up);
    press(&mut t, Button::A);
    assert!(t.rating.is_none());
    assert!(t.level > 1.0);
    let level = t.level;
    let e = t.progress.entries.last().unwrap().clone();
    assert_eq!((e.rating, e.bars, e.tries), (1, bars, 1));
    assert!(e.seconds > 5);
    press(&mut t, Button::Menu);
    assert!(t.should_quit());

    let (t, _) = free(&d);
    assert_eq!(t.level, level, "the level is still there");
    assert_eq!(t.progress.pieces().count(), 1);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn silent_metronome_still_runs_to_the_end() {
    let d = dir("silent");
    let (mut t, synth) = free(&d);
    t.prefs.metronome.on = false;
    press(&mut t, Button::Start);
    run_out(&mut t, &synth);
    assert!(t.rating.is_some());
}

#[test]
fn listen_plays_and_does_not_ask() {
    let d = dir("listen");
    let (mut t, synth) = free(&d);
    t.prefs.metronome.on = false;
    press(&mut t, Button::Right);
    press(&mut t, Button::Right);
    assert_eq!(t.bar, 2);
    press(&mut t, Button::A);
    assert_eq!(t.here(), t.piece.bars[2].start as f64, "starts at the chosen bar");
    let (_, peak) = run_out(&mut t, &synth);
    assert!(peak > 0.02, "music is heard");
    assert!(t.rating.is_none() && t.tries == 0);
    // rating needs a read
    press(&mut t, Button::Select);
    assert!(t.rating.is_none());
}

#[test]
fn stopping_and_rating_by_hand() {
    let d = dir("stop");
    let (mut t, synth) = free(&d);
    press(&mut t, Button::Start);
    let mut buf = vec![0.0f32; 48_000 * 2];
    for _ in 0..10 {
        synth.lock().unwrap().render(&mut buf);
        t.update();
    }
    let piece = t.piece.clone();
    press(&mut t, Button::Down); // ignored
    assert!(t.run.is_some());
    press(&mut t, Button::Start);
    assert!(t.run.is_none() && t.rating.is_none());
    press(&mut t, Button::Select);
    assert_eq!(t.rating, Some(2));
    press(&mut t, Button::B);
    assert_eq!(t.piece, piece, "same piece, not rated");
    assert!(t.progress.entries.is_empty());
    press(&mut t, Button::Select);
    for _ in 0..5 {
        press(&mut t, Button::Down);
    }
    press(&mut t, Button::A);
    let e = t.progress.entries.last().unwrap();
    assert_eq!(e.rating, 5);
    assert!(e.bars >= 1 && e.bars < 8, "{}", e.bars);
    assert_eq!(t.level, 1.0, "never below 1");
}

#[test]
fn positions_have_their_own_level() {
    let d = dir("position");
    let (mut t, _) = free(&d);
    t.prefs.tab = false;
    // level 6 through the menu: Free practice, Level
    press(&mut t, Button::Fn1);
    while !matches!(t.menu.unwrap().row(), Row::Page(sight::menu::Page::Practice)) {
        press(&mut t, Button::Down);
    }
    press(&mut t, Button::A);
    for _ in 0..5 {
        press(&mut t, Button::Right);
    }
    press(&mut t, Button::Fn1);
    assert_eq!(t.level, 6.0);
    assert_eq!(t.progress.entries.len(), 1, "five steps are one change");
    assert_eq!(t.progress.pieces().count(), 0, "and not a piece");

    press(&mut t, Button::R1);
    press(&mut t, Button::R1);
    assert_eq!(t.prefs.request.position, Some(1));
    assert!(t.level > 1.0 && t.level < 6.0, "a new position starts a bit easier: {}", t.level);
    for _ in 0..4 {
        press(&mut t, Button::R1);
    }
    assert_eq!(t.prefs.request.position, Some(5));
    for b in &t.piece.bars {
        assert_eq!(b.position, 5);
    }
    for p in t.piece.notes.iter().flat_map(|n| &n.pitches) {
        assert!((4..=9).contains(&p.fret), "fret {} is out of position V", p.fret);
    }
    for _ in 0..6 {
        press(&mut t, Button::L1);
    }
    assert_eq!(t.prefs.request.position, None);
    assert_eq!(t.level, 6.0);
}

#[test]
fn bad_preferences_keep_the_history() {
    let d = dir("bad");
    let (mut t, synth) = free(&d);
    press(&mut t, Button::Start);
    run_out(&mut t, &synth);
    press(&mut t, Button::A);
    let level = t.level;
    std::fs::write(d.join("prefs.json"), "{ not json").unwrap();
    let (t, _) = free(&d);
    assert_eq!(t.level, level);
    assert!(d.join("prefs.json.old").exists());
    // preferences of an older version, without most fields
    std::fs::write(d.join("prefs.json"), r#"{"tab": true, "request": {"position": 3}, "newer": 1}"#).unwrap();
    let (t, _) = free(&d);
    assert!(t.prefs.tab);
    assert_eq!(t.prefs.request.position, Some(3));
    assert_eq!(t.prefs.lines, 2);
}

#[test]
fn learn_mode_explains_before_quitting() {
    let d = dir("learn");
    let (mut t, _) = free(&d);
    t.prefs.learn = true;
    press(&mut t, Button::Menu);
    assert!(!t.should_quit());
    assert!(t.callout.as_ref().unwrap().1.contains("again"));
    press(&mut t, Button::Menu);
    assert!(t.should_quit());
}

/// Any buttons in any order: no crash, and drawing always works.
#[test]
fn random_buttons() {
    use Button::*;
    let d = dir("random");
    let (mut t, synth) = free(&d);
    let mut rng = satb::names::Rng::new(9);
    let all = [Up, Down, Left, Right, A, B, X, Y, L1, R1, L2, R2, Start, Select, Fn1, Fn2, Right, Down, A];
    let mut c = brick_core::Canvas::new(brick_core::SCREEN_W, brick_core::SCREEN_H);
    let mut buf = vec![0.0f32; 9600];
    for i in 0..1500 {
        press(&mut t, all[rng.below(all.len() as u64) as usize]);
        synth.lock().unwrap().render(&mut buf);
        t.update();
        if i % 5 == 0 {
            t.draw(&mut c);
        }
    }
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn the_course_leads_through_its_steps() {
    let d = dir("course");
    let (mut t, synth) = trainer(&d);
    let at = |unit, step| Some(Place { unit, step });
    assert_eq!(t.lesson, at(0, 0), "a new user starts in the course");
    assert!(!t.tab, "the tab is off until it is asked for");
    press(&mut t, Button::Y);
    assert!(t.tab);
    press(&mut t, Button::Y);
    press(&mut t, Button::X);
    assert!(!t.tab, "and stays off with new music");
    press(&mut t, Button::Start);
    assert_eq!(t.scanning(), Some(10));
    press(&mut t, Button::Start);
    assert!(t.scanning().is_none() && t.count_in().is_some(), "Start again counts in at once");
    assert_eq!(t.tries, 1);
    run_out(&mut t, &synth);
    press(&mut t, Button::A); // just right
    assert_eq!(t.lesson, at(0, 1));
    assert!(t.piece.rhythm && !t.tab);
    let (_, peak) = {
        press(&mut t, Button::A);
        run_out(&mut t, &synth)
    };
    assert!(peak > 0.02, "a rhythm sounds too");
    press(&mut t, Button::Start);
    run_out(&mut t, &synth);
    press(&mut t, Button::Down);
    press(&mut t, Button::Down);
    press(&mut t, Button::A); // too hard
    assert_eq!(t.lesson, at(0, 0), "one step back");
    // by hand, to the last step of the unit, and on
    for _ in 0..4 {
        press(&mut t, Button::R1);
    }
    assert_eq!(t.lesson, at(0, 4));
    t.save();
    let (mut t, synth) = trainer(&d);
    assert_eq!(t.lesson, at(0, 4), "a place chosen by hand is kept");
    press(&mut t, Button::Start);
    run_out(&mut t, &synth);
    press(&mut t, Button::A);
    assert_eq!(t.lesson, at(1, 0));
    assert!(t.message.starts_with("Unit 1.2"), "{}", t.message);

    // losing the preferences does not lose the place
    std::fs::remove_file(d.join("prefs.json")).unwrap();
    let (mut t, _) = trainer(&d);
    assert_eq!(t.lesson, at(1, 0));
    assert!(t.progress.tracks().is_empty(), "the course does not touch the levels");
    // a setting of free practice switches to it, and back
    press(&mut t, Button::Fn1);
    press(&mut t, Button::Down); // Mode
    press(&mut t, Button::Right);
    press(&mut t, Button::Fn1);
    assert!(t.lesson.is_none() && t.prefs.free);
    press(&mut t, Button::Fn1);
    press(&mut t, Button::Right);
    press(&mut t, Button::Fn1);
    assert_eq!(t.lesson, at(1, 0));
}

#[test]
fn history_of_the_first_version_still_works() {
    let d = dir("old");
    std::fs::create_dir_all(&d).unwrap();
    let old = r#"{"time":1766700000,"track":"5","level":6.0,"after":7.0,"rating":2,"key":1,"minor":false,"meter":"4/4","tempo":66,"key_changes":false,"positions":[5],"bars":8,"seconds":30,"tries":1}"#;
    std::fs::write(d.join("history.jsonl"), format!("{old}\n")).unwrap();
    std::fs::write(d.join("prefs.json"), r#"{"request":{"position":5},"tab":false}"#).unwrap();
    let (mut t, _) = trainer(&d);
    assert!(t.lesson.is_some());
    assert_eq!(t.progress.pieces().count(), 1);
    t.prefs.free = true;
    t.new_piece();
    assert_eq!(t.level, 7.0);
}

#[test]
fn look_ahead_hides_what_you_play() {
    let d = dir("ahead");
    let (mut t, synth) = free(&d);
    t.prefs.look_ahead = true;
    press(&mut t, Button::Start);
    assert!(!t.hidden(0), "not in the count-in");
    let mut buf = vec![0.0f32; 4800 * 2];
    while t.here() < t.piece.bars[1].start as f64 + 1.0 {
        synth.lock().unwrap().render(&mut buf);
        t.update();
    }
    assert!(!t.hidden(0) && t.hidden(1) && !t.hidden(2), "only the bar that plays");
    press(&mut t, Button::Start);
    assert!(!t.hidden(1));
}

#[test]
fn new_music_at_any_time() {
    let d = dir("new_music");
    let (mut t, synth) = trainer(&d);
    press(&mut t, Button::R1);
    press(&mut t, Button::R1);
    let place = t.lesson;
    press(&mut t, Button::Start);
    let mut buf = vec![0.0f32; 48000 * 2 * 4];
    synth.lock().unwrap().render(&mut buf);
    t.update();
    assert_eq!(t.scanning(), Some(6));
    let before = t.piece.clone();
    press(&mut t, Button::X);
    assert_ne!(t.piece, before);
    assert_eq!((t.scanning(), t.tries), (Some(10), 1), "the time to look starts again");
    // while reading: other music, and stop
    press(&mut t, Button::Start);
    let before = t.piece.clone();
    press(&mut t, Button::X);
    assert!(t.piece != before && t.run.is_none() && t.tries == 0);
    // instead of rating
    press(&mut t, Button::Start);
    run_out(&mut t, &synth);
    let before = t.piece.clone();
    press(&mut t, Button::Select);
    assert!(t.piece != before && t.rating.is_none());
    assert_eq!((t.lesson, t.progress.pieces().count()), (place, 0));
}

#[test]
fn suggested_tempo_is_always_in_the_menu() {
    let d = dir("tempo");
    let (mut t, _) = trainer(&d);
    let suggested = t.tempo;
    press(&mut t, Button::R2);
    assert_eq!(t.value(Row::Tempo), format!("{} for this music", suggested + 4));
    assert_eq!(t.value(Row::Suggested), suggested.to_string());
    press(&mut t, Button::Fn1);
    while !matches!(t.menu.unwrap().row(), Row::Page(sight::menu::Page::Reading)) {
        press(&mut t, Button::Down);
    }
    press(&mut t, Button::A); // Reading
    press(&mut t, Button::Right);
    assert_eq!((t.tempo, t.prefs.tempo), (suggested + 6, Some(suggested + 6)));
    assert_eq!(t.value(Row::Suggested), suggested.to_string());
    press(&mut t, Button::Down);
    press(&mut t, Button::A);
    assert_eq!((t.tempo, t.prefs.tempo), (suggested, None));
}

#[test]
fn same_music_in_another_position() {
    let d = dir("moved");
    let (mut t, synth) = trainer(&d);
    for _ in 0..2 {
        press(&mut t, Button::R1);
    }
    let before = t.piece.clone();
    press(&mut t, Button::Start);
    run_out(&mut t, &synth);
    press(&mut t, Button::Y);
    assert!(t.rating.is_none() && t.lesson.is_some());
    assert_ne!(t.piece.bars[0].position, before.bars[0].position, "{}", t.message);
    let steps = |p: &sight::music::Piece| p.notes.iter().map(|n| n.pitches[0].step.rem_euclid(7)).collect::<Vec<_>>();
    assert_eq!(steps(&t.piece), steps(&before));
    // it can still be rated
    press(&mut t, Button::Select);
    assert_eq!(t.rating, Some(2));
}

#[test]
fn missed_bars_go_to_the_history() {
    let d = dir("missed");
    let (mut t, synth) = trainer(&d);
    t.prefs.mark = true;
    t.prefs.scan = 0;
    press(&mut t, Button::R1);
    press(&mut t, Button::R1); // pitches
    t.message.clear();
    press(&mut t, Button::Right);
    press(&mut t, Button::Start); // from bar 2
    run_out(&mut t, &synth);
    assert!(t.marking && t.rating.is_none());
    assert_eq!(t.bar, 1, "starts at the first bar that was read");
    press(&mut t, Button::A);
    press(&mut t, Button::Right);
    press(&mut t, Button::X);
    let (heard, peak) = run_out(&mut t, &synth);
    assert!(t.marking && t.bar == 2 && peak > 0.02, "hears one bar and goes on");
    assert!(heard < 6.0, "{heard} s");
    for _ in 0..2 {
        press(&mut t, Button::Left);
    }
    press(&mut t, Button::A);
    assert!(!t.missed[0], "bar 1 was not read");
    press(&mut t, Button::Start);
    assert_eq!(t.rating, Some(2));
    press(&mut t, Button::A);
    let (t, _) = trainer(&d);
    let e = t.progress.entries.last().unwrap();
    assert!(e.marked);
    assert_eq!(e.missed, [1]);
    assert_eq!(e.facts["pos:0"], [7, 1]);
}

#[test]
fn today_leads_through_its_list() {
    let d = dir("today");
    let (mut t, synth) = trainer(&d);
    t.prefs.scan = 0;
    let place = t.lesson;
    press(&mut t, Button::Select);
    assert_eq!(t.today.row, Some(0));
    let n = t.today.items.len();
    assert!(n >= 2, "{n}");
    // everything but the drills
    for _ in 0..n {
        let Some(i) = t.today.items.iter().position(|i| !i.done && !matches!(i.task, sight::coach::Task::Flash(_))) else { break };
        t.today.row = Some(i);
        let task = t.today.items[i].task;
        press(&mut t, Button::A);
        assert_eq!(t.task, Some(task));
        press(&mut t, Button::Start);
        run_out(&mut t, &synth);
        press(&mut t, Button::A);
        assert!(t.today.items[i].done && t.task.is_none());
        assert_eq!(t.progress.entries.last().unwrap().track, task.track().unwrap());
    }
    // only the lesson of the course moved the place
    t.today.row = None;
    assert_eq!(t.current_place(), place.unwrap().moved(1));
    assert!(t.progress.tracks().is_empty());
}

#[test]
fn cold_read_has_one_try() {
    let d = dir("cold");
    let (mut t, synth) = trainer(&d);
    t.prefs.scan = 0;
    let open = |t: &mut Trainer| {
        press(t, Button::Fn1);
        while !matches!(t.menu.unwrap().row(), Row::Page(sight::menu::Page::Drills)) {
            press(t, Button::Down);
        }
        press(t, Button::A);
        while t.menu.unwrap().row() != Row::Cold {
            press(t, Button::Down);
        }
        press(t, Button::A);
    };
    open(&mut t);
    assert!(t.cold.is_none() && t.menu.is_some(), "read a few pieces first");
    press(&mut t, Button::Fn1);
    for _ in 0..12 {
        t.progress.add(Entry { track: "course".into(), unit: "1.1".into(), step: 4, next_unit: "1.1".into(), next_step: 5, rating: 3, bars: 8, time: 1_700_000_000, ..Default::default() });
    }
    let place = t.current_place();
    open(&mut t);
    assert!(t.cold.is_some() && t.menu.is_none());
    let piece = t.piece.clone();
    for b in [Button::A, Button::X, Button::R1, Button::R2, Button::Right] {
        press(&mut t, b);
        assert!(t.run.is_none() && t.piece == piece, "{b:?} does nothing");
    }
    press(&mut t, Button::Start);
    let (_, peak) = run_out(&mut t, &synth);
    assert!(peak > 0.0, "the click is heard");
    assert!(t.marking, "always marked");
    press(&mut t, Button::B);
    assert!(t.marking);
    press(&mut t, Button::A);
    press(&mut t, Button::Start);
    let e = t.progress.entries.last().unwrap();
    assert_eq!((e.track.as_str(), e.of - e.right), ("cold", 1));
    assert!(t.cold.is_none() && t.stats.is_some() && t.rating.is_none());
    press(&mut t, Button::B);
    assert_eq!(t.current_place(), place);
    // started and left before a bar was read: nothing is counted
    let n = t.progress.entries.len();
    open(&mut t);
    press(&mut t, Button::Start);
    press(&mut t, Button::Start);
    assert!(t.cold.is_some() && t.run.is_none() && !t.marking);
    press(&mut t, Button::B);
    assert!(t.cold.is_none());
    assert_eq!(t.progress.entries.len(), n);
}

#[test]
fn drills_from_the_menu_and_from_today() {
    let d = dir("drill");
    let (mut t, synth) = trainer(&d);
    let round = |t: &mut Trainer| {
        let start = std::time::Instant::now();
        // answers only count a moment after the screen changed
        while t.progress.entries.last().is_none_or(|e| e.track != "drill") {
            press(t, Button::A);
            std::thread::sleep(std::time::Duration::from_millis(20));
            t.update();
            assert!(start.elapsed().as_secs() < 60, "never ended");
        }
    };
    press(&mut t, Button::Select);
    let Some(i) = t.today.items.iter().position(|i| matches!(i.task, sight::coach::Task::Flash(_))) else { panic!("a warm-up") };
    t.today.row = Some(i);
    press(&mut t, Button::A);
    assert!(t.drill.is_some());
    round(&mut t);
    let e = t.progress.entries.last().unwrap();
    assert_eq!((e.right, e.of, e.unit.as_str(), e.rating), (12, 12, "find", 0));
    std::thread::sleep(std::time::Duration::from_millis(300));
    t.update();
    press(&mut t, Button::B);
    assert!(t.drill.is_none(), "{:?}", t.drill.as_ref().map(|d| d.phase()));
    assert!(t.today.items[i].done);
    assert!(t.today.row.is_some(), "back to the list");
    press(&mut t, Button::B);
    assert_eq!(t.current_place(), Place::default());
    // the course goes on as before, and the drill does not count as a piece
    assert_eq!(t.progress.pieces().count(), 0);
    press(&mut t, Button::Fn1);
    assert_eq!(t.value(Row::Drill(sight::drills::Kind::Find)), "last time 12 of 12");
    while !matches!(t.menu.unwrap().row(), Row::Page(sight::menu::Page::Drills)) {
        press(&mut t, Button::Down);
    }
    press(&mut t, Button::A);
    for _ in 0..3 {
        press(&mut t, Button::Down);
    }
    press(&mut t, Button::A);
    let drill = t.drill.as_ref().unwrap();
    assert_eq!(drill.kind, sight::drills::Kind::Hear);
    // Menu leaves the drill, not the app
    press(&mut t, Button::Menu);
    assert!(t.drill.is_none() && !t.should_quit());
    let mut buf = vec![0.0f32; 4800];
    synth.lock().unwrap().render(&mut buf);
}

/// A piece of the course with something special in it.
fn lesson(d: &std::path::Path, id: &str, good: impl Fn(&sight::music::Piece) -> bool) -> (Trainer, SharedSynth) {
    let (mut t, synth) = trainer(d);
    t.prefs.scan = 0;
    t.prefs.metronome.on = false;
    t.prefs.place = Some((id.into(), 4));
    for _ in 0..500 {
        t.new_piece();
        if good(&t.piece) {
            t.message.clear();
            return (t, synth);
        }
    }
    panic!("no such piece in {id}");
}

/// Written bars that are passed until the app stops, and the seconds from the first one.
fn walk(t: &mut Trainer, synth: &SharedSynth) -> (Vec<usize>, f32) {
    let mut buf = vec![0.0f32; 480 * 2];
    let (mut bars, mut n) = (Vec::new(), 0);
    let mut last = f64::MAX;
    for _ in 0..40_000 {
        synth.lock().unwrap().render(&mut buf);
        t.update();
        if t.run.is_none() {
            return (bars, n as f32 / 100.0);
        }
        if t.count_in().is_some() {
            continue;
        }
        n += 1;
        let here = t.here();
        let bar = t.piece.bar_at(here as u32);
        // a new bar, or the same one from its start
        if bars.last() != Some(&bar) || here < last {
            bars.push(bar);
        }
        last = here;
    }
    panic!("never ended");
}

#[test]
fn repeats_are_played_and_counted() {
    let d = dir("repeats");
    let ways: [&dyn Fn(&sight::music::Piece) -> bool; 3] = [
        &|p| p.marks.sections.iter().any(|s| s.endings) && p.marks.rit.is_none(),
        &|p| p.marks.fine.is_some() && p.marks.rit.is_none(),
        &|p| p.pickup && p.marks.sections.len() > 1 && p.marks.rit.is_none(),
    ];
    for (i, way) in ways.into_iter().enumerate() {
        let (mut t, synth) = lesson(&d, if i == 1 { "8.5" } else { "8.1" }, way);
        let order = t.piece.order();
        assert!(order.len() > t.piece.bars.len());
        let bar_seconds = t.piece.meter.ticks() as f32 / t.piece.meter.pulse() as f32 * 60.0 / t.tempo as f32;
        press(&mut t, Button::Start);
        let (bars, seconds) = walk(&mut t, &synth);
        assert_eq!(bars, order);
        assert!((seconds - bar_seconds * order.len() as f32).abs() < 0.1, "{seconds}");
        assert!(t.read.iter().all(|&r| r) && t.read.len() == t.piece.bars.len());
        press(&mut t, Button::A);
        let e = t.progress.entries.last().unwrap();
        assert_eq!((e.bars as usize, e.missed.len()), (order.len(), 0));
        assert!((e.seconds as f32 - seconds).abs() < 1.0);
    }
}

#[test]
fn repeats_from_a_chosen_bar() {
    let d = dir("repeat_from");
    let (mut t, synth) = lesson(&d, "8.1", |p| p.marks.sections.first().is_some_and(|s| s.endings && s.end == 8 && s.start == 0));
    let order = t.piece.order();
    for _ in 0..5 {
        press(&mut t, Button::Right);
    }
    press(&mut t, Button::A);
    assert_eq!(t.here(), t.piece.bars[5].start as f64);
    assert_eq!(walk(&mut t, &synth).0, order[5..]);
    // stop in the second pass: what was passed is read
    for _ in 0..7 {
        press(&mut t, Button::Right);
    }
    press(&mut t, Button::Start);
    let mut buf = vec![0.0f32; 4800];
    while !(t.repeating() && t.here() > t.piece.bars[2].start as f64 + 2.0) {
        synth.lock().unwrap().render(&mut buf);
        t.update();
    }
    press(&mut t, Button::Start);
    let read: Vec<usize> = (0..t.read.len()).filter(|&b| t.read[b]).collect();
    assert_eq!(read, [0, 1, 7], "from the first ending back to the start");
    // one bar by itself: the second ending
    t.prefs.mark = true;
    t.bar = 8;
    t.read[8] = true;
    press(&mut t, Button::Select);
    assert!(t.marking);
    t.bar = 8;
    press(&mut t, Button::X);
    let (bars, seconds) = walk(&mut t, &synth);
    assert_eq!(bars, [8]);
    assert!(seconds < 5.0 && t.marking && t.bar == 8);
}

#[test]
fn look_ahead_follows_a_repeat() {
    let d = dir("repeat_ahead");
    let (mut t, synth) = lesson(&d, "8.1", |p| p.marks.sections.first().is_some_and(|s| s.start == 0 && s.end == 4) && p.marks.sections[0].endings);
    t.prefs.look_ahead = true;
    t.bar = 3;
    press(&mut t, Button::Start);
    let mut buf = vec![0.0f32; 960];
    let mut seen = Vec::new();
    while t.run.is_some() {
        synth.lock().unwrap().render(&mut buf);
        t.update();
        let hidden: Vec<usize> = (0..t.piece.bars.len()).filter(|&b| t.hidden(b)).collect();
        assert!(hidden.len() < 2);
        if !hidden.is_empty() && seen.last() != Some(&hidden[0]) {
            seen.push(hidden[0]);
        }
    }
    assert_eq!(seen, t.piece.order()[3..]);
}

/// Loudest sample in each part of a run; every part is `ms` long.
fn levels(t: &mut Trainer, synth: &SharedSynth, ms: usize) -> Vec<f32> {
    let mut out = Vec::new();
    let mut buf = vec![0.0f32; 96 * ms];
    while t.run.is_some() {
        synth.lock().unwrap().render(&mut buf);
        out.push(buf.iter().fold(0.0f32, |a, b| a.max(b.abs())));
        t.update();
    }
    out
}

/// Sixteen quarter notes on one pitch.
fn plain(t: &mut Trainer) {
    use sight::music::{Bar, Note, Piece, Pitch};
    let p = Pitch { step: 5, alter: 0, midi: 69, string: 5, fret: 5 };
    let notes = (0..16).map(|i| Note { start: i * 12, ticks: 12, pitches: vec![p], tied: false, triplet: false }).collect();
    let bars = (0..4).map(|b| Bar { start: b * 48, key: 0, minor: false, position: 5 }).collect();
    t.piece = Piece { bars, notes, ..Default::default() };
    (t.read, t.missed) = (vec![false; 4], vec![false; 4]);
    t.tempo = 60;
    t.prefs.metronome.on = false;
    t.prefs.guitar = false;
}

#[test]
fn dynamics_and_articulation_are_heard() {
    use sight::music::{Hairpin, Loud, Touch};
    let d = dir("heard");
    let (mut t, synth) = free(&d);
    plain(&mut t);
    press(&mut t, Button::A);
    let even = levels(&mut t, &synth, 100);
    plain(&mut t);
    let m = &mut t.piece.marks;
    m.dynamics = vec![(0, Loud::P), (48, Loud::F), (144, Loud::P)];
    m.hairpins = vec![Hairpin { from: 96, to: 144, start: Loud::F, end: Loud::P }];
    m.touches = vec![(12, Touch::Staccato), (24, Touch::Accent), (36, Touch::Tenuto)];
    m.slurs = vec![(156, 168)];
    press(&mut t, Button::A);
    let marked = levels(&mut t, &synth, 100);
    // tenths of a second of a note that starts at a second
    let peak = |v: &[f32], s: usize| v[s * 10 + 1..s * 10 + 4].iter().fold(0.0f32, |a, &b| a.max(b));
    assert!((peak(&even, 0) - peak(&even, 4)).abs() < 0.01, "even without marks");
    assert!(peak(&marked, 4) > 2.0 * peak(&marked, 0), "f and p");
    assert!(peak(&marked, 2) > 1.25 * peak(&marked, 0), "an accent");
    let fall: Vec<f32> = (8..13).map(|s| peak(&marked, s)).collect();
    assert!(fall.windows(2).all(|w| w[1] < w[0] * 0.95), "softer little by little: {fall:?}");
    // a staccato note is silent in its second half, a plain one is not
    assert!(marked[17] < 0.01 && marked[7] > 0.02, "{} {}", marked[17], marked[7]);
    assert!(peak(&marked, 14) < 0.9 * peak(&marked, 13), "the left hand plays softer");
}

#[test]
fn clicks_line_and_music_slow_down_together() {
    let d = dir("rit");
    let (mut t, synth) = free(&d);
    plain(&mut t);
    press(&mut t, Button::A);
    let even = levels(&mut t, &synth, 100).len();
    plain(&mut t);
    t.piece.marks.rit = Some(96);
    press(&mut t, Button::A);
    let slow = levels(&mut t, &synth, 100).len();
    // eight beats that get up to 1.6 times as long
    assert!((slow as i32 - even as i32 - 24).abs() <= 2, "{even} {slow}");
    // every click comes when the line is on a beat
    plain(&mut t);
    t.piece.marks.rit = Some(96);
    t.prefs.metronome.on = true;
    press(&mut t, Button::Start);
    let mut buf = vec![0.0f32; 960];
    let (mut quiet, mut beats) = (true, Vec::new());
    while t.run.is_some() {
        let before = t.here();
        synth.lock().unwrap().render(&mut buf);
        let loud = buf.iter().any(|x| x.abs() > 0.02);
        t.update();
        if loud && quiet && t.run.is_some() && t.count_in().is_none() {
            beats.push((before + t.here()) / 2.0);
        }
        quiet = !loud;
    }
    assert_eq!(beats.len(), 16, "{beats:?}");
    for (i, b) in beats.iter().enumerate() {
        assert!((b - i as f64 * 12.0).abs() < 0.3, "click {i} at {b}");
    }
}

#[test]
fn empty_bars_and_the_next_bar_too() {
    let d = dir("gaps");
    let (mut t, synth) = trainer(&d);
    t.prefs.scan = 0;
    t.prefs.gaps = true;
    t.prefs.mark = true;
    for _ in 0..3 {
        press(&mut t, Button::R1);
    }
    let empty: Vec<bool> = (0..t.piece.bars.len()).map(|b| t.hidden(b)).collect();
    assert!(!empty.contains(&true), "seen before you play");
    press(&mut t, Button::Start);
    t.update();
    let gone: Vec<usize> = (0..t.piece.bars.len()).filter(|&b| t.hidden(b)).collect();
    assert!(!gone.is_empty() && !gone.contains(&0), "{gone:?}");
    run_out(&mut t, &synth);
    assert!(t.marking);
    for b in 0..t.piece.bars.len() {
        assert!(!t.hidden(b));
        assert_eq!(t.read[b], !gone.contains(&b), "an empty bar does not count");
    }

    let (mut t, synth) = free(&dir("next"));
    (t.prefs.look_ahead, t.prefs.look_next) = (true, true);
    press(&mut t, Button::Start);
    let mut buf = vec![0.0f32; 4800 * 2];
    while t.here() < t.piece.bars[1].start as f64 + 1.0 {
        synth.lock().unwrap().render(&mut buf);
        t.update();
    }
    let hidden: Vec<usize> = (0..t.piece.bars.len()).filter(|&b| t.hidden(b)).collect();
    assert_eq!(hidden, [1, 2]);
}

/// Read the whole piece without rating it.
fn read(t: &mut Trainer, synth: &SharedSynth) {
    press(t, Button::Start);
    run_out(t, synth);
}

#[test]
fn what_you_read_is_what_is_kept() {
    let d = dir("moved");
    let (mut t, synth) = trainer(&d);
    t.prefs.scan = 0;
    t.prefs.mark = true;
    for _ in 0..3 {
        press(&mut t, Button::R1);
    }
    let (old, bars) = (t.piece.bars[0].position, t.piece.bars.len() as u32);
    let tempo = t.tempo;
    read(&mut t, &synth);
    for _ in 0..4 {
        press(&mut t, Button::A);
        press(&mut t, Button::Right);
    }
    press(&mut t, Button::Start);
    // a new tempo and a new position, but nothing read there
    press(&mut t, Button::Y);
    assert_ne!(t.piece.bars[0].position, old);
    press(&mut t, Button::R2);
    assert_ne!(t.tempo, tempo);
    press(&mut t, Button::Select);
    press(&mut t, Button::A);
    let e = t.progress.entries.last().unwrap();
    assert_eq!((e.tempo, &e.positions, e.marked), (tempo, &vec![old], true));
    assert_eq!(e.facts[&format!("pos:{old}")], [bars, 4]);
    assert_eq!(e.facts.keys().filter(|k| k.starts_with("pos:")).count(), 1);
}

#[test]
fn a_test_is_fair() {
    let d = dir("fair");
    let (mut t, _synth) = trainer(&d);
    t.prefs.tab = true;
    t.prefs.learn = true;
    t.prefs.scan = 10;
    for _ in 0..12 {
        t.progress.add(Entry { track: "course".into(), unit: "1.1".into(), step: 4, next_unit: "1.1".into(), next_step: 5, rating: 3, bars: 8, time: 1_700_000_000, ..Default::default() });
    }
    press(&mut t, Button::Fn1);
    while !matches!(t.menu.unwrap().row(), Row::Page(sight::menu::Page::Drills)) {
        press(&mut t, Button::Down);
    }
    press(&mut t, Button::A);
    while t.menu.unwrap().row() != Row::Cold {
        press(&mut t, Button::Down);
    }
    press(&mut t, Button::A);
    assert!(t.cold.is_some() && !t.tab);
    let piece = t.piece.clone();
    press(&mut t, Button::Start);
    assert!(t.scanning().is_some());
    press(&mut t, Button::X);
    assert!(t.piece == piece, "no other music");
    press(&mut t, Button::Menu);
    assert!(t.cold.is_some() && !t.should_quit());
    press(&mut t, Button::Start);
    press(&mut t, Button::Start);
    press(&mut t, Button::Menu);
    assert!(t.cold.is_none() && !t.should_quit(), "Menu leaves the test at once");
}

#[test]
fn today_stays_right() {
    let d = dir("stale");
    let (mut t, synth) = trainer(&d);
    t.prefs.scan = 0;
    use sight::coach::Task;
    for i in 0..12u64 {
        let id = |n: u64| (["1.1", "1.2", "1.3"][n as usize / 5].to_string(), (n % 5) as u8 + 1);
        let ((unit, step), (next_unit, next_step)) = (id(i), id(i + 1));
        let time = satb::library::now() - (20 - i) * 86_400;
        t.progress.add(Entry { track: "course".into(), unit, step, next_unit, next_step, rating: 3, bars: 8, time, ..Default::default() });
    }
    t.new_piece();
    let course = |t: &Trainer| t.today.items.iter().position(|i| matches!(i.task, Task::Course(_))).unwrap();
    press(&mut t, Button::Select);
    press(&mut t, Button::B);
    read(&mut t, &synth);
    press(&mut t, Button::A);
    press(&mut t, Button::Select);
    let i = course(&t);
    assert_eq!(t.today.items[i].task, Task::Course(t.current_place()));
    // leaving a task for the warm-up takes its music away too
    let other = t.today.items.iter().position(|i| !matches!(i.task, Task::Course(_) | Task::Flash(_))).expect("more than the course");
    t.today.row = Some(other);
    press(&mut t, Button::A);
    assert!(t.task.is_some());
    press(&mut t, Button::Select);
    t.today.row = t.today.items.iter().position(|i| matches!(i.task, Task::Flash(_)));
    press(&mut t, Button::A);
    press(&mut t, Button::Menu);
    assert!(t.drill.is_none() && t.task.is_none());
    assert_eq!(t.lesson, Some(t.current_place()));
    read(&mut t, &synth);
    press(&mut t, Button::A);
    assert_eq!(t.progress.entries.last().unwrap().track, "course");
}

#[test]
fn stopped_before_the_first_note_is_no_try() {
    let d = dir("notry");
    let (mut t, _synth) = trainer(&d);
    t.prefs.scan = 10;
    press(&mut t, Button::Start);
    assert!(t.scanning().is_some());
    press(&mut t, Button::B);
    assert_eq!(t.tries, 0);
    press(&mut t, Button::Select);
    assert!(t.rating.is_none() && t.today.row.is_some());
}

#[test]
fn a_history_that_cannot_be_written_is_reported() {
    let d = dir("readonly");
    let (mut t, synth) = trainer(&d);
    t.prefs.scan = 0;
    let file = d.join("history.jsonl");
    let _ = std::fs::remove_file(&file);
    std::fs::create_dir_all(&file).unwrap(); // a folder in its place
    press(&mut t, Button::Select);
    t.today.row = t.today.items.iter().position(|i| matches!(i.task, sight::coach::Task::Course(_)));
    press(&mut t, Button::A);
    read(&mut t, &synth);
    press(&mut t, Button::A);
    assert!(t.message.contains("Could not write") && t.today.row.is_none(), "{}", t.message);
}

#[test]
fn the_bar_you_start_from_is_never_empty() {
    let d = dir("startgap");
    let (mut t, _synth) = trainer(&d);
    t.prefs.scan = 0;
    t.prefs.gaps = true;
    t.bar = t.piece.bars.len() - 3;
    let bar = t.bar;
    for _ in 0..100 {
        press(&mut t, Button::Start);
        assert!(!t.blank[bar] && !t.blank[bar + 1]);
        press(&mut t, Button::B);
        t.bar = bar;
    }
}

#[test]
fn exit_in_the_menu_closes_the_app() {
    let mut t = Trainer::new(None);
    press(&mut t, Button::Fn1);
    while t.menu.unwrap().row() != sight::menu::Row::Exit {
        press(&mut t, Button::Down);
    }
    press(&mut t, Button::Left);
    press(&mut t, Button::Right);
    assert!(!t.should_quit(), "only A closes it");
    press(&mut t, Button::A);
    assert!(t.should_quit());
}
