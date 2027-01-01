"""Synthetic fixtures, no model or network required."""
from collections import Counter
from pathlib import Path
import runpy
import sqlite3
import unittest

M = runpy.run_path(str(Path(__file__).with_name("german-machine-nested.py")))


class Machine(unittest.TestCase):
    def setUp(self):
        db = sqlite3.connect(":memory:")
        self.addCleanup(db.close)
        self.cache = M["Cache"](db, "fixture", {"Bell": "Glocke"})

    def test_book_and_kind_selection_precedes_limit(self):
        def row(kind, *books):
            return {"entry": {"kind": kind, "source_ids": books, "body": []}}
        rows = {"z": row("feat", "core-rulebook", "other"), "b": row("feat", "other"),
                "c": row("feat", "other"), "a": row("spell", "core-rulebook")}
        select = M["selection"]
        self.assertEqual(select(rows, None, False, False, None), ["a", "z", "b", "c"])
        self.assertEqual(select(rows, "feat", True, False, None), ["z"])
        self.assertEqual(select(rows, "feat", False, True, 1), ["b"])
        self.assertEqual(select(rows, "spell", False, True, None), [])

    def test_parallel_batches_keep_cache_keys_and_values(self):
        samples = [f"Sample {i}" for i in range(135)]
        for source in samples:
            self.cache.text(source, True)
        with M["ThreadPoolExecutor"](max_workers=3) as pool:
            self.cache.generate(lambda batch: [s.replace("Sample", "Probe") for s in batch], pool.map)
        self.assertEqual([self.cache.text(s, False) for s in samples], [f"Probe {i}" for i in range(135)])

    def test_resume_and_invalidate(self):
        source = "  Ring.  Ring. "
        self.cache.text(source, True)
        self.assertEqual(list(self.cache.pending.values()), ["Ring."])
        self.cache.generate(lambda batch: ["Läute."])
        other = M["Cache"](self.cache.db, "fixture", {"Bell": "Glocke"})
        self.assertEqual(other.text(source, False), "  Läute.  Läute. ")
        other.text(source, True)
        self.assertFalse(other.pending)
        for model, terms, text in [("new", other.glossary, source), ("fixture", {}, source),
                                   ("fixture", other.glossary, "Different.")]:
            with self.assertRaises(M["Unsupported"]):
                M["Cache"](other.db, model, terms).text(text, False)

    def test_invalid_output(self):
        for result in [None, "", "1d8", "1d8 und 2", "2 und 1d6", "1d6 und 2 <b>"]:
            self.assertFalse(M["valid"]("1d6 plus 2", result))
        self.assertTrue(M["valid"]("1d6 plus 2", "1d6 und 2"))

        for source, changed in [(".5", ".9"), ("−.5", "+.5"), (".5%", ".5"),
                                ("-,5", ",5"), ("+.5 %", ".5 %"), ("1/2", "1.2")]:
            self.assertFalse(M["valid"]("Weight " + source, "Gewicht " + changed))
            self.assertTrue(M["valid"]("Weight " + source, "Gewicht " + source))

    def test_keyless_heading_keeps_title_and_emphasis_survives(self):
        row = {"entry": {"title": "Bell", "body": [{"t": "heading", "level": 1}]},
               "headings": []}
        for collect in (True, False):
            counts = Counter()
            self.assertEqual(M["fields"](row, self.cache, collect, counts, "all"), {"title": "Glocke"})
            self.assertEqual(counts["English heading has no canonical key"], 1)
        row["entry"]["body"] = [{"t": "paragraph", "content": [
            {"t": "em", "c": [{"t": "text", "v": "Bell"}]}]}]
        body = M["fields"](row, self.cache, False, Counter(), "all")["body"]
        self.assertEqual(body[0]["content"], [
            {"type": "emphasis", "content": [{"type": "text", "text": "Glocke"}]}])

    def test_distance_unit_spelling(self):
        self.assertTrue(M["valid"]("Speed 30 feet", "Bewegungsrate 30 Fuß"))
        self.assertFalse(M["valid"]("Speed 30 feet", "Bewegungsrate 20 Fuß"))
        self.assertFalse(M["valid"]("Speed 30 feet", "Bewegungsrate 30 Meter"))
        self.assertFalse(M["valid"]("Speed 30 feet", "Bewegungsrate 30"))

    def test_terminology_and_dice(self):
        cache = M["Cache"](self.cache.db, "fixture", {}, {"feat": "Talent"})
        cache.text("Choose a feat.", True)
        cache.generate(lambda batch: ["Wähle eine Leistung."])
        with self.assertRaisesRegex(M["Unsupported"], "terminology"):
            cache.text("Choose a feat.", False)
        self.assertFalse(M["valid"]("Roll d6", "Würfle 6"))
        self.assertFalse(M["valid"]("Roll d%", "Würfle"))

    def test_preserve_typed_structure(self):
        nodes = [{"t": "link", "c": [{"t": "text", "v": "Bell"}],
                  "target": "ref/item/bell", "anchor": "sec-tone"}]
        paragraph = {"t": "paragraph", "content": [{"t": "strong", "c": nodes}]}
        table = {"t": "table", "head": [{"cells": [{"content": nodes}]}],
                 "body": [{"cells": [{"content": [{"t": "text", "v": "42"}]}]}]}
        row = {"entry": {"title": "Bell", "body": [{"t": "stat_block"}, paragraph,
               {"t": "heading", "level": 1}, {"t": "list", "ordered": True, "items": [[table]]}]},
               "headings": [["sec-tone", 2]]}
        result = M["fields"](row, self.cache, False, Counter(), "all")
        self.assertEqual(result["title"], "Glocke")
        link = result["body"][0]["content"][0]["content"][0]
        self.assertEqual(link, dict(type="link", target="ref/item/bell", anchor="sec-tone",
                                    label="Glocke"))
        item = result["sections"]["sec-tone"]["body"][0]["items"][0][0]
        self.assertEqual(item["headings"][0][0], link)
        self.assertEqual(item["rows"][0][0][0]["text"], "42")

    def test_no_partial_or_unchanged_overlays(self):
        paragraph = {"t": "paragraph", "content": [{"t": "text", "v": "Bell"}]}
        for extra in [{"t": "quote"}, {"t": "stat_block"}]:
            row = {"entry": {"title": "42", "body": [paragraph, extra, paragraph]}, "headings": []}
            result = M["fields"](row, self.cache, False, Counter(), "all")
            self.assertEqual(set(result), {"paragraphs"})
            self.assertEqual(set(result["paragraphs"]), {"0", "2"})
            self.assertEqual(result["paragraphs"]["0"][0]["content"][0]["text"], "Glocke")
        for extra in [{"t": "paragraph", "content": [{"t": "text", "v": "Missing"}]}]:
            row = {"entry": {"title": "42", "body": [paragraph, extra]}, "headings": []}
            self.assertFalse(M["fields"](row, self.cache, False, Counter(), "all"))


if __name__ == "__main__":
    unittest.main()
