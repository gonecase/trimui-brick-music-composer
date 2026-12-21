//! Renders screens to PNG under target/snapshots/ for visual review (no window needed).

use brick_core::{App, Button, Canvas, Input, SCREEN_H, SCREEN_W};
use satb::editor::ViewMode;
use satb::model::{BarSettings, Score};
use satb::Editor;

fn render(e: &mut Editor, name: &str) -> Canvas {
    let mut c = Canvas::new(SCREEN_W, SCREEN_H);
    e.draw(&mut c);
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/snapshots");
    c.save_png(dir.join(format!("{name}.png"))).unwrap();
    c
}

fn distinct_colors(c: &Canvas) -> usize {
    let mut set = std::collections::HashSet::new();
    for px in c.pixels().chunks_exact(4).step_by(7) {
        set.insert([px[0], px[1], px[2]]);
    }
    set.len()
}

#[test]
fn demo_score() {
    let mut e = Editor::new(Score::demo());
    let c = render(&mut e, "satb_demo");
    assert!(distinct_colors(&c) > 10, "screen is not blank");
}

#[test]
fn edited_score() {
    let mut e = Editor::new(Score::demo());
    for b in [Button::Right, Button::L2, Button::A, Button::Up, Button::Up, Button::X, Button::A, Button::L2, Button::A, Button::Down, Button::Y] {
        e.input(Input::Press(b));
    }
    e.input(Input::Press(Button::R1));
    e.input(Input::Press(Button::R1));
    e.input(Input::Press(Button::Select));
    render(&mut e, "satb_edited");
}

#[test]
fn empty_score() {
    let mut e = Editor::new(Score::empty());
    render(&mut e, "satb_empty");
}

#[test]
fn tab_views() {
    let mut e = Editor::new(Score::demo());
    // add a short soprano run so the tab has movement
    for b in [Button::Right, Button::L2, Button::A, Button::Up, Button::A, Button::Up, Button::Right] {
        e.input(Input::Press(b));
    }
    e.mode = ViewMode::Both;
    render(&mut e, "satb_both");
    e.mode = ViewMode::Tab;
    render(&mut e, "satb_tab");
}

#[test]
fn tab_unplayable_bass() {
    let mut e = Editor::new(Score::demo());
    for b in [Button::R1, Button::R1, Button::R1] {
        e.input(Input::Press(b));
    }
    for _ in 0..10 {
        e.input(Input::Press(Button::Down)); // C3 -> D2, below low E
    }
    e.mode = ViewMode::Both;
    render(&mut e, "satb_both_unplayable");
}

#[test]
fn settings_screen() {
    let mut e = Editor::new(Score::demo());
    e.input(Input::Press(Button::Fn1));
    e.input(Input::Press(Button::Down));
    e.input(Input::Press(Button::Down));
    e.input(Input::Press(Button::Right)); // key: G
    render(&mut e, "satb_settings");
}

#[test]
fn key_and_meter_changes() {
    let mut e = Editor::new(Score::demo());
    e.score.key_fifths = -3; // Eb major
    e.score.set_settings(1, BarSettings { beats_per_bar: 3, beat_unit: 4, key_fifths: 2 });
    e.input(Input::Press(Button::Right));
    e.input(Input::Press(Button::Right)); // bar 2
    e.input(Input::Press(Button::A)); // quarter from 3/4
    e.input(Input::Press(Button::Up));
    e.mode = ViewMode::Both;
    render(&mut e, "satb_changes");
}

#[test]
fn controls_page() {
    let mut e = Editor::new(Score::demo()).with_desktop_keys(true);
    e.input(Input::Press(Button::Fn1));
    for _ in 0..40 {
        e.input(Input::Press(Button::Down)); // last row: Controls
    }
    e.input(Input::Press(Button::A));
    assert!(e.settings.as_ref().unwrap().help);
    render(&mut e, "satb_controls");
    e.input(Input::Press(Button::B));
    assert!(!e.settings.as_ref().unwrap().help);
}

#[test]
fn themes() {
    for (name, mode) in [("Dracula", ViewMode::Both), ("GitHub Light", ViewMode::Both), ("Gruvbox", ViewMode::Notation), ("Solarized Light", ViewMode::Tab)] {
        let mut e = Editor::new(Score::demo());
        e.theme = brick_core::theme_index(name);
        e.mode = mode;
        e.input(Input::Press(Button::Right));
        render(&mut e, &format!("satb_theme_{}", name.to_lowercase().replace(' ', "_")));
    }
}

#[test]
fn two_staves() {
    let mut e = Editor::new(Score::demo());
    e.two_staves = true;
    // tenor up above middle C: moves to the treble staff
    e.input(Input::Press(Button::R1));
    e.input(Input::Press(Button::R1));
    for _ in 0..6 {
        e.input(Input::Press(Button::Up));
    }
    render(&mut e, "satb_two_staves");
    e.mode = ViewMode::Both;
    render(&mut e, "satb_two_staves_both");
}

