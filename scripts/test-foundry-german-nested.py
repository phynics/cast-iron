"""Original synthetic snapshots for the offline Foundry inventory."""

import hashlib
import io
import json
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile
import unittest
import zipfile


SCRIPT = Path(__file__).with_name("foundry-german-nested.py")
BOOK = "example-book"


def archive(path, root, files):
    with tarfile.open(path, "w:gz") as bundle:
        for name, value in files.items():
            data = value.encode()
            member = tarfile.TarInfo(f"{root}/{name}")
            member.size = len(data)
            bundle.addfile(member, io.BytesIO(data))


def entry(identity, title, kind):
    return f'+++\nid = "{identity}"\ntitle = "{title}"\nkind = "{kind}"\nsource_ids = ["{BOOK}"]\n+++\n'


def record(identity, title, kind):
    return f"_key: '!items!{identity}'\nname: '{title}'\ntype: {kind}\n"


class InventoryTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        english = {
            f"entries/{identity}.md": entry(identity, title, kind)
            for identity, title, kind in [
                ("ref/mal", "Malediction", "spell"), ("ref/mal-other", "Malediction", "spell"),
                ("ref/lens", "Lens, Shifting", "spell"),
                ("ref/feat1", "Thread Sense", "feat"), ("ref/feat2", "Thread Sense", "feat"),
                ("ref/elsewhere", "Painted Knuckles", "feat"), ("ref/missing", "Blue Needle", "spell"),
                ("ref/absent", "Moon Basket", "feat"),
            ]
        }
        archive(self.root / "english.tgz", "english", english)
        tree_lines = "".join(
            f"{hashlib.sha256(value.encode()).hexdigest()}  {name}\n"
            for name, value in sorted(english.items())
        )
        tree = hashlib.sha256(tree_lines.encode()).hexdigest()
        (self.root / "pin.toml").write_text(f'tag = "test"\ncommit = "test"\ntree_sha256 = "{tree}"\n')
        archive(self.root / "base.tgz", "system", {
            "packs/spells/mal.yaml": record("mal", "Malediction (Test Printing)", "spell"),
            "packs/spells/mal-other.yaml": record("mal-other", "Malediction", "spell"),
            "packs/spells/lens.yaml": record("lens", "Shifting Lens", "spell"),
            "packs/spells/needle.yaml": record("needle", "Blue Needle", "spell"),
            "packs/feats/thread.yaml": record("thread", "Thread Sense", "feat"),
            "packs/class-abilities/paint.yaml": record("paint", "Painted Knuckles", "feat"),
        })
        with zipfile.ZipFile(self.root / "german.zip", "w") as bundle:
            bundle.writestr("module.json", '{"version":"11.5.2"}')
            for pack, entries in {
                "spells": {
                    "Malediction (Test Printing)": {"name": "Fluchprobe", "description": "Ein Test."},
                    "Malediction": {"name": "Prüffluch", "description": "Ein anderer Test."},
                    "Shifting Lens": {"name": "Linse", "description": "@UUID[Compendium.pf1.spells.Item.mal]"},
                    "Orphaned Glass": {"name": "Glas"},
                },
                "feats": {"Thread Sense": {"name": "Fadensinn", "description": "Ein Test."}},
                "class-abilities": {"Painted Knuckles": {"name": "Bemalte Knöchel"}},
            }.items():
                bundle.writestr(f"translations/pf1.{pack}.json", json.dumps({"entries": entries}))

    def run_audit(self, output, overrides=None, *, check=True):
        command = [
            sys.executable, str(SCRIPT), "--corpus", str(self.root / "english.tgz"),
            "--base", str(self.root / "base.tgz"), "--german", str(self.root / "german.zip"),
            "--pin", str(self.root / "pin.toml"), "--output", str(self.root / output),
        ]
        if overrides:
            override_file = self.root / "overrides.json"
            override_file.write_text(json.dumps(overrides))
            command.extend(["--overrides", str(override_file)])
        return subprocess.run(command, capture_output=True, text=True, check=check)

    def read(self, output, name):
        return json.loads((self.root / output / f"{name}.json").read_text())

    def test_inventory_and_review(self):
        self.run_audit("first")
        self.run_audit("repeat")
        for report in (self.root / "first").glob("*.json"):
            self.assertEqual(report.read_bytes(), (self.root / "repeat" / report.name).read_bytes())

        english = {r["english_id"]: r for r in self.read("first", "english")}
        german = {r["key"]: r for r in self.read("first", "german")}
        malediction = "Malediction (Test Printing)"
        self.assertEqual(english["ref/mal"]["candidates"],
                         {"Malediction": "exact", malediction: "without_qualifier"})
        self.assertEqual(english["ref/mal"]["status"], "ambiguous_mapping")
        self.assertEqual(german["Malediction"]["baseline"], "ambiguous_exact")
        summary = self.read("first", "summary")["dedicated_base_comparison"]["spell"]
        self.assertEqual(summary["base_titles_without_key"], 1)
        self.assertEqual(summary["keys_without_base_title"], 1)
        self.assertEqual(summary["unique_titles"], 4)
        self.assertEqual(english["ref/lens"]["candidates"], {"Shifting Lens": "reordered"})
        self.assertEqual(english["ref/feat1"]["status"], "ambiguous_mapping")
        self.assertEqual(german["Thread Sense"]["candidates"], {"ref/feat1": "exact", "ref/feat2": "exact"})
        self.assertEqual(english["ref/elsewhere"]["elsewhere"], ["pf1.class-abilities.paint"])
        self.assertEqual(german["Painted Knuckles"]["status"], "excluded_out_of_scope")
        self.assertTrue(english["ref/missing"]["missing_translation"])
        self.assertEqual(german["Orphaned Glass"]["base_status"], "no_exact_foundry_title")
        self.assertEqual(german["Orphaned Glass"]["missing_fields"], ["description"])
        self.assertEqual(german["Shifting Lens"]["references"][0]["status"], "unmapped_target")
        self.assertIn("ref/absent", {r["english_id"] for r in self.read("first", "dprd-study")})

        mapping = {
            "english_id": "ref/mal", "pack": "pf1.spells", "key": malediction,
            "record": "pf1.spells.mal", "evidence": "The synthetic printing has the same rule.",
            "english_sha256": english["ref/mal"]["english_sha256"],
            "translation_sha256": german[malediction]["translation_sha256"],
        }
        overrides = {"mappings": [mapping], "exclusions": [
            {"english_id": "ref/feat2", "evidence": "Synthetic alternate variant."},
        ]}
        self.run_audit("reviewed", overrides)
        english = {r["english_id"]: r for r in self.read("reviewed", "english")}
        german = {r["key"]: r for r in self.read("reviewed", "german")}
        self.assertEqual(english["ref/mal"]["reviewed"], [mapping])
        self.assertEqual(english["ref/feat2"]["status"], "excluded")
        self.assertEqual(german["Shifting Lens"]["references"][0]["english_id"], "ref/mal")
        mapping["translation_sha256"] = "stale"
        stale = self.run_audit("stale", overrides, check=False)
        self.assertEqual(stale.returncode, 1)
        self.assertIn("stale reviewed mapping", stale.stderr)


if __name__ == "__main__":
    unittest.main()
