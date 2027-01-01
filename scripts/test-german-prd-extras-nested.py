"""Synthetic tests for the private PRD nonspell expansion."""

from pathlib import Path
import runpy
import stat
import tempfile
import unittest

extras = runpy.run_path(str(Path(__file__).with_name("german-prd-extras-nested.py")))
prd = extras["prd"]
TARGET = "ref/feat/ring-bell"
OTHER = "ref/feat/tap-bell"
LINK = "ref/item/bell"
ROW = dict(kind="feat", title="Läuten", book="Werkstatt", digest="row")
REVIEW = dict(target=TARGET, page=7, decision="confirmed", row_sha256="row",
              english_sha256="english")


class Expansion(unittest.TestCase):
    def test_extension_claims_page_before_leads(self):
        inventory = {key: dict(kind="feat", leads=[], missing=["body"]) for key in (TARGET, OTHER)}
        base = dict(reviews=[REVIEW])
        _, _, proposals, owners = extras["review_inputs"](inventory, base, [])
        self.assertEqual(proposals[TARGET], {7})
        self.assertEqual(owners["feat", 7], {TARGET})
        lead = dict(target=OTHER, kind="feat", page=7)
        owners = extras["review_inputs"](inventory, base, [lead])[3]
        self.assertEqual(owners["feat", 7], {TARGET, OTHER})

    def test_shared_page_and_spell_leads(self):
        inventory = {
            TARGET: dict(kind="feat", missing=["body"], leads=[7]),
            OTHER: dict(kind="feat", missing=["title"], leads=[]),
        }
        leads = [dict(target=OTHER, kind="feat", page=7),
                 dict(target="ref/spell/chime", kind="spell", page=7)]
        _, _, proposals, owners = extras["review_inputs"](inventory, {"reviews": []}, leads)
        self.assertEqual(owners["feat", 7], {TARGET, OTHER})
        self.assertEqual(dict(proposals), {TARGET: {7}, OTHER: {7}})

    def test_upgrade_retains_previous_identity_review(self):
        prior = REVIEW | {"evidence": "Identity compared."}
        unrelated = dict(target=OTHER, decision="excluded")
        base = dict(books={"Werkstatt": "workshop"}, reviews=[prior, unrelated])
        passage = dict(mechanics="Pending comparison", file="chapter")
        candidate = dict(kind="feat", fields=["body"], sha256="candidate", review=REVIEW,
                         passage=passage)
        approval = dict(fields=["body"], sha256="candidate", evidence="Both grant two uses.")
        result, counts = extras["promote"](base, {TARGET: candidate}, {TARGET: approval})
        self.assertEqual(result["reviews"][0],
                         prior | {"passage": passage | {"mechanics": approval["evidence"]}})
        self.assertEqual(result["reviews"][1], unrelated)
        self.assertEqual(base["reviews"], [prior, unrelated])
        self.assertEqual(counts, {"feat/body": 1})
        for edit in (dict(sha256="stale"), dict(fields=["title"]), dict(evidence=" ")):
            with self.assertRaises(ValueError):
                extras["promote"](base, {TARGET: candidate}, {TARGET: approval | edit})

    def test_identity_extension_cannot_change_review_or_supply_body(self):
        prior = REVIEW | {"evidence": "Identity compared."}
        base = dict(books={"Werkstatt": "workshop"}, reviews=[prior])
        inventory = {TARGET: dict(kind="feat", english_sha256="english", books=["workshop"]),
                     OTHER: dict(kind="feat", english_sha256="other", books=["workshop"])}
        extension = prior | dict(target=OTHER, page=8, english_sha256="other")
        rows = {("feat", 7): ROW, ("feat", 8): ROW}
        candidate = base | {"reviews": [prior, extension]}
        self.assertEqual(extras["extend_identities"](base, candidate, inventory, rows), candidate)
        with self.assertRaises(ValueError):
            extras["extend_identities"](base | {"spell_links": [{"href": "/Rule"}]}, candidate, inventory, rows)
        for invalid in ([extension, prior], [prior, extension | {"page": 7}],
                        [prior, extension | {"paragraphs": ["Privater Text."]}]):
            with self.assertRaises(ValueError):
                extras["extend_identities"](base, base | {"reviews": invalid}, inventory, rows)

    def test_chapter_links_require_a_confirmed_unambiguous_include(self):
        rows = {("feat", 7): ROW, ("feat", 8): ROW}
        inventory = {TARGET: {"kind": "feat"}, OTHER: {"kind": "feat"}}
        source = dict(locator="https://prd.5footstep.de/%C3%9Cbung", anchor="Läuten"), ""
        chapters = {("workshop", 7): [source], ("workshop", 8): [source]}
        books = {"Werkstatt": "workshop"}
        links = extras["chapter_links"](chapters, [REVIEW], inventory, rows, books)
        self.assertEqual(links, {"/Übung#Läuten": {"target": TARGET}})
        self.assertFalse(extras["chapter_links"](
            chapters, [REVIEW, REVIEW | dict(target=OTHER, page=8)], inventory, rows, books))
        self.assertFalse(extras["chapter_links"](
            chapters, [REVIEW | {"decision": "ambiguous"}], inventory, rows, books))

    def test_title_only_clearance_discards_unscreened_prose(self):
        base = dict(books={}, reviews=[])
        candidate = dict(kind="feat", fields=["title", "body"], sha256="candidate", review=REVIEW,
                         passage=dict(file="chapter"))
        approval = dict(fields=["title"], sha256="candidate", evidence="Identity compared.")
        result, counts = extras["promote"](base, {TARGET: candidate}, {TARGET: approval})
        self.assertEqual(result["reviews"], [REVIEW | {"evidence": approval["evidence"]}])
        self.assertEqual(counts, {"feat/title": 1})
        with self.assertRaises(ValueError):
            extras["promote"](base, {TARGET: candidate}, {TARGET: approval | {"fields": ["body"]}})

    def test_chapter_proof_preserves_canonical_links_and_checks_mechanics(self):
        english = [dict(t="paragraph", content=[
            dict(t="text", v="Ring 2 times with a "),
            dict(t="link", target=LINK, c=[dict(t="text", v="bell")]),
        ])]
        provenance = dict(locator="https://prd.5footstep.de/Fixture",
                          printing="Fixture printing", book="workshop")
        html = '<p>Läute 2 mal mit <a href="/Glocke">Glocke</a>.</p>'
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            chapter = root / "fixture"
            chapter.write_text(
                '<!--include--><a id="Laeuten" name="Laeuten" href="#Laeuten" '
                'class="anchor" title=""></a><h3 id="h7-1" class="heading">Läuten'
                '<a class="self-link" href="#h7-1"></a></h3>' + html + '<!--/include-->',
                encoding="utf-8",
            )
            source, = extras["chapter_passages"](root, {"fixture": provenance})["workshop", 7]
            links = {"/Glocke": {"target": LINK}}
            passage, blocks = extras["check_body"](root, source, ROW, 7, english, links, {})
            self.assertEqual(blocks[0]["content"][1]["target"], LINK)
            context = {TARGET: dict(english_sha256="english", entry=dict(
                title="Ring Bell", kind="feat", source_ids=["workshop"], body=english))}
            rows = {("feat", 7): ROW}
            books = {"Werkstatt": "workshop"}
            records = {}
            report = prd["inventory"](context, records, rows, books)
            prd["apply_reviews"](report, records, rows, books, context, [
                REVIEW | dict(evidence="Same printed action and target.",
                              passage=passage | dict(mechanics="Both require two rings.")),
            ], root)
            self.assertEqual(report[TARGET]["added"], ["body", "title"])
            self.assertEqual(records[TARGET][1]["body"], blocks)
            with self.assertRaisesRegex(ValueError, "PRD links differ"):
                extras["check_body"](root, source, ROW, 7, english, {}, {})
            with self.assertRaisesRegex(ValueError, "protected English blocks"):
                extras["check_body"](root, source, ROW, 7, [{"t": "stat_block"}, *english], links, {})
            with self.assertRaisesRegex(ValueError, "numbers"):
                extras["check_body"](root, source, ROW, 7, [
                    english[0] | {"content": [dict(t="text", v="Ring 3 times with a "),
                                              english[0]["content"][1]]},
                ], links, {})

    def test_private_output_is_exclusive(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "result"
            extras["write_private"](out, {"fixture": 1})
            self.assertEqual(stat.S_IMODE(out.stat().st_mode), 0o600)
            with self.assertRaises(FileExistsError):
                extras["write_private"](out, {"fixture": 2})
            with self.assertRaises(ValueError):
                extras["write_private"](extras["ROOT"] / "result", {})


if __name__ == "__main__":
    unittest.main()
