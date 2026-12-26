"""The Scene: a timeline you write as a Python method."""
from __future__ import annotations

import json
import math
import sys
import tempfile
import time as _time
from pathlib import Path
from typing import Any, Dict, List, Optional, Sequence, Tuple, Union

from . import _engine
from ._core import frame, set_frame, track
from .backgrounds import MediaBg, as_background
from .easing import EaseLike
from .easing import get as get_ease
from .elements import Element, Group
from .music import Key, Music, analyze
from .output import has_audio
from .sound import MOODS, PATTERNS, Sound, pack, score_cues

#: name: (short side in pixels, frames per second)
QUALITY = {"draft": (360, 24), "low": (480, 30), "medium": (720, 30), "high": (1080, 60), "4k": (2160, 60)}
ASPECTS = {"16:9": (16, 9), "9:16": (9, 16), "1:1": (1, 1), "4:5": (4, 5), "4:3": (4, 3), "21:9": (21, 9)}


class Scene:
    """Subclass this, set the look as class attributes, write ``construct``.

    Coordinates are resolution independent: the short side of the frame is 1080
    units, (0, 0) is the centre and y grows downwards.
    """

    aspect: Union[str, Tuple[int, int]] = "16:9"
    background: Any = "#0b0b0f"
    #: Effects that stay on for the whole video, e.g. ``[Grain(), Vignette()]``.
    look: Sequence[Any] = ()
    #: Shutter angle / 360. 0 turns motion blur off, 0.5 is film-like.
    motion_blur: float = 0.5
    motion_blur_samples: int = 24
    #: Master volume. 0 renders without sound.
    volume: float = 1.0
    #: Only the volume of automatic and manual effects, not of music.
    sfx_volume: float = 1.0
    bpm: float = 120
    fps: float = 60
    #: Musical key such as ``"A minor"``. Every pitched sound then plays in it.
    #: ``self.music(...)`` sets it from the song.
    key: Optional[str] = None
    #: Sound pack for the automatic sounds: "default", "glass", "arcade",
    #: "cinematic", "paper", "toy", "musical", or a dict like ``{"hit": "wood"}``.
    sound_pack: Any = "default"
    #: What plays a ``melody=`` when the animation's own sound has no pitch.
    instrument: str = "marimba"

    def __init__(self, **overrides: Any):
        for k, v in overrides.items():
            if not hasattr(type(self), k):
                raise TypeError(f"{type(self).__name__} has no setting {k!r}")
            setattr(self, k, v)
        self._built = False

    def construct(self) -> None:
        """Write your animation here."""
        raise NotImplementedError("define construct() in your Scene")

    # -- building -----------------------------------------------------------
    def _aspect(self) -> Tuple[int, int]:
        a = self.aspect
        if isinstance(a, str):
            if a not in ASPECTS:
                raise ValueError(f"unknown aspect {a!r}. Use one of {', '.join(ASPECTS)} or a (w, h) tuple")
            return ASPECTS[a]
        return a

    def build(self) -> "Scene":
        """Run ``construct`` once and collect the timeline."""
        if self._built:
            return self
        w, h = self._aspect()
        set_frame(w * 10000, h * 10000)
        self.time = 0.0
        self._shots: List[Dict[str, Any]] = []
        self._transitions: List[Dict[str, Any]] = []
        self._post: List[Dict[str, Any]] = [e.ir(0.0) for e in self.look]
        self._cues: List[Dict[str, Any]] = []
        self._beat_start = 0.0
        self._music: Optional[Tuple[Music, float]] = None  # (analysis, scene time of its zero)
        self._pack = pack(self.sound_pack)
        self._tail = 0.0
        self._bg: Optional[Element] = None
        self._new_shot(0.0)
        self._set_background(self.background, 0.0)
        self.construct()
        if self.time <= 0:
            raise ValueError(f"{type(self).__name__}.construct() adds no time. Use self.play(...) or self.wait(...)")
        self._duration = max(self.time, 1 / 60)
        self._built = True
        return self

    @property
    def width(self) -> float:
        return frame.w

    @property
    def height(self) -> float:
        return frame.h

    def _new_shot(self, t: float) -> None:
        self._shots.append({"start": t, "end": None, "elements": [], "backgrounds": [], "camera": []})
        self._cam = {"x": 0.0, "y": 0.0, "zoom": 1.0, "rotation": 0.0}

    def _set_background(self, b: Any, t: float) -> None:
        shot = self._shots[-1]
        if shot["backgrounds"]:
            shot["backgrounds"][-1].end = t
        el = as_background(b)
        self._bg = el
        if el is None:
            return
        if el.scene is not None:  # the same object used twice gets its own layer
            el = el.copy()
        el.start, el.scene = t, self
        el._freeze()
        if isinstance(el, MediaBg) and el.zoom:
            el._zoom_from = t  # type: ignore
        shot["backgrounds"].append(el)

    # -- timeline -----------------------------------------------------------
    def play(self, *anims: Any, overlap: float = 0.0, run_time: Optional[float] = None) -> "Scene":
        """Run animations together, then move the clock past the longest one.

        ``overlap`` lets the next call start that many seconds early.
        """
        if not anims:
            raise ValueError("play() needs at least one animation")
        d = 0.0
        for a in anims:
            if not hasattr(a, "begin"):
                hint = " Did you mean self.add(...)?" if isinstance(a, (Element, Group)) else ""
                raise TypeError(f"play() takes animations, got {type(a).__name__}.{hint}")
            if run_time is not None:
                a.run_time, a._explicit_time = run_time, True
            d = max(d, a.begin(self, self.time))
        self.time = max(self.time, self.time + d - overlap)
        return self

    def wait(self, seconds: float = 1.0) -> "Scene":
        if seconds < 0:
            raise ValueError("cannot wait a negative time")
        self.time += seconds
        return self

    def wait_until(self, t: float) -> "Scene":
        """Move the clock to an absolute time (does nothing if already past it)."""
        self.time = max(self.time, t)
        return self

    def add(self, *items: Any) -> "Scene":
        """Show elements immediately, without animation."""
        for i in items:
            for e in i if isinstance(i, Group) else [i]:
                self._show(e, self.time, entrance=True)
        return self

    def remove(self, *items: Any) -> "Scene":
        for i in items:
            for e in i if isinstance(i, Group) else [i]:
                self._hide(e, self.time)
        return self

    def clear(self) -> "Scene":
        """Remove everything except the background."""
        for e in self._shots[-1]["elements"]:
            if e.end is None or e.end > self.time:
                e.end = self.time
        return self

    @property
    def on_screen(self) -> List[Element]:
        return [e for e in self._shots[-1]["elements"] if e.end is None or e.end > self.time]

    def _show(self, e: Element, t: float, entrance: bool = False) -> None:
        shot = self._shots[-1]
        if e.scene is None:
            e.scene, e.start = self, t
            e._freeze()
            shot["elements"].append(e)
            return
        if e not in shot["elements"]:
            raise ValueError("this element belongs to an earlier shot. Use .copy() to show it again after a transition")
        if e.end is not None and entrance:
            # Coming back: retire the exit and stay hidden in between.
            for tr in e._exits:
                tr["until"] = t
            e._exits = []
            if t > e.end:
                e.tracks.append(track("opacity", [(0, 0), (1, 0)], e.end, t - e.end - 1e-3, pre=False, post=False))
            e.end = None

    def _hide(self, e: Element, t: float) -> None:
        e.end = t

    # -- shots --------------------------------------------------------------
    def set_background(self, background: Any) -> "Scene":
        """Switch the background now, keeping everything else on screen."""
        self._set_background(background, self.time)
        return self

    def cut(self, background: Any = None) -> "Scene":
        """Hard cut: clear the screen and optionally change the background."""
        self.clear()
        if background is not None:
            self._set_background(background, self.time)
        return self

    def transition(self, tr: Any, background: Any = None) -> "Scene":
        """Go to a new, empty shot through a transition."""
        t = self.time
        if isinstance(tr, type):
            tr = tr()
        prev = self._transitions[-1] if self._transitions else None
        if prev and t < prev["t"] + prev["d"]:
            t = prev["t"] + prev["d"]  # transitions cannot overlap
        old = self._shots[-1]
        old["end"] = t + tr.duration
        self._transitions.append(tr.ir(t))
        self._new_shot(t)
        self._set_background(background if background is not None else self.background, t)
        if tr.sound:
            self._cue(tr.sound, t=t + (0.0 if tr.kind != "flash" else tr.duration * 0.3), auto=tr.sound == type(tr).sound, dur=tr.duration * 1.15)
        self.time = t + tr.duration * tr.enter
        self._tail = max(self._tail, t + tr.duration)
        return self

    def camera(self, *, x: Optional[float] = None, y: Optional[float] = None, zoom: Optional[float] = None, rotation: Optional[float] = None,
               run_time: float = 1.0, ease: EaseLike = "cubic_in_out", wait: bool = False) -> "Scene":
        """Move the camera. ``wait=False`` lets other animations play meanwhile."""
        c, tr = self._cam, self._shots[-1]["camera"]
        t = self.time
        for k, v, p in (("x", x, "x"), ("y", y, "y"), ("rotation", rotation, "rot")):
            if v is not None:
                tr.append(track(p, [(0, 0, ease), (1, -(v - c[k]))], t, run_time, anchor=(0.5, 0.5)))
                c[k] = v
        if zoom is not None:
            tr.append(track("scale", [(0, 1, ease), (1, zoom / c["zoom"])], t, run_time))
            c["zoom"] = zoom
        if wait:
            self.time += run_time
        return self

    # -- effects and sound --------------------------------------------------
    def fx(self, *effects: Any) -> "Scene":
        """Trigger frame effects now: ``self.fx(Flash(), Shake())``."""
        for e in effects:
            self._fx(e() if isinstance(e, type) else e, self.time)
        return self

    def _fx(self, e: Any, t: float) -> None:
        self._post.append(e.ir(t))

    def sound(self, name: Any, *, at: float = 0.0, **kw: Any) -> "Scene":
        """Play a sound now (or ``at`` seconds from now)."""
        self._cue(Sound(name, **kw) if not isinstance(name, Sound) else name, self.time + at)
        return self

    def _key(self) -> Optional[Key]:
        return Key(self.key) if self.key else None

    def _resolve_sound(self, sound: Any, auto: bool) -> Sound:
        r = self._pack.get(sound) if auto and isinstance(sound, str) else None
        if isinstance(r, tuple):
            return Sound(r[0], pitch=r[1], volume=r[2])
        return Sound.of(r if r is not None else sound)

    def _cue(self, sound: Any, t: float, auto: bool = False, **kw: Any) -> None:
        if sound:
            c = self._resolve_sound(sound, auto).cue(max(t, 0.0), key=self._key(), **kw)
            c["gain"] *= self.sfx_volume
            c["seed"] += len(self._cues)
            self._cues.append(c)

    def music(self, path: Union[str, Path], *, volume: float = 0.7, start: float = 0.0, fade_in: float = 0.0, fade_out: float = 0.8, loop: bool = True, duck: float = 0.35, sync: bool = True) -> Optional[Music]:
        """Play a music file under the rest of the video.

        ``duck`` lowers the music under effects. With ``sync`` Kinetype listens
        to the song first: ``self.to_beat()``, ``to_downbeat()`` and ``to_drop()``
        follow it, pitched sounds play in its key, and ``React`` can move text
        with its bass. Returns the analysis (see :class:`Music`).
        """
        p = Path(path).expanduser()
        if not p.is_file():
            raise FileNotFoundError(f"music file not found: {p}")
        self._cues.append({"sound": "file", "src": str(p.resolve()), "t": self.time, "gain": volume, "offset": start, "fade_in": fade_in, "fade_out": fade_out, "looped": loop, "duck": duck, "to_end": True})
        if not sync:
            return None
        b = analyze(p)
        self._music = (b, self.time - start)
        if b.bpm:
            self.bpm = b.bpm
            first = next((x for x in b.beats if x >= start), start)
            self._beat_start = self.time + first - start
        if self.key is None and b.key and b.key_confidence > 0.6:
            self.key = b.key
        return b

    def _next(self, times: Sequence[float]) -> Optional[float]:
        """The first of the song's times that is not in the past."""
        if not self._music:
            return None
        m, zero = self._music
        lap = 0.0
        while times and lap + zero < self.time + 1e-3:  # the song may loop
            for x in times:
                if zero + lap + x > self.time - 1e-3:
                    return zero + lap + x
            lap += max(m.duration, 0.1)
        return next((zero + lap + x for x in times), None)

    @property
    def beat(self) -> float:
        """Length of one beat in seconds."""
        return 60.0 / self.bpm

    def to_beat(self, every: float = 1.0) -> "Scene":
        """Wait until the next beat (``every=0.5``: half beat, ``4``: bar).

        With ``self.music`` these are the beats of the song, even if its tempo drifts.
        """
        if self._music and self._music[0].beats:
            b = self._music[0].beats
            if every <= 1:
                k = max(round(1 / every), 1)
                b = [x + (y - x) * i / k for x, y in zip(b, b[1:] + [2 * b[-1] - b[-2]] if len(b) > 1 else b) for i in range(k)]
            else:
                d = self._music[0].downbeats
                b = b[b.index(d[0]) % max(round(every), 1) if d and d[0] in b else 0 :: max(round(every), 1)]
            t = self._next(b)
            if t is not None:
                self.time = max(self.time, t)
                return self
        step = self.beat * every
        n = math.ceil((self.time - self._beat_start) / step - 1e-3)
        self.time = max(self.time, self._beat_start + n * step)
        return self

    def to_downbeat(self) -> "Scene":
        """Wait until the next bar starts."""
        t = self._next(self._music[0].downbeats) if self._music else None
        if t is None:
            return self.to_beat(4)
        self.time = max(self.time, t)
        return self

    def to_drop(self) -> "Scene":
        """Wait until the song's next drop. Without one, until the next bar."""
        if self._music:
            m, zero = self._music
            t = next((zero + x for x in m.drops if zero + x > self.time - 1e-3), None)
            if t is not None:
                self.time = max(self.time, t)
                return self
        return self.to_downbeat()

    def score(self, mood: Optional[str] = "epic", *, volume: float = 0.5, until: Optional[float] = None) -> "Scene":
        """Generate backing music from now on, in the scene's key and tempo.

        Moods: "epic", "dreamy", "drive", "playful". Calling it again changes the
        mood, and ``score(None)`` stops the music. Nothing is sampled or
        downloaded, so the music is yours to publish.
        """
        for c in self._cues:
            if "score" in c and (c["until"] is None or c["until"] > self.time):
                c["until"] = self.time
        if mood is None:
            return self
        if mood not in MOODS:
            raise ValueError(f"unknown mood {mood!r}. Use one of {', '.join(MOODS)}")
        if self.key is None:
            self.key = "C major" if mood == "playful" else "A minor"
        self._beat_start = self.time
        self._cues.append({"score": mood, "key": Key(self.key), "t": self.time, "beat": self.beat, "until": until, "gain": 0.65 * volume * self.sfx_volume})
        return self

    def drums(self, pattern: Union[str, List[tuple]] = "stomp", beats: Optional[float] = None, *, volume: float = 0.6) -> "Scene":
        """Lay a synthesised drum loop from now, in the scene's tempo."""
        if isinstance(pattern, str):
            if pattern not in PATTERNS:
                raise ValueError(f"unknown drum pattern {pattern!r}. Use one of {', '.join(PATTERNS)}")
            pattern = PATTERNS[pattern]
        self._beat_start = self.time
        self._cues.append({"drums": pattern, "t": self.time, "beats": beats, "beat": self.beat, "gain": volume * self.sfx_volume})
        return self

    # -- export -------------------------------------------------------------
    def timeline(self, width: int = 1920, height: int = 1080, fps: float = 60, transparent: bool = False) -> Dict[str, Any]:
        """The scene as plain data: exactly what the engine receives."""
        self.build()
        dur = max(self._duration, self._tail)
        eases: List[List[float]] = []
        index: Dict[Any, int] = {}

        def ease_id(e: EaseLike) -> int:
            key = e if isinstance(e, str) else id(e)
            if key not in index:
                f = get_ease(e)
                index[key] = len(eases)
                eases.append([float(f(i / 256)) for i in range(257)])
            return index[key]

        def tracks(ts: List[Dict[str, Any]]) -> List[Dict[str, Any]]:
            out = []
            for tr in ts:
                q = {k: v for k, v in tr.items() if k not in ("level", "snap")}
                if tr.get("snap"):  # start on a frame edge, so motion blur never shows both states
                    q["t"] = math.ceil(tr["t"] * fps - 1e-3) / fps
                q["k"] = [(a, v, ease_id(e)) for a, v, e in tr["k"]]
                out.append(q)
            return out

        shots = []
        for s in self._shots:
            end = s["end"] if s["end"] is not None else dur + 1
            layers = []
            for b in s["backgrounds"]:
                if transparent and not isinstance(b, MediaBg):
                    continue
                ir = b._ir(end)
                if getattr(b, "_zoom_from", None) is not None:
                    span = min(ir["end"], dur) - ir["start"]
                    ir["tracks"].append(track("scale", [(0, 1), (1, 1 + b.zoom * min(1.0, span / 4))], ir["start"], span))
                layers.append(ir)
            for e in sorted(s["elements"], key=lambda e: e.z):
                layers.append(e._ir(end))
            for ly in layers:
                ly["tracks"] = tracks(ly["tracks"])
            shots.append({"start": s["start"], "end": end, "layers": layers, "camera": tracks(s["camera"])})
        cues = []
        for c in self._cues:
            if "drums" in c:
                n = c["beats"] if c["beats"] is not None else (dur - c["t"]) / c["beat"]
                for bar in range(math.ceil(n / 4)):
                    for name, beats, vol in c["drums"]:
                        for b in beats:
                            k = bar * 4 + b
                            if k < n - 1e-6 and c["t"] + k * c["beat"] < dur:
                                cues.append(Sound(name).cue(c["t"] + k * c["beat"], key=self._key(), gain=vol * c["gain"], seed=int(k * 8)))
                continue
            if "score" in c:
                cues += score_cues(c["score"], c["key"], c["t"], min(c["until"] or dur, dur), c["beat"], c["gain"])
                continue
            c = dict(c)
            if c.pop("to_end", False):
                c["dur"] = dur - c["t"]
            if c.pop("optional", False) and not has_audio(c["src"]):
                continue
            cues.append(c)
        return {
            "w": width, "h": height, "fps": fps, "duration": dur, "eases": eases, "shots": shots,
            "transitions": [{**tr, "ease": ease_id(tr["ease"])} for tr in self._transitions], "post": self._post,
            "shutter": self.motion_blur, "blur_samples": self.motion_blur_samples, "transparent": transparent, "audio": cues, "volume": self.volume,
        }

    @property
    def duration(self) -> float:
        """Length in seconds."""
        self.build()
        return max(self._duration, self._tail)

    def _size(self, quality: str, resolution: Optional[Tuple[int, int]]) -> Tuple[int, int]:
        if resolution:
            w, h = resolution
        else:
            if quality not in QUALITY:
                raise ValueError(f"unknown quality {quality!r}. Use one of {', '.join(QUALITY)}")
            s = QUALITY[quality][0]
            a, b = self._aspect()
            k = s / min(a, b)
            w, h = round(a * k), round(b * k)
        return w + w % 2, h + h % 2  # video codecs need even sizes

    def render(self, out: Union[str, Path, None] = None, *, quality: str = "high", fps: Optional[float] = None, resolution: Optional[Tuple[int, int]] = None,
               transparent: bool = False, encoder: str = "auto", crf: int = 16, threads: int = 0, progress: bool = True) -> Path:
        """Render to a file. The extension picks the format.

        .mp4 (H.264), .mov (ProRes 4444 when transparent), .webm (VP9), .gif,
        .wav (sound only), or a path ending in ``.png`` for an image sequence.
        """
        from .output import encoder_args

        path = Path(out) if out else Path("out") / f"{type(self).__name__}{'.mov' if transparent else '.mp4'}"
        path.parent.mkdir(parents=True, exist_ok=True)
        w, h = self._size(quality, resolution)
        f = fps or (QUALITY[quality][1] if quality in QUALITY and quality != "high" else self.fps)
        ext = path.suffix.lower()
        if ext == ".gif":
            f = min(f, 25 if fps is None else fps)
        t0 = _time.time()
        self.fps = f
        data = json.dumps(self.timeline(w, h, f, transparent))
        with tempfile.TemporaryDirectory() as tmp:
            wav = None
            if ext == ".wav":
                _engine.render_audio(data, str(path))
                return path
            if self.volume > 0 and self._cues and ext not in (".gif", ".png"):
                wav = str(Path(tmp) / "audio.wav")
                _engine.render_audio(data, wav)
            args, rgba = encoder_args(ext, transparent, encoder, crf, wav is not None, f)
            target = path
            if ext == ".png":
                d = path.with_suffix("")
                d.mkdir(parents=True, exist_ok=True)
                target = d / "%05d.png"
                path = d
            bar = _progress if progress and sys.stderr.isatty() else None
            _engine.render_video(data, str(target), args, rgba, wav, threads, bar)
        if progress:
            dt = _time.time() - t0
            n = round(self.duration * f)
            print(f"{path}  {w}x{h} @ {f:g} fps, {self.duration:.1f}s video in {dt:.1f}s ({n / max(dt, 1e-6):.0f} frames/s)", file=sys.stderr)
        return path

    def snapshot(self, t: Union[float, Sequence[float]], out: Union[str, Path, None] = None, *, quality: str = "medium", resolution: Optional[Tuple[int, int]] = None) -> Any:
        """One frame (or several) as PNG files, or as (w, h, rgba bytes) without ``out``."""
        from .output import write_png

        ts = [t] if isinstance(t, (int, float)) else list(t)
        w, h = self._size(quality, resolution)
        fr = _engine.frames(json.dumps(self.timeline(w, h, self.fps)), [float(x) for x in ts])
        if out is None:
            return fr[0] if isinstance(t, (int, float)) else fr
        p = Path(out)
        p.parent.mkdir(parents=True, exist_ok=True)
        if len(fr) == 1:
            write_png(p, *fr[0])
            return p
        ps = [p.with_name(f"{p.stem}_{i:02d}{p.suffix or '.png'}") for i in range(len(fr))]
        for q, x in zip(ps, fr):
            write_png(q, *x)
        return ps

    def check(self) -> List[Any]:
        """Automatic review: cut-off, overlapping, unreadable or too brief text."""
        from .check import check

        return check(self)

    def contact_sheet(self, out: Union[str, Path], *, count: int = 16, cols: int = 4, width: int = 1600, start: float = 0.0, end: Optional[float] = None) -> Path:
        """Evenly spaced frames in one PNG: review a video at a glance."""
        from .output import contact_sheet

        return contact_sheet(self, Path(out), count, cols, width, start, end)


def _progress(i: int, n: int) -> None:
    k = int(28 * i / n)
    sys.stderr.write(f"\r  {'█' * k}{'░' * (28 - k)} {i}/{n}" + ("\r\033[K" if i == n else ""))
    sys.stderr.flush()


__all__ = ["Scene", "QUALITY", "ASPECTS"]
