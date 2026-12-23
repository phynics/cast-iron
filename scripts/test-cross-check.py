#!/usr/bin/env python3
"""Exercise the cross-check script with invented entries and sheet rows."""
import csv
import importlib.util
import io
import json
from pathlib import Path
import tempfile
import unittest

spec = importlib.util.spec_from_file_location("cross_check", Path(__file__).with_name("cross-check.py"))
cc = importlib.util.module_from_spec(spec)
spec.loader.exec_module(cc)


def entry(id_, title, **extra):
    return {"id": id_, "name": cc.Name(title, extra.pop("mythic", False)), "source_ids": [], **extra}


def row(title, **extra):
    return {"name": cc.Name(title, extra.pop("mythic", False)), **extra}


class MatchTests(unittest.TestCase):
    def passes(self, titles, names):
        entries = [entry(f"ref/x/{n}", t) for n, t in enumerate(titles)]
        matched, ambiguous = cc.match([row(n) for n in names], entries)
        return {names[r]: (titles[e], how) for r, (e, how) in matched.items()}, ambiguous

    def test_each_pass(self):
        matched, _ = self.passes(
            ["Blue Lamp", "Blue Gate, Greater", "Tin Key (Copper)", "Deep Well"],
            ["blue lamp", "Greater Blue Gate", "Tin Key", "Deepwell"])
        self.assertEqual({k: how for k, (_, how) in matched.items()},
                         {"blue lamp": "title", "Greater Blue Gate": "word set",
                          "Tin Key": "without brackets", "Deepwell": "without spaces"})

    def test_different_brackets_do_not_match(self):
        matched, _ = self.passes(["Tin Key (Copper)"], ["Tin Key (Silver)"])
        self.assertEqual(matched, {})

    def test_two_candidates_are_ambiguous(self):
        matched, ambiguous = self.passes(["Blue Lamp", "Blue Lamp"], ["Blue Lamp"])
        self.assertEqual((matched, ambiguous), ({}, {0: ["ref/x/0", "ref/x/1"]}))

    def test_two_rows_for_one_entry_are_ambiguous(self):
        _, ambiguous = self.passes(["Blue Lamp"], ["Blue Lamp", "Blue  Lamp"])
        self.assertEqual(sorted(ambiguous), [0, 1])

    def test_source_book_and_revision_narrow_the_candidates(self):
        entries = [entry("ref/x/a", "Lamp", source_ids=["one"]),
                   entry("ref/x/b", "Lamp", source_ids=["two"]),
                   entry("ref/x/c", "Lamp", source_ids=["two"], revision=True)]
        matched, _ = cc.match([row("Lamp", source="two")], entries)
        self.assertEqual(matched[0][0], 1)

    def test_mythic_form_is_another_entry(self):
        entries = [entry("ref/x/a", "Lamp"), entry("ref/x/b", "Lamp, Mythic")]
        matched, _ = cc.match([row("Lamp", mythic=True), row("Lamp")], entries)
        self.assertEqual({r: e for r, (e, _) in matched.items()}, {0: 1, 1: 0})


