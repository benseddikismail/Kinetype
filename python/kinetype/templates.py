"""Ready-made scenes: give them words, get a finished video.

    Stomp("Hey! This is *fast* typography.").render("stomp.mp4")
"""
from __future__ import annotations

import json
import math
import random
import re
from pathlib import Path
from typing import Any, Dict, List, Optional, Sequence, Tuple, Union

from ._core import DOWN, frame
from .animations import BlurOut, Draw, PopIn, RiseIn, SinkOut, SlamIn, StretchIn, TypeOn, Write
from .backgrounds import Aurora, Dust, MediaBg, Paper, Solid
from .colors import ColorLike, luminance
from .effects import Chroma, Grain, Shake, Vignette
from .elements import Group, Highlight, Line, Text, Underline
from .scene import Scene


class Stomp(Scene):
    """One word per hit, locked to a beat.

    Each line of ``script`` is a phrase. ``*word*`` makes a word big and flips
    the background. ``media`` photos or videos flash up behind some words.
    """

    look = (Vignette(0.45), Grain(0.25))

    def __init__(self, script: str, *, font: str = "Montserrat", accent: ColorLike = "white", media: Sequence[Union[str, Path]] = (), music: Union[str, Path, None] = None,
                 drums: Optional[str] = "stomp", seed: int = 1, **kw: Any):
        super().__init__(**kw)
        self.script, self.font, self.accent, self.media, self.track, self.pattern, self.seed = script, font, accent, list(media), music, drums, seed

    def construct(self) -> None:
        if self.track:
            self.music(self.track)
        elif self.pattern and self.volume > 0:
            self.drums(self.pattern)
        r = random.Random(self.seed)
        media = list(self.media)
        phrases = [p.split() for p in self.script.splitlines() if p.strip()]
        if not phrases:
            raise ValueError("Stomp needs some text")
        dark = Dust(seed=self.seed)
        self.set_background(dark)
        lit = False
        half = self.beat / 2
        modes = ["slam", "build", "type", "slam", "stretch"]
        for pi, words in enumerate(phrases):
            mode = "slam" if pi == 0 else r.choice([m for m in modes if m != "build" or 2 <= len(words) <= 5])
            if mode == "build" and not any(w.startswith("*") for w in words):
                self._build(words, half)
                self.to_beat(1)
                self.clear()
                continue
            for wi, raw in enumerate(words):
                big = raw.startswith("*")
                word = raw.replace("*", "")
                last = wi == len(words) - 1
                hold = half * (2 if big or last or len(word) > 7 else 1)
                shown = media and big and pi % 2 == 1
                if shown:
                    self.set_background(MediaBg(media.pop(0), dim=0.35, zoom=0.15))
                    lit = False
                elif big:
                    self.set_background(Solid(self.accent))
                    lit = luminance(self.accent) > 0.5
                elif wi == 0 or lit or self._bg is not dark:
                    self.set_background(dark)
                    lit = False
                t = Text(word.upper() if big else word, self.font, 300 if big else 190, "ink" if lit else "white", weight=900 if big else 800)
                end = self.time + hold
                if last:  # hold until the next beat so no hit lands on an empty frame
                    n = (end - self._beat_start) / self.beat
                    end = self._beat_start + math.ceil(n - 1e-3) * self.beat
                if big:
                    self.fx(Shake(0.9, 0.35), Chroma(0.8, 0.2))
                    self.play(SlamIn(t, min(0.3, hold), scale=6, sound="impact"))
                elif mode == "type" and len(word) > 3 and hold > half:
                    self.play(TypeOn(t, hold * 0.55, cursor=False, sound="key"))
                elif mode == "stretch":
                    self.play(StretchIn(t, min(0.35, hold), sound="hit"))
                else:
                    self.play(SlamIn(t, min(0.26, hold)))
                self.wait_until(end)
                self.remove(t)
            self.to_beat(1)
        self.set_background(dark)
        self.wait(self.beat)

    def _build(self, words: List[str], half: float) -> None:
        """Words join a line; the line re-centres as it grows."""
        full = Text(" ".join(words), self.font, 170)
        x0 = [w[0] for w in full.layout["words"]]
        x1 = [w[2] for w in full.layout["words"]]
        ws = [Text(w, self.font, full.size, fit=False) for w in words]
        for i, w in enumerate(ws):
            c = (x0[0] + x1[i]) / 2
            for j, v in enumerate(ws[: i + 1]):
                x = (x0[j] + x1[j]) / 2 - c
                if j == i:
                    v.x = x
                else:
                    self.play(v.animate.move_to(x, 0).timing(0.18), overlap=0.18)
            end = self.time + half * (1 if i < len(ws) - 1 else 2)
            self.play(SlamIn(w, min(0.24, half), scale=3, drift=0))
            self.wait_until(end)


