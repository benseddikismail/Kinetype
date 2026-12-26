"""Every animation, transition, effect and background, checked the same way."""

import numpy as np
import pytest
from helpers import img, ink, scene
from kinetype import *
from kinetype import animations, backgrounds, effects, transitions


@pytest.mark.parametrize("cls", animations.ENTRANCES, ids=lambda c: c.__name__)
def test_entrance_ends_at_rest(cls, make, pixels):
    def c(self):
        t = Scribble(Text("Kinetype")) if cls is Draw else Text("Kinetype")
        self.play(SlamIn(t, drift=0) if cls is SlamIn else TypeOn(t, cursor=False) if cls is TypeOn else cls(t))
        self.wait(0.5)

    def still(self):
        t = Scribble(Text("Kinetype")) if cls is Draw else Text("Kinetype")
        if cls is DrawOutline:
            t.outline(4, "white")
        self.add(t)
        self.wait(1)

    s = make(c)
    first, last = pixels(s, 0), pixels(s, s.duration - 0.05)
    want = pixels(make(still), 0.5)
    assert np.abs(last.astype(int) - want).max() <= 3, "must settle exactly on the resting pose"
    assert ink(first) < ink(want) * 3 and not np.array_equal(first, want)


@pytest.mark.parametrize("cls", animations.EXITS, ids=lambda c: c.__name__)
def test_exit_leaves_nothing(cls, make, pixels):
    s = make(lambda self: (self.add(t := Text("Kinetype")), self.wait(0.1), self.play(cls(t)), self.wait(0.2)))
    assert ink(pixels(s, 0.05)) > 10
    assert ink(pixels(s, s.duration - 0.05)) == 0


@pytest.mark.parametrize("cls", animations.EMPHASIS, ids=lambda c: c.__name__)
def test_emphasis_moves(cls, make, pixels):
    def c(self):
        t = Counter(0) if cls is CountTo else Text("Kinetype")
        self.add(t)
        self.wait(0.1)
        self.play(cls(t, 99) if cls is CountTo else cls(t, "red") if cls is Recolor else cls(t))
        self.wait(1)

    s = make(c)
    base = pixels(s, 0.05)
    assert any(not np.array_equal(base, pixels(s, 0.1 + x)) for x in (0.1, 0.2, 0.33, 0.5))
    if not issubclass(cls, Loop) and cls not in (Recolor, CountTo):
        assert np.abs(pixels(s, s.duration - 0.05).astype(int) - base).max() <= 3


@pytest.mark.parametrize("cls", transitions.TRANSITIONS, ids=lambda c: c.__name__)
def test_transition_goes_from_a_to_b(cls, make, pixels):
    s = make(lambda self: (self.wait(0.5), self.transition(cls(0.5), background="#0000ff"), self.wait(1)), background="#ff0000")
    assert tuple(pixels(s, 0.4)[90, 160]) == (255, 0, 0, 255)
    assert tuple(pixels(s, 1.05)[90, 160]) == (0, 0, 255, 255)
    assert (pixels(s, 0.75)[..., 3] == 255).all()


@pytest.mark.parametrize("cls", effects.EFFECTS, ids=lambda c: c.__name__)
def test_effect_changes_picture(cls, make, pixels):
    def c(self):
        self.add(Text("Kinetype", color="#ffd0a0"))
        self.fx(cls())
        self.wait(1)

    plain = make(lambda self: (self.add(Text("Kinetype", color="#ffd0a0")), self.wait(1)), background="#406080")
    s = make(c, background="#406080")
    assert any(not np.array_equal(pixels(s, t), pixels(plain, t)) for t in (0.05, 0.12, 0.2))


@pytest.mark.parametrize("cls", backgrounds.BACKGROUNDS, ids=lambda c: c.__name__)
def test_background_fills_frame(cls, make, pixels, media):
    b = cls(media / "photo.png") if cls is MediaBg else cls()
    px = pixels(make(lambda self: self.wait(1), background=b), 0.5)
    assert (px[..., 3] == 255).all()


@pytest.mark.parametrize("fx", [Sparks, Confetti])
def test_particles_start_where_told_and_end(fx):
    s = scene(lambda s: (s.fx(fx(duration=1.0).at(-400, 0)), s.wait(2)))
    a = img(s, 0.06).sum(-1)
    assert a.sum() > 0 and np.average(np.arange(480), weights=a.sum(0)) < 200
    assert img(s, 1.5).max() == 0
