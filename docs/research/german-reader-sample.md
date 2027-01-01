# Local German reader acceptance sample

This v2 sample uses original German fixture text written against the Core entries in the
Cast Iron Data v1.2.10 pin (`c43b797af173607576e31ae043b9140f6073e402`). The record headers
pin the exact English review digests. The fixture compiler checks these digests against the supplied
English library. Review any changed entry before updating its digest. A stale record cannot contribute
an overlay. The sample is for explicit local acceptance and carries its own offline notice.

## Generate the picker inputs

Run from the repository root after compiling the pinned library. On a Nix host run each command
through the dev shell, for example `devenv shell -- heavy python3 scripts/german-reader-sample.py`.

```sh
heavy cargo xtask fetch-sources
heavy cargo xtask content
heavy python3 scripts/german-reader-sample.py
```

The script defaults to `generated/content`. Pass a path to the exact English library installed
by the local reader if it differs. Each run prints the absolute path of a fresh
`.cache/language-packs/german-reader-*` directory. Given the same English library and fixture
sources, the files inside its four pack folders are byte-identical across runs.

| Folder | Expected result |
| --- | --- |
| `initial` | Install revision `german-reader-sample-1` with Light titled **Lichtschein**. |
| `replacement` | Update to revision `german-reader-sample-2` with Light titled **Lichtfunke**. |
| `corrupt` | Reject the replacement with a one-byte change in the stored gzip chunk and unchanged inventory. |
| `incompatible` | Reject the replacement with a mismatched English manifest digest and unchanged payloads. |

For [the v2 reader](https://github.com/phynics/cast-iron/issues/1399), select all five files from
one folder together using the multi-file picker. Use their exact basenames
`manifest.json`, `entries-000000.json.gz`, `lookup.json`, `notices.json`, and `titles.json`.
Browser tests can pass this same list of paths to the file input. The folder groups the files
locally. The picker receives loose files in the [native format 2 layout](../language-pack-format.md#compiled-format-2-local-pilot).
Use the local PWA with the matching English library. The sample needs no web endpoint.

## Expected reader behavior

- Find Burning Hands by **Burning Hands** or **Flammenfächer**, both resolving to
  `ref/spell/burning-hands`. Read its localized prose and display fields, and follow
  **Reflexwurf** to **Saving Throws** (`ref/rule/saving-throws`) in English.
- Find Improved Initiative (**Schneller kampfbereit**) at `ref/feat/improved-initiative`
  with a +4 initiative bonus. Magic Missile (**Arkanes Geschoss**) at `ref/spell/magic-missile`
  has German range and saving throw wording with English prose.
- Read Light (`ref/spell/light`) with its localized title and English mechanics and prose.
  After replacement, look up **Lichtfunke**. **Lichtschein** is removed from the pack lookup.
- Read Detect Magic (`ref/spell/detect-magic`) in English. **Entwurf: Magiegespür** is a
  draft control and returns no pack title hit. **Saving Throws** also returns no pack title
  hit and remains available through the English index.
- Attempt each rejected replacement after installing a valid pack. The installed revision
  and reading preference should survive the failed attempt.

The generator runs the native `compile-pilot`, `check-pilot` and `lookup-pilot` commands.
It checks four usable titles, two localized bodies, one draft and zero stale records, plus the
lookup and rejection cases above. Picker activation and persistence are reader acceptance cases.

## Build isolation

The generator writes only under the ignored `.cache/language-packs/` directory. The site build
publishes the verified English content inventory from `generated/content`. Prepared embeds that
same inventory by path with the English manifest. The fixture source directory and the sample
output directory are outside both input trees.
