---
title: "One backup file for a reader's data"
date: 2026-12-25
status: current
superseded_by: []
issues: [1049]
prs: []
area: ui
---

# One backup file for a reader's data, 2026-12-25

Stars, book choices and saved tools exist in one browser profile, for one address. The browser can clear
them, and a mirror of the app starts empty. The owner confirmed on 2026-12-25 that the durability goal
([#1051](https://github.com/phynics/cast-iron/issues/1051)) reverses the removal of the star export of
[2026-11-03](2026-11-03-rule-target-evidence-and-new-source-preparation.md) and
[2026-11-16](2026-11-16-owner-decisions-from-the-architecture-review.md). Those entries are otherwise
unchanged. The file is described in [backup-format.md](../backup-format.md).

## What the reader sees

- **Settings has a section `Backup` with two buttons,** `Save a backup` and `Restore a backup`, above
  Storage. It has no explanation.
- **A restore first shows what changes,** one row for each kind of data (`Attack routine`: `3 weapons,
  replaces 2 weapons`), and writes after `Restore`. A file that changes nothing says so and offers no
  `Restore`.
- **`Undo` stays until the page closes or reloads,** also when the reader looks at the result on another
  page first. A record that has changed since the restore keeps the newer work, and the line names it. The
  data from before is only in memory: a second stored copy would be one more thing to keep, to clear and to
  explain.

## Merge or replace

| Data | Choice |
|---|---|
| Stars | Merged. A star is known by what its id means now, so an old id and its new one are one star. The star on the device wins |
| Active books | Each book takes the state it has in the file. A book that the file does not name keeps its own |
| A saved tool | Replaced as a whole, and the row says by what and what goes. A tool without work in the file changes nothing |
| Settings | Replaced, one row for each that differs |

A merge of two tools was rejected. Two copies of one character are not two characters, and the app cannot
tell them apart, so a merge would leave the reader with doubles after each restore. The row and `Undo` are
the protection.

## What goes in

Every key of the app is in one of these two lists. A native test reads the source and fails when a new key
is in neither (`every_stored_key_is_in_a_backup_or_left_out_on_purpose`).

| Key | Why it is in |
|---|---|
| `theme`, `spell_density`, `auto_update_check` | Choices of the reader in Settings |
| `disabled_books` | The active books. A preset is only a name for a set of books, so it needs no record |
| `known_third_party` | Not in the file. A restore adds the books that are on in the file and not in this library, so that a later library does not turn them off |
| `attack_routine_weapons`, `spellcasting_worksheet`, `fractional_bonuses`, `tool:encounter_builder` | The saved work of the tools |
| `tool:` and a name | Every later tool |

| Key | Why it stays out |
|---|---|
| `active_library`, `pending_install` | The app downloads the library. The file holds no rules text |
| `recent`, `continue_points`, `recent_searches` | What the reader read and looked for. It is private, soon out of date, and nobody worked on it |
| `diagnostics` | Measurements of this device |
| `update_check` | The last answer of the server |
| `book_defaults`, `third_party_notice`, `id_migration`, `book_source_migration` | Marks of what this profile has gone through once. In another profile they would skip a step |
| `cast-iron-theme`, `cast-iron-spell-density` | Copies in `localStorage` that tell the other tabs of a change. A restore writes them |
| `cast-iron.launches`, `cast-iron.launch-counted`, `cast-iron.reading-place`, `cast-iron.places` | Counts and places of this browser |

The switch for the automatic update check is in, although the records of the checks are out: a reader who
turned the only network request off must not find it on again.

## Safety

- **The whole file is checked first,** without a write. A cut, damaged, empty, too large or wrong file
  changes nothing.
- **One transaction reads the records, works out the change and writes it.** An error takes back all of it.
  When another tab has changed something since the reader saw the list, nothing is written and the new list
  appears.
- **A record that its tool cannot read is left out and named, and the rest is restored.** The tools refuse a
  record with an unknown field, because a write would drop the field. To refuse the whole file for it was
  rejected: a backup of a device with one damaged record would be of no use.
- **A tool that this version does not know keeps its record** under `tool:` and its name, where the tool
  finds it after an update. The next backup holds it again.
- **The other open tabs follow as they do for each other change.** The theme and the row density change at
  once. The books and an open tool are read again when the reader comes back to the tab, and a tool that
  writes first finds the other record and gives way to it. The list of stars on Home is read when Home
  opens.

## The file on an iPhone

The Spellcasting page copies its worksheet as a text and has no file, so there was nothing to share. On an
iPhone or iPad the app opens the share sheet with the file, because a download link can do nothing in the
Home Screen app. Every other device, and an iPhone whose share sheet takes no files, gets a download. The
copy of a single worksheet stays: it is for passing one worksheet on.
