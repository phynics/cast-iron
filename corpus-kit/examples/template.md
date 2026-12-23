+++
# EXAMPLE: a creature `template` entry. Comments like this one are allowed in this example only;
# `cast-iron-corpus fmt` removes them from a real entry file.
# No typed fields: the compiler reads the list filter from the `Acquired`, `Inherited` and
# `Simple` rows, each printed with the word `present`.
#
# The permanent id. It never changes, because bookmarks store it. The file path is the id without `ref/`.
id = "ref/template/example-mistbound"
# The entry kind. The typed `[fields]` below must match it.
kind = "template"
# The title shown to readers.
title = "Mistbound"
# Publication ids, first = primary. Each one must be listed in publications.toml.
source_ids = ["example-book"]

# Typed fields: what search, facets, and the entry page read. They must match the kind.
[fields]
kind = "none"
+++

**Acquired:** present

**Challenge rating:** +1

**Simple:** present

A mistbound creature carries a shroud of fog with it wherever it walks.

**Quick Rules:** +2 to Stealth checks; concealment at range.
