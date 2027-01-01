"""Original fixtures for the offline German mapping ledger."""
import io
import json
from pathlib import Path
import runpy
import tempfile
import unittest

mapping = runpy.run_path(str(Path(__file__).with_name("german-mapping-nested.py")))
classify = mapping["classify"]
digest = mapping["staged_digest"]


def english(identity, title="Silver Bell", kind="spell", path="entry", anchor=None, edition="PF1"):
    return dict(english_id=f"ref/{identity}", title=title, kind=kind, path=path, anchor=anchor,
                edition=edition, english_sha256="compiled", books=["fixture-book"])


def source(key="Silver Bell", records=("pf1.spells.bell",), kind="spell", translated=True,
           pack="pf1.spells", path="", edition="PF1"):
    return dict(key=key, title=key, kind=kind, records=list(records), has_translation=translated,
                pack=pack, source_path=f"translations/{pack}.json", path=path, edition=edition,
                translation_sha256="translation", unit_sha256="unit")


class MappingTests(unittest.TestCase):
    def test_exact_typed_edge_works_in_both_directions(self):
        spells = [english("bell"), english("feat-bell", kind="feat")]
        sources = [source()]
        classify(spells, sources, {}, {}, {}, {})
        self.assertEqual([row["status"] for row in spells], ["provisional", "unmatched"])
        self.assertEqual(sources[0]["status"], "provisional")
        self.assertEqual(spells[0]["candidates"][0]["key"], "Silver Bell")
        self.assertEqual(sources[0]["candidates"][0]["english_id"], "ref/bell")
        self.assertEqual(sources[0]["books"], ["fixture-book"])
        self.assertFalse(sources[0]["reviewed"])

    def test_both_directions_keep_conflicts(self):
        entries = [english("bell"), english("other-bell")]
        sources = [source(), source(records=("pf1.spells.second",), path="/alternative")]
        classify(entries, sources, {}, {}, {}, {})
        self.assertEqual([row["status"] for row in entries + sources], ["conflict"] * 4)

    def test_one_english_target_cannot_claim_two_source_keys(self):
        entries = [english("bell")]
        sources = [source(), source(records=("pf1.spells.second",), path="/alternative")]
        classify(entries, sources, {}, {}, {}, {})
        self.assertEqual([row["status"] for row in entries + sources], ["conflict"] * 3)

    def test_reviewed_exclusion_is_preserved_without_a_candidate(self):
        pack, key = "pf1.spells", "Silver Bell"
        entries, sources = [english("bell")], [source()]
        exclude = dict(pack=pack, key=key, evidence="Fixture printing differs")
        classify(entries, sources, {"exclusions": [exclude]}, {}, {pack: {key: {}}}, {})
        self.assertEqual(sources[0]["status"], "excluded")
        self.assertEqual(sources[0]["evidence"], exclude["evidence"])
        self.assertEqual(entries[0]["status"], "unmatched")
        self.assertFalse(entries[0]["candidates"])

    def test_kind_edition_and_weak_titles(self):
        entries = [english("bell", title="Silver Bell II"), english("wrong-edition", edition="PF2")]
        sources = [source(), source(key="Silver Bell II", kind="feat", pack="pf1.feats")]
        classify(entries, sources, {}, {}, {}, {})
        self.assertEqual([row["status"] for row in entries + sources], ["unmatched"] * 4)
        self.assertEqual(entries[0]["leads"][0]["method"], "family")
        self.assertFalse(entries[1]["leads"])

    def test_anchored_section_and_missing_translation(self):
        entry = english("rules", "Silver Bell", "rule", "body/2", "bell-on-use")
        table = english("tables", "Stone Whistle", "table", "body/7")
        sources = [source(kind="rule", pack="pf1.rules", path="/pages/Silver Bell", translated=False),
                   source(key="Stone Whistle", kind="table", pack="pf1.roll-tables")]
        classify([entry, table], sources, {}, {}, {}, {})
        self.assertEqual(entry["status"], "missing_translation")
        self.assertEqual(sources[0]["candidates"][0]["anchor"], "bell-on-use")
        self.assertEqual(table["status"], "excluded")
        self.assertFalse(sources[1]["candidates"])
        self.assertEqual(sources[1]["leads"][0]["path"], "body/7")

    def test_reviewed_overrides_keep_evidence_and_reject_stale_digests(self):
        pack, key, record = "pf1.spells", "Silver Bell", "pf1.spells.bell"
        value = {"name": "Fixture label"}
        base = {record: dict(title=key, pack=pack, type="spell", category="items", record=record)}
        german = {pack: {key: value}}
        corpus = {"ref/bell": dict(kind="spell", english_sha256="original")}
        review = dict(english_id="ref/bell", pack=pack, key=key, record=record,
                      english_sha256="original", translation_sha256=digest(value), evidence="Fixture first printing")
        entries, sources = [english("bell")], [source()]
        classify(entries, sources, {"mappings": [review]}, corpus, german, base)
        self.assertEqual([row["status"] for row in entries + sources], ["reviewed"] * 2)
        self.assertEqual(sources[0]["reviewed"], [review])
        self.assertEqual(sources[0]["reviewed_targets"][0]["english_sha256"], "compiled")
        with self.assertRaisesRegex(ValueError, "stale reviewed mapping"):
            classify(entries, sources, {"mappings": [dict(review, english_sha256="old")]}, corpus, german, base)

    def test_context_rejects_changed_compiled_entry_digest(self):
        self.check_context_change(english_sha256="stale-compiled-digest")

    def test_context_rejects_changed_canonical_heading(self):
        for headings in ([["changed-heading", 0]], [["sec-bell", 2]], [["sec-bell", False]]):
            with self.subTest(headings=headings):
                self.check_context_change(headings=headings)

    def check_context_change(self, **changed):
        header = {"base": {"manifest_sha256": "fixture"}, "corpus_tag": "v1.0.0"}
        row = {"entry": {"id": "ref/silver-bell"}, "english_sha256": "compiled",
               "headings": [["sec-bell", 0]]}

        def stream(entry):
            return io.StringIO(json.dumps(header) + "\n" + json.dumps(entry) + "\n")

        verify = mapping["verified_context"]
        self.assertEqual(list(verify(stream(row), stream(row), header)), [row])
        with self.assertRaisesRegex(ValueError, "differs from canonical output: ref/silver-bell"):
            list(verify(stream(dict(row, **changed)), stream(row), header))

    def test_stage_join_rejects_duplicate_missing_and_changed_values(self):
        pack, key, path = "pf1.items", "Silver Bell", "translations/pf1.items.json"
        value = {"name": "Fixture label"}
        files = {path: dict(pack=pack, sha256="file-digest", entries=1)}
        german = {pack: {key: value}}
        manifest = dict(schema_version=1, revision="11.5.2", archive_sha256=mapping["GERMAN_SHA"],
                        files=[dict(source_path=path, pack=pack, sha256="file-digest", entry_count=1)])
        row = dict(source_path=path, pack=pack, key=key, value=value, translation_sha256=digest(value))
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "manifest.json").write_text(json.dumps(manifest))
            records = root / "records.jsonl"
            line = json.dumps(row) + "\n"
            records.write_text(line)
            self.assertEqual(mapping["read_stage"](root, files, german)[1][path, key], row)
            for bad_records in ("", line * 2, json.dumps(dict(row, value={"name": "Wrong"}))):
                with self.subTest(bad_records=bad_records):
                    records.write_text(bad_records)
                    with self.assertRaises(ValueError):
                        mapping["read_stage"](root, files, german)

    def test_nested_units_keep_escaped_locations_and_no_payload(self):
        key, pack, path = "Silver Bell", "pf1.rules", "translations/pf1.rules.json"
        value = {"pages": {"A / B~C": {"name": "Fixture page", "text": "Fixture text"}},
                 "actions": [{"conditionals": [{"name": "Fixture action"}]}]}
        record = dict(record="pf1.rules.bell", pack=pack, title=key, category="journal", type="",
                      pages={"page-id": "A / B~C"})
        german = {"pf1.spells": {}, "pf1.feats": {}, pack: {key: value}}
        staged = {(path, key): dict(value=value, translation_sha256=digest(value), issues=[])}
        rows = mapping["source_rows"]({record["record"]: record}, german, staged,
                                      [dict(pack=pack, source_path=path)])
        by_path = {row["path"]: row for row in rows}
        self.assertEqual(by_path[""]["exclusion"], "journal_container")
        self.assertEqual(by_path["/pages/A ~1 B~0C"]["records"], ["pf1.rules.bell.page-id"])
        self.assertEqual(by_path["/actions/0/conditionals/0/name"]["unit_sha256"], digest("Fixture action"))
        self.assertNotIn("Fixture text", json.dumps(rows))


