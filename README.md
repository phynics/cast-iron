<img src="web/icons/icon-192.png" width="64" height="64" alt="">

# Cast Iron

Cast Iron is a rules reference for Pathfinder First Edition (PF1e) that works without a network. It holds the rules of 445 books, from the Core Rulebook to Planar Adventures, with search, spell lists, feat chains and tools for the table. It is free and unofficial.

## Two ways to use it

**The app:** open **<https://phynics.github.io/cast-iron/>** and download the rules library once.

**Prepared Cast Iron:** the whole app and its library in one HTML file, for a computer where you do not want to install anything. Download the zip from the [latest release](https://github.com/phynics/cast-iron/releases/latest).

| | The app | Prepared Cast Iron |
|---|---|---|
| Get it | From the website | As a zip from the [releases page](https://github.com/phynics/cast-iron/releases/latest) |
| Download size | About 42 MB | About 44 MB, 61 MB unpacked |
| Network | For the first download and for updates. It also looks for an update once a day, which you can turn off in Settings | For the download of the file |
| Updates | Settings offers them, and you decide when to install the library | Never. Download a newer file |
| Stars, books and saved tools | Stay in the browser or the installed app | Stay in the browser that opened the file, and can be lost when you move or rename it |

### Use the app

1. On an iPhone or iPad, first add the app to the Home Screen: in Safari, choose Share, then **Add to Home Screen**, and open Cast Iron from there.
2. Choose **Download**. After that, the app works offline.
3. On other devices, you can give it an icon of its own: choose **Install as an app** in Settings, **About Cast Iron**, or use the menu of the browser.

### Use Prepared Cast Iron

1. Download the file `prepared-cast-iron-….zip` from the [releases page](https://github.com/phynics/cast-iron/releases/latest).
2. Unpack the zip.
3. Open the HTML file in a current browser. It needs no server and no installation.

### Share a rule

Choose **Share** beside the entry title. You can send the whole entry or choose a heading.
Use the share sheet or **Copy Cast Iron link**. Anyone with the link can read the rule online
without downloading the library. A link from Prepared Cast Iron opens the website too.

If a message opens the link in a separate browser, copy it and paste it into Search in the
installed app, then choose **Open link** or press Enter. This works offline with a downloaded
library.

### Move your stars and saved work

In Settings, choose **Save a backup** in one of the two, then **Restore a backup** in the other. The backup file holds your stars, book choices, saved tools and settings.

## What it does

- Search titles and full text, with filters for the kind, the book and more.
- Browse spells, feats, classes, races, items, creatures and the other categories, each with its own filters.
- Read spell lists by class and level, with the effect of most spells in one line.
- Read a class with its spell table, the options of each feature, and the archetypes that can combine.
- Read a race with a summary, its traits and its alternate traits.
- Follow feats to their prerequisites and along their chains.
- Read each book chapter by chapter, and continue where you stopped.
- Choose which books count in lists and in search, and share that choice as a link.
- Use the tools: Spellcasting, Attack routine, Encounter, Dice, Fractional bonuses and Quick reference.
- Star entries, and save your stars, book choices, tools and settings to a backup file.

The library does not hold every published PF1e book. Its order of chapters and sections is checked against the printed books one book at a time. The page of a book says when that check is not complete ([evidence](docs/research/book-order-evidence.md)). Feat chains show printed prerequisites. They do not decide whether a character qualifies.

[Status](docs/status.md) says which release is live and what it holds. [Known gaps](docs/known-gaps.md) says how accurate the library is.

## How it is built

Cast Iron is written in Rust and compiled to WebAssembly with Leptos. It is a progressive web app (PWA) without a backend. The library is compiled from a plain-text corpus in its own repository, [cast-iron-data](https://github.com/phynics/cast-iron-data), pinned in `sources/corpus.toml`.

## Build it

Prerequisites:

- [rustup](https://rustup.rs/). `rust-toolchain.toml` pins the toolchain.
- A C compiler such as GCC or Clang for the content compiler. Cargo builds the bundled copy of libdeflate.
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
| Build the site into `dist/` | `cargo xtask build-site` |
| Build Prepared Cast Iron into `target/single-file/` | `cargo xtask single-file` |
| Run all checks | `cargo xtask check` |
| Install the browser test dependencies | `npm --prefix tests/e2e ci` |
| Install the locally verified browsers | `npx --prefix tests/e2e playwright install chromium webkit` |
| Run the browser projects (CI runs the whole suite; for a change, run one spec: "Test scope" in `AGENTS.md`) | `npm --prefix tests/e2e test -- --project=chromium --project=webkit --project=mobile-chromium` |

`cargo xtask build-site` fetches the corpus and compiles the library when `generated/content/manifest.json` is missing. The built site uses relative addresses only, so it runs in any folder of a web server.

After a compiler, schema, or corpus pin change, run `cargo xtask content` explicitly before rebuilding. An existing manifest makes the site build reuse the generated library. Browser tests read expectations from `generated/` and run against `dist/`, so both must describe the same version. The [verification guide](.agents/skills/verify/SKILL.md) covers offline checks, screenshots, and library upgrades. Without `--project`, the browser tests also run in Firefox, which CI does not use.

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

The project's own code is under the MIT license ([LICENSE](LICENSE)). That license does not cover the rules content.

The rules content comes from [phynics/cast-iron-data](https://github.com/phynics/cast-iron-data), pinned by commit and tree hash. That corpus was written once from two public datasets, [PSRD-Data](https://github.com/devonjones/PSRD-Data) and [pathfinder-data-1-e](https://github.com/jasontankapps/pathfinder-data-1-e), which derive from Paizo's Pathfinder Reference Document material. Cast Iron no longer reads them. Open Game Content is used under the Open Game License 1.0a (OGL 1.0a), and permitted descriptive references under Paizo's Community Use Policy.

Two of the open questions concern the sources. PSRD-Data has no license file of its own. The notices of pathfinder-data-1-e do not say which license covers its editor's notes, so the basis for any original wording in those notes, by that editor or by Archives of Nethys, is unresolved. [LICENSES/README.md](LICENSES/README.md) has the full account: which license covers each part, which notes the corpus keeps and why, and what was never copied. The [licensing audit](docs/research/licensing-audit.md) and the [review of the second dataset](docs/research/pf-data-licensing.md) hold the evidence.

The Legal and attribution page in the app shows the Community Use notice, the Product Identity declaration, the OGL 1.0a text, the Section 15 copyright notices, and the coverage report. That report lists which publications are included and which records were left out. `cargo xtask content` writes it to `generated/reports/coverage.md`.

Community Use notice, as the Paizo Community Use Policy requires:

> Cast Iron uses trademarks and/or copyrights owned by Paizo Inc., used under Paizo's Community Use Policy (paizo.com/licenses/communityuse). We are expressly prohibited from charging you to use or access this content. Cast Iron is not published, endorsed, or specifically approved by Paizo. For more information about Paizo Inc. and Paizo products, visit paizo.com.

Cast Iron is not affiliated with or endorsed by Paizo Inc. It does not use the Pathfinder logo.

Contact the maintainer through [GitHub Issues](https://github.com/phynics/cast-iron/issues) for questions, corrections, or licensing concerns.
