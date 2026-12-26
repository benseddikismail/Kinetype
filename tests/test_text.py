"""Easing, colours, layout and shaping."""

import kinetype
import pytest
from kinetype import *


@pytest.mark.parametrize("name", list(EASINGS))
def test_easings_start_and_end(name):
    f = EASINGS[name]
    assert abs(f(0)) < 1e-6 and abs(f(1) - 1) < 1e-6


def test_easing_factories():
    for f in (spring(0.5), spring(0), bezier(0.25, 0.1, 0.25, 1), steps(4)):
        assert abs(f(0)) < 1e-3 and abs(f(1) - 1) < 1e-3
    assert max(spring(0.6)(i / 100) for i in range(101)) > 1.05
    assert bezier(0, 0, 1, 1)(0.3) == pytest.approx(0.3, abs=1e-3)


def test_colors():
    assert kinetype.colors.rgba("#f00") == (1, 0, 0, 1)
    assert kinetype.colors.rgba((0, 0.5, 1)) == (0, 0.5, 1, 1.0)
    for bad in ("nope", "#12", (255, 0, 0)):
        with pytest.raises(ValueError):
            kinetype.colors.rgba(bad)


def test_layout_units():
    t = Text("Hello big\nworld")
    assert t.layout["word_text"] == ["Hello", "big", "world"]
    assert (t.count("char"), t.count("line")) == (13, 2)
    assert t.words[0].bounds[2] < t.words[1].bounds[0]


def test_arabic_is_shaped_and_right_to_left():
    t = Text("مرحبا بالعالم", font="Cairo")
    assert t.words[0].bounds[0] > t.words[1].bounds[2]
    joined = Text("بب", font="Cairo").width
    single = Text("ب", font="Cairo").width
    assert joined < single * 1.9  # joined forms are narrower than isolated ones


def test_text_fits_frame_wraps_and_finds():
    assert Text("much too long " * 12).width <= 1920 * 0.93
    assert Text("a b c d e f g h", size=200, max_width=500).count("line") > 1
    t = Text("Make it, fast!")
    assert t.find("FAST").idx == [2]
    with pytest.raises(ValueError, match="slow"):
        t.find("slow")


def test_helpful_errors():
    with pytest.raises(RuntimeError, match="not found"):
        _ = Text("x", font="No Such Font 123").width
    with pytest.raises(ValueError, match="unknown sound"):
        Sound("kaboom")
    with pytest.raises(FileNotFoundError):
        MediaBg("missing.mp4")
