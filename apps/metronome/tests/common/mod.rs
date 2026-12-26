#![allow(dead_code)]
//! Helpers: press buttons, let time pass, render to PNG under target/snapshots/.

use brick_audio::{Source, SAMPLE_RATE};
use brick_core::{App as _, Button, Canvas, Input, SCREEN_H, SCREEN_W};
use metronome::engine::{Engine, SharedEngine};
use metronome::App;
use std::sync::{Arc, Mutex};

pub fn app() -> (App, SharedEngine) {
    let e = Arc::new(Mutex::new(Engine::new()));
    (App::new(e.clone()), e)
}

pub fn press(a: &mut App, buttons: &[Button]) {
    for b in buttons {
        a.input(Input::Press(*b));
        a.input(Input::Release(*b));
    }
}

/// Let the sound run for so long; returns the loudest sample.
pub fn run(a: &mut App, e: &SharedEngine, secs: f32) -> f32 {
    let mut left = (secs * SAMPLE_RATE as f32) as usize;
    let mut peak = 0.0f32;
    let mut buf = vec![0.0f32; 1024];
    while left > 0 {
        let n = left.min(512);
        e.lock().unwrap().render(&mut buf[..n * 2]);
        peak = buf[..n * 2].iter().fold(peak, |p, s| p.max(s.abs()));
        a.update();
        left -= n;
    }
    peak
}

pub fn shot(a: &mut App, name: &str) {
    let mut c = Canvas::new(SCREEN_W, SCREEN_H);
    a.draw(&mut c);
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/snapshots");
    std::fs::create_dir_all(&dir).unwrap();
    c.save_png(dir.join(format!("metronome_{name}.png"))).unwrap();
}

/// Open the panel at a page, through the tabs.
pub fn page(a: &mut App, page: metronome::app::MenuPage) {
    if a.menu.is_none() {
        press(a, &[Button::Fn1]);
    }
    for _ in 0..9 {
        if a.menu.unwrap().page == page {
            break;
        }
        press(a, &[Button::R1]);
    }
    assert_eq!(a.menu.unwrap().page, page);
    a.menu = Some(metronome::app::Menu { page, row: 0 });
}

/// Go to a line of the open page by its name.
pub fn row(a: &mut App, label: &str) {
    let m = a.menu.unwrap();
    let row = a.lines(m.page).iter().position(|l| l.label == label).unwrap_or_else(|| panic!("no line {label}"));
    a.menu = Some(metronome::app::Menu { row, ..m });
}
