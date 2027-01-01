"""Original synthetic snapshots for the German spell review worksheet."""

import hashlib
import json
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import unittest
import zipfile


SCRIPT = Path(__file__).with_name("foundry-spell-review-nested.py")
FIXTURES = runpy.run_path(str(Path(__file__).with_name("test-foundry-german-nested.py")))


class SpellReviewTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        entry, archive, record = (FIXTURES[name] for name in ("entry", "archive", "record"))
        files = {
            f"entries/spell/{identity}.md": entry(f"ref/{identity}", title, "spell")
            for identity, title in (
                ("first", "Thread Lantern I"), ("second", "Thread Lantern II"),
                ("exact", "Pocket Moon"), ("reordered", "Lens, Shifting"),
                ("collision", "Folding Bell"), ("other", "Folding Bell"),
                ("missing", "Unlit Chime"), ("orphan", "Spun Glass"),
            )
        }
        files["entries/spell/exact.md"] = files["entries/spell/exact.md"].removesuffix("+++\n") + (
            '[[sources]]\npublication = "example-book"\npage = 42\n+++\n'
        )
        files["entries/spell/second.md"] = files["entries/spell/second.md"].removesuffix("+++\n") + (
            'relations = [{ kind = "variant", target = "ref/first" }]\n+++\n'
        )
        files["publications.toml"] = '[[publication]]\nid = "example-book"\ntitle = "Field Notes"\nprinting = 3\n'
        archive(self.root / "english.tgz", "english", files)
        tree = "".join(f"{hashlib.sha256(value.encode()).hexdigest()}  {name}\n"
                       for name, value in sorted(files.items()))
        (self.root / "pin.toml").write_text(f'tree_sha256 = "{hashlib.sha256(tree.encode()).hexdigest()}"\n')
        titles = {"group": "Thread Lantern", "moon": "Pocket Moon", "lens": "Shifting Lens", "bell": "Folding Bell"}
        archive(self.root / "base.tgz", "system", {
            **{f"packs/spells/{key}.yaml": record(key, title, "spell") for key, title in titles.items()},
            "packs/feats/bobbin.yaml": record("bobbin", "Singing Bobbin", "feat"),
        })
        with zipfile.ZipFile(self.root / "german.zip", "w") as bundle:
            bundle.writestr("module.json", '{"version":"11.5.2"}')
            bundle.writestr("translations/pf1.spells.json", json.dumps({
                "entries": {title: {"name": "Ein Beispiel"} for title in [*titles.values(), "Spun Glass"]},
            }))
            bundle.writestr("translations/pf1.feats.json", '{"entries":{}}')

    def run_review(self, output, decisions=None, *, check=True):
        command = [
            sys.executable, str(SCRIPT), "--batch-size", "2", "--corpus", str(self.root / "english.tgz"),
            "--base", str(self.root / "base.tgz"), "--german", str(self.root / "german.zip"),
            "--pin", str(self.root / "pin.toml"), "--output", str(self.root / output),
        ]
        if decisions is not None:
            path = self.root / "decisions.json"
            path.write_text(json.dumps(decisions))
            command.extend(["--decisions", str(path)])
        return subprocess.run(command, check=check, capture_output=True, text=True)

    def read(self, output, name):
        return json.loads((self.root / output / name).read_text())

    def rows(self, output):
        return {row["english_id"]: row
                for path in sorted((self.root / output).glob("batch-*.json"))
                for row in json.loads(path.read_text())}

    def test_all_spells_and_repeatable_batches(self):
        for output in ("a", "b"):
            self.run_review(output)
        contents = [{path.name: path.read_bytes() for path in (self.root / output).iterdir()}
                    for output in ("a", "b")]
        self.assertEqual(*contents)
        rows = self.rows("a")
        self.assertEqual(len(rows), 8)
        self.assertEqual(list(rows), sorted(rows))
        self.assertEqual({row["decision_status"] for row in rows.values()}, {"pending"})
        self.assertEqual(self.read("a", "summary.json")["candidate_statuses"],
                         {"unique_exact": 1, "reordered": 1, "ambiguous": 2, "unresolved": 4})
        self.assertNotIn("validated-overrides.json", contents[0])
        self.assertEqual(rows["ref/exact"]["books"], [{
            "book": "example-book", "title": "Field Notes", "printing": 3,
            "citations": [{"publication": "example-book", "page": 42}],
        }])
        self.assertEqual(rows["ref/first"]["variant_ids"], ["ref/second"])
        self.assertEqual(rows["ref/second"]["variant_ids"], ["ref/first"])
        self.assertEqual(rows["ref/collision"]["candidates"][0]["exact_english_ids"],
                         ["ref/collision", "ref/other"])

    def test_explicit_grouped_review_and_exclusions(self):
        self.run_review("first")
        rows = self.rows("first")
        decisions = self.read("first", "decisions-template.json")
        for identity in ("ref/second", "ref/first"):
            row = rows[identity]
            source = row["candidates"][0]
            decisions["mappings"].append({
                "english_id": identity, "pack": source["pack"], "key": source["key"],
                "record": source["dedicated_records"][0]["record"], "english_sha256": row["english_sha256"],
                "translation_sha256": source["translation_sha256"],
                "evidence": "Field Notes printing 3 treats both numbered variants together.",
            })
        decisions["exclusions"] = [
            {"english_id": "ref/missing", "evidence": "No corresponding original example."},
            {"pack": "pf1.spells", "key": "Spun Glass", "evidence": "No dedicated item."},
        ]
        self.run_review("reviewed", decisions)
        rows = self.rows("reviewed")
        self.assertEqual(rows["ref/first"]["decision_status"], "reviewed")
        self.assertEqual(rows["ref/second"]["reviewed"][0]["english_ids_for_record"], ["ref/first", "ref/second"])
        self.assertEqual(rows["ref/missing"]["decision_status"], "excluded")
        self.assertEqual(rows["ref/orphan"]["decision_status"], "pending")
        self.assertTrue(rows["ref/orphan"]["candidates"][0]["exclusion"])
        exported = self.read("reviewed", "validated-overrides.json")
        self.assertEqual(exported["mappings"], list(reversed(decisions["mappings"])))
        self.assertCountEqual(exported["exclusions"], decisions["exclusions"])

        decisions["exclusions"].append({"english_id": "ref/first", "evidence": "Conflicts with mapping."})
        result = self.run_review("conflict", decisions, check=False)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("invalid English exclusion", result.stderr)

        decisions["exclusions"].pop()
        decisions["mappings"][0]["translation_sha256"] = "0" * 64
        result = self.run_review("stale-digest", decisions, check=False)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("invalid or stale reviewed mapping", result.stderr)
        self.assertFalse((self.root / "stale-digest").exists())

    def test_snapshot_change_invalidates_exclusion_only_file(self):
        self.run_review("first")
        decisions = self.read("first", "decisions-template.json")
        decisions["exclusions"] = [{"english_id": "ref/missing", "evidence": "A local decision."}]
        with zipfile.ZipFile(self.root / "german.zip", "a") as bundle:
            bundle.writestr("README.txt", "Different archive, same module version.")
        result = self.run_review("stale-input", decisions, check=False)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("stale decision file", result.stderr)
        self.assertFalse((self.root / "stale-input").exists())


if __name__ == "__main__":
    unittest.main()
