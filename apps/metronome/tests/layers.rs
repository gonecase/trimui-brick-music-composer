//! Layers: where the hits are, and the picture.

mod common;
use brick_core::Button::*;
use common::*;
use metronome::app::Mode;
use metronome::layers::{Layer, Layers};
use metronome::page::{Feature, Page};
use metronome::program::{Hit, Level};
use metronome::sounds::Sound;
use metronome::words;

fn hits(l: &Layers) -> Vec<Hit> {
    let p = l.program(Sound::Click);
    let (beats, h) = (p.segments[0].beats, p.segments[0].hits.to_vec());
    assert!(h.windows(2).all(|w| w[0].at <= w[1].at) && h.iter().all(|h| (0.0..beats).contains(&h.at)));
    h
}

fn times(l: &Layers, layer: u8) -> Vec<f64> {
    hits(l).iter().filter(|h| h.layer == layer).map(|h| h.at).collect()
}

fn ready(name: &str) -> Layers {
    let mut l = Layers::default();
    for _ in 0..30 {
        if l.title() == name {
            return l;
        }
        l.change(0, 1);
    }
    panic!("no {name}");
}

#[test]
fn three_against_two() {
    let l = Layers::default();
    assert_eq!(l.title(), "3 : 2");
    assert_eq!(times(&l, 0), [0.0, 2.0 / 3.0, 4.0 / 3.0]);
    assert_eq!(times(&l, 1), [0.0, 1.0]);
}

#[test]
fn ready_made() {
    assert_eq!(times(&ready("Son clave 3-2"), 0), [0.0, 0.75, 1.5, 2.5, 3.0]);
    assert_eq!(times(&ready("Son clave 2-3"), 0), [0.5, 1.0, 2.0, 2.75, 3.5]);
    assert_eq!(times(&ready("Bell pattern 12/8"), 0).len(), 7);
    let l = ready("5 : 4");
    assert_eq!((times(&l, 0).len(), times(&l, 1).len()), (5, 4));
}

#[test]
fn a_page_changes_a_layer() {
    let mut l = Layers::default();
    // the third layer: on, four hits, half a beat late
    (0..2).for_each(|_| l.change(2, 1));
    l.change(3, 1);
    (0..4).for_each(|_| l.change(4, 1));
    (0..3).for_each(|_| l.change(7, 1));
    assert_eq!(times(&l, 2), [0.0, 0.5, 1.0, 1.5]);
    assert_eq!(l.title(), "3 : 2 : 4");
    // the hit that comes round to the start is not the first one
    assert_eq!(hits(&l).iter().filter(|h| h.layer == 2 && h.level == Level::Accent).map(|h| h.at).collect::<Vec<_>>(), [0.5]);
    // silence the second hit
    l.change(8, 1);
    (0..2).for_each(|_| _ = l.press(8));
    assert_eq!(times(&l, 2), [0.0, 0.5, 1.5]);
    assert_eq!(l.lines()[0].value, "your own");
}

#[test]
fn every_division_stays_in_the_cycle() {
    for beats in 1..=16 {
        for n in 0..=32 {
            for late in [0, 4, 6, 9, 12 * beats - 3] {
                let only = Layer { on: true, hits: n, volume: 100, late, ..Layer::default() };
                let l = Layers { beats, layers: vec![only], ..Layers::default() };
                assert_eq!(hits(&l).len(), if n == 0 { beats } else { n } as usize);
            }
        }
    }
}

#[test]
fn voices_count() {
    let say = |hits: u32| {
        let first = Layer { on: true, hits, volume: 100, ..Layer::default() };
        let l = Layers { beats: 2, layers: vec![first], ..Layers::default() };
        l.program(Sound::Count).segments[0].hits.iter().map(|h| words::name(h.word)).collect::<Vec<_>>().join(" ")
    };
    assert_eq!(say(3), "one two three");
    assert_eq!(say(8), "one e and a two e and a");
}

#[test]
fn wrong_values_do_no_harm() {
    for json in [
        r#"{"beats":0,"layers":[]}"#,
        r#"{"beats":4294967295,"layers":[{"on":true,"hits":4294967295,"volume":999999,"late":4294967295,"pattern":[null]},{},{},{}]}"#,
        r#"{"layers":[{"on":true,"hits":2,"late":7,"pattern":["soft","soft","soft","soft","soft"]}]}"#,
    ] {
        let mut l: Layers = serde_json::from_str(json).unwrap();
        hits(&l);
        l.lines();
        l.title();
        for row in (0..11).rev() {
            l.change(row, 1);
            hits(&l);
        }
        assert_eq!(serde_json::from_str::<Layers>(&serde_json::to_string(&l).unwrap()).unwrap().beats, l.beats);
    }
}

#[test]
fn pictures() {
    let on = |hits, late, sound| Layer { on: true, hits, late, sound, volume: 100, ..Layer::default() };
    let full = Layers {
        beats: 16,
        layers: vec![on(32, 0, None), on(0, 6, Some(Sound::Wood)), on(5, 0, Some(Sound::Konnakol)), on(7, 0, Some(Sound::Beep))],
        ..Layers::default()
    };
    for text in [100, 160] {
        let all = [("3_2", Layers::default(), 0.8), ("clave", ready("Son clave 3-2"), 2.6), ("full", full.clone(), 5.55)];
        for (name, l, secs) in all {
            let (mut a, e) = app();
            (a.mode, a.layers, a.prefs.text) = (Mode::Layers, l, text);
            press(&mut a, &[Start]);
            run(&mut a, &e, secs);
            shot(&mut a, &format!("layers_{name}_{text}"));
            page(&mut a, metronome::app::MenuPage::Layers);
            row(&mut a, "Accents");
            shot(&mut a, &format!("layers_menu_{name}_{text}"));
        }
    }
}
