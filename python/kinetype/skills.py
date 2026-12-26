"""Install the bundled agent skill."""
from __future__ import annotations

import os
import shutil
from pathlib import Path
from typing import Any, List

SOURCE = Path(__file__).parent / "skill" / "kinetype"


def targets(claude: bool, codex: bool, user: bool) -> List[Path]:
    """Folders in which Claude Code and Codex look for skills."""
    if not claude and not codex:
        claude = codex = True
    home = Path.home()
    out = []
    if claude:
        out.append((home if user else Path.cwd()) / ".claude" / "skills" / "kinetype")
    if codex:
        base = Path(os.environ.get("CODEX_HOME", home / ".codex")) / "skills" if user else Path.cwd() / ".agents" / "skills"
        out.append(base / "kinetype")
    return out


def install(claude: bool = False, codex: bool = False, user: bool = False) -> List[Path]:
    done = []
    for t in targets(claude, codex, user):
        mark = t / "SKILL.md"
        ours = mark.is_file() and "name: kinetype" in mark.read_text(encoding="utf-8")
        if t.is_symlink() or (t.exists() and not ours):
            raise SystemExit(f"kinetype: {t} exists and is not this skill; move it away first")
        t.parent.mkdir(parents=True, exist_ok=True)
        shutil.copytree(SOURCE, t, dirs_exist_ok=True)
        done.append(t)
    return done


def command(a: Any) -> None:
    if a.action == "path":
        print(SOURCE)
        return
    for t in install(a.claude, a.codex, a.user):
        print(f"Installed {t}")
    print("Start a new session, then ask for a video, e.g. \"make a 10 second kinetic typography intro for my app\".")
