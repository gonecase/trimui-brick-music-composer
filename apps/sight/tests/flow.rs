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
