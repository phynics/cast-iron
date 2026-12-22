---
title: "Affliction and trap statistics are optional entry keys"
date: 2026-12-22
status: current
superseded_by: []
issues: [670]
prs: [922]
area: corpus
---

# Affliction and trap statistics are optional entry keys, 2026-12-22

The 462 afflictions and 60 traps of corpus v0.1.78 print their rows only in the body. #670 gives them
typed keys. This entry records the shape, the keys and why no version number moves. The keys are
listed in [corpus-format.md](../corpus-format.md#affliction-and-trap-statistics).

## Shape and versions

- `fields` stays `{"kind":"none"}`. The library entry gets the optional keys `affliction` and `trap`;
  the corpus entry adds its keys to `[fields]` after `kind = "none"`.
- **`SCHEMA_VERSION` stays 9.** A test against the reader before this change showed that it accepts
  an entry with an unknown key, and refuses `fields = {"kind":"trap"}` with "unknown variant". New
  `TypedFields` variants would so have been breaking, and optional keys are not. The test stays in
  `crates/schema/src/hazards.rs`.
- **The corpus format stays 4**, as for `ability_type`
  ([the ability tag](2026-11-27-class-option-ability-type.md)). An older `corpus-check` refuses the
  keys. The corpus repository builds the checker from the app's `main`, so it has the reader before
  it writes the first key.
- **`INDEX_FORMAT_VERSION` stays.** Nothing is indexed yet.
- **The client does not read the keys.** The WASM was 218 bytes under its budget, and no view uses
  the keys. The schema feature `affliction-trap-fields` holds the reader; the corpus crate turns it
  on, and so does every native build. Without it the two entry fields are zero-sized and skipped.
  The filters on the two lists (a follow-up) turn the feature on in `crates/web` and pay the size then.

## Keys

The survey of v0.1.78: 184 afflictions use a stat block (all carried entries) and 278 bold
paragraphs; 13 traps use a stat block and 47 paragraphs.

- Kept: every short row that a filter or a comparison with an outside dataset can use. `delivery` is
  added to the issue's list, because 181 stat blocks print `Contracted` and the paragraph form prints
  the same fact in the parenthesis of `Type`.
- `Effect` (448 afflictions, all traps) is left in the body: 111 of the 274 paragraph values are
  longer than 80 characters and hold whole rules paragraphs, and no filter reads it. `Initial
  Effect`, `Secondary Effect` and `Dormancy Effect` are the same kind of text.
- `Trigger` is kept: every printed value is a few words.
- `Terrain` (10 traps), `Duration` (4) and `Cost` (1) are too rare.
- The fields describe the first statement of a row. A madness prints its original rules below, with
  other values.

## The affliction type stays a tag for now

`affliction_type` holds the word that the type tag holds. The tags and every use of them stay: the
corpus has no field values yet, and no client reads the field. The drift check keeps the two equal.
**The tag is retired only after the corpus is filled and the client reads the field.**
