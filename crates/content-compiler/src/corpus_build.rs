//! The library that the plain-text corpus describes.
//!
//! [`build_from_corpus`] reads a corpus directory (`docs/corpus-format.md`) and runs the stages
//! that derive everything the corpus does not store: relations, spell lists, coverage (from the
//! entries, `exclusions.toml`, and `history.toml`), search aliases and facets, and the alias
//! file. [`crate::pipeline::package`] then writes backlinks, the catalog, the search index, and
//! the manifest.
//!
//! The corpus is the source of truth.

use crate::access;
use crate::book_slots;
use crate::corpus_coverage;
use crate::creature_rows;
use crate::family_rows;
use crate::favored_options;
use crate::hazard_rows;
use crate::pipeline::{
    ALIASES_FILE, Failure, Library, Outcome, canonical_facets, check_no_markup_leaks, failure,
    package, search_aliases,
};
use crate::price_rows;
use crate::published;
use crate::race_facts;
use crate::relations;
use crate::rule_lists;
use crate::stat_terms;
use crate::{lists, text};
use cast_iron_corpus::Corpus;
use cast_iron_corpus::equipment_rows;
use cast_iron_schema::{DatasetRef, RelationCoverage, RuleEntry, SourceInfo};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// Reads the corpus at `dir` and derives the library. Every problem the corpus check finds is
/// returned together, so one run lists every file that needs a fix.
///
/// With `published` (`sources/published-ids.txt`), the build also fails when a listed id no
/// longer resolves to an entry, directly or through `aliases.toml`.
///
/// `corpus_tag` is the tag in `sources/corpus.toml`; it is display information for Settings and
/// never changes the content version.
pub fn build_from_corpus(
    dir: &Path,
    published: Option<&Path>,
    corpus_tag: Option<&str>,
) -> Result<Library, Failure> {
    build_with_slots(dir, published, None, None, corpus_tag)
}

/// [`build_from_corpus`] with the share-slot guard. With `book_slots`
/// (`sources/published-books.txt`), every publication gets its permanent slot
/// (`SourceInfo.share_slot`), and the build fails when one has no line in the file.
///
/// With `legacy_sections` (`sources/legacy-sections.json`), the build checks the table of old
/// section addresses and writes it into the library (see [`crate::legacy_sections`]).
pub fn build_with_slots(
    dir: &Path,
    published: Option<&Path>,
    book_slots: Option<&Path>,
    legacy_sections: Option<&Path>,
    corpus_tag: Option<&str>,
) -> Result<Library, Failure> {
    let corpus = Corpus::load(dir).map_err(|errors| Failure {
        lines: std::iter::once(format!(
            "cannot read the corpus {}: {} error(s)",
            dir.display(),
            errors.len()
        ))
        .chain(errors.iter().take(50).map(ToString::to_string))
        .chain((errors.len() > 50).then(|| format!("... and {} more", errors.len() - 50)))
        .collect(),
    })?;
    build_loaded(corpus, published, book_slots, legacy_sections, corpus_tag)
}

