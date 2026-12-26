//! Rhythm phrase: writing, slow and fast blocks, sound, pictures.

mod common;
use brick_core::Button::{self, *};
use brick_core::{App as _, Input};
use common::*;
use metronome::app::{Menu, MenuPage, Mode};
use metronome::page::{Feature, Page};
use metronome::phrase::note::{beat, total, Note, BEAT};
use metronome::practice::{Block, Practice};
use metronome::phrase::{Phrase};
use metronome::program::Level;
use metronome::sounds::Sound;
use metronome::App;

fn open() -> App {
    let (mut a, _) = app();
    a.mode = Mode::Phrase;
    a
}

fn empty() -> App {
    let mut a = open();
    a.phrase.notes.clear();
    a
}

fn with_select(a: &mut App, buttons: &[Button]) {
    a.input(Input::Press(Select));
    press(a, buttons);
    a.input(Input::Release(Select));
}

fn ticks(a: &App) -> Vec<u32> {
    a.phrase.notes.iter().map(Note::ticks).collect()
}

/// Press a line of the menu page, or change it.
fn line(p: &mut Phrase, label: &str, d: i32) {
    let row = p.lines().iter().position(|l| l.label == label).unwrap_or_else(|| panic!("no line {label}"));
    if d == 0 {
        p.press(row);
    } else {
        (0..d.abs()).for_each(|_| p.change(row, d.signum()));
    }
}

fn times(p: &Phrase, segment: usize, sound: Sound) -> Vec<f64> {
    p.program(Sound::Click).segments[segment].hits.iter().filter(|h| h.sound == sound).map(|h| h.at).collect()
}

#[test]
fn writing_as_in_satb() {
    let mut a = empty();
    press(&mut a, &[A, L2, Y, A, L2, L2]);
    assert_eq!(ticks(&a), [18, 6]);
    // Right on the last note adds a rest of its length, but not when it is held
    press(&mut a, &[Right]);
    a.input(Input::Repeat(Right));
    assert_eq!(ticks(&a), [18, 6, 6]);
    assert_eq!(a.phrase.notes[2].level, None);
    // a tap on Select, on release, makes it a note
    a.input(Input::Press(Select));
    assert_eq!(a.phrase.notes[2].level, None);
    a.input(Input::Release(Select));
    assert_eq!(a.phrase.notes[2].level, Some(Level::Normal));
    press(&mut a, &[Up, Up]);
    assert_eq!(a.phrase.notes[2].level, Some(Level::Accent));
    press(&mut a, &[Down, Down, Down]);
    assert_eq!(a.phrase.notes[2].level, Some(Level::Soft));
    press(&mut a, &[Left, B]);
    assert_eq!(ticks(&a), [18, 6]);
    // every step back, to nothing
    (0..20).for_each(|_| with_select(&mut a, &[B]));
    assert!(a.phrase.notes.is_empty());
    assert_eq!(a.phrase.hints(false).as_deref(), Some("Nothing to undo"));
}

#[test]
fn triplets_complete_themselves() {
    let mut a = empty();
    press(&mut a, &[A, L2, X, A, A, A]);
    assert_eq!(ticks(&a), [8, 8, 8, 24]);
    press(&mut a, &[X, Y]);
    assert_eq!(ticks(&a), [8, 8, 8, 36], "a dot ends the triplet");
}

#[test]
fn a_held_button_is_one_change() {
    let mut a = open();
    a.phrase.notes = vec![Note { level: Some(Level::Soft), ..Note::default() }];
    a.input(Input::Press(Up));
    a.input(Input::Repeat(Up));
    a.input(Input::Release(Up));
    assert_eq!(a.phrase.notes[0].level, Some(Level::Accent));
    with_select(&mut a, &[B]);
    assert_eq!(a.phrase.notes[0].level, Some(Level::Soft));
}

