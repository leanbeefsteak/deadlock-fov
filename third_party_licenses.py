"""Writes the licence notices of everything built into the exe. Run: python third_party_licenses.py <output file>"""
import html
import json
import re
import subprocess
import sys
from pathlib import Path

TARGET = "x86_64-pc-windows-msvc"
NOTICE = re.compile(r"licen[sc]e|copying|copyright|notice", re.I)
FONT_NOTES = {"Hack-Regular.txt", "OFL.txt", "UFL.txt", "egui-icons.txt"}


def run(*command):
    return subprocess.run(command, check=True, capture_output=True, encoding="utf-8").stdout


tree = run("cargo", "tree", "--locked", "-e", "normal", "--prefix", "none", "--target", TARGET, "-f", "{p}")
used = {tuple(line.split()[:2]) for line in tree.splitlines() if line}
packages = [p for p in json.loads(run("cargo", "metadata", "--locked", "--format-version", "1"))["packages"]
            if p["source"] and (p["name"], "v" + p["version"]) in used]
assert len(packages) == len(used) - 1, "some libraries are missing"  # all but this app itself

users = {}  # notice text -> the libraries it belongs to, so shared texts appear once
for p in packages:
    name = f'{p["name"]} {p["version"]} ({p["license"]})'
    folder = Path(p["manifest_path"]).parent
    files = [f for f in sorted(folder.rglob("*"))
             if f.is_file() and f.suffix != ".rs" and (NOTICE.search(f.name) or f.name in FONT_NOTES)]
    for file in files:
        users.setdefault(file.read_text("utf-8", "replace").strip(), []).append(name)
    if not files:
        authors = ", ".join(re.sub(r"\s*<.*?>", "", a) for a in p["authors"]) or "its authors"
        users.setdefault(f"Copyright (c) {authors}\n{p['repository']}\n"
                         "Used under the licence named above; its full text appears elsewhere in this file.", []).append(name)

rust = Path(run("rustc", "--print", "sysroot").strip(), "share/doc/rust/COPYRIGHT-library.html").read_text("utf-8")
rust = re.sub(r"<(style|head).*?</\1>|<[^>]+>", "", rust, flags=re.S)
users[re.sub(r"\n\s*\n+", "\n\n", html.unescape(rust)).strip()] = ["Rust standard library (MIT OR Apache-2.0)"]

line = "=" * 80
with open(sys.argv[1], "w", encoding="utf-8") as out:
    out.write("Deadlock FOV contains the following free software and fonts.\n")
    for text, names in users.items():
        out.write(f"\n{line}\n" + "\n".join(sorted(set(names))) + f"\n{line}\n\n{text}\n")
