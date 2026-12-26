"""Copy the skill and llms.txt to every place that ships them.

skills/kinetype is the source. The package carries a copy, so that
``kinetype skill install`` works without the repository.
"""
import shutil
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "skills" / "kinetype"
DST = ROOT / "python" / "kinetype" / "skill" / "kinetype"


def main() -> None:
    shutil.copyfile(ROOT / "llms.txt", SRC / "references" / "api.md")
    shutil.rmtree(DST, ignore_errors=True)
    shutil.copytree(SRC, DST)


if __name__ == "__main__":
    main()
    print(f"Copied to {DST}")
