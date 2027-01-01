---
title: "The interface language is a device preference"
date: 2027-01-01
status: current
superseded_by: []
issues: [1485]
prs: [1497]
area: ui
---

# The interface language is a device preference, 2027-01-01

The browser profile stores the interface language under `cast-iron-ui-language` in
`localStorage`. Cast Iron reads it before it opens the library so it can show
installation and storage recovery in the selected language. A missing or unknown
choice uses English.

Backups leave this key out. Restoring a reader's data keeps the interface
language the reader chose on the receiving device. The rules-language pack
selection keeps its own storage and lifecycle.
