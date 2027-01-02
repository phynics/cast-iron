# German feat, item and class passages

[Research issue #1527](https://github.com/phynics/cast-iron/issues/1527) covers
provisional fields in the private v2 German pack. The English context is
Cast Iron Data v1.2.10, schema 11, content version `v79a287bc5d3577e5`.
The [German PRD](german-source-review.md) and Foundry rights reviews remain open.
Keep the snapshots, editable records and field ledger outside the checkout.

## Replay

Run from the repository root. Use an unused output directory. The input can
also be a later German editable tree for the same context with the same source
notices. The optional extra manifest contains one JSON object per line with
a decoded PRD path, a relative gzip file and the SHA-256 of the uncompressed
HTML. The script reads only local files.

```sh
private="$HOME/.local/share/cast-iron/private"
h="$private/de-1524"
work=$(mktemp -d)
heavy devenv shell -- python3 scripts/test-german-features-nested.py
heavy devenv shell -- python3 scripts/german-features-nested.py \
  --context /tmp/cast-iron-1455/context.jsonl --library "$h" \
  --editable "$h/editable" --extra "$private/de-J/observations.jsonl" \
  --output "$work/features"
```

The output contains `editable/` and `features.json`. Each addition lists its
English ID and digest, field paths, source URL with a paragraph or heading
marker, and snapshot digest. The record retains its prior sources and gains
the PRD locator, revision and edition. A Foundry record gains the mixed
notice. Existing fields, reviewed records and partial paragraph translations
take priority. The output remains provisional.

## Selection and limitations

- Feats require a confirmed [index identity](german-prd-inventory.md), matching
  English digest, source book, page number, German title and a complete chapter
  include. The index summary never supplies prose. Check the introduction and
  each labeled field separately for numbers and ordered links. A display field
  also requires a complete English text match to the corresponding structured
  value and no typed links. The two [known feat conflicts](german-feat-gaps.md)
  remain on hold.
- Equipment uses a labeled include in the corresponding equipment chapter.
  Magic items require a confirmed page and explicit description and construction
  dividers. Only the description and, where supported, the existing English
  construction heading get localized. Statistics and construction requirements
  stay English. The expanded short sword passage and five differing magic item
  descriptions remain on hold.
- A class feature needs a matching class page and existing section title.
  Standalone options require a matching class family, book and German title.
  Only a single complete paragraph between anchors qualifies. Skill Mastery
  and Overbearing Advance differ on bonus versus modifier. Cauldron changes
  the bonus type, and Fast Bombs adds an explanation about extra attacks.
  All four stay on hold.
- A German link label can reproduce an English destination only when it uniquely
  names a German record. Source-only links become text. The full ordered list
  of English destinations and anchors must survive. Lists, tables and other
  protected structures, unsupported markup, unresolved links and numeric
  differences leave the field unchanged. These checks cannot establish that
  every clause, spelled-out quantity or printing agrees. A bilingual review
  is still needed.

## Edition and wording conflicts

Independent comparison withheld six more passages after the first replay.
Boar Style changes extra damage to bleed. Feral Combat Training expands
eligibility to additional effects. Steadfast Personality loses its restriction
to mind-affecting effects. Greater Spell Specialization substitutes casting
for preparing fifth-level spells. Grant Initiative reverses a claim about
mastery. Magnet omits limits on pulling at a distance and assisting disarm
attempts. Withhold all dependent display fields as well as those bodies.

See the [combined audit](german-source-audit.md) for results after the holds.
