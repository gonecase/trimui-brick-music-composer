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
