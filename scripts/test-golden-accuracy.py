"""Use only synthetic entries. A rehearsal must not expose the candidate draw."""

import json
from pathlib import Path
import runpy
import unittest

run_audit = runpy.run_path(str(Path(__file__).with_name("golden-accuracy.py")))["audit"]


class Fixture:
    version = "vtest"
    manifest = {"entry_count": 301}

    def __init__(self):
        self.rows = [{"id": f"ref/feat/{i}", "kind": "feat", "source_ids": ["book"]} for i in range(301)]
        self.sources = [{"id": "book"}]
        self.stubs = [
            {"id": row["id"], "shard": "entries/test.json", "source": "book", "kind": "feat"}
            for row in self.rows
        ]
        self.coverage = {
            "by_kind": {"feat": 301},
            "by_publication": [
                {"source_id": "book", "included_entries": 301},
                {"source_id": "old", "included_entries": 0},
            ],
            "excluded": [
                {"path": "p", "reason": "layout", "records": 2},
                {"path": "p", "reason": "note", "records": 0},
                {"path": "q", "reason": "legacy alias", "records": 5},
                {"path": "r", "reason": "PSRD carry-over", "records": 1},
            ],
            "resolved": [],
            "rejected": [],
        }

    def entry_shards(self):
        return ["entries/test.json"]

    def read_json(self, name):
        return {"coverage.json": self.coverage, "entries/test.json": self.rows}[name]

    def read(self, name):
        return json.dumps({"sources": self.sources, "entries": self.stubs}).encode()

    def stored(self, name):
        return json.dumps(self.manifest).encode()


def audit(library, seed=None):
    # The fixture supplies the JSON that xtask emits for a decoded catalog.
    return run_audit(library, seed, decode=json.loads)


class AuditTests(unittest.TestCase):
    def test_same_count_wrong_catalog_population_stops_the_draw(self):
        for field, value in [("id", "ref/feat/other"), ("shard", "entries/other.json"),
                             ("source", "other"), ("kind", "rule")]:
            with self.subTest(field=field):
                library = Fixture()
                library.stubs[1][field] = value
                with self.assertRaisesRegex(ValueError, "Catalog"):
                    audit(library, "test")

    def test_rehearsal_distinguishes_rows_paths_and_history(self):
        report = audit(Fixture())
        self.assertNotIn("sample", report)
        self.assertEqual(report["exclusion_log_rows"], 4)
        self.assertEqual(report["reader_exclusions"], 2)
        self.assertEqual(report["distinct_source_paths"], 1)
        self.assertEqual(report["reported_records"], 2)
        self.assertEqual(report["catalog_sources"], 1)
        self.assertEqual(report["publication_rows_including_history"], 2)

    def test_distinct_membership_and_a_topic_page_without_a_source(self):
        library = Fixture()
        library.rows[0]["source_ids"] = ["book", "second", "book"]
        library.stubs[0]["books"] = ["book", "second"]
        library.rows[1]["source_ids"] = []
        library.stubs[1].update(source="", listed_books=["second"])
        library.coverage["by_publication"][0]["included_entries"] -= 1
        library.coverage["by_publication"].append({"source_id": "second", "included_entries": 1})
        library.sources.append({"id": "second"})
        self.assertEqual(audit(library)["publication_memberships"], 301)
        # A repeated citation must not turn into an extra entry in that book.
        library.coverage["by_publication"][0]["included_entries"] += 1
        with self.assertRaisesRegex(ValueError, "memberships"):
            audit(library, "test")
        library.coverage["by_publication"][0]["included_entries"] -= 1
        library.stubs[0]["books"].reverse()
        with self.assertRaisesRegex(ValueError, "sources"):
            audit(library, "test")

    def test_bad_counts_and_repeated_ids_stop_the_draw(self):
        library = Fixture()
        library.coverage["by_publication"][0]["included_entries"] -= 1
        with self.assertRaisesRegex(ValueError, "memberships"):
            audit(library, "test")
        library = Fixture()
        library.rows[1] = library.rows[0]
        with self.assertRaisesRegex(ValueError, "Duplicate"):
            audit(library, "test")

    def test_seeded_draw_is_unique_and_independent_of_order(self):
        library = Fixture()
        draw = audit(library, "test")["sample"]
        self.assertEqual(len(draw), 300)
        self.assertEqual(len(set(draw)), 300)
        library.rows.reverse()
        self.assertEqual(audit(library, "test")["sample"], draw)
        self.assertNotEqual(audit(library, "second")["sample"], draw)


if __name__ == "__main__":
    unittest.main()
