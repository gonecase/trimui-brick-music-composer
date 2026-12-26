# Building music apps for the TrimUI Brick: what we learned

Notes from building SATB (December 2026, on stock firmware 1.1.1), for whoever starts the next
app here. How SATB itself works is in the [README](../README.md);
the original research is in [PLAN.md](../PLAN.md).

## Start a new app

1. Copy the shape of `apps/satb`: a library with all the logic, and a small `main.rs` that
   connects it to `brick_sdl::run`.
2. Implement `App` from `brick-core`: `input`, `update` (return true to redraw) and `draw`.
3. Reuse the shared crates:

   | Crate | Gives you |
   |---|---|
   | `brick-core` | canvas, fonts (UI and music), colour themes, buttons, key repeat |
   | `brick-audio` | note sequencer, nylon guitar, simple tone, metronome clicks, volumes |
   | `brick-sdl` | window, input, audio output, logging; the same code on Mac and Brick |

4. Copy `packaging/sight`, change the names in it, and add the app to `tools/build-stock.sh`.
5. `apps/sight` is the second example. It uses the metronome, song names' random numbers, dates and
   mixed music text from `satb` as a library.
6. `apps/metronome` is the third. It brings its own sound engine (`brick_audio::Source`), for sound that has
   no end or changes while it plays, and menu pages that each feature describes itself (`page.rs`).
7. Keep history in an append-only file outside the app folder, one JSON object per line, with a
   default for every field. Then any version can read it, and a cut line loses one entry only.

## The device

- **Screen:** 1024x768, but only 65 x 49 mm. Text that looks fine on a Mac is tiny here. Check
  with the true size window (`T`). 28 px text works well.
- **System:** 64-bit ARM Linux with 1 GB of memory. One binary should serve both the stock
  firmware and NextUI, but we have only run it on stock.
- **Stock apps** are a folder, `Apps/<Name>/`, with `config.json`, `icon.png`, `launch.sh` and
  the binary. `launch.sh` must do a few things or the app fails in odd ways:
  - add `/usr/trimui/lib` to `LD_LIBRARY_PATH`, where the device keeps SDL2;
  - create `/tmp/stay_awake` and `/tmp/stay_alive`, or the system can sleep while music plays,
    and remove them on exit;
  - send output to a log file on the card. It is the only way to see why an app did not start.
- **User data** goes outside the app folder (`Minizart/` on the card), so replacing the app
  never deletes songs.
- **Speaker:** it is small and loses low notes. Offer "up an octave" and a volume for each
  voice, and allow more than 100% with soft limiting.

## Buttons

- Left and right triggers (L2, R2) are joystick axes, not buttons. The D-pad is a hat. The
  mapping is in `crates/brick-sdl/src/lib.rs`.
- The stock firmware can take FN1 and FN2 for itself. Always give them a second way in; ours
  is Menu + X and Menu + Y (`MenuChords`).
- Menu acts when it is released, so it can also be a shift button.
- Buttons run out fast. Hold-to-shift works well: a tap on Select does one thing, holding it
  gives a second set of actions, and the bottom bar shows them while it is held.
- Only the D-pad repeats. Decide what a held button does at the end of a list: a held Right
  must not keep adding rests.

## Screens and menus

- Group settings in pages, show each page's current state on the first page, and explain the
  chosen row in one line at the bottom.
- A panel over part of the screen is better than a menu over all of it when a setting changes the picture.
  Moving through its pages must not change what plays (metronome).
- Show the version and build time in the menu. Without it, nobody can tell whether the new
  copy is the one running.
- Learn mode (every press says what it did) replaces a manual, and shows which actions are hard
  to explain.
- Add undo early. Big edits such as reverse or cut are not safe to try without it.
- Ask before deleting. Save by itself, shortly after each change.
- Test the largest text size; long labels overflow there first.

## Sound

- Recordings beat synthesis. Moving from the simple tone to a recorded guitar was the
  largest single improvement in SATB.
- Look for sources that are free for any use, and keep the credits with the app. The guitar is
  from the University of Iowa samples. For strings and horns, VSCO 2 Community Edition (CC0) is
  the best candidate we found; it is not tried yet.
- Raw recordings need work: cut the notes apart, drop spoiled takes, correct the tuning and even
  out the level. Filter out rumble below about 80 Hz first; it hid the real note starts.
- Add a little room sound to dry recordings.
- Load samples in the background, and keep a simple sound to fall back on if the file is missing
  or damaged. Our 38 MB pack has a checksum for that.
- Render sound in plain Rust with no device code, so tests can check it without a speaker.

## Build and test

- Most work needs no Brick. In order: tests that draw screens to `target/snapshots/*.png`,
  then the Mac window (`cargo run -p satb`), then the Brick.
- Look at the pictures, not only the test results. They show overlaps that tests miss.
- Build in Docker with NextUI's toolchain (`tools/docker`). It matches the Brick's older system
  libraries; a normal Linux build may need newer ones and not start.
- Use `--platform linux/arm64` for every Docker command, also when running the build.
- Before copying, start the built app in that container with
  `SDL_VIDEODRIVER=offscreen SDL_AUDIODRIVER=dummy`. This finds missing files and libraries,
  but not problems with the real screen, buttons or sound.

## Copying to the card

- **Use one way at a time.** Never send files over Wi-Fi while the card is also open on a
  computer over USB. After we did, the card had damaged files and the app would not start.
- Eject the card on the computer before you use it on the Brick again.
- If an app stops loading, compare its checksum with the build before looking for a bug.
- Keep free space on the card, and back up songs: they are plain files in `Minizart/`.

## Not known yet

- How the apps behave under NextUI, and how much battery they use.
- Sound delay on the Brick, which matters for anything played live. SATB asks for 512 frames at
  48 kHz (about 11 ms), but we have not measured the real delay.
- Networking, for the practice app: a wrong device clock can break secure connections, Wi-Fi may
  drop during sleep, and requests must never block the screen.
