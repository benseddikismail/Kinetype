---
name: kinetype
description: Create kinetic typography videos with synchronized sound using the Kinetype Python library. Use when the user wants animated text, a lyric or quote video, captions for a clip, a promo or title sequence, handwriting animation, a text overlay for a video editor, or motion synced to music, or when a file imports kinetype.
---

# Kinetype

You write a Python `Scene`; Kinetype renders video and sound. Your job is direction: few words, strong timing, one idea per moment.

## Before writing

Check that it is installed: `kinetype --version`. If not, tell the user it is needed and ask before installing (`pip install kinetype`; if it is not on PyPI, `pip install git+https://github.com/benseddikismail/Kinetype`, which needs Rust).

Settle these from the request, or choose and say what you chose. Do not ask about all of them:
- Format: `aspect` 9:16 for TikTok, Reels and Shorts; 16:9 otherwise. Length: 6 to 15 s unless told otherwise.
- The words. Cut them to what must be read. Never invent facts, prices, quotes or claims about the user's product.
- One look. Read [references/styles.md](references/styles.md) and commit to a single style.
- Sound: a song from the user, `self.score(...)`, or effects only. Never download music.

## The loop

1. Write `video.py`. The full API is in [references/api.md](references/api.md); only use names listed there.
2. `kinetype check video.py`. Fix every problem it reports.
3. `kinetype sheet video.py -n 24 --cols 6`, then **look at the image**. For fast moments add `--start 2 --end 3`. Ask yourself: is there one clear focus in each frame? Any empty stretch? Does each scene look different from the last?
4. Fix, repeat 2 and 3 until both are clean.
5. `kinetype render video.py`. Tell the user where the file is and what they will see and hear.

You cannot hear the result. Say so when sound matters, and offer `kinetype preview video.py`, which the user can leave open while you edit.

## Timing decides whether it feels good

- Land fast, then hold: 0.15 to 0.35 s of motion, then stillness long enough to read.
- Put arrivals on the beat: set `bpm`, call `self.to_beat()` before each important entrance.
- One word per half beat in a stomp; full sentences need about 0.25 s per word.
- Contrast makes impact. A quiet moment before `ImpactIn` does more than a second impact.
- Two or three big moments per video. If everything shakes, nothing does.
- Vary the exit too: `cut()` is often stronger than an animation.

## Sound

Animations already carry sounds. Do not add `self.sound(...)` on top of them unless something is missing.
- Physical text (`PileIn`, `TumbleOut`, `ShatterOut`): pick the `material` that fits the meaning.
- Set `key` whenever there is a score, song or melody, so everything stays in tune.
- `melody=` suits one line per video, letter by letter, at an unhurried pace.
- Keep the score under the effects: `volume` 0.3 to 0.45.

## Mistakes to avoid

- `add()` before an entrance. The entrance shows the element.
- Reusing an element after `cut()` or `transition()`. Use `.copy()`.
- White text on a light background after `set_background`. Text keeps its colour.
- `run_time` is the total, stagger included. More letters means each moves faster.
- Text in the lowest 16% of a vertical video; app buttons cover it.

Recipes for common requests are in [references/recipes.md](references/recipes.md).