/// Check and compile an in-memory corpus. The spell parity audit can substitute
/// candidate values here, before any lists, facets or entry shards are built.
pub fn build_loaded(
    corpus: Corpus,
    published: Option<&Path>,
    book_slots: Option<&Path>,
    legacy_sections: Option<&Path>,
    corpus_tag: Option<&str>,
) -> Result<Library, Failure> {
    let report = cast_iron_corpus::check(&corpus);
    if !report.problems.is_empty() {
        let mut lines = vec![format!(
            "the corpus check found {} problem(s):",
            report.problems.len()
        )];
        lines.extend(report.problems.iter().take(50).cloned());
        if report.problems.len() > 50 {
            lines.push(format!("... and {} more", report.problems.len() - 50));
        }
        return Err(Failure { lines });
    }
    if let Some(path) = published {
        check_published(path, &corpus)?;
    }
    let history = corpus.history.as_ref().ok_or_else(|| {
        failure(
            "the corpus has no history.toml; the coverage report needs the frozen import results",
        )
    })?;

    let mut entries: Vec<RuleEntry> = corpus
        .entries
        .values()
        .map(|stored| stored.entry.clone())
        .collect();
    entries.sort_by(|a, b| a.id.cmp(&b.id));
    // The corpus has no spelling for a text-node boundary; the reader already merges them, and
    // this keeps the guarantee local to the build.
    for entry in &mut entries {
        text::normalize_text_nodes(&mut entry.body);
        // Derived, never stored in the corpus: the several statistics of one creature. Only a
        // creature has them; another kind's `##` section with a `Challenge rating` row (a
        // template, a trap) is not a set.
        if matches!(entry.fields, cast_iron_schema::TypedFields::Creature(_)) {
            entry.stat_sets = cast_iron_schema::stat_sets::derive_stat_sets(&entry.body);
        }
    }
    // Read from the printed rows, never stored in the corpus (#670, #671, #672, #926).
    let mut refused_rows = Vec::new();
    for entry in &mut entries {
        hazard_rows::read(entry, &mut refused_rows);
        equipment_rows::read(entry, &mut refused_rows);
        price_rows::read(entry, &mut refused_rows);
    }
    creature_rows::read(&mut entries, &mut refused_rows);

    // `entry_count` is the number of entries whose primary publication is the source.
    let mut counts: BTreeMap<&str, u32> = BTreeMap::new();
    for entry in &entries {
        if let Some(source) = entry.source_ids.first() {
            *counts.entry(source.as_str()).or_default() += 1;
        }
    }
    let mut sources: Vec<SourceInfo> = corpus
        .publications
        .iter()
        .map(|publication| {
            publication.to_source(counts.get(publication.id.as_str()).copied().unwrap_or(0))
        })
        .collect();
    sources.sort_by(|a, b| a.id.cmp(&b.id));
    if let Some(path) = book_slots {
        let text = std::fs::read_to_string(path).map_err(|e| {
            failure(format!(
                "cannot read the published books {}: {e}",
                path.display()
            ))
        })?;
        let listed = book_slots::parse(&text).map_err(|lines| Failure { lines })?;
        book_slots::assign(&listed, &mut sources).map_err(|lines| Failure { lines })?;
    }

    // A `resolved` row supersedes the one `excluded` or `rejected` row it names: the record
    // ships, so the report lists that row as resolved instead of excluded or rejected.
    let active_excluded = corpus.exclusions.active_excluded();
    let active_rejected = corpus.exclusions.active_rejected();
    let resolved = corpus.exclusions.resolved_rows();
    let coverage = corpus_coverage::derive(
        &entries,
        &sources,
        &active_excluded,
        &active_rejected,
        &resolved,
        history,
    )
    .map_err(failure)?;

    let spell_lists = lists::build(&entries);
    // The corpus alone holds the summary lines and the race facts: an installed app refuses an
    // entry with a kind that it does not know.
    for entry in &mut entries {
        if let cast_iron_schema::TypedFields::Spell(fields) = &mut entry.fields {
            fields.summary = None;
        }
    }
    let race_facts = race_facts::take(&mut entries);
    let rule_lists = rule_lists::take(&mut entries, &spell_lists.lists.spells).map_err(failure)?;
    let stat_terms = stat_terms::take(&mut entries, &spell_lists.lists, rule_lists.lists.as_ref());
    let relations = relations::index_over(&entries, RelationCoverage::default());
    let option_groups = crate::attached::option_groups(&corpus, &entries);
    let trades = crate::attached::trades(&corpus, &mut entries).map_err(|lines| Failure {
        lines: std::iter::once(format!(
            "{} trade(s) of archetypes and class options cannot be settled:",
            lines.len()
        ))
        .chain(lines.into_iter().take(50))
        .collect(),
    })?;
    let aliases = search_aliases(&entries);
    let mut facets = canonical_facets(&entries);
    family_rows::read(&entries, &mut facets, &mut refused_rows);
    crate::habitats::read(&entries, &mut facets, &mut refused_rows);
    let favored_class_options = favored_options::read(&entries, &mut refused_rows);
    check_no_markup_leaks(&entries, &facets, &aliases, &coverage)?;

    let datasets: Vec<DatasetRef> = corpus
        .legal
        .datasets
        .iter()
        .map(|dataset| DatasetRef {
            id: dataset.id.clone(),
            repository: dataset.repository.clone(),
            commit: dataset.commit.clone(),
        })
        .collect();
    let aliases_file = corpus
        .aliases
        .as_ref()
        .map(|index| {
            // Pretty JSON with a trailing newline.
            let mut bytes = serde_json::to_vec_pretty(index).map_err(|e| e.to_string())?;
            bytes.push(b'\n');
            Ok::<_, String>(bytes)
        })
        .transpose()
        .map_err(|e| failure(format!("cannot write {ALIASES_FILE}: {e}")))?;

    let mut notes = vec![format!(
        "corpus build: {} entries from {} publications; {} excluded rows, {} rejected rows; coverage derived from the entries, exclusions.toml, and history.toml",
        entries.len(),
        corpus.publications.len(),
        active_excluded.len(),
        active_rejected.len(),
    )];
    notes.push(format!(
        "affliction, trap, weapon, armor, price and creature values, and favored class headings: {} printed row(s) refused; see refused-rows.tsv",
        refused_rows.len()
    ));
    notes.push(format!(
        "spell summary lines: {} printed, {} written for this library; {} spells say that they function like another spell",
        spell_lists.printed_lines,
        spell_lists.written_lines,
        spell_lists.functions_like.len()
    ));
    notes.extend(race_facts.notes);
    notes.extend(rule_lists.note);
    notes.extend(stat_terms.note);
    let access = access::take(&corpus).map(|(index, note)| {
        notes.push(note);
        index
    });
    let mut books = corpus.book_index();
    cast_iron_schema::books::mark_listed_children(&mut books, &entries);
    let legacy_sections_file = match legacy_sections {
        Some(path) => {
            let bytes = std::fs::read(path).map_err(|e| {
                failure(format!(
                    "cannot read the legacy section table {}: {e}",
                    path.display()
                ))
            })?;
            let table = crate::legacy_sections::parse(&bytes).map_err(|lines| Failure { lines })?;
            let (rows, found) = crate::legacy_sections::coverage(&table, &books, &entries);
            notes.push(format!(
                "legacy section addresses: {found} of {rows} still open their row; the other {} open their chapter",
                rows - found
            ));
            let (rows, found) = crate::legacy_sections::chapter_coverage(&table, &books, &entries);
            notes.push(format!(
                "legacy contents addresses: {found} of {rows} chapter rows still open their chapter; the other {} open the top of Contents",
                rows - found
            ));
            Some(bytes)
        }
        None => None,
    };
    Ok(Library {
        entries,
        relations: relations.index,
        spell_lists: spell_lists.lists,
        functions_like: spell_lists.functions_like,
        race_facts: race_facts.index,
        race_report: race_facts.report,
        rule_lists: rule_lists.lists,
        stat_texts: stat_terms.texts,
        stat_report: stat_terms.report,
        mythic_lines: rule_lists.mythic,
        access,
        books,
        option_groups,
        trades,
        legal: corpus.legal.clone(),
        coverage,
        aliases,
        facets,
        datasets,
        corpus_tag: corpus_tag.map(str::to_string),
        sources,
        notes,
        refused_rows,
        aliases_file,
        legacy_sections_file,
        favored_class_options,
    })
}

