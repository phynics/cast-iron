"""Synthetic spell review fixtures. No private snapshots required."""

from pathlib import Path
import runpy
import unittest

fixtures = runpy.run_path(str(Path(__file__).with_name("test-german-prd-nested.py")))
prd = fixtures["prd"]


class SpellRecovery(unittest.TestCase):
    def setUp(self):
        self.case = fixtures["SpellSnapshots"]()
        self.case.setUp()
        self.body = self.case.contexts[self.case.target]["entry"]["body"]
        self.ref = dict(node=0, offset=8, label="Glocken", target=self.case.target,
                        english_sha256="test", anchor="sound")

    def expect_link(self):
        self.body[0]["content"].append(dict(t="link", target=self.case.target, anchor="sound",
                                            c=[dict(t="text", v="bells")]))

    def attempt(self, source, **fields):
        review = self.case.boundary(source) | fields
        return self.case.run_import(source, [review])

    def test_reviewed_link_preserves_its_exact_span_anchor_and_provenance(self):
        self.expect_link()
        source = self.case.source
        result, meta, record = self.attempt(source, references=[self.ref])
        self.assertIn(result["boundary_review_sha256"], meta["source_revision"])
        self.assertEqual(record["body"][0]["content"], [
            dict(type="text", text="Läute 2 "),
            dict(type="link", label="Glocken", target=self.case.target, anchor="sound"),
            dict(type="text", text=".")])
        stale = self.case.boundary(source) | dict(references=[self.ref])
        self.assertNotIn("body", self.case.run_import(source.replace("Läute", "Spiele"), [stale])[2])

    def test_wrong_destination_node_label_or_multiplicity_stays_on_fallback(self):
        self.expect_link()
        for change in (dict(anchor="elsewhere"), dict(offset=-1), dict(node=1), dict(label="Glocke!")):
            with self.subTest(change=change):
                self.assertNotIn("body", self.attempt(self.case.source, references=[self.ref | change])[2])
        self.assertNotIn("body", self.attempt(self.case.source, references=[self.ref] * 2)[2])
        self.expect_link()
        self.assertNotIn("body", self.attempt(self.case.source, references=[self.ref] * 2)[2])
        with self.assertRaisesRegex(ValueError, "stale spell reference"):
            self.attempt(self.case.source, references=[self.ref | dict(english_sha256="old")])

    def test_sentence_starts_preserve_emphasis_and_existing_text(self):
        self.expect_link()
        self.body.append(dict(t="paragraph", content=[dict(t="text", v="Wait.")]))
        source = self.case.source.replace("Glocken.", "<em>Glocken</em>. Warte.")
        fields = dict(references=[self.ref | dict(node=1, offset=0)])
        self.assertNotIn("body", self.attempt(source, **fields)[2])
        blocks = self.attempt(source, sentences=["Warte."], **fields)[2]["body"]
        self.assertEqual([prd["HTML"]["plain"](b["content"]).strip() for b in blocks],
                         ["Läute 2 Glocken.", "Warte."])
        self.assertEqual(blocks[0]["content"][1]["type"], "emphasis")
        for bad in (source.replace(". Warte.", " Warte."), source.replace("Warte.", "Warte. Warte."),
                    source.replace("Warte.", "Bleibe."), source.replace("2 <", "3 <")):
            self.assertNotIn("body", self.attempt(bad, sentences=["Warte."], **fields)[2])

    def test_joining_percent_spacing_is_opt_in_and_preserves_magnitude(self):
        self.body[0]["content"][0]["v"] = "Chance 20%."
        source = self.case.source.replace("Läute 2 Glocken.", "Chance von 20 %.")
        self.assertNotIn("body", self.attempt(source)[2])
        self.assertEqual(self.attempt(source, join_percent=True)[2]["body"][0]["content"][0]["text"],
                         "Chance von 20%.")
        for replacement in ("30 %", "20", "20 % + 1"):
            self.assertNotIn("body", self.attempt(source.replace("20 %", replacement), join_percent=True)[2])


if __name__ == "__main__":
    unittest.main()
