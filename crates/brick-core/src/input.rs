use std::time::{Duration, Instant};

/// The Brick's buttons, independent of how a platform reports them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Button {
    Up,
    Down,
    Left,
    Right,
    A,
    B,
    X,
    Y,
    L1,
    R1,
    L2,
    R2,
    Select,
    Start,
    Menu,
    /// Brick's extra FN buttons (top, transparent).
    Fn1,
    Fn2,
}

impl Button {
    pub fn name(self) -> &'static str {
        match self {
            Button::Up => "UP",
            Button::Down => "DOWN",
            Button::Left => "LEFT",
            Button::Right => "RIGHT",
            Button::A => "A",
            Button::B => "B",
            Button::X => "X",
            Button::Y => "Y",
            Button::L1 => "L1",
            Button::R1 => "R1",
            Button::L2 => "L2",
            Button::R2 => "R2",
            Button::Select => "SELECT",
            Button::Start => "START",
            Button::Menu => "MENU",
            Button::Fn1 => "FN1",
            Button::Fn2 => "FN2",
        }
    }

    /// Buttons that auto-repeat while held.
    pub fn repeats(self) -> bool {
        matches!(self, Button::Up | Button::Down | Button::Left | Button::Right)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    Press(Button),
    /// Auto-repeat of a held button (D-pad only).
    Repeat(Button),
    Release(Button),
}

/// Software key repeat, so keyboard and gamepad behave the same.
pub struct Repeater {
    held: Vec<(Button, Instant)>,
    delay: Duration,
    rate: Duration,
}

impl Default for Repeater {
    fn default() -> Self {
        Self::new(Duration::from_millis(300), Duration::from_millis(70))
    }
}

impl Repeater {
    pub fn new(delay: Duration, rate: Duration) -> Self {
        Self { held: Vec::new(), delay, rate }
    }

    pub fn press(&mut self, b: Button, now: Instant) {
        if b.repeats() && !self.held.iter().any(|(h, _)| *h == b) {
            self.held.push((b, now + self.delay));
        }
    }

    pub fn release(&mut self, b: Button) {
        self.held.retain(|(h, _)| *h != b);
    }

    /// Repeat events that are due at `now`.
    pub fn poll(&mut self, now: Instant) -> Vec<Input> {
        let mut out = Vec::new();
        for (b, next) in &mut self.held {
            while *next <= now {
                out.push(Input::Repeat(*b));
                *next += self.rate;
            }
        }
        out
    }
}

/// Lets Menu act as a modifier: Menu + X is FN1 and Menu + Y is FN2. The stock firmware lets the
/// user assign its own actions to the FN buttons, so apps need another way to reach them.
///
/// Menu pressed and released on its own is reported as a Menu press on release.
#[derive(Default)]
pub struct MenuChords {
    menu_held: bool,
    used: bool,
    /// Chorded buttons still held, so their release maps like their press did.
    chorded: Vec<Button>,
}

impl MenuChords {
    fn target(b: Button) -> Option<Button> {
        match b {
            Button::X => Some(Button::Fn1),
            Button::Y => Some(Button::Fn2),
            _ => None,
        }
    }

    /// Passes one input through, adding what the app should see to `out`.
    pub fn filter(&mut self, input: Input, out: &mut Vec<Input>) {
        match input {
            Input::Press(Button::Menu) => {
                self.menu_held = true;
                self.used = false;
            }
            Input::Release(Button::Menu) => {
                if self.menu_held && !self.used {
                    out.push(Input::Press(Button::Menu));
                    out.push(Input::Release(Button::Menu));
                }
                self.menu_held = false;
            }
            Input::Press(b) if self.menu_held => {
                // any other button cancels the quit, so a slip never closes the app
                self.used = true;
                if let Some(t) = Self::target(b) {
                    self.chorded.push(b);
                    out.push(Input::Press(t));
                }
            }
            Input::Repeat(_) if self.menu_held => {}
            Input::Release(b) if self.chorded.contains(&b) => {
                self.chorded.retain(|c| *c != b);
                out.extend(Self::target(b).map(Input::Release));
            }
            other => out.push(other),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(inputs: &[Input]) -> Vec<Input> {
        let mut chords = MenuChords::default();
        let mut out = Vec::new();
        for i in inputs {
            chords.filter(*i, &mut out);
        }
        out
    }

    #[test]
    fn menu_alone_fires_on_release() {
        use Input::*;
        assert!(run(&[Press(Button::Menu)]).is_empty());
        let tap = [Press(Button::Menu), Release(Button::Menu)];
        assert_eq!(run(&tap), tap);
    }

    #[test]
    fn menu_chords_replace_fn_buttons_and_never_quit() {
        use Input::*;
        let got = run(&[Press(Button::Menu), Press(Button::X), Release(Button::Menu), Release(Button::X)]);
        assert_eq!(got, [Press(Button::Fn1), Release(Button::Fn1)]);
        let got = run(&[Press(Button::Menu), Press(Button::Y), Release(Button::Y), Release(Button::Menu)]);
        assert_eq!(got, [Press(Button::Fn2), Release(Button::Fn2)]);
        assert_eq!(run(&[Press(Button::Menu), Press(Button::A), Release(Button::Menu)]), []);
        assert_eq!(run(&[Press(Button::X), Release(Button::X)]), [Press(Button::X), Release(Button::X)]);
    }

    #[test]
    fn repeats_after_delay_only_for_dpad() {
        let t0 = Instant::now();
        let mut r = Repeater::new(Duration::from_millis(300), Duration::from_millis(100));
        r.press(Button::Left, t0);
        r.press(Button::A, t0);
        assert!(r.poll(t0 + Duration::from_millis(299)).is_empty());
        let ev = r.poll(t0 + Duration::from_millis(500));
        assert_eq!(ev, vec![Input::Repeat(Button::Left); 3]);
        r.release(Button::Left);
        assert!(r.poll(t0 + Duration::from_secs(2)).is_empty());
    }
}
