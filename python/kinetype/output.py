"""Encoder settings and still images."""
from __future__ import annotations

import json
import struct
import subprocess
import sys
import zlib
from functools import lru_cache
from pathlib import Path
from typing import Any, List, Optional, Tuple

from . import _engine
from ._core import FFMPEG


@lru_cache(None)
def _encoders() -> str:
    return subprocess.run([FFMPEG, "-hide_banner", "-encoders"], capture_output=True, text=True, encoding="utf-8", errors="replace").stdout


def has_audio(path: str) -> bool:
    return "Audio:" in subprocess.run([FFMPEG, "-hide_banner", "-i", path], capture_output=True, text=True, encoding="utf-8", errors="replace").stderr


def encoder_args(ext: str, transparent: bool, encoder: str, crf: int, audio: bool, fps: float) -> Tuple[List[str], bool]:
    """ffmpeg output arguments and whether frames are piped as RGBA."""
    if encoder not in ("auto", "software", "hardware"):
        raise ValueError("encoder must be auto, software or hardware")
    aac = ["-c:a", "aac", "-b:a", "256k"] if audio else []
    if ext in (".mp4", ".m4v", ".mkv") or (ext == ".mov" and not transparent):
        if transparent:
            raise ValueError("MP4 cannot store transparency. Use .mov, .webm or .png")
        tags = ["-pix_fmt", "yuv420p", "-color_primaries", "bt709", "-color_trc", "bt709", "-colorspace", "bt709", "-color_range", "tv"]
        fast = ["-movflags", "+faststart"] if ext != ".mkv" else []
        if encoder == "hardware":
            for name, opts in (("h264_videotoolbox", ["-q:v", "70"]), ("h264_nvenc", ["-cq", str(crf + 2)]), ("h264_qsv", ["-global_quality", str(crf + 2)])):
                if name in _encoders() and (name != "h264_videotoolbox" or sys.platform == "darwin"):
                    return ["-c:v", name, *opts, *tags, *fast, *aac], False
        return ["-c:v", "libx264", "-preset", "veryfast", "-crf", str(crf), *tags, *fast, *aac], False
    if ext == ".mov":
        return ["-c:v", "prores_ks", "-profile:v", "4444", "-pix_fmt", "yuva444p10le", "-vendor", "apl0", *(["-c:a", "pcm_s16le"] if audio else [])], True
    if ext == ".webm":
        return ["-c:v", "libvpx-vp9", "-crf", str(crf + 8), "-b:v", "0", "-deadline", "realtime", "-cpu-used", "5", "-row-mt", "1",
                "-pix_fmt", "yuva420p" if transparent else "yuv420p", *(["-c:a", "libopus", "-b:a", "192k"] if audio else [])], transparent
    if ext == ".gif":
        return ["-filter_complex", "split[a][b];[a]palettegen=stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=4", "-loop", "0"], True
    if ext == ".png":
        return ["-c:v", "png"], True
    raise ValueError(f"unsupported output type {ext!r}. Use .mp4, .mov, .webm, .mkv, .gif, .png or .wav")


def write_png(path: Path, w: int, h: int, rgba: bytes) -> None:
    raw = b"".join(b"\0" + rgba[y * w * 4 : (y + 1) * w * 4] for y in range(h))

    def chunk(k: bytes, d: bytes) -> bytes:
        return struct.pack(">I", len(d)) + k + d + struct.pack(">I", zlib.crc32(k + d))

    path.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(raw, 4)) + chunk(b"IEND", b""))


def contact_sheet(scene: Any, out: Path, count: int, cols: int, width: int, start: float, end: Optional[float]) -> Path:
    from .scene import Scene

    scene.build()
    end = scene.duration - 1 / 60 if end is None else end
    ts = [start + (end - start) * i / max(count - 1, 1) for i in range(count)]
    a, b = scene._aspect()
    tw = width // cols // 2 * 2
    th = round(tw * b / a) // 2 * 2
    fr = _engine.frames(json.dumps(scene.timeline(tw, th, scene.fps)), ts)
    rows = -(-count // cols)
    sheet = bytearray(b"\x18\x18\x1c\xff" * (tw * cols * th * rows))
    stride = tw * cols * 4
    for i, (w, h, px) in enumerate(fr):
        ox, oy = i % cols * tw, i // cols * th
        for y in range(h - 1):
            o = (oy + y) * stride + ox * 4
            sheet[o : o + (w - 1) * 4] = px[y * w * 4 : (y + 1) * w * 4 - 4]
    # Time stamps are drawn by the engine itself, so there is no extra dependency.
    from .elements import Rect, Text

    class Labels(Scene):
        aspect = (tw * cols, th * rows)
        background = None

        def construct(self) -> None:
            k = 1080 / min(tw * cols, th * rows)
            size = 13 * k
            for i, t in enumerate(ts):
                x = (i % cols * tw - tw * cols / 2 + 28) * k
                y = (i // cols * th - th * rows / 2 + 14) * k
                self.add(Rect(48 * k, 18 * k, (0, 0, 0, 0.65)).move_to(x, y), Text(f"{t:.2f}", "JetBrains Mono", size, "white", weight=600, fit=False).move_to(x, y))
            self.wait(0.1)

    from ._core import frame

    keep = (frame.w, frame.h)
    lab = Labels()
    w, h = tw * cols, th * rows
    _, _, px = _engine.frames(json.dumps(lab.timeline(w, h, 30)), [0.0])[0]
    frame.w, frame.h = keep
    for i in range(3, len(px), 4):
        al = px[i]
        if al:
            for c in range(i - 3, i):
                sheet[c] = (px[c] * al + sheet[c] * (255 - al)) // 255
    out.parent.mkdir(parents=True, exist_ok=True)
    write_png(out, w, h, bytes(sheet))
    return out
