# Offline language pack formats

Cast Iron's English library owns permanent `ref/` entry IDs, route and section keys, book membership,
filters, mechanical values and saved data. A language pack supplies display overlays keyed by those IDs.
The same English rules remain readable without any pack. This format supports local conversion and
verification for the v2 prototype. See the [delivery and provenance decision](decisions/2026-12-30-local-language-pack-overlays.md).
The [Foundry pilot](research/foundry-german-conversion.md) documents repeatable draft conversion.
See the [German source review](research/german-source-review.md) before considering publication.

## Editable input

Keep a directory per locale. Put `pack.toml` at its root and one UTF-8 `*.translation` file per
target under `records/`. Only immediate children with that extension are read. File names are for
editors and may differ from entry IDs.

```toml
format_version = 1
locale = "de"
revision = "1"

[notices]
original = "Original illustrative translation by the fixture authors."
```

Use a lowercase two- or three-letter language code other than `en`, optionally followed by
hyphen-separated alphanumeric subtags of two to eight characters. Choose a consistent spelling such
as `de`, `ja` or `pt-BR`. Revision is an opaque nonempty publisher-assigned string. Change it
when distributing a new snapshot. Notice keys identify verbatim attribution and license text stored
in the pack for offline display.

Start each record with two `+++` delimiter lines enclosing TOML front matter. The remaining text is
one typed JSON object. This example shows an original fixture. Replace the example digest with the
output of `language-pack digest` after checking the English entry.

```text
+++
target = "ref/bell"
source_locator = "handwritten/bell"
source_revision = "1"
edition = "fixture"
rights_basis = "original"
notice = "original"
review = "reviewed"
english_sha256 = "0000000000000000000000000000000000000000000000000000000000000000"
+++
{
  "title": "Blechglocke",
  "display": {"benefit": "Die Glocke klingt einmal."},
  "sections": {
    "sounds": {"title": "Klang"}
  },
  "body": [
    {"type": "paragraph", "content": [
      {"type": "text", "text": "Die Glocke klingt einmal."}
    ]}
  ]
}
```

The converter must resolve the source independently and write the existing permanent English ID as
`target`. The compiler rejects unknown IDs, legacy IDs, duplicate targets and unknown fields.
`source_locator` identifies the exact source record or passage, `source_revision` pins the snapshot,
and `edition` identifies the printing or editorial edition. `rights_basis` records the asserted
basis or pending determination. `notice` references a notice key. Treat provenance as plain text.
The review states are `draft`, `reviewed` and `provisional`. Use `provisional` only for the
local format 3 workflow below. Reviewers must check equivalence to the targeted English rule and
printing before marking a record reviewed. A pack can be compiled locally with
unresolved rights. Redistribution requires a separate source decision and applicable notices.

### Content fields

At least one of `title`, `body`, `paragraphs`, `sections` or `display` must contribute a value.

- `title` is a plain-text entry title.
- `body` overlays the initial span before the first top-level English heading. If there is no
  top-level heading, the span is the entire body.
- Optional `paragraphs` maps a zero-based top-level English block index (a decimal string
  without leading zeros) to an array containing one typed paragraph. Use it only for ordinary
  paragraphs in a span that cannot be replaced as a whole. The English entry digest binds the
  index to the original text. Link targets and anchors must match in order. A translated
  introduction leaves the adjacent stat block intact and does not count as a whole body.
- `sections` maps final English heading keys to an optional plain-text `title` and an optional
  typed `body`. Use the keys computed by [the canonical heading traversal](../crates/schema/src/headings.rs),
  including disambiguation suffixes. Each mapping contributes at least one value. For a top-level
  heading, a section body overlays the span after that heading and before the next top-level
  heading of any level, or the end of the entry. A nested heading can receive a title overlay.
  Keep English heading keys, order and levels. Resolve links before substituting any labels.
- `display` maps keys to plain-text wording. Version 1 supports existing spell fields
  `casting_time`, `components`, `range`, `duration`, `saving_throw` and `spell_resistance`, and
  existing feat fields `prerequisites`, `benefit`, `normal` and `special`. Use English values in
  calculations, filters, route generation and any logic that infers mechanics, even if this wording
  renders on screen.

