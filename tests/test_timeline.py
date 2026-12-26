"""The clock, element state and helpful errors."""

import pytest
from helpers import center_x, ink
from kinetype import *


def test_play_advances_clock(make):
    seen = []

    def c(self):
        t = Text("Hi")
        self.play(FadeIn(t, 0.5))
        seen.append(self.time)
        self.play(t.animate.shift(10, 0).timing(0.25), overlap=0.1)
        seen.append(self.time)
        self.wait(1)

    s = make(c)
    assert s.duration == pytest.approx(1.65)
    assert seen == pytest.approx([0.5, 0.65])


def test_animate_moves_and_holds(make, pixels):
    def c(self):
        t = Text("O", size=300)
        self.add(t)
        self.play(t.animate.shift(480, 0).timing(0.5))
        self.play(t.animate.shift(-480, 0).scale(0.5).timing(0.5))
        self.wait(0.5)

    s = make(c, motion_blur=0)
    a, b, d = (pixels(s, t) for t in (0, 0.55, 1.3))
    # 480 units is a quarter of the frame. The return trip starts right at 0.5 s.
    assert center_x(a) == pytest.approx(160, abs=1)
    assert center_x(d) == pytest.approx(160, abs=1)
    assert ink(d) == pytest.approx(ink(a) / 4, rel=0.08)
    s2 = make(lambda self: (self.add(t := Text("O", size=300)), self.play(t.animate.shift(480, 0).timing(0.5)), self.wait(1)))
    assert center_x(pixels(s2, 1)) == pytest.approx(240, abs=1)


def test_opacity_up_and_down(make, pixels):
    def c(self):
        t = Text("O", size=400)
        self.add(t)
        self.play(t.animate.set(opacity=0.2).timing(0.2))
        self.wait(0.3)
        self.play(t.animate.set(opacity=1).timing(0.2))
        self.wait(0.3)

    s = make(c)
    full = ink(pixels(s, 0))
    assert ink(pixels(s, 0.45)) == pytest.approx(full * 0.2, rel=0.05)
    assert ink(pixels(s, 0.95)) == pytest.approx(full, rel=0.02)


def test_exit_then_return(make, pixels):
    def c(self):
        t = Text("O", size=400)
        self.add(t)
        self.play(FadeOut(t, 0.2))
        self.wait(0.3)
        self.play(PopIn(t, 0.3))
        self.wait(0.5)

    s = make(c)
    assert ink(pixels(s, 0.35)) == 0
    assert ink(pixels(s, 1.1)) == pytest.approx(ink(pixels(s, 0)), rel=0.02)


def test_part_only_changes_its_word(make, pixels):
    def c(self):
        t = Text("aa bb", size=300)
        self.add(t)
        self.play(t.words[1].animate.set(color="#ff0000").timing(0.2))
        self.wait(0.3)

    px = pixels(make(c), 0.4)
    left, right = px[:, :150], px[:, 175:]
    assert left[..., 1].max() > 200 and right[..., 1].max() < 10 and right[..., 0].max() > 200


def test_background_switch_keeps_elements(make, pixels):
    def c(self):
        self.add(Text("O", size=300, color="red"))
        self.wait(0.5)
        self.set_background("white")
        self.wait(0.5)

    s = make(c)
    assert pixels(s, 0.2)[0, 0, 0] == 0 and pixels(s, 0.7)[0, 0, 0] == 255
    assert (pixels(s, 0.7)[..., 1] < 100).any()


def test_group(make):
    g = Group(Text("a"), Text("b")).arrange(RIGHT, 100)
    assert g[1].bounds[0] - g[0].bounds[2] == pytest.approx(100, abs=0.5)
    s = make(lambda self: (self.play(PopIn(g)), self.play(g.animate.move_to(300, 0)), self.wait(0.1)))
    s.build()
    assert g._center()[0] == pytest.approx(300, abs=0.5)


def test_mistakes_are_explained(make):
    with pytest.raises(TypeError, match="self.add"):
        make(lambda self: self.play(Text("x"))).build()
    with pytest.raises(ValueError, match="adds no time"):
        make(lambda self: self.add(Text("x"))).build()

    def reuse(self):
        t = Text("x")
        self.add(t)
        self.wait(0.2)
        self.transition(Wipe)
        self.add(t)

    with pytest.raises(ValueError, match="copy"):
        make(reuse).build()
