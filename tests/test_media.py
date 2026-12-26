"""Photos and videos."""
import subprocess

import numpy as np
import pytest
from kinetype import *
from kinetype._core import FFMPEG


def test_video_background_is_frame_accurate(make, pixels, media, tmp_path):
    s = make(lambda self: self.wait(1.5), background=MediaBg(media / "ramp.mp4", zoom=0))
    v = [int(pixels(s, t)[90, 160, 0]) for t in (0.0, 0.5, 1.0, 0.25)]
    # Luma rises by 3 per frame at 30 fps: 45 luma steps (about 52 RGB) per half second.
    assert v[1] - v[0] == pytest.approx(52, abs=5) and v[2] - v[1] == pytest.approx(52, abs=5)
    assert v[0] < v[3] < v[1]
    # The threaded renderer must deliver the same frames in order.
    s.render(tmp_path / "v.mp4", quality="draft", progress=False)
    raw = subprocess.run([FFMPEG, "-v", "error", "-i", tmp_path / "v.mp4", "-vf", "scale=1:1,format=gray", "-f", "rawvideo", "-"], capture_output=True).stdout
    assert len(raw) == 36 and all(b >= a for a, b in zip(raw, raw[1:]))


def test_media_fill_and_photo(make, pixels, media):
    s = make(lambda self: (self.add(Text("O", size=600, color=MediaFill(media / "photo.png")), Media(media / "photo.png", 200).move_to(-700, 0)), self.wait(0.2)))
    px = pixels(s, 0.1)
    assert ((np.abs(px[..., :3].astype(int) - (0x30, 0x60, 0xC0)) < 6).all(-1)).sum() > 500
