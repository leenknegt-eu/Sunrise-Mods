#!/usr/bin/env python3
"""Copies shared/*.rs into the ports and lists the blocks placement.rs turns.

A mod's crate can't depend on a path outside its folder, so each port holds copies. With
--check nothing is written and a stale copy fails.
"""
import glob, json, os, re, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
check = "--check" in sys.argv[1:]
stale = []


def put(path, text):
    old = open(path).read() if os.path.exists(path) else None
    if old != text:
        stale.append(os.path.relpath(path, ROOT))
        if not check:
            open(path, "w").write(text)


for port in sorted(glob.glob(f"{ROOT}/create-*")):
    lib = open(f"{port}/src/lib.rs").read()
    for name in ("create_kinetics", "held", "placement", "saved"):
        if re.search(rf"^mod {name};", lib, re.M):
            put(f"{port}/src/{name}.rs", open(f"{ROOT}/shared/{name}.rs").read())
    if re.search(r"^mod placement;", lib, re.M):
        ids = []
        for f in glob.glob(f"{port}/data/*/sunrise/block/**/*.json", recursive=True):
            declared = json.load(open(f)).get("state_properties", {})
            if "facing" in declared or "axis" in declared:
                ns, path = re.match(r".*/data/([^/]+)/sunrise/block/(.*)\.json$", f).groups()
                ids.append(f"{ns}:{path}")
        put(f"{port}/src/placed_blocks.txt", "".join(i + "\n" for i in sorted(ids)))

print("\n".join(stale) or "up to date")
sys.exit(1 if check and stale else 0)
