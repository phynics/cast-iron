# German PRD chapter inventory and Core mapping

[Chapter inventory #1515](https://github.com/phynics/cast-iron/issues/1515) ·
[Core mapping #1520](https://github.com/phynics/cast-iron/issues/1520) ·
[v2 localization #1223](https://github.com/phynics/cast-iron/issues/1223)

This study uses the German PRD's front-page navigation, Core Rulebook chapter HTML
and selected standalone pages. The Core snapshots were observed on 2027-01-01 UTC.
The English comparison is the Cast Iron Data v1.2.10 language-pack context
(schema 11, content version `v79a287bc5d3577e5`). The input German tree is the
previously verified provisional Foundry and PRD pack
`11.5.2-prd-be9d3d56d58c44fe`. Rights review for both sources remains open.
[German PRD source review](german-source-review.md)

The run found **1,162 paths**. The saved menu lists 194 of those paths. The
64 observed Core pages contain 914 heading occurrences, counting repeated
includes where they appear. The remaining 1,098 paths have link evidence only.
The observed set comprises the Core landing page, its 19 chapter links, and 44
standalone class, race and skill pages.

| English Core kind | IDs in context | IDs with chapter evidence | New titles | New complete bodies |
| --- | ---: | ---: | ---: | ---: |
| Class, including NPC classes | 16 | 11 | 0 | 0 |
| Race | 7 | 7 | 0 | 0 |
| Skill | 36 | 36 | 26 | 0 |
| Rule | 546 | 95 | 62 | 13 |
| Total | 605 | 149 | 88 | 13 |

The other 456 English IDs lack a mapping in this pass. The 149 mapped IDs
include 23 explicit holds and 12 targets with an existing record that took
precedence. Seven of the mapped IDs also have a racial-trait section locator.
All 6,163 existing records compare byte for byte with the input tree.

## What the inventory measures

The inventory records site navigation paths, the Core links found in the saved
articles, and whether each destination has its own snapshot. Observed pages carry
the SHA-256 hash, observation date, page title, heading IDs and levels, named
anchors when present, and numeric page markers. A chapter can contain multiple
numeric page markers because the site embeds other pages. Numeric markers and
heading IDs describe the observed site, while `ref/` IDs identify the English
entries. Site paths and menu order provide no evidence of print order, revision
history or printing. A link-only path can lead to a page, a navigation hub or a
listing and needs inspection before it can count as a source passage.
[German PRD Core Rulebook](https://prd.5footstep.de/Grundregelwerk)

The standalone Core snapshot pass followed direct same-chapter links in the
race, base-class and skill chapters. The other books' menu paths are leads.
Spell, feat, item, creature and trait records remain covered by the separate
five-index study. Prestige classes, individual creature rules and the full
inventory of Core rule headings still need mapping.
[German PRD index inventory](german-prd-inventory.md)

## Review findings

- Core race chapters use plural headings and provide sections for racial
  traits. The English race records also carry separately sourced options.
  The ledger maps the seven racial-trait sections by their canonical anchors.
- The ten Knowledge specializations share a German skill page. The aggregate
  skill has its own provisional title from the shared page. Each specialty needs its own span and comparison
  before importing any content.
- The two Aid Another entries have separate skill and combat locations. The
  German skill passage lacks the English cross-reference to the distinct combat
  entry. Both stay on hold.
- German Feint omits the melee qualifier on the next attack. The German casting
  time passage lacks the separate once-per-round limit for swift-action spells.
  The spellbook sale passage adds a 5,000 gp valuation, and the copying passage
  refers to costs per page where English refers to costs per spell. These
  passages stay on hold pending edition or errata evidence. Disarm also differs
  at the exact ±10 margin, and Death Attacks describes the failed save differently.
- For the simple rules staged with prose, the reviewer compared the complete
  bounded passage with the English entry. The importer also checks typed
  structure, numbers and canonical links. This is provisional evidence against
  the pinned English context. The German printing number is unknown.

## Replay the private study

Keep the inputs and output outside the checkout. The command reads local files
and prints the path of a new private output directory.

```sh
python3 scripts/german-chapters-nested.py \
  --home "$snapshots/home.html" \
  --pages "$snapshots/pages" \
  --manifest "$snapshots/snapshots.json" \
  --context "$english_context" \
  --existing "$verified_editable_tree" \
  --evidence "$snapshots/evidence.json"
```

The manifest is a JSON array with `path` (decoded local site path), `file`
(snapshot basename), `sha256` and `observed` (ISO UTC date). The saved home
page supplies navigation and is hashed in the output. The snapshot pass used
public chapter URLs and the site's robots rules. It skipped revision,
administration and file-handler URLs. The command itself has no downloader.
[German PRD robots rules](https://prd.5footstep.de/robots.txt)

Each evidence row supplies a canonical `target`, `english_sha256`, snapshot
`path` and `snapshot_sha256`, the exact normalized German `title`, a review
`note`, and a `heading` such as `h47-1` or null for the page title. Set
`english_section` to record an English section locator in the ledger, keeping
its existing language-pack fields. Whole-entry actions are `lead`, `hold`,
`title`, `body`, and `title,body`. Body actions also require a bounded
heading, `mechanics` comparison notes, and a `links` map. Each German link
gets an explicit canonical target and optional anchor, or null to retain only
its label. Canonical link destinations, multiplicity and order must match the
English passage. The script copies existing records byte for byte and stages
eligible new targets with provisional German PRD attribution. Existing packs
must also pass the machine-provenance check, including composed or mixed
notices and machine locators in combined source references.

`inventory.json` contains the observed and link-only paths, the English gap
ledger by kind and ID, and the evidence digest. `editable/` contains the
provisional translation tree. Use the native provisional compiler and checker
against the same library before using the tree in the app.
[Existing provisional workflow](german-prd-inventory.md)