#[test]
fn beat_rhythms() {
    let mut a = empty();
    press(&mut a, &[R1, R1]);
    assert_eq!(ticks(&a), [12, 12]);
    // on the beat of the cursor, all nine and round again
    press(&mut a, &[Right, A]);
    for i in [0, 1, 2, 3, 4, 5, 6, 7, 8, 0] {
        assert_eq!(a.phrase.notes[2..], beat(i), "{i}");
        press(&mut a, &[R1]);
    }
    press(&mut a, &[L1, L1]);
    assert_eq!(ticks(&a), [12, 12, 8, 8, 8]);
    // a longer note is cut, and what follows keeps its place
    a.phrase.notes = vec![Note { dur: satb::model::Dur::Half, ..Note::default() }, Note::default()];
    press(&mut a, &[Left, Left, Left, Left, Left, R1]);
    assert_eq!((ticks(&a), a.phrase.notes[1].level), (vec![24, 24, 24], None));
}

#[test]
fn select_copy_paste_tie() {
    let mut a = empty();
    a.phrase.notes = [1, 0].into_iter().flat_map(beat).collect();
    with_select(&mut a, &[Right]);
    press(&mut a, &[A, Right]);
    with_select(&mut a, &[A]);
    assert_eq!(ticks(&a), [12, 12, 24, 12, 12]);
    with_select(&mut a, &[L1, Left, Left]);
    press(&mut a, &[B]);
    assert_eq!(ticks(&a), [12, 12]);
    press(&mut a, &[Left]);
    with_select(&mut a, &[R1]);
    assert!(a.phrase.notes[0].tie);
    assert_eq!(times(&a.phrase, 0, Sound::Wood), [0.0]);
    // nothing to hold into: no tie
    press(&mut a, &[B]);
    with_select(&mut a, &[R1]);
    assert!(!a.phrase.notes[0].tie);
    // twice as long, and back
    with_select(&mut a, &[X]);
    press(&mut a, &[R2]);
    assert_eq!(ticks(&a), [24]);
    press(&mut a, &[L2, Select]);
    assert_eq!(ticks(&a), [12]);
}

#[test]
fn tempo_buttons_while_it_plays() {
    let mut a = open();
    let notes = a.phrase.notes.clone();
    press(&mut a, &[Start, Up, R2, A, B, X, Select]);
    assert_eq!((a.bpm, &a.phrase.notes), (66, &notes));
    press(&mut a, &[Start, Up]);
    assert_eq!(a.bpm, 66);
    // Select let go under the menu does nothing, and does not stay held
    let notes = a.phrase.notes.clone();
    a.input(Input::Press(Select));
    press(&mut a, &[Fn1]);
    a.input(Input::Release(Select));
    press(&mut a, &[Fn1]);
    assert_eq!(a.phrase.notes, notes);
    press(&mut a, &[B]);
    assert_eq!(a.phrase.notes.len(), notes.len() - 1, "B deletes, it is not undo");
}

#[test]
fn blocks_have_their_speeds() {
    let mut p = Phrase::default();
    let mut r = Practice::default();
    let apply = |p: &Phrase, r: &Practice| r.apply(&p.program(Sound::Click), Sound::Click);
    let round = |p: &Phrase, r: &Practice| apply(p, r).segments.iter().map(|s| (s.beats, s.speed)).collect::<Vec<_>>();
    assert_eq!(round(&p, &r), [(8.0, 1.0)]);
    r.parts = 2;
    assert_eq!(round(&p, &r), [(8.0, 0.5), (8.0, 1.0)]);
    r.blocks[0] = Block { count: 3, bars: false, speed: 50 };
    r.blocks[1] = Block { count: 1, bars: false, speed: 100 };
    assert_eq!(round(&p, &r), [(3.0, 0.5), (1.0, 1.0), (3.0, 0.5), (1.0, 1.0)]);
    // the phrase goes on through the blocks
    p.notes = beat(0).into_iter().chain([Note::default().rest(), Note::default()]).collect();
    p.click = 0;
    let wood: Vec<f64> = apply(&p, &r).segments[0].hits.iter().filter(|h| h.sound == Sound::Wood).map(|h| h.at).collect();
    assert_eq!(wood, [0.0, 2.0]);
    // two quiet notes in the last beat before a change; up, then down
    let q = apply(&p, &r);
    let cue = |i: usize| q.segments[i].hits.iter().filter(|h| h.sound == Sound::Beep).map(|h| (h.at, h.level)).collect::<Vec<_>>();
    assert_eq!(cue(0), [(2.0, Level::Normal), (2.5, Level::Accent)]);
    assert_eq!(cue(1), [(0.0, Level::Accent), (0.5, Level::Normal)]);
    assert!(q.segments.iter().flat_map(|s| s.hits.iter()).filter(|h| h.sound == Sound::Beep).all(|h| h.gain * h.level.gain() < 0.25));
    // every choice of length and every meter ends with the phrase and the bar
    for beats in 2..=7 {
        p.beats = beats;
        for count in 0..=8 {
            for bars in [true, false] {
                r.blocks[0] = Block { count, bars, speed: 33 };
                let q = apply(&p, &r);
                let sum: f64 = q.segments.iter().map(|s| s.beats).sum();
                assert_eq!(sum as u32 % p.loop_beats(), 0);
                assert!(q.segments.iter().all(|s| s.beats >= 1.0));
            }
        }
    }
}

