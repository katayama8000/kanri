"""Bundle the native release executable and notices for its locked dependencies."""

import json
from pathlib import Path
import platform
import shutil
import subprocess
import tempfile


def output(*args):
    return subprocess.check_output(args, text=True).strip()


host = output("rustc", "-vV").split("host: ")[1].splitlines()[0]
metadata = json.loads(output("cargo", "metadata", "--locked", "--format-version", "1",
                             "--filter-platform", host))
root = next(p for p in metadata["packages"] if p["name"] == "kanri")
version = "v" + root["version"]
tag = output("git", "rev-parse", "HEAD")
windows = platform.system() == "Windows"
exe = "kanri.exe" if windows else "kanri"
name = f"kanri-{version}-{host}"
dist = Path("target/dist").resolve()
dist.mkdir(exist_ok=True)

with tempfile.TemporaryDirectory() as temp:
    folder = Path(temp) / name
    folder.mkdir()
    shutil.copy2(Path(metadata["target_directory"]) / "release" / exe, folder)
    shutil.copy("LICENSE", folder)
    shutil.copy("docs/release.md", folder / "README.md")
    (folder / "SOURCE.txt").write_text(
        f"https://github.com/katayama8000/kanri/tree/{tag}\n", encoding="utf-8"
    )
    with (folder / "THIRD-PARTY.txt").open("w", encoding="utf-8") as notices:
        for package in metadata["packages"]:
            if not package["source"]:
                continue
            base = Path(package["manifest_path"]).parent
            files = sorted(p for p in base.iterdir() if p.is_file()
                           and p.name.upper().startswith(("LICENSE", "NOTICE", "COPYING")))
            if not files:
                raise RuntimeError(f"Review missing notices for {package['name']}")
            print(package["name"], package["version"], package["license"], file=notices)
            for path in files:
                print(path.name, path.read_text(encoding="utf-8"), sep="\n", file=notices)
    print(shutil.make_archive(str(dist / name), "zip" if windows else "gztar", temp, name))
