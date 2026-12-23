---
title: "Casting style from the class text"
date: 2026-12-23
status: current
superseded_by: []
issues: [966]
prs: []
area: ui
---

# Casting style from the class text, 2026-12-23

Refs [#966](https://github.com/phynics/cast-iron/issues/966). The summary card and the spellcasting worksheet read a class's casting style from the prose of its Spells feature. The rule of 2026-11-17 took every text with the word `prepare` as prepared, except `do not need to prepare`. Most spontaneous classes use other words, so the Sorcerer, Bard, Oracle, Skald and others were shown as prepared casters.

- **Spontaneous comes first.** A text is spontaneous when it says `without preparing`, `need not prepare`, or that the caster does not need to prepare. Only a text with none of these and with `prepare` is prepared. Every spontaneous class of corpus v0.1.81 says that it casts a known spell `without preparing it ahead of time`, the Summoner included. `CASTERS` in `class_summary.rs` holds a short quotation from each casting class, and a test reads all of them.
- **A tradition can be `drawn primarily from` a list.** The Sorcerer's text says so. The other parts of the earlier rule stay.
- **A prestige class with its own spell levels has a style.** The Red Mantis Assassin and the Prophet of Kalistrade have a class table with a column per spell level and a Spells feature after it. Their cards now show the Spellcasting row. The `Spells:` line before the table is still a requirement and is never read, and a prestige class without spell level columns still has no row.
- **What stays.** The Arcanist's card says prepared, and its worksheet starts as Hybrid. The Investigator's card shows only the list link, because its extracts are inside the Alchemy feature. Its worksheet starts as Prepared.
