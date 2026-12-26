"""Easing curves.

An easing is any function from progress (0..1) to eased progress. Pass a name
(``"expo_out"``), one of the factories below, or your own function anywhere an
``ease=`` argument is accepted. Curves are sampled once into a lookup table, so
a Python easing costs nothing at render time.
"""
from __future__ import annotations

import math
from typing import Callable, Dict, Union

Ease = Callable[[float], float]
EaseLike = Union[str, Ease]


def _family(name: str, f: Ease) -> Dict[str, Ease]:
    def out(p: float) -> float:
        return 1 - f(1 - p)

    def in_out(p: float) -> float:
        return f(2 * p) / 2 if p < 0.5 else 1 - f(2 - 2 * p) / 2

    return {f"{name}_in": f, f"{name}_out": out, f"{name}_in_out": in_out}


def _bounce_out(p: float) -> float:
    n, d = 7.5625, 2.75
    if p < 1 / d:
        return n * p * p
    if p < 2 / d:
        p -= 1.5 / d
        return n * p * p + 0.75
    if p < 2.5 / d:
        p -= 2.25 / d
        return n * p * p + 0.9375
    p -= 2.625 / d
    return n * p * p + 0.984375


def _elastic_out(p: float) -> float:
    if p in (0, 1):
        return p
    return 2 ** (-10 * p) * math.sin((p * 10 - 0.75) * 2 * math.pi / 3) + 1


EASINGS: Dict[str, Ease] = {
    "linear": lambda p: p,
    "smooth": lambda p: p * p * p * (p * (p * 6 - 15) + 10),
    "hold": lambda p: 0.0 if p < 1 else 1.0,
    **_family("sine", lambda p: 1 - math.cos(p * math.pi / 2)),
    **_family("quad", lambda p: p**2),
    **_family("cubic", lambda p: p**3),
    **_family("quart", lambda p: p**4),
    **_family("quint", lambda p: p**5),
    **_family("expo", lambda p: 0.0 if p <= 0 else (2 ** (10 * p) - 1) / 1023),
    **_family("circ", lambda p: 1 - math.sqrt(max(0.0, 1 - p * p))),
    **_family("back", lambda p: 2.70158 * p**3 - 1.70158 * p**2),
    **_family("bounce", lambda p: 1 - _bounce_out(1 - p)),
    **_family("elastic", lambda p: 1 - _elastic_out(1 - p)),
}


def spring(bounce: float = 0.35, speed: float = 1.0) -> Ease:
    """A damped spring. ``bounce`` 0 = no overshoot, 0.9 = very wobbly."""
    zeta = max(0.05, 1 - bounce)
    w = 4 * math.pi * speed
    # Settle to exactly 1 at p = 1 so nothing jumps when the animation ends.
    def raw(p: float) -> float:
        if zeta >= 1:
            return 1 - math.exp(-w * p) * (1 + w * p)
        wd = w * math.sqrt(1 - zeta * zeta)
        return 1 - math.exp(-zeta * w * p) * (math.cos(wd * p) + zeta * w / wd * math.sin(wd * p))

    end = raw(1.0)
    return lambda p: raw(p) + (1 - end) * p


def bezier(x1: float, y1: float, x2: float, y2: float) -> Ease:
    """CSS ``cubic-bezier``. Copy curves straight from the browser or After Effects."""
    def f(p: float) -> float:
        lo, hi = 0.0, 1.0
        for _ in range(30):
            t = (lo + hi) / 2
            x = 3 * (1 - t) ** 2 * t * x1 + 3 * (1 - t) * t * t * x2 + t**3
            lo, hi = (t, hi) if x < p else (lo, t)
        t = (lo + hi) / 2
        return 3 * (1 - t) ** 2 * t * y1 + 3 * (1 - t) * t * t * y2 + t**3

    return f


def steps(n: int) -> Ease:
    """Jump in ``n`` equal steps, for a stop-motion look."""
    return lambda p: min(1.0, math.floor(p * n + 1e-9) / n) if p < 1 else 1.0


def back(overshoot: float = 1.70158) -> Ease:
    """``back_out`` with adjustable overshoot."""
    return lambda p: 1 + (overshoot + 1) * (p - 1) ** 3 + overshoot * (p - 1) ** 2


def get(e: EaseLike) -> Ease:
    if callable(e):
        return e
    try:
        return EASINGS[e]
    except KeyError:
        raise ValueError(f"unknown easing {e!r}. Available: {', '.join(EASINGS)}") from None