#[test]
fn the_tempo_really_changes() {
    let (mut a, e) = app();
    a.mode = Mode::Phrase;
    a.practice.parts = 2;
    a.practice.blocks[0].count = 1;
    a.practice.blocks[1].count = 1;
    a.set_bpm(120);
    press(&mut a, &[Start]);
    // four beats at 60, four at 120
    run(&mut a, &e, 3.9);
    assert_eq!((a.status().segment, a.status().bpm), (0, 60.0));
    run(&mut a, &e, 0.2);
    assert_eq!((a.status().segment, a.status().bpm), (1, 120.0));
    run(&mut a, &e, 2.0);
    assert_eq!((a.status().segment, a.status().rounds), (0, 1));
}

#[test]
fn read_first_then_hear() {
    let (mut a, e) = app();
    a.mode = Mode::Phrase;
    a.phrase.read = 2;
    a.phrase.click = 0;
    a.practice.count_in = 2;
    let p = a.phrase.program(Sound::Click);
    assert_eq!((p.segments.len(), p.again), (3, 2));
    assert!(times(&a.phrase, 1, Sound::Wood).is_empty() && times(&a.phrase, 1, Sound::Click).len() == 8);
    assert!(times(&a.phrase, 2, Sound::Click).is_empty() && times(&a.phrase, 2, Sound::Wood).len() > 8);
    a.set_bpm(300);
    press(&mut a, &[Start]);
    let mut seen = Vec::new();
    for _ in 0..75 {
        run(&mut a, &e, 0.1);
        let n = a.now(&a.status());
        if seen.last() != Some(&(n.lead, n.segment, n.round)) {
            seen.push((n.lead, n.segment, n.round));
        }
    }
    assert_eq!(seen, [(true, 0, 0), (false, 0, 0), (false, 1, 0), (false, 2, 0), (false, 2, 1), (false, 2, 2)]);
}

#[test]
fn words_follow_the_notes() {
    let mut p = Phrase::default();
    p.notes = [2, 3, 8, 0].into_iter().flat_map(beat).collect();
    let said = |p: &Phrase| {
        let q = p.program(Sound::Click);
        let words: Vec<_> = q.segments[0].hits.iter().filter(|h| Some(h.sound) == p.sound).map(|h| metronome::words::name(h.word)).collect();
        words.join(" ")
    };
    p.sound = Some(Sound::Count);
    assert_eq!(said(&p), "one e and a two and a three trip let four");
    p.sound = Some(Sound::Konnakol);
    assert_eq!(said(&p), "tha ka dhi mi tha ki ta tha ki ta tha");
}

#[test]
fn short_and_long_bars() {
    let mut p = Phrase::default();
    p.notes.clear();
    assert_eq!(p.program(Sound::Click).segments[0].beats, 4.0);
    p.notes = vec![Note::default(); 5];
    assert_eq!(p.program(Sound::Click).segments[0].beats, 8.0);
    line(&mut p, "Beats in a bar", 1);
    assert_eq!((p.beats, p.loop_beats()), (5, 5));
}

