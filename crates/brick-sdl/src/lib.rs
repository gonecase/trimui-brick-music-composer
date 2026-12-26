//! SDL2 runner shared by desktop (macOS) and the Brick. Owns the window, maps keyboard and
//! joystick to `Button`s, runs the audio callback, and implements the dev-runner reload exit.

use brick_audio::{Guitar, GuitarState, SharedSource, SharedSynth, SAMPLE_RATE};
use brick_core::{App, Button, Canvas, Input, MenuChords, Repeater, SCREEN_H, SCREEN_W};
use sdl2::audio::{AudioCallback, AudioSpecDesired};
use sdl2::event::Event;
use sdl2::joystick::HatState;
use sdl2::keyboard::Keycode;
use sdl2::pixels::PixelFormatEnum;
use std::path::Path;
use std::time::{Duration, Instant};

/// Exit code that tells the dev runner's `launch.sh` loop to start the app again.
pub const EXIT_RELOAD: i32 = 75;
const RELOAD_FLAG: &str = "/tmp/mz-reload";

/// Brick screen density: 1024x768 on a 3.2" diagonal.
pub const BRICK_PPI: f32 = 400.0;
/// macOS points per inch at the default "looks like" resolution of current MacBooks.
pub const DEFAULT_MAC_PPI: f32 = 127.0;

pub struct Options {
    pub title: String,
    /// Window scale on desktop (ignored on device, which is fullscreen).
    pub scale: f32,
    /// Start at the Brick's physical size (desktop only; toggle with the T key).
    pub true_size: bool,
    /// Screen points per inch of the desktop display, for true size.
    pub ppi: f32,
    /// Dev mode: exit with `EXIT_RELOAD` when `/tmp/mz-reload` appears.
    pub dev: bool,
    pub synth: Option<SharedSource>,
}

impl Options {
    /// Reads `--scale <f>`, `--true-size`, `--ppi <points per inch>` and `--dev`.
    pub fn from_args(title: &str) -> Self {
        let args: Vec<String> = std::env::args().collect();
        let value = |name: &str| {
            args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).and_then(|s| s.parse::<f32>().ok())
        };
        Self {
            title: title.into(),
            scale: value("--scale").unwrap_or(1.0),
            true_size: args.iter().any(|a| a == "--true-size"),
            ppi: value("--ppi").unwrap_or(DEFAULT_MAC_PPI),
            dev: args.iter().any(|a| a == "--dev"),
            synth: None,
        }
    }

    /// Window scale that shows the Brick screen at its real physical size.
    pub fn true_scale(&self) -> f32 {
        self.ppi / BRICK_PPI
    }

    fn window_size(&self, true_size: bool) -> (u32, u32) {
        let s = if true_size { self.true_scale() } else { self.scale };
        ((SCREEN_W as f32 * s).round() as u32, (SCREEN_H as f32 * s).round() as u32)
    }
}

/// True when running on the handheld (NextUI sets `PLATFORM`; our stock `launch.sh` does too).
pub fn on_device() -> bool {
    std::env::var("PLATFORM").map(|p| p == "tg5040").unwrap_or(false)
}

/// Logging to stderr (redirected to `$LOGS_PATH` by `launch.sh`) plus a panic hook that
/// logs the panic before the process dies.
pub fn init_logging() {
    let _ = env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).try_init();
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::error!("panic: {info}");
        log::error!("{}", std::backtrace::Backtrace::force_capture());
        default(info);
    }));
}

const GUITAR: &str = "nylon.pack";

/// Load the guitar in the background; the simple tone plays until it is ready.
pub fn load_guitar(synth: SharedSynth) {
    // next to the app on the device, in the project on the desktop
    let beside = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.join(GUITAR)));
    let places = [beside, Some(GUITAR.into()), Some(format!("assets/instruments/{GUITAR}").into())];
    let Some(path) = places.into_iter().flatten().find(|p| p.exists()) else {
        log::warn!("{GUITAR} not found, using the simple tone");
        return;
    };
    let set = move |synth: &SharedSynth, state| synth.lock().unwrap_or_else(|e| e.into_inner()).guitar = state;
    set(&synth, GuitarState::Loading);
    std::thread::spawn(move || {
        let start = std::time::Instant::now();
        let state = match Guitar::load(&path) {
            Ok(g) => {
                log::info!("{}: {} notes in {} ms", path.display(), g.notes.len(), start.elapsed().as_millis());
                GuitarState::Ready(g.into())
            }
            Err(e) => {
                log::error!("{}: {e}", path.display());
                GuitarState::Missing
            }
        };
        set(&synth, state);
    });
}

