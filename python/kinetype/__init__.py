"""Kinetype: kinetic typography you can hear."""
from types import ModuleType as _ModuleType

from . import animations, backgrounds, colors, easing, effects, elements, sound, transitions
from ._core import AUTO, CENTER, DOWN, LEFT, RIGHT, UP
from .animations import *  # noqa: F401,F403
from .backgrounds import *  # noqa: F401,F403
from .colors import BLACK, BLUE, CYAN, GRAY, GREEN, INK, MINT, ORANGE, PAPER, PINK, PURPLE, RED, WHITE, YELLOW, alpha
from .easing import EASINGS, bezier, spring, steps
from .effects import *  # noqa: F401,F403
from .elements import *  # noqa: F401,F403
from .scene import ASPECTS, QUALITY, Scene
from .music import Key, Music, analyze, note
from .physical import *  # noqa: F401,F403
from .sound import MOODS, PACKS, SOUNDS, TUNED, Sound
from .templates import Captions, HandwrittenNote, Quote, Stomp, captions_from_srt, captions_from_whisper
from .transitions import *  # noqa: F401,F403

# Earlier names.
Beats, detect_beats = Music, analyze

__version__ = "0.2.1"

# "from kinetype import *" gives you the vocabulary, not the submodules.
__all__ = [_n for _n, _v in list(globals().items()) if not _n.startswith("_") and not isinstance(_v, _ModuleType)]
