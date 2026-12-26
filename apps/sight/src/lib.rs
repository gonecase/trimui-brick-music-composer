//! Sight Trainer: writes guitar music to read at sight, plays it, and gets harder as you do.

pub mod app;
pub mod coach;
mod coach_view;
pub mod course;
pub mod drill_run;
pub mod drills;
pub mod drills_view;
pub mod facts;
pub mod menu;
pub mod music;
pub mod progress;
pub mod today;
pub mod view;

pub use app::Trainer;