class HandwrittenNote(Scene):
    """Lines written by hand on paper. ``_word_`` gets underlined."""

    background = Paper()
    look = (Vignette(0.3),)

    def __init__(self, text: str, *, font: str = "Caveat", color: ColorLike = "#1d2a5b", tool: str = "pencil", size: float = 190, speed: float = 1.0, accent: ColorLike = "#e0352b", **kw: Any):
        super().__init__(**kw)
        self.text, self.font, self.color, self.tool, self.size, self.speed, self.accent = text, font, color, tool, size, speed, accent

    def construct(self) -> None:
        marked = re.findall(r"_([^_\s][^_]*)_", self.text)
        t = Text(re.sub(r"_([^_\s][^_]*)_", r"\1", self.text), self.font, self.size, self.color, weight=600, max_width=frame.w * 0.84, line_height=0.95)
        if t.height > frame.h * 0.85:
            t.scale(frame.h * 0.85 / t.height)
        self.wait(0.4)
        self.play(Write(t, tool=self.tool, speed=self.speed))
        for i, m in enumerate(marked):
            self.wait(0.15)
            self.play(Draw(Underline(t.find(m), self.accent, stroke=9, gap=20, seed=i + 1), 0.35))
        self.wait(1.4)


class Quote(Scene):
    """An elegant quote with its author."""

    background = Aurora()
    look = (Grain(0.3), Vignette(0.4))

    def __init__(self, text: str, author: str = "", *, font: str = "Playfair Display", color: ColorLike = "white", **kw: Any):
        super().__init__(**kw)
        self.text, self.author, self.font, self.color = text, author, font, color

    def construct(self) -> None:
        q = Text(self.text, self.font, 120, self.color, weight=600, max_width=frame.w * 0.78, line_height=0.98)
        if q.height > frame.h * 0.62:
            q.scale(frame.h * 0.62 / q.height)
        items = [q]
        if self.author:
            items.append(Text(self.author, "Inter", 40, self.color, weight=500, spacing=4))
        Group(*items).arrange(DOWN, 110)
        self.wait(0.3)
        n = q.count("word")
        self.play(RiseIn(q, 0.7 + 0.09 * n, stagger=0.16))
        if self.author:
            bar = Line((-60, 0), (60, 0), self.color, stroke=4).next_to(q, DOWN, 58)
            self.play(Draw(bar, 0.4, sound=None), RiseIn(items[1], 0.7, delay=0.15, sound=None))
        self.wait(1.2 + n * 0.12)
        self.play(BlurOut(q, 0.7), *([SinkOut(items[1], 0.4)] if self.author else []))


Word = Tuple[float, float, str]


