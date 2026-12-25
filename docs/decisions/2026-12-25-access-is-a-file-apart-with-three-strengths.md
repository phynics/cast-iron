---
title: "Access marks have three strengths and reach the app in a file apart"
date: 2026-12-25
status: current
superseded_by: []
issues: [1168]
prs: []
area: content
---

# Access marks have three strengths and reach the app in a file apart, 2026-12-25

The corpus gets the header key `access`
([corpus-format.md](../corpus-format.md#access)). Follows
[the rule lists](2026-12-25-rule-lists-and-mythic-lines-need-no-schema-bump.md).

- **Three strengths.** `required`: only this group may use the option. `typical`: it is meant for
  the group, and others need the GM's permission or are exceptions; the race options of the
  Advanced Race Guide are such. `common`: it is widespread in the group, but open to all.
- **A mark never hides an entry.** It informs the reader. `common` is no limit at all.
- **Typed prerequisites are not repeated.** An entry that already requires `who` as a prerequisite
  does not state it as `required` too.
- **A file apart, `access.json`.** The key is on any kind of entry, and the library entry does not
  hold it, so entries do not change and `SCHEMA_VERSION` does not rise. An installed app ignores the
  file. With no mark in the corpus, no file is written.
- **The key is kept beside the entry** (`Stored`), not on `RuleEntry`: the published type does not
  change. Each command that rewrites entry files writes it back.
