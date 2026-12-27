# Links in creature statistics

The 1.7.0 design review compared the source links (T1), links for attack rules (T2)
and links for every known term (T3). The owner chose [T2](../decisions/2026-12-27-creature-attack-links.md).

## Three creatures

| Creature | Source links | Attack rules | Other links kept |
| --- | --- | --- | --- |
| Wolf | trip | trip | None |
| Akhlut | grab, change shape, beast shape III, hold breath | grab, swallow whole | None |
| Pit Fiend | regeneration, grab, Quicken Spell-Like Ability, telepathy, Hell | grab, constrict | Hell |

The Akhlut’s SQ note keeps all three displaced links. The Pit Fiend’s hp, Feats and Languages
notes keep the other three. Its Melee note leads to its own Poison and Disease. Environment
has no note for Hell. Linking every matched term would also turn the Pit Fiend’s ten feats
and fifteen at-will spells into links.

## How many links stay in the text

| Line | Before | After | Attack rules | Kept without a fallback |
| --- | ---: | ---: | ---: | ---: |
| Melee | 644 | 1,026 | 949 | 77 |
| Ranged | 7 | 29 | 24 | 5 |
| Special Attacks | 638 | 2,161 | 1,549 | 612 |
| Feats | 3,554 | 5 | 0 | 5 |
| SQ | 1,710 | 904 | 0 | 904 |
| hp | 448 | 13 | 0 | 13 |
| Languages | 544 | 3 | 0 | 3 |
| Environment | 569 | 569 | 0 | 569 |
| **All lines** | **23,175** | **12,295** | **2,522** | **9,773** |

The [counts by line](creature-stat-links.lines.tsv) include every label with a link
before or after. Of the original links, 12,814 move to their label. The policy adds
1,934 links. The 9,773 links without a fallback include 3,030 in Other Gear and 1,605
in Combat Gear. Losing those destinations would make some NPCs harder to use.

Among 3,702 entries with notes, 2,169 have no attack rule linked under T2, 892 have
one, 404 have two and 237 have three to eight. The most on one line is seven.
Count only attack rules here, as in the design review. Its estimate of 1,536 entries
with such links becomes 1,533 when applying the rule to the actual words.

Seven creatures, including the Behir, have both a source link to Grab and a local
Grab ability in Melee. Their own ability wins. Two words already link to different
destinations without a fallback. Black Shuck's trip and the Chitikin's paralysis
keep the original `ref/rule/` links. Their `ref/umr/` destinations remain in Melee.
The Thanatotic Titan prints “rock-throwing” with a hyphen, which stays in the link.

## Terms that the source linked inconsistently

The [counts by target](creature-stat-links.targets.tsv) identify 779 targets that
were linked for some creatures and absent from the words of other creatures with
the same matched term. For Grab, 530 entries had a link and 52 lacked one. For
Constrict the counts were 1 and 243, for Trip 42 and 28, and for Dodge 154 and 652.
Swallow Whole had no source link at all and now has 118.

The last two columns count distinct creature entries with a line matching that
target. An entry counts as linked if any matching line linked there. Both columns
are zero when the target had no inconsistency. This comparison uses identified
destinations only. It cannot establish what an ambiguous or unmatched name means.

## How to count

The pin is `v1.0.0`, library `v9db08269c0e7b37f`, schema 11. Read all 3,710 creature
entries including NPCs with every book enabled. Count inline links in the printed values
of the stat layout, including lines under a strip value. Exclude labels, prose, links
inside notes and the reference panels. Compare the original inlines with the same
values after applying the display policy and check that their plain text is identical.

The raw stat rows contain 22,598 links. The layout brings in another 577 from
neighbouring text, mostly race and class. A link retained in the text counts once
even if the label also links to it. A change of target counts as a removal and
an addition on that line.

Before this change, none of the links had an individual preview. Hover and focus
handled prose only. The text columns count links whose destination has a nonempty
text in the 1,708-row stat text file. The count falls from 14,825 to 4,030, including
all 2,522 attack rules. The remaining 8,265 links have no individual text. This
measures available content. The phone also checks the active books and whether
the text is ready at the moment of the tap.
