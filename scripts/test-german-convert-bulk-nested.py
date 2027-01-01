#!/usr/bin/env python3
"""Test provisional German conversion using original local examples."""

from pathlib import Path
import runpy
import tempfile
import unittest

BULK = runpy.run_path(str(Path(__file__).with_name("german-convert-bulk-nested.py")))


def paragraph(text):
    return {"t": "paragraph", "content": [{"t": "text", "v": text}]}


def context():
    return {"headings": [["sec-bell", 0], ["sec-inner", None]],
            "entry": {"body": [{"t": "heading", "level": 2, "content": [{"t": "text", "v": "Bell"}]}, paragraph("Ring 2 times.")]},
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

    def page_mapping(self):
        path = "translations/fixture.rules.json"
        value = {"name": "Glocke", "text": "Läuten."}
        root = {"pages": {"Bell": value, "Other": value}}
        digest = BULK["value_sha"](root)
        staged = {(path, "Journal"): {"pack": "fixture.rules", "value": root,
                                       "translation_sha256": digest}}
        records = {"fixture.rules.journal": {"pack": "fixture.rules", "title": "Journal",
                                              "pages": {"page": "Bell", "other": "Other"}}}
        target = {"english_id": "ref/rule/bell", "english_sha256": "fixture-digest",
                  "path": "body/0", "anchor": "sec-bell", "method": "exact"}
        row = {"source_path": path, "key": "Journal", "path": "/pages/Bell",
               "kind": "rule", "title": "Bell", "status": "provisional",
               "edition": "PF1", "pack": "fixture.rules", "records": ["fixture.rules.journal.page"],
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
        row["records"][0] = "fixture.rules.journal.other"
        with self.assertRaisesRegex(ValueError, "provenance"):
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
        identity = ("translations/fixture.rules.json", "A~/B", "/pages/child")
        self.assertEqual(BULK["source_locator"](identity),
                         "translations/fixture.rules.json#/entries/A~0~1B/pages/child")
        self.assertEqual(BULK["unit_value"]({"a/b": {"~name": 4}}, "/a~1b/~0name"), 4)


if __name__ == "__main__":
    unittest.main()
