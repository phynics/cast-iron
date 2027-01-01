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
