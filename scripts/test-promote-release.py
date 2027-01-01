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
           'Size budget': 'skipped', 'Chromium shard ${{ matrix.shard }}/5 (required)': 'skipped'}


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
               workflow='  size:\n    name: Size budget\n', pin='v0.1.90', live_pin='v0.1.89',
               formats=(), tag_formats=(), live_changelog=CHANGELOG):
        def constants(changed):
            values = {'SCHEMA_VERSION': 11, 'INDEX_FORMAT_VERSION': 3, 'DB_VERSION': 1, **dict(changed)}
            return {path: '' if values[name] is None else f'/// Text.\npub const {name}: u32 = {values[name]};\n'
                    for name, path in promote.FORMATS}

        files = {
            'Cargo.toml': f'[workspace.package]\nversion = "{version}"\n',
            'sources/changelog.toml': changelog,
            'sources/corpus.toml': f'tag = "{pin}"\n',
            '.github/workflows/ci.yml': workflow,
            **constants(formats),
        }
        self.message, self.printed = io.StringIO(), []
        found = [jobs] if runs is None else runs
        at_tag = at_tag or {}

        def output(*args):
            if args[:2] == ('git', 'show'):
                commit, path = args[2].split(':')
                if commit == 'origin/release':
                    return {'Cargo.toml': f'[workspace.package]\nversion = "{live}"\n',
                            'sources/changelog.toml': live_changelog,
                            'sources/corpus.toml': f'tag = "{live_pin}"\n'}[path]
                if commit.startswith('at-'):
                    if path == 'sources/changelog.toml':
                        return at_tag[commit]
                    return constants(tag_formats)[path]
                self.assertEqual(commit, sha)
                return files[path]
            if args[:4] == ('git', 'ls-remote', '--tags', 'origin'):
                self.assertEqual(args[4:], ('refs/tags/v*', 'refs/tags/library-v*'))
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
                patch('builtins.print', side_effect=lambda *a, **_: self.printed.append(' '.join(map(str, a)))), \
                redirect_stderr(self.message):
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


LIBRARY = '''
[[release]]
date = "2027-01-09"
corpus = "v0.1.92"
library = ["A rule."]
'''
APP_RELEASE = '''
[[release]]
version = "1.2.0"
date = "2027-01-05"
corpus = "v0.1.90"
app = ["A note."]
library = []
'''


