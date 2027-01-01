"""Synthetic crosswalk cases with no downloaded content."""
from pathlib import Path
import runpy
import unittest

identity = runpy.run_path(str(Path(__file__).with_name("german-identities-nested.py")))


class Match(unittest.TestCase):
    def test_missing_prior_decisions(self):
        evidence = {"reviews": [{"decision": "hold"}]}
        inventory = dict(english={}, evidence_sha256=identity["prd"]["digest"](evidence))
        self.assertEqual(identity["checked_report"](inventory, evidence), {})
        with self.assertRaises(ValueError):
            identity["checked_report"](inventory, {"reviews": []})

    def setUp(self):
        self.target = "ref/feat/bell"
        self.entries = {self.target: dict(title="Bell", kind="feat", source_ids=["core-rulebook"],
                                          aon="FeatDisplay.aspx?ItemName=Bell")}
        self.report = {self.target: dict(kind="feat", missing=["title"], leads=[], english_sha256="v1")}
        self.rows = {("feat", 7): dict(book="Book", title="Glocke", digest="r1")}
        self.evidence = dict(books={"Book": "core-rulebook"}, reviews=[])
        self.urls = ["https://www.aonprd.com/FeatDisplay.aspx?ItemName=Bell",
                     "https://prd.5footstep.de/Permalink?page_id=7"]

    def run_match(self, count=1):
        pairs = [("feat", n, "Bell", "Glocke", "GRW", self.urls) for n in range(count)]
        return identity["reconcile"](self.entries, self.rows, self.evidence, self.report, pairs)

    def test_exact_pair_binds_both_snapshots_without_copying_text(self):
        self.assertEqual(self.run_match()[0]["status"], "provisional title")
        review, = self.evidence["reviews"]
        self.assertEqual((review["target"], review["page"], review["english_sha256"],
                          review["row_sha256"]), (self.target, 7, "v1", "r1"))
        self.assertNotIn("Glocke", str(review))

    def test_existing_fields_and_reserved_pages_win(self):
        self.report[self.target]["missing"] = []
        self.assertEqual(self.run_match()[0]["status"], "existing decision or title")
        self.report[self.target]["missing"] = ["title"]
        self.report["other"] = dict(kind="feat", leads=[7])
        self.assertEqual(self.run_match()[0]["status"], "page already claimed")
        self.assertFalse(self.evidence["reviews"])

    def test_conflicting_permalinks_or_publications(self):
        self.urls[1] += "9"
        self.assertFalse(self.run_match()[0]["status"] == "provisional title")
        self.entries[self.target]["source_ids"] = ["another"]
        self.assertEqual(self.run_match()[0]["status"], "no unique English identity")
        self.assertFalse(self.evidence["reviews"])

    def test_no_guessing_when_duplicates_or_missing_aon(self):
        self.assertTrue(all(x["status"] == "competing identities" for x in self.run_match(2)))
        self.urls.pop(0)
        self.assertEqual(self.run_match()[0]["status"], "no unique English identity")
        self.assertFalse(self.evidence["reviews"])


if __name__ == "__main__":
    unittest.main()
