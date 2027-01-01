"""Original fixtures for the local translation review workbench."""

import json
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import unittest

SCRIPT = Path(__file__).with_name("german-review-nested.py")
WORKBENCH = runpy.run_path(str(SCRIPT))


class WorkbenchTest(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        self.tree = self.root / "editable"
        (self.tree / "records").mkdir(parents=True)
        self.record = self.tree / "records/bell.translation"
        (self.tree / "pack.toml").write_text(
            'format_version = 1\nlocale = "de"\nrevision = "1"\n[notices]\noriginal = "Fixture"\n')
        self.english = {
            "entry": {"id": "ref/bell", "title": "Handbell", "source_ids": ["core-rulebook", "extras"],
                      "kind": "feat", "fields": {"kind": "feat", "benefit": "Ring 2 times."},
                      "body": [
                          {"t": "paragraph", "content": [{"t": "text", "v": "Ring 1d6 times."}]},
                          {"t": "heading", "content": [{"t": "text", "v": "Tones"}]},
                          {"t": "list", "items": [[{"t": "heading", "content": [{"t": "text", "v": "High"}]}]]},
                      ]},
            "english_sha256": "a" * 64,
            "headings": [["tones", 1], ["high", None]],
        }
        self.context = self.root / "context.jsonl"
        self.write_context()
        self.meta = dict(target="ref/bell", source_locator="fixture/bell", source_revision="1",
                         edition="fixture", rights_basis="original", notice="original",
                         review="provisional", english_sha256="a" * 64)
        self.content = {"title": "Handschelle", "display": {"benefit": "3-mal läuten."}}
        self.write_record()

    def write_context(self):
        header = {"base": {}, "corpus_tag": "fixture"}
        self.context.write_text(json.dumps(header) + "\n" + json.dumps(self.english) + "\n")

    def write_record(self):
        header = "".join(f"{key} = {json.dumps(value)}\n" for key, value in self.meta.items())
        self.record.write_text(f"+++\n{header}+++\n" + json.dumps(self.content))

    def cli(self, *args, error=None):
        result = subprocess.run([sys.executable, SCRIPT, "--tree", self.tree, "--context", self.context,
                                 *args], capture_output=True, text=True)
        if error:
            self.assertNotEqual(result.returncode, 0)
            self.assertIn(error, result.stderr)
        else:
            self.assertEqual(result.returncode, 0, result.stderr)

    def export(self):
        path = self.root / "batch.json"
        self.cli("export", "--output", path)
        return path, json.loads(path.read_text())

    def test_coverage_and_glossary(self):
        path = self.root / "report.json"
        self.cli("report", "--book", "all", "--output", path)
        result = json.loads(path.read_text())
        self.assertEqual({row["book"] for row in result["coverage"]}, {"core-rulebook", "extras"})
        self.assertEqual({tuple(row["field"]) for row in result["queue"]},
                         {("body",), ("sections", "tones", "title"), ("sections", "high", "title")})
        glossary = self.root / "terms.json"
        glossary.write_text(json.dumps({"Handbell": "Handglocke"}))
        path = self.root / "batch.json"
        self.cli("export", "--glossary", glossary, "--output", path)
        batch = json.loads(path.read_text())
        rows = {tuple(row["field"]): row for row in batch["rows"]}
        self.assertIn("numbers or dice differ", rows["display", "benefit"]["diagnostics"])
        self.assertIn("terminology", rows["title",]["diagnostics"][0])

    def test_explicit_decisions_and_invalidations(self):
        path, batch = self.export()
        output = self.root / "decisions.json"
        self.cli("decide", "--batch", path, "--output", output, error="no explicit actions")
        for row in batch["rows"]:
            if row["status"] == "ready":
                row.update(decision="approve" if row["field"] == ["title"] else "reject", note="Compared fixture")
        path.write_text(json.dumps(batch))
        self.cli("decide", "--batch", path, "--output", output)
        decisions = json.loads(output.read_text())["decisions"]
        self.assertEqual([row["decision"] for row in decisions], ["reject", "approve"])
        self.assertEqual(set(decisions[0]), set(WORKBENCH["BINDING"]) | {"decision", "note"})
        trial = self.root / "trial.json"

        self.content["title"] = "Andere Glocke"
        self.write_record()
        self.cli("decide", "--batch", path, "--output", trial, error="stale or unknown")
        self.content["title"] = "Handschelle"
        self.meta["edition"] = "next"
        self.write_record()
        self.cli("decide", "--batch", path, "--output", trial, error="stale or unknown")
        self.meta["edition"] = "fixture"
        self.write_record()
        self.english["english_sha256"] = "b" * 64
        self.write_context()
        self.cli("decide", "--batch", path, "--output", trial, error="stale or unknown")
        self.assertFalse(trial.exists())

    def test_corrections_require_fresh_review_and_preserve_provenance(self):
        path, batch = self.export()
        title = next(row for row in batch["rows"] if row["field"] == ["title"])
        title["replacement"] = "Handglocke"
        missing = next(row for row in batch["rows"] if row["field"] == ["sections", "tones", "title"])
        missing["replacement"] = "Töne"
        path.write_text(json.dumps(batch))
        output = self.root / "corrected"
        before = self.record.read_bytes()
        self.cli("correct", "--batch", path, "--output", output)
        pack, records = WORKBENCH["read_tree"](output)
        _, meta, content, _ = records["ref/bell"]
        self.assertEqual(meta, self.meta | {"review": "draft"})
        self.assertEqual(content, self.content | {"title": "Handglocke", "sections": {"tones": {"title": "Töne"}}})
        self.assertNotEqual(pack["revision"], "1")
        self.assertEqual(self.record.read_bytes(), before)
        title.update(decision="approve", note="Attempted approval while changing")
        path.write_text(json.dumps(batch))
        self.cli("decide", "--batch", path, "--output", self.root / "decision.json",
                 error="decision batch requires")

    def test_null_optional_fields_enter_missing_queue_and_accept_corrections(self):
        # A section can have replaceable prose and an optional null title or body.
        self.english["entry"]["body"][2] = {
            "t": "paragraph", "content": [{"t": "text", "v": "It rings."}]}
        self.english["headings"].pop()
        self.english["entry"]["body"].append({"t": "heading", "content": [{"t": "text", "v": "Echo"}]})
        self.english["entry"]["body"].append(
            {"t": "paragraph", "content": [{"t": "text", "v": "It echoes."}]})
        self.english["headings"].append(["echo", 3])
        self.write_context()
        body = [{"type": "paragraph", "content": [{"type": "text", "text": "Sie klingt."}]}]
        self.content.update(body=None, sections={
            "tones": {"title": None, "body": body},
            "echo": {"title": "Echo", "body": None},
        })
        self.write_record()
        report = self.root / "report.json"
        self.cli("report", "--output", report)
        queue = {tuple(row["field"]): row["status"] for row in json.loads(report.read_text())["queue"]}
        null_fields = {("body",), ("sections", "tones", "title"), ("sections", "echo", "body")}
        self.assertTrue(all(queue[field] == "missing" for field in null_fields))
        path, batch = self.export()
        for row in batch["rows"]:
            if tuple(row["field"]) in null_fields:
                self.assertIsNone(row["german"])
                self.assertEqual(row["status"], "missing")
                row["replacement"] = body if row["field"][-1] == "body" else "Töne"
        path.write_text(json.dumps(batch))
        output = self.root / "corrected"
        self.cli("correct", "--batch", path, "--output", output)
        _, records = WORKBENCH["read_tree"](output)
        self.assertEqual(records["ref/bell"][2], self.content | {
            "body": body,
            "sections": {"tones": {"title": "Töne", "body": body}, "echo": {"title": "Echo", "body": body}},
        })

    def test_html_keeps_source_content_inert(self):
        self.content["title"] = "</script><script>throw 1</script>"
        self.write_record()
        output = self.root / "review.html"
        self.cli("export", "--html", "--output", output)
        html = output.read_text()
        self.assertNotIn(self.content["title"], html)
        self.assertIn(r"\u003c/script>", html)
        self.assertIn("Download corrections", html)


if __name__ == "__main__":
    unittest.main()
