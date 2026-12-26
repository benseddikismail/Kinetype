<h1 align="center">Kinetype</h1>

<p align="center"><b>Kinetic typography you can hear.</b></p>

<p align="center">Write Python. Render video with synchronized sound. Built for people and AI agents.</p>

<p align="center">
  <a href="https://github.com/benseddikismail/Kinetype/actions/workflows/ci.yml"><img src="https://github.com/benseddikismail/Kinetype/actions/workflows/ci.yml/badge.svg" alt="CI status"></a>
  <a href="https://github.com/benseddikismail/Kinetype/blob/main/LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="MIT licence"></a>
  <img src="https://img.shields.io/badge/python-3.9%2B-3776ab.svg" alt="Python 3.9 or newer">
  <img src="https://img.shields.io/badge/engine-Rust-b7410e.svg" alt="Engine written in Rust">
</p>

<p align="center">
  <a href="#quick-start">Quick start</a> ·
  <a href="#what-you-can-make">Examples</a> ·
  <a href="https://github.com/benseddikismail/Kinetype/blob/main/docs/guide.md">Guide</a> ·
  <a href="https://github.com/benseddikismail/Kinetype/blob/main/docs/reference.md">Reference</a> ·
  <a href="#use-it-with-an-ai-agent">AI agents</a> ·
  <a href="https://github.com/benseddikismail/Kinetype/blob/main/CONTRIBUTING.md">Contributing</a>
</p>

<p align="center">
  <img src="https://raw.githubusercontent.com/benseddikismail/Kinetype/main/docs/media/hero.gif" width="720" alt="Letters fall, collide, shatter, melt and are written by hand">
</p>

<p align="center"><a href="https://github.com/benseddikismail/Kinetype/raw/main/docs/media/showcase.mp4"><b>Get the 35-second showcase with sound</b></a> (<a href="https://github.com/benseddikismail/Kinetype/blob/main/examples/showcase.py">source</a>)</p>

