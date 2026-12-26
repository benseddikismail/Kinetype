import subprocess
import wave

import numpy as np
import pytest
from kinetype._core import FFMPEG


@pytest.fixture(scope="session")
def media(tmp_path_factory):
    """A photo, a video whose brightness encodes time, and a click track."""
    d = tmp_path_factory.mktemp("media")
    run = lambda *a: subprocess.run([FFMPEG, "-y", "-v", "error", *map(str, a)], check=True)
    run("-f", "lavfi", "-i", "color=c=0x3060c0:s=640x360", "-frames:v", 1, d / "photo.png")
    run("-f", "lavfi", "-i", "color=c=black:s=320x180:r=30:d=2,geq=lum='16+N*3':cb=128:cr=128", "-pix_fmt", "yuv420p", "-crf", 5, d / "ramp.mp4")
    sr = 48000
    x = np.zeros(sr * 12)
    for i in range(int(12 / 0.48)):
        k = int((0.2 + i * 0.48) * sr)
        t = np.arange(3000) / sr
        x[k : k + 3000] += (np.sin(2 * np.pi * 90 * t) + 0.4 * np.sin(2 * np.pi * 2500 * t)) * np.exp(-t * 90) * 0.6
    with wave.open(str(d / "clicks125.wav"), "wb") as w:
        w.setparams((1, 2, sr, 0, "NONE", ""))
        w.writeframes((x * 32000).astype("<i2").tobytes())
    return d


@pytest.fixture
def pixels():
    def f(scene, t, w=320, h=180):
        a, b, px = scene.snapshot(t, resolution=(w, h))
        return np.frombuffer(px, "u1").reshape(b, a, 4)

    return f


@pytest.fixture
def make():
    from kinetype import Scene

    def f(construct, **attrs):
        return type("T", (Scene,), {"construct": construct, "background": "black", **attrs})()

    return f
