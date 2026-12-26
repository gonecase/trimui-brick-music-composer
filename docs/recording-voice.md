# Record the voice for the metronome

You make one recording with your phone. A script cuts it into words. It takes about 5 minutes for
each list.

## Prepare

- Choose a small, quiet room with soft things in it, such as a bedroom. Switch off fans and close
  the windows.
- Put the phone on something soft, 20 to 30 cm from your mouth, a little to one side so that your
  breath does not hit it. Do not hold it, and do not move it while you record.
- Use the normal voice recorder. If it has a quality setting, choose the best one (on an iPhone:
  "Lossless").
- Set phone notifications to silent.

## Record

1. Start the recorder and wait two seconds.
2. Say the first word **four times**, about one second apart.
3. Wait **four seconds**. Count them silently. This pause tells the script that a new word comes.
4. Go on with the next word in the same way, to the end of the list.
5. Wait two seconds and stop.

Say every word short and firm, with the same strength and at the same pitch, as if you count for a
class. If a word goes wrong, say it once more in the same rhythm; an extra take does no harm.

**Konnakol**, in this order:

> tha, ka, ki, ta, dhi, mi, gi, na, thom, jho, nu

**Counting**, in this order (a separate recording):

> one, two, three, four, five, six, seven, eight, nine, ten, eleven, twelve, thirteen, fourteen,
> fifteen, sixteen, e, and, a, trip, let

"e" sounds as in "see", "a" as in "about", and "trip" and "let" are the two halves of "triplet".

## Cut

Copy the recording to the Mac. In the project folder, run one command:

```sh
tools/voice-cut.py ~/Downloads/konnakol.m4a --list konnakol
```

For the counting list, use `--list counting`. The files go to `assets/metronome/voice/`.

Then listen to `assets/metronome/voice/check.wav`. It has all words in a row, in the order of the
list. The table on the screen shows which take was used and what may be wrong.

## If something is wrong

- **One word is not good.** Record only that word, four times, and run
  `tools/voice-cut.py ~/Downloads/again.m4a --words ki`. For more words, use commas: `--words ki,ta`.
- **"Cannot tell the words apart".** The pauses between words were too short, or there was a loud
  noise. The script shows where it heard something. Nothing was written.
- **"too loud, distorted".** Move the phone further away.
- **An .m4a file does not open.** The script needs `ffmpeg` for that. You can also save the recording as
  a WAV file.

## Use

On the Mac, start the metronome from the project folder. On the Brick, the words can also go to
`Minizart/metronome/sounds/voice/` on the card. Those are used before the ones that come with the app.
Choose "konnakol" or "1 e & a" as the sound.

Until there is a recording, a computer voice can count. `tools/voice-computer.sh` makes it with the voices of
the Mac, for personal use only. A recorded word always goes before it.

Tanpura recordings work in the same way: single plucks with the note in the name, such as
`tanpura-C3.wav` or `tanpura-F#2.wav` (C3 is the C below middle C), in `assets/metronome/` or
`Minizart/metronome/sounds/`. The more notes there are, the better it sounds.
