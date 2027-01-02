"""Synthetic coverage for the offline chapter inventory and Core staging."""

from pathlib import Path
import runpy
import tempfile
import unittest

chapters = runpy.run_path(str(Path(__file__).with_name("german-chapters-nested.py")))
TARGET = "ref/rule/example"
CHAPTER = "/Grundregelwerk/Kampf"
HTML = """
<article id="page-show"><header><h1>Kampf</h1></header>
<section id="section-content">
<!--include--><a id="Bogen" name="Bogen" href="#Bogen" class="anchor" title=""></a>
<h2 id="h42-1" class="heading">Bogen<a class="self-link" href="#h42-1"></a></h2>
<p id="p42-1" class="auto">Der Bogen kostet 2 Münzen.</p><!--/include-->
<a id="Pfeil" name="Pfeil" href="#Pfeil" class="anchor" title=""></a>
<h2 id="h43-1" class="heading">Pfeil</h2><p>Ein anderes Thema.</p>
</section></article>
"""
HOME = """
<nav id="site-navigation"><a href="/Grundregelwerk">Grundregelwerk</a>
<a href="/Grundregelwerk/Kampf">Kampf</a>
<a href="/Grundregelwerk/Fertigkeiten">Fertigkeiten</a>
<a href="/Grundregelwerk/_edit?bad=1">Bearbeiten</a>
<a href="https://elsewhere.example/">External</a></nav>
"""


