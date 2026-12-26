"""Colours: hex strings, names, or (r, g, b[, a]) tuples in 0..1."""
from __future__ import annotations

from typing import Tuple, Union

RGBA = Tuple[float, float, float, float]
ColorLike = Union[str, Tuple[float, ...]]

WHITE = "#ffffff"
BLACK = "#000000"
INK = "#14151a"
PAPER = "#f5f1e6"
RED = "#ff3b30"
ORANGE = "#ff8a00"
YELLOW = "#ffd60a"
GREEN = "#30d158"
MINT = "#5ef2c2"
CYAN = "#32d7ff"
BLUE = "#2f6bff"
PURPLE = "#8b5cff"
PINK = "#ff4fa3"
GRAY = "#8e8e93"

NAMES = {
    "white": WHITE, "black": BLACK, "ink": INK, "paper": PAPER, "red": RED, "orange": ORANGE,
    "yellow": YELLOW, "green": GREEN, "mint": MINT, "cyan": CYAN, "blue": BLUE, "purple": PURPLE,
    "pink": PINK, "gray": GRAY, "grey": GRAY, "transparent": "#00000000",
}


def rgba(c: ColorLike) -> RGBA:
    if isinstance(c, str):
        s = NAMES.get(c.lower(), c).lstrip("#")
        if len(s) in (3, 4):
            s = "".join(x * 2 for x in s)
        if len(s) == 6:
            s += "ff"
        try:
            if len(s) != 8:
                raise ValueError
            return tuple(int(s[i : i + 2], 16) / 255 for i in (0, 2, 4, 6))  # type: ignore
        except ValueError:
            raise ValueError(f"unknown colour {c!r}. Use '#rrggbb', (r, g, b) or one of: {', '.join(NAMES)}") from None
    v = tuple(float(x) for x in c)
    if len(v) not in (3, 4):
        raise ValueError(f"colour tuples need 3 or 4 numbers, got {c!r}")
    if max(v) > 1.0:
        raise ValueError(f"colour tuple values go from 0 to 1, got {c!r}")
    return v if len(v) == 4 else (*v, 1.0)  # type: ignore


def alpha(c: ColorLike, a: float) -> RGBA:
    """The same colour with a different opacity."""
    r, g, b, _ = rgba(c)
    return (r, g, b, a)


def luminance(c: ColorLike) -> float:
    r, g, b, _ = rgba(c)
    return 0.2126 * r + 0.7152 * g + 0.0722 * b
