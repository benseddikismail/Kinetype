# Instructions for coding agents

Kinetype makes kinetic typography videos with synchronized sound. Python describes a scene; a Rust engine renders it.

This file is for agents that change **this repository**. To make videos **with** Kinetype, use [skills/kinetype/SKILL.md](skills/kinetype/SKILL.md) instead.

## Commands

```bash
maturin develop --release          # build the engine; needed after every Rust change
pytest -q                          # about 10 seconds
pytest -q tests/test_physics.py    # one topic
python scripts/check.py            # everything CI runs; must pass before you finish
python scripts/check.py --fix      # format and regenerate derived files first
```

Setup from nothing is in [CONTRIBUTING.md](CONTRIBUTING.md#set-up).

## Map

| Task | Start here |
|---|---|
| Animations | `python/kinetype/animations.py`; simulated ones in `physical.py` |
| Text, shapes, groups | `python/kinetype/elements.py` |
| Clock, music, scene options | `python/kinetype/scene.py` |
| Sound names, packs, scores | `python/kinetype/sound.py`; synthesis in `crates/kinetype-engine/src/audio.rs` |
| Drawing a frame | `crates/kinetype-engine/src/render.rs` |
| Effects and transitions | `crates/kinetype-engine/src/post.rs`, then `effects.py` or `transitions.py` |
| Fonts, shaping, emoji | `crates/kinetype-engine/src/font.rs`, `emoji.rs` |
| Command line | `python/kinetype/cli.py` |

`docs/architecture.md` has the full list and the data format. `docs/design.md` records what was rejected; read the relevant entry before proposing a different approach. Step-by-step recipes are in [CONTRIBUTING.md](CONTRIBUTING.md#recipes).

## Rules that must hold

1. A frame depends only on time, never on another frame. Bake simulations into tracks while the scene is built.
2. Same scene and seed, same pixels. Never use an unseeded random source or the clock.
3. The engine never calls Python while rendering.
4. An entrance ends exactly at rest. An exit leaves nothing visible.
5. A sound starts at the moment of contact and never clips.
6. Error messages name the fix.
7. Coordinates: origin at the centre, y down, short side 1080 units.

## Generated files: never edit by hand

`docs/reference.md`, `skills/kinetype/references/api.md`, `python/kinetype/skill/`, `docs/media/`. Edit the source and run the script; the table is in [CONTRIBUTING.md](CONTRIBUTING.md#where-things-are). `scripts/check.py --fix` handles all of them except `docs/media/`.

## Check your own work

- **Look.** Tests do not judge beauty. Run `kinetype sheet scene.py --start 1 --end 2 -o sheet.png` and open the image. Check the frames in the middle of the motion, not only the last one.
- **Check.** `kinetype check scene.py` finds cut-off, overlapping and unreadable text.
- **Sound.** You cannot hear. Measure (peak, onset, pitch) and tell the user it has not been listened to.
- **Report honestly.** Say which checks you ran and what you could not verify.

## Common mistakes

- Testing old Rust code because `maturin develop --release` was not run.
- Adding an animation without adding it to its list, which leaves it out of the tests, gallery and reference.
- Changing the public API without updating `llms.txt`. Agents learn the library from that file.
- Reading or writing text without `encoding="utf-8"`, which breaks on Windows.
- Committing rendered videos. Output belongs in `out/`, which Git ignores.
- Adding a dependency, a font or a media file that was not asked for.

Do not push, publish or open pull requests unless the user asked for it.