#[test]
fn zoom() {
    // big text: settings list scrolls, bars drop what does not fit
    let mut e = Editor::new(Score::demo()).with_desktop_keys(true);
    e.text_zoom = 160;
    e.input(Input::Press(Button::Fn1));
    for _ in 0..9 {
        e.input(Input::Press(Button::Down));
    }
    render(&mut e, "satb_zoom_text_settings");
    for _ in 0..10 {
        e.input(Input::Press(Button::Down));
    }
    e.input(Input::Press(Button::A));
    for _ in 0..3 {
        e.input(Input::Press(Button::Down));
    }
    render(&mut e, "satb_zoom_text_controls");
    e.settings = None;
    render(&mut e, "satb_zoom_text");

    // big notation and tab: scaled to fit the screen
    let mut e = Editor::new(Score::demo());
    e.notation_zoom = 160;
    e.input(Input::Press(Button::Right));
    render(&mut e, "satb_zoom_notation");
    e.mode = ViewMode::Both;
    e.tab_zoom = 160;
    render(&mut e, "satb_zoom_both");
    e.mode = ViewMode::Tab;
    e.tab_zoom = 70;
    render(&mut e, "satb_zoom_tab_small");
}

#[test]
fn tab_beat_ruler() {
    let mut e = Editor::new(Score::demo());
    e.score.set_settings(1, BarSettings { beats_per_bar: 6, beat_unit: 8, key_fifths: 0 });
    e.score.set_settings(2, BarSettings { beats_per_bar: 3, beat_unit: 4, key_fifths: 0 });
    e.mode = ViewMode::Tab;
    render(&mut e, "satb_tab_beats");
}

#[test]
fn hidden_voice_and_open_screen() {
    let mut e = Editor::new(Score::demo());
    e.hidden = [false, true, false, false];
    e.mode = ViewMode::Both;
    render(&mut e, "satb_hidden_alto");

    let mut e = Editor::new(Score::demo());
    e.browser = Some(satb::editor::Browser {
        songs: vec![
            satb::library::SongInfo { file: "a".into(), title: "Sketch".into(), created: 1_766_000_000, updated: 1_766_200_000 },
            satb::library::SongInfo { file: "b".into(), title: "Song 1".into(), created: 1_766_100_000, updated: 1_766_150_000 },
        ],
        sel: 1,
    });
    render(&mut e, "satb_open");

    let mut e = Editor::new(Score::demo());
    e.input(Input::Press(Button::Fn1));
    for _ in 0..8 {
        e.input(Input::Press(Button::Down));
    }
    render(&mut e, "satb_settings_file");
}

/// Open Settings > Chords > Progressions.
fn open_chords(e: &mut Editor) {
    e.input(Input::Press(Button::Fn1));
    for _ in 0..13 {
        e.input(Input::Press(Button::Down));
    }
    e.input(Input::Press(Button::A));
}

#[test]
fn chord_progressions() {
    // screen: filters and preview
    let mut e = Editor::new(Score::empty());
    open_chords(&mut e);
    assert!(e.chord_panel.open);
    for _ in 0..3 {
        e.input(Input::Press(Button::Down));
    }
    for _ in 0..22 {
        e.input(Input::Press(Button::Right)); // progression 23: I V6 vi V I
    }
    render(&mut e, "satb_chords_screen");

    // insert in four voices, notation and tab
    for _ in 0..3 {
        e.input(Input::Press(Button::Down));
    }
    e.input(Input::Press(Button::A));
    assert!(!e.chord_panel.open && e.settings.is_none());
    assert_eq!(e.score.chords.len(), 5);
    e.mode = ViewMode::Both;
    render(&mut e, "satb_chords_both");
    e.mode = ViewMode::Notation;
    e.two_staves = true;
    render(&mut e, "satb_chords_notation");
    e.mode = ViewMode::Tab;
    render(&mut e, "satb_chords_tab");
}

#[test]
fn chord_progression_minor_key_bass_only() {
    let mut score = Score::demo();
    score.set_settings(0, BarSettings { beats_per_bar: 3, beat_unit: 4, key_fifths: -3 });
    let mut e = Editor::new(score);
    open_chords(&mut e);
    e.input(Input::Press(Button::Right)); // mode: major
    e.input(Input::Press(Button::Right)); // mode: minor
    for _ in 0..5 {
        e.input(Input::Press(Button::Down));
    }
    e.input(Input::Press(Button::Right)); // write: bass roots
    e.input(Input::Press(Button::Down));
    e.input(Input::Press(Button::Down));
    e.input(Input::Press(Button::A)); // random minor progression
    assert!(e.score.chords.len() >= 4);
    render(&mut e, "satb_chords_minor_bass");
}

#[test]
fn metronome_settings() {
    let mut e = Editor::new(Score::demo());
    e.input(Input::Press(Button::Fn1));
    let row = satb::settings::ROWS.iter().position(|r| *r == satb::settings::Row::Subdivide).unwrap();
    for _ in 0..row {
        e.input(Input::Press(Button::Down));
    }
    e.input(Input::Press(Button::Right));
    assert_eq!(e.metronome.subdivide, 2);
    render(&mut e, "satb_settings_metronome");
}
