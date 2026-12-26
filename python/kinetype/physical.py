"""Text as physical matter: letters that fall, collide, break and melt.

The motion is simulated once with a rigid-body engine while the scene is built,
from the real letter outlines, and baked into ordinary tracks. Every collision
reports how hard it was, and that is what you hear.
"""
from __future__ import annotations

import json
import math
from typing import Any, Dict, List, Optional, Sequence, Tuple

from . import _engine
from ._core import Vec, frame, track
from .animations import ENTRANCES, EXITS, Animation, Loop, Swap
from .colors import ColorLike, rgba
from .easing import spring
from .effects import Flash, Shake, Shockwave, Sparks
from .elements import Circle, Element, Text

#: material: (sound, bounciness, friction, loudness)
MATERIALS: Dict[str, Tuple[str, float, float, float]] = {
    "wood": ("wood", 0.32, 0.55, 1.0),
    "glass": ("glass", 0.28, 0.3, 0.9),
    "metal": ("metal", 0.3, 0.35, 0.8),
    "stone": ("stone", 0.08, 0.8, 1.1),
    "plastic": ("plastic", 0.42, 0.45, 1.0),
    "rubber": ("rubber", 0.72, 0.9, 1.0),
    "ceramic": ("ceramic", 0.24, 0.4, 0.9),
    "coin": ("coin", 0.35, 0.3, 0.8),
}


def _keys(v: Sequence[float], tol: float) -> List[Tuple[float, float]]:
    """Drop samples that lie on a straight line (Ramer-Douglas-Peucker)."""
    n = len(v) - 1
    keep, stack = {0, n}, [(0, n)]
    while stack:
        a, b = stack.pop()
        if b - a < 2:
            continue
        s = (v[b] - v[a]) / (b - a)
        k, m = max(((abs(v[i] - v[a] - s * (i - a)), i) for i in range(a + 1, b)))
        if k > tol:
            keep.add(m)
            stack += [(a, m), (m, b)]
    return [(i / n, v[i]) for i in sorted(keep)]


class Physical(Animation):
    """Base for simulated animations.

    ``material`` sets bounciness, friction and the collision sound: wood, glass,
    metal, stone, plastic, rubber, ceramic or coin. ``gravity`` is in units/s².
    """

    by, ease = "char", "linear"
    material = "wood"
    gravity = 3400.0
    run_time = 2.0

    def __init__(self, target: Any, run_time: Optional[float] = None, *, material: Optional[str] = None, gravity: Optional[float] = None, bounce: Optional[float] = None, **kw: Any):
        if material is not None:
            self.material = material
        if self.material not in MATERIALS:
            raise ValueError(f"unknown material {self.material!r}. Use one of {', '.join(MATERIALS)}")
        if gravity is not None:
            self.gravity = gravity
        self.bounce = bounce
        kw.pop("by", None)
        super().__init__(target, run_time, by="char", **kw)
        if "sound" not in kw:
            self.sound = MATERIALS[self.material][0]

    def _resolve(self) -> None:
        if not hasattr(getattr(self.target, "text", self.target), "layout") and not isinstance(self.target, Text):
            raise TypeError(f"{type(self).__name__} needs a Text (or some of its words or letters)")
        super()._resolve()

    # -- simulation ---------------------------------------------------------
    def world(self, duration: float, bodies: List[Dict[str, Any]], *, floor: bool = True, sides: bool = True, **kw: Any) -> Dict[str, Any]:
        _, bounce, friction, _ = MATERIALS[self.material]
        w, h = frame.w / 2, frame.h / 2
        s = w - 20 if sides else None
        return {
            "duration": duration, "gravity": [0.0, self.gravity], "bounce": bounce if self.bounce is None else self.bounce, "friction": friction,
            "walls": [-s if s else None, None, s, h - 40 if floor else None], "pos": [self.el.x, self.el.y], "scale": self.el.scale_, "bodies": bodies, **kw,
        }

    def simulate(self, world: Dict[str, Any], shards: Optional[str] = None) -> Dict[str, Any]:
        return json.loads(_engine.simulate(json.dumps(self.el.spec), json.dumps(world), shards))

    def bake(self, el: Element, i: int, path: List[List[float]], t: float, d: float, **kw: Any) -> None:
        for p, c, tol in (("x", 0, 0.35), ("y", 1, 0.35), ("rot", 2, 0.12)):
            ks = _keys([q[c] for q in path], tol)
            if len(ks) > 2 or ks[0][1] or ks[-1][1]:
                el.tracks.append(track(p, ks, t, d, "char", only=i, **kw))

    # -- sound --------------------------------------------------------------
    def collisions(self, hits: List[Dict[str, Any]], mass: List[float], *, limit: int = 60, floor: float = 0.05) -> None:
        """One sound per contact: harder is louder, bigger is deeper."""
        if not self.sound:
            return
        tune = self.notes(self.n)
        _, _, _, vol = MATERIALS[self.material]
        last: Dict[int, float] = {}
        recent = -1.0
        n = 0
        for h in sorted(hits, key=lambda h: h["t"]):
            i, t, f = h["body"], h["t"], h["force"]
            # A letter needs a moment before it can sound again; a pile-up is thinned.
            if f < floor or t - last.get(i, -1) < 0.09 or t - recent < 0.012 or n >= limit * 3:
                continue
            last[i], recent = t, t
            n += 1
            size = max(mass[i], 0.02)
            self.cue(self.sound, t, gain=vol * min(f**0.8 * 1.25, 1.1), pitch=max(0.72, min(size**-0.22, 1.9)), pan=max(-0.8, min(h["x"] / (frame.w / 2), 0.8)),
                     note=tune[i % len(tune)] if tune else None, seed=n)

    def play_sound(self) -> None:  # collisions are cued while building
        pass


