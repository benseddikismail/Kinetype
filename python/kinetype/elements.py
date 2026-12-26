"""Things you put on screen: text, shapes, photos and videos."""
from __future__ import annotations

import copy
import json
import math
import random
from pathlib import Path
from typing import Any, Callable, Dict, Iterable, List, Optional, Sequence, Tuple, Union

from . import _engine
from ._core import CENTER, DOWN, LEFT, RIGHT, UP, Vec, frame, track
from .colors import ColorLike, alpha, rgba

VIDEO_EXT = {".mp4", ".mov", ".webm", ".mkv", ".avi", ".m4v", ".gif"}


def _media(path: Union[str, Path], w: float, h: float, **kw: Any) -> Dict[str, Any]:
    p = Path(path).expanduser()
    if not p.is_file():
        raise FileNotFoundError(f"media file not found: {p}")
    d = {"src": str(p.resolve()), "video": p.suffix.lower() in VIDEO_EXT, "w": float(w), "h": float(h)}
    tint = kw.pop("tint", None)
    if tint is not None:
        d["tint"] = rgba(tint)
    d.update(kw)
    return d


class Gradient:
    """Linear gradient fill: ``Gradient("#ff8a00", "#ff4fa3", angle=90)``."""

    def __init__(self, *colors: ColorLike, angle: float = 0.0):
        if len(colors) < 2:
            raise ValueError("Gradient needs at least two colours")
        self.colors, self.angle = colors, angle


class MediaFill:
    """Show a photo or video inside the letters."""

    def __init__(self, path: Union[str, Path], **kw: Any):
        self.path, self.kw = path, kw


Fill = Union[ColorLike, Gradient, MediaFill, None]


def _fill(f: Fill) -> Dict[str, Any]:
    if f is None:
        return {"type": "none"}
    if isinstance(f, Gradient):
        n = len(f.colors) - 1
        return {"type": "linear", "angle": f.angle, "stops": [(i / n, rgba(c)) for i, c in enumerate(f.colors)]}
    if isinstance(f, MediaFill):
        return {"type": "media", "media": _media(f.path, frame.w, frame.h, **f.kw)}
    return {"type": "solid", "color": rgba(f)}


