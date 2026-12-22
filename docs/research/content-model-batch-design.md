# Next content-model batch: a proposal

Proposal of 2026-12-22 for [#671](https://github.com/phynics/cast-iron/issues/671),
[#673](https://github.com/phynics/cast-iron/issues/673) and the open items of
[#134](https://github.com/phynics/cast-iron/issues/134). Nothing here is decided. The owner approved
#671 as work and #673 and #134 as a direction only
([decision](../decisions/2026-11-24-corpus-model-proposals-approved.md)). All of it is post-v1.

## Recommendation

**Let the body own every printed value, and let the compiler read the typed values from it.** The printed rows are
already in the body. For spells, feats, items and creatures the drift check compares both copies today and finds 0
disagreements.

| Item | Proposal | Format change |
|---|---|---|
| #671 weapon and armor statistics | The compiler reads the existing stat block rows into fixed keys. No new corpus keys | None |
| #673 families | A kind for deities and a kind for templates. Leave the other five families as rules | Schema increase |
| #134 one owner | The body owns values printed in stat blocks and feat paragraphs. `[fields]` keeps only what the body does not state | Corpus format 5 |
| #134 structured `hp` | Do not do this. Remove the key with the other duplicates | Part of format 5 |
| #134 lighter tables | Do not do this | None |

**First step:** a strict reader for weapon and armor rows, run by `corpus-check`. It needs no format change and no
corpus edit, and it tests the idea on 463 entries before anything depends on it.
This changes the scope of #671, which asks for new corpus keys and a script to fill them. Those keys would add a
second copy of each value while #134 tries to remove second copies.

## How the counts were made

The corpus is tag `v0.1.78` (commit `4a8c30ad`): 31,773 entries, corpus format 4. A throwaway script read each header
as TOML and each `::: statblock` as rows. "Weapon and armor entries" means the id directories `eq-weapon`,
`tech-weapon`, `eq-armor`, `tech-armor` and `eq-armorenh`, when the entry has a `Critical` or an `Armor Check Penalty`
row. Library sizes come from a local `cargo xtask content` run. Values marked "calculated" were not measured in a
build.

## 1. Weapon and armor statistics (#671)

These are the headings of the tables as the corpus transcribes them. No printed book was opened.

| Book | Weapon table | Armor table |
|---|---|---|
| Core Rulebook, Advanced Player's Guide | Cost, Dmg (S), Dmg (M), Critical, Range, Weight, Type, Special | Cost, Armor/Shield Bonus, Maximum Dex Bonus, Armor Check Penalty, Arcane Spell Failure Chance, Speed 30 ft., Speed 20 ft., Weight |
| Ultimate Combat | Same as the Core Rulebook | Piecemeal armor only: the Core Rulebook columns plus Armor Category |
| Ultimate Equipment | Price in place of Cost. Firearms add Misfire and Capacity. Alchemical weapons have one Dmg column | No table found in the corpus |
| Technology Guide | Price, and adds Capacity and Usage | Price, and adds Capacity and Usage |

Proficiency and the light, one-handed, two-handed or ranged class are group headings in print, not columns. Weapon
groups come from a separate list. The stat blocks hold all three as rows.

**In the stat blocks:** 379 entries have weapon rows (321 `eq-weapon`, 43 `tech-weapon`, 12 `eq-armor`, 3
`eq-armorenh`) and 96 have armor rows (74 `eq-armor`, 22 `tech-armor`). Together that is 463 entries. Most of the
others in these directories are ammunition, alchemical items and modifications.

### Proposed keys

Both groups are optional, and one entry can have both, as a shield does. Price and weight stay with
#672 and the present keys.

| Key | Type and unit | Note |
|---|---|---|
| `weapon.proficiency` | `simple`, `martial`, `exotic` | The Technology Guide's `exotic (firearms)` keeps its detail in the body |
| `weapon.class` | `light`, `one-handed`, `two-handed`, `ranged` | Technology Guide prints `two-handed ranged`: store hands and ranged use separately if a filter needs both |
| `weapon.damage` | List of `{ size, ends }`; `ends` is a list of dice strings | See below |
| `weapon.critical` | List of `{ from, multiplier }`, whole numbers | `19-20/×2` is `{ 19, 2 }`. One item, or one for each end |
| `weapon.range` | Whole feet, omitted for `-` | Range increment |
| `weapon.types` | List of `B`, `P`, `S`, plus `any` or `all` | `P or S` and `B and P` differ in play |
| `weapon.special`, `weapon.groups` | Lists of words | 22 distinct special values, `see text` among them |
| `weapon.misfire`, `weapon.capacity` | Printed string; whole number | 29 `eq-weapon` entries |
| `armor.class` | `light`, `medium`, `heavy`, `shield` | It says whether the bonus is a shield bonus |
| `armor.bonus`, `armor.max_dex`, `armor.check_penalty`, `armor.spell_failure` | Whole numbers; spell failure in percent | No `max_dex` when print has no limit |
| `armor.speed_30`, `armor.speed_20` | Whole feet | One `Speed` row in `eq-armor`, two in `tech-armor` |

**Damage by size.** Store Small and Medium, the two sizes the tables print. Of 380 damage rows, 376 state exactly
those two, 3 state Medium only and 1 states Large only. Tiny and Large values exist only in carry-over entries; leave
them in the body.

**Double weapons.** `ends` holds two dice strings: `1d8/1d6` is `["1d8", "1d6"]`. 17 `eq-weapon` entries print two
values. Three critical rows also differ by end, such as `×3/×4`. A quarterstaff with two equal ends still has two
items, so the list length says that the weapon is double.

**Values the reader must refuse to guess.** 355 of 379 weapon entries have plain dice for both sizes. The other 24
print `Special`, `Varies`, `-`, typed dice such as `1d4 fire`, or another size. They get no number and appear in the
check's report. Two technological armors print different values for compact and expanded forms and need the same
treatment.

### Siege engines and vehicles: out

Only 13 of the 58 `eq-siegeengine` entries have a damage value. They use Aim, Load and Crew,
which weapons lack. In 20 files the body holds four stat blocks, because each size's file repeats all sizes. Fix that
before typing them. Ship and vehicle statistics are in `rule` entries, with rows such as Propulsion.

### The entries with `attributes`

43 entries have damage rows there, and 49 have weapon, armor or siege rows. All 49 are carry-over entries: 31 weapons,
10 siege engines, 6 armors and 2 with no category. No key needs to be migrated:

- 1,701 of all 1,715 `attributes` rows (310 entries) already stand in the same entry's stat block with the same label
  and value. The 14 others are in 5 entries, 9 of them in the madu.
- I found no client code that reads `attributes`.

Review the 14 rows, then remove the whole key in format 5. 12 of the 49 share a title with an `eq-` entry and would
show twice in a weapon table, so the data repository should settle those first.

### Cost

| Use | Cost |
|---|---|
| Filters (class, proficiency, damage type, weapon group) | 1,528 facet values on 463 entries, stored as pairs of small numbers in `search.bin` (29.5 MB decoded). At most about 8 KB decoded, calculated |
| A sortable table | One optional lazy file. A trial with 459 rows gave 62 KB of JSON, 9 KB gzipped. Without it the client would decode 6 item shards, 2.8 MB |
| The same values in `catalog.bin` | At least 1 byte for each of 31,773 rows, 32 KB decoded at startup, plus a schema increase. Not proposed |

## 2. Rule families (#673)

The review says the client infers a family from the id prefix or the book position. In the current code I found no
such rule. The client has a few fixed links (such as natural attacks) and otherwise treats all seven families as
`rule`: no list page, no filter, and the label "Rule".

The haunt kind is the measured case: 59 added and 14 removed lines in 9 files under `crates/`, three pull requests in
two repositories, a full CI run before merge, a period when `main` could not be promoted, and a schema upgrade check
in Chromium and WebKit.

| | New kind | Typed group on `rule` | Tag |
|---|---|---|---|
| Schema increase | Yes, one for any number of kinds | No, if it is an optional entry key like `race_group`. Yes, if it is a new `fields` type | No |
| List page, Home row, search filter, book counts | Follow from the kind | Each needs a special case, as Animal Companions has | Same special cases |
| Catalog cost | 0 bytes for each entry; the kind is already a 1-byte index | 0; the value goes in the search index | Same |
| What it takes away | Book Contents placement, link previews and heading aliases, which only `rule` has | Nothing | Nothing |

**Recommended shape: a kind, but only for a family that readers browse as a list.** Special cases in each list and
count are why the owner rejected the second shape for haunts. A family that readers meet through links should stay a
rule, because rules have link previews.

| Family | Entries | Links to it | What the reader gains | Proposal |
|---|---|---|---|---|
| Deities (`faith`) | 463 | 3,329 | A list. Today no curated book places any of them. All 463 state alignment, pantheon and favored weapon; 462 state domains. Filters: 11 alignments, 35 domains, 37 pantheons | **First** |
| Templates (`template`) | 170 | 785 | A list for building a creature. All state a challenge rating change; each says acquired, inherited or simple | **Second, same increase** |
| Universal monster rules (`umr`) | 134 | 9,458 | Nothing. Readers arrive by link, and a kind would remove the preview | Drop |
| Creature families (`family`) | 114 | 1,779 | Nothing from a name list. A link from creature to family would help, and needs no kind | Drop |
| Subtypes and types | 99 | 743 | Nothing. A subtype filter on creatures would help, and the creature fields already hold the value | Drop |
| Spell definitions (`spelldef`) | 52 | 242 | Nothing. Schools are already a spell filter | Drop |

Deities and templates would still lose the preview on 4,114 links. Extend the preview condition to those two kinds in
the same pull request. Templates also leave book Contents (62 are placed there) and appear as a `Templates N` link
instead.

**No typed fields for either kind.** The compiler can read the filter values from the printed rows. A new `fields`
type would force a second schema increase if it came later. The deity filters add about 2,870 facet values, at most
about 14 KB decoded (calculated).

## 3. Field and body duplicates (#134)

`corpus-check` reports 0 disagreements for every kind. The two copies are equal, so the cost is size and double
editing. Equal copies do not prove a value right: an import error can sit in both, as Major Image showed
(phynics/cast-iron-data#282).

| Kind | Both places | Field only | Body only | Proposed owner |
|---|---|---|---|---|
| spell (3,030) | 3,023 to 3,030 for each key | 6 (`effects`) | 2 | Body |
| creature (3,662) | 3,148 with `hp`; 3,150 with saves | 185 `subtypes`, 29 `cr`, both to review | 458 with `ac`, `hp` and saves | Body, first stat set |
| item (8,096) | 7,171 `price`, 7,454 `weight`, 5,008 `slot` | 2 to 32 for each key | 642 `price`, 271 `weight` | Body |
| feat (3,660) | 3,616 `benefit`, 3,376 `prerequisites` | 1 or 2 | 1 (`special`) | Body |

These counts test whether a labelled row exists, not whether the drift check compares it. A blank or unusual label
counts as "only".

**Why the body.** It is what the reader sees, it has the links and the printed order, and it holds values the fields
lack. 514 creatures have no typed `hp`; 458 of them print it, so reading the body fills most of the gap that
phynics/cast-iron-data#289 describes. Generating the body from fields would lose links and printed wording.

`[fields]` keeps facts the body does not state as a row: `feat_types`, item `category`, option `group`, `trades`,
`features`, and any field-only value above that review keeps.

**The risk.** Today a typing error in one copy fails the check. With one copy it does not. The reader must therefore
be strict: a known label with an unreadable value is an error, and closed sets (school, size, creature type, slot)
stay checked. Do one kind at a time.

**The proof.** First compile with derived values and compare every entry with today's library. Only listed differences
may remain, such as the 458 creatures that gain fields. Then remove the keys; that step must leave the compiled
library byte-identical. The schema does not change, because the client still gets the same fields.

### Hit points: do not add a structure

- 3,148 creatures have `hp`: 2,833 as `84~13d8+26` and 315 as `84 (13d8+26)`.
- 190 hold more than one value and one dice formula: fast healing, regeneration, a force field, or a third number.
  `{ value, dice }` would need a third key for them.
- No client code that I found reads `hp`. As a table in the compiled library it would break older readers and force a
  schema increase.
- The body already prints `84 (13d8+26)`, which is the readable form the item asks for.

### Lighter table syntax: do not do this

The corpus has 2,349 pipe tables and 190 fenced tables. All 190 are in 102 carry-over entries; no other entry needs
the fenced form. A caption line alone would convert 82 of them. The rest have spans, foot rows or several header rows,
which need more syntax for a shrinking set. Fix a table when its entry is replaced.

## 4. Order of work

| Step | App repository | Data repository | Increase |
|---|---|---|---|
| 1 | Weapon and armor row reader in `corpus-check`, with a report of refused rows | Correct the reported rows | None |
| 2 | Filters and the lazy table file; then the list UI | Settle the 12 double entries | None |
| 3 | `deity` and `template` kinds, previews, filters read from the body | Set `kind` on 633 entries by script; add two examples; tag | Schema |
| 4 | Derive spell fields, then feat, item and creature; compare each with today's library | Review field-only values | None |
| 5 | Accept corpus format 5 without the duplicate keys and `attributes` | Remove them by script; tag | Corpus format 5 |

Steps 1 and 2 do not depend on 3 to 5. #672 fits after step 1, because a price number is also a value the compiler can
read from the printed string.

**Should the #670 schema increase carry step 3?** Yes, if #670 raises the schema to 10. Only the two enum values and
their labels need to travel. The entries can follow later with no further increase, as the haunt entries did, and a
kind with no entries does not show on Home.

It saves one upgrade check in two browsers, one full CI run and one release that older app versions refuse. It costs
about 60 lines for each kind, if haunts are a guide, in a pull request about something else. Do not delay #670 for
it, and ask nothing of the data thread before its v1 class options are finished. #670 had no open pull request when
this was written.

Nothing else here needs a schema increase. Optional keys and new filter fields are additive: the client ignores keys
and filters it does not know.

## 5. Questions for the owner

1. **May #671 read the stat block instead of adding corpus keys?** Recommended: yes.
2. **Should the body own printed values for spells, feats, items and creatures?** Recommended: yes, one kind at a
   time, spells first.
3. **Deities and templates as kinds, and the other five families left as rules?** Recommended: yes. If only one, take
   deities.
4. **May the two kinds travel with #670 if it raises the schema?** Recommended: yes, without data.
5. **Close structured `hp` and lighter tables as "not planned"?** Recommended: yes to both.
6. **Siege engines and vehicles out of #671?** Recommended: yes, with a data ticket for the 20 files that repeat all
   sizes.

## Not measured

- Printed books. The columns come from the corpus transcription.
- The WASM size of a new kind or of the weapon table, and any effect on startup time.
- How many rows the strict reader refuses for spells, feats, items and creatures. Step 4 finds out.
