#!/usr/bin/env python3
"""Cuts one long recording of spoken words into a file for each word, for the metronome.

    tools/voice-cut.py recording.m4a --list konnakol
    tools/voice-cut.py recording.wav --list counting
    tools/voice-cut.py again.wav --words ki,ta        only these, in this order

Every word is said four times, about a second apart, with a pause of three seconds or more between
words. The best take of each is written to assets/metronome/voice/<word>.wav, and all of them in a
row to check.wav beside them. How to record: docs/recording-voice.md.
Needs only Python 3; for anything but a plain WAV file also ffmpeg.
"""
import argparse
import array
import math
import operator
import pathlib
import shutil
import statistics
import subprocess
import sys
import tempfile
import wave

LISTS = {
    "konnakol": "tha ka ki ta dhi mi gi na thom jho nu".split(),
    "counting": "one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen "
                "e and a trip let".split(),
}
STEP = 0.005  # seconds between two looks at the loudness
JOIN = 0.16  # a shorter gap is inside a word, as before the k of "six"
SHORTEST = 0.04
LEVEL = 0.12  # loudness of the loudest 50 ms in every file
PEAK = 0.8


def read_wav(path):
    """Samples from -1 to 1 with one channel, and the rate."""
    with wave.open(str(path), "rb") as w:
        channels, width, rate = w.getnchannels(), w.getsampwidth(), w.getframerate()
        raw = w.readframes(w.getnframes())
    if width not in (2, 3):
        raise wave.Error("not 16 or 24 bits")
    if width == 3:
        # the two upper bytes are enough
        cut = bytearray(len(raw) // 3 * 2)
        cut[0::2], cut[1::2] = raw[1::3], raw[2::3]
        raw = bytes(cut)
    x = array.array("h", raw[:len(raw) // 2 * 2])
    if sys.byteorder == "big":
        x.byteswap()
    if channels > 1:
        sides = [x[c::channels] for c in range(channels)]
        return [sum(f) / channels / 32768 for f in zip(*sides)], rate
    return [s / 32768 for s in x], rate


def read(path):
    if path.suffix.lower() in (".wav", ".wave"):
        try:
            return read_wav(path)
        except (wave.Error, EOFError) as e:
            why = str(e)
    else:
        why = "not a WAV file"
    if not shutil.which("ffmpeg"):
        sys.exit(f"{path}: {why}. Save it as a WAV file with 16 bits, or install ffmpeg.")
    with tempfile.TemporaryDirectory() as d:
        out = pathlib.Path(d) / "in.wav"
        command = ["ffmpeg", "-v", "error", "-i", str(path), "-vn", "-ac", "1", "-ar", "48000", "-c:a", "pcm_s16le", str(out)]
        if subprocess.run(command, stdin=subprocess.DEVNULL).returncode:
            sys.exit(f"ffmpeg cannot read {path}")
        return read_wav(out)


def high_pass(x, rate, hz=70):
    """Without rumble, which hides where words start."""
    k = 1 - math.exp(-2 * math.pi * hz / rate)
    a = b = 0.0
    out = []
    for s in x:
        a += (s - a) * k
        s -= a
        b += (s - b) * k
        out.append(s - b)
    return out


def rms(x):
    return math.sqrt(sum(map(operator.mul, x, x)) / len(x)) if x else 0.0


def loudness(x, step):
    return [rms(x[i:i + step]) for i in range(0, len(x), step)]


def find_takes(env):
    """(first, last) step of everything that is said, and the noise of the room."""
    ordered = sorted(env)
    room = ordered[len(ordered) // 10]
    voice = ordered[int(len(ordered) * 0.98)]
    if voice < 0.003:
        sys.exit("The recording is almost silent.")
    limit = max(room * 3.5, voice * 0.05)
    if limit > voice * 0.5:
        sys.exit("The room is almost as loud as the voice. Record in a quieter place, closer to the phone.")
    takes = []
    for i, e in enumerate(env):
        if e > limit:
            if takes and (i - takes[-1][1]) * STEP < JOIN:
                takes[-1][1] = i
            else:
                takes.append([i, i])
    # short ticks and far away sounds are not words
    loud = [max(env[a:b + 1]) for a, b in takes]
    usual = statistics.median(loud) if loud else 0
    return [(a, b) for (a, b), m in zip(takes, loud) if (b - a + 1) * STEP >= SHORTEST and m > usual * 0.15], room


def group(takes, count, each):
    """Takes of the same word, by the longest pauses. The second value is a warning."""
    if len(takes) < count:
        return None, f"{len(takes)} sounds for {count} words"
    gaps = [takes[i + 1][0] - takes[i][1] for i in range(len(takes) - 1)]
    order = sorted(range(len(gaps)), key=lambda i: -gaps[i])
    cuts, rest = sorted(order[:count - 1]), order[count - 1:]
    if count == 1 or not rest or gaps[order[count - 2]] > 1.25 * gaps[rest[0]]:
        edges = [0] + [c + 1 for c in cuts] + [len(takes)]
        return [takes[a:b] for a, b in zip(edges, edges[1:])], ""
    if len(takes) == count * each:
        return [takes[i:i + each] for i in range(0, len(takes), each)], f"pauses are too even; counted {each} takes for each word"
    return None, "the pauses between words are not longer than those between takes"


def choose(takes, env):
    """The take that is most like the others, and what is wrong with it."""
    length = [b - a + 1 for a, b in takes]
    level = [20 * math.log10(max(env[a:b + 1]) + 1e-9) for a, b in takes]
    usual_length, usual_level = statistics.median(length), statistics.median(level)
    costs = []
    for (a, b), n, db in zip(takes, length, level):
        # breath or noise just before the word; two steps before it belong to the word itself
        before = env[max(0, a - 30):max(0, a - 2)]
        dirt = 20 * math.log10((max(before) if before else 0) + 1e-9) - db
        clean = max(0, dirt + 34) / 10
        costs.append(2 * abs(math.log(n / usual_length)) + abs(db - usual_level) / 6 + clean)
    best = min(range(len(takes)), key=costs.__getitem__)
    return best, costs[best]


def cut(x, rate, env, take, room):
    """The word, from just before it starts until it has faded."""
    step = int(rate * STEP)
    a, b = take
    most = max(env[a:b + 1])
    # quiet beginnings, such as s and th, are below the limit that finds words
    low = max(room * 2, most * 0.02)
    first = a
    while first > 0 and a - first < 24 and env[first - 1] > low:
        first -= 1
    last = b
    while last + 1 < len(env) and last - b < 60 and env[last + 1] > low:
        last += 1
    fine = max(1, rate // 1000)
    start = first * step
    while start < a * step and rms(x[start:start + fine]) < low:
        start += fine
    start = max(0, start - 4 * fine)
    y = x[start:(last + 1) * step + 10 * fine]
    rise, fall = 3 * fine, 15 * fine
    n = len(y)
    y = [s * min(1, i / rise, (n - 1 - i) / fall) for i, s in enumerate(y)]
    loud = max(rms(y[i:i + rate // 20]) for i in range(0, max(1, n - rate // 20), rate // 100))
    gain = min(LEVEL / loud, PEAK / max(map(abs, y)))
    return [s * gain for s in y]


def write(path, x, rate):
    data = array.array("h", (round(max(-1, min(1, s)) * 32767) for s in x))
    if sys.byteorder == "big":
        data.byteswap()
    with wave.open(str(path), "wb") as w:
        w.setparams((1, 2, rate, 0, "NONE", ""))
        w.writeframes(data.tobytes())


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("recording", type=pathlib.Path)
    p.add_argument("--list", choices=LISTS, help="which words were said")
    p.add_argument("--words", help="other words or another order, with commas")
    p.add_argument("--takes", type=int, default=4, help="how often each word was said (4)")
    root = pathlib.Path(__file__).resolve().parent.parent
    p.add_argument("--out", type=pathlib.Path, default=root / "assets/metronome/voice", help="folder for the files")
    args = p.parse_args()
    if bool(args.list) == bool(args.words):
        p.error("say --list konnakol, --list counting, or --words with your own list")
    words = LISTS[args.list] if args.list else [w.strip() for w in args.words.split(",") if w.strip()]
    known = {w for l in LISTS.values() for w in l}
    if not words or set(words) - known:
        p.error("the metronome does not know: " + (", ".join(sorted(set(words) - known)) or "an empty list"))
    if not args.recording.is_file():
        p.error(f"no such file: {args.recording}")

    raw, rate = read(args.recording)
    if not raw:
        sys.exit("The recording is empty.")
    x = high_pass(raw, rate)
    env = loudness(x, int(rate * STEP))
    takes, room = find_takes(env)
    groups, warning = group(takes, len(words), args.takes)
    if groups is None:
        print("start of each sound, in seconds:", " ".join(f"{a * STEP:.1f}" for a, _ in takes))
        sys.exit(f"Cannot tell the words apart: {warning}. Nothing was written.\n"
                 "Record again with longer pauses between words, or do a part of the list with --words.")
    if warning:
        print("Note:", warning)

    args.out.mkdir(parents=True, exist_ok=True)
    row = [0.0] * (rate // 5)
    print(f"{'word':10}{'takes':>6}{'best':>6}{'at':>9}{'length':>9}   notes")
    for word, found in zip(words, groups):
        best, cost = choose(found, env)
        a, b = found[best]
        y = cut(x, rate, env, found[best], room)
        notes = []
        if len(found) != args.takes:
            notes.append(f"expected {args.takes} takes")
        if max(map(abs, raw[int(a * STEP * rate):int((b + 1) * STEP * rate)])) > 0.985:
            notes.append("too loud, distorted")
        if cost > 1.2:
            notes.append("takes differ a lot or start with noise, listen to it")
        if len(y) > rate:
            notes.append("long")
        write(args.out / f"{word}.wav", y, rate)
        row += y + [0.0] * (rate * 2 // 5)
        at = f"{int(a * STEP) // 60}:{a * STEP % 60:04.1f}"
        print(f"{word:10}{len(found):6}{best + 1:6}{at:>9}{len(y) * 1000 // rate:6} ms   {'; '.join(notes)}")
    write(args.out / "check.wav", row, rate)
    print(f"\n{len(words)} words in {args.out}\nListen to {args.out / 'check.wav'}: all of them in a row.")


if __name__ == "__main__":
    main()
