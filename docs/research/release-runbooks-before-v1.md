# Release runbooks from before v1

These sections stood in [releasing.md](../releasing.md) until 2026-12-24. They describe releases that are done, and no current release needs them. They stay as evidence, and because older decisions and status entries refer to them. The current procedure is [releasing.md](../releasing.md); its upgrade check for format changes comes from the schema 7 to 8 check below.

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
   [Verify publication](../releasing.md#verify-publication) for the exact SHA, and check the installed shell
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
   [Promote a tested commit](../releasing.md#promote-a-tested-commit).

8. **Clean up.**

   ```sh
   cd ../cast-iron
   git worktree remove ../cast-iron-psrd
   ```

   Keep the tag and the `release-prep-psrd` branch until the canonical library is live and
   verified.

## Schema 7 to 8 upgrade check

Schema 8 ships and stores the library precompressed, as `.gz` files
(`docs/decisions/2026-11-27-precompressed-library.md`). Run this check before the promotion that
ships slice 3 of #746 (the compiler writing schema 8), from a profile on the previous release, so
that a schema-7 library and its saved data meet the new shell and the compressed library. Steps 1 to
6 run locally in Chromium and WebKit, step 7 on the iPhone simulator, and step 8 after the
deployment. Drive the app by hand
([verification guide](../../.agents/skills/verify/SKILL.md), section 3), and compare each step with its
expected result.

Keep the previous release's `content/` directory outside `dist/` and `generated/`, as
`../previous-content/` below, so that the uncompressed library can be installed again
([verification guide](../../.agents/skills/verify/SKILL.md), "Corpus and schema changes").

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
([Verify publication](../releasing.md#verify-publication), step 7). It records the schema versions exercised, the
Chromium and WebKit results of steps 1 to 6, the iPhone simulator reading of step 7, and the live
header and hash check of step 8, separate from CI and the deployment. Do not promote until steps 1
to 7 pass.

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
