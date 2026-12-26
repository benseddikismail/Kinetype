"""Music: keys and notes, and what a song is doing at any moment."""
from __future__ import annotations

import json
import re
from pathlib import Path
from typing import Any, Dict, List, Optional, Tuple, Union

from . import _engine

_NOTES = {"C": 0, "D": 2, "E": 4, "F": 5, "G": 7, "A": 9, "B": 11}
SCALES: Dict[str, List[int]] = {
    "major": [0, 2, 4, 5, 7, 9, 11],
    "minor": [0, 2, 3, 5, 7, 8, 10],
    "dorian": [0, 2, 3, 5, 7, 9, 10],
    "lydian": [0, 2, 4, 6, 7, 9, 11],
    "pentatonic": [0, 2, 4, 7, 9],
    "minor pentatonic": [0, 3, 5, 7, 10],
    "blues": [0, 3, 5, 6, 7, 10],
}
#: Named shapes for ``melody=``, as scale steps. They repeat for longer texts.
MELODIES: Dict[str, List[int]] = {
    "walk": [0, 2, 1, 3, 2, 4, 3, 5, 4, 2],
    "bounce": [0, 4, 2, 4, 1, 4, 2, 5],
    "arpeggio": [0, 2, 4, 7, 4, 2],
    "chime": [7, 4, 5, 2, 4, 0, 2, 1],
}


def note(x: Union[str, float]) -> float:
    """MIDI number of a note name: ``note("A4") == 69``."""
    if isinstance(x, (int, float)):
        return float(x)
    m = re.fullmatch(r"([A-Ga-g])([#b]?)(-?\d)", x.strip())
    if not m:
        raise ValueError(f"not a note: {x!r}. Write it like C4, F#3 or Bb5")
    return float(_NOTES[m[1].upper()] + {"#": 1, "b": -1, "": 0}[m[2]] + 12 * (int(m[3]) + 1))


class Key:
    """A musical key: ``Key("A minor")``, ``Key("Eb major")``, ``Key("D pentatonic")``."""

    def __init__(self, name: Union[str, "Key"] = "C major"):
        if isinstance(name, Key):
            name = name.name
        m = re.fullmatch(r"\s*([A-Ga-g])([#b]?)\s*(.*?)\s*", str(name))
        scale = (m[3].lower() or "major") if m else ""
        scale = {"m": "minor", "min": "minor", "maj": "major"}.get(scale, scale)
        if not m or scale not in SCALES:
            raise ValueError(f"unknown key {name!r}. Write it like 'A minor', using one of: {', '.join(SCALES)}")
        self.root = (_NOTES[m[1].upper()] + {"#": 1, "b": -1, "": 0}[m[2]]) % 12
        self.scale = scale
        self.steps = SCALES[scale]
        self.name = f"{m[1].upper()}{m[2]} {scale}"

    @property
    def is_minor(self) -> bool:
        return 3 in self.steps and 4 not in self.steps

    def degree(self, d: int, octave: int = 4) -> float:
        """MIDI note of scale step ``d`` (0 is the root), any size or sign."""
        o, i = divmod(int(d), len(self.steps))
        return 12.0 * (octave + 1 + o) + self.root + self.steps[i]

    def near(self, midi: float) -> float:
        """The root note closest to ``midi``."""
        return self.root + 12.0 * round((midi - self.root) / 12)

    def snap(self, midi: float) -> float:
        """The note of this key closest to ``midi``."""
        o = 12 * (midi // 12)
        return min((o + 12 * k + (self.root + s) % 12 for k in (-1, 0, 1) for s in self.steps), key=lambda n: abs(n - midi))

    def __repr__(self) -> str:
        return f"Key({self.name!r})"


def melody_notes(m: Any, n: int, key: Key, octave: int = 4) -> List[float]:
    """``n`` notes from a shape name, scale steps, or note names."""
    if isinstance(m, str) and m not in MELODIES:
        half = (n + 1) // 2
        shapes = {"up": list(range(n)), "down": list(range(n - 1, -1, -1)), "arch": [min(i, n - 1 - i) for i in range(n)],
                  "valley": [max(half - 1 - i, i - (n - half)) for i in range(n)]}
        if m in shapes:
            # Long texts would climb out of hearing: fold them into two octaves.
            top = max(len(key.steps) * 2, 1)
            return [key.degree(s if n <= top else round(s * top / n), octave) for s in shapes[m]]
        if " " not in m.strip() and not re.fullmatch(r"[A-Ga-g][#b]?-?\d", m.strip()):
            raise ValueError(f"unknown melody {m!r}. Use up, down, arch, valley, {', '.join(MELODIES)}, scale steps [0, 2, 4] or notes 'C4 E4 G4'")
        m = m.split()
    seq = MELODIES[m] if isinstance(m, str) else list(m)
    if not seq:
        raise ValueError("a melody needs at least one note")
    return [note(x) if isinstance(x, str) else key.degree(x, octave) for x in (seq[i % len(seq)] for i in range(n))]


class Music:
    """What Kinetype heard in a track. Times are seconds in the file.

    ``bpm``, ``beats``, ``downbeats`` (first beat of each bar), ``onsets``
    (every attack), ``drops`` (where the energy jumps) and ``key``.
    """

    def __init__(self, d: Dict[str, Any]):
        self.duration: float = d["duration"]
        self.bpm: float = d["bpm"]
        self.beats: List[float] = d["beats"]
        self.downbeats: List[float] = d["downbeats"]
        self.onsets: List[float] = d["onsets"]
        self.drops: List[float] = d["drops"]
        self.key: Optional[str] = d["key"] or None
        self.key_confidence: float = d["key_confidence"]
        self.rate: float = d["rate"]
        self.levels: Dict[str, List[float]] = {k: d[k] for k in ("loudness", "bass", "mid", "high")}
        self.bands: List[List[float]] = d["bands"]

    @property
    def times(self) -> List[float]:
        """Same as ``beats``."""
        return self.beats

    def level(self, t: float, band: str = "loudness") -> float:
        """How strong a band is at ``t``, 0..1: loudness, bass, mid or high."""
        v = self.levels[band]
        i = int(t * self.rate)
        return v[i] if 0 <= i < len(v) else 0.0

    def __iter__(self) -> Any:
        return iter(self.beats)

    def __len__(self) -> int:
        return len(self.beats)

    def __getitem__(self, i: Any) -> Any:
        return self.beats[i]

    def __repr__(self) -> str:
        return f"<Music {self.bpm:.1f} bpm, {self.key}, {len(self.beats)} beats, {len(self.drops)} drops, {self.duration:.1f}s>"


_cache: Dict[Tuple[str, float, int], Music] = {}


def analyze(path: Union[str, Path]) -> Music:
    """Listen to any audio or video file: tempo, beats, bars, drops, key, levels."""
    p = Path(path).expanduser()
    if not p.is_file():
        raise FileNotFoundError(f"audio file not found: {p}")
    s = p.stat()
    k = (str(p.resolve()), s.st_mtime, s.st_size)
    if k not in _cache:
        _cache[k] = Music(json.loads(_engine.analyze_music(str(p))))
    return _cache[k]


__all__ = ["Key", "Music", "analyze", "note"]
