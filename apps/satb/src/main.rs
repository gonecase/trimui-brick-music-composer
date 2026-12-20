use satb::{model::Score, Editor};
use std::path::PathBuf;

fn data_dir() -> PathBuf {
    // launch.sh sets MZ_DATA on the device; desktop uses ./data
    std::env::var_os("MZ_DATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("data"))
}

fn main() {
    brick_sdl::init_logging();
    log::info!("satb {}", env!("CARGO_PKG_VERSION"));

    let synth = brick_audio::shared();
    let mut editor = Editor::new(Score::demo())
        .with_synth(synth.clone())
        .with_library(data_dir().join("satb"))
        .with_desktop_keys(!brick_sdl::on_device());

    let mut opts = brick_sdl::Options::from_args("SATB");
    opts.synth = Some(synth);
    let code = match brick_sdl::run(&mut editor, opts) {
        Ok(code) => code,
        Err(e) => {
            log::error!("{e}");
            1
        }
    };
    editor.save();
    std::process::exit(code);
}
