"""Shared by the test modules."""
import subprocess
import wave

import numpy as np
from kinetype import Scene
from kinetype._core import FFMPEG


def ink(px):
    return float(px[..., :3].sum()) / 255 / 3


def center_x(px):
    m = px[..., 0].astype(float).sum(0)
    return (m * np.arange(len(m))).sum() / m.sum()


def read_wav(p):
    with wave.open(str(p)) as w:
        return np.frombuffer(w.readframes(w.getnframes()), "<i2").reshape(-1, 2) / 32768


def scene(fn, **kw):
    return type("S", (Scene,), {"construct": fn, "background": "black", **kw})()


def img(s, t, res=(480, 270)):
    w, h, px = s.snapshot(t, resolution=res)
    return np.frombuffer(px, np.uint8).reshape(h, w, 4)[..., :3].astype(int)


def colourful(a):
    return int(((a.max(-1) - a.min(-1)) > 60).sum())


def cues(s):
    return s.timeline()["audio"]


def probe(p):
    return subprocess.run([FFMPEG, "-hide_banner", "-i", str(p)], capture_output=True, text=True, encoding="utf-8", errors="replace").stderr