class NormaliserTests(unittest.TestCase):
    def same(self, normalise, *pairs):
        for a, b in pairs:
            self.assertEqual(normalise(a), normalise(b), (a, b))

    def differ(self, normalise, *pairs):
        for a, b in pairs:
            self.assertNotEqual(normalise(a), normalise(b), (a, b))

    def test_times_and_ranges(self):
        self.same(cc.casting_time, ("10 min.", "10 minutes"), ("1 round (see text)", "1 round"),
                  ("1 full-round action", "full-round action"), ("1 standard action", "1 standard"))
        self.same(cc.spell_range, ("30 feet", "30 ft."), ("25 ft.+5 ft./2 levels", "25 ft. + 5ft./2 levels"))
        self.differ(cc.spell_range, ("25 ft. + 5 ft./level", "25 ft. + 5 ft./2 levels"))
        self.same(lambda v: cc.duration(v)[0], ("10 min./level (D)", "10 minutes per level"),
                  ("concentration+ 2 rounds", "concentration plus 2 rounds"))
        self.assertTrue(cc.duration("1 round [D]")[1])

    def test_outcomes(self):
        self.same(cc.outcome, ("yes (harmless) (object)", "yes (object, harmless)"),
                  ("Will negates; see text", "Will negates"))
        self.differ(cc.outcome, ("yes", "yes (harmless)"))
        self.same(cc.spell_resistance, ("none", "no"))
        self.same(cc.casting_time, ("1 full-round action", "1 full round"))
        self.same(cc.spell_range, ("short (25 ft. + 5 ft./2 levels)", "close (25 ft. + 5 ft./2 levels)"))
        self.same(cc.saving_throw, ("no", "none"), ("Fort negates", "Fortitude negates"))

    def test_components_compare_letters_and_costs(self):
        self.same(cc.components, ("V, S, M (a red thread)", "V,S,M (a thread)"),
                  ("V, M/DF", "V, DF/M"))
        self.differ(cc.components, ("V, S, M (dust worth 50 gp)", "V, S, M (dust worth 500 gp)"))

    def test_item_values(self):
        self.same(cc.money, ("9,000 gp", "9000"), ("—", "-"))
        self.same(cc.weight, ("1/2 lb.", "0.5 lbs."), ("—", "0"))
        self.same(cc.caster_level, ("5th", "5"))
        self.same(cc.slot, ("belt or shoulder", "belt or shoulders"), ("-", "none"))
        self.same(cc.aura, ("faint (no school)", "faint no school"),
                  ("moderate evocation and illusion", "moderate illusion, evocation"))
        self.differ(cc.aura, ("faint evocation", "strong evocation"))
        self.assertEqual(cc.aura_variant("Lamp (Minor)", "faint (minor) or strong (major) evocation"),
                         "faint evocation")

    def test_variant_lists(self):
        listed = cc.variants("1,000 gp (+1), 4,000 gp (+2)")
        self.assertEqual(cc.title_variant("Lamp (+2)", listed), "4,000 gp")
        listed = cc.variants("small (10 gp), large (20 gp)")
        self.assertEqual(cc.title_variant("Lamp (Large)", listed), "20 gp")
        self.assertIsNone(cc.variants("9,000 gp"))

    def test_prerequisites(self):
        vocabulary = cc.collections.Counter()
        cases = {
            ("Str 13, Lamp Lore.", "Lamp LoreAPG, Str 13"): cc.FORMAT,
            ("Lamp Lore.", "Lamp Lore (Pathfinder RPG Invented Book 18)."): cc.FORMAT,
            ("Lamp Lore.", "Lamp Lore (The Invented Guide 289)."): cc.FORMAT,
            ("Lamp Lore, Cha 18.", "Lamp Lore, Charisma 18."): cc.FORMAT,
            ("Have the Orphan (youth) background.", "Have the Orphan background."): cc.FORMAT,
            ("Str 13.", "Str 15."): cc.CONFLICT,
            ("Lamp Lore.", "Lamp Lore, Lamp Focus."): cc.CONFLICT,
        }
        for (mine, theirs), expected in cases.items():
            self.assertEqual(cc.prerequisite_class(mine, theirs, vocabulary), expected, (mine, theirs))

    def test_typo_needs_one_side_to_be_unknown(self):
        vocabulary = cc.collections.Counter({"round": 9, "lamp": 1, "rond": 1})
        self.assertEqual(cc.text_class("1 rond", "1 round", vocabulary), cc.TYPO)
        self.assertEqual(cc.text_class("1 round", "1 rond", vocabulary), cc.DEFECT)
        self.assertEqual(cc.text_class("2 round", "1 round", vocabulary), cc.CONFLICT)


