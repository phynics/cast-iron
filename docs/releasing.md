# Publish a release

`main` collects finished work. `release` is what readers get: a push to it runs
`.github/workflows/pages.yml`, which builds and publishes the site. Nothing moves from `main` to
`release` on its own. Pull requests run only `Rust checks`. A release needs one full CI run of its exact
commit. That is normally a run on `main`; for [an urgent fix](#ship-an-urgent-fix) it is a run on the
branch of the fix ([AGENTS.md](../AGENTS.md), "Test scope").

There are two kinds of release. An **app release** has a new app version. A **library release** publishes a
new rules library under the live app version ([Publish a new library only](#publish-a-new-library-only)). This
page describes an app release where it does not say otherwise.

The first four sections are the policy. The rest is the procedure. The reasons are in the
[decision](decisions/2026-12-24-release-and-changelog-policy.md) and the
[audit](research/release-process-audit-2026-12-24.md).

## What a version number means

The app version has three numbers, such as `1.4.2`. Its one source is the workspace `version` in
`Cargo.toml`.

| Number | Goes up when |
|---|---|
| First | The owner decides it. Meant for a release after which a reader loses something or has to act. |
| Second | The release has a new feature, or raises `SCHEMA_VERSION`, `INDEX_FORMAT_VERSION` or `DB_VERSION`. |
| Third | Everything else: fixes, speed, a new corpus tag that ships with the app, maintenance. A new library alone needs no new number. |

A release that raises a format cannot be taken back ([Recover a failed release](#recover-a-failed-release)),
so a change of only the third number tells a maintainer that it can.

The corpus tag (such as `v1.0.0`) counts editions of the rules. It rises on its own and says nothing about the
app version. Settings shows both.

## What the changelog says

`sources/changelog.toml` is the only place where the changes for readers are written. About shows it,
and the GitHub release copies it.

- **Who and when:** the pull request that makes the change adds the line. A corpus pin sets `corpus`
  and writes the `library` lines.
- **No line needed:** the pull request description says `Reader change: none` and why. Tests,
  documents, refactoring, and a gain in speed or size that nobody would notice need no line. CI checks
  that one of the two is there ([Check the changelog line](#check-the-changelog-line)); the reviewer
  checks that it is true.
- **What to write:** one short, plain sentence for each thing that a reader can now do, see or stop
  working around: aim for 15 words or fewer, without a list of details. Use the names on the screen. Do
  not say how it works. Leave out issue numbers, formats, hashes, and words such as corpus, manifest or
  schema.
- **Needs the new library:** when a feature shows only after the rules library is updated, the line
  says so: "Traps can be filtered by type, after you update the rules library." If the corpus tag
  stays the same, Settings shows no library notes, so nothing else explains that download.
- **Before the release:** the release pull request puts the most useful line first, joins lines about
  one thing, and aims for eight lines or fewer in each list.
- **A library release** has its own block, without `version` and without `app`
  ([Publish a new library only](#publish-a-new-library-only)). About shows its lines with the library.
- **After the release:** a block whose release has a tag does not change. CI refuses it.

## Which record holds what

Write each fact once, and link to it from elsewhere.

| Question | Record |
|---|---|
| What changed for a reader? | `sources/changelog.toml` |
| Which commit is a version? | The tag `vX.Y.Z` on the promoted commit |
| Which commit is a library release? | The tag `library-vX.Y.Z`, with the corpus tag, on the promoted commit |
| What do people on GitHub read? | The GitHub release: the block, copied ([Verify publication](#verify-publication), step 6) |
| What was checked, and what was not? | One release entry in `docs/status/`. It does not repeat the changes for readers |
| What is live now? | `docs/status.md`. Only the pull request with the release entry edits it |
| What does `main` hold? | The files themselves: `Cargo.toml`, `sources/corpus.toml`, `SCHEMA_VERSION`, `INDEX_FORMAT_VERSION`. No document copies them |
| What changed in the rules text? | The message of the tag in `phynics/cast-iron-data` |

A corpus pin has no entry in `docs/status/`. Its pull request records the checks, and the release entry
links the pull requests of the pins that it ships.

## Prepared Cast Iron

The app with its library in one HTML file, for readers who want no website and no installation
([decision](decisions/2026-12-25-prepared-cast-iron-is-a-download-beside-the-website.md)). Each release from
1.5.0 has it as `prepared-cast-iron-X.Y.Z.zip`.

The full CI run builds the file, screens it, compares it with the site of the same commit, and opens it from
disk in the browser tests. The release publishes the file of that run ([Verify
publication](#verify-publication), step 7), so nobody builds it by hand. To build one for a test:

```sh
cargo xtask content        # when generated/content is not the pinned library
cargo xtask single-file    # writes target/single-file/prepared-cast-iron-X.Y.Z.html
```

## When to release

- The owner decides when. There is no limit on how often, and a corpus pin can ship on its own, as a
  [library release](#publish-a-new-library-only).
- An app release holds everything on `main`. Do not merge what must not ship. Only
  [an urgent fix](#ship-an-urgent-fix) can leave the rest of `main` behind.
- For information: a reader who takes a changed library downloads all of it, about 39 MB.

## Prepare the version and its notes

1. **Raise the version** in the first pull request after a release that a reader can notice. Set
   `version` in `Cargo.toml`, run `cargo xtask check` once so that `Cargo.lock` follows, and add a
   block without a date at the top of `sources/changelog.toml`. If a later change calls for a higher
   number, that pull request raises it.
2. **Add a line** in each later pull request, as [above](#what-the-changelog-says).
3. **Open the release pull request** when everything for the release is merged. It changes the newest
   block and nothing else: the date, the order and the wording. The date is the day it is merged,
   because Settings also shows the day of the promoted commit. The promotion stops when the two differ.
   GitHub writes a merge commit in the time zone of the account that merges, so close to midnight that
   day can differ from the day on your computer. After the merge, check it with
   `git fetch origin && git log -1 --format=%cs origin/main` before you start the full CI run.
4. **Start the full CI run** on the merged commit, before anything else merges:
   `gh workflow run ci.yml --ref main`. It tests the commit that `main` has at that moment. Later merges
   and other runs do not stop it. If it fails, merge the fix and run again. Correct the date if the day
   has changed.

Every app release after a tagged release needs a higher version and a dated block with a note, also when a
reader notices no change. In that case raise the third number and say "Maintenance only. Nothing changes
for you."

A compiler change that alters the library under the same corpus tag is described in `app`, because
readers find library notes by their tag.

`cargo xtask check` validates the file. It fails when the newest block with a version does not have the
workspace version, or when the newest block does not name the corpus tag of `sources/corpus.toml`.

### Check the changelog line

`Rust checks` runs `scripts/check-changelog.py` on each pull request. It fails in two cases:

- The pull request changes the app or the library, no note of an unreleased block changed, and the
  description has no line `Reader change: none`, with nothing, punctuation or "because" after "none". A
  new order or a date is not a changed note. The paths that count are at the top of the script. All of
  `crates/xtask/` is among them, because it builds the site. The version files and the tests in a crate's
  `tests/` folder are not.
- The block of a release that has a tag changed. Only the text at the tag can be put back.

The check reads the description when it runs. An edit of the description alone starts no run, so after you
add the sentence, run the failed job again: `gh run rerun RUN_ID --failed`. A green result also stays when
the sentence is removed later, so a reviewer reads the description.

A pull request can also pass, and merge after the release that tagged its block. Readers would never see
that note. The next promotion compares each released block with its tag and stops. Then put the old text
back, and move the note to the newest block.

To try it before you push:

```sh
python3 scripts/check-changelog.py            # without a pull request
python3 scripts/check-changelog.py --pr 1034  # with the description of this one
```

## Where the built site runs

The files in `dist/` name each other by relative addresses, so one build runs at `/`, at `/cast-iron/`
(the public site) or in a deeper folder, and the release archive can be unpacked anywhere. A host needs:

- `https`, or `http://localhost`;
- `.gz` files sent as they are, without a `Content-Encoding` header;
- a redirect from the folder without its last `/` to the folder with it, as GitHub Pages does;
- one copy on each origin (scheme, host name and port). Copies in two folders of one origin share the
  stored library, stars and active books, and an update of one can delete what the other needs
  ([decision](decisions/2026-12-25-one-build-runs-in-any-folder.md)).

`web/manifest.webmanifest` keeps `"id": "./"`, which a browser resolves against the origin alone. Do not
change it: an installed app of the public site would become a second app.

## Promote a tested commit

Before the push, all of these must hold:

| Gate | Checked by |
|---|---|
| The commit is on `main`, and `release` is behind it | `promote-release.py` |
| The block of every release with a tag is the one at its tag | `promote-release.py` |
| App release: the version has no tag and is not the one on `release`; its block has a note, the pinned corpus tag, and the day of the commit as its date | `promote-release.py` |
| A successful full CI run of this exact commit, on any branch, with green content, site, Chromium and, where the commit's workflow has it, size budget jobs | `promote-release.py` |
| The [upgrade check](#upgrade-check-for-a-format-change), when a format changed | you |
| The whole range is read, including changes from other issues | you |

Use Git, Python 3, and an authenticated GitHub CLI with Actions read access and permission to push
`release`. Run the commands from the repository root.

1. Choose the full SHA of a commit on `main` with a green full **CI** run for exactly that commit. A run
   that several substantial changes shared counts, if it tested this commit ([AGENTS.md](../AGENTS.md),
   "Test scope"). If there is none, start one while `main` still points at the commit:
   `gh workflow run ci.yml --ref main`. If `main` has moved on, push a branch that points at the commit and
   start the run there with `--ref BRANCH`. The `Rust checks` of a pull request are not a full run. Review all
   changes since `release`, including changes from other issues.
2. Preview the promotion. The helper fetches both branches, checks the gates above, and prints the range
   and the diff summary. It does not change your checkout.

   ```sh
   python3 scripts/promote-release.py FULL_MAIN_SHA
   git diff origin/release FULL_MAIN_SHA
   ```

3. Publish the reviewed range:

   ```sh
   python3 scripts/promote-release.py FULL_MAIN_SHA --push
   ```

   This is a normal fast-forward push. It never creates, resets or force-pushes `release`. A missing
   branch, a divergent history, missing CI or a denied push stops it. Do not work around these failures.

GitHub enforces part of this with two rulesets, without exceptions for anyone: `release` cannot be
force-pushed or deleted, and a `v*` tag cannot be moved or deleted. So check the commit before you create
the tag: a wrong tag stays. The rulesets do not cover `library-v*` tags, so never move or delete one.

Do not open a pull request with base `release`. Its button can create commits that exist only on
`release` and block the next fast-forward. To read the range on GitHub, open
`https://github.com/phynics/cast-iron/compare/release...FULL_MAIN_SHA`.

If `release` ever diverges from `main`, bring its history into `main` with a merge-commit pull request,
run the full CI again, and review the combined range. Never rewrite the history of `release`.

To rebuild the current release without moving it:

```sh
gh workflow run pages.yml --repo phynics/cast-iron --ref release
```

Both Pages jobs run only for `refs/heads/release`, and the `github-pages` environment admits only that
branch. Deployments run one after another, so check the SHA of the last successful run. Pages uses GitHub
Actions (`build_type: workflow`). The API still shows `source.branch: main`; that field has no effect.
Do not switch to publishing from a branch folder, which would publish the source.

## Verify publication

1. Read the **Deploy to GitHub Pages** run. Confirm `headBranch: release`, the expected SHA, and a
   successful deploy job:

   ```sh
   gh run list --repo phynics/cast-iron --workflow pages.yml --branch release --limit 5
   ```

2. Open `https://phynics.github.io/cast-iron/` in a fresh browser profile. Check
   asset loading under `/cast-iron/`, install the library, open a known entry,
   then go offline and reload. Check navigation and search, console errors,
   and third-party requests. Use the [verification guide](../.agents/skills/verify/SKILL.md)
   for affected acceptance tests.
3. Request one `.gz` file of the live library:

   ```sh
   curl -s https://phynics.github.io/cast-iron/content/manifest.json   # the version, and the row of the file
   curl -sI https://phynics.github.io/cast-iron/content/VERSION/search.bin.gz
   curl -s https://phynics.github.io/cast-iron/content/VERSION/search.bin.gz | sha256sum
   ```

   The response has `Content-Type: application/gzip` and no `Content-Encoding`. Its length and SHA-256 are
   the `bytes` and `sha256` of its row in the manifest.
4. Check a profile that had the previous release. In Settings, **About Cast Iron**, check for an app update and reload when
   offered. The library update is a separate step. Stars, active books and offline reading must survive
   both, and Settings must show the notes of the release.
5. If a live check fails, do not create the tag. The fix can go out under the same version: promote it
   with `--replace-failed-release` ([Recover a failed release](#recover-a-failed-release)). Without that
   option the helper refuses the version that `release` already has, in case the tag was only forgotten.
   Set the date of the block to the day of the new commit before you start its full CI run.
6. When the live checks pass, create the tag and the GitHub release at the promoted commit. The tag
   marks the version as used, so the next promotion needs a higher one:

   ```sh
   gh release create v1.1.0 --repo phynics/cast-iron --target FULL_MAIN_SHA --title "Cast Iron 1.1" --notes-file NOTES.md
   ```

   The notes hold, in this order: the link to the app; `What is new`, the lines of the block without
   changes, app first and then library; `Known limits`, with what was not tested; a compare link to the
   previous tag; and the statement that the project is unofficial, with its licenses, as in
   [v1.0.0](https://github.com/phynics/cast-iron/releases/tag/v1.0.0).
7. Attach the site to the release: one archive with its SHA-256 file. Pack the Pages artifact of the
   deploy run of step 1. GitHub keeps it for one day, so do this on the day of the deployment.

   ```sh
   gh run download RUN_ID --repo phynics/cast-iron --name github-pages --dir target/pages
   git fetch --tags origin
   python3 scripts/release-archive.py build target/pages/artifact.tar X.Y.Z target/release-archive
   gh release upload vX.Y.Z --repo phynics/cast-iron target/release-archive/cast-iron-site-vX.Y.Z.tar*
   ```

   `build` fails when a library file does not match `content/manifest.json`. It takes the license files
   from the tag.

   Then add Prepared Cast Iron. Take the file from the full CI run that allowed the promotion
   (`CI_RUN_ID`), which built it from the same commit. GitHub keeps it for 14 days.

   ```sh
   gh run view CI_RUN_ID --repo phynics/cast-iron --json headSha   # the promoted commit
   gh run download CI_RUN_ID --repo phynics/cast-iron --name prepared-cast-iron --dir target/prepared
   page=target/prepared/prepared-cast-iron-X.Y.Z.html
   python3 scripts/check-publication.py $page
   python3 scripts/release-archive.py prepared $page target/pages/artifact.tar X.Y.Z target/release-archive
   gh release upload vX.Y.Z --repo phynics/cast-iron target/release-archive/prepared-cast-iron-X.Y.Z.zip*
   python3 scripts/release-archive.py check X.Y.Z
   ```

   `prepared` fails when the library, the notes or the notices in the file are not those of the live site.
   `check` fails when the release lacks one of the four files; the release is not finished until it passes.
   Unpack the zip, open the file from disk in Safari, search, and open an entry. Say in the release entry
   what was tried.
8. Open one pull request with the record:
   - the release entry `docs/status/YYYY-MM-DD-release-X-Y-Z.md`: the full SHA, the compare link, the
     content version, the CI and Pages runs, the local, upgrade and live checks with their results, and
     what was not checked;
   - the lines of `docs/status.md`;
   - new lines of `sources/published-ids.txt` ([Published ids](#published-ids)), or the sentence in the
     entry that there are none.

## Publish a new library only

A library release publishes a new rules library under the app version that is live. Every published file
outside `content/` is the file of that app release, byte for byte: Pages takes it from the release archive
of `vX.Y.Z` and builds nothing. So an installed app offers a library update and no app update
([decision](decisions/2027-01-01-a-library-release-keeps-the-app-files.md)).

The app of `vX.Y.Z` must be able to use the new library. When `SCHEMA_VERSION`, `INDEX_FORMAT_VERSION` or
`DB_VERSION` differs from the tag, or the reader needs new app code, make an app release.

The examples use the app version `1.8.8` and the corpus tag `v1.2.10`.

### Prepare the commit

1. **Pin the corpus** as usual ([AGENTS.md](../AGENTS.md), "Layout"). Keep the version in `Cargo.toml`.
2. **Add a block** without a version at the top of `sources/changelog.toml`:

   ```toml
   [[release]]
   date = "2027-01-15"
   corpus = "v1.2.10"
   library = [
     "One line for a reader.",
   ]
   ```

   The date is the day of the promoted commit. A later release pull request can add it, as for an app
   release. When the newest block is an app release that is not released yet, do not add a library block:
   its notes go in that block, and it ships as an app release. An app pull request that comes after an
   unreleased library block moves the `corpus` and `library` lines into its app block.
3. **Start the full CI run** on the merged commit, as for an app release.
4. **Build the site that Pages will publish**, on the commit:

   ```sh
   gh release download v1.8.8 --repo phynics/cast-iron --pattern 'cast-iron-site-v1.8.8.tar*' --dir target/released-site
   (cd target/released-site && sha256sum -c cast-iron-site-v1.8.8.tar.sha256)
   cargo xtask content
   cargo xtask library-site target/released-site/cast-iron-site-v1.8.8.tar    # writes dist/
   ```

5. **Check that the released app takes the new library.** CI tests the app of the commit, not that of the
   tag. Use the files that readers will get:
   - Unpack `cast-iron-site-v1.8.8.tar` and serve its `cast-iron` folder with `tests/e2e/server.mjs`
     (`E2E_DIST=FOLDER`). Install its library in a browser profile and star an entry.
   - Stop that server and serve `dist/` on the same address. Settings must offer the library update and no
     app update. Update the library, then search, open a changed entry, go offline and reload.

   Then run the tag's own reader on every entry:

   ```sh
   git worktree add --detach ../cast-iron-app v1.8.8
   (content="$PWD/generated/content"; cd ../cast-iron-app &&
     cargo xtask entries-round-trip "$content" && cargo xtask stat-blocks "$content")
   ```

   `entries-round-trip` compares bytes, so it also fails on a new field that the old app ignores. When
   either command fails, find the cause. If the library has data that the app of the tag does not know,
   make an app release.

**When `main` already has a higher version that is not released**, start from `release`, as
[an urgent fix](#ship-an-urgent-fix) does. Branch from `origin/release`, make steps 1 and 2 there, and merge
to `main` with a merge commit. In the conflict, keep the version of `main` and put the library block below
the unreleased block. If the unreleased block has an earlier date, remove that date; its release pull request
sets it again. The corpus tag of that block must not be lower than the new one, and it must not repeat
the `library` lines of the same tag. Then run steps 3 to 5 on the release commit, not the merge, with a branch on it for
the CI run ([step 4 of an urgent fix](#ship-an-urgent-fix)), and promote that commit. The branch must hold this procedure: when `release` is from before it, cherry-pick the
change that added it (#1446) first.

### Promote and publish

Run the same preview and push as for an app release ([Promote a tested commit](#promote-a-tested-commit)).
`promote-release.py` sees from the newest block that it is a library release, and requires all of these:

- The commit is on `main`, and `release` is behind it.
- The workspace version has its tag `vX.Y.Z`, it is the newest such tag, and `release` has that version.
- The newest block has no version, names the pinned corpus tag, has library notes only, and has the day of
  the commit as its date.
- The corpus tag is higher than the one that `release` pins, and it has no `library-` tag. A library
  release that failed can keep its corpus tag with `--replace-failed-release` (see below).
- `SCHEMA_VERSION`, `INDEX_FORMAT_VERSION` and `DB_VERSION` are those of `vX.Y.Z`.
- The block of every release with a tag is the one at its tag.
- The same green full CI run of this exact commit.

`pages.yml` asks the same script which kind of release the commit is (`--kind`). For a library release it
compiles the library, downloads `cast-iron-site-v1.8.8.tar` and its `.sha256` from the GitHub release,
checks them, and runs `cargo xtask library-site` instead of `build-site`. A missing or different archive
stops the job, and the previous site stays live.

### Verify and record

1. Check the Pages run and the live site as in [Verify publication](#verify-publication), steps 1 to 4. A
   profile with the previous library must offer the library update and no app update, and Settings must show
   the new notes.
2. Create the tag and the GitHub release at the promoted commit. `--latest` matters: the single HTML file
   links to the latest release.

   ```sh
   gh release create library-v1.2.10 --repo phynics/cast-iron --target FULL_MAIN_SHA --latest \
     --title "Cast Iron rules library v1.2.10" --notes-file NOTES.md
   ```

3. Attach the site, as in step 7 there, with both versions. `build` also fails when a file outside
   `content/` differs from the archive of the app release.

   ```sh
   gh run download RUN_ID --repo phynics/cast-iron --name github-pages --dir target/pages
   git fetch --tags origin
   python3 scripts/release-archive.py build target/pages/artifact.tar 1.8.8 target/release-archive \
     --library v1.2.10 --app-archive target/released-site/cast-iron-site-v1.8.8.tar
   gh release upload library-v1.2.10 --repo phynics/cast-iron target/release-archive/cast-iron-site-v1.8.8-library-v1.2.10.tar*
   ```

4. Add Prepared Cast Iron from the CI run of the commit. That run built the app of this one file from the
   source of the commit. So first list what differs from the tag in the code of the app:

   ```sh
   git diff --stat v1.8.8 FULL_MAIN_SHA -- crates/web crates/schema crates/search crates/sort web \
     crates/xtask/src/single_file.rs Trunk.toml Cargo.toml Cargo.lock rust-toolchain.toml .cargo ':!crates/*/tests/*'
   ```

   When it lists a file, or when `prepared` says that files differ, do not use the file of CI: copy
   `generated/content` into the worktree of the tag (`../cast-iron-app`), run `cargo xtask single-file`
   there, and set `page` below to that file instead of the download.

   ```sh
   gh run download CI_RUN_ID --repo phynics/cast-iron --name prepared-cast-iron --dir target/prepared
   page=target/prepared/prepared-cast-iron-1.8.8.html
   python3 scripts/check-publication.py $page
   python3 scripts/release-archive.py prepared $page target/pages/artifact.tar 1.8.8 target/release-archive \
     --library v1.2.10
   gh release upload library-v1.2.10 --repo phynics/cast-iron target/release-archive/prepared-cast-iron-1.8.8-library-v1.2.10.zip*
   python3 scripts/release-archive.py check 1.8.8 --library v1.2.10
   ```

5. Record it as in step 8 of [Verify publication](#verify-publication), with new
   [published ids](#published-ids). Remove the worktree: `git worktree remove ../cast-iron-app`.

If the release fails, do not create the tag.

- **The build or the deployment failed**, so no reader got the library: fix the fault and promote the new
  commit with the same corpus tag and `--replace-failed-release`. Set the date of the block to the day of
  that commit, and start a new full CI run on it.
- **The library is wrong**: correct it, give it a higher corpus tag, and release that.

After a library release, the source on `release` can be newer than the app that readers have. The live app is
that of the tag `vX.Y.Z`.

## Ship an urgent fix

A fix is urgent when the app does not open or install, loses saved data, fails offline, or shows
something that it must not publish. Everything else goes out with an ordinary release of `main`.

**When `main` can ship:** merge the fix, then release `main` as usual. This is the normal way, and a
reason to keep `main` close to releasable.

**When `main` cannot ship:** fix the published version. Readers then get only the fix. They keep their
library, unless the fault is in it.

1. Branch from `origin/release`. After a library release, `release` can hold app changes that readers do not
   have. Compare the tag `vX.Y.Z` of the live app with `origin/release`, on the paths that
   [the check of the single HTML file](#verify-and-record) lists. Revert on your branch what readers must
   not get yet; step 3 brings it back on `main`. Make the fix. Do not raise a format. Change the corpus pin only when
   the fault is in the library: in `cast-iron-data`, tag the corrected content of the live pin under a
   higher corpus tag, pin that one, and write its `library` line.
2. Raise the third number above the live version, and add a dated block for it above the live one. Note
   the last commit: it is the release commit, and its day must be the date of the block. Until 1.1.0 ships there is no live block: v1.0.0 has the
   version `0.1.0` in `Cargo.toml` and no `sources/changelog.toml`. Set the version to `1.0.1`, and add the
   file with a dated block for it.
3. Open a pull request to `main` and merge it like any other, on a review and `Rust checks`. In the
   conflict, merge `main` into the branch, keep the version of `main`, and put the block of the fix below
   the unreleased one. Three rules of `cargo xtask check` can need more in the same merge:
   - The version of `main` must be higher than that of the fix. If it is not, raise it in `Cargo.toml` and
     in the unreleased block.
   - The corpus tag of `main` must not be lower than that of the fix. If the fix changed the pin, `main`
     needs a corpus tag that is at least as high and also holds the correction.
   - The unreleased block must not have an earlier date than the fix. If it has one, remove it; the
     release pull request of `main` sets it again.

   If step 1 reverted changes, the merge would take them out of `main` too. After you merge `main` into the
   branch, run `git revert` on each of those revert commits. The release commit is the one before that merge.

   Use a merge commit, so that the release commit becomes part of the history of `main`.
4. Start the one full CI run that every promotion needs, on the release commit. It is not the newest
   commit of `main`, so keep a branch on it and start the run there:
   `gh workflow run ci.yml --ref BRANCH`.
5. Promote the release commit, not the merge, and verify it like any release. The helper runs from your
   checkout, so use the one on `main`: `release` can hold an older helper.

## Recover a failed release

If the build or the deployment fails, the previous site stays live. Read the failed job. For a passing
fault, rerun the failed run if its SHA is still the intended release, or dispatch `pages.yml` on
`release` as shown above. Verify the SHA of the deployment. For a fault in the code, fix it and promote the
new commit under the same version with `--replace-failed-release`.

For a fault that readers have, move forward. What can be taken back depends on the release:

| The release changed | Can it be taken back? |
|---|---|
| Only the app | Yes. A revert with a higher version reaches readers as an ordinary update. |
| The library, with the same `SCHEMA_VERSION` | Yes. The app offers every library that differs from the installed one, also an earlier one, as a full download. |
| `SCHEMA_VERSION` | No. An older app cannot read the installed library and asks the reader to download again, which fails offline. Fix forward. |
| `INDEX_FORMAT_VERSION` | No. An older app cannot read the installed search index. Fix forward. |
| `DB_VERSION` in `crates/web/src/store.rs` | No. A browser does not open a newer database for older code. Fix forward. |

To revert a change:

1. Create a fix branch from current `origin/main`, or from `origin/release` when `main` cannot ship
   ([Ship an urgent fix](#ship-an-urgent-fix)). Link the regression issue.
2. Run `git revert BAD_COMMIT_SHA` for each identified change, newest first.
   For a merge commit, inspect its parents and use `git revert -m 1 MERGE_SHA`
   only when parent 1 is the intended baseline. Resolve conflicts and inspect
   the complete diff. Keep the release workflow, deployment policy, and format
   compatibility fixes. Do not restore the entire repository to an old tree.
3. Give the fix its own version when the regression shipped under a tagged one. A revert can take
   the used version and its notes back into the tree, and the helper refuses a used version. Keep
   `sources/changelog.toml` as it is on `main`, or restore it from there; raise the third number of
   `version` in `Cargo.toml` above the last `v<version>` tag; and add a dated block for it with a note
   that says what the fix does for a reader. Do not remove or edit the block of the bad release:
   readers have it installed. To take back a corpus pin, tag the good content again under a higher
   corpus tag and pin that one, because `cargo xtask check` refuses a corpus tag that is older than
   the one in the block below.
4. Run `cargo xtask check` and the affected built-site/browser checks. For content
   changes, recompile before building and verify upgrade compatibility.
5. Release it from `main`, or as [an urgent fix](#ship-an-urgent-fix).

Do not reset `release` backward or redeploy an old commit as a shortcut. Reverting files does not undo
what is stored on a device, and an offline device can keep the previous app until it reconnects and the
reader taps Reload. Keep the readers for formats that were published. Clearing site data deletes stars and
libraries and is not a recovery step.

## Upgrade check for a format change

Run this before the promotion of a release that raises `SCHEMA_VERSION`, `INDEX_FORMAT_VERSION` or
`DB_VERSION`, or that changes how `web/sw.js` or the installer stores files. Use Chromium and WebKit, one
profile in each, at phone size ([verification guide](../.agents/skills/verify/SKILL.md)).

1. Build the published release in a worktree of its own, keep a copy of its library, and serve it. After a
   library release, `origin/release` is not the source of the live app. Unpack and serve the site archive of
   that library release instead.

   ```sh
   git worktree add --detach ../cast-iron-release origin/release
   cd ../cast-iron-release
   cargo xtask fetch-sources && cargo xtask content
   cargo xtask build-site                 # up to 1.2.0: add --public-url /cast-iron/
   cp -R dist/content ../previous-content
   node tests/e2e/server.mjs
   ```

   Open `http://127.0.0.1:4318/cast-iron/`. Install the library, star entries that the change touches,
   change the active books, and leave a Continue reading point.
2. Stop that server. Build the new version in its own checkout with `cargo xtask content` and
   `cargo xtask build-site`, and serve it on the same address, because the browser keeps the profile by address. The old app must keep
   its library. When the schema rises, it must refuse the new library with the message that asks for an app
   update.
3. Reload into the new app. It must open the old library, also offline.
4. Start the library update and interrupt it with the `stall` hook of the test server. The old library
   must stay active. Resume must finish the update and fetch only the missing files.
5. After activation, the stars, active books and reading point are kept, **Verify library** passes, an
   offline reload works, and the old cache is gone.
6. In a fresh profile, damage one file with the `corrupt` hook. The install must stop with an error, offer
   Retry and activate nothing.

A finished example with the hook commands is the schema 7 to 8 check in the
[older runbooks](research/release-runbooks-before-v1.md#schema-7-to-8-upgrade-check). Put the result in
the pull request that raises the format and link it from the release entry.

## Published ids

`sources/published-ids.txt` lists every id that a published library has used: the 9,968 legacy
PSRD ids and the `ref/` ids of the canonical library. `cargo xtask content` fails when a listed
id is neither an entry nor an `aliases.toml` row whose target is an entry, so an edit in the
corpus cannot silently break a bookmark. A retired alias row does not count.

After a library is published and verified, record its ids:

```sh
cargo xtask content
cargo xtask published-ids
git add sources/published-ids.txt
```

The command adds the ids of `generated/content` (every entry id and every alias `old` id) to
the file and keeps it sorted. Run it on the released commit, and commit the added lines with the
release entry. The file only grows: never delete or edit a line. An id that must truly go away needs an `aliases.toml` row
that sends it to a live entry.

## Size budget

`sources/size-budget.toml` controls three measurements in bytes. Both library limits remain in force
during early v2 development.

- `library_bytes`: what a device downloads and stores. `cargo xtask size-budget` reads it from the
  manifest of `generated/content`: `total_bytes` (the sum of the stored `.gz` files) plus the size
  of `manifest.json`. It does not sum the files on disk, because `generated/content` holds both
  layers (the decoded files and the `.gz` files) and only the `.gz` files are published.
- `largest_file_bytes`: the largest *decoded* file (`search.bin`), because the decoded size sets
  the memory peak of a read.
- `wasm_bytes` measures the WASM binary in `dist/`. During early v2 development,
  `"report-only"` prints its size without enforcing a ceiling. Restore a numeric byte limit
  when the feature set stabilizes. See the [v2 budget decision](decisions/2026-12-30-v2-wasm-budget.md).

The CI **Size budget** job runs
`cargo xtask size-budget` on the output of **Build the site**, and fails when a measurement exceeds
its numeric limit. The browser jobs do not need it, so a run over the limit still shows their results. It is red,
and `promote-release.py` refuses it. The message names each overrun.

To raise a limit, change that one line in the pull request that makes the build larger, and say
in the description why it grew. A reviewer approves the line. Do not raise a limit to make a build
pass without a reason: a corpus pin that adds a book is a reason; a dependency that adds 200 KB of
WASM needs a second look first.

## Compile gates

`cargo xtask content` runs every gate before it publishes the library: the corpus check, the
published-id and book-slot guards, validation, and the reachability check. The reports are
written earlier, so a failed run leaves them for the author.

One compile at a time writes to `generated/content`. The compiler takes the lock file
`generated/content.lock` (pid, start time and a nonce) with an atomic create before it recovers, writes or
publishes, and removes it when it ends, on success and on failure. A second compile into the same
directory stops at once, names the holder and the time, says nothing was changed, and does not
wait. Run `cargo xtask content` from one shell at a time. Nothing guards the reports directory,
which a second compile with the same `--reports` would overwrite.

A compile that is killed (SIGKILL, a power loss, an abort) leaves the lock file, and every later
compile fails with the message above until you delete it. Manual recovery:

1. Confirm that no compile is running (`pgrep -af cast-iron-compile`, which matches the full command line because Linux cuts a process name to 15 characters and `cast-iron-compile` has 17, or look at the CI job).
2. Delete `generated/content.lock`. The message prints the path.
3. Run `cargo xtask content`. Its first step repairs an interrupted handoff (below).

The compiler never decides that a holder is dead. Deleting the lock of a compile that is still
running lets two compiles write one directory, which can destroy the library. An empty or
unreadable lock file (a compile killed while it wrote the file) is handled the same way.

Under the lock, the library reaches `generated/content` in four steps: write
`generated/content.staging` (the manifest last), rename `generated/content` to
`generated/content.backup`, rename the staging directory to `generated/content`, delete the
backup. What this guarantees, for one compile at a time:

- A failed gate, or an error while the staging directory is written, leaves the previous
  `generated/content` as it was, and a failed first compile leaves no `manifest.json`.
- An interruption (a killed process or an I/O error) between the steps leaves a state that the
  next `cargo xtask content` repairs at its start, once a lock left by a killed process is deleted. When a backup exists it finishes the move if the
  staging library is whole, and restores the backup if it is not; it removes a leftover backup once
  `generated/content` is whole. "Whole" means the manifest passes the installer's structural check
  and every listed file has the listed size and SHA-256, so a damaged copy is never kept over a good
  one. It stops, and names the directories, when `generated/content` holds something that is not a
  Cast Iron library or when no whole copy is left.
- A compile that stops after it finished the staging directory but before the first rename has no
  backup, so recovery discards that staging directory and the next compile builds it again.
- Two renames are not one: between them `generated/content` does not exist, and `build-site` then
  compiles again (or the repair above runs first).
- There is no `fsync`, so nothing is promised about a power loss or a crash of the host. After
  one, `build-site` finds a file that differs from the manifest and asks for a new compile.

`build-site` checks the library it is about to use. It reads `manifest.json` as a typed manifest
and applies the structural check of the installer (`cast_iron_schema::manifest_check`: known
schema, valid version, safe and unique paths, required files, consistent total), then compares
the size and SHA-256 of every listed file. That shows the directory is the library its manifest
describes. It does not show that the library passed the gates; the compiler guarantees that by
never writing a manifest after a failed gate.

`pages.yml` runs the compile once, outside the three-attempt loop, so a retry repeats only the
Trunk build and never re-runs a failed gate.

## Older procedures

The runbooks of finished migrations are in
[release-runbooks-before-v1.md](research/release-runbooks-before-v1.md): the PSRD library from the tag
`psrd-last-buildable`, the schema 7 to 8 check, and the start of the `release` branch. Never delete or
move that tag.
