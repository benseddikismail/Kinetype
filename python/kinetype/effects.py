"""Whole-frame effects: ``self.fx(Flash())`` or as scene-long looks in ``Scene.look``."""
from __future__ import annotations

from typing import Any, Dict, Optional

from .colors import ColorLike, rgba


class Effect:
    """``duration=None`` keeps the effect on from its start to the end."""

    kind = ""

    def __init__(self, amount: float = 1.0, duration: Optional[float] = None, color: Optional[ColorLike] = None, freq: float = 0.0):
        self.amount, self.duration, self.color, self.freq = amount, duration, color, freq

    #: Where local effects start, in frame coordinates.
    pos = (0.0, 0.0)

    def at(self, x: Any, y: Optional[float] = None) -> "Effect":
        """Place the effect: ``Sparks().at(0, 200)`` or ``Sparks().at(element)``."""
        if hasattr(x, "bounds"):
            b = x.bounds
            self.pos = ((b[0] + b[2]) / 2, (b[1] + b[3]) / 2)
        else:
            self.pos = (float(x), float(y)) if y is not None else tuple(map(float, x))  # type: ignore
        return self

    def ir(self, t: float) -> Dict[str, Any]:
        return {"pos": list(self.pos), "kind": self.kind, "t": t, "d": self.duration, "amount": self.amount, "freq": self.freq,
                "color": rgba(self.color) if self.color is not None else None}


def _fx(name: str, kind: str, doc: str, amount: float = 1.0, duration: Optional[float] = None, color: Optional[str] = None) -> type:
    def __init__(self: Any, amount: float = amount, duration: Optional[float] = duration, color: Optional[ColorLike] = color, freq: float = 0.0) -> None:
        Effect.__init__(self, amount, duration, color, freq)

    return type(name, (Effect,), {"kind": kind, "__doc__": doc, "__init__": __init__, "__module__": __name__})


Shake = _fx("Shake", "shake", "Camera shake that decays over its duration.", 1.0, 0.4)
Punch = _fx("Punch", "punch", "Quick camera bump with radial blur.", 1.0, 0.3)
Flash = _fx("Flash", "flash", "Burst of light.", 0.9, 0.25, "white")
Invert = _fx("Invert", "invert", "Negative image.", 1.0, 0.1)
Chroma = _fx("Chroma", "chroma", "Red/blue fringing.", 1.0, 0.35)
Glitch = _fx("Glitch", "glitch", "Sliced, displaced picture.", 1.0, 0.35)
Vignette = _fx("Vignette", "vignette", "Darker corners.", 0.6)
Grain = _fx("Grain", "grain", "Film grain.", 0.4)
Scanlines = _fx("Scanlines", "scanlines", "CRT lines.", 0.6)
Bloom = _fx("Bloom", "bloom", "Highlights glow.", 0.8)
Letterbox = _fx("Letterbox", "letterbox", "Cinema bars; amount is the aspect ratio.", 2.39)
FadeFrom = _fx("FadeFrom", "fade_in", "The picture emerges from a colour.", 1.0, 0.6, "black")
FadeTo = _fx("FadeTo", "fade_out", "The picture disappears into a colour.", 1.0, 0.6, "black")
Shockwave = _fx("Shockwave", "shockwave", "A ring of compressed air bends the picture.", 1.0, 0.7)
Sparks = _fx("Sparks", "sparks", "Hot metal sparks fly from a point.", 1.0, 0.9)
Confetti = _fx("Confetti", "confetti", "A burst of tumbling paper.", 1.0, 2.6)

EFFECTS = [Shake, Punch, Flash, Invert, Chroma, Glitch, Vignette, Grain, Scanlines, Bloom, Letterbox, FadeFrom, FadeTo, Shockwave, Sparks, Confetti]
__all__ = [e.__name__ for e in EFFECTS]
