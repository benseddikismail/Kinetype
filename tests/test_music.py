"""Keys, melodies, generated scores and listening to songs."""
import wave

import numpy as np
import pytest
from helpers import cues, img, scene
from kinetype import *
from kinetype.sound import MOODS, PACKS


def test_notes_and_keys():
    assert note("A4") == 69 and note("C4") == 60 and note("Bb3") == 58
    k = Key("A minor")
    assert [k.degree(i) for i in range(8)] == [69, 71, 72, 74, 76, 77, 79, 81]
    assert k.near(60) == 57 and k.snap(61) in (60, 62) and k.is_minor
    for bad in ("H major", "A funky", ""):
        with pytest.raises(ValueError):
            Key(bad)


@pytest.mark.parametrize("m,want", [("up", [0, 1, 2, 3]), ("arch", [0, 1, 1, 0]), ([0, 4], [0, 4, 0, 4])])
def test_melody_plays_scale_steps(m, want):
    s = scene(lambda s: s.play(PopIn(Text("abcd"), by="char", melody=m)), key="C major")
    c = [c for c in cues(s) if c["sound"] == "marimba"]
    k = Key("C major")
    midi = [72 + 12 * np.log2(x["pitch"]) for x in c]
    assert midi == pytest.approx([k.degree(w, 4) for w in want], abs=1e-3) and all(x["tuned"] for x in c)


def test_tuned_sound_has_the_right_pitch(tmp_path):
    def c(s):
        s.sound(Sound("marimba", note="A4", reverb=0))
        s.wait(1)

    p = tmp_path / "a.wav"
    scene(c).render(p, progress=False)
    w = wave.open(str(p))
    x = np.frombuffer(w.readframes(w.getnframes()), np.int16)[:: w.getnchannels()][2000:26000].astype(float)
    f = np.fft.rfftfreq(len(x) * 8, 1 / w.getframerate())[np.abs(np.fft.rfft(x * np.hanning(len(x)), len(x) * 8)).argmax()]
    assert f == pytest.approx(440, abs=1.5)


def test_pack_changes_automatic_sounds_only():
    def c(s):
        s.play(SlamIn(Text("a")))
        s.play(SlamIn(Text("b"), sound="hit"))

    assert [c_["sound"] for c_ in cues(scene(c, sound_pack="cinematic"))] == ["taiko", "hit"]
    with pytest.raises(ValueError, match="arcade"):
        scene(c, sound_pack="nope").build()
    for p in PACKS.values():
        for v in p.values():
            assert (v if isinstance(v, str) else v[0]) in SOUNDS


@pytest.mark.parametrize("mood", list(MOODS))
def test_score_is_in_key_and_fits(mood, tmp_path):
    k = Key("D minor")
    s = scene(lambda s: (s.score(mood, volume=0.8), s.wait(9)), key="D minor", bpm=110)
    c = cues(s)
    allowed = {(k.root + x) % 12 for x in k.steps}
    base = TUNED
    for x in c:
        assert x["t"] < 9
        if x["sound"] in base:
            assert round(base[x["sound"]] + 12 * np.log2(x["pitch"])) % 12 in allowed
    p = tmp_path / "s.wav"
    s.render(p, progress=False)
    w = wave.open(str(p))
    a = np.abs(np.frombuffer(w.readframes(w.getnframes()), np.int16) / 32768)
    assert 0.05 < a.max() < 1.0


def test_new_score_replaces_the_old():
    s = scene(lambda s: (s.score("epic"), s.wait(4), s.score("dreamy"), s.wait(4), s.score(None), s.wait(2)), bpm=120)
    c = cues(s)
    assert max(x["t"] for x in c if x["sound"] == "taiko") < 4 <= min(x["t"] for x in c if x["sound"] == "snap")
    assert max(x["t"] for x in c) < 8


def test_listening_finds_tempo_bars_and_key(tmp_path):
    s = scene(lambda s: (s.score("epic", volume=0.8), s.wait(20)), key="A minor", bpm=100)
    p = tmp_path / "song.wav"
    s.render(p, progress=False)
    m = analyze(p)
    assert m.bpm == pytest.approx(100, abs=0.5) and m.key in ("A minor", "C major")
    assert max(abs(b - round(b / 0.6) * 0.6) for b in m.beats) < 0.025
    assert all(abs(d / 2.4 - round(d / 2.4)) * 2.4 < 0.03 for d in m.downbeats)

    def c(s):
        s.music(p)
        s.wait(0.7)
        s.to_downbeat()
        t = Text("beat", size=300)
        s.add(t)
        s.play(React(t, "bass"))
        s.wait(1)

    s = scene(c)
    s.build()
    assert s.key == m.key
    assert s.duration == pytest.approx(3.4, abs=0.03)
    assert len({(img(s, t) > 128).sum() for t in np.arange(2.5, 3.3, 0.1)}) > 3


def test_drop_is_found(tmp_path):
    def c(s):
        s.score("dreamy", volume=0.15)
        s.wait(12)
        s.time = 0
        s.wait(8.0)
        s.score("drive", volume=1.0)
        s.wait(10)

    p = tmp_path / "drop.wav"
    scene(c, bpm=120).render(p, progress=False)
    d = analyze(p).drops
    assert d and min(abs(x - 8.0) for x in d) < 0.3


def test_react_needs_music():
    with pytest.raises(ValueError, match="self.music"):
        scene(lambda s: s.play(React(Text("a")))).build()


def test_silence_has_no_beat(tmp_path):
    p = tmp_path / "q.wav"
    w = wave.open(str(p), "wb")
    w.setparams((1, 2, 48000, 0, "NONE", ""))
    w.writeframes(b"\0" * 480000)
    w.close()
    m = analyze(p)
    assert m.bpm == 0 and not m.beats and m.key is None
