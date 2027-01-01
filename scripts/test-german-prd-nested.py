"""Original fixtures for the private PRD inventory and fallback importer."""

from pathlib import Path
import runpy
import tempfile
import tomllib
import unittest

prd = runpy.run_path(str(Path(__file__).with_name("german-prd-nested.py")))
TARGET = "ref/feat/ring-bell"
BOOKS = {"Werkstatt": "workshop"}


class Fallback(unittest.TestCase):
    def setUp(self):
        self.contexts = {TARGET: dict(english_sha256="fixture", entry=dict(
            kind="feat", source_ids=["workshop"],
            body=[dict(t="paragraph", content=[dict(t="text", v="Ring 2 bells.")])]))}
        self.rows = {("feat", 7): dict(title="Läuten", book="Werkstatt", digest="row")}
        self.records = {}
        self.review = dict(target=TARGET, page=7, decision="confirmed", english_sha256="fixture",
                           evidence="Matched the same printing.", row_sha256="row")

    def inventory(self):
        return prd["inventory"](self.contexts, self.records, self.rows, BOOKS)

    def apply(self, *reviews):
        report = self.inventory()
        prd["apply_reviews"](report, self.records, self.rows, BOOKS, self.contexts, reviews)
        return report[TARGET]

    def prose(self, text):
        return dict(self.review, paragraphs=[text], paragraphs_sha256=prd["digest"]([text]))

    def test_only_complete_indexes_and_matching_page_ids(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            row = dict(ID=7, Name='<a href="/Permalink?page_id=7" target="_blank">Ton</a>',
                       Regelwerk="Werkstatt")
            index = dict(recordsTotal=1, recordsFiltered=1, data=[row])
            for kind in prd["KINDS"]:
                (root / f"{kind}.json").write_text(prd["dump"](index))
            self.assertEqual(len(prd["indexes"](root)), 5)
            for invalid in (dict(index, recordsTotal=2), dict(index, data=[dict(row, ID=8)]),
                            dict(index, recordsTotal=2, recordsFiltered=2, data=[row, row])):
                (root / "feat.json").write_text(prd["dump"](invalid))
                with self.assertRaises(ValueError):
                    prd["indexes"](root)

    def test_name_and_book_are_leads_only(self):
        self.records[TARGET] = ({}, {"title": "Läuten"})
        self.assertEqual(self.apply()["status"], "lead")
        self.rows["feat", 8] = self.rows["feat", 7]
        self.assertEqual(self.apply()["status"], "ambiguous")
        self.assertNotIn("body", self.records[TARGET][1])

    def test_no_inferred_absence(self):
        self.assertEqual(self.apply()["status"], "unexamined")
        for decision in ("absent", "ambiguous"):
            self.assertEqual(self.apply(dict(self.review, decision=decision))["status"], decision)
        self.assertFalse(self.records)

    def test_reject_stale_or_conflicting_evidence(self):
        for change in (dict(english_sha256="old"), dict(row_sha256="old"), dict(evidence=""),
                       dict(paragraphs=["2 Glocken."], paragraphs_sha256="old")):
            with self.assertRaises(ValueError):
                self.apply(dict(self.review, **change))
        with self.assertRaises(ValueError):
            self.apply(self.review, self.review)
        self.rows["feat", 7]["book"] = "Different edition"
        with self.assertRaises(ValueError):
            self.apply(self.review)

    def test_source_page_cannot_supply_two_targets(self):
        self.contexts["other"] = self.contexts[TARGET]
        with self.assertRaises(ValueError):
            self.apply(self.review, dict(self.review, target="other"))

    def test_preserve_foundry_title_and_separate_provenance(self):
        self.records[TARGET] = (dict(source_locator="bell", source_revision="1", edition="PF1"),
                                dict(title="Glockenklang"))
        result = self.apply(self.prose("Läute 2 Glocken."))
        self.assertEqual(result["added"], ["body"])
        meta, content = self.records[TARGET]
        self.assertEqual(content["title"], "Glockenklang")
        self.assertEqual(meta["notice"], "mixed")
        self.assertIn("bell | PRD page 7 (body)", meta["source_locator"])
        self.assertEqual(content["body"][0]["content"][0]["type"], "text")
        before = prd["digest"](self.records)
        self.assertEqual(self.apply(self.prose("Andere 2 Glocken."))["added"], [])
        self.assertEqual(prd["digest"](self.records), before)

    def test_number_or_link_loss_keeps_english_body(self):
        self.assertIn("body_fallback", self.apply(self.prose("Läute 3 Glocken.")))
        self.contexts[TARGET]["entry"]["body"][0]["content"].append(
            dict(t="link", target="ref/item/bell", c=[dict(t="text", v="Bell")]))
        self.assertIn("body_fallback", self.apply(self.prose("Läute 2 Glocken.")))
        self.assertEqual(self.records[TARGET][1], {"title": "Läuten"})

    def test_no_html(self):
        with self.assertRaises(ValueError):
            self.apply(self.prose("<p>2 Glocken</p>"))

    def test_existing_sections_block_whole_body_replacement(self):
        self.records[TARGET] = (dict(source_locator="bell", source_revision="1", edition="PF1"),
                                dict(sections={"bell": {"title": "Glocke"}}))
        result = self.apply(self.prose("Läute 2 Glocken."))
        self.assertEqual(result["added"], ["title"])
        self.assertIn("body_fallback", result)
        self.assertIn("bell", self.records[TARGET][1]["sections"])

    def saved_passage(self, directory, content):
        source = (f'<!--include--><a id="Laeuten" name="Laeuten" href="#Laeuten" '
                  f'class="anchor" title=""></a><h3 id="h7-1" class="heading">Läuten'
                  f'<a class="self-link" href="#h7-1"></a></h3>{content}<!--/include-->')
        raw = source.encode()
        (directory / "chapter.html").write_bytes(raw)
        return dict(file="chapter.html", sha256=prd["sha"](raw), anchor="Laeuten",
                    locator="https://prd.5footstep.de/Fixture", printing="Fixture, first printing",
                    mechanics="Same count and prerequisite in both editions.")

    def test_complete_saved_passage_keeps_canonical_links_and_format(self):
        english = self.contexts[TARGET]["entry"]["body"][0]["content"]
        english.extend([dict(t="break"), dict(t="strong", c=[dict(t="text", v="Benefit:")]),
                        dict(t="link", target="ref/item/bell", c=[dict(t="text", v="Bell")])])
        with tempfile.TemporaryDirectory() as tmp:
            directory = Path(tmp)
            passage = self.saved_passage(directory, '<p id="p7-1" class="auto">Läute 2 Glocken.'
                                         '<br><strong>Vorteil:</strong> <a href="/bell">Glocke</a>.</p>')
            passage["links"] = {"/bell": {"target": "ref/item/bell"}}
            report = self.inventory()
            prd["apply_reviews"](report, self.records, self.rows, BOOKS, self.contexts,
                                 [dict(self.review, passage=passage)], directory)
        meta, content = self.records[TARGET]
        self.assertEqual(report[TARGET]["added"], ["body", "title"])
        self.assertTrue(meta["source_revision"].startswith("row/" + passage["sha256"]))
        self.assertIn("#Laeuten", meta["source_locator"])
        self.assertEqual(content["body"][0]["content"][-2],
                         dict(type="link", target="ref/item/bell", label="Glocke"))
        self.assertIn(dict(type="break"), content["body"][0]["content"])

    def test_saved_passage_refuses_unreviewed_or_partial_snapshots(self):
        for html, update in (
            ('<p>Läute 2 Glocken.</p>', {"sha256": "old"}),
            ('<p>Läute 2 Glocken.</p>', {"anchor": "Wrong"}),
            ('<p>Läute 2 <a href="/bell">Glocken</a>.</p>', {}),
            ('<p>Läute 2 <a href="/bell">Glocken</a>.</p>',
             {"links": {"/bell": {"target": "ref/item/wrong"}}}),
            ('<p>Läute 2 Glocken.</p><script>extra()</script>', {}),
            ('<p><strong>Vorteil:</strong> Läute 2 Glocken.</p>', {}),
        ):
            with self.subTest(html=html, update=update), tempfile.TemporaryDirectory() as tmp:
                directory = Path(tmp)
                self.records.clear()
                passage = self.saved_passage(directory, html) | update
                report = self.inventory()
                prd["apply_reviews"](report, self.records, self.rows, BOOKS, self.contexts,
                                     [dict(self.review, passage=passage)], directory)
                self.assertIn("body_fallback", report[TARGET])
                self.assertNotIn("body", self.records[TARGET][1])

    def test_reject_stale_or_nonprovisional_foundry_input(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp)
            (path / "records").mkdir()
            (path / "pack.toml").write_text(
                'format_version = 1\nlocale = "de"\nrevision = "1"\n[notices]\nfoundry = "Local"\n')
            meta = dict(target=TARGET, notice="foundry", review="provisional",
                        source_revision="1", english_sha256="fixture")
            for change in ({}, dict(review="reviewed"), dict(english_sha256="old")):
                (path / "records/bell.translation").write_text(
                    "+++\n" + prd["toml"](meta | change) + '+++\n{"title":"Läuten"}')
                if not change:
                    self.assertIn(TARGET, prd["foundry"](path, self.contexts)[1])
                else:
                    with self.assertRaises(ValueError):
                        prd["foundry"](path, self.contexts)

    def test_deterministic_provisional_pack(self):
        self.apply(self.review)
        with tempfile.TemporaryDirectory() as tmp:
            paths = [Path(tmp) / name for name in ("first", "second")]
            for path in paths:
                prd["write_pack"](path, dict(revision="1", notices=dict(foundry="Local")), self.records)
            for file in paths[0].rglob("*"):
                if file.is_file():
                    self.assertEqual(file.read_bytes(), (paths[1] / file.relative_to(paths[0])).read_bytes())
            header = tomllib.loads((paths[0] / "pack.toml").read_text())
            self.assertIn("prd", header["notices"])
            self.assertEqual(self.records[TARGET][0]["review"], "provisional")


if __name__ == "__main__":
    unittest.main()
