"""Sound helpers. Run ``kinetype sounds`` to hear and list the built-in effects."""
from __future__ import annotations

import math
from pathlib import Path
from typing import Any, Dict, List, Optional, Union

from . import _engine
from .music import Key
from .music import note as _note

SOUNDS: Dict[str, str] = dict(_engine.sounds())

#: How much each sound feeds the shared room reverb by default.
REVERB = {"impact": 0.45, "hit": 0.16, "thud": 0.15, "stomp": 0.3, "sub": 0.1, "whoosh": 0.12, "swish": 0.08, "pop": 0.06, "bubble": 0.08,
          "snap": 0.2, "clap": 0.2, "ding": 0.3, "sparkle": 0.4, "riser": 0.15, "tick": 0.05, "key": 0.04, "typewriter": 0.05, "glitch": 0.06, "shutter": 0.1,
          "taiko": 0.4, "wood": 0.16, "glass": 0.24, "metal": 0.28, "stone": 0.18, "plastic": 0.12, "rubber": 0.1, "ceramic": 0.2, "coin": 0.2, "shatter": 0.35, "crumble": 0.3,
          "flap": 0.06, "stamp": 0.12, "neon": 0.12, "sand": 0.15, "gloop": 0.1, "spacebar": 0.04, "marimba": 0.24, "kalimba": 0.28, "pluck": 0.26, "musicbox": 0.35, "bass": 0.04,
          "pad": 0.35, "braam": 0.5, "blip": 0.08}

#: Sounds with a definite pitch, and the MIDI note they are recorded at.
TUNED: Dict[str, int] = {"marimba": 72, "kalimba": 72, "pluck": 72, "blip": 72, "musicbox": 84, "ding": 84, "bass": 36, "pad": 60, "braam": 36, "taiko": 36}

#: Sound packs: replacements for the sounds that animations make by themselves.
#: Values are a sound name, or (name, pitch, volume).
PACKS: Dict[str, Dict[str, Any]] = {
    "default": {},
    "glass": {"hit": ("ceramic", 0.6, 1.3), "thud": ("ceramic", 0.75, 1), "pop": ("glass", 1, 1), "bubble": ("glass", 1.3, 0.8), "tick": ("glass", 1.8, 0.7), "key": ("ceramic", 1.6, 0.7), "impact": "shatter", "swish": ("sparkle", 1, 0.5)},
    "arcade": {"hit": ("blip", 0.5, 1.4), "thud": ("blip", 0.4, 1.2), "pop": "blip", "bubble": ("blip", 1.5, 0.8), "tick": ("blip", 2, 0.6), "key": ("blip", 1.33, 0.6), "ding": "coin"},
    "cinematic": {"hit": "taiko", "thud": ("taiko", 1.3, 0.8), "impact": "braam", "pop": ("sub", 1.6, 0.8), "key": "typewriter", "tick": ("stone", 1.6, 0.5)},
    "paper": {"hit": "stamp", "thud": ("stamp", 1.2, 0.8), "pop": "flap", "bubble": ("flap", 1.3, 0.8), "tick": ("flap", 1.5, 0.7), "key": "typewriter"},
    "toy": {"hit": "wood", "thud": ("wood", 0.7, 1), "pop": "plastic", "bubble": "rubber", "tick": ("plastic", 1.7, 0.7), "key": ("plastic", 1.3, 0.7)},
    "musical": {"hit": "bass", "thud": ("bass", 1, 0.8), "pop": "marimba", "bubble": "kalimba", "tick": ("musicbox", 1, 0.7), "key": ("kalimba", 1, 0.7), "impact": "taiko"},
}


def pack(name: Any) -> Dict[str, Any]:
    if isinstance(name, dict):
        return name
    if name not in PACKS:
        raise ValueError(f"unknown sound pack {name!r}. Use one of {', '.join(PACKS)}, or a dict such as {{'hit': 'wood'}}")
    return PACKS[name]


class Sound:
    """A tweaked built-in sound, or your own audio file.

    ``PopIn(t, sound=Sound("pop", pitch=1.4, volume=0.6))``
    ``SlamIn(t, sound=Sound("boom.wav"))``
    """

    def __init__(self, name: Union[str, Path], *, volume: float = 1.0, pitch: float = 1.0, pan: Optional[float] = None, duration: float = 0.0, reverb: Optional[float] = None, note: Any = None):
        self.name, self.volume, self.pitch, self.pan, self.duration, self.reverb = str(name), volume, pitch, pan, duration, reverb
        self.note = _note(note) if note is not None else None
        self.is_file = self.name not in SOUNDS
        if note is not None and self.name not in TUNED:
            raise ValueError(f"{self.name!r} has no pitch. Sounds that can play a note: {', '.join(TUNED)}")
        if self.is_file and not Path(self.name).expanduser().is_file():
            raise ValueError(f"unknown sound {self.name!r}. Use an audio file path or one of: {', '.join(SOUNDS)}")

    @staticmethod
    def of(x: Any) -> "Sound":
        return x if isinstance(x, Sound) else Sound(x)

    def cue(self, t: float, *, volume: float = 1.0, pan: float = 0.0, pitch: float = 1.0, gain: float = 1.0, dur: float = 0.0, seed: int = 0, profile: Any = None, note: Optional[float] = None, key: Optional[Key] = None) -> Dict[str, Any]:
        c: Dict[str, Any] = {
            "sound": "file" if self.is_file else self.name, "t": t, "gain": volume * gain * self.volume, "pan": pan if self.pan is None else self.pan,
            "pitch": pitch * self.pitch, "dur": self.duration or dur, "seed": seed,
            "reverb": REVERB.get(self.name, 0.0) if self.reverb is None else self.reverb,
        }
        if self.name in TUNED:
            n = self.note if self.note is not None else note
            if n is None and key is not None:
                # Stay in the key of the video; keep big pitch changes as octaves or chord tones.
                n = key.snap(key.near(TUNED[self.name]) + 12 * math.log2(max(pitch * self.pitch, 1e-3)))
                c["pitch"] = 1.0
            if n is not None:
                c["pitch"] *= 2 ** ((n - TUNED[self.name]) / 12)
                c["tuned"] = True
        if self.is_file:
            c["src"] = str(Path(self.name).expanduser().resolve())
            c["dur"] = self.duration
        if profile:
            c["profile"] = profile
        return c


