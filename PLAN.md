# Brick Minizart — research and plan

Small music apps for the TrimUI Brick, written in Rust.

Status: research, 2026-12-20. Nothing built or tested on the device yet. Items marked
**(verify)** are unconfirmed and must be checked on the device in milestones M-1 and M0.

## 1. Device facts

| Item | Value |
|---|---|
| SoC | Allwinner A133P, 4x Cortex-A53 @ ~1.8 GHz, aarch64 |
| GPU | PowerVR GE8300 (we do not need it; 2D software rendering is enough) |
| RAM | 1 GB LPDDR3 |
| Screen | 3.2" 4:3 IPS, 1024x768 |
| Storage | 8 GB eMMC + microSD |
| Radio | Wi-Fi (handled by the firmware) |
| Platform id | `tg5040` (shared with the Smart Pro; `$DEVICE` = `brick`) |

## 2. Firmware choice

Recommendation: **NextUI** (LoveRetro/NextUI, MinUI fork).

- Built-in Wi-Fi setup, so our apps only use the network, they do not manage it.
- Simple app model: a "pak" is a folder with `launch.sh` and a binary. No packaging tools.
- Active project, documented pak format, official Docker toolchain for `tg5040`.
- Brick is a first-class target.

Alternatives considered:

- **Stock TrimUI OS** — works, but less documentation for third-party apps.
- **MinUI (upstream)** — same pak model but no native Wi-Fi.
- **Knulli** (Batocera fork) — heavier; reviewers report limited Brick support.
- **muOS** — supports the Brick; uses `.muxapp`. Keep as a second target only if needed.
- **CrossMix** — Brick support unclear.

License note: NextUI changed to PolyForm Noncommercial 1.0.0 in August 2026. Our plan does not
link NextUI/MinUI C code (`api.c`, `libmsettings`), so our apps keep their own license.

## 3. How a NextUI app (pak) works

```
SD:/Tools/tg5040/Satb.pak/
  launch.sh          # entry point, use #!/bin/sh (bash may be missing)
  satb               # our aarch64 binary
  res/               # fonts, soundfont, etc.
```

Environment given to `launch.sh`: `$PLATFORM` (`tg5040`), `$DEVICE`, `$SDCARD_PATH`,
`$SYSTEM_PATH`, `$USERDATA_PATH`, `$LOGS_PATH`, and others.

- Logs: redirect stdout/stderr to `$LOGS_PATH/<Name>.txt` (on the card:
  `.userdata/tg5040/logs/`).
- Persistent data: keep it outside the pak folder (for example
  `$SDCARD_PATH/.userdata/shared/<Name>/` or a `Minizart/` folder at the card root) so pak
  updates do not delete user files.
- CPU governor: NextUI sets `performance` before launch. Switch with
  `sh "$SYSTEM_PATH/bin/governor.sh" powersave` for battery-friendly apps.
- If our app changes volume or brightness, run `syncsettings.elf &` to restore NextUI's values.

Template `launch.sh`:

```sh
#!/bin/sh
PAK_DIR="$(dirname "$0")"
PAK_NAME="$(basename "$PAK_DIR" .pak)"
cd "$PAK_DIR" || exit 1
exec >"$LOGS_PATH/$PAK_NAME.txt" 2>&1
set -x
export MZ_DATA="$SDCARD_PATH/Minizart"
mkdir -p "$MZ_DATA"
./satb
```

## 4. Rust approach

### 4.1 Recommended: glibc + device SDL2

- Build target: `aarch64-unknown-linux-gnu`.
- Build inside the NextUI toolchain image `ghcr.io/loveretro/tg5040-toolchain:latest`
  (source: github.com/LoveRetro/tg5040-toolchain). Add rustup to a derived image. Set the
  Cargo linker to the toolchain's cross gcc so we link against the device sysroot (correct
  glibc version and the device's SDL2).
- Crate `sdl2` (rust-sdl2) for window, input (game controller / joystick / key events), and
  audio callback. Do not use bundled SDL; use the device's library.
- The Mac has Apple Silicon: run the toolchain container natively as arm64. NextUI's docs say
  x86_64 hosts have had cross-arch problems.

Why: the firmware's SDL2 already knows the Brick's display, input, and audio. Same `sdl2` crate
runs on macOS, so most development happens on the desktop.

### 4.2 Fallback: static musl, no SDL

Use this if the device SDL2 is unusable from Rust (bad version, custom patches).

