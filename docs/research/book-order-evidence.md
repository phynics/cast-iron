# Printed book order evidence

> **Retired import.** The evidence below still governs the curated books in the corpus (`books.toml` before corpus format 3, `books/<publication-id>.toml` from it). The `book-order.toml` and upstream order file it names belonged to the retired import (git tag `psrd-last-buildable`) and no longer exist on `main`.

> **Placement scripts.** The nested placement of the first books was written by one script for each book (`scripts/*-nested.py`) and `scripts/printed-chapter-groups.py`. They edited `books.toml`, which corpus format 3 replaced, so they were deleted. Commit `fa821442` is the last one that has them. Their results are in the corpus.

This record distinguishes publisher evidence from the order present in the PSRD dataset. A rule-tree sequence is useful for grouping records, but does not establish printed chapter order. Only chapter titles, first pages, and order are recorded here; no book artwork or PDF text is reproduced.

## Core Rulebook

Paizo's [Pathfinder Roleplaying Game Preview #1](https://cdn.paizo.com/blog/pathfinder-roleplaying-game-preview-1), dated May 13, 2009, links a contents PDF. The printed contents page of the Core Rulebook was also checked in this review. Both give the same main chapter sequence. They differ on one first page: the preview contents put Combat at p. 176, the printed contents page puts it at p. 178. The table follows the printed page. No PDF or artwork is included in Cast Iron.

| Chapter | Title | First page |
|---|---|---|
| 1 | Getting Started | 8 |
| 2 | Races | 20 |
| 3 | Classes | 30 |
| 4 | Skills | 86 |
| 5 | Feats | 112 |
| 6 | Equipment | 140 |
| 7 | Additional Rules | 166 |
| 8 | Combat | 178 |
| 9 | Magic | 206 |
| 10 | Spells | 224 |
| 11 | Prestige Classes | 374 |
| 12 | Gamemastering | 396 |
| 13 | Environment | 410 |
| 14 | Creating NPCs | 448 |
| 15 | Magic Items | 458 |

The printed contents page lists the appendices Special Abilities (554), Conditions (565), Inspiring Reading (568), and Game Aids (569), followed by the license, character sheet, and index.

`books.toml` now has the 15 printed chapters followed by two appendix groups, Special Abilities and Conditions. The upstream `Glossary` aggregate holds only links to those two appendices, so it opens the Special Abilities group instead of standing as a chapter of its own. Printed Appendix 3 Inspiring Reading (568) and Appendix 4 Game Aids (569) have no corpus entries, so they have no group.

Appendix boundaries (corpus v0.1.24, checked against print, where the PDF page number equals the printed number): Special Abilities runs pp. 554 to 565 and Conditions runs pp. 565 to 568. Both appendices share p. 565, and the Inspiring Reading heading follows the last condition lower on p. 568. A rule is placed by its page, with two exceptions at the shared pages. A rule on p. 565 goes to Special Abilities when its text ends above the Conditions heading, and to Conditions when it starts below it. A rule on p. 568 goes to Conditions, because Inspiring Reading has no entries. This puts Sickened Conditions (p. 568) in Conditions, so no rule needs a group of its own. Spell Resistance, When Spell Resistance Applies and Successful Spell Resistance print on pp. 564 to 565 and sit in Special Abilities. The last two recorded pp. 566 and 567; both now record p. 565. Counting the 169 rules that moved from the catch-all into printed chapters by page: Getting Started 44, Environment 23, Combat 23, Magic Items 17, Magic 16, Gamemastering 11, Creating NPCs 10, Prestige Classes 9, Additional Rules 4, Classes 2, Special Abilities 6, Conditions 4.

Main chapter order and nested placement are verified against the printed Core Rulebook. Each entry sits in its printed chapter and section, and the tree follows the printed page order: Races runs Dwarves, Elves, Gnomes, Half-Elves, Half-Orcs, Halflings, Humans (pp. 21-27); the Prestige Classes introduction opens Chapter 11 (p. 374), not Classes; the Creating NPCs introduction opens Chapter 14 (p. 448), not Gamemastering; the Magic and Spellcasting introduction opens Chapter 9 (p. 206); and the spell descriptions follow the alphabetical order stated on p. 224 (pp. 239-371). Entries that share a printed page keep the dataset order inside that page.

## Advanced Player's Guide

The printed contents page of the Advanced Player's Guide was checked in this review. It verifies the following main chapter sequence.

| Chapter | Title | First page |
|---|---|---|
| Introduction | Introduction | 4 |
| 1 | Races | 6 |
| 2 | Classes | 24 |
| 3 | Feats | 148 |
| 4 | Equipment | 174 |
| 5 | Spells | 188 |
| 6 | Prestige Classes | 258 |
| 7 | Magic Items | 280 |
| 8 | New Rules | 318 |

The dataset split of the printed Classes chapter is kept as two sub-groups, Base Classes and Core Classes, inside the top-level Classes chapter. Main chapter order and titles are verified. Nested placement is also verified against the printed section headings and page order: Races opens with Racial Attitudes (p. 8), Racial Traits (p. 8), and Racial Favored Classes (p. 8), then Dwarves (p. 10), Elves (p. 12), Gnomes (p. 14), Half-Elves (p. 16), Half-Orcs (p. 18), Halflings (p. 20), and Humans (p. 22). Base Classes (p. 26) holds Alchemist (p. 26), Cavalier (p. 32), Inquisitor (p. 38), Oracle (p. 42), Summoner (p. 54), and Witch (p. 65). Core Classes (p. 72) holds Barbarian (p. 74), Bard (p. 80), Cleric (p. 86), Druid (p. 98), Fighter (p. 104), Monk (p. 110), Paladin (p. 116), Antipaladin (p. 118), Ranger (p. 124), Rogue (p. 130), Sorcerer (p. 136), and Wizard (p. 142). Each class option sits under its class: Discoveries (pp. 28-32), Cavalier Orders (p. 34), Judgments (p. 39), Curses (pp. 43-44), Mysteries (p. 45), Eidolons (p. 58), Evolutions (p. 60), Hexes (pp. 66-69), Patron Spells (p. 70), Rage Powers (p. 74), Domains (pp. 86-96), Animal Shamans (pp. 102-103), Rogue Talents (pp. 130-132), Bloodlines (pp. 136-141), and Arcane Schools (pp. 142-146).

The remaining chapters follow the printed sections: Feats (Types of Feats and Feat Descriptions, p. 150), Equipment (Weapons p. 176, Armor p. 179, Goods and Services p. 181), Spells (Spell Lists p. 190, Spell Descriptions p. 200), Prestige Classes (p. 258), Magic Items (Armor p. 283, Weapons p. 286, Rings p. 292, Rods p. 294, Staves p. 296, Wondrous Items p. 300, Cursed Items p. 310, Minor Artifacts p. 313, Major Artifacts p. 316), and New Rules (Combat Maneuvers p. 320, Hero Points p. 322, Traits p. 326). The residual `New entries (page order)` chapter keeps 52 entries whose Advanced Player's Guide attribution is a secondary source and which have no APG section: 37 class entries whose APG text is the shared Archetypes section at p. 72, 7 race entries with their racial-trait children, 6 cross-book rule hubs, and 2 sidekick hubs. They are not placed by guess. The printed Traits section (p. 326) links to the cross-book Filling Out the Details hub, which has no printed APG heading. The entry set is unchanged.

## Advanced Race Guide

The printed contents page of the Advanced Race Guide was checked in this review. It verifies the following main chapter sequence.

| Chapter | Title | First page |
|---|---|---|
| Introduction | Introduction | 4 |
| 1 | Core Races | 6 |
| 2 | Featured Races | 80 |
| 3 | Uncommon Races | 180 |
| 4 | Race Builder | 212 |
| Appendix 1 | Age | 248 |
| Appendix 2 | Height and Weight | 250 |
| Appendix 3 | Spells | 251 |

