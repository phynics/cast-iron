# The backup file

Settings saves a reader's own data as one JSON file, `cast-iron-backup-YYYY-MM-DD.json`, and restores it.
This page describes the file for a person who has one and no app, and for a later version of the app. The
reasons are in [the decision](decisions/2026-12-25-one-backup-file-for-a-readers-data.md). The code is
`crates/web/src/backup.rs`. A real file of format 1 is `crates/web/src/backup/format-1.json`.

## Format 1

UTF-8 JSON, one object:

```json
{
  "cast_iron_backup": 1,
  "app": "1.4.0",
  "date": "2026-12-25",
  "settings": {
    "spell_density": "compact",
    "theme": "dark"
  },
  "books": {"on":["core-rulebook"],"off":["ultimate-magic"]},
  "tools": {
    "fractional_bonuses": {"version":1,"last_id":0,"classes":[]}
  },
  "stars": [
    {"id":"ref/spell/fireball","title":"Fireball","kind":"spell","added":1766650000000.0}
  ]
}
```

| Part | What it holds |
|---|---|
| `cast_iron_backup` | The number of the format. A file without it is not a backup |
| `app` | The version of the app that wrote the file. For people only: no version decides anything from it |
| `date` | The day it was written, by the clock of the device |
| `settings` | The choices that the reader made in Settings. A choice that was never made is not there |
| `books` | The publication ids of the active books (`on`) and of the others (`off`). A book in neither list was not in the library then |
| `tools` | The saved record of each tool, by the name of the tool |
| `stars` | The starred entries: the id, the title when it was starred, the kind, and the time in milliseconds since 1970 (UTC) |
| `heading_stars` | Stars of individual headings use the same fields as `stars`. The `id` is the entry id, a `#` and the heading anchor. The title includes both names. |

Each part except `cast_iron_backup` can be missing. Then the file holds nothing of that kind.

[Saved searches](decisions/2026-12-28-local-saved-searches.md) stay in the original
browser profile. A backup omits their names and filters. Restoring a file leaves existing searches intact.

**Settings:** `theme` is `system`, `light` or `dark`. `spell_density` is `compact` or `wide` (the name
`Expanded` in the app). `auto_update_check` is `true` or `false`.

**Tools:** the record is what the tool itself saves, with its own version number inside. The readers of old
records stay in the app: `attack_routine` in `crates/web/src/attack_routine/saved.rs`, `spellcasting` in
`crates/web/src/spellcasting.rs`, `fractional_bonuses` in `crates/web/src/fractional_bonuses/saved.rs`,
`encounter_builder` in `crates/web/src/encounter/saved.rs`, `racial_traits` in `crates/web/src/picks.rs`. A
record that was damaged on the device is a
JSON string with the damaged text. A tool that keeps several things, such as several encounters, keeps them
in its one record.

## How a file is read

1. A file above 32 MB, an empty file and a file that is not a backup are refused.
2. A higher number in `cast_iron_backup` is refused with the advice to update the app. Nothing else in such
   a file is read.
3. Every part is checked before anything is written. One wrong star, id, book list or tool name refuses the
   whole file. A book id cannot appear in both the on and off lists.
4. What is only unknown is no error. A star with an unknown id or kind is kept. The record of an unknown
   tool is kept, and the next backup holds it again. An unknown setting, an unknown part, and a record that
   its tool cannot read are named and left out.

## Rules for a change

- **Never change what a name or a value of format 1 means.** The app reads format 1 for good. The test
  `the_first_format_reads` holds a file of it.
- **A new tool** needs a row in `TOOLS` and the key `tool:<name>` in the store, where `<name>` is its name in
  the file (`a-z`, `0-9`, `_`). An app from before the tool already keeps its record under that key. The
  format number stays.
- **A new setting or a new part** also keeps the number. An older app names it and leaves it out.
- **A new number** is only for a change that an older app would read wrongly. Add its reader beside the old
  one, a file of the new format for the tests, and a section on this page.