class Element:
    """Base class. Methods that change an element return it, so calls chain."""

    def __init__(self, fill: Fill = "white", *, opacity: float = 1.0, z: float = 0, blend: str = "", parallax: float = 1.0):
        self.style: Dict[str, Any] = {"fill": _fill(fill)}
        self.x = self.y = 0.0
        self.scale_ = 1.0
        self.rotation = 0.0
        self.opacity = opacity
        self.z = z
        self.blend = blend
        self.parallax = parallax
        self.tracks: List[Dict[str, Any]] = []
        self.clips: List[List[float]] = []
        self.start: Optional[float] = None
        self.end: Optional[float] = None
        self.scene: Any = None
        self._exits: List[Dict[str, Any]] = []
        self._base: Optional[Dict[str, float]] = None

    # -- geometry -----------------------------------------------------------
    def box(self) -> Tuple[float, float, float, float]:
        """Unscaled local box (x0, y0, x1, y1) around the element's centre."""
        raise NotImplementedError

    @property
    def width(self) -> float:
        b = self.box()
        return (b[2] - b[0]) * self.scale_

    @property
    def height(self) -> float:
        b = self.box()
        return (b[3] - b[1]) * self.scale_

    @property
    def bounds(self) -> Tuple[float, float, float, float]:
        """Box on screen (x0, y0, x1, y1), ignoring rotation."""
        b = self.box()
        return tuple(o + v * self.scale_ for o, v in zip((self.x, self.y, self.x, self.y), b))  # type: ignore

    # -- state changes ------------------------------------------------------
    def _apply(self, changes: Dict[str, Any], t: float, d: float, ease: Any = "linear", part: Optional["Part"] = None) -> None:
        """Record a change over [t, t+d]; the one code path for setters and .animate."""
        unit = part.unit if part else "all"
        delays = part.delays() if part else None

        def add(p: str, a: float, b: float, **kw: Any) -> None:
            self.tracks.append(track(p, [(0, a, ease), (1, b)], t, d, unit, delays, **kw))

        st = part.state if part else self.__dict__
        for key, v in changes.items():
            if key in ("x", "y"):
                add(key, 0, v - st[key])
                st[key] = v
            elif key == "scale":
                add("scale", 1, v / st["scale_"])
                st["scale_"] = v
            elif key == "rotation":
                add("rot", 0, v - st["rotation"])
                st["rotation"] = v
            elif key == "opacity":
                # Opacity tracks multiply, so a new level retires the previous one.
                base = self._layer_opacity if part is None else 1.0
                for tr in self.tracks:
                    if tr.get("level") == (unit, tuple(part.idx) if part else None) and "until" not in tr:
                        tr["until"] = t
                add("opacity", st["opacity"] / base, v / base, pre=False, level=(unit, tuple(part.idx) if part else None))
                st["opacity"] = v
            elif key == "color":
                self.tracks.append(track("color", [(0, 0, ease), (1, 1)], t, d, unit, delays, to=rgba(v)))
            elif key == "weight":
                w0 = st.get("weight") or getattr(self, "weight", None) or 400
                add("weight", w0, v, pre=False)
                st["weight"] = v
            elif key == "tracking":
                add("tracking", 0, v - st.get("tracking", 0.0))
                st["tracking"] = v
            elif key == "blur":
                add("blur", 0, v - st.get("blur", 0.0))
                st["blur"] = v
            elif key in ("rot_x", "rot_y"):
                add(key, 0, v - st.get(key, 0.0))
                st[key] = v
            else:
                raise TypeError(
                    f"cannot animate {key!r}. Use x, y, scale, rotation, opacity, color, weight, tracking, blur, rot_x or rot_y"
                )

    _layer_opacity = 1.0

    def set(self, **changes: Any) -> "Element":
        """Change properties right now: ``el.set(x=100, color="red", scale=2)``."""
        if self.scene is not None:
            self._apply(changes, self.scene.time, 0.0)
        else:
            for k, v in changes.items():
                if k == "scale":
                    self.scale_ = v
                elif k in ("x", "y", "rotation", "opacity"):
                    setattr(self, k, float(v))
                elif k == "color":
                    self.style["fill"] = _fill(v)
                else:
                    self._apply({k: v}, 0.0, 0.0)
        return self

    def move_to(self, x: Union[float, Vec], y: Optional[float] = None) -> "Element":
        px, py = x if y is None else (x, y)  # type: ignore
        return self.set(x=px, y=py)

    def shift(self, dx: Union[float, Vec], dy: Optional[float] = None) -> "Element":
        a, b = dx if dy is None else (dx, dy)  # type: ignore
        return self.set(x=self.x + a, y=self.y + b)

    def scale(self, k: float) -> "Element":
        return self.set(scale=self.scale_ * k)

    def rotate(self, degrees: float) -> "Element":
        return self.set(rotation=self.rotation + degrees)

    def to_edge(self, direction: Vec, margin: float = 90) -> "Element":
        """Move against a frame edge or corner: ``to_edge(UP)``, ``to_edge((-1, 1))``."""
        b = self.box()
        k = self.scale_
        x, y = self.x, self.y
        if direction[0]:
            x = direction[0] * (frame.w / 2 - margin) - (b[2] if direction[0] > 0 else b[0]) * k
        if direction[1]:
            y = direction[1] * (frame.h / 2 - margin) - (b[3] if direction[1] > 0 else b[1]) * k
        return self.move_to(x, y)

    def next_to(self, other: Any, direction: Vec = DOWN, gap: float = 50) -> "Element":
        o = other.bounds
        b = self.box()
        k = self.scale_
        x, y = (o[0] + o[2]) / 2, (o[1] + o[3]) / 2
        if direction[0] > 0:
            x = o[2] + gap - b[0] * k
        elif direction[0] < 0:
            x = o[0] - gap - b[2] * k
        if direction[1] > 0:
            y = o[3] + gap - b[1] * k
        elif direction[1] < 0:
            y = o[1] - gap - b[3] * k
        return self.move_to(x, y)

    @property
    def animate(self) -> "Animate":
        """``self.play(el.animate.move_to(0, 200).set(color="red"))``"""
        return Animate(self)

    def shadow(self, dx: float = 0, dy: float = 12, blur: float = 24, color: ColorLike = (0, 0, 0, 0.45)) -> "Element":
        self.style["shadow"] = {"dx": dx, "dy": dy, "blur": blur, "color": rgba(color)}
        return self

    def glow(self, radius: float = 40, strength: float = 1.0, color: Optional[ColorLike] = None) -> "Element":
        self.style["glow"] = {"radius": radius, "strength": strength, "color": rgba(color) if color is not None else None}
        return self

    def outline(self, width: float = 6, color: ColorLike = "white", fill: Fill = "keep") -> "Element":
        """Stroke the edges. ``fill=None`` leaves only the outline."""
        self.style["stroke"] = {"width": width, "color": rgba(color)}
        if fill != "keep":
            self.style["fill"] = _fill(fill)
        return self

    def extrude(self, dx: float = 14, dy: float = 14, color: ColorLike = "#8b5cff") -> "Element":
        """Solid block depth behind the shape, like retro 3-D lettering."""
        self.style["extrude"] = {"dx": dx, "dy": dy, "color": rgba(color)}
        return self

    def echo(self, count: int = 5, dt: float = 0.03, decay: float = 0.55) -> "Element":
        """Ghost copies trail behind any movement."""
        self.style["echo"] = {"count": count, "dt": dt, "decay": decay}
        return self

    def copy(self) -> "Element":
        """An independent, not-yet-shown copy at the current position."""
        e = copy.copy(self)
        e.style = copy.deepcopy(self.style)
        e.tracks, e.clips, e._exits = [], [], []
        e.start = e.end = e.scene = e._base = None
        return e

    # -- export -------------------------------------------------------------
    def _kind(self) -> Dict[str, Any]:
        raise NotImplementedError

    def _freeze(self) -> None:
        """Remember the placement at first appearance; tracks are relative to it."""
        if self._base is None:
            self._base = {"x": self.x, "y": self.y, "s": self.scale_, "r": self.rotation, "o": self.opacity}
            self._layer_opacity = max(self.opacity, 1e-3)

    def _ir(self, end: float) -> Dict[str, Any]:
        b = self._base or {"x": self.x, "y": self.y, "s": self.scale_, "r": self.rotation, "o": self.opacity}
        return {
            "start": self.start or 0.0, "end": end if self.end is None else self.end, "kind": self._kind(),
            "pos": [b["x"], b["y"]], "scale": b["s"], "rot": b["r"], "opacity": b["o"], "parallax": self.parallax,
            "blend": self.blend, "style": self.style, "clips": self.clips,
            "tracks": sorted(self.tracks, key=lambda tr: tr["t"]),
        }


