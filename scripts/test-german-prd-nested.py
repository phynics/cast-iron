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


class SpellSnapshots(unittest.TestCase):
    def setUp(self):
        self.target = "ref/spell/bells"
        self.contexts = {self.target: dict(english_sha256="test", entry=dict(
            kind="spell", source_ids=["workshop"], fields=dict(
                school="illusion", levels=[dict(level=2, **{"class": "Wizard"})]),
            body=[dict(t="paragraph", content=[dict(t="text", v="Ring 2 bells.")])]))}
        self.index = {7: dict(Schule="Illusion", Magier="2", Beschreibung="Summary only")}
        self.rows = {("spell", 7): dict(title="Klang", book="Werkstatt", digest=prd["digest"](self.index[7]))}
        self.meta = dict(source_locator="fixture", source_revision="revision", edition="test",
                         review="provisional", english_sha256="test", notice="foundry")
        self.source = (
            '<section id="section-content" class="page dbclick">'
            '<a id="Klang" class="anchor" title=""></a>'
            '<h3 id="h7-1" class="heading"><span class="cl-stat-block-title">Klang</span>'
            '<a class="self-link" href="#h7-1"></a></h3><br>'
            '<p id="p7-1" class="auto"><strong>Schule:</strong> Illusion; Grad: MAG 2</p><br>'
            '<p id="p7-2" class="auto">Läute 2 Glocken.</p></section>')

    def run_import(self, source, boundaries=(), **content):
        records = {target: (self.meta, dict(title="Klang", **content)) for target in self.contexts}
        report = prd["inventory"](self.contexts, records, self.rows, BOOKS)
        with tempfile.TemporaryDirectory() as tmp:
            if source:
                (Path(tmp) / "7.html").write_text(source)
            prd["add_spells"](Path(tmp), self.index, report, records, self.rows, self.contexts,
                              boundaries=boundaries)
        return report[self.target], *records[self.target]

    def boundary(self, source, start="paragraph"):
        return dict(target=self.target, page=7, english_sha256="test",
                    row_sha256=self.rows["spell", 7]["digest"], start=start,
                    snapshot_sha256=prd["sha"](source.encode()), evidence="Checked printed breaks")

    def test_reviewed_description_after_resistance(self):
        source = self.source.replace('</p><br><p id="p7-2" class="auto">',
                                     '<br>\n<strong>Zauberresistenz:</strong> Ja<br>')
        review = self.boundary(source, "resistance")
        self.assertNotIn("body", self.run_import(source)[2])
        result, meta, content = self.run_import(source, [review])
        self.assertEqual(content["body"], self.run_import(self.source)[2]["body"])
        self.assertEqual(result["boundary_review_sha256"], prd["digest"](review))
        self.assertIn(prd["digest"](review), meta["source_revision"])
        changed = source.replace("2 Glocken", "3 Glocken")
        self.assertEqual(self.run_import(changed, [review])[0]["body_fallback"], "stale spell snapshot")
        for bad in (changed, source.replace("MAG 2", "MAG 3"), source.replace(" Ja", " Nein")):
            self.assertNotIn("body", self.run_import(bad, [self.boundary(bad, "resistance")])[2])

    def test_reviewed_breaks_preserve_numbering_and_require_current_evidence(self):
        source = self.source.replace("Glocken.", "Glocken.<br>\nWarte.")
        body = self.contexts[self.target]["entry"]["body"]
        body.append(dict(t="paragraph", content=[dict(t="text", v="Wait.")]))
        review = self.boundary(source)
        self.assertNotIn("body", self.run_import(source)[2])
        blocks = self.run_import(source, [review])[2]["body"]
        self.assertEqual([b["content"][0]["text"] for b in blocks], ["Läute 2 Glocken.", "Warte."])
        bad = source.replace("p7-2", "p7-4")
        self.assertNotIn("body", self.run_import(bad, [self.boundary(bad)])[2])
        for key in ("target", "page", "english_sha256", "row_sha256", "start", "evidence"):
            with self.subTest(key=key), self.assertRaisesRegex(ValueError, "boundary review"):
                self.run_import(source, [review | {key: ""}])
        with self.assertRaisesRegex(ValueError, "boundary review"):
            self.run_import(source, [review, review])

    def test_provisional_body_with_snapshot_provenance(self):
        result, meta, content = self.run_import(self.source)
        self.assertEqual(result["added"], ["body"])
        self.assertEqual(meta["review"], "provisional")
        self.assertIn(prd["sha"](self.source.encode()), meta["source_revision"])
        self.assertEqual(content["title"], "Klang")
        self.assertEqual(content["body"][0]["content"][0]["text"], "Läute 2 Glocken.")

    def test_preserves_existing_prose_and_holds_shared_candidates(self):
        self.assertEqual(self.run_import(self.source, body=["original"])[2]["body"], ["original"])
        self.assertNotIn("body", self.run_import(self.source, paragraphs={"1": "partial"})[2])
        self.contexts["ref/spell/other"] = self.contexts[self.target]
        self.assertNotIn("body", self.run_import(self.source)[2])

    def test_mismatch_never_substitutes_summary(self):
        for source in (None, self.source.replace("h7-", "h8-"), self.source.replace("Klang", "Ton"),
                       self.source.replace("2 Glocken", "4 Glocken"), self.source.replace("Illusion", "Bannzauber"),
                       self.source.replace("</section>", ""), self.source.replace("Läute", "<script>Läute</script>")):
            with self.subTest(source=source):
                self.assertNotIn("body", self.run_import(source)[2])
        self.contexts[self.target]["entry"]["fields"]["levels"][0]["level"] = 3
        self.assertNotIn("body", self.run_import(self.source)[2])

    def test_checks_every_paragraph_even_with_reordered_attributes(self):
        extra = '<p class="auto" id="p8-3">Andere Glocke.</p>'
        result = self.run_import(self.source.replace("</section>", extra + "</section>"))[0]
        self.assertEqual(result["body_fallback"], "inconsistent paragraphs")

    def test_rejects_unnumbered_material_after_the_description(self):
        for extra in ("Andere Glocke.", "<strong>Andere Glocke.</strong>", "<ul><li>Text</li></ul>"):
            result = self.run_import(self.source.replace("</section>", extra + "</section>"))[0]
            self.assertEqual(result["body_fallback"], "unnumbered spell material")
        self.assertIn("body", self.run_import(self.source.replace("</section>", "<br></section>"))[2])

    def test_only_confirmed_page_can_supply_a_link(self):
        other = "ref/spell/chime"
        self.contexts[other] = self.contexts[self.target]
        self.contexts[self.target]["entry"]["body"][0]["content"].append(
            dict(t="link", target=other, c=[dict(t="text", v="bells")]))
        for page in (8, 9):
            records = {self.target: (self.meta, dict(title="Klang"))}
            report = prd["inventory"](self.contexts, records, self.rows, BOOKS)
            report[other].update(status="confirmed", page=9, leads=[8])
            with tempfile.TemporaryDirectory() as tmp:
                link = f'<a href="/Permalink?page_id={page}">Glocken</a>'
                (Path(tmp) / "7.html").write_text(self.source.replace("Glocken", link))
                prd["add_spells"](Path(tmp), self.index, report, records, self.rows, self.contexts)
            self.assertEqual("body" in records[self.target][1], page == 9)

    def test_contiguous_spell_between_separately_numbered_variants(self):
        variant = '<!--include--><h3 id="h8-1" class="heading">Other</h3><!--/include--><br>'
        source = self.source.replace('<a id="Klang"', variant + '<a id="Klang"')
        source = source.replace('</section>', variant.replace('h8-', 'h9-') + '</section>')
        self.assertIn("body", self.run_import(source.replace("Illusion;", "Illusionsmagie;"))[2])
        self.assertNotIn("body", self.run_import(source.replace("h8-", "h7-"))[2])
        self.assertNotIn("body", self.run_import(source.replace("</section>", "More</section>"))[2])
        self.assertNotIn("body", self.run_import(source.replace("<!--/include-->", ""))[2])

    def test_reviewed_rule_link_keeps_required_anchor(self):
        item = dict(href="/Book/Rule", target=self.target, anchor="tone", evidence="checked",
                    english_sha256="test")
        mapping = prd["reviewed_links"]([item], self.contexts)
        entry = self.contexts[self.target]["entry"]
        entry["body"][0]["content"].append(dict(t="link", target=self.target, anchor="tone",
                                               c=[dict(t="text", v="sound")]))
        source = self.source.replace("Glocken", '<a href="/Book/Rule">Glocken</a>')
        row = self.index[7] | {"title": "Klang"}
        blocks = prd["spell_body"](source, 7, row, entry, mapping)
        self.assertEqual(list(prd["bulk"]["PILOT"]["links"](blocks)), [(self.target, "tone")])
        with self.assertRaises(ValueError):
            prd["spell_body"](source, 7, row, entry, {"/Book/Rule": (self.target, None)})
        for bad in ([item, item], [dict(item, english_sha256="stale")], [dict(item, href="/X/Zauber/A")]):
            with self.assertRaises(ValueError):
                prd["reviewed_links"](bad, self.contexts)

    def test_only_resolves_the_english_link(self):
        body = self.contexts[self.target]["entry"]["body"]
        body[0]["content"].append(dict(t="link", target=self.target, c=[dict(t="text", v="bells")]))
        self.assertNotIn("body", self.run_import(self.source)[2])
        linked = self.source.replace("Glocken", '<a href="/Permalink?page_id=7">Glocken</a>')
        named = linked.replace('href="/Permalink?page_id=7"', 'id="a-7" href="/Werkstatt/Zauber/Klang"')
        for markup in (linked, named):
            self.assertEqual(list(prd["bulk"]["PILOT"]["links"](self.run_import(markup)[2])), [(self.target, None)])
        self.assertNotIn("body", self.run_import(named.replace("a-7", "a-8"))[2])


if __name__ == "__main__":
    unittest.main()
