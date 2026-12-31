# Known gaps

For readers who want to know how far to trust the library. It describes Cast Iron 1.8.7 with data
v1.2.9: 32,349 entries from 445 publications. The evidence is in
[#1346](https://github.com/phynics/cast-iron/issues/1346).

When a ruling matters, check the book. Each entry names its book and page.

## How accurate the rules are

Five books were read in full against print, official errata and Paizo's FAQ. After the corrections,
a second reader checked a random part of them again.

| Book | Entries read | Second reading | Errors that affect play |
|---|---:|---:|---:|
| Core Rulebook | 1,671 | 225 | 1 (corrected) |
| Advanced Player's Guide, Ultimate Magic, Ultimate Combat, Advanced Class Guide | 3,133 | 225 | 0 |

**All other books were not read in full.** They still contain more errors. The last random sample of
the whole library had 300 entries, five books included. 12 of them had an error that could affect
play, and a second look suggested that the true number was nearer 19. That is 4 to 6 in 100 entries.
The errors found were corrected, and so were similar ones. No later sample measured the other books.

## Entries to check before you use them

- **Lesser Spellcasting Contract.** The spell is associated with Asmodeus. The sources disagree on
  whether the caster must worship Asmodeus. Ask the GM.
- **Blue Whale.** The statistics follow *Pathfinder* #59, p. 86. *Bestiary 5*, p. 276 prints another
  version without swallow whole. The page says so.

## What is not in the library

- Only publications in the list of books are included. **Books** in the app shows them.
- Artwork, maps and most setting prose are left out on purpose.
- Pathfinder Second Edition is out of scope.
- The import log lists 10,441 rows that were left out, from 4,977 places in the sources. Most are
  navigation, layout and duplicate references, not missing rules. The log is part of the library
  (`content/<version>/coverage.json`).

## What was not tested

- Safari on macOS, physical phones and listening with a screen reader. The tests used Chromium,
  Firefox and WebKit on Linux.
- Saved searches stay in the browser profile where you created them. Backups leave them out.

## If you find an error

[Report it on GitHub](https://github.com/phynics/cast-iron/issues/new/choose). Name the entry, the book
and the page.