ENTRY = """+++
id = "ref/spell/{slug}"
kind = "spell"
title = "{title}"
source_ids = ["book"]
[[sources]]
publication = "book"
page = "7"

[fields]
kind = "spell"
school = "evocation"
levels = [{{ class = "Wizard", level = 2 }}]
duration = "1 round/level"
range = "close (25 ft. + 5 ft./2 levels)"
+++
Body.
"""
SPELL_COLUMNS = ["name", "school", "range", "duration", "dismissible", "wiz", "source"]


def corpus(root):
    (root / "entries/spell").mkdir(parents=True)
    (root / "publications.toml").write_text('[[publication]]\nid = "book"\ntitle = "A Book"\n')
    for slug, title in [("lamp", "Lamp"), ("gate", "Gate")]:
        (root / f"entries/spell/{slug}.md").write_text(ENTRY.format(slug=slug, title=title))


def sheets(root, rows):
    root.mkdir()
    text = io.StringIO()
    writer = csv.DictWriter(text, SPELL_COLUMNS)
    writer.writeheader()
    writer.writerows(rows)
    (root / "spells.csv").write_text(text.getvalue())


class RunTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        corpus(self.root / "corpus")
        base = {"range": "close (25 ft. + 5 ft./2 levels)", "school": "evocation", "duration": "1 rd./level", "dismissible": "0",
                "wiz": "2", "source": "A Book"}
        sheets(self.root / "sheets", [{**base, "name": "Lamp", "wiz": "3"},
                                      {**base, "name": "Gate", "school": "illusion"},
                                      {**base, "name": "Absent"}])
        self.known = self.root / "known.tsv"

    def run_once(self, name):
        out = self.root / name
        cc.run(self.root / "corpus", self.root / "sheets", out, ["spell"], self.known)
        return {p.name: p.read_bytes() for p in out.iterdir()}

    def rows(self, output):
        lines = output["spell.tsv"].decode().splitlines()
        self.assertEqual(lines[0].split("\t"), list(cc.COLUMNS))
        return [dict(zip(cc.COLUMNS, line.split("\t"))) for line in lines[1:]]

    def test_candidates_names_and_snapshot_hashes(self):
        output = self.run_once("a")
        found = [(r["id"], r["field"], r["corpus"], r["witness"], r["book"], r["page"])
                 for r in self.rows(output)]
        self.assertEqual(found, [
            ("ref/spell/gate", "school", "evocation", "illusion", "A Book", "7"),
            ("ref/spell/lamp", "levels.wizard", "2", "3", "A Book", "7")])
        self.assertIn(b"Absent\tmissing entry", output["spell-names.tsv"])
        self.assertIn(b"spells.csv sha256\t", output["summary.txt"])
        self.assertIn(b"duration\tformat only\t2", output["summary.txt"])

    def test_a_changed_standard_range_is_a_witness_defect(self):
        path = self.root / "sheets/spells.csv"
        path.write_text(path.read_text().replace("5 ft./2 levels", "5 ft./level", 1))
        found = {r["field"]: r["class"] for r in self.rows(self.run_once("a"))
                 if r["id"] == "ref/spell/lamp"}
        self.assertEqual(found["range"], cc.DEFECT)

    def test_output_is_byte_identical(self):
        self.assertEqual(self.run_once("a"), self.run_once("b"))

    def test_known_difference_is_silent_until_the_corpus_value_changes(self):
        self.known.write_text("# note\nid\tfield\tcorpus\tnote\n"
                              "ref/spell/lamp\tlevels.wizard\t2\tprint\n")
        output = self.run_once("a")
        self.assertEqual([r["id"] for r in self.rows(output)], ["ref/spell/gate"])
        self.assertIn(b"levels.wizard\tknown difference\t1", output["summary.txt"])
        path = self.root / "corpus/entries/spell/lamp.md"
        path.write_text(path.read_text().replace("level = 2", "level = 4"))
        self.assertIn("ref/spell/lamp", [r["id"] for r in self.rows(self.run_once("b"))])