#[test]
fn new_rhythm_can_be_taken_back() {
    let mut a = open();
    let old = a.phrase.notes.clone();
    a.menu = Some(Menu { page: MenuPage::Phrase, row: 0 });
    press(&mut a, &[A]);
    assert!(a.menu.is_some() && total(&a.phrase.notes) == 8 * BEAT && a.phrase.notes != old);
    press(&mut a, &[B]);
    with_select(&mut a, &[B]);
    assert_eq!(a.phrase.notes, old);
    with_select(&mut a, &[R2]);
    assert!(a.phrase.notes != old);
}

#[test]
fn base_rhythms_can_be_chosen() {
    let mut a = open();
    line(&mut a.phrase, "Rhythms to use", 0);
    assert_eq!(a.phrase.nine.iter().filter(|n| **n).count(), 5);
    // turn off the first five, but never the last one
    press(&mut a, &[A, Right, A, Right, A, Down, Left, Left, A, Right, A]);
    assert_eq!(a.phrase.nine.iter().filter(|n| **n).count(), 1);
    press(&mut a, &[Y]);
    assert!(ticks(&a).chunks(3).all(|c| c == [6, 6, 12]), "{:?}", ticks(&a));
    press(&mut a, &[B, Right]);
    assert!(!a.phrase.hints(false).unwrap().contains("close"));
}

#[test]
fn saved_and_damaged() {
    let mut p = Phrase::default();
    line(&mut p, "Read first", 3);
    line(&mut p, "New rhythm", 0);
    let s = serde_json::to_string(&p).unwrap();
    let q: Phrase = serde_json::from_str(&s).unwrap();
    assert_eq!((&q.notes, q.read), (&p.notes, p.read));
    assert_eq!(q.program(Sound::Click), p.program(Sound::Click));
    let mut a = open();
    for s in [
        r#"{"beats":0,"bars":99,"level":0,"parts":77,"read":1000,"volume":999999,"blocks":[{"count":4000000000,"speed":0},{"count":4000000000,"bars":false,"speed":4000000000},{},{},{},{}]}"#,
        r#"{"notes":[{"dotted":true,"triplet":true,"tie":true},{"level":null,"tie":true}],"beats":700,"level":9,"nine":[false,false,false,false,false,false,false,false,false]}"#,
        "{}",
    ] {
        a.phrase = serde_json::from_str(s).unwrap();
        press(&mut a, &[Start, Start, Right, R1]);
        for row in 0..a.phrase.lines().len() {
            a.phrase.change(row, 1);
            a.phrase.press(row);
        }
        shot(&mut a, "phrase_damaged");
        assert!(!a.phrase.program(Sound::Click).segments.is_empty());
    }
}

#[test]
fn any_buttons_in_any_order() {
    let (mut a, e) = app();
    a.mode = Mode::Phrase;
    let all = [Up, Down, Left, Right, A, B, X, Y, L1, R1, L2, R2, Select, Start, Fn1, Fn2];
    let mut rng = satb::names::Rng::new(11);
    let mut canvas = brick_core::Canvas::new(brick_core::SCREEN_W, brick_core::SCREEN_H);
    let mut held = false;
    for i in 0..12_000 {
        let b = all[rng.below(all.len() as u64) as usize];
        // Start and the menu less often
        if matches!(b, Start | Fn1 | Fn2) && rng.below(4) > 0 {
            continue;
        }
        match rng.below(8) {
            _ if b == Select => {
                a.input(if held { Input::Release(b) } else { Input::Press(b) });
                held = !held;
            }
            0 => a.input(Input::Repeat(b)),
            _ => press(&mut a, &[b]),
        }
        if a.mode != Mode::Phrase {
            a.mode = Mode::Phrase;
        }
        let p = &a.phrase;
        assert!(p.notes.len() <= 512 && total(&p.notes) <= 32 * 7 * BEAT);
        for (k, n) in p.notes.iter().enumerate().filter(|(_, n)| n.tie) {
            assert!(n.level.is_some() && p.notes[k + 1].level.is_some(), "{i}: tie into nothing");
        }
        let heard: usize = {
            let mut q = p.clone();
            (q.read, q.click) = (0, 0);
            q.program(Sound::Click).segments[0].hits.len()
        };
        let struck = (0..p.notes.len()).filter(|&k| p.notes[k].level.is_some() && (k == 0 || !p.notes[k - 1].tie)).count();
        assert_eq!(heard, struck, "{i}: every note sounds once");
        if i % 40 == 0 {
            run(&mut a, &e, 0.05);
            a.draw(&mut canvas);
        }
    }
}