class Part:
    """Some chars, words or lines of a Text. Animate it like any element."""

    def __init__(self, text: "Text", unit: str, idx: Sequence[int]):
        self.text, self.unit, self.idx = text, unit, list(idx)
        key = (unit, tuple(self.idx))
        self.state = text._parts.setdefault(key, {"x": 0.0, "y": 0.0, "scale_": 1.0, "rotation": 0.0, "opacity": 1.0})

    def delays(self) -> List[Optional[float]]:
        s = set(self.idx)
        return [0.0 if i in s else None for i in range(self.text.count(self.unit))]

    @property
    def bounds(self) -> Tuple[float, float, float, float]:
        rs = [self.text.layout[self.unit + "s"][i] for i in self.idx]
        t = self.text
        k = t.scale_
        return (
            t.x + min(r[0] for r in rs) * k, t.y + min(r[1] for r in rs) * k,
            t.x + max(r[2] for r in rs) * k, t.y + max(r[3] for r in rs) * k,
        )

    def set(self, **changes: Any) -> "Part":
        t = self.text.scene.time if self.text.scene else 0.0
        self.text._apply(changes, t, 0.0, part=self)
        return self

    @property
    def animate(self) -> "Animate":
        return Animate(self)

    def __getitem__(self, i: Union[int, slice]) -> "Part":
        v = self.idx[i]
        return Part(self.text, self.unit, v if isinstance(v, list) else [v])

    def __len__(self) -> int:
        return len(self.idx)

    def __iter__(self) -> Iterable["Part"]:
        return (Part(self.text, self.unit, [i]) for i in self.idx)


