"""Synthetic coverage fixtures with no upstream content."""
import gzip
import json
from pathlib import Path
import runpy
import tempfile
import unittest

tool = runpy.run_path(str(Path(__file__).with_name("german-coverage-nested.py")))


def row(kind, title, body=None, books=None):
    return dict(kind=kind, id="ref/" + kind, title=title, source_ids=books or ["a"], body=body or [])


def record(pack, category, kind, title, identity="one"):
    return dict(pack="pf1." + pack, category=category, type=kind, title=title, record=identity)


def report(rows, records, german):
    units = list(tool["english_units"](rows))
    sources = list(tool["source_units"](dict(enumerate(records)), german))
    return tool["audit"](units, sources)


class Coverage(unittest.TestCase):
    def test_type_filter_and_duplicate_record_identity(self):
        records = [record("items", "items", "weapon", "Blue rod", key) for key in ("x", "y")]
        records.append(record("items", "folders", "weapon", "Blue rod", "z"))
        result = report([row("item", "Blue rod", books=["a", "b"]), row("race", "Blue rod")],
                        records, {"pf1.items": {"Blue rod": {"name": "Name", "description": "<p> </p>"}}})
        first, second = result["english"]
        self.assertEqual(first["status"], "conflict")
        self.assertEqual(second["status"], "unmatched")
        self.assertEqual(first["missing"], [["description"]])
        self.assertEqual(result["sources"][0]["excluded_records"], ["z"])
        self.assertEqual(result["sources"][0]["books"], ["a", "b"])
        for key in ("a", "b", "(all)"):
            self.assertEqual(result["totals"]["english/item/" + key]["conflict"], 1)

    def test_nested_pages_abilities_tables_and_pilot_isolation(self):
        heading = dict(t="heading", content=[dict(t="text", v="Bright step (Su)")], anchor="step")
        rows = [row("class", "Guide", [heading]), row("spell", "Guide"), row("feat", "Guide"),
                row("rule", "Movement", [dict(t="table", caption=[dict(t="text", v="Distances")]),
                                         dict(t="table")])]
        base = [record("rules", "journal", "", "Travel"), record("class-abilities", "items", "feat", "Bright Step"),
                record("ultimate-equipment", "tables", "", "Distances"), record("feats", "items", "feat", "Guide")]
        base[0]["pages"] = {"p": "Movement"}
        result = report(rows, base, {"pf1.rules": {"Travel": {"pages": {"Movement": {"name": "Title"}}}},
                                     "pf1.feats": {"Guide": {}}})
        self.assertEqual([r["status"] for r in result["english"]],
                         ["unmatched", "candidate", "candidate", "candidate", "untitled"])
        self.assertEqual(result["english"][1]["anchor"], "step")
        self.assertEqual(result["english"][2]["missing"], [["text"]])
        self.assertEqual(result["english"][3]["missing"], [["name", "description", "results"]])
        self.assertEqual(len(result["sources"]), 4)
        self.assertEqual(result["sources"][2]["page"], "Movement")
        self.assertEqual(result["sources"][2]["key"], "Travel")

    def test_journal_union_is_scoped_to_the_parent(self):
        a = record("rules", "journal", "", "First", "a")
        b = record("rules", "journal", "", "Second", "b")
        a["pages"] = tool["inventory"]["journal_pages"](
            "pages:\n  - _id: p1\n    name: 'Night'\n    type: text\nsort: 1\n")
        b["pages"] = {}
        german = {"pf1.rules": {"Second": {"pages": {"Night": {"name": "Name", "text": "Text"}}}}}
        result = report([row("rule", "Night")], [a, b], german)
        missing, stale = [s for s in result["sources"] if "page" in s]
        self.assertEqual(missing["records"], ["a.p1"])
        self.assertFalse(missing["has_translation"])
        self.assertEqual(missing["missing"], ["name", "text"])
        self.assertEqual(stale["status"], "no_base_page")
        self.assertEqual(stale["candidates"], [])
        self.assertEqual(result["english"][0]["candidates"], [1])
        self.assertEqual(result["english"][0]["translation_keys"], 0)

    def test_excluded_and_unpaired(self):
        data = report([row("deity", "Valley")], [record("classes", "items", "feat", "Valley")],
                      {"pf1.classes": {"Missing": {}}, "other.classes": {"Guide": {}}})
        self.assertEqual(data["english"][0]["status"], "unsupported_kind")
        self.assertEqual({r["status"] for r in data["sources"]},
                         {"no_base_record", "wrong_type_or_folder", "unsupported_pack"})

    def test_only_ability_headings_belong_to_the_creature(self):
        def heading(level, name):
            return dict(t="heading", level=level, content=[dict(t="text", v=name)])
        creature = row("creature", "Night hare", [
            heading(2, "Defense"), heading(2, "Special Abilities"), heading(3, "Dusk"),
            heading(2, "Ecology"), heading(3, "Habitat"), heading(3, "Jump (Ex)"),
        ])
        units = list(tool["english_units"]([creature]))
        self.assertEqual([u["title"] for u in units], ["Night hare", "Dusk", "Jump (Ex)"])

    def test_integrity(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            path = "v1/entries/example.json.gz"
            (root / path).parent.mkdir(parents=True)
            raw = json.dumps([row("class", "Guide")]).encode()
            data = gzip.compress(raw)
            (root / path).write_bytes(data)
            file = dict(path=path, sha256=tool["sha"](data), gzip=dict(sha256=tool["sha"](raw)))
            manifest = dict(corpus_tag="x", content_version="v1", files=[file], entry_count=1)
            def read():
                return list(tool["entries"](root, manifest, {"tag": "x"}))
            self.assertEqual(read(), [row("class", "Guide")])
            manifest["entry_count"] = 2
            with self.assertRaisesRegex(ValueError, "incomplete"):
                read()
            (root / path).write_bytes(b"bad")
            with self.assertRaisesRegex(ValueError, "digest mismatch"):
                read()


if __name__ == "__main__":
    unittest.main()
