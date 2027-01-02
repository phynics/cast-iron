"""Synthetic book, route and Core field accounting."""
from pathlib import Path
import runpy
import sqlite3
import unittest

M = runpy.run_path(str(Path(__file__).with_name("german-source-audit-nested.py")))
L = runpy.run_path(str(Path(__file__).with_name("german-library-nested.py")))
F = runpy.run_path(str(Path(__file__).with_name("test-german-progress-nested.py")))


class Audit(unittest.TestCase):
    def setUp(self):
        self.db = sqlite3.connect(":memory:")
        self.addCleanup(self.db.close)
        self.db.executescript(L["SCHEMA"])
        self.db.execute("INSERT INTO catalogue VALUES('item',1,'Buch','Test','hash','{}')")
        self.db.execute("INSERT INTO catalogue VALUES('item',2,NULL,'Unknown','hash','{}')")

    def report(self):
        return M["audit"](self.db, [F["ROW"]], F["tree"](title="Glocke"), {"Buch": "core-rulebook"})

    def test_duplicate_documents_keep_distinct_paths(self):
        for path, events in (("/a", "[]"), ("/b", "[]"), ("/c", '[["br"]]')):
            self.db.execute("INSERT INTO page VALUES(?,0,NULL,NULL,'content','Test','same',?)", (path, events))
        source = self.report()["source"]
        self.assertEqual(source["routes"]["content"], 3)
        self.assertEqual(source["distinct_documents"], 2)
        self.assertEqual(source["duplicate_paths"], [["/a", "/b"]])
        self.assertEqual(source["unmapped_books"], {"(unspecified)": 1})

    def test_section_and_paragraph_slots_are_not_whole_bodies(self):
        data = self.report()
        self.assertEqual(data["groups"][0]["one_to_one_body_ceiling"], 0)
        self.assertEqual(data["core_fields"]["sections.body"]["eligible"], 1)
        self.assertEqual(data["core_fields"]["paragraphs"]["eligible"], 1)
        self.assertEqual(data["core"][0]["present"], [("title",)])
        self.assertEqual(data["core"][0]["evidence"], [])

    def test_core_chapter_does_not_credit_other_publications(self):
        self.db.execute("INSERT INTO chapter_map VALUES(?,?,'/Grundregelwerk/R','','','lead')",
                        (F["ID"], F["SHA"]))
        report = M["audit"](self.db, [F["ROW"]], {}, {"Grundregelwerk": "core-rulebook", "Buch": "other"})
        self.assertEqual([g["indexed_or_chapter_lead"] for g in report["groups"]], [1, 0])

    def test_stale_identity(self):
        self.db.execute("INSERT INTO identity_map VALUES(?,'old','item',1,'lead',NULL)", (F["ID"],))
        with self.assertRaisesRegex(ValueError, "stale"):
            self.report()


if __name__ == "__main__":
    unittest.main()
