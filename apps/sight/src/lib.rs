//! Sight Trainer: writes guitar music to read at sight, plays it, and gets harder as you do.

pub mod app;
pub mod course;
pub mod drills;
pub mod drills_view;
pub mod facts;
pub mod menu;
pub mod music;
pub mod progress;
pub mod view;

pub use app::Trainer;
