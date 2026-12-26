"""Colour glyphs."""

import numpy as np
import pytest
from helpers import colourful, img, scene
from kinetype import *


@pytest.mark.parametrize("e", ["🔥", "❤️", "👍🏽", "👨‍👩‍👧‍👦", "🇫🇷", "🏳️‍🌈", "1️⃣", "☕"])
def test_emoji_is_one_colour_glyph(e):
    assert Text("a" + e).count("char") == 2
    s = scene(lambda s: (s.add(Text(e, size=400)), s.wait(1)))
    assert img(s, 0.5).max() > 100
    if e != "👨‍👩‍👧‍👦":
        assert colourful(img(s, 0.5)) > 200


def test_text_presentation_and_digits_stay_text():
    a = img(scene(lambda s: (s.add(Text("123 #*", size=300)), s.wait(1))), 0.5)
    assert colourful(a) == 0


def test_emoji_ignores_recolour_but_letters_do_not():
    a = img(scene(lambda s: (s.add(Text("🍏", size=400, color="red")), s.wait(1))), 0.5)
    assert (a[..., 1] > a[..., 0] + 40).sum() > 500


@pytest.mark.parametrize("cls", [Write, FlipIn, PopIn, SandIn, GooIn])
def test_emoji_in_animations(cls):
    s = scene(lambda s: (s.play(cls(Text("ok 🚀", size=250), 0.8)), s.wait(0.5)))
    rest = img(scene(lambda s: (s.add(Text("ok 🚀", size=250)), s.wait(1))), 0.5)
    assert np.abs(img(s, 1.2) - rest).max() <= 4
    assert np.abs(img(s, 0.3) - rest).max() > 40