class PileIn(Physical):
    """Letters rain down, clatter into a heap, then hop into place.

    ``material`` changes how they bounce and sound. ``settle`` is the share of
    the time spent hopping from the heap to the word.
    """

    kind, run_time = "in", 2.6

    def __init__(self, target: Any, run_time: Optional[float] = None, *, settle: float = 0.3, spread: float = 0.5, **kw: Any):
        self.settle, self.spread = settle, spread
        kw.setdefault("order", "random")
        super().__init__(target, run_time, **kw)

    def build(self) -> None:
        el, k = self.el, self.el.scale_
        T = self.run_time * (1 - self.settle)
        m = max(len(self.active), 1)
        rain = T * 0.42
        ids = sorted(self.active, key=lambda i: self.active[i])
        bodies: List[Dict[str, Any]] = [{"fixed": True} for _ in range(self.n)]
        width = min(frame.w * self.spread, frame.w - 200) / 2
        for q, i in enumerate(ids):
            b = self.unit_box(i)
            cx, cy = (b[0] + b[2]) / 2, (b[1] + b[3]) / 2
            size = max(b[2] - b[0], b[3] - b[1]) * k
            x = ((q * 0.618034 + self.rand(0, 11, 0, 1)) % 1 * 2 - 1) * width  # neighbours in time land far apart
            y = -frame.h / 2 - size * 0.8 - self.rand(i, 12, 0, 60)
            bodies[i] = {"delay": max(rain * q / m, 0.001), "at": [(x - el.x) / k - cx, (y - el.y) / k - cy], "rot": self.rand(i, 13) * 70,
                         "vel": [self.rand(i, 14) * 160, 700], "spin": self.rand(i, 15) * 260}
        # Letters that are not taking part must not block the way.
        for i in range(self.n):
            if i not in self.active:
                bodies[i]["at"] = [0, -9e4]
        sim = self.simulate(self.world(T, bodies))
        hop = self.run_time - T
        step = hop * 0.55 / m
        d = hop - step * (m - 1)
        for q, i in enumerate(sorted(self.active)):
            path = sim["paths"][i]
            turn = round(path[-1][2] / 360) * 360
            path = [[x, y, r - turn] for x, y, r in path]
            t0 = T + q * step
            self.bake(el, i, path, self.t, T, until=self.t + t0)
            for p, c in (("x", 0), ("y", 1), ("rot", 2)):
                el.tracks.append(track(p, [(0, path[-1][c], "back_out" if p == "y" else "cubic_out"), (1, 0)], self.t + t0, d, "char", only=i, since=self.t + t0))
        self.collisions(sim["hits"], sim["mass"])
        if self.sound:
            tune = self.notes(m)
            for q in range(m):
                self.cue(self.sound if tune else "pop", T + q * step + d * 0.5, gain=0.7, pitch=0.9 + 0.5 * q / m, note=tune[q] if tune else None, seed=q)


