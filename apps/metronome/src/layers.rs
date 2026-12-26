//! Not written yet.

use crate::page::{Feature, Line, Now, Page};
use crate::program::{Cycle, Hit, Level, Program};
use crate::sounds::Sound;
use crate::view::Look;
use brick_core::Canvas;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layers {}

impl Page for Layers {
    fn lines(&self) -> Vec<Line> {
        vec![Line::info("Not written yet", "", "")]
    }

    fn change(&mut self, _row: usize, _d: i32) {}
}

impl Feature for Layers {
    fn title(&self) -> String {
        "layers".into()
    }

    fn program(&self, sound: Sound) -> Program {
        Program::repeat(&Cycle::new(1.0, vec![Hit::new(0.0, sound, Level::Normal)]))
    }

    fn draw(&self, _c: &mut Canvas, _area: (f32, f32, f32, f32), _look: &Look, _now: &Now) {}
}
