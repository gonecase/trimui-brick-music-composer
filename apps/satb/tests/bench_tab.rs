//! Fingering speed on a dense 32-bar score. Run with:
//! cargo test --release -p satb --test bench_tab -- --ignored --nocapture

use satb::model::{Dur, Note, Score};

#[test]
#[ignore]
fn solve_32_bars() {
    let mut s = Score::demo();
    for v in &mut s.voices {
        v.notes.clear();
    }
    for i in 0..32 * 16 {
        s.voices[0].notes.push(Note::new(5 + (i % 7), Dur::Sixteenth));
    }
    for (v, base) in [(1, 0), (2, -3), (3, -8)] {
        for i in 0..32 * 4 {
            s.voices[v].notes.push(Note::new(base + (i % 4), Dur::Quarter));
        }
    }
    let t = std::time::Instant::now();
    let f = satb::tab::solve(&s);
    println!("solve 32 bars: {:?}, stretched chords: {}", t.elapsed(), f.stretch.len());
    assert!(f.unplayable.iter().flatten().all(|u| !u));
}
