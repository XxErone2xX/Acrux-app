"""Conservative static call sites for Acrux's first-party code."""
import posixpath
import re
import subprocess
from collections import defaultdict
from pathlib import Path

from tree_sitter_language_pack import get_parser

LANGUAGES = {".rs": "rust", ".ts": "typescript", ".kt": "kotlin", ".java": "java",
             ".py": "python", ".m": "objc", ".js": "javascript", ".cjs": "javascript",
             ".mjs": "javascript"}
ROOTS = ("src-tauri/src", "src-tauri/build.rs", "src-tauri/native",
         "src-tauri/gen/android/app/src", "frontend", "src", "android/app/src",
         "android/tools", "launcher", "mods/build.py", "tests", "packaging", "server/online", "server/collector")
SKIP = {"build", "target", "dist", "out", "node_modules", "vendor", "third_party", "generated", "__pycache__"}
CLASSES = {"class_declaration", "class_definition", "object_declaration", "trait_item",
           "class_implementation", "impl_item", "mod_item", "enum_declaration"}
DEFS = {"function_item", "function_declaration", "function_definition", "method_declaration",
        "method_definition", "constructor_declaration", "generator_function_declaration"}
CALLS = {"call_expression", "call", "method_invocation", "message_expression"}


def sources(root):
    visible = None
    if (root / ".git").exists():
        names = subprocess.check_output(
            ["git", "ls-files", "--cached", "--others", "--exclude-standard", "-z", "--", *ROOTS],
            cwd=root,
        )
        visible = set(names.decode("utf-8").split("\0"))
    for base in ROOTS:
        path = root / base
        for file in sorted([path] if path.is_file() else path.rglob("*")):
            if file.suffix not in LANGUAGES or not file.is_file() or file.is_symlink():
                continue
            relative = file.relative_to(root)
            if visible is not None and relative.as_posix() not in visible:
                continue
            if any(p in SKIP or p.startswith(".") for p in relative.parts):
                continue
            if file.resolve().is_relative_to(root):
                yield relative.as_posix(), LANGUAGES[file.suffix]


def text(node):
    return node.text.decode("utf-8").replace("`", "") if node else ""


def name(node):
    if node.type == "impl_item":
        return text(node.child_by_field_name("type")).split("<")[0]
    if node.type == "variable_declarator":
        value = node.child_by_field_name("value")
        if not value or value.type not in {"arrow_function", "function_expression"}:
            return ""
    if decl := node.child_by_field_name("declarator"):
        while inner := decl.child_by_field_name("declarator"):
            decl = inner
        return text(decl)
    if ident := node.child_by_field_name("name"):
        return text(ident)
    return next((text(c) for c in node.named_children if c.type in
                 {"identifier", "type_identifier", "simple_identifier"}), "")


def called(node, lang):
    if node.type in ("method_invocation", "message_expression"):
        obj = text(node.child_by_field_name("object") or node.child_by_field_name("receiver"))
        fn = text(node.child_by_field_name("name") or node.child_by_field_name("method"))
        return f"{obj}.{fn}" if obj else fn
    fn = node.child_by_field_name("function")
    if lang == "kotlin" and node.named_children:
        fn = node.named_children[0]
        if fn.type == "call_expression":  # trailing lambda wraps a second call node
            return None
    if fn and fn.type == "await_expression" and fn.named_children:
        fn = fn.named_children[0]
    if fn and fn.type == "generic_function":
        fn = fn.child_by_field_name("function")
    target = text(fn).replace("::", ".")
    if lang == "typescript" and target == "invoke":
        args = node.child_by_field_name("arguments")
        if args and args.named_children:
            arg = args.named_children[0]
            if arg.type == "string":
                return "invoke:" + text(arg)[1:-1]
    return target if re.fullmatch(r"\w+(?:\.\w+)*", target) else ""


def parse(parser, raw, lang):
    tree = parser.parse(raw)
    if lang == "kotlin" and tree.root_node.has_error:
        # This grammar misreads open() as a modifier and needs a separator
        # before the closing brace of single-line classes. Preserve line numbers.
        source = re.sub(rb"\bopen(?=\s*\()", b"`open`", raw)
        source = re.sub(rb"(?m)^(class \w+ \{ var [^{}\n]+?) \}$", rb"\1; }", source)
        candidate = parser.parse(source)
        if not candidate.root_node.has_error:
            return candidate.root_node, True
    return tree.root_node, False


def imports(node, path, aliases):
    """Only local JS named imports and Python sibling modules are followed."""
    if node.type == "import_statement" and (source := node.child_by_field_name("source")):
        module = text(source)[1:-1]
        if module.startswith("."):
            stem = posixpath.normpath(posixpath.join(posixpath.dirname(path), module))
            for child in node.named_children:
                for item in child.named_children:
                    if item.type == "named_imports":
                        for spec in item.named_children:
                            member = name(spec)
                            alias = text(spec.child_by_field_name("alias")) or member
                            aliases[alias] = (stem.removesuffix(".js"), member)
    elif path.endswith(".py"):
        for match in re.finditer(r"(?:^import |, )(\w+)(?: as (\w+))?", text(node)):
            mod, alias = match.groups()
            aliases[alias or mod] = (posixpath.join(posixpath.dirname(path), mod), "")
        if module := node.child_by_field_name("module_name"):
            stem = posixpath.join(posixpath.dirname(path), text(module).lstrip("."))
            for item in node.children_by_field_name("name"):
                member = name(item) or text(item)
                aliases[text(item.child_by_field_name("alias")) or member] = (stem, member)


