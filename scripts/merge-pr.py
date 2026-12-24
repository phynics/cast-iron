#!/usr/bin/env python3
"""Preview or perform a merge commit of a PR whose Rust checks passed on the given head.

Without --merge this only previews. With --merge it runs
`gh pr merge --merge --match-head-commit`: never squash, never rebase, never
delete the branch.
"""
import argparse
import json
import re
import subprocess

REPO = 'phynics/cast-iron'
ORIGINS = (
    'git@github.com:phynics/cast-iron.git',
    'https://github.com/phynics/cast-iron.git',
)

# No pull request needs a full CI run on its branch ("Test scope" in AGENTS.md).
# A name matches a job that equals it or starts with it and a space.
PR_JOBS = ('Rust checks',)
EVENT = 'pull_request'


def job_matches(name, wanted):
    return name == wanted or name.startswith(wanted + ' ')


def evaluate_jobs(jobs, wanted):
    """Return (problems, results). `results` maps each required name to the
    conclusions of its jobs; `problems` lists every missing or unsuccessful one."""
    problems = []
    results = {}
    for want in wanted:
        found = [j for j in jobs if job_matches(j.get('name', ''), want)]
        results[want] = [(j['name'], j.get('conclusion') or j.get('status') or 'unknown')
                         for j in found]
        if not found:
            problems.append(f'job "{want}" is missing from the run')
        for job in found:
            if job.get('conclusion') != 'success':
                state = job.get('conclusion') or job.get('status') or 'unknown'
                problems.append(f'job "{job["name"]}" is {state}, not success')
    return problems, results


def check_pr(pr, sha):
    """Return the reasons to refuse this PR before CI is looked at."""
    reasons = []
    if pr.get('baseRefName') != 'main':
        reasons.append(f'base is {pr.get("baseRefName")!r}, not main')
    if pr.get('state') != 'OPEN':
        reasons.append(f'PR is {pr.get("state")}, not OPEN')
    if pr.get('headRefOid') != sha:
        reasons.append(f'head is {pr.get("headRefOid")}, not the given {sha}; '
                       'the branch moved or the SHA is wrong')
    if pr.get('mergeStateStatus') != 'CLEAN':
        reasons.append(f'mergeStateStatus is {pr.get("mergeStateStatus")}, not CLEAN')
    return reasons


def pick_run(runs, sha, jobs_of):
    """Newest completed successful pull request run of `sha` whose required jobs passed.
    Return (run, jobs, problems). `run` is None when no run qualifies; `problems`
    then says why for each run that was considered."""
    candidates = sorted((r for r in runs if r.get('headSha') == sha and r.get('event') == EVENT),
                        key=lambda r: r['databaseId'], reverse=True)
    problems = []
    for run in candidates:
        if run.get('status') != 'completed':
            problems.append(f'{run["url"]}: {run.get("status")}, not completed')
        elif run.get('conclusion') != 'success':
            problems.append(f'{run["url"]}: run concluded {run.get("conclusion")}')
        else:
            jobs = jobs_of(run)
            bad, _ = evaluate_jobs(jobs, PR_JOBS)
            if not bad:
                return run, jobs, []
            problems.extend(f'{run["url"]}: {p}' for p in bad)
    if not candidates:
        problems.append(f'no {EVENT} run of ci.yml found for {sha}')
    return None, [], problems


def gh(*args):
    return subprocess.check_output(('gh',) + args, text=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('pr', type=int, help='pull request number')
    parser.add_argument('sha', help='full 40-character head SHA of the PR')
    parser.add_argument('--merge', action='store_true',
                        help='merge with a merge commit after every check passes')
    args = parser.parse_args()
    if not re.fullmatch(r'[0-9a-f]{40}', args.sha):
        parser.error('sha must be a full lowercase 40-character SHA')
    origin = subprocess.check_output(['git', 'remote', 'get-url', '--push', 'origin'],
                                     text=True).strip()
    if origin not in ORIGINS:
        parser.error(f'origin must push to {REPO}')

    pr = json.loads(gh('pr', 'view', str(args.pr), '--repo', REPO, '--json',
                       'headRefOid,headRefName,mergeStateStatus,baseRefName,state'))
    print(f'PR #{args.pr} {pr["headRefName"]} at {pr["headRefOid"]}', flush=True)
    refusals = check_pr(pr, args.sha)
    if refusals:
        raise SystemExit('Refused: ' + '; '.join(refusals))

    runs = json.loads(gh('run', 'list', '--repo', REPO, '--workflow', 'ci.yml',
                         '--commit', args.sha, '--limit', '100',
                         '--json', 'databaseId,headSha,event,status,conclusion,url'))

    def jobs_of(run):
        return json.loads(gh('run', 'view', str(run['databaseId']), '--repo', REPO,
                             '--json', 'jobs'))['jobs']

    run, jobs, problems = pick_run(runs, args.sha, jobs_of)
    if run is None:
        raise SystemExit('Refused: ' + '; '.join(problems))
    print('Run:', run['url'], flush=True)
    _, results = evaluate_jobs(jobs, PR_JOBS)
    for want in PR_JOBS:
        for name, state in results[want]:
            print(f'  {name}: {state}', flush=True)

    if not args.merge:
        print('Mergeable. Preview only; repeat with --merge to merge.', flush=True)
        return
    # --merge only: no squash, no rebase, and no --delete-branch. The head match
    # makes GitHub refuse the merge if the branch moved after this check.
    subprocess.run(['gh', 'pr', 'merge', str(args.pr), '--repo', REPO, '--merge',
                    '--match-head-commit', args.sha], check=True)


if __name__ == '__main__':
    try:
        main()
    except subprocess.CalledProcessError as error:
        raise SystemExit(f'Merge helper stopped: {error}') from error
