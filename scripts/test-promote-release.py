#!/usr/bin/env python3
"""Exercise promotion failures without writing remote refs."""
from contextlib import redirect_stderr
import importlib.util
import io
import json
from pathlib import Path
import subprocess
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location('promote_release', Path(__file__).with_name('promote-release.py'))
promote = importlib.util.module_from_spec(spec)
spec.loader.exec_module(promote)
SHA = 'd48eaa3c8dce901b80a777600ae09238647c41cd'
CHANGELOG = '''
[[release]]
version = "1.2.0"
date = "2027-01-05"
corpus = "v0.1.90"
app = ["A note."]
library = []
'''


class PromotionTests(unittest.TestCase):
    def invoke(self, *, push=False, conclusion='success', failed_ancestor=None,
               remote='git@github.com:phynics/cast-iron.git', sha=SHA, ci_sha=SHA,
               version='1.2.0', changelog=CHANGELOG, tags=()):
        files = {
            'Cargo.toml': f'[workspace.package]\nversion = "{version}"\n',
            'sources/changelog.toml': changelog,
            'sources/corpus.toml': 'tag = "v0.1.90"\n',
        }
        self.message = io.StringIO()

        def output(*args):
            if args[:2] == ('git', 'show'):
                commit, path = args[2].split(':')
                self.assertEqual(commit, sha)
                return files[path]
            if args[:4] == ('git', 'ls-remote', '--tags', 'origin'):
                return ''.join(f'{SHA}\t{ref}' for ref in args[4:] if ref in tags)
            if args[:4] == ('git', 'remote', 'get-url', '--push'):
                return remote
            if args[:3] == ('gh', 'run', 'list'):
                return json.dumps([{'headSha': ci_sha, 'conclusion': conclusion, 'url': 'CI URL'}])
            return ''

        def execute(args, **kwargs):
            if args[:3] == ['git', 'merge-base', '--is-ancestor'] and args[3] == failed_ancestor:
                raise subprocess.CalledProcessError(1, args)
            return subprocess.CompletedProcess(args, 0)

        argv = ['promote-release.py', sha] + (['--push'] if push else [])
        with patch('sys.argv', argv), patch.object(promote, 'run', side_effect=output), \
                patch.object(promote.subprocess, 'run', side_effect=execute) as commands, \
                patch('builtins.print'), redirect_stderr(self.message):
            try:
                promote.main()
            finally:
                self.commands = [call.args[0] for call in commands.call_args_list]

    def assert_no_push(self):
        self.assertFalse(any(c[:2] == ['git', 'push'] for c in self.commands))

    def test_preview_never_pushes(self):
        self.invoke()
        self.assert_no_push()

    def test_push_uses_exact_sha_without_force(self):
        self.invoke(push=True)
        self.assertEqual(self.commands[-1], ['git', 'push', 'origin', f'{SHA}:refs/heads/release'])
        self.assertEqual(self.commands[:2], [
            ['git', 'merge-base', '--is-ancestor', SHA, 'origin/main'],
            ['git', 'merge-base', '--is-ancestor', 'origin/release', SHA],
        ])

    def test_non_ancestor_stops_before_push(self):
        with self.assertRaises(subprocess.CalledProcessError):
            self.invoke(push=True, failed_ancestor=SHA)
        self.assert_no_push()

    def test_divergent_release_stops_before_push(self):
        with self.assertRaises(subprocess.CalledProcessError):
            self.invoke(push=True, failed_ancestor='origin/release')
        self.assert_no_push()

    def test_failed_or_pending_ci_stops_before_push(self):
        for conclusion in ('failure', ''):
            with self.subTest(conclusion=conclusion), self.assertRaises(SystemExit):
                self.invoke(push=True, conclusion=conclusion)
            self.assert_no_push()

    def test_ci_must_match_exact_commit(self):
        with self.assertRaises(SystemExit):
            self.invoke(push=True, ci_sha='a' * 40)
        self.assert_no_push()

    def test_wrong_remote_stops_before_push(self):
        with self.assertRaises(SystemExit):
            self.invoke(push=True, remote='git@github.com:other/repo.git')
        self.assert_no_push()

    def test_moving_ref_stops_before_push(self):
        with self.assertRaises(SystemExit):
            self.invoke(push=True, sha='main')
        self.assert_no_push()

    def refuse(self, reason, **release):
        with self.assertRaises(SystemExit):
            self.invoke(push=True, **release)
        self.assertIn(reason, self.message.getvalue())
        self.assert_no_push()

    def test_a_released_version_stops_before_push(self):
        self.refuse('v1.2.0 is already released', tags=['refs/tags/v1.2.0'])
        # The tag of another release is no obstacle.
        self.invoke(push=True, tags=['refs/tags/v1.1.0'])

    def test_a_version_without_its_own_block_stops_before_push(self):
        self.refuse('starts with 1.2.0, not with 1.3.0', version='1.3.0')

    def test_a_block_without_a_date_stops_before_push(self):
        self.refuse('has no date', changelog=CHANGELOG.replace('date = "2027-01-05"\n', ''))

    def test_a_block_without_notes_stops_before_push(self):
        self.refuse('has no notes', changelog=CHANGELOG.replace('"A note."', ''))
        # Library notes alone are enough: a release can change only the rules.
        self.invoke(push=True, changelog=CHANGELOG.replace('"A note."', '')
                    .replace('library = []', 'library = ["A rule."]'))

    def test_a_block_for_another_corpus_stops_before_push(self):
        self.refuse('names corpus v0.1.89, but sources/corpus.toml pins v0.1.90',
                    changelog=CHANGELOG.replace('v0.1.90', 'v0.1.89'))


if __name__ == '__main__':
    unittest.main()
