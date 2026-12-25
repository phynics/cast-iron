---
title: "Deity, plane, faction and Monster Codex background stays out of the corpus"
date: 2026-12-25
status: current
superseded_by: []
issues: []
prs: [1108]
area: licensing
---

# Deity, plane, faction and Monster Codex background stays out of the corpus, 2026-12-25

- **Why.** The Community Use Policy permits descriptive references to setting material, and its FAQ advises against republishing much descriptive text. The entry of 2026-11-05 accepted that risk for all setting text. The owner has now decided to align with the descriptions that the established public rules reference also carries. The discussion and the counts are in phynics/cast-iron-data#658.
- **These texts left the corpus:** the Description section of a deity; the summaries and descriptive paragraphs of the planes in Planar Adventures; the background that opens the Resources section of a faction; the descriptive sentences in the Ecology paragraph of the phantom armor family; and the background text of the Monster Codex chapters (the essay about each kind of monster, and introductions that only describe).
- **These texts stay:** descriptions of creatures, NPCs, feats, traits, archetypes, races and classes (except three page introductions in the Monster Codex chapters), and most sentences that say how to use or play an encounter.
- **A sentence with a rule stays,** wherever it is printed. A rule that stood in the description of a deity is now in its "Other Rules" section.
- **Names stay.** Names of deities, places and organizations are references, and the policy permits them. An entry uses the printed name, not a generic one from an older reference document (phynics/cast-iron-data#648).
- **The coverage report shows the removals.** `exclusions.toml` in the corpus has one row for each kind, under `descriptive-text/`.
