# Brick Minizart

Small Rust music apps for the TrimUI Brick (NextUI, platform `tg5040`). See [PLAN.md](PLAN.md).

## Layout

```
crates/brick-core   canvas (tiny-skia), bitmap text, Button/Input, App trait
crates/brick-audio  small synth + note sequencer (placeholder for a SoundFont later)
crates/brick-sdl    SDL2 runner for desktop and device: window, input, audio, dev reload
apps/satb           SATB sketcher (model, editor, view) + pak/launch.sh
```

## Desktop

Needs Homebrew SDL2 (`brew install sdl2`).

```bash
cargo run -p satb
```

```bash
cargo run -p satb -- --scale 0.75
```

Keys: arrows = D-pad, `L` A, `K` B, `I` X, `J` Y, `Q`/`E` L1/R1, `1`/`3` L2/R2,
`Shift` Select, `Enter` Start, `Esc` Menu (save and quit), `Tab` FN1 (settings), `O` FN2. Songs are saved in `data/satb/songs/`.

## Tests and snapshots

```bash
cargo test --workspace
```

Screens are written to `target/snapshots/*.png` for review.

## SATB controls

| Button | Action |
|---|---|
| Left / Right | previous / next note in the active voice; Right on the last note adds a rest of the same length (not when held) |
| Up / Down | pitch one semitone up / down, spelled for the bar's key |
| L1 / R1 | previous / next voice (cursor keeps its time position) |
| L2 / R2 | shorter / longer duration of the selected note |
| A | add a note after the cursor (same pitch; length = the bar's beat unit, e.g. 1/8 in 6/8) |
| B | delete note |
| X | accidental: sharp, flat, natural, none |
| Y | toggle dot |
| Select | toggle note / rest |
| Start | play / stop from the cursor's bar |
| FN1 | settings: bar (time signature, key; from the cursor's bar on) and song (title, tempo, tuning, view) |
| FN2 | tab views: cycle the note's string (auto, then each string that can play it) |
| Menu | save and quit |

## True size preview

The Brick screen is 1024x768 at about 400 ppi (65 x 49 mm). The desktop window can show it at
that physical size so text and staff sizes can be judged before running on the device:

- Press `T` in the window to switch between normal and true size, or start with `--true-size`.
- The default assumes about 127 screen points per inch (current MacBook default resolution).
  Hold a ruler to the window: the screen area should be 65 mm wide. If not, pass
  `--ppi <n>` (for example `cargo run -p satb -- --true-size --ppi 110`).

## Fonts

Fonts are embedded in the binary from `assets/fonts/` (both SIL Open Font License, licence
files next to them):

- Atkinson Hyperlegible (regular, bold): UI text.
- Bravura (SMuFL): clefs, noteheads, flags, rests, accidentals, time signatures. Drawn at
  4 x staff space px.

Text sizes are constants at the top of `apps/satb/src/view.rs`.

## Screen

- Top bar: song info (title, tempo, length in bars and time, guitar tuning).
- Notation staves (Settings > App): one staff (default) or two.
  - One staff: treble clef with an 8 below, as in guitar music. Notes are written an octave
    higher than they sound, so all four voices fit on one staff.
  - Two staves: treble and bass at real pitch. Notes from middle C (C4, C3 in Yamaha/Logic
    naming) up go on the treble staff, lower notes on the bass staff, whatever the voice.
    Rests stay with their voice (S, A treble; T, B bass).
- Bottom bar, one line: the selected note (voice letter in its colour, pitch, length, string
  and fret in tab views), then the time signature, key and new-note length of its bar.
- All text is one size: 28 px at 100% text size. Items in the top and bottom bars that do
  not fit at a large text size are left out (the tuning first). Long settings and controls
  lists scroll; a small triangle shows there is more.
- Notation and tab size scale the staff or tab and the note spacing. The view is always
  fitted between the two bars, so very large sizes (above about 140% for one staff, less
  for two staves or with both views) are limited by the screen height.

## Settings (FN1)

Up/Down choose a row, Left/Right change it, A runs an action, FN1 or B close.

- Bar: beats per bar, beat unit, key. Changes apply from the cursor's bar until the next
  change; setting a bar back to the previous values removes the change. Changed bars show a
  label next to the bar number.
- Song: title, tempo, guitar tuning (Standard, Drop D, Half step down, DADGAD, Open G,
  Open D).
- File: Save (saves now; songs also save 2 s after each change and on quit), Open (list of
  songs with title, created and updated dates, newest first; A opens, B goes back), New song
  (saves the open song, starts an empty one with a random name such as "Amber Harbour", "Lanterns at Dusk" or
  "The Quiet Comet" or "Salt and Thunder", never one another song has). The word lists are
  plain text in `apps/satb/src/words/` (about 440 adjectives, 670 nouns, plus places, times
  of day and seasons): edit them and rebuild. `cargo test -p satb sample_titles -- --ignored
  --nocapture` prints a fresh batch of names.
- Chords: Progressions opens the chords screen (below).
- Metronome: click while playing (on/off), count-in (none, 1 or 2 bars, before Start plays;
  works with the click off too), accent on the first beat, 6/8, 9/8 and 12/8 counted in
  dotted beats or every eighth, subdivide (off, 2, 3 or 4 per beat), sound (click,
  woodblock, beep; changing it plays a sample), volume (10-100%), tap tempo (tap A in time
  with the beat; Left/Right nudge the song tempo), and metronome only (clicks from the
  cursor's bar at the song tempo, following time signature changes, until Start). Saved in
  prefs.json.
- Voices: show or hide soprano, alto, tenor, bass. Hidden voices are not drawn, are skipped
  by L1/R1, and are left out of the guitar fingering; they still play. One voice always
  stays shown.
- App: view (notation, both, tab), notation staves (one or two), text size, notation size,
  tab size (each 70-160% in steps of 10), colour theme, controls (all buttons and, on the
  desktop, their keys).
- Title: A starts editing. Up/Down change the letter, Left/Right move (Right at the end adds a
  letter), B deletes, A finishes.

Files: each song is `data/satb/songs/song-<created time>.satb.json`; view, staves, sizes,
theme, hidden voices and the open song are in `data/satb/prefs.json`. A score saved by an
earlier version as `data/satb/current.satb.json` is moved into the songs folder on first
start (the old file is kept as `current.satb.json.migrated`).

## Chords

Settings > Chords > Progressions. The 81 progressions come from
[Building progressions](https://www.arjunashankar.com/log/progressions-explained) (used with
the author's permission), written there in C and transposed here to the key of the cursor's
bar: major progressions to the major tonic, minor ones to the relative minor.

- Find: mode (major and minor, major, minor), level (Beginner to Advanced+), uses (a tag such
  as inversions, secondary dominant, borrowed, neapolitan).
- Progression: Left/Right steps through the matches. The bottom of the screen shows its
  numerals, its chords in this key, and its level and tags.
- Each chord: 2 bars, 1 bar, half a bar or 1 beat (of the bar it starts in).
- Write: all four voices, bass roots only, bass as written (inversions and pedal tones),
  soprano, alto and tenor (keeping your bass), or chord symbols only.
- Insert writes the selected progression from the start of the cursor's bar; Random picks
  one of the matches and inserts it. Notes already in that span are replaced in the voices
  being written; notes before and after are kept.
- Chord here: Left/Right sets the chord symbol at the selected note from the common chords
  of the key (or none).

Four-part voicing keeps root and third (and the seventh), keeps each voice in its range
(S C4-G5, A G3-D5, T C3-G4, B E2-D4), moves each voice as little as possible and avoids
parallel fifths and octaves. Chord symbols appear on their own line under the bar numbers,
above the notation and the tab, once the song has any.

## Colour themes

Midnight (default), Dracula, Monokai, One Dark, Nord, Gruvbox, Solarized Dark, Catppuccin,
Tokyo Night, Solarized Light, GitHub Light, Paper. Defined in `crates/brick-core/src/theme.rs`
(shared with later apps); a test checks text and staff line contrast for each.

## Guitar tab

One guitar plays all four voices. Each voice keeps its colour, and the fingering keeps
voices in lanes (S on the high strings, B on the low strings) and on the same string where it
can. `apps/satb/src/tab.rs` searches over the whole piece and prefers small hand span, little
movement and low frets.

- Red `x` (and red ring on the staff): note cannot be played (out of range or no free string).
- Orange mark under the tab: the chord needs a stretch of more than 4 frets.
- Small dot next to a fret number: string chosen by hand (FN2). Changing the pitch resets it.
- Tuning is stored in the score file (`tuning`, standard EADGBE by default).

Speed check: `cargo test --release -p satb --test bench_tab -- --ignored --nocapture`
(about 70 ms for 32 dense bars on an M-series Mac; expect several times slower on the Brick).

Beat ruler (tab view only): a line above the strings with a tick on every beat of the bar's
time signature (a long tick at each bar start). In this view every beat gets at least the
same room, even when no note starts on it, so the space for each beat is easy to see.


## Device

Not built for the Brick yet: the cross-compile Docker image and `tools/dev.sh` come next
(PLAN.md section 7).