class Text(Element):
    """Styled text. ``\\n`` starts a new line; ``max_width`` wraps.

    Text wider than the frame is shrunk to fit unless ``fit=False``.
    """

    def __init__(
        self,
        text: str,
        font: str = "Montserrat",
        size: float = 170,
        color: Fill = "white",
        *,
        weight: float = 800,
        italic: bool = False,
        spacing: float = 0,
        word_spacing: float = 0,
        line_height: float = 1.0,
        align: str = "center",
        max_width: Optional[float] = None,
        fit: bool = True,
        emoji: Optional[str] = None,
        **kw: Any,
    ):
        super().__init__(color, **kw)
        self.text = str(text)
        self.weight = weight
        a = {"left": 0.0, "center": 0.5, "right": 1.0}
        if align not in a:
            raise ValueError(f"align must be left, center or right, not {align!r}")
        self.spec: Dict[str, Any] = {
            "text": self.text, "font": str(font), "size": float(size), "weight": float(weight), "italic": italic,
            "spacing": float(spacing), "word_spacing": float(word_spacing), "line_height": float(line_height), "align": a[align], "max_width": max_width,
        }
        if emoji:
            self.spec["emoji"] = str(emoji)
        self._parts: Dict[Any, Dict[str, Any]] = {}
        self._layout: Optional[Dict[str, Any]] = None
        if fit:
            w = self.box()[2] - self.box()[0]
            limit = frame.w * 0.92
            if w > limit:
                k = limit / w
                self.spec["size"] *= k
                self.spec["spacing"] *= k
                self.spec["word_spacing"] *= k
                if max_width:
                    self.spec["max_width"] = max_width * k
                self._layout = None

    @property
    def size(self) -> float:
        return self.spec["size"]

    @property
    def layout(self) -> Dict[str, Any]:
        """Measured boxes for chars, words and lines."""
        if self._layout is None:
            self._layout = json.loads(_engine.layout(json.dumps(self.spec)))
        return self._layout

    def box(self) -> Tuple[float, float, float, float]:
        return tuple(self.layout["bbox"])  # type: ignore

    def count(self, unit: str) -> int:
        return 1 if unit == "all" else len(self.layout[unit + "s"])

    @property
    def chars(self) -> Part:
        return Part(self, "char", range(self.count("char")))

    @property
    def words(self) -> Part:
        return Part(self, "word", range(self.count("word")))

    @property
    def lines(self) -> Part:
        return Part(self, "line", range(self.count("line")))

    def find(self, phrase: str) -> Part:
        """The words matching ``phrase`` (case and punctuation are ignored)."""
        def norm(s: str) -> str:
            return "".join(c for c in s.lower() if c.isalnum()) or s

        want = [norm(w) for w in phrase.split()]
        have = [norm(w) for w in self.layout["word_text"]]
        for i in range(len(have) - len(want) + 1):
            if have[i : i + len(want)] == want:
                return Part(self, "word", range(i, i + len(want)))
        raise ValueError(f"{phrase!r} is not in the text {self.text!r}")

    def copy(self) -> "Text":
        e = super().copy()
        e.spec = dict(self.spec)  # type: ignore
        e._parts = {}  # type: ignore
        return e  # type: ignore

    def _kind(self) -> Dict[str, Any]:
        return {"type": "text", **self.spec}


class Counter(Text):
    """A number that can count: ``self.play(CountTo(counter, 1_000_000))``."""

    def __init__(self, value: float = 0, format: Union[str, Callable[[float], str]] = "{:,.0f}", **kw: Any):
        self.value = float(value)
        self.format = format if callable(format) else format.format
        super().__init__(self.format(self.value), **kw)
        self.frames: List[Tuple[float, str]] = [(-1.0, self.text)]

    def _kind(self) -> Dict[str, Any]:
        return {**super()._kind(), "frames": self.frames}


class Shape(Element):
    """A vector path. Commands: ("M", x, y), ("L", x, y), ("C", x1, y1, x2, y2, x, y), ("Z",)."""

    _OPS = {"M": 0, "L": 1, "C": 2, "Z": 3}

    def __init__(self, path: Sequence[Sequence[Any]], color: Fill = "white", *, stroke: Optional[float] = None, stroke_color: Optional[ColorLike] = None, **kw: Any):
        super().__init__(None if stroke and stroke_color is None else color, **kw)
        self.path = [[self._OPS[c[0]], *map(float, c[1:])] for c in path]
        if stroke:
            self.style["stroke"] = {"width": float(stroke), "color": rgba(stroke_color if stroke_color is not None else color)}  # type: ignore
        # Centre the path on its box so position means the same as for text.
        xs = [v for c in self.path for v in c[1::2]]
        ys = [v for c in self.path for v in c[2::2]]
        cx, cy = (min(xs) + max(xs)) / 2, (min(ys) + max(ys)) / 2
        self.path = [[c[0]] + [v - (cx if i % 2 == 0 else cy) for i, v in enumerate(c[1:])] for c in self.path]
        self._box = (min(xs) - cx, min(ys) - cy, max(xs) - cx, max(ys) - cy)
        self.x, self.y = cx, cy

    def box(self) -> Tuple[float, float, float, float]:
        return self._box

    def _kind(self) -> Dict[str, Any]:
        return {"type": "shape", "path": self.path}