For each body span, keep all consecutive leading top-level English stat blocks in place. Replace
the entire remainder only if it is nonempty and consists exclusively of paragraphs, tables and
lists with recursively replaceable contents. An entry link, quote, nested heading, or stat block
after prose or inside a list makes the whole span ineligible. A stats-only or empty span is also
ineligible. Omit its body overlay to keep the original English blocks. Spell effect rows and
typed effect values stay English in format 1.

Body blocks are `paragraph` with a `content` inline array, or `table` with `headings` (one row)
and `rows` (one or more data rows). A table row is an array of cells of the same width as the
headings. A cell is an inline array and may be empty. A `list` takes an `ordered` boolean and
a nonempty `items` array, with each item a nonempty array of body blocks.

Inline nodes use `type` of `text` with a `text` string, `break` with no fields, `emphasis` or `strong` with a nested
`content` array, or `link` with `target`, plain-text `label` and optional `anchor`. A link must
resolve to a permanent English ID and, if supplied, a canonical heading key in that entry. Its
destination may fall back to English. Render these nodes as typed content and escape every string.
No inline HTML interpretation or raw URLs are part of the format.

## Compiled format 1

```sh
cargo xtask language-pack digest generated/content ref/example
cargo xtask language-pack compile generated/content /local/editorial/de target/language-packs/de
cargo xtask language-pack check generated/content target/language-packs/de
```

Create the output's parent first. The output must be a new directory. Compilation validates every
record before creating output and writes the manifest last. Keep editable snapshots and generated
packs local. Store the pack in a location separate from the English library and its manifest.

The UTF-8 JSON `manifest.json` has four members.

| Member | Contents |
|---|---|
| `pack` | `format_version`, `locale`, `revision` and `notices` from `pack.toml` |
| `base` | English `schema_version`, `content_version` and lowercase SHA-256 `manifest_sha256` of the exact English manifest bytes |
| `coverage` | `english_entries` from the English shards. `translated_entries` counts usable records, and `titles`, `bodies`, `sections` and `display_fields` count their supplied entry titles, initial bodies, section mappings and display keys. `stale` and `draft` count ineligible records, checking staleness first. |
| `files` | Inventory sorted lexically by path. Version 1 has exactly one row for `records.json`, with relative `path`, byte count `bytes` and lowercase SHA-256 `sha256` of those bytes. |

`records.json` is an array sorted by target ID, strictly increasing. Each object has `metadata`
(the eight front matter keys) and `content` (the JSON body object). JSON optional fields may be
absent or null. The compiler emits compact JSON with sorted maps and no timestamps. Verify format,
base, inventory bytes, records and recomputed coverage before activation. An incompatible or invalid
pack cannot supply any overlay. Content version and schema alone do not substitute for comparing the
manifest hash. The English manifest, default install and standalone HTML do not refer to the pack.

## Review and fallback

`english_sha256` is the SHA-256 of the compact UTF-8 Serde JSON serialization of the target
`RuleEntry` read from the verified decoded English shard by the native schema reader with
`printed-fields` enabled. The native command is the reference for the byte encoding. In a
canonical compiler-generated shard, the digest can also be computed from the exact bytes of the
entry object in the decoded array, without the surrounding separator or brackets. The digest
covers the entire entry as a conservative review boundary, including its wording, fields, citations
and mechanics. Keep a previously reviewed digest when rebasing a record. A reviewed record may adopt a new
digest only after review. For a new provisional record, take the current digest from verified
conversion context for its uniquely resolved target. A stale record can remain in an otherwise compatible pack but supplies no overlay.
Structural checks, including valid links, still apply to stale and draft records.

The ordinary reader uses an overlay only for a matching digest and `reviewed` status. If a record is missing, draft or
stale, use English for the whole entry. If a usable record supplies only some fields or sections, use
English for the missing units and label English fallback where it appears. Follow English links,
anchors and saved IDs regardless of the selected locale. Reading must work without a network
request. Both the native verifier and the offline installer enforce these eligibility rules and coverage.
The reader integration described below supplies overlays for rendering and search.

## Compiled format 2 local pilot

Editable format 1 input without provisional records can produce either format 1 or 2. The original `compile` and
`check` commands retain their format 1 behavior. Use the editable records to rebuild an existing
format 1 pack into format 2. Each verifier applies its own layout. The reader handoff below
uses format 2. Neither format changes the English content schema or index.

