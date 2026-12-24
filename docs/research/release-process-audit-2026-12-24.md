# Audit of the release process after v1

Made 2026-12-24 for [#1030](https://github.com/phynics/cast-iron/issues/1030), against `main` at `8bbb8cc3` and the live release `v1.0.0` (`d5dd6f8e`). File and line numbers are of `8bbb8cc3`. The pull requests and the 1.1.0 notes are counted up to `41974702`, later the same day. Sources: the repository, and the GitHub API read-only. Nothing was built, and no behaviour was tried in a browser. Where a finding rests on reading code alone, it says so.

The policy that follows from it is in [releasing.md](../releasing.md). On the same day the owner agreed to every proposal except a limit on how often to release; the [decision](../decisions/2026-12-24-release-and-changelog-policy.md) records that. The findings describe the state before it.

## Summary

The path from `main` to readers is sound: every one of the last 30 deployments succeeded, and the promotion script checks the version, the notes, the corpus tag and the CI of the exact commit. The 1.1.0 notes are complete. The gaps are around that path:

| # | Finding | Weight |
|---|---|---|
| 1 | 1.1.0 offers readers a 39 MB library with the version number and date they already have, and no reason, and four of its 15 notes do not work until they take it | High |
| 2 | An urgent fix cannot ship without everything else on `main`, and `main` cannot ship now | High |
| 3 | The CI gate can accept a run without browser tests, and the release guide recommended the step that would cause it | Medium |
| 4 | Nothing enforces the changelog line | Medium |
| 5 | The rules for full CI runs contradicted each other; settled by [#1035](https://github.com/phynics/cast-iron/pull/1035) and the end of the daily run | Medium |
| 6 | A run on `main` cancels another run on `main` | Medium |
| 7 | `release` and the version tags have no protection | Medium |
| 8 | The same facts are written in up to five records, and one copy was wrong | Medium |
| 9 | Four releases in one day, each with a new full library download | Medium |
| 10 | The recovery text did not say which releases can be taken back | Medium |
| 11 | The tag that uses up a version is a separate step by hand | Low |
| 12 | A release has two dates that nothing compares | Low |
| 13 | Half of the release guide described finished migrations | Low |
| 14 | The numbering rule of the corpus ended with v1 | Low |

"High" can reach readers with the next release or blocks a fix for them. "Medium" can let a bad release through, or costs work each time. "Low" is untidy.

## What works and stays

- **Explicit promotion.** `release` moves only by a fast-forward push of a named commit. All 30 deployments listed for 2026-11-17 to 2026-12-23 were pushes to `release`, and all succeeded.
- **The checks of `scripts/promote-release.py`:** the commit is on `main`; the version has no tag; the newest block has a date, a note and the pinned corpus tag. 13 tests cover them and run on every pull request (`ci.yml:63`).
- **The changelog validator** (`crates/corpus/src/changelog.rs:95`): version order, dates, corpus tags, note length, no Markdown or issue numbers. The site build, the compiler and `cargo xtask check` read the file with the same code.
- **The Pages environment** admits only the branch `release`, and both Pages jobs check the ref (`pages.yml:17`, `pages.yml:59`).
- **Upgrade checks for format changes** ran before the promotion for schema 9 to 10 and 10 to 11, in both browser engines.
- **Release entries** are honest: they name the failed runs and what was not tested.
- **The corpus tags** are annotated, each names its pull requests, and says which app version it needs.

## Pull requests since v1.0.0 and the 1.1.0 notes

All 17 pull requests merged into `main` after `d5dd6f8e`, up to `41974702`. "Library" means that the feature needs the new library.

| PR | Change | Can a reader notice it? | Line in the 1.1.0 block |
|---|---|---|---|
| [#1005](https://github.com/phynics/cast-iron/pull/1005) | One JSON reader and one sort; WASM 31.5 KB smaller | No | None, correct |
| [#1006](https://github.com/phynics/cast-iron/pull/1006) | Kind counts in one pass; return to Home 560 to 62 ms on a desktop | Yes | "Home opens faster …" |
| [#1007](https://github.com/phynics/cast-iron/pull/1007) | Quoted phrase tested last | Yes | "Searches for an exact phrase …" |
| [#1009](https://github.com/phynics/cast-iron/pull/1009) | Filter counts without copies | Barely | "The search results page responds a little faster …" |
| [#1010](https://github.com/phynics/cast-iron/pull/1010) | v1.0.0 record and README | No | None, correct |
| [#1017](https://github.com/phynics/cast-iron/pull/1017) | Version and notes in Settings | Yes | Two lines |
| [#1020](https://github.com/phynics/cast-iron/pull/1020) | Long press on Dice selects no text | Yes | "Holding a die to roll it …" |
| [#1021](https://github.com/phynics/cast-iron/pull/1021) | Statistics as in print; shorter notice of a turned-off book | Yes | Two lines |
| [#1022](https://github.com/phynics/cast-iron/pull/1022) | References by kind, limited search | Yes | "An entry lists what it refers to …" |
| [#1023](https://github.com/phynics/cast-iron/pull/1023) | Trap and affliction filters | Yes, with the library | Two lines; the library is not mentioned |
| [#1024](https://github.com/phynics/cast-iron/pull/1024) | Items by price | Yes, with the library | One line; neither the library nor the new Price menu in Search is mentioned |
| [#1025](https://github.com/phynics/cast-iron/pull/1025) | Favored class options by race | Yes, with the library | One line; the library is not mentioned |
| [#1027](https://github.com/phynics/cast-iron/pull/1027) | Stylesheet without comments, 20 KB less to download | No | None, correct |
| [#1028](https://github.com/phynics/cast-iron/pull/1028) | An app update reuses unchanged files and checks each hash | Yes | "An app update downloads only the files that changed …" |
| [#1029](https://github.com/phynics/cast-iron/pull/1029) | Library files hashed outside the WASM memory | Not on its own | None; the memory line of #1036 covers it |
| [#1035](https://github.com/phynics/cast-iron/pull/1035) | Test rules and merge helper | No | None, correct |
| [#1036](https://github.com/phynics/cast-iron/pull/1036) | Search index loads in steps; about 25 MB less memory | Yes | "The app uses less memory, and reacts sooner to a tap …" |

Twelve of the 17 can be noticed, and each has a line. They make up all 15 lines of the block. The lines of #1006, #1007 and #1009 were written later, by #1017, because the file did not exist when they merged. #1036 raised no format, so it needs no new library.

*Judgement:* the block is complete but not yet edited. It opens with "Settings shows the version number of the app", while the largest visible change, the statistics, is tenth. Five lines are about speed, memory or download size. `Their list now takes more than one choice and has a name field` is hard to understand without the page. The release pull request should put it in order.

## The last four releases, step by step

Times are UTC. The guide at that time had no version or changelog step; both came with #1017, after v1.0.0.

| Step | `40935d6d` (v0.1.81) | `bdc645c1` (v0.1.84) | `ba28eb6c` (v0.1.85) | `d5dd6f8e` (v1.0.0, v0.1.86) |
|---|---|---|---|---|
| Failed full runs on the way | 2 | 3 | 1 | 0 |
| Green full run of the exact commit | [51219683405](https://github.com/phynics/cast-iron/actions/runs/51219683405) | [51312344853](https://github.com/phynics/cast-iron/actions/runs/51312344853) | [51405513963](https://github.com/phynics/cast-iron/actions/runs/51405513963) | [51417405669](https://github.com/phynics/cast-iron/actions/runs/51417405669) |
| Pages deployment finished, 23 Dec | 02:02 | 12:00 | 18:47 | 19:47 |
| Upgrade check before the push | Yes, Chromium, no format change | Yes, both engines; again on the published files in Chromium | Not needed | Yes, both engines |
| Live check, fresh profile | Chromium | Chromium | Chromium and WebKit | Chromium and WebKit |
| Live check, profile of the previous release | Chromium | **Not on the live site**; on a local server with the published files | Chromium and WebKit | Chromium and WebKit |
| Published ids | 44 added | None new | None new | **Not stated** |
| Release entry and `docs/status.md` | #963 | #997 | #1002, in the next release | #1010 |
| Tag and GitHub release | Before versions | Before versions | Before versions | 19:50, three minutes after the deployment |

The SHA, the CI run and the Pages run in each entry agree with GitHub. The tag `v1.0.0`, the tip of `release` and the live `sw.js` (`27075d35b99e218c`) name the same release. The three minutes between the deployment and the tag leave open whether all live checks of the entry came first; the entry gives no times, and the rule to tag last is newer than v1.0.0.

One of the last 30 deployments has no entry of its own: `9db40c82` ([run](https://github.com/phynics/cast-iron/actions/runs/50511652299), 2026-12-19). The next entry mentions it. Older entries stay unedited, so nothing is to be done.

## Findings

### 1. The library update of 1.1.0 explains nothing (High)

**Facts.** #1023, #1024 and #1025 change the compiled library while the corpus tag stays `v0.1.86`. The live content version is `v3b4719f8410d25cd`; the CI run of `8bbb8cc3` compiled `v10b853b8dfeedda4` ([run](https://github.com/phynics/cast-iron/actions/runs/51556775514), Content compiler). The app offers every library whose content version differs (`crates/web/src/install.rs:73`) and downloads it whole, because files are stored per version. It labels the offer with the corpus tag, a short hash and the date of the tag. Only the hash differs from the installed library (`crates/web/src/fmt.rs:112`). It shows only notes of a higher corpus tag (`crates/web/src/views/settings.rs:666`), and the validator refuses library notes when the tag did not change (`changelog.rs:132`). All three pull requests say that an older installed library shows none of the new filters or lists.

**Result, from the code, not tried in a browser.** A reader of v1.0.0 updates the app, reads that items can be filtered by price, and does not find the filter. Below that, under "Installed · v0.1.86 (v3b4719f8…) · Released 23 Dec 2026", stands "Update available · v0.1.86 (v10b853b8…) · Released 23 Dec 2026 · 38.9 MB", with no reason to download.

**Fix.** Now: the line of such a feature says that it needs the library update (policy). Before 1.1.0 ships, decided by the owner: change those four lines, and also ship a new corpus tag with library notes. Later: Settings says in one sentence that the same rules were prepared again for new features, when an update has no notes.

### 2. An urgent fix has no way of its own (High)

**Facts.** The helper promotes only a commit on `main` with a CI run on the branch `main` (`promote-release.py:63`). `main` holds 17 pull requests that are not released. Its [newest finished full run](https://github.com/phynics/cast-iron/actions/runs/51556775514), at `8bbb8cc3`, failed in two Chromium tests, `class-sections.spec.ts:131` and `route-focus.spec.ts:501`. Both also failed in WebKit, with `backlinks.spec.ts:279`. [#1032](https://github.com/phynics/cast-iron/pull/1032) fixes them; it was open at the time of the audit and merged later the same day (`96766faa`). It found two real faults: Back in long lists, and the first screen of the arcanist. The third test used a Chromium tool in WebKit. #1025 had seen the arcanist test fail and put it down to the host. The 1.1.0 block has no date. So if v1.0.0 broke today, the fix would wait for all of that, and would bring readers a new library too. Since 2026-12-17, 13 of 32 manual full runs on `main` failed, so a red `main` is common. (The causes of the other 12 were not examined.)

A fix built on `release` would pass every other check of the helper once it is merged into `main`. It fails only because its CI run belongs to another branch. v1.0.0 has one more obstacle: it has no `sources/changelog.toml` and its version is `0.1.0`, so a fix built on it has to add both.

**Fix.** The [release guide](../releasing.md#ship-an-urgent-fix) describes both ways. The helper must accept a full run of the exact release commit wherever it ran. This is the promotion run, not a condition for merging the fix.

### 3. The CI gate does not look at what ran (Medium)

**Facts.** The helper accepts any run of `ci.yml` with head branch `main`, the right SHA and the conclusion `success` (`promote-release.py:61-66`). It does not read the event or the jobs. On a pull request `ci.yml` runs only `Rust checks` and skips the rest (`ci.yml:81`), and such a run is a success. A pull request from `main` to `release` has the head branch `main`, and `docs/releasing.md:78` recommended exactly that for reviewing the range.

**Not seen in practice:** no pull request ever had the base `release`, and no CI run of a pull request has the head branch `main`. The effect is read from the code and was not tried.

**Fix.** The guide no longer recommends that pull request. The helper should require that the content, site and Chromium jobs of the run are green.

### 4. The changelog line depends on memory (Medium)

**Facts.** `cargo xtask check` validates the file but cannot know that a line is missing. The rule stood in `AGENTS.md:87` only: not in `CONTRIBUTING.md` and not in the pull request template. It has held so far: all twelve changes that a reader can notice have their line. The validator also accepts a change to a block that is already tagged.

**Fix.** The policy asks for a line or `Reader change: none` in the description. A CI step can enforce it: when a pull request changes `crates/web`, `web`, `crates/search`, `crates/schema`, `crates/content-compiler` or `sources/corpus.toml`, it must change `sources/changelog.toml` or say so. The same step can refuse a change to a block whose tag exists. It should ask GitHub for the current description, because a rerun sees the old one in the event.

*Judgement:* one file per note would avoid merge conflicts: since v1.0.0, four merges of `main` into a branch had one in `sources/changelog.toml`. All four had one in `sources/size-budget.toml` too, so it would save little, and it adds files. Not proposed.

### 5. Rules for full CI runs contradict each other (Medium)

**Facts.**

- The [rule of 2026-12-23](../decisions/2026-12-23-full-tests-only-before-a-release-or-after-a-substantial-change.md) asks for a full run only before a release or after a substantial change. `ci.yml:10` still starts one every day, and `docs/releasing.md:50` said so. Five of the seven scheduled runs from 17 to 23 December repeated a commit that already had a green run.
- `AGENTS.md:100` and three rows of its table ask for a full run on the branch before the merge. One of them is `Cargo.toml` and `Cargo.lock`, which the first pull request after each release changes only to raise the version.
- `scripts/merge-pr.py` follows the table of before 2026-11-17, as `AGENTS.md:120` says. It would have asked for a full run for 12 of the 13 pull requests up to `8bbb8cc3`. One had it.
- The helper also asks for a full run for every file that it does not know, and `sources/changelog.toml` is one. The table in `AGENTS.md` does not name the file either.

**Settled** by the owner's [rule of 2026-12-24](../decisions/2026-12-24-no-full-tests-for-a-single-pull-request.md) and [#1035](https://github.com/phynics/cast-iron/pull/1035): no pull request needs a full run on its branch, substantial changes share one run on `main`, and a promotion needs a green run on its exact commit. The table in `AGENTS.md` and the merge helper follow it, and a change that only raises the app version is no longer substantial.

**Decided.** #1035 did not mention the daily run. The owner agreed on 2026-12-24 to remove it from `ci.yml`.

### 6. Runs on `main` cancel each other (Medium)

**Facts.** All runs on one branch share a group with `cancel-in-progress: true` (`ci.yml:16-18`). On 2026-12-23 the scheduled run [51303761185](https://github.com/phynics/cast-iron/actions/runs/51303761185) was cancelled five seconds after a manual run started. The reverse can happen to a release run of about 20 minutes. A cancelled release run can also not be started again by branch name once `main` has moved on.

**Fix.** Cancel only for pull requests.

### 7. `release` and the tags are open (Medium)

**Facts.** The one ruleset covers `main`: it requires `Rust checks` and forbids force pushes and deletion. `release` and the tags have none. `docs/releasing.md` says never to force-push or reset `release`, but any push to it deploys, with or without the helper. The release `v1.0.0` is not immutable. In `cast-iron-data`, tags are "never moved or deleted" by rule, also without a ruleset; there the app is safe, because it pins the commit and a hash.

**Fix.** Done on 2026-12-24, after the owner agreed: one ruleset forbids force pushes and deletion on `release`, another forbids changing or deleting `v*` tags, and nobody can bypass them. The helper keeps working. The tags of `cast-iron-data` have no ruleset yet.

### 8. Too many copies of the same facts (Medium)

**Facts.** What v1.0.0 changed for readers stands in the changelog, in the GitHub release and in the release entry, with different words: "311 more archetypes show which class features they replace" and "311 archetypes show the class features that they replace or change". The corpus tag and format versions of `main` stood in `docs/status.md` as well as in the source. There, `docs/status.md:12` gave the content version of `main` as `v3b4719f8410d25cd`, which has been wrong since #1023 merged: the pull request that makes such a line untrue does not know it. 68 entries record a corpus pin and 34 a release; two of the last four releases shipped three pins each. The entries of v0.1.82 and v0.1.83, for example, describe libraries that never reached readers on their own.

**Fix.** One record for each question, in [releasing.md](../releasing.md#which-record-holds-what). `docs/status.md` describes only the live release. Pins stop having entries of their own.

### 9. Release rhythm (Medium)

**Facts.** Eleven deployments from 17 to 23 December, four of them on the 23rd. v1.0.0 followed the release before it by 59 minutes. All four of the 23rd had a new library, so a reader who took each one downloaded about 39 MB four times. Each release costs a full run of about 20 minutes, a deployment, live checks and a record.

*Judgement:* that was right before v1, when the audience was the owner's table. With notes in Settings, each release now asks readers to read and to download.

**Outcome.** The audit proposed one planned release a week. The owner declined any limit at this early stage. The size of the download stays in the guide as information.

### 10. What can be taken back (Medium)

**Facts, from the code.** The guide rightly said to fix forward and not to reset `release`. It did not say which releases can be reverted:

- The library check compares versions only for equality (`install.rs:73`), so an earlier library reaches readers as an update.
- An app reads only the formats it knows (`crates/schema/src/manifest_check.rs:85`). An app from before a schema change calls the installed newer library "incomplete" and asks for a new download (`crates/web/src/app.rs:249`). Without a network the reader has no library. Stars stay, because they are stored apart.
- `DB_VERSION` is still 1 (`crates/web/src/store.rs:26`). Raising it would block older code from the saved data.

So v1.0.0 cannot be taken back to the release before it (schema 11 to 10). 1.1.0 can be taken back to v1.0.0, because no format changed.

**Fix.** The guide has a table. A raised format raises the second number of the version, so the number shows it.

### 11. The tag is a step by hand (Low)

**Facts.** The version counts as used when its tag exists, and the tag is created by hand after the live checks. That allows a failed release to be replaced under the same number, on purpose. If the step is forgotten, the next release can go out under the same number too, and no check notices.

**Fix.** The helper compares the version with the one on `release`, and asks for an explicit option when they are equal.

### 12. Two dates (Low)

**Facts.** The App row in Settings shows the commit date of the build (`crates/xtask/src/main.rs:1443`). "Earlier app releases" shows the `date` of the changelog. When the last fix merges a day after the date was written, the same release has two dates.

**Fix.** The helper compares the two.

### 13. An outdated release guide (Low)

**Facts.** Of 539 lines, about 270 described the PSRD publication of November, the schema 7 to 8 check and the start of the `release` branch. Every later format change was said to pass "the upgrade check of releasing.md", which existed only for 7 to 8. The guide also said that CI checks every push (`docs/releasing.md:5`); since 2026-11-05 it checks pull requests only.

**Fix.** Done: the old runbooks are in [release-runbooks-before-v1.md](release-runbooks-before-v1.md), and the guide has a general upgrade check.

### 14. Corpus numbers after v1 (Low)

**Facts.** `CONTRIBUTING.md` of `cast-iron-data` says that "until the app declares v1, every tag is the next `v0.1.N`". The app has declared v1, so no rule is left. That repository has no GitHub releases, only tags.

**Fix.** Keep counting `v0.1.N`, and change the sentence there.

## Not verified

- The behaviour of findings 1, 3 and 10 was read from code, not reproduced.
- The causes of the failed CI runs, apart from `8bbb8cc3`. For that one, the audit repeats what #1032 says.
- The order of the live checks and the tag for v1.0.0.
- Whether the merge helper was used for any merge.
