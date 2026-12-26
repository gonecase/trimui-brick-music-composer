//! Carnatic talas: lengths, signs, sounds and the picture.

mod common;
use brick_core::Button::*;
use common::*;
use metronome::app::{App, Mode};
use metronome::page::{Feature, Page};
use metronome::program::{Hit, Level};
use metronome::sounds::Sound;
use metronome::tala::{Act, Family, Tala, FIVE, PARTS};
use metronome::words;

fn tala(family: Family, jati: u32) -> Tala {
    Tala { family, jati, ..Tala::default() }
}

fn hits(t: &Tala, s: Sound) -> (f64, Vec<Hit>) {
    let p = t.program(s);
    (p.segments[0].beats, p.segments[0].hits.to_vec())
}

#[test]
fn all_lengths() {
    // tisra, chaturasra, khanda, misra, sankirna
    let table = [
        (Family::Dhruva, [11, 14, 17, 23, 29]),
        (Family::Matya, [8, 10, 12, 16, 20]),
        (Family::Rupaka, [5, 6, 7, 9, 11]),
        (Family::Jhampa, [6, 7, 8, 10, 12]),
        (Family::Triputa, [7, 8, 9, 11, 13]),
        (Family::Ata, [10, 12, 14, 18, 22]),
        (Family::Eka, [3, 4, 5, 7, 9]),
    ];
    for (family, lengths) in table {
        for (jati, length) in FIVE.into_iter().zip(lengths) {
            for nadai in FIVE {
                for kalai in [1, 2, 4] {
                    let t = Tala { nadai, kalai, ..tala(family, jati) };
                    assert_eq!(t.aksharas(), length, "{}", t.title());
                    let (beats, h) = hits(&t, Sound::Click);
                    assert_eq!(beats, (length * kalai as usize) as f64);
                    assert_eq!(h.len(), length * (kalai * nadai) as usize);
                    assert!(h.windows(2).all(|w| w[0].at < w[1].at) && h.iter().all(|h| (0.0..beats).contains(&h.at)));
                }
            }
        }
    }
}

#[test]
fn signs_of_the_hand() {
    let acts = |t: &Tala| t.angas().into_iter().flat_map(|a| a.acts).collect::<Vec<_>>();
    use Act::*;
    let adi = Tala::default();
    assert_eq!(adi.title(), "Adi");
    assert_eq!(acts(&adi), [Clap, Finger(0), Finger(1), Finger(2), Clap, Wave, Clap, Wave]);
    let jhampa = acts(&tala(Family::Jhampa, 7));
    assert_eq!(jhampa, [Clap, Finger(0), Finger(1), Finger(2), Finger(3), Finger(4), Finger(0), Clap, Clap, Wave]);
    // where the claps are
    for (jati, claps) in [(3, vec![0, 1]), (5, vec![0, 2, 3]), (7, vec![0, 3, 5]), (9, vec![0, 4, 6])] {
        let t = tala(Family::Chapu, jati);
        let got: Vec<usize> = acts(&t).iter().enumerate().filter(|(_, a)| **a == Clap).map(|(i, _)| i).collect();
        assert_eq!((t.aksharas(), got), (jati as usize, claps));
        let accents = hits(&t, Sound::Click).1.iter().filter(|h| h.level == Level::Accent).count();
        assert_eq!((accents, hits(&Tala { inner: false, ..t }, Sound::Click).1.len()), (if jati == 3 { 2 } else { 3 }, accents));
    }
}

#[test]
fn loudness() {
    let (_, h) = hits(&Tala { inner: false, ..Tala::default() }, Sound::Click);
    let loud: Vec<f32> = h.iter().map(|h| h.gain * h.level.gain()).collect();
    let (sam, clap, wave, finger) = (loud[0], loud[4], loud[5], loud[1]);
    assert!(sam > clap && clap > wave && wave > finger, "{loud:?}");
    let (_, h) = hits(&Tala::default(), Sound::Click);
    assert!(h[1].gain * h[1].level.gain() < finger);
}

