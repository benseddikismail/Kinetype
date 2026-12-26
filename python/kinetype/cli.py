"""The ``kinetype`` command."""
from __future__ import annotations

import argparse
import importlib.util
import json
import os
import subprocess
import sys
from pathlib import Path
from typing import Any, List

from . import __version__

STARTER = '''from kinetype import *


class Hello(Scene):
    background = Dust()
    look = [Vignette(), Grain(0.25)]

    def construct(self):
        hey = Text("HEY!", size=320, weight=900)
        self.play(SlamIn(hey, impact=1))
        self.wait(0.5)

        self.set_background("white")
        self.fx(Shake())
        big = Text("make words\\nMOVE", size=230, color="ink")
        self.play(FadeOut(hey, 0.05), SlamIn(big, by="line", run_time=0.6))
        self.play(big.find("MOVE").animate.set(color="#ff3b30", scale=1.25))
        self.wait(0.6)

        self.transition(Whip(LEFT), background=Paper())
        note = Text("then sign it.", "Caveat", 260, "#1d2a5b", weight=600)
        self.play(Write(note))
        self.play(Draw(Underline(note.find("sign"), "#e0352b")))
        self.wait(1)
'''


def _load(file: str, name: str = "") -> List[type]:
    from .scene import Scene

    p = Path(file)
    if not p.is_file():
        raise SystemExit(f"kinetype: no such file: {file}")
    spec = importlib.util.spec_from_file_location(p.stem, p)
    mod = importlib.util.module_from_spec(spec)  # type: ignore
    sys.path.insert(0, str(p.parent.resolve()))
    sys.modules[p.stem] = mod
    spec.loader.exec_module(mod)  # type: ignore
    found = [v for v in vars(mod).values() if isinstance(v, type) and issubclass(v, Scene) and v.__module__ == p.stem]
    if not name:  # a class that others in the file build on is a helper, not a video
        found = [v for v in found if not any(v is not u and issubclass(u, v) for u in found)]
    if name:
        found = [v for v in found if v.__name__ == name]
        if not found:
            raise SystemExit(f"kinetype: no scene named {name!r} in {file}")
    if not found:
        raise SystemExit(f"kinetype: no Scene subclasses in {file}")
    return found


def _open(p: Path) -> None:
    if sys.platform == "darwin":
        subprocess.run(["open", str(p)])
    elif os.name == "nt":
        os.startfile(str(p))  # type: ignore
    else:
        subprocess.run(["xdg-open", str(p)])


def _res(s: str) -> Any:
    try:
        w, h = s.lower().split("x")
        return int(w), int(h)
    except ValueError:
        raise argparse.ArgumentTypeError("resolution looks like 1080x1920") from None


def main(argv: Any = None) -> None:
    from .scene import QUALITY

    for out in (sys.stdout, sys.stderr):  # Windows consoles may not know every character
        if hasattr(out, "reconfigure"):
            out.reconfigure(errors="replace")

    ap = argparse.ArgumentParser(prog="kinetype", description="Kinetic typography you can hear.")
    ap.add_argument("--version", action="version", version=__version__)
    sub = ap.add_subparsers(dest="cmd", required=True)

    def scene_args(p: Any) -> None:
        p.add_argument("file")
        p.add_argument("scene", nargs="?", default="", help="scene class; all scenes in the file if omitted")
        p.add_argument("-o", "--out", type=Path)

    r = sub.add_parser("render", help="render scenes to video")
    scene_args(r)
    r.add_argument("-q", "--quality", default="high", choices=list(QUALITY))
    r.add_argument("-p", "--preview", action="store_true", help="open the result")
    r.add_argument("-r", "--resolution", type=_res)
    r.add_argument("--fps", type=float)
    r.add_argument("--format", default="mp4", choices=["mp4", "mov", "webm", "gif", "png", "wav", "mkv"])
    r.add_argument("-t", "--transparent", action="store_true", help="keep the background transparent (.mov unless --format says otherwise)")
    r.add_argument("--encoder", default="auto", choices=["auto", "software", "hardware"])
    r.add_argument("--crf", type=int, default=16, help="quality: lower is better (default 16)")
    r.add_argument("--threads", type=int, default=0)

    f = sub.add_parser("frame", help="save one or more still frames")
    scene_args(f)
    f.add_argument("-t", "--time", type=float, nargs="+", required=True)
    f.add_argument("-q", "--quality", default="medium", choices=list(QUALITY))

    s = sub.add_parser("sheet", help="save a contact sheet: the whole video in one image")
    scene_args(s)
    s.add_argument("-n", "--count", type=int, default=16)
    s.add_argument("--cols", type=int, default=4)
    s.add_argument("--width", type=int, default=1600)
    s.add_argument("--start", type=float, default=0)
    s.add_argument("--end", type=float)

    pv = sub.add_parser("preview", help="live preview in the browser; updates whenever you save")
    pv.add_argument("file")
    pv.add_argument("scene", nargs="?", default="")
    pv.add_argument("--port", type=int, default=7878)
    pv.add_argument("--no-open", action="store_true", help="do not open the browser")
    ck = sub.add_parser("check", help="find cut-off, overlapping, unreadable or too brief text")
    ck.add_argument("file")
    ck.add_argument("scene", nargs="?", default="")
    ck.add_argument("--json", action="store_true")
    ck.add_argument("--strict", action="store_true", help="exit with an error when there are problems")
    li = sub.add_parser("listen", help="analyse a song: tempo, beats, bars, drops, key")
    li.add_argument("file")
    li.add_argument("--json", action="store_true")
    sk = sub.add_parser("skill", help="install the Kinetype skill for Claude Code or Codex")
    sk.add_argument("action", choices=["install", "path"])
    sk.add_argument("--claude", action="store_true", help="for Claude Code")
    sk.add_argument("--codex", action="store_true", help="for Codex")
    sk.add_argument("--user", action="store_true", help="for all your projects instead of this folder only")
    n = sub.add_parser("new", help="create a starter file")
    n.add_argument("file")
    t = sub.add_parser("stomp", help="turn text into a stomp video, no code needed")
    t.add_argument("text", help="*word* emphasises; use \\n between phrases")
    t.add_argument("-o", "--out", type=Path, default=Path("out/stomp.mp4"))
    t.add_argument("-q", "--quality", default="high", choices=list(QUALITY))
    t.add_argument("--aspect", default="16:9")
    t.add_argument("--music")
    fo = sub.add_parser("fonts", help="list fonts")
    fo.add_argument("--all", action="store_true", help="include fonts installed on this computer")
    so = sub.add_parser("sounds", help="list built-in sounds, or save them as WAV files")
    so.add_argument("--save", type=Path, metavar="DIR")
    sub.add_parser("list", help="list animations, transitions, effects and backgrounds")
    a = ap.parse_args(argv)
    try:
        _run(a)
    except KeyboardInterrupt:
        raise SystemExit("\nkinetype: interrupted") from None


