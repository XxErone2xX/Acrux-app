"""Regression tests for Markdown indexing, source traversal and offline queries."""
import io
import json
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path

import callgraph
import refresh
import vault


class TempRepo(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name).resolve()

    def write(self, path, text):
        file = self.root / path
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(text, encoding="utf-8")
        return file


class Documents(TempRepo):
    def setUp(self):
        super().setUp()
        self.write("src/app.py", "def start(): pass")
        self.note("README", "docs-home", "[state](current/now.md)")
        self.note("current/now", "current-now", "## Today")
        self.note("spec/app", "spec-app", "## APP-06 Test feature")
        self.note("spec/acceptance", "spec-acceptance", """
## 필수 인수 기준

| ID | case | expected |
|---|---|---|
| APP-06 | upgrade | preserve settings |

## 정식과 알파 사이에서 확인할 차이

| ID | stable | alpha |
|---|---|---|
| APP-06 | updater | launcher |
""")
        self.note("mocs/domains", "domains", """
## 기능과 구현

| ID | domain | stable | alpha |
|---|---|---|---|
| APP-06 | test | [file](../../src/app.py) | - |
""")
        self.note("tasks/README", "tasks", """
## 작업 목록

| ID | status | requirements | deps | entry | outcome | exit |
|---|---|---|---|---|---|---|
| WP-001 | complete | APP-06 | - | a | [test](../verification/build.md) | b |
| WP-002 | active | APP-06 | WP-001 | b | report | c |
""")
        self.note("verification/build", "history", """
## 확인한 결과

| build | requirements | result | pending | evidence |
|---|---|---|---|---|
| #1 | APP-06 | passed | - | link |
""")
        self.note("decisions/updates", "decision", """
<!-- acrux:block id=blk-f168b7500104 revision=1 -->
**실행 중**
<!-- /acrux:block -->
""")

    def note(self, path, key, body):
        self.write(f"docs/{path}.md", f"""---
id: {key}
type: reference
status: active
authority: source
summary: test
owners: [src/app.py]
tags: []
related: []
---

# {key}

{vault.AUTHOR}

{body}
""")

    def change(self, path, before, after):
        text = (self.root / path).read_text(encoding="utf-8")
        self.assertIn(before, text)
        self.write(path, text.replace(before, after, 1))

    def test_links_and_abbreviated_features(self):
        data = vault.build(self.root)
        notes = {n["id"]: n for n in data["docs/_meta/vault-index.json"]["notes"]}
        for note in notes.values():
            for target in note["outbound"]:
                self.assertIn(note["id"], notes[target]["inbound"])
        self.assertEqual(vault.feature_ids("DC-01·PS-01·02"), ["DC-01", "PS-01", "PS-02"])
        feature = next(f for f in data["docs/db/index.json"]["requirements"] if f["id"] == "APP-06")
        line = (self.root / feature["path"]).read_text(encoding="utf-8").splitlines()[feature["line"]-1]
        self.assertEqual(line, "## APP-06 " + feature["title"])

    def test_broken_anchor(self):
        self.change("docs/README.md", "(current/now.md)", "(current/now.md#missing)")
        with self.assertRaisesRegex(ValueError, "#missing"):
            vault.build(self.root)

    def test_duplicate_id(self):
        self.change("docs/README.md", "id: docs-home", "id: current-now")
        with self.assertRaisesRegex(ValueError, "duplicate note"):
            vault.build(self.root)

    def test_invalid_owner(self):
        self.change("docs/README.md", "[src/app.py]", "[src/missing.py]")
        with self.assertRaisesRegex(ValueError, "missing file"):
            vault.build(self.root)

    def test_unknown_requirement(self):
        self.change("docs/spec/acceptance.md", "| APP-06 ", "| UNKNOWN-01 ")
        with self.assertRaisesRegex(ValueError, "unknown features"):
            vault.build(self.root)

    def test_dependency_cycle(self):
        self.change("docs/tasks/README.md", "| WP-001 | complete", "| WP-001 | active")
        self.change("docs/tasks/README.md", "| APP-06 | - |", "| APP-06 | WP-002 |")
        with self.assertRaisesRegex(ValueError, "cycle"):
            vault.build(self.root)

    def test_unknown_dependency(self):
        self.change("docs/tasks/README.md", "| WP-001 | b |", "| WP-999 | b |")
        with self.assertRaisesRegex(ValueError, "unknown dependency"):
            vault.build(self.root)

    def test_check_is_read_only_and_blocks_need_revision(self):
        with redirect_stdout(io.StringIO()) as log:
            self.assertEqual(refresh.refresh(self.root, True), 1)
            self.assertFalse((self.root / refresh.GRAPH).exists())
            self.assertEqual(refresh.refresh(self.root, False), 0)
            self.assertEqual(refresh.refresh(self.root, True), 0)
            self.write(refresh.GRAPH, "{}")
            self.assertEqual(refresh.refresh(self.root, True), 1)
            self.assertEqual(refresh.read(self.root / refresh.GRAPH), {})
            self.assertIn("stale " + refresh.GRAPH, log.getvalue())
            self.change("docs/decisions/updates.md", "**실행 중**", "실행 중")
            with self.assertRaisesRegex(ValueError, "increase revision"):
                refresh.refresh(self.root, False)
            self.change("docs/decisions/updates.md", "revision=1", "revision=2")
            self.assertEqual(refresh.refresh(self.root, False), 0)
        self.assertEqual(refresh.lookup(self.root, "blk-f168b7500104")["revision"], 2)
        self.assertEqual(refresh.lookup(self.root, "WP-002")["depends_on"], ["WP-001"])
        self.assertIn("acceptance", refresh.lookup(self.root, "APP-06"))


