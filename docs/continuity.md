# Keep Cast Iron alive

For a person who has to keep the project running without its maintainer. It says what was true on
2026-12-24, at release v1.1.0. The planned work is in
[#1051](https://github.com/phynics/cast-iron/issues/1051).

**No second maintainer:** the owner decided on 2026-12-25 to name nobody for now. One GitHub account
holds the code, the corpus, the releases and the site. If that account is lost, nobody can change the
live site; the way to continue is a fork at another address (section 4).

## 1. What to preserve

| What | Where it is | How to copy it |
|---|---|---|
| App code, docs, release tags, the `release` branch | [phynics/cast-iron](https://github.com/phynics/cast-iron) | `git clone --mirror https://github.com/phynics/cast-iron.git` |
| The rules text (the corpus) and its licenses | [phynics/cast-iron-data](https://github.com/phynics/cast-iron-data) | `git clone --mirror https://github.com/phynics/cast-iron-data.git` |
| Each release as a built site, with its library | [Releases](https://github.com/phynics/cast-iron/releases): `cast-iron-site-vX.Y.Z.tar` and `.sha256` | Download both files |
| Each release from 1.5.0 as one HTML file that opens from disk (Prepared Cast Iron) | [Releases](https://github.com/phynics/cast-iron/releases): `prepared-cast-iron-X.Y.Z.zip` and `.sha256` | Download both files |
| The live site | <https://phynics.github.io/cast-iron/> | The newest release archive |
| Rust dependencies and build tools | Outside services (section 3) | Save them while those services still answer |
| Issues, pull requests, repository settings | GitHub only. A git clone does not hold them | Export them with the GitHub API |

No independent archive holds a copy yet ([#1046](https://github.com/phynics/cast-iron/issues/1046)).
Any clone or download that you keep is one.

## 2. Run a saved release without building it

**The short way, from 1.5.0:** unpack `prepared-cast-iron-X.Y.Z.zip` and open the HTML file in a current
browser. It needs no server, no network and no installation. It never updates, and stars stay in that
browser ([limits](decisions/2026-12-25-prototype-of-one-html-file.md#limits)).

**The website:** you need a web server and a current browser. For Python 3 and version 1.1.0:

```sh
curl -fLO https://github.com/phynics/cast-iron/releases/download/v1.1.0/cast-iron-site-v1.1.0.tar
curl -fLO https://github.com/phynics/cast-iron/releases/download/v1.1.0/cast-iron-site-v1.1.0.tar.sha256
sha256sum -c cast-iron-site-v1.1.0.tar.sha256      # on macOS: shasum -a 256 -c
tar -xf cast-iron-site-v1.1.0.tar
cd cast-iron-1.1.0
python3 -m http.server 8000 --bind 127.0.0.1
```

Open <http://localhost:8000/cast-iron/> and install the library. After that you can stop the server.

- A release up to 1.2.0 works **only under `/cast-iron/`**. A later one works in any folder of a web
  server ([#1047](https://github.com/phynics/cast-iron/issues/1047)). Put only one copy on each host name
  and port: two copies there share one library in the browser.
- A browser gives offline storage only to `localhost` or HTTPS. A phone therefore cannot use a server
  on your computer by its network address. Host the files over HTTPS for that.
- Keep the same address and port. The browser keeps the library for that address only.
- The server must send `.gz` files as they are, without a `Content-Encoding` header.
- Read `README.txt` in the archive. It also holds `LICENSE`, `LICENSES/` and `NOTICE.txt`.

In a checkout with an authenticated [GitHub CLI](https://cli.github.com/),
`python3 scripts/release-archive.py check 1.1.0` confirms that the release still holds its files. It
does not check their contents. `sha256sum` above does.

## 3. Build it again

Build the tag of a release. The tag pins the toolchain (`rust-toolchain.toml`), the crates
(`Cargo.lock`) and the corpus commit with its tree hash (`sources/corpus.toml`).

```sh
git clone https://github.com/phynics/cast-iron.git
cd cast-iron
git checkout v1.1.0
cargo install trunk --version 0.22.1 --locked
cargo xtask fetch-sources     # downloads the corpus and checks its tree hash
cargo xtask content           # writes generated/content/
cargo xtask build-site        # writes dist/, which runs in any folder
```

You also need `rustup`, Git, `curl`, `tar`, `perl`, Python 3.11 or newer and a C linker. On x86_64
Linux, `devenv shell -- <command>` (Nix) supplies the tools.

| Outside service | What it supplies | If it is gone |
|---|---|---|
| github.com (`codeload`) | The corpus | Use your corpus mirror (below) |
| crates.io | Rust dependencies, Trunk | Use a saved `cargo vendor` folder; keep a Trunk binary |
| static.rust-lang.org | The Rust toolchain | Keep an installed toolchain of the pinned version |
| GitHub releases | The Trunk binary; Trunk downloads `wasm-bindgen` and `wasm-opt` | Keep these binaries, with the versions of Trunk and `Cargo.lock` |
| npm and the Playwright browsers | Browser tests only | The app builds without them |
| Nix caches | The `devenv` shell only | Install the tools yourself |
| GitHub Actions and Pages | Full test runs and the public site | Test locally; host `dist/` elsewhere |

**Without the corpus on GitHub.** In the checkout, with the mirror next to it:

```sh
commit=$(sed -n 's/^commit *= *"\(.*\)"/\1/p' sources/corpus.toml)
mkdir -p .cache/sources/cast-iron-data
git -C ../cast-iron-data.git archive "$commit" | tar -x -C .cache/sources/cast-iron-data
```

`cargo xtask fetch-sources` then reports that the corpus is present, if its hash matches.

### Save a private source kit

Use [offline-kit.py](../scripts/offline-kit.py) from a current checkout with the release tag,
a local corpus mirror and a saved [site archive](#2-run-a-saved-release-without-building-it).
Read the [rebuild instructions](offline-kit.md) for the x86_64 Linux prerequisites. Put those
tools on PATH, including wasm-bindgen and wasm-opt. Use Python 3.12 or later to pack.

The last two inputs below are the SHA-256 from the published release and a private output folder
outside the checkout. For [1.8.0](https://github.com/phynics/cast-iron/releases/tag/v1.8.0):

```sh
python3 scripts/offline-kit.py v1.8.0 ../cast-iron-data.git cast-iron-site-v1.8.0.tar \
  3a27351cc10a039881f5f3e5138f483b2554ddfdf4b158040a401907d373a7bf ../private
```

The packer checks the files, executable bits and symlink targets in both archives against their
Git commits. It also checks the pinned corpus tree hash. Local export settings that omit or
rewrite a tracked file stop the pack.

Run `cargo fetch --locked` in a checkout of the selected tag while online to fill the packing
machine's cache. Keep the original `.crate` archives in Cargo's registry cache. The packer runs
`cargo vendor --frozen`, checks each archive against `Cargo.lock` and compares the vendored files
with those archives. Cargo may omit `.gitignore` and `.gitattributes` files.

The packer verifies the site archive, library and notices before saving the reference manifest.
It fails when a vendored crate has neither a license file nor a row in
[crate-notices.toml](../sources/crate-notices.toml).

To put the official tool releases in the kit, download the URLs of
[offline-tools.toml](../sources/offline-tools.toml) into one folder and add
`--tools <folder>`. The packer checks each SHA-256 and the versions that the tag pins. A tag
with other tool versions needs a new table. Keep the resulting
`cast-iron-sources-v1.8.0.tar.gz` and `.sha256` together and record the digest separately.
Test the packer with `python3 scripts/test-offline-kit.py`.

Keep these files private: nobody has reviewed the terms for handing on the tools. v1.8.3 was
rebuilt from a kit in a clean container with no network ([#1348](https://github.com/phynics/cast-iron/issues/1348)).
No other person has repeated the rebuild, and the golden edition does not require it.

## 4. Publish a fork at another address

1. Fork both repositories. In `sources/corpus.toml`, set `repository` to your corpus. It must be a
   `https://github.com/…` address.
2. Choose where the site will live. One build runs in any folder
   ([releasing.md](releasing.md#where-the-built-site-runs)).
3. Change what still names the old project:
   - the links in `crates/web/src/report.rs`, `app.rs`, `single_file.rs` and `views/legal.rs`, and their tests. The legal
     page must show **your** contact, and the corpus `LICENSES/community-use.md` too;
   - the repository name in `scripts/promote-release.py` and `scripts/release-archive.py`;
   - the `/cast-iron/` path of the browser tests in `tests/e2e/`, if you run them.
4. Host `dist/` on any static HTTPS host. For GitHub Pages: enable Actions, set the Pages source to
   **GitHub Actions**, create the branch `release`, and let the `github-pages` environment deploy from
   it. A push to `release` publishes ([releasing.md](releasing.md)).
5. Meet the conditions in section 6.

Readers do not move by themselves. A new address is a new app to their browser.

## 5. What a reader keeps if the site disappears

- An installed app keeps working offline: the app itself, the library, stars, active books, saved tool
  data and settings are on the device.
- It cannot be installed again or on another device from the old address.
- The data lives in one browser profile, for one address. The browser may remove it unless persistent
  storage was granted (Settings shows this). Clearing site data removes it.
- A copy at another address starts empty. From version 1.4.0, `Save a backup` in Settings writes stars,
  active books, saved tools and settings to one file, and a copy of the app at any address restores it
  ([the file](backup-format.md)). The saved app still does this when the site is gone.
- Whoever controls the old address later can send a new app to installed copies. Keep the account and
  its name safe, or tell readers to remove the app.

## 6. Legal conditions that move with every copy

This is a summary, not legal advice. Read [LICENSES/README.md](../LICENSES/README.md), the corpus
`LICENSE.md` and [the audit](research/licensing-audit.md).

- **OGL 1.0a** covers the Open Game Content. Every copy needs the full license text and all Section 15
  copyright notices. Keep the Product Identity declaration. Claim no trademark compatibility. The app's
  Legal page and the archive's `NOTICE.txt` hold these.
- **Paizo Community Use Policy** covers Paizo names and setting material. Keep the notice on the Legal
  page word for word, with your project's name. Access must be free. Show working contact details.
- **No official status.** Say that the project is unofficial. Use no Pathfinder logo, Paizo artwork or
  look-alike design.
- **Code** is MIT ([LICENSE](../LICENSE)); keep its copyright notice. The wordmark letterforms are SIL
  OFL 1.1. Rust dependencies keep their own licenses.
- **Unsettled:** some publications have a pending Section 15 notice (see the end of the corpus
  `LICENSES/OGL-1.0a.md`), and the basis of some dataset notes is unresolved (see its `LICENSE.md`).

## 7. If the Community Use Policy permission ends

Paizo can change or end the policy at any time. The OGL does not replace it. These would have to go:

- **Product Identity** in the entries: proper names, deities, characters, places, storylines and
  setting prose. It is spread through entries of many books, in titles as well as text.
- **Publications that rest on the policy alone.** They are the rows of `publication_licenses` in the
  corpus `legal.toml` whose `license_refs` is only `legal#community-use`.
- **Descriptive use of Paizo trademarks**, such as "Pathfinder" in the app's description, needs review.
- **The notice itself**, and every published copy that holds this material: the site, the release
  archives and the corpus.

No tool removes this material, and no edition with Open Game Content only exists
([#1051](https://github.com/phynics/cast-iron/issues/1051)). Entry ids are permanent; record removals
in the corpus `exclusions.toml`.
