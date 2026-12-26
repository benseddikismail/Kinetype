"""File formats and encoding."""
import json
import subprocess

import numpy as np
import pytest
from helpers import probe
from kinetype import *
from kinetype import _engine
from kinetype._core import FFMPEG


def quick(make):
    return make(lambda self: (self.play(PopIn(Text("Hi", size=500), 0.3)), self.wait(0.2)), aspect="1:1", background="#c04020")


@pytest.mark.parametrize("ext,codec", [("mp4", "h264"), ("mov", "h264"), ("webm", "vp9"), ("mkv", "h264"), ("gif", "gif")])
def test_formats(ext, codec, make, tmp_path):
    p = quick(make).render(tmp_path / f"a.{ext}", quality="draft", progress=False)
    i = probe(p)
    assert codec in i and "360x360" in i and ("Audio" in i) == (ext != "gif")


@pytest.mark.parametrize("ext", ["mov", "webm"])
def test_transparent_video(ext, make, tmp_path):
    s = make(lambda self: (self.add(Rect(500, 500, "#ff0000")), self.wait(0.3)), aspect="1:1", volume=0)
    p = s.render(tmp_path / f"a.{ext}", quality="draft", transparent=True, progress=False)
    dec = ["-c:v", "libvpx-vp9"] if ext == "webm" else []
    raw = subprocess.run([FFMPEG, "-v", "error", *dec, "-i", str(p), "-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "rgba", "-"], capture_output=True).stdout
    px = np.frombuffer(raw, "u1").reshape(360, 360, 4)
    assert px[5, 5, 3] < 5 and px[180, 180, 3] > 250 and px[180, 180, 0] > 240


def test_colors_survive_encoding(make, tmp_path):
    p = quick(make).render(tmp_path / "a.mp4", quality="draft", progress=False)
    raw = subprocess.run([FFMPEG, "-v", "error", "-i", str(p), "-frames:v", "1", "-vf", "scale=in_color_matrix=bt709:in_range=tv", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"], capture_output=True).stdout
    assert np.abs(np.frombuffer(raw, "u1").reshape(360, 360, 3)[10, 10].astype(int) - (0xC0, 0x40, 0x20)).max() <= 4


def test_mp4_rejects_transparency_and_bad_types(make, tmp_path):
    with pytest.raises(ValueError, match="transparency"):
        quick(make).render(tmp_path / "a.mp4", transparent=True)
    with pytest.raises(ValueError, match="unsupported"):
        quick(make).render(tmp_path / "a.xyz")


def test_render_is_deterministic(make):
    def c(self):
        self.play(AssembleIn(Text("same")), overlap=0.5)
        self.fx(Glitch(), Shake())
        self.wait(1)

    a, b = (make(c, look=[Grain()]).snapshot([0.2, 0.7], resolution=(320, 180)) for _ in range(2))
    assert a == b


def test_failures_do_not_hang(make, tmp_path):
    s = quick(make)
    with pytest.raises(RuntimeError):
        _engine.render_video(json.dumps(s.timeline(64, 64, 30)), str(tmp_path / "no" / "dir" / "x.mp4"), ["-c:v", "libx264"], False, None, 0, None)
