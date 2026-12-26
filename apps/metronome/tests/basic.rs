//! The plain metronome and the panel.

mod common;
use brick_core::Button::*;
use common::*;
use metronome::app::{MenuPage, Mode, TABS};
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
    press(&mut a, &[X, Fn2, R2]);
    page(&mut a, MenuPage::Beat);
    row(&mut a, "Beats");
    press(&mut a, &[Right]);
    page(&mut a, MenuPage::More);
    // open the saved setups, and keep this one
    press(&mut a, &[A, A]);
    assert_eq!(a.saved.len(), 1);
    press(&mut a, &[Menu]);
    assert!(a.menu.is_none() && !brick_core::App::should_quit(&a), "Menu closes the panel first");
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
    for text in [100, 160] {
        for tab in TABS {
            page(&mut a, tab);
            a.prefs.text = text;
            shot(&mut a, &format!("panel_{}_{text}", tab.name()));
            for _ in 0..16 {
                press(&mut a, &[Right, Right, Left, Down]);
                run(&mut a, &e, 0.02);
            }
            a.prefs.text = text;
            shot(&mut a, &format!("panel_{}_{text}_changed", tab.name()));
            press(&mut a, &[Fn1]);
            shot(&mut a, &format!("main_{}_{text}", tab.name()));
        }
    }
}

#[test]
fn looking_at_a_page_changes_nothing() {
    let (mut a, _) = app();
    page(&mut a, MenuPage::Tala);
    row(&mut a, "Jati");
    assert_eq!(a.mode, Mode::Plain);
    // a change plays it, and stays on the same line
    let before = a.tala.clone();
    press(&mut a, &[Right]);
    let m = a.menu.unwrap();
    assert_eq!((a.mode, a.lines(m.page)[m.row].label.as_str()), (Mode::Tala, "Jati"));
    assert_ne!(a.tala, before);
    // the others still only look, and "Play this" plays them as they are
    page(&mut a, MenuPage::Layers);
    assert_eq!(a.mode, Mode::Tala);
    press(&mut a, &[A]);
    assert_eq!((a.mode, &a.layers), (Mode::Layers, &Default::default()));
    // the panel opens where it was
    press(&mut a, &[R1, R1, R1, B]);
    assert!(a.menu.is_none());
    press(&mut a, &[Fn1]);
    assert_eq!(a.menu.unwrap().page, MenuPage::Practice);
    press(&mut a, &[R2, L2, R2]);
    assert_eq!(a.bpm, 65);
}

#[test]
fn accents_on_the_dots() {
    use metronome::program::Level;
    let (mut a, _) = app();
    page(&mut a, MenuPage::Beat);
    press(&mut a, &[A, Right, Right, A, A]);
    assert_eq!(a.beat.beats, [Some(Level::Accent), Some(Level::Normal), None, Some(Level::Normal)]);
    shot(&mut a, "accents");
    press(&mut a, &[A]);
    assert_eq!(a.beat.beats[2], Some(Level::Accent));
    page(&mut a, MenuPage::Layers);
    press(&mut a, &[A]);
    row(&mut a, "Accents");
    press(&mut a, &[Right, A]);
    assert_eq!(a.layers.layers[0].pattern, [Some(Level::Accent), Some(Level::Soft), Some(Level::Normal)]);
    shot(&mut a, "accents_layers");
}

#[test]
fn bursts_with_a_tala() {
    let (mut a, e) = app();
    a.mode = Mode::Tala;
    a.set_bpm(120);
    page(&mut a, MenuPage::Practice);
    press(&mut a, &[Right]);
    row(&mut a, "Block 1");
    press(&mut a, &[Right]);
    assert_eq!(a.lines(MenuPage::Practice)[0].value, "2 rounds at 50%, 1 round at 100%");
    press(&mut a, &[Start]);
    // two rounds of 8 beats at 60, one at 120
    run(&mut a, &e, 10.5);
    let now = a.now(&a.status());
    assert_eq!((a.status().bpm, now.at as u32, now.speed.map(|s| (s.nth, s.of))), (60.0, 2, Some((2, 2))));
    shot(&mut a, "bursts_tala");
    run(&mut a, &e, 4.0);
    press(&mut a, &[B]);
    shot(&mut a, "bursts_tala_cue");
    run(&mut a, &e, 2.0);
    assert_eq!((a.status().bpm, a.now(&a.status()).at as u32), (120.0, 1));
}

#[test]
fn any_buttons_on_any_page() {
    use brick_core::{App as _, Canvas, Input, SCREEN_H, SCREEN_W};
    let (mut a, e) = app();
    let all = [Up, Down, Down, Left, Right, Right, A, A, B, X, Y, L1, R1, R1, L2, R2, Select, Start, Fn1, Fn1, Menu];
    let mut rng = satb::names::Rng::new(5);
    let mut canvas = Canvas::new(SCREEN_W, SCREEN_H);
    let mut seen = std::collections::HashSet::new();
    for i in 0..12_000 {
        let b = all[rng.below(all.len() as u64) as usize];
        if rng.below(6) == 0 { a.input(Input::Repeat(b)) } else { press(&mut a, &[b]) }
        if let Some(m) = a.menu {
            seen.insert(m.page.name());
            assert!(m.row < a.lines(m.page).len());
        }
        if i % 40 == 0 {
            run(&mut a, &e, 0.05);
            a.draw(&mut canvas);
        }
    }
    assert!(TABS.iter().all(|t| seen.contains(t.name())), "{seen:?}");
    // the page that is only to read, down to its end and back
    page(&mut a, MenuPage::More);
    row(&mut a, "Buttons");
    press(&mut a, &[A, Up]);
    assert_eq!(a.menu.unwrap().page, MenuPage::Buttons);
    shot(&mut a, "panel_Buttons");
    press(&mut a, &[B]);
    assert_eq!(a.menu.unwrap().page, MenuPage::More);
}

#[test]
fn exit_in_the_panel_closes_the_app() {
    let (mut a, _) = app();
    page(&mut a, MenuPage::More);
    row(&mut a, "Exit");
    press(&mut a, &[Left, Right]);
    assert!(!brick_core::App::should_quit(&a), "only A closes it");
    shot(&mut a, "exit");
    press(&mut a, &[A]);
    assert!(brick_core::App::should_quit(&a));
}