- Target `aarch64-unknown-linux-musl`, fully static, linker `rust-lld`.
- Video: write to `/dev/fb0` (mmap, page flip by pan).
- Input: read `/dev/input/event*` (evdev; 24-byte `input_event` on 64-bit).
- Audio: pipe raw PCM to `aplay`, or open ALSA directly **(verify which works)**.
- Prior art: `ngurajeka/pocketkit` (Rust, fb + evdev + ureq/rustls). It targets Miyoo Mini
  and RG35XX-SP, not the Brick, but the structure is a good model.

Keep rendering independent of the backend (see 4.3), so switching from 4.1 to 4.2 only changes
one crate.

### 4.3 Shared crate layout

```
Cargo.toml (workspace)
crates/
  brick-core/      # Canvas (RGBA buffer), text (fontdue), widgets, Button enum, app loop
  brick-sdl/       # SDL2 backend: present canvas, map input to Button, audio callback
  brick-audio/     # mixer, rustysynth wrapper, metronome click
  brick-net/       # ureq + rustls (webpki-roots), offline queue, clock check
apps/
  satb/            # app 1
  practice/        # app 2
tools/
  docker/          # Dockerfile FROM ghcr.io/loveretro/tg5040-toolchain + rustup
  pak.sh           # build and copy into dist/<Name>.pak
  deploy.sh        # adb push (or SD card copy)
```

Render in software at 1024x768 (or 512x384 scaled x2 for speed and a crisp pixel look) into one
buffer, then upload it as one SDL texture per frame. Redraw only when something changes.

### 4.4 Rendering and text

- `fontdue` or `ab_glyph` for text.
- `tiny-skia` if we need anti-aliased lines and curves (slurs, ties). Plain rectangles and
  glyphs may be enough.

## 5. App 1 — SATB sketcher

Goal: write a short 4-part idea fast with buttons, hear it, save it.

### Model

- Two-staff grand staff: Soprano + Alto (treble), Tenor + Bass (bass clef).
- Key signature, time signature, tempo.
- Per voice: a list of events (pitch or rest, duration). Start with durations whole to eighth,
  plus dot. Add ties later.
- Column-oriented editing: a "beat cursor" moves in time; the active voice is one of S/A/T/B.

### Controls (draft)