```sh
mkdir -p .cache/language-packs
cargo xtask language-pack compile-pilot generated/content /local/editorial/de .cache/language-packs/de
cargo xtask language-pack check-pilot generated/content .cache/language-packs/de
cargo xtask language-pack lookup-pilot generated/content .cache/language-packs/de 'Example title'
```

Use a new directory under the repository's ignored `.cache/` or outside the repository. Keep
the directory off publication paths. Every format 2 artifact has scope `local-pilot` and may
contain material with pending rights. `reviewed` refers to equivalence to English. Source
clearance and any publication format are separate decisions.

The files use compact UTF-8 JSON before compression. The manifest has `format_version: 2`, `scope: "local-pilot"`, `locale`, `revision`,
`base` and `coverage` with the same meanings as in format 1, `record_count` (all records), and a
lexically sorted `files` inventory. Every row gives the exact stored `path`, `bytes` and `sha256`.
Gzip rows additionally give decoded `bytes` and `sha256` in a `gzip` object.

| Path | Contents |
|---|---|
| `entries-000000.json.gz`, etc. | Zero-indexed chunks of 16 typed format 1 records in increasing ID order across the entire pack. Only the last chunk can be shorter. A zero-record pack has no chunks. Draft and stale records remain available for local audit. |
| `titles.json` | Rows of `target`, `english`, `localized`, sorted by ID. Only usable records with a localized title contribute a row. |
| `lookup.json` | Map from normalized whole titles in either language to sorted, distinct permanent IDs. Trim and collapse Unicode whitespace and lowercase each word with Rust Unicode lowercase rules. Keep punctuation and diacritics. Two matching names for one ID yield one ID. A title collision across IDs keeps all IDs. |
| `notices.json` | Map of notice keys to offline attribution and license text as provided by the editable pack. Every record, including drafts, references a key. |

Chunks are single gzip members at level 6 with mtime zero, OS 255 and no original filename.
The title and lookup files (including their provisional counterparts) can each store up to
8 MiB. Every other file, including the manifest, retains the 2 MiB stored limit. Maximum decoded size per chunk is
1 MiB. Oversize input fails compilation. For local measurement, installed size sums all stored
files including the manifest and assumes gzip is retained. The largest decoded chunk is a byte
count, independent of the runtime's parsing overhead or peak memory.

### Reader handoff

1. Check format, local scope, and the hash and version fields of the exact English manifest.
   Require the complete inventory and verify each file's stored size and hash. Bound decoding
   by the advertised length and format limit, and check the decoded size and hash.
2. Read typed chunks in order, checking each target, anchored link, notice, section and display
   field against English. Index eligible overlays by permanent ID. Recompute coverage and the
   title sidecars using digest and review eligibility before making the pack available.
   The native `check-pilot` command is the reference verifier. The digests detect corruption and
   bind the English base. Source authenticity would require a separate trusted distribution path.
3. Keep the English index active and combine its results with optional title hits by English ID.
   `lookup-pilot` demonstrates exact normalized title lookup after verification. It prints a JSON
   array of IDs for a hit and `null` for a miss. English-only entries stay in the English index.
4. Render only usable fields and resolve every destination and fragment against English. Retain
   English fallback when a pack fails verification or a record lacks an eligible overlay. The
   original fixture demonstrates a localized table linking to an English-only entry and anchor.
5. Keep the pilot outside default installation, site assets and Prepared HTML.

### Installed site and reader API

In **Settings → Reading → Rules language**, select every file inside a verified local pack folder together
with **Choose language pack files**. Review the locale, revision, source notices, usable coverage
and stored size, then confirm **Install language pack** or **Update language pack**. The app keeps
one optional local pack. The first install selects it, and replacing it preserves the English or
pack choice. The file picker also accepts a pack in a different locale as a replacement. Select
English to keep the pack for later, or use **Remove language pack** to free its storage.

