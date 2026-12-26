"""Templates, command line, checker, preview and skill."""
import http.client
import json
import threading
import time
from pathlib import Path

import numpy as np
import pytest
from helpers import probe, scene
from kinetype import *
from kinetype import cli

ROOT = Path(__file__).parent.parent


@pytest.mark.parametrize("scene", [
    lambda m: Stomp("Hey! This is *fast*\nwords *hit* hard\nand they never ever stop", media=[m / "photo.png"]),
    lambda m: HandwrittenNote("a small _note_ for you"),
    lambda m: Quote("Motion is emotion.", "Someone"),
    lambda m: Captions([(0, 0.3, "hello"), (0.3, 0.7, "there."), (1.5, 1.9, "again")], video=m / "ramp.mp4", style="box"),
    lambda m: Captions([(0, 0.3, "hello"), (0.3, 0.7, "there.")], style="pop", sounds=True),
    lambda m: Captions([(0, 0.3, "hello"), (0.3, 0.7, "there.")], style="word"),
], ids=["stomp", "note", "quote", "box", "pop", "word"])
def test_templates(scene, media, tmp_path):
    s = scene(media)
    p = s.render(tmp_path / "a.mp4", quality="draft", progress=False)
    assert "Video: h264" in probe(p)


def test_caption_parsers(tmp_path):
    (tmp_path / "a.srt").write_text("1\n00:00:01,000 --> 00:00:02,000\nhello <i>there</i>\n\n2\n00:00:03,500 --> 00:00:04,000\nbye\n", encoding="utf-8")
    w = captions_from_srt(tmp_path / "a.srt")
    assert [x[2] for x in w] == ["hello", "there", "bye"] and w[0][0] == 1 and w[1][1] == pytest.approx(2) and w[2][0] == 3.5
    d = {"segments": [{"start": 0, "end": 1, "text": " a bb", "words": [{"start": 0.1, "end": 0.2, "word": " a"}, {"start": 0.3, "end": 0.9, "word": " bb"}]}]}
    assert captions_from_whisper(d) == [(0.1, 0.2, "a"), (0.3, 0.9, "bb")]


def test_cli(tmp_path, monkeypatch, capsys):
    monkeypatch.chdir(tmp_path)
    cli.main(["new", "demo"])
    cli.main(["sheet", "demo.py", "-n", "4", "--width", "400"])
    cli.main(["frame", "demo.py", "-t", "0.5", "-q", "draft"])
    cli.main(["render", "demo.py", "Hello", "-q", "draft", "-o", "x.mp4"])
    cli.main(["list"])
    cli.main(["fonts"])
    assert (tmp_path / "x.mp4").stat().st_size > 1000 and (tmp_path / "out/Hello_sheet.png").exists() and (tmp_path / "out/Hello.png").exists()
    assert "Montserrat" in capsys.readouterr().out
    with pytest.raises(SystemExit, match="no scene named"):
        cli.main(["render", "demo.py", "Nope"])


def test_typing_cursor_is_never_doubled(make):
    def c(self):
        self.play(TypeOn(Text("mmmm", size=200, color="#ff0000"), 0.5))
        self.wait(0.2)

    def bars(px):
        # The cursor is the only thing that fills a whole column at mid height.
        m = np.frombuffer(px[2], "u1").reshape(360, 640, 4)[..., 0]
        cols = (m[152:208] > 40).all(0)
        return int((np.diff(np.r_[0, cols.astype(int)]) == 1).sum())

    s = make(c)
    tl = s.timeline(640, 360, 60)
    snapped = [t["t"] * 60 for sh in tl["shots"] for ly in sh["layers"] for t in ly["tracks"] if t["p"] == "x" and t["d"] == 0]
    assert len(snapped) == 4 and all(abs(v - round(v)) < 1e-3 for v in snapped)
    n = [bars(f) for f in s.snapshot([i / 60 for i in range(30)], resolution=(640, 360))]
    assert max(n) == 1


