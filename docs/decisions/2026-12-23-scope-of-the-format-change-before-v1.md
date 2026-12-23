---
title: "Scope of the format change before v1"
date: 2026-12-23
status: current
superseded_by: []
issues: [940, 989, 993]
prs: []
area: corpus
---

# Scope of the format change before v1, 2026-12-23

The owner decided these points before the work started. v1 is declared after the release that carries this change.

- **Options from a higher level get a list of their own, for every class that prints one.** The book prints them under their own heading, and the option group repeats that with a `level`. This covers the advanced talents of the rogue, the Unchained rogue and the slayer (10), the master tricks of the ninja (10), the major hexes (10) and the grand hexes (18) of the witch, the greater exploits of the arcanist (11), the major amplifications of the psychic (11) and the grand discoveries of the alchemist (20). An option that only names a minimum level in its own text stays in its list.
- **13 topic index pages have no book, not 14.** Universal Path Abilities is a list of Mythic Adventures, so it keeps that book.
- **The Books page lists the topic pages** in a closed group at its end, `Rules by topic`. Search finds them too.
- **`SCHEMA_VERSION` goes up to 11**, in the pull request that pins the corpus with the first page without a book.
- **An alignment change does not make two archetypes conflict.** Paizo's FAQ on archetype stacking names an added class skill as a change of a class feature. No official text was found that says the same of an alignment requirement. The character must meet both requirements.
- **Two archetypes that both change class skills, or both change skill ranks, stay in the list with a note.** The same FAQ says that they do not stack, and that a GM may allow a small overlap. The filter shows the pair with the words `By the official FAQ they do not stack; a GM may allow it.` and does not hide it.