struct AudioOut(SharedSource);

impl AudioCallback for AudioOut {
    type Channel = f32;
    fn callback(&mut self, out: &mut [f32]) {
        match self.0.lock() {
            Ok(mut s) => s.render(out),
            Err(_) => out.fill(0.0),
        }
    }
}

fn key_to_button(k: Keycode) -> Option<Button> {
    Some(match k {
        Keycode::Up => Button::Up,
        Keycode::Down => Button::Down,
        Keycode::Left => Button::Left,
        Keycode::Right => Button::Right,
        Keycode::L => Button::A,
        Keycode::K => Button::B,
        Keycode::I => Button::X,
        Keycode::J => Button::Y,
        Keycode::Q => Button::L1,
        Keycode::E => Button::R1,
        Keycode::Num1 => Button::L2,
        Keycode::Num3 => Button::R2,
        Keycode::LShift | Keycode::RShift => Button::Select,
        Keycode::Return => Button::Start,
        Keycode::Escape => Button::Menu,
        Keycode::Tab => Button::Fn1,
        Keycode::O => Button::Fn2,
        _ => return None,
    })
}

/// Brick joystick button numbers, from NextUI `workspace/tg5040/platform/platform.h`.
/// (verify on device in M0)
fn joy_to_button(idx: u8) -> Option<Button> {
    Some(match idx {
        1 => Button::A,
        0 => Button::B,
        3 => Button::X,
        2 => Button::Y,
        4 => Button::L1,
        5 => Button::R1,
        6 => Button::Select,
        7 => Button::Start,
        8 => Button::Menu,
        // NextUI maps the Brick's FN1/FN2 to L3/R3
        9 => Button::Fn1,
        10 => Button::Fn2,
        _ => return None,
    })
}

fn hat_dirs(h: HatState) -> [bool; 4] {
    // up, down, left, right
    match h {
        HatState::Centered => [false, false, false, false],
        HatState::Up => [true, false, false, false],
        HatState::Down => [false, true, false, false],
        HatState::Left => [false, false, true, false],
        HatState::Right => [false, false, false, true],
        HatState::LeftUp => [true, false, true, false],
        HatState::RightUp => [true, false, false, true],
        HatState::LeftDown => [false, true, true, false],
        HatState::RightDown => [false, true, false, true],
    }
}

const HAT_BUTTONS: [Button; 4] = [Button::Up, Button::Down, Button::Left, Button::Right];
const AXIS_L2: u8 = 2;
const AXIS_R2: u8 = 5;

