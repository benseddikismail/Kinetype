"""Transitions between shots: ``self.transition(Whip(LEFT), background="white")``."""
from __future__ import annotations

import math
from typing import Any, Optional

from ._core import AUTO, LEFT, RIGHT, Vec
from .colors import ColorLike, rgba
from .easing import EaseLike


class Transition:
    kind, sound, ease = "crossfade", None, "cubic_in_out"
    duration = 0.5
    #: Fraction of the transition after which the next shot's clock starts.
    enter = 0.6

    def __init__(self, duration: Optional[float] = None, *, ease: Optional[EaseLike] = None, sound: Any = AUTO, color: Optional[ColorLike] = None, count: int = 0):
        if duration is not None:
            self.duration = duration
        if ease is not None:
            self.ease = ease
        if sound is not AUTO:
            self.sound = sound
        self.color, self.count = color, count
        self.angle = 0.0

    def ir(self, t: float) -> dict:
        return {"kind": self.kind, "t": t, "d": self.duration, "ease": self.ease, "angle": self.angle, "n": self.count or getattr(self, "n", 0),
                "color": rgba(self.color) if self.color is not None else None}


class _Directed(Transition):
    default: Vec = LEFT

    def __init__(self, direction: Optional[Vec] = None, duration: Optional[float] = None, **kw: Any):
        if isinstance(direction, (int, float)):
            direction, duration = None, float(direction)
        super().__init__(duration, **kw)
        self.direction = direction or self.default
        # Content travels towards `direction`, so the seam moves with it.
        self.angle = math.degrees(math.atan2(self.direction[1], self.direction[0]))


class _Moving(_Directed):
    def ir(self, t: float) -> dict:
        d = super().ir(t)
        d["angle"] = self.angle + 180
        return d


class CrossFade(Transition):
    """Simple dissolve."""


class Wipe(_Directed):
    """A hard edge sweeps across."""

    kind, sound, ease, default = "wipe", "swish", "expo_in_out", RIGHT


class ColorWipe(_Directed):
    """A band of colour sweeps across, with the next shot right behind it."""

    kind, sound, ease, duration, default = "color_wipe", "whoosh", "cubic_in_out", 0.7, RIGHT


class Push(_Moving):
    """The next shot shoves the old one out."""

    kind, sound, ease = "push", "whoosh", "expo_in_out"


class Whip(_Moving):
    """Camera whip with motion blur."""

    kind, sound, ease, duration = "whip", "whoosh", "expo_in_out", 0.45


class ZoomThrough(Transition):
    """Dive through the current shot into the next."""

    kind, sound, ease, duration = "zoom", "whoosh", "cubic_in_out", 0.55


class SpinThrough(Transition):
    """Twisting zoom."""

    kind, sound, ease, duration = "spin", "whoosh", "expo_in_out", 0.6


class Iris(Transition):
    """A circle opens from the centre."""

    kind, sound, ease = "iris", "swish", "expo_in_out"


class Shutter(_Directed):
    """Blinds: stripes open one after another."""

    kind, sound, ease, n, default = "shutter", "swish", "cubic_in_out", 7, RIGHT


class Blocks(Transition):
    """Random tiles flip to the next shot."""

    kind, sound, ease, n = "blocks", "glitch", "linear", 16


class Ink(Transition):
    """The next shot bleeds through like ink in paper."""

    kind, sound, ease, duration = "ink", "swish", "sine_in_out", 0.9


class FlashCut(Transition):
    """Cut hidden inside a burst of light."""

    kind, sound, ease, duration, enter = "flash", "impact", "linear", 0.4, 0.35


class GlitchCut(Transition):
    """Digital break-up into the next shot."""

    kind, sound, ease, duration = "glitch", "glitch", "linear", 0.4


class BlurCut(Transition):
    """Defocus, then refocus on the next shot."""

    kind, sound = "blur", "swish"


TRANSITIONS = [CrossFade, Wipe, ColorWipe, Push, Whip, ZoomThrough, SpinThrough, Iris, Shutter, Blocks, Ink, FlashCut, GlitchCut, BlurCut]
__all__ = [t.__name__ for t in TRANSITIONS] + ["Transition"]
