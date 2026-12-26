# Contributing to Kinetype

Thank you for helping. Contributions written by people, by AI agents, or by both are welcome and held to the same standard. If you are an agent, read [AGENTS.md](AGENTS.md) first.

Good places to start: a new animation or example (Python only), a font, support for another platform, a clearer error message, or a bug report with a small scene that shows the problem. For a large change, such as a new subsystem or a change to the public API, please open an issue before you write code.

## Set up

You need Python 3.9 or newer and [Rust](https://rustup.rs).

```bash
git clone https://github.com/benseddikismail/Kinetype.git
cd Kinetype
python -m venv .venv
source .venv/bin/activate            # Windows: .venv\Scripts\activate
pip install "maturin>=1.7,<2" numpy pillow pytest ruff imageio-ffmpeg
maturin develop --release
pytest
```

The first engine build takes a few minutes; later ones take seconds. Always use `--release`: a debug engine is too slow to work with. Python changes apply immediately. After a Rust change, run `maturin develop --release` again.

## Before you open a pull request

```bash
python scripts/check.py --fix
```

This formats, lints, regenerates derived files and runs the tests, as CI does. Then:

- Keep one topic per pull request.
- Add a test for each behaviour you add or fix.
- For visual changes, attach a contact sheet (`kinetype sheet scene.py`) or a short clip.
- For new or changed sounds, attach a short video or WAV, and **say whether a person has listened to it**. Tests cannot tell whether a sound is pleasant.
- Update [CHANGELOG.md](CHANGELOG.md) under "Unreleased" if users will notice the change.
- If AI tools wrote a substantial part, say so. You are responsible for every line, so review it first.

## Where things are

| Path | Contents |
|---|---|
| `python/kinetype/` | The public API: scenes, text, animations, sound, command line |
| `crates/kinetype-engine/` | The Rust engine: rendering, physics, audio, music analysis |
| `tests/` | Tests, one file per topic |
| `examples/` | Scenes to run and copy from |
| `docs/` | Guide, reference, architecture, design decisions |
| `skills/kinetype/` | The skill for AI assistants |
| `scripts/` | Checks and generators |

[Architecture](docs/architecture.md) explains how a frame is made. [Design decisions](docs/design.md) explains why, including what was rejected.

Some files are generated, so do not edit them by hand:

| File | Edit this instead | Then run |
|---|---|---|
| `docs/reference.md` | Docstrings and signatures | `python scripts/gen_reference.py` |
| `skills/kinetype/references/api.md` | `llms.txt` | `python scripts/sync_skill.py` |
| `python/kinetype/skill/` | `skills/kinetype/` | `python scripts/sync_skill.py` |
| `docs/media/` | `examples/features.py`, `examples/showcase.py` | `python scripts/make_media.py` |

## Recipes

### Add an animation

No Rust needed. In `python/kinetype/animations.py`:

```python no-run
class TiltIn(Animation):
    """Letters tip upright, one after another."""

    kind, run_time, by, stagger, sound = "in", 0.7, "char", 0.1, "swish"

    def build(self):
        self.move("rot", -40, 0, anchor=(0, 1))
        self.move("opacity", 0, 1, end=0.3)
```

1. Add the class to `ENTRANCES`, `EXITS` or `EMPHASIS`. The shared tests in `tests/test_catalogue.py` then cover it: an entrance must end exactly in the resting pose, an exit must leave nothing behind, and an emphasis must move.
2. Add it to `llms.txt`, and update the counts in the README.
3. Look at it: `kinetype render examples/gallery.py Entrances -q medium -p`.

### Add a sound

In `crates/kinetype-engine/src/audio.rs`, add an entry to the sound list at the top, an arm to `synth`, and a level in `level`. If it plays a note, add its base note to `TUNED` in `python/kinetype/sound.py`. Tests check that it starts on time, does not clip and has no offset. Then listen to it: `kinetype sounds --save sounds/`.

### Add a frame effect or a transition

1. Write the pixels in `crates/kinetype-engine/src/post.rs`: an arm in `apply` for an effect, or in `transition`.
2. Describe it in `python/kinetype/effects.py` or `transitions.py`, and add it to the `EFFECTS` or `TRANSITIONS` list.

An effect must depend only on time, seed and its options, never on the previous frame.

### Add a background

Add the drawing to `draw` in `background.rs`, a class to `backgrounds.py`, and the class to `BACKGROUNDS`.

### Add a font

Bundled fonts must be under the SIL Open Font License, and must add something the current set lacks, since each one makes the download larger. Put the font in `python/kinetype/fonts/` and its licence in `fonts/licenses/`.

## Rules the code depends on

- **A frame is a pure function of time.** Frames render in parallel and in any order. Simulations run once, while the scene is built, and become tracks.
- **The same input gives the same video.** Take randomness from the scene's `seed`.
- **Python is never called while rendering.**
- **Sound belongs to motion.** Trigger it at the moment of contact, not at the start of the animation.
- **Errors say what to do next.** Name the valid options or the fix.
- **New dependencies need a reason.** Small installs matter. Discuss them in an issue first.

## Style

Python is checked by Ruff, Rust by rustfmt and Clippy; both allow long lines where they read like a table. Comments explain why. Docstrings are one plain sentence, because they become the reference. Every Python block in the docs is run by the tests; mark a block `python no-run` if it needs files the reader has to supply.

Write commit subjects in the imperative, for example "Add TiltIn entrance".

## Releases (maintainers)

1. Set the new version in `Cargo.toml`, `pyproject.toml` and `python/kinetype/__init__.py`. A test checks that they agree.
2. Move the "Unreleased" notes in the changelog under the new version.
3. Push to `main` and wait for CI and the Release workflow to pass. On `main`, Release is a trial: it builds and tests every package but publishes nothing.
4. Tag the commit `vX.Y.Z` and push the tag. Release now builds and tests again, checks that the tag matches the version, and publishes to PyPI. A published version can never be replaced, only followed by a new one.

Publishing needs a one-time [trusted publisher](https://docs.pypi.org/trusted-publishers/) set up on PyPI for this repository, with the environment name `pypi`.

By contributing, you agree that your work is released under the [MIT licence](LICENSE), and to follow the [code of conduct](CODE_OF_CONDUCT.md).
