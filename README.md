# Brick Minizart

Small Rust music apps for the TrimUI Brick (platform `tg5040`). See [PLAN.md](PLAN.md) for the plan and
[docs/LEARNINGS.md](docs/LEARNINGS.md) for what to know before starting another app. Ideas for later are in
[docs/ideas](docs/ideas).

## Layout

```
crates/brick-core   canvas (tiny-skia), bitmap text, Button/Input, App trait
crates/brick-audio  note sequencer, recorded guitar, simple tone, metronome
crates/brick-sdl    SDL2 runner for desktop and device: window, input, audio, dev reload
apps/satb           SATB sketcher (model, editor, view) + pak/launch.sh
apps/sight          Sight Trainer (music generator, history, trainer, view)
apps/metronome      Metronome (engine, talas, layers, rhythm phrases, drone, sounds)
packaging           stock firmware launchers and icons
```

## Desktop

Needs Homebrew SDL2 (`brew install sdl2`).

```bash
cargo run -p satb
```

```bash
cargo run -p satb -- --scale 0.75
```

```bash
cargo run -p sight
```

```bash
cargo run --release -p metronome
```

Keys: arrows = D-pad, `L` A, `K` B, `I` X, `J` Y, `Q`/`E` L1/R1, `1`/`3` L2/R2,
`Shift` Select, `Enter` Start, `Esc` Menu (save and quit), `Tab` FN1 (menu), `O` FN2. Songs are saved in `data/satb/songs/`.

## Install on the Brick (stock firmware)

Needs Docker. The first run downloads NextUI's toolchain (about 825 MB) and Rust.

```bash
tools/build-stock.sh
```

This builds all apps. Add `satb`, `sight` or `metronome` to build one.

To send one app over Wi-Fi, with SSH on, give the Brick's address and the app's folder:

```bash
tools/send-stock.sh 192.168.2.112 dist/stock/Apps/SightTrainer
```

It checks every file after copying. Without arguments it lists the built apps. Do not use it while the
card is also open on the computer over USB: that damages the card's index.

Or by card: copy the folders in `dist/stock/Apps` to `Apps` on the SD card, then open the app from the
Apps menu. (The zip files in `dist` have the same files.) Songs, settings and the log of the last
run (`satb-log.txt`, `sight-log.txt`, `metronome-log.txt`) are in `Minizart/` on the card; replacing the app keeps them.

The stock firmware can assign its own actions to FN1 and FN2. If they clash, use Menu + X and
Menu + Y instead.

## Tests and snapshots

```bash
cargo test --workspace
```

Screens are written to `target/snapshots/*.png` for review.

## Metronome

Opens as a plain click, silent until Start. FN1 opens a panel over the lower part of the screen; what plays
stays visible above it and changes at once. L1 / R1 go through its pages. Looking at a page changes nothing:
A on "Play this", or a change on the page, plays it. A line under a name marks what plays now.

- **Beats:** 1 to 16 beats, groups such as 2+2+3, accents set on the dots themselves (Left / Right, then A), clicks between beats, swing.
- **Layers:** up to four rhythms in one cycle, such as 3 against 2, and claves.
- **Tala:** the 7 suladi talas in 5 jatis and 5 nadais, and the chapu talas, with kalai and eduppu.
  The screen shows the clap, wave or finger. The tempo counts hand beats.
- **Rhythm:** write a rhythm, or let it generate one from nine one-beat rhythms.
- **Practice:** "Slow and fast" plays in blocks, such as 2 rounds at 50% of the tempo and 2 at 100%, to train
  bursts; count in, silent rounds, fewer clicks, a tempo that climbs, a timer. Works with all of the above.
- **Drone:** a modelled tanpura, or recordings if there are any.
- **More:** colours, text size, the buttons, Exit, and saved setups. Saved setups open only when you choose them. "Last session" there has what was set up when you quit.

It always opens as the plain click; only the sounds (click, volume, drone) and the look of the screen are set as before.

| Button | Main screen |
|---|---|
| Start | start and stop |
| Up / Down, L2 / R2 | tempo by 1, by 5 |
| Left / Right | next marking of a mechanical metronome |
| A | tap the tempo |
| L1 / R1 | click volume |
| X | next sound |
| FN2 or Menu + Y | drone |
| FN1 or Menu + X | the panel; there L2 / R2 change the tempo, Start plays, B closes |
| Menu | save and quit; closes the panel first |

On the rhythm phrase screen these work while it plays. While it is stopped, the buttons write, as in SATB:

