#!/usr/bin/env python3
"""Preview an explicit main commit for release; --push performs a fast-forward push."""
import argparse
import json
import re
import subprocess
import tomllib

# A run of a pull request skips these jobs and is a success all the same, so the result of the
# run is not enough. A name matches a job that equals it or starts with it and a space.
FULL_RUN_JOBS = ('Content compiler', 'Build the site', 'Chromium shard')


def run(*args):
    return subprocess.check_output(args, text=True).strip()


def ancestor(older, newer):
    subprocess.run(['git', 'merge-base', '--is-ancestor', older, newer], check=True)


def app_version(commit):
    return tomllib.loads(run('git', 'show', f'{commit}:Cargo.toml'))['workspace']['package']['version']


def release_problem(commit, replace_failed=False):
    """Why the version and notes of `commit` cannot be released, or None (docs/releasing.md)."""
    def source(path):
        return tomllib.loads(run('git', 'show', f'{commit}:{path}'))

    version = app_version(commit)
    newest = source('sources/changelog.toml')['release'][0]
    corpus = source('sources/corpus.toml')['tag']
    # Ask the remote: a local clone can miss a tag, or hold one that was never pushed.
    if run('git', 'ls-remote', '--tags', 'origin', f'refs/tags/v{version}'):
        return f'v{version} is already released; raise the workspace version in Cargo.toml'
    # The tag comes after the live checks. Without one, either the checks failed or it was forgotten.
    if app_version('origin/release') == version and not replace_failed:
        return (f'release already has version {version}, and v{version} has no tag. If that release is '
                'good, create its tag and raise the version. If its live checks failed and this commit '
                'replaces it, repeat with --replace-failed-release')
    if newest['version'] != version:
        return f'sources/changelog.toml starts with {newest["version"]}, not with {version}'
    if not re.fullmatch(r'\d{4}-\d{2}-\d{2}', str(newest.get('date', ''))):
        return f'the block of {version} in sources/changelog.toml has no date'
    # The build shows the day of the commit in Settings, read in the same way.
    day = run('git', 'log', '-1', '--format=%cs', commit)
    if str(newest['date']) != day:
        return (f'the block of {version} in sources/changelog.toml has the date {newest["date"]}, but '
                f'Settings will show {day}, the day of the commit; correct the date')
    if not newest.get('app') and not newest.get('library'):
        return f'the block of {version} in sources/changelog.toml has no notes'
    if newest['corpus'] != corpus:
        return (f'the block of {version} in sources/changelog.toml names corpus {newest["corpus"]}, '
                f'but sources/corpus.toml pins {corpus}')
    return None


def job_problems(jobs):
    """Why `jobs` are not those of a green full run."""
    problems = []
    for want in FULL_RUN_JOBS:
        found = [j for j in jobs if j['name'] == want or j['name'].startswith(want + ' ')]
        if not found:
            problems.append(f'no job "{want}"')
        problems += [f'job "{j["name"]}" is {j.get("conclusion") or "not finished"}'
                     for j in found if j.get('conclusion') != 'success']
    return problems


def full_run(commit):
    """A green full CI run of exactly `commit`, on any branch, and why other runs do not count."""
    runs = json.loads(run('gh', 'run', 'list', '--repo', 'phynics/cast-iron',
                          '--workflow', 'ci.yml', '--commit', commit, '--limit', '100',
                          '--json', 'databaseId,headSha,headBranch,event,conclusion,url'))
    refused = []
    for found in runs:
        # A run of a pull request tests its merge with main, not the commit that it names.
        if found['headSha'] != commit or found['event'] == 'pull_request' or found['conclusion'] != 'success':
            continue
        jobs = json.loads(run('gh', 'run', 'view', str(found['databaseId']), '--repo', 'phynics/cast-iron',
                              '--json', 'jobs'))['jobs']
        problems = job_problems(jobs)
        if not problems:
            return found, refused
        refused.append(f'{found["url"]}: {", ".join(problems)}')
    return None, refused


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('commit', help='full 40-character commit SHA from main')
    parser.add_argument('--push', action='store_true', help='publish the displayed range')
    parser.add_argument('--replace-failed-release', action='store_true',
                        help='allow the version that release already has, when that release failed '
                             'its live checks and has no tag')
    args = parser.parse_args()
    if not re.fullmatch(r'[0-9a-f]{40}', args.commit):
        parser.error('commit must be a full lowercase SHA, not a moving branch name')
    if run('git', 'remote', 'get-url', '--push', 'origin') not in (
        'git@github.com:phynics/cast-iron.git',
        'https://github.com/phynics/cast-iron.git',
    ):
        parser.error('origin must push to phynics/cast-iron')
    # Explicit refspecs also refresh tracking refs in clones with narrow fetch settings.
    run('git', 'fetch', 'origin',
        'refs/heads/main:refs/remotes/origin/main',
        'refs/heads/release:refs/remotes/origin/release')
    ancestor(args.commit, 'origin/main')
    ancestor('origin/release', args.commit)
    problem = release_problem(args.commit, args.replace_failed_release)
    if problem:
        parser.error(problem)
    passed, refused = full_run(args.commit)
    if not passed:
        parser.error('; '.join(['no green full CI run for this exact commit', *refused,
                                'start one on a branch that points at it: gh workflow run ci.yml --ref main']))
    print('CI:', passed['url'], f'(on {passed["headBranch"]})', flush=True)
    print('Current release:', run('git', 'rev-parse', 'origin/release'), flush=True)
    print('Candidate:', args.commit, flush=True)
    print(run('git', 'log', '--oneline', f'origin/release..{args.commit}'), flush=True)
    print(run('git', 'diff', '--stat', 'origin/release', args.commit), flush=True)
    if args.push:
        # No force, reset, checkout, or branch creation. Git rejects non-fast-forwards.
        subprocess.run(['git', 'push', 'origin', f'{args.commit}:refs/heads/release'], check=True)
    else:
        print('Preview only. Review the range, then repeat with --push.')


if __name__ == '__main__':
    try:
        main()
    except subprocess.CalledProcessError as error:
        raise SystemExit(f'Promotion stopped: {error}') from error
