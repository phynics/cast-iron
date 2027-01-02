"""Synthetic cases only. No local German snapshots are needed."""

import contextlib
import gzip
import io
import json
from pathlib import Path
import runpy
import tempfile
from types import SimpleNamespace
import unittest

features = runpy.run_path(str(Path(__file__).with_name("german-features-nested.py")))
compatible = features["compatible"]
FEAT = """<!--include--><h3 id="h42-1" class="heading">Beispiel<a class="self-link" href="#h42-1"></a></h3>
<p><strong>Voraussetzungen:</strong> Stufe 3.<br><strong>Vorteil:</strong> Bonus +2.</p><!--/include-->"""
PATH = "/Grundregelwerk/Talente"
TARGET = "ref/feat/example"


def text(value):
    return dict(t="text", v=value)


def paragraph(*nodes):
    return dict(t="paragraph", content=list(nodes))


def strong(value):
    return dict(t="strong", c=[text(value)])


ENGLISH = [paragraph(strong("Prerequisites:"), text(" Level 3."), dict(t="break"),
                     strong("Benefit:"), text(" Bonus +2."))]
ROW = dict(english_sha256="a" * 64, headings=[], entry=dict(
    id=TARGET, kind="feat", source_ids=["core-rulebook"], body=ENGLISH))
RECORD = ({}, {"title": "Beispiel"})
REVIEW = dict(status="confirmed", page=42, english_sha256=ROW["english_sha256"])


