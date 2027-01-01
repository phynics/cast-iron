#!/usr/bin/env python3
"""Test provisional German conversion using original local examples."""

from pathlib import Path
import runpy
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

BULK = runpy.run_path(str(Path(__file__).with_name("german-convert-bulk-nested.py")))


def paragraph(text):
    return {"t": "paragraph", "content": [{"t": "text", "v": text}]}


def context():
    return {"headings": [["sec-bell", 0], ["sec-inner", None]],
            "entry": {"id": "ref/rule/bell", "kind": "rule", "title": "Journal", "source_ids": [], "body": [{"t": "heading", "level": 2, "content": [{"t": "text", "v": "Bell"}]}, paragraph("Ring 2 times.")]},
            "english_sha256": "fixture-digest"}


class ConverterTests(unittest.TestCase):
    def test_nested_page_preserves_english_key_and_checks_numbers(self):
        page = {"name": "Glocke", "text": "<p>2 Mal läuten.</p>"}
        result, issues = BULK["generic_overlay"](page, context(), "sec-bell", True, None)
        self.assertEqual(result["title"], "Glocke")
        self.assertTrue(result["body"])
        self.assertEqual(issues, [])
        for text, anchor in [("<p>3 Mal läuten.</p>", "sec-bell"),
                             ("<script>unsicher()</script>", "sec-bell"),
                             ("<p>2 Mal läuten.</p>", "sec-inner")]:
            with self.subTest(text=text, anchor=anchor):
                result, issues = BULK["generic_overlay"](
                    page | {"text": text}, context(), anchor, True, None)
                self.assertEqual(result, {"title": "Glocke"})
                self.assertEqual(issues[0]["field"], "text")

    def test_verified_addition_writes_only_the_title_at_the_english_anchor(self):
        edition_context = context()
        english_id = edition_context["entry"]["id"]
        path = "translations/pf1.class-abilities.json"
        value = {"name": "Silberglocke", "description": "<p>Other numbers: 33.</p>"}
        lead = {"source_path": path, "key": "Bell", "path": "", "records": ["fixture.record"],
                "unit_sha256": "unit", "translation_sha256": "translation",
                "shared_citations": [["fixture", "77", "product"]],
                "printing_evidence": {"status": "english_printing_unconfirmed"}}
        row = {"english_id": english_id, "anchor": "sec-bell", "kind": "class_option", "mapping": lead}
        staging = {(path, "Bell"): {"value": value}}
        overlays, details, origins = {}, [], {english_id: {}}
        add = BULK["add_verified_titles"]
        add([row], overlays, details, origins, {english_id: edition_context}, staging)
        self.assertEqual(overlays, {english_id: {"sections": {"sec-bell": {"title": "Silberglocke"}}}})
        self.assertEqual(details[0]["source_fields"], [
            {"path": "/description", "status": "english_fallback"},
            {"path": "/name", "status": "overlay_source"},
        ])
        with self.assertRaisesRegex(ValueError, "duplicate section"):
            add([row], overlays, details, origins, {english_id: edition_context}, staging)
        edition_context["entry"]["body"][0]["content"].append({"t": "link", "target": english_id})
        overlays.clear()
        add([row], overlays, details, origins, {english_id: edition_context}, staging)
        self.assertEqual(overlays, {})
        self.assertEqual(details[-1]["issues"][0]["field"], "name")

    def test_foundry_variant_spelling_cannot_emit_an_unchanged_english_title(self):
        english_id = "ref/spell/bell"
        english = {"entry": {"title": "Greater Silver Bell"}, "headings": []}
        path = "translations/pf1.spells.json"
        lead = {"source_path": path, "key": "Silver Bell, Greater", "path": "",
                "records": ["fixture.record"], "translation_sha256": "translation",
                "unit_sha256": "unit", "shared_citations": [["fixture", "77", "product"]],
                "printing_evidence": {"status": "english_printing_unconfirmed"}}
        row = {"english_id": english_id, "anchor": None, "kind": "spell", "mapping": lead}
        staging = {(path, lead["key"]): {"value": {"name": "Greater Silver Bell"}}}
        overlays, details = {}, []
        BULK["add_verified_titles"]([row], overlays, details, {}, {english_id: english}, staging)
        self.assertEqual(overlays, {})
        self.assertEqual(details[0]["issues"][0]["reason"], "title unchanged from canonical English")

    def test_enriched_ledger_requires_regenerated_citation_evidence(self):
        proof = {"disposition": "source_backed_identity", "english_id": "ref/fixture"}
        mapping = {"inputs": {"corpus": {}}, "english": [], "sources": [],
                   "reconciliation": {"rows": [proof]}}
        args = SimpleNamespace(corpus=None, base=None)
        with patch.dict(BULK["INVENTORY"], {"read_corpus": lambda *_: ({}, [])}), patch.dict(
            BULK["MAPPING"], {"english_units": lambda *_: [], "source_rows": lambda *_: [],
                              "classify": lambda *_: None, "reconcile": lambda *_: {"rows": [proof]}}
        ):
            verify = BULK["verified_additions"]
            self.assertEqual(verify(args, mapping, {"files": []}, {}, {}, {}), [proof])
            mapping["reconciliation"]["rows"] = [proof | {"english_id": "ref/other"}]
            with self.assertRaisesRegex(ValueError, "differs from source evidence"):
                verify(args, mapping, {"files": []}, {}, {}, {})

    def test_link_resolves_only_unique_verified_foundry_page(self):
        records = {"pf1.rules.journal": {
            "pack": "pf1.rules", "title": "Journal", "category": "journal",
            "pages": {"page": "Bell"}}}
        target = {"english_id": "ref/rule/bell", "anchor": "sec-bell"}
        row = {"records": ["pf1.rules.journal.page"]}
        resolve = BULK["link_resolver"](
            [(row, (), target, {})], records, {"ref/rule/bell": context()})
        address = "Compendium.pf1.rules.JournalEntry.journal.JournalEntryPage.page"
        self.assertEqual(resolve("UUID", address, "Glocke", "fixture"), {
            "type": "link", "target": "ref/rule/bell", "anchor": "sec-bell", "label": "Glocke"})
        for bad in (address + "#wrong", address + "-absent", "Actor.local",
                    address.replace("Compendium.pf1.", "Compendium.fixture.")):
            with self.assertRaises(BULK["Unsupported"]):
                resolve("UUID", bad, None, "fixture")

    def page_mapping(self):
        path = "translations/pf1.rules.json"
        value = {"name": "Glocke", "text": "Läuten."}
        root = {"pages": {"Bell": value, "Other": value}}
        digest = BULK["value_sha"](root)
        staged = {(path, "Journal"): {"pack": "pf1.rules", "value": root,
                                       "translation_sha256": digest}}
        records = {"pf1.rules.journal": {"pack": "pf1.rules", "title": "Journal", "category": "journal", "type": "",
                                              "record": "pf1.rules.journal",
                                              "pages": {"page": "Bell", "other": "Other"}}}
        target = {"english_id": "ref/rule/bell", "english_sha256": "fixture-digest",
                  "path": "body/0", "anchor": "sec-bell", "method": "exact"}
        row = {"source_path": path, "key": "Journal", "path": "/pages/Bell",
               "kind": "rule", "title": "Bell", "status": "provisional",
               "edition": "PF1", "pack": "pf1.rules", "records": ["pf1.rules.journal.page"],
               "translation_sha256": digest, "unit_sha256": BULK["value_sha"](value),
               "candidates": [target]}
        reverse = BULK["MAPPING"]["source_locator"](row) | {
            "records": row["records"], "method": "exact"}
        english = target | {"title": "Bell", "kind": "rule", "edition": "PF1",
                            "status": "provisional", "candidates": [reverse]}
        mapping = {"edition": "PF1", "english": [english], "sources": [
            row, row | {"path": "", "status": "excluded"}]}
        return mapping, staged, {"ref/rule/bell": context()}, records

    def test_candidate_checks_hash_and_reciprocal_mapping(self):
        args = self.page_mapping()
        self.assertEqual(len(BULK["candidates"](*args)), 1)
        args[0]["sources"][0]["unit_sha256"] = "different"
        with self.assertRaisesRegex(ValueError, "provenance"):
            BULK["candidates"](*args)
        args = self.page_mapping()
        args[0]["english"][0]["candidates"] = []
        with self.assertRaisesRegex(ValueError, "provenance"):
            BULK["candidates"](*args)

    def test_rejects_same_journal_page_swap_and_same_entry_anchor_swap(self):
        args = self.page_mapping()
        row = args[0]["sources"][0]
        row["records"][0] = "pf1.rules.journal.other"
        with self.assertRaisesRegex(ValueError, "typed source|provenance"):
            BULK["candidates"](*args)

        args = self.page_mapping()
        english = args[2]["ref/rule/bell"]
        english["headings"].append(["sec-other", 2])
        english["entry"]["body"].append(
            {"t": "heading", "level": 2, "content": [{"t": "text", "v": "Other"}]})
        args[0]["sources"][0]["candidates"][0]["anchor"] = "sec-other"
        args[0]["english"][0]["anchor"] = "sec-other"
        args[0]["english"][0]["path"] = "body/2"
        args[0]["sources"][0]["candidates"][0]["path"] = "body/2"
        with self.assertRaisesRegex(ValueError, "provenance"):
            BULK["candidates"](*args)

    def test_rejects_spell_reclassified_on_both_sides(self):
        path = "translations/pf1.spells.json"
        value = {"name": "Glocke", "description": "Läuten."}
        digest = BULK["value_sha"](value)
        identity = "ref/spell/bell"
        foundry = "pf1.spells.bell"
        source = {"source_path": path, "key": "Bell", "path": "", "pack": "pf1.spells",
                  "kind": "spell", "title": "Bell", "edition": "PF1", "status": "provisional",
                  "records": [foundry], "translation_sha256": digest, "unit_sha256": digest}
        target = {"english_id": identity, "path": "entry", "anchor": None,
                  "english_sha256": "fixture-digest", "method": "exact"}
        reverse = BULK["MAPPING"]["source_locator"](source) | {"method": "exact", "records": [foundry]}
        english = target | {"title": "Bell", "kind": "spell", "edition": "PF1",
                            "status": "provisional", "candidates": [reverse]}
        source["candidates"] = [target]
        mapping = {"edition": "PF1", "english": [english], "sources": [source]}
        staging = {(path, "Bell"): {"pack": "pf1.spells", "value": value, "translation_sha256": digest}}
        contexts = {identity: {"headings": [], "english_sha256": "fixture-digest",
                               "entry": {"kind": "spell", "title": "Bell"}}}
        records = {foundry: {"record": foundry, "pack": "pf1.spells", "title": "Bell",
                             "category": "items", "type": "spell"}}
        self.assertEqual(len(BULK["candidates"](mapping, staging, contexts, records)), 1)
        source["kind"] = english["kind"] = "item"
        with self.assertRaisesRegex(ValueError, "comparison kind"):
            BULK["candidates"](mapping, staging, contexts, records)

    def test_linked_heading_keeps_english_title(self):
        english = context()
        english["entry"]["body"][0]["content"] = [
            {"t": "link", "target": "ref/rule/other", "c": [{"t": "text", "v": "Bell"}]}]
        value = {"name": "Glocke", "text": "<p>2 Mal läuten.</p>"}
        result, issues = BULK["generic_overlay"](value, english, "sec-bell", True, None)
        self.assertEqual(set(result), {"body"})
        self.assertEqual(issues, [{"field": "name", "reason": "English heading contains links"}])

    def test_edited_draft_values_fail_exact_comparison(self):
        original = '{"display":{"saving_throw":"none"},"body":[{"type":"paragraph","content":' \
                   '[{"type":"link","target":"ref/a","label":"2"}]}]}'
        with tempfile.TemporaryDirectory() as tmp:
            trusted, supplied = (Path(tmp) / name for name in ("trusted", "supplied"))
            for folder in (trusted, supplied):
                (folder / "records").mkdir(parents=True)
                (folder / "pack.toml").write_text("fixture", encoding="utf-8")
                (folder / "conversion-report.json").write_text("fixture", encoding="utf-8")
                (folder / "records" / "example.translation").write_text(original, encoding="utf-8")
            BULK["compare_draft_sets"](trusted, supplied)
            for before, after in [("none", "half"), ('"2"', '"3"'), ("ref/a", "ref/b")]:
                with self.subTest(before=before):
                    (supplied / "records" / "example.translation").write_text(
                        original.replace(before, after), encoding="utf-8")
                    with self.assertRaisesRegex(ValueError, "trusted regeneration"):
                        BULK["compare_draft_sets"](trusted, supplied)

    def test_spell_action_report_tracks_only_fields_used_for_display(self):
        source = {"name": "Glocke", "actions": [{"name": "Läuten", "save": "Keiner"}]}
        overlay = {"title": "Glocke", "display": {"saving_throw": "Keiner"}}
        result = {row["path"]: row["status"] for row in
                  BULK["field_statuses"](source, overlay, False, "spell")}
        self.assertEqual(result, {"/name": "overlay_source", "/actions/0/name": "english_fallback",
                                  "/actions/0/save": "overlay_source"})

    def test_source_locator_uses_exact_pointer(self):
        identity = ("translations/pf1.rules.json", "A~/B", "/pages/child")
        self.assertEqual(BULK["source_locator"](identity),
                         "translations/pf1.rules.json#/entries/A~0~1B/pages/child")
        self.assertEqual(BULK["unit_value"]({"a/b": {"~name": 4}}, "/a~1b/~0name"), 4)


if __name__ == "__main__":
    unittest.main()
