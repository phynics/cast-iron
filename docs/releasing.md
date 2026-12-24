# Publish a release

`main` integrates development. `release` contains the selected publication
history. `.github/workflows/pages.yml` builds and publishes pushes to `release`.
Both jobs require `refs/heads/release`, including manual dispatch. CI still
checks pushes and pull requests on all branches.

Pages uses **GitHub Actions**, not branch-folder publishing. The `github-pages`
environment must allow only the branch `release`, with no matching tag rule.
The Pages API can retain `source.branch: main` as legacy metadata while
`build_type` is `workflow`. That field does not select Actions artifacts.
Keep `build_type: workflow`; changing to branch-folder publishing would publish
repository source rather than the Trunk distribution. See
[GitHub's Pages API](https://docs.github.com/en/rest/pages/pages#update-information-about-a-github-pages-site)
and [environment rules](https://docs.github.com/en/actions/how-tos/deploy/configure-and-manage-deployments/manage-environments).

## Prepare the version and its notes

Settings shows the app version and what each release changed. Both come from the commit that is
promoted: the workspace `version` in `Cargo.toml`, and the first block of `sources/changelog.toml`
(the comment at the top of that file explains its fields).

1. **Raise the version** in the first pull request after a release that changes something a reader
   can notice. Set `version` in `Cargo.toml`, run `cargo xtask check` once so that `Cargo.lock`
   follows, and add a block without a date at the top of `sources/changelog.toml`. The second
   number goes up for new features, the third for fixes and library updates. The first changes only
   when the owner decides it. A feature that joins a planned fix release raises the second number
   instead.
2. **Add a note** to that block in each later pull request that a reader can notice. A corpus pin
   sets `corpus` to the new tag and writes the `library` notes. Library notes belong to a corpus
   tag, so a compiler change that alters the library under the same tag is described in `app`.
3. **Add the date** of the release in the last pull request before the promotion, and read the
   block once more as a reader. Then start the full CI run on the merged commit.

Every promotion after a tagged release needs a higher version and a dated block with a note, also
when a reader notices no change. In that case raise the third number and say so in the `app` notes,
for example "Maintenance only. Nothing changes for you."

`cargo xtask check` validates the file, and fails when its newest block does not name the corpus tag
of `sources/corpus.toml`. The promotion helper refuses a commit when its version already has a
`v<version>` tag on GitHub, or when its newest block belongs to another version, has no date, has no
notes, or names another corpus tag than `sources/corpus.toml`.

## Promote a tested commit

Use Git, Python 3, and an authenticated GitHub CLI with Actions read access and
permission to push `release`. Run the commands from the repository root.

1. Choose a full commit SHA on `main` with a successful full **CI** run for
   that exact commit. A full run happens once a day, before a release, and after a
   substantial change, which several can share (`AGENTS.md`, "Test scope"); if the chosen commit has none, start one while `main` still points at it with
   `gh workflow run ci.yml --ref main`. Review all commits and changes since `release`, including changes
   from other issues. A green feature-branch run is not the main integration run.
   If the range includes the canonical default switch, confirm the alias-capable
   shell from the previous PSRD release is already live and verified. An old shell
   cannot resolve canonical bookmarks; publish and verify it before this promotion
   (design section 6.5). The PSRD library no longer builds on `main`; build it from
   the tag (see [Publish the PSRD library first, from the tag](#publish-the-psrd-library-first-from-the-tag)).
2. Preview the promotion from the repository root:

   ```sh
   python3 scripts/promote-release.py FULL_MAIN_SHA
   ```

   The helper fetches both branches, checks ancestry, the version and its notes,
   and main CI, and prints the range and diff summary. It does not change your checkout. Inspect the full
   diff with `git diff origin/release FULL_MAIN_SHA`.
3. Publish the reviewed range:

   ```sh
   python3 scripts/promote-release.py FULL_MAIN_SHA --push
   ```

   This uses a normal fast-forward push. It never creates, resets, or force-pushes
   `release`. A missing branch, divergent history, missing CI, or denied push
   stops promotion. Do not bypass these failures with a reset or force push.
4. Link the range, issues, and exact SHA in the migration issue or a release
   record. For a GitHub review page, open a promotion PR with base `release` and
   head `main`, inspect its exact range, then use the helper at the reviewed SHA.
   Publish with the helper rather than the promotion PR's Merge button. Merge,
   squash, and rebase operations can create release-only commits that prevent
   the next fast-forward promotion. If existing release history diverges from
   main, integrate that history into main through a merge-commit PR, rerun main
   CI, and review the combined range before retrying. Never rewrite release
   history or change repository rules just to use the helper.

There is no automatic promotion from `main`. To rebuild the current release
without moving it:

```sh
gh workflow run pages.yml --repo phynics/cast-iron --ref release
```

Dispatch on `main`, a tag, or another branch skips both jobs once the guarded
workflow is installed. The environment restriction also blocks the old main
workflow during migration. The Pages concurrency group remains `pages` with
cancellation disabled, so deployments are serialized. A queued older release
can finish first; verify the final successful run's SHA, not just any green run.

## Publish the PSRD library first, from the tag

The upstream import was removed from `main` after the library moved to the pinned
plain-text corpus. The git tag `psrd-last-buildable` (commit
`9800663202f4cb9bcd4fad1af43c5ebf884b4a09`) is the last commit that builds the PSRD
library from PSRD-Data and Pathfinder Data 1e. The first release step publishes the
alias-capable shell on the PSRD library from that tag (design section 6.5); the canonical
library follows from `main` in a second step. Nothing on `main` builds the PSRD library, so
never delete or move the tag.

The commands use two checkouts that sit next to each other. Replace the names if yours
differ, but keep both outside any other repository:

- `../cast-iron` is your checkout of this repository on `main` (the **main checkout**).
- `../cast-iron-psrd` is a new worktree of the tag (the **tag worktree**).

Run each command from the directory in its `cd` line. The tag worktree needs the same tools
as `main`: Rust, Trunk, Node, and Python 3.

1. **Build the canonical library on `main`.** The upgrade check below needs it, and the
   second release step publishes it.

   ```sh
   cd ../cast-iron
   git switch main && git pull --ff-only
   cargo xtask fetch-sources
   cargo xtask content
   ```

   This writes `../cast-iron/generated/content/`. The build fails if an id listed in
   `sources/published-ids.txt` no longer resolves.

2. **Build the PSRD library in a worktree of the tag.**

   ```sh
   cd ../cast-iron
   git fetch origin tag psrd-last-buildable
   git worktree add --detach ../cast-iron-psrd psrd-last-buildable
   cd ../cast-iron-psrd
   cargo xtask fetch-sources
   cargo xtask content --psrd
   ```

   `fetch-sources` at the tag downloads the pinned PSRD-Data and Pathfinder Data 1e archives
   and the corpus into `.cache/sources`. `content --psrd` writes the library
   `vcdd730994d863e50` (9,990 entries) to `generated/psrd/`.

3. **Check that the canonical library resolves every id the PSRD release published.** Run the
   tag's script, because `main` no longer ships it or its legacy-id snapshot, and name the
   main checkout's library by path:

   ```sh
   cd ../cast-iron-psrd
   python3 scripts/check-library-upgrade.py generated/psrd ../cast-iron/generated/content
   ```

   It must exit 0 and report `"missing_ids": 0`, `"unresolvable_ids": []`, `"alias_problems": 0`,
   and `"dangling_references": 0`. The aliases it resolves are the compiled form of
   `aliases.toml` in the corpus. For `main` at `9800663` it reports 9,968 old ids and 0 of each
   problem.

4. **Prepare the release commit from the tag.** The Pages workflow at the tag builds the
   canonical default. Make one commit that builds the PSRD library instead:

   ```sh
   cd ../cast-iron-psrd
   git switch -c release-prep-psrd
   ```

   In `.github/workflows/pages.yml`, change one line in the `Build the site` step:

   ```diff
   -            cargo xtask build-site --public-url /cast-iron/ && exit 0
   +            cargo xtask build-site --psrd --public-url /cast-iron/ && exit 0
   ```

   and update the comment above the step to say that `build-site` compiles the PSRD library
   (`--psrd`). Change nothing else. The dataset cache needs no new key: the step
   `Read the pinned dataset commits` keys `.cache/sources` on
   `psrd-data-<PSRD-Data commit>-pf-<Pathfinder Data 1e commit>`, and `--psrd` reads the same
   two archives that `fetch-sources` downloads (the corpus lands in the same directory and is
   verified by tree hash whatever the cache holds). Commit it:

   ```sh
   git commit -am "Build the Pages site from the PSRD library"
   git push origin release-prep-psrd
   ```

5. **Verify the prepared commit before it goes near `release`.** Pages only deploys from
   `release`, so dispatching `pages.yml` on the prep branch skips both jobs. Verify in the tag
   worktree and with the tag's own full CI instead:

   ```sh
   cd ../cast-iron-psrd
   cargo xtask build-site --psrd --public-url /cast-iron/
   python3 scripts/check-publication.py
   npm --prefix tests/e2e ci
   CAST_IRON_CONTENT=generated/psrd npm --prefix tests/e2e test -- reference search install legal \
     --project=chromium \
     --grep-invert "Publication filter|Publication name box|Equal relevance ranks|creature spell lists use readable"
   gh workflow run ci.yml --repo phynics/cast-iron --ref release-prep-psrd
   ```

   `check-publication.py` must exit 0 and the Chromium run must pass (30 tests). The full
   suite does not run against the PSRD library at the tag: `entry-header.spec.ts` needs an
   entry that several books publish, and the PSRD library has none, so Playwright stops at
   load. The four excluded names are the product-line and tier tests plus one
   creature-formatting test, which expect data the PSRD library lacks. Wait for the
   `ci.yml` run on `release-prep-psrd` to succeed, including its PSRD determinism steps. Record
   the exact prep commit SHA, the library version `vcdd730994d863e50`, and these results in
   the migration issue.

6. **Publish it.** `scripts/promote-release.py` accepts only a commit that is an ancestor of
   `origin/main` and has a successful `ci.yml` run on `main` for that exact SHA. At publication the
   prep commit was neither, so the helper refused it. Step 7 later makes it an ancestor of `main`,
   but it never gets a `main` CI run, so the helper still refuses it. The owner chose a one-time fast-forward push of the verified
   prep commit (decided 2026-11-06 in #127; see `docs/decisions/2026-11-06-two-step-release.md`). The helper stays unchanged:

   ```sh
   git push origin PREP_SHA:refs/heads/release
   ```

   `release` must be an ancestor of the prep commit, so the push never resets or forces. The
   2026-11-06 release used this push once, for `ae032ba`. Any later PSRD-first release needs a new
   owner decision.

   The push triggers `pages.yml` from the prep commit. Then follow
   [Verify publication](#verify-publication) for the exact SHA, and check the installed shell
   and library as that section describes.

7. **Bring the release history into `main`.** The canonical promotion requires `origin/release`
   to be an ancestor of the promoted `main` commit, which the prep commit is not yet. Integrate
   it with a merge commit that keeps the tree of `main` unchanged, so the `--psrd` workflow edit
   never reaches `main`:

   ```sh
   cd ../cast-iron
   git fetch origin
   git switch -c integrate-psrd-release origin/main
   git merge --no-ff -s ours origin/release -m "Integrate the PSRD release history"
   git diff --stat origin/main HEAD
   git push -u origin integrate-psrd-release
   ```

   `git diff --stat origin/main HEAD` must print nothing. Open a PR to `main` and merge it with
   a merge commit (not squash or rebase). Then start a full CI run on the new `main` head
   (`gh workflow run ci.yml --ref main`) and promote that SHA with
   [Promote a tested commit](#promote-a-tested-commit).

8. **Clean up.**

   ```sh
   cd ../cast-iron
   git worktree remove ../cast-iron-psrd
   ```

   Keep the tag and the `release-prep-psrd` branch until the canonical library is live and
   verified.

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
the file and keeps it sorted. Commit the added lines with the release record. The file only
grows: never delete or edit a line. An id that must truly go away needs an `aliases.toml` row
that sends it to a live entry.

## Size budget

`sources/size-budget.toml` holds three limits in bytes. Each is the size measured on a build plus
about 5%:

- `library_bytes`: what a device downloads and stores. `cargo xtask size-budget` reads it from the
  manifest of `generated/content`: `total_bytes` (the sum of the stored `.gz` files) plus the size
  of `manifest.json`. It does not sum the files on disk, because `generated/content` holds both
  layers (the decoded files and the `.gz` files) and only the `.gz` files are published.
- `largest_file_bytes`: the largest *decoded* file (`search.bin`), because the decoded size sets
  the memory peak of a read.
- `wasm_bytes`: the WASM binary in `dist/`.

`library_bytes` and `largest_file_bytes` were reset on 2026-11-27, when the library became gzip
files (schema 8, `docs/decisions/2026-11-27-precompressed-library.md`): the library is about
44.6 MB and `search.bin` about 68.8 MB decoded. The CI **Build the site** job runs
`cargo xtask size-budget` after the site build, and the job fails when any measure is over its
limit. The message names each overrun.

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

## Schema 7 to 8 upgrade check

Schema 8 ships and stores the library precompressed, as `.gz` files
(`docs/decisions/2026-11-27-precompressed-library.md`). Run this check before the promotion that
ships slice 3 of #746 (the compiler writing schema 8), from a profile on the previous release, so
that a schema-7 library and its saved data meet the new shell and the compressed library. Steps 1 to
6 run locally in Chromium and WebKit, step 7 on the iPhone simulator, and step 8 after the
deployment. Drive the app by hand
([verification guide](../.agents/skills/verify/SKILL.md), section 3), and compare each step with its
expected result.

Keep the previous release's `content/` directory outside `dist/` and `generated/`, as
`../previous-content/` below, so that the uncompressed library can be installed again
([verification guide](../.agents/skills/verify/SKILL.md), "Corpus and schema changes").

1. **Install the previous release.** Build the last published release in a detached worktree of
   `origin/release`, keep its library, and serve it:

   ```sh
   git worktree add --detach ../cast-iron-release origin/release
   cd ../cast-iron-release
   cargo xtask build-site --public-url /cast-iron/
   cp -R dist/content ../previous-content
   node tests/e2e/server.mjs
   ```

   In Chromium and WebKit, open `http://127.0.0.1:4318/cast-iron/` in a fresh profile, install the
   library, star entries, change the active books, open a chapter URL such as
   `#/browse/book/core-rulebook/getting-started` (for Continue reading), and open an entry. The
   active library is schema 7.

2. **Serve the new build.** From the main checkout, build and serve it on the same origin and port:

   ```sh
   cd ../cast-iron
   cargo xtask build-site --public-url /cast-iron/
   node tests/e2e/server.mjs
   ```

   Open the same profile and run the explicit update check (Settings → Check now), plus the daily
   check. The explicit check refuses the schema-8 manifest with the reload message; the daily
   check ignores the error, records `update_check` with `known_version: null`, and shows no
   message. `curl -s http://127.0.0.1:4318/__test/state` lists `content/manifest.json` in its log
   and no `.gz` file. Settings → Diagnostics, "Device and library", still shows the schema-7
   library: the `library:` line reads `content format 7`, and `library id:` names the schema-7
   content version.

3. **Apply the shell update.** Reload when the app offers it. The new shell opens the installed,
   uncompressed schema-7 library before any library update: an entry, a search, the stars and an
   offline reload all work, and the library stays schema 7.

4. **Interrupt the library update.** Set the `stall` hook on one `.gz` file of the new library, start
   the update, and close the page once the request stalls:

   ```sh
   curl -s -X POST http://127.0.0.1:4318/__test/hook \
     -H 'content-type: application/json' \
     -d '{"path": "content/<version>/entries/<shard>.json.gz", "mode": "stall"}'
   ```

   On reopen the old library is active and readable. With #747 merged, Settings shows the paused
   update. Resume skips the cached `.gz` files (`resumed_files` above 0 in Diagnostics) and fetches
   only the remaining uncached files (only the stalled file when one file was stalled).

5. **Check the activated library.** After activation, the progress total and "Size on this device"
   read about 42.5 MB (the app computes binary MiB and labels it `MB`: ~44.5 decimal MB / ~42.5 MiB),
   and the old cache is gone. After reopening the profile (in the same session the browser can
   still report ~263 decimal MB), `navigator.storage.estimate()` drops by about 170 decimal MB.
   Stars, active books, and Continue reading survive. "Verify library" passes, and an offline
   reload works.

6. **Corrupt one file.** In a fresh profile, set the `corrupt` hook on one `.gz` file (the same
   request, with `"mode": "corrupt"`) and start a library install. The install stops with an
   integrity error after its retries and shows a Retry button, and nothing is activated.

7. **Measure a phone.** On the iPhone simulator (iOS 16.4 or later), install the library and record
   the `search.bin` read time that Diagnostics shows. A phone is slower than the desktop browsers
   of the decision's section 4, so this is the real cost of the `DecompressionStream` path.

8. **Check the live `.gz` headers.** After the deployment, request one `.gz` file of the live
   library:

   ```sh
   curl -sI https://phynics.github.io/cast-iron/content/<version>/search.bin.gz
   curl -s https://phynics.github.io/cast-iron/content/<version>/search.bin.gz | sha256sum
   ```

   The response has `Content-Type: application/gzip`, no `Content-Encoding`, and a length equal to
   `bytes` of that row in the live `content/manifest.json`. The SHA-256 equals the row's `sha256`.

The result is the release's `docs/status/YYYY-MM-DD-<slug>.md` entry
([Verify publication](#verify-publication), step 4). It records the schema versions exercised, the
Chromium and WebKit results of steps 1 to 6, the iPhone simulator reading of step 7, and the live
header and hash check of step 8, separate from CI and the deployment. Do not promote until steps 1
to 7 pass.

## Verify publication

1. Read the **Deploy to GitHub Pages** run and its deployment status. Confirm
   `headBranch: release`, the expected SHA, and a successful deploy job:

   ```sh
   gh run list --repo phynics/cast-iron --workflow pages.yml --branch release --limit 5
   gh api repos/phynics/cast-iron/pages
   gh api repos/phynics/cast-iron/environments/github-pages/deployment-branch-policies
   ```

2. Open `https://phynics.github.io/cast-iron/` in a fresh browser profile. Check
   asset loading under `/cast-iron/`, install the library, open a known entry,
   then go offline and reload. Check navigation and search, console errors,
   and third-party requests. Use the [verification guide](../.agents/skills/verify/SKILL.md)
   for affected acceptance tests.
3. Check an existing installed profile separately. In Settings, check for an
   app update and reload when offered. Library download/update is a separate
   action. Verify stars, active books, and offline reading survive both.
   For corpus/schema changes, retain the previous library outside build output
   and complete the upgrade checks before promotion.
4. Add a status log entry, `docs/status/YYYY-MM-DD-<slug>.md`, with local, CI, deployment, and live results separately, and update
   the release lines of `docs/status.md`. Record exact app SHA and content version. A successful YAML check or deployment
   alone does not verify existing offline clients or physical devices.
5. When the live checks pass, create the tag and the GitHub release at the promoted commit. The tag marks
   the version as used, so the next promotion needs a higher one. Write the notes from the block of
   `sources/changelog.toml`:

   ```sh
   gh release create v1.1.0 --repo phynics/cast-iron --target FULL_MAIN_SHA --title "Cast Iron 1.1" --notes-file NOTES.md
   ```

   If a live check fails, do not create the tag. The fix can go out under the same version.

## Recover a failed release

If build or deploy fails, the last successful Pages deployment remains the
baseline. Read the failed job output. For a transient failure, rerun that failed
run only if its SHA is still the intended release. Otherwise dispatch the current
`release` with the command above. Verify the resulting deployment SHA.

For a shipped regression, prefer a forward fix. To revert a change while keeping
history and the release guard:

1. Create a fix branch from current `origin/main` and link the regression issue.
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
5. Open and merge a fix PR to `main`, wait for its exact main CI, then promote
   that SHA with the helper. Review the entire release range: other integrated
   changes may also be included. Verify fresh and existing profiles again.

Do not reset `release` backward or redeploy a historical main workflow as a
rollback shortcut. An older app may not understand a newer installed library,
search index, or saved-data format. Reverting bytes does not undo IndexedDB or
Cache API state, and offline devices may keep the previous shell until they
reconnect and accept Reload. Preserve readers for already-published formats or
ship a forward compatibility fix. Clearing site data deletes local stars and
libraries and is not a routine recovery step.

## Bootstrap and finish this migration

On 2026-11-03, `release` was created at the successfully published main commit
`d48eaa3c8dce901b80a777600ae09238647c41cd`. The existing environment branch rule
was changed from `main` to `release`; no reviewer or timer gate was added.
Pages remains in Actions mode. The live artifact was not replaced by that setup.

The guarded workflow is initially a PR against `main`. After it merges and main
CI succeeds, promote its full SHA using the steps above. The first release push
installs and runs the new workflow. Until then the bootstrap release has the old
workflow: pushes to it do not deploy, and dispatch on `release` can rebuild the
baseline. Main publication is already blocked by the environment rule. Record
first release CI/deployment and live checks in
[#10](https://github.com/phynics/cast-iron/issues/10) before calling rollout complete.