class TumbleOut(Physical):
    """The word loses its grip: letters fall, clatter on the floor, and the floor opens."""

    kind, run_time = "out", 2.2

    def __init__(self, target: Any, run_time: Optional[float] = None, *, spill: float = 0.25, **kw: Any):
        self.spill = spill
        kw.setdefault("order", "random")
        super().__init__(target, run_time, **kw)

    def build(self) -> None:
        m = max(len(self.active), 1)
        T = self.run_time
        bodies: List[Dict[str, Any]] = [{"fixed": True, "at": [0, -9e4]} for _ in range(self.n)]
        for i, rank in self.active.items():
            bodies[i] = {"delay": max(rank / m * self.spill * T, 0.001), "vel": [self.rand(i, 1) * 90, 0], "spin": self.rand(i, 2) * 130}
        sim = self.simulate(self.world(T, bodies, open=T - 0.62))
        for i in self.active:
            self.bake(self.el, i, sim["paths"][i], self.t, T)
        # Whatever is still in the frame at the end fades with the last moment.
        self.el.tracks.append(track("opacity", [(0, 1), (1, 0)], self.t + T - 0.12, 0.12, "char", self.delays and [None if d is None else 0.0 for d in self.delays], pre=False))
        self.collisions([h for h in sim["hits"] if h["t"] < T - 0.6], sim["mass"])
        if self.sound:
            self.cue("whoosh", T - 0.6, gain=0.5, dur=0.6)


class WreckOut(Physical):
    """A wrecking ball swings through the word."""

    kind, run_time = "out", 1.2
    material = "stone"

    def __init__(self, target: Any, run_time: Optional[float] = None, *, direction: Vec = (1.0, 0.0), radius: float = 120, speed: float = 3400, color: ColorLike = "#ff3b30", **kw: Any):
        self.direction, self.radius, self.speed, self.color = direction, radius, speed, color
        super().__init__(target, run_time, **kw)

    def build(self) -> None:
        T, el = self.run_time, self.el
        s = 1 if self.direction[0] >= 0 else -1
        x0 = -s * (frame.w / 2 + self.radius)
        fall = self.gravity * 0.12
        ball = [x0, el.y - 30, s * self.speed, -fall * 0.5, self.radius, 0.0]
        bodies: List[Dict[str, Any]] = [{"fixed": True, "at": [0, -9e4]} for _ in range(self.n)]
        for i in self.active:
            u = self.unit_box(i)
            # Each letter holds until the ball is about to reach it.
            edge = el.x + (u[0] if s > 0 else u[2]) * el.scale_
            bodies[i] = {"delay": max((abs(edge - x0) - self.radius - 40) / self.speed, 0.001)}
        sim = self.simulate(self.world(T, bodies, floor=False, sides=False, balls=[ball]))
        for i in self.active:
            self.bake(el, i, sim["paths"][i], self.t, T)
        el.tracks.append(track("opacity", [(0, 1), (1, 0)], self.t + T - 0.12, 0.12, "char", [None if d is None else 0.0 for d in self.delays or []], pre=False))
        c = Circle(self.radius, self.color, z=el.z + 1)
        c.x, c.y = sim["balls"][0][0][0], sim["balls"][0][0][1]
        self.scene._show(c, self.t)
        for p, k in (("x", 0), ("y", 1)):
            c.tracks.append(track(p, _keys([q[k] - sim["balls"][0][0][k] for q in sim["balls"][0]], 0.35), self.t, T))
        self.scene._hide(c, self.t + T)
        self.collisions(sim["hits"], sim["mass"])
        first = min((h["t"] for h in sim["hits"] if h["force"] > 0.15), default=None)
        if first is not None:
            self.scene._fx(Shake(1.2, 0.45), self.t + first)
            if self.sound:
                self.cue("impact", first)
        if self.sound:
            self.cue("whoosh", 0, dur=max((first or 0.4) * 1.3, 0.25))


