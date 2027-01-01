---
title: "Greek language pilot"
date: 2027-01-01
kind: record
---

# Greek language pilot

[Issue #1440](https://github.com/phynics/cast-iron/issues/1440) uses original Greek wording with
precomposed accents to exercise case conversion in another script. The compiler fixture links to
an existing heading on a canonical entry. Two entries share a title and retain both permanent IDs
under one lookup key. The browser fixture is built in memory against the installed English manifest.
It exercises the same collision through Search and follows a typed link to a stale overlay, where
the reader shows the English entry. Language selection and reload happen offline.

The compiler and reader accept the `el` locale and use the same validation for targets, typed
links and English review digests as the German pilot. Settings displays the locale tag for Greek.
The reader has one local pack slot and provides an English selection. Greek text carries
`lang="el"` while the app controls remain English.

The exact-title lookup lowercases words and collapses whitespace. It keeps accents and performs
no Unicode canonical normalization or full case folding. A decomposed accent or a variant such
as Greek final sigma can therefore change an exact match. List filters use the separate search
normalizer, whose accent-folding table covers Latin letters and whose tokenization has no
language-specific word segmentation. Localized title matches supplement the English index.
Search does not index localized bodies or generate localized spelling suggestions.

Before expanding to reader-facing Greek material, review locale labels, history and persistence
for multiple packs, canonical equivalence, sigma and accent handling across search surfaces,
ranking and language-specific tokenization. Establish permission for each source and its notices,
and have Greek readers review terminology and reading behavior. Keep unapproved records
inactive and keep translation files outside the default site and Prepared artifact.
