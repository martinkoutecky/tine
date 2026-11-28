"""Print each re-export line of a public-api.txt with its target, so the rules in api-rules.tsv see it.

Usage: cargo-public-api ... | python3 -I reexports.py <crate rustdoc.json> > public-api.txt

cargo-public-api prints a re-export of another crate's item as `pub use <its local path>` only. This filter
appends ` -> <target path>`, read from the rustdoc JSON, or ` -> ?` when rustdoc did not resolve the target.
"""
import json
import sys

doc = json.load(open(sys.argv[1], encoding="utf-8"))
index, paths = doc["index"], doc["paths"]
targets = {}


def walk(module_id, path, stack):
    """Record the public path of every re-export of another crate's item below `module_id`."""
    for child in index[str(module_id)]["inner"]["module"]["items"]:
        item = index[str(child)]
        if item["visibility"] != "public":
            continue
        if "module" in item["inner"]:
            walk(child, path + [item["name"]], stack | {child})
            continue
        use = item["inner"].get("use")
        if use is None:
            continue
        local = use["id"] is not None and str(use["id"]) in index
        if local and "module" in index[str(use["id"])]["inner"] and use["id"] not in stack:
            # A local module re-exported (or glob-imported): its items print under this path.
            walk(use["id"], path if use["is_glob"] else path + [use["name"]], stack | {use["id"]})
        elif not local:
            name = f"<<{use['source']}::*>>" if use["is_glob"] else use["name"]
            target = paths.get(str(use["id"])) if use["id"] is not None else None
            targets["::".join(path + [name])] = "::".join(target["path"]) if target else "?"


walk(doc["root"], [index[str(doc["root"])]["name"]], {doc["root"]})
for line in sys.stdin:
    line = line.rstrip("\n")
    if line.startswith("pub use "):
        line += f" -> {targets.get(line[len('pub use '):], '?')}"
    print(line)