def _round_rect(w: float, h: float, r: float) -> List[tuple]:
    r = min(r, w / 2, h / 2)
    x, y, k = w / 2, h / 2, r * 0.4477
    if r <= 0:
        return [("M", -x, -y), ("L", x, -y), ("L", x, y), ("L", -x, y), ("Z",)]
    return [
        ("M", -x + r, -y), ("L", x - r, -y), ("C", x - k, -y, x, -y + k, x, -y + r), ("L", x, y - r),
        ("C", x, y - k, x - k, y, x - r, y), ("L", -x + r, y), ("C", -x + k, y, -x, y - k, -x, y - r),
        ("L", -x, -y + r), ("C", -x, -y + k, -x + k, -y, -x + r, -y), ("Z",),
    ]


class Rect(Shape):
    def __init__(self, width: float = 400, height: float = 240, color: Fill = "white", *, radius: float = 0, **kw: Any):
        super().__init__(_round_rect(width, height, radius), color, **kw)


class Circle(Shape):
    def __init__(self, radius: float = 150, color: Fill = "white", **kw: Any):
        super().__init__(_round_rect(radius * 2, radius * 2, radius), color, **kw)


class Line(Shape):
    def __init__(self, start: Vec = (-300, 0), end: Vec = (300, 0), color: ColorLike = "white", *, stroke: float = 10, **kw: Any):
        super().__init__([("M", *start), ("L", *end)], color, stroke=stroke, **kw)


def _through(pts: List[Vec]) -> List[tuple]:
    """Smooth Catmull-Rom curve through points."""
    out: List[tuple] = [("M", *pts[0])]
    for i in range(len(pts) - 1):
        a, b, c, d = pts[max(i - 1, 0)], pts[i], pts[i + 1], pts[min(i + 2, len(pts) - 1)]
        out.append(("C", b[0] + (c[0] - a[0]) / 6, b[1] + (c[1] - a[1]) / 6, c[0] - (d[0] - b[0]) / 6, c[1] - (d[1] - b[1]) / 6, *c))
    return out


Target = Union[Element, Part]


class Underline(Shape):
    """Hand-drawn underline for a text or part of it. Animate with ``Draw``."""

    def __init__(self, target: Target, color: ColorLike = "yellow", *, stroke: float = 14, gap: float = 26, wobble: float = 1.0, seed: int = 1, **kw: Any):
        x0, _, x1, y1 = target.bounds
        r = random.Random(seed)
        n = 5
        pts = [(x0 - 8 + (x1 - x0 + 16) * i / n, y1 + gap + wobble * (r.uniform(-4, 4) - 7 * i / n)) for i in range(n + 1)]
        super().__init__(_through(pts), color, stroke=stroke, **kw)


class Strike(Shape):
    """Hand-drawn strike-through."""

    def __init__(self, target: Target, color: ColorLike = "red", *, stroke: float = 14, wobble: float = 1.0, seed: int = 2, **kw: Any):
        x0, y0, x1, y1 = target.bounds
        r = random.Random(seed)
        ym = y0 + (y1 - y0) * 0.55
        pts = [(x0 - 20 + (x1 - x0 + 40) * i / 4, ym + wobble * (r.uniform(-5, 5) + 12 - 6 * i)) for i in range(5)]
        super().__init__(_through(pts), color, stroke=stroke, **kw)


class Scribble(Shape):
    """Hand-drawn loop around a target, going round ``loops`` times."""

    def __init__(self, target: Target, color: ColorLike = "red", *, stroke: float = 10, pad: float = 44, loops: float = 1.15, wobble: float = 1.0, seed: int = 3, **kw: Any):
        x0, y0, x1, y1 = target.bounds
        r = random.Random(seed)
        cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
        rx, ry = (x1 - x0) / 2 * 1.06 + pad, (y1 - y0) / 2 * 1.15 + pad
        n = int(16 * loops)
        pts = []
        for i in range(n + 1):
            a = -2.3 - math.tau * loops * i / n
            k = 1 + wobble * (0.05 * i / n + r.uniform(-0.012, 0.012))
            pts.append((cx + rx * k * math.cos(a), cy + ry * k * math.sin(a)))
        super().__init__(_through(pts), color, stroke=stroke, **kw)


