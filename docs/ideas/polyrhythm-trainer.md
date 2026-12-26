# Idea: a polyrhythm trainer

Status: an idea, nothing started (25 December 2026). An app of its own, not part of the metronome.

Learn 3:2, 4:3, 5:3, 5:4 and others by saying a phrase whose rhythm is the polyrhythm. The syllables
light up as they sound; then the words fade, one side goes silent, and you go on alone.

## Which phrases work

The stressed syllables are the beats of one side. The hits of the other side fall on unstressed
syllables between them. Other syllables are placed freely in their gap. Verse with alternating
stress fits this well: a line with n stresses fits n against n - 1.

Bold syllables are stressed. Numbers are places in the cycle, which has (one side x other side) steps.

| Rhythm | Stress on | Phrase | Places |
|---|---|---|---|
| 3:2 | 3 | **Jack Nich**-ol-**son** | 0 2 3 4 |
| 3:2 | 3 | **Friends**, **Ro**-mans, **coun**-trymen (Julius Caesar) | 0 2 3 4 5 5.5 |
| 3:2 | 2 | **Dou**-ble, **dou**-ble (Macbeth) | 0 2 3 4 |
| 4:3 | 4 | **Steve** Bu-**sce**-mi **eats** po-**ta**-toes | 0 2 3 4 6 8 9 11 |
| 4:3 | 4 | **Dou**-ble, **dou**-ble, **toil** and **trou**-ble (Macbeth) | 0 2 3 4 6 8 9 11 |
| 4:3 | 3 | **Pass** the **stu**-pid **but**-ter | 0 3 4 6 8 9 |
| 4:3 | 3 | To-**mor**-row and to-**mor**-row and to-**mor**-row (Macbeth) | 11, 0 1 2 3 4 5 6 7 8 9 |
| 5:4 | 5 | But **soft**, what **light** through **yon**-der **win**-dow **breaks** (Romeo and Juliet) | 18, 0 2 4 5 8 10 12 15 16 |
| 5:3 | 5 | the same line | 13.5, 0 1.5 3 5 6 7.5 9 10 12 |

The places were worked out on paper. They still have to be judged by ear; "yonder window" in 5:4 is
the least certain.

## What it could do

- Switch between the two sides over the same clicks: "Steve Buscemi" makes the four feel like the
  beat, "pass the stupid butter" the three.
- Mute either side, hide the words, change the tempo.
- Tap one side on a button while the other sounds, and see how close you are.
- Record a voice for the phrases, or show them silently over clicks.

It can use the metronome's engine for cycles with layers.
