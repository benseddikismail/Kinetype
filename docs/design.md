# Design decisions

Each entry gives the choice, the reason, and what was given up. Numbers are from an M1 Max (10 cores) at 1080p60.

## 1. A Rust engine with a Python API

**Why.** Rendering is pixel work that needs to be fast; authoring needs to be pleasant. Python is what manim users know and what AI assistants write most reliably. Rust gives C++-class speed, safe threading, and one `pip install` with no compiler for users once wheels are published.

**Rejected.** *Pure Python*: per-pixel work is far too slow, and NumPy still struggles with thousands of small glyph operations. *C++*: similar speed, but packaging for three operating systems is painful and data races are easy to write. *A Rust API only*: a compile step for each tweak would ruin the creative loop. *A browser engine (as in Remotion)*: heavy to install, slow to capture, and not exactly reproducible.

**Cost.** Contributors to the engine need a Rust toolchain. Contributors of animations do not: those are all in Python.

## 2. Python describes, Rust renders

`construct()` runs once and produces plain data: layers, tracks and sound cues (`scene.timeline()` shows it). The engine never calls Python while rendering.

**Why.** It avoids the global interpreter lock, so every core renders. Each frame is a pure function of time, so frames can be made in any order, a still at 0:42 costs one frame, and output is deterministic. Easings and `Custom` functions are Python but are sampled up front into tables.

**Cost.** No per-frame Python callbacks, so motion that depends on simulation state has to be computed first and passed to `Custom`.

## 3. CPU rasterising, not GPU

**Why.** Kinetic typography is a few large shapes per frame, which a CPU handles well. It works in containers, CI and AI sandboxes without a GPU, gives the same pixels every time, and avoids driver bugs. Frames are independent, so it scales with cores. Encoding, not drawing, is often the limit: the starter scene draws and encodes at 207 frames/s with software H.264 and 278 with the hardware encoder.

**Cost.** Full-frame per-pixel effects are the slowest part. Generated backgrounds such as `Rays` and `Dots` run at about 200 to 230 frames/s before encoding, compared with about 1,000 for plain ones. A GPU backend could be added behind the same scene data later.

## 4. Animations are additive and multiplicative tracks

Every animation contributes to properties: positions add, scales and opacities multiply, across four levels (text, line, word, char).

**Why.** Effects compose without knowing about each other. A text can float, while one word pulses, while a letter changes colour. There is no "which animation owns x" problem.

**Cost.** Absolute setters need care: raising opacity again must retire the earlier dimming, and replaying an entrance must not rewrite the past. Both are handled in the Python layer and covered by tests.

## 5. Handwriting recovered from outlines

Fonts store outlines, not strokes. The engine thins each glyph to a skeleton, traces it into strokes, joins strokes that continue straight through a crossing, orders them as a hand would, and times them with the two-thirds power law (hands slow down in curves). The result is an arrival time for every pixel of the glyph.

**Why.** It works with any font and script, and the finished frame is exactly the original glyph.

**Rejected.** *Single-line fonts*: few exist and they look mechanical. *A left-to-right wipe*: instantly looks fake. *Stroking a path with a brush*: does not match the letter's real shape. *Hand-authored stroke data*: beautiful, but only for the fonts someone annotates.

**Cost.** Stroke order is a good guess, not calligraphic truth. Very bold fonts look like a marker rather than a pen.

## 6. All sound is synthesised

**Why.** There is no licensing risk for users who monetise videos, no large downloads, and full control of pitch, length and brightness. Above all, handwriting can be generated from the *actual* pen speed. In the test suite, pen loudness and newly drawn ink correlate at above 0.8 and line up within a frame.

**Rejected.** *Sample packs*: licences vary, repeats are noticeable, and a looped scribble never matches the strokes.

**Cost.** Synthesis is less rich than a studio recording. Any sound can be replaced with a file.

## 7. Sound is on by default

**Why.** The satisfying part of kinetic typography is hearing the hit. Making it automatic means a first render already feels finished. Sounds in fast staggers are thinned and quietened so they do not become noise, panned by screen position, and the mix goes through a limiter so it never clips. `sound=None`, `sfx_volume` and `volume=0` turn it down or off.

## 8. Adaptive motion blur

Fast frames are averaged from up to 24 sub-frames spread over a 180° shutter; still frames cost nothing extra. A slam covers hundreds of pixels per frame, and without blur it strobes. Set `motion_blur = 0` for a crisp, stop-motion look.

## 9. Coordinates: origin at the centre, y down, 1080 units

**Why.** Centred text is the common case, so (0, 0) is the default. Y-down matches CSS, Figma and After Effects, which is where this audience comes from. Fixing the short side at 1080 units means a design made for 16:9 keeps its text sizes at 9:16 and at any resolution.

**Cost.** It differs from manim's y-up. The `UP` and `DOWN` constants hide this.

## 10. `run_time` is the total time

As in manim, `run_time` includes the stagger. Adding a letter does not make the video longer, which matters when cutting to a beat.

## 11. Safe defaults

- Text that is too wide shrinks to fit. Overflow is the most common mistake in generated scenes.
- Errors name the fix: unknown fonts suggest similar ones, and `play(Text(...))` suggests `add`.
- The first look has motion blur, sound and good easing with no options set.

