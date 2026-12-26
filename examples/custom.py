"""Three ways to make motion that does not ship with the library.

    kinetype render examples/custom.py -p
"""
import math

from kinetype import *


class Unfold(Animation):
    """1. A reusable animation: list the properties, the engine does the rest."""

    kind, run_time, by, stagger, sound = "in", 0.9, "char", 0.12, "swish"
    ease = staticmethod(spring(0.5))

    def build(self):
        self.move("rot", -90, 0, anchor=(0, 1))
        self.move("y", lambda i: 200 if i % 2 else -200, 0)
        self.move("opacity", 0, 1, ease="linear", end=0.15)


def spiral(p, i, n):
    """2. A plain function of progress, index and count."""
    a, r = (1 - p) * 7 + i, (1 - p) ** 2 * 700
    return {"x": math.cos(a) * r, "y": math.sin(a) * r, "scale": 0.2 + 0.8 * p, "opacity": min(1, p * 4)}


class CustomMotion(Scene):
    background = Dots("#12121a", "#24243a")

    def construct(self):
        a = Text("your motion", size=230)
        self.play(Unfold(a))
        self.wait(0.4)
        self.play(FadeOut(a, UP, 0.3))

        b = Text("your maths", size=230, color=Gradient("cyan", "purple", "pink"))
        self.play(Custom(b, spiral, 1.4, kind="in", by="char", stagger=0.05, sound="whoosh"))
        self.wait(0.4)

        # 3. Property animation with any easing, including CSS curves.
        self.play(b.animate.scale(1.3).rotate(-6).timing(0.5, ease=bezier(0.7, -0.4, 0.2, 1.5)))
        self.play(b.words[1].animate.set(color="yellow", y=60).timing(0.4))
        self.wait(0.8)
