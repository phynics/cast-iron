# Cross-checking the corpus

How to compare the corpus with outside datasets, what to do with a difference, and when a
difference goes to print or to the owner. The approved datasets and the first results are in
[research/cross-check-sources.md](research/cross-check-sources.md). The rule behind this page is the
decision [outside datasets are witnesses](decisions/2026-11-24-outside-datasets-are-witnesses.md).

Three terms:

- **Witness:** an approved outside dataset. It can be wrong.
- **Candidate:** a difference between the corpus and a witness. It is not yet an error.
- **Print check:** reading the printed book. Only a print check confirms an error.

## When to run a comparison

| Trigger | What to compare |
|---|---|
| A corpus tag changes the fields of a kind in bulk (a script rewrote them) | That kind, before the tag is pinned |
| A corpus pin in this repository | The kinds the tag changed, after the pin |
| Before a release promotion | Every compared kind, once, against the release candidate |
| A reader or reviewer reports a wrong value | That entry, plus the other entries of the same book and kind |
| A new witness is proposed | The three admission checks in the decision, then a full first run |

Do not run a comparison for a change that touches no compared field: body prose, book order,
citations, the client.

## The steps

Work through the steps in order. Stop at the first step that settles the candidate.

1. **Compare.** Run the script on the corpus and the local snapshots:

   ```sh
   cargo xtask fetch-sources
   python3 -I scripts/cross-check.py .cache/sources/cast-iron-data <snapshot dir>
   ```

   It writes to `generated/cross-check/` (never commit it); a third argument names another
   directory, and `--kind spell` (repeatable: `feat`, `item`, `affliction`, `creature`, `trait`,
   `racial_trait`) limits the run. The snapshot directory holds:

   - `spells.csv`, `feats.csv`, `magicitems.csv` and `afflictions.csv`: the community sheets;
   - `open-reference/`: a checkout of the PSRD data repository, for creatures;
   - `pf1e-content/`: a checkout of the Foundry module, for trait and racial trait titles.

   A kind without its snapshot is skipped, and `summary.txt` names it. The output:

   - `<kind>.tsv`: the candidates, with the review columns (`id`, `field`, `corpus`, `witness`,
     `witnesses`, `print`, `book`, `page`, `action`), then `class`, `title` and `match`.
   - `<kind>-names.tsv`: sheet names with no corpus entry, and ambiguous matches. An ambiguous
     name is reported, not guessed.
   - `summary.txt`: the corpus commit and tree hash, the SHA-256 of each snapshot, the counts per
     field and class, and known differences that matched no row.

   Titles match in three passes (normalised title, the set of words, the title without
   brackets), then one pass that ignores spaces, because the sheets drop and add them. When
   several entries have one title, a `revision` entry gives way to the original, then the
   sheet's source book picks one. A mythic feat matches the mythic row. The script compares
   these values:

   | Kind | Witness | Compared |
   |---|---|---|
   | Spell | Community sheet | School, levels, casting time, components, range, duration, saving throw, spell resistance |
   | Feat | Community sheet | Types, prerequisites, prerequisite feats |
   | Magic item | Community sheet | Price, cost, caster level, slot, aura, weight |
   | Affliction, and poisons filed as items | Community sheet | Type, delivery, save, onset, frequency, cure |
   | Creature | PSRD data | CR, type, size, alignment, inside the same book. An entry imported from the PSRD data is counted and not compared |
   | Trait | Foundry module | Title only |
   | Racial trait | Foundry module | Title only, inside the same race. A trait counts as found when its race's page has the name as a label or in its text |

   A missing trait lists the corpus entries of the same base title as candidates, because the
   witness puts a region or a faction in the brackets where the corpus puts a book.
