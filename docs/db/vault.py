"""Build the Acrux document graph and the feature, task and evidence indexes."""
import hashlib
import re
from collections import defaultdict
from graphlib import TopologicalSorter
from pathlib import Path
from urllib.parse import unquote, urlsplit

import yaml
from markdown_it import MarkdownIt

PARSER = MarkdownIt().enable("table")
AUTHOR = "저자: Shebern_Park / Maintainer"
TYPES = {"moc", "current", "domain", "flow", "decision", "history", "reference"}
STATES = {"active", "blocked", "complete", "historical", "deprecated"}
AUTHORITIES = {"source", "generated", "derived", "historical", "reference"}
BLOCK = re.compile(r"<!-- acrux:block id=(blk-[0-9a-f]{12}) revision=([1-9][0-9]*) -->")
END_BLOCK = "<!-- /acrux:block -->"
FEATURE = re.compile(r"([A-Z]+-\d{2,})\s+(.+)")
GENERATED = {
    "docs/db/index.json", "docs/_meta/vault-index.json", "docs/_meta/block-index.json",
    "docs/_meta/task-index.json", "docs/_meta/function-map.json",
}


def require(ok, message):
    if not ok:
        raise ValueError(message)


def digest(text):
    return hashlib.sha256(text.encode("utf-8")).hexdigest()


def local_path(root, base, href):
    link = urlsplit(href)
    if link.scheme or link.netloc:
        return None
    target = (base.parent / unquote(link.path)).resolve() if link.path else base
    require(target.is_relative_to(root), f"{base}: repository escape {href}")
    path = target.relative_to(root).as_posix()
    require(target.is_file() or path in GENERATED, f"{base}: missing file {href}")
    return path


def metadata(root, path, raw):
    match = re.match(r"---\n(.*?)\n---\n", raw, re.S)
    require(match, f"{path}: missing YAML header")
    try:
        meta = yaml.safe_load(match[1])
    except yaml.YAMLError as exc:
        raise ValueError(f"{path}: {exc}") from exc
    require(isinstance(meta, dict), f"{path}: invalid header")
    for key in ("id", "type", "status", "authority", "summary"):
        require(isinstance(meta.get(key), str) and meta[key].strip(), f"{path}: invalid {key}")
    require(re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_-]*", meta["id"]), f"{path}: invalid id")
    require(meta["type"] in TYPES, f"{path}: invalid type")
    require(meta["status"] in STATES, f"{path}: invalid status")
    require(meta["authority"] in AUTHORITIES, f"{path}: invalid authority")
    require(len(meta["summary"].encode()) <= 240, f"{path}: summary exceeds 240 bytes")
    for key in ("owners", "related", "tags"):
        values = meta.get(key)
        require(isinstance(values, list) and all(isinstance(v, str) and v.strip() for v in values),
                f"{path}: expected a string list in {key}")
    for owner in meta["owners"]:
        require(local_path(root, root / "README.md", owner) == owner, f"{path}: invalid owner {owner}")
    return meta, match[0].count("\n")


def blocks(note, lines, tokens):
    start = None
    for token in tokens:
        if token.type != "html_block" or "acrux:block" not in token.content:
            continue
        line = token.map[0] + 1
        marker = token.content.strip()
        where = f"{note['path']}:{line}"
        if match := BLOCK.fullmatch(marker):
            require(start is None, f"{where}: nested block")
            start = line
            key, revision = match.groups()
        else:
            require(marker == END_BLOCK and start, f"{where}: invalid block marker")
            body = "".join(lines[start:line-1])
            require(body.strip(), f"{where}: empty block")
            yield dict(id=key, revision=int(revision), path=note["path"], note=note["id"],
                       first_line=start + 1, last_line=line - 1, sha256=digest(body))
            start = None
    require(start is None, f"{note['path']}:{start}: unclosed block")


