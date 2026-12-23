+++
# EXAMPLE: a `deity` entry. Comments like this one are allowed in this example only;
# `cast-iron-corpus fmt` removes them from a real entry file.
# A deity or another object of worship. No typed fields: the compiler reads the list filters
# from the printed `Alignment`, `Domains` and `Pantheon` rows of the body.
#
# The permanent id. It never changes, because bookmarks store it. The file path is the id without `ref/`.
id = "ref/faith/example-lantern-keeper"
# The entry kind. The typed `[fields]` below must match it.
kind = "deity"
# The title shown to readers.
title = "The Lantern Keeper"
# Publication ids, first = primary. Each one must be listed in publications.toml.
source_ids = ["example-book"]

# Typed fields: what search, facets, and the entry page read. They must match the kind.
[fields]
kind = "none"
+++

**Sub:** The Light at the Ford

### Details

**Alignment** NG\
**Pantheon** Other Deities\
**Areas of Concern** Crossings, lamps\
**Domains** Good, Luck, Travel\
**Favored Weapon** quarterstaff

## Description

The Lantern Keeper is a quiet god of river crossings. Ferrymen leave a lamp burning for them.
