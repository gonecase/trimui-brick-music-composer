//! Plays a short four-part phrase through the real app and writes it as WAV files, one per
//! sound: `cargo run --release -p satb --example listen -- <folder>`.

use brick_audio::{Guitar, GuitarState, Instrument, SAMPLE_RATE};
use brick_core::{App, Button, Input};
use satb::model::{Dur, Note, Score};
use satb::Editor;

fn main() {
    let out = std::path::PathBuf::from(std::env::args().nth(1).unwrap_or("target".into()));
    let guitar = Guitar::load("assets/instruments/nylon.pack".as_ref()).expect("nylon.pack");
    let guitar = GuitarState::Ready(guitar.into());

    // C  F  G  C, moving voices, then a long last chord
    let mut score = Score::empty();
    let (q, h, w) = (Dur::Quarter, Dur::Half, Dur::Whole);
    let voices: [&[(i32, Dur)]; 4] = [
        &[(9, q), (8, q), (7, h), (10, q), (9, q), (8, h), (8, q), (7, q), (6, h), (7, w)],
        &[(4, h), (4, h), (5, h), (5, h), (4, h), (4, h), (4, w)],
        &[(0, h), (2, h), (0, h), (0, h), (1, h), (1, h), (2, w)],
        &[(-7, w), (-4, h), (-4, h), (-3, h), (-3, h), (-7, w)],
    ];
    for (v, notes) in voices.iter().enumerate() {
        score.voices[v].notes = notes.iter().map(|&(s, d)| Note::new(s, d)).collect();
    }

    for (name, instrument) in [("nylon-guitar", Instrument::Guitar), ("simple-tone", Instrument::Tone)] {
        let synth = brick_audio::shared();
        let mut e = Editor::new(score.clone()).with_synth(synth.clone());
        {
            let mut s = synth.lock().unwrap();
            (s.guitar, s.instrument) = (guitar.clone(), instrument);
        }
        e.guitar = instrument == Instrument::Guitar;
        e.input(Input::Press(Button::Start));
        let start = std::time::Instant::now();
        let mut all = Vec::new();
        let mut s = synth.lock().unwrap();
        while s.is_playing() {
            let mut buf = vec![0.0f32; 1024];
            s.render(&mut buf);
            all.extend(buf);
        }
        let mut tail = vec![0.0f32; SAMPLE_RATE as usize];
        s.render(&mut tail);
        all.extend(tail);
        let secs = all.len() as f64 / 2.0 / SAMPLE_RATE as f64;
        let peak = all.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let rms = (all.iter().map(|v| v * v).sum::<f32>() / all.len() as f32).sqrt();
        println!("{name}: {secs:.1} s, peak {peak:.2}, rms {rms:.3}, {:.0} times faster than real time", secs / start.elapsed().as_secs_f64());
        write_wav(&out.join(format!("{name}.wav")), &all);
    }
}

fn write_wav(path: &std::path::Path, x: &[f32]) {
    let len = x.len() as u32 * 2;
    let mut b = b"RIFF".to_vec();
    b.extend((36 + len).to_le_bytes());
    b.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
    b.extend(SAMPLE_RATE.to_le_bytes());
    b.extend((SAMPLE_RATE * 4).to_le_bytes());
    b.extend(b"\x04\0\x10\0data");
    b.extend(len.to_le_bytes());
    b.extend(x.iter().flat_map(|v| ((v * 32767.0) as i16).to_le_bytes()));
    std::fs::write(path, b).expect("write wav");
}
