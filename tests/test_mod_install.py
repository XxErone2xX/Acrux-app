import importlib.util
import io
import json
from pathlib import Path
import sys
import tempfile
import types
import unittest
from unittest.mock import patch
import zipfile

spec = importlib.util.spec_from_file_location("mods_under_test", Path(__file__).resolve().parents[1] / "src/mods.py")
mods = importlib.util.module_from_spec(spec)
with patch.dict(sys.modules, {"core": types.SimpleNamespace(DATA_BASE=Path("."))}):
    spec.loader.exec_module(mods)


class ModInstallTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.archive = self.root / "download.acxm"
        self.mods = self.root / "mods"
        self.enterContext(patch.object(mods, "MOD_DIR", self.mods))
        self.manifest = json.dumps({"id": "example", "version": "1"}).encode()

    def pack(self, files, compression=zipfile.ZIP_DEFLATED):
        with zipfile.ZipFile(self.archive, "w", compression) as archive:
            for name, data in files.items():
                archive.writestr(name, data)

    def test_root_and_wrapped_packages_at_limits(self):
        for prefix in ("", "example/"):
            with self.subTest(prefix=prefix):
                self.pack({prefix + "mod.json": self.manifest, prefix + "notes.txt": b"ok"})
                with patch.object(mods, "MAX_ZIP", len(self.manifest) + 2), \
                        patch.object(mods, "MAX_MANIFEST", len(self.manifest)):
                    self.assertEqual(mods.install(self.archive, "example")["id"], "example")
                self.assertEqual((self.mods / "example/notes.txt").read_bytes(), b"ok")

    def test_size_checks_precede_member_reads(self):
        self.pack({"mod.json": self.manifest, "notes.txt": b"ok"})
        for limit in ("MAX_ZIP", "MAX_MANIFEST"):
            with self.subTest(limit=limit), patch.object(mods, limit, len(self.manifest) - 1), \
                    patch.object(zipfile.ZipFile, "open", side_effect=AssertionError("opened before size check")):
                with self.assertRaisesRegex(ValueError, "너무 큼"):
                    mods.install(self.archive)
        self.assertFalse(self.mods.exists())

    def test_manifest_input_is_bounded_even_without_size_metadata(self):
        stream = io.BytesIO(self.manifest)
        with patch.object(mods, "MAX_MANIFEST", 5), self.assertRaisesRegex(ValueError, "너무 큼"):
            mods._read_manifest(stream)
        self.assertEqual(stream.tell(), 6)

    def test_other_compression_is_rejected_before_reading(self):
        self.pack({"mod.json": self.manifest}, zipfile.ZIP_BZIP2)
        with patch.object(zipfile.ZipFile, "open", side_effect=AssertionError("opened unexpected codec")), \
                self.assertRaisesRegex(ValueError, "압축 방식"):
            mods.install(self.archive)

    def test_rejected_update_preserves_previous_install(self):
        self.pack({"mod.json": self.manifest, "notes.txt": b"previous"}, zipfile.ZIP_STORED)
        mods.install(self.archive)
        self.pack({"mod.json": self.manifest, "notes.txt": b"updated"})
        with self.assertRaisesRegex(ValueError, "게시글"):
            mods.install(self.archive, expected_id="different")
        with patch.object(mods, "MAX_MANIFEST", 4), self.assertRaisesRegex(ValueError, "너무 큼"):
            mods.install(self.archive)
        with patch.object(mods, "Mod", side_effect=ValueError("invalid staged manifest")), \
                self.assertRaisesRegex(ValueError, "invalid staged manifest"):
            mods.install(self.archive)
        self.assertEqual((self.mods / "example/notes.txt").read_bytes(), b"previous")
        self.assertEqual([p.name for p in self.mods.iterdir()], ["example"])
