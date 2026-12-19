"""Refresh, check and query the Acrux documentation database from a checkout."""
import argparse
import html
import json
import sys
from pathlib import Path

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[2]
META = "docs/_meta"
GRAPH = f"{META}/function-map.json"
BLOCKS = f"{META}/block-index.json"


def read(path):
    return json.loads(path.read_text(encoding="utf-8"))


def encode(data):
    return json.dumps(data, ensure_ascii=False, indent=2) + "\n"


def graph_json(graph):
    # Keep all destinations of one caller on one line for readable diffs.
    def dump(obj):
        return json.dumps(obj, ensure_ascii=False, sort_keys=True)

    sections = []
    for key, values in graph.items():
        if key in ("version", "counts"):
            body = dump(values)
        else:
            rows = [f"    {dump(k)}: {dump(v)}" for k, v in sorted(values.items())]
            body = "{\n" + ",\n".join(rows) + "\n  }"
        sections.append(f"  {dump(key)}: {body}")
    return "{\n" + ",\n".join(sections) + "\n}\n"


def check_revisions(root, current):
    if not (root / BLOCKS).exists():
        return
    previous = {b["id"]: b for b in read(root / BLOCKS)["blocks"]}
    for block in current["blocks"]:
        old = previous.get(block["id"])
        if old and block["revision"] <= old["revision"] and (
                old["sha256"] != block["sha256"] or block["revision"] < old["revision"]):
            raise ValueError(f"{block['path']}: increase revision for {block['id']}")


def refresh(root, check):
    import callgraph
    import vault

    records = vault.build(root)
    check_revisions(root, records[BLOCKS])
    graph = callgraph.build(root)
    outputs = {path: encode(data) for path, data in records.items()}
    outputs[GRAPH] = graph_json(graph)
    changed = []
    for path, expected in outputs.items():
        file = root / path
        if not file.exists() or file.read_text(encoding="utf-8") != expected:
            changed.append(path)
            if not check:
                file.parent.mkdir(parents=True, exist_ok=True)
                file.write_text(expected, encoding="utf-8", newline="\n")
    index, counts = records["docs/db/index.json"], graph["counts"]
    print(" · ".join(f"{len(index[k])} {k}" for k in
                     ("documents", "requirements", "acceptance", "work_packages")))
    print(" · ".join(f"{v} {k}" for k, v in counts.items()))
    for path in changed:
        print("stale" if check else "updated", path)
    if not changed:
        print("docsdb OK")
    return int(check and bool(changed))


def lookup(root, key):
    notes = read(root / META / "vault-index.json")["notes"]
    paths = {note["id"]: note["path"] for note in notes}
    for note in notes:
        if key in (note["id"], note["path"]):
            return {**note, **{field: [paths[n] for n in note[field]]
                               for field in ("inbound", "outbound")}}
    for name in ("block", "task"):
        for item in read(root / META / f"{name}-index.json")[name + "s"]:
            if key == item["id"]:
                return item
    index = read(root / "docs/db/index.json")
    for feature in index["requirements"]:
        if key == feature["id"]:
            result = dict(feature)
            result["references"] = [d["path"] for d in index["documents"]
                                    if key in d["requirement_refs"] and d["path"] != feature["path"]]
            for field in ("acceptance", "comparison", "work_packages", "verification"):
                result[field] = [row for row in index[field] if key in row["requirements"]]
            return result
    raise ValueError(f"unknown key {key}")


def function_key(functions, query):
    if query in functions:
        return query
    matches = []
    for key in functions:
        symbol = key.split("@", 1)[0]
        if symbol == query or symbol.endswith(("::" + query, "." + query)):
            matches.append(key)
    if len(matches) != 1:
        raise ValueError(("ambiguous function" if matches else "unknown function") +
                         f" {query}" + "".join(f"\n  {key}" for key in matches))
    return matches[0]


def function_map(graph, query, direction, depth):
    functions = graph["functions"]
    start = function_key(functions, query)
    visited, frontier, edges = {start}, {start}, {}
    for _ in range(depth):
        following = set()
        for caller, targets in graph["calls"].items():
            for target, lines in targets.items():
                if ((direction != "callers" and caller in frontier)
                        or (direction != "calls" and target in frontier)):
                    edges[caller, target] = lines
                    following.update((caller, target))
        frontier = following - visited
        if not frontier:
            break
        visited.update(frontier)
    ids = {key: f"n{i}" for i, key in enumerate([start, *sorted(visited - {start})])}
    out = ["```mermaid", "flowchart LR"]
    for key, node in ids.items():
        path, fn = key.split("::", 1)
        out.append(f'  {node}["{html.escape(Path(path).name)}::{html.escape(fn)}"]')
    for (caller, target), lines in sorted(edges.items()):
        out.append(f"  {ids[caller]} -->|{', '.join(map(str, lines))}| {ids[target]}")
    out += ["```", ""]
    for key, node in ids.items():
        out.append(f"- {node} [{key}]({key.split('::')[0]}#L{functions[key]})")
    return "\n".join(out)


def export_html(root, target):
    if target.suffix.lower() != ".html" or target.resolve() == (root / META / "function-map.html").resolve():
        raise ValueError("choose an output .html file outside the viewer source")
    template = (root / META / "function-map.html").read_text(encoding="utf-8")
    data = json.dumps(read(root / GRAPH), ensure_ascii=False).replace("<", "\\u003c")
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(template.replace("<!--data-->", data), encoding="utf-8")
    print(target)


def main(root=ROOT, argv=None):
    cli = argparse.ArgumentParser(description=__doc__)
    mode = cli.add_mutually_exclusive_group()
    mode.add_argument("--check", action="store_true", help="check generated files without writing")
    mode.add_argument("--lookup", metavar="ID_OR_PATH")
    mode.add_argument("--map", metavar="PATH::FUNCTION")
    mode.add_argument("--html", type=Path, metavar="OUTPUT.html")
    cli.add_argument("--direction", choices=("both", "calls", "callers"))
    cli.add_argument("--depth", type=int)
    args = cli.parse_args(argv)
    if (args.direction or args.depth is not None) and not args.map:
        cli.error("--direction and --depth require --map")
    if args.depth is not None and args.depth < 1:
        cli.error("--depth must be positive")
    try:
        if args.map:
            print(function_map(read(root / GRAPH), args.map, args.direction or "both", args.depth or 1))
        elif args.lookup:
            print(encode(lookup(root, args.lookup)), end="")
        elif args.html:
            export_html(root, args.html)
        else:
            return refresh(root, args.check)
    except ModuleNotFoundError as exc:
        print(f"{exc}. Install docs/db/requirements.txt", file=sys.stderr)
        return 2
    except (OSError, ValueError, KeyError) as exc:
        print(f"docsdb: {exc}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
