# Rebuild Cast Iron from a source kit

For private rehearsal on x86_64 Linux. Keep the kit local. Redistribution review and the
independent clean-machine test are still open. The kit contains no tool installers.

## Before disconnecting

Read `kit.json` for the app and corpus revisions, site archive digest, Rust targets and versions
observed on the packing host. Prepare separate offline installation media for the following.

- Linux, glibc, development headers, a C compiler and linker, assembler, archiver and runtime
  libraries for all tools. Include Bash, GNU coreutils, tar, gzip, cmp, Git, Python 3.11 or
  newer and Perl with Digest::SHA and MIME::Base64.
- The pinned Rust compiler, Cargo and standard libraries for the host and wasm32-unknown-unknown.
  Use the actual tools on PATH. A rustup shim with an empty home may try to fetch a toolchain.
- Trunk, the wasm-bindgen CLI matching Cargo.lock and Binaryen's wasm-opt on PATH. Include their
  shared libraries. A Nix store path copied alone may depend on other store paths.
- A current browser for the reading check. The build does not need npm or Playwright.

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
and every vendor file. NOTICE.txt and crate-licenses.txt come from the released site. The latter
covers the Rust code in the app. Use crates.json for the larger set of source dependencies,
including build-only crates. It lists declarations and possible notice files by name. An empty
list needs investigation, including the app's sources/license-answers.json. Verify the evidence
and terms for every component and installer before considering any transfer.