class _Shards(Element):
    """The pieces of a broken text."""

    def __init__(self, el: Any, pieces: List[Dict[str, Any]]):
        super().__init__()
        self.style = el.style
        self.spec, self.pieces = el.spec, pieces
        self.x, self.y, self.scale_, self.rotation, self.opacity, self.z = el.x, el.y, el.scale_, el.rotation, el.opacity, el.z
        self.blend, self.parallax = el.blend, el.parallax
        self._base = dict(el._base) if el._base else None
        self._layer_opacity = el._layer_opacity
        # The pieces keep the pose and colours the letters had.
        self.tracks = [t for t in el.tracks if t["u"] == "all" and t["p"] in ("x", "y", "scale", "scale_x", "scale_y", "rot", "color")]
        up = {"char": None, "word": el.layout["char_word"], "line": el.layout["char_line"]}
        for t in el.tracks:
            if t["p"] == "color" and t["u"] in up:
                m = up[t["u"]]
                for i, p in enumerate(pieces):
                    u = m[p["ch"]] if m else p["ch"]
                    delay = (t.get("delays") or [0.0] * (u + 1))[u] if t.get("only") in (None, u) else None
                    if delay is not None:
                        self.tracks.append({**{k: v for k, v in t.items() if k not in ("delays", "durs")}, "u": "char", "only": i, "t": t["t"] + delay})

    def box(self) -> Tuple[float, float, float, float]:
        return (-1, -1, 1, 1)

    def _kind(self) -> Dict[str, Any]:
        return {"type": "pieces", "text": {**self.spec}, "pieces": [{k: p[k] for k in ("polys", "center", "emoji")} for p in self.pieces]}


class ShatterOut(Physical):
    """Hit hard, the letters crack and burst into shards.

    ``pieces`` per letter, ``impact`` is the point of the blow relative to the
    text, ``force`` the speed of the burst. With ``floor=True`` shards land.
    """

    kind, run_time = "out", 1.5
    material = "glass"
    #: How long the cracks show before the burst.
    crack = 0.1

    def __init__(self, target: Any, run_time: Optional[float] = None, *, pieces: float = 14, impact: Vec = (0.0, 0.0), force: float = 1.0, floor: bool = False, crack: Optional[float] = None, **kw: Any):
        self.pieces, self.impact, self.force, self.floor = pieces, impact, force, floor
        if crack is not None:
            self.crack = crack
        super().__init__(target, run_time, **kw)

    def _shards(self) -> Tuple[_Shards, Dict[str, Any]]:
        el = self.el
        raw = [p for p in json.loads(_engine.fracture(json.dumps(el.spec), float(self.pieces), [float(v) for v in self.impact], self.seed + 1)) if p["ch"] in self.active]
        b = el.box()
        half = max((b[2] - b[0]) / 2, 1)
        big = max((p["area"] for p in raw), default=1.0)
        bodies = []
        for i, p in enumerate(raw):
            dx, dy = p["center"][0] - self.impact[0], p["center"][1] - self.impact[1]
            r = math.hypot(dx, dy) or 1.0
            near = 1 / (0.35 + r / half)
            v = self.force * (330 + 420 * near) * self.rand(i, 1, 0.55, 1.25) / max((p["area"] / big) ** 0.12, 0.5)
            a = math.atan2(dy, dx) + self.rand(i, 2) * 0.5
            bodies.append({"delay": self.crack + r / half * 0.05, "at": [dx / r * self.rand(i, 4, 1, 5), dy / r * self.rand(i, 5, 1, 5)], "rot": self.rand(i, 6) * 2.5,
                           "vel": [math.cos(a) * v, math.sin(a) * v - 260 * self.force], "spin": self.rand(i, 3) * 420})
        T = self.run_time
        sim = self.simulate(self.world(T, bodies, floor=self.floor, sides=False, ghosts=True), json.dumps(raw))
        return _Shards(el, raw), sim

    def build(self) -> None:
        sh, sim = self._shards()
        T = self.run_time
        for i, path in enumerate(sim["paths"]):
            self.bake(sh, i, path, self.t, T)
        ids = [0.0 if i in self.active else None for i in range(self.n)]
        self._emit(track("opacity", [(0, 1), (1, 0)], self.t, 0, "char", ids, pre=False))
        sh.tracks.append(track("opacity", [(0, 1, "quad_in"), (1, 0)], self.t + T * 0.72, T * 0.28))
        self.scene._show(sh, self.t)
        self.scene._hide(sh, self.t + T)
        self.scene._fx(Shake(0.8 * self.force, 0.35), self.t + self.crack)
        if self.sound:
            brittle = self.material in ("glass", "ceramic", "coin", "metal")
            self.cue(self.sound, 0.0, gain=0.8, pitch=0.8)
            self.cue("shatter" if brittle else "crumble", self.crack, pitch=1.0 if self.material != "metal" else 0.6)
            self.cue("thud", self.crack, gain=0.7)
            if self.floor:
                self.collisions(sim["hits"], [min(1.0, p["area"] / 4000) for p in sh.pieces], floor=0.12)


