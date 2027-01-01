#!/usr/bin/env python3
"""Test the changelog check without Git or GitHub."""
from contextlib import redirect_stderr, redirect_stdout
import importlib.util
import io
import json
from pathlib import Path
import subprocess
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location('check_changelog', Path(__file__).with_name('check-changelog.py'))
check = importlib.util.module_from_spec(spec)
spec.loader.exec_module(check)

APP = 'crates/web/src/app.rs'
OPEN = '''
[[release]]
version = "1.1.0"
corpus = "v0.1.86"
app = ["First.", "Second."]
library = []
'''
RELEASED = '''
[[release]]
version = "1.0.0"
date = "2026-12-23"
corpus = "v0.1.86"
app = ["The first release."]
library = ["A rule."]
'''
BASE = OPEN + RELEASED


class ChangelogTests(unittest.TestCase):
    def invoke(self, paths, *, old=BASE, new=BASE, body='', pr=7, tags=('v1.0.0',),
               at_tag=None, gh_fails=False):
        """Run the check. Returns its exit code; `self.output` is what it said. `at_tag` is the
        changelog at each tag; None means that the tagged commit has none."""
        self.calls = []

        def run(*args):
            self.calls.append(args)
            if args[:2] == ('git', 'merge-base'):
                return 'BASE\n'
            if args[:2] == ('git', 'diff'):
                return ''.join(f'{p}\0' for p in paths)
            if args[:2] == ('git', 'show'):
                return {'BASE': old, 'HEAD': new, 'COMMIT': at_tag}[args[2].split(':')[0]]
            if args[:2] == ('git', 'ls-remote'):
                self.assertEqual(args[4:], ('refs/tags/v*', 'refs/tags/library-v*'))
                return ''.join(f'TAG\trefs/tags/{t}\nCOMMIT\trefs/tags/{t}^{{}}\n' for t in tags)
            if args[:2] == ('git', 'fetch'):
                self.assertEqual(args[-1], 'COMMIT')
                return ''
            if args[:2] == ('git', 'ls-tree'):
                return '' if at_tag is None else check.CHANGELOG + '\n'
            if args[:2] == ('gh', 'api'):
                if gh_fails:
                    raise subprocess.CalledProcessError(1, args)
                self.assertEqual(args[2], f'repos/phynics/cast-iron/pulls/{pr}')
                return json.dumps({'body': body})
            raise AssertionError(args)

        out = io.StringIO()
        argv = ['check-changelog.py'] + (['--pr', str(pr)] if pr else [])
        with patch('sys.argv', argv), patch.object(check, 'run', side_effect=run), \
                redirect_stderr(out), redirect_stdout(out):
            try:
                check.main()
                code = 0
            except SystemExit as stop:
                code = stop.code
        self.output = out.getvalue()
        return code

    def asked_github(self):
        return any(call[0] == 'gh' for call in self.calls)

    def test_a_change_without_a_note_or_the_sentence_fails(self):
        for path in (APP, 'web/sw.js', 'crates/content-compiler/src/lib.rs', 'crates/corpus/src/lib.rs',
                     'crates/schema/src/lib.rs', 'crates/search/src/lib.rs', 'crates/sort/src/lib.rs',
                     'crates/xtask/src/main.rs', 'Trunk.toml', 'sources/corpus.toml',
                     'sources/corpus-dates.tsv', 'sources/legacy-sections.json'):
            with self.subTest(path=path):
                self.assertEqual(self.invoke([path]), 1)
                self.assertIn(path, self.output)
                self.assertIn('gh run rerun', self.output)

    def test_other_files_need_nothing_and_do_not_ask_github(self):
        paths = ['docs/releasing.md', 'Cargo.toml', 'Cargo.lock', 'sources/size-budget.toml',
                 'crates/search/tests/golden/canonical-top50.txt', 'tests/e2e/tests/web/a.spec.ts',
                 '.github/workflows/ci.yml']
        self.assertEqual(self.invoke(paths), 0)
        self.assertFalse(self.asked_github())

    def test_an_added_changed_or_removed_note_is_enough(self):
        for new in (BASE.replace('"Second."', '"Second.", "Third."'),
                    BASE.replace('Second.', 'Second, better.'),
                    BASE.replace(', "Second."', ''),
                    BASE.replace('library = []', 'library = ["A new rule."]', 1)):
            with self.subTest(new=new):
                self.assertEqual(self.invoke([APP, check.CHANGELOG], new=new), 0)
                self.assertFalse(self.asked_github())

    def test_order_date_version_and_comments_are_not_a_note(self):
        for new in (BASE.replace('"First.", "Second."', '"Second.", "First."'),
                    BASE.replace('version = "1.1.0"', 'version = "1.1.0"\ndate = "2026-12-30"'),
                    BASE.replace('1.1.0', '1.2.0'),
                    '# Text\n' + BASE):
            with self.subTest(new=new):
                self.assertEqual(self.invoke([APP, check.CHANGELOG], new=new), 1)

    def test_a_new_block_after_a_release_counts(self):
        self.assertEqual(self.invoke([APP], old=RELEASED, new=BASE), 0)
        self.assertEqual(self.invoke([APP], old=RELEASED, new=RELEASED), 1)
        self.assertIn('raise the version', self.output)

    def test_an_urgent_fix_adds_its_block_below_the_open_one(self):
        fix = '[[release]]\nversion = "1.0.1"\ncorpus = "v0.1.86"\napp = ["A fix."]\nlibrary = []\n'
        self.assertEqual(self.invoke([APP], new=OPEN + fix + RELEASED), 0)

    def test_the_sentence_is_enough_however_it_is_marked_up(self):
        for body in ('Reader change: none', 'Text.\r\n\r\nReader change: none. Tests only.\r\n',
                     '**Reader change: none.** A refactoring.', '- reader change: None, only names',
                     '`Reader change: none` because', '**Reader change:** none', 'Reader change: none  ',
                     'Reader change: none (tests only)', 'Reader change: none - tests only',
                     'Reader change: none because only tests change', '_Reader change: none._',
                     '__Reader change:__ none', 'Reader change: _none_',
                     'Strips the `<!--` marker.\n\nReader change: none. Tests only.'):
            with self.subTest(body=body):
                self.assertEqual(self.invoke([APP], body=body), 0)

    def test_text_about_the_sentence_is_not_the_sentence(self):
        template = (Path(__file__).parents[1] / '.github/pull_request_template.md').read_text()
        for body in ('', None, 'Say Reader change: none when there is none.', 'Reader change: nonexistent',
                     'Reader change: none-existent rows are hidden',
                     'Reader change:\n\nNone of the lists jump any more.', 'Reader change:\r\n\r\nNone.',
                     'Reader change: none of the pages lose the place now',
                     'Reader change: the list opens faster', '<!--\nReader change: none\n-->',
                     '<!--\nReader change: none', template):
            with self.subTest(body=body):
                self.assertEqual(self.invoke([APP], body=body), 1)

    def test_shell_text_in_a_description_is_only_text(self):
        self.assertEqual(self.invoke([APP], body='$(touch x); `id`\n"; exit 0 #'), 1)

    def test_a_released_block_does_not_change(self):
        for new in (BASE.replace('A rule.', 'Another rule.'), BASE.replace('2026-12-23', '2026-12-24'), OPEN):
            with self.subTest(new=new):
                # Also when no shipped file changed, and whatever the description says.
                self.assertEqual(self.invoke([check.CHANGELOG], new=new, body='Reader change: none'), 1)
                self.assertIn('v1.0.0 is released', self.output)

    def test_a_released_block_can_go_back_to_its_text_at_the_tag(self):
        wrong = BASE.replace('"A rule."', '"A rule.", "Late."')
        self.assertEqual(self.invoke([check.CHANGELOG], old=wrong, new=BASE, at_tag=BASE), 0)
        # Not to any other text, and a block cannot go away.
        for new in (BASE.replace('A rule.', 'Another rule.'), OPEN):
            with self.subTest(new=new):
                self.assertEqual(self.invoke([check.CHANGELOG], old=wrong, new=new, at_tag=BASE), 1)
        # The first release has no changelog at its tag, so nothing proves a way back.
        for new in (BASE, OPEN):
            with self.subTest(new=new, at_tag=None):
                self.assertEqual(self.invoke([check.CHANGELOG], old=wrong, new=new), 1)

    def test_a_version_on_release_without_a_tag_can_still_change(self):
        # Its live checks can fail; the replacement keeps the number and adds its note to the block.
        dated = BASE.replace('version = "1.1.0"', 'version = "1.1.0"\ndate = "2026-12-30"')
        self.assertEqual(self.invoke([APP], old=dated, new=dated.replace('"Second."', '"Second.", "A fix."')), 0)

    def test_a_library_block_without_its_tag_is_open(self):
        library = '[[release]]\ndate = "2027-01-09"\ncorpus = "v0.1.88"\nlibrary = ["A newer rule."]\n'
        pin = 'sources/corpus.toml'
        self.assertEqual(self.invoke([pin], old=RELEASED, new=library + RELEASED), 0)
        # A new date alone is not a note, and a note more is one.
        self.assertEqual(self.invoke([pin], old=library + RELEASED,
                                     new=library.replace('01-09', '01-10') + RELEASED), 1)
        self.assertIn('library release block', self.output)
        self.assertEqual(self.invoke([pin], old=library + RELEASED,
                                     new=library.replace('"A newer rule."', '"A newer rule.", "More."') + RELEASED), 0)

    def test_a_released_library_block_does_not_change(self):
        library = '[[release]]\ndate = "2027-01-09"\ncorpus = "v0.1.88"\nlibrary = ["A newer rule."]\n'
        tags = ('v1.0.0', 'library-v0.1.88')
        old = library + RELEASED
        for new in (old.replace('A newer rule.', 'Another rule.'), RELEASED,
                    old.replace('v0.1.88', 'v0.1.89')):
            with self.subTest(new=new):
                self.assertEqual(self.invoke([check.CHANGELOG], old=old, new=new, tags=tags, at_tag=old,
                                             body='Reader change: none'), 1)
                self.assertIn('library-v0.1.88 is released', self.output)
        # The way back to the text at the tag.
        wrong = old.replace('A newer rule.', 'Another rule.')
        self.assertEqual(self.invoke([check.CHANGELOG], old=wrong, new=old, tags=tags, at_tag=old), 0)
        # Its note no longer counts as the line of a change.
        self.assertEqual(self.invoke([APP], old=old, new=old, tags=tags), 1)

    def test_a_note_in_a_released_block_is_not_the_line(self):
        new = BASE.replace('"A rule."', '"A rule.", "More."')
        self.assertEqual(self.invoke([APP], new=new), 1)
        self.assertIn('v1.0.0 is released', self.output)
        self.assertIn('but no note', self.output)

    def test_without_a_pull_request_the_missing_line_is_named(self):
        self.assertEqual(self.invoke([APP], pr=None), 1)
        self.assertFalse(self.asked_github())

    def test_no_answer_from_github_is_not_a_pass(self):
        with self.assertRaises(subprocess.CalledProcessError):
            self.invoke([APP], body='Reader change: none', gh_fails=True)
        self.assertEqual(self.calls[-1][:2], ('gh', 'api'))

    def test_a_failed_command_is_not_a_pass(self):
        failure = subprocess.CalledProcessError(128, ['git'])
        with patch('sys.argv', ['check-changelog.py']), patch.object(check, 'run', side_effect=failure), \
                self.assertRaises(subprocess.CalledProcessError):
            check.main()


if __name__ == '__main__':
    unittest.main()
