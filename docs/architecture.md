# Architecture

```
your scene.py
   │  construct() runs once
   ▼
python/kinetype      Scene, elements, animations → plain data (scene.timeline())
   │  JSON
   ▼
crates/ (Rust)      every core renders frames; sound is mixed separately
   │  raw frames + WAV
   ▼
ffmpeg              mp4, mov, webm, gif, png
```

## Python: `python/kinetype/`

| File | Role |
|---|---|
| `scene.py` | The clock, shots, backgrounds, music, and export to timeline data |
| `elements.py` | Text, shapes, media, groups; state changes become tracks in `Element._apply` |
| `animations.py` | All animations. `Animation.begin` resolves targets and stagger, then calls `build` |
| `physical.py` | Simulated and material animations, morphing, music-driven motion |
| `music.py` | Keys, scales, melodies, and the result of listening to a song |
| `check.py`, `preview.py`, `preview.html` | Automatic review; live preview server and page |
| `skills.py`, `skill/` | Installer and copy of the agent skill (source: `skills/kinetype`) |
| `transitions.py`, `effects.py`, `backgrounds.py` | Thin descriptions; the pixels are made in Rust |
| `sound.py`, `easing.py`, `colors.py` | Sounds, sound packs, drum patterns, generated scores, curves, colours |
| `templates.py` | `Stomp`, `HandwrittenNote`, `Quote`, `Captions` |
| `output.py`, `cli.py` | Encoder options, stills, contact sheets, the `kinetype` command |

## Rust: `crates/kinetype-engine/src/`

| File | Role |
|---|---|
| `ir.rs` | The scene format and track evaluation |
| `font.rs` | Font lookup, fallback, shaping, right-to-left text, line layout |
| `emoji.rs` | Colour glyphs: records COLR drawing steps, caches pictures, perspective |
| `physics.rs` | Letter shapes, rigid-body simulation, fracture into shards |
| `music.rs` | Tempo, beats, bars, drops, key and band levels of a song |
| `pen.rs` | Handwriting: skeleton, strokes, timing |
| `render.rs` | A frame: transforms, perspective, motion blur, glow, shadow |
| `background.rs`, `media.rs` | Generated backgrounds, photos, video decoding |
| `post.rs` | Frame effects and transitions |
| `audio.rs` | Synthesis, reverb, struck materials, ducking, limiter |
| `encode.rs` | Threads, frame ordering, the ffmpeg pipe |
| `raster.rs` | Blur, resampling and compositing |
| `lib.rs` | Python bindings |

## A track

```json
{"p": "scale", "u": "char", "t": 1.0, "d": 0.3, "delays": [0, 0.05, null], "k": [[0, 4.5, 2], [1, 1, 0]]}
```

Property `scale`, for each `char`, starts at 1.0 s and lasts 0.3 s. Each unit has its own delay; `null` leaves a unit alone. Keys are position, value, and the index of the easing table to use up to the next key. By default a track holds its first value before it starts and its last value after it ends; `pre`, `post`, `since` and `until` change that.

## A frame

1. Find the shot. During a transition, render both shots and combine them.
2. For each layer, evaluate its tracks and combine char, word, line and object transforms.
3. Estimate how far anything moves while the shutter is open and pick a sample count.
4. Draw, then add layer effects (glow, shadow, echo, clipping).
5. Apply frame effects and convert to YUV.

Workers take frame numbers from a counter. A writer puts frames back in order. Workers may only run a limited distance ahead, which bounds memory and keeps video backgrounds inside the decoder's window.

## Changing it

[CONTRIBUTING.md](../CONTRIBUTING.md) has the setup and recipes for adding animations, sounds, effects and backgrounds.