def _run(a: Any) -> None:
    from . import _engine

    if a.cmd == "render":
        fmt = "mov" if a.transparent and a.format == "mp4" else a.format
        scenes = _load(a.file, a.scene)
        for c in scenes:
            out = a.out if a.out and len(scenes) == 1 else (a.out or Path("out")) / f"{c.__name__}.{fmt}"
            p = c().render(out, quality=a.quality, fps=a.fps, resolution=a.resolution, transparent=a.transparent, encoder=a.encoder, crf=a.crf, threads=a.threads)
            if a.preview:
                _open(p)
    elif a.cmd == "frame":
        for c in _load(a.file, a.scene):
            print(c().snapshot(a.time, a.out or Path("out") / f"{c.__name__}.png", quality=a.quality))
    elif a.cmd == "sheet":
        for c in _load(a.file, a.scene):
            print(c().contact_sheet(a.out or Path("out") / f"{c.__name__}_sheet.png", count=a.count, cols=a.cols, width=a.width, start=a.start, end=a.end))
    elif a.cmd == "preview":
        from .preview import serve

        serve(a.file, a.scene, a.port, not a.no_open)
    elif a.cmd == "check":
        from .check import as_json, check

        bad, found = False, []
        for c in _load(a.file, a.scene):
            issues = check(c())
            found += [{"scene": c.__name__, **i} for i in json.loads(as_json(issues))]
            bad |= any(i.level == "problem" for i in issues)
            if not a.json:
                print(f"{c.__name__}: " + (f"{len(issues)} finding{'s' * (len(issues) != 1)}" if issues else "no problems found"))
                for i in issues:
                    print(i)
        if a.json:
            print(json.dumps(found, indent=1))
        if a.strict and bad:
            raise SystemExit(1)
    elif a.cmd == "listen":
        from .music import analyze

        try:
            m = analyze(a.file)
        except FileNotFoundError as e:
            raise SystemExit(f"kinetype: {e}") from None
        r = {"bpm": round(m.bpm, 2), "key": m.key, "duration": round(m.duration, 2), "drops": m.drops, "downbeats": m.downbeats, "beats": m.beats}
        r = {k: [round(x, 3) for x in v] if isinstance(v, list) else v for k, v in r.items()}
        if a.json:
            print(json.dumps(r))
        else:
            for k, v in r.items():
                print(f"{k:<10} " + (", ".join(map(str, v[:12])) + (f" ... ({len(v)})" if len(v) > 12 else "") if isinstance(v, list) else str(v)))
    elif a.cmd == "skill":
        from .skills import command

        command(a)
    elif a.cmd == "new":
        p = Path(a.file if a.file.endswith(".py") else a.file + ".py")
        if p.exists():
            raise SystemExit(f"kinetype: {p} already exists")
        p.write_text(STARTER, encoding="utf-8")
        print(f"Created {p}. Render it with: kinetype render {p} -p")
    elif a.cmd == "stomp":
        from .templates import Stomp

        Stomp(a.text.replace("\\n", "\n"), aspect=a.aspect, music=a.music).render(a.out, quality=a.quality)
    elif a.cmd == "fonts":
        print("\n".join(_engine.font_families(a.all)))
    elif a.cmd == "sounds":
        from .scene import Scene
        from .sound import SOUNDS

        for k, d in SOUNDS.items():
            print(f"{k:<11} {d}")
            if a.save:
                One = type("One", (Scene,), {"construct": lambda self, k=k: (self.sound(k), self.wait(2.2))})
                One().render(a.save / f"{k}.wav", progress=False)
    elif a.cmd == "list":
        from . import animations, backgrounds, effects, physical, transitions

        for title, items in (("Entrances", animations.ENTRANCES), ("Exits", animations.EXITS), ("Emphasis and loops", animations.EMPHASIS), ("Morphing and music", physical.SPECIAL),
                             ("Transitions", transitions.TRANSITIONS), ("Effects", effects.EFFECTS), ("Backgrounds", backgrounds.BACKGROUNDS)):
            print(f"\n{title}")
            for c in items:
                doc = (c.__doc__ or "").strip().split("\n")[0]
                print(f"  {c.__name__:<14} {doc}")


if __name__ == "__main__":
    main()
