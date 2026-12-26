"""Word-timed captions. Replace WORDS with Whisper output or an .srt file:

    words = captions_from_whisper("transcript.json")
    Captions(words, video="talk.mp4").render("captioned.mp4")
    Captions(words).render("overlay.mov", transparent=True)   # drop into any editor
"""
from kinetype import *

LINE = "Nobody reads boring captions. Make every single word land, and people stay until the end."
WORDS, t = [], 0.2
for w in LINE.split():
    d = 0.16 + 0.028 * len(w)
    WORDS.append((t, t + d, w))
    t += d + (0.35 if w[-1] in ".," else 0.03)


class PopCaptions(Captions):
    def __init__(self, **kw):
        super().__init__(WORDS, style="pop", y=0, sounds=True, **{"background": Aurora(), **kw})


class BoxCaptions(Captions):
    def __init__(self, **kw):
        super().__init__(WORDS, style="box", highlight="#ff3b30", y=0, font="Inter", **{"background": Dust(), **kw})


class OneWord(Captions):
    def __init__(self, **kw):
        super().__init__(WORDS, style="word", y=0, sounds=True, **{"background": "#ffcf00", **kw})