#: Drum loops as (sound, beats, volume); one bar is four beats.
PATTERNS: Dict[str, List[tuple]] = {
    "stomp": [("stomp", [0, 1, 1.5, 2, 3], 0.9), ("clap", [1, 3], 0.7), ("kick", [0, 2], 0.6)],
    "trap": [("kick", [0, 1.5, 2.75], 0.9), ("snare", [2], 0.8), ("hat", [i / 4 for i in range(16)] + [3.375, 3.625], 0.8)],
    "house": [("kick", [0, 1, 2, 3], 0.9), ("clap", [1, 3], 0.6), ("hat", [0.5, 1.5, 2.5, 3.5], 1.0)],
    "claps": [("snap", [1, 3], 0.8), ("kick", [0, 2.5], 0.6)],
    "ticks": [("tick", [0, 1, 2, 3], 1.0)],
}


#: Generated music: chords as scale steps, one per bar, and what each part plays.
MOODS: Dict[str, Dict[str, Any]] = {
    "epic": {"chords": {"minor": [0, 5, 2, 6], "major": [0, 4, 5, 3]}, "drums": [("taiko", [0, 0.75, 1.5, 2, 3, 3.5], 0.75), ("stomp", [0, 2], 0.5)], "bass": [i / 2 for i in range(8)], "pad": 1.0, "braam": 4},
    "dreamy": {"chords": {"minor": [0, 5, 3, 4], "major": [0, 5, 3, 4]}, "drums": [("snap", [1, 3], 0.3)], "bass": [0, 2.5], "pad": 1.2, "arp": ("musicbox", [i / 2 for i in range(8)], [0, 2, 4, 7, 4, 2, 4, 2], 0.55)},
    "drive": {"chords": {"minor": [0, 5, 2, 6], "major": [0, 4, 5, 3]}, "drums": [("kick", [0, 1, 2, 3], 0.9), ("clap", [1, 3], 0.5), ("hat", [0.5, 1.5, 2.5, 3.5], 0.9)], "bass": [0.5, 0.75, 1.5, 1.75, 2.5, 2.75, 3.5, 3.75], "pad": 0.7, "arp": ("pluck", [i / 4 for i in range(16)], [0, 4, 7, 4, 2, 4, 7, 9], 0.45)},
    "playful": {"chords": {"minor": [0, 3, 4, 0], "major": [0, 3, 4, 0]}, "drums": [("kick", [0, 2], 0.6), ("snap", [1, 3], 0.6), ("hat", [0.5, 1.5, 2.5, 3.5], 0.5)], "bass": [0, 1.5, 2, 3.5], "pad": 0.0, "arp": ("marimba", [0, 0.5, 1.5, 2, 2.5, 3.5], [0, 4, 2, 7, 4, 2], 0.6)},
}


def score_cues(mood: str, key: Key, t: float, end: float, beat: float, gain: float) -> List[Dict[str, Any]]:
    """The notes of a generated backing track between two times."""
    m = MOODS[mood]
    if len(key.steps) != 7:  # chords need a full scale
        key = Key(key.name.split()[0] + (" minor" if key.is_minor else " major"))
    chords = m["chords"]["minor" if key.is_minor else "major"]
    out: List[Dict[str, Any]] = []

    def put(name: str, at: float, vol: float, n: Optional[float] = None, dur: float = 0.0, pan: float = 0.0) -> None:
        if at < end - 0.02:
            out.append(Sound(name).cue(at, gain=vol * gain, note=n, dur=min(dur, end - at + 0.4) if dur else 0.0, pan=pan, seed=len(out)))

    bar, i = beat * 4, 0
    while t + i * bar < end - 0.05:
        t0, c = t + i * bar, chords[i % len(chords)]
        for name, beats, vol in m["drums"]:
            for b in beats:
                put(name, t0 + b * beat, vol, None if name not in TUNED else key.near(TUNED[name]))
        for b in m["bass"]:
            put("bass", t0 + b * beat, 0.7, key.degree(c - (7 if c > 3 else 0), 2), beat * 0.48)
        if m["pad"]:
            for j, s in enumerate((0, 2, 4)):
                # Keep the chord in one register so the voices barely move.
                n = key.degree(c + s, 4)
                put("pad", t0 - (0.1 if i else 0), 0.7 * m["pad"], n - 12 if n > 71 else n, bar * 1.2, (-0.5, 0.0, 0.5)[j])
        if m.get("braam") and i % m["braam"] == 0:
            put("braam", t0, 0.55, key.near(36))
        if m.get("arp") and i >= 1:
            name, beats, steps, vol = m["arp"]
            for j, b in enumerate(beats):
                put(name, t0 + b * beat, vol * (1.0 if b % 1 == 0 else 0.75), key.degree(c + steps[j % len(steps)], 5 if name == "musicbox" else 4), pan=0.35 * (-1) ** j)
        i += 1
    return out