| Button | Writing a rhythm |
|---|---|
| Left / Right | previous / next note; Right on the last adds a rest |
| A / B | add / delete a note |
| L2 / R2 | shorter / longer |
| Up / Down | louder / softer |
| L1 / R1 | another of the nine rhythms on this beat |
| X / Y | triplet / dot |
| Select (tap) | note or rest |
| Select (hold) + Left / Right, X | select notes, select the bar |
| Select (hold) + A, B | paste, undo |
| Select (hold) + R1, L1 | tie, no tie |
| Select (hold) + R2, Y | new rhythm, tools |

"1 e & a" counts the notes that are played: "1 2 3 4" with the plain click, "1 & a 2 e &" with a rhythm. It speaks with a computer voice made by `tools/voice-computer.sh` on a Mac (for personal use, so it is
not in git). Better are recordings, and konnakol needs them; claves play for words that are missing. See
[docs/recording-voice.md](docs/recording-voice.md). `apps/metronome/src/program.rs` is the place to start in
the code: every feature makes a `Program`, and the engine only plays that.

## Sight Trainer

Writes guitar music to read at sight, scrolls it while you play, and asks how it was. The answer
decides what comes next: another step of the course, or in free practice the level (1 to 30).

| Button | On the score |
|---|---|
| Start | read: count-in, metronome, moving line; again to stop |
| A | listen to the piece; again to stop |
| X | new music for the same step or level, also while looking it over or reading (Select in the rating box) |
| Y | show or hide the tab (hidden at first; the choice is kept) |
| Select | today's list; after a read, mark missed bars and rate |
| Left/Right, Up/Down | bar or line where reading starts; B goes back to bar 1 |
| L1/R1 | course: step back or on; free practice: lock a position (by level, open, I to XII) |
| L2/R2 | tempo |
| FN1, FN2 | menu, progress |
| Menu | save and quit; so does Exit, the last row of the menu |

### Course

The app starts in the course: 44 units in eight grades, from open position through fifth, second,
fourth, seventh and ninth to all of them. A unit has one position and key (or a mix that repeats what
came before) and five steps: scale, rhythm on one open string, pitches in even notes,
melody, and several notes at once (pairs, chords, or a melody over held bass notes). Where a position
is new, rhythms and leaps get easier again.

Dynamics, articulation and dances start in grade 3, repeats in grade 5, shifts within a phrase and a
moving second voice in grade 6. Grade 8 is about what scores have besides the notes: repeats and
endings, two moving voices, shifts, high positions, and whole pieces of 16 to 24 bars.

- "Too easy" skips a step, and whole units when you say it again and again. "Easy" and "just right"
  go on, "hard" repeats the step with new music, "too hard" goes back one step in the unit.
- The first time you read a piece there are some seconds to look it over; the status bar names the
  hardest bar. Start begins at once. Menu > Reading sets the time.
- Look ahead (Menu > Reading) hides the bar you are playing, or that one and the next; they come
  back afterwards, to check them.
- Empty bars (Menu > Reading) leaves some bars blank while you read, to practise counting on and
  joining in again. They do not count as read.
- Fluent tempo (Menu > Reading) is the speed to aim for in a unit. Units read at it with at most one
  missed bar get a bar on the left edge of the map.
- Y after reading, or Menu > Reading > Same music in, moves the piece to another position.
- The first page of Progress is the map of the course.

The units are a table in `apps/sight/src/course.rs`. All music is generated.

### After reading

- Which bars went wrong? Left and Right choose a bar, A marks it, X plays it, Start goes on. The
  number of marked bars suggests a rating. Menu > Reading > Mark missed bars turns this off.
- What marked bars have in them (key, position, rhythms, leaps and so on) is counted. Progress shows
  what is hard for you, and about a third of the new music has more of it (Menu > Drills and test >
  Use my weak spots).

### Today

Select on the score, or the first row of the menu: about ten minutes, with the reason for each part.
A drill to warm up, something to repeat, the next step of the course, a weak spot and an easy piece.
Only the course part moves your place in the course. The list is new every day and can be left out.

### Drills and test

- Find the note, Name the note, Bar from memory, Hear it first. You say yourself if you were right (A)
  or wrong (B); wrong cards come back. Up and Down change the time, Menu leaves the drill.
- Cold-read test: once a week, after the first ten pieces. New music, one try, no listening. The
  score, 0 to 100, counts how hard the music is and how many bars were right. It starts low on
  purpose: 100 is the whole course without a mistake.

### Free practice

Menu > Mode.

- Levels add eighths, dotted notes, rests, syncopation, sixteenths and triplets, more keys, key
  changes, accidentals, higher positions, position shifts, two-note chords and compound time. The
  menu can fix any of these: key, mode, key changes, time, accidentals, chords, strings, length,
  dynamics, repeats and style (study, minuet, waltz, march, chorale, song, jazz).