/// Run `app` until it quits. Returns the process exit code.
pub fn run<A: App>(app: &mut A, opts: Options) -> Result<i32, String> {
    let device = on_device();
    let sdl = sdl2::init()?;
    let video = sdl.video()?;
    let joy = sdl.joystick()?;
    sdl.mouse().show_cursor(false);

    // smooth scaling, so the small true-size window stays readable
    sdl2::hint::set("SDL_RENDER_SCALE_QUALITY", "1");
    let mut true_size = opts.true_size && !device;
    let (ww, wh) = opts.window_size(true_size);
    let mut wb = video.window(&opts.title, ww, wh);
    if device {
        wb.fullscreen_desktop();
    } else {
        wb.position_centered().allow_highdpi();
    }
    // no renderer flags: SDL prefers the GPU and falls back to software if it is unusable
    let window = wb.build().map_err(|e| e.to_string())?;
    let mut gfx = window.into_canvas().build().map_err(|e| e.to_string())?;
    log::info!("video: {}, renderer: {}", video.current_video_driver(), gfx.info().name);
    gfx.set_logical_size(SCREEN_W, SCREEN_H).map_err(|e| e.to_string())?;
    let tc = gfx.texture_creator();
    let mut tex = tc
        .create_texture_streaming(PixelFormatEnum::ABGR8888, SCREEN_W, SCREEN_H)
        .map_err(|e| e.to_string())?;

    let _audio = match &opts.synth {
        Some(synth) => {
            let audio = sdl.audio()?;
            let spec = AudioSpecDesired { freq: Some(SAMPLE_RATE as i32), channels: Some(2), samples: Some(512) };
            let dev = audio.open_playback(None, &spec, |got| {
                log::info!("audio: {} Hz, {} ch, {} frames", got.freq, got.channels, got.samples);
                AudioOut(synth.clone())
            })?;
            dev.resume();
            Some((audio, dev))
        }
        None => None,
    };

    let mut sticks = Vec::new();
    let mut hat = [false; 4];
    let mut axis_down = [false; 2];
    let mut repeater = Repeater::default();
    let mut chords = MenuChords::default();
    let mut canvas = Canvas::new(SCREEN_W, SCREEN_H);
    let mut pump = sdl.event_pump()?;
    let mut dirty = true;
    let mut last_reload_check = Instant::now();
    if opts.dev {
        let _ = std::fs::remove_file(RELOAD_FLAG);
    }
    log::info!("{} started (device: {device}, dev: {})", opts.title, opts.dev);

    loop {
        let mut events = Vec::new();
        if let Some(e) = pump.wait_event_timeout(16) {
            events.push(e);
        }
        events.extend(pump.poll_iter());

        let now = Instant::now();
        let mut inputs = Vec::new();
        for e in events {
            match e {
                Event::Quit { .. } => return Ok(0),
                Event::KeyDown { keycode: Some(Keycode::T), repeat: false, .. } if !device => {
                    true_size = !true_size;
                    let (w, h) = opts.window_size(true_size);
                    if let Err(e) = gfx.window_mut().set_size(w, h) {
                        log::warn!("resize: {e}");
                    }
                    log::info!(
                        "true size {} ({}x{} pt; should measure 65 x 49 mm - adjust with --ppi)",
                        if true_size { "on" } else { "off" },
                        w,
                        h
                    );
                    dirty = true;
                }
                Event::KeyDown { keycode: Some(k), repeat: false, .. } => {
                    if let Some(b) = key_to_button(k) {
                        repeater.press(b, now);
                        inputs.push(Input::Press(b));
                    }
                }
                Event::KeyUp { keycode: Some(k), .. } => {
                    if let Some(b) = key_to_button(k) {
                        repeater.release(b);
                        inputs.push(Input::Release(b));
                    }
                }
                Event::JoyDeviceAdded { which, .. } => match joy.open(which) {
                    Ok(j) => {
                        log::info!("joystick {which}: {} ({} buttons)", j.name(), j.num_buttons());
                        sticks.push(j);
                    }
                    Err(e) => log::warn!("joystick {which}: {e}"),
                },
                Event::JoyButtonDown { button_idx, .. } => {
                    log::debug!("joy button {button_idx} down");
                    if let Some(b) = joy_to_button(button_idx) {
                        repeater.press(b, now);
                        inputs.push(Input::Press(b));
                    }
                }
                Event::JoyButtonUp { button_idx, .. } => {
                    if let Some(b) = joy_to_button(button_idx) {
                        repeater.release(b);
                        inputs.push(Input::Release(b));
                    }
                }
                Event::JoyHatMotion { state, .. } => {
                    let new = hat_dirs(state);
                    for i in 0..4 {
                        let b = HAT_BUTTONS[i];
                        if new[i] && !hat[i] {
                            repeater.press(b, now);
                            inputs.push(Input::Press(b));
                        } else if !new[i] && hat[i] {
                            repeater.release(b);
                            inputs.push(Input::Release(b));
                        }
                    }
                    hat = new;
                }
                Event::JoyAxisMotion { axis_idx, value, .. } if axis_idx == AXIS_L2 || axis_idx == AXIS_R2 => {
                    let (slot, b) = if axis_idx == AXIS_L2 { (0, Button::L2) } else { (1, Button::R2) };
                    if value > 16_000 && !axis_down[slot] {
                        axis_down[slot] = true;
                        inputs.push(Input::Press(b));
                    } else if value < 8_000 && axis_down[slot] {
                        axis_down[slot] = false;
                        inputs.push(Input::Release(b));
                    }
                }
                Event::Window { .. } => dirty = true,
                _ => {}
            }
        }
        inputs.extend(repeater.poll(now));

        let mut mapped = Vec::new();
        for i in inputs {
            chords.filter(i, &mut mapped);
        }
        for i in mapped {
            app.input(i);
            dirty = true;
        }
        if app.should_quit() {
            return Ok(0);
        }
        dirty |= app.update();

        if opts.dev && now.duration_since(last_reload_check) > Duration::from_millis(500) {
            last_reload_check = now;
            if Path::new(RELOAD_FLAG).exists() {
                let _ = std::fs::remove_file(RELOAD_FLAG);
                log::info!("reload requested");
                return Ok(EXIT_RELOAD);
            }
        }

        if dirty {
            app.draw(&mut canvas);
            tex.update(None, canvas.pixels(), SCREEN_W as usize * 4).map_err(|e| e.to_string())?;
            gfx.clear();
            gfx.copy(&tex, None, None)?;
            gfx.present();
            dirty = false;
        }
    }
}
