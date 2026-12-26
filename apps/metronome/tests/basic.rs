//! The plain metronome and the menu.

mod common;
use brick_core::Button::*;
use common::*;
use metronome::app::{MenuPage, Mode};
use metronome::sounds::Sound;

#[test]
fn opens_plain_and_silent() {
    let (mut a, e) = app();
    assert_eq!((a.mode, a.bpm), (Mode::Plain, 60));
    assert_eq!(run(&mut a, &e, 1.0), 0.0);
    shot(&mut a, "plain");
    press(&mut a, &[Start]);
    assert!(run(&mut a, &e, 0.4) > 0.1);
    shot(&mut a, "plain_swing");
    press(&mut a, &[Start]);
    assert!(!a.status().playing);
}

#[test]
fn tempo_buttons() {
    let (mut a, _) = app();
    press(&mut a, &[Right, Up, R2]);
    assert_eq!(a.bpm, 69);
    press(&mut a, &[Left, Left]);
    assert_eq!(a.bpm, 63);
    (0..80).for_each(|_| press(&mut a, &[L2]));
    assert_eq!(a.bpm, 20);
    press(&mut a, &[Left, Down]);
    assert_eq!(a.bpm, 20);
}

#[test]
fn only_sounds_are_remembered() {
    let dir = std::env::temp_dir().join(format!("metronome-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let open = || app().0.with_data(dir.clone());
    let mut a = open();
    press(&mut a, &[X, Fn2, R2, Fn1, Down, Down, A, Right, Fn1, Fn1]);
    // keep this setup
    (0..9).for_each(|_| press(&mut a, &[Down]));
    press(&mut a, &[A, A]);
    assert_eq!(a.saved.len(), 1);
    press(&mut a, &[Menu]);
    let mut a = open();
    assert_eq!((a.mode, a.bpm, a.prefs.sound, a.prefs.drone.on), (Mode::Plain, 60, Sound::Wood, true));
    assert!(!a.drone_on(), "silent until Start");
    let s = a.saved[0].clone();
    a.open(s);
    assert_eq!((a.mode, a.bpm, a.beat.beats.len()), (Mode::Beat, 65, 5));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn every_page_opens_and_every_line_changes() {
    let (mut a, e) = app();
    press(&mut a, &[Start]);
    for (row, name) in ["beat", "layers", "tala", "phrase", "practice", "sound", "drone", "saved", "screen", "buttons"].iter().enumerate() {
        press(&mut a, &[Fn1]);
        shot(&mut a, "menu_home");
        (0..=row + 1).for_each(|_| press(&mut a, &[Down]));
        press(&mut a, &[A]);
        shot(&mut a, &format!("menu_{name}"));
        for _ in 0..12 {
            press(&mut a, &[Right, Right, Left, Down]);
            run(&mut a, &e, 0.02);
        }
        if a.menu.is_some() {
            press(&mut a, &[Fn1]);
        }
        shot(&mut a, &format!("main_{name}"));
    }
    assert_eq!(a.lines(MenuPage::Home).len(), 13);
}
