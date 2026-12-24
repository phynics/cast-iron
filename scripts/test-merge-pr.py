#!/usr/bin/env python3
"""Exercise the merge helper's pull request and CI evaluation with canned data."""
import importlib.util
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location('merge_pr', Path(__file__).with_name('merge-pr.py'))
merge = importlib.util.module_from_spec(spec)
spec.loader.exec_module(merge)
SHA = 'a' * 40
OTHER = 'b' * 40


def job(name, conclusion='success', status='completed'):
    return {'name': name, 'conclusion': conclusion, 'status': status}


def run(id_, event='pull_request', sha=SHA, status='completed', conclusion='success'):
    return {'databaseId': id_, 'headSha': sha, 'event': event, 'status': status,
            'conclusion': conclusion, 'url': f'https://example.test/runs/{id_}'}


class JobTests(unittest.TestCase):
    def test_all_green(self):
        self.assertEqual(merge.evaluate_jobs([job('Rust checks'), job('Build the site', 'skipped')], merge.PR_JOBS),
                         ([], {'Rust checks': [('Rust checks', 'success')]}))

    def test_failed_skipped_running_and_missing(self):
        for jobs, text in (
                ([job('Rust checks', 'failure')], 'is failure, not success'),
                ([job('Rust checks', 'skipped')], 'is skipped, not success'),
                ([job('Rust checks', None, 'in_progress')], 'is in_progress, not success'),
                ([job('Build the site')], 'is missing from the run')):
            with self.subTest(text=text):
                problems, _ = merge.evaluate_jobs(jobs, merge.PR_JOBS)
                self.assertEqual(len(problems), 1)
                self.assertIn(text, problems[0])

    def test_name_prefix_needs_a_word_boundary(self):
        problems, _ = merge.evaluate_jobs([job('Rust checks (stable)')], merge.PR_JOBS)
        self.assertEqual(problems, [])
        problems, _ = merge.evaluate_jobs([job('Rust checksX')], merge.PR_JOBS)
        self.assertEqual(len(problems), 1)


class PullRequestTests(unittest.TestCase):
    def pr(self, **overrides):
        base = {'baseRefName': 'main', 'state': 'OPEN', 'headRefOid': SHA,
                'mergeStateStatus': 'CLEAN', 'headRefName': 'topic'}
        base.update(overrides)
        return base

    def test_clean_open_pr(self):
        self.assertEqual(merge.check_pr(self.pr(), SHA), [])

    def test_each_refusal(self):
        for overrides, text in (
                ({'baseRefName': 'release'}, 'not main'),
                ({'state': 'MERGED'}, 'not OPEN'),
                ({'headRefOid': OTHER}, 'not the given'),
                ({'mergeStateStatus': 'BLOCKED'}, 'not CLEAN'),
                ({'mergeStateStatus': 'BEHIND'}, 'not CLEAN')):
            with self.subTest(overrides=overrides):
                reasons = merge.check_pr(self.pr(**overrides), SHA)
                self.assertEqual(len(reasons), 1)
                self.assertIn(text, reasons[0])


class RunTests(unittest.TestCase):
    def pick(self, runs, jobs=None):
        return merge.pick_run(runs, SHA, lambda r: jobs if jobs is not None else [job('Rust checks')])

    def test_green_rust_checks_are_enough(self):
        picked, jobs, problems = self.pick([run(1)])
        self.assertEqual(picked['databaseId'], 1)
        self.assertEqual(problems, [])
        self.assertTrue(jobs)

    def test_a_manual_run_does_not_count_for_or_against(self):
        picked, _, problems = self.pick([run(1, event='workflow_dispatch')])
        self.assertIsNone(picked)
        self.assertIn('no pull_request run', problems[0])
        picked, _, _ = self.pick([run(1), run(2, event='workflow_dispatch', conclusion='failure')])
        self.assertEqual(picked['databaseId'], 1)

    def test_run_of_another_commit_is_ignored(self):
        picked, _, problems = self.pick([run(1, sha=OTHER)])
        self.assertIsNone(picked)
        self.assertEqual(len(problems), 1)

    def test_in_progress_and_failed_runs_refused(self):
        picked, _, problems = self.pick([run(2, status='in_progress', conclusion=''),
                                         run(1, conclusion='failure')])
        self.assertIsNone(picked)
        self.assertIn('in_progress', problems[0])
        self.assertIn('concluded failure', problems[1])

    def test_green_run_with_a_bad_job_is_refused(self):
        picked, _, problems = self.pick([run(1)], jobs=[job('Rust checks', 'failure')])
        self.assertIsNone(picked)
        self.assertIn('Rust checks', problems[0])

    def test_newest_qualifying_run_wins(self):
        picked, _, _ = self.pick([run(1), run(3, conclusion='failure'), run(2)])
        self.assertEqual(picked['databaseId'], 2)


if __name__ == '__main__':
    unittest.main()
