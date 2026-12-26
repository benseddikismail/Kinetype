"""Shared plumbing: engine set-up, frame context, tracks."""
from __future__ import annotations

import os
import shutil
from pathlib import Path
from typing import Any, Dict, List, Optional, Sequence, Tuple

from . import _engine

Vec = Tuple[float, float]
# Screen directions. The y axis points down, as in every video editor and CSS.
UP: Vec = (0.0, -1.0)
DOWN: Vec = (0.0, 1.0)
LEFT: Vec = (-1.0, 0.0)
RIGHT: Vec = (1.0, 0.0)
CENTER: Vec = (0.0, 0.0)

AUTO: Any = type("Auto", (), {"__repr__": lambda s: "AUTO"})()


def find_ffmpeg() -> str:
    p = os.environ.get("KINETYPE_FFMPEG")
    if p:
        return p
    try:
        import imageio_ffmpeg

        return imageio_ffmpeg.get_ffmpeg_exe()
    except Exception:
        return shutil.which("ffmpeg") or "ffmpeg"


FFMPEG = find_ffmpeg()
_engine.init(str(Path(__file__).parent / "fonts"), FFMPEG)


class Frame:
    """Size of the scene being built, in design units (short side = 1080)."""

    w: float = 1920.0
    h: float = 1080.0


frame = Frame()


def set_frame(width: int, height: int) -> None:
    k = 1080 / min(width, height)
    frame.w, frame.h = width * k, height * k


def track(
    prop: str,
    keys: Sequence[tuple],
    t: float,
    d: float,
    unit: str = "all",
    delays: Optional[List[Optional[float]]] = None,
    **extra: Any,
) -> Dict[str, Any]:
    """Low-level animation track. ``keys`` are (position 0..1, value[, ease])."""
    k = [(float(a[0]), float(a[1]), a[2] if len(a) > 2 else "linear") for a in keys]
    tr: Dict[str, Any] = {"p": prop, "u": unit, "t": float(t), "d": float(max(d, 0.0)), "k": k}
    if delays is not None:
        tr["delays"] = delays
    tr.update({a: b for a, b in extra.items() if b is not None})
    return tr
