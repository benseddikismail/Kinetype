"""Automatic review of a scene: the mistakes a careful editor would catch.

``kinetype check video.py`` prints them; ``Scene.check()`` returns them.
"""
from __future__ import annotations

import json
from dataclasses import asdict, dataclass
from typing import Any, Dict, List, Tuple

from . import _engine

STEP = 0.1


@dataclass
class Issue:
    """One finding. ``level`` is "problem" or "hint"."""

    level: str
    rule: str
    time: float
    message: str
    fix: str

    def __str__(self) -> str:
        return f"{self.time:6.2f}s  {self.level:<7}  {self.message}\n                  -> {self.fix}"


def _lum(r: float, g: float, b: float) -> float:
    f = lambda c: c / 12.92 if c <= 0.03928 else ((c + 0.055) / 1.055) ** 2.4
    return 0.2126 * f(r / 255) + 0.7152 * f(g / 255) + 0.0722 * f(b / 255)


def _contrast(a: float, b: float) -> float:
    return (max(a, b) + 0.05) / (min(a, b) + 0.05)


def check(scene: Any) -> List[Issue]:
    """Look for cut-off, overlapping, unreadable or too brief text, long empty
    stretches and flashing that can harm photosensitive viewers."""
    scene.build()
    w, h = scene._size("low", None)
    data = json.dumps(scene.timeline(w, h, 30))
    dur = scene.duration
    times = [i * STEP for i in range(int(dur / STEP) + 1)]
    rows = json.loads(_engine.inspect(data, times))
    fw, fh = scene.width / 2, scene.height / 2
    out: List[Issue] = []
    short = lambda s: repr(s if len(s) < 32 else s[:29] + "...")

    # Follow each text through time.
    seen: Dict[int, List[Tuple[int, str, List[float], float]]] = {}
    for k, row in enumerate(rows):
        for i, text, box, op, _ in row:
            if text.strip():
                seen.setdefault(i, []).append((k, text, box, op))

    still: Dict[int, List[int]] = {}
    for i, v in seen.items():
        rest = []
        for a, b in zip(v, v[1:]):
            moved = max(abs(p - q) for p, q in zip(a[2], b[2]))
            if b[0] == a[0] + 1 and moved < 14 and min(a[3], b[3]) > 0.85:
                rest.append(b[0])
        still[i] = rest
        text = max((x[1] for x in v), key=len)
        at = {x[0]: x for x in v}
        words = len(text.split())
        # Judge the pose that is held longest: letters may start outside the frame.
        poses: Dict[Any, List[int]] = {}
        for k in rest:
            poses.setdefault(tuple(round(q / 25) for q in at[k][2]), []).append(k)
        for k in max(poses.values(), key=len)[:1] if poses else []:
            x0, y0, x1, y1 = at[k][2]
            inside = max(0.0, min(x1, fw) - max(x0, -fw)) * max(0.0, min(y1, fh) - max(y0, -fh))
            area = max((x1 - x0) * (y1 - y0), 1)
            over = max(x1 - fw, -fw - x0, y1 - fh, -fh - y0)
            if over > 6 and inside > area * 0.25:
                side = "right" if over == x1 - fw else "left" if over == -fw - x0 else "bottom" if over == y1 - fh else "top"
                out.append(Issue("problem", "cut-off", k * STEP, f"{short(text)} is cut off at the {side} by {over:.0f} units", "Use a smaller size, max_width=..., or move it inwards"))
        visible = sum(1 for x in v if x[3] > 0.5) * STEP
        need = max(0.2, words * 0.13)
        if visible < need:
            out.append(Issue("problem", "too-brief", v[0][0] * STEP, f"{short(text)} shows for {visible:.1f}s; {words} words need about {max(need, words * 0.22):.1f}s", "Add self.wait(...) after it, or use fewer words"))

    # Pairs that sit on top of each other.
    ids = sorted(seen)
    for n, i in enumerate(ids):
        for j in ids[n + 1:]:
            common = sorted(set(still[i]) & set(still[j]))
            if len(common) < 3:
                continue
            k = common[len(common) // 2]
            a, b = next(x for x in seen[i] if x[0] == k), next(x for x in seen[j] if x[0] == k)
            ox = min(a[2][2], b[2][2]) - max(a[2][0], b[2][0])
            oy = min(a[2][3], b[2][3]) - max(a[2][1], b[2][1])
            small = min((q[2][2] - q[2][0]) * (q[2][3] - q[2][1]) for q in (a, b))
            if ox > 0 and oy > 0 and ox * oy > 0.12 * small and a[1] != b[1]:
                out.append(Issue("problem", "overlap", common[0] * STEP, f"{short(a[1])} and {short(b[1])} overlap", "Use Group(a, b).arrange(DOWN), next_to(), or remove the first with an exit"))

    # Contrast, measured in the finished picture.
    probe = [(i, r[len(r) // 2]) for i, r in still.items() if r][:60]
    frames = _engine.frames(data, [k * STEP for _, k in probe]) if probe else []
    for (i, k), (pw, ph, px) in zip(probe, frames):
        x = next(q for q in seen[i] if q[0] == k)
        s = min(pw, ph) / 1080
        x0, y0, x1, y1 = (int(max(0, min(v * s + half, lim - 1))) for v, half, lim in zip(x[2], (pw / 2, ph / 2) * 2, (pw, ph) * 2))
        if x1 - x0 < 4 or y1 - y0 < 4:
            continue
        lum = lambda a, b: _lum(*px[(b * pw + a) * 4 : (b * pw + a) * 4 + 3])
        m = 5
        ring = [lum(a, b) for b in (max(y0 - m, 0), min(y1 + m, ph - 1)) for a in range(x0, x1, 3)] + [lum(a, b) for a in (max(x0 - m, 0), min(x1 + m, pw - 1)) for b in range(y0, y1, 3)]
        bg = sorted(ring)[len(ring) // 2]
        ink = sorted(_contrast(lum(a, b), bg) for b in range(y0, y1, 2) for a in range(x0, x1, 2))
        best = ink[int(len(ink) * 0.95)]
        if best < 2.2:
            out.append(Issue("problem", "contrast", k * STEP, f"{short(x[1])} is hard to read: contrast {best:.1f}:1", "Change the colour, dim the background, or add .outline() or .shadow()"))

    # Stretches with nothing on screen.
    if seen:
        run = 0
        for k in range(len(rows) + 1):
            if k < len(rows) and not any(r[3] > 0.05 for r in rows[k]):
                run += 1
                continue
            if run * STEP > 1.6:
                out.append(Issue("hint", "empty", (k - run) * STEP, f"no text for {run * STEP:.1f}s", "Shorten the wait or overlap animations with play(..., overlap=0.3)"))
            run = 0

    # Flashes: more than three a second can trigger seizures (WCAG 2.3.1).
    fl = sorted([p["t"] for p in scene._post if p["kind"] in ("flash", "invert") and p["d"]] + [t["t"] for t in scene._transitions if t["kind"] == "flash"])
    for a, b in zip(fl, fl[3:]):
        if b - a < 1.0:
            out.append(Issue("problem", "flashing", a, "more than three flashes within a second can harm photosensitive viewers", "Space the flashes out or lower their amount"))
            break

    if scene.height > scene.width:  # apps cover the bottom of vertical video
        for i, r in still.items():
            low = [x for x in seen[i] if x[0] in set(r) and x[2][3] > fh - scene.height * 0.16]
            if low:
                out.append(Issue("hint", "safe-area", low[0][0] * STEP, f"{short(low[0][1])} sits where TikTok, Reels and Shorts put captions and buttons", "Keep text above the lowest 16% of the frame"))
    return sorted(out, key=lambda i: i.time)


def as_json(issues: List[Issue]) -> str:
    return json.dumps([asdict(i) for i in issues], indent=1)


__all__ = ["Issue", "check"]
