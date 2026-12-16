---
title: "Select the granting heading separately for each class"
date: 2026-12-16
status: current
superseded_by: []
issues: [540, 754, 770]
prs: []
area: corpus
---

# Select the granting heading separately for each class

The Skald grants bardic masterpieces under Raging Song. The Investigator grants
alchemist discoveries under Investigator Talent. These shared groups resolve the
case deferred in [the shared feature decision](2026-11-27-option-group-feature-key.md).
Using a single heading for each group would place its row incorrectly on another class.

Use the optional inline table `feature_by_class` in
[the group definition](../corpus-format.md#option-groupstoml). Each full class id
can override the shared `feature`. Only classes without either anchor use name
matching. A missing explicit target is a corpus error. On a mismatched page the
Options chip remains available and the reader avoids guessing a different heading.

Corpus format 4 and schema 8 remain valid. An older reader ignores the extra field
and keeps its existing placement. An older corpus yields an empty map and identical
compiled bytes. This allows the app to accept the key before the data repository
uses it.