class AfflictionTests(unittest.TestCase):
    BLOCK = "::: statblock\nType: Poison (Sting-injury)\nSave: Fortitude DC 12\nCure: 1 save\n:::\n"
    BOLD = "**Type:** Poison (Ingested)\n\n**Save:** Fortitude DC 12\n\n**Onset:** 1 day\n"

    def compare(self, body, **data):
        report = cc.Report(set())
        subject = entry("ref/x/a", "Lamp Poison", body=body, book="", page="")
        cc.compare_afflictions(report, [(row("Lamp Poison", data=data), subject, "title")], {}, {})
        return {r["field"]: (r["corpus"], r["witness"], r["class"]) for r in report.rows}

    def test_both_layouts_are_read(self):
        self.assertEqual(cc.affliction_values(self.BLOCK)["save"], "Fortitude DC 12")
        self.assertEqual(cc.affliction_values(self.BOLD)["onset"], "1 day")
        self.assertEqual(cc.affliction_values("Fortitude DC: 14\n")["save"], "Fortitude DC 14")
        line = "**Type** poison, ingested; **Save** Fortitude DC 13\\\n**Cure** 1\nsave\n"
        self.assertEqual(cc.affliction_values(line),
                         {"type": "poison, ingested", "save": "Fortitude DC 13", "cure": "1 save"})

    def test_a_second_save_is_a_difference(self):
        self.assertEqual(cc.affliction_save("Will DC 9 (see text)"), cc.affliction_save("Will DC 9"))
        self.assertEqual(cc.affliction_save("Will DC 9 (negates; DC 12 to avoid effects)"),
                         cc.affliction_save("Will DC 9 negates, Will DC 12 to avoid effects"))
        self.assertNotEqual(cc.affliction_save("Will DC 9"),
                            cc.affliction_save("Will DC 9 negates, Fort DC 9 partial"))

    def test_a_layout_difference_is_silent_and_a_value_is_not(self):
        same = {"type": "poison, injury", "save": "Fort DC 12", "onset": "-", "cure": "1 save."}
        self.assertEqual(self.compare(self.BLOCK, **same), {})
        found = self.compare(self.BLOCK, **{**same, "type": "poison, contact", "save": "Fort DC 13"})
        self.assertEqual(found, {"delivery": ("injury", "contact", cc.CONFLICT),
                                 "save": ("Fortitude DC 12", "Fort DC 13", cc.CONFLICT)})

    def test_frequency_layouts(self):
        self.assertEqual(cc.frequency("Once per minute for 6 minutes"),
                         cc.frequency("1/minute for6 minutes"))
        self.assertNotEqual(cc.frequency("1/round for 6 rounds"),
                            cc.frequency("1/round for 1d6 rounds"))

    def test_a_creature_poison_takes_the_creature_name_and_a_copy_gives_way(self):
        base = {"body": self.BLOCK, "carried": False, "parent": None}
        found = cc.affliction_entries({
            "creature": [entry("ref/x/lamp", "Lamp Beast (Giant)")],
            "affliction": [entry("ref/x/a", "Poison (Ex)", **{**base, "parent": "ref/x/lamp"}),
                           entry("ref/x/n", "Curse of Tin (Su)", **{**base, "parent": "ref/x/lamp"}),
                           entry("ref/x/copy", "Tin Venom", **{**base, "carried": True})],
            "item": [entry("ref/x/b", "Tin Venom", **base),
                     entry("ref/x/c", "Tin Key", **{**base, "body": "A key."})]})
        self.assertEqual([(e["id"], e["name"].title) for e in found],
                         [("ref/x/a", "Lamp Beast Poison"), ("ref/x/n", "Curse of Tin (Su)"),
                          ("ref/x/b", "Tin poison")])


