//! Plays the drills with made-up buttons and time, and draws every state for review.

use brick_core::{theme_index, Button, Canvas, SCREEN_H, SCREEN_W, THEMES};
use satb::model::step_to_midi;
use satb::names::Rng;
use sight::course::{Place, STEPS, UNITS};
use sight::drills::{gaps, Drill, Kind, Outcome, Phase, Setup, Summary};
use sight::facts::Tag;
use sight::music::{generate, Choice, Meter, Piece, Request, OPEN};
use std::time::{Duration, Instant};

struct Player {
    d: Drill,
    now: Instant,
    /// Sounds asked for, by number of tones.
    heard: Vec<usize>,
}

impl Player {
    fn new(kind: Kind, setup: Setup, seed: u64) -> Player {
        let mut p = Player { d: Drill::new(kind, setup, seed), now: Instant::now(), heard: Vec::new() };
        p.d.update(p.now);
        p
    }

    fn wait(&mut self, ms: u64) {
        for _ in 0..ms / 50 {
            self.now += Duration::from_millis(50);
            self.d.update(self.now);
            self.heard.extend(self.d.sound().map(|s| s.tones.len()));
        }
    }

    fn press(&mut self, b: Button) -> Outcome {
        self.wait(300);
        let out = self.d.input(b);
        self.heard.extend(self.d.sound().map(|s| s.tones.len()));
        out
    }

    /// From "Get ready" or a question to the answer.
    fn to(&mut self, phase: Phase) {
        for _ in 0..4 {
            if self.d.phase() == phase {
                return;
            }
            self.press(Button::A);
        }
        panic!("{phase:?} does not come");
    }

    /// Answer every card, with `right` for the number of the answer.
    fn round(&mut self, right: impl Fn(usize) -> bool) -> (usize, Summary) {
        for n in 0..100 {
            self.to(Phase::Answer);
            if let Outcome::Finished(s) = self.press(if right(n) { Button::A } else { Button::B }) {
                assert_eq!(self.d.phase(), Phase::Done);
                return (n + 1, s);
            }
        }
        panic!("the round does not end");
    }
}

fn setup(id: &str, step: usize) -> Setup {
    Setup::from_course(Place { unit: sight::course::find(id).unwrap(), step: step - 1 })
}

/// A card is correct music that fits the setup.
fn check(p: &Piece, s: &Setup, what: &str) {
    let mut t = 0;
    for n in &p.notes {
        assert_eq!(n.start, t, "{what}: no gaps");
        t += n.ticks;
        for x in &n.pitches {
            assert_eq!(x.midi, OPEN[x.string as usize] + x.fret, "{what}");
            if p.rhythm {
                continue;
            }
            let bar = p.bars[p.bar_at(n.start)];
            assert_eq!(x.midi as i32, step_to_midi(x.step, x.alter), "{what}");
            assert!((bar.position..=bar.position + 4).contains(&x.fret), "{what}: fret {} in {}", x.fret, bar.position);
            assert!((s.strings.0..=s.strings.1).contains(&x.string), "{what}: string {}", x.string);
        }
    }
    assert_eq!(t, p.total(), "{what}: full bars");
    assert!(!p.notes[0].tied && !p.pickup && p.bass.is_empty(), "{what}");
    assert!(p.notes.iter().any(|n| !n.pitches.is_empty()), "{what}: only rests");
    for (i, b) in p.bars.iter().enumerate() {
        assert_eq!(b.start, i as u32 * p.meter.ticks(), "{what}");
        if !p.rhythm {
            assert!(s.positions.contains(&b.position) && s.keys.contains(&(b.key, b.minor)), "{what}: {b:?}");
        }
    }
}

#[test]
fn every_round_can_be_played() {
    for kind in Kind::ALL {
        let mut p = Player::new(kind, setup("3.7", 4), 5);
        assert_eq!(p.d.phase(), Phase::Ready);
        let (answers, s) = p.round(|_| true);
        assert_eq!((answers, s.right, s.of), (kind.cards(), kind.cards() as u32, kind.cards() as u32));
        assert!(s.seconds > 3 && s.work.is_empty() && s.hard().is_empty());
        let bars = if kind == Kind::Hear { 2 } else { 1 };
        let positions: u32 = s.facts.iter().filter(|(k, _)| k.starts_with("pos:")).map(|x| x.1[0]).sum();
        assert_eq!(positions, bars * s.of, "{kind:?}: {:?}", s.facts);
        assert!(s.facts.iter().all(|(k, n)| n[1] == 0 && Tag::parse(k).is_some()));
        assert!(p.heard.iter().filter(|&&n| n > 0).count() >= kind.cards(), "every answer is heard");
        assert!(p.d.partial().is_none());
        // and once more
        assert_eq!(p.press(Button::A), Outcome::None);
        assert_eq!((p.d.phase(), p.d.partial()), (Phase::Ready, None));
        assert_eq!(p.round(|_| true).1.right, kind.cards() as u32);
        assert_eq!(p.press(Button::B), Outcome::Close);
    }
}

