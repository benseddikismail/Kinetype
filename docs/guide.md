# Guide

## The idea

A `Scene` is a timeline written as a Python method. `self.play(...)` runs animations and moves the clock past them. `self.wait(...)` moves the clock. If you know manim, you already know this part.

```python
from kinetype import *

class First(Scene):
    background = "#101014"

    def construct(self):
        t = Text("Hello")
        self.play(PopIn(t))
        self.wait(0.5)
        self.play(FadeOut(t, UP))
```

```bash
kinetype render first.py -p              # 1080p60, then open it
kinetype render first.py -q draft        # 360p, near instant
kinetype sheet first.py                  # the whole video as one image
kinetype frame first.py -t 0.4           # a single still
```

## Space

- (0, 0) is the centre. x grows right, y grows **down**.
- The short side of the frame is always 1080 units, whatever the resolution. 16:9 is 1920 × 1080 units and 9:16 is 1080 × 1920.
- Use `UP`, `DOWN`, `LEFT` and `RIGHT` rather than remembering signs.

```python
from kinetype import *

class Placement(Scene):
    def construct(self):
        a = Text("Title", size=200).to_edge(UP)
        b = Text("below it", size=90).next_to(a, DOWN, gap=60)
        c = Group(Text("one", size=80), Text("two", size=80)).arrange(RIGHT, gap=120).shift(0, 250)
        self.add(a, b, c)
        self.wait(1)
```

Text wider than the frame shrinks to fit. Pass `fit=False` to stop that, or `max_width=900` to wrap.

## Text and style

```python
from kinetype import *

class Styles(Scene):
    background = "#1b1b2a"

    def construct(self):
        g = Group(
            Text("gradient", color=Gradient("orange", "pink", "purple")),
            Text("neon", color="#ffe9f5").glow(50, color="pink"),
            Text("outline").outline(5, "mint", fill=None),
            Text("block", color="yellow").extrude(16, 16, "#e0352b"),
            Text("shadow", "Playfair Display", weight=700).shadow(0, 14, 30),
        ).arrange(DOWN, 55)
        self.add(g)
        self.wait(1)
```

Put a photo or video inside letters with `color=MediaFill("clip.mp4")`. `kinetype fonts --all` lists the fonts you can use by name; a path to a `.ttf` or `.otf` also works. `weight` is continuous for variable fonts, and it can be animated.

Emoji work in any text and any animation: `Text("Ship it 🚀")`. They come from the bundled Noto Color Emoji. `Text(..., emoji="Apple Color Emoji")` uses another colour font.

## Animating part of a text

`text.chars`, `text.words`, `text.lines` and `text.find("phrase")` select parts. Parts can be animated like whole elements.

```python
from kinetype import *

class Parts(Scene):
    def construct(self):
        t = Text("only this word", size=180)
        self.play(RiseIn(t))
        self.play(t.find("this").animate.set(color="red", scale=1.3))
        self.play(Wave(t.words[2]))
        self.play(Recolor(t.chars[:4], "cyan"))
        self.wait(0.5)
```

Most animations take the same options:

| Option | Meaning |
|---|---|
| `run_time` | Total length in seconds, stagger included |
| `by` | `"all"`, `"line"`, `"word"` or `"char"`: what moves independently |
| `stagger` | Gap between units, as a fraction of one unit's duration |
| `order` | `"forward"`, `"backward"`, `"center"`, `"edges"`, `"random"` |
| `ease` | A name, `spring(0.5)`, `bezier(.7, 0, .2, 1)`, or any function |
| `delay` | Seconds to wait first |
| `sound` | A sound name, `Sound(...)`, or `None` for silence |

## Moving things

```python
from kinetype import *

class Moves(Scene):
    def construct(self):
        t = Text("go")
        self.play(PopIn(t))
        self.play(t.animate.move_to(400, 0).scale(1.5).timing(0.8, ease="back_out"))
        self.play(t.animate.set(weight=100, tracking=40, blur=6))
        t.set(color="red")                      # instantly, at the current time
        self.play(Float(t))                     # endless; does not hold up the clock
        self.wait(1)
```

