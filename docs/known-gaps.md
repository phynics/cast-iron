# Known gaps

For readers who want to know how far to trust the library. It describes Cast Iron 1.8.8 with data
v1.2.10: 32,349 entries from 445 publications. The evidence is in
[#1346](https://github.com/phynics/cast-iron/issues/1346).

When a ruling matters, check the book. Each entry names its book and page.

## How accurate the rules are

Five books were read in full against print. The readers of the four later books also used official
errata and Paizo's FAQ. After the corrections, another reader checked a random part of them again.

| Book | Entries read | Checked again | Errors that affect play found in the second check |
|---|---:|---:|---:|
| Core Rulebook | 1,671 | 225 | 1 (corrected) |
| Advanced Player's Guide, Ultimate Magic, Ultimate Combat, Advanced Class Guide | 3,133 | 225 | 0 |

The first reading found and corrected 84 entries with such errors in the Core Rulebook, and 85 in the
other four books.

**All other books were not read in full.** Expect more errors in them. The last random sample of the
whole library had 300 entries. It was taken before the five books were read in full, and before later
searches of the whole library for known kinds of error. 12 entries had an error that could affect
play, and a second reading suggested that the true number was nearer 19: 4 to 6 in 100. Another 23 had
smaller errors in wording, links, labels or page numbers. The errors found were corrected, and so were
similar ones. No later sample has measured how many errors remain.

## Entries to check before you use them

- **Lesser Spellcasting Contract.** The spell is associated with Asmodeus. The sources disagree on
  whether the caster must worship Asmodeus. Ask the GM.
- **Blue Whale.** The statistics follow *Pathfinder* #59, p. 86. *Bestiary 5*, p. 276 prints another
  version without swallow whole. The page says so.
- **Soothing Word.** The library gives ranger level 2. Another source gives 3, and the printed card
  could not be checked.
- **Fickle Winds.** The library lists a material component or divine focus, as Archives of Nethys does.
  The checked printing of *Ultimate Magic* prints no component line.

## What is not included

- Only publications in the list of books are included. **Books** in the app shows them.
- Artwork and maps are left out on purpose. So is the background text about deities, planes, factions
  and the monsters of *Monster Codex*. Rules in that text are kept.
- Pathfinder Second Edition is out of scope.
- The import log lists 10,441 rows that were left out, from 4,977 places in the sources. Most are page
  layout, navigation and links to pages that are not in this library. Some are text that was out of
  scope, had no named publication or license, or could not be converted. In the app, open **Settings**,
  **Legal and attribution**, **Coverage**.
- Saved searches stay in the browser profile where you created them. Backups leave them out.

## What was not tested

- Safari on macOS, physical phones and listening with a screen reader. The tests used Chromium,
  Firefox and WebKit on Linux.

## If you find an error

[Report it on GitHub](https://github.com/phynics/cast-iron-data/issues/new?template=data-problem.yml).
Name the entry, the book and the page.