Installation and selection are offline. Verification reads the exact installed English manifest
and hashes the needed decoded English shards. An English library with a different manifest
requires a compatible pack. If the server lists the same files under updated manifest details,
use **Refresh English library details** to verify the files already on this device and explicitly
adopt those bytes. This fetches only the manifest. If the installed pack matched the old
manifest, the reader keeps it available for removal or replacement and uses English.
If another tab changed the installed English manifest while you were previewing a pack,
Settings reopens with the current library and asks you to choose the files again.
Startup reverifies the stored files. While verification runs or
when a pack is missing or unreadable, the reader uses English. A failed or canceled replacement
leaves the previous selection and pack available. The daily English update check is independent.

For PWA reader code, call [`use_rules_language()`](../crates/web/src/rules_language.rs) inside the
Reader context. Read `active()` inside a tracked closure or memo. It returns an optional shared
verified snapshot and reacts to successful changes. Absence means English. Take a new snapshot
in the reactive read instead of keeping the result from an earlier selection.

- `pack.overlay(&entry_id)` gives eligible typed `Content` for a permanent English ID. Read
  `title`, `display`, the initial `body`, or `sections.get(english_heading_key)`. A missing
  overlay, field or section part uses the English value. Body and inline variants are defined in
  [the shared format module](../crates/schema/src/language_pack.rs). Follow the span rules above
  when inserting the translated nodes.
- `pack.lookup(query)` yields the IDs of eligible whole-title matches from either language.
  Keep searching the ordinary English index and merge by ID. Use the English entry for routes,
  fragments, books and mechanics. Retain the English title when presenting a bilingual result.
- The current Settings flow verifies and selects packs. Entry rendering, fallback labels and
  search integration use the API in subsequent changes. Prepared Cast Iron has no pack controls
  or pack context.


## Compiled format 3 local provisional preview

```sh
mkdir -p .cache/language-packs
cargo xtask language-pack compile-provisional generated/content /local/editorial/de .cache/language-packs/de-local
cargo xtask language-pack check-provisional generated/content .cache/language-packs/de-local
```

Only the explicit local compiler accepts `review = "provisional"`. Use this state for a safely
converted display overlay whose equivalence to English has yet to be reviewed. A converter must
resolve the target and edition unambiguously before emitting it. Withhold ambiguous mappings.
Where there is a unique target but the record remains unsuitable for preview, keep it as a draft
or leave it out. Never use a new digest to silently renew approval or automatically promote a
provisional record to reviewed. The verifier checks the permanent target, English digest,
nonempty source locator, revision, edition and rights basis, the named notice, and all typed
field and link constraints. Duplicate target IDs fail verification. The pack carries the
converter's provenance assertions. Verifying them against the external source is an editorial task.

Format 3 uses the same chunk and hash layout and limits as format 2. Its manifest declares
`format_version: 3` and `scope: "local-provisional"`. The existing `coverage` counts active
reviewed records and reports all drafts and stale records, checking staleness first.
`provisional_coverage` uses the same shape and English entry count, with its translated counts
limited to active provisional records and its `draft` and `stale` counts set to zero.

| Path | Contents |
|---|---|
| `titles.json` and `lookup.json` | Active reviewed records with titles, using the format 2 encoding. |
| `provisional-titles.json` and `provisional-lookup.json` | Active provisional records with titles, using the same encoding. These files are required even when empty. |

The verifier reconstructs both title and lookup pairs separately from the chunks and compares the
exact bytes. Stale and draft records contribute to neither index. Format 1 and 2 compilers and
verifiers refuse provisional records. Settings accepts verified format 2 and format 3 packs.

A preview-aware installer can use `PilotManifest::validate_local` and
`PilotManifest::verify_local_records` after verifying all file sizes and hashes as in the reader
handoff. The result supplies separate `reviewed` and optional `provisional` ID sets and name
lookups. In the default mode, expose only the reviewed set and lookup. When the user explicitly
enables preview, also expose the provisional set and merge title hits by permanent English ID.
Use membership in the provisional set to label the overlay. Continue to use the English index,
routes, mechanics and fallback in both modes. Keep these artifacts local and outside site,
Prepared HTML and publication inputs.

In **Settings → Reading → Rules language**, select the installed pack and turn on
**Preview provisional translations**. The preview preference survives an offline reload for this
installation. Selecting English suspends preview. Replacing or removing the pack clears its
preview preference. A failed replacement leaves the previously installed pack and preference
available. Provisional entries display a label in the reader, link preview and search results.
