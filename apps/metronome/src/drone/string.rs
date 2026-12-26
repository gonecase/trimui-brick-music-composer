//! One tanpura string, worked out from its physics.
//!
//! The string is a sum of modes (sine shapes), each one ringing by itself. A cotton thread holds its
//! end, and just after the thread the string lies over the bridge. There the bridge can push but not
//! pull: the string touches it and leaves it in every swing. That passes energy from the low
//! modes to the high ones for seconds, and since a stiff string carries high tones faster, the bright
//! part moves slowly down through the overtones: the jivari. After van Walstijn, Bridges and
//! Mehes, "A real-time synthesis oriented tanpura model" (2016), with one point of contact.

use brick_audio::SAMPLE_RATE;
use std::f64::consts::PI;

const LANES: usize = 8;
/// No modes above this; the bridge would only make harshness there.
const TOP: f64 = 9000.0;
/// Stiffness: how much sharp the high modes are.
const STIFF: f64 = 1.8e-5;
/// Where a string of 130 Hz meets the bridge, as a part of its length. Players set the thread of each string so
/// that it blooms well; on a lower string that is a little further from the bridge.
const BRIDGE: f64 = 0.0105;
/// How hard the bridge is for that string, times the pull of the string. Lower ones are softer: a hard contact
/// turns their long swings into noise.
const HARD: f64 = 250.0;
/// Height of the bridge there; a little too low, so a string that hardly moves gets clear of it.
const HEIGHT: f64 = -0.0003;
/// Touching the bridge makes the string a little shorter: how much sharper it sounds.
const SHARP: f64 = 1.0016;

/// How one pluck differs from another.
#[derive(Clone, Copy)]
pub struct Finger {
    /// Place on the string, 0.5 = the middle.
    pub place: f64,
    /// Length of the push in swings of the string; short is brighter.
    pub push: f64,
}

/// The same for 8 modes at a time, which the compiler turns into fast code.
#[derive(Clone, Copy, Default)]
struct Modes {
    /// Now, and the last change.
    y: [f32; LANES],
    d: [f32; LANES],
    keep: [f32; LANES],
    pull: [f32; LANES],
    /// How much a mode moves at the bridge, and how a push moves it there and at the finger.
    shape: [f32; LANES],
    bridge: [f32; LANES],
    finger: [f32; LANES],
    /// How much of it is heard.
    heard: [f32; LANES],
}

/// How well the gourd and the top plate carry a tone.
fn body(hz: f64) -> f64 {
    let bump = |at: f64, wide: f64, up: f64| up * (-((hz / at).log2() / wide).powi(2)).exp();
    (0.5 + bump(210.0, 0.5, 0.7) + bump(520.0, 0.5, 0.6) + bump(1300.0, 0.8, 0.6)) / (1.0 + (hz / 4200.0).powi(4)).sqrt()
}

/// How fast a tone fades, per second.
fn loss(hz: f64) -> f64 {
    0.18 + 0.16 * hz / 1000.0 + 0.012 * (hz / 1000.0).powi(3)
}

/// The sound of one pluck.
pub fn pluck(hz: f64, finger: Finger, samples: usize) -> Vec<f32> {
    let dt = 1.0 / SAMPLE_RATE as f64;
    let base = hz / SHARP;
    let bridge = BRIDGE * (130.0 / hz).powf(0.6);
    let tone = |i: f64| i * base * (1.0 + STIFF * i * i).sqrt();
    let count = (1..).take_while(|&i| tone(i as f64) < TOP).count();
    let mut modes = vec![Modes::default(); count.div_ceil(LANES)];
    // units: length 1, mass 1; so the pull of the string is (2 * base)^2
    let pull = (2.0 * base).powi(2);
    let mut give = 0.0;
    for n in 0..count {
        let (m, k, i) = (&mut modes[n / LANES], n % LANES, n as f64 + 1.0);
        let (w, r) = (2.0 * PI * tone(i) * dt, (-loss(tone(i)) * dt).exp());
        let push = 2.0 * dt * dt * r * w.sin() / w;
        let (at_bridge, at_finger) = ((i * PI * bridge).sin(), (i * PI * finger.place).sin());
        m.keep[k] = (r * r) as f32;
        m.pull[k] = (1.0 - 2.0 * r * w.cos() + r * r) as f32;
        m.shape[k] = at_bridge as f32;
        m.bridge[k] = (push * at_bridge * pull) as f32;
        m.finger[k] = (push * at_finger * pull) as f32;
        // The wood turns every tone by its own amount. Signs after Rudin and Shapiro do that: without them all
        // overtones peak at the same moment and the sound is one sharp spike in each swing.
        let turned = if (n & (n >> 1)).count_ones() % 2 == 1 { -1.0 } else { 1.0 };
        m.heard[k] = (turned * i * body(tone(i))) as f32;
        give += push * at_bridge * at_bridge * pull;
    }
    let (give, hard, height) = (give as f32, (HARD * hz / 130.0) as f32, HEIGHT as f32);
    let pushed = (finger.push / (hz * dt)) as usize;
    let (mut touch, mut before, mut now) = (0.0f32, 0.0f32, 0.0f32);
    let (mut slow, mut out) = (0.0f32, Vec::with_capacity(samples));
    for n in 0..samples {
        let push = if n < pushed { (0.5 - 0.5 * (2.0 * PI * n as f64 / pushed as f64).cos()) as f32 } else { 0.0 };
        let (mut u, mut s) = ([0.0f32; LANES], [0.0f32; LANES]);
        for m in &mut modes {
            for k in 0..LANES {
                // finish the last step with the push of the bridge, then swing on
                let f = m.bridge[k] * touch;
                let y = m.y[k] + f;
                s[k] += m.heard[k] * y;
                let d = m.keep[k] * (m.d[k] + f) - m.pull[k] * y + m.finger[k] * push;
                m.d[k] = d;
                m.y[k] = y + d;
                u[k] += m.shape[k] * m.y[k];
            }
        }
        let free: f32 = u.iter().sum();
        touch = contact(before - height, free - height, give, hard);
        (before, now) = (now, free + give * touch);
        let s: f32 = s.iter().sum();
        // the bridge pushes to one side only: take out the part that does not swing
        slow += (s - slow) * 0.003;
        out.push(s - slow);
    }
    out
}

/// Push of the bridge that makes the string gain and lose the same energy there. `before` is the place
/// two samples apart from the one looked for, `free` is where it would go without the bridge;
/// below 0 is inside the bridge.
fn contact(before: f32, free: f32, give: f32, hard: f32) -> f32 {
    let half = hard * 0.5;
    if before < 0.0 {
        let push = half * (-before - free) / (1.0 + give * half);
        if free + give * push <= 0.0 {
            return push;
        }
        // leaves the bridge
        let b = free - before;
        let gone = 0.5 * (b + (b * b + 4.0 * give * half * before * before).sqrt());
        return half * before * before / gone.max(1e-12);
    }
    if free >= 0.0 {
        return 0.0;
    }
    // comes down on it
    let (a, g) = (before - free, give * half);
    let mid = a + 2.0 * g * before;
    let down = (mid + (mid * mid - 4.0 * (1.0 + g) * g * before * before).max(0.0).sqrt()) / (2.0 * (1.0 + g));
    let deep = down - before;
    half * deep * deep / down.max(1e-12)
}
