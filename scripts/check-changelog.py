#!/usr/bin/env python3
"""Check that a change to the app or the library has its line in sources/changelog.toml.

Two rules (docs/releasing.md, "What the changelog says"):

1. A pull request that changes the app or the library adds, changes or removes a note in a block that
   is not released yet, or its description says `Reader change: none` on a line of its own.
2. A block with a tag does not change, unless it goes back to the text at the tag. The tag of an app
   release is vX.Y.Z; that of a library release, a block without a version, is library-vX.Y.Z of its
   corpus tag.

A pull request can pass here, and merge after the release that tagged its block. promote-release.py
finds that before the next release.

CI runs this with --pr. Without it, the script says what the description would have to contain.
"""
import argparse
from collections import Counter
import json
import re
import subprocess
import sys
import tomllib

REPO = 'phynics/cast-iron'
CHANGELOG = 'sources/changelog.toml'

# What a reader gets: the client, the search, everything that compiles the library or builds the site,
# and the sources of the library. All of xtask counts, because one file of it holds both the site build
# and the tools. Cargo.toml and Cargo.lock are left out: raising the version changes both.
SHIPPED = re.compile(r'crates/(content-compiler|corpus|schema|search|sort|web|xtask)/|web/|Trunk\.toml$'
                     r'|sources/(corpus\.toml|corpus-dates\.tsv|legacy-sections\.json)$')
# Tests and golden files of a crate are not shipped.
TESTS = re.compile(r'crates/[^/]+/(tests|benches|examples)/')
# One line. Markdown around the sentence is fine, other text before it is not. "none" ends the line or
# has punctuation or "because" after it: "Reader change: none of the lists jump now" is another sentence.
NO_CHANGE = re.compile(r'^(?:[^\w\n]|_)*reader change(?:[^\w\n]|_)+none(?!-\w)[^\S\n]*($|[^\w\s]|_|because\b)',
                       re.IGNORECASE | re.MULTILINE)
# GitHub shows a marker in backticks as text.
COMMENT = re.compile(r'(?<!`)<!--.*?(-->|\Z)', re.DOTALL)


def run(*args):
    return subprocess.check_output(args, text=True)


def shipped(paths):
    return [p for p in paths if SHIPPED.match(p) and not TESTS.match(p)]


def says_no_change(description):
    # The template explains the sentence in a comment, which is not an answer.
    return bool(NO_CHANGE.search(COMMENT.sub('', description or '')))


def tag_of(block):
    """The tag of the release of a block. A library release has no version."""
    return f'v{block["version"]}' if 'version' in block else f'library-{block["corpus"]}'


def blocks(text):
    return {tag_of(block): block for block in tomllib.loads(text).get('release', [])}


def open_notes(releases, tags):
    """Every note of the blocks without a tag. Counted, so that a new order alone is no change."""
    return Counter((kind, note) for tag, block in releases.items() if tag not in tags
                   for kind in ('app', 'library') for note in block.get(kind, []))


def tagged_commits():
    """The commit of each release tag. Asks the remote: a checkout in CI has no tags, and a local one
    can hold a tag that was never pushed."""
    listed = run('git', 'ls-remote', '--tags', 'origin', 'refs/tags/v*', 'refs/tags/library-v*')
    lines = [line.split() for line in listed.splitlines()]
    # An annotated tag has a second line, which names its commit and comes after the first.
    return {ref.removeprefix('refs/tags/').removesuffix('^{}'): commit for commit, ref in lines}


def blocks_at(commit):
    """The blocks of a released commit. Needed only when a released block changed, so it can fetch."""
    run('git', 'fetch', '--quiet', '--no-tags', 'origin', commit)
    # v1.0.0 has no changelog.
    if not run('git', 'ls-tree', '--name-only', commit, CHANGELOG).strip():
        return {}
    return blocks(run('git', 'show', f'{commit}:{CHANGELOG}'))


def released_problems(old, new, tags):
    problems = []
    for tag in sorted(old.keys() | new.keys()):
        if tag not in tags or old.get(tag) == new.get(tag):
            continue
        released = blocks_at(tags[tag]).get(tag)
        # The way back, after a note reached the block of a released version.
        if released and new.get(tag) == released:
            continue
        problems.append(f'the block of {tag.removeprefix("v")} in {CHANGELOG} changed, but {tag} is '
                        'released; put the note in the newest block without a tag')
    return problems


def note_problem(paths, old, new, tags, description):
    """`description` is a function: GitHub is asked only when the answer matters."""
    changed = shipped(paths)
    if not changed or open_notes(old, tags) != open_notes(new, tags):
        return None
    text = description()
    if text is not None and says_no_change(text):
        return None
    more = f' and {len(changed) - 3} more' if len(changed) > 3 else ''
    return (f'this changes the app or the library ({", ".join(changed[:3])}{more}), but no note in '
            f'{CHANGELOG}. Add a line for readers to the newest block; if that block is released, raise '
            'the version and add a block, or add a library release block when only the rules change. '
            'If no reader can notice the change, write "Reader change: none." '
            'and why, on a line of its own in the description of the pull request')


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--base', default='origin/main', help='what the change is compared with')
    parser.add_argument('--pr', type=int, help='pull request whose current description counts')
    args = parser.parse_args()

    base = run('git', 'merge-base', args.base, 'HEAD').strip()
    paths = run('git', 'diff', '--name-only', '--no-renames', '-z', base, 'HEAD').split('\0')
    old, new = (blocks(run('git', 'show', f'{commit}:{CHANGELOG}')) for commit in (base, 'HEAD'))
    tags = tagged_commits()

    def description():
        if args.pr is None:
            return None
        # Not from the event of the run: a rerun would see the description of the first attempt.
        return json.loads(run('gh', 'api', f'repos/{REPO}/pulls/{args.pr}'))['body']

    problems = released_problems(old, new, tags)
    missing = note_problem(paths, old, new, tags, description)
    if missing:
        problems.append(missing)
    for problem in problems:
        print(f'check-changelog: {problem}.', file=sys.stderr)
    if missing and args.pr:
        print('After you change only the description, run the failed job again: it reads the new text.\n'
              '  gh run rerun RUN_ID --failed', file=sys.stderr)
    if problems:
        raise SystemExit(1)
    print('check-changelog: ok')


if __name__ == '__main__':
    try:
        main()
    except subprocess.CalledProcessError as error:
        raise SystemExit(f'check-changelog stopped: {error}') from error
