"""Falling, colliding, breaking and morphing letters."""
import json

import numpy as np
import pytest
from helpers import cues, img, scene
from kinetype import *
from kinetype import _engine
from kinetype.physical import _keys


def test_physics_is_deterministic_and_lands_on_the_floor():
    t = Text("HEAVY", size=200)
    n = t.count("char")
    w = dict(duration=2.0, gravity=[0, 3400], bounce=0.3, friction=0.5, walls=[-900, None, 900, 500], pos=[0, 0], scale=1.0, bodies=[{"delay": 0.0}] * n)
    a, b = (_engine.simulate(json.dumps(t.spec), json.dumps(w)) for _ in range(2))
    assert a == b
    r = json.loads(a)
    for i, p in enumerate(r["paths"]):
        c = t.layout["chars"][i]
        assert (c[1] + c[3]) / 2 + p[-1][1] == pytest.approx(500 - 70, abs=75)  # resting, not sunk or floating
        assert abs(p[-1][1] - p[-6][1]) < 3
    # The first hit comes when free fall says so.
    drop = 500 - max(c[3] for c in t.layout["chars"])
    assert min(h["t"] for h in r["hits"]) == pytest.approx((2 * drop / 3400) ** 0.5, abs=0.05)


def test_letters_do_not_overlap_in_the_heap():
    t = Text("OOOOOO", size=160)
    s = scene(lambda s: s.play(PileIn(t, 3.0, spread=0.3)))
    s.build()
    at = 3.0 * 0.7 - 0.03
    pos = []
    for i in range(6):
        c = t.layout["chars"][i]
        v = {"x": (c[0] + c[2]) / 2, "y": (c[1] + c[3]) / 2}
        for tr in t.tracks:
            if tr.get("only") == i and tr["p"] in v and "until" in tr:
                ks = tr["k"]
                v[tr["p"]] += np.interp((at - tr["t"]) / tr["d"], [k[0] for k in ks], [k[1] for k in ks])
        pos.append((v["x"], v["y"]))
    gaps = [np.hypot(a[0] - b[0], a[1] - b[1]) for i, a in enumerate(pos) for b in pos[i + 1:]]
    assert min(gaps) > 95


def test_collisions_sound_when_and_where_they_happen():
    s = scene(lambda s: s.play(TumbleOut(Text("drop it", size=200), material="metal")))
    c = [c for c in cues(s) if c["sound"] == "metal"]
    assert 5 <= len(c) <= 180
    assert min(x["pan"] for x in c) < 0 < max(x["pan"] for x in c)
    assert len({round(x["pitch"], 3) for x in c}) > 2 and max(x["gain"] for x in c) > 2 * min(x["gain"] for x in c)


def test_shatter_covers_the_letters_exactly():
    t = Text("B8", size=300)
    sh = json.loads(_engine.fracture(json.dumps(t.spec), 14.0, [0.0, 0.0], 1))
    full = json.loads(_engine.fracture(json.dumps(t.spec), 2.0, [0.0, 0.0], 9))
    assert len(sh) > 15
    assert sum(p["area"] for p in sh) == pytest.approx(sum(p["area"] for p in full), rel=0.01)


def test_shatter_keeps_word_colours():
    def c(s):
        t = Text("AB CD", size=250)
        t.words[1].set(color="#ff0000")
        s.add(t)
        s.wait(0.2)
        s.play(ShatterOut(t, 1.0))

    a = img(scene(c), 0.24)
    assert (a[:, 280:, 1] < 60).all() and (a[:, 280:, 0] > 150).sum() > 200


def test_material_and_target_errors_help():
    with pytest.raises(ValueError, match="wood"):
        PileIn(Text("a"), material="cheese")
    with pytest.raises(TypeError, match="Text"):
        scene(lambda s: s.play(PileIn(Circle(50)))).build()


def test_part_of_a_text_can_fall():
    def c(s):
        t = Text("stay go", size=200)
        s.add(t)
        s.play(TumbleOut(t.find("go")))
        s.wait(0.5)

    a = img(scene(c), 2.5)
    assert a[:, :220].max() > 200 and a[:, 330:].max() < 10


def test_key_reduction_keeps_the_path():
    v = [float(np.sin(i / 20) * 100) for i in range(120)]
    k = _keys(v, 0.35)
    assert len(k) < 60
    assert np.abs(np.interp(np.arange(120) / 119, [a for a, _ in k], [b for _, b in k]) - v).max() <= 0.36


def test_morph_ends_as_the_new_text():
    def c(s):
        a, b = Text("one", size=260), Text("two", size=260, color="yellow")
        s.play(SlamIn(a, drift=0))
        s.play(Morph(a, b, 0.6))
        s.wait(0.5)

    rest = img(scene(lambda s: (s.add(Text("two", size=260, color="yellow")), s.wait(1))), 0.5)
    assert np.abs(img(scene(c), 1.2) - rest).max() <= 3