2. **Sort each candidate into one class.**

   | Class | Example | Next step |
   |---|---|---|
   | Format only | `10 min./level` against `10 minutes/level`; `30 feet` against `30 ft.` | Drop it. Add the pattern to the comparison's normalisation |
   | Witness defect | A title with a missing space; a truncated cell | Drop it |
   | Coverage | The witness lacks a book or a class column | Drop it. Record the gap once for the witness |
   | Corpus typo | `conecentration`; `1 round/leve` | Step 4 |
   | Value conflict | Level 2 against level 3; 360 days against 60 days | Step 3 |
   | Title conflict | Two spellings of a title | Step 3 |
   | Missing entry | A name with no corpus entry of that kind | Step 3 |

   The script assigns these classes, and four more: `missing in corpus` (the witness has a value
   and the corpus field is empty), `dismissible marker` (only the `(D)` differs), `corpus varies`
   (a family entry says `varies` and the witness gives one value) and `wording` (prerequisites
   that differ only in filler words). Format-only and coverage differences are counted in the
   summary and not listed. A changed standard spell range (close, medium, long) is a witness
   defect.

3. **Weigh the witnesses.** Count only independent witnesses (the source page says which ones share
   an origin).

   | Evidence against the corpus | Priority |
   |---|---|
   | Two independent witnesses agree with each other | High: check print first |
   | One witness, and the corpus value also breaks a pattern (a "greater" spell below its base spell, a value equal to a neighbouring entry's) | High |
   | One witness | Normal |
   | Witnesses disagree with each other and with the corpus | Normal; print is the only way to settle it |

4. **Check print.** Read the entry in the printed book: the book and page of its `[[sources]]` row.
   When the entry has several printings, read each; a later printing can change a value, and then
   both values are right for their book.
5. **Record the result**, whichever way it went:
   - **Print agrees with the witness:** fix the corpus in a pull request on the corpus repository.
     Cite the book title and the page in the pull request. Change `title` or the field, never the
     `id` or the file path.
   - **Print agrees with the corpus:** comment on the ticket, and add the row to
     [`scripts/cross-check-known.tsv`](../scripts/cross-check-known.tsv) (entry id, field, corpus
     value, book and page) so the next run does not report it. The row returns when the corpus
     value changes.
   - **Print agrees with neither:** fix the corpus to print.
6. **Close the loop.** After the corpus tag is pinned here, run the comparison for that kind again.
   The fixed rows must be gone and no new row may appear for the entries the fix touched.

A fix changes both copies of a value. Most typed fields also appear in the body stat block, and
`corpus-check` fails when the two disagree.

## Tickets

- Candidates go to the corpus tracker, grouped by kind and class, not one ticket per row. A group
  of more than about 30 rows gets a review file (a TSV under `scripts/` in the corpus repository,
  named for the ticket) with the columns `id`, `field`, `corpus`, `witness`, `witnesses`, `print`,
  `book`, `page`, `action`.
- The ticket names the witness and its snapshot (commit or download date). It does not quote
  witness text beyond the value compared.
- Public text cites the book title and page. It does not cite a website, a file path or a file
  name as the authority for a fix.

## When to escalate to the owner

Stop and ask before acting when:

- **The fix is not a value correction.** Adding an entry, adding a publication, changing which
  books an entry belongs to, or merging two entries.
- **Printings disagree.** Two printings of one book, or a book and a later book that reprints the
  entry, give different values, and no `revision` relation models it yet.
- **Print looks wrong.** The printed value is an evident misprint, or official errata changed it.
  The corpus follows print unless the owner decides otherwise for that entry.
- **A name is involved.** A witness uses another name for the same text. Check first that the
  witness is not replacing a Product Identity name; never rename toward a generic name.
- **No print copy is available** for the book.
- **A pattern appears.** The same error shows in many entries of one book or one import batch. That
  is an import defect: it needs a script and a review file, not row-by-row fixes.
- **A witness turns out unreliable or derived.** More than half of its candidates for a kind fail
  the print check, or it proves to copy another witness.

Everything else, a reviewer of the corpus pull request can approve.

## What never happens

- A witness value is never copied into the corpus without a print check.
- No witness text enters the corpus, the app or a ticket.
- An `id` never changes because its title was misspelled.
- A comparison never runs in the build, in CI or at runtime. It reads local snapshots only.
