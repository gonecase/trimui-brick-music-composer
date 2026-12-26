use metronome::{engine::Engine, App};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

fn main() {
    brick_sdl::init_logging();
    log::info!("metronome {}", metronome::app::version());
    // launch.sh sets MZ_DATA on the device; desktop uses ./data
    let data = std::env::var_os("MZ_DATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("data"));

    let engine = Arc::new(Mutex::new(Engine::new()));
    metronome::sounds::load(engine.clone());
    let mut app = App::new(engine.clone()).with_data(data.join("metronome")).with_desktop_keys(!brick_sdl::on_device());

    let mut opts = brick_sdl::Options::from_args("Metronome");
    opts.synth = Some(engine);
    let code = match brick_sdl::run(&mut app, opts) {
        Ok(code) => code,
        Err(e) => {
            log::error!("{e}");
            1
        }
    };
    app.save();
    std::process::exit(code);
}
