#!/usr/bin/env python3
"""Preview an explicit main commit for release; --push performs a fast-forward push.

A release is an app release or, when the newest block of sources/changelog.toml has no version, a
library release: a new rules library under the app version that is live. pages.yml asks with --kind
which one it builds. See docs/releasing.md.
"""
import argparse
import json
import re
import subprocess
import tomllib

# A run of a pull request skips these jobs and is a success all the same, so the result of the
# run is not enough. A name matches a job that equals it or starts with it and a space.
FULL_RUN_JOBS = ('Content compiler', 'Build the site', 'Chromium shard')
# A commit without this job in its workflow checked the sizes in the site job.
SIZE_JOB = 'Size budget'


def run(*args):
    return subprocess.check_output(args, text=True).strip()


def ancestor(older, newer):
    subprocess.run(['git', 'merge-base', '--is-ancestor', older, newer], check=True)


CHANGELOG = 'sources/changelog.toml'


# The formats that the released app reads. A library release publishes none of the app's files, so
# a commit that raises one of them cannot be one.
FORMATS = (('SCHEMA_VERSION', 'crates/schema/src/lib.rs'),
           ('INDEX_FORMAT_VERSION', 'crates/search/src/lib.rs'),
           ('DB_VERSION', 'crates/web/src/store.rs'))


def tagged_commits():
    """The commit of each release tag: `vX.Y.Z` of an app release, `library-vX.Y.Z` of a library
    release. Asks the remote: a local clone can miss a tag, or hold one that was never pushed."""
    listed = run('git', 'ls-remote', '--tags', 'origin', 'refs/tags/v*', 'refs/tags/library-v*')
    lines = [line.split() for line in listed.splitlines()]
    # An annotated tag has a second line, which names its commit and comes after the first.
    return {ref.removeprefix('refs/tags/').removesuffix('^{}'): commit for commit, ref in lines}


def source(commit, path):
    return tomllib.loads(run('git', 'show', f'{commit}:{path}'))


def tag_of(block):
    """The tag of the release of a block. A library release has no version."""
    return f'v{block["version"]}' if 'version' in block else f'library-{block["corpus"]}'


def blocks(commit):
    return {tag_of(block): block for block in source(commit, CHANGELOG)['release']}


def changed_release(commit, tags):
    """The first released version whose block in `commit` is not the one that readers got, or None.

    The check of a pull request cannot see this when the tag came after it ran."""
    current = blocks(commit)
    for tag, released in sorted(tags.items()):
        # v1.0.0 has no changelog.
        if not run('git', 'ls-tree', '--name-only', released, CHANGELOG):
            continue
        block = blocks(released).get(tag)
        if block and current.get(tag) != block:
            return tag
    return None


def changed_problem(commit, tags):
    changed = changed_release(commit, tags)
    if not changed:
        return None
    return (f'the block of {changed.removeprefix("v")} in sources/changelog.toml is not the one at the '
            f'tag {changed}; restore that block, and move a later note to the newest one')


def app_version(commit):
    return source(commit, 'Cargo.toml')['workspace']['package']['version']


def corpus_pin(commit):
    return source(commit, 'sources/corpus.toml')['tag']


def numbers(tag):
    """`v1.10.0` is newer than `v1.9.0`."""
    return tuple(map(int, tag.removeprefix('v').split('.')))


def commit_day(commit):
    # The build shows the day of the commit in Settings, read in the same way.
    return run('git', 'log', '-1', '--format=%cs', commit)


def format_version(commit, name, path):
    found = re.search(rf'^pub const {name}: u32 = (\d+);', run('git', 'show', f'{commit}:{path}'), re.MULTILINE)
    return found and int(found.group(1))


def library_release(commit, tags):
    """The app version that `commit` publishes a new library under, or None for an app release.
    pages.yml and this script must answer alike."""
    version = app_version(commit)
    newest = source(commit, CHANGELOG)['release'][0]
    return version if 'version' not in newest and f'v{version}' in tags else None


