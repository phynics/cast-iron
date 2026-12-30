#!/usr/bin/env python3
"""Original fixtures for local Foundry conversion."""

import json
from pathlib import Path
import runpy
import unittest

CONVERT = runpy.run_path(str(Path(__file__).with_name("convert-foundry-german-nested.py")))
HTML = CONVERT["HTML"]
Unsupported = HTML["Unsupported"]
FIXTURES = Path(__file__).with_name("fixtures") / "foundry-conversion"


def text(value):
    return {"t": "text", "v": value}


def cell(*content):
    return {"content": list(content)}


def link(label, anchor=None):
    return {"t": "link", "target": "ref/lantern", "anchor": anchor, "c": [text(label)]}


class Conversion(unittest.TestCase):
    def setUp(self):
        self.context = {"headings": [("sounds", 1)], "entry": {"body": [
            {"t": "stat_block", "rows": []},
            {"t": "heading", "level": 2},
            {"t": "stat_block", "rows": []},
            {"t": "table",
             "head": [{"cells": [cell(text("Sound")), cell(text("Indicator"))]}],
             "body": [{"cells": [cell(text("High note")), cell(link("Paper Lantern", "glow"))]},
                      {"cells": [cell(text("2 m")), cell(text("2d4+1 "), link("Lantern"))]}]},
        ]}}
        records = {"fixture.tools.lantern": {"pack": "fixture.tools", "category": "items",
                                           "title": "Paper Lantern"}}
        self.resolve = CONVERT["resolver"](records, {"fixture.tools.lantern": {"ref/lantern"}},
                                           {"ref/lantern": {"headings": [("glow", 0)]}})

    def test_original_table_repeatable_with_untranslated_target(self):
        raw = (FIXTURES / "bell.html").read_text(encoding="utf-8")
        expected = json.loads((FIXTURES / "bell-overlay.json").read_bytes())
        outputs = []
        for _ in range(2):
            typed = HTML["parse"](raw, self.resolve)
            overlay = CONVERT["body_overlays"](typed, self.context)
            self.assertEqual(overlay, expected)
            outputs.append(CONVERT["dump"](overlay))
        self.assertEqual(*outputs)

        for changed, error in [
            (raw.replace("2W4", "2W6"), "numeric discrepancy"),
            (raw.replace("@Compendium[fixture.tools.lantern]{Laterne}", "Laterne"), "links omitted"),
            (raw.replace("#glow", "#absent"), "unknown canonical section"),
            (raw.replace("Item.lantern", "Item.lantern.JournalEntryPage.other"), "unknown address"),
            (raw.replace('id="sounds"', ""), "unrepresentable"),
        ]:
            with self.subTest(error=error), self.assertRaisesRegex(Unsupported, error):
                CONVERT["body_overlays"](HTML["parse"](changed, self.resolve), self.context)

    def test_unsafe_or_lossy_html_and_foundry_actions_are_rejected(self):
        for raw in [
            "<p><script>window.invalid()</script></p>",
            "<p><a href='https://example.invalid'>X</a></p>",
            "<p onclick='run()'>X</p>",
            "<p><sup>2</sup></p>",
            "<p>[[/r @level + 1]]</p>",
            "<p>@Macro[Other]</p>",
            "<p>@UUID[Actor.abc]{X}</p>",
            "<p>@UUID[Compendium.fixture.tools.Item.lantern]{<b>X</b>}</p>",
            "<table><tr><th>A</th></tr><tr><td colspan='2'>B</td></tr></table>",
        ]:
            with self.subTest(raw=raw), self.assertRaises(Unsupported):
                HTML["parse"](raw, self.resolve)

    def test_title_collision_and_changed_source_hash(self):
        with self.assertRaisesRegex(Unsupported, "ambiguous_mapping"):
            CONVERT["select"]({"status": "ambiguous_mapping", "reviewed": [],
                               "candidates": {"Bell": "exact"}}, {})
        identity, record, pack = "ref/bell", "pf1.feats.key", "pf1.feats"
        value = {"name": "Glocke"}
        inventory = CONVERT["INVENTORY"]
        row = {"english_id": identity, "record": record, "pack": pack, "key": "Bell",
               "english_sha256": "old-source-hash", "translation_sha256": inventory["value_sha"](value),
               "evidence": "Original test fixture"}
        with self.assertRaisesRegex(ValueError, "stale reviewed mapping"):
            inventory["validate_overrides"]({"mappings": [row]},
                {identity: {"kind": "feat", "english_sha256": "new-source-hash"}},
                {pack: {"Bell": value}}, {record: {"title": "Bell", "pack": pack, "type": "feat"}})

    def test_class_drift_withholds_body_even_when_numeric_prose_matches(self):
        mapping = {"key": "Lantern Spark"}
        value = {"name": "Laternenfunke", "description": "<p>Die Laterne leuchtet 1 Runde.</p>",
                 "actions": [{"save": "Reflex, halbiert"}]}
        system = {"description": {"value": "<p>The lantern shines for 1 round.</p>"},
                  "learnedAt": {"class": {"wizard": 2}}}
        context = {"headings": [], "entry": {
            "body": [{"t": "paragraph", "content": [text("The lantern shines for 1 round.")]}],
            "fields": {"kind": "spell", "levels": [{"class": "Wizard", "level": 1}],
                       "saving_throw": "Reflex half"}}}
        content, issues = CONVERT["differences"](mapping, value, system, context, self.resolve)
        self.assertEqual(content, {"title": "Laternenfunke", "display": {"saving_throw": "Reflex, halbiert"}})
        self.assertEqual(issues[0]["field"], "system.learnedAt.class")
        system["learnedAt"]["class"]["wizard"] = 1
        content, _ = CONVERT["differences"](mapping, value, system, context, self.resolve)
        self.assertIn("body", content)

    def test_prerequisite_discrepancy_preserves_canonical_requirement(self):
        mapping = {"key": "Bell Ringing"}
        value = {"name": "Glockenspiel",
                 "description": "<p><b>Voraussetzung:</b> Geschick 14.</p><p><b>Vorteil:</b> Die Glocke klingt.</p>"}
        english = "Prerequisite: Dexterity 13. Benefit: The bell rings."
        system = {"description": {"value": f"<p>{english}</p>"}}
        context = {"headings": [], "entry": {
            "body": [{"t": "paragraph", "content": [text(english)]}],
            "fields": {"kind": "feat", "prerequisites": "Dexterity 13.", "benefit": "The bell rings."}}}
        content, issues = CONVERT["differences"](mapping, value, system, context, self.resolve)
        self.assertEqual(content, {"title": "Glockenspiel", "display": {"benefit": "Die Glocke klingt."}})
        self.assertIn("description.prerequisites", {issue["field"] for issue in issues})


if __name__ == "__main__":
    unittest.main()
