use sight::Trainer;
use std::path::PathBuf;

fn main() {
    brick_sdl::init_logging();
    log::info!("sight trainer {}", sight::menu::version());
    // launch.sh sets MZ_DATA on the device; desktop uses ./data
    let data = std::env::var_os("MZ_DATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("data"));

    let synth = brick_audio::shared();
    brick_sdl::load_guitar(synth.clone());
    let mut app =
        Trainer::new(None).with_synth(synth.clone()).with_data(data.join("sight")).with_desktop_keys(!brick_sdl::on_device());

    let mut opts = brick_sdl::Options::from_args("Sight Trainer");
    opts.synth = Some(synth);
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
