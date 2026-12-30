# Offline language pack format 1

Cast Iron's English library owns permanent `ref/` entry IDs, route and section keys, book membership,
filters, mechanical values and saved data. A language pack supplies display overlays keyed by those IDs.
The same English rules remain readable without any pack. This format supports local conversion and
verification for the v2 prototype. See the [delivery and provenance decision](decisions/2026-12-30-local-language-pack-overlays.md).
The [Foundry pilot](research/foundry-german-conversion.md) documents repeatable draft conversion.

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
The only review states are `draft` and `reviewed`. Reviewers must check equivalence to the targeted
English rule and printing before marking a record reviewed. A pack can be compiled locally with
unresolved rights. Redistribution requires a separate source decision and applicable notices.

### Content fields

At least one of `title`, `body`, `sections` or `display` must contribute a value.

- `title` is a plain-text entry title.
- `body` overlays the initial span before the first top-level English heading. If there is no
  top-level heading, the span is the entire body.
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

## Compiled pack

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
and mechanics. Keep a previously reviewed digest when rebasing a record. Record a new digest only
after review. A stale record can remain in an otherwise compatible pack but supplies no overlay.
Structural checks, including valid links, still apply to stale and draft records.

Use an overlay only for a matching digest and `reviewed` status. If a record is missing, draft or
stale, use English for the whole entry. If a usable record supplies only some fields or sections, use
English for the missing units and label English fallback where it appears. Follow English links,
anchors and saved IDs regardless of the selected locale. Reading must work without a network
request. The prototype CLI verifies these eligibility rules and coverage. App installation, bilingual
search and fallback labels are later reader work.
