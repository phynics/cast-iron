# Licenses

This repository combines code, game content, and upstream notices under
different terms. No single license covers everything. Each part is covered by
the license listed below.

| Part | License | Where |
|---|---|---|
| Code written for Cast Iron | MIT | Root [LICENSE](../LICENSE), copy in [MIT.txt](MIT.txt), and `license = "MIT"` in `Cargo.toml` |
| Open Game Content in the generated rules library (compiled from the corpus below) | OGL 1.0a | [OGL-1.0a.txt](OGL-1.0a.txt), plus the app's Legal page |
| Section 15 copyright notices | OGL 1.0a Section 15 | `legal.toml` in the corpus, shown in the app |
| Outlined Rozha One letterforms in the wordmark (`web/icons/wordmark.svg`) | SIL OFL 1.1 | [OFL-1.1-Rozha-One.txt](OFL-1.1-Rozha-One.txt) |
| Rust libraries and the Rust standard library in the app's WASM | Each its own, such as MIT, Apache-2.0, Zlib or Unicode-3.0 | `crate-licenses.txt` of the built site, shown on the Legal page |
| Paizo material used under Paizo's policy | Paizo Community Use Policy | Notice in the app and in the README; not a file in this repo |

## MIT (code)

The Rust crates, the web shell (`web/`), the build tooling (`crates/xtask`),
and the tests are under the MIT license. The root `LICENSE` is canonical and
carries a scope note stating it covers code only; [MIT.txt](MIT.txt) is the
bare license text without that note.

## Rust libraries in the app

The WASM holds compiled code of the Rust crates that the web app depends on, and
of the Rust standard library. `cargo xtask build-site` writes their notices to
`crate-licenses.txt` of the site, from `Cargo.lock` and the license files of the
crate sources, so the file is also in the archive of a release. A crate without a
license file has a checked-in answer in `sources/license-answers.json`. The notices say
so when the sources of a crate have no copyright line.
`cargo xtask check` fails for a license that is not on the list in
`crates/xtask/src/notices.rs`.

## SIL OFL 1.1 (wordmark letterforms)

The "Cast Iron" wordmark in `web/icons/wordmark.svg` is outlined from the font
Rozha One (Copyright (c) 2014, Indian Type Foundry), which is licensed under
the SIL Open Font License, version 1.1. [OFL-1.1-Rozha-One.txt](OFL-1.1-Rozha-One.txt)
is the licence text with that notice. The copyright line declares no Reserved
Font Name, so a modified outline may carry the name of the font's source. The app
ships the outlines as artwork, not the font: there is no font file and no remote
font. The wordmark's shapes are modified (tracking, and a 4-unit round stroke on
the path that thickens the hairlines).

## OGL 1.0a (Open Game Content)

Cast Iron uses the Open Game License, version 1.0a, for the Open Game Content
in the generated library. [OGL-1.0a.txt](OGL-1.0a.txt) is the full
license text. OGL 1.0a Section 10 requires a copy of the license with each
distribution, so the app also shows this text on its Legal and attribution page.

OGL 1.0a covers only Open Game Content. Product Identity is excluded from the
grant, and the app shows the Product Identity declaration. Cast Iron uses Paizo names, deities, places and
other setting material under the [Community Use Policy](https://paizo.com/licenses/communityuse).
It includes no Paizo artwork. Some [blog entries](../docs/decisions/2026-11-18-paizo-blog-source-bases-under-cup.md)
rely on Community Use alone. Check the publication and entry records in the
pinned corpus when determining which basis applies.

## Section 15 notices

OGL 1.0a Section 6 and Section 15 require reproducing the copyright notices of
the sources that contributed Open Game Content. The corpus carries them in its
`legal.toml`, and the compiler copies them into the library's legal data, which
the app shows on its Legal and attribution page. The corpus also keeps the list in
`LICENSES/OGL-1.0a.md`. Check `notice_pending` in the exact library's `legal.json`
for outstanding titles. The [publication review](https://github.com/phynics/cast-iron/issues/1345)
tracks the one outstanding title in release 1.8.0.

## The corpus (rules content)

The rules text is compiled from the plain-text corpus in
[phynics/cast-iron-data](https://github.com/phynics/cast-iron-data), pinned by
commit and tree hash in `sources/corpus.toml`. `cargo xtask fetch-sources`
downloads it and verifies the hash; nothing else supplies rules content. The
corpus repository carries its own licensing files: `LICENSE.md` (the table of
parts), `LICENSES/MIT.txt` for its format and tooling files,
`LICENSES/OGL-1.0a.md` for the Open Game Content, and
`LICENSES/community-use.md` for Paizo's Community Use Policy.

The corpus was written once from two public datasets, recorded in its
`legal.toml` and in each entry's frozen `provenance`:

- [PSRD-Data](https://github.com/devonjones/PSRD-Data). It has no license of
  its own; its content derives from Paizo's Pathfinder Reference Document, used
  under OGL 1.0a plus Paizo's Community Use Policy for permitted descriptive
  references.
- [jasontankapps/pathfinder-data-1-e](https://github.com/jasontankapps/pathfinder-data-1-e).
  Its `json/` directory contains Open Game Content under OGL 1.0a; the
  dataset's Open Game Content notice excludes Product Identity. The non-OGC
  application content of that repository is under GPL-3.0-or-later; Cast Iron
  never copied its renderer or other application code. The status of the
  dataset's editor's notes is unresolved: its notices do not designate them
  individually and support two readings (Open Game Content of the dataset, or
  GPL application content). The corpus keep test ([owner decision of
  2026-11-20](../docs/decisions/2026-11-20-printed-footnotes-stay.md)): a note stays when Archives of Nethys or the Paizo PRD carries it,
  or when the printed book carries it; a note that only the dataset's editor
  added (a pointer, commentary, a compiled list) and a note of unclear origin
  go. A match on AoN, in the PRD or in print is evidence of provenance, not a
  license. The OGL 1.0a covers wording that is identifiable as the book's Open Game
  Content, with Section 15 attribution. For a note kept because the printed
  book carries it, the basis is the same as for the entry text around it (the
  book's Open Game Content and its Section 15 notice), for wording identifiable
  as that content. A kept paraphrase has no basis beyond that, so its exact
  wording falls under the unresolved question, like any original wording by the
  dataset's editor or by AoN. [The footnote audit](../docs/research/editorial-footnotes-audit.md)
  records the earlier review. [Data PR #123](https://github.com/phynics/cast-iron-data/pull/123)
  removed editorial material. Check the selected revision for later changes.
  The corpus excludes the dataset's ORC-licensed Pathfinder Second Edition material.

Review a source archive separately from the compiled library. The compiler
replaces exclusion reasons with public labels. Historical ledgers, research
files and repository history can retain the omitted wording. Include those
files and topic introductions in any review for permanent distribution.

Cast Iron no longer downloads or reads either dataset. The import code, the
pins, and the source selection are preserved in the git tag
`psrd-last-buildable`. The licensing reviews remain in
`docs/research/licensing-audit.md` and `docs/research/pf-data-licensing.md`;
they describe that retired import.

## Paizo Community Use Policy

Paizo material is used under the Paizo Community Use Policy. The policy
requires the notice that the README and the app's Legal and attribution page
show. Cast Iron is unofficial and is not endorsed by Paizo. The policy is a
permission with conditions (free access, unofficial status, contact
information), not a file shipped in this repository. The re-verified review is
in `docs/research/licensing-audit.md`.
