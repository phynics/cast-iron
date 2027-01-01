"""Original fixtures for the German coverage report."""
from pathlib import Path
import runpy
import unittest

M = runpy.run_path(str(Path(__file__).with_name("german-progress-nested.py")))
ID = "ref/item/bell"
SHA = "a" * 64
ROW = dict(english_sha256=SHA, headings=[["sec-tone", 2]], entry=dict(
    id=ID, source_ids=["core-rulebook", "other"], kind="item", title="Bell",
    fields={"kind": "item"}, body=[
        {"t": "paragraph", "content": [{"t": "text", "v": "A bell."}]},
        {"t": "stat_block"},
        {"t": "heading", "content": [{"t": "text", "v": "Tone"}]},
        {"t": "paragraph", "content": [{"t": "text", "v": "A high note."}]},
    ]))


def tree(sha=SHA, **values):
    return {ID: (None, dict(english_sha256=sha, review="provisional"), values,
                 dict(notice="prd", notice_text="Research", source_locator="PRD page 7"))}


class Progress(unittest.TestCase):
    def test_separate_section_coverage(self):
        old = tree(title="Glocke")
        new = tree(sections={"sec-tone": {"body": [
            {"type": "paragraph", "content": [{"type": "text", "text": "Ein hoher Ton."}]}]}})
        result = M["progress"]([ROW], old, new)
        self.assertEqual(result["remaining"], {"titles": 9000, "bodies": 4000})
        self.assertEqual(M["TARGETS"], {"spell": 1600})
        self.assertEqual(result["change_counts"], {"lost": 1, "added": 1})
        for group in ("core", "all", "kind/item", "book/core-rulebook", "book/other"):
            info = result["groups"][group]
            self.assertEqual(info["eligible"]["initial_body"], 0)
            self.assertEqual(info["after"]["bodies"], 0)
            self.assertEqual(info["after"]["any_prose"], 1)
            self.assertEqual(info["before"]["title_only"], 1)
        self.assertEqual(result["core_gaps"][0]["missing"], [("paragraphs", "0"), ("sections", "sec-tone", "title"), ("title",)])

    def test_stale_unknown_unsupported_duplicate(self):
        for rows, records in [([ROW], tree(sha="b"*64, title="Glocke")),
                              ([ROW], tree(body=["bad"])), ([ROW, ROW], {}), ([], tree(title="Glocke"))]:
            with self.assertRaises(ValueError):
                M["progress"](rows, {}, records)

    def test_exclude_machine_source_and_lineage(self):
        mixed = tree(title="Glocke")
        mixed[ID][3].update(notice="mixed", source_locator="PRD page 7 | machine/model")
        with self.assertRaises(ValueError):
            M["progress"]([ROW], {}, mixed)
        link = dict(field=["title"], selection="machine", field_sha256=M["R"]["digest"]("Glocke"))
        with self.assertRaises(ValueError):
            M["progress"]([ROW], {}, tree(title="Glocke"), {ID: dict(english_sha256=SHA, fields=[link])})

    def test_bound_lineage(self):
        link = dict(field=["title"], selection="prd", field_sha256=M["R"]["digest"]("Glocke"))
        lineage = {ID: dict(english_sha256=SHA, fields=[link])}
        result = M["progress"]([ROW], {}, tree(title="Glocke"), lineage)
        self.assertEqual(result["source_fields"], {"prd": 1})
        with self.assertRaises(ValueError):
            M["progress"]([ROW], {}, tree(title="Schelle"), lineage)


if __name__ == "__main__":
    unittest.main()
