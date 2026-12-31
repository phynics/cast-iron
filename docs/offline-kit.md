# Rebuild Cast Iron from a source kit

For private rehearsal on x86_64 Linux. Keep the kit local. The redistribution terms of its tools
are not reviewed, and nobody else has repeated the rebuild. A kit holds the tool archives only when
it was packed with `--tools`; `tools_included` in `kit.json` says which.

## Before disconnecting

Read `kit.json` for the app and corpus revisions, site archive digest, Rust targets and versions
observed on the packing host.

**Base system, never in the kit.** Prepare installation media for Linux with development
headers, a C compiler and linker, assembler and archiver, Bash, GNU coreutils, grep, sed, tar,
gzip, xz, cmp, Git, Python 3.11 or newer and Perl with Digest::SHA and MIME::Base64.

The official binaries also load these libraries through the usual `/lib64` loader. On NixOS
use a container or FHS environment of another distribution.

| Libraries | Needed by | Debian 13 package |
|---|---|---|
| glibc 2.39 or newer: `ld-linux-x86-64.so.2`, `libc.so.6`, `libm.so.6`, `libdl.so.2`, `librt.so.1`, `libpthread.so.0` | Rust, Cargo and Trunk; Trunk needs the version | `libc6` |
| `libgcc_s.so.1` | Rust and Cargo | `libgcc-s1` |
| `libz.so.1` | Rust's `libLLVM` and `rust-lld` | `zlib1g` |
| `libssl.so.3`, `libcrypto.so.3` | Trunk 0.22.1 | `libssl3t64` |

The wasm-bindgen and wasm-opt binaries are statically linked.

**Build tools.** A kit packed with `--tools` holds them. Otherwise provide the following.

- The pinned Rust compiler, Cargo and standard libraries for the host and wasm32-unknown-unknown.
  Use the actual tools on PATH. A rustup shim with an empty home may try to fetch a toolchain.
- Trunk, the wasm-bindgen CLI matching Cargo.lock and Binaryen's wasm-opt on PATH. Include their
  shared libraries. A Nix store path copied alone may depend on other store paths.
- A current browser for the reading check. The build does not need npm or Playwright.

## Install the tools from the kit

After the base system, with networking still disconnected, unpack the kit as under "Rebuild".
In the kit folder, install into a new folder and put it first on `PATH`.

```sh
set -eo pipefail
bash install-tools.sh ../tools
export PATH="$PWD/../tools/bin:$PATH"
bash rebuild.sh 2>&1 | tee ../rebuild.log
```

`offline-tools.toml` lists each archive with its version, official URL, SHA-256, license and
the license files inside it. The Trunk and Binaryen archives hold none, so their texts at the
release tag are in `license-texts/`. Those are the projects' own files only. Notices for the
libraries linked into the prebuilt binaries are not reviewed.

## Rebuild

Start with a clean machine and empty caches. Disconnect networking **before installing** the
tools. Record the operating system, installation commands, tool sources and checksums. Verify
the archive against a digest obtained independently of the transfer. In an empty directory
outside any checkout, with just the archive and its checksum file, run the following in Bash.

```sh
set -eo pipefail
sha256sum -c cast-iron-sources-v*.tar.gz.sha256
tar -xzf cast-iron-sources-v*.tar.gz
cd cast-iron-sources-v*/
bash rebuild.sh 2>&1 | tee ../rebuild.log
```

The script verifies SHA256SUMS, prints the two Git archive IDs and builds in a new home. Compare
the IDs, tool versions and final Cargo.lock hash with kit.json. Cargo uses the parent directory's
`.cargo/config.toml` and `vendor/` for all locked dependencies. The script stops if the corpus
tree hash or rebuilt library differs. It checks the manifest against the released copy, verifies
the site library and compares the HTML's embedded files and notices with the site. Start a fresh
extraction after a failure. Keep the log and record any missing input.

## Compare and read

Compare the printed hashes and files with the saved release. Investigate and record differences
outside the library too. Git archives lack a checkout, so the service worker's commit date is
empty. Rust embeds source locations in WASM. The script maps the local vendor directory to the
release's GitHub Actions registry prefix when identifiable, otherwise to `vendor`. This keeps
the local path out of the app. It also checks the release size budget. Different tools can
still affect WASM, generated names and the HTML.

Open `app/target/single-file/prepared-cast-iron-*.html` in the browser. Search for Fireball,
open it and read the description. To check the site, enable only loopback and run
`python3 -m http.server 8000 --bind 127.0.0.1 --directory app/dist`. Open
`http://localhost:8000/`, install the library, stop the server, reload and repeat the search.
Record the browser version and both results with the log.

## Notices

Keep the app's LICENSE and LICENSES directory, the corpus LICENSE.md, LICENSES and legal.toml,
and every vendor file. A vendored crate without a license file of its own has a `table_notice`
in `crates.json`, with the upstream repository, commit and path of each text in
`license-texts/`. `unresolved_notices` in `kit.json` lists the crates for which no text exists. NOTICE.txt and crate-licenses.txt come from the released site. The latter
covers the Rust code in the app. Use crates.json for the larger set of source dependencies,
including build-only crates. It lists declarations and possible notice files by name. An empty
list needs investigation, including the app's sources/license-answers.json. Verify the evidence
and terms for every component and installer before considering any transfer.