class CreatureTests(unittest.TestCase):
    def test_values_come_from_the_fields_or_the_npc_line(self):
        npc = entry("ref/x/a", "Lamp Guard", fields={"cr": "2"},
                    body="Human [fighter](ref/class/fighter) 3\\\nLG Medium [humanoid](ref/x/h) (human)\n")
        self.assertEqual(cc.creature_values(npc), {
            "cr": "2", "alignment": "lawful good", "size": "Medium", "creature_type": "humanoid"})

    def test_normalisers(self):
        self.assertEqual(cc.alignment("CE"), "chaotic evil")
        self.assertEqual(cc.alignment("N (but see below)"), "neutral (but see below)")
        self.assertEqual(cc.creature_size("Large (10 ft.)"), "large")
        self.assertEqual(cc.challenge("&mdash"), "")


class GroupTests(unittest.TestCase):
    def test_names_match_inside_their_group(self):
        entries = [entry("ref/x/a", "Lamp", groups={"one"}), entry("ref/x/b", "Lamp", groups={"two"})]
        rows = [row("Lamp", groups={"two"}), row("Lamp", groups={"three"}),
                row("Lamp", groups={"one", "three"}), row("Lamp", groups=set())]
        matched, ambiguous, missing = cc.compare_names(cc.Report(set()), rows, entries)
        self.assertEqual(({r: e for r, (e, _) in matched.items()}, ambiguous, missing),
                         ({0: 1, 2: 0}, {}, [1, 3]))

    def test_racial_traits_are_read_from_the_race_page(self):
        page = entry("ref/race/tin", "Tin Folk", tags=[], relations=[],
                     body="**Bright:** Tin.\n\n**Tin Voice**\\\nLoud.\n\n### Rust Proof {#rust-proof}\n\nSome have a hollow chest.\n")
        entries = {"race": [page], "racial_trait": [
            entry("ref/x/bright", "Bright (Ex)", tags=["tin folk"], relations=[])]}
        found = cc.racial_trait_entries(entries)
        self.assertEqual([(e["id"], e["name"].title) for e in found],
                         [("ref/x/bright", "Bright"), ("ref/race/tin", "Tin Voice"),
                          ("ref/race/tin", "Rust Proof")])
        rows = [row("Hollow Chest", groups={"tin folk"}), row("Silent", groups={"tin folk"})]
        self.assertEqual(cc.named_on_race_page(rows, [0, 1], entries), [0])


class SnapshotTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)

    def test_open_reference(self):
        lists = self.root / "docs/data/v1/lists"
        lists.mkdir(parents=True)
        (self.root / "docs/data/meta.json").write_text(json.dumps(
            {"version": "v1", "books": [{"slug": "book"}]}))
        (lists / "creatures.json").write_text(json.dumps(
            {"cols": ["name", "book", "cr"], "rows": [["Dragon, Primal, Tin, Adult", 0, "9"]]}))
        rows, _ = cc.read_open_reference(self.root)
        self.assertEqual([(r["name"].title, r["groups"], r["data"]["cr"]) for r in rows],
                         [("Adult Tin Dragon", {"book"}, "9")])

    def test_foundry(self):
        (self.root / "a.json").write_text(json.dumps(
            {"name": "Bright (Ex) (Tin Folk)", "system": {"tags": [["Tin Folk"], ["PFS"]]}}))
        rows, _ = cc.read_foundry(self.root, "racial_trait")
        self.assertEqual([(r["name"].title, r["groups"]) for r in rows], [("Bright", {"tin folk"})])

    def test_an_absent_snapshot_is_named_in_the_summary(self):
        corpus(self.root / "corpus")
        cc.run(self.root / "corpus", self.root, self.root / "out", [], absent=["creature"])
        self.assertIn("skipped, no snapshot\tcreature (open-reference)",
                      (self.root / "out/summary.txt").read_text())


class CommittedKnownTests(unittest.TestCase):
    def test_every_row_has_a_key_and_a_note(self):
        lines = [l for l in cc.KNOWN.read_text(encoding="utf-8").splitlines() if not l.startswith("#")]
        self.assertEqual(lines[0], "id\tfield\tcorpus\tnote")
        for line in lines[1:]:
            id_, field, _, note = line.split("\t")
            self.assertTrue(id_.startswith("ref/") and field and note, line)


if __name__ == "__main__":
    unittest.main()
