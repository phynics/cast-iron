---
title: "Reject historical machine translation packs"
date: 2027-01-02
status: current
superseded_by: []
issues: [1514]
prs: []
area: install-offline
---

# Reject historical machine translation packs

Installation and startup reject a whole local pack when its attribution identifies
machine translation, including historical packs that combine machine and sourced
fields. The shared attribution cannot establish which fields came from the machine.

A rejected replacement leaves the installed pack active. If startup rejects the
saved pack, the reader opens in English offline and Reading settings offers removal
or replacement. Source-only packs can still contain provisional translations.