#[test]
fn pictures() {
    for (zoom, name) in [(100, ""), (160, "_big")] {
        let (mut a, e) = app();
        a.mode = Mode::Phrase;
        a.prefs.text = zoom;
        shot(&mut a, &format!("phrase{name}"));
        // everything that can be written: soft, dots, triplets, rests, a note over a barline
        let q = Note::default();
        let mut notes: Vec<Note> = [0, 1, 2, 3, 4, 5, 6, 7, 8].into_iter().flat_map(beat).collect();
        notes[1].level = Some(Level::Soft);
        notes[4].level = Some(Level::Accent);
        notes[9].tie = true;
        let t = Note { triplet: true, ..q };
        let half = Note { dur: satb::model::Dur::Half, ..q };
        let eighth = Note { dur: satb::model::Dur::Eighth, ..q };
        let sixteenth = Note { dur: satb::model::Dur::Sixteenth, ..q };
        notes.extend([q, eighth, half, eighth, t, t, t.rest(), Note { dotted: true, ..q }, eighth]);
        notes.extend([Note { triplet: true, ..eighth }, Note { triplet: true, ..eighth }.rest(), Note { triplet: true, ..eighth }]);
        notes.extend([sixteenth.rest(), sixteenth, eighth, eighth.rest(), sixteenth, sixteenth.rest(), Note { dotted: true, ..half }]);
        notes.extend([Note { dur: satb::model::Dur::Whole, ..q }, sixteenth]);
        a.phrase.notes = notes;
        shot(&mut a, &format!("phrase_all{name}"));
        press(&mut a, &[Right, Right]);
        with_select(&mut a, &[X, X, X]);
        shot(&mut a, &format!("phrase_selected{name}"));
        press(&mut a, &[Y, Down, Down]);
        shot(&mut a, &format!("phrase_tools{name}"));
        press(&mut a, &[B, Select, B]);
        line(&mut a.phrase, "Rhythms to use", 0);
        press(&mut a, &[Right]);
        shot(&mut a, &format!("phrase_nine{name}"));
        press(&mut a, &[B]);
        a.practice.parts = 2;
        a.phrase.read = 1;
        a.practice.blocks[0] = Block { count: 3, bars: false, speed: 50 };
        a.practice.blocks[1] = Block { count: 1, bars: true, speed: 100 };
        shot(&mut a, &format!("phrase_blocks{name}"));
        a.phrase.notes = metronome::phrase::generate::phrase(
            metronome::phrase::generate::Wish { bars: 8, beats: 4, level: 7, pool: [true; 9] },
            &mut satb::names::Rng::new(3),
        );
        press(&mut a, &[Start]);
        run(&mut a, &e, 0.4);
        shot(&mut a, &format!("phrase_read{name}"));
        a.phrase.read = 0;
        press(&mut a, &[Start, Start]);
        run(&mut a, &e, 1.3);
        shot(&mut a, &format!("phrase_plays{name}"));
        run(&mut a, &e, 3.4);
        shot(&mut a, &format!("phrase_change{name}"));
        press(&mut a, &[Start]);
        a.phrase.notes.clear();
        shot(&mut a, &format!("phrase_empty{name}"));
        a.menu = Some(Menu { page: MenuPage::Phrase, row: 0 });
        shot(&mut a, &format!("phrase_menu{name}"));
        a.menu = Some(Menu { page: MenuPage::Practice, row: 3 });
        shot(&mut a, &format!("phrase_menu2{name}"));
    }
}