`books.toml` splits the dataset's combined Age, Height & Weight chapter into the two printed appendices, Age and Height and Weight. Printed Appendix 3 Spells (251) has no corpus entries, so it has no group.

Main chapter order and nested placement are verified against the printed Advanced Race Guide. Each entry in the curated chapters sits in its printed chapter and section, and the tree follows the printed page order: the Core Races run Dwarves, Elves, Gnomes, Half-Elves, Half-Orcs, Halflings, Humans (pp. 10-79); each race keeps Alternate Racial Traits before its Racial Archetypes and New Racial Rules, whose Equipment, Feats, Magic Items, and Spells subsections follow print (for example Catfolk pp. 91-95); and the Race Builder keeps the racial-quality and racial-trait descriptions inside Step 2 (p. 215) and Step 3 (p. 220). Entries that share a printed page keep the dataset order inside that page.

The residual `New entries (page order)` group now holds 176 entries. The 177 ARG-primary entries that print places in a known section moved there:

- 43 Race Builder rules: Step 2 qualities (pp. 215-219) and Step 3 trait categories (pp. 220-239), including the three poison stat blocks under Standard Offensive Traits (p. 232).
- 82 per-race Racial Archetypes and bloodline entries, including Treesinger's plant companions (p. 26), Bramble Brewer's new discovery (p. 44), the Kitsune Trickster rogue talents (p. 193), and Shadow Caller's evolutions (pp. 110-111).
- 17 rogue-talent and discovery sections that print before New Racial Rules: Catfolk Rogue Talents (p. 92), and the Goblin, Grippli, Ratfolk, and Svirfneblin Discoveries (pp. 116, 191, 153, 205).
- 35 equipment, feat, magic item, and spell entries under New Racial Rules (pp. 36-211). Variant records nest under the base entry that print already places, for example Fetters (common) under Fetters and Mass Binding Earth under Binding Earth, Mass.

The 176 residual entries keep their position for reasons outside the printed section order:

- 96 multi-source race records: the 29 `ref/race/*` hubs and their 67 racial-trait children. The carried race entry already carries the printed race section, so moving these would duplicate it.
- 32 cross-book class hubs and class rule hubs.
- 35 secondary-source items: 23 figurines of wondrous power, 5 horseshoes of crushing blows, 2 riding geckos, 2 underwater crossbows, cruel, deadly, and furyborn. Their first source is Ultimate Equipment, the Core Rulebook, or Ranged Tactics Toolbox.
- 3 race rule hubs that duplicate a placed race entry (Drow, Duergar, Ratfolk) and 2 chapter intro records that duplicate a placed chapter entry (The Core Races, Less-Common Races).
- Qinggong Monk (secondary source), Dire Rat (Bestiary), and 4 cross-book rule fragments: Races, Basics, Gamemastery, and the Shadow template. The Dhampir and Tengu subtype fragments also stay here; the printed race entries link to them (pp. 97 and 163).

The variant records and race hubs are duplicate candidates for a later pass; this check places them and does not merge them.

## Bestiary

The printed contents page of the Bestiary was checked in this review. It verifies the following sequence.

| Chapter | Title | First page |
|---|---|---|
| Introduction | Introduction | 5 |
| — | Monsters A to Z | 7 |
| Appendix 1 | Monster Creation | 290 |
| Appendix 2 | Monster Advancement | 294 |
| Appendix 3 | Glossary | 297 |
| Appendix 4 | Monsters as PCs | 314 |
| Appendix 5 | Monster Feats | 315 |
| Appendix 6 | Monster Cohorts | 316 |
| Appendix 7 | Animal Companions | 316 |
| Appendix 8 | Monsters by Type | 317 |
| Appendix 9 | Monsters by CR | 318 |
| Appendix 10 | Monsters by Terrain | 319 |
| Appendix 11 | Variant Monster Index | 321 |
| Appendix 12 | Ability Index | 322 |
| Appendix 13 | Monster Roles | 323 |
| Appendix 14 | Encounter Tables | 324 |

`books.toml` follows this sequence: Monsters A to Z, then the appendices. Universal Monster Rules, whose rules sit inside the printed Monsters A to Z section, is kept as a separate dataset appendix after it. The printed Appendices 4 and 6 are separate top-level groups, Monsters as PCs and Monster Cohorts; the dataset's Miscellaneous Monster Rules aggregate opens Monsters as PCs. The dataset's Creature Types appendix uses the printed Appendix 8 title, Monsters by Type. Printed Appendix 3 Glossary (297), Appendix 7 Animal Companions (316), and Appendices 9-12 (Monsters by CR, Monsters by Terrain, Variant Monster Index, Ability Index) have no corpus entries, so they have no groups.

Main chapter order and nested placement are verified against the printed Bestiary. Inside Monsters A to Z, each printed family heading holds its own monsters in page order: Angel (p. 9; astral deva p. 10, planetar p. 11, solar p. 12), Archon (p. 18), Azata (p. 23), Demon (p. 56), Devil (p. 71), Dragon (p. 90; chromatic black p. 92, blue p. 94, green p. 96, red p. 98, white p. 100; metallic brass p. 102, bronze p. 104, copper p. 106, gold p. 108, silver p. 110), Elemental (stat blocks pp. 120-127), Familiar (p. 131), Golem with the Shield Guardian subsection (p. 158), and Lycanthrope (p. 197). Each template heading keeps its example creatures: Ghost (p. 144), Half-Celestial (p. 169), Half-Dragon and Dracolisk (p. 170), Half-Fiend (p. 171), Lich (p. 188), Skeleton (p. 250), Skeletal Champion (p. 252), Vampire (p. 270), and Zombie (p. 288).

The appendices hold their printed sections. The Introduction keeps the Monster Rules and Stat Block text (p. 5). Monster Creation keeps its steps (pp. 290-293). Monster Advancement keeps the simple templates and the class-level steps (pp. 294-297). The Glossary creature types and subtypes sit under Monsters by Type (pp. 306-310; the group title is the printed Appendix 8 title, p. 317). Monster Feats keeps Damage Die Adjustments (pp. 314-316). The encounter tables keep their printed regions (pp. 324-327). Animal companion stat blocks, diseases, poisons, and variant stat blocks sit inside the monster that prints them. The alphabetical order follows the printed pages; entries that share a printed page keep the dataset order.

Four entries remain in the residual `New entries (page order)` chapter because their Bestiary attribution is a cross-book hub or a split of another book's entry, not a printed Bestiary section: Gamemastery, Rare Races, Slimes, Molds, and Fungi, and a skaveling affliction from Bestiary 2.

## Bestiary 2

The printed contents page of Bestiary 2 was checked in this review. It verifies the following sequence.

| Chapter | Title | First page |
|---|---|---|
| Introduction | Introduction | 5 |
| — | Monsters A to Z | 7 |
| Appendices 1-13 | Appendices | 292-318 |

The dataset's Bestiary 2 monster entries sit in the top-level group with the printed title Monsters A to Z; the printed introduction and appendices have no curated group. Main chapter order and nested placement are verified against the printed Bestiary 2. Inside Monsters A to Z, each printed family heading holds its own monsters in page order: Aeon (p. 8; akhana p. 9, bythos p. 10, paracletus p. 11, pleroma pp. 12-13, theletos p. 14), Agathion (p. 15; avoral p. 16, cetaceal p. 17, draconal pp. 18-19, leonal p. 20, silvanshee p. 21, vulpinal p. 22), Daemon (p. 62), Gremlin (p. 141), Inevitable (p. 161), Nightshade (p. 199), Protean (p. 213), and Qlippoth (p. 218). The primal dragons keep the printed colour headings: Dragon, Primal (p. 92), with brine p. 94, cloud p. 96, crystal p. 98, magma p. 100, and umbral p. 102, each holding its base stat block and age variants. The ice (p. 114), lightning (p. 116), magma (p. 118), and mud (p. 120) elementals keep their size variants, and each golem (pp. 134-139) keeps its Construction section.

