# Localizing PF1 rules in Cast Iron, starting with German

Research on 2026-12-26 against app commit `9d165750` and [corpus v1.0.0](../../sources/corpus.toml). This is a feasibility study. No German rules have been added. The licensing assessment is due diligence for planning, not legal advice.

**Recommendation.** Pursue the Deutsches Pathfinder Referenz-Dokument (DPRD) for German rules. Ask for its export and German publication notices before importing. Prove bilingual lookup and offline reading on a small Core Rulebook sample. Keep one rule identity, with language and edition recorded separately. Make each language an optional download from the first pilot. Keep translation data out of both the app shell and the default English library. Defer interface translation.

## 1. Which German text could we distribute?

### First choice — the German PRD

[Paizo identifies Ulisses Spiele](https://store.paizo.com/pathfinder-grundregelbuch-pdf/) as responsible for the German Core Rulebook translation. The [DPRD introduction](https://prd.5footstep.de/) describes the reference as official and the [rights FAQ §§1.2–1.7, 1.10](https://prd.5footstep.de/FAQ/Deutsches-PRD-und-Nutzungsrechte) explains that fans maintain it with publisher approval. It expressly discusses distributing works based on the German rules. This is affirmative evidence about the **translation itself**, stronger than inferring rights from free web access or the English original.

The [DPRD license page](https://prd.5footstep.de/Open-Game-License) designates mechanics as Open Game Content (OGC), excludes Product Identity and reproduces OGL 1.0a. That fits Cast Iron's [existing licensing model](../../LICENSES/README.md). Scope the first import to clearly designated mechanics. Exclude setting prose, protected names, art, branding, site code, layout and unclassified editorial additions. Review mixed entries individually. Do not assume a German book, fan annotation or linked tool has the same designation as the DPRD.

**Two unresolved questions matter for a permanent offline archive.**

1. The introduction and FAQ §1.6 say “bis auf Widerruf” (until revoked). OGL §4 describes a perpetual grant and §2 bars extra terms. I found no publisher clarification resolving whether withdrawal would concern future availability, separate permissions or existing releases. Get dated confirmation covering the intended snapshot, redistribution, downstream reuse and retained offline copies. Escalate conflicting terms for legal review. A promise to delete every installed copy would be impractical.
2. The DPRD notice list includes the English Core Rulebook. I could not identify a separate German Core translation notice there. [Ulisses's own PF1 publication, page 2](https://ulisses-spiele.de/wp-content/uploads/2022/10/PF1-UnterPiratenSpielerleitfaden-2012.pdf#page=2), includes a German-edition credit in its copyright notice. That illustrates why the edition matters. It supplies no notice for Core. Obtain the applicable notices and confirm how to attribute DPRD corrections. Do not invent a German notice or use the FAQ §1.27 storefront boilerplate as permission.

### Alternatives and their limits

| Route | What it offers | What would make it usable |
|---|---|---|
| [Foundry German Compendia](https://foundryvtt.com/packages/pf1e-de) | Structured translations keyed by English names. The best technical candidate for rapid matching. | The [README](https://gitlab.com/arkanamirium/foundryvtt-pf1e-de/-/blob/138116adc0ba446a0cc5653a6a3325e3b8008503/README.md) invokes Community Use and credits a predecessor. [OGL.txt](https://gitlab.com/arkanamirium/foundryvtt-pf1e-de/-/blob/138116adc0ba446a0cc5653a6a3325e3b8008503/OGL.txt) lists the OGL, SRD and Foundry in §15. I found no clear designation and complete PF1/German notice chain for these JSON translations there. Ask for per-pack origins, contributor permissions and notices before reusing data, including name mappings. |
| German books directly from Ulisses | Edition-specific citations and printed order. Useful to resolve omissions and errata. | Inspect each legally obtained book's own designation and §15. Ask for licensed structured files if possible. A PDF purchase alone does not establish redistribution rights. Expect column, table and hyphenation repair. |
| Commission an independent German translation | Best fallback if German source rights remain unclear. Start with a short glossary and the most useful spells. | Translate only verified English OGC under OGL §§1, 4–8. Record translator rights, designation and notices. Avoid copying existing German wording. Budget for German PF1 editorial review and terminology differences from published books. |

[Paizo's Community Use Policy](https://downloads.paizo.com/CommunityUsePolicy.pdf) and the [project audit](licensing-audit.md) govern separate permitted uses of Paizo material. Keep the project free and unofficial, with the required notice. Do not rely on the DPRD FAQ's historical registration instructions, claim compatibility, or assume Paizo can license someone else's German prose.

### Request to make before acquiring a dataset

The [DPRD FAQ §1.23](https://prd.5footstep.de/FAQ/Deutsches-PRD-und-Nutzungsrechte) declines direct database access but offers to consider a backup. Approach the maintainers for a dated rules-only export, page IDs, redirects, source keys, revisions and exclusions. Ask Ulisses to confirm the license, including corrections and attribution. No one was contacted for this study.

> Können Sie bestätigen, welche deutschen PF1-Regeltexte des DPRD einschließlich redaktioneller Korrekturen unter der OGL 1.0a zur Weiterverbreitung freigegeben sind? Wir möchten sie in einem öffentlichen Git-Repository als strukturierte Daten und in einer kostenlosen, inoffiziellen Offline-App einschließlich dauerhaft gespeicherter älterer Versionen anbieten. Was bedeutet „bis auf Widerruf“ für bereits veröffentlichte Fassungen und deren Weitergabe? Welche Copyright Notices gemäß Abschnitt 15 und welche Ausschlüsse gelten je Band? Wäre ein datierter Export der Regeltexte mit Quellenangaben möglich?

For every released subset, preserve exact applicable copyright notices and add required original contributions (§6), identify OGC (§8), include the complete license (§10) and avoid endorsement (§§7, 11). Check the public data repository, installed library and standalone HTML separately. Put source attribution, dataset pins, license references and exclusions through the [corpus records](../corpus-format.md) and update the [license guide](../../LICENSES/README.md). Keep restricted source snapshots outside public Git.

## 2. What the app would need

A reader who knows a German name could find the English rule before any German rule text is available. The [search engine](../../crates/search/src/lib.rs) already accepts alternate names and can show the matched name. A first experiment could load a small index of cleared German names from an installed pack alongside the English search documents and measure whether both names return one result. This provides lookup only. Check the [in-place lists](../../crates/web/src/list_filter.rs) separately, since filtering rows by name is a different path from full search. Keep the German names out of the legacy ID map.

For reading in German, try a small set of complete translated entries in a verified optional pack alongside the English library. The [catalog](../../crates/schema/src/lib.rs) has one title per entry. Resolve the displayed title consistently in results, previews, bookmarks and the entry itself. Keep [entry links, anchors, book IDs and filter values](../../crates/web/src/route.rs) stable across languages. Map each translation to a specific printing and revision. When only another printing has a translation, show the selected English rule with a language label. Give German passages `lang="de"` under the [English document](../../web/index.html). Translating menus, errors and [fixed English dates](../../crates/web/src/fmt.rs) is separate work.

Two places where a text substitution could mislead a reader are [race summaries](../../crates/web/src/race_summary.rs), which read English sentences to find bonus languages, and [spell rows](../../crates/web/src/spell_row.rs), which recognize `1 standard action` and omit it. Keep the inputs to these calculations stable. Where facts agree across editions, translate their display labels. Where the German printing differs, show its printed wording and withhold any unverified summary.

### Delivery and checks for a pilot

- Install a small German pack, switch offline, remove it and confirm that the English library and saved data remain usable. Repeat with a second pack. Test interrupted updates, corrupt downloads and older English-only installations.
- The [scanner](../../crates/search/src/text.rs) folds `ä/ö/ü` to `a/o/u` and `ß` to `ss`. Try `Rüstung`, `Rustung` and `Ruestung`. The third spelling needs separate handling for an exact normalized match. Check highlights against the original text, compound names, English ranking regressions and snippets in the language that matched.
- In airplane mode, open an existing bookmarked section, switch language, follow a reference to an untranslated entry and go back. Verify the section, book selection and saved worksheet still refer to the same rules. Check long German names on a narrow screen and confirm no requests leave the device.

### How language selection should work

Offer English and “Deutsch, with English fallback” as an explicit local preference. Show coverage by book and type before selection. A German result should show its English name for bilingual tables. An English-only result should say so before opening. Keep both names searchable in either mode. A shared link opens the same rule in the recipient's preferred language. Preserve anchors through explicit mappings when headings change. If no corresponding section exists, open the original section in English.

Extend [compiler search aliases](../../crates/content-compiler/src/pipeline.rs) from a reviewed term table. Check whether alias hits trigger section jumps. Give exact title matches priority over body mentions. Add German full text only when the index can identify the language and location of a hit. Generate snippets from the matching text. Keep a separate German search fixture alongside the English golden. Localize generated field labels, units as printed, filter labels and sorting while preserving internal keys. German grammar and plurals will need message templates if the interface follows.

### Optional language packs from day one

**Download invariant.** A reader who never adds a language downloads zero translated names, rule bodies, language-specific dictionaries, fonts or indexes. The shared reader and pack manager have a small code cost that must be measured. Keep English as the installed base. Do not create separate sites, duplicate mechanics or bundle every translation in WASM.

| Artifact | Contents | When transferred |
|---|---|---|
| App shell and English library | Shared UI, pack support, existing English data and index | Normal app and library install |
| `content/packs/catalog.json` | Language names, sources, compatible releases, coverage, byte sizes and pack manifest hashes | Explicit “Add language” or “Check language updates” only. Cache the last catalog for offline reference. |
| `content/packs/de/<revision>/manifest.json` | Locale, source, immutable revision, required base hash, format versions, license records and file inventory with hashes and sizes | After the reader chooses a pack |
| Pack files | Only localized fields, titles, links, notices, search index and necessary language data, split into compressed files | Explicit install or update of that pack |

These paths are proposals relative to the app base. Keep pack files out of the base manifest's required file list. The [installer](../../crates/web/src/install.rs) iterates that list and the [standalone builder](../../crates/xtask/src/single_file.rs) embeds it. The [service worker](../../web/sw.js) already bypasses content requests. Ensure the site build publishes packs separately without adding them to the shell precache. Preserve the [existing daily check](../../AGENTS.md) of only `content/manifest.json`. A pack-only release can be discovered on an explicit catalog refresh without changing the base release.

1. **Choose.** Settings shows installed languages, preferred reading order, source, coverage and disk use. Preview the additional download and temporary storage needed. Never select downloads automatically from browser language. Offline, allow switching and removal, with an explanation for unavailable downloads.
2. **Install.** Use same-origin relative paths only. Validate compatibility and the manifest inventory before downloading. Stage files under a separate cache prefix such as `cast-iron-pack-`, outside [base cache cleanup](../../crates/web/src/content_cache.rs). Reuse the install lock, resume verified files, verify sizes and hashes and re-read the staged pack. Commit active pack pointers in one IndexedDB transaction only after verification. A failed, cancelled or quota-limited install leaves the old selection intact.
3. **Read.** Look up installed data locally. Load only the selected indexes and relevant entry chunks. If a pack has been evicted, mark it unavailable and fall back locally without fetching. Keep license notices readable offline. Removing a pack drops its pointer before reclaiming its files. Never delete notes, bookmarks or worksheet state.
4. **Update.** Pin the pilot to an exact base hash. Stage a compatible set before switching. If a pack lags the new base, let the reader retain the old set or knowingly update with that language temporarily disabled. Do not download even compatible packs without consent. Later, consider a stable compatibility identifier plus per-entry digests to avoid reinstalling packs for unrelated English edits.
5. **Prepared Cast Iron.** Keep the normal single HTML file English-only and fully self-contained. Offer an optional build parameter to embed only requested packs for offline distribution. A separate local pack import is a future alternative requiring explicit file selection and integrity checks. Avoid a network dependency when opening from disk.

**Acceptance test.** Compare two builds from the same English pin, one publishing zero packs and one publishing German and French. Require identical base library and shell payloads when only pack data changes. Inspect transferred URLs and compressed bytes on a clean install, then after adding German alone. Confirm no French payload, no automatic pack fetch on restart or daily check, no network during offline lookup and no loss of German when another pack fails. Track the [existing budgets](../../sources/size-budget.toml) for base and WASM, plus per-pack transfer size, installed storage, largest decoded chunk and peak memory with two selected indexes. Report aggregate hosting size separately. Browser download savings do not shrink the Pages deployment itself.

## 3. Converting German material to the corpus

### Measured overlap with the fan project

I downloaded the [pinned data archive](https://github.com/phynics/cast-iron-data/tree/6e7cb3c784b15fdbf5291da63ae057a363bb0991) and reproduced the [tree hash](../../sources/corpus.toml). It contains 32,247 entries, of which 2,759 list `core-rulebook` in `source_ids`. These are corpus records, including derived entries. They do not count German pages or prove that every field comes from Core.

I compared the [spell JSON](https://gitlab.com/arkanamirium/foundryvtt-pf1e-de/-/blob/138116adc0ba446a0cc5653a6a3325e3b8008503/translations/pf1.spells.json) (3,029 keys) and [feat JSON](https://gitlab.com/arkanamirium/foundryvtt-pf1e-de/-/blob/138116adc0ba446a0cc5653a6a3325e3b8008503/translations/pf1.feats.json) (313 keys) to all corpus entry files. To reproduce, parse the TOML front matter under every entries subdirectory, group by `kind`, and count each entry whose exact case-sensitive English title is a key in the corresponding JSON `entries` object. For the last column require the title to occur only once across the entire English kind, even for the Core rows.

| Corpus selection | Entries | Exact key matches | Also unique within kind |
|---|---:|---:|---:|
| Core spells | 652 | 582 | 582 |
| Core feats | 176 | 172 | 105 |
| All spells | 3,030 | 2,790 | 2,788 |
| All feats | 3,659 | 354 | 210 |

These numbers measure candidate generation only. Multiple English records can hit the same German key. Five Core spell matches even had identical German and English name strings. A mismatch may be mere word order, such as “Greater Arcane Sight” versus “Arcane Sight, Greater”. A hit may conflate a base feat and an extension. The DPRD has no measured coverage here. Repeat the inventory against its own export before estimating the full job.

### Two conversion examples

- [Feuerball](https://prd.5footstep.de/Grundregelwerk/Zauber/Feuerball) maps to [Fireball](https://github.com/phynics/cast-iron-data/blob/6e7cb3c784b15fdbf5291da63ae057a363bb0991/entries/spell/fireball.md), `ref/spell/fireball`. Map Hervorrufung to the evocation key and HXM/MAG to Sorcerer and Wizard at level 3. The English entry also lists Arcanist, Bloodrager, Magus and Occultist. **All six are supported by the German rules.** The later [Kampfmagus](https://prd.5footstep.de/Ausbauregeln-Magie/Kampfmagus), [Blutwüter](https://prd.5footstep.de/Ausbauregeln-VI-Klassen/Klassen/Blutw%C3%BCter) and [Okkultist](https://prd.5footstep.de/Ausbauregeln-VII-Okkultes/Klassen/Okkultist) class pages list Feuerball. The [Arkanist](https://prd.5footstep.de/Ausbauregeln-VI-Klassen/Klassen/Arkanist) uses the Sorcerer/Wizard list. Even the Core page's category tags add Magus and Bloodrager. Keep one class list across languages. A page's scope tells us where to find evidence, not which associations to delete. Preserve the six-metre radius, German component symbols and W dice notation. A literal conversion from 20 feet would give 6.096 metres and misquote the rule.
- [Heftiger Angriff](https://prd.5footstep.de/Grundregelwerk/Talente/Heftiger-Angriff) maps to [Power Attack](https://github.com/phynics/cast-iron-data/blob/6e7cb3c784b15fdbf5291da63ae057a363bb0991/entries/feat/power-attack.md). Match Strength 13 and base attack bonus +1 as checks. Preserve the benefit's conditional modifiers and timing. Keep prerequisites and benefit consistent between structured fields and body. Do not propagate the text to the separate stamina or alternative rules records in the [published ID list](../../sources/published-ids.txt).

### Proposed data contract and workflow

1. **Inventory.** Pin the approved export and hash, record book, edition, revision, original locator and rights basis for every page or section. Track approved, excluded, unresolved and missing separately. Count both German source units accounted for and English targets covered. A single page can contain many rules.
2. **Align.** Maintain a reviewed crosswalk from source ID and fragment to permanent entry ID and section. Use English keys where licensed, then bilingual terms, book, kind, school, level, prerequisites and link neighbourhood as evidence. Permit splits and merges explicitly. Route collisions, conflicting values and apparent errata to a German-speaking PF1 reviewer. Never automatically merge a mechanical difference.
3. **Store.** Add a proposed parallel tree such as `locales/de/entries/spell/fireball.md` in cast-iron-data. Key each translation by the original ID, source edition and a digest of the English fields reviewed. Include German title, citation, provenance, license references, localized display fields and body. Keep German publication metadata distinct from English book membership and page numbers. A German-only rule needs separate identity review. An untranslated rule needs no duplicate file.
4. **Parse.** Convert source markup offline into [supported blocks and inline nodes](../corpus-format.md). Resolve references by source ID and fragment. Retain German link labels. Handle nonbreaking spaces, decimal commas, table headers, emphasis, abbreviations and dice. Foundry descriptions contain HTML and embedded compendium references. Resolve them explicitly or flag them. Reject unknown constructs and account for omissions in coverage. Never render upstream HTML. Verify printed order independently against [book-order evidence](book-order-evidence.md).
5. **Compile.** Extend the [corpus reader and writer](../../crates/corpus/src/entry.rs), [validation](../../crates/corpus/src/check.rs) and [compiler](../../crates/content-compiler/src/corpus_build.rs). Make locale files explicit in the corpus format so older tools cannot silently drop them. Validate foreign keys, citations, notices, links and required fields. Use the same canonical mechanics in every language. Treat missing source coverage as unknown and require positive contradictory evidence before recording a rules discrepancy. Fail or withhold stale translations when reviewed source fields change. Build sorted, deterministic artifacts. Bump the relevant corpus, schema or search format for breaking changes and test older installed data.
6. **Review and release.** Round-trip each localized record, compare builds byte for byte and audit links, tables, numerical values and exclusions. Measure bytes against the [budgets](../../sources/size-budget.toml). Run the [repository checks for the affected files](../../AGENTS.md), including content compilation, search golden review on a pin and one targeted browser spec. Include upgrade and offline cases in that spec. Follow [release procedures](../releasing.md) separately.

## 4. Supporting every available localization

The long-term target is every PF1 localization we can legally redistribute, including partial fan translations. Use German to test ingestion and a second language to test whether the design generalizes. Do not require a complete translated library or translated interface for a language to be useful.

### One rule, multiple sources and languages

- **Identity and mechanics.** Keep one graph of rule IDs, class access, numerical facts, prerequisites, relations and filter keys. Store localized names, text, printed units, source references and section mapping separately. Keep rules independent of which language packs are installed. Existing strings sometimes mix mechanics and presentation. Extract shared facts incrementally where display or computation needs them.
- **Language and source.** Use [BCP 47 tags](https://www.rfc-editor.org/rfc/rfc5646) for language, script and region. Keep publisher, translation project, edition and revision in a separate source ID. Two teams may translate the same book into the same language. Maintain an explicit preferred source per book, preserve alternatives and never silently splice competing translations into one passage.
- **Fallback.** Resolve a reader's ordered installed preferences, then approved parent locales, then English. For example, a reader may prefer German, then French, then English. Label the actual language and source. Fall back as a whole entry for prose. A title-only translation can still aid lookup. Keep interface language independent. Shared links, character data and bookmarks never depend on a pack.
- **Retrieval.** Store search data per locale and load only selected indexes. Merge hits by rule ID and show the matching name. Use configurable normalization, word segmentation, sorting and direction. Test accents, scripts without spaces, right-to-left layout and mixed-direction dice strings with original fixtures. Prefer system fonts and test offline glyph coverage. Avoid applying German transliteration rules globally.
- **Distribution.** Publish each pack independently under the optional install contract above. Avoid a release matrix of every possible language combination.
- **Onboarding.** Each source needs its own license review, acquisition method, parser, glossary, reviewer, update owner and coverage ledger. Normalize all adapters into the same intermediate records and run the same identity, rights, round-trip and offline checks. Maintain separate counts for translated names, complete bodies and reviewed editions by book and type. A locale with three translated books should be able to ship independently of all others.

### Next sources to investigate

This shortlist tests different acquisition and language problems. It is not a census or clearance of all translations.

| Candidate | Evidence and next check |
|---|---|
| French | [Pathfinder-fr exports](https://www.pathfinder-fr.org/Wiki/Db.Default.aspx) document Git, XML and structured JSON/CSV data. The license section describes free non-profit reuse with explicit logo and web-address acknowledgments. Clarify whether text-only credit suffices and how separate terms interact with OGC and downstream redistribution before adoption. Do not add logos. |
| Italian | [Giochi Uniti announced an Italian reference document](https://www.giochiuniti.it/pathfinder-gdr-reference-document-edizione-italia-e-adesso-online/). Verify current access, edition, exact designation and export rights with the publisher. |
| Spanish | [Paizo lists the translated Core Rulebook](https://store.paizo.com/pathfinder-juego-de-rol-reglas-basicas-pdf/). Seek Devir's edition-specific OGC declaration and source files. |
| Brazilian Portuguese | [Paizo announced the Brazilian release](https://paizo.com/blog/portuguese-pathfinder-launches-in-brazil). Record the actual regional edition and check which books followed. |
| Russian | [Hobby World lists the earlier Core book](https://hobbyworld.ru/pathfinder-nastolnaja-rolevaja-igra-osnovnaja-kniga-pravil-2017). Verify its notices and test Cyrillic lookup independently from Latin transliteration. |
| Chinese | The [Chinese PF1 wiki](https://pf1.huijiwiki.com/wiki/%E6%B3%95%E6%9C%AF%E4%B9%A6) is a discovery lead. Verify contributor rights and script coverage before considering any text. |
| Japanese | [PRDJ](https://w.atwiki.jp/prdj/pages/1.html) and the [PF1 Foundry project](https://foundryvtt.com/packages/pf1eja) are discovery leads. Check authorship and grants independently. Use Japanese to test segmentation and reading variants early. |

Before scaling, maintain a source register across publishers and fan projects, including unavailable and declined sources. Track each source independently through discovery, rights review, sample mapping, native-language review and publication. Adding another approved locale should require data and its adapter, with app changes only when a new script or linguistic requirement exposes a missing capability.

### A pilot with a stopping point

Start with 20 spells, 10 feats and one linked rules table from Core. Include a name collision, a spell family, metric distances, prerequisites, an untranslated destination and a deliberately stale translation. Until rights are settled, exercise the pipeline with original test fixtures. Test lookup before adding full bodies.

Proceed to a larger book only when every pilot item has a reviewed source, rights basis and target, no unexplained changes to mechanics, no broken references, and offline fallback and old bookmarks work. Record minutes per record by kind, automatic candidates accepted, cases needing editorial judgment, compressed bytes and peak search memory. Use those measurements to price the next batch. A reliable whole-library estimate needs the export and this review sample. If text clearance stalls, ship only independently cleared terminology for lookup or fund an independent OGC translation.
