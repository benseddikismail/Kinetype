"""Every Python block in the docs must run and render."""
import re
from pathlib import Path

import kinetype
import pytest
from kinetype import Scene

ROOT = Path(__file__).parent.parent
BLOCKS = [(f, i, b) for f in ("README.md", "docs/guide.md", "llms.txt", "skills/kinetype/references/recipes.md") for i, b in enumerate(re.findall(r"```python\n(.*?)```", (ROOT / f).read_text(encoding="utf-8"), re.S))]


@pytest.mark.parametrize("file,i,code", BLOCKS, ids=[f"{f}-{i}" for f, i, _ in BLOCKS])
def test_code_block(file, i, code, tmp_path, monkeypatch):
    monkeypatch.chdir(tmp_path)
    real = Scene.render
    monkeypatch.setattr(Scene, "render", lambda self, out=None, **kw: real(self, out, **{"quality": "draft", "progress": False, **kw}))
    ns = {"__name__": f"doc{i}"}
    exec(compile(code, f"{file}#{i}", "exec"), ns)
    for v in list(ns.values()):
        if isinstance(v, type) and issubclass(v, Scene) and v.__module__ == ns["__name__"]:
            s = v()
            s.snapshot([0, s.duration / 2, s.duration], resolution=(160, 160))


def test_llms_txt_names_exist():
    text = (ROOT / "llms.txt").read_text(encoding="utf-8")
    lines = [l.split(":", 1)[1] if ":" in l[:22] else l for l in text.splitlines() if re.match(r"(In|Out|In, special|Out, special|Emphasis|Combine): |CrossFade|Shake|Solid", l)]
    names = set(re.findall(r"\b[A-Z][a-z]+[A-Za-z]*\b", " ".join(lines))) - {"Endless", "For", "False"}
    assert len(names) > 60 and not [n for n in names if not hasattr(kinetype, n)]


def test_versions_agree():
    v = re.search(r'^version = "(.+)"', (ROOT / "pyproject.toml").read_text(encoding="utf-8"), re.M)[1]
    assert kinetype.__version__ == v
    assert f'version = "{v}"' in (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    assert f"## {v}" in (ROOT / "CHANGELOG.md").read_text(encoding="utf-8")


@pytest.mark.parametrize("doc", sorted(p for p in [*ROOT.glob("*.md"), *(ROOT / "docs").glob("*.md"), *(ROOT / "examples").glob("*.md"), *(ROOT / "skills").rglob("*.md")]), ids=lambda p: str(p.relative_to(ROOT)))
def test_links_point_to_files(doc):
    text = re.sub(r"```.*?```", "", doc.read_text(encoding="utf-8"), flags=re.S)
    links = re.findall(r"\]\(([^)\s]+)\)", text) + re.findall(r'(?:href|src)="([^"]+)"', text)
    if doc.name == "README.md" and doc.parent == ROOT:  # also shown on PyPI, where relative links break
        assert not [x for x in links if not re.match(r"https://|#", x)]
        links = [re.sub(r"https://(github\.com/benseddikismail/Kinetype/(blob|tree|raw)|raw\.githubusercontent\.com/benseddikismail/Kinetype)/main/", "", x) for x in links]
    missing = [x for x in links if not re.match(r"https?:|#|mailto:", x) and not (doc.parent / x.split("#")[0]).exists()]
    assert not missing


def test_readme_counts():
    from kinetype import animations as a
    from kinetype import backgrounds as b
    from kinetype import effects as e
    from kinetype import transitions as t

    r = (ROOT / "README.md").read_text(encoding="utf-8")
    want = f"{len(a.ENTRANCES)} entrances, {len(a.EXITS)} exits, {len(a.EMPHASIS)} emphasis effects, {len(t.TRANSITIONS)} transitions, {len(e.EFFECTS)} frame effects and {len(b.BACKGROUNDS)} backgrounds"
    assert want in r


@pytest.mark.parametrize("path", sorted((ROOT / "examples").glob("*.py")), ids=lambda p: p.stem)
def test_examples_build(path):
    from kinetype.cli import _load

    for c in _load(str(path)):
        if c.__name__ != "Gallery":
            s = c()
            s.snapshot([0.5, s.duration - 0.1], resolution=(160, 90))
