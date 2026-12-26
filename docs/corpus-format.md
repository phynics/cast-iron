# Corpus format

The corpus is a plain-text form of the compiled rules library. One file holds
each entry, and a few small files hold the reviewed source data that the entries
cannot derive. A human can edit an entry without touching Rust, and a compiler
can rebuild the library from the corpus.

This document is the format specification. `crates/corpus` is the executable
definition: `write_entry` and `read_entry` must agree for every value the schema
can hold.

## Layout

```text
corpus.toml                     format version and the defaults entries omit
entries/<id without ref/>.md    one entry per file
publications.toml               publication metadata used by the catalogue
books.toml                      curated chapter order (BookIndex); formats 1 and 2
books/<publication-id>.toml     one curated book; format 3 (replaces books.toml)
legal.toml                      licences, Product Identity, per-publication bases, Section 15, dataset pins
exclusions.toml                 what the import left out and why; rows are only appended, a later row can supersede one
history.toml                    frozen results of the import; not edited (one exception: a topic page)
aliases.toml                    legacy-to-canonical map (optional, when the library has one)
option-groups.toml              class-option vocabulary (optional, schema 4)
membership-exceptions.toml      book memberships that stay without a `[[sources]]` row on purpose (optional; read only by corpus-check)
```

The path is derived from the permanent id. `ref/spell/fog-cloud` is
`entries/spell/fog-cloud.md`; `ref/carried/core-rulebook/rules/glossary/special-abilities`
is `entries/carried/core-rulebook/rules/glossary/special-abilities.md`. Every
published id starts with `ref/`, so the rule is reversible: remove `entries/`
and `.md`, then prepend `ref/`. The file also stores `id` in the front matter, and the
reader rejects a file whose path does not match it.

Ids never change. Moving a file, or editing an id, is a data error. A legacy id gets a
row in `aliases.toml` and never a second meaning; the corpus does not invent a new path
for an existing id.

## Entry front matter

The file starts with `+++`, then TOML, then a closing `+++` line. Keys appear in
schema order. Empty keys are omitted. `links` is never written; the reader
recomputes it from the body. `license_refs` is written only when it differs from
the default in `corpus.toml`, and `relations` never holds a prerequisite that
`prerequisite_feats` already states (see the key table).

Front-matter strings hold plain characters, not HTML entity references. `corpus-check`
fails on a named or numeric reference (`&mdash;`, `&times;`, `&#39;`, `&#x2014;`) in the
title, the tags, or a typed field. Write the character (`—`, `×`), or omit an optional key
when the value means "none" (a `weight` printed as a dash). Body text is not scanned for it.

```text
+++
id = "ref/spell/fog-cloud"
kind = "spell"
title = "Fog Cloud"
aon = "SpellDisplay.aspx?ItemName=Fog%20Cloud"
source_ids = ["core-rulebook", "mythic-adventures", "potions-and-poisons"]
section = ["Spells", "Spell Descriptions"]
parent = "ref/spell"
tags = ["fog"]
provenance = [
  { dataset = "pathfinder-data-1-e", record = "fog_cloud", path = "json/spells4.json" },
]
relations = [
  { kind = "part", target = "ref/race/dwarf", label = "alternate" },
]

[[sources]]
publication = "core-rulebook"
page = "221"

[fields]
kind = "spell"
school = "conjuration"
subschools = ["creation"]
levels = [
  { class = "Arcanist", level = 2 },
  { class = "Druid", level = 2 },
]
casting_time = "1 standard action"
components = "V, S"
range = "medium (100 ft. + 10 ft./level)"
effects = [
  { label = "Effect", value = "fog spreads in 20-ft. radius" },
]
duration = "10 minutes/level"
saving_throw = "none"
spell_resistance = "no"
+++
```

The example is illustrative: it shows every header key, while the real Fog
Cloud entry (Core Rulebook) omits the keys it does not have and carries every
class level and the full body below.

### Header keys

