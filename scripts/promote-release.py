#!/usr/bin/env python3
"""Preview an explicit main commit for release; --push performs a fast-forward push."""
import argparse
import json
import re
import subprocess
import tomllib


def run(*args):
    return subprocess.check_output(args, text=True).strip()


def ancestor(older, newer):
    subprocess.run(['git', 'merge-base', '--is-ancestor', older, newer], check=True)


def release_problem(commit):
    """Why the version and notes of `commit` cannot be released, or None (docs/releasing.md)."""
    def source(path):
        return tomllib.loads(run('git', 'show', f'{commit}:{path}'))

    version = source('Cargo.toml')['workspace']['package']['version']
    newest = source('sources/changelog.toml')['release'][0]
    corpus = source('sources/corpus.toml')['tag']
    # Ask the remote: a local clone can miss a tag, or hold one that was never pushed.
    if run('git', 'ls-remote', '--tags', 'origin', f'refs/tags/v{version}'):
        return f'v{version} is already released; raise the workspace version in Cargo.toml'
    if newest['version'] != version:
        return f'sources/changelog.toml starts with {newest["version"]}, not with {version}'
    if not re.fullmatch(r'\d{4}-\d{2}-\d{2}', str(newest.get('date', ''))):
        return f'the block of {version} in sources/changelog.toml has no date'
    if not newest.get('app') and not newest.get('library'):
        return f'the block of {version} in sources/changelog.toml has no notes'
    if newest['corpus'] != corpus:
        return (f'the block of {version} in sources/changelog.toml names corpus {newest["corpus"]}, '
                f'but sources/corpus.toml pins {corpus}')
    return None


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('commit', help='full 40-character commit SHA from main')
    parser.add_argument('--push', action='store_true', help='publish the displayed range')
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
    problem = release_problem(args.commit)
    if problem:
        parser.error(problem)
    runs = json.loads(run('gh', 'run', 'list', '--repo', 'phynics/cast-iron',
                         '--workflow', 'ci.yml', '--branch', 'main',
                         '--commit', args.commit, '--limit', '100',
                         '--json', 'headSha,conclusion,url'))
    passed = [r for r in runs if r['headSha'] == args.commit and r['conclusion'] == 'success']
    if not passed:
        parser.error('no successful main CI run for this exact commit; start one with: gh workflow run ci.yml --ref main')
    print('CI:', passed[0]['url'], flush=True)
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
