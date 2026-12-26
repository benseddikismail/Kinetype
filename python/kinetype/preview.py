"""``kinetype preview video.py``: see and hear the scene, updated on every save.

A small server on this computer only. A fresh process builds the file each time,
so changes in helper modules count and a crash cannot take the preview down.
"""
from __future__ import annotations

import http.server
import json
import os
import re
import socketserver
import subprocess
import sys
import tempfile
import threading
import time
import traceback
import webbrowser
from pathlib import Path
from typing import Any, Dict, Optional


def _lanes(s: Any) -> Dict[str, Any]:
    items, dur = [], s.duration
    for shot in s._shots:
        end = shot["end"] if shot["end"] is not None else dur
        for e in shot["elements"]:
            name = getattr(e, "text", None) or type(e).__name__.lstrip("_")
            items.append({"name": str(name).replace("\n", " "), "text": hasattr(e, "spec") and hasattr(e, "text"), "a": round(e.start or 0, 3), "b": round(min(end if e.end is None else e.end, dur), 3)})
    cues = [{"name": c["sound"] if c["sound"] != "file" else Path(c["src"]).name, "t": round(c["t"], 3), "gain": round(c["gain"], 2), "d": round(c.get("dur") or 0, 2)} for c in s.timeline(640, 360, 30)["audio"]]
    fx = [{"name": p["kind"], "t": round(p["t"], 3)} for p in s._post if p["d"]] + [{"name": t["kind"], "t": round(t["t"], 3), "d": t["d"]} for t in s._transitions]
    return {"duration": dur, "items": items, "cues": cues, "fx": sorted(fx, key=lambda f: f["t"]), "w": s.width, "h": s.height}


def _worker(file: str, scene: str, out: str) -> None:
    """Runs in its own process: build, describe, render."""
    from .check import check
    from .cli import _load

    d = Path(out)
    try:
        t0 = time.time()
        res: Dict[str, Any] = {"scenes": []}
        for c in _load(file, scene):
            s = c()
            info = {"name": c.__name__, **_lanes(s)}
            f = d / f"{c.__name__}.mp4"
            w, h = s._size("low", None)
            s.render(f, resolution=(w, h), fps=30, crf=20, progress=False)
            info["issues"] = [{"t": i.time, "level": i.level, "text": i.message, "fix": i.fix} for i in check(s)]
            res["scenes"].append(info)
        res["took"] = round(time.time() - t0, 2)
    except SystemExit as e:
        res = {"error": str(e)}
    except BaseException:
        tb = traceback.format_exc().split("\n")
        # The user's own lines matter, not the loader's.
        k = next((i for i, x in enumerate(tb) if Path(file).name in x), 1)
        res = {"error": "\n".join(tb[k:]).strip()}
    (d / "state.json").write_text(json.dumps(res), encoding="utf-8")


class _Preview:
    def __init__(self, file: str, scene: str):
        self.file, self.scene = Path(file).resolve(), scene
        self.tmp = tempfile.TemporaryDirectory(prefix="kinetype-")
        self.version = 0
        self.state: Dict[str, Any] = {"busy": True, "version": 0}
        self.dirs: Dict[int, Path] = {}
        self.stop = False

    def stamp(self) -> Any:
        return sorted((str(p), p.stat().st_mtime_ns) for p in self.file.parent.glob("*.py") if p.is_file())

    def watch(self) -> None:
        old: Any = None
        while not self.stop:
            try:
                now = self.stamp()
            except OSError:
                now = old
            if now != old:
                old = now
                self.build()
            time.sleep(0.25)

    def build(self) -> None:
        self.state = {**self.state, "busy": True}
        v = self.version + 1
        d = Path(self.tmp.name) / str(v)
        d.mkdir()
        p = subprocess.run([sys.executable, "-X", "utf8", "-c", "import sys; from kinetype.preview import _worker; _worker(*sys.argv[1:])", str(self.file), self.scene, str(d)], cwd=os.getcwd(), capture_output=True, text=True, encoding="utf-8", errors="replace")
        f = d / "state.json"
        res = json.loads(f.read_text(encoding="utf-8")) if f.exists() else {"error": p.stderr[-3000:] or "the preview process stopped"}
        self.version = v
        self.dirs[v] = d
        if "error" in res:  # keep showing the last good version next to the error
            res = {**{k: x for k, x in self.state.items() if k in ("scenes", "media", "took")}, "error": res["error"]}
        else:
            res["media"] = v
        self.state = {**res, "version": v, "busy": False, "file": self.file.name}
        print(f"  {time.strftime('%H:%M:%S')}  " + ("error, see the page" if "error" in res else f"updated in {res['took']}s"))
        for k in [k for k in self.dirs if k < self.state.get("media", v) - 1]:
            for x in self.dirs.pop(k).glob("*"):
                x.unlink()


