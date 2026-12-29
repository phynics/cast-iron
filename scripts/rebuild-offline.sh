#!/usr/bin/env bash
# Run from a fresh, verified kit on a disconnected x86_64 Linux host.
set -euo pipefail
sha256sum --check --quiet SHA256SUMS
set -x
cat kit.json
git get-tar-commit-id < app.tar
git get-tar-commit-id < corpus.tar
mkdir home app
export HOME="$PWD/home" CARGO_HOME="$PWD/home/.cargo" XDG_CACHE_HOME="$PWD/home/.cache"
export GIT_CEILING_DIRECTORIES="$PWD"
export CARGO_NET_OFFLINE=true TRUNK_OFFLINE=true TRUNK_BUILD_FROZEN=true
unset CARGO_TARGET_DIR RUSTC_WRAPPER RUSTC_WORKSPACE_WRAPPER
for tool in rustc cargo trunk wasm-bindgen wasm-opt cc ld ar perl git python3; do
    "$tool" --version
done
perl -MDigest::SHA -MMIME::Base64 -e 1
tar -xf app.tar -C app
cd app
mkdir -p .cache/sources/cast-iron-data
tar -xf ../corpus.tar -C .cache/sources/cast-iron-data
cargo metadata --format-version 1 --frozen > /dev/null
cargo xtask content
cmp ../manifest.json generated/content/manifest.json
# Set only the WASM target's source paths. A long local path can exceed the release budget.
python3 - <<'PY'
import json
import os
from pathlib import Path

prefix = json.loads(Path("../kit.json").read_text())["wasm_source_prefix"]
flag = f"--remap-path-prefix={Path.cwd().parent}/vendor={prefix}"
config = Path(os.environ["CARGO_HOME"]) / "config.toml"
config.write_text("target.wasm32-unknown-unknown.rustflags = " + json.dumps([flag]) + "\n")
PY
cargo xtask build-site
cmp ../manifest.json dist/content/manifest.json
cmp ../crate-licenses.txt dist/crate-licenses.txt
cargo xtask single-file
page=(target/single-file/prepared-cast-iron-*.html)
version=${page[0]##*/prepared-cast-iron-}
python3 scripts/release-archive.py prepared "${page[0]}" dist "${version%.html}" target/repacked
sha256sum Cargo.lock dist/content/manifest.json dist/*_bg.wasm dist/sw.js "${page[0]}"
cargo xtask size-budget
