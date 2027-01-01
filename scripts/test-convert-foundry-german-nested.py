#!/usr/bin/env python3
"""Original fixtures for local Foundry conversion."""

import hashlib
import json
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import tomllib
import zipfile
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
            typed = HTML["parse"](raw.replace("<table>", '<table border="1">'), self.resolve)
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
            "<p>[[/r 2W4+1]]{Schaden}</p>",
            "<p>@UUID[Compendium.fixture.tools.Item.lantern]{[[/r @level + 1]]}</p>",
            "<p>@UUID[Compendium.fixture.tools.Item.lantern]{@Macro[Run]}</p>",
            "<p>@Compendium[fixture.tools.lantern]{   }</p>",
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

    def test_foundry_unchained_class_key_requires_the_same_class_and_level(self):
        value = {"name": "Laternenlicht", "description": "<p>Die Laterne leuchtet 1 Runde.</p>"}
        system = {"description": {"value": "<p>The lantern shines for 1 round.</p>"},
                  "learnedAt": {"class": {"summonerUnchained": 2}}}
        levels = [{"class": "Unchained Summoner", "level": 2}]
        context = {"headings": [], "entry": {
            "body": [{"t": "paragraph", "content": [text("The lantern shines for 1 round.")]}],
            "fields": {"kind": "spell", "levels": levels}}}
        mapping = {"key": "Lantern Light"}
        content, _ = CONVERT["differences"](mapping, value, system, context, self.resolve)
        self.assertIn("body", content)
        for classes in [{"summoner": 2}, {"summonerUnchained": 1},
                        {"summonerUnchained": 2, "unchained summoner": 2},
                        {"summonerUnchained": 2, "wizard": 2}]:
            with self.subTest(classes=classes):
                system["learnedAt"]["class"] = classes
                content, issues = CONVERT["differences"](mapping, value, system, context, self.resolve)
                self.assertEqual(content, {"title": "Laternenlicht"})
                self.assertEqual(issues[0]["field"], "system.learnedAt.class")

    def test_description_uses_a_verified_page_and_preserves_the_anchor(self):
        bulk = runpy.run_path(str(Path(__file__).with_name("german-convert-bulk-nested.py")))
        pilot = bulk["PILOT"]
        records = {"pf1.rules.journal": {"pack": "pf1.rules", "title": "Rules",
                                              "category": "journal", "pages": {"bell": "Bell", "other": "Other"}}}
        target = {"english_id": "ref/lantern", "anchor": "glow"}
        unit = ({"records": ["pf1.rules.journal.bell"]}, (), target, {})
        contexts = {"ref/lantern": {"headings": [("glow", 1)]}}
        resolve = bulk["link_resolver"]([unit], records, contexts)
        heading_link = "@UUID[Compendium.pf1.pf1e-rules.journal.JournalEntryPage.bell]{Glocke}"
        value = {"name": "Ton", "description": f"<p>1 Ton aus 1,50 m, siehe {heading_link}.</p>"}
        system = {"description": {"value": "<p>1 note from 5 ft., see Bell.</p>"},
                  "learnedAt": {"class": {"wizard": 1}}}
        context = {"headings": [], "entry": {
            "body": [{"t": "paragraph", "content": [text("1 note from 5 ft., see "), link("Bell", "glow"), text(".")]}],
            "fields": {"kind": "spell", "levels": [{"class": "Wizard", "level": 1}]}}}
        content, _ = pilot["differences"]({"key": "Note"}, value, system, context, resolve)
        self.assertEqual(list(pilot["links"](content["body"])), [("ref/lantern", "glow")])
        self.assertEqual(pilot["body_text"](content["body"]), "1 Ton aus 1,50 m, siehe Glocke.")
        description = value["description"]
        for changed, reason in [
            (description.replace(".bell]", ".other]"), "no verified mapping"),
            (description.replace(".bell]", ".absent]"), "unknown Foundry address"),
            (description.replace(".bell]", ".bell#other]"), "unverified link anchor"),
            (description.replace(heading_link, "Glocke"), "English links omitted"),
            (description.replace("1 Ton", "2 Töne"), "numeric discrepancy"),
        ]:
            with self.subTest(reason=reason):
                content, issues = pilot["differences"](
                    {"key": "Note"}, value | {"description": changed}, system, context, resolve)
                self.assertEqual(content, {"title": "Ton"})
                self.assertTrue(any(reason in issue["reason"] for issue in issues))

        conflicting = unit[:2] + (target | {"anchor": "other"}, {})
        ambiguous = bulk["link_resolver"]([unit, conflicting], records, contexts)
        content, issues = pilot["differences"]({"key": "Note"}, value, system, context, ambiguous)
        self.assertEqual(content, {"title": "Ton"})
        self.assertIn("ambiguous mappings", issues[0]["reason"])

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
        self.assertEqual(content, {"title": "Glockenspiel"})
        self.assertIn("description.prerequisites", {issue["field"] for issue in issues})


    def test_feat_allows_only_a_complete_equivalent_threshold(self):
        mapping = {"key": "Bell Ringing"}
        english = "Prerequisite: Dexterity 13. Benefit: The bell rings."
        system = {"description": {"value": f"<p>{english}</p>"}}
        fields = {"kind": "feat", "prerequisites": "Dexterity 13.", "benefit": "The bell rings."}
        context = {"headings": [], "entry": {
            "body": [{"t": "paragraph", "content": [text(english)]}], "fields": fields}}
        for requirement, accepted in [("Geschick 13.", True), ("Stärke 13.", False),
                                      ("Geschick 14.", False), ("Geschick 13 oder ausgebildet.", False),
                                      ("Geschick 13.</p><p>Nur bei Dunkelheit.", False)]:
            with self.subTest(requirement=requirement):
                value = {"name": "Glockenspiel",
                         "description": f"<p><b>Voraussetzung:</b> {requirement}</p>"
                                        "<p><b>Vorteil:</b> Die Glocke klingt.</p>"}
                content, _ = CONVERT["differences"](mapping, value, system, context, self.resolve)
                self.assertEqual("body" in content, accepted)
                self.assertNotIn("prerequisites", content.get("display", {}))

    def test_multiblock_feat_and_matching_prerequisites(self):
        mapping = {"key": "Bell Ringing"}
        english = "Prerequisite: Dexterity 13. Benefit: The bell rings. Listen."
        value = {"name": "Glockenspiel",
                 "description": "<p><b>Voraussetzung:</b> Geschick 13 und "
                                "@Compendium[fixture.tools.lantern]{Laterne}.</p>"
                                "<p><b>Vorteil:</b> Die Glocke klingt.</p><p>Höre zu.</p>"}
        system = {"description": {"value": f"<p>{english}</p>"}}
        fields = {"kind": "feat", "prerequisites": "Dexterity 13 and Lantern.",
                  "prerequisite_feats": ["ref/lantern"], "benefit": "The bell rings. Listen."}
        context = {"headings": [], "entry": {
            "body": [{"t": "paragraph", "content": [text(english)]}], "fields": fields}}
        content, issues = CONVERT["differences"](mapping, value, system, context, self.resolve)
        self.assertEqual(content, {"title": "Glockenspiel"})
        reasons = {issue["reason"] for issue in issues}
        self.assertIn("prerequisite equivalence needs review", reasons)
        self.assertIn("multi-block feat field withheld from display", reasons)
        fields["prerequisite_feats"] = ["ref/required"]
        _, issues = CONVERT["differences"](mapping, value, system, context, self.resolve)
        self.assertIn("prerequisite links differ from canonical feat IDs",
                      {issue["reason"] for issue in issues})

    def test_numeric_groups_remain_in_the_token(self):
        tokens = CONVERT["number_tokens"]
        self.assertNotEqual(tokens("1,000,000"), tokens("1,000"))
        self.assertEqual(tokens("1,000,000"), tokens("1.000.000"))

    def test_dice_modifiers_keep_their_sign(self):
        tokens = CONVERT["number_tokens"]
        self.assertEqual(tokens("2d4+1"), tokens("2W4 + 1"))
        self.assertEqual(tokens("2d4-1"), tokens("2 W 4 − 1"))
        self.assertNotEqual(tokens("2d4+1"), tokens("2W4-1"))
        self.assertNotEqual(tokens("2d4+1"), tokens("2W4, +1"))
        self.assertEqual(tokens("−2"), tokens("-2"))
        self.assertEqual(tokens("d%+2"), tokens("1W100 + 2"))
        self.assertEqual(tokens("roll two d20s"), tokens("würfle zwei W20"))
        self.assertNotEqual(tokens("roll two d20s"), tokens("würfle zwei W12"))
        self.assertNotEqual(tokens("2d6 rounds"), tokens("2W6rounds"))
        self.assertEqual(tokens("d6 feet"), tokens("1W6 ft."))
        self.assertNotEqual(tokens("d6 feet"), tokens("1W6 m"))
        self.assertNotEqual(tokens("2d6+3 feet"), tokens("2W6 + 3 m"))
        for left, right in [("(2d6+3) feet", "(2W6+3) m"),
                            ("[ (2d6+3) ] ft.", "[ (2 W 6 + 3) ] m")]:
            with self.subTest(left=left, right=right):
                self.assertNotEqual(tokens(left), tokens(right))
                self.assertEqual(tokens(left), tokens(right.removesuffix("m") + "foot"))
        self.assertNotEqual(tokens("-2d4"), tokens("+2W4"))
        self.assertEqual(HTML["parse"]("<p>[[/r W100]]</p>", self.resolve)[0]["content"],
                         [{"type": "text", "text": "W100"}])

    def test_pf1_metric_equivalents_preserve_dimension_and_quantity(self):
        tokens = CONVERT["number_tokens"]
        for english, german in [("5-foot step", "Schritt von 1,50 m"),
                                ("30 ft. away", "9 Meter entfernt"),
                                ("1/2 foot", "0,15 m"), ("2 inches", "5 cm"),
                                ("5-mile radius", "Radius von 7,5 km")]:
            with self.subTest(english=english):
                self.assertEqual(tokens(english), tokens(german))
        for english, german in [("5 feet", "5 m"), ("5 feet", "1,50 rounds"),
                                ("10–20 ft.", "10–6 m"), ("1,500 ft.", "1.500 m"),
                                ("30 ft.", "9 m²"), ("2d4+1; 5 feet", "2W4-1; 1,50 m"),
                                ("10 miles", "1,5 km"), ("6 inches", "18 cm")]:
            with self.subTest(english=english):
                self.assertNotEqual(tokens(english), tokens(german))

    def test_optional_paragraph_endings_keep_prose_and_links(self):
        raw = ("<p>Ein Funke<p>Siehe @Compendium[fixture.tools.lantern]{Laterne}"
               "<ul><li><p>1 Klang</li></ul></p><p>2 Töne")
        body = HTML["parse"](raw, self.resolve)
        self.assertEqual([block["type"] for block in body],
                         ["paragraph", "paragraph", "list", "paragraph"])
        self.assertEqual(CONVERT["body_text"](body), "Ein Funke Siehe Laterne 1 Klang 2 Töne")
        self.assertEqual(list(CONVERT["links"](body)), [("ref/lantern", None)])
        self.assertEqual(CONVERT["comparison_text"]("<p>1<br>2</p>"), "1 2 ")
        with self.assertRaises(Unsupported):
            HTML["parse"]("<p><strong>Ein Funke<p>2 Töne", self.resolve)

    def test_original_archives_convert_repeatably(self):
        fixtures = runpy.run_path(str(Path(__file__).with_name("test-foundry-german-nested.py")))
        archive, entry, record = (fixtures[key] for key in ("archive", "entry", "record"))
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory)
            source_name = "entries/spark.md"
            source = entry("ref/spark", "Lantern Spark", "spell")
            source_digest = hashlib.sha256(source.encode()).hexdigest()
            tree = hashlib.sha256(f"{source_digest}  {source_name}\n".encode()).hexdigest()
            archive(path / "corpus.tgz", "corpus", {source_name: source})
            archive(path / "base.tgz", "system", {
                "packs/spells/spark.spark.yaml": record("spark", "Lantern Spark", "spell")
                    + "system:\n  description:\n    value: '<p>The lantern shines for 1 round.</p>'\n"
                    + "  learnedAt:\n    class:\n      wizard: 1\n",
                "packs/feats/bell.bell.yaml": record("bell", "Tin Bell", "feat"),
            })
            with zipfile.ZipFile(path / "module.zip", "w") as bundle:
                bundle.writestr("module.json", '{"version":"11.5.2"}')
                bundle.writestr("translations/pf1.feats.json", '{"entries":{}}')
                bundle.writestr("translations/pf1.spells.json", json.dumps({"entries": {
                    "Lantern Spark": {"name": "Laternenfunke",
                                      "description": "<p>Die Laterne leuchtet 1 Runde.</p>"}
                }}))
            (path / "pin.toml").write_text(f'tag = "fixture"\ntree_sha256 = "{tree}"\n')
            (path / "targets.txt").write_text("ref/spark\n")
            compiled_digest = hashlib.sha256(b"original compiled-entry fixture").hexdigest()
            context = {"entry": {"id": "ref/spark", "title": "Lantern Spark", "kind": "spell",
                                 "source_ids": [fixtures["BOOK"]],
                                 "fields": {"kind": "spell", "levels": [{"class": "Wizard", "level": 1}]},
                                 "body": [{"t": "paragraph", "content": [text("The lantern shines for 1 round.")]}]},
                       "english_sha256": compiled_digest, "headings": []}
            (path / "context.jsonl").write_text(json.dumps({"corpus_tag": "fixture", "base": {}})
                                               + "\n" + json.dumps(context) + "\n")
            command = [sys.executable, str(Path(__file__).with_name("convert-foundry-german-nested.py"))]
            for key, name in {"corpus": "corpus.tgz", "base": "base.tgz", "german": "module.zip",
                              "context": "context.jsonl", "targets": "targets.txt", "pin": "pin.toml"}.items():
                command.extend([f"--{key}", str(path / name)])
            outputs = []
            for name in ("a", "b"):
                output = path / name
                subprocess.run([*command, "--output", str(output)], check=True)
                outputs.append({p.relative_to(output): p.read_bytes()
                                for p in output.rglob("*") if p.is_file()})
            self.assertEqual(*outputs)
            files = outputs[0]
            self.assertEqual(len(files), 3)
            report = json.loads(files[Path("conversion-report.json")])
            self.assertEqual(report["records"]["ref/spark"]["corpus_source_sha256"], source_digest)
            translation = next(raw for name, raw in files.items() if name.suffix == ".translation")
            _, metadata, content = translation.decode().split("+++\n")
            self.assertEqual(tomllib.loads(metadata)["english_sha256"], compiled_digest)
            self.assertEqual(tomllib.loads(metadata)["review"], "draft")
            self.assertIn("body", json.loads(content))


if __name__ == "__main__":
    unittest.main()
