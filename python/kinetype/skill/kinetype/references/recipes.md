# Recipes

## Stomp promo, vertical

```python
from kinetype import *

class Promo(Scene):
    aspect, bpm, background = "9:16", 124, "black"

    def construct(self):
        self.drums("stomp", volume=0.5)
        for w in ("Stop", "making", "boring"):
            t = Text(w, size=230, weight=900)
            end = self.time + self.beat
            self.play(SlamIn(t, 0.24))
            self.wait_until(end)
            self.remove(t)
        self.set_background("#ff3b30")
        self.play(ImpactIn(Text("VIDEOS", "Anton", 420), self.beat * 3, tension=self.beat))
        self.wait(self.beat * 2)
```

## The word means what it does

```python
from kinetype import *

class Meaning(Scene):
    key, bpm = "A minor", 100

    def construct(self):
        self.score("epic", volume=0.35)
        t = Text("Break the rules", size=190)
        self.play(PileIn(t, material="stone"))
        self.play(t.find("Break").animate.set(color="#ff3b30"))
        self.to_beat()
        self.play(ShatterOut(t, impact=(-400, 0), floor=True, run_time=2))
```

## Text that moves with a song

```python no-run
from kinetype import *

class Drop(Scene):
    def construct(self):
        self.music("song.mp3")
        t = Text("WAIT FOR IT", size=200)
        self.play(BlurIn(t))
        self.play(React(t, "bass"))
        self.to_drop()
        self.remove(t)
        big = Text("NOW", "Anton", 600)
        self.fx(Shockwave(), Flash(), Confetti())
        self.play(SlamIn(big, 0.3, sound="impact"))
        self.play(Equalizer(big))
        self.wait(6)
```

## Captions as an overlay for an editor

```python no-run
from kinetype import *

words = captions_from_whisper("talk.json")        # or captions_from_srt("talk.srt")
Captions(words, style="pop", aspect="9:16").render("captions.mov", transparent=True)
```

## Handwritten note

```python
from kinetype import *

class Note(Scene):
    background = Paper(lines="#b9cbe0")

    def construct(self):
        t = Text("Start before\nyou are ready.", "Caveat", 210, "#1d2a5b", weight=600)
        self.play(Write(t))
        self.play(Draw(Underline(t.find("ready"), "#e0352b")))
        self.wait(1.2)
```
