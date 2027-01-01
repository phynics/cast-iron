# German source review for offline packs

2027-01-01 · [Source review #1438](https://github.com/phynics/cast-iron/issues/1438) · [Publication decision](../decisions/2027-01-01-german-source-publication.md)

This is the project's publication assessment. It records missing evidence without
assuming either source prohibits reuse. No requests below have been sent.

## Evidence by source

| Source | Evidence checked | What would change the decision |
| --- | --- | --- |
| [Foundry German 11.5.2](https://gitlab.com/arkanamirium/foundryvtt-pf1e-de/-/releases/11.5.2) | Rechecked the release archive against the [prior audit](german-pf1.md). The manifest has no license field. The bundled OGL §15 names the license, SRD and Foundry. The repository's [ISC declaration](https://gitlab.com/arkanamirium/foundryvtt-pf1e-de/-/blob/11.5.2/package.json) does not identify the covered translation fields. | Match each pack and field to its source edition, author or predecessor, grant, designation and notices. Ask separately about the name index. Keep code, artwork and styles out. |
| [German PRD](https://prd.5footstep.de/Open-Game-License) | The site designates mechanics as open and excludes Product Identity. The [FAQ §§1.6 and 1.23](https://prd.5footstep.de/FAQ/Deutsches-PRD-und-Nutzungsrechte) describes a revocable permission and the possibility of a project-specific backup. | Obtain a dated export with page revisions and edition keys. Confirm scope for corrections, downstream distribution and old offline versions. Obtain the applicable German §15 notices for each book. |

The local Foundry ZIP SHA-256 is
`9be0f3a3f3e2b8adaea180bcebcc47addf429f2fe457a397dbb49643a87222d3`.
The German PRD has no pinned export here. Record page URLs and observation dates
for research. A live page alone cannot identify the revision installed by a reader.

## How to evaluate an answer

1. Preserve the dated answer and supporting documents privately. Record who can
   authorize the material and whether the answer covers predecessor work and
   third-party text. Seek clarification or legal review for conflicting terms.
2. Identify the source snapshot, book, printing, stable record or page ID and exact
   fields. Separate names and aliases from rules prose, display values, tables,
   corrections and editorial annotations. Exclude unclassified material.
3. Record the applicable grant, OGC designation or separate permission, exclusions
   and exact notices. Check whether the evidence covers public Git history,
   downloadable packs, downstream reuse and retained offline versions. Follow the
   [project licensing record](../../LICENSES/README.md) for attribution.
4. Link the decision to the source revision and applicable notice in the
   [pack provenance](../language-pack-format.md). Keep editorial review by English
   ID and digest separate. Recheck changed source material against the scope
   before carrying any clearance forward.

For example, if evidence covers only independently translated spell names in one
book, use it only for those titles and their approved lookup keys. Keep the body
in English unless its particular source is cleared too. A reviewed match for
one printing does not cover its revisions.

## Draft requests

### Foundry German maintainers

Wir entwickeln Cast Iron, ein kostenloses, inoffizielles PF1-Nachschlagewerk
für die Offline-Nutzung. Für pf1e-de 11.5.2 möchten wir die Herkunft der
deutschen Texte je Kompendium und Feld nachvollziehen. Welche Namen,
Beschreibungen und Tabellen wurden eigenständig übersetzt, welche stammen aus
Vorgängerprojekten, von Ulisses oder aus anderen Quellen? Welche Ausgaben,
Freigaben der Mitwirkenden, Kennzeichnungen als Open Game Content und
Copyright Notices nach Abschnitt 15 gelten jeweils?

Umfasst der ISC-Hinweis auch Daten? Dürfen wir die englisch-deutschen
Namenszuordnungen separat weitergeben? Bitte geben Sie an, welche Teile wir
außerhalb von Foundry in einem öffentlichen Git-Archiv und in optionalen
Sprachpaketen zur dauerhaften Offline-Nutzung weitergeben dürfen und welche
wir ausschließen müssen.

### German PRD maintainers

Wäre für Cast Iron ein datierter Export der deutschen PF1-Regeltexte ohne
Bilder, Layout und Programmcode möglich? Für den Abgleich mit den englischen
Ausgaben benötigen wir möglichst stabile Seitenkennungen, Weiterleitungen,
Revisionsstände, Quellenbände und Hinweise zu redaktionellen Korrekturen.
Welche Inhalte sind von einer Weitergabe ausgenommen? Wer kann die Freigabe
für Korrekturen und eigene Ergänzungen bestätigen?

### Ulisses Spiele

Welche deutschen PF1-Ausgaben und Inhalte des Deutschen PRD dürfen wir als
strukturierte Daten in einem öffentlichen Git-Archiv und in kostenlosen,
optionalen Offline-Sprachpaketen weitergeben? Bitte nennen Sie je Ausgabe
die Kennzeichnung als Open Game Content, die vollständigen Copyright Notices
nach Abschnitt 15 und die ausgeschlossenen Inhalte. Gilt dies auch für
Namenslisten, Tabellen und Berichtigungen? Wie wirkt sich „bis auf Widerruf“
auf bereits veröffentlichte Versionen, dauerhaft gespeicherte Kopien und
deren Weitergabe durch Dritte aus?