From corpus v0.1.25 (data #90), the 28 Universal Monster Rules that the printed Bestiary 2 carries sit in a `Universal Monster Rules` chapter between Monsters A to Z and the catch-all, from the printed pages 294 to 303. They are the `ref/carried/bestiary/rules/universal-monster-rules/*` entries; Lycanthropic Empathy (p. 298), which the book already placed through `ref/umr/lycanthropic-empathy`, sits among them, so the chapter has 29 direct rows. The chapter no longer lives in the residual `New entries (page order)` chapter, which now holds 36 entries. The rest of the appendices still have no curated group.

The printed template entries keep their rules and example stat block together: Ogrekin (p. 204), Petitioner (p. 208), Ravener (p. 230), Worm That Walks (p. 286), and Zombie, Juju (p. 291). Dataset splits sit inside the entry that prints them: animal companion stat blocks (for example Allosaurus p. 90, Hippopotamus p. 157, Arsinoitherium p. 186, Baboon p. 212, Stingray p. 232, and Giant Snapping Turtle p. 273), the giant dragonfly nymph (p. 105), the Merrow stat blocks (p. 189), the werebear, wereboar, and weretiger forms (pp. 181-183), the Spriggan size variants (p. 257), and the duplicate stat blocks. The Merrow and lycanthrope headings are synthesized because the dataset has no heading entry for them. Monsters A to Z follows the printed pages; entries that share a printed page keep the dataset order.

Entries whose printed home is an appendix or another book remain in the residual `New entries (page order)` chapter because this book tree has no appendix chapters: the simple templates Entropic and Resolute (pp. 292-293), Monster Creation Step 2 (p. 293), the Nightshade subtype (p. 308), the cross-book creature subtypes, the carried Bestiary universal monster rules, and the Elemental family entry. Appendix coverage remains incomplete.

Two appendix chapters now make the previously unlinked rules reachable: Universal Monster Rules holds Lycanthropic Empathy (p. 298) with its format split, and Monster Subtypes holds the grippli subtype (p. 307).

## Bestiary 3

The printed contents page of Bestiary 3 was checked in this review. It verifies the following sequence.

| Chapter | Title | First page |
|---|---|---|
| Introduction | Introduction | 5 |
| — | Monsters A to Z | 7 |
| Appendix 1 | Monster Creation | 290 |
| Appendix 2 | Monster Advancement | 290 |
| Appendix 3 | Glossary | 292 |
| Appendix 4 | Monsters as PCs | 308 |
| Appendix 5 | Monster Feats | 308 |
| Appendix 6 | Monster Cohorts | 310 |
| Appendix 7 | Animal Companions | 310 |
| Appendix 8 | Monsters by Type | 312 |
| Appendix 9 | Monsters by CR | 313 |
| Appendix 10 | Monsters by Terrain | 314 |
| Appendix 11 | Variant Monster Index | 317 |
| Appendix 12 | Ability Index | 317 |
| Appendix 13 | Monster Roles | 318 |

`books.toml` follows this sequence: Monsters A to Z, then the appendices that have corpus entries. Universal Monster Rules holds the printed Appendix 3 Glossary rules (pp. 292-301). Animal Companions holds the stat blocks from the printed Appendix 7 (pp. 310-312). Monsters by Type uses the printed Appendix 8 title (p. 312) and holds the creature subtype descriptions that print in the Appendix 3 Glossary (pp. 303-308). The printed Appendices 1, 2, 4, 5, 6 and 9-13 have no Bestiary 3 entries in the corpus, so they have no groups.

Main chapter order and nested placement are verified against the printed Bestiary 3. The set of placed entries is unchanged at 465. Inside Monsters A to Z, each printed family heading holds its own monsters in page order: Asura (p. 20; adhukait p. 22, aghasura p. 23, asurendra pp. 24-25, tripurasura p. 26, upasunda p. 27), Behemoth (p. 36), Clockwork (p. 53), Demodand (p. 68), Div (p. 82), Dragon (Imperial) (p. 92; forest pp. 94-95, sea pp. 96-97, sky pp. 98-99, sovereign pp. 100-101, underworld pp. 102-103), Kami (p. 159), Kyton with the Kyton Demagogues sidebar (p. 170), Leshy (p. 176), Linnorm (p. 181), Oni (p. 205), Rakshasa (p. 224), Sphinx (p. 250), and Thriae (p. 263). The six additional familiars sit under the printed Familiar heading (pp. 112-113). Each template heading keeps its example creature: Animal Lord (pp. 14-15), Fey Creature (pp. 116-117), Foo Creature with Foo Dog and Foo Lion (pp. 120-121), Graveknight (pp. 138-139), Penanggalen (pp. 216-217), and Jiang-Shi (pp. 277-279).

Construction subsections sit inside their construct entries: caryatid column (p. 46), clockwork goliath, leviathan, servant, soldier and spy (pp. 54-58), bone, brass, cannon and fossil golems (pp. 133-136), graven guardian (pp. 140-141), taotieh (p. 260), terra-cotta soldier (p. 262), tophet (p. 271), and tupilaq (p. 275). Each leshy keeps its Growing a Leshy subsection (pp. 177-180). Dataset splits sit inside the entry that prints them: monster abilities (asurendra p. 24, cerberi p. 51, pairaka p. 88, giant crab and ogre spiders p. 254, wolf-in-sheep's-clothing p. 285), marsupial stat blocks (p. 191), and the Ratfolk race text (p. 231). The universal monster rules keep their splits, and the creature subtypes sit under Monsters by Type. The alphabetical order follows the printed pages; entries that share a printed page keep the dataset order.

## Bestiary 4

The printed contents page of Bestiary 4 was checked in this review. It verifies the following sequence.

| Chapter | Title | First page |
|---|---|---|
| Introduction | Introduction | 5 |
| — | Monsters A to Z | 7 |
| Appendices 1-13 | Appendices | 288-316 |
| Appendix 14 | Advanced Awards | 318 |
| Appendix 15 | Mythic Creatures | 318 |

The dataset's Bestiary 4 monster entries sit in the top-level group with the printed title Monsters A to Z; the printed introduction and appendices have no curated group. Main chapter order and nested placement are verified against the printed Bestiary 4. Inside Monsters A to Z, each printed family heading holds its own monsters in page order: Beheaded (p. 17), Colossus (p. 35; flesh p. 35, iron p. 36, stone p. 37), Demon Lord (p. 45; Dagon p. 46, Kostchtchie p. 48, Pazuzu p. 50), Empyreal Lord (p. 87; Cernunnos p. 88, Korada p. 90, Vildeis p. 92), Fleshwarp (p. 101), Formian (p. 108), Great Old One (p. 135), Kaiju (p. 165), Lurking Ray (p. 186), and Psychopomp (p. 217). The outer dragons keep the printed headings: Dragon, Outer (p. 64), then Lunar (p. 66), Solar (p. 68), Time (p. 70), Void (p. 72), and Vortex (p. 74), each holding its base stat block and Young, Adult, and Ancient variants in page order. The Familiars heading (p. 96), the three lycanthrope headings (Werebat p. 188, Werecrocodile p. 189, Wereshark p. 190), and Phantom Armor (p. 213) are synthesized because the dataset has no heading entry for them. Rukh (p. 228) and Seps (p. 237) keep their juvenile stat blocks.

Each printed template entry keeps its rules and example stat block together: Broken Soul (p. 24), Colour-Blighted (p. 39, under Colour Out of Space), Devilbound (p. 56), Divine Guardian (p. 60), Ectoplasmic (p. 83), Fungal Creature (p. 116), Mummified Creature (p. 197), Nightmare Creature (p. 204), Shadow and Shadow Lord (p. 238), Nosferatu (p. 267), Pod-Spawned (p. 20, under Bodythief), and Zombie Lord (p. 286). Constructs keep their Construction sections: clockwork dragon (p. 31), clockwork mage (p. 32), clockwork steed (p. 33), and the three colossi (pp. 35-37). Dataset splits sit inside the entry that prints them: the Scepter of Shibaxet under Pazuzu (p. 51), Cicatrix under Vildeis (p. 93), tetanus under the junk golem (p. 132), the Greater Host Devil under Devil, Host (p. 53), the duplicate solar, time, void, and vortex dragon stat blocks, the duplicate shadow roper, and the afflictions, diseases, and poisons that print inside their monster entries. Monsters A to Z follows the printed pages; entries that share a printed page keep the dataset order. The placed Bestiary 4 entry set is unchanged at 434 ids.

Entries whose printed home is an appendix or another book remain in the residual `New entries (page order)` chapter because this book tree has no appendix chapters: Appendix 7 animal companions (p. 311), Appendix 8 creature subtypes (p. 312), the cross-book Void domain and Rare Races hub, and the cross-book Hellbound Creature template. Appendix coverage remains incomplete.

The printed Appendix 3 Universal Monster Rules now has its own chapter (pp. 290-301). It holds all 18 printed rules and their format splits in page order.

## Game Mastery Guide

The printed contents page of the Game Mastery Guide was checked in this review. It lists the following chapters.

| Chapter | Title | First page |
|---|---|---|
| Introduction | Introduction | 4 |
| 1 | Getting Started | 6 |
| 2 | Running a Game | 22 |
| 3 | Player Characters | 56 |
| 4 | Nonplayer Characters | 78 |
| 5 | Rewards | 100 |
| 6 | Creating a World | 138 |
| 7 | Adventures | 170 |
| 8 | Advanced Topics | 228 |
| 9 | NPC Gallery | 252 |
| Appendix | Appendix | 310 |

`books.toml` now uses these printed chapters, in printed order: Introduction, Getting Started, Running a Game, Player Characters, Nonplayer Characters, Rewards, Creating a World, Adventures, Advanced Topics, and NPC Gallery. Each chapter node opens its printed chapter entry, and each chapter holds its printed section headings in printed page order. The printed Appendix (310) has no corpus entries, so it has no group.

Main chapter order and nested placement are verified against the printed Game Mastery Guide. Getting Started runs Duties of a GM (p. 8), Tone and Maturity (p. 10), The GM as Host (p. 12), Rules of the House (p. 14), Preparing to Run a Game (p. 16), and Creating a Campaign Guide (p. 20). Running a Game runs How to Run a Game (p. 24), The Art of GMing (p. 28), The Science of GMing (p. 34), GM Considerations (p. 46), and Tools for Game Masters (p. 52). Player Characters runs Starting Characters (p. 58), New Players (p. 63), The Life of a Party (p. 64), and Player Interactions (p. 70). Nonplayer Characters runs Cast of Characters (p. 80), Making NPCs Unique (p. 84), Life of the NPC (p. 86), NPC Boons (p. 88), Villains (p. 90), and NPC Creator's Toolbox (p. 94). Rewards runs The Role of Rewards (p. 102), Starting Treasure (p. 108), What is a Reward? (p. 110), PCs Controlling Rewards (p. 114), and Random Item Generators (p. 118). Creating a World runs World Building (p. 140), Detailing Your World (p. 142), Geography (p. 146), Cultural Considerations (p. 148), The Primitive Society (p. 150), The Feudal Society (p. 152), The Rural/Agrarian Society (p. 154), The Cosmopolitan Society (p. 156), Other Societies (p. 158), Technology (p. 160), Time (p. 162), The Cosmos (p. 164), The Planes (p. 166), and Parallel Worlds (p. 168). Adventures runs Elements of Adventure (p. 172), Dungeons (p. 174), Planar (p. 184), Taverns (p. 198), Urban (p. 202), Water (p. 214), and Wilderness (p. 220). Advanced Topics runs Customizing Your Game (p. 230), Chases (p. 232), Disasters (p. 234), Drugs and Addiction (p. 236), Fortune-Telling (p. 238), Gambling and Games of Chance (p. 240), Haunts (p. 242), Hazards (p. 244), Mysteries and Investigations (p. 246), Puzzles and Riddles (p. 248), and Sanity and Madness (p. 250).

The NPC Gallery runs NPC Boons (p. 254), the NPC list (p. 255), and the printed role groups from Adventurers (p. 255) through Villagers (p. 308), each holding its three NPCs. Sanity and Madness keeps Curing Insanity and Types of Insanity, with all seven insanity types of the printed table under Types of Insanity (p. 251), Dissociated Identity and Moral Insanity included. Three printed headings have no corpus entry and are group nodes: Duties of a GM (p. 8), How to Run a Game (p. 24), and Hazards (p. 244). Entries that share a printed page keep the dataset order inside that page. The entry set is unchanged.

The corpus imported the same book twice: the printed-chapter tree and a dataset-topic tree under a second book id. The two are one record now, under the publication id `game-mastery-guide`. The 111 records that only the topic tree held carry no GameMastery Guide page attribution. They sit at the end of the printed section their dataset group names: the 81 NPC stat blocks under their printed NPC Gallery role groups (pp. 255-308), the drug and addiction records under Drugs and Addiction (p. 236), the hazard records under Hazards (p. 244), the insanity records under Sanity and Madness and Types of Insanity (pp. 250-251), settlements under Urban (p. 202), planar material under Planar (p. 184), the NPC hub under NPC Gallery (p. 254), and the Gamemastery hub under the Introduction (p. 4). No entry id changed.

## Monster Codex

The printed contents page of the Monster Codex was checked in this review. It verifies the following sequence.

| Chapter | Title | First page |
|---|---|---|
| Introduction | Introduction | 4 |
| — | Boggards | 6 |
| — | Bugbears | 18 |
| — | Drow | 30 |
| — | Duergar | 42 |
| — | Fire Giants | 54 |
| — | Frost Giants | 66 |
| — | Ghouls | 78 |
| — | Gnolls | 90 |
| — | Goblins | 102 |
| — | Hobgoblins | 114 |
| — | Kobolds | 126 |
| — | Lizardfolk | 138 |
| — | Ogres | 150 |
| — | Orcs | 162 |
| — | Ratfolk | 174 |
| — | Sahuagin | 186 |
| — | Serpentfolk | 198 |
| — | Troglodytes | 210 |
| — | Trolls | 222 |
| — | Vampires | 234 |
| — | Appendices | 246 |

The 20 race chapters and their order match `books.toml`. Introduction text is not in the dataset. Main chapter order and titles are verified. Nested placement is also verified against the printed section headings and page order: each chapter opens with its race entry, then holds New Rules, the NPC stat blocks in the dataset's `Example <Race>` group (the printed Creature Statistics section), and Encounters. Inside New Rules the printed subsections keep their order, for example Boggard Feats (p. 8), Boggard Spell (p. 9), and Boggard Magic Items (p. 9); Bugbear Archetype, Bugbear Feats, Bugbear Spell, and Bugbear Magic Items (pp. 20-21); Drow Alchemist Discoveries and Drow Feats (p. 32) before Drow Equipment and Drow Magic Items (p. 33); and Vampire Minion Simple Templates and Vampire Feats (p. 236) before Vampire Equipment and Vampire Magic Items (p. 237). Printed split sections such as Duergar Equipment (pp. 44-45), Goblin Oracle Curse and Goblin Witch Hex (pp. 104-105), Kobold Companions (p. 128), Ogre Simple Templates (p. 152), and Simple Class Templates (pp. 246-249) each hold their entries. The Creature Statistics section carries the NPC stat blocks in printed order, and each chapter's New Monster stat block sits at the end of that section: Bugbear Bloodmage (p. 26), Bugbear Tyrant and Frightful Haunter (pp. 27-28), Beetles (p. 52), Steam Hog (p. 64), and Svathurim (p. 76). Dataset splits nest inside the stat block that prints them: Gnoll Devotee and Gnoll Cleric (pp. 97-98), Mutant Goblin (p. 112), Gorthek (p. 172), Riding Rat (p. 177), and Vampire Spawn (p. 244). Entries that share a printed page keep the dataset order inside that page.

The residual `New entries (page order)` chapter keeps 15 cross-book entries whose Monster Codex attribution is a secondary source and which have no printed Monster Codex section: 4 base class entries and their 4 class-rule children, 3 base race entries, 3 base creature entries, and the Bestiary vampire template. They are not placed by guess. The entry set is unchanged.

## Mythic Adventures

The printed contents page of Mythic Adventures was checked in this review. It verifies the following sequence.

| Chapter | Title | First page |
|---|---|---|
| Introduction | Introduction | 4 |
| — | Glossary | 7 |
| 1 | Mythic Heroes | 8 |
| 2 | Mythic Feats | 52 |
| 3 | Mythic Spells | 78 |
| 4 | Running a Mythic Game | 116 |
| 5 | Mythic Magic Items | 140 |
| 6 | Mythic Monsters | 174 |
| 7 | Fire Over Blackcrag | 230 |

The Introduction and Glossary are front matter in print. `books.toml` places the Introduction first (pp. 4-5) and the Glossary second (p. 7), and has no chapter for Chapter 7 Fire Over Blackcrag (p. 230). Main chapter order and nested placement are verified against the printed Mythic Adventures. Each entry sits in its printed section, the tree follows the printed page order, and, since corpus v0.1.24, the book places 794 entries (794 placement nodes, each entry once; the `New entries (page order)` chapter holds 42 of them). It placed 1,272 before that: the 478 removed placements were catch-all rows of base entries that the book does not print (see "Placements must name the book").

Mythic Heroes holds the printed sections in page order: Creating a Mythic Character (p. 10), Mythic Ascension (p. 10), Mythic Paths (p. 11), Selecting a Path (p. 11), Base Mythic Abilities (p. 12), Gaining Tiers (p. 13), then the seven paths: Archmage (p. 14), Champion (p. 20), Guardian (p. 26), Hierophant (p. 32), Marshal (p. 38), Trickster (p. 44), and Universal Path Abilities (p. 50). Each path holds its printed 1st-, 3rd-, and 6th-tier path-ability headings: Archmage pp. 15-19, Champion pp. 20-25, Guardian pp. 26-31, Hierophant pp. 32-37, Marshal pp. 38-42, Trickster pp. 44-49, and Universal pp. 50-51. The dataset page for the 6th-tier marshal heading (p. 35) is wrong; print puts it at p. 42.

Mythic Feats holds Types of Feats and Feat Descriptions (p. 54), then the mythic feats in the printed alphabetical order (pp. 55-77); Spellbreaker follows Spell Penetration. Three non-mythic feats printed in the chapter, Ascendant Spell (p. 55), Marked for Glory (p. 69), and Mythic Companion (p. 70), are represented by their existing add-on rows, because the base entry of each is not placed in this book (a book places only entries whose `source_ids` name it). Mythic Spells holds the opening rules (p. 78), Mythic Spell Descriptions (p. 84), and New Spells (p. 113). The 268 mythic spell descriptions sit under Mythic Spell Descriptions (pp. 84-112) and the eleven new spells under New Spells (pp. 113-114). The printed Spell Lists section (p. 81) has no corpus entry, so it has no group.

Running a Mythic Game holds Making a Mythic Atmosphere and Different Scales of Mythic Campaigns (p. 118), Mythic Story Structure (p. 119) with Contact (p. 119), Awakening (p. 120), Journey (p. 120), Life Afterward (p. 121), Return (p. 121), and Elements of a Mythic Adventure (p. 122); Mythic Themes (p. 123) with Eldritch Magic (p. 123), The World's Reaction (p. 123), Legendary Encounter (p. 124), Lost Inheritance (p. 124), Planar Might (p. 126), Power of the Gods (p. 126), and Stolen Might (p. 127); Designing Encounters (p. 128) with Rewarding Mythic Characters (p. 129); Mythic Trials (p. 129) with Sample Trials (p. 130); Mythic Boons (p. 132), Recurring Mythic Villains (p. 133), Mythic Flaws (p. 134), and Ideas for Mythic Adventures (p. 135) with Eternal Gaze (p. 135), Falling Stars (p. 135), For Love of Sport (p. 137), Legacy of Earth (p. 137), Perilous Peaks (p. 138), The Nascent Sphere (p. 138), and Unexpected Travels (p. 139).

Mythic Magic Items holds Magic Items (p. 142) with Armor and Shield Special Abilities (p. 142), Specific Armors and Shields (p. 142), Weapon Special Abilities (p. 143), Specific Weapons (p. 143), and Other Magic Items (p. 146); Artifacts (p. 157) with Minor Artifacts (p. 157) and Major Artifacts (p. 163); and Legendary Items (p. 169) with Becoming Legendary (p. 169), Legendary Artifacts (p. 169), Base Legendary Abilities (p. 169), and Legendary Item Abilities (p. 171). The graded Cape of Free Will (p. 148), Cloak of Quick Reflexes (p. 149), Pauldrons of Unflinching Fortitude (p. 155), and Root of the World Tree (p. 156) hold their grade variants, and the Potent weapon special ability holds its split section (p. 143).

Mythic Monsters holds Mythic Monster Origins, Mythic Rank, and Reading a Mythic Monster Stat Block (p. 176); Mythic Monster Entries (p. 178) with the mythic monsters in the printed alphabet (pp. 178-223); Mythic Monster Advancement (p. 224) with Mythic Simple Templates (p. 224) and Building a Mythic Creature (p. 224); Mythic Subtype (p. 226); New Universal Monster Rules (p. 226) with the printed rules (pp. 226-228); and Evaluating Monster Statistics (p. 228). The mythic lich template (p. 206), mythic skeleton template (p. 216), and mythic vampire template (p. 220) sit inside their monster entries.

Entries that share a printed page keep the dataset order inside that page. Since corpus v0.1.24 the residual `New entries (page order)` chapter no longer holds the canonical base entries whose primary publication is another book: a book places only entries whose `source_ids` name it, and for a mythic feat or spell the placed row is its mythic add-on (478 base placements were removed). It also keeps a duplicate Heirophant record for the Hierophant section (p. 32).

## NPC Codex

The printed contents page of the NPC Codex was checked in this review. It verifies the following sequence.

| Chapter | Title | First page |
|---|---|---|
| Introduction | Introduction | 4 |
| 1 | Core Classes | 8 |
| 2 | Prestige Classes | 198 |
| 3 | NPC Classes | 242 |
| 4 | Iconic Characters | 274 |
| — | Appendices | 298 |

The dataset uses the printed chapter titles for Chapters 1-3 and has no chapter for Chapter 4. Main chapter order and nested placement are verified against the printed NPC Codex. Each class section holds its NPCs in printed page order: Core Classes runs Barbarian (pp. 10-25), Bard (pp. 26-43), Cleric (pp. 44-61), Druid (pp. 62-79), Fighter (pp. 80-95), Monk (pp. 96-111), Paladin (pp. 112-127), Ranger (pp. 128-143), Rogue (pp. 144-159), Sorcerer (pp. 160-177), and Wizard (pp. 178-195); Prestige Classes runs Arcane Archer (pp. 200-203) through Shadowdancer (pp. 236-239); and NPC Classes runs Adept (pp. 244-249) through Warrior (pp. 266-271). The 11 core classes hold 20 stat blocks each, the 10 prestige classes hold 4 each, and the 5 NPC classes hold 10 each, in level order. The dataset's plural class list groups (Barbarians through Wizards, Arcane Archers through Shadowdancers, Adepts through Warriors) stay inside their class section as its dataset heading. The Eldritch Knight stat blocks print Queen of Staves (p. 220), Champion of Magic (p. 221), Spirit Avenger (p. 222), and Mithral Wizard (p. 223); the Monk's Poisonous Performer prints on p. 102. Entries that share a printed page keep the dataset order. The placed entry set is unchanged at 350 ids, 310 of them NPCs. The printed Chapter 4 Iconic Characters (p. 274) and the Appendices (p. 298) have no corpus entries, so they have no group.

## Technology Guide

The printed contents page of Technology Guide was checked in this review. It verifies the following sequence.

| Chapter | Title | First page |
|---|---|---|
| Introduction | Introduction | 2 |
| — | Technology in the World | 4 |
| — | Technological Equipment | 18 |
| — | Technological Hazards and Artifacts | 54 |

The corpus already has this order. The printed Introduction has no corpus chapter. Two top-level chapters are renamed to the printed titles: `Equipment` to `Technological Equipment`, and `Hazards and Artifacts` to `Technological Hazards and Artifacts`.

Main chapter order and nested placement are verified against the printed Technology Guide. Each entry sits in its printed section, and the tree follows the printed page order. Technology in the World runs Skills (p. 5), Feats (p. 6), Spells (p. 8), Technology-Themed Archetypes (p. 12), Technomancer (p. 14), and Crafting High-Tech Items (p. 16). Its archetypes run Cyber-Soldier and Iron Priest (p. 12), then Numerian Scavenger, Savage Technologist, and Techslinger (p. 13); the PSRD Technic Scavenger is the printed Numerian Scavenger and prints with it. The spells run in the printed alphabetical order with their greater versions (pp. 8-11), and the crafting section runs Crafting Laboratories (p. 16), Hybrid Magic/Tech Items (p. 17), and Pricing and Creating New Technological Items (p. 17).

Technological Equipment runs Introduction and Technological Adventures (p. 19), Weapons (p. 20), Armor (p. 29), Pharmaceuticals (p. 33), Cybertech (p. 35), and Technological Gear (p. 39). The weapon, armor, pharmaceutical, cybertech, and gear descriptions keep the printed alphabetical order, and each colour, grade, and mark variant follows its base item on the base item's page. The glitch tables print on the inside front cover (p. 1) under the Timeworn Technology Glitches heading, and the On Signals sidebar prints on p. 43.

Technological Hazards and Artifacts runs Timeworn Technology (p. 55) with its glitch tables, Radiation (p. 55), Traps and Technology (p. 56), Skymetals (p. 56), Artificial Intelligences with Creating an AI, Sample AIs, and the Aggregate Template (pp. 58-59), Technological Artifacts (p. 60), and Power Generators (p. 62). A canonical Pf Data record that repeats a dataset section intro opens that printed section: Technological Adventures, Technological Feats, Feats and Crafting High-Tech Items, Artificial Intelligence, Tech Artifacts, and Miscellaneous Gear.

Entries that share a printed page keep the dataset order. The placed entry set is unchanged at 346 ids. The final `New entries (page order)` chapter keeps only the entries with no Technology Guide page: the base Make Whole spell, which the book refers to but does not print, and the cross-book Specific Campaign Types hub. It is page-ordered and is not a printed chapter.

## Ultimate Campaign

The printed contents page of Ultimate Campaign was checked in this review. It verifies the following sequence.

| Chapter | Title | First page |
|---|---|---|
| Introduction | Introduction | 4 |
| 1 | Character Background | 6 |
| — | Story Feats | 66 |
| 2 | Downtime | 74 |
| 3 | Campaign Systems | 132 |
| 4 | Kingdoms and War | 196 |

Main chapter order and titles are verified, and nested placement is verified against the printed section headings and page order. Character Background holds How to Create a Background (p. 8), Early Life (p. 9), Adolescence (p. 12), Adulthood (p. 13), and Background Generator (p. 16) with its three printed steps. Traits (p. 51) holds the Basic, Race, Regional, and Religion traits plus Drawbacks (p. 64). The Story Feats split (p. 66) stays inside Character Background and holds all 28 story feats. Downtime holds Downtime (pp. 76-83), Downtime Activities (p. 84), Managers (p. 88), Rooms and Teams (p. 90) with its Rooms (p. 94) and Teams (p. 104) lists, Buildings and Organizations (p. 107), and Downtime Events (p. 114) with Generic Building Events and Organization Events. Campaign Systems holds its 15 printed systems, from Alignment (p. 134) through Young Characters (p. 194), including the alignment entries, companion and exploration subsections, honor codes, lineage, magic item creation, reputation, retirement, retraining, and taxation. Kingdoms and War holds Kingdom Building (p. 198) with Kingdom Terminology, Founding a Kingdom (p. 200), Leadership Roles (p. 200), Build Points (p. 204), Kingdom Turn Sequence (p. 205), Edicts (p. 208), Losing Hexes (p. 209), Terrain Improvements (p. 210), Settlements and Districts (p. 211), Buildings (p. 213), Events (p. 220), and Optional Kingdom Rules (p. 228); and Mass Combat (p. 234) with Army Statistics (p. 234), Battle Phases (p. 236), Army Tactics and Battlefield Conditions (p. 237), Commanders (p. 239), Army Resources (p. 241), Special Abilities (p. 242), Player Characters in Battles (p. 245), Optional Mass Combat Rules (p. 246), and Sample Armies (p. 247). The printed Downtime Tracking Sheet (p. 130), Building Icons (p. 224), District Grid (p. 226), Kingdom Sheet (p. 227), and Army Sheet (p. 251) have no corpus entries, so they have no group. Entries that share a printed page keep the dataset order inside that page. The residual `New entries (page order)` chapter keeps seven cross-book category hubs whose Ultimate Campaign attribution is secondary and which have no printed Ultimate Campaign section. The placed entry set is unchanged at 810 ids.

## Ultimate Combat

The printed contents page of Ultimate Combat was checked in this review. It verifies the following sequence.

| Chapter | Title | First page |
|---|---|---|
| Introduction | Introduction | 4 |
| 1 | Classes | 6 |
| 2 | Feats | 76 |
| 3 | Mastering Combat | 124 |
| 4 | Vehicles | 168 |
| 5 | Variant Rules | 188 |
| 6 | Spells | 208 |
| Appendix | Appendix | 250 |

The dataset's Class Archetypes split stays as a sub-group inside the printed Classes chapter. Main chapter order and nested placement are verified against the printed Ultimate Combat. Inside Classes, the tree follows print: Alternate Classes (p. 8), Gunslinger (p. 9), Ninja (p. 13), Samurai (p. 18), and Samurai Orders (p. 21), then Class Archetypes (p. 22) with Alchemist (p. 24) through Wizard (p. 74). Each class keeps its printed option section (Discoveries, Rage Powers, Cavalier Orders, Inquisitions, Magus Arcana, Rogue Talents), and the gunslinger deeds and ninja tricks sit under their classes. The three class archetypes follow their class in printed page order. The printed Expanded Weapon Groups section (p. 45) has no corpus entry, so it has no group.

The remaining chapters follow the printed sections and page order. Feats keeps Types of Feats (p. 78) and Feat Descriptions (p. 89), and the feat descriptions run in printed alphabetical order through p. 123. Mastering Combat keeps Eastern Armor and Weapons (p. 128), with Eastern Armor (p. 128) and Eastern Weapons (p. 130), including Weapon Special Features (p. 130) and Weapon Descriptions (p. 130); Firearms (p. 135), with Firearms in Your Campaign (p. 135), Firearm Rules (p. 135), Firearm Descriptions (p. 137), Early Firearms (p. 137), Advanced Firearms (p. 139), Firearm Ammunition and Adventuring Gear (p. 140), and Firearm Magic Items (p. 141); Gladiator Weapons (p. 144); Primitive Armor and Weapons (p. 146), with Primitive Materials (p. 146), The Stone Age (p. 148), Broken Condition and Sundering (p. 149), and The Bronze Age (p. 149); Duels (p. 150); Performance Combat (p. 153); and Siege Engines (p. 158), with Siege Engine Rules (p. 158), Siege Engine Qualities (p. 159), Siege Weapon Descriptions (p. 160), Special Siege Engine Ammunition (p. 164), Close Assault Siege Engines (p. 165), Structure Hardness and Hit Points (p. 166), and Buildings, Gates, and Walls (p. 167). Vehicles follows Vehicle Basics (p. 170), Full Vehicle Rules (p. 170) with the combat rules kept together and the propulsion and driving device sections after them, Vehicle Statistics (p. 180), Land Vehicles (p. 181), Water Vehicles (p. 184), and Air Vehicles (p. 186); the printed air vehicles have no corpus entries, so that group holds only its section entry. Variant Rules keeps Armor as Damage Reduction (p. 191) with Defense (p. 191), the armor DR rules (p. 191), and Critical Hits and Defense (p. 192); Called Shots (p. 193) with Making Called Shots, Additional Rules, Called Shot Effects (p. 193), the body locations (pp. 194-197), and Called Shot Feats (p. 195); Piecemeal Armor (p. 198) with its armor-piece sections through Torso (p. 203); and Wounds and Vigor (p. 206) with its subsections through Wounds and Vigor Variant Feats (p. 207).

Spells keeps Spell Lists (p. 210) with its presentation rules, then Spell Descriptions (p. 221) in printed alphabetical order through p. 249. Communal, greater, and improved variants sit beside their base spell, as print places them. The printed Appendix New Weapons (p. 250) has no corpus entries, so it has no group.

Where several entries share a printed page and print gives no finer order, the tree orders them by title. The residual `New entries (page order)` chapter keeps 46 entries whose printed home is another book or a cross-book hub: Base Classes, Class-Based Feats, Other Feats, Weapon Descriptions, six Pf Data alchemical cartridges that do not print in this book, 32 base spells whose Ultimate Combat text is only a communal or greater variant, and Advanced GM Topics, Optional Combat Changes, Sneak Attack, and Specific Rulesets. They are not placed by guess. Several PSRD and Pf Data records repeat one printed entry (for example Deft Shootist and Deft Shootist Deed, Leaping Shot and Leaping Shot Deed, Armor as Damage Reduction and Armor as DR, and each communal spell); they stay adjacent, and the duplicate decision remains a separate follow-up. The placed entry set is unchanged at 1121 ids.


## Ultimate Equipment

The printed contents page of Ultimate Equipment was checked in this review. It verifies the following sequence.

| Chapter | Title | First page |
|---|---|---|
| Introduction | Introduction | 4 |
| 1 | Arms and Armor | 6 |
| 2 | Gear | 54 |
| 3 | Magic Arms and Armor | 112 |
| 4 | Rings, Rods, and Staves | 164 |
| 5 | Wondrous Items | 204 |
| 6 | Artifacts and Other Items | 326 |
| Appendices | Appendices | 360 |

The sequence matches `books.toml`. Main chapter order and titles are verified, and the nested placement is verified against the printed section headings and page order. Each chapter holds its printed sections: Armor, Weapons, and Special Materials in Arms and Armor; the eleven Gear sections; Armor Special Abilities, Specific Magic Armor & Shields, Weapon Special Abilities, and Specific Magic Weapons; Rings, Rods (including Metamagic Rods), and Staves; the eleven wondrous item slots and Slotless Wondrous Items in Wondrous Items; Artifacts, Cursed Items, and Intelligent Items; and Appendix 1 Treasure Generator. The wondrous item and ring sections follow the printed slot sections and their page order, which is alphabetical within each section; rods and staves follow their printed sections. Item variants sit under their base item, including the Lamellar materials (9), the ring and belt bonuses (166-253), the ioun stones (305), and the metamagic rods (187-191). Entries that share a printed page keep the dataset order. Appendix 2 Gems and Jewelry (388) has its own heading. Appendix 3 Art Objects (390) has no corpus entries, so it has no group. No entry id, entry file, or anchor changed.

## Ultimate Magic

The printed contents page of Ultimate Magic was checked in this review. It verifies the following sequence.

| Chapter | Title | First page |
|---|---|---|
| Introduction | Introduction | 4 |
| 1 | Spellcasters | 6 |
| 2 | Mastering Magic | 90 |
| 3 | Feats | 140 |
| 4 | Words of Power | 160 |
| 5 | Spells | 194 |
| Appendix | Appendix | 250 |

The dataset's New Familiars split stays as a sub-group inside the printed Mastering Magic chapter. The printed appendix material is the top-level Appendix chapter; its Alphabetized Words of Power section (p. 250) has no corpus entry. Main chapter order and titles are verified.

Nested placement is verified against the printed section headings and page order. In Spellcasters, the base magus opens the chapter (p. 9) and holds Magus Arcana (pp. 10-12). Each spellcasting class holds its printed options before its archetypes: Alchemist Discoveries (p. 15) and Archetypes (p. 18); Bard Masterpieces (p. 21) and Archetypes (p. 25); Cleric Variant Channeling (p. 28) and Archetypes (p. 31); Druid Animal and Terrain Domains (p. 33), Vermin Companions (p. 36), and Archetypes (p. 37); Inquisitor Inquisitions (p. 41) and Archetypes (p. 44); Magus Archetypes (p. 47); Monk Monk Vows (p. 50) and Archetype (p. 51); Oracle Mysteries (p. 53) and Archetypes (p. 58); Paladin Archetype (p. 60) and Oaths (p. 60); Ranger Ranger Traps (p. 64) and Archetype (p. 65); Sorcerer Bloodlines (p. 66) and Archetypes (p. 69); Summoner Eidolon Models (p. 74), Evolutions (p. 76), and Archetypes (p. 78); Witch Hexes (p. 81), Major Hexes (p. 82), Grand Hexes (p. 82), Witch Patron Themes (p. 83), and Archetypes (p. 83); Wizard Arcane Discoveries (p. 86), Elemental Wizard Schools (p. 87), and Archetype (p. 89).

Mastering Magic keeps its printed sections in order: Spellblights (p. 94), Spell Duels (p. 99), Binding Outsiders (p. 101), Building and Modifying Constructs (p. 111), New Familiars (p. 117), Spellbooks (p. 121), and Designing Spells (p. 128). Spellblights holds Gaining (p. 94), Removing (p. 94), Description (p. 95), Minor (p. 95), Major (p. 96), and Benefits of Harmful Conditions (p. 98). Binding Outsiders holds Calling Outsiders (p. 101), True Names (p. 101), Dealing with Outsiders (p. 102) with Anathematic Substances (p. 102), and Outsider Categories (p. 103). Building and Modifying Constructs holds Animated Objects (p. 111), Building New Constructs (p. 111), Pricing a New Construct (p. 112), Repairing Constructs (p. 113), and Construct Modifications (p. 113) with Basic Modifications (p. 113) and Complex Modifications (p. 114). Designing Spells follows its printed sections from Spell Terminology (p. 128) through Multipurpose Spells (p. 136), Choosing Descriptors (p. 137), and Benchmarks (p. 138).

Feats keeps Types of Feats and Feat Descriptions (p. 142) first, then the feats in printed page order (pp. 142-159). Words of Power follows Becoming a Wordcaster (p. 162), Learning Words of Power (p. 162), Class-Specific Rules (p. 162), Arranging Words of Power (p. 163), Words of Power in the World (p. 164), Casting Wordspells (p. 164), Magic Item Creation (p. 165), Examples (p. 165), Target Words (p. 165), Wordcaster Feats (p. 166), Effect Words (p. 167), Meta Words (p. 188), Class Word Lists (p. 188), and Introducing Words of Power (p. 193). Effect Words holds Effect Word Descriptions (p. 167) and the effect-word groups (pp. 167-187); Class Word Lists holds the eleven class lists (pp. 189-193). The printed Spell Lists section (p. 196) has no corpus entry; the spell descriptions (pp. 204-249) follow the printed alphabetical order, with greater, lesser, and mass versions under the base spell name.

The printed appendix keeps Spells with New Descriptors (p. 251) and the Updated Improved Familiar List (p. 251); Alphabetized Words of Power (p. 250) has no corpus entry. The residual `New entries (page order)` chapter keeps the base spells whose Ultimate Magic text is only a variant, the 16 canonical variant records and 10 canonical ranger traps that duplicate the placed carried rows, the base creatures Animated Object (p. 111) and Turtle (p. 120), the duplicate Words of Power in the Worlds (p. 164), and the cross-book rule hubs Base Classes, Advanced Magic Topics, Channel Energy, Familiars, and Optional Magic Changes. The entry set is unchanged at 885. Entries that share a printed page keep the dataset order inside that page.

## Other books in the curated list

The printed chapters of the Game Mastery Guide are recorded above, and its `books.toml` tree now uses them.

No publisher contents listing was located for any publication outside the sixteen curated books. Those titles keep the page-ordered `Page order` and `Unpaged` lists rather than a chapter structure.

## Placements must name the book (corpus v0.1.24)

From corpus v0.1.24, `corpus-check` rejects a `books.toml` placement whose book is not in the entry's `source_ids`, and a book with no `publications.toml` row. The data change (cast-iron-data #86) removed what the rules reject:

- Nine books with no publication row: `PRPG Core Rulebook` (2,670 placements) and `Pathfinder RPG Bestiary` (448 placements), which only listed entries of the printed Core Rulebook and Bestiary in `Page order` and `Unpaged` chapters, and seven one-off trees for blog posts and comic issues (1 or 2 placements each). Every entry in them is also placed in a printed book.
- 1,137 stale placements of an entry in a book whose `source_ids` do not name it, in a catch-all, `Page order` or `Unpaged` chapter. The #420 audit found that 1,060 of them (93%) are the base entry of an add-on, revision or variant that the book does place; the other 77 are not recorded as that case, and the audit proved only that each entry has a placement in a book of its own `source_ids`. By book (Mythic Adventures 478, Pathfinder Unchained 465, The Elephant in the Room 113, Weapon Master's Handbook 45, Armor Master's Handbook 16, Mythic Origins 14, and a few others). The residual lists of those books no longer hold these entries.
- 32 Bestiary Universal Monster Rules placements that the printed Bestiary does not hold (its Universal Monster Rules, pp. 298 to 306, print none of them). Bestiary 2 prints 28 of them (pp. 294 to 303), Bestiary 3 prints 3 (pp. 292 to 301), and Lycanthropic Empathy is Bestiary 2, p. 298. Skaveling Ghoul Fever is in Bestiary 2, p. 42, so its `source_ids` changed from Bestiary to Bestiary 2.
- The 169 Core Rulebook rules whose only printed-chapter placement was the PRPG listing now sit in their printed Core Rulebook chapters (see the appendix boundaries above).

The 28 Bestiary 2 rules were placed in its printed Universal Monster Rules chapter in corpus v0.1.25 (data #90); see the Bestiary 2 section.

## Page attribution in Pf Data

Pf Data records carry attribution in their description lines, such as `‹SOURCE Inner Sea Gods/12›`, or as a `source="Inner Sea Gods/12"` attribute on a stat directive. The page is publisher evidence for that record in that publication: it is where the record starts in print. It is stronger than a website menu or dataset order, and it is the evidence the canonical book index uses.

It is not chapter evidence. A page number does not name a chapter, prove that two records are in the same chapter, or order records that share a page. A record may name several publications, each with its own page. A range or list such as `12-14` or `12, 14` keeps its first page. A SOURCE line with no page, or a record with no SOURCE line, gives no page evidence; the canonical index puts that entry in an explicit Unpaged section and reports it. A derived child inherits its host's attribution unless its own extracted lines carry a SOURCE line. These limits are why the canonical index starts page-ordered rather than claiming printed chapters.

## Curation rule

Keep match rules and record placement independent from evidence status. When a publisher source verifies only a subset, record precisely that subset and retain a review note for the rest. Never infer printed sequence from SQLite nested-set order, PSRD JSON arrays, alphabetical naming, a third-party review, or a product-description bullet list. The curated `books.toml` records main chapter and appendix order from a printed contents page for the books listed above.

Top-level groups follow the printed chapters and appendices. A dataset split that print does not make stays as a sub-group inside its printed chapter; a dataset hub entry that print splits down becomes the opening entry of the first printed chapter it links to. A printed chapter or appendix with no entries gets no group. Nested placement is checked separately and must not be described as complete printed chapter fidelity.

## Canonical library

The canonical library (the default `cargo xtask content`) keeps this curated chapter list and order for the same sixteen publications. It does not add, remove, reorder, or rename a PSRD chapter. Instead it re-addresses each placed entry through the reviewed legacy alias map, so the reviewed tree decides the chapter and the canonical id decides the entry. A shared canonical target appears once in a book, at the first placement; a legacy id whose canonical target is not installed is dropped and listed in coverage.

Canonical entries that the PSRD tree does not place for a publication (new Pf Data content) go into one final chapter, labelled `New entries (page order)`. That chapter is ordered only by the page in the entry's source line and is not evidence that the entries belong at the end of the printed book. Publications outside the sixteen PSRD books keep the page-ordered `Page order` and `Unpaged` lists. This mechanism does not upgrade any provisional chapter sequence: the sixteen publications have their main chapter and appendix order checked against a printed contents page, while nested placement remains a separate check.

## Page-order books are derived (corpus format 3)

A book with no printed contents evidence is not stored. From corpus format 3 the compiler lists its members by the page of each entry's `[[sources]]` row for that book, then kind, title and id (see [`docs/corpus-format.md`](../corpus-format.md#books-format-3) and the decision of 2026-11-17). This is an ordering by attributed page, not printed-order evidence: entries on one page keep no printed order, and a page says nothing about chapter boundaries. Measured on corpus main after cast-iron-data #91 and #92 (page-order books of the 423 stored lists): 298 books derive exactly as stored, 124 differ only in order (129 adjacent pairs on one page, 116 with no page on either side, 41 on different pages, where the stored order did not follow the entry's own `[[sources]]` page), and one gains two creature entries that name the book but were never placed (Pathfinder #25). No chapter, nesting or entry set differs otherwise.