#[test]
fn words_are_said() {
    let say = |t: &Tala, s, n| hits(t, s).1.iter().take(n).map(|h| words::name(h.word)).collect::<Vec<_>>().join(" ");
    let adi = Tala::default();
    assert_eq!(say(&adi, Sound::Count, 8), "one e and a two e and a");
    assert_eq!(say(&Tala { nadai: 3, ..adi.clone() }, Sound::Konnakol, 6), "tha ki ta tha ki ta");
    assert_eq!(say(&Tala { nadai: 3, kalai: 2, ..adi }, Sound::Count, 7), "one trip let one trip let two");
    assert_eq!(say(&tala(Family::Chapu, 7), Sound::Konnakol, 7), "tha ki ta tha ka dhi mi");
    // a long tala counts in each anga
    let long = Tala { inner: false, ..tala(Family::Dhruva, 9) };
    assert_eq!(say(&long, Sound::Count, 12), "one two three four five six seven eight nine one two one");
}

#[test]
fn eduppu() {
    let find = |eduppu| {
        let t = Tala { eduppu, ..Tala::default() };
        hits(&t, Sound::Click).1.iter().filter(|h| h.sound != Sound::Click).map(|h| (h.at, h.layer)).collect::<Vec<_>>()
    };
    assert_eq!(find(0), []);
    assert_eq!(find(PARTS / 2), [(0.5, 1)]);
    assert_eq!(find(-PARTS * 3 / 4), [(7.25, 1)]);
    // each step has a name, and another nadai moves it to one of its own parts
    let mut t = Tala::default();
    let value = |t: &Tala| t.lines().into_iter().find(|l| l.label == "Eduppu").unwrap().value;
    let mut seen = vec![value(&t)];
    for _ in 0..6 {
        t.change(5, 1);
        seen.push(value(&t));
    }
    assert_eq!(seen, ["on sam", "1/4 after sam", "1/2 after sam", "3/4 after sam", "1 after sam", "1 1/2 after sam", "2 after sam"]);
    (0..3).for_each(|_| t.change(5, -1));
    t.change(2, -1);
    assert_eq!(value(&t), "2/3 after sam");
}

#[test]
fn lines_for_chapu_and_wrong_values() {
    let labels = |t: &Tala| t.lines().into_iter().map(|l| l.label).collect::<Vec<_>>();
    assert!(labels(&Tala::default()).contains(&"Kalai".to_string()));
    let chapu = labels(&tala(Family::Chapu, 7));
    assert!(!chapu.contains(&"Kalai".to_string()) && !chapu.contains(&"Nadai".to_string()));
    for json in [
        r#"{"jati":0,"nadai":0,"kalai":0,"eduppu":-2147483648}"#,
        r#"{"family":"chapu","jati":4294967295,"nadai":77,"kalai":3,"eduppu":2147483647}"#,
        r#"{"family":"dhruva","jati":6}"#,
    ] {
        let mut t: Tala = serde_json::from_str(json).unwrap();
        let (beats, h) = hits(&t, Sound::Count);
        assert!(h.iter().all(|h| (0.0..beats).contains(&h.at)));
        t.title();
        (0..9).for_each(|r| t.change(r, 1));
        assert_eq!(serde_json::from_str::<Tala>(&serde_json::to_string(&t).unwrap()).unwrap(), t);
    }
}

fn play(t: Tala, bpm: u32, secs: f32, text: u32, name: &str) -> App {
    let (mut a, e) = app();
    (a.mode, a.tala, a.prefs.text) = (Mode::Tala, t, text);
    a.set_bpm(bpm);
    if secs > 0.0 {
        press(&mut a, &[Start]);
        run(&mut a, &e, secs);
    }
    shot(&mut a, &format!("tala_{name}"));
    a
}

#[test]
fn pictures() {
    let late = Tala { eduppu: PARTS / 2, ..Tala::default() };
    play(late.clone(), 60, 0.0, 100, "adi_still");
    let long = Tala { nadai: 9, kalai: 4, eduppu: -PARTS / 2, ..tala(Family::Dhruva, 9) };
    for text in [100, 160] {
        play(late.clone(), 60, 2.3, text, &format!("adi_{text}"));
        play(long.clone(), 300, 11.1, text, &format!("long_{text}"));
        play(tala(Family::Chapu, 7), 120, 1.6, text, &format!("chapu_{text}"));
        play(Tala { eduppu: -PARTS * 3 / 2, ..tala(Family::Ata, 5) }, 60, 6.1, text, &format!("ata_{text}"));
    }
    let mut a = play(late, 60, 5.1, 160, "adi_wave");
    press(&mut a, &[Fn1, Down, Down, Down, A, Down, Down, Down, Down, Down]);
    shot(&mut a, "tala_menu_160");
}