class ReformIn(ShatterOut):
    """Broken pieces fly back together into the word: a shatter played backwards."""

    kind, run_time = "in", 1.5
    crack = 0.04

    def build(self) -> None:
        sh, sim = self._shards()
        T = self.run_time
        for i, path in enumerate(sim["paths"]):
            self.bake(sh, i, path[: max(int(len(path) * 0.55), 2)][::-1], self.t, T)
        sh.tracks = [t for t in sh.tracks if t.get("u") != "all" or t["p"] == "color" or t["t"] <= self.t]
        self.move("opacity", 0, 1, ease="hold")
        for t in self.el.tracks[-1:]:
            t["t"], t["d"], t["delays"] = self.t + T, 0.0, [0.0 if i in self.active else None for i in range(self.n)]
        sh.tracks.append(track("opacity", [(0, 0), (1, 1)], self.t, T * 0.25))
        self.scene._show(sh, self.t)
        self.scene._hide(sh, self.t + T)
        if self.sound:
            m = 16
            for q in range(m):  # clinks crowd together as the pieces arrive
                x = 1 - (1 - (q + 0.5) / m) ** 2
                self.cue(self.sound, T * (0.15 + 0.8 * x), gain=0.2 + 0.35 * x, pitch=0.9 + 0.9 * x + self.rand(q, 9) * 0.15, pan=self.rand(q, 8) * (1 - x) * 0.8, seed=q)
            self.cue("riser", 0, dur=T, gain=0.6)
            self.cue("hit", T - 0.01, gain=0.9)


class DustOut(Animation):
    """The word turns to sand and the wind takes it."""

    kind, run_time, ease, sound = "out", 1.9, "linear", "sand"

    def __init__(self, target: Any, run_time: Optional[float] = None, *, wind: Vec = (1.0, -0.35), grain: float = 2.6, **kw: Any):
        self.wind, self.grain = wind, grain
        super().__init__(target, run_time, **kw)

    def build(self) -> None:
        if self.part:
            raise TypeError(f"{type(self).__name__} works on a whole element, not on a part of a text")
        self.el.style["dust"] = {"dx": float(self.wind[0]), "dy": float(self.wind[1]), "size": float(self.grain), "seed": self.seed + 1}
        a, b = (0, 1) if self.kind == "out" else (1, 0)
        self._emit(track("dust", [(0, a, self.ease), (1, b)], self.t, self.run_time))

    def play_sound(self) -> None:
        if self.sound:
            self.cue(self.sound, 0.0, dur=self.run_time)


class SandIn(DustOut):
    """Sand blows in and settles into letters."""

    kind = "in"


class GooIn(Animation):
    """Letters ooze out of one blob, stretching and pinching off like honey."""

    kind, run_time, by, stagger, order, sound, sound_each, sound_at = "in", 1.3, "char", 0.1, "center", "gloop", True, 0.1
    ease = staticmethod(spring(0.3))

    def __init__(self, target: Any, run_time: Optional[float] = None, *, thickness: float = 46, **kw: Any):
        self.thickness = thickness
        super().__init__(target, run_time, **kw)

    def build(self) -> None:
        b = self.el.box()
        mid = (b[0] + b[2]) / 2

        def pull(i: int) -> float:
            u = self.unit_box(i)
            return (mid - (u[0] + u[2]) / 2) * 0.85

        self.move("x", pull, 0)
        self.move("scale", (0, 0, "back_out"), (0.75, 1), (1, 1))
        self.el.tracks.append(track("goo", [(0, self.thickness, "sine_in"), (0.7, self.thickness * 0.5, "sine_out"), (1, 0)], self.t, self.run_time))