def library_problem(commit, newest, tags, replace_failed=False):
    """Why the library release of `commit` cannot be made, or None."""
    version = app_version(commit)
    corpus = newest['corpus']
    label = f'the library block of {corpus} in sources/changelog.toml'
    if f'v{version}' not in tags:
        return (f'{label} is the newest, but v{version} has no tag; a library release goes out under a '
                'released app version')
    latest = max((tag for tag in tags if re.fullmatch(r'v\d+\.\d+\.\d+', tag)), key=numbers)
    if latest != f'v{version}':
        return (f'{latest} is newer than the version {version} of this commit; a library release goes '
                'out under the newest released version')
    # Otherwise the published app would change.
    if app_version('origin/release') != version:
        return (f'release has the app version {app_version("origin/release")}, not {version}; a library '
                'release keeps the app that is live')
    pinned = corpus_pin(commit)
    if corpus != pinned:
        return f'{label} is the newest, but sources/corpus.toml pins {pinned}'
    if f'library-{corpus}' in tags:
        return f'library-{corpus} is already released; pin a higher corpus tag'
    live = corpus_pin('origin/release')
    # `release` names the library of a library release before its build and its live checks.
    unfinished = corpus == live and 'version' not in source('origin/release', CHANGELOG)['release'][0]
    if unfinished and not replace_failed:
        return (f'release already has the library {corpus}, and library-{corpus} has no tag. If that release '
                'is good, create its tag. If it failed and this commit replaces it, repeat with '
                '--replace-failed-release')
    if numbers(corpus) <= numbers(live) and not unfinished:
        return f'the corpus tag {corpus} is not higher than {live}, which release pins'
    if not re.fullmatch(r'\d{4}-\d{2}-\d{2}', str(newest.get('date', ''))):
        return f'{label} has no date'
    day = commit_day(commit)
    if str(newest['date']) != day:
        return f'{label} has the date {newest["date"]}, but the commit is of {day}; correct the date'
    if not newest.get('library') or newest.get('app'):
        return f'{label} needs library notes and no app notes'
    for name, path in FORMATS:
        now, released = format_version(commit, name, path), format_version(tags[f'v{version}'], name, path)
        if now is None or released is None:
            return f'cannot read {name} in {path}'
        if now != released:
            return (f'{name} is {now}, but {released} at v{version}; the released app cannot take this '
                    'library, so make an app release')
    return changed_problem(commit, tags)


def release_problem(commit, replace_failed=False):
    """Why the version and notes of `commit` cannot be released, or None (docs/releasing.md)."""
    version = app_version(commit)
    newest = source(commit, CHANGELOG)['release'][0]
    corpus = corpus_pin(commit)
    tags = tagged_commits()
    if 'version' not in newest:
        return library_problem(commit, newest, tags, replace_failed)
    if f'v{version}' in tags:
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
    day = commit_day(commit)
    if str(newest['date']) != day:
        return (f'the block of {version} in sources/changelog.toml has the date {newest["date"]}, but '
                f'Settings will show {day}, the day of the commit; correct the date')
    if not newest.get('app') and not newest.get('library'):
        return f'the block of {version} in sources/changelog.toml has no notes'
    if newest['corpus'] != corpus:
        return (f'the block of {version} in sources/changelog.toml names corpus {newest["corpus"]}, '
                f'but sources/corpus.toml pins {corpus}')
    return changed_problem(commit, tags)


def wanted_jobs(commit):
    """The jobs of a full run of `commit`. An urgent fix on an older release has its older workflow."""
    workflow = run('git', 'show', f'{commit}:.github/workflows/ci.yml')
    own = (SIZE_JOB,) if f'name: {SIZE_JOB}' in workflow.replace('\r', '') else ()
    return FULL_RUN_JOBS + own


def job_problems(jobs, wanted):
    """Why `jobs` are not those of a green full run."""
    problems = []
    for want in wanted:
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
    wanted = wanted_jobs(commit)
    refused = []
    for found in runs:
        # A run of a pull request tests its merge with main, not the commit that it names.
        if found['headSha'] != commit or found['event'] == 'pull_request' or found['conclusion'] != 'success':
            continue
        jobs = json.loads(run('gh', 'run', 'view', str(found['databaseId']), '--repo', 'phynics/cast-iron',
                              '--json', 'jobs'))['jobs']
        problems = job_problems(jobs, wanted)
        if not problems:
            return found, refused
        refused.append(f'{found["url"]}: {", ".join(problems)}')
    return None, refused


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('commit', help='full 40-character commit SHA from main')
    parser.add_argument('--kind', action='store_true',
                        help='only print whether the commit is an app or a library release (pages.yml)')
    parser.add_argument('--push', action='store_true', help='publish the displayed range')
    parser.add_argument('--replace-failed-release', action='store_true',
                        help='allow the version or the library that release already has, when that '
                             'release failed and has no tag')
    args = parser.parse_args()
    if not re.fullmatch(r'[0-9a-f]{40}', args.commit):
        parser.error('commit must be a full lowercase SHA, not a moving branch name')
    if args.kind:
        version = library_release(args.commit, tagged_commits())
        # The lines of a step output of GitHub Actions.
        print(f'kind=library\nversion={version}' if version else 'kind=app')
        return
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
                                'start one with: gh workflow run ci.yml --ref BRANCH, where BRANCH points at '
                                'this commit (main only while it is the newest commit there)']))
    version = library_release(args.commit, tagged_commits())
    if version:
        print(f'Library release: {corpus_pin(args.commit)} under the app of v{version}', flush=True)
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
