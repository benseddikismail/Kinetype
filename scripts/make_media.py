"""Rebuild docs/media: the README's animations and the showcase video."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "examples"))

import features  # noqa: E402
from kinetype import *  # noqa: E402
from showcase import Showcase  # noqa: E402

OUT = ROOT / "docs" / "media"


class Hero(Scene):
    background, bpm = Dust(), 126

    def construct(self):
        t = Text("WEIGHT", "Anton", 480, spacing=10)
        self.play(SlamIn(t, 0.3, scale=6))
        self.wait(0.35)
        self.play(TumbleOut(t, 1.9))
        self.set_background("#2f4bff")
        t = Text("letters 🔥\ncollide 🚀", size=210, weight=900)
        self.play(PileIn(t, 2.4, spread=0.8))
        self.wait(0.5)
        self.cut("#101820")
        t = Text("FRAGILE", size=330, color="#bfe6ff", weight=900)
        self.play(SlamIn(t, 0.25))
        self.wait(0.3)
        self.play(ShatterOut(t, 1.2, pieces=18))
        self.set_background("#ffcf00")
        a, b = Text("liquid", size=330, color="ink", weight=900), Text("solid", size=330, color="#e0352b", weight=900)
        self.play(GooIn(a, 1.0))
        self.play(Morph(a, b, 0.8))
        self.wait(0.4)
        self.cut(Paper())
        t = Text("handwritten", "Caveat", 330, "#1d2a5b", weight=600)
        self.play(Write(t, 1.5))
        self.play(Draw(Underline(t, "#e0352b", stroke=11), 0.3))
        self.wait(0.5)


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    for name, cls in vars(features).items():
        if isinstance(cls, type) and issubclass(cls, Scene) and cls.__module__ == "features":
            cls().render(OUT / f"{name.lower()}.gif", resolution=(400, 226), fps=16, progress=False)
    Hero().render(OUT / "hero.gif", resolution=(720, 406), fps=16, progress=False)
    Showcase().render(OUT / "showcase.mp4", resolution=(1280, 720), fps=30, crf=26)


if __name__ == "__main__":
    main()