class StampIn(Animation):
    """Rubber stamp: comes down square, sticks, leaves a slight tilt."""

    kind, run_time, sound, sound_at, sound_each = "in", 0.32, "stamp", 0.4, True

    def __init__(self, target: Any, run_time: Optional[float] = None, *, tilt: float = -4, impact: float = 0.5, **kw: Any):
        self.tilt, self.impact = tilt, impact
        super().__init__(target, run_time, **kw)

    def build(self) -> None:
        self.move("scale", (0, 2.1, "cubic_in"), (0.4, 0.95, "quad_out"), (1, 1))
        self.move("rot", (0, self.tilt * 2.2, "cubic_in"), (0.4, 0), (1, 0))
        self.move("opacity", 0, 1, ease="linear", end=0.25)
        if self.impact:
            for i in self.active:
                self.scene._fx(Shake(self.impact, 0.25), self.t + (self.delays[i] if self.delays else 0) + self.unit_time * 0.4)  # type: ignore


class ImpactIn(Animation):
    """The big one: tension builds, then the word lands with a shockwave.

    ``tension`` is the build-up in seconds, included in ``run_time``.
    """

    kind, run_time, sound = "in", 1.5, "impact"

    def __init__(self, target: Any, run_time: Optional[float] = None, *, tension: float = 0.8, power: float = 1.0, sparks: bool = True, **kw: Any):
        self.tension, self.power, self.sparks = tension, power, sparks
        super().__init__(target, run_time, **kw)

    def build(self) -> None:
        T = self.run_time
        a = min(self.tension, T * 0.8) / T
        hit = a + 0.05 / T
        # The word is there from the start, small and trembling, before it hits.
        self.move("scale", (0, 0.5, "sine_in"), (a * 0.98, 0.62, "hold"), (a, 7, "quad_in"), (hit, 0.97, "quad_out"), (min(hit + 0.12 / T, 1), 1), (1, 1))
        self.move("opacity", (0, 0, "sine_in"), (a * 0.98, 0.5, "hold"), (a, 0, "linear"), (a + 0.02 / T, 1), (1, 1))
        self.move("x", (0, 0, "quad_in"), (a, 7), (a + 1e-3, 0), (1, 0), osc={"freq": 24, "phase": 0.2, "noise": True}, pre=False, post=False)
        t = self.t + hit * T
        pos = (self.el.x, self.el.y)
        if self.tension > 0.15:
            self.scene._fx(Shake(0.35 * self.power, self.tension), self.t)
        for e in (Shockwave(self.power), Shake(1.5 * self.power, 0.6), Flash(0.55 * min(self.power, 1.5), 0.16)) + ((Sparks(self.power),) if self.sparks else ()):
            self.scene._fx(e.at(pos), t)

    def play_sound(self) -> None:
        if not self.sound:
            return
        hit = min(self.tension, self.run_time * 0.8) + 0.05
        if self.tension > 0.15:
            self.cue("riser", 0.0, dur=hit)
        self.cue(self.sound, hit)
        self.cue("sub", hit + 0.02, gain=0.7)


class NeonOn(Animation):
    """Neon tubes stutter to life, letter by letter, with their buzz."""

    kind, run_time, by, stagger, order, sound, ease = "in", 1.4, "char", 0.25, "random", "neon", "hold"

    def build(self) -> None:
        self.flashes: List[Tuple[float, float]] = []
        for i in self.active:
            ks: List[Tuple[float, float, Any]] = [(0.0, 0.0, "hold")]
            x = 0.05
            for j in range(4):
                on = self.rand(i, 20 + j, 0.03, 0.08) * (1 + j * 0.6)
                ks += [(x, self.rand(i, 30 + j, 0.45, 1.0), "hold"), (x + on, 0.08, "hold")]
                self.flashes += [(self.delays[i] + x * self.unit_time, 1.0), (self.delays[i] + (x + on) * self.unit_time, -1.0)]  # type: ignore
                x += on + self.rand(i, 40 + j, 0.04, 0.12)
            ks += [(min(x, 0.97), 1.0, "hold"), (1.0, 1.0, "hold")]
            self.flashes.append((self.delays[i] + min(x, 0.97) * self.unit_time, 1.0))  # type: ignore
            only = [None] * self.n
            only[i] = self.delays[i]  # type: ignore
            self._emit(track("opacity", ks, self.t, self.unit_time, self.unit, only))  # type: ignore

    def play_sound(self) -> None:
        if not self.sound:
            return
        # The buzz follows how many tubes are lit at each moment.
        prof, lit = [(0.0, 0.0)], 0.0
        for t, d in sorted(self.flashes):
            lit = max(lit + d, 0)
            prof.append((t, min(1.0, 0.25 + 0.75 * lit / max(len(self.active), 1)) if lit else 0.0))
        self.cue(self.sound, 0.0, dur=self.run_time + 0.8, profile=prof)
        for i in self.active:
            self.cue("tick", self.delays[i] + 0.05 * self.unit_time, gain=0.8, pan=self.pan_of(i))  # type: ignore


