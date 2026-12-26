"""Every animation, labelled, so you can pick by eye and ear.

    kinetype render examples/gallery.py -q medium -p
"""
from kinetype import *
from kinetype.animations import EMPHASIS, ENTRANCES, EXITS
from kinetype.transitions import TRANSITIONS

COLORS = ["#ff3b30", "#2f4bff", "#ffcf00", "#5b2bff", "#0f9d6b", "#ff4fa3"]


class Gallery(Scene):
    background = "#111118"
    kinds: list = []

    def demo(self, cls):
        label = Text(cls.__name__, "JetBrains Mono", 46, "#8e8e93", weight=500).to_edge(DOWN, 80)
        self.add(label)
        t = Counter(0, size=280) if cls is CountTo else Text("Kinetype", size=300)
        if cls is Draw:
            self.add(t)
            self.play(Draw(Scribble(t), 0.7))
        elif cls in ENTRANCES:
            self.play(cls(t))
        else:
            self.add(t)
            self.wait(0.25)
            self.play(cls(t, "red") if cls is Recolor else cls(t, 2024) if cls is CountTo else cls(t))
            if issubclass(cls, Loop):
                self.wait(1.6)
        self.wait(0.45)
        self.clear()

    def construct(self):
        for c in self.kinds:
            self.demo(c)


class Entrances(Gallery):
    kinds = ENTRANCES


class Exits(Gallery):
    kinds = EXITS


class Emphasis(Gallery):
    kinds = EMPHASIS


class Specials(Scene):
    """Animations that need a second text or a song."""

    background = "#111118"

    def construct(self):
        a, b = Text("liquid", size=300), Text("solid", size=300, color="yellow")
        self.play(GooIn(a))
        self.wait(0.3)
        self.play(Morph(a, b, 1.0))
        self.wait(0.6)
        self.play(ShatterOut(b, material="stone", floor=True), run_time=2)
        tune = Text("every letter sings", size=170)
        self.play(PopIn(tune, 2.4, by="char", melody="arch"))
        self.wait(1)


class Transitions(Scene):
    background = COLORS[0]

    def construct(self):
        for i, tr in enumerate(TRANSITIONS):
            self.add(Text(tr.__name__, size=210, color="white", weight=900))
            self.wait(0.7)
            self.transition(tr, background=COLORS[(i + 1) % len(COLORS)])
        self.add(Text("fin", size=210, weight=900))
        self.wait(0.7)