def read_note(root, file, headings, tables, links, features):
    path = file.relative_to(root).as_posix()
    raw = file.read_text(encoding="utf-8")
    meta, offset = metadata(root, path, raw)
    lines = raw.splitlines(keepends=True)
    # Blank the header, retaining the source line numbers in Markdown tokens.
    tokens = PARSER.parse("\n" * offset + "".join(lines[offset:]))
    title = section = None
    for i, token in enumerate(tokens):
        if token.type == "heading_open":
            name = tokens[i + 1].content
            line = token.map[0] + 1
            slug = re.sub(r"[^\w -]", "", name.lower()).replace(" ", "-")
            headings[path].add(slug)
            if token.tag == "h1":
                require(not title and lines[line:line+2] == ["\n", AUTHOR + "\n"],
                        f"{path}:{line}: expected a single title followed by {AUTHOR}")
                title = name
            if token.tag == "h2":
                section = name
                if path.startswith("docs/spec/") and (match := FEATURE.fullmatch(name)):
                    key, label = match.groups()
                    require(key not in features, f"{path}:{line}: duplicate {key}")
                    features[key] = dict(id=key, title=label, path=path, line=line,
                                         anchor=slug, note=meta["id"])
        elif token.type == "tr_open" and tokens[i+1].type == "td_open":
            row = dict(path=path, line=token.map[0] + 1, cells=[], files=[])
            tables[meta["id"], section].append(row)
        elif token.type == "inline":
            cell = tokens[i-1].type == "td_open"
            if cell:
                row["cells"].append(token.content)
                row["files"].append([])
            for child in token.children:
                if child.type not in ("link_open", "image"):
                    continue
                href = child.attrGet("href" if child.type == "link_open" else "src")
                target = local_path(root, file, href)
                if target:
                    links[path].append((target, unquote(urlsplit(href).fragment)))
                    if cell:
                        row["files"][-1].append(target)
    require(title, f"{path}: missing title")
    note = dict(**meta, path=path, title=title, sha256=digest(raw))
    return note, list(blocks(note, lines, tokens)), raw


def feature_ids(text):
    # The acceptance matrix abbreviates repeated prefixes, e.g. DC-01·PS-01·02.
    prefix = ""
    ids = []
    for part in re.split(r"[,·]\s*", text.strip()):
        if part.isdigit() and prefix:
            part = prefix + "-" + part
        require(re.fullmatch(r"[A-Z]+-\d{2,}", part), f"invalid feature ID {part}")
        prefix = part.split("-")[0]
        ids.append(part)
    return ids


def collect_rows(notes, tables, features):
    def rows(doc, section, width, column=0):
        data = tables[doc, section]
        require(data, f"{doc}: missing rows under {section}")
        for row in data:
            path, line, cells = row["path"], row["line"], row["cells"]
            where = f"{path}:{line}"
            require(len(cells) == width and all(cells), f"{where}: incomplete row")
            label = cells[column].split()[0] if doc == "spec-acceptance" else cells[column]
            ids = feature_ids(label)
            missing = set(ids) - features.keys()
            require(not missing, f"{where}: unknown features {sorted(missing)}")
            yield dict(path=path, line=line, requirements=ids), cells, row["files"]

    for info, cells, files in rows("domains", "기능과 구현", 4):
        for key in info["requirements"]:
            require("sources" not in features[key], f"{key}: duplicate domain")
            require(files[2] or files[3], f"{key}: no source files")
            features[key].update(domain=cells[1], sources=dict(stable=files[2], alpha=files[3]))

    acceptance = [dict(**info, label=c[0], scenario=c[1], expected=c[2])
                  for info, c, _ in rows("spec-acceptance", "필수 인수 기준", 3)]
    comparison = [dict(**info, stable=c[1], alpha=c[2])
                  for info, c, _ in rows("spec-acceptance", "정식과 알파 사이에서 확인할 차이", 3)]
    for key, feature in features.items():
        require("sources" in feature, f"{key}: missing from domains")
        require(any(key in a["requirements"] for a in acceptance), f"{key}: no acceptance row")

    tasks = {}
    for info, c, files in rows("tasks", "작업 목록", 7, 2):
        key, status, _, dependencies, entry, deliverable, exit_criteria = c
        require(re.fullmatch(r"WP-\d+", key) and key not in tasks, f"invalid or duplicate task {key}")
        require(status in {"active", "blocked", "complete"}, f"{key}: invalid status")
        if status == "complete":
            require(any(f.startswith("docs/verification/") for f in files[5]), f"{key}: missing evidence")
        deps = [] if dependencies == "-" else [d.strip() for d in dependencies.split(",")]
        tasks[key] = dict(**info, id=key, status=status, depends_on=deps, entry=entry,
                          deliverable=deliverable, exit=exit_criteria)
    for key, task in tasks.items():
        for dep in task["depends_on"]:
            require(dep in tasks, f"{key}: unknown dependency {dep}")
            require(task["status"] != "complete" or tasks[dep]["status"] == "complete",
                    f"{key}: dependency {dep} is incomplete")
    order = TopologicalSorter({k: t["depends_on"] for k, t in tasks.items()}).static_order()
    evidence = []
    for note in notes.values():
        if note["path"].startswith("docs/verification/"):
            for info, c, _ in rows(note["id"], "확인한 결과", 5, 1):
                evidence.append(dict(**info, build=c[0], verified=c[2], pending=c[3], evidence=c[4]))
    return dict(requirements=list(features.values()), acceptance=acceptance, comparison=comparison,
                verification=evidence, work_packages=[tasks[k] for k in order])