/// Fails when an id in the published-id file no longer resolves in `corpus`.
fn check_published(path: &Path, corpus: &Corpus) -> Result<(), Failure> {
    let text = std::fs::read_to_string(path).map_err(|e| {
        failure(format!(
            "cannot read the published ids {}: {e}",
            path.display()
        ))
    })?;
    let ids = published::parse(&text).map_err(|lines| Failure { lines })?;
    let entry_ids: BTreeSet<&str> = corpus.entries.keys().map(String::as_str).collect();
    let missing = published::unresolved(&ids, &entry_ids, corpus.aliases.as_ref());
    if missing.is_empty() {
        return Ok(());
    }
    let mut lines = vec![format!(
        "{} published id(s) no longer resolve; a bookmark may hold each of them:",
        missing.len()
    )];
    lines.extend(missing.iter().take(50).map(|line| format!("  {line}")));
    if missing.len() > 50 {
        lines.push(format!("  ... and {} more", missing.len() - 50));
    }
    Err(Failure { lines })
}

/// Builds the library from the corpus at `dir` and writes it to `out`, with reports in `reports`.
/// `published` is the optional published-id file (see [`build_from_corpus`]); `corpus_tag` is the
/// pinned corpus tag, also display information only.
pub fn compile_corpus(
    dir: &Path,
    out: &Path,
    reports: &Path,
    published: Option<&Path>,
    corpus_tag: Option<&str>,
) -> Result<Outcome, Failure> {
    // The lock is held from here to the end of `package`, across recovery, gates and publication.
    let lock = crate::publish::OutLock::acquire(out)?;
    crate::publish::recover_out(&lock)?;
    package(
        build_from_corpus(dir, published, corpus_tag)?,
        &lock,
        reports,
    )
}

/// [`compile_corpus`] with the share-slot guard of [`build_with_slots`].
pub fn compile_corpus_with_slots(
    dir: &Path,
    out: &Path,
    reports: &Path,
    published: Option<&Path>,
    book_slots: Option<&Path>,
    legacy_sections: Option<&Path>,
    corpus_tag: Option<&str>,
) -> Result<Outcome, Failure> {
    // The lock is held from here to the end of `package`, across recovery, gates and publication.
    let lock = crate::publish::OutLock::acquire(out)?;
    crate::publish::recover_out(&lock)?;
    package(
        build_with_slots(dir, published, book_slots, legacy_sections, corpus_tag)?,
        &lock,
        reports,
    )
}
