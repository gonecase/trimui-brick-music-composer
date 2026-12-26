//! Shared, platform-independent pieces for Brick apps: drawing canvas, bitmap text,
//! button model and the `App` trait. No SDL here, so everything can be unit tested and
//! rendered to PNG without a window.

pub mod canvas;
pub mod font;
pub mod input;
pub mod text;
pub mod theme;

pub use canvas::{Canvas, Rgb};
pub use font::{music, ui, ui_bold, Align, Font};
pub use input::{Button, Input, MenuChords, Repeater};
pub use theme::{theme_index, Theme, THEMES};

/// Native Brick screen size. Apps always draw at this size; the desktop window scales it.
pub const SCREEN_W: u32 = 1024;
pub const SCREEN_H: u32 = 768;

/// An app driven by a platform runner (see `brick-sdl`).
pub trait App {
    /// Handle one input event.
    fn input(&mut self, input: Input);

    /// Called about every 16 ms. Return `true` when the screen must be redrawn
    /// (for example while a playhead moves).
    fn update(&mut self) -> bool {
        false
    }

    /// Draw the whole screen.
    fn draw(&mut self, canvas: &mut Canvas);

    /// Return `true` to leave the app.
    fn should_quit(&self) -> bool;
}
