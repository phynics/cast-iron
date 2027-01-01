#!/usr/bin/env python3
"""Test provisional German conversion using original local examples."""

from pathlib import Path
import runpy
import unittest

BULK = runpy.run_path(str(Path(__file__).with_name("german-convert-bulk-nested.py")))


def paragraph(text):
    return {"t": "paragraph", "content": [{"t": "text", "v": text}]}


def context():
    return {"headings": [["sec-bell", 0], ["sec-inner", None]],
            "entry": {"body": [{"t": "heading", "level": 2}, paragraph("Ring 2 times.")]},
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

    def test_link_resolves_only_unique_verified_foundry_page(self):
        records = {"fixture.rules.journal": {
            "pack": "fixture.rules", "title": "Journal", "category": "journal",
            "pages": {"page": "Bell"}}}
        target = {"english_id": "ref/rule/bell", "anchor": "sec-bell"}
        row = {"records": ["fixture.rules.journal.page"]}
        resolve = BULK["link_resolver"](
            [(row, (), target, {})], records, {"ref/rule/bell": context()})
        address = "Compendium.fixture.rules.JournalEntry.journal.JournalEntryPage.page"
        self.assertEqual(resolve("UUID", address, "Glocke", "fixture"), {
            "type": "link", "target": "ref/rule/bell", "anchor": "sec-bell", "label": "Glocke"})
        for bad in (address + "#wrong", address + "-absent", "Actor.local"):
            with self.assertRaises(BULK["Unsupported"]):
                resolve("UUID", bad, None, "fixture")

    def test_candidate_checks_hash_and_accounts_for_missing_candidates(self):
        path = "translations/fixture.items.json"
        value = {"name": "Glocke"}
        digest = BULK["value_sha"](value)
        staged = {(path, "Bell"): {"pack": "fixture.items", "value": value,
                                    "translation_sha256": digest}}
        record = {"fixture.items.bell": {"pack": "fixture.items", "title": "Bell"}}
        row = {"source_path": path, "key": "Bell", "path": "", "status": "provisional",
               "edition": "PF1", "pack": "fixture.items", "records": ["fixture.items.bell"],
               "translation_sha256": digest, "unit_sha256": digest,
               "candidates": [{"english_id": "ref/rule/bell", "english_sha256": "fixture-digest",
                               "path": "entry", "anchor": None}]}
        mapping = {"edition": "PF1", "sources": [row, row | {"key": "Missing", "status": "unmatched"}]}
        contexts = {"ref/rule/bell": context()}
        self.assertEqual(len(BULK["candidates"](mapping, staged, contexts, record)), 1)
        row["unit_sha256"] = "different"
        with self.assertRaisesRegex(ValueError, "provenance"):
            BULK["candidates"](mapping, staged, contexts, record)

    def test_source_locator_uses_exact_pointer(self):
        identity = ("translations/fixture.rules.json", "A~/B", "/pages/child")
        self.assertEqual(BULK["source_locator"](identity),
                         "translations/fixture.rules.json#/entries/A~0~1B/pages/child")
        self.assertEqual(BULK["unit_value"]({"a/b": {"~name": 4}}, "/a~1b/~0name"), 4)


if __name__ == "__main__":
    unittest.main()
