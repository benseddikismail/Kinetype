"""Handwriting in different fonts, tools and languages.

    kinetype render examples/handwriting.py -p
"""
from kinetype import *


class Letter(Scene):
    background = Paper(lines="#b9d3e8")
    look = [Vignette(0.3)]

    def construct(self):
        t = Text("Dear you,\nsome things are\nbetter said by hand.", "Caveat", 190, "#1d2a5b", weight=600, align="left", line_height=0.986)
        t.shift(0, 177 - t.layout["lines"][-1][3])  # sit on the ruled lines
        self.wait(0.3)
        self.play(Write(t, tool="pencil"))
        self.play(Draw(Underline(t.find("by hand"), "#e0352b", stroke=9), 0.35))
        self.wait(1)


class Tools(Scene):
    """Same engine, four tools: listen to the difference."""

    def construct(self):
        for font, tool, bg, color, word in (
            ("Reenie Beanie", "pencil", Paper(), "#33343a", "pencil"),
            ("Sacramento", "pen", Paper("#fbfaf5"), "#1d2a5b", "ballpoint"),
            ("Pacifico", "marker", "#ffffff", "#e0352b", "Marker"),
            ("Caveat", "chalk", Paper("#23382f"), "#f2f2e8", "chalk"),
        ):
            self.cut(bg)
            self.play(Write(Text(word, font, 380, color, weight=600), tool=tool))
            self.wait(0.5)


class AnyFont(Scene):
    """Pen paths are recovered from the outlines, so any font can be written."""

    background = "#101018"

    def construct(self):
        for text, font in (("Montserrat", "Montserrat"), ("Playfair", "Playfair Display"), ("مرحبا بالعالم", "Cairo")):
            t = Text(text, font, 260, weight=500)
            self.play(Write(t, 1.6, tool="marker"))
            self.wait(0.4)
            self.play(BlurOut(t, 0.4))