def test_check_finds_planted_mistakes_and_nothing_else():
    def bad(s):
        a = Text("Too close to the edge", size=120).move_to(600, 0)
        s.add(a)
        s.wait(1)
        s.add(Text("over it", size=150, color="red").move_to(500, 20))
        s.wait(1)
        s.clear()
        s.wait(2)
        s.add(Text("ghost", color="#0a0a0a"))
        s.wait(1)
        s.clear()
        s.add(Text("far too many words to read in this time", size=80))
        s.wait(0.4)
        s.clear()
        for _ in range(5):
            s.fx(Flash())
            s.wait(0.15)

    assert {i.rule for i in scene(bad).check()} == {"cut-off", "overlap", "empty", "contrast", "too-brief", "flashing"}

    def good(s):
        a, b = Text("clean", size=200), Text("layout", size=100)
        Group(a, b).arrange(DOWN)
        s.play(PileIn(a), FadeIn(b))
        s.wait(1)

    assert scene(good).check() == []


def test_preview_server(tmp_path, monkeypatch):
    from kinetype.preview import serve

    # A name lookup can hang for many seconds on macOS, so starting must not need one.
    monkeypatch.setattr("socket.getfqdn", lambda *a: pytest.fail("the preview looked up a host name"))

    f = tmp_path / "v.py"
    src = "from kinetype import *\nclass V(Scene):\n    def construct(self):\n        self.play(PopIn(Text('hi')))\n"
    f.write_text(src, encoding="utf-8")
    got = {}
    ev = threading.Event()
    th = threading.Thread(target=serve, args=(str(f), "", 0, False, lambda s, u: (got.update(s=s, u=u), ev.set())), daemon=True)
    th.start()
    assert ev.wait(30), "the preview did not start"
    port = got["s"].server_address[1]

    def get(path, **h):
        c = http.client.HTTPConnection("127.0.0.1", port, timeout=30)
        c.request("GET", path, headers=h)
        r = c.getresponse()
        return r.status, r.read()

    def until(ok):
        for _ in range(600):  # shared CI machines can be slow
            st = json.loads(get("/state")[1])
            if not st["busy"] and ok(st):
                return st
            time.sleep(0.1)
        raise AssertionError(st)

    st = until(lambda s: s["version"] == 1)
    assert st["scenes"][0]["name"] == "V" and st["scenes"][0]["cues"]
    assert b"Kinetype" in get("/")[1]
    assert get("/state", Host="evil.example")[0] == 403
    code, body = get("/media/1/V.mp4", Range="bytes=0-9")
    assert code == 206 and len(body) == 10
    assert get("/media/1/../../v.mp4")[0] == 404
    f.write_text(src + "        self.play(Oops())\n", encoding="utf-8")
    st = until(lambda s: s.get("error"))
    assert "Oops" in st["error"] and st["scenes"]  # the last good version stays
    f.write_text(src, encoding="utf-8")
    until(lambda s: not s.get("error") and s["version"] == 3)
    got["s"].shutdown()
    th.join(5)


def test_skill_copies_match():
    src, dst = ROOT / "skills/kinetype", ROOT / "python/kinetype/skill/kinetype"
    names = sorted(p.relative_to(src) for p in src.rglob("*") if p.is_file())
    assert names == sorted(p.relative_to(dst) for p in dst.rglob("*") if p.is_file())
    assert all((src / n).read_bytes() == (dst / n).read_bytes() for n in names), "run scripts/sync_skill.py"
    assert (src / "references/api.md").read_text(encoding="utf-8") == (ROOT / "llms.txt").read_text(encoding="utf-8"), "run scripts/sync_skill.py"
    head = (src / "SKILL.md").read_text(encoding="utf-8").split("---")[1]
    assert "name: kinetype" in head and 40 < len(head.split("description:")[1].strip()) <= 1024


def test_skill_install(tmp_path, monkeypatch):
    from kinetype.skills import install

    monkeypatch.chdir(tmp_path)
    assert len(install()) == 2 and len(install()) == 2  # again is an update
    assert (tmp_path / ".claude/skills/kinetype/SKILL.md").is_file() and (tmp_path / ".agents/skills/kinetype/references/api.md").is_file()
    other = tmp_path / "x/.claude/skills/kinetype"
    other.mkdir(parents=True)
    (other / "SKILL.md").write_text("---\nname: mine\n---", encoding="utf-8")
    monkeypatch.chdir(tmp_path / "x")
    with pytest.raises(SystemExit, match="not this skill"):
        install(claude=True)