class FlapIn(Animation):
    """Split-flap board, as in old airports: cards flip through letters and lock."""

    kind, run_time, by, sound = "in", 1.6, "char", "flap"

    def __init__(self, target: Any, run_time: Optional[float] = None, *, rate: float = 13, **kw: Any):
        self.rate = rate
        super().__init__(target, run_time, **kw)

    def build(self) -> None:
        m = max(len(self.active), 1)
        self.stops: Dict[int, int] = {}
        total = max(int(self.run_time * self.rate), 2)
        for i, rank in self.active.items():
            n = max(2, min(total, round(total * (0.45 + 0.55 * (rank + 1) / m) + self.rand(i, 1) * 1.5)))
            self.stops[i] = n
            d = n / self.rate
            only: List[Optional[float]] = [None] * self.n
            only[i] = 0.0
            flips = []
            for j in range(n):
                flips += [(j / n, 0.06, "quad_out"), ((j + 0.55) / n, 1.0, "hold"), ((j + 0.86) / n, 1.0, "quad_in")]
            self._emit(track("scale_y", flips + [(1.0, 1.0)], self.t, d, "char", only))
            self._emit(track("scramble", [(0, 0, "hold"), (1, 1)], self.t, (n - 1) / self.rate, "char", only))
        self.move("opacity", 0, 1, ease="hold", end=0.01)

    def play_sound(self) -> None:
        if not self.sound:
            return
        for j in range(max(self.stops.values(), default=0)):
            on = [i for i, n in self.stops.items() if n > j]
            # A few cards stand for the whole row; it gets quieter as cards stop.
            for q, i in enumerate(sorted(on, key=lambda i: self.rand(i * 131 + j, 5))[: 3 if len(on) > 2 else 1]):
                self.cue(self.sound, (j + 0.03 * q + abs(self.rand(i, j)) * 0.25) / self.rate, gain=0.45 + 0.35 * min(len(on) / 8, 1), pan=self.pan_of(i), pitch=1 + 0.08 * self.rand(i, 7), seed=j * 7 + q)
        for i, n in self.stops.items():
            self.cue(self.sound, (n - 1) / self.rate, gain=1.0, pitch=0.82, pan=self.pan_of(i), seed=i)


class _Morph(Element):
    def __init__(self, a: Any, b: Any):
        super().__init__()
        col = lambda e: e.style["fill"].get("color") or (e.style["fill"].get("stops") or [[0, rgba("white")]])[0][1]
        self.a, self.b, self.colors = a.spec, b.spec, (col(a), col(b))
        self.style = {k: v for k, v in a.style.items() if k in ("glow", "shadow")}
        self.style["fill"] = {"type": "solid", "color": col(a)}
        self.x, self.y, self.scale_, self.rotation, self.opacity, self.z = a.x, a.y, a.scale_, a.rotation, a.opacity, a.z
        self._base = dict(a._base) if a._base else None
        self.tracks = [t for t in a.tracks if t["u"] == "all" and t["p"] in ("x", "y", "scale", "rot")]

    def box(self) -> Tuple[float, float, float, float]:
        return (-1, -1, 1, 1)

    def _kind(self) -> Dict[str, Any]:
        return {"type": "morph", "a": self.a, "b": self.b, "from": self.colors[0], "to": self.colors[1]}


class Morph(Animation):
    """One text flows into another, like liquid finding a new shape."""

    kind, run_time, ease, sound = "emphasis", 0.8, "cubic_in_out", "gloop"

    def __init__(self, old: Any, new: Any, run_time: Optional[float] = None, **kw: Any):
        self.new = new
        super().__init__(old, run_time, **kw)
        if not isinstance(old, Text) or not isinstance(new, Text):
            raise TypeError("Morph goes from one Text to another")

    def begin(self, scene: Any, t: float) -> float:
        old, new, d = self.target, self.new, self.run_time
        self.scene, self.t, self.el = scene, t + self.delay, old
        self.n, self.unit = 1, "all"
        scene._show(old, self.t)
        m = _Morph(old, new)
        m.tracks.append(track("morph", [(0, 0, self.ease), (1, 1)], self.t, d))
        scene._hide(old, self.t)
        scene._show(m, self.t)
        scene._hide(m, self.t + d)
        # The new text takes over the exact pose of the old one.
        new.x, new.y, new.scale_, new.rotation = old.x, old.y, old.scale_, old.rotation
        new._base = dict(old._base)
        new.tracks = [q for q in m.tracks if q["p"] != "morph"] + new.tracks
        scene._show(new, self.t + d)
        if self.sound:
            self.cue(self.sound, 0.0, dur=d * 0.9)
        return self.delay + d


