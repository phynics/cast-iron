<img src="web/icons/icon-192.png" width="64" height="64" alt="">

# Cast Iron

Cast Iron is an offline rules reference for Pathfinder First Edition (PF1e), delivered as an installable progressive web app (PWA). It is written in Rust and compiled to WebAssembly with Leptos. After installation it works with no network connection. It has no backend. The project's code is MIT-licensed, code only (see [LICENSE](LICENSE); the full licensing picture, including OGL content, is in [LICENSES/README.md](LICENSES/README.md)). The project is unofficial.

The library is compiled from a plain-text corpus of about 31,800 entries, kept in its own repository ([cast-iron-data](https://github.com/phynics/cast-iron-data)) and pinned in `sources/corpus.toml`. The corpus was written once from public Pathfinder datasets; Cast Iron no longer reads those datasets. It does not contain every published PF1e book or every standalone record family. See [status](docs/status.md) for the release that is live.

## What works now

- Install the app to a device, then use it offline.
- Browse categories with alphabetical lists and facets, with separate Classes and Prestige classes categories.
- Follow races to racial traits, classes to archetypes, and feats to named prerequisites and chains.
- On a class page, choose from the options of each class feature, and see which archetypes can combine.
- Browse spell lists by class and level, then filter the list by name.
- Open book contents and move between entries in the curated order. Source notes identify verified chapter order and remaining placement questions.
- Search titles and full text, with category, source, and applicable field filters.
- Read formatted entries, with the entries that each one refers to and is mentioned in.
- Find every starred entry on Home, open it, or remove its star.
- Activate or disable installed books to control ordinary discovery without deleting downloads or stars.
- See recently viewed entries on the home screen, and continue reading where you left a book.
- Use the tools at the table: spellcasting worksheet, attack routine, dice, fractional bonuses and quick reference.
- Choose light, dark, or system theme.
- Read the Legal and attribution page, which includes the content coverage report.

The book view aims to follow original chapter and section order. The Core Rulebook's 15 main chapters match the publisher's contents PDF. Other outlines, nested placement, and appendix grouping still need verification. Feat links preserve prerequisite wording and alternatives; they do not determine whether a character qualifies. See [book evidence](docs/research/book-order-evidence.md) and [relationship coverage](docs/research/relationship-data.md).

## Quick start

Prerequisites:

- [rustup](https://rustup.rs/). `rust-toolchain.toml` pins the toolchain.
- Trunk, which builds the WebAssembly app: `cargo install trunk --locked`.
- Node.js, only to run the browser acceptance tests.
- Python 3.11 or newer for source selection, publication checks, and mapping tests in `cargo xtask check`.
- `curl`, `tar`, and `perl` (used by `cargo xtask fetch-sources` and the Trunk post-build hook).

With [devenv](https://devenv.sh/) (Nix), `devenv shell` provides all of these at the CI versions: the pinned Rust toolchain, Trunk 0.22.1, `wasm-opt`, Node 24, Python, Perl, and Playwright browsers built by Nix. With direnv, `direnv allow` loads the shell on entry. In that shell, skip `playwright install`. If you update `@playwright/test`, use `devenv update playwright-nixpkgs` to update the browser bundle independently of the build tools. The browser bundle and npm lock must pin the same Playwright version.

Run these commands from the repository root:

| Task | Command |
|---|---|
| Download the pinned corpus | `cargo xtask fetch-sources` |
| Compile the library into `generated/content/` | `cargo xtask content` |
| Build the site into `dist/` | `cargo xtask build-site` (`--public-url /` to serve from a root path) |
| Run all checks | `cargo xtask check` |
| Install the browser test dependencies | `npm --prefix tests/e2e ci` |
| Install the locally verified browsers | `npx --prefix tests/e2e playwright install chromium webkit` |
| Run the browser projects (CI runs the whole suite; for a change, run one spec: "Test scope" in `AGENTS.md`) | `npm --prefix tests/e2e test -- --project=chromium --project=webkit --project=mobile-chromium` |

`cargo xtask build-site` fetches the corpus and compiles the library when `generated/content/manifest.json` is missing. The default public URL is `/cast-iron/`, the GitHub Pages project path.

After a compiler, schema, or corpus pin change, run `cargo xtask content` explicitly before rebuilding. An existing manifest makes the site build reuse the generated library. Browser tests read expectations from `generated/` and run against `dist/`, so both must describe the same version. The [verification guide](.agents/skills/verify/SKILL.md) covers offline checks, screenshots, and library upgrades. The default browser test command includes Firefox, which has a known local startup failure recorded in [status](docs/status.md).

## Development and releases

[GitHub Issues](https://github.com/phynics/cast-iron/issues) tracks new work.
Follow [the contributor guide](CONTRIBUTING.md) from issue to branch and PR.
`main` integrates changes; Pages publication uses explicit promotion to `release`.
See [the release guide](docs/releasing.md) for version numbers, the changelog, promotion,
verification, and recovery.
[Keep Cast Iron alive](docs/continuity.md) says how to save, run, rebuild or fork the project without its maintainer.

## Repository layout

See [AGENTS.md](AGENTS.md) for the directory layout, the rules that the code must follow, and the working pattern for changes.

## Content and licensing

The rules content is the plain-text corpus in [phynics/cast-iron-data](https://github.com/phynics/cast-iron-data), pinned by commit and tree hash in `sources/corpus.toml`. Entries enter the library by editing that repository. The corpus was written from [PSRD-Data](https://github.com/devonjones/PSRD-Data) and [pathfinder-data-1-e](https://github.com/jasontankapps/pathfinder-data-1-e), which are derived from Paizo's Pathfinder Reference Document material, used under the Open Game License 1.0a (OGL 1.0a) for Open Game Content and Paizo's Community Use Policy for permitted descriptive references. PSRD-Data has no license file of its own. The Pf Data source identifies the Open Game Content in its `json/` directory under OGL 1.0a (excluding Product Identity), keeps its non-OGC application content under GPL-3.0-or-later (its code is not copied here), and carries ORC-licensed PF2 material that is explicitly excluded from this project. The status of that dataset's editor's notes is unresolved: its notices do not designate them individually and support two readings (Open Game Content of the dataset, or GPL application content), and the basis for any original wording by the dataset's editor or by Archives of Nethys is unresolved. The corpus keep test ([owner decision of 2026-11-20](docs/decisions/2026-11-20-printed-footnotes-stay.md)) is that a note stays when Archives of Nethys or the Paizo PRD carries it, or when the printed book carries it; a match is evidence of provenance, not a license. The OGL 1.0a covers wording identifiable as the book's Open Game Content, with Section 15 attribution; a note kept because the printed book carries it has the same basis as the entry text around it, for wording identifiable as that content, and a kept paraphrase has no basis beyond that, so its exact wording falls under the unresolved question. The footnote audit (merged in cast-iron #526) found notes that only the dataset's editor added (pointers, commentary, compiled lists) and notes of unclear origin; the pinned corpus v0.1.45 removes the 60 editor-added footnotes (40 pointers, 15 commentary notes, 5 compiled lists) and 15 editorial paragraphs (data issue #117, PR #123, in v0.1.31), and keeps the unclear notes as printed, and its `LICENSE.md` states that the Pathfinder Data notes that stay and their basis are named there (data PR #119). The audits in `docs/research/licensing-audit.md` and `docs/research/pf-data-licensing.md` record the facts and open risks; they describe the retired import. The project's own code is MIT-licensed; see [LICENSE](LICENSE) and [LICENSES/README.md](LICENSES/README.md) for how the licenses combine.

The library covers every publication in the corpus: 445 books, from the Core Rulebook to Planar Adventures, with Player Companions, Campaign Setting books and adventures. Which publications are included, and which imported records were excluded or rejected, is listed in the coverage report at `generated/reports/coverage.md`, which `cargo xtask content` writes. The app shows the same report on its Legal and attribution page.

The Legal and attribution page in the app shows the Community Use notice, the Product Identity declaration, the OGL 1.0a text, the Section 15 copyright notices, and the coverage report. The licenses for this repository are listed in [LICENSES/README.md](LICENSES/README.md).

Community Use notice, as the Paizo Community Use Policy requires:

> Cast Iron uses trademarks and/or copyrights owned by Paizo Inc., used under Paizo's Community Use Policy (paizo.com/licenses/communityuse). We are expressly prohibited from charging you to use or access this content. Cast Iron is not published, endorsed, or specifically approved by Paizo. For more information about Paizo Inc. and Paizo products, visit paizo.com.

Cast Iron is not affiliated with or endorsed by Paizo Inc. It does not use the Pathfinder logo.

Contact the maintainer through [GitHub Issues](https://github.com/phynics/cast-iron/issues) for questions, corrections, or licensing concerns.
