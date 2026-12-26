//! Faults that a review found; each must stay away.

mod common;
use brick_core::Button::*;
use common::*;
use metronome::app::{MenuPage, Mode};
use metronome::page::Page;
use metronome::practice::Keep;
use metronome::saved;

/// Open a page by its line on the first page: 2 beats, 5 phrase, 6 practice, 8 drone, 9 saved.
fn page(a: &mut metronome::App, row: usize) {
    press(a, &[Fn1]);
    (0..row).for_each(|_| press(a, &[Down]));
    press(a, &[A]);
}

fn folder(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("metronome-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn menu_closes_a_selection_first_and_a_rhythm_is_not_lost() {
    let dir = folder("last");
    let mut a = app().0.with_data(dir.clone());
    page(&mut a, 5);
    press(&mut a, &[Fn1, A, B, B]);
    let notes = a.phrase.notes.clone();
    a.input_hold(&[Right]);
    press(&mut a, &[Menu]);
    assert!(!brick_core::App::should_quit(&a));
    press(&mut a, &[Menu]);
    assert!(brick_core::App::should_quit(&a));
    let mut a = app().0.with_data(dir.clone());
    assert_eq!(a.mode, Mode::Plain);
    page(&mut a, 9);
    press(&mut a, &[Down, A]);
    assert_eq!((a.mode, &a.phrase.notes), (Mode::Phrase, &notes));
    std::fs::remove_dir_all(dir).unwrap();
}

trait Hold {
    fn input_hold(&mut self, buttons: &[brick_core::Button]);
}

impl Hold for metronome::App {
    /// Press buttons while Select is held.
    fn input_hold(&mut self, buttons: &[brick_core::Button]) {
        use brick_core::{App, Input};
        self.input(Input::Press(Select));
        press(self, buttons);
        self.input(Input::Release(Select));
    }
}

#[test]
fn damaged_setups_are_put_aside() {
    let dir = folder("damaged");
    let good = saved::Setup { name: "good".into(), ..Default::default() };
    let mut bytes = serde_json::to_vec(&[good.clone(), good]).unwrap();
    let at = bytes.windows(4).rposition(|w| w == b"good").unwrap();
    bytes[at] = 0xFF;
    std::fs::write(dir.join("saved.json"), &bytes).unwrap();
    let (list, whole) = saved::load(&dir);
    assert_eq!((list.len(), whole), (2, false));
    assert_eq!(std::fs::read(dir.join("saved.damaged-1.json")).unwrap(), bytes);
    // one bad entry does not take the others with it
    std::fs::write(dir.join("saved.json"), r#"[{"name":"a"},{"name":"b","mode":"unheard"},{"name":"c","beat":{"beats":[]}}]"#).unwrap();
    let (list, whole) = saved::load(&dir);
    assert_eq!((list.len(), whole, dir.join("saved.damaged-2.json").exists()), (2, false, true));
    assert!(saved::load(&dir).1);
    let (mut a, _) = app();
    a.open(saved::Setup { mode: Mode::Beat, ..list[1].clone() });
    shot(&mut a, "opened_damaged");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn speeding_up_counts_from_when_it_is_set() {
    let (mut a, e) = app();
    a.set_bpm(120);
    page(&mut a, 2);
    press(&mut a, &[Fn1, Start]);
    run(&mut a, &e, 40.0);
    page(&mut a, 6);
    press(&mut a, &[Down, Down, Down, Down, Right, Down, Left, Left, Down]);
    (0..8).for_each(|_| press(&mut a, &[Right]));
    assert_eq!((a.practice.climb, a.practice.every, a.practice.top), (1, 1, 160));
    run(&mut a, &e, 0.1);
    assert!(a.bpm <= 121, "{}", a.bpm);
    run(&mut a, &e, 20.0);
    let now = a.bpm;
    assert!((128..134).contains(&now), "{now}");
    // another meter goes on from here, and stopping goes back
    press(&mut a, &[Fn1]);
    page(&mut a, 2);
    press(&mut a, &[Right]);
    run(&mut a, &e, 2.0);
    assert!(a.bpm >= now && a.bpm < now + 4, "{}", a.bpm);
    press(&mut a, &[Fn1, Start]);
    assert_eq!(a.bpm, 120);
}

#[test]
fn the_timer_counts_from_when_it_is_set() {
    let (mut a, e) = app();
    press(&mut a, &[Start]);
    run(&mut a, &e, 65.0);
    page(&mut a, 6);
    press(&mut a, &[Up, Right]);
    run(&mut a, &e, 58.0);
    assert!(a.status().playing);
    run(&mut a, &e, 3.0);
    assert!(!a.status().playing);
    assert_eq!(a.message, "1 minute done");
}

#[test]
fn fewer_clicks_know_the_bar() {
    use metronome::page::Feature;
    use metronome::sounds::Sound;
    let clicks = |beats: u32, keep: Keep| -> Vec<f64> {
        let mut p = metronome::phrase::Phrase::default();
        (p.beats, p.sound) = (beats, Some(Sound::Wood));
        let practice = metronome::practice::Practice { keep, ..Default::default() };
        let q = practice.apply(&p.program(Sound::Click), Sound::Click);
        assert_eq!(q.segments[0].hits.iter().filter(|h| h.written).count(), p.notes.len());
        q.segments[0].hits.iter().filter(|h| !h.written).map(|h| h.at).collect()
    };
    assert_eq!(clicks(4, Keep::First), [0.0, 4.0]);
    assert_eq!(clicks(3, Keep::Backbeat), [1.0, 4.0, 7.0]);
    // the plain click has beats 2 and 4 as well
    let (mut a, e) = app();
    a.practice.keep = Keep::Backbeat;
    press(&mut a, &[Start]);
    assert!(run(&mut a, &e, 4.0) > 0.1);
}

#[test]
fn a_change_does_not_count_in_again() {
    let (mut a, e) = app();
    page(&mut a, 2);
    a.practice.count_in = 4;
    press(&mut a, &[Start]);
    run(&mut a, &e, 5.5);
    press(&mut a, &[Right]);
    run(&mut a, &e, 1.0);
    assert!(!a.now(&a.status()).lead);
}

#[test]
fn the_menu_tells_the_truth() {
    let dir = folder("drone");
    let mut a = app().0.with_data(dir.clone());
    press(&mut a, &[Fn2, Menu]);
    let mut a = app().0.with_data(dir.clone());
    assert_eq!(a.lines(MenuPage::Drone)[0].value, "on with Start");
    page(&mut a, 8);
    press(&mut a, &[Right]);
    assert!(a.drone_on());
    assert_eq!(a.lines(MenuPage::Drone)[0].value, "on");
    // tempo from the first page, also with a rhythm that is being written
    press(&mut a, &[B]);
    (0..7).for_each(|_| press(&mut a, &[Up]));
    press(&mut a, &[Right]);
    assert_eq!(a.bpm, 61);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_song_never_starts_a_whole_cycle_away() {
    let mut t = metronome::tala::Tala::default();
    (0..20).for_each(|_| t.change(0, 1));
    for tala in 0..12 {
        (0..20).for_each(|_| (0..8).for_each(|row| if t.lines()[row.min(t.lines().len() - 1)].label == "Eduppu" { t.change(row, 1) }));
        assert!(t.song() > 0.0, "{tala}: {:?}", t.lines()[0]);
        t.change(0, -1);
    }
}

#[test]
fn a_voice_counts_only_what_is_played() {
    use metronome::page::Feature;
    use metronome::phrase::{note::beat, Phrase};
    use metronome::sounds::Sound;
    use metronome::words::name;
    let said = |p: &metronome::program::Program, sound| {
        p.segments[0].hits.iter().filter(|h| h.sound == sound).map(|h| name(h.word)).collect::<Vec<_>>().join(" ")
    };
    // eighth and two sixteenths; two sixteenths and eighth; two eighths; quarter
    let mut p = Phrase::default();
    p.notes = [3, 4, 1, 0].into_iter().flat_map(beat).collect();
    let q = p.program(Sound::Count);
    assert_eq!(said(&q, Sound::Count), "one and a two e and three and four");
    // the beats click under it, they do not speak
    assert_eq!(q.segments[0].hits.iter().filter(|h| h.sound == Sound::Click).count(), 4);
    assert_eq!(p.program(Sound::Click).segments[0].hits.iter().filter(|h| h.sound == Sound::Wood).count(), 9);
    p.sound = Some(Sound::Wood);
    assert_eq!(said(&p.program(Sound::Count), Sound::Count), "one two three four");
}
