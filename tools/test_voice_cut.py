#!/usr/bin/env python3
"""Tests voice-cut.py with made-up words: python3 tools/test_voice_cut.py"""
import array
import math
import pathlib
import random
import subprocess
import sys
import tempfile
import unittest
import wave

TOOL = pathlib.Path(__file__).with_name("voice-cut.py")
RATE = 16000
KONNAKOL = "tha ka ki ta dhi mi gi na thom jho nu".split()
COUNTING = 21


def sound(hz, secs, level=0.3, hiss=0.0):
    """A buzz with a soft hiss before it, as in "six"."""
    n = int(secs * RATE)
    buzz = (sum(math.sin(2 * math.pi * hz * h * i / RATE) / h for h in (1, 2, 3)) for i in range(n))
    voice = [level * min(1, i / 150, (n - i) / 900) * s for i, s in enumerate(buzz)]
    return [random.uniform(-0.05, 0.05) for _ in range(int(hiss * RATE))] + voice


def quiet(secs):
    return [0.0] * int(secs * RATE)


def recording(count, between=1.0, pause=3.5, takes=4):
    """Word k has the pitch 150 + 20 k. The second take is spoiled: too long, with a breath before it."""
    random.seed(1)
    x = quiet(1.5)
    for k in range(count):
        for t in range(takes):
            if t == 1:
                x += [random.uniform(-0.03, 0.03) for _ in range(RATE // 10)] + sound(150 + 20 * k, 0.6, 0.6)
            else:
                x += sound(150 + 20 * k, 0.22 + 0.01 * t, 0.3 * random.uniform(0.9, 1.1), hiss=0.06 if k == 5 else 0)
            x += quiet(random.uniform(0.85, 1.15) * between)
        x += quiet(pause - between)
    # a room with noise and rumble
    return [s + random.gauss(0, 0.002) + 0.02 * math.sin(2 * math.pi * 25 * i / RATE) for i, s in enumerate(x)]


def save(path, x, width=2, channels=1):
    with wave.open(str(path), "wb") as w:
        w.setparams((channels, width, RATE, 0, "NONE", ""))
        full = (1 << (8 * width - 1)) - 1
        w.writeframes(b"".join(int(max(-1, min(1, s)) * full).to_bytes(width, "little", signed=True) * channels for s in x))


def load(path):
    with wave.open(str(path), "rb") as w:
        return [s / 32768 for s in array.array("h", w.readframes(w.getnframes()))]


def pitch(x):
    x = x[len(x) // 3:len(x) * 2 // 3]
    power = lambda f: math.hypot(*(sum(s * g(2 * math.pi * f * i / RATE) for i, s in enumerate(x)) for g in (math.sin, math.cos)))
    return max(range(140, 600, 5), key=power)


class VoiceCut(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.dir = pathlib.Path(self.temp.name)

    def tearDown(self):
        self.temp.cleanup()

    def run_tool(self, x, *args, **how):
        save(self.dir / "in.wav", x, **how)
        return subprocess.run([sys.executable, str(TOOL), str(self.dir / "in.wav"), "--out", str(self.dir / "out"), *args],
                              capture_output=True, text=True)

    def test_konnakol(self):
        r = self.run_tool(recording(11), "--list", "konnakol")
        self.assertEqual(r.returncode, 0, r.stderr)
        rows = [line.split() for line in r.stdout.splitlines()[1:12]]
        self.assertEqual([row[0] for row in rows], KONNAKOL)
        for k, row in enumerate(rows):
            self.assertEqual(row[1], "4")
            self.assertNotEqual(row[2], "2", "the spoiled take")
            x = load(self.dir / "out" / f"{row[0]}.wav")
            self.assertAlmostEqual(pitch(x), 150 + 20 * k, delta=6)
            start = next(i for i, s in enumerate(x) if abs(s) > 0.03) / RATE
            self.assertLess(start, 0.015, row[0])
            self.assertTrue(0.2 < len(x) / RATE < 0.4, f"{row[0]} {len(x) / RATE}")
            self.assertTrue(0.1 < max(map(abs, x)) <= 0.81)
        self.assertTrue((self.dir / "out/check.wav").exists())

    def test_counting_in_stereo_with_24_bits(self):
        r = self.run_tool(recording(COUNTING), "--list", "counting", width=3, channels=2)
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(len(list((self.dir / "out").glob("*.wav"))), COUNTING + 1)

    def test_an_extra_take(self):
        r = self.run_tool(recording(1, takes=5) + recording(1), "--words", "ki,ta")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("expected 4 takes", r.stdout)

    def test_even_pauses(self):
        r = self.run_tool(recording(3, pause=1.0), "--words", "ki,ta,na")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("counted 4 takes", r.stdout)
        r = self.run_tool(recording(3, pause=1.0, takes=3), "--words", "ki,ta,na")
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("Nothing was written", r.stderr)

    def test_silence_and_nonsense(self):
        self.assertNotEqual(self.run_tool(quiet(3), "--list", "konnakol").returncode, 0)
        self.assertNotEqual(self.run_tool(quiet(3), "--words", "hello").returncode, 0)


if __name__ == "__main__":
    unittest.main()