class Captions(Scene):
    """Word-timed captions, over your video or as a transparent overlay.

    ``words`` is a list of (start, end, word). See :func:`captions_from_srt` and
    :func:`captions_from_whisper`. Styles: "pop" (active word jumps and changes
    colour), "box" (active word on a block), "word" (one big word at a time).
    """

    aspect = "9:16"
    background = "black"
    sfx_volume = 0.5

    def __init__(self, words: Sequence[Word], *, video: Union[str, Path, None] = None, style: str = "pop", font: str = "Montserrat", size: float = 104, color: ColorLike = "white",
                 highlight: ColorLike = "yellow", y: float = 330, max_words: int = 4, uppercase: bool = True, sounds: bool = False, **kw: Any):
        super().__init__(**kw)
        if style not in ("pop", "box", "word"):
            raise ValueError("style must be pop, box or word")
        self.words = sorted((float(a), float(b), str(w).strip()) for a, b, w in words if str(w).strip())
        if not self.words:
            raise ValueError("Captions needs at least one word")
        self.video, self.style, self.font, self.size, self.color, self.highlight = video, style, font, size, color, highlight
        self.y, self.max_words, self.uppercase, self.sounds = y, 1 if style == "word" else max_words, uppercase, sounds

    def _chunks(self) -> List[List[Word]]:
        out: List[List[Word]] = [[]]
        for w in self.words:
            c = out[-1]
            if c and (len(c) >= self.max_words or w[0] - c[-1][1] > 0.6 or c[-1][2][-1] in ".!?"):
                out.append([])
            out[-1].append(w)
        return out

    def construct(self) -> None:
        if self.video:
            self.set_background(MediaBg(self.video, zoom=0, loop=False))
            self._cues.append({"sound": "file", "src": str(Path(self.video).resolve()), "t": 0.0, "gain": 1.0, "to_end": True, "optional": True})
        chunks = self._chunks()
        for i, ch in enumerate(chunks):
            self.wait_until(ch[0][0])
            end = min(ch[-1][1] + 0.35, chunks[i + 1][0][0]) if i + 1 < len(chunks) else ch[-1][1] + 0.35
            s = " ".join(w[2] for w in ch)
            t = Text(s.upper() if self.uppercase else s, self.font, self.size * (1.7 if self.style == "word" else 1), self.color, weight=900, max_width=frame.w * 0.84, line_height=1.0, word_spacing=self.size * 0.16)
            t.y = self.y
            if self.style != "box":
                t.outline(9, "black")
            t.shadow(0, 8, 14, (0, 0, 0, 0.5))
            self.play(PopIn(t, min(0.28, max(end - self.time, 0.05)), sound="pop" if self.sounds else None), overlap=9)
            if self.style != "word":
                for k, (a, _, _) in enumerate(ch):
                    nxt = ch[k + 1][0] if k + 1 < len(ch) else end
                    self.wait_until(a)
                    w = t.words[k]
                    d = min(0.12, max((nxt - a) / 2, 0.03))
                    if self.style == "box":
                        h = Highlight(w, self.highlight, pad=16, radius=14)
                        self.play(PopIn(h, d * 2, sound=None), overlap=9)
                        h.end = nxt
                    else:
                        w.animate.set(color=self.highlight, scale=1.1).timing(d).begin(self, a)
                        w.animate.set(color=self.color, scale=1.0).timing(d).begin(self, max(nxt, a + d))
            self.wait_until(end)
            self.remove(t)
        self.wait(0.2)


def _spread(a: float, b: float, text: str) -> List[Word]:
    """Give each word of a sentence time in proportion to its length."""
    ws = text.split()
    n = sum(len(w) + 1 for w in ws) or 1
    out, t = [], a
    for w in ws:
        d = (b - a) * (len(w) + 1) / n
        out.append((t, t + d, w))
        t += d
    return out


def captions_from_srt(path: Union[str, Path]) -> List[Word]:
    """Words from an .srt or .vtt file, timed by length inside each cue."""
    out: List[Word] = []
    ts = r"(?:(\d+):)?(\d+):(\d+)[.,](\d+)"
    for m in re.finditer(rf"{ts}\s*-->\s*{ts}[^\n]*\n(.*?)(?=\n\s*\n|\Z)", Path(path).read_text(encoding="utf-8-sig").replace("\r", ""), re.S):
        g = m.groups()
        a, b = (int(h or 0) * 3600 + int(mi) * 60 + int(s) + int(f.ljust(3, "0")[:3]) / 1000 for h, mi, s, f in (g[:4], g[4:8]))
        out += _spread(a, b, re.sub(r"<[^>]+>", "", g[8]))
    return out


def captions_from_whisper(data: Union[str, Path, Dict[str, Any]]) -> List[Word]:
    """Words from Whisper JSON (file or dict), with or without word timestamps."""
    d = json.loads(Path(data).read_text(encoding="utf-8")) if isinstance(data, (str, Path)) else data
    out: List[Word] = []
    if "words" in d:
        return [(w["start"], w["end"], w["word"].strip()) for w in d["words"]]
    for s in d["segments"]:
        ws = s.get("words")
        out += [(w["start"], w["end"], w["word"].strip()) for w in ws if "start" in w] if ws else _spread(s["start"], s["end"], s["text"])
    return out


TEMPLATES = {"stomp": Stomp, "note": HandwrittenNote, "quote": Quote}
__all__ = ["Stomp", "HandwrittenNote", "Quote", "Captions", "captions_from_srt", "captions_from_whisper", "TEMPLATES"]
