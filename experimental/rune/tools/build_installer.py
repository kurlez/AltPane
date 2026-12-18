"""Build and package AltPane Rune for Windows x64 (Python 3.11+, NSIS 3.11+)."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tomllib


ROOT = Path(__file__).resolve().parent.parent


def release(target):
    result = subprocess.run(
        ["cargo", "build", "--locked", "--release", "--target", target,
         "--message-format=json-render-diagnostics"],
        cwd=ROOT, check=True, stdout=subprocess.PIPE,
    )
    exe = None
    required = {"uber-shaders", "layer-effects"}
    missing = required
    for line in result.stdout.splitlines():
        msg = json.loads(line)
        if msg["reason"] != "compiler-artifact":
            continue
        name = msg["target"]["name"]
        if name == "rune_render":
            missing = required.difference(msg["features"])
        if name == "altpane-rune" and msg["executable"]:
            exe = Path(msg["executable"])
    if missing:
        raise SystemExit("Missing rune-render features: " + ", ".join(sorted(missing)))
    if not exe:
        raise SystemExit("Cargo did not produce altpane-rune.exe")
    return exe


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", default="x86_64-pc-windows-msvc",
                        choices=["x86_64-pc-windows-msvc", "x86_64-pc-windows-gnu"])
    parser.add_argument("--makensis", default="makensis")
    parser.add_argument("--out", type=Path, default=ROOT / "target" / "installer")
    args = parser.parse_args()
    exe = release(args.target)
    version = tomllib.loads((ROOT / "Cargo.toml").read_text("utf-8"))["package"]["version"]
    out = args.out.resolve()
    out.mkdir(parents=True, exist_ok=True)
    setup = out / f"AltPane-Rune-Setup-{version}-x64.exe"
    flag = "/" if os.name == "nt" else "-"
    subprocess.run([
        args.makensis, f"{flag}WX", f"{flag}V2", f"{flag}INPUTCHARSET", "UTF8",
        f"{flag}DVERSION={version}", f"{flag}DEXE={exe}", f"{flag}DOUTPUT={setup}",
        str(ROOT / "installer" / "AltPane-Rune.nsi"),
    ], check=True)
    digest = hashlib.sha256(setup.read_bytes()).hexdigest()
    setup.with_suffix(".exe.sha256").write_text(f"{digest}  {setup.name}\n", encoding="ascii")
    print(f"{setup}\nSHA-256 {digest}")


if __name__ == "__main__":
    main()
