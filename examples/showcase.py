"""The flagship demo: words that have weight, break, sing and glow.

    kinetype render examples/showcase.py -p

Every collision you hear comes from the physics simulation, and every pitched
sound is in the key of the score, which Kinetype generates as well.
"""
from kinetype import *

FONT = "Montserrat"


class Showcase(Scene):
    background = Dust()
    look = [Vignette(0.45), Grain(0.2)]
    bpm = 112
    key = "A minor"

    def word(self, text, beats=0.5, size=230, **kw):
        """One word, one hit, gone."""
        t = Text(text, FONT, size, **kw)
        end = self.time + beats * self.beat
        self.play(SlamIn(t, 0.24), overlap=9)
        self.wait_until(end)
        self.remove(t)

    def construct(self):
        b = self.beat
        self.score("epic", volume=0.4)

        # 1. The question
        for w in ("What", "if", "words", "had"):
            self.word(w)
        heavy = Text("WEIGHT", "Anton", 520, spacing=12)
        self.play(ImpactIn(heavy, b * 3, tension=b * 1.9))
        self.to_beat(1)
        self.play(TumbleOut(heavy, b * 4, material="metal"))

        # 2. Real collisions, real materials
        self.set_background("#2f4bff")
        self.fx(Shake(0.6, 0.3))
        rain = Text("They fall. They\ncollide. You hear it.", FONT, 150, weight=900)
        self.play(PileIn(rain, b * 6, material="wood", spread=0.8))
        self.wait(b)
        self.to_beat()

        # 3. Glass
        self.cut(Radial("#1b2430", "#05070a"))
        glass = Text("FRAGILE", FONT, 330, Gradient("#ffffff", "#8fd3ff", angle=90), weight=900).glow(40, 0.35, "#6ec6ff")
        self.play(BlurIn(glass, b * 1.5))
        self.wait(b * 0.5)
        self.to_beat()
        self.play(ShatterOut(glass, b * 2.6, pieces=22, impact=(-160, 20)), overlap=b * 0.9)

        # 4. Letters are notes
        self.transition(Ink(0.6), background="#ffcf00")
        self.to_beat()
        self.score("dreamy", volume=0.32)  # step back: the letters carry the tune
        sing = Text("every letter\nis a note", FONT, 220, "ink", weight=900)
        self.play(PopIn(sing, b * 4, by="char", stagger=0.55, melody="arch"))
        self.play(Wave(sing, b * 1.5))
        self.to_beat()

        # 5. By hand
        self.transition(Whip(LEFT, 0.4), background=Paper())
        note = Text("or written by hand", "Caveat", 240, "#1d2a5b", weight=600)
        self.play(Write(note, b * 4, tool="pencil"))
        self.play(Draw(Underline(note.find("hand"), "#e0352b", stroke=11), 0.3))
        self.wait(b * 0.5)
        self.to_beat()

        # 6. The departure board
        self.cut("#0c0c0c")
        self.score("drive", volume=0.34)
        board = Text("TOKYO  09:41\nCAIRO  10:15\nPARIS  11:30", "JetBrains Mono", 170, "#ffd98a", weight=700, line_height=1.1)
        self.play(FlapIn(board, b * 4))
        self.wait(b)
        self.to_beat()

        # 7. Neon
        self.cut("#0a0710")
        neon = Text("open late", "Pacifico", 330, "#ff5fc4").glow(70, 1.1)
        self.play(NeonOn(neon, b * 3))
        self.wait(b)
        self.to_beat()

        # 8. Liquid
        self.transition(CrossFade(0.3), background="#0f9d6b")
        a, c = Text("liquid", FONT, 330, weight=900), Text("solid", FONT, 330, "ink", weight=900)
        self.play(GooIn(a, b * 2))
        self.play(Morph(a, c, b * 1.5))
        self.wait(b * 0.5)
        self.to_beat()

        # 9. Emoji are matter too
        self.cut("#ff4fa3")
        emoji = Text("😂🔥🚀🍕👀\n💯🎧🦄🍩⚡", size=250)
        self.play(PileIn(emoji, b * 5, material="rubber", spread=0.8))
        self.wait(b * 0.5)
        self.to_beat()

        # 10. Finale
        self.cut(Dust(seed=5))
        self.score(None)  # silence makes the last hit bigger
        end = Text("KINETYPE", "Anton", 460, spacing=12)
        self.play(ReformIn(end, b * 3, pieces=16, material="ceramic"))
        self.fx(Shockwave(1.2), Shake(1.3, 0.5), Flash(0.6), Sparks(1.3))
        self.sound("impact")
        self.sound("braam", volume=0.7)
        tag = Text("kinetic typography you can hear", FONT, 70, "#c9ccd6", weight=600).next_to(end, DOWN, 60)
        self.play(RiseIn(tag, 0.9, delay=b))
        self.wait(b * 3)
        self.play(DustOut(end, b * 3.5), DustOut(tag, b * 3.5, sound=None))