## 12. ffmpeg through `imageio-ffmpeg`

**Why.** Linking codecs into the engine would bring licensing and build trouble. A bundled executable gives every format with nothing to install. Conversion to YUV happens on the render threads, which cuts pipe traffic by more than half. Set `KINETYPE_FFMPEG` to use your own build.

## 13. Built for AI agents

- One flat namespace (`from kinetype import *`) and consistent options.
- [`llms.txt`](../llms.txt) holds the API on one page.
- `kinetype sheet` turns a video into a single labelled image. An agent can look, spot a problem and fix it, without watching a video.
- Code blocks in the docs are run by the tests, so assistants do not learn stale APIs.

## 14. Letters are rigid bodies, simulated once

*Chosen:* the outlines go through [Rapier](https://rapier.rs), an established Rust physics engine, while the scene is built. The result is baked into ordinary tracks at 60 samples per second, with samples on straight lines removed.

*Why:* fake bounces are easy to spot. Real contacts between real shapes are what makes a heap of letters satisfying. Baking keeps rule 2 intact: a frame is still a pure function of time, so frames render in parallel and in any order, and the same seed gives the same video.

*Rejected:* a simulation step per frame, which would force frames to render one after another; and bounding boxes, because an L that rests on an O must look right.

## 15. Collisions make the sound

*Chosen:* every sudden change of velocity that gravity does not explain is a contact. Its strength sets the volume, the size of the letter sets the pitch, its position sets the pan, and the material sets the timbre. Struck materials are modelled as a handful of decaying frequencies (modal synthesis) plus a short burst of noise.

*Why:* this is the clearest case of the library's main idea, sound that comes from the motion. An editor would need to place dozens of samples by hand for one falling word. Very soft contacts are dropped and dense ones thinned, since forty clicks in a tenth of a second is noise.

## 16. One key for everything

*Chosen:* a scene has an optional `key`. Pitched sounds snap to it, `melody=` maps letters to steps of its scale, and `score()` builds chords from it. Unpitched sounds drift slightly at random; tuned ones never do.

*Why:* effects that clash with the music are what makes home-made edits sound cheap, and most people do not know the key of their song. So Kinetype finds it.

*Rejected:* shipping loops or generated audio files. A synthesised score adds nothing to the download, adapts to any tempo and length, and has no licence questions.

## 17. Listening to music: librosa's methods, not librosa

*Chosen:* a small analyser in Rust, written from the published methods that librosa made popular: mel-spectrogram onset strength, autocorrelation tempo, beat tracking by dynamic programming (Ellis, 2007) and Krumhansl key profiles. Bar starts come from bass and chord changes.

*Why:* librosa is excellent and much broader, but brings NumPy, SciPy and Numba along, which would be most of the install for one feature. The Rust version analyses a 24-second song in under a tenth of a second.

## 18. Bundled Noto Color Emoji

*Chosen:* Google's vector emoji (COLR v1), with its duplicate SVG table removed, 5 MB. Glyphs are rasterised once per size step and drawn as pictures.

*Why:* sharp when an emoji fills the frame, the same on every computer, and licensed for any use.

*Rejected:* the system's emoji by default. Apple's are bitmaps that blur when enlarged, and the licence of the artwork in published videos is unclear. `Text(emoji="Apple Color Emoji")` still works for those who want it.

## 19. A preview and a checker

*Chosen:* `kinetype preview` is a small local web server. It builds the file in a fresh process on every save and shows a real draft with real sound, so there is no second renderer that could disagree with the final one. `kinetype check` measures what is on screen: cut-off, overlap, contrast, reading time, empty stretches, flashes. The idea of giving agents a linter for videos comes from [HyperFrames](https://github.com/heygen-com/hyperframes).

*Why:* an AI cannot watch a video. A list of concrete problems with fixes is something it can act on. The server listens on this computer only and refuses requests for other host names.

## 20. One skill, two assistants

*Chosen:* `skills/kinetype` is the only source. Claude Code and Codex read the same `SKILL.md` format, so the installer copies one folder to two places. The API page inside it is `llms.txt`, copied by a script, and a test fails if the copies differ. By default it installs into the current project, because writing to someone's home folder should be their decision.

## Known limits

- Emoji keep their own colours: `Recolor`, outlines, gradients and `Morph` do not affect them.
- Physics treats an emoji as round, and a letter as a few convex parts. Shards pass through each other, which looks the same at speed and avoids jitter.
- Key detection cannot always tell a major key from its relative minor (C major and A minor have the same notes). Sounds stay in tune either way. Set `key` yourself to be sure.
- Tempo, bars and key were verified on generated songs and click tracks, where the right answer is known, not on a large set of commercial recordings.
- The preview shows a draft at 480p and 30 fps, rebuilt in full after each save. It is fast for clips under a minute; longer ones take proportionally longer.
- Italics need a font with an italic style; the bundled fonts are upright.
- Kinetype has been built and tested on macOS (Apple silicon) only so far. Nothing in it is specific to macOS, but Windows and Linux are untested.
- The sounds were tuned with measurements and spectrograms, not in a studio. Feedback from good ears is welcome.
