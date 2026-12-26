"""A classic stomp: one word per beat, then a tour of styles in 25 seconds.

    kinetype render examples/stomp.py -p
"""
from kinetype import *

FONT = "Montserrat"


class StompTour(Scene):
    background = Dust()
    look = [Vignette(0.4), Grain(0.22)]
    bpm = 126

    def word(self, text, beats=0.5, size=230, color="white", anim=None, **kw):
        """One word, one hit, gone."""
        t = Text(text, FONT, size, color, **kw)
        end = self.time + beats * self.beat
        self.play(anim(t) if anim else SlamIn(t, 0.26), overlap=9)
        self.wait_until(end)
        self.remove(t)
        return t

    def big(self, text, beats=1, bg="white", color="ink", size=380, sound="impact"):
        """A word that takes over the frame."""
        self.set_background(bg)
        self.fx(Shake(1.0, 0.35), Chroma(0.9, 0.2))
        self.word(text, beats, size, color, lambda t: SlamIn(t, 0.3, scale=6, sound=sound), weight=900)

    def construct(self):
        b = self.beat
        self.drums("stomp", volume=0.5)

        # 1. The hook
        self.word("Hey!", 1, 300)
        for w in ("This", "is", "what"):
            self.word(w)
        self.big("WORDS", 1)
        self.set_background(Dust(seed=2))
        for w in ("look", "like"):
            self.word(w)
        self.word("when", 0.5)
        self.word("they", 0.5)
        self.big("MOVE", 1.5, "#ff3b30", "white", 460)

        # 2. A growing line
        self.set_background(Dust(seed=3))
        self.to_beat()
        line = Text("They pop.\nThey slide.\nThey spin.", FONT, 230)
        for i, make in enumerate((PopIn, lambda p: SlideIn(p, LEFT, sound="whoosh"), lambda p: SpinIn(p, by="word", sound="swish"))):
            end = self.time + b * 1.5
            self.play(make(line.words[i * 2 : i * 2 + 2]), run_time=0.45)
            self.wait_until(end)
        self.play(ExplodeOut(line, 0.6), overlap=0.25)

        # 3. Letters with physics
        self.to_beat()
        self.set_background(Rays("#ffcf00", "#ffb800"))
        fall = Text("GRAVITY", "Anton", 420, "ink", spacing=8)
        self.play(DropIn(fall, b * 2.4))
        self.play(Jump(fall, b * 1.6))
        self.to_beat()

        # 4. Variable fonts breathe
        self.transition(Whip(LEFT, 0.4), background="#2f4bff")
        thin = Text("light to heavy", FONT, 200)
        self.play(WeightIn(thin, b * 2))
        self.play(WeightWave(thin, b * 2))
        self.to_beat()

        # 5. Handwriting with real pen sound
        self.transition(Ink(0.7), background=Paper())
        note = Text("even handwriting", "Caveat", 270, "#1d2a5b", weight=600)
        self.play(Write(note, b * 5, tool="pencil"))
        self.play(Draw(Underline(note.find("handwriting"), "#e0352b", stroke=11), 0.3))
        self.wait(b * 0.7)
        self.to_beat()

        # 6. Code mood
        self.transition(GlitchCut(0.35), background=Grid("#06090f", "#16324a"))
        code = Text("text.animate()", "JetBrains Mono", 170, "mint", weight=700).glow(36, 0.7)
        self.play(TypeOn(code, b * 2.5))
        self.play(Recolor(code.chars[5:], "pink", 0.4))
        self.wait(b * 0.6)
        self.to_beat()

        # 7. Counter
        self.transition(ZoomThrough(0.45), background=Aurora(seed=4))
        n = Counter(0, "{:,.0f}", size=380, weight=900)
        cap = Text("frames, zero keyframes", FONT, 72, weight=600).next_to(n, DOWN, 110)
        self.play(CountTo(n, 1_410, b * 3), RiseIn(cap, 0.8, delay=b))
        self.play(Pulse(n, 0.4, sound="hit"))
        self.to_beat()

        # 8. Finale
        self.cut("black")
        for w in ("Write", "it", "in"):
            self.word(w)
        self.word("code.", 1, anim=lambda t: Decode(t, 0.35))
        self.big("Make", 0.5, "white", sound="hit")
        self.big("it", 0.5, "black", "white", sound="hit")
        self.set_background("#ff3b30")
        end = Text("KINETYPE", "Anton", 480, "white", spacing=10).extrude(22, 22, "#7a0f0a")
        self.fx(Flash(0.8), Shake(1.4, 0.5), Punch())
        self.play(SlamIn(end, 0.35, scale=7, sound="impact"))
        self.sound("sub", volume=0.8)
        self.play(Wave(end, 1.0, height=40))
        self.wait(b * 2)
        self.fx(FadeTo(duration=0.5))
        self.wait(0.5)
