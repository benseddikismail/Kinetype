"""Pen strokes and their sound."""

import numpy as np
from helpers import center_x, ink, read_wav
from kinetype import *


def test_write_only_adds_ink_and_follows_reading_order(make, pixels):
    s = make(lambda self: (self.play(Write(Text("hello", "Caveat", 400))), self.wait(0.1)), motion_blur=0)
    v = [ink(pixels(s, s.duration * i / 12)) for i in range(12)]
    assert all(b >= a - 0.5 for a, b in zip(v, v[1:])) and v[-1] > 50
    assert center_x(pixels(s, s.duration * 0.3)) < center_x(pixels(s, s.duration)) - 10


def test_pen_sound_follows_the_ink(make, pixels, tmp_path):
    s = make(lambda self: (self.wait(0.3), self.play(Write(Text("hey you", "Caveat", 400))), self.wait(0.3)), motion_blur=0)
    x = read_wav(s.render(tmp_path / "w.wav")).mean(1)
    n = int(s.duration * 60)
    a = np.array([ink(np.frombuffer(f[2], "u1").reshape(180, 320, 4)) for f in s.snapshot([i / 60 for i in range(n)], resolution=(320, 180))])
    e = np.array([np.sqrt((x[i * 800 : (i + 1) * 800] ** 2).mean()) for i in range(n)])
    k = np.ones(3) / 3
    d, e = np.convolve(np.diff(a, prepend=0), k, "same"), np.convolve(e, k, "same")
    c = {lag: np.corrcoef(np.roll(d, lag), e)[0, 1] for lag in range(-6, 7)}
    assert c[0] > 0.8 and abs(max(c, key=c.get)) <= 1
    assert e[:15].max() < 1e-3
