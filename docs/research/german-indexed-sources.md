# German Pathfinder 1e indexes on GitHub

[Milestone G](https://github.com/phynics/cast-iron/milestone/17) uses a
[private German PRD inventory](german-prd-inventory.md). The comparison on
2027-01-02 found several overlapping indexes. Counts below describe rows in
the pinned files. Adding their counts together would count some spells several times.

## What the files contain

| Snapshot | Observed data | Use in this pilot |
|---|---|---|
| [Decemvirate database](https://github.com/DrMcCoy/decemvirate/tree/5d913a174fa7433a5f25dd42e1cf881c21b750dc/data) | 2,753 German feat rows and 2,672 German spell rows with English names, publication references and separate URL tables. The longest feat description is 195 characters. | Corroborate identity only. Never use the short descriptions as rules bodies. |
| [pathfinder_web fixtures](https://github.com/overfly42/pathfinder_web/tree/1165f7b9373d26a7f0849f7f37ae92661060b1d6/backend/app/fixtures/imported) | All 1,901 spell detail rows have a populated full_description and match a saved PRD ID and title. All 1,506 feat rows match index IDs and titles, but the index has 1,500 unique rows and descriptions stop at 250 characters. There are also equipment, class and magic item files. | Compare coverage. Flattened text alone cannot establish completeness or link identity. |
| [TheGameTable spell database](https://github.com/TheDancingElephant/TheGameTable/blob/af2977f697751a525268cfcf20e9fb8e9a9df77d/daten/zauber_prd.json) | 1,862 populated spell texts with matching German PRD IDs and names. | Secondary comparison. |
| [Spell book generator](https://github.com/Famondir/spell-book-generator/blob/8c317eb0f20baaede7fac03bf86dfa45783737ea/tools/import-rules-de.mjs) | 2,636 German records, 2,633 populated texts. Its importer starts with MyPFDB and fills gaps from the PRD. | Separate provenance review required. The combined file does not establish PRD origin on its own. |
| [PRD Better Search](https://github.com/sebadorn/prd-better-search/tree/2b7f1267a176cb71f8c8a78d4331656571e9ac97/server/translation-data) | 3,281 English search keys, sometimes with multiple German terms. | Vocabulary leads only. |
| [Crawler checkpoint](https://github.com/overfly42/mcp/blob/cab914100feb1c8dde0e06500814a5dcf08d4c08/progress.json) | 2,955 visited URLs and 10,405 queued URLs. Old and current path formats coexist. | Chapter discovery only. A queued URL provides no evidence of its contents. |

The [publication holds](../decisions/2027-01-01-german-source-publication.md)
remain in force. A repository license alone does not settle the provenance of
its imported material. Keep all downloads, derived bilingual maps and packs
outside Git. No GitHub files are fetched by the app.

## Reproduce the identity comparison

Save the pinned Decemvirate database locally. Use the matching inventory,
evidence and verified English context from the source-only pass. The scripts
run from the repository root in the dev shell.

```sh
heavy devenv shell -- python3 scripts/german-identities-nested.py \
  --database "$private/pathfinder.sqlite" --context "$private/context.jsonl" \
  --inventory "$prior/inventory.json" --indexes "$indexes" \
  --evidence "$prior_evidence" --out "$private/identities"
```

The read-only query checks the snapshot digest before opening SQLite. It
requires the same kind, a mapped publication, both titles and an English
Archives of Nethys path. A supplied PRD permalink must agree. Conflicting
pages, prior decisions and already occupied fields stay out. The private
`identities.json` reports each decision. Pass the extended `evidence.json`
to the existing importer with the same snapshots. Only the actual PRD row
supplies the new title. The normal verifier still checks the English library.

The first pass against the source-only #1511 inventory produced 564 additional
feat title candidates. This count excludes every existing title. The index
also contains 2,287 spell and feat rows outside the current publication map.