Several animations in one `play` run together. `Together(a, b, lag=0.1)` staggers them, `Chain(a, b)` runs them in turn, and `play(..., overlap=0.2)` starts the next call early.

## Handwriting

```python
from kinetype import *

class Letter(Scene):
    background = Paper(lines="#b9d3e8")

    def construct(self):
        t = Text("Dear you,", "Caveat", 260, "#1d2a5b")
        self.play(Write(t, tool="pencil"))      # pencil, pen, marker, chalk
        self.play(Draw(Scribble(t.find("you"), "red")))
        self.wait(1)
```

Without a `run_time`, `Write` uses the natural pace of the strokes; `speed=2` halves it. The sound is generated from the pen's actual speed, so it stays in sync at any pace.

Good fonts for this: Caveat, Reenie Beanie, Sacramento, Dancing Script and Pacifico. Thin weights look most like a pen.

## Backgrounds, cuts and transitions

```python
from kinetype import *

class Shots(Scene):
    background = Dust()

    def construct(self):
        t = Text("same word")
        self.play(SlamIn(t))
        self.set_background("white")        # new background, elements stay
        t.set(color="ink")
        self.wait(0.5)

        self.cut(Dots())                    # hard cut: screen cleared
        self.add(Text("new shot", color="ink"))
        self.wait(0.5)

        self.transition(ZoomThrough(0.5), background=Aurora())
        self.play(BlurIn(Text("and another")))
        self.wait(0.5)
```

A string works as a background: a colour, or a path such as `"clip.mp4"` or `"photo.jpg"`. For control, use `MediaBg("clip.mp4", dim=0.4, blur=8, zoom=0.1, speed=0.5)`. Dimming by 0.3 to 0.5 keeps text readable.

## Sound and music

```python
from kinetype import *

class Sounds(Scene):
    bpm = 126

    def construct(self):
        self.drums("stomp", volume=0.5)               # stomp, trap, house, claps, ticks
        self.play(PopIn(Text("pop"), sound=Sound("pop", pitch=1.4)))
        self.clear()
        self.play(SlamIn(Text("quiet"), sound=None))
        self.sound("ding", volume=0.5)
        self.to_beat(4)                               # start of the next bar
        self.clear()
        self.play(SlamIn(Text("on the bar")))
        self.wait(self.beat * 2)
```

`sound_pack = "arcade"` on a scene swaps the sounds that animations make by themselves for a whole family; a dict such as `{"hit": "wood"}` swaps single ones. Sounds you name yourself stay as they are.

### In tune

```python
from kinetype import *

class InTune(Scene):
    key, bpm = "D minor", 100
    sound_pack = "musical"

    def construct(self):
        self.score("drive", volume=0.35)              # epic, dreamy, drive, playful
        t = Text("la la la", size=240)
        self.play(PopIn(t, by="char", melody="bounce", run_time=1.8))
        self.play(Jump(t, by="word", melody=[0, 4, 7], sound="kalimba"))
        self.sound(Sound("bass", note="D2"))
        self.wait(1)
```

A melody is a shape (`up`, `down`, `arch`, `valley`, `walk`, `bounce`, `arpeggio`, `chime`), a list of scale steps, or note names. It works on every animation that moves letters or words one by one. If its sound has no pitch, `instrument` plays instead.

### With a song

`m = self.music("song.mp3")` listens first. `m` has `bpm`, `key`, `beats`, `downbeats` and `drops`, and the scene follows: `to_beat()`, `to_downbeat()` and `to_drop()` wait for the real moments, and tuned sounds use the song's key. `React(title, "bass")` scales with the bass; the second argument can be `loudness`, `mid` or `high`, the third any of `scale`, `y`, `rot`, `glow`, `chroma`, `tracking`, `blur` or `skew`. `Equalizer(title)` turns letters into bars. Try `kinetype listen song.mp3`.

