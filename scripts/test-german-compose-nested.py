#!/usr/bin/env python3
"""Original fixtures for the local German compositor and decision protocol."""

from pathlib import Path
from types import SimpleNamespace
import runpy
import tempfile
import tomllib
import unittest

COMPOSER = runpy.run_path(str(Path(__file__).with_name("german-compose-nested.py")))
PILOT = COMPOSER["PILOT"]
TARGET = "ref/feat/paper-lantern"
ENGLISH = "1" * 64
REVISION = "2" * 64
HEADER = {"base": {}, "corpus_tag": "v1.2.10"}


def paragraph(text, packed=False):
    if packed:
        return [{"t": "paragraph", "content": [{"t": "text", "v": text}]}]
    return [{"type": "paragraph", "content": [{"type": "text", "text": text}]}]


class Composition(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.args = SimpleNamespace(context=self.root / "context.jsonl", output=self.root / "output",
                                       foundry=[], prd=[], machine=[], editorial=[], accepted=[], decisions=[],
                                       all_books=False)
        row = dict(english_sha256=ENGLISH, headings=[["glow", 1]],
                   entry=dict(id=TARGET, source_ids=["core-rulebook"], title="Paper Lantern",
                              body=[*paragraph("It lights 3 squares.", True),
                                    {"t": "heading", "content": [{"t": "text", "v": "Glow"}]},
                                    *paragraph("The wick is green.", True)],
                              fields=dict(kind="feat", benefit="Shine for 3 rounds.")))
        self.args.context.write_bytes(COMPOSER["STAGE"]["canonical"](HEADER) + b"\n"
                                     + COMPOSER["STAGE"]["canonical"](row) + b"\n")

    def tree(self, source, content, *, name=None, **overrides):
        notices = dict(foundry="Independent Foundry fixture.", prd="Independent PRD fixture.",
                       mixed="Independent Foundry and PRD fixture.", machine="Independently generated.",
                       original="Original fixture.")
        meta = dict(target=TARGET, english_sha256=ENGLISH, rights_basis="fixture", review="provisional")
        if source == "foundry":
            meta.update(notice="foundry", source_locator="translations/test.json#/entries/lantern",
                        source_revision="11.5.2", edition=COMPOSER["FOUNDRY_EDITION"])
        elif source == "prd":
            meta.update(notice="prd", source_locator="PRD page 7 (title)", source_revision=REVISION,
                        edition="PF1 Grundregelwerk")
        elif source == "machine":
            meta.update(notice="machine", source_locator="machine/" + TARGET, source_revision=REVISION,
                        edition="PF1 v1.2.10")
        else:
            meta.update(notice="original", source_locator="handwritten/lantern", source_revision="1",
                        edition="PF1 v1.2.10", review="reviewed" if source == "accepted" else "draft")
        meta.update(overrides)
        directory = self.root / (name or source)
        (directory / "records").mkdir(parents=True)
        (directory / "pack.toml").write_text('format_version = 1\nlocale = "de"\nrevision = "fixture"\n[notices]\n'
                                             + PILOT["toml_lines"](notices))
        (directory / "records" / "entry.translation").write_text(
            "+++\n" + PILOT["toml_lines"](meta) + "+++\n" + PILOT["dump"](content))
        getattr(self.args, source).append(directory)
        return meta, notices

    def test_mixed_paragraph_keeps_separate_lineage(self):
        lines = self.args.context.read_bytes().splitlines()
        row = COMPOSER["decode"](lines[1])
        row["entry"]["body"].append({"t": "stat_block"})
        self.args.context.write_bytes(lines[0] + b"\n" + COMPOSER["STAGE"]["canonical"](row) + b"\n")
        content = {"paragraphs": {"2": paragraph("Der Docht ist grün.")}}
        self.tree("machine", content)
        _, result, fields, _ = self.compose()
        self.assertEqual(result, content)
        self.assertEqual(fields["paragraphs", "2"]["selection"], "machine")

    def decision(self, field, value, data, action="approve", name="decision", **overrides):
        meta, notices = data
        provenance = {key: meta[key] for key in COMPOSER["PROVENANCE"]}
        provenance["notice_text"] = notices[meta["notice"]]
        decision = dict(target=TARGET, field=list(field), english_sha256=ENGLISH,
                        field_sha256=COMPOSER["digest"](value), provenance_sha256=COMPOSER["digest"](provenance),
                        decision=action, note="Compared independent fixture.")
        decision.update(overrides)
        path = self.root / (name + ".json")
        path.write_text(PILOT["dump"](dict(format_version=1, locale="de", decisions=[decision])))
        self.args.decisions.append(path)

    def compose(self):
        COMPOSER["compose"](self.args)
        editable = self.args.output / "editable"
        sidecar = COMPOSER["decode"]((self.args.output / "lineage.json").read_bytes())
        fields = {tuple(row["field"]): row for entry in sidecar["entries"]
                  for row in entry["fields"]}
        files = list((editable / "records").glob("*"))
        if not files:
            return None, {}, fields, sidecar
        _, metadata, body = files[0].read_bytes().split(b"+++\n", 2)
        pack = tomllib.loads((editable / "pack.toml").read_text())
        meta = tomllib.loads(metadata.decode())
        meta["notice_text"] = pack["notices"][meta["notice"]]
        return meta, COMPOSER["decode"](body), fields, sidecar

    def test_merges_fields_and_retains_english_fallback(self):
        self.tree("foundry", {"title": "Papierlaterne"})
        self.tree("prd", {"title": "Laterne aus Papier"})
        self.tree("machine", {"body": paragraph("Sie beleuchtet 3 Felder."),
                              "sections": {"glow": {"title": "Schimmer"}}})
        meta, content, fields, _ = self.compose()
        self.assertEqual(content["title"], "Papierlaterne")
        self.assertEqual(content["sections"], {"glow": {"title": "Schimmer"}})
        self.assertEqual(fields["sections", "glow", "body"]["selection"], "english")
        self.assertEqual(fields["body",]["source"]["notice"], "machine")
        self.assertIn("Maschinell übersetzt", meta["notice_text"])
        self.assertEqual(meta["review"], "provisional")

    def test_mixed_snapshot_preserves_attribution_and_binds_decision(self):
        foundry, _ = self.tree("foundry", {"title": "Papierlaterne"})
        body = paragraph("Sie beleuchtet 3 Felder.")
        mixed = self.tree("prd", {"title": "Papierlaterne", "body": body}, notice="mixed",
                          source_locator=foundry["source_locator"] + " | PRD page 7 (body)",
                          source_revision="11.5.2 | " + REVISION, edition=foundry["edition"] + " | PF1 Grundregelwerk")
        self.decision(("title",), "Papierlaterne", mixed, "reject")
        meta, content, fields, sidecar = self.compose()
        self.assertEqual(content, {"body": body})
        self.assertEqual(fields["body",]["source"]["notice"], "prd")
        self.assertEqual(meta["notice"], "prd")
        self.assertFalse(sidecar["unmatched_decisions"])

    def test_explicit_approval_wins_but_mixed_review_stays_provisional(self):
        self.tree("foundry", {"title": "Papierlaterne"})
        prd = self.tree("prd", {"title": "Laterne aus Papier"})
        self.decision(("title",), "Laterne aus Papier", prd)
        self.tree("machine", {"body": paragraph("Sie beleuchtet 3 Felder.")})
        meta, content, fields, _ = self.compose()
        self.assertEqual(content["title"], "Laterne aus Papier")
        self.assertEqual(fields["title",]["selection"], "editorial")
        self.assertEqual(meta["review"], "provisional")
        self.args.machine.clear()
        self.args.output = self.root / "approved-only"
        self.assertEqual(self.compose()[0]["review"], "reviewed")

    def test_reviewed_record_does_not_gain_unchecked_fields(self):
        self.tree("accepted", {"title": "Geprüfte Laterne"})
        self.tree("machine", {"title": "Papierlaterne", "body": paragraph("Sie beleuchtet 3 Felder.")})
        meta, content, fields, _ = self.compose()
        self.assertEqual(content, {"title": "Geprüfte Laterne"})
        self.assertEqual(meta["review"], "reviewed")
        self.assertEqual(fields["body",]["selection"], "withheld-to-preserve-reviewed-record")

    def test_stale_binding_wrong_edition_and_mechanical_difference(self):
        stale = self.tree("foundry", {"title": "Papierlaterne"}, english_sha256="0" * 64)
        self.decision(("title",), "Papierlaterne", stale, english_sha256="0" * 64)
        self.tree("prd", {"title": "Laterne aus Papier"}, edition="PF2 Grundregelwerk")
        self.tree("machine", {"body": paragraph("Sie beleuchtet 4 Felder.")})
        _, content, fields, sidecar = self.compose()
        self.assertFalse(content)
        self.assertEqual(len(sidecar["unmatched_decisions"]), 1)
        self.assertEqual({row["status"] for row in fields["title",]["candidates"]},
                         {"stale-english", "edition-or-revision-mismatch"})
        self.assertEqual(fields["body",]["candidates"][0]["status"], "incompatible-field")

    def test_conflicts_have_no_implicit_tiebreaker(self):
        first = self.tree("foundry", {"title": "Papierlaterne"})
        self.tree("foundry", {"title": "Laternenlicht"}, name="second")
        _, content, fields, _ = self.compose()
        self.assertFalse(content)
        self.assertEqual(fields["title",]["selection"], "conflict")
        self.decision(("title",), "Papierlaterne", first)
        self.decision(("title",), "Papierlaterne", first, "reject", name="contradiction")
        self.args.output = self.root / "conflict"
        self.assertEqual(self.compose()[2]["title",]["selection"], "conflict")

    def correct(self, tree, field, replacement):
        workbench = COMPOSER["WORKBENCH"]
        pack, records = workbench["read_tree"](tree)
        corrected = self.root / "workbench-correction"
        workbench["write_corrections"](tree, corrected, pack, records, {
            (TARGET, field): {"replacement": replacement},
        })
        self.args.editorial.append(corrected)
        pack, records = workbench["read_tree"](corrected)
        _, meta, _, _ = records[TARGET]
        self.decision(field, replacement, (meta, pack["notices"]))

    def test_approved_workbench_correction_to_mixed_foundry_copy(self):
        foundry, _ = self.tree("foundry", {"title": "Papierlaterne"})
        self.tree("prd", {"title": "Papierlaterne", "body": paragraph("Sie beleuchtet 3 Felder.")},
                  notice="mixed", source_locator=foundry["source_locator"] + " | PRD page 7 (body)",
                  source_revision="11.5.2 | " + REVISION, edition=foundry["edition"] + " | PF1 Grundregelwerk")
        self.correct(self.args.prd[0], ("title",), "Korrigierte Papierlaterne")
        _, content, fields, sidecar = self.compose()
        self.assertEqual(content["title"], "Korrigierte Papierlaterne")
        self.assertEqual(fields["title",]["selection"], "editorial")
        self.assertFalse(sidecar["unmatched_decisions"])

    def test_unconfirmed_copy_decision_is_unmatched(self):
        snapshot = self.tree("prd", {"title": "Papierlaterne"}, notice="foundry",
                             source_locator="translations/test.json#/entries/lantern",
                             source_revision="11.5.2", edition=COMPOSER["FOUNDRY_EDITION"])
        self.decision(("title",), "Papierlaterne", snapshot)
        _, content, fields, sidecar = self.compose()
        self.assertFalse(content)
        self.assertEqual(fields["title",]["candidates"][0]["status"], "unconfirmed-foundry-copy")
        self.assertEqual(len(sidecar["unmatched_decisions"]), 1)

    def test_approved_nonmachine_composition_round_trips_through_workbench(self):
        self.tree("foundry", {"title": "Papierlaterne"})
        self.tree("prd", {"body": paragraph("Sie beleuchtet 3 Felder.")},
                  source_locator="PRD page 7 (body)")
        native, _, _, _ = self.compose()
        self.assertTrue(native["notice"].startswith("composed-"))
        self.assertIn(" | ", native["edition"])
        self.args.foundry.clear()
        self.args.prd.clear()
        self.correct(self.args.output / "editable", ("body",), paragraph("Die Lampe beleuchtet 3 Felder."))
        self.args.output = self.root / "round-trip"
        meta, content, fields, sidecar = self.compose()
        self.assertEqual(meta["review"], "reviewed")
        self.assertEqual(content["body"], paragraph("Die Lampe beleuchtet 3 Felder."))
        self.assertEqual(fields["body",]["selection"], "editorial")
        self.assertFalse(sidecar["unmatched_decisions"])

    def test_machine_stays_provisional_after_workbench_correction(self):
        self.tree("editorial", {"title": "Papierlaterne"})
        pack, records = COMPOSER["WORKBENCH"]["read_tree"](self.args.editorial[0])
        _, meta, _, _ = records[TARGET]
        self.decision(("title",), "Papierlaterne", (meta, pack["notices"]), name="title")
        self.tree("machine", {"body": paragraph("Sie beleuchtet 3 Felder.")})
        native, _, _, _ = self.compose()
        self.assertTrue(native["notice"].startswith("composed-"))
        self.args.editorial.clear()
        self.args.machine.clear()
        self.args.decisions.clear()
        self.correct(self.args.output / "editable", ("body",), paragraph("Die Lampe beleuchtet 3 Felder."))
        self.args.output = self.root / "round-trip"
        meta, content, fields, _ = self.compose()
        self.assertEqual(meta["review"], "provisional")
        self.assertIn("Maschinell übersetzt", meta["notice_text"])
        self.assertIn("body", content)
        self.assertTrue(fields["body",]["approved"])

    def test_machine_nested_heading_checks_english_numbers(self):
        header, raw = self.args.context.read_bytes().splitlines()
        row = COMPOSER["decode"](raw)
        row["headings"].append(["nested", None])
        row["entry"]["body"].append({"t": "list", "ordered": False, "items": [[{
            "t": "heading", "content": [{"t": "text", "v": "Tier 3"}],
        }]]})
        self.args.context.write_bytes(header + b"\n" + COMPOSER["STAGE"]["canonical"](row) + b"\n")
        self.tree("machine", {"sections": {"nested": {"title": "Stufe 4"}}})
        _, content, fields, _ = self.compose()
        self.assertFalse(content)
        self.assertEqual(fields["sections", "nested", "title"]["candidates"][0]["status"], "incompatible-field")

    def test_all_books_admits_machine_but_keeps_core_prd_in_scope(self):
        context = self.args.context.read_bytes().replace(b"core-rulebook", b"independent-book")
        self.args.context.write_bytes(context)
        self.tree("prd", {"title": "Laterne aus Papier"})
        self.tree("machine", {"title": "Papierlaterne"})
        _, content, _, sidecar = self.compose()
        self.assertFalse(content)
        self.assertEqual(sidecar["outside_core_rulebook"], [TARGET])

        self.args.all_books = True
        self.args.output = self.root / "all-books"
        meta, content, fields, sidecar = self.compose()
        self.assertEqual(content, {"title": "Papierlaterne"})
        self.assertEqual(meta["review"], "provisional")
        self.assertEqual(sidecar["scope"], "all-books")
        self.assertIn("prd-outside-core-rulebook", [c["status"] for c in fields["title",]["candidates"]])

    def test_all_books_prd_feat_title_requires_exact_book_and_current_english(self):
        header, raw = self.args.context.read_bytes().splitlines()
        row = COMPOSER["decode"](raw)
        entry = row["entry"]
        title = "Laterne aus Papier"
        self.tree("machine", {"title": "Papierlaterne"})
        self.args.all_books = True
        for edition, book in COMPOSER["PRD_FEAT_TITLE_BOOKS"].items():
            for case, sources, kind, digest, review in (
                ("match", [book, "another-book"], "feat", ENGLISH, "reviewed"),
                ("wrong-book", [book + "-other"], "feat", ENGLISH, "provisional"),
                ("wrong-kind", [book], "spell", ENGLISH, "provisional"),
                ("stale", [book], "feat", "3" * 64, "provisional"),
            ):
                with self.subTest(edition=edition, case=case):
                    self.args.prd.clear()
                    self.args.decisions.clear()
                    entry.update(source_ids=sources, kind=kind)
                    self.args.context.write_bytes(header + b"\n" + COMPOSER["STAGE"]["canonical"](row) + b"\n")
                    name = f"prd-{book}-{case}"
                    prd = self.tree("prd", {"title": title}, name=name,
                                    edition=edition, english_sha256=digest)
                    if case == "match":
                        self.decision(("title",), title, prd, name=name)
                    self.args.output = self.root / f"output-{name}"
                    meta, content, fields, _ = self.compose()
                    field = fields["title",]
                    self.assertEqual(content["title"], title if case == "match" else "Papierlaterne")
                    self.assertEqual(meta["review"], review)
                    if case == "match":
                        self.assertEqual(field["source"]["edition"], edition)
                        self.assertTrue(field["approved"])
                    else:
                        status = "stale-english" if case == "stale" else "prd-feat-title-scope-mismatch"
                        self.assertIn(status, [c["status"] for c in field["candidates"]])

    def test_non_core_prd_body_attribution_is_ineligible(self):
        header, raw = self.args.context.read_bytes().splitlines()
        row = COMPOSER["decode"](raw)
        row["entry"].update(kind="feat", source_ids=["advanced-players-guide"])
        self.args.context.write_bytes(header + b"\n" + COMPOSER["STAGE"]["canonical"](row) + b"\n")
        self.args.all_books = True
        self.tree("prd", {"title": "Papierlaterne", "body": paragraph("Sie leuchtet.")},
                  edition="PF1 Expertenregeln", source_locator="PRD page 7 (body,title)")
        _, content, fields, _ = self.compose()
        self.assertFalse(content)
        for field in [("title",), ("body",)]:
            self.assertEqual(fields[field]["candidates"][0]["status"], "prd-feat-title-scope-mismatch")

    def test_draft_needs_exact_current_approval(self):
        draft = self.tree("editorial", {"title": "Korrigierte Laterne"})
        self.decision(("title",), "Frühere Laterne", draft)
        _, content, _, sidecar = self.compose()
        self.assertFalse(content)
        self.assertEqual(len(sidecar["unmatched_decisions"]), 1)
        self.decision(("title",), "Korrigierte Laterne", draft, name="current")
        self.args.output = self.root / "corrected"
        meta, content, _, _ = self.compose()
        self.assertEqual(content["title"], "Korrigierte Laterne")
        self.assertEqual(meta["review"], "reviewed")


if __name__ == "__main__":
    unittest.main()
