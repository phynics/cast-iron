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
JOBS = {'Rust checks': 'success', 'Content compiler': 'success', 'Build the site': 'success',
        'Size budget': 'success', 'Chromium shard 1/2 (required)': 'success', 'Chromium shard 2/2 (required)': 'success',
        # Informational: WebKit does not decide the result of a run.
        'WebKit shard 1/1 (informational)': 'failure'}
# What GitHub lists for a run that a pull request started.
PR_JOBS = {'Rust checks': 'success', 'Content compiler': 'skipped', 'Build the site': 'skipped',
           'Size budget': 'skipped', 'Chromium shard ${{ matrix.shard }}/4 (required)': 'skipped'}


RELEASED = '''
[[release]]
version = "1.1.0"
date = "2027-01-01"
corpus = "v0.1.89"
app = ["An older note."]
library = []
'''


class PromotionTests(unittest.TestCase):
    def invoke(self, *, push=False, conclusion='success', failed_ancestor=None,
               remote='git@github.com:phynics/cast-iron.git', sha=SHA, ci_sha=SHA,
               version='1.2.0', changelog=CHANGELOG, tags=(), at_tag=None, live='1.1.0', day='2027-01-05',
               jobs=JOBS, event='workflow_dispatch', branch='main', runs=None, options=(),
               workflow='  size:\n    name: Size budget\n'):
        files = {
            'Cargo.toml': f'[workspace.package]\nversion = "{version}"\n',
            'sources/changelog.toml': changelog,
            'sources/corpus.toml': 'tag = "v0.1.90"\n',
            '.github/workflows/ci.yml': workflow,
        }
        self.message = io.StringIO()
        found = [jobs] if runs is None else runs
        at_tag = at_tag or {}

        def output(*args):
            if args[:2] == ('git', 'show'):
                commit, path = args[2].split(':')
                if commit == 'origin/release':
                    self.assertEqual(path, 'Cargo.toml')
                    return f'[workspace.package]\nversion = "{live}"\n'
                if commit in at_tag:
                    self.assertEqual(path, 'sources/changelog.toml')
                    return at_tag[commit]
                self.assertEqual(commit, sha)
                return files[path]
            if args[:4] == ('git', 'ls-remote', '--tags', 'origin'):
                self.assertEqual(args[4:], ('refs/tags/v*',))
                # An annotated tag: the second line has the commit.
                return ''.join(f'TAG\t{ref}\nat {ref}\t{ref}^{{}}\n'.replace('at refs/tags/', 'at-')
                               for ref in tags).strip()
            if args[:3] == ('git', 'ls-tree', '--name-only'):
                return args[4] if args[3] in at_tag else ''
            if args[:4] == ('git', 'remote', 'get-url', '--push'):
                return remote
            if args == ('git', 'log', '-1', '--format=%cs', sha):
                return day
            if args[:3] == ('gh', 'run', 'list'):
                self.assertNotIn('--branch', args)
                self.assertEqual(args[args.index('--commit') + 1], sha)
                return json.dumps([{'databaseId': number, 'headSha': ci_sha, 'headBranch': branch,
                                    'event': event, 'conclusion': conclusion, 'url': f'CI URL {number}'}
                                   for number in range(len(found))])
            if args[:3] == ('gh', 'run', 'view'):
                return json.dumps({'jobs': [{'name': name, 'conclusion': result}
                                            for name, result in found[int(args[3])].items()]})
            return ''

        def execute(args, **kwargs):
            if args[:3] == ['git', 'merge-base', '--is-ancestor'] and args[3] == failed_ancestor:
                raise subprocess.CalledProcessError(1, args)
            return subprocess.CompletedProcess(args, 0)

        argv = ['promote-release.py', sha] + (['--push'] if push else []) + list(options)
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

    def test_a_released_block_that_changed_later_stops_before_push(self):
        tags = ['refs/tags/v1.0.0', 'refs/tags/v1.1.0']
        # v1.0.0 has no changelog at its tag.
        released = {'tags': tags, 'at_tag': {'at-v1.1.0': RELEASED}}
        self.invoke(push=True, changelog=CHANGELOG + RELEASED, **released)
        late = RELEASED.replace('"An older note."', '"An older note.", "Merged after the tag."')
        for name, older in (('a note more', late), ('no block', '')):
            with self.subTest(name):
                self.refuse('the block of 1.1.0 in sources/changelog.toml is not the one at the tag v1.1.0',
                            changelog=CHANGELOG + older, **released)

    def test_a_run_without_the_full_pipeline_stops_before_push(self):
        # Such a run is a success on GitHub.
        self.refuse('job "Content compiler" is skipped', jobs=PR_JOBS)
        self.refuse('no job "Chromium shard"', jobs={'Rust checks': 'success'})
        for name in ('Content compiler', 'Build the site', 'Size budget', 'Chromium shard 2/2 (required)'):
            for result in ('failure', 'cancelled', 'skipped', ''):
                with self.subTest(name=name, result=result):
                    self.refuse(f'job "{name}" is {result or "not finished"}', jobs={**JOBS, name: result})

    def test_a_run_in_which_only_the_size_job_failed_stops_before_push(self):
        # The browser jobs pass, but GitHub calls the run a failure.
        jobs = {**JOBS, 'Size budget': 'failure'}
        self.refuse('no green full CI run', jobs=jobs, conclusion='failure')
        # The job result alone refuses it too.
        self.refuse('job "Size budget" is failure', jobs=jobs)
        self.refuse('no job "Size budget"', jobs={name: result for name, result in JOBS.items()
                                                  if name != 'Size budget'})

    def test_a_commit_without_the_size_job_needs_none(self):
        # An urgent fix on a release from before the job: its site job checks the sizes.
        jobs = {name: result for name, result in JOBS.items() if name != 'Size budget'}
        self.invoke(push=True, jobs=jobs, workflow='  site:\n    name: Build the site\n')

    def test_a_pull_request_run_never_counts(self):
        # It tests the merge with main, whatever jobs it ran.
        self.refuse('no green full CI run', event='pull_request')

    def test_a_full_run_on_another_branch_counts(self):
        self.invoke(push=True, branch='fix/urgent')
        self.assertEqual(self.commands[-1], ['git', 'push', 'origin', f'{SHA}:refs/heads/release'])
        # The commit must still be part of main, and ahead of release.
        for missing in (SHA, 'origin/release'):
            with self.subTest(missing=missing), self.assertRaises(subprocess.CalledProcessError):
                self.invoke(push=True, branch='fix/urgent', failed_ancestor=missing)
            self.assert_no_push()

    def test_one_full_run_among_others_is_enough(self):
        self.invoke(push=True, runs=[PR_JOBS, JOBS])
        self.refuse('CI URL 1: job "Content compiler" is skipped', runs=[PR_JOBS, PR_JOBS])
        self.refuse('no green full CI run', runs=[])

    def test_a_date_that_is_not_the_day_of_the_commit_stops_before_push(self):
        self.refuse('has the date 2027-01-05, but Settings will show 2027-01-06', day='2027-01-06')
        # A date can also be written without quotation marks in TOML.
        self.invoke(push=True, changelog=CHANGELOG.replace('"2027-01-05"', '2027-01-05'))

    def test_the_version_on_release_needs_the_option(self):
        self.refuse('release already has version 1.2.0', live='1.2.0')
        self.invoke(push=True, live='1.2.0', options=['--replace-failed-release'])
        self.assertEqual(self.commands[-1], ['git', 'push', 'origin', f'{SHA}:refs/heads/release'])

    def test_the_option_does_not_open_a_released_version(self):
        self.refuse('v1.2.0 is already released', live='1.2.0', tags=['refs/tags/v1.2.0'],
                    options=['--replace-failed-release'])
        self.refuse('has no date', live='1.2.0', options=['--replace-failed-release'],
                    changelog=CHANGELOG.replace('date = "2027-01-05"\n', ''))


if __name__ == '__main__':
    unittest.main()
