"""Launch an extracted package with no source tree or compiler on PATH."""

from contextlib import contextmanager
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
from urllib.request import Request, urlopen


@contextmanager
def serve():
    env = dict(os.environ, PATH="", KANRI_ADDR="127.0.0.1:0", KANRI_DB_PATH=str(db))
    with subprocess.Popen([exe], cwd=work, env=env, stdout=subprocess.PIPE, text=True) as server:
        try:
            line = server.stdout.readline().strip()
            assert line.startswith("Kanri listening on http://127.0.0.1:"), line
            yield line.split()[-1]
        finally:
            server.terminate()
            server.wait(timeout=10)


def fetch(path, data=None):
    request = Request(base + path)
    if data is not None:
        request.add_header("Content-Type", "application/json")
        request.data = json.dumps(data).encode()
    with urlopen(request, timeout=5) as response:
        return response.read()


with tempfile.TemporaryDirectory() as temp:
    work = Path(temp)
    db = work / "kanri test.sqlite3"
    archive, = Path(sys.argv[1]).glob("kanri-v*")
    shutil.unpack_archive(archive, work)
    folder, = work.iterdir()
    exe = folder / ("kanri.exe" if os.name == "nt" else "kanri")
    for filename in ["LICENSE", "SOURCE.txt", "THIRD-PARTY.txt", "README.md"]:
        assert (folder / filename).stat().st_size > 0
    with serve() as base:
        assert fetch("/health") == b""
        html = fetch("/")
        for asset in ["/preview/app.js", "/preview/style.css"]:
            assert asset.encode() in html and fetch(asset)
        issue = json.loads(fetch("/issues", {"title": "Keep me"}))
        assert db.is_file()
    with serve() as base:
        assert json.loads(fetch("/issues/" + issue["id"]))["title"] == "Keep me"
    print(f"Verified {archive.name}")
