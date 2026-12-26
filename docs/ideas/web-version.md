# Idea: the apps in a browser

Status: an idea, nothing started (25 December 2026).

Compile the apps to WebAssembly and host them, with extra features that make use of a large screen.

## Why it fits

The apps draw all their pixels into a canvas (`brick-core`) and make their own sound (`brick-audio`).
Only `brick-sdl`, about 360 lines, knows about the device. The web version would be a second runner
next to it, with the same music, course and drills.

## What needs work

- Saving: history, settings and songs are files. In a browser they go to browser storage, with export
  and import, because clearing the browser removes them. File access is spread over `apps/satb` and
  `apps/sight` and would need one place of its own first.
- Sound: the synth has to run in the browser's audio thread, and can only start after a click. Smooth
  sound is the main technical risk.
- Clock: `std::time::Instant` and `SystemTime` do not work in a browser and need a replacement.
- Dependencies: the app crates depend on `brick-sdl`, and `satb` on `libc`. Both must become optional.
- Size: `nylon.pack` is 38 MB. Compress it, or load it after the start and play the simple tone first.
- Layout: made for 1024x768.

## What a large screen could add

- Sight Trainer: a whole page of music as on a stand, mouse and touch, printing.
- SATB: click to place notes, staves and tab together, a piano keyboard, MIDI and PDF export.
- Both: share a piece by link; later an account that keeps the Brick and the web the same.
- A microphone is much easier to use in a browser than on the Brick.

## Steps

1. Trial: Sight Trainer in a browser as it is, at Brick size. Answers the questions about sound and
   speed.
2. A layout for large screens, not a stretched Brick screen.
3. SATB, with what was learned.

It can be hosted as plain files, without a server or accounts. The guitar recordings may be used in
any project (see `nylon-guitar-credits.txt`) and the fonts have open licences.

## Open question

Who is it for? A tool for a few people can stay simple. A public product needs accounts, sync and
support.