| Button | Action |
|---|---|
| D-pad left/right | move cursor by one event |
| D-pad up/down | change pitch by one diatonic step |
| L1/R1 | previous/next voice |
| L2/R2 | shorter/longer duration |
| A | insert note (copies pitch of the voice's previous note) |
| B | delete |
| X | accidental (cycle natural / sharp / flat) |
| Y | play from cursor (hold: play only active voice) |
| Start | play/stop all |
| Select | menu: file, key, meter, tempo, export |

Optional helpers later: show voice-leading warnings (parallel fifths/octaves, range limits,
voice crossing). Simple rules, useful for SATB.

### Rendering

- SMuFL glyphs from the **Bravura** font (SIL OFL) for clefs, noteheads, flags, rests,
  accidentals. Read anchor data from `bravura_metadata.json` for stem attachment.
- Each voice has its own colour; the active voice is bright, others dimmed.
- Stem direction fixed per voice (S and T up, A and B down) — standard for SATB, removes layout
  work.
- Horizontal layout: one column per onset time across all four voices. Fit about 2 to 4 bars on
  screen, scroll with the cursor.

### Playback

- `rustysynth` (pure Rust SoundFont synth). Ship a small SF2 (choir "aahs" or organ; check the
  licence). Four voices plus a metronome click are trivial for an A53.
- Fallback with no SF2: simple additive/sine synth with an envelope.
- Output via the SDL audio callback, 48 kHz stereo, small buffer. Measure latency in M0.

### Guitar tab view (added 2026-12-20)

- One guitar plays all four voices; voices keep their colours and their own string lanes.
- Views (FN1): notation / both / tab. FN2 picks the string for one note by hand.
- Fingering: beam search over onset slices; costs for span, hand movement, fret height, a
  voice changing string, and a higher voice on a lower string. Unplayable notes in red,
  stretches over 4 frets in orange.
- Later: plucked-string sound (Karplus-Strong) in tab view, other tunings in a menu, solving
  only from the edited bar onward if long scores feel slow on the device.

### Files

- Native format: RON or JSON in `$SDCARD_PATH/Minizart/satb/*.satb.json`.
- Export: Standard MIDI file (crate `midly`), MusicXML (hand-written, the subset is small).
- Later: upload exports over Wi-Fi (same `brick-net` crate as app 2).

## 6. App 2 — Practice client

Talks to an existing web API. Details needed (see open questions).

### Shape

- Screens: today's plan / list of items, item detail (instructions, tempo goal), timer,
  metronome, "done" / log practice.
- Metronome and drone come from `brick-audio`, so they work offline.
- Network: `ureq` + `rustls` + `webpki-roots` (no OpenSSL; nothing to depend on in the device
  sysroot). JSON with `serde`.
- Offline first: cache the last plan on the card; queue practice logs and send them when online.
- Auth: token in a config file on the card (`Minizart/practice/config.toml`), entered on the
  desktop. Typing a password on a handheld is slow; prefer a device-code flow or a pre-made API
  token if the API supports it.

### Gotchas

- **Clock**: TLS certificate checks fail if the device date is wrong. Check the clock at start;
  if it is far off, show a clear message. NextUI may sync time over NTP **(verify)**.
- Wi-Fi may sleep with the screen. Retry with backoff; never block the UI thread on HTTP (use a
  worker thread and a channel).

## 7. Development lifecycle

### 7.1 Starting point

- Brick runs **vanilla stock firmware** today. Not a Brick Pro.
- Mac host (checked 2026-12-20): Apple Silicon (arm64), Docker, rustup/cargo, adb (Android
  platform-tools), Homebrew SDL2 2.32.0. Everything needed on the host is already installed.

### 7.2 Device setup (one time)

NextUI installs onto the SD card only. Stock firmware stays on the internal eMMC, and the
`trimui/` folder on the card is what makes stock boot NextUI. Plan:

1. Note the stock firmware version (Settings > About). Stock 1.1.1 (2025-11-26) added SSH; this
   matters only if we stay on stock.
2. Use a **separate SD card** for development (FAT32 or exFAT, MBR). Keep the current card as is.
3. Install NextUI on the dev card (copy release to card root, keep `MinUI.zip` zipped).
4. Join Wi-Fi in NextUI. Give the Brick a fixed IP (DHCP reservation in the router).
5. Install an SSH server pak: `minui-dropbear-server-pak` (josegonzalez, lists tg5040 support).
   **(verify it works on NextUI)**. Alternatives in the same collection: Developer pak, Remote
   Terminal, Dufs HTTP server, FTP server.
6. Mac side: add to `~/.ssh/config`:
   ```
   Host brick
     HostName 192.168.x.y
     User root
   ```
   and copy an SSH key (`ssh-copy-id brick`).
7. Also try USB: `adb devices` with the Brick on its bottom USB-C port. NextUI's own
   `make deploy` uses `adb push`, so adb likely works, but this is not documented **(verify)**.
8. Run the probe script (7.7) once and save its output to `docs/device-facts.md`.

Connection order of preference:

| Link | Use | Status |
|---|---|---|
| SSH over Wi-Fi | deploy, logs, remote control, screenshots | primary, needs pak **(verify)** |
| adb over USB | same, when Wi-Fi is off or flaky | backup **(verify)** |
| NextUI Web Dashboard (USB) | file transfer by hand | confirmed in NextUI docs |
| SD card in the Mac | first install, recovery | always works |

### 7.3 Four preview levels

From fastest to most real. Most work happens in levels 1 and 2.

**Level 1 — snapshot tests (no window, seconds).**
`brick-core` renders any screen state to an RGBA buffer, so tests can write PNGs:
`cargo test -p satb` produces `target/snapshots/*.png` and compares them with approved images
(crate `insta` or a small custom diff). Claude can open these PNGs too, so layout changes can be
reviewed without the device. Good for notation layout, menus, text fitting.

**Level 2 — desktop window (interactive, seconds).**
`cargo run -p satb` opens a 1024x768 SDL2 window on the Mac (option `--scale 0.75` for small
screens). Keyboard maps to Brick buttons:

| Brick | Key |
|---|---|
| D-pad | arrow keys |
| A / B / X / Y | `L` / `K` / `I` / `J` |
| L1 / R1 | `Q` / `E` |
| L2 / R2 | `1` / `3` |
| Select / Start | `Shift` / `Enter` |
| Menu | `Esc` |

A USB or Bluetooth game controller also works through SDL's game controller API. Audio plays
through the Mac speakers with the same mixer code.

**Level 3 — device, dev runner (real hardware, ~10-20 s per change).**
See 7.4. Real screen, buttons, audio latency, battery, Wi-Fi.

**Level 4 — device, release pak (as a user gets it).**
Install `dist/<Name>.pak` into `Tools/tg5040/` and start it from the NextUI menu. Done before
each release.

### 7.4 Device inner loop: the dev runner

Problem: running an SDL app from an SSH shell while NextUI also owns the screen is fragile, and
how to stop NextUI cleanly is not documented. Solution: start the app *from* NextUI once, and let
a small loop restart it when a new build arrives. NextUI stays in the background, as it does for
any pak.

`Tools/tg5040/MZ Dev.pak/launch.sh` (dev card only):

```sh
#!/bin/sh
DEV="$SDCARD_PATH/Minizart/dev"      # binaries are pushed here
mkdir -p "$DEV"
exec >"$LOGS_PATH/MZ Dev.txt" 2>&1
while :; do
  APP="$(cat "$DEV/current" 2>/dev/null || echo satb)"
  echo "=== start $APP $(date)"
  "$DEV/$APP" --dev
  CODE=$?
  echo "=== exit $CODE"
  [ "$CODE" = 75 ] || break            # 75 = reload requested; anything else = quit to menu
done
```

Each app in `--dev` mode exits with code 75 when the file `/tmp/mz-reload` appears (checked
once per frame, cheap) and exits normally when the user quits.

Mac side, one command: `tools/dev.sh satb`

1. Build: `cargo build --release --target aarch64-unknown-linux-gnu -p satb` inside the toolchain
   container (cache `~/.cargo/registry` and `target/` in Docker volumes so rebuilds are
   incremental).
2. Push: `scp target/.../satb brick:/mnt/SDCARD/Minizart/dev/satb.new`, then
   `ssh brick 'mv .../satb.new .../satb && echo satb > .../current && touch /tmp/mz-reload'`.
   The `mv` swaps the file atomically, so a running binary is never half-written.
3. Show the log: `ssh brick tail -f "/mnt/SDCARD/.userdata/tg5040/logs/MZ Dev.txt"`.

Assets (fonts, SoundFont) are pushed with `rsync` only when they change.
Same script with `--usb` uses `adb push` / `adb shell` instead of ssh.

### 7.5 Seeing and driving the device from the Mac

Only in `--dev` builds (Cargo feature `dev-server`, off in release):

- The app runs a tiny HTTP server on the Brick (for example port 7777, `tiny_http` crate, on its
  own thread).
- `GET /screenshot.png` — encodes the current canvas. Exact pixels, no framebuffer tricks
  needed, because we own the canvas.
- `POST /press?btn=A&hold_ms=80` — injects a button press into the input queue.
- `GET /state` — JSON dump of app state (current screen, cursor, voice, etc.).
- `GET /log` — last 500 log lines.

Uses: `tools/shot.sh` saves a screenshot from the device to `shots/`; scripted smoke tests on
the real device (press a sequence of buttons, compare screenshot to the snapshot from level 1);
Claude can drive and see the device during a session. Only listen on the LAN; never in release
builds.

### 7.6 Logging, crashes, debugging

- `log` + `env_logger` to stderr; `launch.sh` redirects it to `$LOGS_PATH`. `RUST_LOG=debug` in
  dev runner.
- Panic hook: write message and backtrace to the log and to
  `$SDCARD_PATH/Minizart/crash/<time>.txt`, then show a "crashed, press B" screen instead of a
  black screen. Build release with `debug = "line-tables-only"` so backtraces have line numbers,
  and strip only the shipped pak.
- Most bugs should reproduce on the desktop (level 2), so use the normal Mac debugger there.
- Device-only bugs: `gdbserver` from the toolchain sysroot over SSH, if needed **(verify it
  exists)**. Usually logs are enough.

### 7.7 Device probe script

`tools/probe.sh` runs over SSH or adb and prints facts we must confirm before M0 code:

```sh
uname -a; cat /etc/os-release 2>/dev/null
ldd --version 2>&1 | head -1                         # glibc version
ls /usr/lib /usr/lib64 /lib 2>/dev/null | grep -iE 'sdl|asound|ssl'
cat /proc/bus/input/devices                          # input device names
cat /sys/class/graphics/fb0/virtual_size /sys/class/graphics/fb0/bits_per_pixel
aplay -l 2>&1; ls /dev/snd
ps | grep -iE 'nextui|mainui|wpa|ntp|adbd|dropbear'
date; cat /proc/meminfo | head -3; df -h /mnt/SDCARD
env | grep -E 'PLATFORM|DEVICE|SDCARD|SYSTEM|LOGS|USERDATA'
```

### 7.8 Build and release

- `tools/docker/Dockerfile`: `FROM ghcr.io/loveretro/tg5040-toolchain:latest`, add rustup and
  the `aarch64-unknown-linux-gnu` target, set `CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER` and
  `PKG_CONFIG_SYSROOT_DIR` to the toolchain's values. Runs natively on the arm64 Mac.
- `tools/pak.sh <app>`: build release, strip, copy binary + `launch.sh` + `res/` to
  `dist/<Name>.pak/`, then zip.
- Versioning: one workspace version; print it on the app's about screen and in the log.
- Later: GitHub Actions on an arm64 runner builds the zips on each tag.

### 7.9 Daily loop, summary

1. Edit code.
2. `cargo test` (snapshots) and `cargo run -p satb` on the Mac.
3. When it looks right: `tools/dev.sh satb`; check on the Brick; `tools/shot.sh` if needed.
4. Before a release: `tools/pak.sh satb`, install the pak, run from the NextUI menu.

## 8. Milestones

- **M-1 — Dev setup.** Dev SD card with NextUI, Wi-Fi, SSH pak, `~/.ssh/config`, adb check,
  run `tools/probe.sh`, write `docs/device-facts.md`. Toolchain Docker image builds on the Mac.
- **M0 — Hello Brick (de-risk).** Rust app via the dev runner: shows text, echoes button
  names, plays a tone on A, serves `/screenshot.png`. Confirms SDL2 video/input/audio from Rust,
  audio latency, `dev.sh` round trip time. Decide 4.1 vs 4.2 here.
- **M1 — brick-core.** Canvas, fonts, list/menu widgets, button mapping, app loop, desktop and
  device backends.
- **M2 — SATB MVP.** Grand staff, 4 voices, note entry, playback, save/load.
- **M3 — SATB polish.** Accidentals, ties, MIDI/MusicXML export, voice-leading hints.
- **M4 — Practice MVP.** Fetch plan, show items, metronome, log practice, offline queue.
- **M5 — Network extras.** Upload SATB exports; sync between apps.

## 9. Open questions

1. Web API for the practice app: details to come later.
2. Stock firmware version on the Brick (Settings > About).
3. Router access for a fixed IP (DHCP reservation)? If not, use mDNS or check the IP in NextUI.
4. Licence for the apps (open source or private)?

Answered (2026-12-20): Brick (not Pro); currently vanilla stock firmware. Decision: buy a
spare SD card for a NextUI dev card; the stock card stays untouched. Stock firmware support can
be added later as a second package (only `launch.sh` differs).

## 10. Sources

- Pak guide: https://josediazgonzalez.com/2025/06/16/writing-a-pak-for-the-minui-and-nextui-launchers/
- Sample pak (C, MinUI helpers): https://github.com/josegonzalez/minui-sample-sdl2-app-pak
- Reddit development guide (could not be fetched; review manually):
  https://www.reddit.com/r/trimui/comments/1lrj1rl/development_guide_for_trimui_brick/
- NextUI: https://github.com/LoveRetro/NextUI
- NextUI pak docs: https://nextui.loveretro.games/paks/making-paks/
- NextUI build docs: https://nextui.loveretro.games/development/build/
- Rust handheld apps (fb + evdev): https://github.com/ngurajeka/pocketkit
- Go handheld app with NextUI packaging: https://github.com/rommapp/grout
- Brick hardware: https://handhelds.wiki/TrimUI_Brick , https://knulli.org/devices/trimui/brick/
- Brick guides: https://github.com/LinuxDroidMaster/TrimUI-Brick-101
- RustySynth: https://github.com/sinshu/rustysynth
- Button test tool: https://github.com/josegonzalez/minui-btntest
- Pak collection (Dropbear SSH, Developer, Dufs, FTP): https://github.com/josegonzalez/pakman
- NextUI file transfer: https://nextui.loveretro.games/paks/file-transfer/
- NextUI tg5040 platform code (button numbers, fb size): https://github.com/LoveRetro/NextUI/tree/main/workspace/tg5040/platform
- Stock firmware releases: https://github.com/trimui/firmware_brick
