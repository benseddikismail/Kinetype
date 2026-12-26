"""Run everything CI runs. Use this before opening a pull request.

    python scripts/check.py            # all checks
    python scripts/check.py --fix      # format and regenerate files first
"""
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PY = [sys.executable]
CODE = ["python", "scripts", "tests", "examples"]
GENERATED = [ROOT / "docs/reference.md", ROOT / "skills/kinetype/references/api.md"]


def run(title, cmd):
    print(f"\n== {title}", flush=True)
    return title if subprocess.run([str(c) for c in cmd], cwd=ROOT).returncode else None


def generated():
    """The generated files must match what the scripts produce."""
    before = [p.read_bytes() for p in GENERATED]
    failed = run("Generated files", [*PY, "scripts/gen_reference.py"]) or run("Skill copies", [*PY, "scripts/sync_skill.py"])
    if failed or [p.read_bytes() for p in GENERATED] != before:
        print("Generated files were out of date. They have been rewritten: commit them.")
        return "Generated files"


def main():
    fix = "--fix" in sys.argv
    if fix:
        run("Fix Python", [*PY, "-m", "ruff", "check", "--fix", *CODE])
        run("Format Rust", ["cargo", "fmt", "--all"])
        generated()
    failed = [
        run("Python lint", [*PY, "-m", "ruff", "check", *CODE]),
        run("Rust format", ["cargo", "fmt", "--all", "--check"]),
        run("Rust lint", ["cargo", "clippy", "--release", "--all-targets", "--", "-D", "warnings"]),
        generated(),
        run("Tests", [*PY, "-m", "pytest", "-q"]),
    ]
    failed = [f for f in failed if f]
    print("\nFailed: " + ", ".join(failed) if failed else "\nAll checks passed.")
    sys.exit(bool(failed))


if __name__ == "__main__":
    main()