Music ducks under effects. Your own files work anywhere a sound name does: `sound=Sound("boom.wav")`. `kinetype sounds --save sounds/` writes all built-in sounds to a folder so you can listen to them.

## Physical text

```python
from kinetype import *

class Matter(Scene):
    def construct(self):
        t = Text("heavy 🪨 words", size=200)
        self.play(PileIn(t, material="stone"))
        self.wait(0.4)
        self.play(t.find("words").animate.set(color="yellow"))
        self.play(ShatterOut(t, pieces=20, impact=(-300, 0), floor=True, run_time=2))
        glass = Text("again", size=260)
        self.play(ReformIn(glass, material="glass"))
        self.play(TumbleOut(glass, material="glass"))
```

`material` is `wood`, `glass`, `metal`, `stone`, `plastic`, `rubber`, `ceramic` or `coin`. It sets bounce, friction and the sound of each collision; `bounce=` and `gravity=` override the numbers. The same `seed` always gives the same fall.

## Your own animations

An animation lists properties, values and a sound.

```python
from kinetype import *

class Unfold(Animation):
    kind = "in"                    # "in", "out" or "emphasis"
    run_time, by, stagger = 0.9, "char", 0.12
    ease = staticmethod(spring(0.5))
    sound = "swish"

    def build(self):
        self.move("rot", -90, 0, anchor=(0, 1))                # pivot: bottom left
        self.move("y", lambda i: 200 if i % 2 else -200, 0)    # differs per letter
        self.move("opacity", 0, 1, end=0.2)                    # first 20 % only

class Mine(Scene):
    def construct(self):
        self.play(Unfold(Text("brand new")))
        # or a plain function of progress, index and count:
        t = Text("by function").shift(0, 250)
        self.play(Custom(t, lambda p, i, n: {"y": -300 * (1 - p) ** 2, "opacity": p}, by="char", kind="in"))
        self.wait(0.5)
```

Properties: `x y scale scale_x scale_y rot rot_x rot_y skew opacity blur weight tracking chroma glow fill trim write scramble`. Python runs only while the scene is built, never per frame, so custom animations render as fast as built-in ones.

## Output

| File | Contents |
|---|---|
| `.mp4`, `.mkv` | H.264 and AAC |
| `.mov` | H.264, or ProRes 4444 with alpha when transparent |
| `.webm` | VP9 and Opus, alpha when transparent |
| `.gif` | Palette-optimised, silent |
| `.png` | A folder of numbered frames |
| `.wav` | Only the sound |

`encoder="hardware"` uses the GPU's video encoder (VideoToolbox, NVENC or Quick Sync) for more speed at a slightly larger size for the same quality.

## Preview and check

`kinetype preview video.py` opens a page that updates on every save, with sound, a timeline of elements and cues, and frame stepping. `kinetype check video.py` lists text that is cut off, overlapping, too brief or hard to read. In code, `Scene().check()` returns the same findings.

## Command line

| Command | What it does |
|---|---|
| `kinetype new video.py` | Create a starter file |
| `kinetype preview video.py` | Live preview in the browser |
| `kinetype check video.py` | Find problems with the layout and timing |
| `kinetype render video.py -p` | Render, then open. `-q draft`, `low`, `medium`, `high` or `4k`; `-o` names the file |
| `kinetype sheet video.py` | The whole video in one image |
| `kinetype frame video.py -t 1.5` | One still |
| `kinetype stomp "Your *text*"` | A stomp video without code |
| `kinetype listen song.mp3` | Tempo, bars, drops and key of a song |
| `kinetype list`, `fonts`, `sounds` | What is available |
| `kinetype skill install` | Add the skill for Claude Code and Codex |

Every command explains its options with `--help`.

## Tips for satisfying motion

- **Land fast, then hold.** Good hits arrive in 3 to 6 frames and rest. If it feels weak, shorten `run_time` before adding effects.
- **One idea per beat.** Use `self.to_beat()` and let sound and picture hit together.
- **Contrast.** Flip the background on the word that matters. One accent colour is enough.
- **Save shake and flash** for the two or three biggest moments.
