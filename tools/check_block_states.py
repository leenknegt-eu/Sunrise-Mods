#!/usr/bin/env python3
"""Finds block declarations the game refuses to start over, which `cargo sunrise-mod check` passes.

usage: tools/check_block_states.py [PORT_DIR...]   (default: every port)

Compares data/*/sunrise/block/**/*.json with the vanilla templates' properties: a property the
template already has, a default state or a state value (shapes, light, ...) for a combination the
block hasn't, a combination without a value, and a template or `sounds` that is no vanilla block.
It also finds tags outside data/<namespace>/tags/, as in a built-in data pack. BLOCKS_JSON is the game's datagen report; the
default is the launcher's newest.
"""
import glob, itertools, json, os, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
reports = glob.glob(os.path.expanduser(
    "~/.local/share/sunrise/launcher/versions/*/.local/datagen/out/reports/blocks.json"))
report = os.environ.get("BLOCKS_JSON") or max(reports, key=os.path.getmtime, default=None)
if not report:
    sys.exit("no blocks.json: set BLOCKS_JSON")
vanilla = json.load(open(report))
failed = 0


def text(value):
    return str(value).lower() if isinstance(value, bool) else str(value)


def values(spec):
    if spec.get("type") == "boolean":
        return ["true", "false"]
    if "values" in spec:
        return [text(v) for v in spec["values"]]
    if "min" in spec and "max" in spec:
        return [str(n) for n in range(spec["min"], spec["max"] + 1)]
    return None


def tables(node, name=""):
    if isinstance(node, dict):
        if isinstance(node.get("properties"), list) and isinstance(node.get("values"), dict):
            yield name, node
        else:
            for key, child in node.items():
                yield from tables(child, key)


def problems(block):
    own = {key: values(spec) for key, spec in block.get("state_properties", {}).items()}
    template = block.get("template")
    sounds = block.get("properties", {}).get("sounds")
    for key, name in (("template", template), ("sounds", sounds)):
        if isinstance(name, str) and name.startswith("minecraft:") and name not in vanilla:
            yield f"{key}: {name} is not a block"
    if template and template not in vanilla:
        return
    base = vanilla.get(template, {}).get("properties", {})
    for key in own.keys() & base.keys():
        yield f"state_properties.{key} is already on {template}"
    props = {**base, **own}
    for key, value in block.get("default_state", {}).items():
        if key not in props:
            yield f"default_state.{key} is not a property"
        elif props[key] and text(value) not in props[key]:
            yield f"default_state.{key} can't be {text(value)}"
    for name, table in tables({k: v for k, v in block.items() if k != "state_properties"}):
        missing = [p for p in table["properties"] if p not in props]
        if missing:
            yield f"{name}: no property {', '.join(missing)}"
            continue
        lists = [props[p] for p in table["properties"]]
        if None in lists:
            continue
        combos = {",".join(c) for c in itertools.product(*lists)}
        if extra := sorted(table["values"].keys() - combos):
            yield f"{name}: values for unknown states {extra[:4]}"
        if table.get("default") is None and (left := sorted(combos - table["values"].keys())):
            yield f"{name}: no value for {left[:4]}"


for port in sys.argv[1:] or sorted(glob.glob(f"{ROOT}/*/sunrise-mod.toml")):
    port = port.removesuffix("/sunrise-mod.toml")
    for file in sorted(glob.glob(f"{port}/data/*/sunrise/block/**/*.json", recursive=True)):
        for problem in problems(json.load(open(file, encoding="utf-8-sig"))):
            failed += 1
            print(f"{os.path.relpath(file, ROOT)}: {problem}")
    for file in glob.glob(f"{port}/data/**/tags/**/*.json", recursive=True):
        path = os.path.relpath(file, port).split("/")
        if path[2] != "tags":
            failed += 1
            print(f"{os.path.relpath(file, ROOT)}: a tag must be in data/<namespace>/tags/")
print(f"{failed} problems" if failed else "no problems")
sys.exit(1 if failed else 0)