Kinetype is an open-source library for animated text. You describe a scene in Python, much as in [Manim](https://www.manim.community), and a Rust engine renders it to video, usually faster than real time. Every movement brings its own sound: letters that collide knock, glass rings as it breaks, and a pencil scratches at the speed it moves. All sounds are synthesised, so there are no samples to license.

## Quick start

With Python 3.9 or newer:

```bash
pip install kinetype
```

For the newest code, or if the package is not on PyPI yet, install from GitHub. This also needs [Rust](https://rustup.rs):

```bash
pip install git+https://github.com/benseddikismail/Kinetype
```

ffmpeg and 13 open-licensed text fonts come with it. Create `hello.py`:

```python
from kinetype import *

class Hello(Scene):
    background = Dust()

    def construct(self):
        hey = Text("HEY!", size=320)
        self.play(SlamIn(hey, impact=1))          # lands with a punch you can hear
        self.wait(0.4)

        self.transition(Whip(LEFT), background=Paper())
        note = Text("written by hand", "Caveat", 260, "#1d2a5b")
        self.play(Write(note))                    # real strokes, real pencil sound
        self.play(Draw(Underline(note.find("hand"), "red")))
        self.wait(1)
```

```bash
kinetype preview hello.py        # live preview that updates each time you save
kinetype render hello.py -p      # 1080p60 with sound, then open it
```

No code at all? One line makes a beat-synced video:

```bash
kinetype stomp "Hey! This is *fast*\nBuilt for *people* who edit"
```

## What you can make

Each picture is a short scene from [examples/features.py](https://github.com/benseddikismail/Kinetype/blob/main/examples/features.py). Render one to hear it: `kinetype render examples/features.py Physics -p`.

<table>
<tr>
<td align="center" width="33%"><img src="https://raw.githubusercontent.com/benseddikismail/Kinetype/main/docs/media/physics.gif" alt="Letters fall, pile up and hop into place"><br><b>Physics</b><br><code>PileIn(t)</code></td>
<td align="center" width="33%"><img src="https://raw.githubusercontent.com/benseddikismail/Kinetype/main/docs/media/shatter.gif" alt="A word breaks into shards of glass"><br><b>Breaking</b><br><code>ShatterOut(t)</code></td>
<td align="center" width="33%"><img src="https://raw.githubusercontent.com/benseddikismail/Kinetype/main/docs/media/handwriting.gif" alt="Words written stroke by stroke with a pencil"><br><b>Handwriting</b><br><code>Write(t)</code></td>
</tr>
<tr>
<td align="center" width="33%"><img src="https://raw.githubusercontent.com/benseddikismail/Kinetype/main/docs/media/melody.gif" alt="Letters pop in one by one, each playing a note"><br><b>Melody</b><br><code>PopIn(t, melody="arch")</code></td>
<td align="center" width="33%"><img src="https://raw.githubusercontent.com/benseddikismail/Kinetype/main/docs/media/neon.gif" alt="A neon sign flickers on"><br><b>Neon</b><br><code>NeonOn(t)</code></td>
<td align="center" width="33%"><img src="https://raw.githubusercontent.com/benseddikismail/Kinetype/main/docs/media/departures.gif" alt="A split-flap departure board settles"><br><b>Split-flap</b><br><code>FlapIn(t)</code></td>
</tr>
<tr>
<td align="center" width="33%"><img src="https://raw.githubusercontent.com/benseddikismail/Kinetype/main/docs/media/liquid.gif" alt="One word melts into another"><br><b>Morphing</b><br><code>Morph(a, b)</code></td>
<td align="center" width="33%"><img src="https://raw.githubusercontent.com/benseddikismail/Kinetype/main/docs/media/emoji.gif" alt="Emoji bounce like rubber"><br><b>Emoji</b><br><code>Text("😂🔥🚀")</code></td>
<td align="center" width="33%"><img src="https://raw.githubusercontent.com/benseddikismail/Kinetype/main/docs/media/yourown.gif" alt="Letters spiral into place"><br><b>Your own motion</b><br><code>Custom(t, fn)</code></td>
</tr>
</table>

There are 29 entrances, 17 exits, 12 emphasis effects, 14 transitions, 16 frame effects and 10 backgrounds, along with 53 sounds. All of them are in the [reference](https://github.com/benseddikismail/Kinetype/blob/main/docs/reference.md).

### Text with weight

Letters are solid bodies made from their real outlines. Each collision makes its own sound: harder is louder, bigger is deeper, and the material sets the tone.

```python
from kinetype import *

class Weight(Scene):
    def construct(self):
        t = Text("FRAGILE 🔥", size=260)
        self.play(PileIn(t, material="wood"))       # rains down, clatters, hops into place
        self.wait(0.5)
        self.play(ShatterOut(t, material="glass"))  # cracks, then bursts into shards
```

### Text in tune

Give a scene a key and pitched sounds follow it. Letters can play a melody, and Kinetype can generate the backing track.

```python
from kinetype import *

class Song(Scene):
    key, bpm = "A minor", 112

    def construct(self):
        self.score("dreamy")                        # or "epic", "drive", "playful"
        t = Text("every letter\nis a note", size=200)
        self.play(PopIn(t, by="char", stagger=0.5, run_time=3, melody="arch"))
        self.wait(1)
```

### Text that follows your music

Kinetype finds the tempo, bars, drops and key of a song, so that words can land on them.

```python no-run
from kinetype import *

class Drop(Scene):
    def construct(self):
        self.music("song.mp3")
        t = Text("wait for it", size=200)
        self.play(BlurIn(t), React(t, "bass"))      # pulses with the bass
        self.to_drop()                              # holds until the drop
        self.remove(t)
        self.fx(Flash(), Shockwave())
        self.play(SlamIn(Text("NOW", "Anton", 600)))
        self.wait(2)
```

### Captions and overlays for a video editor

```python
from kinetype import *

words = [(0.0, 0.4, "Nobody"), (0.4, 0.7, "reads"), (0.7, 1.1, "boring"), (1.1, 1.7, "captions.")]
Captions(words, style="pop").render("captions.mov", transparent=True)      # ProRes with alpha

# From your own files:
#   words = captions_from_whisper("talk.json")      or captions_from_srt("talk.srt")
#   Captions(words, video="talk.mp4").render("captioned.mp4")
```

### Change anything

Select words or letters, animate any property, and layer camera effects. Backgrounds can be colours, generated patterns, photos or videos.

```python
from kinetype import *

class Tour(Scene):
    aspect = "9:16"                       # or 16:9, 1:1, 4:5, (w, h)
    background = Aurora()                 # or "red", "photo.jpg", "clip.mp4"
    look = [Grain(0.3), Vignette()]       # stays on for the whole video
    bpm = 120

    def construct(self):
        self.drums("stomp")
        title = Text("Make it\nmove", size=240, weight=900)
        self.play(PopIn(title, by="char", stagger=0.1))
        self.play(title.find("move").animate.set(color="yellow", scale=1.2))
        self.to_beat()                    # wait for the next beat
        self.play(ExplodeOut(title))
        n = Counter(0, "{:,.0f}", size=300)
        self.play(CountTo(n, 1_000_000), overlap=0.3)
        self.fx(Flash(), Shake())
        self.wait(1)
```

Longer scenes are in [examples/](https://github.com/benseddikismail/Kinetype/tree/main/examples).

## Use it with an AI agent

Add the Kinetype skill to your project for Claude Code and Codex:

```bash
kinetype skill install
```

Then ask, for example: *"Make a 10-second vertical intro for my app, with words falling like bricks."*

An agent cannot watch a video, so Kinetype gives it ways to check its work:

- `kinetype check video.py` lists text that is cut off, overlapping, too brief or hard to read, with a fix for each.
- `kinetype sheet video.py` puts the whole video into one image.
- [llms.txt](https://github.com/benseddikismail/Kinetype/blob/main/llms.txt) holds the API on one page, for any other assistant.

## How it works

```
Python scene  ──▶  timeline (plain data)  ──▶  Rust engine, all CPU cores  ──▶  ffmpeg  ──▶  mp4, mov, webm, gif
```

Python runs once to describe the scene and is never called while rendering. Each frame depends only on time, so frames render in parallel and the same scene always gives the same picture. No GPU or browser is needed.

On an M1 Max laptop, 1080p60 video renders at about 115 to 280 frames per second, encoding included. Complex scenes are at the lower end. [Design decisions](https://github.com/benseddikismail/Kinetype/blob/main/docs/design.md) explains the choices and their costs.

## When to use something else

- **[Manim](https://www.manim.community)** for mathematics, graphs and diagrams.
- **[Remotion](https://www.remotion.dev)** or **[HyperFrames](https://github.com/heygen-com/hyperframes)** if you want to build videos from web technology.
- **[librosa](https://librosa.org)** for audio analysis in general.

Kinetype does one thing: text that moves and sounds right.

## Status

Kinetype is young, and its API may change before 1.0. It is developed on macOS, and the tests also run on Linux and Windows. Known limits are listed at the end of the [design decisions](https://github.com/benseddikismail/Kinetype/blob/main/docs/design.md#known-limits).

## Contributing

Bug reports, animations, sounds and fixes are welcome, from people and from agents. Start with [CONTRIBUTING.md](https://github.com/benseddikismail/Kinetype/blob/main/CONTRIBUTING.md); agents should also read [AGENTS.md](https://github.com/benseddikismail/Kinetype/blob/main/AGENTS.md).

## Licence

[MIT](https://github.com/benseddikismail/Kinetype/blob/main/LICENSE). Videos you make are yours. Bundled fonts are under the [SIL Open Font License](https://github.com/benseddikismail/Kinetype/tree/main/python/kinetype/fonts/licenses).