class LibraryReleaseTests(unittest.TestCase):
    """A new library under the app of v1.2.0, which is live with the corpus v0.1.90."""

    invoke = PromotionTests.invoke
    assert_no_push = PromotionTests.assert_no_push

    def release(self, **change):
        return {'changelog': LIBRARY + APP_RELEASE, 'tags': ['refs/tags/v1.2.0'],
                'at_tag': {'at-v1.2.0': APP_RELEASE}, 'live': '1.2.0', 'pin': 'v0.1.92',
                'live_pin': 'v0.1.90', 'live_changelog': APP_RELEASE, 'day': '2027-01-09', **change}

    def refuse(self, reason, **change):
        with self.assertRaises(SystemExit):
            self.invoke(push=True, **self.release(**change))
        self.assertIn(reason, self.message.getvalue())
        self.assert_no_push()

    def test_a_library_release_passes_and_pushes_the_commit(self):
        self.invoke(push=True, **self.release())
        self.assertEqual(self.commands[-1], ['git', 'push', 'origin', f'{SHA}:refs/heads/release'])
        self.assertIn('Library release: v0.1.92 under the app of v1.2.0', self.printed)

    def test_the_version_needs_its_tag(self):
        self.refuse('v1.2.0 has no tag', tags=[], at_tag={})

    def test_the_version_is_the_newest_released_one(self):
        self.refuse('v1.10.0 is newer than the version 1.2.0',
                    tags=['refs/tags/v1.2.0', 'refs/tags/v1.10.0'],
                    at_tag={'at-v1.2.0': APP_RELEASE, 'at-v1.10.0': APP_RELEASE})

    def test_the_live_app_has_that_version(self):
        self.refuse('release has the app version 1.3.0, not 1.2.0', live='1.3.0')

    def test_the_block_names_the_pinned_corpus(self):
        self.refuse('but sources/corpus.toml pins v0.1.93', pin='v0.1.93')

    def test_a_released_library_is_not_released_again(self):
        self.refuse('library-v0.1.92 is already released',
                    tags=['refs/tags/v1.2.0', 'refs/tags/library-v0.1.92'],
                    at_tag={'at-v1.2.0': APP_RELEASE, 'at-library-v0.1.92': LIBRARY + APP_RELEASE})

    def test_the_corpus_tag_is_higher_than_the_one_on_release(self):
        for live_pin in ('v0.1.92', 'v0.1.100', 'v1.0.0'):
            with self.subTest(live_pin):
                self.refuse(f'not higher than {live_pin}', live_pin=live_pin)
        # The option is for a library release that failed, not for the library of an app release.
        self.refuse('not higher than v0.1.92', live_pin='v0.1.92', options=['--replace-failed-release'])

    def test_a_failed_library_release_needs_the_option(self):
        failed = {'live_pin': 'v0.1.92', 'live_changelog': LIBRARY + APP_RELEASE}
        self.refuse('release already has the library v0.1.92', **failed)
        option = ['--replace-failed-release']
        self.invoke(push=True, **self.release(**failed, options=option))
        self.assertEqual(self.commands[-1], ['git', 'push', 'origin', f'{SHA}:refs/heads/release'])
        self.refuse('library-v0.1.92 is already released', **failed, options=option,
                    tags=['refs/tags/v1.2.0', 'refs/tags/library-v0.1.92'],
                    at_tag={'at-v1.2.0': APP_RELEASE, 'at-library-v0.1.92': LIBRARY + APP_RELEASE})

    def test_the_date_is_the_day_of_the_commit(self):
        self.refuse('has no date', changelog=LIBRARY.replace('date = "2027-01-09"\n', '') + APP_RELEASE)
        self.refuse('has the date 2027-01-09, but the commit is of 2027-01-10', day='2027-01-10')

    def test_the_block_has_library_notes_only(self):
        for block in (LIBRARY.replace('"A rule."', ''), LIBRARY + 'app = ["A note."]\n'):
            with self.subTest(block=block):
                self.refuse('needs library notes and no app notes', changelog=block + APP_RELEASE)

    def test_a_raised_format_needs_an_app_release(self):
        for name, path in promote.FORMATS:
            with self.subTest(name):
                self.refuse(f'{name} is 99, but', formats={name: 99})
                self.refuse(f'cannot read {name} in {path}', formats={name: None})
                self.refuse(f'cannot read {name} in {path}', tag_formats={name: None})

    def test_released_blocks_do_not_change(self):
        older = LIBRARY.replace('v0.1.92', 'v0.1.90').replace('2027-01-09', '2027-01-06')
        released = APP_RELEASE.replace('v0.1.90', 'v0.1.89')
        tags = ['refs/tags/v1.2.0', 'refs/tags/library-v0.1.90']
        at_tag = {'at-v1.2.0': released, 'at-library-v0.1.90': older + released}
        self.invoke(push=True, **self.release(changelog=LIBRARY + older + released, tags=tags, at_tag=at_tag))
        late = older.replace('"A rule."', '"A rule.", "Late."')
        for changelog in (LIBRARY + late + released, LIBRARY + released):
            with self.subTest(changelog=changelog):
                self.refuse('the block of library-v0.1.90 in sources/changelog.toml is not the one at the tag '
                            'library-v0.1.90', changelog=changelog, tags=tags, at_tag=at_tag)
        self.refuse('the block of 1.2.0 in sources/changelog.toml is not the one at the tag v1.2.0',
                    at_tag={'at-v1.2.0': APP_RELEASE.replace('A note.', 'Another note.')})

    def test_it_needs_the_same_full_run(self):
        self.refuse('no green full CI run', runs=[])
        self.refuse('job "Content compiler" is skipped', jobs=PR_JOBS)

    def test_the_commit_is_on_main_and_ahead_of_release(self):
        for missing in (SHA, 'origin/release'):
            with self.subTest(missing=missing), self.assertRaises(subprocess.CalledProcessError):
                self.invoke(push=True, **self.release(failed_ancestor=missing))
            self.assert_no_push()

    def test_an_app_release_above_a_library_release(self):
        app = ('[[release]]\nversion = "1.3.0"\ndate = "2027-01-10"\ncorpus = "v0.1.92"\n'
               'app = ["A feature."]\nlibrary = []\n')
        self.invoke(push=True, **self.release(
            version='1.3.0', day='2027-01-10', changelog=app + LIBRARY + APP_RELEASE,
            tags=['refs/tags/v1.2.0', 'refs/tags/library-v0.1.92'],
            at_tag={'at-v1.2.0': APP_RELEASE, 'at-library-v0.1.92': LIBRARY + APP_RELEASE}))
        self.assertFalse(any(line.startswith('Library release') for line in self.printed))

    def kind(self, **change):
        self.invoke(options=['--kind'], **self.release(**change))
        self.assertEqual(self.commands, [])
        return self.printed

    def test_the_kind_that_pages_builds(self):
        self.assertEqual(self.kind(), ['kind=library\nversion=1.2.0'])
        self.assertEqual(self.kind(tags=[], at_tag={}), ['kind=app'])
        # A rebuild of a released app builds it from source.
        self.assertEqual(self.kind(changelog=APP_RELEASE), ['kind=app'])

    def test_the_formats_are_found_in_this_tree(self):
        root = Path(__file__).parents[1]
        for name, path in promote.FORMATS:
            with self.subTest(name), patch.object(promote, 'run', return_value=(root / path).read_text()):
                self.assertIsInstance(promote.format_version('HEAD', name, path), int)


if __name__ == '__main__':
    unittest.main()