class ReconciliationTests(unittest.TestCase):
    def reconcile(self, entries, sources, citations=None, features=None, printings=None):
        classify(entries, sources, {}, {}, {}, {})
        evidence = {
            row["english_id"]: {
                "title": "Bellkeeper", "variants": [],
                "citations": [{"publication": "fixture-book", "page": "77"}],
                "feature_paths": ["body/1"],
            } for row in entries
        }
        foundry = {
            record: {"citations": citations or [
                {"publication": "fixture-book", "product": "fixture", "page": "76, 77"}
            ], **(features or {})}
            for row in sources for record in row["records"]
        }
        ledger = mapping["RECONCILE"]["reconciliation"](entries, sources, evidence, foundry, printings or {})
        return ledger["rows"]

    def test_citation_and_spelling_preserve_the_spell_qualifier(self):
        entries = [english("greater-bell", "Greater Silver Bell"),
                   english("lesser-bell", "Lesser Silver Bell"),
                   english("same-words", "Greater Bell Silver")]
        sources = [source("Silver Bell, Greater")]
        rows = self.reconcile(entries, sources)
        self.assertEqual(rows[0]["disposition"], "source_backed_identity")
        self.assertEqual(rows[0]["mapping"]["shared_citations"], [["fixture-book", "77", "fixture"]])
        self.assertEqual([row["disposition"] for row in rows[1:]], ["no_lead", "unresolved_leads"])
        self.assertTrue(all(row["status"] != "provisional" for row in entries))

    def test_title_evidence_does_not_require_a_description(self):
        target = english("bell", "Silver bell", kind="item")
        foundry = source(kind="item", pack="pf1.items")
        rows = self.reconcile([target], [foundry | {"missing": ["description"]}])
        self.assertEqual(rows[0]["disposition"], "source_backed_identity")
        rows = self.reconcile([target], [foundry | {"missing": ["name"]}])
        self.assertEqual(rows[0]["leads"][0]["disposition"], "source_unavailable")

    def test_unidentified_sources_keep_the_page_without_implying_a_book(self):
        unit = mapping["RECONCILE"]["foundry_evidence"](
            {"sources": [{"pages": 77}, {"id": "PZO1110", "pages": "78"}]})
        self.assertEqual(unit["citations"], [
            {"product": None, "publication": None, "page": "77"},
            {"product": "PZO1110", "publication": "core-rulebook", "page": "78"},
        ])
        self.assertEqual(mapping["RECONCILE"]["shared_citations"](
            [{"publication": "core-rulebook", "page": "77"}], unit["citations"]), [])

    def test_printing_conflicts_and_other_editions_are_held(self):
        for metadata, disposition in (
            ({"printing": 1}, "printing_differs"),
            ({"printing": "revised"}, "ambiguous_printing"),
            ({"edition": "PF2"}, "edition_differs"),
            ({"printing": 2}, "shared_printed_page"),
            ({}, "shared_printed_page"),
        ):
            with self.subTest(metadata=metadata):
                rows = self.reconcile([english("bell", "Silver bell")], [source()], [
                    {"publication": "fixture-book", "product": "fixture", "page": "77"} | metadata
                ], printings={"fixture-book": 2})
                self.assertEqual(rows[0]["leads"][0]["disposition"], disposition)

    def test_multiple_plausible_printings_are_held(self):
        citation = {"publication": "fixture-book", "product": "fixture", "page": "77"}
        rows = self.reconcile([english("bell", "Silver bell")], [source()], [
            citation | {"printing": 1}, citation | {"printing": 2},
        ])
        self.assertEqual(rows[0]["leads"][0]["disposition"], "ambiguous_printing")

    def test_equal_titles_and_pages_across_books_do_not_map(self):
        rows = self.reconcile([english("bell", "Silver bell")], [source()], [
            {"publication": "other-book", "product": "other", "page": "77"}
        ])
        self.assertEqual(rows[0]["leads"][0]["disposition"], "no_shared_single_page")

    def test_duplicate_and_cross_kind_sources_do_not_map(self):
        entry = english("bell", "Silver bell")
        sources = [source(records=("one", "two")), source(kind="feat", pack="pf1.feats")]
        rows = self.reconcile([entry], sources)
        self.assertEqual({lead["disposition"] for lead in rows[0]["leads"]},
                         {"base_identity_not_unique", "kind_or_edition_differs"})
        self.assertNotIn("mapping", rows[0])

    def test_reciprocal_competition_stays_held(self):
        rows = self.reconcile([english("bell-a", "Silver bell"), english("bell-b", "Silver bell")],
                              [source()])
        self.assertTrue(all(row["disposition"] == "conflict" for row in rows))

    def test_feat_variant_needs_its_own_evidence(self):
        entries = [english("bell", kind="feat"), english("bell/teitr", kind="feat")]
        rows = self.reconcile(entries, [source(records=("one",), kind="feat", pack="pf1.feats")])
        self.assertEqual([row["disposition"] for row in rows], ["source_backed_identity", "conflict"])
        self.assertEqual(rows[1]["leads"][0]["disposition"], "variant_requires_review")

    def test_standalone_class_option_uses_its_own_group_and_ability_type(self):
        match = mapping["RECONCILE"]["class_option_matches"]
        target = english("silver-bell", "Silver Bell", "class_option")
        unit = {"option": {"group": "magus-arcana", "ability_type": "Sp"}}
        record = {"classes": ["Magus"], "subtype": "classFeat", "ability_type": "sp"}
        self.assertTrue(match(target, unit, source(), record))
        self.assertFalse(match(target, unit, source(), record | {"classes": ["Bard"]}))
        self.assertFalse(match(target, unit, source(), record | {"ability_type": "su"}))

    def test_class_feature_uses_class_association_and_ability_type(self):
        source_row = source(kind="class_option", pack="pf1.class-abilities")
        features = {"classes": ["Bellkeeper"], "subtype": "classFeat", "ability_type": "su"}
        def entry(title):
            return english("bellkeeper", title, "class_option", "body/1", "silver-bell")
        good = self.reconcile([entry("Silver Bell (Su)")], [source_row], features=features)
        self.assertEqual(good[0]["disposition"], "source_backed_identity")
        bad = self.reconcile([entry("Silver Bell (Ex)")], [source_row], features=features)
        self.assertEqual(bad[0]["leads"][0]["disposition"], "class_or_feature_differs")


if __name__ == "__main__":
    unittest.main()
