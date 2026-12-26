//! A metronome. It opens as a plain click, like a mechanical one; the rest is in the menu.
//!
//! Every feature ends as a `program::Program`: a list of stretches of time with hits in them. The
//! `engine` plays that, and knows nothing else.

pub mod app;
pub mod beat;
pub mod drone;
pub mod engine;
pub mod layers;
pub mod page;
pub mod phrase;
pub mod practice;
pub mod program;
pub mod saved;
pub mod sounds;
pub mod tala;
pub mod view;
pub mod words;

pub use app::App;
