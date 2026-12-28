#!/usr/bin/env python3
"""Puts the assistant's program and papers together as an unsigned .cfplugin.

  pack.py <program> <system, such as windows-x86_64> <output file>

Signing is a separate step on the owner's computer (docs/plugins.md).
"""
import json, shutil, subprocess, sys, tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]


def licenses(to):
    """The license texts of everything built into the program."""
    host = next(l.split()[1] for l in subprocess.check_output(["rustc", "-vV"], text=True).splitlines() if l.startswith("host:"))
    meta = json.loads(subprocess.check_output(["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", host], cwd=HERE))
    parts = []
    for p in sorted(meta["packages"], key=lambda p: p["name"]):
        if p["name"] == "cardforge-assistant":
            continue
        folder = Path(p["manifest_path"]).parent
        texts = [f for f in sorted(folder.iterdir()) if f.is_file() and f.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE"))]
        if p["name"] == "llama-cpp-sys-2":
            shutil.copy(folder / "llama.cpp" / "LICENSE", to / "llama.cpp.txt")
        body = "\n\n".join(f.read_text(encoding="utf-8", errors="replace") for f in texts) or "(no license file in the package)"
        parts.append(f"{'=' * 70}\n{p['name']} {p['version']}: {p['license']}\n{p.get('repository') or ''}\n{'=' * 70}\n\n{body}")
    (to / "rust-packages.txt").write_text("\n\n".join(parts), encoding="utf-8")


def main():
    program, system, out = Path(sys.argv[1]), sys.argv[2], Path(sys.argv[3]).resolve()
    with tempfile.TemporaryDirectory() as t:
        folder = Path(t) / "package"
        shutil.copytree(HERE / "package", folder)
        shutil.copy(ROOT / "LICENSE", folder / "LICENSE.txt")
        (folder / "licenses").mkdir(exist_ok=True)
        licenses(folder / "licenses")
        (folder / "bin" / system).mkdir(parents=True)
        shutil.copy2(program, folder / "bin" / system / program.name)
        m = json.loads((folder / "plugin.json").read_text())
        m["programs"] = {system: f"bin/{system}/{program.name}"}
        (folder / "plugin.json").write_text(json.dumps(m, indent=2))
        subprocess.check_call(["cargo", "run", "-q", "--locked", "-p", "cardforge-core", "--example", "plugin_package", "--", "build", str(folder), str(out)], cwd=ROOT)


main()
