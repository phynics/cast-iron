"""Synthetic local PRD snapshots."""
import json
from pathlib import Path
import runpy
import sqlite3
import tempfile
import unittest

M = runpy.run_path(str(Path(__file__).with_name("german-library-nested.py")))


def page(content):
    return ('<title>Test</title><article id="page-show"><section id="section-content">'
            + content + '</section></article>').encode()


class Library(unittest.TestCase):
    def setUp(self):
        self.db = sqlite3.connect(":memory:")
        self.addCleanup(self.db.close)
        self.db.executescript(M["SCHEMA"])
        self.row = dict(path="/Book/Rule", observed="2027-01-02")

    def add(self, text):
        raw = page(text)
        M["insert_page"](self.db, self.row | dict(sha256=M["sha"](raw)), raw, 1)

    def test_ordered_includes_and_destinations(self):
        self.add('<nav>Menu</nav><script>skip()</script><!--include--><h3 id="h4-1">Test</h3>'
                 '<table><tr><td colspan="2"><a href="/Book/Other#note">Übung</a></td></tr></table>'
                 '<!--/include--><h3 id="h4-1">Again</h3><a href="https://example.org/B">Label</a>')
        text, data = self.db.execute("SELECT text,structure FROM page").fetchone()
        self.assertEqual(text, "Test Übung Again Label")
        self.assertIn(["td", {"colspan": "2"}], json.loads(data))
        self.assertEqual(self.db.execute("SELECT prd_id FROM marker").fetchall(), [(4,), (4,)])
        self.assertEqual(self.db.execute("SELECT * FROM frontier").fetchall(), [("/Book/Other",)])
        self.assertEqual(self.db.execute("SELECT fragment FROM reference WHERE destination IS NOT NULL").fetchone(),
                         ("note",))

    def test_whitespace_and_wrapped_dice(self):
        self.add('<p>1<em>W</em>6<br><b>A</b> <i>B</i></p><p>End</p>')
        text, data = self.db.execute("SELECT text,structure FROM page").fetchone()
        self.assertEqual(text, "1W6 A B End")
        self.assertIn(["text", " "], json.loads(data))

    def test_multiple_english_sections(self):
        self.add("Rule")
        mappings = [dict(locator="https://prd.5footstep.de/Book/Rule#" + anchor,
                         snapshot_sha256="abc", english_section=key, status="section-lead")
                    for anchor, key in (("h1-1", "first"), ("h1-2", "second"))]
        inventory = dict(english={"ref/rule/a": dict(english_sha256="eng", mappings=mappings)})
        M["chapter_links"](self.db, inventory, inventory, {"/Book/Rule": dict(sha256="abc")})
        self.assertEqual(self.db.execute("SELECT fragment,english_section FROM chapter_map ORDER BY fragment").fetchall(),
                         [("h1-1", "first"), ("h1-2", "second")])

    def test_missing_is_not_content(self):
        self.add('<div class="msg notice">Diese Seite existiert nicht. </div>')
        self.assertEqual(self.db.execute("SELECT status,text FROM page").fetchone(), ("missing", None))

    def test_changed_page_or_incomplete_receipt(self):
        with self.assertRaises(ValueError):
            M["insert_page"](self.db, self.row | dict(sha256="stale"), page("test"), 1)
        with tempfile.TemporaryDirectory() as tmp:
            manifest = Path(tmp) / "manifest.json"
            manifest.write_text("[]")
            with self.assertRaises(ValueError):
                M["load_pages"](self.db, manifest, {"/Book/Rule": {"status": "link-only"}})
            manifest.write_text(json.dumps([self.row | dict(status="http-404")]))
            M["load_pages"](self.db, manifest, {"/Book/Rule": {"status": "link-only"}})
            self.assertEqual(self.db.execute("SELECT status FROM page").fetchone(), ("http-404",))

    def test_secondary_text_never_creates_a_translation(self):
        rows = {("spell", 7): dict(title="Test", digest="abc")}
        spell = dict(id=7, name="Test", url="https://prd.5footstep.de/Rule", text="Text")
        M["spell_copies"](self.db, dict(anzahl=1, zauber=[spell]), rows)
        self.assertEqual(self.db.execute("SELECT text FROM spell_copy").fetchone(), ("Text",))
        self.assertFalse(self.db.execute("SELECT * FROM identity_map").fetchall())
        with self.assertRaises(ValueError):
            M["spell_copies"](self.db, dict(anzahl=1, zauber=[spell | dict(name="Other")]), rows)

    def test_path_scope(self):
        for href in ("//other.host/Page", "/Page/_edit", "/Page/%5Fedit", "/Users/Test", "/Page?file=x", "/Book/%2e%2e/Other"):
            self.assertIsNone(M["local_path"](href))
        self.assertEqual(M["local_path"]("http://prd.5footstep.de/B%C3%A4nde#note"), "/Bände")


if __name__ == "__main__":
    unittest.main()