def build(root):
    headings, links, tables = defaultdict(set), defaultdict(list), defaultdict(list)
    notes, paths, fixed, features = {}, {}, {}, {}
    documents = []
    for file in sorted((root / "docs").rglob("*.md"), key=lambda file: file.as_posix()):
        require(not file.is_symlink(), f"unexpected link {file}")
        note, spans, body = read_note(root, file, headings, tables, links, features)
        path, key = note["path"], note["id"]
        require(key not in notes, f"{path}: duplicate note id {key}")
        paths[path] = key
        notes[key] = note
        for span in spans:
            require(span["id"] not in fixed, f"{path}: duplicate block {span['id']}")
            fixed[span["id"]] = span
        refs = set()
        for ref in re.findall(r"\b[A-Z]+-\d{2,}(?:·(?:[A-Z]+-)?\d{2,})*", body):
            refs.update(feature_ids(ref))
        documents.append(dict(id=key, path=path, title=note["title"], sha256=note["sha256"],
                              status=note["status"], requirement_refs=sorted(refs)))
    for doc in documents:
        doc["requirement_refs"] = [ref for ref in doc["requirement_refs"] if ref in features]

    incoming = defaultdict(set)
    for key, note in notes.items():
        path = note["path"]
        outgoing = set(note["related"])
        missing = outgoing - notes.keys()
        require(not missing, f"{path}: unknown related IDs {sorted(missing)}")
        for target, fragment in links[path]:
            if target in paths:
                require(not fragment or fragment in headings[target], f"{path}: missing {target}#{fragment}")
                outgoing.add(paths[target])
        outgoing.update(paths[p] for p in note["owners"] if p in paths)
        outgoing.discard(key)
        note["outbound"] = sorted(outgoing)
        for other in outgoing:
            incoming[other].add(key)
    for key, note in notes.items():
        note["inbound"] = sorted(incoming[key])
    data = collect_rows(notes, tables, features)
    index = dict(schema_version=1, authoritative_format="Markdown", documents=documents,
                 decisions=sorted((d for d in documents if notes[d["id"]]["type"] == "decision"),
                                  key=lambda d: d["id"]), **data)
    return {
        "docs/db/index.json": index,
        "docs/_meta/vault-index.json": dict(version=1, notes=list(notes.values())),
        "docs/_meta/block-index.json": dict(version=1, blocks=list(fixed.values())),
        "docs/_meta/task-index.json": dict(version=1, source=notes["tasks"]["path"],
                                          tasks=data["work_packages"]),
    }
