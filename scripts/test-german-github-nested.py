"""Synthetic offline tests for the private GitHub fixture importer."""

from contextlib import closing
from hashlib import sha256
import json
from pathlib import Path
import runpy
import sqlite3
import tempfile
import unittest
from unittest.mock import patch

github = runpy.run_path(str(Path(__file__).with_name("german-github-nested.py")))


class GithubImport(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.out = self.root / "test.sqlite"
        pins = patch.dict(github["PINS"], clear=True)
        pins.start()
        self.addCleanup(pins.stop)
        for kind in github["prd"]["KINDS"]:
            row = dict(ID=1, Name='<a href="/Permalink?page_id=1" target="_blank">Ä</a>',
                       Regelwerk="B", Beschreibung="A")
            data = dict(data=[row], recordsTotal=1, recordsFiltered=1)
            (self.root / f"{kind}.json").write_text(json.dumps(data))

    def fixture(self, kind, rows):
        raw = json.dumps(rows).encode()
        github["PINS"][kind] = kind, sha256(raw).hexdigest()
        (self.root / f"pathfinder_web-{kind}.json").write_bytes(raw)

    def build(self):
        github["build"](self.root, self.root, self.out)

    def test_repeats_variants_and_facets(self):
        row = dict(name="Ä", prd_id="1", description="A")
        self.fixture("spell", [row, row, dict(row, description="B")])
        self.fixture("spell_detail", [dict(name="Ä", prd_id="1", full_description="Ü")])
        self.fixture("feat", [dict(row, name="X"), dict(row, prd_id="2")])
        self.build()
        self.assertEqual(self.out.stat().st_mode & 0o777, 0o600)
        with closing(sqlite3.connect(self.out)) as db:
            self.assertEqual(db.execute("SELECT * FROM accounting WHERE kind='spell'").fetchone(),
                             ("spell", "spell:prd:1", 3, 2, 1, 1))
            self.assertEqual(db.execute("SELECT stable_key, german_text FROM observation "
                                        "WHERE kind='spell_detail'").fetchone(), ("spell:prd:1", "Ü"))
            self.assertEqual(db.execute("SELECT identity_check, summary_check FROM observation "
                                        "WHERE kind='feat' ORDER BY pointer").fetchall(),
                             [("different", "unchecked"), ("missing", "unchecked")])
            self.assertEqual(db.execute("SELECT count(*) FROM observation "
                                        "WHERE summary_check='different'").fetchone(), (1,))
        with self.assertRaises(FileExistsError):
            self.build()

    def test_nested_records_and_non_identity_links(self):
        self.fixture("oracle", dict(mysteries={"A/B": {"revelations": ["X"]}},
                                    curses=[dict(name="C", text="Y")]))
        self.fixture("bloodline", [dict(bloodline="B", bonus_feats=[dict(prd_id="1", feat_name="Ä")])])
        self.fixture("ring", [dict(name="Ä", description="Z")])
        self.build()
        with closing(sqlite3.connect(self.out)) as db:
            self.assertEqual(db.execute("SELECT relation, title_check FROM evidence ORDER BY relation")
                             .fetchall(), [("bonus_feat", "match"), ("title_only", "match")])
            self.assertEqual(db.execute("SELECT count(*) FROM observation WHERE prd_id IS NULL")
                             .fetchone(), (4,))
            payload, = db.execute("SELECT payload FROM observation WHERE pointer='/mysteries/A~1B'").fetchone()
            self.assertEqual(json.loads(payload), {"revelations": ["X"]})

    def test_fail_closed(self):
        self.fixture("ring", [dict(name="Ä")])
        (self.root / "pathfinder_web-ring.json").write_bytes(b"[]")
        with self.assertRaisesRegex(ValueError, "digest"):
            self.build()
        self.assertFalse(self.out.exists())
        with self.assertRaisesRegex(ValueError, "outside"):
            github["build"](self.root, self.root, github["ROOT"] / "test.sqlite")


if __name__ == "__main__":
    unittest.main()
