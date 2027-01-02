# Private German PRD library

[Issue #1524](https://github.com/phynics/cast-iron/issues/1524) follows the
[GitHub source survey](german-indexed-sources.md). The source library indexes
German Pathfinder First Edition material for offline comparison. Keep every
snapshot, database, derived mapping and provisional language pack outside Git.
The [publication holds](../decisions/2027-01-01-german-source-publication.md)
remain in effect. The reader never opens the research databases.

## Inputs and replay

Start with the [chapter inventory](german-chapters.md) and the
[PRD inventory](german-prd-inventory.md) for the same English snapshot.
Keep the original five JSON indexes. Preserve the exact bytes of the
[spell file](https://github.com/TheDancingElephant/TheGameTable/blob/af2977f697751a525268cfcf20e9fb8e9a9df77d/daten/zauber_prd.json)
and the [crawler checkpoint](https://github.com/overfly42/mcp/blob/cab914100feb1c8dde0e06500814a5dcf08d4c08/progress.json).
The importer checks both SHA-256 pins before reading the rows.

The private manifest is an array with one record for each distinct decoded
site path. Include all seed paths, including failures. For each saved page
record its path, relative filename, UTC observation date and SHA-256 of
the uncompressed HTML. Files ending in .gz are compressed. Record a failed
request with a status such as http-404 or unavailable, omitting the file
and hash. For example, these are two synthetic rows.

```json
[
  {"path":"/Book/Rule","file":"pages/one.gz","observed":"2027-01-02","sha256":"<digest>"},
  {"path":"/Book/Old","observed":"2027-01-02","status":"http-301"}
]
```

The source importer runs offline. It creates a new private SQLite file
with full-text search and refuses to overwrite an existing file.

```sh
heavy devenv shell -- python3 scripts/german-library-nested.py \
  --chapters "$chapters/inventory.json" --inventory "$prd/inventory.json" \
  --manifest "$private/manifest.json" --indexes "$indexes" \
  --spells "$private/zauber_prd.json" --checkpoint "$private/progress.json" \
  --out "$private/library.sqlite"
```

## Reading the results

- `page` records each path once. The seed flag identifies paths in the
  original inventory. A content page can contain a list or a chapter with
  many records. Missing-page notices, index shells, unsupported layouts
  and transport errors have separate statuses.
- `structure` preserves text and ordered markup events including headings,
  tables, paragraph IDs, and include boundaries. The search projection
  removes navigation and normalizes whitespace. Never render the source
  events as HTML or use the search projection as translated prose.
- `marker` records repeated occurrences. A heading or paragraph can identify
  an included page. A numeric match by itself proves neither identity nor
  a complete description. `reference` retains the original link and fragment.
  `frontier` lists additional paths discovered in documents. It can include
  aliases and non-rules destinations. The checkpoint records URL leads only.
- `catalogue` contains the five source indexes. Join `identity_map` by both
  kind and PRD ID. Check the status before using a match. A lead remains
  unconfirmed. `chapter_map` distinguishes English sections on the same ID.
- `spell_copy` preserves the second GitHub spell source separately. Compare
  with the [pathfinder_web database](german-github.md) by numeric PRD ID.
  Disagreement requires checking the original and its boundaries.

For example, run this query against the library with the second database
attached as `github`. Each result is a pair for comparison.

```sql
SELECT s.prd_id, s.title, s.path, s.text, o.german_text
FROM spell_copy AS s
JOIN github.observation AS o ON o.prd_id = s.prd_id
WHERE o.kind = 'spell_detail' AND o.identity_check = 'match'
ORDER BY s.prd_id;
```
