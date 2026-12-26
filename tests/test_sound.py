"""Synthesis and mixing."""

import numpy as np
import pytest
from helpers import read_wav
from kinetype import *


@pytest.mark.parametrize("name", list(SOUNDS))
def test_every_sound(name, make, tmp_path):
    s = make(lambda self: (self.wait(0.1), self.sound(name), self.wait(2.6)))
    x = read_wav(s.render(tmp_path / "s.wav"))
    assert 0.05 < np.abs(x).max() < 0.98 and np.abs(x[:4700]).max() == 0
    assert np.abs(np.diff(x[:, 0])).max() < 1.2
    assert abs(x.mean()) < 0.005


def test_sound_lands_on_the_hit_and_mix_never_clips(make, tmp_path):
    def c(self):
        self.wait(0.5)
        for _ in range(12):
            self.sound("impact")
        self.wait(1)

    x = np.abs(read_wav(make(c).render(tmp_path / "s.wav"))).max(1)
    assert np.argmax(x > 0.05) / 48000 == pytest.approx(0.5, abs=0.005)
    assert x.max() <= 0.98


def test_beat_detection_and_music(make, media, tmp_path):
    b = detect_beats(media / "clicks125.wav")
    assert b.bpm == pytest.approx(125, abs=0.5)
    err = [abs((t - 0.2 + 0.24) % 0.48 - 0.24) for t in b.times]
    assert np.median(err) < 0.03

    def c(self):
        self.music(media / "clicks125.wav")
        self.wait(1)
        self.to_beat()
        assert abs((self.time - 0.2 + 0.24) % 0.48 - 0.24) < 0.04
        self.wait(1)

    assert np.abs(read_wav(make(c).render(tmp_path / "m.wav"))).max() > 0.1