| Key | Type | Rule |
|---|---|---|
| `id` | string | Permanent `ref/` id. Required. |
| `kind` | string | `EntryKind` slug: `rule`, `spell`, `feat`, `creature`, `item`, `class`, `prestige_class`, `race`, `skill`, `affliction`, `trap`, `haunt`, `deity`, `template`, `trait`, `racial_trait`, `archetype`, `class_option`. Required. |
| `title` | string | Display title. Required. |
| `aon` | string | Optional Archives of Nethys page, as a path relative to `https://aonprd.com/`, such as `FeatDisplay.aspx?ItemName=Power%20Attack`. It names a `*Display.aspx` page with `ItemName`, `FixedName`, or `FinalName`; no scheme, host, leading slash, or fragment. |
| `source_ids` | array of strings | Publication ids. Every one must exist in `publications.toml`. Every entry names at least one, except a [topic page](#topic-pages). |
| `section` | array of strings | Breadcrumb inside the rules hierarchy. |
| `parent` | string | Containing rules entry; must resolve to another entry. Omitted when absent. |
| `tags` | array of strings | Stable labels such as `standard_race`. `topic-index` marks a [topic page](#topic-pages). |
| `race_group` | string | Optional header key for a `race` entry: `core_race`, `featured_race`, `uncommon_race`, or `other_race`. The first three are the Advanced Race Guide's printed chapters; `other_race` is a race printed outside them. `corpus-check` requires it on every entry of kind `race` once any race carries it, so the corpus pinned before the data still compiles; the pin and that check therefore land in the same change. The key is rejected on every other kind. |
| `provenance` | array of tables | Optional. `dataset`, `record`, `path` of the upstream record the entry came from. **Frozen history: do not edit it, and leave it out of a new entry.** |
| `license_refs` | array of strings | Omitted when it equals `[defaults] license_refs` in `corpus.toml` (today `["ogl-1.0a", "legal#community-use"]`). Written only for an entry that differs; an empty list is written as `license_refs = []`. Each value is a licence id from `legal.toml`, or `legal#community-use`. |
| `relations` | array of tables | `kind` (`part`, `archetype`, `prerequisite`, `variant`, `addon`, `revision`), `target`, and an optional `label`. Labels are closed per kind: `or` on `prerequisite`; `alternate` on `part`; exactly one of `mythic`, `stamina`, `changes` on `addon`; none, `removed`, or `merged` on `revision`; none on `variant` and `archetype`. A feat's prerequisite relations are **derived** from `prerequisite_feats`, one per listed feat, in list order, so they are not stored. Only a prerequisite that the list cannot state stays here: one with a `label` (`or`) or one whose target is not in the list. |
| `access` | array of tables | Optional, for any kind: who the entry is meant for. See [Access](#access). |
| `sources` | repeated `[[sources]]` table | Optional. One row per printed citation, in print order. `publication` is a publication id that must also appear in `source_ids`; `page` is optional. See [`[[sources]]`](#sources). |
| `expanded_in` | repeated `[[expanded_in]]` table | Optional. A book that expands the entry without printing it: `publication` (must not be in `source_ids`), optional `page`, optional `via` entry id. Never membership. See [`[[expanded_in]]`](#expanded_in). |

### `[[sources]]`

A printed citation, one row per publication in the order the book prints it. The rows
replace a `**Sources:** Book pg N` line that the import used to leave in the body; the
compiler carries them to the client as the optional `sources` entry field.

```toml
[[sources]]
publication = "ultimate-combat"
page = "221"

[[sources]]
publication = "advanced-players-guide"
page = "12-14"
```

`publication` is a publication id from `publications.toml`, and `corpus-check` also requires
it in `source_ids`. Keep `source_ids`: it is the stable, ordered list that active-book
filtering uses. `page` is optional. It is a string, not a number, because printed pages are
not always one number: `"12-14"`, `"263-4"` and `"inside cover"` all occur. The writer puts
the rows in list order and leaves `page` out when the citation has none.

### `[[expanded_in]]`

A credit for a book that expands an entry without printing it, for when the expanding text
has no entry of its own. It is **not** membership: the book is not in `source_ids`, and
membership, counts, filters, search extra sources and page order never read the rows. When the
expanding text has its own entry, use a relation (`variant`, `addon`) instead.

```toml
[[expanded_in]]
publication = "monster-summoners-handbook"
page = "18"
via = "ref/spell/summon-monster-ii"
```

`publication` is required. `page` is optional and a string, as in `[[sources]]`. `via` is optional
and is an entry id. The rows follow `[[sources]]` in the header, in list order, with the keys in
the order shown; the writer leaves out an absent `page` or `via`. `corpus-check` requires that:

- the publication exists in `publications.toml`;
- the publication is not in the entry's `source_ids`;
- `via` resolves to an entry whose `source_ids` include the publication.

The compiler carries the rows to the client as the optional `expanded_in` entry field. It is
additive, so the schema version does not change.

### Topic pages

A topic page is a rules page that only lists topics of several books, such as `Specific Rulesets`.
No book prints the page, so it names none:

```markdown
+++
id = "ref/rule/specific-rulesets"
kind = "rule"
title = "Specific Rulesets"
tags = ["topic-index"]

[fields]
kind = "none"
+++

These rules cover narrow cases.

::: entry-link
target = "ref/rule/performance-combat"
title = "Performance Combat"
:::
```

A topic page fulfils all of these conditions, and it is the only entry that may leave `source_ids`
out:

- its `kind` is `rule`;
- its `tags` hold `topic-index`;
- it has no `source_ids` and no `[[sources]]` row;
- its body has at least one `entry-link` block, at the top level or inside a list or a quote.

The tag states the intention. Without it, a page that lost its `source_ids` by mistake would pass.

**The books of the listed topics are derived.** Do not write them. The compiler reads the
`source_ids` of each entry that an `entry-link` block of the page names, in page order, and keeps each
book once. A listed topic page gives the books of its own topics, and the compiler reads each page
once, so a loop ends. A link in a paragraph does not count. The reader sees the page while any of
these books is active. The page is a member of none of them: no book counts it, no book filter finds
it, and no row names a book for it. The Books page lists the topic pages in its last group, `Rules by
topic`, and search finds them.

`corpus-check` fails when:

- an entry has no `source_ids` and no `topic-index` tag;
- an entry has the tag and misses one of the other conditions (the message says which);
- the topics that the page lists are in no book, for example because two topic pages list only each
  other. No reader would ever see the page;
- a book file places the page. The rule for every placement covers this: a book can place only an
  entry that names the book in `source_ids`;
- `membership-exceptions.toml` still has a row for the page and one of its former books;
- `history.toml` still has a `[[book_order.unplaced]]` row for the page (see [Coverage](#coverage)).

So the change that takes the book away from a page also removes its node from the book file, its
`[[sources]]` rows and those two rows. The warning about links to third-party content does not apply
to a topic page, because the page lists topics of several books on purpose. The page keeps its
`license_refs`.

The keys are not new, so the format number does not change. The app must know topic pages before a
pin can hold one: a library with a page without a book needs schema 11 (decision
`2026-12-23-topic-pages-have-no-book`).

### Typed fields

`[fields]` always has `kind`. It adds only the keys of that kind, in schema
order:

| `kind` | Keys |
|---|---|
| `spell` | `school` (required), `subschools`, `descriptors`, `levels`, `casting_time`, `components`, `range`, `effects`, `duration`, `saving_throw`, `spell_resistance`, [`summary`](#spell-summary-line) |
| `feat` | `feat_types`, `prerequisites`, `prerequisite_feats`, `benefit`, `normal`, `special` |
| `creature` | `cr`, `creature_type`, `subtypes`, `size`, `alignment`, `ac`, `hp`, `fortitude`, `reflex`, `will`, `melee`, `ranged`, `special_attacks`, `special_qualities`, `abilities`, [`family_page`](#family-pages) |
| `item` | `category`, `price`, `weight`, `slot`, `aura`, `caster_level`, [`weapon_kind`](#weapon-kind), `attributes` |
| `class` | `class_type`, `hit_die`, `skill_ranks`, `class_skills`, `features` (format 4; see [Feature facts](#feature-facts-format-4)) |
| `trait` | `category` (required), `detail` |
| `racial_trait` | `alternate` (required boolean); on an alternate trait also [`alternate_for`, `requires`, `gives`](#what-an-alternate-trait-does) |
| `race` | [the race facts](#race-facts); a race without facts has `none` |
| `archetype` | `features` (format 4; see [Feature facts](#feature-facts-format-4)), then `trades` (format 2; see [Trades](#trades)). Format 1: `replaces`, `alters` (printed feature names, in print order), `replaces_features`, `alters_features` (heading anchors of the base class, in print order) |
| `class_option` | `group` (required slug from `option-groups.toml`), then `ability_type` (see [Ability type](#ability-type-of-a-class-option)), `features` and the same trade keys as `archetype`, with the group's classes as the base classes |
| `list_row` | `list` (required), `summary`; see [Rule lists and mythic lines](#rule-lists-and-mythic-lines) |
| `none` | none |

`levels`, `effects`, and `attributes` are arrays of inline tables. `cr` is the
printed fraction (`1/2`, `1/8`) or a whole number. `abilities` is six strings in
STR, DEX, CON, INT, WIS, CHA order, with `-` where none applies.

Two fields hold lower-case printed words, because the client shows them as written:
`creature_type` is one of `aberration`, `animal`, `construct`, `dragon`, `fey`, `humanoid`,
`magical beast`, `monstrous humanoid`, `ooze`, `outsider`, `plant`, `undead`, `vermin`, and a spell's
`subschools` and `descriptors` read like the school line of print (`conjuration (calling) [fire]`).
Until the pin carries phynics/cast-iron-data#287, `corpus-check` also accepts the old identifier
spellings `magicalBeast` and `monstrousHumanoid`, and a capitalised subschool such as `Calling`;
no check reads the case of a subschool. See
[the lower-case transition](decisions/2026-11-25-lower-case-creature-types-and-subschools.md).

### Trades

An archetype or class option trades features of its base class: it replaces them or alters
them. The corpus holds the trades as printed, with an optional reference to the feature each one
reaches. An archetype's base class is its `archetype` relation target; a class option's base
classes are the `classes` of its group in `option-groups.toml`. The relation target of an
archetype can be an entry that is not a class: a familiar archetype trades the abilities of
`ref/sidekick/familiar`, by the heading anchors of that page.

**Format 2** (#450) writes one flat `trades` list, one inline table per trade, in print order:

```toml
[fields]
kind = "archetype"
trades = [
  { replaces = "Trap sense (Ex)", feature = "trap-sense" },
  { alters = "Bonus feats", feature = "bonus-feats", levels = [4, 8] },
  { replaces = "Acidic ray", feature = "bloodline-powers", power = "Warp Touch" },
  { replaces = "3rd-level bonus feat" },
]
```

| Key | Rule |
|---|---|
| `replaces` or `alters` | Exactly one. The feature name as the book prints it. Kept as written, and the drift check compares it with the printed trade sentences. |
| `feature` | Optional. A heading anchor of a base class entry, or the reserved anchor of a [class statistic](#class-statistics). A trade without it is unresolved: it keeps its printed name, and no compatibility filter treats it as compatible with anything. |
| `class` | Optional, only with `feature`. The base class entry whose anchor it is. Required when more than one base class of the entry holds the anchor (an archetype of several classes, a class option whose group has several classes); otherwise the compiler drops it. |
| `levels` | Optional, only with `feature`. The class levels at which the trade applies: 1 to 20, ascending, each once. No `levels` means every level of the feature. |
| `by` | Optional, format 4 only. A list of `anchor`s of the entry's own [feature facts](#feature-facts-format-4) whose printed text states this trade. Independent of `feature`: `by` names features of this entry, `feature` a feature of the base class. |
| `power` | Optional, only with `feature`. A stable named component inside the feature, such as a bloodline power, a domain power, a bardic performance or a gunslinger deed, written the same in every entry. By corpus convention never a progression step (see below); the reader accepts any text and the check does not validate its meaning. Compared by exact text. |

**Progression steps are grant levels.** This is a corpus authoring convention. `levels` identifies a progression step by the base-class grant levels, read from the class feature table of the base class: `Armor training 2` is `levels = [7]`, `Trap sense +3` is `[9]`, `Judgment 1/day` is `[1]`, and a list of steps names the levels of its steps (`Weapon training 1 and 3` is `[5, 13]`). `power` names a component only when the level alone is not enough, and a step is never a `power`. The adopted component names are:

- a bardic performance or a gunslinger deed, by its name;
- for `weapon-and-armor-proficiencies`: `weapons`, `armor`, `light armor`, `medium armor`, `heavy armor` and `shields`;
- for a spell-list substitution: `feature = "spells"` with `power = "spell list"`.

The migration of the corpus repository (#452) normalized the step powers that `migrate-trades` wrote (`power = "2"`, `power = "+4"`) into levels, with documented exceptions in its adjustment log (Proselytizer keeps `power = "major"`, because `[10]` would duplicate its alteration of the whole feature). `migrate-trades` itself still writes a step as a `power` (the qualifier rule below) until a later change.

**Two different comparisons.** The duplicate check below compares exactly: two trades of one key with the same printed words (ignoring ability tags such as `(Ex)`, case and whitespace runs) overlap only when they name the same anchor, share a level and have the same `power` (no `power` matches only no `power`). It stays exact. Trades with different printed words are printed variants and never duplicate each other (owner ruling 56); the compatibility matcher below reads every trade of an archetype, so it needs no change. The compatibility filter of #170 part D needs a different matcher, for trades of the same base-class feature: keeping the whole feature matches a replacement of any of its levels or named components, and keeping a level or a component also matches a replacement of the whole feature. The client builds that matcher for the class page's archetype list (`crates/web/src/archetypes.rs`; decision `2026-11-22-archetype-list-and-compatibility`).

`corpus-check` holds these rules for the trades:

| Rule | Result |
|---|---|
| A trade has exactly one of `replaces` and `alters`, with a text that is not blank; `levels`, `power` and `class` need a `feature`. | The reader fails the file (format 2). |
| Every trade is stated by a printed trade sentence. In an entry with `features`, every trade sentence of a listed feature, and of the places that print trades without `by`, is also covered by trades. Without `features`, sentences are compared only when the entry stores a trade. | Drift: fails (see [Drift between fields and body](#drift-between-fields-and-body)). |
| A `feature` is a heading anchor of a base class or the reserved anchor of a [class statistic](#class-statistics), and a `class` is a base class that holds the anchor. | Fails. |
| No heading of a class page has a reserved anchor of a class statistic. | Fails. |
| A section about a class statistic, outside the listed features of an archetype of a class, has a trade or a row in [the exceptions file](#trade-sentence-exceptions). | Warns. |
| `levels` run from 1 to 20, ascending, each once. | Fails. |
| No two trades of one key (two `replaces`, or two `alters`) with the same printed words name the same anchor with a shared level (no `levels` shares every level) and the same `power`. Printed words are the same when they match ignoring ability tags such as `(Ex)`, case and runs of whitespace (so "Bravery" and "Bravery (Ex)" are one name and still an error); trades with different printed words may overlap (owner ruling 56: the two conditional replacements of wild shape of the Fungal Pilgrim, "wild shape if ... as her nature bond"). An archetype may alter a feature and replace one instance of it. | Fails in format 2, warns in format 1. |
| A printed name resolves confidently to another anchor than the `feature`. | Warns. |
| Unresolved trades (no `feature`) are counted. A format 2 trade that is unresolved although [its printed name proves a feature](#migrating-to-format-2) names the feature. | One count per run, and one warning for each provable trade in format 2. A format 1 corpus gets the count and how many trades have a provable match that `migrate-trades` would write, and no per-trade warning, so a format 1 corpus stays green. |

The compiler lowers the trades (see [Library files](#stored-and-derived-data)): it fails in format 2 when an
anchor several base classes hold has no `class` (in format 1 it leaves that trade unresolved), and it writes the trades into `trades.json` only.

#### Class statistics

Some archetypes change a value that the class page prints as a row or in the class table, under no
heading. `feature` takes five reserved anchors for these values (#940). They need no new corpus
format.

| `feature` | The value | Printed names that `migrate-trades` resolves |
|---|---|---|
| `class-skills` | The class skill list | `Class skills`, `Class skill list` |
| `skill-ranks` | The skill ranks per level | `Skill ranks`, `Skill ranks per level`, `Skill points per level` |
| `alignment` | The alignment requirement | `Alignment`, `Alignment requirement`, `Alignment restriction` |
| `saving-throws` | The base saving throws | `Saving throws`, `Base saving throws` |
| `base-attack-bonus` | The base attack bonus | `Base attack bonus` |

```toml
# ref/arc-rogue/swordmaster: the section "Class Skills" states it, so no `by`
{ alters = "Class skills", feature = "class-skills" },
# ref/arc-cleric/cardinal: a listed feature states it
{ alters = "base attack bonus", feature = "base-attack-bonus", by = ["political-skill"] },
# ref/arc-rogue/eldritch-scoundrel: one section states two trades
{ alters = "Class skills", feature = "class-skills" },
{ alters = "Skill ranks", feature = "skill-ranks" },
```

- `levels`, `power`, `class` and `by` work as for any feature. Every class has these anchors, so a trade
  of an entry with several base classes needs `class`.
- **The class skills of another feature are not `class-skills`.** An oracle's mystery, a sorcerer's
  bloodline or a kineticist's element adds class skills of its own. Name that feature, with a `power`:
  `{ replaces = "Additional class skills from her mystery", feature = "mystery", power = "class skills" }`
  (Dual-Cursed Oracle). Elysiokineticist changes those of the wood element, Keleshite Prophet those of
  the mystery and Crossblooded (sorcerer) those of the bloodline. So nothing reads `class-skills` from
  a section heading: only the printed name of a trade, or a person, gives it.
- **`Skills` alone proves nothing.** Cad, Gladiator, Sensei and Sohei print class skills under that
  heading, and Eldritch Scoundrel means class skills and skill ranks. `migrate-trades` leaves a trade
  with that name unresolved. Write the feature by hand.
- **A printed sentence may say only "skills".** Eldritch Scoundrel prints "This alters the rogue's
  skills." and Cave Dweller "This alters the barbarian's skills." A trade on `class-skills` or
  `skill-ranks` states that word and covers the sentence, whatever its printed name. A trade on
  another feature does not.
- **The verb must agree.** Under "This alters the alchemist's class skills." a `replaces` trade on them
  is drift, although the heading names it.
- A reserved anchor is not a heading, so it is no link target: `ref/class/rogue#class-skills` fails as a
  link. A heading without an explicit anchor has a `sec-` key (`sec-class-skills` on the pages of the NPC
  classes) and takes nothing away.
- `corpus-check` warns about a section outside the listed features with one of these headings when no
  trade states it: `Class Skills`, `Class Skill`, `Armor Proficiency and Class Skills`, `Skill Ranks per
  Level`, `Skill Ranks`, `Skills`, `Alignment`, `Saving Throws`, `Base Saving Throws`, `Base Attack
  Bonus` (compared like the scaffold headings). A trade states the section when it names the reserved
  anchor, or when its printed name or `power` names the statistic; under `Skills`, a trade about the
  class skills or the skill ranks is enough. A section that changes nothing ("Any.") gets a
  [`section` row](#trade-sentence-exceptions). Only archetypes with a base class entry are read: an
  archetype of a familiar changes a creature.

**In the app**, two archetypes that change the alignment can combine. Two that change the class skills, or
the skill ranks, can combine with a note. Two that change the saving throws or the base attack bonus
conflict, like two that change one feature (decision `2026-12-23-class-statistics-in-trades`).

#### Migrating to format 2

`cargo xtask corpus-migrate-trades <dir> [--review <file>]` (`cast-iron-corpus migrate-trades`;
the generic `migrate` runs the same step without the review file, and then the layout step of
format 3) converts a format 1 corpus
in place and writes `format = 2` to `corpus.toml`. It is idempotent: a second run on a migrated
corpus changes no byte, and it never changes a trade that already has a `feature`, so a fix from
the review queue survives. Run it on a clean checkout, then `check` and `fmt --check`.

For each archetype and class option it merges the printed names with what the base-class headings
prove:

1. A trade that the format 1 reader linked by slug is judged again by the rules below (the
   reader proves less: `Trap sense +3` and the anchor `trap-sense-3`). The same feature stays, a
   better proof replaces it, and no proof leaves the trade unresolved. A feature written in
   format 2 is never judged.
2. A trade without a feature is resolved only when the printed name proves it. Each rule needs
   exactly one heading to match, and the name is read without an ability tag, article, or the base
   class's own name:
   - **exact:** the name slugs to the slug of a heading's text, or to a heading anchor without a number in it (`trap-sense-3` may be a suffix that kept two headings apart, so it never proves `Trap sense +3`);
   - **tokens:** the name and the heading have the same words in any order, a plural read as its
     singular (`Investigator talents` is `Investigator Talent (Ex or Su)`);
   - **levels:** the name states ordinal levels (`The discovery gained at 6th level`,
     `2nd-, 12th-, 16th-level discoveries`); every ordinal must belong to a level expression (a run
     of ordinals joined by `and`, followed by `level` or `levels`), or the whole name stays
     unresolved (`2nd favored enemy gained at 5th level`); the rest is the token set of one
     heading, and the levels (1 to 20) become `levels`;
   - **qualifier:** the name is a feature plus one number or one trailing parenthesis
     (`Poison resistance +4`, `Touch treatment (minor)`); it becomes `power`.
3. When two trades of one key would name the same feature at a shared level and power (a book
   that prints `Smite evil` twice, or two overlapping lists of bonus feats), the later one stays
   unresolved, so the migrated corpus passes the overlap rule. Only a feature that this run
   resolved, or that the format 1 reader resolved, gives way; a format 2 feature stays as written.
4. An entry whose normal part prints `**Replaces:**` or `**Alters:**` lines for a key that has no
   trade gets one unresolved trade per printed name first, then step 2.

The drift check reads trade sentences only. So `corpus-check` rejects the trades that the migration
writes from rows, until the entry prints a sentence for each.

A position in a list, the length of a list, a name that only starts with or contains a feature
name (`Improved evasion` is not `Evasion`), a list of numbers (`Armor training 1, 2, 3, and 4`),
and an anchor that two base classes hold, whatever their heading texts (an archetype of two classes), prove nothing. Those trades
keep `feature` absent. They go to the review queue, a TSV (`generated/trade-review.tsv` for the
xtask command, `trade-review.tsv` in the current directory for the binary; never inside the
corpus) with one row per unresolved trade in entry id and trade order:

| Column | Content |
|---|---|
| `id`, `kind`, `trade`, `op`, `printed` | The entry, its kind, the trade's 1-based position, `replaces` or `alters`, the printed name. `trade` is 0 for a line that has no trade. |
| `reason` | `no-heading` (no heading has the name's words), `ambiguous-heading`, `ambiguous-class`, `unusable-qualifier`, `level-out-of-range`, `ordinal-is-not-a-level`, `duplicate-feature` (the same feature as an earlier trade of the key), `no-base-class`, `variant-only` (a class option prints the line only below its normal part, in a variant such as a subdomain, so a trade would disagree with the drift check), or `old-anchors-only` (an old anchor list with no printed name). |
| `candidates` | For an ambiguous reason, the headings (`class#anchor`) or classes. |
| `unclaimed_old_anchors` | The anchors of the old format 1 list for the same key that no trade of the entry claims. They are not guessed at; they are the reviewer's lead. |

**Format 1** wrote four lists instead: `replaces` and `alters` (the printed names, in print
order) and `replaces_features` and `alters_features` (heading anchors, in print order). The
reader still accepts format 1 and lowers the lists to trades. A trade resolves only when its whole
printed name, without an ability tag, slugs to an anchor of its list: `Bravery (Ex)` resolves to
`bravery`. Position and length prove nothing. The old lists left out every printed name that no
heading matched, so two lists of equal length can pair the wrong names, and a composite name such
as `Hunter's bond, 2nd favored enemy` next to `hunter-s-bond` is only partly that feature. Every
other trade stays unresolved, because a wrong link is worse than none. When the anchors of the
resolved trades are not exactly the list as read (a different order, or an anchor that no name
reaches), the reader keeps the list so that `fmt` writes the file back unchanged, and
`corpus-check` still validates it. An anchor that several base classes hold cannot name a class in
format 1, so the compiler leaves that trade unresolved rather than fail. Format 1 cannot write a
`class`, `levels` or `power`, a feature that is not the slug of its printed name, or a list that mixes `replaces` and `alters` in other than that
order; `corpus-check` rejects such a trade in a format 1 corpus. The command above migrates
a corpus (#451). The corpus repository applied it in v0.1.33 (#452); the pinned corpus is
format 2, and this tool still reads format 1.

### Feature facts (format 4)

An archetype, class option or base class prints its features as headed prose, the way the book
does. **Format 4** (#540) adds the facts that the prose states, so that the app can show a feature
head and a jump without rewriting the prose into rows. They are data, not a second copy of the
text: the check compares them with the prose.

```markdown
## Shattering Strike (Ex) {#shattering-strike}

At 2nd level, a two-handed fighter gains a +1 bonus on damage rolls with two-handed weapons. …
This ability replaces bravery.
```

```toml
[fields]
kind = "archetype"
features = [
  { anchor = "shattering-strike", level = 2 },
  { anchor = "overhand-chop" },
]
trades = [
  { replaces = "Bravery", feature = "bravery", by = ["shattering-strike"] },
  { alters = "Armor training", feature = "armor-training", by = ["shattering-strike", "overhand-chop"] },
]
```

| Key | Kinds | Rule |
|---|---|---|
| `features` | `archetype`, `class_option`, `class` | Optional list of inline tables, one per feature, in body order. Written before `trades`; for a `class` entry, after `class_skills`. Empty is not written. |
| `features[].anchor` | | A string: the **explicit** `{#anchor}` of a heading of the body. A key that the page derives from the heading text does not count, because a feature anchor is a public deep link. Each anchor once. |
| `features[].level` | | Optional whole number from 1 to 20 (the reader refuses other numbers): the level at which the feature is gained. Leave it out when the feature has no single level (a choice among several, or a feature that the book does not tie to one level); an entry may mix features with and without a level. |
| `trades[].by` | `archetype`, `class_option` | Optional **list** of strings, even for one feature: the `anchor`s of the same entry's `features` whose printed text states the trade, in body order, each once. One trade names every feature that prints it. A trade with no `by` is a trade that the book prints outside any feature: in the opening text, before the first feature (the code of conduct of a tyrant, say), or under a scaffold heading such as "Bonus Feats" wherever it sits (see the checks below). Written last in the trade's inline table (after `feature`, `class`, `levels`, `power`). |

A format 3 corpus holds neither key, and its reader refuses them and says that they need format 4.

### Ability type of a class option

A class option that prints one power has no head of its own (owner ruling Q1 of #540: a head that
repeats the title adds nothing). Its printed ability tag, the `(Su)` of Agony (Advanced Player's Guide
p. 67), is a fact of the entry and is stored in `[fields]`:

```toml
[fields]
kind = "class_option"
group = "rage-power"
ability_type = "Su"
```

| Key | Kinds | Rule |
|---|---|---|
| `ability_type` | `class_option` | Optional string: the printed text **inside** the parentheses of an ability tag, as printed. `Ex`, `Su`, `Sp`, or a combination that the tag reader accepts (`headings::split_heading_tag`, `power::split_ability_tag`): `Ex or Sp`, `Su, Sp`, `Ex and Su`. No parentheses, no space around it. Written after `group`. Not written when absent. |

`corpus-check` refuses a value that is not such a tag text, and refuses the key on any other kind. The key
is additive and optional, so the corpus format number does not change: a corpus of any format reads it,
and a reader that does not know it is told by the check, not by a format number. The app shows the tag
after the title (`Agony (Su)`); the title, its sort key, its search text and its links stay without it
(decision `2026-11-27-class-option-ability-type`).
Format 4 changes no existing key and no existing default, so the step from format 3
(`cargo xtask corpus-migrate-features <dir>`, also part of `corpus-migrate`) rewrites only the
`format` line of `corpus.toml`, and a rerun finds nothing to do.

`corpus-check` holds these rules:

| Rule | Result |
|---|---|
| Every `features` anchor is the explicit `{#anchor}` of a heading of the body, none is listed twice, and the list follows body order. | Fails. |
| `level`, when written, runs from 1 to 20 and agrees with an "At Nth level" or "Starting at Nth level" lead (also "Beginning at") when the first paragraph under the feature's heading has one. A paragraph without a lead states no level. | Fails. |
| Every `by` names anchors of the same entry's `features`, in body order. | Fails. |
| No listed feature's heading sits inside another listed feature's section (feature heads are siblings: give them one heading level; a subsection that is not listed may nest). | Fails. |
| Every section after the opening text (the blocks before the first listed feature) of an archetype or class option that prints a trade sentence is a listed feature, or sits inside one. Exception (owner ruling 13 of 2026-11-24): a section under a scaffold heading (a heading in the closed scaffold list: `Bonus Feats`, `Weapon and Armor Proficiency`, `Skills`, `Alignment`, ...; owner ruling 33 of 2026-11-25 adds `Weapon and Armor Proficiencies`, `Weapon Proficiencies`, `Armor Proficiency`, `Armor Proficiencies`, `Skill Ranks per Level` and `Class Skills`; the Pearl Seeker (Aquatic Adventures p. 53) adds `Armor Proficiency and Class Skills`; the heading is compared without case, a trailing colon and an ability tag, so `Bonus Feats (Ex)` is `Bonus Feats`) or under the heading of a [class statistic](#class-statistics), wherever it sits and unless a listed feature contains it, may print trades; they have no `by`. The [variant sections of ruling 66](#printed-trade-sentences-without-a-trade) keep their sentences as prose. Any other unlisted heading with a trade sentence stays an error. | Fails. |
| The trades agree with the trade sentences of their features (see [Drift](#drift-between-fields-and-body)). | Drift: fails. |

The feature's section runs from its heading to the next heading of the same or a higher level, so
`###` subsections belong to a `##` feature. An entry with features reads its sections from the
whole body, cut only at a `**Sources:**` paragraph that is not the first block (and the `###`
heading directly above it), so feature heads of a multi-publication entry may be `###`. The compiler
carries `features` in the entry's typed fields and `by` in `trades.json`, both as optional keys that
are left out when empty. They are additive: `SCHEMA_VERSION` stays 7, and an older reader ignores
the keys (no reader of these types denies unknown fields; `cargo xtask entries-round-trip` reads every
entry of a compiled library).

## `corpus.toml`

```toml
format = 1

[defaults]
license_refs = ["ogl-1.0a", "legal#community-use"]
```

`format` is the corpus format version. This tool reads formats 1, 2, 3 and 4. Format 2 changes the trade
keys (see [Trades](#trades)); format 3 changes the book layout (see [Books](#books-format-3)); format 4 adds the feature facts (see [Feature facts](#feature-facts-format-4)). A reader refuses a corpus whose format it
does not know, and the message names the command that converts it
(`cast-iron-corpus migrate`). `[defaults]` declares, once, the values an entry
omits. Today that is `license_refs`.

### Format versions

The format number changes when the files mean something different: a renamed
key, a new default, a different escape or layout rule. Adding an optional key
that an old reader would reject also counts. A format change always ships with:

1. a `migrate` step in the tooling that converts a corpus from the previous
   format and rewrites `corpus.toml`;
2. one mechanical pull request that applies the migration to the whole corpus
   and does nothing else, followed by `fmt` so every file is canonical.

Never mix a migration with an edit to content. Reviewers can then check the
migration PR by running the step and comparing.

## `publications.toml`

Each `[[publication]]` row names a book. A row may carry `suffix`, the id segment that new
add-on and revision entries from that publication take:

```toml
[[publication]]
id = "the-elephant-in-the-room"
title = "The Elephant in the Room"
copyright = "…"
third_party = true
suffix = "teitr"
```

A suffix is one id segment (lowercase letters, digits, and hyphens) and must be unique across
the corpus. `corpus-check` rejects a duplicate or an invalid one, and an add-on or revision
that cannot name its publication's suffix.

A row may carry `aon`, the Archives of Nethys source page, as a path relative to
`https://aonprd.com/`:

```toml
aon = "SourceDisplay.aspx?FixedSource=Core%20Rulebook"
```

The value names `SourceDisplay.aspx` with the AoN source name in `FixedSource`. It has no
scheme, host, leading slash, or fragment, and it is omitted when no confident match exists.
`corpus-check` validates it, and the compiler carries it into `catalog.bin` as the optional
`SourceInfo.aon` field.

`third_party = true` marks a publication that Paizo did not publish. Absent means a Paizo
book, and the canonical writer omits the field when it is false. The marker decides the
"Third party" book tier and keeps the book out of every preset except
"Everything incl. 3rd party". `corpus-check` rejects `third_party = true` beside a copyright
line that names Paizo, because the two contradict each other. It does not require the marker
when a copyright line omits Paizo: several Paizo books still have a pending Section 15
notice, so absence is not evidence of a third-party publisher.

### Series fields

Adventures can carry an optional series grouping (#159). Every field is optional, so the
schema version does not change, and a publication without `series_kind` belongs to no
series. `series_kind` takes one of three values, and the other fields depend on it:

```toml
# An Adventure Path volume: the path name and the volume within it.
series_kind = "adventure-path"
series = "Rise of the Runelords"
series_number = "1"

# A standalone Module: no other field; the client orders modules by publication_date.
series_kind = "module"

# A Pathfinder Society scenario: the season, and the scenario number within it.
series_kind = "society"
series_number = "3-01"
season = 3
```

`corpus-check` enforces the shape:

- `series_kind` is `adventure-path`, `module` or `society`.
- `adventure-path` requires a non-empty `series` and a positive integer `series_number`, and
  rejects `season`.
- `module` rejects `series`, `series_number` and `season`, because publication date orders the
  line.
- `society` requires `season`; `series_number`, when present, must be `<season>-NN`, and
  `series` is rejected.
- A row with any series field but no `series_kind` is rejected.

The canonical writer emits the fields in the order above, after `publication_date` and before
`third_party`, and omits every unset one. The fields are carried into `catalog.bin` as
optional `SourceInfo` fields; the grouping UI is a later change.

## `option-groups.toml`

The class-option vocabulary is optional. A missing file means no groups. Each table is a slug
that a `class_option` entry's `group` names:

```toml
[groups.arcane-discovery]
label = "Arcane discoveries"
singular = "Arcane discovery"
classes = ["ref/class/wizard"]
```

`label` is the plural display label, `singular` the label for one option, and `classes` the
class entries that take the group. Every id must resolve, and a declared group must hold at
least one `class_option` entry; `corpus-check` reports both failures. The compiler writes the
same data, plus the group's entries, to `option-groups.json`.

An optional `feature` key names the class feature that grants a choice from the group, so that
the class page puts its Options link row there (#754):

```toml
[groups.inquisition]
label = "Inquisitions"
singular = "Inquisition"
classes = ["ref/class/inquisitor"]
feature = "domain"
```

A shared `feature` gives the default heading anchor. Use `feature_by_class` when a class
grants the same choices under a different heading (#770). For example, the Skald chooses
masterpieces under Raging Song while the Bard keeps the printed-name match.

```toml
[groups.bardic-masterpiece]
label = "Bardic masterpieces"
singular = "Bardic masterpiece"
classes = ["ref/class/bard", "ref/class/skald"]
feature_by_class = { "ref/class/skald" = "raging-song" }
```

The class page uses its own override first, then the shared `feature`, then printed-name
matching when neither key applies. Each override key must be a full id in `classes`.
For each class, `corpus-check` verifies that the selected anchor is an explicit
`{#anchor}` on a top-level heading in that class body. Headings inside lists and quotes
and keys derived from heading text do not count.

The writer emits the inline table in class id order. Both the writer and the compiler
omit an empty table, so groups without overrides keep their existing representation
in TOML and in `option-groups.json`.

### Options from a higher level

Some classes print a second list of options, from a higher level and under its own heading, such as
the major hexes of the witch. Such a list is an option group of its own with a `level` (#993):

```toml
[groups.witch-major-hex]
label = "Witch major hexes"
singular = "Witch major hex"
classes = ["ref/class/witch"]
feature = "major-hex"
level = 10
```

`level` is the class level from which the reader can choose an option of the group. Any group can have
one, and a class can have several such groups. An option moves to the group with its `group` value; its
id stays. An option that only names a minimum level in its own text stays in its present group.

`corpus-check` applies these rules to a group with `level`, and to no other group:

- each class in `classes` has a granting heading, from `feature` or `feature_by_class`;
- `level` equals the level that the `features` of each class give for that heading;
- each option that a list under the heading names belongs to the group. The check reads the lists up
  to the next heading of any level, and only the link that a list item opens with. Prose that links an
  option does not count. An option of a group that shares no class with this one is only borrowed and
  stays in its group. When two groups have the same granting heading, an option can be in either.

The class page lists the groups with a `level` after the others, from the lowest level, and shows
`From level 10` above the options. The page of such an option shows the same words. The writer emits
`level` after `feature`. A group without the key keeps its representation in TOML and in
`option-groups.json`, and an app that does not know the key ignores it.

## Stored and derived data

The compiler rebuilds everything it can. A stored file exists only when it is
reviewed source material that an entry cannot express.

| Library file | Decision | Reason |
|---|---|---|
| `entries/*.json` | **Stored** as `entries/**/*.md` | The rules text and typed metadata are the corpus. |
| `catalog.bin` | **Partly stored** | Publication metadata is reviewed source data in `publications.toml`. Entry stubs, `source`, `shard`, and `entry_count` are derived from the entries. |
| `books.json` | **Partly stored**: formats 1 and 2 store every book in `books.toml`; format 3 stores only the curated books in `books/<publication-id>.toml` | A printed chapter order is a curated decision, not a function of the body text. A page-order list is a function of the `[[sources]]` pages, so the compiler derives it (see [Books](#books-format-3)). |
| `legal.json` | **Stored** as `legal.toml` | Licences and notices are reviewed legal text. |
| `aliases.json` | **Stored** as `aliases.toml` | The legacy map is a reviewed compatibility decision. |
| `relations.json` | **Derived** | It is exactly the entries' `relations` edges, sorted, with counts. A feat's prerequisite edges come from `prerequisite_feats`. Each edge is `[source, kind, target]`, or `[source, kind, target, label]` when it carries a label. |
| `option-groups.json` | **Derived** | It joins `option-groups.toml` with the `class_option` entries that name each group. |
| `trades.json` | **Derived** | One `{ id, trades }` row per archetype or class option that has trades, sorted by id: the lowered trades (`class` filled only where the anchor is ambiguous). The entry shards hold no trades. It replaces `replaces.json` (schema 4 and 5, printed `replaces` names only), which a newer client still reads for an older library. |
| `feat-prerequisites.json` | **Derived** | One `[id, text]` row per feat that has a prerequisite, sorted by id: the `prerequisites` value as plain text, for the rows of the feat list. Optional and additive under schema 9. |
| `lists.json` | **Derived** | It indexes `SpellFields::levels`; the entries stay the source of truth. |
| `coverage.json` | **Derived**, from the entries, `exclusions.toml`, and `history.toml` | Counts follow the entries, so an edit cannot leave them stale. The exclusion, rejection and resolved rows, and a few results of the import, are stored. |
| `backlinks.json` and shards | **Derived** | They are a reverse index over the entries' body links. |
| `search.bin` | **Derived** | Built from titles, aliases, sections, and body text. |
| `manifest.json` | **Derived** | Hashes and byte counts describe build output. |
| `publications` registry | **Stored** as `publications.toml` | Titles, categories, dates, and Section 15 lines are reviewed metadata; counts are not. |

The rule of thumb: if two people could disagree about it, store it; if a
deterministic pass over the entries can produce it, derive it.

### Book nodes (`books.toml`, `books/<publication-id>.toml`)

A curated book is a `BookTree`: a tree of chapters in the curated order. Formats 1 and 2 store every
book in one `books.toml`, a `BookIndex` with one `[[books]]` block per publication. Format 3 stores
only the curated books, one block in each `books/<publication-id>.toml` (see [Books](#books-format-3)).
A `[[books.chapters]]` row (or a nested `children` row) has a `title`, an optional `entry`, an
optional `anchor`, an optional `review` note, and `children`.

`collapse = true` is an optional authored marker. It is additive and omits when false, so older
readers ignore it and no `SCHEMA_VERSION` bump is needed. A marked node shows as one row in
Contents at any level, including a top-level chapter. The row keeps the muted count and links to
the node's entry; a marked node with no entry links to its chapter page. An unmarked top-level
chapter keeps its nested sections and chapter page. Below chapter level the compiler's automatic
rule still applies: a node that is itself an entry and whose body lists every child entry as an
`EntryLink` collapses without the marker.

`corpus-check` warns when a marked node has an entry and at least one child entry, and the body
does not link every child entry. Collapsing such a row would hide entries that its own page does
not show. A marker on a heading with no entry has no body to check.

`RuleEntry::links` is the set of body links. It is derived, never stored:

- an `Inline::Link` adds its target and anchor;
- an `EntryLink` block adds its target with no anchor;
- links inside emphasis, headings, tables, lists, quotes, captions, and stat rows count;
- the result is sorted and deduplicated.

The corpus reader recomputes this list from the body when it reads the entry, so a
hand edit to a body cannot leave a stale link list.

### Books (format 3)

Format 3 (#425) stores the printed chapter structure of the curated books only. Of the 439 books of
corpus v0.1.25, 16 have one (the printed contents of Core Rulebook, Bestiary, and so on). The other 423
were page-order lists that the page of each entry already determines: 2.49 MB of the 4.40 MB
`books.toml`, which the compiler can rebuild. The compiler now rebuilds them.

```text
books/<publication-id>.toml     one curated book: exactly one [[books]] block, `source` = the file stem
```

The file keeps the `[[books]]` block of formats 1 and 2 (`source`, `title`, `basis`, `review`,
`[[books.chapters]]`). A curated file may not hold a top-level chapter titled `Page order`, `Unpaged` or
`New entries (page order)`: those titles belong to the compiler, and `corpus-check` rejects them. A
format 3 corpus has no `books.toml`, and a corpus holds one layout or the other.

**What the compiler builds.** `book_index` (in `crates/corpus`, called by the compiler and by
`corpus-check`) gives every publication one book, in this order:

1. **A curated file wins.** Its chapters are kept as written. The compiler adds one last, hidden chapter,
   `New entries (page order)`, that holds the members the curated tree does not place (formats 1 and 2
   stored that chapter in the file). The app never shows it; reachability reads it.
2. **Every other publication is derived.** The *members* are the entries whose `source_ids` name the
   book. The *page* of a member is its first `[[sources]]` row for that book that has a page, read as
   its leading integer: `12-14` and `12, 14` give 12; `inside cover` gives none. A member with a page
   goes to the chapter `Page order`; the rest go to `Unpaged`. A chapter with no member is left out.
3. **Order inside a chapter:** page, then the kind slug, then the lowercased title, then the id. Entries
   with no page sort after the paged ones by the last three keys. The id makes the order total, so the
   output never depends on hash order or file order. Entries on one page are not in printed order, so
   the tie-break is a convention, not evidence.
4. **Nesting.** A member whose `parent` chain reaches another member nests under the nearest one, in
   that member's chapter, in the same order.
5. **Texts.** A derived node is `{ title = <entry title>, entry = <id> }`, with no anchor and no marker.
   `basis`, the book `review` and the chapter notes are fixed texts in the compiler, chosen by which
   chapters exist.
6. **Book order:** the curated books first, then the derived ones; each group by the title folded to
   lowercase ASCII letters and digits, then the publication id. The title of a derived book is its
   publication title.

`corpus-check` gains these rules for format 3:

- a curated file's name is its `source`, the `source` has a row in `publications.toml`, and the file has
  exactly one block;
- the reserved chapter titles are rejected in a curated file;
- the placement rule of formats 1 and 2 still holds for the curated nodes (the book must be in the
  entry's `source_ids`); a derived placement is a member by construction;
- a `[[sources]]` `page` must be `N`, `N-N`, a comma list of those, or `inside cover`. In the
  single `books.toml` layout a page that is not one only warns, because the stored lists do not read
  pages. In the split layout it is a problem, whatever the `format` number says (a split corpus below
  format 3 is a half-migrated one).

`cargo xtask corpus-migrate-layout <dir>` (or `cast-iron-corpus migrate-layout`) cuts a `books.toml` into
the curated files and removes it: a book with a top-level chapter other than the three above is curated;
every other book gets no file. It is idempotent, and a crash leaves `books.toml` in place, so a rerun
converges. It declares format 3 only for a format 2 corpus. A format 1 corpus still has the trades
migration to run, and the reader accepts the split layout in a format below 3 with a warning. The
registered `migrate` chain is 1 to 2 (trades), then 2 to 3 (this cut, writing `format = 3`), so
`migrate` takes a format 1 corpus to format 3 in one run.

The library does not change: `books.json` keeps its shape, so neither `SCHEMA_VERSION` nor
`INDEX_FORMAT_VERSION` moves. The content version changes with the data, as for any pin.

### Coverage

The compiled `coverage.json` is rebuilt from three sources.

**Derived at read time** from the entries, the publication list, and the book
index, so a hand edit never leaves a count stale:

- counts by kind and by publication (included entries, with the title from
  `publications.toml`);
- link totals and relation edge counts per kind (a feat's prerequisite edges come
  from `prerequisite_feats`);
- spell-list coverage;
- backlink coverage.

**`exclusions.toml`** holds what the import left out. It has three kinds of row:

```toml
[[excluded]]
path = "json/faiths8.json"
records = 420
reason = "Product Identity"

[[rejected]]
path = "json/archetypes_barbarian.json#totem_warrior"
reason = "uses compileFrom; recipe expansion is not implemented"
```

`excluded` names an upstream path that was not selected, with the number of
records it holds. `rejected` names a record that was selected but dropped.
Nothing derives these rows from the entries, because the entries do not contain
what is absent. Rows are only appended: a pull request that edits or removes a
row is wrong, and a duplicate `path` plus `reason` is a read error. The file may
be empty.

When a later change ships a record that an `excluded` or `rejected` row left out, do not edit that
row. Append a `resolved` row after the `rejected` rows:

```toml
[[resolved]]
path = "json/spells2.json#breeze"
entries = ["ref/spell/breeze"]
reason = "Ships from the Ultimate Cantrips blog post. Refs #36."
```

`path` is the exact `path` of the `excluded` or `rejected` row it supersedes. `entries` lists the
entry ids that now hold the record (at least one; each must exist), and `reason` says why the
exclusion no longer applies and cites the issue. The newest word on a path wins: the coverage
report moves the row out of `excluded` or `rejected` into its `resolved` list (path, the kind of
the old row, entry ids, reason) and counts the record as shipped. The old row stays in the file as
history. Appending the `resolved` rows after the other rows is a convention. The reader checks the
whole file, so a `resolved` row finds its row wherever it stands.

A `resolved` row supersedes exactly one row. Several rows can share a `path`: an `excluded` and a
`rejected` row (the Death and Repose domains have both), or two `rejected` rows with different
reasons (`json/main04.json#traits_race` has two). A path that more than one row has, across both
tables, needs `supersedes`: the full `reason` of the row it resolves, copied exactly (string
equality, not a prefix):

```toml
[[resolved]]
path = "json/class_ability_domains.json#death"
supersedes = "converter native exclusion (ref/domain/death): <the rest of the reason>"
entries = ["ref/domain/death"]
reason = "The domain ships since the @list directive reads. Refs #103."
```

The selection rule. N is the number of rows, in both tables, whose `path` is the `path` of the
`resolved` row:

| N | `supersedes` | `kind` | Result |
|---|---|---|---|
| 0 | any | any | Error: supersedes nothing |
| 1 | none | none | The row (unique-path shorthand) |
| 1 | none | its table | The row |
| 1 | none | the other table | Error: supersedes nothing |
| 1 | its exact reason | none, or its table | The row |
| 1 | its exact reason | the other table | Error: supersedes nothing; the message says the reason exists in the other table |
| 1 | not its exact reason | any | Error: supersedes nothing |
| 2 or more | none | any (none, `excluded`, `rejected`) | Error: ambiguous, add `supersedes` (`kind` alone never selects a row on a shared path) |
| 2 or more | the exact reason of one row | none, or that row's table | That row |
| 2 or more | the exact reason of one row in the other table than `kind` | a table | Error: supersedes nothing; the message says the reason exists in the other table |
| 2 or more | no row's exact reason | any | Error: supersedes nothing |
| 2 or more | the exact reason of a row in each table | none | Error: ambiguous, add `kind` |
| 2 or more | the exact reason of a row in each table | a table | The row of that table |

"Exact reason" is string equality with the whole `reason`, including a blank or whitespace-only
reason: a row whose `reason` is `""` or `"  "` is selected by `supersedes = ""` or `supersedes =
"  "`. A `supersedes` that is only a start of a reason selects nothing. A row that another
`resolved` row already supersedes is a second error: duplicate resolved row.

The identity of a row is its table, its `path` and its `reason`; the reader refuses a repeated
`path` and `reason` within one table. `supersedes` with `path` therefore selects one row, unless an
`excluded` and a `rejected` row have the same `path` and `reason`. Then add `kind = "excluded"` or
`kind = "rejected"` to name the table. A `kind` is never needed otherwise, and a row may carry it
anyway when the path is unique or `supersedes` is given. A reason that is the start of another
reason on the same path (`unsupported directive` and `unsupported directive @list`) needs nothing
more: each full reason selects its own row.

The reader matches each `resolved` row against the whole file, not only the rows above it. So an
`excluded` or `rejected` row appended later under a path that already has a `resolved` row can
make that resolution ambiguous (for example, it then needs `supersedes` or `kind`), and
`corpus-check` fails. Do not add a row under a resolved path: a resolved record that must be
excluded again gets an `excluded` row under a new path (see below).

The other rows with the path stay in the report. To resolve several rows that share a path, append
one `resolved` row for each, each with its own `supersedes`. A `path` that two rows share needs one
`resolved` row for each of them: the Death and Repose domains need two (the converter `rejected`
row and the Pharasma-friendly blog `excluded` row). When only one row has the path, leave
`supersedes` out. The keys are optional and additive: a file with no `resolved` row reads and
writes back byte for byte as before, a report with no `resolved` row has no `resolved` key and no
"Resolved records" section, and the corpus format does not change. A row is resolved once; to
exclude a record again, add an `excluded` row under a new path and say why in a decision.

**`history.toml`** holds the results of the one-time import that the entries
cannot state, kept as they were at the cut:

- `input_digest`, the digest of the upstream inputs;
- `[[publications]]`, the upstream record count per publication (a `title` only
  where the report's title differs from the catalogue's);
- `[prerequisites]`, how the import read feat prerequisite wording;
- `[[unplaced_parts]]` and `[[unpromoted]]`, what the import could not place or
  promote;
- `[book_order]`, how upstream page numbers placed entries in books.

Do not edit the file. These values describe the import, not the corpus. The
upstream dataset pins stay in `legal.toml`. There is one exception: when an entry becomes a
[topic page](#topic-pages), delete its `[[book_order.unplaced]]` row. The row names a book that shows
the entry without a place, and the page is in no book now. `corpus-check` fails until the row is gone.
The counts in `[book_order]` stay as they are, because they count what the import did.

`cargo xtask content` derives the report from these files and writes it to
`coverage.json`.

## Body

The body is a strict Markdown subset. It maps one-to-one to `Block` and `Inline`.
There is no raw HTML: `<` and `>` are escaped text, never markup.

Blocks are separated by one blank line. Only an ASCII space or tab is blank;
Unicode spaces such as a non-breaking space are paragraph content. The writer
emits exactly one blank line between blocks and never trails a file with a blank
line.

Three keystrokes mean three different things inside a paragraph:

| You type | You get |
|---|---|
| Enter | A space. The paragraph continues on the next line. |
| Enter, blank line | A new block. |
| `\` then Enter | A line break (`Inline::Break`). |

The writer wraps a paragraph at about 100 columns. It breaks only at a single
space between two words, and never inside a link `[label](target)`, an escape,
or where the next line would start with a block marker. A reader joins the lines
with one space after it trims the blanks at both ends of each line, so a wrapped
paragraph and the same paragraph on one line mean the same. `corpus fmt`
re-wraps.

### Headings

```markdown
## Extraordinary Abilities {#extraordinary-abilities}
```

Two to six `#`, one space, the heading text, and an optional ` {#anchor}`.
Level 1 is reserved for the entry title, which is not a block. A heading with no
anchor omits the braces. The anchor is `[A-Za-z0-9_.-]+`; any other suffix in
braces is an error, not heading text. This example is from Special Abilities
(Core Rulebook).

**Linked headings carry an explicit anchor.** A heading that any entry body link
or any `books.toml` node reaches carries `{#anchor}`. Only a heading that nothing
links to may omit it; the client then derives the URL key `sec-<slug of the
text>` (with `-2`, `-3` for repeats). The rule keeps a link alive when someone
edits a heading's text: the anchor does not move with the words. The anchor
string is the key the heading already had, so a section URL does not change.
The content compiler writes the anchors; `corpus fmt` adds one when an edit links
to a heading that has none.

A link anchor must name a heading anchor in the target entry. The check names
the file with the link, the target file, the headings the target has, and the
fix.

#### Footnotes

A footnote is a level-six heading, not a separate block. The body has no
footnote block, and only a heading carries an anchor that a body link can name.
A note that a reference links to therefore takes a heading, and level six is the
deepest level, so the note sits below the section text. A new block type would
change the serialized body and need a `SCHEMA_VERSION` increase, so the current
format keeps the heading (#137).

```markdown
- [Homunculus](ref/monster/homunculus)^[5](ref/ability/improved-familiars#footnote-h)^

###### ^5^ {#footnote-h}

The master must first create the homunculus.
```

The superscript holds the link, so the marker is small and still navigable. The
heading text is the marker, usually a number or a letter. The paragraph after
the heading is the note. A plain superscript such as `^B^` marks a note without
linking it. The link target is the entry's own id, not a bare fragment. The
`footnote-` prefix is a convention; the reader treats the anchor like any other
heading anchor. This example is from Improved Familiars (Core Rulebook).

Keep the `{#footnote-h}` anchor. Body links name it, and `corpus-check` fails
when a link anchor is not a heading key in the target entry. Editing the note
text does not move the anchor. If you change the marker label, change each
reference label to match and leave the anchor alone. Changing the anchor breaks
every inbound link, so treat that edit as a data change.

Do not use Markdown footnote syntax such as `[^5]` or `[^5]: ...`. The reader
accepts neither.

`corpus-check` fails in two cases:

- a footnote heading (level six, anchor starting `footnote-`) has no marker in the
  entry body. A marker is a superscript with the heading label (`^B^`) or a link
  to the anchor (`^[1](id#footnote-1)^`). The error names the line of the
  heading. An orphaned note reads as a stray paragraph, so add the marker or
  remove the note (`docs/research/editorial-footnotes-audit.md`, "Orphaned
  markers").
- the body holds converter residue such as `\|X~`, a pipe after a backslash, one
  to three letters or digits, and a tilde. The tilde may be escaped, as in
  `\|X\~`. The importer left it where it did not
  split a multi-note `::mfn`. Split it into one note per marker.

A footnote heading is still a heading. The parser treats it as one, the renderer
emits `<h6>`, and when the page shows its "On this page" list, the list includes
the note with every other heading. Use the short marker, the
`footnote-` anchor, and the position after the passage to tell a note from an
article section. Some deeply nested skill sections already use level six, so the
level alone does not prove a heading is a footnote. Give a section a title, not
a marker, and give it no `footnote-` anchor.

### Paragraphs

```markdown
A bank of fog billows out from the point you designate. The fog obscures all
sight, including darkvision, beyond 5 feet.
```

A leading `-`, `+`, `:::`, `#`, `>`, `|`, or `N.` would start another block, so
the writer escapes the first character when needed. This keeps any paragraph
text lossless.

`ParagraphStyle::StatLine` and `ParagraphStyle::Indented` use a fence:

```markdown
::: paragraph statline
**School** conjuration (creation) [acid]
:::
```

`statline` is the compact stat-block line style; `indented` is upstream's
`indent` style. The examples are from the Words of Power rules (Ultimate Magic).

### Lists

```markdown
- Adventurer:

  - [Battle Mage](ref/npc/adventurer-battle-mage)
  - [Monster Hunter](ref/npc/adventurer-monster-hunter)
- Brigand:

  - [Bandit Lord](ref/npc/brigand-bandit-lord)
```

`-` starts an unordered item and `1.` starts an ordered item. The writer uses
`1.` for every ordered item because the schema stores only the ordered flag.
An item's continuation blocks are indented two spaces. A blank line ends the
list unless the next line is indented item content, which is how nested lists
and multi-block items stay inside their item and adjacent lists stay separate.
This example is from A List of NPCs (GameMastery Guide).

### Quotes

```markdown
> **Serpentine Eagle:** This Andoren variant of the serpentine owl can be
> transformed into an [eagle](ref/monster/eagle).
```

Every line of the quote starts with `>`; a bare `>` is a blank line between
inner blocks. The inner text is parsed as blocks, so a quote can hold lists and
paragraphs. This example is from Figurine of Wondrous Power (Core Rulebook).

### Tables

A simple table uses pipes:

```markdown
|Lever (d8)|Lever Function|
| --- | --- |
|1|Uncover/cover forward porthole|
|7|Open/close eyes with _continual flame_ inside|
```

The first row is `head` (cells are headers), the `---` row is the delimiter, and
the rest is `body`. A table stays in pipe form only when it has one header row,
no caption, no foot, no header cells in the body, no spans, and the same number
of cells in every row. This example is from the Bronze Sentinel (Secrets of the
Sphinx).

Anything else uses a fenced table:

```markdown
::: table
caption = "Table: Special Ability Types"
head = [
  [
    { text = "", header = true },
    { text = "Extraordinary", header = true },
  ],
]
body = [
  [
    { text = "Dispel" },
    { text = "No" },
  ],
]
foot = [
  [
    { text = "Colspan and rowspan use the same form.", colspan = 2 },
  ],
]
:::
```

The fenced body is TOML. `caption` is inline text. `head`, `body`, and `foot`
are arrays of rows; a row is an array of cells. A cell has `text` (inline text),
optional `header`, `colspan`, and `rowspan`. Spans must be at least 1; an
explicit 0 is an error. This example is from Special Abilities (Core
Rulebook).

### Stat blocks

```markdown
::: statblock
title = "Spell statistics"
School: conjuration
Level: 2: Arcanist, Druid, Hunter, Magus
Casting time: 1 standard action
:::
```

`title` is optional and uses TOML quoting. Every other line is `Label: value`;
the first unescaped colon splits the label from the inline value. A label
escapes `\` and `:` with a backslash. This example is from Fog Cloud (Core
Rulebook).

### Stat sets

A monster that prints several stat blocks (Air Elemental from Small to Elder, Ettercap, Draugr)
keeps each **stat set** under its own `##` heading with an explicit anchor. The set's `###` sections
(`Defense`, `Offense`, `Statistics`, `Ecology`) and its `::: statblock` blocks follow the heading.

```markdown
## Small Air Elemental {#stat-small}

### Defense

::: statblock
Armor class: 17
:::

### Statistics

::: statblock
Challenge rating: 1
Size: small
:::

## Medium Air Elemental {#stat-medium}
```

A `##` heading is a stat set when its section holds a stat block row labelled `Challenge rating`.
The section runs to the next heading of level 1 or 2. The compiler derives the sets
(`cast_iron_schema::stat_sets::derive_stat_sets`); nothing about them is written in front matter.

- **Derived list.** Each set becomes a `stat_sets` row on the entry: `title` (the heading text),
  `anchor` (the heading's anchor), `cr` (the `Challenge rating` row: `5`, `1/2`, and a mythic `10/MR 4`
  reads as 10; omitted when the row is no rating) and `size` (the `Size` row, as printed). The rows
  keep document order.
- **One set is no list.** An entry with fewer than two sets gets no `stat_sets` key. A single `##` section
  with a rating row is the entry itself.
- **Creatures only.** The compiler derives sets for entries with creature fields. A `##` section with a
  `Challenge rating` row on another kind of entry is not a stat set. A rating reads as digits or as one of
  `1/8`, `1/6`, `1/4`, `1/3`, `1/2`; a sign (`+1`, a template's adjustment) is no rating.
- **Half-done conversion.** `corpus-check` warns when a creature has two or more `##` sections that print a
  `**Challenge rating:**` paragraph and yet derive no sets, so a hand conversion that stopped halfway
  cannot pass unnoticed. The warning names the count and three examples with file and line.
- **`[fields]` describe the first set.** The creature fields (`cr`, `size`, `hp`, `ac`, ...) hold the
  first set's values. The drift check compares them with the blocks above the second set's heading,
  and never with a later set.
- **Facets.** The `cr` facet of a creature holds the rating of every set, so a CR filter finds the
  creature under each of them. `[fields] cr` stays the first set's rating, and other creature facets
  and sorts read `[fields]` only.
- **Additive.** `stat_sets` is an optional entry field. An older reader ignores it, so `SCHEMA_VERSION`
  does not change.

### Entry links

```markdown
::: entry-link
target = "ref/carried/core-rulebook/rules/glossary/special-abilities/curses/baleful-polymorph-spell"
title = "Baleful Polymorph Spell"
:::
```

`EntryLink` is a rules-tree child that has its own entry. It is a block, not an
inline link, because it stands alone and is not part of a sentence.

## Inline

| Construct | Source form | Notes |
|---|---|---|
| Text | `plain text` | Escape the special characters below. |
| Emphasis | `_text_` or `*text*` | Nested emphasis alternates the delimiter. |
| Strong | `**text**` | |
| Superscript | `^1^` | |
| Subscript | `~2~` | |
| Break | `\` at the end of a line | One `Inline::Break`. The next line starts after the break. |
| Link | `[label](ref/spell/fog-cloud#effects)` | Target must be a canonical id; `#anchor` is optional. |

The writer starts with `_` for the outermost emphasis and alternates `_` and `*`
for deeper emphasis, so `_outer *inner* text_` is unambiguous. Strong always
uses `**`.

`corpus-check` warns once per run about lines that show markup or an internal name as text: italics that
open and close around a comma or a conjunction (`_a_,_ b_`), a link that prints its address, and a name
with an escaped underscore (`unchained\_summoner`). The warning names the count and three examples with
file and line.

### Escaping

A backslash makes the next character literal. The writer escapes these
characters everywhere in text:

```text
\ * _ ^ ~ [ ] # > | { } <
```

Parentheses in prose stay readable. A backslash may precede any ASCII
punctuation character, digit, space, or tab; the writer uses a leading `\` to
keep a line start from reading as a block marker (`\- text`, `\1. text`) and to
keep a space at the start or end of a line (`\ `). Two sequences are
structural:

| Sequence | Meaning |
|---|---|
| `\N` | A literal newline character in text |
| `\R` | A literal carriage return in text |

Any other backslash followed by a letter is an error with a line number. A
literal backslash is `\\`.

A backslash at the very end of a line is a line break. In a heading, a pipe
table cell, and a fenced table string, which cannot hold a second line, the break
is written `\n`, and the reader accepts `\n` anywhere. A stat block row is one
line unless it ends in `\`; then the value continues on the next line.

There is no spelling for two adjacent `Text` nodes or for an empty one. The
writer merges and drops them, and the content compiler never produces them.

Unescaped `*`, `_`, `^`, `~`, `[`, `]`, or `:` where syntax expects one of them
is an error with a line number. An unclosed emphasis span, link, fence, or table
is also an error.

## Readers and errors

`read_entry(path, text, config)`:

- rejects a file that does not start with `+++` or does not close it;
- rejects a carriage return anywhere in the file (a Windows line end);
- rejects an HTML comment (`<!--`) and any raw HTML tag, such as `<b>`; write a
  literal `<` as `\<`;
- rejects an unknown or missing front-matter key;
- rejects an unknown typed-fields key for the declared `kind`;
- rejects an entry kind that disagrees with the typed-fields kind;
- rejects an id whose path does not match `entries/<id without ref/>.md`;
- rejects invalid ids, kinds, challenge ratings, and link targets;
- reports the file path and a 1-based line for every error.

`corpus-check <dir>` reads every entry and stored file and fails, naming the
file and line, when:

- an id is duplicated or a path does not match its id;
- an entry `kind` does not match its `[fields]` kind;
- the body holds a left-over `p!` import marker, which the upstream import wrote where a
  paragraph or list break had been. The same letters inside a word, as in `Help!`, are real text;
- a creature entry holds a left-over spell-list marker, `&Q`, `&EM`, `&EX` or `&S`, in a spell-list
  item. The upstream import wrote them for the metamagic and summon entries of monster
  spell-like ability lists; write `quickened`, `empowered`, `extended` or `summon (level N, ...)`,
  as the books print them. A spell-list item is an item of a bulleted or numbered list under a
  `**Spell-Like Abilities**`, `**Spells Known**`, `**Prepared Spells**`, `**Psychic Magic**` or
  `**Spellcasting**` heading, up to the next heading. It holds the lines that the corpus reader
  gives the item: the indented lines after it, a nested list, and the text after a blank line
  when the next line is indented. The check skips code spans, link targets, bare URLs (they may
  hold balanced parentheses and end at whitespace), URI and email autolinks, and escaped text
  (`\&Q`). It does not read a longer word (`&Sword`, `&Séance`) or the upstream token `&Q&`
  (reported as a token) as a marker, and `<&Q>` is plain text, so it counts;
- a heading holds an escaped link, such as `## \[Divine Gift\](ref/rule/divine-gifts)`: the page shows
  the brackets and the address (#994). Remove the backslashes, or write the words only. The target of
  such a link holds a `/` or a `#`, so other escaped brackets stay valid: `## Surge (Su) \[Mythic\]`;
- a `source_id` is not in `publications.toml`;
- a `license_ref` is not in `legal.toml` and is not `legal#community-use`;
- a parent, body link, prerequisite feat, relation target, book node, or alias
  target names an unknown entry;
- a relation carries a label outside its kind's closed vocabulary, a `variant` is
  not spell to spell, an entry holds more than one `variant`, or `variant` edges
  form a cycle;
- a `revision` points at a revision or at another kind, shares a book with its
  target, repeats a target in one publication, is named by a body link or
  `prerequisite_feats`, or is `removed`/`merged` with non-empty fields or a
  `merged` body that links no feat;
- a `mythic` add-on is not a feat whose `feat_types` include `Mythic`;
- a `class_option` names a group missing from `option-groups.toml`, a declared
  group names a class that does not resolve, a group holds no option, an override names a class
  outside the group, or the applicable granting anchor is missing from the class headings;
- an option group with a `level` has no granting heading for one of its classes, its level is not the
  level of that feature in the class, or a list under the heading names an option of another group of
  the class (see [Options from a higher level](#options-from-a-higher-level));
- an add-on or revision does not take the id suffix its publication declares, or
  an id under an existing entry ends in a known suffix but holds no matching edge;
- two publications share a suffix, or a suffix is not one id segment;
- a publication is marked `third_party = true` but its copyright line names Paizo;
- a publication's `series_kind` is not one of `adventure-path`, `module` or `society`, or a
  series field is missing or present against its kind (see "Series fields" above);
- a body link or a `books.toml` anchor is not a heading key of the target entry
  (the message names the linking file, the target file and its headings, and
  the fix);
- a `books.toml` node places an entry in a book that is not in the entry's `source_ids`. This holds
  for every node with an entry, in a printed chapter, a catch-all, `Page order` or `Unpaged`
  chapter alike. The message names the line, the book, the node title, its top-level chapter, the entry and its
  `source_ids`. Remove the placement, or add the book to `source_ids` when it prints the entry;
- an entry names no book and is not a topic page, or a page with the `topic-index` tag breaks a rule
  of [Topic pages](#topic-pages);
- a `[[books]]` block has no row in `publications.toml`. A book is a printed publication, so a
  web post or comic issue gets no book;
- `exclusions.toml` repeats a row, resolves one row twice, has a `resolved` row that matches no
  `excluded` or `rejected` row of the file (an orphan), has one on a path with several rows but no
  `supersedes` (`kind` alone is not enough), or `kind` is missing for a path and reason that both
  tables hold (ambiguous), names a `supersedes` that is not the exact full reason of a row, leaves `entries` or `reason` empty, or names an
  entry that does not exist;
- a publication in `publications.toml` has no `copyright`, or is covered by neither a
  `section_15` notice in `legal.toml` (the notice text is part of the publication's
  `copyright`) nor a title in `notice_pending`. The message names `publications.toml`, the
  line, and the publication id. This is the licensing gate for adding a book: its
  Section 15 notice, or a recorded pending decision, goes in the same change.

`corpus-check` also **warns**, and still succeeds, when third-party content can escape its
book:

- a body link in an entry with no third-party source targets an entry whose `source_ids`
  are all third-party (a [topic page](#topic-pages) may list such an entry);
- an entry mixes third-party and Paizo `source_ids`.

The second rule is a heuristic. The corpus has no per-paragraph source attribution. The
split form is an `addon` or `revision` entry that carries only the third-party source beside
an unchanged Paizo base. A mixed entry is either a missed split or a shared-printing claim
that a reviewer must confirm. The warnings stay non-failing while genuine shared printings
remain; a clean corpus can promote them to errors.

`corpus-check` also **fails** on every book membership that lacks a structured citation (#461): an
entry lists a book in `source_ids` other than its first, and the entry has no `[[sources]]` row
for that book. A row without a `page` satisfies the rule, so the rule asks for the row, not for a
page. The first book is the entry's home and needs no row. Every later book claims that it prints
the entry or a section of its body, and the `[[sources]]` row is the evidence that the check can
read. A body `**Sources:**` line does not count, even when someone verified it against print: a
reviewer converts a verified body citation to a `[[sources]]` row. An [`expanded_in`](#expanded_in)
credit sits outside membership and does not count either. Each finding is one error,
`path:line: [memberships] entry id lists book in source_ids but no [[sources]] row cites it`, with the
line of `source_ids`. The fix is one of three: add the row (the book prints the entry), remove the
book (it does not), or, for a book that only expands the entry, move it to `expanded_in`. The rule
was a warning while the cleanup of #461 ran, and became an error when the count reached its last
named exception (decision `2026-11-25-uncited-membership-is-an-error`).

### Membership exceptions

`membership-exceptions.toml` in the corpus root is optional. It lists the memberships that stay
without a row for a named reason that print cannot settle yet. The check skips a pair that the file
names and never hides another: every other uncited membership is an error. The file is plain data
that only `corpus-check` reads. When the file is absent, no membership is excepted. The content
compiler does not read it, and the entries and the format number do not change.

```toml
[[exception]]
entry = "ref/rule/gamemastery"           # the entry id
book = "game-mastery-guide"              # a publication id that the entry lists in source_ids
reason = "..."                           # why the book stays a member without a row
issue = "phynics/cast-iron-data#277"    # the issue that decides it, as owner/repo#number
```

Every key is required, `reason` needs a text, `issue` reads `owner/repo#number`, and a second row
for one `(entry, book)` is an error, as is an unknown key. The list only shrinks. A row is an error
(`remove the row`) when its entry does not exist, when the entry does not list the book in
`source_ids`, when the book is the entry's first, or when a `[[sources]]` row cites the book now. So
resolving the membership fails the check until the row is removed. A malformed file is an error too,
and the memberships are then checked without exceptions. Never add a row to make the check pass:
a new uncited membership is a cleanup item (add the row or remove the book), not an exception.

### Printed trade sentences without a trade

Under owner ruling 66 and its correction (#540), an unlisted subdomain, school or
bloodline variant keeps its printed replacement sentence as prose. It needs neither a
trade on the parent option nor a row in `trade-sentence-exceptions.toml`. Outside any
listed feature, the innermost heading must match a [reviewed section](../crates/corpus/src/variant_sections.in)
by parent entry, option group, explicit anchor and printed title. The entry must cite
the recorded publication and page field separately from its first publication.
A heading may append the exact section credit in parentheses, as in
`Love Subdomain (Advanced Player's Guide page 93)`.

The table covers the 77 sections with `sec-` anchors from the v0.1.76 corpus audit
(`scripts/class-options/540-core-rulebook.tsv`, written variant rows). Check the section
against that audit when adding a key or changing a citation. A changed title, anchor or
page field needs a matching table update. Other unlisted sections retain normal validation.

In an archetype or class option with `features`, every trade sentence that a listed feature prints
needs a stored trade of the same op, a name that the phrase covers, and `by` that names the feature
(#540). The drift check below compares a sentence with the trades of its feature, but it reads a
**bare** sentence ("This alters class skills.", "These replace the normal attack roll bonus and AC
penalty for charging.") only when it names a stored trade. A trade that was never stored left
nothing to name, so the sentence was dropped and the check passed. This rule closes the gap: a bare
sentence of a listed feature that names no stored trade of its op is reported, with the entry's
path and the heading line of the feature, the feature anchor, the printed sentence and the trade
to store:

```text
entries/arc-hunter/roof-runner.md:38: [trades] the feature `skilled` prints "This alters the hunter's class skills." but the entry has no `alters` trade named "the hunter's class skills" with `by` = ["skilled"]; store `{ alters = "the hunter's class skills", by = ["skilled"] }`, or list the sentence in `trade-sentence-exceptions.toml` when it states no trade
```

A wrong op or a missing trade is reported here. A sentence that names a stored trade with another
`by`, or that the trades cover only in part, is drift (the next section). What the rule does not read:

- the opening text and the sections under a scaffold heading that no listed feature contains: the
  trades they state have no `by` (owner rulings 13 and 28);
- a phrase that ends in "as indicated below" and a parenthesized cross-reference or aside such as
  "(see below)" (rulings 16, 29 and 40): the reader drops them, so a name that only they hold needs
  no trade;
- a sentence in an unlisted `###` section inside a feature, such as the abilities that a companion
  gains (ruling 37): it belongs to the feature that contains the section;
- a prose sentence that is no trade ("This change to spells doesn't apply to knacks."). After the
  singular `This`, `change` is a noun, not the verb of ruling 25; "These change ..." is a trade
  sentence;
- an anaphoric phrase ("... works like the standard mutagen class feature and replaces that
  ability"): it names nothing, so the feature needs one trade of its op with `by` = the feature,
  whatever the name.

The rule is an **error** (`PRINTED_TRADES_ARE_ERRORS` in `crates/corpus/src/check_printed_trades.rs`)
since the pin of corpus v0.1.57, the first tag with no such sentence; it was a warning before;
decision `2026-11-25-printed-trade-sentence-needs-a-trade`. A corpus that has not stored a trade for such a
sentence on purpose lists it in `trade-sentence-exceptions.toml`.

### Trade sentence exceptions

`trade-sentence-exceptions.toml` in the corpus root is optional. Each row excepts a printed trade
sentence, or a section about a class statistic. A sentence row names the printed trade
sentence of a listed feature that states no concrete trade, such as Weretouched's "This alters her
other class features, as detailed in each relevant class feature." (Advanced Race Guide): a
cross-reference to the features that follow. It follows `membership-exceptions.toml`. The file is
plain data that only `corpus-check` reads; when it is absent, nothing is excepted.

```toml
[[exception]]
entry = "ref/arc-shifter/weretouched"           # the entry id
feature = "lycanthrope-aspect"                  # the anchor of the listed feature that prints the sentence
sentence = "as detailed in each relevant class feature"   # the sentence or a distinctive quote of it
reason = "..."                                  # why the sentence states no trade
issue = "phynics/cast-iron#540"                 # the issue that decides it, as owner/repo#number
```

Every key of the row is required. `sentence` is a text that the printed sentence holds ("This alters ..." with
its phrase, or the phrase alone), case and spacing aside; it needs a text, as does `reason`; `issue`
reads `owner/repo#number`; a second row for one `(entry, feature, sentence)` is an error, as is an
unknown key. The list only shrinks: a row is an error (`remove the row`) when its entry does not
exist, the entry lists no such feature, or the feature prints no sentence without a trade that the
quote names, for example because the trade is stored now. A malformed file is an error too, and the
sentences are then checked without exceptions. A row is never a way to silence a new finding: a
sentence that states a trade needs the trade.

A section row settles the warning for a [section about a class statistic](#class-statistics) that
changes nothing (#940). It has `section` instead of `feature` and `sentence`:

```toml
[[exception]]
entry = "ref/arc-summoner/leshy-caller"         # the entry id
section = "alignment"                           # the anchor of the section, outside the listed features
reason = "The section prints Any, like the class."   # why it changes nothing
issue = "phynics/cast-iron#940"                 # the issue that decides it, as owner/repo#number
```

All four keys are required. A second row for one `(entry, section)` is an error, and so is a row that
settles nothing (`remove the row`): the entry does not exist or is no archetype of a class, it has no
such section outside its features, or a trade states the section now. A row that mixes `section` with
`feature` or `sentence` is an error.

## Affliction and trap statistics

The corpus states these values only in the body. The compiler reads them from the printed rows and
puts them in the library entry (#670); `[fields]` of both kinds stays `kind = "none"`, and a key
such as `save` is refused like any unknown key.

The lists filter by three of these values, which the compiler also puts in the search index
(#931): a trap's CR, its type (`mechanical and technological` is indexed under both), and the
saving throw that an affliction's save names. A haunt's CR is filtered the same way (#1077): the
compiler reads its `CR` row with the trap grammar and gives the haunt no library field. A save that prints only a DC names none.

A row is a stat block row, or a bold label of a paragraph that starts with one, in either form
`**Save:** Fortitude DC 14` or `**Type** greater madness; **Save DC** 22`. Labels ignore case. The
first row of a label counts. A heading, or a paragraph that is only a bold title, ends the rows
that are read once one row was seen: what follows states another version, such as a madness's
original rules or the addiction a drug causes. End punctuation is not part of a value.

The reader is strict. A value outside the grammar below gives nothing and is listed in
`generated/reports/refused-rows.tsv` (entry, row label, printed text, reason). A missing label or a
printed dash gives nothing and is not listed.

| Affliction value | Row | Accepted |
|---|---|---|
| `affliction_type` | `Type` | `poison`, `disease`, `curse`, `insanity`, `infestation` or `addiction`, alone or before a note in parentheses; `lesser madness` and `greater madness` give `insanity`. A drug's `Type` says how it is taken: with an `Addiction` row the value is `addiction`. It must agree with the type tag. |
| `delivery` | `Contracted`; else the note of `Type`; else a drug's `Type` | The last word is `contact`, `gaze`, `ingested`, `ingestion`, `inhaled`, `injury`, `spell` or `touch` (`Sting-injury`, `Contact, inhaled, or injury`), or the value is `variable`. |
| `save` | `Save`; a drug's `Fortitude DC`; a madness's `Save DC` | `Fortitude`, `Reflex` or `Will`, then `DC` and a number. A drug gives `Fortitude DC 14` and a madness `DC 22`. |
| `onset` | `Onset` | `immediate`, or an amount (`2`, `1d3`, `2d6+1`) and a unit from `round` to `year`, plural unless the amount is `1`. |
| `frequency` | `Frequency` | `once`, a length of time as for `onset`, or `<number>/<unit>` (`1/day`, `1/2 days`), optionally `for <length of time>`. |
| `cure` | `Cure` | `<number> save`, `saves` or `consecutive saves`, or `none`. |
| `addiction` | `Addiction` | `minor`, `moderate`, `major` or `severe`. |
| `price` | `Price` | A number and `cp`, `sp`, `gp` or `pp`. |
| `damage` | `Damage` | A comma list of an ability name and an amount (`Wisdom 1d2`). |

| Trap value | Row | Accepted |
|---|---|---|
| `trap_type` | `Type` | `magic`, `mechanical`, `technological`, or `magic` or `mechanical` with `and technological`. |
| `cr` | `CR` or `Challenge rating` | A challenge rating (`1/3`, `3`). |
| `perception_dc`, `disable_device_dc` | `Perception DC` or `Perception`; `Disable Device DC` or `Disable Device` | A number, or `DC` and a number. |
| `trigger` | `Trigger` | `location`, `proximity`, `sight`, `sound`, `touch`, `visual` or `genetic`, one or a comma list, optionally with a note in parentheses. |
| `reset` | `Reset` | `none`, `manual`, `repair` or `automatic`, optionally with a note in parentheses. |

`Effect`, `Initial Effect`, `Secondary Effect`, `Dormancy Effect`, `Terrain`, `Duration` and `Cost`
are not read.

## Weapon and armor statistics

The corpus states these values only in the stat blocks of `item` entries. The compiler reads them
into the optional keys `weapon` and `armor` of the library entry (#671). An entry can have both, as
a shield does. `attributes` and every corpus key stay as they are. One value of a weapon is not in
print and is a corpus key: [`weapon_kind`](#weapon-kind).

A stat block states a weapon when it has a row `Damage`, `Critical`, `Dmg (S)`, `Dmg (M)`,
`Dmg (S)/(M)`, `Misfire` or `Weapon Class`, and armor when it has a row `Armor Bonus`,
`Armor/Shield Bonus`, `Shield Bonus`, `Max Dex Bonus`, `Maximum Dex Bonus`, `Armor Check Penalty`,
`Arcane Spell Failure` or `Arcane Spell Failure Chance`. Labels ignore case, spaces and a `Weapon:`
or `Armor:` prefix; a prefixed row wins over a plain one. Rows are read from that one block only.
An entry that states a weapon, or armor, in two blocks or in rows of several variants
(`Leather: Armor/ShieldBonus`) gives no value for it and one line in the report. Siege engines
(`ref/eq-siegeengine/`, or a `Crew` row) are not read.

The reader is strict, as for afflictions and traps: a value outside this table is listed in
`refused-rows.tsv`; a missing row or a printed dash gives nothing and is not listed.

| Value | Row | Accepted |
|---|---|---|
| `weapon.proficiency` | `Proficiency` | `simple`, `martial` or `exotic`, optionally with ` Weapons`; `exotic (firearms)` and `exotic (heavy weaponry)` give `exotic`. |
| `weapon.class` | `Category` or `Weapon Class`; `Type` when it holds the class | `light`, `one-handed`, `two-handed` or `ranged`, optionally with ` Weapons` or ` Melee Weapons`; `one-handed melee`, `light melee`, `two-handed ranged` and the like. A ranged weapon is `ranged`, whatever hands it takes. |
| `weapon.damage` | `Damage`, or `Dmg (S)` and `Dmg (M)` | `1d4 (small), 1d6 (medium)` or one of the two. Each size holds one amount, or one for each end (`1d8/1d6`), and both sizes have the same number. `Dmg (L)` and `Dmg (T)` are not read. |
| `weapon.critical` | `Critical` | `×N`, `19-20/×N` (threat from 15 to 20), or `×N/×M` for the two ends. |
| `weapon.range` | `Range` | A number and `ft.`: the range increment. |
| `weapon.types`, `types_join` | `Damage Type`; else `Type` | `B`, `P`, `S`, or two or three joined by `or` (`any`), `and` or `&` (`all`). |
| `weapon.special` | `Special` | A comma list of the special qualities of the weapon tables, stored in lower case. |
| `weapon.groups` | `Weapon Group` | A `;` list of weapon group names. |
| `weapon.misfire` | `Misfire` | `1` or `1-2`, optionally `(5 ft.)` or `(see text)`, kept as printed. |
| `weapon.capacity` | `Capacity` | A whole number. |
| `armor.class` | `Armor Type`, `Category` or `Type` | `light`, `medium`, `heavy` or `shield`, optionally with ` armor`. A block with `Shield Bonus` and none of these rows is a `shield`. |
| `armor.bonus`, `max_dex` | the bonus and maximum Dex rows | `+N` or `0`. |
| `armor.check_penalty` | `Armor Check Penalty` | `-N`, `–N` or `0`. |
| `armor.spell_failure` | the spell failure row | A percentage. |
| `armor.speed_30`, `speed_20` | `Speed`, or `Speed (30 ft.)` and `Speed (20 ft.)` | `30 ft./20 ft.` for `Speed`, the 30-foot value first; else `20 ft.`. |

`Cost`, `Price`, `Weight` and `Usage` are not read here.

### Weapon kind

The printed rows do not say how a weapon attacks at range, so the corpus states it in the optional
key `weapon_kind` of an item's `[fields]` (#1042). It is a reviewed value, not a printed one: it
does not go into the stat block.

```toml
[fields]
kind = "item"
weapon_kind = "composite-bow"
```

| Value | Which weapons |
|---|---|
| `thrown` | the Thrown group, also the sling glove; a melee weapon with a range increment |
| `sling` | sling, sling staff, double sling, kestros |
| `composite-bow` | the composite bows, orc hornbow, horse bow, reflex bow |
| `bow` | longbow, shortbow, thorn bow |
| `crossbow` | the Crossbows group, the crank and slaver's crossbows, gastraphetes, stonebow |
| `firearm` | weapons with a misfire value, and technological weapons with the firearms proficiency |
| `projectile` | blowgun, wrist launchers, spear-sling, technological heavy weaponry |

A melee weapon keeps its class: `thrown` on a dagger says that it can also be thrown. A weapon
without a kind is used in melee, or makes no ranged attack roll. The compiler writes the value as
`weapon.kind` of the library entry, and `fields` of the library does not hold it.

`corpus-check` refuses any other value, and a kind on an entry without weapon statistics. It warns
once, with every entry of weapon class `ranged` that has no kind.

## Race facts

A race can state its values, its standard traits and what each alternate trait does
(phynics/cast-iron-data#663). `[fields]` of the race then has `kind = "race"`; a race without
facts keeps `kind = "none"`, so the values can come in several changes. The printed sentences
stay as they are. **Every value is optional:** a value that no book prints stays out.

```toml
[fields]
kind = "race"
ability_modifiers = { dexterity = 2, constitution = -2, intelligence = 2 }
size = "medium"
speeds = { land = 30 }
creature_type = "humanoid"
subtypes = ["elf"]
senses = [{ sense = "low-light vision" }]
languages = ["Common", "Elven"]
bonus_languages = ["Celestial", "Draconic", "Gnoll", "Gnome", "Goblin", "Orc", "Sylvan"]
traits = [
  { key = "ability-scores" },
  { key = "keen-senses", title = "Keen Senses", entry = "ref/racial-trait/elf/keen-senses" },
  { key = "burrow", title = "Burrow" },
]
alternates = [
  { title = "Tremorsense", replaces = ["burrow"], gives = { senses = [{ sense = "tremorsense", range = 30 }] } },
]
relations_checked = true
```

The writer keeps the keys in this order: `base_race`, `ability_modifiers`, `ability_choice`,
`ability_choice_from`, `ability_note`, `size`, `speeds`, `fly_maneuverability`,
`creature_type`, `subtypes`, `senses`, `languages`, `bonus_languages`, `bonus_languages_any`,
`traits`, `alternates`, `relations_checked`. Ability modifiers are written in the order
strength, dexterity, constitution, intelligence, wisdom, charisma.

### Values of a race

| Key | Value |
|---|---|
| `ability_modifiers` | table of `strength`, `dexterity`, `constitution`, `intelligence`, `wisdom`, `charisma` |
| `ability_choice` | the bonus that the player gives to one ability score of their choice: `2` for a human |
| `ability_choice_from` | the abilities that the choice is limited to |
| `ability_note` | a printed condition of the modifiers, such as a difference by sex |
| `size` | `SIZE_CATEGORIES`, in lower case |
| `speeds` | table of `land`, `burrow`, `climb`, `fly`, `swim`, in feet |
| `fly_maneuverability` | `clumsy`, `poor`, `average`, `good` or `perfect` |
| `creature_type` | `CREATURE_TYPES` |
| `subtypes` | the ids of the `ref/subtype` entries with `-` as a space (`dark folk`), and `EXTRA_SUBTYPES` of `crates/schema/src/race.rs` |
| `senses` | `{ sense, range }`; `sense` is `darkvision`, `low-light vision`, `scent`, `blindsense`, `tremorsense` or `see in darkness`; `range` in feet is optional |
| `languages`, `bonus_languages` | names |
| `bonus_languages_any` | `true` when any language can be a bonus language |
| `base_race` | the race that states every value and trait that this one does not, such as `ref/race/drow` |

With `base_race`, the compiler takes each value that the race does not state from the base race,
speed by speed, and the base race's traits, each replaced by the race's own trait of the same
`key`. Alternate traits do not come from the base race. A base race has facts and no
`base_race` of its own, so there is no chain and no cycle.

### Standard traits

A row of `traits` has a `key`, a `title` and, when the trait has an entry, its `entry`. The keys
are what `replaces` and `changes` name; they are unique in the race. The entry is a standard
racial trait of the race (or of its `base_race`). Without an `entry`, a paragraph or list item of
the race starts with the title as a bold label. The comparison ignores case, a final colon or
period, and a final `(Ex)`, `(Su)` or `(Sp)`. The key `ability-scores` needs no `title` and no
label, because a race with text only labels that paragraph with its numbers.

### What an alternate trait does

One trait can replace different traits for different races, so the data is in the entry of the
alternate trait:

```toml
[fields]
kind = "racial_trait"
alternate = true
alternate_for = [
  { race = "ref/race/elf", replaces = ["keen-senses"] },
  { race = "ref/race/half-elf", replaces = ["multitalented"], note = "Printed condition." },
]
requires = [{ sense = "low-light vision" }]
gives = { senses = [{ sense = "darkvision", range = 60 }] }
```

- `race` is one of the races that the trait belongs to (its `part` relations and its `parent`),
  and a race stands once.
- `replaces`: the trait goes. `changes`: the trait stays, changed in part. Each key is a `key` of
  that race's traits, and one key does not stand in both.
- `note`: a printed condition that the lists cannot say. It also settles a trait that replaces
  nothing in print.
- `requires`: senses that the race needs to take the trait.
- `gives`: the keys of [the values](#values-of-a-race), and `traits` (ids of racial traits that
  the trait brings). `ability_modifiers`, `languages`, `bonus_languages`, `subtypes` and each
  speed are the whole new value and take the place of the race's. `senses` are added, and the
  longer range counts. A relation can have a `gives` of its own, which adds to the trait's for
  that race.

An alternate trait that stands only in the text of a race has the same keys in the race, under
`alternates`, with a `title` in place of `race`.

`relations_checked = true` on a race says that a reader has compared all of its relations with
the text. It needs `traits`, and every alternate trait of the race (entry or text) must have
`replaces`, `changes` or `note` for it.

### Checks

`corpus-check` refuses an unknown key, a word outside a closed list (the message names the list)
and every rule above. It also compares a stated value with the printed sentence where a narrow
rule can read one (`crates/corpus/src/race_text.rs`): the bold labels of the race and the first
paragraph of each trait entry that `traits` names. A difference is an error. A value that no
sentence compares is listed as information.

### In the library

No library entry holds a race fact: `fields` of a race is `none` there, and an alternate trait
keeps `alternate` only, because an installed app refuses a kind that it does not know. The
compiler writes `race-facts.json`, one record for each race that has facts or that a trait names:
the values and traits (with `base_race` filled in) and the alternates turned around from the
trait entries. A trait without an entry has an `anchor`: the position of the top-level body
block, the list item when the block is a list, and `race` when the text is in the base race. The
file is optional and additive, and absent when no race has facts
(`cast_iron_schema::race::RaceFactsIndex`). `race-facts.tsv` of the reports lists each race, its
`relations_checked` and the values of its card that are not stated.

## Spell summary line

A spell list shows one line under each name. Without a line of its own it is the first sentence of
the description. The optional key `summary` of a spell's `[fields]` gives a better line
(phynics/cast-iron-data#669). A printed line names its book and page; a line written for this
library says so and names no book:

```toml
summary = { text = "Allies gain +1 on attack rolls and saves against fear.", publication = "core-rulebook", page = "224" }
summary = { text = "Damage from the weapon stops regeneration.", written = true }
```

`text` is plain text on one line, word for word as printed for a printed line, without links or
markup. A final period is allowed, and the list leaves it out. `publication` is a row of
`publications.toml`; it does not have to be one of the entry's `source_ids`, because a class list
can stand in another book than the spell. `page` is the page of the class spell list. A written
line has at most 96 characters; a printed line has no limit. A row ends a line that is too long
in an ellipsis, so a written line starts with the most important part, in at most 55 characters
that are true alone, and a detail can follow. `corpus-check` refuses a `summary`
with both `written` and a book or with neither, a printed line without a page or with an unknown
publication, and text that is empty, holds markup or has more than one line.

The compiler writes `text` into `lists.json` in place of the first sentence; the library entry
does not hold `summary`. The compiler notes count the printed and the written lines.

A spell whose first sentence is "This spell functions like X" (or "as X", "As X", "Like X") needs
no second field: the compiler takes the id of X from the link in that sentence and writes
`functions_like` in `lists.json`, as `[position in spells, id]`. An older app ignores the key.

## Rule lists and mythic lines

Some pages belong to a list that no typed kind gives: the occult rituals and the universal monster
rules. Terms of a stat block get a short text the same way. The mythic version of a spell is a page of its own, and the spell lists mark its spell. An
entry says which list it is in with `[fields] kind = "list_row"` (phynics/cast-iron#1168). The page
itself does not change.

```toml
[fields]
kind = "list_row"
list = "ritual"
summary = { text = "Initiates a new member into a secret society.", written = true }
```

```toml
[fields]
kind = "list_row"
list = "universal_monster_rule"
summary = { text = "A hit gives a free grapple attempt.", written = true }
```

```toml
[fields]
kind = "list_row"
list = "mythic_spell"
summary = { text = "The bonus grows with your tier.", written = true }
```

```toml
[fields]
kind = "list_row"
list = "stat_term"
summary = { text = "CMB is added to maneuver rolls. CMD is the DC against them.", written = true }
```

`list` is one of `ritual`, `universal_monster_rule`, `mythic_spell` and `stat_term`. Only an entry of
`kind = "rule"` may use it. A `stat_term` row is on the rule that prints the term, and it needs a
`summary`. For the other lists `summary` is optional. It has the same shape and checks as a
[spell summary line](#spell-summary-line).

For a named ability in a stat block, put the `stat_term` row on one shared rule entry
(`ref/ability/evasion`, for example). Cite the printed rule in `[[sources]]` and link the relevant
class features from the body. Write the summary for what the versions have in common. A class
that grants the ability keeps its own wording and level. The compiler matches the entry title
on ability lines. A creature's own description or an explicit link takes precedence. Channel
Positive Energy and Channel Negative Energy both use Channel Energy. The four value notes
for AC, space, combat maneuvers and critical hits still match by statistic.

The other values are read from the printed text, so nothing is typed twice:

- A ritual prints `**School** <school> (…) […]; **Level** <1-9>` at the start of a paragraph. The
  row has the school without subschool and descriptors. `corpus-check` refuses a ritual without a
  readable school or level.
- A monster rule prints `Ex`, `Su` or `Sp` in its first heading, as in `Grab (Ex)`, or else inside
  the bold names of its abilities, as in `**Walk (Su):**`. Four rules print none. `corpus-check` lists any other rule
  without one.
- A `mythic_spell` row needs a `mythic` add-on relation to a spell that is on a class list, and a
  spell has one such row. `corpus-check` lists the mythic versions of spells that have no row.

The library entry keeps `kind = "none"`. The compiler writes the rows to the optional file
`rule-lists.json`, sorted by id:

```json
{"rituals":[{"id":"ref/spell/…","level":4,"school":"divination","summary":"…"}],
 "universal_monster_rules":[{"id":"ref/umr/grab","ability_types":["Ex"],"summary":"…"}],
 "stat_terms":[{"id":"ref/rule/combat-maneuvers","summary":"…"}]}
```

A row without a `summary` in the corpus shows the first sentence; for a ritual, the first sentence
after the first heading. A final period is left out. The mythic versions go to `lists.json`, under
the optional key `mythic`: `[position in spells, id of the mythic page, line]`, with an empty
line when there is none. An empty list or file is not written.

The compiler also matches the names in the stat block of a creature with these lines, with the spells,
the feats and the bold ability names of the page. Nothing about it is written in the corpus. The
matches are the optional entry key `stat_terms`, and their texts are the optional file
`stat-terms.json`. `generated/reports/stat-terms.tsv` lists the names without a match, the most
frequent first: a spelling there that should match is corrected in the corpus.

## Family pages

Some creature pages describe a family and are not a creature that can be met, such as a page that
only links the sizes of an elemental. `[fields]` of such a creature says so
(phynics/cast-iron-data#683):

```toml
[fields]
kind = "creature"
family_page = true
```

`corpus-check` refuses the mark on a page with a challenge rating, in `cr` or in a stat set. It
lists every other creature page that has no `cr`, no stat set and no mark. The compiler leaves
the key out of the library entry and writes the ids in the optional key `family_pages` of
`rule-lists.json`.

## Access

Some options are meant for a group: the worshipers of a faith, a race, the people of a region. The
top-level header key `access` of any entry says so (phynics/cast-iron#1168):

```toml
access = [
  { who = "ref/faith/gorum", strength = "common" },
  { name = "Varisia", strength = "typical" },
]
```

Each item has exactly one of `who`, the id of an entry, and `name`, plain text for a group that has
no entry. Several items mean "any of them". `strength` is one of:

| `strength` | Meaning |
|---|---|
| `required` | Only this group may use it. |
| `typical` | Meant for the group. Others need the GM's permission or are exceptions. |
| `common` | Widespread in the group, but open to all. |

A mark never hides an entry. The formatter keeps the order of the items and writes one per line,
after `relations`.

`corpus-check` refuses a `who` that is not an entry or is the entry itself, a group that is named
twice, a `name` that is not plain text or is an id, and a `required` item whose `who` is already a
prerequisite of the entry.

The library entry does not hold the key. The compiler writes the optional file `access.json`,
sorted by id:

```json
{"entries":[["ref/feat/…",[{"who":"ref/faith/gorum","strength":"common"},{"name":"Varisia","strength":"typical"}]]]}
```

## Item price

The corpus states a price as printed text: the `price` field of an item, and the `Price` or `Cost`
row of its body. The compiler puts the number beside it in the optional key `price_cp` of the
library entry, in whole copper pieces (#672). The printed text stays. The compiler also writes two
search facets from the number: `price_band`, the range that the item list and search filter by, and
`price_cp`, the exact number, which only orders the list (#943).

The price row of the body is a `Price` row of a stat block; an entry without one can have `Cost`
rows. A `Construction` section does not count: there both words name the cost to make the item. With a `price` field, the first price row must state the
same amount, or the entry gets no number and one line in `refused-rows.tsv`. Without the field, the
price rows give a number only when they all print the same text.

An entry for one variant of an item (`Ring of Protection (+1)`) states its own price, weight, aura and
caster level. `corpus-check` warns when such an entry lists the values of the whole family with each
name in brackets after its value (`2,000 gp (+1), 8,000 gp (+2)`); it does not read other forms, such
as `ogre (39,165 gp), troll (59,165 gp)`. The entry of the family itself keeps the list.

An amount is one number with `cp`, `sp`, `gp` or `pp` (`8,000 gp`, `200gp`, `12.5 gp`). These are
correct text and give no number and no report: a dash, words (`Varies`, `priceless`), bonuses
(`+1 bonus`), additions to another price (`+50 gp`), rates (`5 cp/mug`, `3 sp per day`), several
amounts, ranges, an amount with a note in parentheses and formulas. Anything else that holds one
number or a lone coin is malformed and is reported, such as `80,500`, `gp`, `2 cP` or `3.000 gp`. An
amount that whole copper pieces cannot hold (`0.5 cp`) is reported too.

## Creature statistics

A creature without a typed `hp` has its statistics only in its body: the NPCs, and some carried
entries (#926). The compiler reads them into the fields of the library entry that are empty. A typed
field is never replaced, and a creature with a typed `hp` is not read.

Only the first stat set is read, and in it only what stands above the first section and in the
`Defense`, `Offense` and `Statistics` sections: `Tactics` prints base statistics. A row is a stat
block row or a bold label of a paragraph, and the first row of a label counts.

| Field | Source | Accepted |
|---|---|---|
| `alignment`, `size`, `creature_type`, `subtypes` | the type line, `NG Medium humanoid (aquatic)`; a dragon's `Race` row, `ln dragon (fire)`, which has no size | an alignment abbreviation, one of the nine sizes, and a type and subtypes that a creature with a typed `hp` uses. A line with another type gives nothing. |
| `ac` | `AC` | `26, touch 14, flat-footed 23`, with at most one breakdown in parentheses; stored as `26/14/23`. |
| `hp` | `hp` | `112 (15d10+25)`, stored as `112~15d10+25`; hit dice or a remark after `;` keep the printed text. |
| `fortitude`, `reflex`, `will` | `Fort`, `Ref`, `Will` | a signed bonus, optionally with a remark. |
| `melee`, `ranged`, `special_attacks`, `special_qualities` | `Melee`, `Ranged`, `Special Attacks`, `SQ` | the printed text. |
| `abilities` | `Str` to `Cha` | all six, each a number or a dash. |

What the reader refuses is listed in `refused-rows.tsv`. A missing row is not listed.

## Drift between fields and body

Some values live twice in an entry: in `[fields]`, and in the body. `corpus-check`
compares each pair that states a value in both places and **fails** on every
disagreement, which names both places:

```text
entries/feat/accursed-hex.md:12: [fields] prerequisites = "Accursed Hex." disagrees with the `**Prerequisites:**` line = "Hex class feature." (line 20)
```

It prints the count per kind and every disagreement. The full list is not stored in the
repository; print it with `--drift-report`:

```sh
cargo xtask corpus-check .cache/sources/cast-iron-data --drift-report /tmp/corpus-drift.md
```

The file holds the count per kind, then one line per disagreement. The check is an
error: the pinned corpus `v0.1.2` has 0 disagreements, and `corpus-check` and
`cargo xtask content` exit non-zero on the first new one. Fix the wrong copy.

| Kind | Typed field | Body |
|---|---|---|
| spell | `school`, `subschools`, `descriptors`, `levels`, `casting_time`, `components`, `range`, `effects`, `duration`, `saving_throw`, `spell_resistance` | the matching rows of the stat block (`School`, `Level`, `Range`, `Target`/`Effect`/`Area`, ...) |
| creature | `cr`, `creature_type`, `subtypes`, `size`, `alignment`, `ac`, `hp`, `fortitude`, `reflex`, `will`, `melee`, `ranged`, `special_attacks`, `special_qualities`, `abilities` | the `CR` or `Challenge rating`, `Type`, `Subtype`, `Size`, `AC` or `Armor class`, `Touch` and `Flat-footed`, `hp` or `Hit points`, `Fort`, ... rows |
| item | `price`, `weight`, `slot`, `aura`, `caster_level` | the `Price`, `Weight`, `Slot` (through the closed vocabulary), `Aura`, `CL` rows |
| feat | `prerequisites`, `benefit`, `normal`, `special` | the bold `**Prerequisites:**`, `**Benefit:**`, `**Normal:**`, `**Special:**` lines |
| archetype | the `replaces` and `alters` trades | the trade sentences of its feature sections; for an entry without `features`, the trade sentences of the normal part |
| class_option | the `replaces` and `alters` trades | the same as for an archetype |

**An entry with `features` (format 4).** The printed form has no `**Replaces:**` row: the book
prints the trade as a sentence at the end of the feature ("This ability replaces bravery."). The
drift check reads no `**Replaces:**` or `**Alters:**` row. It reads the trade sentences
of each feature's section (the whole body, cut only at another publication's `**Sources:**`
block), and compares them with the trades that name the feature in `by`:

- every trade's name appears in a trade sentence, with the same op (`replaces` or `alters`), of at
  least one of the features in its `by`, **or** at least one of the features in its `by` prints no
  trade sentence **of the trade's own op** (owner ruling of 2026-11-24, per operation by ruling 24):
  print then only describes the changed ability (a druid archetype's Wild Shape, a paladin
  archetype's Divine Bond), and `by` names the feature that prints it. A feature that prints a
  `replaces` sentence may so carry an `alters` trade (the Preacher), and the other way round; a
  feature that prints a sentence of the trade's own op does not state a trade it does not name,
  except a trade on a [class statistic](#class-statistics) (#1070): when its `feature` is a reserved
  anchor, a listed feature in its `by` carries it, whatever else that feature prints ("cannot be
  evil" under a feature that prints "This alters the warpriest's spellcasting."). A trade sentence of
  the other op that names it stays drift. A
  trade with no `by` and no sentence in the opening text stays drift. Two more statements count
  (owner rulings 28 and 29 of 2026-11-25): the name appears, by the same name comparison, in a
  sentence of the text of a feature in `by` that is itself no trade sentence ("The hunter tactics
  class ability allows a verminous hunter to grant her teamwork feats ...", Verminous Hunter); or
  it appears in the closing parenthesis that the reader dropped as an aside from a sentence of the
  trade's own op ("This ability replaces swift alchemy (a deep bomber never gains instant
  alchemy).", Deep Bomber). A trade sentence never counts as prose, so a trade of another op than
  the sentence that names it stays drift. A printed cross-reference states nothing (ruling 16): a
  parenthesis that starts with "see" is ignored in prose and in the aside, and so is a sentence
  from a comparison on ("functions as the X ability", "works like the X ability", "as the X
  ability");
- every trade sentence of a listed feature is covered by the trades that name that feature;
- a trade without `by` is a trade printed outside any feature: its name appears in a trade
  sentence of the opening text (the blocks before the first listed feature) or of a section under a
  scaffold heading that no listed feature contains (owner ruling 13 of 2026-11-24; Arcane Duelist
  and Zen Archer print trades under "Bonus Feats"), and every trade sentence of those places is
  covered by the trades without `by`. The check skips ruling 66 variants and rejects trade sentences
  under all other unlisted headings after the opening text. One more place states an `alters` trade
  without `by` (owner ruling 23 of 2026-11-24; True Primitive, Gladiator, Tactician): a **Weapon
  and Armor Proficiency** section (or one of its variants of ruling 33: `Weapon and Armor
  Proficiencies`, `Weapon Proficiencies`, `Armor Proficiency`, `Armor Proficiencies`) outside every listed feature that prints no `alters` sentence.
  The proficiency change is then stored as `alters`, and print needs no sentence for it. A
  `replaces` trade does not rest on that section. The second place is another entry (owner decision of
  2026-12-22): when an entry with `features` says in its opening text that it "is identical to" a linked entry of the same
  kind ("This oath is identical to the oath against fiends except as noted
  here."), a trade without `by` may rest on a trade that the linked entry stores, with the same op
  and the same resolved feature and levels, or the same name when neither trade is resolved
  (decision `2026-12-22-identical-to-trades`). The link must follow the words directly, before the
  first heading, and their subject must be "This" and one noun. The third place only names the trade
  (#940, the wider form of ruling 23): see [below](#a-place-that-names-the-trade);
- a trade that names a feature that is not listed is drift.

A trade sentence starts with `This`, `These` or `It`, then only subject words, then `replaces` or
`alters` (or `replace`, `alter`), and runs to the end of the sentence, a semicolon or a ", but "
(the rest is a remark about the trade, not a name). `changes` and `change` read as `alters`, in
this place only (owner ruling 25: "This ability changes the Arcane Pool class feature and replaces
the magus arcana gained at 3rd level." is an `alters` trade of `Arcane Pool` and a `replaces` trade
of the arcana); so do `modifies` and `modify` (owner ruling 55: "This ability modifies bonus feats."
is an `alters` trade of `bonus feats`; only the whole word is a verb, so "Charisma modifier",
"modified" and "unmodified" are not). After an `alters` verb, "and functions as" shares the object
("This ability modifies and functions as true judgment." is an `alters` trade of `true judgment`),
and the phrase ends before " and does not", " and do not" or " and cannot" ("This ability modifies
the raging song class feature and does not prevent a war painter from performing other raging
songs." is an `alters` trade of `the raging song class feature`). A negated clause may start with a pronoun ("and it does not ...") and may carry punctuation ("and cannot,"). "And also" (or ", and it also") before a trade verb starts a
second trade ("This ability alters sacred weapon and also replaces sacred armor." is an `alters`
trade of `sacred weapon` and a `replaces` trade of `sacred armor`; here `changes` and `modifies`
count as verbs too, and "and also" before any other word splits nothing). "Replaces and modifies X" ("replace and modify X") is one `replaces` trade of `X`, because replacing covers the modifying (owner ruling 58: "This ability replaces and modifies spellstrike." is a `replaces` trade of `spellstrike`, no second `alters` trade): the words "and modifies" right after a `replaces` verb are dropped. It is not ruling 49 ("alters and replaces X" keeps both verbs), "replaces X and modifies Y" is not this case, and "replaces and alters X" is not covered. A verb joined later by `and` is read as `replaces` or `alters` only. The feature's own
heading may stand for the subject: under the feature "Sermonic Performance (Su)" the sentence
"Sermonic performance replaces the 1st-, 9th-, and 15th-level channel energy abilities." is a
sentence of an ability (not bare); the heading is compared as a name, so tags and case do not
matter. A closing parenthesis of four words or more is an aside and not part of the phrase ("the
mutagen class ability (a mindchemist cannot create mutagens unless he selects mutagen as a
discovery)" names `Mutagen`); a short one ("(Ex)", "(longsword)") stays. The subject
words are the **ability nouns** `ability`, `abilities`, `feature`, `features`, `power`, `powers`,
`archetype`, `performance`, `performances`, `trick`, `tricks`, `talent`, `talents`, `hex`, `hexes`,
`discovery`, `discoveries`, `revelation`, `revelations`, `mercy`, `mercies`, `deed`, `deeds`,
`exploit`, `exploits`, `arcana` and `arcanum`, and the other words `class`, `also`, `otherwise`,
`acts`, `works`, `functions`, `as`, `like`, `and`, and the granted things that are no ability noun:
`feat`, `feats`, `spell`, `spells`, `skill`, `skills`, `evolution` and `evolutions`. `performance` is printed by the
Advanced Player's Guide bard archetypes ("This performance replaces inspire courage.", "These
performances replace ..."), `feats` by its Zen Archer ("These feats replace the monk's normal
bonus feats."); the other nouns name the choices of the other classes, and no sentence of the
Advanced Player's Guide pilot uses them (they are added so the next books read). A noun that names no ability ("penalty", "effect", "value", "round") stays out, and
`bonus` is a subject word only right before a granted noun (owner ruling 22 of 2026-11-24, #540:
`spell`, `feat`, `ability`, `power`, `talent`, `trick`, `hex`, `skill`, `revelation`, `arcana`,
`discovery` or `evolution`, singular or plural): "These bonus spells replace the oracle's mystery
bonus spells at these levels." and "This bonus feat replaces ..." are sentences. `choice` and
`choices` are a subject word only right after `bonus feat` or `bonus feats` ("These bonus feat
choices replace Dodge, Mobility, and Spring Attack on his bonus feat list.", Advanced Race Guide
p. 122); the sentence is bare, like every `feat` subject. "This bonus replaces the usual bonus." is
prose, and so is "These choices replace ..." or "These feat choices replace ...". A sentence also
ends after a parenthesis that closes a sentence of its own: a `.`, `!` or `?` right before the `)`,
then whitespace, when that `)` closes a `(` opened earlier in the text ("(Those marked with an
asterisk are detailed in this book.) This alters the bonus feat class ability.", Advanced Class
Guide p. 124). "(Ex) This ...", "(see below) This ..." and a `)` that closes no `(` end no
sentence. A `both` right after the verb reads as
the start of a list of two: "This ability replaces both diamond body and quivering palm." names two
features (`either ... or` is not read: no printed sentence uses it). "This ability replaces
bravery.", "This class feature also replaces bravery." and "This ability otherwise functions like and
replaces the standard witch familiar." are trade sentences; "This ability replaces bravery and
alters armor training." gives two trades. These are not: a sentence that only mentions the verb
("The bonus replaces the usual bonus."), one with another subject ("This bonus replaces ..."), a
negated one ("This ability does not replace ..."), and a comparison to a spell ("This ability
functions like alter self, except ..."; `like` or `as` must be followed by `and` before the verb).
A **bare** sentence is one whose subject names no ability noun (the list above; `feat`, `spell`,
`skill` and `evolution` are subject words that are not ability nouns, so "These bonus spells replace
..." is bare): "This replaces bravery.", "These replace the normal
attack roll bonus and AC penalty for charging." A bare sentence is a trade sentence only when it
names one of the entry's stored trades with the same op, because the pronoun may stand for
anything (the check for a bare sentence that names no trade is "Printed trade sentences without a
trade", above). So is a sentence whose verb is joined by `and` to another clause: "This movement provokes
attacks of opportunity as normal, and replaces deadly performance." counts only when `Deadly
performance` is a stored `replaces` trade; "This bonus replaces the usual bonus." and a negated
clause stay prose.

Three more readings (owner ruling 30 of 2026-11-25): the phrase ends at ", and " when what follows
holds a clause word (`that`, `which`, `who`, `also`, `modify`, `modifies`, `gain`, `gains`, `is`,
`are`, `does`, `cannot`, `must`, `grants`, `allows`) and does not start with a verb: "This ability
replaces arcane pool, and abilities that modify arcane pool also modify eldritch pool." names
`Arcane pool`, while the list "bravery, armor training, and weapon training" is not cut. A class
name right before "class ability" or "class feature", after another word, is a descriptor ("the
aspect summoner class ability" names `Aspect`). "raging song" after a name is a descriptor ("the
inspired rage raging song" names `Inspired rage`); a `raging song` that leads a name or follows a
comma, an article or a connector is the name `Raging song`.

Four more readings (the held entries of data pull request 314, #540, 2026-11-25; decision
`2026-11-25-second-clause-verbs-and-mid-phrase-asides`): a verb joined by ", and it", ", and
this", ", and he", ", and she" or ", and they" (with an optional `also`) starts a second clause
with its own verb and the subject status of the first ("This ability alters flurry of blows and ki
pool, and it replaces the bonus feat gained at 10th level." is an `alters` and a `replaces`
sentence; "and it gains" and "and it is" start none); `counts` joins the clause words ("This
ability replaces arcane pool, and counts as arcane pool for the purpose of feats, abilities, and
class features." names `Arcane pool`); a parenthesis of four words or more is an aside anywhere
in the phrase ("replaces alchemy (which also includes bombs, extracts, and mutagen) and Throw
Anything" names `Alchemy` and `Throw Anything`, and the aside states `Bombs`, `Extracts` and
`Mutagen` for a trade of the feature, as a closing one does); and "alter self" is a spell, never
the verb ("This ability functions as alter self, beast shape IV, ...", "functions like alter self,
except as noted here").

One more reading (owner ruling 40 of 2026-11-25, #540; decision
`2026-11-25-as-indicated-below-is-a-cross-reference`): a phrase that ends in "as indicated below"
is a cross-reference, like a printed "(see ...)". The reader ignores that phrase and the entry
stores no trade for it: "This ability alters hunter's bond and replaces specific ranger abilities
as indicated below." is one `alters` sentence naming `Hunter's bond`; the trades of the replaced
abilities come from the sentences of the later features. The rule works per phrase, the part after
one verb, and only at its end: "replaces bravery as indicated below at 5th level" keeps its name.

Names are compared as words, ignoring case, punctuation, hyphens, articles (and `standard`,
`normal`, `normally`; **never `bonus`**: "bonus spells" are not `Spells`), ability
tags (`(Ex)`), a plural (`s`, `es`, `ies`: `bombs`/`bomb`, `hexes`/`hex`, `mercies`/`mercy`), a
possessive word before a name ("the rogue's trapfinding" reads as `Trapfinding`), the words
`ability` and `feature` anywhere in a name and `class` before `feature` or `ability` ("the paladin's
spells class feature" reads as `Spells`, "the mutagen class ability" as `Mutagen`, "the nature sense
ability" as `Nature sense`; `Class skills` keeps both words), a spelled ordinal (`first` to
`twentieth` read as `1st` to `20th`: "the ranger's second favored enemy" is `2nd favored enemy`;
different ordinals stay different), "as well as" (read as `and`), and, on the sentence side, a
base-class name that leads an item ("the standard alchemist bomb class feature" reads as `Bombs`;
the name with the class word still matches a trade that holds it, `Witch familiar`; a class name
after an `Nth-level` word is an adjective too: "the 10th-level wizard bonus feat" matches `10th-level
bonus feat`, but never `12th-level bonus feat`) and a possessor phrase before a name (an article, at
most two words and a possessive word: "the sacred shield's holy champion ability" reads as `Holy
champion`; not across a comma, `and` or `or`). The
tolerance works on the trade names as stored: trades need no rewrite to match print. A sentence
that lists several names is covered by one trade per name, or by one trade that states the whole
phrase. Three shorthands read as one name per item: a hyphen-suspended list ("the 1st-, 2nd- and
3rd-level bonus feats" is `1st-level bonus feat`, `2nd-level bonus feat`, `3rd-level bonus feat`; each suspended item takes the tail of the next full item after it, so "the 4th-
and 14th-level vigilante talents and the 9th- and 19th-level social talents" (Serial Killer, Horror
Adventures p. 69) reads each list against its own tail), a
shared tail without the trailing hyphen ("the paladin's 3rd-level and 9th-level mercies" is
`3rd-level mercies`, `9th-level mercies`) and numbered steps after a shared head ("armor training
1, 2, 3, and 4" is `armor training 1` to `armor training 4`; "weapon training 2 and 3" likewise), so
the per-step trades `Armor training 2` and `Armor training 3` cover the sentence "armor training 2
and 3". A range of steps reads the same way: "gun training 1 to 4", "gun training 1-4" and the same
with an en dash are the steps 1, 2, 3 and 4 (a head, a rising range of at most 20 steps).

An entry without `features` (a single-power class option prints no heading and has none) takes the
trade sentences anywhere in the normal part, with the same coverage rules: each sentence is covered
by the trades of its op, and each trade appears in a sentence of its op. So a trade with no sentence
is drift, unless [a place names it](#a-place-that-names-the-trade). A sentence in an entry that stores no trade is not compared: such an entry can be a page
that collects several archetypes, whose trades their own entries store (Animal Shamans, Oathbound
Paladin), or can print a note about other options that reads like a trade ("These discoveries modify
bombs ..."). A wording that the reader
cannot read is fixed by adding the wording to the reader with a test, not by an exception list.

#### A place that names the trade

Print often describes a change and never says "This alters X". A trade without `by` needs no trade
sentence when one place outside the listed features names it (#940; it widens ruling 23). The places are:

- **A section** under a scaffold heading or a heading of a [class statistic](#class-statistics), in an
  entry with or without `features`. The heading names the trade, or a sentence under it does.
- **The opening text** before the first heading of the body, for an `alters` trade only. A body without a
  heading has none: naming an ability inside the rule itself proves nothing.

The conditions:

- "Names" is the name comparison above. In the text only a sentence that is no trade sentence counts,
  and a printed cross-reference or a comparison states nothing (ruling 16).
- The place prints no trade sentence of the trade's own op. Each place is judged alone. One exception:
  a trade on a class statistic may rest on a statistic section all the same (Herald Caller prints "4 +
  Int modifier. This alters the cleric's class skills." under `Skill Ranks per Level`).
- A `replaces` trade does not rest on a proficiency section (ruling 23).

A listed feature needs none of this: a trade whose `by` names a feature without a sentence of its op is
legal already (ruling 24), such as `{ alters = "Stunning fist", feature = "stunning-fist", by = ["stunning-fist"] }`.

| Entry | Trades that rest on a place |
|---|---|
| Hamatulatsu Master (monk) | `{ replaces = "Normal monk bonus feats", feature = "bonus-feat" }`, `{ alters = "Alignment", feature = "alignment" }` |
| Dual-Cursed Oracle | `{ replaces = "Additional class skills from her mystery", feature = "mystery", power = "class skills" }` |
| Purifier (oracle), whose Bonus Spells section is only a list | `{ alters = "Bonus spells", feature = "mystery", power = "bonus spells" }` |
| Patron Familiars (witch), in the opening text | `{ alters = "Familiar", feature = "witch-s-familiar" }`, `{ alters = "Patron spells", feature = "patron-spells" }` |
| Bloodline Familiars (bloodrager, sorcerer), in the opening text | `{ alters = "Bonus spells", feature = "bloodline", power = "bloodline spell" }`. Not "Bonus spells from her bloodline": those words stand only in the sentence "This replaces ...". |
| Crossblooded Rager (bloodrager) | `{ alters = "Bonus feats", feature = "bloodline", power = "bloodline feat" }`, `{ alters = "Bonus spells", feature = "bloodline", power = "bloodline spell" }` |
| Monk of the Seven Forms | `{ alters = "Bonus feats", feature = "bonus-feat" }` |

The feature of a trade has no second copy in the body. It is checked against the class entry's
heading anchors, and a trade warns when its printed name resolves confidently to another anchor
(see [Trades](#trades)). The warning does not fail the check, because a per-power trade or a
level-qualified name resolves by hand.

The comparison reads both sides as words: it ignores case, repeated blanks, an
end period, `*` and `[label](target)` markers, and a few entities (`&times;`). A
spell's `School` row may add the subschool and descriptors. A feat field agrees
when any `**Label:**` line in the body says the same, because a feat with a
mythic variant states the label twice. For the `replaces` and `alters` trades, an entry may
print several lines, one per traded power; the printed names of the trades with that key are the concatenation
of every line in body order, and a comma-separated line contributes one item per
part. The normal part of a feat, archetype or class option is the body before another source's version
starts: at a `**Sources:**` paragraph that is not the first block, and at a `###` heading when the
entry prints in more than one publication (`source_ids`) or has a `**Sources:**` paragraph directly
below it. The `[[sources]]` rows need no body paragraph to mark the end. See [the drift check ends
the normal part by publication](decisions/2026-11-23-drift-normal-part-ends-by-publication.md).
A value stated in only one place is not drift. See [the drift check reads creature and item statistics from stat-block rows](decisions/2026-11-23-drift-reads-creature-stats-from-stat-block-rows.md) for the stat-block rules: `cr` by value, `Type` beside a `Subtype` set, `ac` from three rows, `hp` with `~` read as `( )`, and `slot` through the closed vocabulary. The two copies are not
unified: the typed fields feed search and facets, and the body is what a reader
sees.

A `###` heading that only `source_ids` marks hides the lines below it from the comparison. If it
organizes the entry's own rules text, those lines would be skipped without notice. So `corpus-check`
prints one information line for the feats, archetypes and class options that take that branch:
`info: N entries print in more than one publication and end the drift comparison at an unmarked
### heading ...`. It gives the count and the first five ids in id order, then "and N more". It is
not a warning and never fails the run; it exists so that the list cannot grow unnoticed. When an
entry joins the list, read its heading.

## Class-option powers

### Import rows

The retired upstream import wrote a class feature as a bold name paragraph followed by bold-label
rows. The corpus prints feature prose instead (#779). In format 4, `corpus-check` fails on an import
row in every `archetype`, `class_option` and `class` entry, and in the 34 `rule` entries that are
shaped like class features (17 `ref/ability/*` lists, the 11 Core Rulebook class chapters and
the 6 medium spirits; the ids are `FEATURE_RULES` in `crates/corpus/src/check_powers.rs`). Only
top-level paragraphs are read. The import rows are:

- an effect row (`Passive`, `Ability`, `Standard`, `Move`, `Swift`, `Immediate`, `Free`,
  `Full-round`, `Benefit`), its aliases (`Fullround`, `Passive Ability`, `Standard Action`), a
  numbered label such as `Ability2`, and `Action`;
- `Gained`, `Usage`, `Replaces`, `Alters`, `Replace`, `Alter`, `Modifies`;
- `Flavor`, `Choice`, `Info`, `Prereq`;
- a level row (`**At 8th Level:**`), a bold lead (`**At 8th level,**`) and a plain
  `At 8th level: ...` upgrade;
- `Gained class skills`, `Lost class skills` and `Details`;
- `Spells` and `Cantrips`, in class options only, because classes and archetypes print these labels.

The label is read in every spelling: with the colon inside or outside the bold text
(`**Usage:**`, `**Usage**:`), without a colon when text follows (`**Usage** 1/day`), in any case,
and inside emphasis (`_**Usage:** 1/day_`). A paragraph of bold text alone without a colon is a
subhead, not a row: bardic masterpieces print **Action** that way.

Write upgrade sentences as ordinary prose. Other bold labels are printed text and stay valid, such
as `**Special:**`, `**Prerequisite:**`, `**Element:**`, `**Deities:**` and `**Replacement Power:**`.

The one allowance is `Details` in a class option without `features`: the companions, bardic
masterpieces, ranger traps and Hellknight orders were left out of the rewrite (ruling Q2 on #540).
See [import rows are errors](decisions/2026-12-22-import-rows-are-errors.md).

### Power layout

This section applies to formats 1 to 3 only. Format 4 rejects these rows (see "Import rows"), so
the check below does not run there.

A class-option power (a school power, revelation, hex, curse, spirit ability or domain power)
is a bold name paragraph followed by labeled rows. The decision
[`2026-11-20-class-option-power-layout`](decisions/2026-11-20-class-option-power-layout.md)
fixes one canonical order for the rows, so that the app can show the power as printed prose
without reordering anything:

```markdown
**Resistance (Ex)**

**Gained:** At 1st Level

**Passive:** You gain resistance 5 to an energy type of your choice.

**At 11th level,** this resistance increases to 10.
```

The order is: the name (one bold span, no colon); an optional `Gained` row (`At Nth Level`); an
optional `Flavor` row; an optional `Choice` row and an optional `Info` row, in either order; the
effect: one effect row (`Passive`, `Ability`, `Standard`, `Move`, `Swift`, `Immediate`, `Free`,
`Full-round` or `Benefit`), or two, a `Passive` or `Ability` row and an action row (`Standard`,
`Move`, `Swift`, `Immediate`, `Free` or `Full-round`) in print's order, each with its continuation,
as unlabeled paragraphs directly after the row; an optional `Usage` row; the upgrades, one line per level, each
`**At Nth level,** sentence` in strictly ascending level and above `Gained`; an optional `Prereq`
row, then an optional `Replaces` row; every other row in its source order, where unlabeled
paragraphs directly after a `Special` row continue its note. Every row has content. A legacy label
(`Action`, `Fullround`, `Passive Ability`, `Standard Action`, a numbered label such as `Ability2`, or
`At Nth Level:`) and a plain-text upgrade (`At 8th level: ...`) are not canonical. A block that is a
section label and not a power (`Base Evolutions`, `Bonus Spells`, `Discipline Powers`, `Domain
Spells`, `Patron Spells`, `Replacement Domain Spells`) is never a candidate. The text and the order
are the only change from the old import: the files keep the same syntax, so this is not a corpus
format change. The decision
[`2026-11-21-class-option-power-owner-cases`](decisions/2026-11-21-class-option-power-owner-cases.md)
holds the rules for the two effect rows, `Special`, `Choice` and `Info`, and the section labels.

Below format 4, `corpus-check` runs the shared classifier and validator
(`cast_iron_schema::power`) on every entry of kind `class_option`. A *candidate* is a name
directly followed by a row, a lead or a legacy upgrade, with a power marker in the run that
extends to the next boundary or name. A boundary is a heading, list, table, quote, stat block,
entry link or styled paragraph (`statline` or `indented`). Each candidate that fails
validation is reported as an **error** with its path and line, the entry id, the power name and
every reason:

```text
error: entries/hex/evil-eye.md:15: [powers] entry `ref/hex/evil-eye`: the power `Evil Eye (Su)` is not in the canonical form: `Flavor` is out of order [out-of-order]; the legacy label `At 8th Level:` [legacy-label]
```

A last line counts the failing powers and the entries that hold a power. That line is a **warning**
and stays informational. The rule has been an error since the pin of corpus v0.1.35
(phynics/cast-iron-data#88, phynics/cast-iron#557).

### Class-option residue

The retired upstream import left eight defects in class-option entries. The corpus repository fixed
them (phynics/cast-iron-data#95), and `corpus-check` now fails when one comes back. Each is an error
that names the path, line, entry id and defect slug:

| Slug | What it is |
|---|---|
| `skill-code` | A `Gained class skills:` or `Lost class skills:` value that is an upstream skill code (`kd`, `stl`, `perf\|dance`) |
| `spell-no-level` | A `Spells:` row that does not end in its granted level, such as `(3rd)` |
| `spell-order` | A run of `Spells:` and `Cantrips:` rows whose stated levels are not ascending |
| `key-tilde` | A `**Key:** ~` row: the import's line-break marker |
| `misplaced-title` | A `Title:` row directly after a `Details:` row |
| `bonus-feats-glue` | A `Details:` row followed by a `Title:` row whose feat links have no separator |
| `import-key` | An `Id:`, `From:` or `Save: domain` row |
| `glued-modifier` | A `Usage:` row such as `Charisma3 modifier times/day` |

Only top-level paragraphs of `class_option` entries are scanned. A literal `~` inside prose and a
numbered effect label such as `Ability2` are not residue guards: the first is report-only in the
corpus survey, and the import-row rule reports the second.

## Formatting

`corpus-fmt <dir>` rewrites every file into its one canonical form, and
`corpus-fmt <dir> --check` lists the files that are not canonical. For each file
the check prints the first line that differs, as `path:line: expected X, found
Y`, and fails. The rule is `write(read(file)) == file`.

The reader accepts some spellings that the writer never produces. `fmt`
normalizes them:

| You wrote | `fmt` writes |
|---|---|
| `\| a  \|  b \|` (blanks around a table cell) | `\|a\|b\|` |
| `2.`, `3.` list numbers | `1.` |
| two or more blank lines between blocks | one |
| text on one very long line | wrapped at about 100 columns |
| `*emphasis*` at the top level | `_emphasis_` |
| no newline at the end of the file | one newline |
| a link to a heading that has no `{#anchor}` | the heading gets `{#its-key}` |
| blanks at the end of a line | none |

A TOML file (`corpus.toml`, `publications.toml`, `option-groups.toml`, `books.toml`, `legal.toml`,
`exclusions.toml`, `history.toml`, `aliases.toml`) is read and written back by
the tool, so a comment in it does not survive `fmt` and fails `--check`.

## Contributor kit

`corpus-kit/` holds what the data repository needs to accept edits from people
who do not build Cast Iron. It is copied into `cast-iron-data`.

- `README.md`: the three rules and one recipe for each common edit (fix a typo,
  fix a link, split a paragraph, add a table row, change a stat value, add an
  entry).
- `examples/`: one annotated, valid example file per entry kind. A test reads
  every example, requires it to be canonical once its comments are removed, and
  checks the set as one corpus.
- `.github/workflows/corpus.yml`: builds `cast-iron-corpus` at a pinned Cast Iron
  revision, then runs `check .` and `fmt --check .`.
- `.github/pull_request_template.md`: the checklist for a data pull request.

The `cast-iron-corpus` binary (`cargo install --git ... cast-iron-corpus`) has
five commands: `check [DIR] [--drift-report FILE]`, `fmt [--check] [DIR]`,
`migrate [DIR]`, `migrate-trades [DIR] [--review FILE]`, and `migrate-layout [DIR]`. It depends only on the
corpus and schema crates. The same code runs behind `cargo xtask corpus-check`,
`corpus-fmt`, `corpus-migrate`, `corpus-migrate-trades`, and `corpus-migrate-layout`.

## Determinism

The writer is deterministic: the same `RuleEntry` gives byte-identical text. It uses a
fixed key order, fixed block separation, no timestamps, and no hash-map iteration, so
`fmt` rewrites a file to the same bytes every time.


### Per-publication legal basis

`legal.toml` may include `[[publication_licenses]]` rows with a publication id, exact title, and license references. These rows record reviewed exceptions to the legacy OGL default and are additive for older readers. A publication without a row remains OGL-based. Paizo blog text used under the Community Use Policy must name `legal#community-use`; when a publication also contains OGL material, it must name both. OGL-based publications still require their exact Section 15 notice or a reviewed `notice_pending` record. The compiler checks row uniqueness, title and publication references, and license references.

## Deity and template filters

A `deity` and a `template` entry have no typed fields. The compiler reads the list filters from the
labelled rows of the body (#673):

| Filter | Kind | Row | Accepted value |
|---|---|---|---|
| `deity_alignment` | deity | `Alignment` | `LG`, `NG`, `CG`, `LN`, `N`, `CN`, `LE`, `NE`, `CE` |
| `domain` | deity | `Domains` | A comma list of the 35 domains of the game |
| `pantheon` | deity | `Pantheon` | One name, without a comma or semicolon |
| `template_type` | template | `Acquired`, `Inherited`, `Simple` | `present` |
| `template_cr` | template | `Challenge rating` | Signed changes: `+1`, `+0 or +1`, `+1, +2, or +3`, `+1 to +3`; or `Varies` |

A template is under each change that it prints, and under every change of a range. A remark in
parentheses does not count. A CR without a sign is no change, so its template is under `Varies`. The
index also holds the printed text of the row, which the list shows.

A value outside this table is listed in `generated/reports/refused-rows.tsv`; the entry keeps its
text and the filter does not find it.

`cargo xtask corpus-migrate-family-kinds <dir>` sets the two kinds on an older corpus. In
`entries/faith/` it converts a `rule` that prints `Alignment`, `Pantheon`, `Areas of Concern` and
`Favored Weapon`; in `entries/template/`, one that prints `Challenge rating` and `Acquired`,
`Inherited` or `Simple`. It changes the `kind` line only and lists the entries it leaves out.
