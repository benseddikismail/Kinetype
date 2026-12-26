"""Backgrounds: plain colours, generated scenes, or your own photos and videos.

A plain string also works: ``background = "#101014"`` or ``background = "clip.mp4"``.
"""
from __future__ import annotations

from pathlib import Path
from typing import Any, Dict, Optional, Union

from ._core import frame
from .colors import NAMES, ColorLike, rgba
from .elements import VIDEO_EXT, Element, _media


class Background(Element):
    name = "solid"

    def __init__(self, *colors: ColorLike, angle: float = 0, amount: float = 1, speed: float = 1, size: float = 1, seed: int = 0):
        super().__init__(None, parallax=0.0)
        self.bg = {"name": self.name, "colors": [rgba(c) for c in colors], "angle": angle, "amount": amount, "speed": speed, "size": size, "seed": seed}

    def box(self) -> Any:
        return (-frame.w / 2, -frame.h / 2, frame.w / 2, frame.h / 2)

    def _kind(self) -> Dict[str, Any]:
        return {"type": "bg", **self.bg}


class Solid(Background):
    """One flat colour."""

    def __init__(self, color: ColorLike = "black"):
        super().__init__(color)


class GradientBg(Background):
    """Linear gradient; turns slowly when ``speed`` > 0."""

    name = "gradient"

    def __init__(self, *colors: ColorLike, angle: float = 60, speed: float = 0):
        super().__init__(*(colors or ("#2b1055", "#7597de")), angle=angle, speed=speed)


class Radial(Background):
    """Glow from the centre outwards."""

    name = "radial"

    def __init__(self, *colors: ColorLike, size: float = 1):
        super().__init__(*(colors or ("#2a2a3a", "#08080c")), size=size)


class Dust(Background):
    """Dark stage with drifting motes, the classic stomp backdrop."""

    name = "dust"

    def __init__(self, color: ColorLike = "#050507", glow: ColorLike = "#1b1a1f", dust: ColorLike = "#ffffff", *, amount: float = 1, speed: float = 1, size: float = 1, seed: int = 0):
        super().__init__(color, glow, dust, amount=amount, speed=speed, size=size, seed=seed)


class Aurora(Background):
    """Soft colour clouds that drift into each other."""

    name = "aurora"

    def __init__(self, *colors: ColorLike, amount: float = 1, speed: float = 1, size: float = 1, seed: int = 0):
        super().__init__(*(colors or ("#0b0620", "#5b2bff", "#ff3d9a", "#19c8ff")), amount=amount, speed=speed, size=size, seed=seed)


class Grid(Background):
    """Scrolling technical grid."""

    name = "grid"

    def __init__(self, color: ColorLike = "#0a0d14", line: ColorLike = "#2a3a5c", *, speed: float = 1, size: float = 1, amount: float = 1):
        super().__init__(color, line, speed=speed, size=size, amount=amount)


class Dots(Background):
    """Halftone dots with a travelling swell."""

    name = "dots"

    def __init__(self, color: ColorLike = "#ffd60a", dot: ColorLike = "#ff8a00", *, speed: float = 1, size: float = 1, amount: float = 1):
        super().__init__(color, dot, speed=speed, size=size, amount=amount)


class Rays(Background):
    """Rotating sunburst."""

    name = "rays"

    def __init__(self, color: ColorLike = "#ff3b30", ray: ColorLike = "#ff5a3c", *, speed: float = 1, rays: float = 1, amount: float = 1):
        super().__init__(color, ray, speed=speed, size=rays, amount=amount)


class Paper(Background):
    """Textured paper, optionally ruled. Made for handwriting."""

    name = "paper"

    def __init__(self, color: ColorLike = "#f4efe2", *, lines: Optional[ColorLike] = None, amount: float = 1, size: float = 1):
        super().__init__(color, lines if lines is not None else (0, 0, 0, 0), amount=amount, size=size)


class MediaBg(Element):
    """Full-frame photo or video. ``zoom`` adds a slow push-in (Ken Burns)."""

    def __init__(self, path: Union[str, Path], *, dim: float = 0.0, blur: float = 0, grayscale: float = 0, tint: Optional[ColorLike] = None,
                 zoom: float = 0.06, offset: float = 0, speed: float = 1, loop: bool = True):
        # Slightly oversized so camera shake never reveals an edge.
        super().__init__(None, parallax=0.3)
        self.media = _media(path, round(frame.w * 1.04), round(frame.h * 1.04), dim=dim, blur=blur, grayscale=grayscale, tint=tint, offset=offset, speed=speed, looped=loop)
        self.zoom = zoom

    def box(self) -> Any:
        return (-frame.w / 2, -frame.h / 2, frame.w / 2, frame.h / 2)

    def _kind(self) -> Dict[str, Any]:
        return {"type": "media", **self.media}


def as_background(b: Any) -> Optional[Element]:
    """Accept a Background, a colour, or a path to a photo or video."""
    if b is None:
        return None
    if isinstance(b, Element):
        return b
    if isinstance(b, Path):
        return MediaBg(b)
    if isinstance(b, str) and not b.startswith("#") and b.lower() not in NAMES:
        if Path(b).expanduser().is_file() or Path(b).suffix.lower() in VIDEO_EXT | {".png", ".jpg", ".jpeg", ".webp", ".bmp", ".tif", ".tiff"}:
            return MediaBg(b)
    return Solid(b)


BACKGROUNDS = [Solid, GradientBg, Radial, Dust, Aurora, Grid, Dots, Rays, Paper, MediaBg]
__all__ = [b.__name__ for b in BACKGROUNDS]
