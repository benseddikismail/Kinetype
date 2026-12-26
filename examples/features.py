"""Nine short scenes, one idea each. They are the pictures in the README.

    kinetype render examples/features.py Physics -p
"""
import math

from kinetype import *


class Physics(Scene):
    """Letters are solid: they fall, collide and hop into place."""

    background = "#2f4bff"

    def construct(self):
        t = Text("words have\nweight", size=270, weight=900)
        self.play(PileIn(t, 2.6, material="wood", spread=0.8))
        self.wait(0.7)


class Shatter(Scene):
    """A material decides how text breaks, and how that sounds."""

    background = "#101820"

    def construct(self):
        t = Text("fragile", size=380, color="#bfe6ff", weight=900)
        self.play(SlamIn(t, 0.25))
        self.wait(0.5)
        self.play(ShatterOut(t, 1.5, material="glass", pieces=18))


class Handwriting(Scene):
    """Real pen strokes, recovered from any font."""

    background = Paper()

    def construct(self):
        t = Text("by hand", "Caveat", 480, "#1d2a5b", weight=600)
        self.play(Write(t, 1.7, tool="pencil"))
        self.play(Draw(Underline(t, "#e0352b", stroke=14), 0.3))
        self.wait(0.7)


class Melody(Scene):
    """One note per letter, in the key of the scene."""

    background, key = "#ffcf00", "A minor"

    def construct(self):
        t = Text("every letter\nis a note", size=250, color="ink", weight=900)
        self.play(PopIn(t, 2.0, by="char", stagger=0.5, melody="arch"))
        self.play(Wave(t, 0.8))
        self.wait(0.3)


class Neon(Scene):
    """Tubes that stutter, buzz and catch."""

    background = "#0a0710"

    def construct(self):
        t = Text("open late", "Pacifico", 370, "#ff5fc4").glow(70, 1.1)
        self.play(NeonOn(t, 1.6))
        self.wait(0.9)


class Departures(Scene):
    """A split-flap board."""

    background = "#0c0c0c"

    def construct(self):
        t = Text("TOKYO 09:41\nCAIRO 10:15\nPARIS 11:30", "JetBrains Mono", 220, "#ffd98a", weight=700, line_height=1.1)
        self.play(FlapIn(t, 2.0))
        self.wait(0.8)


class Liquid(Scene):
    """Text that melts together, then becomes another text."""

    background = "#0f9d6b"

    def construct(self):
        a, b = Text("liquid", size=420, weight=900), Text("solid", size=420, color="ink", weight=900)
        self.play(GooIn(a, 1.0))
        self.wait(0.2)
        self.play(Morph(a, b, 0.8))
        self.wait(0.6)


class Emoji(Scene):
    """Vector emoji, sharp at any size, with the same physics."""

    background = "#ff4fa3"

    def construct(self):
        t = Text("😂🔥🚀🍕\n💯🎧🦄🍩", size=330)
        self.play(PileIn(t, 2.4, material="rubber", spread=0.8))
        self.wait(0.6)


class YourOwn(Scene):
    """Any motion you can write as a function."""

    background = Dots("#12121a", "#24243a")

    def construct(self):
        def spiral(p, i, n):
            a, r = (1 - p) * 7 + i, (1 - p) ** 2 * 700
            return {"x": math.cos(a) * r, "y": math.sin(a) * r, "scale": 0.2 + 0.8 * p, "opacity": min(1, p * 4)}

        t = Text("your maths", size=290, color=Gradient("cyan", "purple", "pink"), weight=900)
        self.play(Custom(t, spiral, 1.5, kind="in", by="char", stagger=0.05, sound="whoosh"))
        self.wait(0.8)