class Highlight(Shape):
    """Marker block behind a target. Add it before the text, or keep ``z=-1``."""

    def __init__(self, target: Target, color: ColorLike = "yellow", *, pad: float = 18, radius: float = 10, z: float = -1, **kw: Any):
        x0, y0, x1, y1 = target.bounds
        p = [tuple(c) for c in _round_rect(x1 - x0 + pad * 2, (y1 - y0) + pad * 2, radius)]
        super().__init__(p, color, z=z, **kw)
        self.x, self.y = (x0 + x1) / 2, (y0 + y1) / 2


class Media(Element):
    """A photo or video as an element (for a full background see backgrounds)."""

    def __init__(self, path: Union[str, Path], width: float = 800, height: Optional[float] = None, *, radius: float = 0, contain: bool = False, dim: float = 0, blur: float = 0, grayscale: float = 0, tint: Optional[ColorLike] = None, offset: float = 0, speed: float = 1, loop: bool = True, **kw: Any):
        super().__init__(None, **kw)
        h = height if height is not None else width * 9 / 16
        self.media = _media(path, width, h, radius=radius, contain=contain, dim=dim, blur=blur, grayscale=grayscale, tint=tint, offset=offset, speed=speed, looped=loop)

    def box(self) -> Tuple[float, float, float, float]:
        w, h = self.media["w"], self.media["h"]
        return (-w / 2, -h / 2, w / 2, h / 2)

    def _kind(self) -> Dict[str, Any]:
        return {"type": "media", **self.media}


class Group:
    """Several elements treated as one."""

    def __init__(self, *items: Any):
        self.items: List[Any] = list(items)

    def __iter__(self) -> Any:
        return iter(self.items)

    def __getitem__(self, i: int) -> Any:
        return self.items[i]

    def __len__(self) -> int:
        return len(self.items)

    @property
    def bounds(self) -> Tuple[float, float, float, float]:
        b = [i.bounds for i in self.items]
        return (min(x[0] for x in b), min(x[1] for x in b), max(x[2] for x in b), max(x[3] for x in b))

    def _center(self) -> Vec:
        b = self.bounds
        return ((b[0] + b[2]) / 2, (b[1] + b[3]) / 2)

    def arrange(self, direction: Vec = DOWN, gap: float = 50, center: bool = True) -> "Group":
        """Line the items up one after another."""
        for a, b in zip(self.items, self.items[1:]):
            b.next_to(a, direction, gap)
        return self.move_to(0, 0) if center else self

    def shift(self, dx: Union[float, Vec], dy: Optional[float] = None) -> "Group":
        for i in self.items:
            i.shift(dx, dy)
        return self

    def move_to(self, x: Union[float, Vec], y: Optional[float] = None) -> "Group":
        px, py = x if y is None else (x, y)  # type: ignore
        c = self._center()
        return self.shift(px - c[0], py - c[1])

    def scale(self, k: float) -> "Group":
        cx, cy = self._center()
        for i in self.items:
            i.set(x=cx + (i.x - cx) * k, y=cy + (i.y - cy) * k, scale=i.scale_ * k)
        return self

    def next_to(self, other: Any, direction: Vec = DOWN, gap: float = 50) -> "Group":
        o, b = other.bounds, self.bounds
        cx, cy = (o[0] + o[2]) / 2, (o[1] + o[3]) / 2
        w, h = (b[2] - b[0]) / 2, (b[3] - b[1]) / 2
        cx += direction[0] * ((o[2] - o[0]) / 2 + gap + w)
        cy += direction[1] * ((o[3] - o[1]) / 2 + gap + h)
        return self.move_to(cx, cy)

    def set(self, **kw: Any) -> "Group":
        for i in self.items:
            i.set(**kw)
        return self

    @property
    def animate(self) -> "Animate":
        return Animate(self)


from .animations import Animate  # noqa: E402  (circular by design)

__all__ = [
    "Element", "Text", "Counter", "Shape", "Rect", "Circle", "Line", "Underline", "Strike", "Scribble", "Highlight",
    "Media", "Group", "Part", "Gradient", "MediaFill", "UP", "DOWN", "LEFT", "RIGHT", "CENTER", "alpha",
]
