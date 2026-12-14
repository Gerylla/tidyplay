"""Sammelt die Lizenztexte aller eingebauten Rust-Pakete."""
import json, pathlib, subprocess

meta = json.loads(subprocess.check_output(
    ["cargo", "metadata", "--format-version=1", "--locked", "--filter-platform=x86_64-unknown-linux-gnu"]))
nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
todo, seen = list(meta["workspace_members"]), set()
while todo:
    node = todo.pop()
    if node in seen:
        continue
    seen.add(node)
    # Nur was im Programm landet: keine Build- und Testabhängigkeiten
    todo += [d["pkg"] for d in nodes[node]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]

print("tidyplay contains the following open source packages.\n")
texts = {}
for p in sorted((p for p in meta["packages"] if p["id"] in seen and p["source"]), key=lambda p: p["name"]):
    label = f'{p["name"]} {p["version"]}'
    print(f'- {label}: {p["license"] or "see license file"} {p["repository"] or ""}')
    folder = pathlib.Path(p["manifest_path"]).parent
    for f in sorted(folder.iterdir()):
        if f.is_file() and f.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE")):
            texts.setdefault(f.read_text(errors="replace").strip(), []).append(label)
for text, users in texts.items():
    print(f'\n{"=" * 78}\n{", ".join(dict.fromkeys(users))}\n{"-" * 78}\n{text}')
