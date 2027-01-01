#!/usr/bin/env bash
# Install the tool archives of a source kit into a new folder, without a network.
# Run in the unpacked kit: bash install-tools.sh PREFIX
set -euo pipefail
sha256sum --check --quiet SHA256SUMS
[ $# -eq 1 ] && [ ! -e "$1" ] || { echo "usage: bash install-tools.sh PREFIX (a folder that does not exist)" >&2; exit 2; }
# Only what SHA256SUMS names was verified, so another file in tools/ stops the script.
listed=$(sed -n 's|^[0-9a-f]\{64\}  \(tools/.*\)$|\1|p' SHA256SUMS)
shopt -s dotglob nullglob
for file in tools/*; do
    grep -qxF -e "$file" <<<"$listed" || { echo "install-tools: $file is not in SHA256SUMS" >&2; exit 1; }
done
mkdir -p "$1/bin"
prefix=$(cd "$1" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
while IFS= read -r archive; do
    name=${archive##*/}
    case $name in
        rustc-* | cargo-* | rust-std-*)
            tar -xJf "$archive" -C "$work"
            "$work/${name%.tar.xz}/install.sh" --prefix="$prefix" --disable-ldconfig
            ;;
        trunk-*) tar -xzf "$archive" -C "$prefix/bin" ;;
        wasm-bindgen-*)
            tar -xzf "$archive" -C "$work"
            cp "$work/${name%.tar.gz}/wasm-bindgen" "$prefix/bin/"
            ;;
        binaryen-*) tar -xzf "$archive" -C "$prefix" --strip-components=1 ;;
        *) echo "install-tools: no install step for $name" >&2; exit 1 ;;
    esac
done <<<"$listed"
echo "Installed. Run: PATH=$prefix/bin:\$PATH bash rebuild.sh"