class Graph:
    def __init__(self):
        self.files = {}
        self.functions = {}
        self.symbols = defaultdict(list)
        self.commands = defaultdict(list)
        self.aliases = defaultdict(dict)
        self.sites = []
        self.exports = {}

    def scan(self, path, lang, parser, raw):
        tree, normalized = parse(parser, raw, lang)
        self.files[path] = dict(language=lang, syntax_errors=tree.has_error)
        if normalized:
            self.files[path]["normalized"] = True
        tauri = lang == "typescript" and b"@tauri-apps/api/core" in raw
        stack = [(tree, "", None)]
        while stack:
            node, scope, caller = stack.pop()
            line = node.start_point.row + 1
            if node.type in CLASSES:
                if owner := name(node):
                    scope = f"{scope}.{owner}" if scope else owner
            elif node.type in DEFS or node.type == "variable_declarator":
                if fn := name(node):
                    scope = f"{scope}.{fn}" if scope else fn
                    symbol = f"{path}::{scope}"
                    caller = symbol
                    if caller in self.functions:
                        caller += f"@{line}"
                        if caller in self.functions:
                            caller += f"-{node.start_point.column + 1}"
                    self.functions[caller] = line
                    self.symbols[symbol].append(caller)
                    if lang == "rust":
                        attr = node.prev_named_sibling
                        while attr and attr.type == "attribute_item":
                            if "tauri::command" in text(attr):
                                self.commands[fn].append(caller)
                            attr = attr.prev_named_sibling
            elif node.type in ("import_statement", "import_from_statement"):
                imports(node, path, self.aliases[path])
            elif lang == "rust" and node.type == "use_declaration":
                # Example: pub(crate) use install::{forward, start, status};
                arg = text(node.child_by_field_name("argument"))
                if group := re.fullmatch(r"(\w+)::\{([\w,\s]+)\}", arg):
                    for fn in group[2].split(","):
                        if fn.strip():
                            self.exports[path, fn.strip()] = group[1]
            elif caller and node.type in CALLS:
                target = called(node, lang)
                if target is not None:
                    if not tauri and target.startswith("invoke:"):
                        target = ""
                    self.sites.append((path, scope, caller, line, target))
            stack.extend((child, scope, caller) for child in reversed(node.named_children))

    def resolve(self, path, scope, target):
        if not target:
            return []
        if target.startswith("invoke:"):
            return self.commands.get(target[7:], [])
        head, _, rest = target.partition(".")
        owner = scope.rpartition(".")[0]
        if head in ("self", "this", "Self") and owner and rest:
            target = f"{owner}.{rest}"
        elif not rest:
            parent = scope
            while parent:
                if matches := self.symbols.get(f"{path}::{parent}.{head}"):
                    return matches
                parent = parent.rpartition(".")[0]
        if matches := self.symbols.get(f"{path}::{target}"):
            return matches
        if head in self.aliases[path]:
            stem, fn = self.aliases[path][head]
            symbol = ".".join(x for x in (fn, rest) if x)
            return [key for suffix in (".ts", ".js", ".mjs", ".py")
                    for key in self.symbols.get(f"{stem}{suffix}::{symbol}", [])]
        if not rest:
            return []
        if path.endswith((".kt", ".java")) and head[0].isupper():
            return [key for suffix in (".kt", ".java")
                    for key in self.symbols.get(f"{posixpath.dirname(path)}/{head}{suffix}::{target}", [])]
        if path.endswith(".rs"):
            return self.rust_targets(path, target)
        return []

    def rust_targets(self, path, target):
        parts = target.split(".")
        base = Path(path).with_suffix("")
        if base.name in ("lib", "mod", "main"):
            base = base.parent
        if parts[0] in ("crate", "acrux_lib"):
            base = Path("src-tauri/src")
            parts.pop(0)
        while parts and parts[0] == "super":
            base = base.parent
            parts.pop(0)
        while len(parts) > 1 and parts[0][0].islower():
            base = base / parts.pop(0)
        fn = ".".join(parts)
        module = "src-tauri/src/lib.rs" if base == Path("src-tauri/src") else base.as_posix() + ".rs"
        if (module, fn) in self.exports:
            module = (base / self.exports[module, fn]).as_posix() + ".rs"
        return self.symbols.get(f"{module}::{fn}", [])

    def index(self):
        calls = defaultdict(lambda: defaultdict(list))
        resolved = 0
        for path, scope, caller, line, target in self.sites:
            matches = self.resolve(path, scope, target)
            if len(matches) == 1:
                resolved += 1
                calls[caller][matches[0]].append(line)
        # Qualify every overload, including the first one. Unqualified lookups
        # must not silently choose one definition.
        overloads = {k: f"{k}@{self.functions[k]}" for k, items in self.symbols.items() if len(items) > 1}
        functions = {overloads.get(k, k): line for k, line in self.functions.items()}
        calls = {overloads.get(k, k): targets for k, targets in calls.items()}
        counts = dict(files=len(self.files), functions=len(functions), resolved_sites=resolved,
                      unresolved_sites=len(self.sites) - resolved,
                      syntax_errors=sum(f["syntax_errors"] for f in self.files.values()))
        return dict(version=1, counts=counts, files=self.files, functions=functions, calls=calls)


def build(root):
    graph, parsers = Graph(), {}
    for path, lang in sources(root):
        if lang not in parsers:
            parsers[lang] = get_parser(lang)
        graph.scan(path, lang, parsers[lang], (root / path).read_bytes().replace(b"\r\n", b"\n"))
    return graph.index()
