---
title: "Import rows are errors, with one allowance for Details"
date: 2026-12-22
status: current
superseded_by: []
issues: [540, 779]
prs: []
area: corpus
---

# Import rows are errors, with one allowance for Details, 2026-12-22

## Decision

- `corpus-check` fails on an import row in every `archetype`, `class_option` and `class` entry and in
  the 34 feature-shaped `rule` entries. `docs/corpus-format.md`, "Import rows", lists the rows and
  the spellings.
- The one allowance is `Details` in a class option without `features` (ruling Q2 on #540).
- `power-exceptions.toml` is not read. A corpus that still ships the file loads as before, because
  the data repository builds the checker from the commit that it pins.
- The power layout check runs below format 4 only. In format 4 it could fail nothing but printed
  prose, such as `At 8th level, the range doubles.` below a bold subhead.
- Drift reads trade sentences only. No `**Replaces:**` or `**Alters:**` row states a trade.

## Why no list of pending entries

Corpus v0.1.79 still holds import rows outside class-option powers. The data was converted before the
next pin, so the check needs no list of entries that may still hold them.