- From level 9 the music has dynamics and articulation, from 15 repeats and endings. The guitar plays
  them, and the metronome, the moving line and the bars you read follow repeats and "rit.".
- Each locked position has its own level. A new one starts a bit below your best level.
- A locked position covers four frets, plus a stretch to the fifth.
- "Shift to" adds a second position; the music moves between the two every four bars.
- Notes are written an octave above their sound, as usual for guitar.

### Files

The history is in `Minizart/sight/history.jsonl` on the card (`data/sight` on the desktop), outside the
app folder. It has one line per rated piece, drill or test and is only ever added to; the place in the course follows from it.
`track` says what it was: `course`, `review`, `weak`, `easy`, `cold`, `drill`, or free practice. Unknown fields and damaged
lines are skipped, so newer and older versions of the app can read the same file. Choices are in
`prefs.json` next to it.

## SATB controls

| Button | Action |
|---|---|
| Left / Right | previous / next note in the active voice; Right on the last note adds a rest of the same length (not when held) |
| Up / Down | pitch a half step up / down, spelled for the bar's key; or to the next note of the key (menu > Key and time > Up / Down moves). On a rest: starts a note at the pitch of the note before it |
| L1 / R1 | previous / next voice (cursor keeps its time position) |
| L2 / R2 | shorter / longer duration of the selected note |
| A | add a note after the cursor (same pitch; length = the bar's beat unit, e.g. 1/8 in 6/8) |
| B | delete note |
| X | accidental: sharp, flat, natural, none |
| Y | toggle dot |
| Select (tap) | toggle note / rest; with notes selected: end the selection |
| Select (hold) + another button | select, paste, undo, tools: see Selecting and tools |
| Start | play / stop from the cursor's bar |
| FN1, or Menu + X | the menu |
| FN2, or Menu + Y | tab views: cycle the note's string (auto, then each string that can play it); in solve mode: next mistake |
| Menu | save and quit (when released) |

## Learn mode

Menu > Help > Learn mode. After every press, a line above the status bar names the button and
says what it did, on the score and in the menus. Menu, which quits, is explained on the first
press and quits on the second. The setting is kept between runs.

## Counterpoint

Menu > Counterpoint:

- Solve mode (on/off, saved with the song): marks notes that break a rule in red and advice in
  orange. The panel under the score says why the note at the cursor is wrong and how to fix
  it. FN2 goes to the next mistake. New notes get the length the species asks for.
- Solve settings (kept for all songs): tips shown or hidden; explanations on, or off to see
  only the name of the mistake; check while writing, or only when every started voice reaches
  the end of the cantus; marks on the score on or off; interval numbers between the current
  voice and the cantus above the score (dissonances stand out).
- Generate cantus: writes a random cantus firmus into the cantus voice, one note per bar. It
  starts and ends on the tonic, moves mostly by step, has one high point and closes 2-1. If
  the voice holds other notes, A must be pressed twice. The other voices are kept.
- Cantus voice, cantus length (6 to 16 bars, or random), key, mode (major, minor, dorian,
  phrygian, mixolydian) and species (1 to 5).

The rules are the common textbook ones: melody (leaps, repeats, range, one high point),
dissonance treatment for each species, parallel and direct fifths and octaves, crossing,
spacing, and the opening and cadence. They are in `apps/satb/src/counterpoint.rs`. Rules
about the ending are checked once a voice reaches the end of the cantus.

Limits: one key and time signature for the whole song; species 2 to 5 need 4/4 or 2/2; there
are no ties, so a species 4 suspension is a 1/1 note that starts on beat 3. With three or four
voices each pair is checked, but not whole chords.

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
- Staves (menu > View): one staff (default) or two.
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

## Menu (FN1)

The first page lists Song, Key and time, Tools, Chords, Counterpoint, Volume, Playback, View and Help, each
with its current state, the version with its build time (to check that a new copy is running), and Exit, which saves and closes the app. A or Right opens a page, B goes back, FN1 closes the menu from
anywhere. On a page, Up/Down choose a row, Left/Right change it and A runs an action. The
line at the bottom explains the chosen row. The menu remembers the row last used on each page.

- Key and time: key, beats per bar, beat unit. Changes apply from the cursor's bar until the next
  change; setting a bar back to the previous values removes the change. Changed bars show a
  label next to the bar number.
- Song: title, tempo, guitar tuning (Standard, Drop D, Half step down, DADGAD, Open G,
  Open D).
- Song, files: Save (saves now; songs also save 2 s after each change and on quit), Song library (list
  of songs with title, created and updated dates, newest first; A opens, X deletes after
  asking, B goes back; deleting is for good, and deleting the open song starts a new one), New song
  (saves the open song, starts an empty one with a random name such as "Amber Harbour", "Lanterns at Dusk" or
  "The Quiet Comet" or "Salt and Thunder", never one another song has). The word lists are
  plain text in `apps/satb/src/words/` (about 440 adjectives, 670 nouns, plus places, times
  of day and seasons): edit them and rebuild. `cargo test -p satb sample_titles -- --ignored
  --nocapture` prints a fresh batch of names.
- Chords: opens the chords screen (below).
- Volume: everything, each voice and the metronome, from silent to 200% in steps of 10%.
  Changes are heard at once; Start plays and stops while this page (or Playback) is open.
  Very loud mixes are rounded off instead of crackling. Saved in prefs.json.
- Playback, instrument: nylon guitar (recorded; each note is played on the string the tab shows)
  or a simple tone. For all songs, saved in prefs.json. If `nylon.pack` is missing or damaged,
  the simple tone plays and the menu says so.
- Playback, octave: as written, or up an octave. Up plays every voice an octave higher, which
  helps the Brick's small speaker. Notes, tab and saved songs do not change.
- Playback, metronome: click while playing (on/off), count-in (none, 1 or 2 bars, before Start plays;
  works with the click off too), accent on the first beat, 6/8, 9/8 and 12/8 counted in
  dotted beats or every eighth, subdivide (off, 2, 3 or 4 per beat), sound (click,
  woodblock, beep; changing it plays a sample), tap tempo (tap A in time
  with the beat; Left/Right nudge the song tempo), and metronome only (clicks from the
  cursor's bar at the song tempo, following time signature changes, until Start). Saved in
  prefs.json.
- View, voices: show or hide soprano, alto, tenor, bass. Hidden voices are not drawn, are skipped
  by L1/R1, and are left out of the guitar fingering; they still play. One voice always
  stays shown.
- View: show (notation, both, tab), staves (one or two), text size, notation size,
  tab size (each 70-160% in steps of 10), colour theme.
- Help: learn mode, and all buttons (on the desktop also their keys).
- Title: A starts editing. Up/Down change the letter, Left/Right move (Right at the end adds a
  letter), B deletes, A finishes.

Files: each song is `data/satb/songs/song-<created time>.satb.json`; view, staves, sizes,
theme and hidden voices are in `data/satb/prefs.json`. The app starts with a new empty song;
earlier songs are in the Song library. A new song is first written when you change it, so unused empty
songs do not fill the list. A score saved by an
earlier version as `data/satb/current.satb.json` is moved into the songs folder on first
start (the old file is kept as `current.satb.json.migrated`).

## Selecting and tools

Hold Select and press:

| Button | Action |
|---|---|
| Left / Right | select notes from the cursor on |
| X | select the bar; again: add the next bar |
| R1 / L1 | select the same time in all voices / only in this voice |
| A | paste: after the cursor's note; on a rest, from that rest on; on a selection, instead of it |
| B | undo (up to 100 changes, in the open song) |
| Y | the tools |
| Up / Down | the note or the selection an octave up / down |

While notes are selected (Select can be let go): Left / Right change the selection, Up / Down
move all its notes, A copies, B cuts and closes the gap, X clears to rests, L2 / R2 make it
twice as fast / long, Y opens the tools, Start plays only the selection, a tap on Select ends it.

Tools (also in the menu): copy, cut, paste, paste over (later notes keep their place), repeat,
repeat a step higher or lower (a sequence), reverse, invert in the key or exactly (around the
first note of each voice), twice as long or fast, octave up or down, clear to rests, select the
whole song, undo, redo. Without a selection they work on the bar at the cursor.

With all voices selected, chord symbols are copied and moved too, and a note that sticks out
of the selection is cut there (there are no ties, so rests fill what is left of it). The code
is in `apps/satb/src/tools.rs`.

## Guitar sound

`assets/instruments/nylon.pack` (38 MB) holds 118 notes of a Raimundo 118 classical guitar from
the University of Iowa Musical Instrument Samples, free for any use. To make it again, unzip
`Guitar.mono.1644.1.zip` from https://theremin.music.uiowa.edu/MISguitar.html and run
`cargo run --release -p make-guitar -- <folder> assets/instruments/nylon.pack`. The tool cuts
the notes apart, removes low rumble, leaves out spoiled takes, corrects the tuning and evens out the level. The
player (`crates/brick-audio/src/guitar.rs`) adds a little room sound, since the recordings have
none.

## Chords

Menu > Chords. The 81 progressions come from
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
