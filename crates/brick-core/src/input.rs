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

#[cfg(test)]
mod tests {
    use super::*;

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