#[test]
fn missed_cards_come_back() {
    let mut p = Player::new(Kind::Find, setup("1.1", 1), 3);
    p.to(Phase::Answer);
    let missed = p.d.card().unwrap().pitch();
    p.press(Button::B);
    let mut seen = Vec::new();
    for _ in 0..4 {
        p.to(Phase::Answer);
        seen.push((p.d.card().unwrap().pitch(), p.d.card().unwrap().first));
        p.press(Button::A);
    }
    assert_eq!(seen[3], (missed, Some(false)), "after three others");
    assert!(seen[..3].iter().all(|x| x.1.is_none()));
    let s = p.round(|_| true).1;
    assert_eq!((s.right, s.of), (11, 12));
    assert_eq!((s.work[0].pitch, s.work[0].missed), (missed, true));
    assert_eq!(s.facts["pos:0"], [12, 1]);
    // always wrong: it ends all the same
    for kind in Kind::ALL {
        let (answers, s) = Player::new(kind, setup("4.6", 4), 9).round(|_| false);
        assert_eq!((answers, s.right), (kind.cards() * 3, 0));
    }
}

#[test]
fn the_clock() {
    let mut p = Player::new(Kind::Find, setup("1.2", 1), 3);
    p.wait(3900);
    assert_eq!(p.d.phase(), Phase::Ready);
    p.wait(200);
    assert_eq!(p.d.phase(), Phase::Ask);
    p.wait(3800);
    assert_eq!(p.d.phase(), Phase::Ask);
    p.wait(200);
    assert_eq!(p.d.phase(), Phase::Answer);
    // the button for "show" came just too late: it does not count as right
    p.d.input(Button::A);
    assert_eq!(p.d.phase(), Phase::Answer);
    assert!(p.d.card().unwrap().first.is_none());
    p.press(Button::A);
    assert_eq!(p.d.phase(), Phase::Ask);
    // 2 to 10 seconds, then no limit
    for _ in 0..20 {
        p.press(Button::Up);
    }
    assert_eq!(p.d.time(), 0);
    p.wait(100_000);
    assert_eq!(p.d.phase(), Phase::Ask);
    p.press(Button::L2);
    assert_eq!(p.d.time(), 10_000);
    for _ in 0..20 {
        p.d.input(Button::Down);
    }
    assert_eq!(p.d.time(), 2000);
    // leaving keeps what was answered
    assert_eq!(p.d.partial().map(|s| (s.right, s.of)), Some((1, 1)));
    p.wait(3000);
    assert_eq!(p.press(Button::Menu), Outcome::Close);
    assert_eq!(p.heard.last(), Some(&0), "silent after leaving");
}

#[test]
fn time_follows_the_answers() {
    let mut p = Player::new(Kind::Pattern, setup("4.1", 4), 3);
    assert_eq!(p.d.time(), 2000);
    p.wait(4100);
    assert_eq!(p.d.phase(), Phase::Ask);
    p.wait(2100);
    assert_eq!(p.d.phase(), Phase::Hidden);
    p.wait(30_000);
    assert_eq!(p.d.phase(), Phase::Hidden, "playing takes as long as it takes");
    for _ in 0..3 {
        p.to(Phase::Answer);
        p.press(Button::A);
    }
    assert_eq!(p.d.time(), 1750);
    p.d.input(Button::Up);
    assert_eq!(p.d.time(), 2000);
    p.to(Phase::Answer);
    p.press(Button::B);
    assert_eq!(p.d.time(), 2500);
    p.round(|_| false);
    assert_eq!(p.d.time(), 5000);
    // a new round goes on with the time that was found
    p.press(Button::A);
    assert_eq!(p.d.time(), 5000);
    assert_eq!(Drill::new(Kind::Pattern, setup("4.1", 4), 1).with_time(0).time(), 1000);
    assert_eq!(Drill::new(Kind::Find, setup("4.1", 4), 1).with_time(0).time(), 0);
}