class ChapterTests(unittest.TestCase):
    def setUp(self):
        self.snapshot = dict(path=CHAPTER, file="chapter.html", observed="2027-01-01",
                             sha256=chapters["sha"](HTML.encode()))
        self.pages = {CHAPTER: self.snapshot | chapters["inspect_page"](HTML)}
        paragraph = {"t": "paragraph", "content": [{"t": "text", "v": "A bow costs 2 coins."}]}
        self.entries = {TARGET: dict(english_sha256="a" * 64, headings=[],
                                     entry=dict(id=TARGET, kind="rule", title="Bow", body=[paragraph]))}
        self.mapping = dict(target=TARGET, english_sha256="a" * 64,
                            snapshot_sha256=self.snapshot["sha256"], path=CHAPTER,
                            heading="h42-1", title="Bogen", action="title,body",
                            note="Same item in the Core chapter.", mechanics="Both specify a price of 2.")

    def test_inventory_distinguishes_links_from_observations(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / self.snapshot["file"]).write_text(HTML, encoding="utf-8")
            rows, _ = chapters["inventory"](HOME, root, [self.snapshot])
            by_path = {row["path"]: row for row in rows}
            self.assertEqual(len(rows), 3)
            self.assertEqual(by_path[CHAPTER]["status"], "observed")
            self.assertEqual(by_path["/Grundregelwerk/Fertigkeiten"]["status"], "link-only")
            first = by_path[CHAPTER]["sections"]["h42-1"]
            self.assertEqual(first, dict(title="Bogen", level=2, page_id=42, anchor="Bogen"))
            with self.assertRaisesRegex(ValueError, "stale PRD snapshot"):
                chapters["inventory"](HOME, root, [self.snapshot | {"sha256": "0" * 64}])

    def test_manifest_and_evidence_are_json_arrays(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "input.json"
            path.write_text(chapters["dump"]([self.snapshot]), encoding="utf-8")
            self.assertEqual(chapters["read_rows"](path), [self.snapshot])
            path.write_text('{"path": "wrong.shape"}', encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "array of JSON objects"):
                chapters["read_rows"](path)

    def test_typed_complete_body_stops_at_next_sibling(self):
        ledger, additions = chapters["stage"](self.entries, {}, self.pages, [self.mapping])
        self.assertEqual(ledger[TARGET]["status"], "provisional")
        _, fields = additions[TARGET]
        self.assertEqual(fields["title"], "Bogen")
        self.assertEqual(fields["body"], [{"type": "paragraph", "content": [
            {"type": "text", "text": "Der Bogen kostet 2 Münzen."}
        ]}])

    def test_mechanical_difference_withholds_body(self):
        section = self.pages[CHAPTER]["sections"]["h42-1"]
        section["passage"] = section["passage"].replace("2 Münzen", "3 Münzen")
        ledger, additions = chapters["stage"](self.entries, {}, self.pages, [self.mapping])
        self.assertIn("body_hold", ledger[TARGET]["mappings"][0])
        self.assertEqual(additions[TARGET][1], {"title": "Bogen"})

    def test_source_and_context_binding(self):
        for key, value, message in [("snapshot_sha256", "b" * 64, "stale chapter"),
                                    ("english_sha256", "b" * 64, "stale English"),
                                    ("title", "Pfeil", "heading changed")]:
            with self.subTest(key=key), self.assertRaisesRegex(ValueError, message):
                chapters["stage"](self.entries, {}, self.pages, [self.mapping | {key: value}])

    def test_existing_target_stays_byte_identical(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            source = root / "base.translation"
            source.write_bytes(b"preserved verbatim")
            existing = {TARGET: source}
            ledger, additions = chapters["stage"](self.entries, existing, self.pages, [self.mapping])
            self.assertEqual(ledger[TARGET]["status"], "existing-preserved")
            self.assertFalse(additions)
            header = dict(revision="foundry-base", notices=dict(foundry="Review pending."))
            chapters["write_tree"](root / "staged", header, existing, additions)
            self.assertEqual((root / "staged/records/base.translation").read_bytes(), source.read_bytes())

    def test_recovery_keeps_foundry_fields_and_binds_each_source(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            path = root / "original.translation"
            meta = dict(target=TARGET, notice="foundry", source_locator="translations/x#/entries/Bow",
                        source_revision="11.5.2", edition="PF1; Foundry v11.11",
                        review="provisional", english_sha256="a" * 64)
            path.write_text("+++\n" + chapters["toml"](meta) + '+++\n{"title":"Foundry"}')
            ledger, additions = chapters["recover"](self.entries, {TARGET: path}, self.pages, [self.mapping])
            result, fields = additions[TARGET]
            self.assertEqual(fields["title"], "Foundry")
            self.assertEqual(result["notice"], "mixed")
            self.assertTrue(result["source_locator"].startswith(meta["source_locator"] + " | PRD page 42 (body)"))
            self.assertEqual(result["source_revision"], "11.5.2 | " + self.snapshot["sha256"])
            self.assertEqual(ledger[TARGET]["mappings"][0]["added"], ["body"])
            chapters["write_tree"](root / "out", dict(revision="base", notices={"foundry": "Local"}),
                                   {TARGET: path}, additions)
            self.assertEqual(len(list((root / "out/records").iterdir())), 1)

    def test_recovery_separates_nested_table_and_initial_prose(self):
        html = HTML.replace("<!--/include-->", """
            <h3 id="h42-2">Werte</h3>
            <div class="table_wrapper"><table class="usertable sortable">
            <tr><th>A</th><th>B</th></tr><tr><td>2</td><td>3</td></tr>
            </table></div><p>Unrelated text.</p>""")
        self.pages[CHAPTER].update(chapters["inspect_page"](html))
        entry = self.entries[TARGET]
        entry["headings"] = [["values", 1]]

        def cells(*values):
            return [{"cells": [{"content": [{"t": "text", "v": value}]} for value in values]}]

        entry["entry"]["body"].extend([
            dict(t="heading", level=3, content=[dict(t="text", v="Values")]),
            dict(t="table", head=cells("First", "Second"), body=cells("2", "3")),
        ])
        child = self.mapping | dict(heading="h42-2", title="Werte", english_section="values", table_only=True)
        _, additions = chapters["recover"](self.entries, {}, self.pages, [self.mapping, child])
        fields = additions[TARGET][1]
        self.assertEqual(len(fields["body"]), 1)
        values = fields["sections"]["values"]
        self.assertEqual(values["title"], "Werte")
        self.assertEqual([b["type"] for b in values["body"]], ["table"])
        entry["entry"]["body"][-1]["body"] = cells("3", "2")
        ledger, additions = chapters["recover"](self.entries, {}, self.pages, [child])
        self.assertIn("body_hold", ledger[TARGET]["mappings"][0])
        self.assertNotIn("body", additions[TARGET][1]["sections"]["values"])

    def test_paragraph_recovery_requires_a_mixed_span_and_exact_block(self):
        row = self.mapping | dict(action="body", english_paragraph="0", paragraphs=["p42-1"])
        with self.assertRaisesRegex(ValueError, "invalid English paragraph"):
            chapters["recover"](self.entries, {}, self.pages, [row])
        self.entries[TARGET]["entry"]["body"].append(dict(t="quote", content=[]))
        _, additions = chapters["recover"](self.entries, {}, self.pages, [row])
        self.assertEqual(set(additions[TARGET][1]), {"paragraphs"})
        self.assertEqual(additions[TARGET][1]["paragraphs"]["0"][0]["type"], "paragraph")
        ledger, additions = chapters["recover"](self.entries, {}, self.pages, [row | dict(paragraphs=["p43-1"])])
        self.assertFalse(additions)
        self.assertIn("body_hold", ledger[TARGET]["mappings"][0])
        with self.assertRaisesRegex(ValueError, "duplicate mapping"):
            chapters["recover"](self.entries, {}, self.pages, [row, row])

    def test_mixed_section_paragraph_survives_initial_body(self):
        entry = self.entries[TARGET]
        entry["headings"] = [["more", 1]]
        blocks = entry["entry"]["body"]
        blocks.extend([dict(t="heading", level=3, content=[dict(t="text", v="More")]),
                       blocks[0], dict(t="quote", content=[])])
        row = self.mapping | dict(action="body", english_paragraph="2", paragraphs=["p42-1"])
        _, additions = chapters["recover"](self.entries, {}, self.pages, [self.mapping, row])
        self.assertIn("body", additions[TARGET][1])
        self.assertIn("2", additions[TARGET][1]["paragraphs"])

    def test_noncontiguous_or_reordered_paragraph_selection_fails(self):
        section = {"passage": "".join(f'<p id="p42-{i}" class="auto">Test</p>' for i in range(1, 4))}
        for ids in [["p42-1", "p42-3"], ["p42-2", "p42-1"], ["p42-1", "p42-1"]]:
            with self.subTest(ids=ids), self.assertRaises(ValueError):
                chapters["reviewed_fragment"](section, {"paragraphs": ids})

    def test_existing_machine_pack_rejected(self):
        with tempfile.TemporaryDirectory() as tmp:
            pack = Path(tmp)
            records = pack / "records"
            records.mkdir()
            header = 'format_version = 1\nlocale = "de"\n[notices]\n'
            for key, value in [("composed-machine", "Generated"),
                               ("mixed", chapters["COMPOSE"]["MACHINE_NOTICE"])]:
                (pack / "pack.toml").write_text(header + chapters["toml"]({key: value}), encoding="utf-8")
                with self.assertRaisesRegex(ValueError, "machine translation notice"):
                    chapters["read_existing"](pack, self.entries)
            (pack / "pack.toml").write_text(header + 'mixed = "Local research."\n', encoding="utf-8")
            meta = {"target": TARGET, "notice": "mixed", "source_locator": "editorial/a | machine/de/b"}
            (records / "test.translation").write_text("+++\n" + chapters["toml"](meta) + "+++\n{}",
                                                       encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "machine translation provenance"):
                chapters["read_existing"](pack, self.entries)

    def test_links_require_explicit_canonical_disposition(self):
        section = self.pages[CHAPTER]["sections"]["h42-1"]
        section["passage"] = section["passage"].replace("Bogen", '<a href="/Grundregelwerk">Bogen</a>')
        for dispositions, reason in [
            ({}, "explicit disposition"),
            ({"/Grundregelwerk": {"target": "ref/rule/elsewhere"}}, "canonical link destinations, counts or order differ"),
        ]:
            with self.subTest(dispositions=dispositions):
                ledger, additions = chapters["stage"](self.entries, {}, self.pages,
                                                      [self.mapping | {"links": dispositions}])
                self.assertIn(reason, ledger[TARGET]["mappings"][0]["body_hold"])
                self.assertNotIn("body", additions[TARGET][1])


if __name__ == "__main__":
    unittest.main()
