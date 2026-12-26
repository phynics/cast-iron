---
title: "The content compiler uses libdeflate level 12"
date: 2026-12-26
status: current
superseded_by: []
issues: [1089]
prs: []
area: content
---

# The content compiler uses libdeflate level 12, 2026-12-26

This replaces the encoder and level in the [gzip decision](2026-11-27-precompressed-library.md#2-determinism-rule-5).
The smaller library saves space on every device and reduces each fresh download.
We accept a C build dependency and a longer content compile for that saving.

Only the native content compiler depends on `libdeflater`. Cargo builds the C sources
bundled with `libdeflate-sys` using the host compiler. The Nix shell and the Ubuntu
runners for CI and Pages provide one. Using the bundled sources lets `Cargo.lock`
pin the encoder along with its Rust bindings. Check the golden hash and the cost
of replacing installed files on any encoder update.

Each file stays one RFC 1952 gzip member. We clear the level hint to keep the same
ten header bytes (no optional fields, time zero, OS 255). The browser still uses
`DecompressionStream("gzip")` or the existing Rust fallback. The schema and search
index format stay at 11 and 3.

## Cost on the 1.6.0 build

On the same terrain build (`8c9ed45f`, corpus v1.0.0), all 286 decoded files
matched byte for byte. Sizes include the manifest. Times are local wall times for
`cargo xtask content` with the release compiler already built, including the entry
and statistics checks. The host was shared.

| Encoder | Library bytes | Seconds |
|---|---:|---:|
| flate2 1.1.11 with miniz_oxide 0.9.1, level 6 | 41,226,244 | 59.6 |
| libdeflater and libdeflate-sys 1.27.1, level 12 | 39,370,414 | 66.1 and 63.8 |

That saves 1,855,830 bytes (4.50%). The installer reuses files by stored hash.
From 1.5.0, the old encoder would fetch two files (15,991,852 bytes). Switching
encoders changes every stored hash, so this update fetches all 286 files
(39,296,573 bytes), plus the manifest. Later updates can reuse unchanged files again.