#[test]
fn cards_fit_every_unit() {
    for (unit, u) in UNITS.iter().enumerate() {
        for step in 0..STEPS.len() {
            let s = Setup::from_course(Place { unit, step });
            for kind in Kind::ALL {
                for seed in 1..=4 {
                    let mut p = Player::new(kind, s.clone(), seed);
                    let what = format!("{} {kind:?}", u.id);
                    for _ in 0..kind.cards() {
                        let card = p.d.card().unwrap();
                        check(&card.piece, &s, &what);
                        assert_eq!(card.piece.rhythm, step == 1 && kind == Kind::Pattern, "{what}");
                        assert_eq!(card.piece.bars.len(), if kind == Kind::Hear { 2 } else { 1 });
                        p.to(Phase::Answer);
                        p.press(Button::A);
                    }
                }
            }
        }
    }
    let s = setup("3.7", 4);
    assert_eq!((s.positions.len(), s.keys.len(), s.strings), (2, 4, (3, 5)));
    assert_eq!(setup("7.4", 1).keys.len(), 8);
}

#[test]
fn odd_setups_work() {
    let base = setup("1.1", 4);
    let odd = [
        Setup { positions: vec![], keys: vec![], meters: vec![], strings: (9, 9), rhythm: 0, leaps: 0, ..base.clone() },
        Setup { positions: vec![200], keys: vec![(-50, true)], strings: (5, 0), rhythm: 99, leaps: 99, chromatic: true, ..base.clone() },
        Setup { positions: vec![12, 0], keys: vec![(7, true), (-7, false)], strings: (0, 0), chromatic: true, ..base.clone() },
        Setup { meters: vec![Meter { beats: 7, unit: 3 }], strings: (2, 2), ..base.clone() },
        Setup { meters: Meter::ALL.to_vec(), rhythm: 7, leaps: 30, rhythm_only: true, ..base },
    ];
    let mut c = Canvas::new(SCREEN_W, SCREEN_H);
    for (i, s) in odd.iter().enumerate() {
        for kind in Kind::ALL {
            let mut p = Player::new(kind, s.clone().with_weak(vec![64, 0], vec![Tag::Position(12), Tag::Ledger]), i as u64);
            p.d.draw(&mut c, &THEMES[0], 28.0, None);
            p.to(Phase::Answer);
            p.d.draw(&mut c, &THEMES[0], 28.0, None);
            p.round(|n| n % 2 == 0);
            p.d.draw(&mut c, &THEMES[0], 28.0, None);
        }
    }
}

#[test]
fn free_practice_has_drills() {
    for level in [1, 5, 12, 20, 30] {
        for position in [None, Some(0), Some(7), Some(12)] {
            let s = Setup::from_level(level, &Request { position, accidentals: Choice::Auto, ..Default::default() });
            assert!(position.is_none_or(|p| s.positions == [p]));
            for kind in Kind::ALL {
                check(&Player::new(kind, s.clone(), 2).d.card().unwrap().piece, &s, &format!("level {level} {kind:?}"));
            }
        }
    }
}

#[test]
fn weak_notes_come_more_often() {
    let low = [40, 41, 43, 45];
    let count = |weak: &[u8]| {
        let mut n = 0;
        for seed in 1..=60 {
            let mut p = Player::new(Kind::Find, setup("1.2", 1).with_weak(weak.to_vec(), vec![]), seed);
            for _ in 0..12 {
                n += low.contains(&p.d.card().unwrap().pitch().midi) as u32;
                p.to(Phase::Answer);
                p.press(Button::A);
            }
        }
        n
    };
    let (weak, plain) = (count(&low), count(&[]));
    assert!(weak * 2 > plain * 3, "{weak} {plain}");
}