class React(Loop):
    """Move with the song: ``self.play(React(title, "bass"))`` after ``self.music(...)``.

    ``band`` is "loudness", "bass", "mid" or "high". ``prop`` is what moves
    (scale, y, rot, glow, blur, chroma, weight, tracking...) and ``amount`` how
    far at full strength.
    """

    _AMOUNT = {"scale": 0.16, "scale_x": 0.3, "scale_y": 0.4, "y": -60, "x": 60, "rot": 6, "glow": 1.5, "chroma": 18, "tracking": 26, "blur": 12, "skew": 10}

    def __init__(self, target: Any, band: str = "bass", prop: str = "scale", amount: Optional[float] = None, **kw: Any):
        self.band, self.prop = band, prop
        if amount is None:
            if prop not in self._AMOUNT:
                raise ValueError(f"cannot react with {prop!r}. Use one of {', '.join(self._AMOUNT)}")
            amount = self._AMOUNT[prop]
        super().__init__(target, amount=amount, **kw)

    def _levels(self, v: List[float]) -> Tuple[List[float], float, float]:
        m, zero = self.scene._music
        first = max(int((self.t - zero) * m.rate), 0)
        last = len(v) if not self.until else min(len(v), first + int(self.until * m.rate) + 1)
        return v[first:last] or [0.0, 0.0], zero + first / m.rate, max(last - first - 1, 1) / m.rate

    def _need(self) -> Any:
        if not self.scene._music:
            raise ValueError(f"{type(self).__name__} needs a song. Call self.music('song.mp3') first")
        return self.scene._music[0]

    def build(self) -> None:
        m = self._need()
        if self.band not in m.levels:
            raise ValueError(f"unknown band {self.band!r}. Use one of {', '.join(m.levels)}")
        v, t, d = self._levels(m.levels[self.band])
        self._level_track(self.prop, v, t, d, self.delays and [None if x is None else 0.0 for x in self.delays])

    def _level_track(self, p: str, v: List[float], t: float, d: float, delays: Any, **kw: Any) -> None:
        one = 1.0 if p in ("scale", "scale_x", "scale_y", "glow") else 0.0
        ks = [(x, one + self.amount * y) for x, y in _keys(v if len(v) > 1 else v * 2, 0.02)]
        self.el.tracks.append(track(p, ks, t, d, self.unit, delays, pre=False, post=False, **kw))


class Equalizer(React):
    """Letters become the bars of an equaliser: low notes left, high notes right."""

    by = "char"

    def __init__(self, target: Any, amount: float = 0.9, **kw: Any):
        super().__init__(target, "loudness", "scale_y", amount, **kw)

    def build(self) -> None:
        m = self._need()
        ids = sorted(self.active)
        for q, i in enumerate(ids):
            b = m.bands[min(int(q * len(m.bands) / len(ids)), len(m.bands) - 1)]
            v, t, d = self._levels(b)
            only: List[Optional[float]] = [None] * self.n
            only[i] = 0.0
            self._level_track("scale_y", v, t, d, only, anchor=(0.5, 1.0))


ENTRANCES += [ImpactIn, StampIn, PileIn, ReformIn, SandIn, GooIn, NeonOn, FlapIn]
EXITS += [ShatterOut, TumbleOut, WreckOut, DustOut]
#: Animations that need more than a target: a second text, or a song.
SPECIAL = [Morph, React, Equalizer]
Swap._STYLES["morph"] = None  # type: ignore

__all__ = [c.__name__ for c in (ImpactIn, StampIn, PileIn, ReformIn, SandIn, GooIn, NeonOn, FlapIn, ShatterOut, TumbleOut, WreckOut, DustOut, Morph, React, Equalizer, Physical)] + ["MATERIALS"]