class SourceMap(TempRepo):
    def test_tauri_and_reexport(self):
        self.write("frontend/app.ts", """import { invoke } from "@tauri-apps/api/core";
async function start() {
  await invoke<string>("status");
  await invoke("status");
  await invoke(value);
}
""")
        self.write("src-tauri/src/lib.rs", "mod updates;\n#[tauri::command]\nfn status(){ updates::read(); }")
        self.write("src-tauri/src/updates.rs", "mod install;\npub(crate) use install::{read};")
        self.write("src-tauri/src/updates/install.rs", "pub fn read(){}")
        graph = callgraph.build(self.root)
        command = "src-tauri/src/lib.rs::status"
        self.assertEqual(graph["calls"]["frontend/app.ts::start"][command], [3, 4])
        self.assertEqual(graph["counts"]["unresolved_sites"], 1)
        result = refresh.function_map(graph, command, "both", 1)
        self.assertIn("frontend/app.ts#L2", result)
        self.assertIn("install.rs#L1", result)
        self.assertNotIn("install.rs", refresh.function_map(graph, command, "callers", 1))
        self.assertNotIn("app.ts", refresh.function_map(graph, command, "calls", 1))
        self.assertIn("install.rs", refresh.function_map(graph, "start", "calls", 2))
        self.assertEqual(json.loads(refresh.graph_json(graph)), graph)

    def test_python_method_and_unknown_receiver(self):
        self.write("src/core.py", """class A:
    def start(self):
        self.stop()
        unknown.stop()
    def stop(self): pass
class B:
    def stop(self): pass
""")
        self.write("src/build/other.py", "def stop(): pass")
        graph = callgraph.build(self.root)
        self.assertEqual(graph["calls"]["src/core.py::A.start"], {"src/core.py::A.stop": [3]})
        self.assertEqual(graph["counts"]["files"], 1)
        with self.assertRaisesRegex(ValueError, "ambiguous"):
            refresh.function_map(graph, "stop", "both", 1)

    def test_overload_reports_all_locations(self):
        self.write("android/app/src/Task.java", "class Task { void run() {}\nvoid run(int n) {} }")
        graph = callgraph.build(self.root)
        with self.assertRaisesRegex(ValueError, r"(?s)Task.run@1.*Task.run@2"):
            refresh.function_map(graph, "android/app/src/Task.java::Task.run", "both", 1)

    def test_kotlin_open_method(self):
        self.write("android/app/src/Setup.kt", """class Options { var flag = true }
class Setup {
    fun launch() {
        open()
    }
    fun open() {}
}
""")
        graph = callgraph.build(self.root)
        self.assertEqual(graph["calls"]["android/app/src/Setup.kt::Setup.launch"],
                         {"android/app/src/Setup.kt::Setup.open": [4]})

    def test_embedded_data_cannot_end_script(self):
        self.write("docs/_meta/function-map.html", "<script><!--data--></script>")
        self.write(refresh.GRAPH, '{"payload":"</script><script>"}')
        output = self.root / "offline.html"
        with redirect_stdout(io.StringIO()):
            refresh.export_html(self.root, output)
        self.assertEqual(output.read_text(encoding="utf-8").count("</script>"), 1)


if __name__ == "__main__":
    unittest.main()