#[test]
fn gaps_leave_the_ends() {
    let mut rng = Rng::new(4);
    let mut two = 0;
    for bars in [4, 8, 12, 16, 24, 32] {
        for seed in 0..200 {
            let mut p = generate(if seed % 2 == 0 { 3 } else { 15 }, &Request { bars: Some(bars), ..Default::default() }, &mut rng);
            let g = gaps(&p, &mut rng);
            let up = p.pickup as usize;
            assert_eq!(g.len(), p.bars.len());
            assert!(!g[..2 + up].contains(&true) && !g[g.len() - 1]);
            let n = g.iter().filter(|&&x| x).count();
            assert!(n >= 1 && n <= bars as usize / 4 && n <= 8, "{n} of {bars}");
            assert!(!g.windows(3).any(|w| w == [true; 3]));
            two += g.windows(2).any(|w| w == [true; 2]) as u32;
            // too short for a gap
            p.bars.truncate(3);
            assert!(!gaps(&p, &mut rng).contains(&true));
            p.bars.clear();
            assert!(gaps(&p, &mut rng).is_empty());
        }
    }
    assert!(two > 200);
}

// ---- pictures ------------------------------------------------------------

fn shot(p: &Player, name: &str, theme: &str, zoom: u32, learn: bool) {
    let mut c = Canvas::new(SCREEN_W, SCREEN_H);
    let px = 28.0 * zoom as f32 / 100.0;
    let line_h = (px * 1.43).round();
    let learn_y = learn.then_some(SCREEN_H as f32 - 20.0 - line_h - line_h - 16.0);
    let t = &THEMES[theme_index(theme)];
    p.d.draw(&mut c, t, px, learn_y);
    if let Some(y) = learn_y {
        c.rect(0.0, y, SCREEN_W as f32, line_h + 16.0, t.accent);
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/snapshots");
    let name = format!("sight_drill_{name}_{}_{zoom}{}.png", theme.to_lowercase(), if learn { "_learn" } else { "" });
    c.save_png(dir.join(name)).unwrap();
}

fn shots(p: &Player, name: &str) {
    for theme in ["Midnight", "Paper"] {
        for zoom in [70, 100, 160] {
            shot(p, name, theme, zoom, false);
        }
    }
    shot(p, name, "Midnight", 160, true);
}

#[test]
fn pictures() {
    for (kind, name, id, step) in [(Kind::Find, "find", "5.4", 4), (Kind::Name, "name", "2.4", 1), (Kind::Pattern, "pattern", "6.6", 4), (Kind::Hear, "hear", "5.3", 4)] {
        let mut p = Player::new(kind, setup(id, step), 7);
        shots(&p, &format!("{name}_1_ready"));
        p.to(Phase::Ask);
        p.wait(1200);
        shots(&p, &format!("{name}_2_ask"));
        if kind == Kind::Pattern {
            p.to(Phase::Hidden);
            shots(&p, &format!("{name}_3_hidden"));
        }
        p.to(Phase::Answer);
        shots(&p, &format!("{name}_4_answer"));
        for right in [true, false, true, true] {
            p.to(Phase::Answer);
            p.press(if right { Button::A } else { Button::B });
        }
        shots(&p, &format!("{name}_5_later"));
        p.round(|n| n % 4 != 1);
        shots(&p, &format!("{name}_6_summary"));
    }
    // both ends of the neck, open strings, a rhythm, many beats
    let wide = Setup { positions: vec![12], keys: vec![(-6, false)], strings: (0, 5), ..setup("5.3", 4) };
    for (i, s) in [wide, Setup { positions: vec![0], keys: vec![(4, false)], ..setup("1.2", 1) }].into_iter().enumerate() {
        let mut p = Player::new(Kind::Find, s, 2);
        p.to(Phase::Answer);
        while p.d.card().is_some_and(|c| c.pitch().string > 0 || (i == 1 && c.pitch().fret > 0)) {
            p.press(Button::A);
            if p.d.phase() == Phase::Done {
                break;
            }
            p.to(Phase::Answer);
        }
        shots(&p, &format!("end_{i}"));
    }
    let mut p = Player::new(Kind::Pattern, setup("7.1", 2), 2);
    p.to(Phase::Ask);
    shots(&p, "rhythm_ask");
    p.to(Phase::Hidden);
    shots(&p, "rhythm_hidden");
    let busy = Setup { meters: vec![Meter { beats: 12, unit: 8 }], keys: vec![(-5, false)], ..setup("7.4", 4) };
    for (kind, name) in [(Kind::Pattern, "busy"), (Kind::Hear, "busy_hear")] {
        let mut p = Player::new(kind, busy.clone(), 3);
        p.to(Phase::Ask);
        shots(&p, name);
    }
}