def _handler(pv: _Preview, port: int) -> type:
    page = (Path(__file__).parent / "preview.html").read_bytes()
    hosts = {f"127.0.0.1:{port}", f"localhost:{port}"}

    class H(http.server.BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.1"

        def log_message(self, *a: Any) -> None:
            pass

        def send(self, code: int, kind: str, body: bytes, **head: str) -> None:
            self.send_response(code)
            self.send_header("Content-Type", kind)
            self.send_header("Content-Length", str(len(body)))
            self.send_header("Cache-Control", "no-store")
            for k, v in head.items():
                self.send_header(k.replace("_", "-"), v)
            self.end_headers()
            self.wfile.write(body)

        def do_GET(self) -> None:
            # Refuse other host names, so that no website can read the preview.
            if self.headers.get("Host") not in hosts:
                return self.send(403, "text/plain", b"forbidden")
            path = self.path.split("?")[0]
            if path == "/":
                return self.send(200, "text/html; charset=utf-8", page)
            if path == "/state":
                return self.send(200, "application/json", json.dumps(pv.state).encode())
            m = re.fullmatch(r"/media/(\d+)/(\w+)\.mp4", path)
            f = pv.dirs.get(int(m[1]), Path("/nonexistent")) / f"{m[2]}.mp4" if m else None
            if not f or not f.is_file():
                return self.send(404, "text/plain", b"not found")
            data = f.read_bytes()
            r = re.fullmatch(r"bytes=(\d*)-(\d*)", self.headers.get("Range", ""))
            if r and (r[1] or r[2]):
                n = len(data)
                a = int(r[1]) if r[1] else max(n - int(r[2]), 0)
                b = min(int(r[2]), n - 1) if r[1] and r[2] else n - 1
                if a > b:
                    return self.send(416, "text/plain", b"", Content_Range=f"bytes */{n}")
                return self.send(206, "video/mp4", data[a : b + 1], Accept_Ranges="bytes", Content_Range=f"bytes {a}-{b}/{n}")
            self.send(200, "video/mp4", data, Accept_Ranges="bytes")

    return H


class _Server(http.server.ThreadingHTTPServer):
    daemon_threads = True

    def server_bind(self) -> None:
        # HTTPServer looks up this computer's name here, which can hang for many seconds on macOS.
        socketserver.TCPServer.server_bind(self)
        self.server_name, self.server_port = self.server_address[:2]

    def handle_error(self, *a: Any) -> None:  # browsers drop video requests all the time
        pass


def serve(file: str, scene: str = "", port: int = 7878, open_browser: bool = True, ready: Optional[Any] = None) -> None:
    if not Path(file).is_file():
        raise SystemExit(f"kinetype: no such file: {file}")
    pv = _Preview(file, scene)
    srv = None
    for p in ([port] if port == 0 else range(port, port + 20)):
        try:
            srv = _Server(("127.0.0.1", p), _handler(pv, p))
            break
        except OSError:
            continue
    if srv is None:
        raise SystemExit(f"kinetype: ports {port}-{port + 19} are in use; pass --port")
    if port == 0:
        srv.RequestHandlerClass = _handler(pv, srv.server_address[1])
    url = f"http://127.0.0.1:{srv.server_address[1]}"
    print(f"Preview of {file}: {url}  (Ctrl+C stops it)")
    threading.Thread(target=pv.watch, daemon=True).start()
    if ready:
        ready(srv, url)
    if open_browser:
        webbrowser.open(url)
    try:
        srv.serve_forever()
    except KeyboardInterrupt:
        print()
    finally:
        pv.stop = True
        srv.server_close()
        pv.tmp.cleanup()
