#!/usr/bin/env python3
"""Prints the licenses of the libraries inside a program. They ask for their text to come along with it.

usage: scripts/licenses.py TARGET PACKAGE...
"""
import json, subprocess, sys
from pathlib import Path

target, *roots = sys.argv[1:]
command = ["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", target]
meta = json.loads(subprocess.run(command, check=True, stdout=subprocess.PIPE).stdout)
packages = {p["id"]: p for p in meta["packages"]}
nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}

inside, todo = set(), [i for i in meta["workspace_members"] if packages[i]["name"] in roots]
if not roots or len(todo) != len(roots):
    sys.exit(f"not all of these are packages of samo: {roots}")
while todo:
    i = todo.pop()
    if i not in inside:
        inside.add(i)
        # not what is only used for building or testing
        todo += [d["pkg"] for d in nodes[i]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]

print("samo is under the GNU GPL, version 3 or later. These libraries are part of it.")
for p in sorted((packages[i] for i in inside if packages[i]["source"]), key=lambda p: p["name"]):
    names = ("licen", "copying", "notice", "copyright", "unlicense")
    files = [f for f in sorted(Path(p["manifest_path"]).parent.iterdir()) if f.is_file() and f.name.lower().startswith(names)]
    if not files:
        sys.exit(f"{p['name']} has no license file")
    print(f"\n\n{'=' * 80}\n{p['name']} {p['version']}   {p['license']}\n{p['repository'] or ''}")
    for f in files:
        print(f"\n--- {f.name}\n\n{f.read_text(errors='replace').strip()}")
