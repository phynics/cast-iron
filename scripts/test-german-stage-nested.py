#!/usr/bin/env python3
"""Test staging with original, in-memory ZIP fixtures."""
import importlib.util
import io
import json
from pathlib import Path
import stat
import unittest
import zipfile

SPEC = importlib.util.spec_from_file_location(
    "german_stage", Path(__file__).with_name("german-stage-nested.py"))
stage = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(stage)


def fixture(*members):
    buffer = io.BytesIO()
    with zipfile.ZipFile(buffer, "w") as archive:
        archive.writestr("module.json", '{"version":"fixture"}')
        for name, value in members:
            archive.writestr(name, value if isinstance(value, str) else json.dumps(value))
    return buffer.getvalue()


class StageTests(unittest.TestCase):
    def test_values_provenance_and_coverage(self):
        folder = ("translations/custom._packs-folders.json", {"entries": {"Group": "Gruppe"}})
        journal = {
            "name": "Handbuch",
            "pages": {"First/~": {"name": "Erste", "text": " ", "extra": [None]}},
            "actions": [{"conditionals": [{"name": "Immer"}]}],
        }
        rules = ("translations/pf1.rules.json",
                 {"label": "Handbücher", "entries": {"Manual": journal}})
        raw = fixture(rules, folder)
        result = stage.stage(raw, "fixture", stage.sha(raw), 2, 2)
        manifest, records, summary = result
        self.assertEqual(result, stage.stage(raw, "fixture", stage.sha(raw), 2, 2))
        self.assertEqual(manifest["archive_sha256"], stage.sha(raw))
        self.assertEqual(manifest["files"][1]["metadata"], {"label": "Handbücher"})
        self.assertEqual(records[0]["value"], "Gruppe")
        self.assertEqual(records[1]["value"], journal)
        self.assertEqual(records[1]["translation_sha256"], stage.sha(
            json.dumps(journal, ensure_ascii=False, sort_keys=True).encode()))
        self.assertIn({"path": "/actions/0/name", "status": "missing"}, records[1]["issues"])
        self.assertIn({"path": "/pages/First~1~0/text", "status": "blank"}, records[1]["issues"])
        self.assertIn({"shape": "/pages/*/*/*", "type": "NoneType", "count": 1},
                      summary["files"][1]["nodes"])
        self.assertEqual(summary["files"][1]["issues"]["unsupported"], 2)

    def test_duplicate_json_at_any_depth(self):
        for document in ('{"entries": {}, "entries": {}}',
                         '{"entries": {"Manual": {"name":"a","name":"b"}}}'):
            with self.subTest(document=document):
                raw = fixture(("translations/custom.json", document))
                with self.assertRaisesRegex(ValueError, "duplicate JSON"):
                    stage.stage(raw, "fixture", stage.sha(raw), 1, 1)

    def test_unsafe_zip_members(self):
        symlink = zipfile.ZipInfo("other")
        symlink.create_system = 3
        symlink.external_attr = (stat.S_IFLNK | 0o777) << 16
        for member in ("../escape", "/absolute", "a\\b", "a/./b", symlink):
            with self.subTest(member=member):
                raw = fixture((member, "value"))
                with self.assertRaisesRegex(ValueError, "unsafe"):
                    stage.stage(raw, "fixture", stage.sha(raw), 0, 0)

    def test_duplicate_zip_member(self):
        member = ("translations/custom.json", {"entries": {}})
        with self.assertWarnsRegex(UserWarning, "Duplicate name"):
            raw = fixture(member, member)
        with self.assertRaisesRegex(ValueError, "duplicate ZIP"):
            stage.stage(raw, "fixture", stage.sha(raw), 1, 0)

    def test_pin_and_reconciliation(self):
        raw = fixture(("translations/custom.json", {"entries": {}}))
        for args, reason in [
            (("fixture", "wrong", 1, 0), "SHA-256"),
            (("wrong", stage.sha(raw), 1, 0), "revision"),
            (("fixture", stage.sha(raw), 2, 0), "count"),
            (("fixture", stage.sha(raw), 1, 1), "count"),
        ]:
            with self.subTest(reason=reason):
                with self.assertRaisesRegex(ValueError, reason):
                    stage.stage(raw, *args)


if __name__ == "__main__":
    unittest.main()
