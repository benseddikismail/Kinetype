"""Animations: entrances, exits, emphasis, and the tools to write your own.

Every animation here is a few lines on top of :class:`Animation`: it lists which
properties move, from where to where, and which sound goes with it. Read any of
them as a template for your own.
"""
from __future__ import annotations

import json
import random
from typing import Any, Callable, Dict, List, Optional, Tuple, Union

from . import _engine
from ._core import AUTO, RIGHT, UP, Vec, frame, track
from .colors import ColorLike, rgba
from .easing import EaseLike, back, spring
from .easing import get as get_ease

SoundLike = Any  # None, AUTO, a sound name, or a Sound


class Animation:
    """Base class.

    target     Element, Part (``text.words[1]``), or Group
    run_time   total length in seconds, including the stagger
    by         "all", "line", "word" or "char": what moves independently
    stagger    gap between units as a fraction of one unit's duration
    order      "forward", "backward", "center", "edges" or "random"
    ease       easing name or function
    sound      AUTO, None, a sound name or ``Sound(...)``
    melody     play a tune, one note per unit, in the scene's key: "up", "arch",
               "walk", scale steps ``[0, 2, 4]`` or notes ``"C4 E4 G4"``
    """

    run_time: float = 0.6
    by: str = "all"
    stagger: float = 0.0
    order: str = "forward"
    ease: EaseLike = "expo_out"
    kind = "emphasis"  # "in", "out" or "emphasis"
    sound: SoundLike = None
    #: When the sound should land, as a fraction of a unit's duration.
    sound_at = 0.0
    #: Play the sound once per unit rather than once overall.
    sound_each = False

    def __init__(self, target: Any, run_time: Optional[float] = None, *, by: Optional[str] = None, stagger: Optional[float] = None,
                 order: Optional[str] = None, ease: Optional[EaseLike] = None, delay: float = 0.0, sound: SoundLike = AUTO,
                 volume: float = 1.0, seed: int = 0, melody: Any = None):
        self.target = target
        if run_time is not None:
            if run_time <= 0:
                raise ValueError("run_time must be positive")
            self.run_time = run_time
        self._explicit_time = run_time is not None
        if by is not None:
            if by not in ("all", "line", "word", "char"):
                raise ValueError(f"by must be all, line, word or char, not {by!r}")
            self.by = by
            if stagger is None and by != "all" and self.stagger == 0:
                self.stagger = 0.35
        if stagger is not None:
            self.stagger = stagger
        if order is not None:
            self.order = order
        if ease is not None:
            self.ease = ease
        self._auto = sound is AUTO
        if sound is not AUTO:
            self.sound = sound
        self.melody = melody
        self.delay, self.volume, self.seed = delay, volume, seed

    # -- to override --------------------------------------------------------
    def build(self) -> None:
        """Emit tracks with ``self.move(...)``. Override in subclasses."""

    # -- helpers for build() ------------------------------------------------
    def move(self, prop: str, *keys: Any, ease: Optional[EaseLike] = None, start: float = 0.0, end: float = 1.0, **kw: Any) -> None:
        """Animate one property of every unit.

        ``keys`` are values spread evenly, or (position, value[, ease]) tuples.
        ``start``/``end`` limit the move to part of the unit's duration.
        A value may be a function of the unit index, for per-unit variation.
        """
        ks = [k if isinstance(k, tuple) else (i / max(len(keys) - 1, 1), k) for i, k in enumerate(keys)]
        e = ease if ease is not None else self.ease
        d = self.unit_time
        t, d = self.t + d * start, d * (end - start)
        if any(callable(k[1]) for k in ks):
            for i in range(self.n):
                if self.delays is not None and self.delays[i] is None:
                    continue
                one = [None] * self.n
                one[i] = self.delays[i] if self.delays else 0.0  # type: ignore
                kk = [(k[0], k[1](i) if callable(k[1]) else k[1], k[2] if len(k) > 2 else e) for k in ks]
                self._emit(track(prop, kk, t, d, self.unit, one, **kw))
            return
        kk = [(k[0], k[1], k[2] if len(k) > 2 else e) for k in ks]
        self._emit(track(prop, kk, t, d, self.unit, self.delays, **kw))

    def _emit(self, tr: Dict[str, Any]) -> None:
        if tr["p"] in ("weight", "scramble") and self.kind != "in":
            tr.setdefault("pre", False)
        self.el.tracks.append(tr)
        if self.kind == "out":
            self.el._exits.append(tr)

    def rand(self, i: int, salt: int, a: float = -1.0, b: float = 1.0) -> float:
        return random.Random(f"{self.seed}/{i}/{salt}").uniform(a, b)

    def unit_box(self, i: int) -> Tuple[float, float, float, float]:
        if self.unit == "all":
            return self.el.box()
        return self.el.layout[self.unit + "s"][i]

    # -- scheduling ---------------------------------------------------------
    def _resolve(self) -> None:
        from .elements import Part, Text

        t = self.target
        only = None
        self.part = t if isinstance(t, Part) else None
        if self.part:
            self.el = t.text
            self.unit = t.unit
            only = set(t.idx)
            # Splitting a selection further, e.g. the letters of one word.
            if self.by in ("char", "word") and self.by != t.unit and not (self.by == "word" and t.unit == "char"):
                up = self.el.layout[f"{self.by}_{t.unit}"]
                only = {i for i, u in enumerate(up) if u in only}
                self.unit = self.by
        else:
            self.el = t
            self.unit = self.by if isinstance(t, Text) else "all"
        self.n = self.el.count(self.unit) if isinstance(self.el, Text) else 1
        idx = [i for i in range(self.n) if only is None or i in only]
        self.active = self._ordered(idx)
        m = max(len(idx), 1)
        self.unit_time = self.run_time / (1 + self.stagger * (m - 1))
        self.delays: Optional[List[Optional[float]]] = None
        if self.unit != "all":
            self.delays = [None] * self.n
            for i, rank in self.active.items():
                self.delays[i] = rank * self.stagger * self.unit_time

    def _ordered(self, idx: List[int]) -> Dict[int, float]:
        m = len(idx)
        if self.order == "forward":
            return {i: k for k, i in enumerate(idx)}
        if self.order == "backward":
            return {i: m - 1 - k for k, i in enumerate(idx)}
        if self.order == "random":
            p = list(range(m))
            random.Random(self.seed + 7).shuffle(p)
            return dict(zip(idx, p))
        mid = (m - 1) / 2
        if self.order == "center":
            return {i: abs(k - mid) * 2 * (m - 1) / max(m - 1, 1) for k, i in enumerate(idx)}
        if self.order == "edges":
            return {i: (mid - abs(k - mid)) * 2 for k, i in enumerate(idx)}
        raise ValueError(f"order must be forward, backward, center, edges or random, not {self.order!r}")

    def begin(self, scene: Any, t: float) -> float:
        """Schedule on ``scene`` at time ``t``; returns the time it occupies."""
        from .elements import Group

        if isinstance(self.target, Group):
            import copy

            longest = 0.0
            for k, item in enumerate(self.target):
                a = copy.copy(self)
                a.target = item
                a.delay = self.delay + k * self.stagger * self.run_time * (self.by == "all")
                longest = max(longest, a.begin(scene, t))
            return longest
        self.scene, self.t = scene, t + self.delay
        self._resolve()
        # An entrance hides its target until it starts, but must not rewrite the
        # past of something that was already on screen.
        again = self.kind == "in" and self.part is None and self.el.start is not None and self.el.start < self.t
        scene._show(self.el, self.t, entrance=self.kind == "in")
        before = len(self.el.tracks)
        self.build()
        if again:
            for tr in self.el.tracks[before:]:
                tr["since"] = self.t
        self.play_sound()
        if self.kind == "out" and self.part is None:
            scene._hide(self.el, self.t + self.run_time)
        return self.delay + self.run_time

    # -- sound --------------------------------------------------------------
    def pan_of(self, i: int) -> float:
        b = self.unit_box(i) if self.n > i else self.el.box()
        x = self.el.x + (b[0] + b[2]) / 2 * self.el.scale_
        return max(-0.6, min(0.6, x / (frame.w / 2) * 0.6))

    def cue(self, sound: SoundLike, at: float = 0.0, **kw: Any) -> None:
        """Play a sound ``at`` seconds after the animation starts."""
        self.scene._cue(sound, self.t + at, volume=self.volume, auto=self._auto and sound == self.sound, **kw)

    def notes(self, n: int) -> Optional[List[float]]:
        """The tune as MIDI notes, and an instrument to play it on."""
        if self.melody is None:
            return None
        from .music import Key, melody_notes
        from .sound import TUNED, Sound

        s = self.scene._resolve_sound(self.sound, self._auto) if self.sound else None
        if s is None or s.name not in TUNED:
            s, self._auto = Sound(self.scene.instrument, volume=s.volume if s else 1.0), False
            self.sound = s
        return melody_notes(self.melody, n, self.scene._key() or Key("C major"), TUNED[s.name] // 12 - 2)

    def play_sound(self) -> None:
        tune = self.notes(len(self.active)) if self.melody is not None else None
        if not self.sound:
            return
        if tune:
            hits = sorted(self.active, key=lambda i: self.active[i])
            for k, i in enumerate(hits):
                at = (self.delays[i] if self.delays else 0.0) + self.sound_at * self.unit_time  # type: ignore
                self.cue(self.sound, at, pan=self.pan_of(i), note=tune[k], seed=k)
            return
        if not self.sound_each or self.unit == "all":
            self.cue(self.sound, self.sound_at * self.unit_time, pan=self.pan_of(0) if self.unit == "all" else 0.0)
            return
        # Many units in a burst would turn to noise: thin them out and duck.
        last = -1.0
        hits = sorted(self.active, key=lambda i: self.active[i])
        step = self.stagger * self.unit_time
        for k, i in enumerate(hits):
            at = (self.delays[i] if self.delays else 0.0) + self.sound_at * self.unit_time  # type: ignore
            if at - last < 0.035:
                continue
            last = at
            g = 1.0 if step > 0.12 else 0.75
            self.cue(self.sound, at, pan=self.pan_of(i), gain=g, pitch=1.0 + 0.015 * ((k * 5) % 7 - 3), seed=k)


def _direction(d: Any, run_time: Optional[float], default: Vec) -> Tuple[Vec, Optional[float]]:
    """Let ``FadeIn(text, 0.5)`` mean a run time, as it does for other animations."""
    return (default, d) if isinstance(d, (int, float)) else (d, run_time)


# ---------------------------------------------------------------------------
# Entrances
# ---------------------------------------------------------------------------
class SlamIn(Animation):
    """The stomp: arrives huge, lands hard in a few frames, then barely creeps on.

    ``impact`` adds camera shake; ``drift`` is the slow zoom after landing.
    """

    kind, run_time, sound, sound_at, sound_each = "in", 0.3, "hit", 0.18, True

    def __init__(self, target: Any, run_time: Optional[float] = None, *, scale: float = 4.5, impact: float = 0.0, drift: float = 0.035, **kw: Any):
        self.scale, self.impact, self.drift = scale, impact, drift
        super().__init__(target, run_time, **kw)

    def build(self) -> None:
        self.move("scale", self.scale, 1)
        self.move("opacity", 0, 1, ease="linear", end=0.22)
        if self.drift and self.unit == "all":
            self.el.tracks.append(track("scale", [(0, 1), (1, 1 + self.drift)], self.t + self.run_time * 0.5, 1.6))
        if self.impact:
            from .effects import Shake

            for i in self.active:
                self.scene._fx(Shake(self.impact, 0.35), self.t + (self.delays[i] if self.delays else 0) + self.unit_time * self.sound_at)  # type: ignore


class PopIn(Animation):
    """Springs up from nothing with a little overshoot."""

    kind, run_time, sound, sound_at, sound_each = "in", 0.5, "pop", 0.05, True
    ease = staticmethod(spring(0.42))

    def build(self) -> None:
        self.move("scale", 0, 1)
        self.move("opacity", 0, 1, ease="linear", end=0.12)


class FadeIn(Animation):
    """Fade, optionally travelling: ``FadeIn(t, UP)`` moves upwards into place."""

    default_direction = (0, 0)
    kind, run_time, ease = "in", 0.6, "cubic_out"

    def __init__(self, target: Any, direction: Vec = (0, 0), run_time: Optional[float] = None, *, distance: float = 60, **kw: Any):
        direction, run_time = _direction(direction, run_time, self.default_direction)
        self.direction, self.distance = direction, distance
        super().__init__(target, run_time, **kw)

    def build(self) -> None:
        self.move("opacity", 0, 1, ease="sine_out")
        for p, d in zip("xy", self.direction):
            if d:
                self.move(p, -d * self.distance, 0)


class SlideIn(Animation):
    """Shoots in from outside the frame. ``direction`` is where it travels to."""

    default_direction = RIGHT
    kind, run_time, sound, sound_each = "in", 0.55, "swish", False
    ease = staticmethod(back(0.45))

    def __init__(self, target: Any, direction: Vec = RIGHT, run_time: Optional[float] = None, *, distance: Optional[float] = None, **kw: Any):
        direction, run_time = _direction(direction, run_time, self.default_direction)
        self.direction, self.distance = direction, distance
        super().__init__(target, run_time, **kw)

    def build(self) -> None:
        for p, d, size in zip("xy", self.direction, (frame.w, frame.h)):
            if d:
                self.move(p, -d * (self.distance or size), 0)
        self.move("opacity", 0, 1, ease="linear", end=0.1)


class DropIn(Animation):
    """Falls from above and bounces, squashing on contact."""

    kind, run_time, by, stagger, sound, sound_at, sound_each = "in", 0.9, "char", 0.12, "thud", 0.36, True
    ease = "bounce_out"

    def build(self) -> None:
        self.move("y", -frame.h * 0.75, 0)
        hit = 1 / 2.75
        flat = {"anchor": (0.5, 1.0)}
        self.move("scale_y", (0, 1.12), (hit, 1.0), (hit + 0.05, 0.78, "quad_out"), (hit + 0.2, 1.0, "quad_out"), (1, 1), ease="linear", **flat)
        self.move("scale_x", (0, 0.94), (hit, 1.0), (hit + 0.05, 1.14, "quad_out"), (hit + 0.2, 1.0, "quad_out"), (1, 1), ease="linear", **flat)
        self.move("opacity", 0, 1, ease="linear", end=0.05)


class RiseIn(Animation):
    """Slides up from behind an invisible edge. The clean, editorial look."""

    kind, run_time, by, stagger, sound = "in", 0.8, "word", 0.18, "swish"

    def __init__(self, target: Any, run_time: Optional[float] = None, *, direction: Vec = UP, **kw: Any):
        self.direction = direction
        super().__init__(target, run_time, **kw)

    def build(self) -> None:
        h = self.el.layout["asc"] + self.el.layout["desc"] if hasattr(self.el, "layout") else self.el.height
        if self.unit == "all":
            self.unit, self.delays, self.n = "line", [0.0] * self.el.count("line"), self.el.count("line")
        self.move("y", -self.direction[1] * h * 1.05, 0)
        self.move("rot", 5 * -self.direction[1], 0)
        self.el.clips.append([self.t - 1, self.t + self.run_time + 0.02])


class TypeOn(Animation):
    """Typewriter. Keys sound with each letter; rhythm is slightly human."""

    kind, by, sound, sound_each = "in", "char", "key", True

    def __init__(self, target: Any, run_time: Optional[float] = None, *, cps: float = 16, human: float = 0.5, cursor: bool = True, **kw: Any):
        self.cps, self.human, self.cursor = cps, human, cursor
        super().__init__(target, run_time, **kw)

    def _resolve(self) -> None:
        self.stagger = 1.0
        super()._resolve()
        ids = sorted(self.active, key=lambda i: self.active[i])
        words = self.el.layout["char_word"]
        t, at, prev = 0.0, [], None
        for i in ids:
            t += (1 + self.human * self.rand(i, 1, -0.6, 0.6)) + (0.7 * self.human + 0.3 if prev is not None and words[i] != prev else 0)
            at.append(t)
            prev = words[i]
        total = self.run_time if self._explicit_time else max(t, 1) / self.cps
        k = total / max(t, 1e-6)
        self.run_time, self.unit_time = total, 0.0
        first = at[0] if at else 0
        for i, a in zip(ids, at):
            self.delays[i] = (a - first) * k  # type: ignore

    def play_sound(self) -> None:
        if not self.sound or self.melody is not None:
            return super().play_sound()
        # Every key has its own voice, as on a real keyboard, and the space bar
        # is struck between words.
        text, words, prev, last = self.el.layout["char_text"], self.el.layout["char_word"], None, -1.0
        for i in sorted(self.active, key=lambda i: self.active[i]):
            at = self.delays[i]  # type: ignore
            if prev is not None and words[i] != words[prev] and self.sound == "key" and self._auto:
                gap = at - last
                self.cue("spacebar", last + gap * 0.52, pan=0.0, gain=0.9)
            r = random.Random(text[i].lower())
            if at - last >= 0.03:
                self.cue(self.sound, at, pan=r.uniform(-0.3, 0.3), pitch=r.uniform(0.93, 1.08), gain=r.uniform(0.85, 1.0), seed=ord(text[i][0]))
            prev, last = i, at

    def build(self) -> None:
        self.move("opacity", 0, 1, ease="hold")
        if self.cursor:
            self._cursor()

    def _cursor(self) -> None:
        from .elements import Rect

        ids = sorted(self.active, key=lambda i: self.active[i])
        lay, el = self.el.layout, self.el
        size = el.spec["size"]
        bar = Rect(size * 0.07, size * 0.92, "white")
        bar.style["fill"] = {"type": "solid", "color": el.style["fill"].get("color") or rgba("white")}
        k = el.scale_
        c = lay["chars"]
        pts = [(self.t, c[ids[0]][0], (c[ids[0]][1] + c[ids[0]][3]) / 2)] if ids else []
        pts += [(self.t + self.delays[i], c[i][2] + size * 0.06, (c[i][1] + c[i][3]) / 2) for i in ids]  # type: ignore
        if not pts:
            return
        bar.x, bar.y, bar.scale_ = el.x + pts[0][1] * k, el.y + pts[0][2] * k, k
        self.scene._show(bar, self.t)
        bx, by = bar.x, bar.y
        for t, x, y in pts[1:]:
            nx, ny = el.x + x * k, el.y + y * k
            bar.tracks.append(track("x", [(0, 0), (1, nx - bx)], t, 0, snap=True))
            if ny != by:
                bar.tracks.append(track("y", [(0, 0), (1, ny - by)], t, 0, snap=True))
            bx, by = nx, ny
        end = self.t + self.run_time
        # Solid while typing, then three blinks.
        for j in range(3):
            bar.tracks.append(track("opacity", [(0, 0), (1, 0)], end + 0.35 + j * 0.7, 0.35, pre=False, post=False, snap=True))
        self.scene._hide(bar, end + 2.1)
        el._cursor = bar


class Write(Animation):
    """Handwriting, stroke by stroke, with a matching pen sound.

    Works with any font. ``tool`` is the sound: "pencil", "pen", "marker" or
    "chalk". ``speed`` scales the natural pace when ``run_time`` is not given.
    """

    kind, by, ease = "in", "char", "linear"

    def __init__(self, target: Any, run_time: Optional[float] = None, *, tool: str = "pencil", speed: float = 1.0, **kw: Any):
        self.speed = speed
        super().__init__(target, run_time, **kw)
        if "sound" not in kw:
            self.sound = tool

    def _resolve(self) -> None:
        self.by = "char"
        super()._resolve()
        info = json.loads(_engine.pen_info(json.dumps(self.el.spec)))
        words = self.el.layout["char_word"]
        lines = self.el.layout["char_line"]
        t, prev = 0.0, None
        self.durs = [0.05] * self.n
        self.profiles: List[Tuple[float, float, List[float]]] = []
        for i in sorted(self.active, key=lambda i: self.active[i]):
            if prev is not None:
                t += 0.03 if words[i] == words[prev] else (0.14 if lines[i] == lines[prev] else 0.3)
            d = max(info[i][0], 0.03) * (1 + 0.08 * self.rand(i, 2))
            self.delays[i], self.durs[i] = t, d  # type: ignore
            self.profiles.append((t, d, info[i][1]))
            t += d
            prev = i
        total = self.run_time if self._explicit_time else max(t, 0.05) / self.speed / 1.9
        k = total / max(t, 1e-6)
        self.durs = [d * k for d in self.durs]
        self.delays = [None if d is None else d * k for d in self.delays]  # type: ignore
        self.profiles = [(a * k, d * k, p) for a, d, p in self.profiles]
        self.run_time = total

    def build(self) -> None:
        a, b = (0, 1) if self.kind == "in" else (1, 0)
        self.el.tracks.append(track("write", [(0, a), (1, b)], self.t, 0, "char", self.delays, durs=self.durs))
        if self.kind == "out":
            self.el._exits.append(self.el.tracks[-1])

    def play_sound(self) -> None:
        if not self.sound:
            return
        prof: List[Tuple[float, float]] = []
        for t, d, p in self.profiles:
            m = len(p)
            prof.append((max(t - 0.002, 0), 0.0))
            prof += [(t + d * (j + 0.5) / m, v) for j, v in enumerate(p)]
            prof.append((t + d, 0.0))
        self.cue(self.sound, 0.0, profile=prof)


class BlurIn(Animation):
    """Focus pull: soft and large to sharp."""

    kind, run_time, by, stagger, ease = "in", 0.9, "char", 0.12, "cubic_out"

    def __init__(self, target: Any, run_time: Optional[float] = None, *, blur: float = 26, scale: float = 1.25, **kw: Any):
        self.blur, self.scale = blur, scale
        super().__init__(target, run_time, **kw)

    def build(self) -> None:
        self.move("blur", self.blur, 0)
        self.move("opacity", 0, 1, ease="sine_out", end=0.8)
        self.move("scale", self.scale, 1)


class ZoomIn(Animation):
    """Flies up from the distance, slowing as it arrives."""

    kind, run_time, sound = "in", 0.7, "whoosh"

    def build(self) -> None:
        self.move("scale", 0.05, 1)
        self.move("opacity", 0, 1, ease="linear", end=0.25)
        self.move("blur", 10, 0)


class SpinIn(Animation):
    """Whirls into place."""

    kind, run_time, by, stagger, sound = "in", 0.8, "char", 0.1, "swish"
    ease = staticmethod(back(1.2))

    def __init__(self, target: Any, run_time: Optional[float] = None, *, turns: float = 0.5, **kw: Any):
        self.turns = turns
        super().__init__(target, run_time, **kw)

    def build(self) -> None:
        self.move("rot", -360 * self.turns, 0)
        self.move("scale", 0, 1)
        self.move("opacity", 0, 1, ease="linear", end=0.2)


class FlipIn(Animation):
    """Letters tip up in 3-D like split-flap cards."""

    kind, run_time, by, stagger, sound, sound_each = "in", 0.8, "char", 0.12, "tick", True
    ease = staticmethod(back(1.4))

    def __init__(self, target: Any, run_time: Optional[float] = None, *, axis: str = "x", **kw: Any):
        self.axis = axis
        super().__init__(target, run_time, **kw)

    def build(self) -> None:
        self.move("rot_" + self.axis, -95 if self.axis == "x" else 95, 0, anchor=(0.5, 1.0) if self.axis == "x" else (0.0, 0.5))
        self.move("opacity", 0, 1, ease="linear", end=0.2)


class ExpandIn(Animation):
    """Letters breathe apart from tight to normal spacing."""

    kind, run_time, ease = "in", 1.1, "expo_out"

    def __init__(self, target: Any, run_time: Optional[float] = None, *, spacing: float = -60, **kw: Any):
        self.spacing = spacing
        super().__init__(target, run_time, **kw)

    def build(self) -> None:
        self.move("tracking", self.spacing, 0)
        self.move("opacity", 0, 1, ease="sine_out", end=0.5)
        self.move("blur", 8, 0, end=0.6)


class StretchIn(Animation):
    """Snaps out of a tall, thin stretch."""

    kind, run_time, by, stagger, sound, sound_each = "in", 0.6, "char", 0.12, "pop", True
    ease = staticmethod(spring(0.45))

    def build(self) -> None:
        self.move("scale_y", 3.2, 1, anchor=(0.5, 1.0))
        self.move("scale_x", 0.1, 1)
        self.move("opacity", 0, 1, ease="linear", end=0.1)


class Decode(Animation):
    """Random characters lock into the real ones."""

    kind, run_time, by, stagger, ease, sound = "in", 1.0, "char", 0.35, "linear", "glitch"

    def build(self) -> None:
        self.move("scramble", 0, 1, ease="hold")
        self.move("opacity", 0, 1, ease="hold", start=-0.0, end=0.05)

    def play_sound(self) -> None:
        if self.sound == "glitch":
            self.cue("glitch", 0.0, dur=self.run_time * 0.75, gain=0.5)
            self.cue("tick", self.run_time, gain=1.0)
        else:
            super().play_sound()


class GlitchIn(Animation):
    """Digital break-up that resolves into the text."""

    kind, run_time, sound, ease = "in", 0.45, "glitch", "linear"

    def build(self) -> None:
        r = lambda s, a: self.rand(s, 3, -a, a)
        n = 8
        self.move("x", *[(i / n, r(i, 90) * (1 - i / n), "hold") for i in range(n)], (1, 0))
        self.move("opacity", *[(i / n, 1 if i % 3 != 2 else 0.15, "hold") for i in range(n)], (1, 1))
        self.move("skew", *[(i / n, r(i + 20, 28) * (1 - i / n), "hold") for i in range(n)], (1, 0))
        self.move("chroma", 26, 0, ease="quad_out")


class AssembleIn(Animation):
    """Letters fly together from random places."""

    kind, run_time, by, stagger, ease, sound = "in", 1.1, "char", 0.05, "expo_out", "whoosh"

    def __init__(self, target: Any, run_time: Optional[float] = None, *, spread: float = 900, **kw: Any):
        self.spread = spread
        super().__init__(target, run_time, **kw)

    def build(self) -> None:
        self.move("x", lambda i: self.rand(i, 1) * self.spread, 0)
        self.move("y", lambda i: self.rand(i, 2) * self.spread * 0.7, 0)
        self.move("rot", lambda i: self.rand(i, 3) * 220, 0)
        self.move("scale", lambda i: self.rand(i, 4, 0.2, 2.4), 1)
        self.move("opacity", 0, 1, ease="linear", end=0.25)


class WaveIn(Animation):
    """A ripple of letters rolling in."""

    kind, run_time, by, stagger, sound = "in", 1.0, "char", 0.14, "swish"

    def build(self) -> None:
        self.move("y", (0, 130, "sine_in_out"), (0.45, -46, "sine_in_out"), (0.75, 12, "sine_in_out"), (1, 0))
        self.move("rot", (0, 18, "sine_in_out"), (0.45, -7, "sine_in_out"), (1, 0))
        self.move("opacity", 0, 1, ease="linear", end=0.25)


class WeightIn(Animation):
    """Variable-font bloom: hairline to full weight. Needs a variable font."""

    kind, run_time, by, stagger, ease = "in", 1.0, "char", 0.15, "expo_out"

    def __init__(self, target: Any, run_time: Optional[float] = None, *, start: float = 100, **kw: Any):
        self.start_weight = start
        super().__init__(target, run_time, **kw)

    def build(self) -> None:
        self.move("weight", self.start_weight, self.el.weight)
        self.move("opacity", 0, 1, ease="linear", end=0.25)


class DrawOutline(Animation):
    """Traces the outline, then floods it with the fill."""

    kind, run_time, by, stagger, ease, sound = "in", 1.6, "char", 0.12, "cubic_in_out", None

    def __init__(self, target: Any, run_time: Optional[float] = None, *, width: float = 4, fill: bool = True, **kw: Any):
        self.width, self.fill = width, fill
        super().__init__(target, run_time, **kw)

    def build(self) -> None:
        st = self.el.style
        if "stroke" not in st:
            c = st["fill"].get("color") or (st["fill"].get("stops") or [[0, rgba("white")]])[0][1]
            st["stroke"] = {"width": self.width, "color": c}
        self.move("trim", 0, 1, end=0.7)
        if self.fill:
            self.move("fill", 0, 1, ease="sine_out", start=0.6)
        else:
            st["fill"] = {"type": "none"}


class Draw(Animation):
    """Draws a stroked shape (Underline, Scribble, Line...) with a pen swipe."""

    kind, run_time, ease, sound = "in", 0.4, "cubic_in_out", "scratch"

    def build(self) -> None:
        if self.el.style["fill"]["type"] == "none":
            self.move("trim", 0, 1)
        else:  # filled shapes such as Highlight sweep open instead
            self.move("scale_x", 0, 1, anchor=(0.0, 0.5), ease="expo_out")

    def play_sound(self) -> None:
        if self.sound:
            self.cue(self.sound, 0, dur=self.run_time)


# ---------------------------------------------------------------------------
# Exits
# ---------------------------------------------------------------------------
class SlamOut(Animation):
    """Blows up past the camera."""

    kind, run_time, ease, sound = "out", 0.25, "expo_in", "swish"

    def build(self) -> None:
        self.move("scale", 1, 7)
        self.move("opacity", 1, 0, ease="quad_in", start=0.4)


class PopOut(Animation):
    """Winds up slightly, then vanishes."""

    kind, run_time, ease, sound, sound_at = "out", 0.3, "back_in", "bubble", 0.5

    def build(self) -> None:
        self.move("scale", 1, 0)


class FadeOut(Animation):
    default_direction = (0, 0)
    kind, run_time, ease = "out", 0.4, "cubic_in"

    def __init__(self, target: Any, direction: Vec = (0, 0), run_time: Optional[float] = None, *, distance: float = 60, **kw: Any):
        direction, run_time = _direction(direction, run_time, self.default_direction)
        self.direction, self.distance = direction, distance
        super().__init__(target, run_time, **kw)

    def build(self) -> None:
        self.move("opacity", 1, 0, ease="sine_in")
        for p, d in zip("xy", self.direction):
            if d:
                self.move(p, 0, d * self.distance)


class SlideOut(Animation):
    default_direction = RIGHT
    kind, run_time, ease, sound = "out", 0.4, "expo_in", "swish"

    def __init__(self, target: Any, direction: Vec = RIGHT, run_time: Optional[float] = None, *, distance: Optional[float] = None, **kw: Any):
        direction, run_time = _direction(direction, run_time, self.default_direction)
        self.direction, self.distance = direction, distance
        super().__init__(target, run_time, **kw)

    def build(self) -> None:
        for p, d, size in zip("xy", self.direction, (frame.w, frame.h)):
            if d:
                self.move(p, 0, d * (self.distance or size))


class SinkOut(Animation):
    """The reverse of RiseIn: slips behind an invisible edge."""

    kind, run_time, by, stagger, ease = "out", 0.5, "word", 0.12, "expo_in"

    def __init__(self, target: Any, run_time: Optional[float] = None, *, direction: Vec = UP, **kw: Any):
        self.direction = direction
        super().__init__(target, run_time, **kw)

    def build(self) -> None:
        h = self.el.layout["asc"] + self.el.layout["desc"]
        self.move("y", 0, self.direction[1] * h * 1.05)
        self.el.clips.append([self.t, self.t + self.run_time + 0.02])


class BlurOut(Animation):
    kind, run_time, by, stagger, ease = "out", 0.6, "char", 0.08, "cubic_in"

    def build(self) -> None:
        self.move("blur", 0, 26)
        self.move("opacity", 1, 0, ease="sine_in", start=0.2)
        self.move("scale", 1, 1.2)


class FlipOut(Animation):
    kind, run_time, by, stagger, ease = "out", 0.5, "char", 0.1, "cubic_in"

    def build(self) -> None:
        self.move("rot_x", 0, 95, anchor=(0.5, 0.0))
        self.move("opacity", 1, 0, ease="linear", start=0.8)


class ExplodeOut(Animation):
    """Shatters outwards, letter by letter."""

    kind, run_time, by, ease, sound = "out", 0.8, "char", "expo_out", "impact"

    def __init__(self, target: Any, run_time: Optional[float] = None, *, force: float = 1100, **kw: Any):
        self.force = force
        super().__init__(target, run_time, **kw)

    def build(self) -> None:
        b = self.el.box()
        half = max((b[2] - b[0]) / 2, 1)

        def vx(i: int) -> float:
            u = self.unit_box(i)
            return ((u[0] + u[2]) / 2 / half * 0.9 + self.rand(i, 1) * 0.35) * self.force

        self.move("x", 0, vx)
        self.move("y", 0, lambda i: self.rand(i, 2) * self.force * 0.75)
        self.move("rot", 0, lambda i: self.rand(i, 3) * 260)
        self.move("scale", 1, lambda i: self.rand(i, 4, 0.4, 2.6))
        self.move("opacity", 1, 0, ease="quad_in", start=0.2, end=0.9)


class CollapseOut(Animation):
    """Letters squeeze together into a line, then it is gone."""

    kind, run_time, ease, sound = "out", 0.4, "expo_in", "swish"

    def build(self) -> None:
        self.move("scale_y", 1, 0.02)
        self.move("scale_x", 1, 1.25)
        self.move("opacity", 1, 0, ease="linear", start=0.85)


class ZoomOut(Animation):
    """Falls away into the distance."""

    kind, run_time, ease, sound = "out", 0.45, "expo_in", "swish"

    def build(self) -> None:
        self.move("scale", 1, 0.03)
        self.move("opacity", 1, 0, ease="quad_in", start=0.6)


class GlitchOut(Animation):
    kind, run_time, ease, sound = "out", 0.35, "linear", "glitch"

    def build(self) -> None:
        n = 7
        r = lambda s, a: self.rand(s, 5, -a, a)
        self.move("x", *[(i / n, r(i, 110) * i / n, "hold") for i in range(n)], (1, 0))
        self.move("opacity", *[(i / n, 1 if i % 3 != 1 else 0.2, "hold") for i in range(n)], (1, 0))
        self.move("chroma", 0, 26, ease="quad_in")


class TypeOff(Animation):
    """Backspace."""

    kind, run_time, by, stagger, order, sound, sound_each = "out", 0.5, "char", 1.0, "backward", "key", True

    def build(self) -> None:
        self.move("opacity", 1, 0, ease="hold")


class Unwrite(Write):
    """Handwriting in reverse."""

    kind, order = "out", "backward"

    def play_sound(self) -> None:
        self.profiles = [(t, d, p[::-1]) for t, d, p in self.profiles]
        super().play_sound()


# ---------------------------------------------------------------------------
# Emphasis
# ---------------------------------------------------------------------------
class Pulse(Animation):
    """One quick beat outwards and back."""

    run_time, sound = 0.4, None

    def __init__(self, target: Any, run_time: Optional[float] = None, *, scale: float = 1.18, **kw: Any):
        self.scale = scale
        super().__init__(target, run_time, **kw)

    def build(self) -> None:
        self.move("scale", (0, 1, "expo_out"), (0.22, self.scale, "cubic_in_out"), (1, 1))


class Jolt(Animation):
    """A sharp rattle that dies down."""

    run_time, sound = 0.45, "thud"

    def __init__(self, target: Any, run_time: Optional[float] = None, *, strength: float = 1.0, **kw: Any):
        self.strength = strength
        super().__init__(target, run_time, **kw)

    def build(self) -> None:
        for p, a, ph in (("x", 26, 0.0), ("y", 14, 0.31), ("rot", 2.5, 0.6)):
            self.move(p, (0, a * self.strength, "quad_out"), (1, 0), osc={"freq": 13, "phase": ph, "noise": p != "x"}, pre=False)


class Wave(Animation):
    """A bump travels through the letters."""

    run_time, by, stagger = 1.0, "char", 0.12

    def __init__(self, target: Any, run_time: Optional[float] = None, *, height: float = 60, **kw: Any):
        self.height = height
        super().__init__(target, run_time, **kw)

    def build(self) -> None:
        self.move("y", (0, 0, "sine_in_out"), (0.4, -self.height, "sine_in_out"), (1, 0))


class Jump(Animation):
    """Hop with squash and stretch."""

    run_time, by, stagger, sound, sound_each, sound_at = 0.7, "char", 0.12, "bubble", True, 0.12

    def __init__(self, target: Any, run_time: Optional[float] = None, *, height: float = 120, **kw: Any):
        self.height = height
        super().__init__(target, run_time, **kw)

    def build(self) -> None:
        f = {"anchor": (0.5, 1.0)}
        self.move("y", (0, 0), (0.15, 0, "quad_out"), (0.45, -self.height, "quad_in"), (0.75, 0), (1, 0), ease="linear")
        self.move("scale_y", (0, 1, "sine_out"), (0.15, 0.72, "sine_out"), (0.3, 1.14, "sine_in_out"), (0.72, 1.05, "sine_out"), (0.82, 0.84, "sine_out"), (1, 1), **f)
        self.move("scale_x", (0, 1, "sine_out"), (0.15, 1.16, "sine_out"), (0.3, 0.92, "sine_in_out"), (0.72, 0.98, "sine_out"), (0.82, 1.1, "sine_out"), (1, 1), **f)


class Recolor(Animation):
    """Sweep to a new colour, unit by unit."""

    run_time, by, stagger, ease = 0.5, "char", 0.15, "sine_out"

    def __init__(self, target: Any, color: ColorLike, run_time: Optional[float] = None, **kw: Any):
        self.color = color
        super().__init__(target, run_time, **kw)

    def build(self) -> None:
        self.move("color", 0, 1, to=rgba(self.color))


class WeightWave(Animation):
    """Boldness ripples through a variable font."""

    run_time, by, stagger = 1.4, "char", 0.12

    def __init__(self, target: Any, run_time: Optional[float] = None, *, low: float = 100, high: Optional[float] = None, **kw: Any):
        self.low, self.high = low, high
        super().__init__(target, run_time, **kw)

    def build(self) -> None:
        w = self.high or self.el.weight
        self.move("weight", (0, w, "sine_in_out"), (0.5, self.low, "sine_in_out"), (1, w), post=False)


class Flicker(Animation):
    """A tube light struggling to stay on."""

    run_time, sound = 0.6, None

    def build(self) -> None:
        n = 11
        self.move("opacity", *[(i / n, 0.12 if self.rand(i, 9) > 0.1 else 1, "hold") for i in range(1, n)], (1, 1), pre=False)


class Spin(Animation):
    run_time, ease = 0.8, "back_in_out"

    def __init__(self, target: Any, run_time: Optional[float] = None, *, turns: float = 1, axis: str = "z", **kw: Any):
        self.turns, self.axis = turns, axis
        super().__init__(target, run_time, **kw)

    def build(self) -> None:
        self.move({"z": "rot", "x": "rot_x", "y": "rot_y"}[self.axis], 0, 360 * self.turns, post=False)


class CountTo(Animation):
    """Roll a :class:`Counter` to a new value."""

    run_time, ease, sound = 1.5, "expo_out", "tick"

    def __init__(self, target: Any, value: float, run_time: Optional[float] = None, **kw: Any):
        self.value = value
        super().__init__(target, run_time, **kw)

    def build(self) -> None:
        c, e = self.el, get_ease(self.ease)
        if not hasattr(c, "frames"):
            raise TypeError("CountTo needs a Counter")
        a, last, fps = c.value, c.frames[-1][1], self.scene.fps
        n = max(int(self.run_time * fps), 1)
        self.changes: List[float] = []
        for i in range(1, n + 1):
            s = c.format(a + (self.value - a) * e(i / n))
            if s != last:
                c.frames.append((self.t + i / fps, s))
                self.changes.append(i / fps)
                last = s
        c.value = self.value

    def play_sound(self) -> None:
        if not self.sound:
            return
        at = -1.0
        for t in self.changes:
            if t - at >= 0.045:
                at = t
                self.cue(self.sound, t, pitch=0.9 + 0.5 * t / self.run_time, gain=0.7)


# ---------------------------------------------------------------------------
# Continuous motion: starts now and keeps going without holding up the scene
# ---------------------------------------------------------------------------
class Loop(Animation):
    """Endless motion. ``play`` returns at once; the motion runs until ``until``
    seconds have passed, or as long as the element is on screen."""

    osc: Dict[str, Tuple[float, float, float]] = {}

    def __init__(self, target: Any, *, amount: float = 1.0, speed: float = 1.0, until: Optional[float] = None, **kw: Any):
        self.amount, self.speed, self.until = amount, speed, until
        super().__init__(target, 0.6, **kw)

    def begin(self, scene: Any, t: float) -> float:
        super().begin(scene, t)
        return 0.0

    def build(self) -> None:
        self.delays = None if self.delays is None else [None if d is None else 0.0 for d in self.delays]
        for p, (amp, freq, phase) in self.osc.items():
            tr = track(p, [(0, 0, "sine_in_out"), (1, amp * self.amount)], self.t, 0.5, self.unit, self.delays,
                       osc={"freq": freq * self.speed, "phase": phase, "noise": self.noise}, pre=False)
            if self.until:
                tr["until"] = self.t + self.until
            self.el.tracks.append(tr)

    noise = False


class Float(Loop):
    """Gentle bobbing."""

    osc = {"y": (12, 0.35, 0.13), "rot": (0.8, 0.23, 0.2)}


class Wobble(Loop):
    """Letters wriggle, like boiling line animation."""

    by, noise = "char", True
    osc = {"x": (7, 5, 0.37), "y": (7, 5, 0.71), "rot": (4, 4, 0.53)}


class Ripple(Loop):
    """A sine wave runs through the letters for ever."""

    by = "char"
    osc = {"y": (26, 0.8, -0.09)}


# ---------------------------------------------------------------------------
# Property animation, custom animation and composition
# ---------------------------------------------------------------------------
class Animate(Animation):
    """Built by ``element.animate``; chain the same methods as on the element."""

    run_time, ease = 0.6, "expo_out"

    def __init__(self, target: Any):
        super().__init__(target)
        self.ops: List[Tuple[str, Any]] = []

    def set(self, **kw: Any) -> "Animate":
        self.ops.append(("set", kw))
        return self

    def move_to(self, x: Union[float, Vec], y: Optional[float] = None) -> "Animate":
        self.ops.append(("move", x if y is None else (x, y)))
        return self

    def shift(self, dx: Union[float, Vec], dy: Optional[float] = None) -> "Animate":
        self.ops.append(("shift", dx if dy is None else (dx, dy)))
        return self

    def scale(self, k: float) -> "Animate":
        self.ops.append(("scale", k))
        return self

    def rotate(self, deg: float) -> "Animate":
        self.ops.append(("rotate", deg))
        return self

    def timing(self, run_time: Optional[float] = None, ease: Optional[EaseLike] = None, delay: float = 0.0, sound: SoundLike = None) -> "Animate":
        """Set duration, easing, delay and sound of this change."""
        if run_time is not None:
            self.run_time = run_time
        if ease is not None:
            self.ease = ease
        self.delay, self.sound = delay, sound
        return self

    def begin(self, scene: Any, t: float) -> float:
        from .elements import Group, Part

        self.scene, self.t = scene, t + self.delay
        tg = self.target
        group = isinstance(tg, Group)
        items = list(tg) if group else [tg]
        for it in items:
            scene._show(it.text if isinstance(it, Part) else it, self.t)
        for op, v in self.ops:
            c = tg._center() if group else (0.0, 0.0)
            for it in items:
                part = it if isinstance(it, Part) else None
                el = it.text if part else it
                s = part.state if part else el.__dict__
                if op == "set":
                    ch = dict(v)
                elif op == "move":
                    ch = {"x": s["x"] + v[0] - c[0], "y": s["y"] + v[1] - c[1]} if group else {"x": v[0], "y": v[1]}
                elif op == "shift":
                    ch = {"x": s["x"] + v[0], "y": s["y"] + v[1]}
                elif op == "scale":
                    ch = {"scale": s["scale_"] * v}
                    if group:  # grow around the middle of the group
                        ch.update(x=c[0] + (s["x"] - c[0]) * v, y=c[1] + (s["y"] - c[1]) * v)
                else:
                    ch = {"rotation": s["rotation"] + v}
                el._apply(ch, self.t, self.run_time, self.ease, part)
        if self.sound:
            scene._cue(self.sound, self.t, volume=self.volume)
        return self.delay + self.run_time


class Custom(Animation):
    """Drive units with your own function.

    ``fn(p, i, n)`` gets progress 0..1, the unit's index and the unit count, and
    returns a dict of properties: x, y, scale, scale_x, scale_y, rot, rot_x,
    rot_y, skew, opacity, blur, weight, chroma, tracking. It is sampled when the
    scene is built, so it does not slow rendering down.
    """

    run_time, ease = 1.0, "linear"

    def __init__(self, target: Any, fn: Callable[[float, int, int], Dict[str, float]], run_time: Optional[float] = None, *, kind: str = "emphasis", samples: int = 60, **kw: Any):
        self.fn, self.kind, self.samples = fn, kind, samples
        super().__init__(target, run_time, **kw)

    def build(self) -> None:
        e, m = get_ease(self.ease), self.samples
        for i in self.active:
            rows = [self.fn(e(j / m), i, self.n) for j in range(m + 1)]
            only = None
            if self.unit != "all":
                only = [None] * self.n
                only[i] = self.delays[i]  # type: ignore
            for p in rows[0]:
                self._emit(track(p, [(j / m, r[p], "linear") for j, r in enumerate(rows)], self.t, self.unit_time, self.unit, only))


class Together(Animation):
    """Run animations at the same time, optionally each ``lag`` seconds apart."""

    def __init__(self, *anims: Any, lag: float = 0.0):
        self.anims, self.lag = anims, lag

    def begin(self, scene: Any, t: float) -> float:
        return max((k * self.lag + a.begin(scene, t + k * self.lag) for k, a in enumerate(self.anims)), default=0.0)


class Chain(Animation):
    """Run animations one after another."""

    def __init__(self, *anims: Any, gap: float = 0.0):
        self.anims, self.gap = anims, gap

    def begin(self, scene: Any, t: float) -> float:
        s = t
        for a in self.anims:
            t += a.begin(scene, t) + self.gap
        return t - s - (self.gap if self.anims else 0)



class Swap(Animation):
    """Replace one text with another in place. ``style``: roll, pop, slam, blur, flip, morph."""

    _STYLES = {
        "roll": (SinkOut, RiseIn, {}, {}),
        "pop": (PopOut, PopIn, {}, {}),
        "slam": (FadeOut, SlamIn, {}, {}),
        "blur": (BlurOut, BlurIn, {}, {}),
        "flip": (FlipOut, FlipIn, {}, {}),
    }

    def __init__(self, old: Any, new: Any, run_time: float = 0.6, *, style: str = "roll", **kw: Any):
        if style not in self._STYLES:
            raise ValueError(f"style must be one of {', '.join(self._STYLES)}")
        self.old, self.new, self.run_time, self.style, self.kw = old, new, run_time, style, kw

    def begin(self, scene: Any, t: float) -> float:
        if self.style == "morph":
            from .physical import Morph

            return Morph(self.old, self.new, self.run_time, **self.kw).begin(scene, t)
        out, in_, _, _ = self._STYLES[self.style]
        self.new.x, self.new.y = self.old.x, self.old.y
        a = out(self.old, self.run_time * 0.45, sound=None)
        b = in_(self.new, self.run_time * 0.75, delay=self.run_time * 0.25, **self.kw)
        a.begin(scene, t)
        return b.begin(scene, t)


ENTRANCES = [SlamIn, PopIn, FadeIn, SlideIn, DropIn, RiseIn, TypeOn, Write, BlurIn, ZoomIn, SpinIn, FlipIn, ExpandIn, StretchIn,
             Decode, GlitchIn, AssembleIn, WaveIn, WeightIn, DrawOutline, Draw]
EXITS = [SlamOut, PopOut, FadeOut, SlideOut, SinkOut, BlurOut, FlipOut, ExplodeOut, CollapseOut, ZoomOut, GlitchOut, TypeOff, Unwrite]
EMPHASIS = [Pulse, Jolt, Wave, Jump, Recolor, WeightWave, Flicker, Spin, CountTo, Float, Wobble, Ripple]

__all__ = [c.__name__ for c in ENTRANCES + EXITS + EMPHASIS] + ["Animation", "Animate", "Custom", "Together", "Chain", "Swap", "Loop"]