class FeatureTests(unittest.TestCase):
    def test_feat_units_and_boundaries(self):
        (_, _, _, body, _), = features["passages"](PATH, FEAT + "<p>Other entry</p>")
        self.assertTrue(compatible(ENGLISH, body, "feat", {}))
        for bad in (body.replace("3", "+2").replace("Bonus +2", "Bonus 3"),
                    body.replace("Vorteil:", "Normal:"), body.replace("+2", "-2"),
                    body.replace("Stufe 3.", ""), body + "<script>bad()</script>"):
            with self.assertRaises(ValueError):
                compatible(ENGLISH, bad, "feat", {})

    def test_display_needs_the_complete_corresponding_field(self):
        (_, _, _, body, _), = features["passages"](PATH, FEAT)
        blocks = compatible(ENGLISH, body, "feat", {})
        display = features["feat_display"](ENGLISH, blocks, dict(
            prerequisites="Level 3.", benefit="Bonus +2. Further conditions apply."))
        self.assertEqual(display, {"prerequisites": "Stufe 3."})

    def test_link_cannot_move_between_fields(self):
        link = dict(t="link", target=TARGET, c=[text("Example")])
        english = [paragraph(strong("Prerequisites:"), link, dict(t="break"),
                             strong("Benefit:"), text("Bonus."))]
        html = ('<p><strong>Voraussetzungen:</strong> Test.<br>'
                '<strong>Vorteil:</strong> <a href="/example">Beispiel</a></p>')
        with self.assertRaisesRegex(ValueError, "feat field mismatch"):
            compatible(english, html, "feat", {"beispiel": {TARGET}})

    def test_identity_and_book(self):
        for path, review in [(PATH, REVIEW | {"page": 43}), (PATH, REVIEW | {"status": "lead"}),
                             (PATH, REVIEW | {"english_sha256": "b" * 64}),
                             ("/Expertenregeln/Talente", REVIEW)]:
            self.assertFalse(features["candidates"]({TARGET: ROW}, {TARGET: RECORD}, {TARGET: review},
                                                    [(path, "abc", FEAT)]))

    def test_link_identity_and_protected_blocks(self):
        link = dict(t="link", target=TARGET, c=[text("Example")])
        source = [dict(t="stat_block"), paragraph(text("See "), link)]
        fragment = '<p>Siehe <a href="/example">Beispiel</a></p>'
        titles = {"beispiel": {TARGET}}
        body = compatible(source, fragment, "equipment", titles)
        self.assertEqual(list(features["pilot"]["links"](body)), [(TARGET, None)])
        for bad in ({}, {"beispiel": {TARGET, "ref/feat/other"}}):
            with self.assertRaises(ValueError):
                compatible(source, fragment, "equipment", bad)
        with self.assertRaises(ValueError):
            compatible(source + [dict(t="stat_block")], fragment, "equipment", titles)

    def test_class_uses_entire_anchored_paragraph(self):
        anchor = '<a id="X" name="X" href="#X" class="anchor" title=""></a>'
        html = '<p id="p1-2" class="auto"><em>Beispiel (AF):</em> Ein Test.</p>'
        path = "/Grundregelwerk/Klassen/Barbar"
        def extract(value):
            return list(features["passages"](path, value))

        self.assertEqual(extract(anchor + html), [])
        self.assertEqual(extract(anchor + html + html + anchor), [])
        self.assertEqual(extract(anchor + html + anchor)[0][1], "beispiel")

    def test_mechanical_and_scope_conflicts_remain_held(self):
        for target in ("ref/feat/boar-style", "ref/feat/feral-combat-training", "ref/feat/steadfast-personality",
                       "ref/feat/greater-spell-specialization", "ref/eq-misc/magnet", "ref/feat/grant-initiative"):
            self.assertIn(target, features["HOLDS"])

    def test_magic_description_only(self):
        divider = '<hr><p id="p42-2" class="auto"><strong>{}</strong></p><hr>'
        html = FEAT.split("<p>")[0] + "<p>Aura 9</p>" + divider.format("BESCHREIBUNG")
        html += "<p>Beschreibung.</p>" + divider.format("ERSCHAFFUNG") + "<p>Cost 20</p><!--/include-->"
        (result,) = features["passages"]("/Grundregelwerk/Magische-Gegenstände", html)
        self.assertEqual(result[3:], ("<p>Beschreibung.</p>", "ERSCHAFFUNG"))

    def test_private_addition_keeps_foundry_and_replays(self):
        with tempfile.TemporaryDirectory() as directory, contextlib.redirect_stdout(io.StringIO()):
            root = Path(directory)
            args = SimpleNamespace(context=root / "context", editable=root / "input", library=root,
                                   output=root / "output", extra=[])
            args.context.write_text("{}\n" + json.dumps(ROW))
            (root / "inputs").mkdir()
            (root / "inputs/inventory.json").write_text(json.dumps(dict(base={}, english={TARGET: REVIEW})))
            (root / "page.gz").write_bytes(gzip.compress(FEAT.encode()))
            manifest = [dict(path=PATH, file="page.gz", sha256=features["sha"](FEAT.encode()))]
            (root / "manifest.json").write_text(json.dumps(manifest))
            (args.editable / "records").mkdir(parents=True)
            (args.editable / "pack.toml").write_text(
                'format_version=1\nlocale="de"\nrevision="test"\n[notices]\nfoundry="F"\nmixed="F PRD"\n')
            meta = dict(target=TARGET, source_locator="translations/source", source_revision="old",
                        edition="original", notice="foundry", review="provisional",
                        rights_basis="pending source review", english_sha256=ROW["english_sha256"])
            record = Path("records/test.translation")
            original = "+++\n" + features["toml"](meta) + "+++\n" + json.dumps(RECORD[1])
            (args.editable / record).write_text(original)
            features["run"](args)
            self.assertEqual((args.editable / record).read_text(), original)
            source = args.editable
            args.editable = args.output / "editable"
            changed = (args.editable / record).read_text()
            self.assertIn("translations/source | https://prd.", changed)
            self.assertIn('notice = "mixed"', changed)
            self.assertEqual(json.loads(changed.split("+++\n")[2])["title"], "Beispiel")
            args.output = root / "again"
            features["run"](args)
            self.assertEqual((args.output / "editable" / record).read_text(), changed)
            self.assertEqual(json.loads((args.output / "features.json").read_text())["additions"], [])
            args.editable = source
            args.output = root / "unsafe"
            (source / record).write_text(original.replace("translations/source", "machine/source"))
            with self.assertRaisesRegex(ValueError, "machine translation"):
                features["run"](args)
            self.assertFalse(args.output.exists())
            (root / "page.gz").write_bytes(gzip.compress(b"changed"))
            with self.assertRaisesRegex(ValueError, "stale snapshot"):
                list(features["snapshots"](root, []))


if __name__ == "__main__":
    unittest.main()
