#!/usr/bin/env bash
# Install the tool archives of a source kit into a new folder, without a network.
# Run in the unpacked kit: bash install-tools.sh PREFIX
set -euo pipefail
sha256sum --check --quiet SHA256SUMS
[ $# -eq 1 ] && [ ! -e "$1" ] || { echo "usage: bash install-tools.sh PREFIX (a folder that does not exist)" >&2; exit 2; }
mkdir -p "$1/bin"
prefix=$(cd "$1" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
for archive in tools/{rustc,cargo,rust-std}-*.tar.xz; do
    tar -xJf "$archive" -C "$work"
    name=${archive##*/}
    "$work/${name%.tar.xz}/install.sh" --prefix="$prefix" --disable-ldconfig
done
tar -xzf tools/trunk-*.tar.gz -C "$prefix/bin"
tar -xzf tools/wasm-bindgen-*.tar.gz -C "$work"
cp "$work"/wasm-bindgen-*/wasm-bindgen "$prefix/bin/"
tar -xzf tools/binaryen-*.tar.gz -C "$prefix" --strip-components=1
echo "Installed. Run: PATH=$prefix/bin:\$PATH bash rebuild.sh"
