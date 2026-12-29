//! The tail of every compile: validate a built [`Library`], shard it, write the reports and the
//! search index, and publish a version directory and manifest.
//!
//! [`crate::corpus_build`] reads the corpus and fills a [`Library`]. [`package`] holds no
//! knowledge of where the records came from.

use crate::gzip;
use crate::printed_rows::{Refusal, refusals_tsv};
use crate::publish;
use crate::reachability::{self, Report as ReachabilityReport};
use crate::text::{blocks_text, inline_text};
use cast_iron_corpus::Changelog;
use cast_iron_schema::access::{ACCESS_FILE, AccessIndex};
use cast_iron_schema::headings::feature_heads;
use cast_iron_schema::item_slots::{ITEM_SLOTS, OTHER_SLOT};
use cast_iron_schema::race::{RACE_FACTS_FILE, RaceFactsIndex};
use cast_iron_schema::rule_lists::{RULE_LISTS_FILE, RuleLists};
use cast_iron_schema::stat_terms::{STAT_TERMS_FILE, StatTexts};
use cast_iron_schema::validate::{ValidationError, validate_derived, validate_library};
use cast_iron_schema::{
    BACKLINKS_DIR, BACKLINKS_FILE, BOOKS_FILE, Block, BookIndex, Catalog, ContentManifest,
    CoverageReport, DatasetRef, Decoded, EntryId, EntryKind, EntryStub, FAVORED_CLASS_OPTIONS_FILE,
    FEAT_PREREQUISITES_FILE, FavoredClassOptions, LegalNotices, ManifestFile, OPTION_GROUPS_FILE,
    OptionGroupIndex, RELATIONS_FILE, Rejection, RelationIndex, RelationKind, RuleEntry,
    SCHEMA_VERSION, SPELL_LISTS_FILE, SourceInfo, SpellLists, TRADES_FILE, TradeIndex, TypedFields,
    topics,
};
use cast_iron_search::{BOOK_SECTION_KIND, DocInput, IndexBuilder};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

pub const SHARD_TARGET_BYTES: usize = 512 * 1024;

/// Name of the alias file, relative to the content version directory.
pub const ALIASES_FILE: &str = "aliases.json";

/// The `feat_type` facet value of a feat that has no type (phynics/cast-iron-data#169). It is
/// one of the values of `FEAT_TYPES` in `cast_iron_corpus::check`.
const UNTYPED_FEAT_FACET: &str = "General";

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        })
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

/// What a compile reports to the caller.
#[derive(Debug)]
pub struct Outcome {
    pub content_version: String,
    pub entry_count: usize,
    pub by_kind: BTreeMap<String, u32>,
    pub total_bytes: u64,
    pub largest_shard: (String, u64),
    pub largest_entry: (String, u64),
    pub links: cast_iron_schema::LinkCoverage,
    pub rejected: Vec<Rejection>,
    pub stripped: BTreeMap<String, u32>,
    pub notes: usize,
    /// Relation, spell-list, and book-order results, as written to `coverage.json`.
    pub relations: cast_iron_schema::RelationCoverage,
    /// Size in bytes of `relations.json`, `lists.json`, and `books.json`.
    pub derived_bytes: BTreeMap<String, u64>,
    /// Reverse body-link coverage, as written to `coverage.json`.
    pub backlinks: cast_iron_schema::BacklinkCoverage,
    /// Reachability without the catch-all chapter, as written to `reachability.json`.
    pub reachability: ReachabilityReport,
}

/// A failed compile. `lines` is printed one per line.
#[derive(Debug)]
pub struct Failure {
    pub lines: Vec<String>,
}

impl From<String> for Failure {
    fn from(line: String) -> Self {
        Failure { lines: vec![line] }
    }
}

/// The content that [`package`] writes.
///
/// The builder fills every field, including the search aliases and facets, so that the
/// package step needs no knowledge of where the records came from.
pub struct Library {
    /// Entries, sorted by id.
    pub entries: Vec<RuleEntry>,
    pub relations: RelationIndex,
    pub spell_lists: SpellLists,
    /// For `lists.json`: `[position in spell_lists.spells, id]` of the spell that one functions
    /// like.
    pub functions_like: Vec<(u32, EntryId)>,
    /// `race-facts.json`, when a race has facts.
    pub race_facts: Option<RaceFactsIndex>,
    /// `rule-lists.json`, when an entry is a row of a list.
    pub rule_lists: Option<RuleLists>,
    /// `stat-terms.json`, when a creature has a line with a term that has a text.
    pub stat_texts: Option<StatTexts>,
    /// `stat-terms.tsv` of the reports.
    pub stat_report: String,
    /// Who the marked entries are meant for; `None` when no entry has `access`.
    pub access: Option<AccessIndex>,
    /// For `lists.json`: the mythic versions of spells, by the position of the spell.
    pub mythic_lines: Vec<(u32, EntryId, String)>,
    /// `race-facts.tsv` of the reports.
    pub race_report: String,
    pub books: BookIndex,
    /// The class-option vocabulary and its entries (schema 4).
    pub option_groups: OptionGroupIndex,
    /// The typed trades of archetypes and class options (schema 6). The entries in `entries`
    /// hold none: the build moves them here.
    pub trades: TradeIndex,
    pub legal: LegalNotices,
    /// The coverage report, as written to `coverage.json`.
    pub coverage: CoverageReport,
    /// Search aliases per entry, already sorted and deduplicated.
    pub aliases: BTreeMap<EntryId, Vec<String>>,
    /// Search facets per entry.
    pub facets: BTreeMap<EntryId, Vec<(String, String)>>,
    pub datasets: Vec<DatasetRef>,
    /// The race headings that print a favored class option, by class
    /// (`favored-class-options.json`).
    pub favored_class_options: FavoredClassOptions,
    /// The pinned corpus tag, when the caller knows it. Display information only.
    pub corpus_tag: Option<String>,
    pub sources: Vec<SourceInfo>,
    pub notes: Vec<String>,
    /// The printed rows that a strict reader refused, for `refused-rows.tsv`.
    pub refused_rows: Vec<Refusal>,
    /// The legacy-to-canonical alias file (`aliases.json`), when the corpus has one.
    /// [`package`] adds it to the version directory and the manifest, so the content version
    /// covers its bytes.
    pub aliases_file: Option<Vec<u8>>,
    /// The legacy section table (`legacy-sections.json`), as the file holds it. [`package`] adds
    /// it to the version directory and the manifest, as it does the alias file.
    pub legacy_sections_file: Option<Vec<u8>>,
}

/// The UTC day of an annotated corpus tag, when `sources/corpus-dates.tsv` has it.
fn corpus_date(tag: &str) -> Option<String> {
    include_str!("../../../sources/corpus-dates.tsv")
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .find_map(|(name, date)| (name == tag).then(|| date.to_owned()))
}

/// The catalog stub of an entry. Membership is derived here, once, from `source_ids`: the client
/// never recomputes it from book placement (#394), and `validate_library` checks the result.
/// A topic page has no source, and [`package`] adds its listed books, which need the other entries.
fn catalog_stub(entry: &RuleEntry, shard: &str) -> EntryStub {
    EntryStub {
        id: entry.id.clone(),
        kind: entry.kind,
        title: entry.title.clone(),
        source: entry.source_ids.first().cloned().unwrap_or_default(),
        books: EntryStub::encode_books(&entry.source_ids),
        listed_books: vec![],
        parent: entry.parent.clone(),
        shard: shard.to_owned(),
    }
}

/// Validates and publishes a built [`Library`]: shards, catalog, reports, search index,
/// manifest, and the content version.
///
/// The step holds no source-specific knowledge; every alias and facet it needs is already
/// part of the library.
///
/// `lock` is the compile's lock on the output directory (see [`publish::OutLock`]); the library
/// is written there.
pub fn package(
    library: Library,
    lock: &publish::OutLock,
    reports: &Path,
) -> Result<Outcome, Failure> {
    let out = lock.out();
    let Library {
        entries,
        relations,
        mut spell_lists,
        functions_like,
        race_facts,
        race_report,
        rule_lists,
        stat_texts,
        stat_report,
        access,
        mythic_lines,
        books,
        option_groups,
        trades,
        legal,
        mut coverage,
        aliases,
        facets,
        datasets,
        corpus_tag,
        sources,
        notes,
        refused_rows,
        aliases_file,
        legacy_sections_file,
        favored_class_options,
    } = library;

    // Shards and catalog.
    let (shard_files, shard_of, largest_entry) = shard(&entries)?;
    let by_id: BTreeMap<&EntryId, &RuleEntry> = entries.iter().map(|e| (&e.id, e)).collect();
    let catalog = Catalog {
        sources,
        entries: entries
            .iter()
            .map(|e| EntryStub {
                listed_books: topics::listed_books(e, &|id| by_id.get(id).copied()),
                ..catalog_stub(e, &shard_of[&e.id])
            })
            .collect(),
    };

    let mut errors = validate_library(&entries, &catalog);
    errors.extend(validate_derived(&entries, &relations, &books, &spell_lists));
    let by_kind = coverage.by_kind.clone();

    // Reverse body links. The index is optional and additive: it is written from the same
    // entries that the shards hold, so it is hashed in the manifest like every other file.
    let backlinks = crate::backlinks::build(&entries);
    let mut backlink_files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut backlink_shard_bytes = 0u64;
    for (shard, targets) in backlinks.shards.iter().enumerate() {
        let bytes = json_bytes(targets)?;
        backlink_shard_bytes += bytes.len() as u64;
        backlink_files.push((cast_iron_schema::backlink_shard_path(shard as u32), bytes));
    }
    let backlink_descriptor = json_bytes(&backlinks.index)?;
    let backlink_descriptor_bytes = backlink_descriptor.len() as u64;
    coverage.backlinks = backlinks.coverage;
    coverage.backlinks.bytes = backlink_descriptor_bytes + backlink_shard_bytes;

    // Search index. Entries first, then one document for every node that a book's chapter page
    // renders. The contents functions are the same ones the client uses, so every section result
    // opens a row that exists. Reachability reads the index before serialization: its report
    // confirms that every entry is indexed under its exact title.
    let mut index = IndexBuilder::new();
    for e in &entries {
        index.add(DocInput {
            id: e.id.to_string(),
            title: e.title.clone(),
            aliases: aliases.get(&e.id).cloned().unwrap_or_default(),
            kind: e.kind.slug().to_string(),
            source: e.source_ids.first().cloned().unwrap_or_default(),
            section: e.section.join(" > "),
            facets: facets.get(&e.id).cloned().unwrap_or_default(),
            text: blocks_text(&e.body),
            chapter: String::new(),
            anchor: String::new(),
        });
    }
    let kinds: BTreeMap<&EntryId, EntryKind> = entries
        .iter()
        .map(|entry| (&entry.id, entry.kind))
        .collect();
    for book in &books.books {
        let hide = |id: &EntryId| {
            kinds
                .get(id)
                .is_some_and(|kind| cast_iron_schema::books::hidden_from_contents(*kind))
        };
        for section in cast_iron_schema::books::sections(book, &hide) {
            index.add(DocInput {
                id: format!(
                    "{BOOK_SECTION_KIND}/{}/{}",
                    book.source,
                    section
                        .path
                        .iter()
                        .map(|index| (index + 1).to_string())
                        .collect::<Vec<_>>()
                        .join("-")
                ),
                title: section.title.to_string(),
                aliases: Vec::new(),
                kind: BOOK_SECTION_KIND.to_string(),
                source: book.source.clone(),
                section: book.title.clone(),
                facets: Vec::new(),
                text: String::new(),
                chapter: section.chapter,
                anchor: section.anchor.unwrap_or_default(),
            });
        }
    }
    let index = index.build();
    let reachability = reachability::report(&entries, &books, &index);
    let search_bin = index.to_bytes();

    // Reports are written before the validation failure, so a failed compile still leaves the
    // reachability and coverage reports for the author to read.
    write_reports(reports, &errors, &coverage, &notes, &catalog, &reachability)?;
    write_file(
        &reports.join("refused-rows.tsv"),
        refusals_tsv(&refused_rows).as_bytes(),
    )?;
    write_file(&reports.join("race-facts.tsv"), race_report.as_bytes())?;
    write_file(&reports.join("stat-terms.tsv"), stat_report.as_bytes())?;
    if !errors.is_empty() {
        let mut lines = vec![format!("validation failed with {} error(s):", errors.len())];
        for e in errors.iter().take(50) {
            lines.push(format!("  {}: {}", e.entry, e.problem));
        }
        if errors.len() > 50 {
            lines.push(format!("  ... and {} more", errors.len() - 50));
        }
        return Err(Failure { lines });
    }
    // The reachability gate also runs before anything is written to `out`: a failed compile
    // leaves the previous library as it was.
    if let Some(lines) = reachability.gate_failure() {
        return Err(Failure { lines });
    }
    // Refuse a foreign output directory now, before the staging directory is written.
    publish::check_out(out)?;

    // Files, manifest, version.
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let catalog_bytes = catalog.encode_binary()?;
    if Catalog::decode_binary(&catalog_bytes)? != catalog {
        return Err("catalog round trip changed an entry".to_string().into());
    }
    files.insert(
        cast_iron_schema::compact::CATALOG_FILE.into(),
        catalog_bytes,
    );
    spell_lists.mythic = mythic_lines;
    let mut packed = cast_iron_schema::compact::PackedLists::pack(&spell_lists);
    packed.functions_like = functions_like;
    let list_bytes = json_bytes(&packed)?;
    if packed.unpack()? != spell_lists {
        return Err("spell list round trip changed a detail".to_string().into());
    }
    files.insert("legal.json".into(), json_bytes(&legal)?);
    let mut public_coverage = coverage.clone();
    crate::corpus_coverage::for_publication(&mut public_coverage);
    files.insert("coverage.json".into(), json_bytes(&public_coverage)?);
    files.insert("search.bin".into(), search_bin);
    let printings = crate::printings::build(&entries, &catalog, &books, &relations, &option_groups);
    files.insert("printings.json".into(), json_bytes(&printings)?);
    if let Some(aliases) = aliases_file {
        files.insert(ALIASES_FILE.into(), aliases);
    }
    if let Some(table) = legacy_sections_file {
        files.insert(cast_iron_schema::LEGACY_SECTIONS_FILE.into(), table);
    }
    let mut derived_bytes = BTreeMap::new();
    for (name, bytes) in [
        (RELATIONS_FILE, json_bytes(&relations)?),
        (SPELL_LISTS_FILE, list_bytes),
        (BOOKS_FILE, json_bytes(&books)?),
        (OPTION_GROUPS_FILE, json_bytes(&option_groups)?),
        (TRADES_FILE, json_bytes(&trades)?),
        (
            FEAT_PREREQUISITES_FILE,
            json_bytes(&crate::feat_rows::prerequisites(&entries))?,
        ),
        (
            FAVORED_CLASS_OPTIONS_FILE,
            json_bytes(&favored_class_options)?,
        ),
    ] {
        derived_bytes.insert(name.to_string(), bytes.len() as u64);
        files.insert(name.into(), bytes);
    }
    let forms: Vec<_> = entries.iter().filter_map(crate::forms::animal).collect();
    if !forms.is_empty() {
        let file = cast_iron_schema::forms::FORMS_FILE;
        let bytes = json_bytes(&forms)?;
        derived_bytes.insert(file.into(), bytes.len() as u64);
        files.insert(file.into(), bytes);
    }
    if let Some(facts) = race_facts {
        let bytes = json_bytes(&facts)?;
        derived_bytes.insert(RACE_FACTS_FILE.to_string(), bytes.len() as u64);
        files.insert(RACE_FACTS_FILE.into(), bytes);
    }
    if let Some(lists) = rule_lists {
        let bytes = json_bytes(&lists)?;
        derived_bytes.insert(RULE_LISTS_FILE.to_string(), bytes.len() as u64);
        files.insert(RULE_LISTS_FILE.into(), bytes);
    }
    if let Some(texts) = stat_texts {
        let bytes = json_bytes(&texts)?;
        derived_bytes.insert(STAT_TERMS_FILE.to_string(), bytes.len() as u64);
        files.insert(STAT_TERMS_FILE.into(), bytes);
    }
    if let Some(index) = access {
        let bytes = json_bytes(&index)?;
        derived_bytes.insert(ACCESS_FILE.to_string(), bytes.len() as u64);
        files.insert(ACCESS_FILE.into(), bytes);
    }
    files.insert(BACKLINKS_FILE.into(), backlink_descriptor);
    for (path, bytes) in backlink_files {
        files.insert(path, bytes);
    }
    derived_bytes.insert(BACKLINKS_FILE.to_string(), backlink_descriptor_bytes);
    derived_bytes.insert(format!("{BACKLINKS_DIR}/"), backlink_shard_bytes);
    for (path, bytes) in shard_files {
        files.insert(path, bytes);
    }
    // Every file is stored as one gzip member. The manifest lists the stored bytes (`path`,
    // `sha256`, `bytes`) and the decoded hash and size under `gzip`; the content version hashes
    // the stored lines, so one version means one set of stored bytes.
    let stored = gzip::gzip_all(&files)?;
    let mut rows: Vec<(String, ManifestFile)> = files
        .keys()
        .map(|name| {
            let path = format!("{name}{}", gzip::SUFFIX);
            let gz = &stored[&path];
            let row = ManifestFile {
                path: path.clone(),
                sha256: sha256_hex(gz),
                bytes: gz.len() as u64,
                gzip: Some(Decoded {
                    sha256: sha256_hex(&files[name]),
                    bytes: files[name].len() as u64,
                }),
            };
            (path, row)
        })
        .collect();
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    let version_lines: String = rows
        .iter()
        .map(|(path, row)| format!("{path}:{}\n", row.sha256))
        .collect();
    let content_version = format!("v{}", &hex(&Sha256::digest(version_lines.as_bytes()))[..16]);
    let changelog = Changelog::parse(include_str!("../../../sources/changelog.toml"))?;
    let manifest = ContentManifest {
        schema_version: SCHEMA_VERSION,
        content_version: content_version.clone(),
        total_bytes: rows.iter().map(|(_, row)| row.bytes).sum(),
        files: rows
            .into_iter()
            .map(|(_, row)| ManifestFile {
                path: format!("{content_version}/{}", row.path),
                ..row
            })
            .collect(),
        entry_count: entries.len() as u32,
        datasets,
        corpus_date: corpus_tag.as_deref().and_then(corpus_date),
        releases: corpus_tag
            .as_deref()
            .map(|tag| changelog.library_notes(tag, corpus_date))
            .unwrap_or_default(),
        corpus_tag,
    };

    publish::publish_staged(
        lock,
        &content_version,
        &[&files, &stored],
        &json_bytes(&manifest)?,
    )?;

    let largest_shard = manifest
        .files
        .iter()
        .filter(|f| f.path.contains("/entries/"))
        .map(|f| {
            (
                f.logical_path(),
                f.gzip.as_ref().map_or(f.bytes, |d| d.bytes),
            )
        })
        .max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(a.0)))
        .map(|(path, bytes)| (path.to_string(), bytes))
        .unwrap_or_default();
    Ok(Outcome {
        content_version,
        entry_count: entries.len(),
        by_kind,
        total_bytes: manifest.total_bytes,
        largest_shard,
        largest_entry,
        links: coverage.links.clone(),
        rejected: coverage.rejected.clone(),
        stripped: coverage.stripped.clone(),
        notes: notes.len(),
        relations: coverage.relations.clone(),
        derived_bytes,
        backlinks: coverage.backlinks.clone(),
        reachability,
    })
}

/// Search facets for the library. Entries are already typed, so the values are read from
/// [`TypedFields`] and the optional entry fields instead of a second representation.
pub(crate) fn canonical_facets(entries: &[RuleEntry]) -> BTreeMap<EntryId, Vec<(String, String)>> {
    fn push(facets: &mut Vec<(String, String)>, name: &str, value: &str) {
        if value.is_empty() {
            return;
        }
        if !facets.iter().any(|(n, v)| n == name && v == value) {
            facets.push((name.to_string(), value.to_string()));
        }
    }
    let mut out = BTreeMap::new();
    for entry in entries {
        let mut facets = Vec::new();
        match &entry.fields {
            TypedFields::Spell(fields) => {
                push(&mut facets, "school", &school_facet(&fields.school));
                for descriptor in &fields.descriptors {
                    push(&mut facets, "descriptor", descriptor);
                }
                for level in &fields.levels {
                    push(&mut facets, "class", &level.class);
                    push(&mut facets, "spell_level", &level.level.to_string());
                }
            }
            TypedFields::Feat(fields) => {
                for kind in &fields.feat_types {
                    push(&mut facets, "feat_type", kind);
                }
                // Print gives a feat with no type tag no label, and the corpus keeps it
                // untyped. The facet names the rest `General`, so that the Type menu reaches
                // every feat (phynics/cast-iron-data#169). A feat that the corpus types
                // `General` already carries the value; `push` skips the duplicate.
                if fields.feat_types.is_empty() {
                    push(&mut facets, "feat_type", UNTYPED_FEAT_FACET);
                }
            }
            TypedFields::Creature(fields) => {
                if let Some(value) = &fields.creature_type {
                    push(&mut facets, "creature_type", value);
                }
                // The stores disagree on case (`Huge`, `huge`); the facet holds one spelling.
                if let Some(value) = &fields.size {
                    push(&mut facets, "size", &value.trim().to_lowercase());
                }
                for value in fields.alignment.iter().flat_map(|text| alignments(text)) {
                    push(&mut facets, "alignment", &value);
                }
                for subtype in fields.subtypes.iter().flat_map(|text| alternatives(text)) {
                    push(&mut facets, "creature_subtype", subtype);
                }
                push(&mut facets, "creature_group", creature_group(entry));
                if let Some(cr) = fields.cr {
                    push(&mut facets, "cr", &cr.display());
                }
                // A creature that prints several stat sets is found under every set's rating.
                let rated = entry.stat_sets.iter().filter_map(|set| set.cr);
                let count = rated.clone().count();
                if count > 1 {
                    push(
                        &mut facets,
                        cast_iron_search::RATED_SETS_FACET,
                        &count.to_string(),
                    );
                }
                for cr in rated {
                    push(&mut facets, "cr", &cr.display());
                }
            }
            TypedFields::Item(fields) => {
                if let Some(value) = &fields.category {
                    push(&mut facets, "item_category", value);
                }
                for slot in fields.slot.iter().flat_map(|text| item_slots(text)) {
                    push(&mut facets, "slot", slot);
                }
            }
            TypedFields::Class(fields) => {
                if let Some(value) = &fields.class_type {
                    push(&mut facets, "class_type", value);
                }
            }
            TypedFields::Trait(fields) => push(&mut facets, "trait_category", &fields.category),
            // A class option's group is the slug of `option-groups.toml`.
            TypedFields::ClassOption(fields) => push(&mut facets, "group", &fields.group),
            // A racial trait's race comes from its `part` edge, below.
            TypedFields::RacialTrait(_)
            | TypedFields::Race(_)
            | TypedFields::Archetype(_)
            | TypedFields::ListRow(_)
            | TypedFields::None => {}
        }
        // An affliction carries its type as a tag (phynics/cast-iron-data#171). Only the six
        // closed values become a facet value; any other tag stays a tag.
        if entry.kind == EntryKind::Affliction {
            for tag in &entry.tags {
                if cast_iron_corpus::AFFLICTION_TYPES.contains(&tag.as_str()) {
                    push(&mut facets, "affliction_type", tag);
                }
            }
        }
        // The band is the list's price filter; the exact price only orders the list (#943).
        if let Some(copper) = entry.price_cp {
            let band =
                &cast_iron_schema::price::PRICE_BANDS[cast_iron_schema::price::price_band(copper)];
            push(&mut facets, "price_band", band.slug);
            push(
                &mut facets,
                cast_iron_search::ORDER_FACET,
                &copper.to_string(),
            );
        }
        // Traps and afflictions keep `fields = none`: their statistics come from the printed rows.
        if let Some(trap) = &entry.trap {
            // `mechanical and technological` is a trap of each.
            for kind in trap.trap_type.iter().flat_map(|kinds| kinds.split(" and ")) {
                push(&mut facets, "trap_type", kind);
            }
            if let Some(cr) = trap.cr {
                push(&mut facets, "cr", &cr.display());
            }
        }
        // A haunt has no typed field: its rating is read from the same row as a trap's (#1077).
        if entry.kind == EntryKind::Haunt
            && let Some(cr) = crate::hazard_rows::haunt_cr(entry)
        {
            push(&mut facets, "cr", &cr.display());
        }
        let save = entry.affliction.as_ref().and_then(|a| a.save.as_deref());
        if let Some(save) = save.and_then(save_name) {
            push(&mut facets, "affliction_save", save);
        }
        // A race's group is an optional entry field, not part of `TypedFields`.
        if let Some(group) = entry.race_group {
            push(&mut facets, "race_group", group.slug());
        }
        // An archetype's class and a racial trait's race come from their typed edges, not from a
        // text field. The facet value is the last segment of the target id. A racial trait may
        // be part of several races; each one is a value.
        let targets_of = |kind: RelationKind| {
            entry
                .relations
                .iter()
                .filter(move |relation| relation.kind == kind)
                .filter_map(|relation| relation.target.as_str().rsplit('/').next())
        };
        if let Some(class) = targets_of(RelationKind::Archetype).next() {
            push(&mut facets, "archetype_class", class);
        }
        if matches!(entry.fields, TypedFields::RacialTrait(_)) {
            for race in targets_of(RelationKind::Part) {
                push(&mut facets, "racial_trait_race", race);
            }
        }
        if !facets.is_empty() {
            out.insert(entry.id.clone(), facets);
        }
    }
    out
}

/// The saving throw that a printed save names: `Fortitude DC 17` is `Fortitude`, and `DC 22`
/// names none.
fn save_name(save: &str) -> Option<&str> {
    save.split(' ')
        .next()
        .filter(|name| ["Fortitude", "Reflex", "Will"].contains(name))
}

/// Whether a creature is an `npc` or a `monster` (#910). The corpus says so in two ways: the entries
/// of its `npc` store, and the `npc` tag of the entries carried over from the rulebooks. A creature
/// with neither is a monster, so a template's example with class levels is one too.
fn creature_group(entry: &RuleEntry) -> &'static str {
    let store = entry.id.as_str().split('/').nth(1);
    if store == Some("npc") || entry.tags.iter().any(|tag| tag == "npc") {
        "npc"
    } else {
        "monster"
    }
}

/// The values of a field that prints a choice: `air, earth, fire, or water` is four, and a plain
/// value is itself.
fn alternatives(text: &str) -> impl Iterator<Item = &str> {
    text.split(',')
        .flat_map(|part| part.split(" or "))
        .map(|part| part.trim().trim_start_matches("or ").trim())
        .filter(|part| !part.is_empty())
}

/// The slots an item is found under (#1170): `belt or chest` is both, and `none` is no slot. A
/// quality takes the slot of the item that it is on, and the weapon in a hand has none of these, so
/// both stay with the item category. A slot outside the list, such as `face`, is under `other`.
fn item_slots(text: &str) -> Vec<&'static str> {
    if text.ends_with("quality") || text == "weapon" {
        return Vec::new();
    }
    let mut none = false;
    let mut slots = Vec::new();
    for word in alternatives(text).flat_map(|part| part.split(" and ")) {
        let word = match word {
            "helm" => "head",
            "wrist" => "wrists",
            word => word,
        };
        none |= word == cast_iron_corpus::ITEM_SLOT_NONE;
        slots.extend(ITEM_SLOTS.iter().find(|slot| **slot == word));
    }
    if slots.is_empty() && !none {
        slots.push(OTHER_SLOT);
    }
    slots
}

const ALIGNMENTS: [&str; 9] = [
    "lawful good",
    "neutral good",
    "chaotic good",
    "lawful neutral",
    "neutral",
    "chaotic neutral",
    "lawful evil",
    "neutral evil",
    "chaotic evil",
];

/// The alignments a creature is found under (#910). A remark in parentheses is dropped, a choice
/// (`neutral good or neutral evil`) is each of its alignments, and `Any alignment` is all nine. Any
/// other text stays one value as printed, so the creature is still found and nothing is guessed.
fn alignments(text: &str) -> Vec<String> {
    let plain = text.split('(').next().unwrap_or(text).trim().to_lowercase();
    if plain == "any" || plain == "any alignment" {
        return ALIGNMENTS.map(String::from).to_vec();
    }
    let found: Vec<String> = alternatives(&plain).map(String::from).collect();
    if !found.is_empty() && found.iter().all(|v| ALIGNMENTS.contains(&v.as_str())) {
        found
    } else {
        vec![text.trim().to_string()]
    }
}

/// Fails the build when inline markup from the retired import (`‹`, `›`, `&#`) is left in any
/// compiled text: entry titles, fields, body text, facets, aliases, or the coverage report.
/// Field and body text must carry display text only.
pub(crate) fn check_no_markup_leaks(
    entries: &[RuleEntry],
    facets: &BTreeMap<EntryId, Vec<(String, String)>>,
    aliases: &BTreeMap<EntryId, Vec<String>>,
    coverage: &CoverageReport,
) -> Result<(), Failure> {
    let mut lines = Vec::new();
    let mut total = 0usize;
    let mut check = |owner: &str, what: &str, json: Result<String, serde_json::Error>| {
        let json = json.unwrap_or_default();
        let leaks = markup_leaks(&json);
        total += leaks.len();
        if let Some(first) = leaks.first()
            && lines.len() < 25
        {
            lines.push(format!(
                "  {owner} ({what}): {} leak(s), first near `{first}`",
                leaks.len()
            ));
        }
    };
    for entry in entries {
        check(entry.id.as_str(), "entry", serde_json::to_string(entry));
        if let Some(values) = facets.get(&entry.id) {
            check(entry.id.as_str(), "facets", serde_json::to_string(values));
        }
        if let Some(values) = aliases.get(&entry.id) {
            check(entry.id.as_str(), "aliases", serde_json::to_string(values));
        }
    }
    check("coverage", "report", serde_json::to_string(coverage));
    if total == 0 {
        return Ok(());
    }
    let mut all = vec![format!(
        "inline markup left in compiled output: {total} occurrence(s) of `‹`, `›` or `&#`"
    )];
    all.append(&mut lines);
    Err(Failure { lines: all })
}

pub(crate) fn failure(message: impl Into<String>) -> Failure {
    Failure {
        lines: vec![message.into()],
    }
}

pub(crate) fn search_aliases(entries: &[RuleEntry]) -> BTreeMap<EntryId, Vec<String>> {
    entries
        .iter()
        .map(|entry| {
            let mut names: BTreeSet<String> = BTreeSet::new();
            if entry.kind == EntryKind::Rule {
                for block in &entry.body {
                    if let Block::Heading { content, .. } = block {
                        let heading = inline_text(content);
                        if !heading.is_empty() && heading != entry.title {
                            names.insert(heading);
                        }
                    }
                }
            }
            // The class features that an archetype, a class option or a base class prints under
            // their own heading (corpus format 4, #540): a reader who searches for the name of
            // one finds the entry, and the client opens it at that feature. The alias is the
            // printed name without its ability tag. No entry has `features` before the data is
            // converted, so this adds nothing until then.
            for head in feature_heads(&entry.body, entry.fields.features()) {
                if head.name != entry.title {
                    names.insert(head.name);
                }
            }
            (entry.id.clone(), names.into_iter().collect())
        })
        .collect()
}

type Shards = (
    Vec<(String, Vec<u8>)>,
    BTreeMap<cast_iron_schema::EntryId, String>,
    (String, u64),
);

/// Packs entries of each kind into shards of at most about 512 KB. Entries are already sorted
/// by id. A single entry larger than the target gets a shard of its own.
fn shard(entries: &[RuleEntry]) -> Result<Shards, String> {
    let mut files = Vec::new();
    let mut shard_of = BTreeMap::new();
    let mut largest = (String::new(), 0u64);
    for kind in EntryKind::ALL {
        let mut current: Vec<Vec<u8>> = Vec::new();
        let mut ids = Vec::new();
        let mut size = 2usize;
        let mut number = 0usize;
        let mut flush = |current: &mut Vec<Vec<u8>>,
                         ids: &mut Vec<cast_iron_schema::EntryId>,
                         size: &mut usize| {
            if current.is_empty() {
                return;
            }
            let path = format!("entries/{}-{number:03}.json", kind.slug());
            let mut bytes = Vec::with_capacity(*size);
            bytes.push(b'[');
            for (i, e) in current.iter().enumerate() {
                if i > 0 {
                    bytes.push(b',');
                }
                bytes.extend_from_slice(e);
            }
            bytes.push(b']');
            for id in ids.drain(..) {
                shard_of.insert(id, path.clone());
            }
            files.push((path, bytes));
            current.clear();
            *size = 2;
            number += 1;
        };
        for entry in entries.iter().filter(|e| e.kind == kind) {
            let bytes = serde_json::to_vec(entry).map_err(|e| e.to_string())?;
            if bytes.len() as u64 > largest.1 {
                largest = (entry.id.to_string(), bytes.len() as u64);
            }
            if !current.is_empty() && size + bytes.len() + 1 > SHARD_TARGET_BYTES {
                flush(&mut current, &mut ids, &mut size);
            }
            size += bytes.len() + 1;
            ids.push(entry.id.clone());
            current.push(bytes);
        }
        flush(&mut current, &mut ids, &mut size);
    }
    Ok((files, shard_of, largest))
}

fn json_bytes<T: serde::Serialize>(value: &T) -> Result<Vec<u8>, String> {
    serde_json::to_vec(value).map_err(|e| e.to_string())
}

pub(crate) fn write_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    fs::write(path, bytes).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

fn write_reports(
    dir: &Path,
    errors: &[ValidationError],
    coverage: &CoverageReport,
    notes: &[String],
    catalog: &Catalog,
    reachability: &ReachabilityReport,
) -> Result<(), String> {
    let validation = serde_json::json!({
        "ok": errors.is_empty(),
        "error_count": errors.len(),
        "errors": errors,
        "entry_count": catalog.entries.len(),
        "rejected": coverage.rejected,
        "notes": notes,
    });
    let pretty = serde_json::to_string_pretty(&validation).map_err(|e| e.to_string())?;
    write_file(
        &dir.join("validation.json"),
        format!("{pretty}\n").as_bytes(),
    )?;
    write_file(
        &dir.join("coverage.md"),
        coverage_markdown(coverage, notes).as_bytes(),
    )?;
    let pretty = serde_json::to_string_pretty(reachability).map_err(|e| e.to_string())?;
    write_file(
        &dir.join("reachability.json"),
        format!("{pretty}\n").as_bytes(),
    )
}

fn coverage_markdown(c: &CoverageReport, notes: &[String]) -> String {
    use std::fmt::Write;
    let mut s = String::new();
    let _ = writeln!(s, "# Coverage report\n");
    let _ = writeln!(s, "Input digest: `{}`\n", c.input_digest);
    let _ = writeln!(s, "## Entries by kind\n\n| Kind | Entries |\n|---|---:|");
    for (k, n) in &c.by_kind {
        let _ = writeln!(s, "| {k} | {n} |");
    }
    let _ = writeln!(
        s,
        "\n## Publications\n\n| Source | Title | Imported records | Included entries |\n|---|---|---:|---:|"
    );
    for p in &c.by_publication {
        let _ = writeln!(
            s,
            "| {} | {} | {} | {} |",
            p.source_id, p.title, p.upstream_records, p.included_entries
        );
    }
    let _ = writeln!(s, "\n## Rejected records ({})\n", c.rejected.len());
    if c.rejected.is_empty() {
        let _ = writeln!(s, "None.");
    }
    for r in &c.rejected {
        let _ = writeln!(s, "- `{}`: {}", r.path, r.reason);
    }
    if !c.resolved.is_empty() {
        let _ = writeln!(s, "\n## Resolved records ({})\n", c.resolved.len());
        let _ = writeln!(
            s,
            "A later row superseded an earlier excluded or rejected row: the record ships.\n"
        );
        for r in &c.resolved {
            let _ = writeln!(
                s,
                "- `{}` (was {}): {} Now: {}",
                r.path,
                r.was,
                r.reason,
                r.entries.join(", ")
            );
        }
    }
    let _ = writeln!(s, "\n## Links\n");
    let _ = writeln!(
        s,
        "- resolved: {}\n- out of selection: {}\n- broken: {}",
        c.links.resolved, c.links.out_of_selection, c.links.broken
    );
    let _ = writeln!(s, "\n## Referenced by (reverse body links)\n");
    let _ = writeln!(
        s,
        "- rows: {}\n- targets: {}\n- self-links excluded: {}\n- links that repeat a typed relation: {}\n- bytes: {}",
        c.backlinks.links,
        c.backlinks.targets,
        c.backlinks.excluded_self,
        c.backlinks.excluded_relation,
        c.backlinks.bytes
    );
    let _ = writeln!(
        s,
        "\nA self-link is dropped because the reader is already on that page. A link whose source\n\
         states a typed relation to the same target is dropped because the relation panels show\n\
         that edge. One row is kept per source and target; a source that reaches the target\n\
         through several anchors keeps no anchor."
    );
    let _ = writeln!(
        s,
        "\n## Stripped or unwrapped content\n\n| What | Count |\n|---|---:|"
    );
    for (k, n) in &c.stripped {
        let _ = writeln!(s, "| {k} | {n} |");
    }
    let _ = writeln!(s, "\n## Notes ({})\n", notes.len());
    for n in notes.iter().take(50) {
        let _ = writeln!(s, "- {n}");
    }
    if notes.len() > 50 {
        let _ = writeln!(s, "- ... {} more in validation.json", notes.len() - 50);
    }
    let _ = writeln!(s, "\n## Excluded from the import\n");
    let _ = writeln!(s, "| Path | Records | Reason |\n|---|---:|---|");
    for e in &c.excluded {
        let _ = writeln!(s, "| {} | {} | {} |", e.path, e.records, e.reason);
    }
    s
}

/// Where inline markup from the retired import is left in `text`: each `‹`, `›` or `&#`, with
/// a few characters of context. Empty when the text is clean.
fn markup_leaks(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (index, _) in text
        .match_indices(['‹', '›'])
        .chain(text.match_indices("&#"))
    {
        let from = text[..index]
            .char_indices()
            .rev()
            .nth(30)
            .map_or(0, |(i, _)| i);
        let to = text[index..]
            .char_indices()
            .nth(40)
            .map_or(text.len(), |(i, _)| index + i);
        found.push(text[from..to].replace('\n', " "));
    }
    found
}

/// The facet value for a spell school: the school word alone, lowercased. A parenthetical
/// subschool and a bracketed note both end the value, so `Conjuration (summoning) [see text]`
/// counts under `conjuration` and `multiple (see text)` under `multiple`. Facet values are
/// exact-match filter and route keys; the client capitalizes them for display.
///
/// Only the school field carries these notes. Do not use this for other facets, where a
/// bracket or parenthesis can be part of the value.
pub(crate) fn school_facet(school: &str) -> String {
    let end = school.find(['[', '(']).unwrap_or(school.len());
    school[..end]
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use cast_iron_schema::{Inline, Provenance};

    #[test]
    fn the_untyped_feat_facet_is_in_the_closed_feat_type_list() {
        assert!(cast_iron_corpus::FEAT_TYPES.contains(&UNTYPED_FEAT_FACET));
    }

    fn entry(id: &str, kind: EntryKind, bytes: usize) -> RuleEntry {
        RuleEntry {
            id: EntryId::parse(id).unwrap(),
            kind,
            title: id.into(),
            aon: None,
            source_ids: vec!["s".into()],
            sources: vec![],
            expanded_in: vec![],
            stat_sets: vec![],
            stat_terms: vec![],
            section: vec![],
            parent: None,
            body: vec![Block::Paragraph {
                style: Default::default(),
                content: vec![Inline::text("x".repeat(bytes))],
            }],
            fields: TypedFields::None,
            tags: vec![],
            race_group: None,
            affliction: None,
            trap: None,
            weapon: None,
            armor: None,
            price_cp: None,
            links: vec![],
            provenance: vec![Provenance {
                dataset: "d".into(),
                record: "r".into(),
                path: "p".into(),
            }],
            license_refs: vec!["ogl-1.0a".into()],
            relations: vec![],
        }
    }

    #[test]
    fn printing_families_require_direct_matches_and_respect_revisions() {
        let mut catalog = Catalog::default();
        let mut entries = Vec::new();
        for (book, year, words) in [
            ("a", 2009, "one two three four five six"),
            ("b", 2010, "one two three seven eight nine"),
            ("c", 2011, "six five four seven eight nine"),
            ("d", 2012, "six five four seven eight nine"),
        ] {
            let mut rule = entry(&format!("ref/rule/{book}"), EntryKind::Rule, 0);
            rule.title = "Scent".into();
            rule.source_ids = vec![book.into()];
            rule.body = vec![Block::Paragraph {
                style: Default::default(),
                content: vec![Inline::text(words)],
            }];
            catalog.sources.push(serde_json::from_value(serde_json::json!({
                "id":book,"title":book,"entry_count":1,"publication_date":format!("{year}-01-01")
            })).unwrap());
            catalog.entries.push(catalog_stub(&rule, "test"));
            entries.push(rule);
        }
        let build = |edges| {
            crate::printings::build(
                &entries,
                &catalog,
                &BookIndex::default(),
                &RelationIndex {
                    edges,
                    ..Default::default()
                },
                &OptionGroupIndex::default(),
            )
        };
        // B shares half its words with A and half with C. C and D have identical text.
        assert_eq!(build(vec![]), [[3, 3, 3], [2, 3, 3], [1, 3, 1], [0, 0, 0]]);
        let revision = cast_iron_schema::RelationEdge::plain(
            entries[2].id.clone(),
            cast_iron_schema::RelationKind::Revision,
            entries[3].id.clone(),
        );
        assert_eq!(
            build(vec![revision]),
            [[3, 3, 3], [1, 3, 1], [2, 2, 2], [0, 0, 0]]
        );
    }

    fn head(anchor: Option<&str>, text: &str) -> Block {
        Block::Heading {
            level: 2,
            anchor: anchor.map(str::to_string),
            content: vec![Inline::text(text)],
        }
    }

    fn fact(anchor: &str, level: Option<u8>) -> cast_iron_schema::FeatureFact {
        cast_iron_schema::FeatureFact {
            anchor: anchor.into(),
            level,
        }
    }

    #[test]
    fn listed_features_become_aliases_of_their_archetype_class_option_and_class() {
        let body = vec![
            head(Some("shattering-strike"), "Shattering Strike (Ex)"),
            head(Some("weapon-training"), "Weapon Training"),
            head(Some("not-listed"), "Piledriver"),
            // The entry's own title is no alias, and a name that repeats is one alias.
            head(Some("title"), "Two-Handed Fighter"),
            head(Some("again"), "Weapon Training (Ex)"),
        ];
        let features = vec![
            fact("shattering-strike", Some(2)),
            fact("weapon-training", None),
            fact("title", None),
            fact("again", Some(5)),
        ];
        let mut archetype = entry(
            "ref/arc-fighter/two-handed-fighter",
            EntryKind::Archetype,
            0,
        );
        archetype.title = "Two-Handed Fighter".into();
        archetype.body = body.clone();
        archetype.fields = TypedFields::Archetype(cast_iron_schema::ArchetypeFields {
            features: features.clone(),
            ..Default::default()
        });
        let mut option = entry("ref/rage-power/example", EntryKind::ClassOption, 0);
        option.title = "Two-Handed Fighter".into();
        option.body = body.clone();
        option.fields = TypedFields::ClassOption(cast_iron_schema::ClassOptionFields {
            features: features.clone(),
            ..Default::default()
        });
        let mut class = entry("ref/class/fighter", EntryKind::Class, 0);
        class.title = "Two-Handed Fighter".into();
        class.body = body.clone();
        class.fields = TypedFields::Class(cast_iron_schema::ClassFields {
            features,
            ..Default::default()
        });
        // No features: an archetype of the format 3 data gains no alias.
        let mut plain = entry("ref/arc-fighter/plain", EntryKind::Archetype, 0);
        plain.body = body;
        plain.fields = TypedFields::Archetype(Default::default());

        let aliases = search_aliases(&[
            archetype.clone(),
            option.clone(),
            class.clone(),
            plain.clone(),
        ]);
        let expected = vec![
            "Shattering Strike".to_string(),
            "Weapon Training".to_string(),
        ];
        assert_eq!(aliases[&archetype.id], expected);
        assert_eq!(aliases[&option.id], expected);
        assert_eq!(aliases[&class.id], expected);
        assert!(aliases[&plain.id].is_empty());
        // The title of the entry is not repeated as an alias.
        assert!(!aliases[&archetype.id].contains(&"Two-Handed Fighter".to_string()));
    }

    #[test]
    fn a_stub_lists_every_book_its_entry_names_in_source_order() {
        let mut printed_twice = entry("ref/feat/acrobatic", EntryKind::Feat, 0);
        printed_twice.source_ids = vec!["core".into(), "mythic".into(), "core".into()];
        let stub = catalog_stub(&printed_twice, "entries/feat-000.json");
        assert_eq!(stub.source, "core");
        assert_eq!(stub.books, ["core", "mythic"]);
        assert_eq!(stub.member_books(), ["core", "mythic"]);

        // One book is not stored: the stub's `books` key stays out of the catalog bytes.
        let lone = catalog_stub(&entry("ref/feat/dodge", EntryKind::Feat, 0), "s.json");
        assert!(lone.books.is_empty());
        assert_eq!(lone.member_books(), ["s"]);
        let json = serde_json::to_string(&lone).unwrap();
        assert!(!json.contains("books"), "{json}");
        let json = serde_json::to_string(&stub).unwrap();
        assert!(json.contains(r#""books":["core","mythic"]"#), "{json}");
        // The same entry always gives the same stub bytes (rule 5).
        assert_eq!(
            serde_json::to_string(&catalog_stub(&printed_twice, "entries/feat-000.json")).unwrap(),
            json
        );
    }

    #[test]
    fn the_stub_of_a_topic_page_has_no_source_and_no_books() {
        let mut page = entry("ref/rule/topics", EntryKind::Rule, 0);
        page.source_ids.clear();
        page.tags = vec![topics::TOPIC_TAG.into()];
        page.body = vec![Block::EntryLink {
            target: EntryId::parse("ref/rule/a").unwrap(),
            title: "A".into(),
        }];
        let stub = catalog_stub(&page, "entries/rule-000.json");
        assert_eq!(stub.source, "");
        assert!(stub.member_books().is_empty());
    }

    #[test]
    fn size_facets_ignore_case() {
        let creature = |id: &str, size: &str| {
            let mut creature = entry(id, EntryKind::Creature, 0);
            creature.fields = TypedFields::Creature(Box::new(cast_iron_schema::CreatureFields {
                size: Some(size.into()),
                ..Default::default()
            }));
            creature
        };
        let facets = canonical_facets(&[
            creature("ref/creature/titan", "Huge"),
            creature("ref/creature/giant", "huge"),
        ]);
        let size = |id: &str| {
            let mut facets = facets[&EntryId::parse(id).unwrap()].clone();
            facets.retain(|(name, _)| name == "size");
            facets
        };
        assert_eq!(
            size("ref/creature/titan"),
            vec![("size".to_string(), "huge".to_string())]
        );
        assert_eq!(size("ref/creature/titan"), size("ref/creature/giant"));
    }

    #[test]
    fn an_untyped_feat_has_the_general_facet() {
        let feat = |id: &str, types: &[&str]| {
            let mut feat = entry(id, EntryKind::Feat, 0);
            feat.fields = TypedFields::Feat(cast_iron_schema::FeatFields {
                feat_types: types.iter().map(|kind| kind.to_string()).collect(),
                ..Default::default()
            });
            feat
        };
        let facets = canonical_facets(&[
            feat("ref/feat/acrobatic", &[]),
            feat("ref/feat/power-attack", &["Combat"]),
            feat("ref/feat/spider-step", &["General"]),
        ]);
        let of = |id: &str| facets[&EntryId::parse(id).unwrap()].clone();
        let general = vec![("feat_type".to_string(), "General".to_string())];
        assert_eq!(of("ref/feat/acrobatic"), general);
        assert_eq!(of("ref/feat/spider-step"), general);
        assert_eq!(
            of("ref/feat/power-attack"),
            vec![("feat_type".to_string(), "Combat".to_string())]
        );
    }

    #[test]
    fn an_item_is_found_under_each_common_slot_that_it_prints() {
        for (text, slots) in [
            ("belt", vec!["belt"]),
            ("belt or shoulders", vec!["belt", "shoulders"]),
            ("head and headband", vec!["head", "headband"]),
            ("body and helm", vec!["body", "head"]),
            ("neck, ring, or none", vec!["neck", "ring"]),
            ("none or neck", vec!["neck"]),
            ("arm or wrist", vec!["wrists"]),
            ("arms (cybernetic)", vec!["other"]),
            ("veemod goggles", vec!["other"]),
            ("face", vec!["other"]),
            ("none", vec![]),
            ("weapon", vec![]),
            ("armor/shield quality", vec![]),
        ] {
            assert_eq!(item_slots(text), slots, "{text}");
        }
        // Each slot of the closed list of the corpus is a choice, or stands for no slot.
        for slot in cast_iron_corpus::ITEM_BODY_SLOTS {
            let own = item_slots(slot);
            assert!(
                own == [slot] || own.is_empty() || own == [OTHER_SLOT],
                "{slot}"
            );
        }
        for slot in cast_iron_corpus::ITEM_TECH_SLOTS {
            assert_eq!(item_slots(slot), [OTHER_SLOT], "{slot}");
        }
        for slot in cast_iron_corpus::ITEM_QUALITY_SLOTS {
            assert!(item_slots(slot).is_empty(), "{slot}");
        }
    }

    #[test]
    fn a_creature_is_found_under_every_stat_sets_rating_once() {
        let set = |anchor: &str, cr: &str| cast_iron_schema::StatSet {
            title: anchor.into(),
            anchor: anchor.into(),
            cr: cast_iron_schema::ChallengeRating::parse(cr),
            size: None,
        };
        let mut creature = entry("ref/monster/air-elemental", EntryKind::Creature, 0);
        creature.fields = TypedFields::Creature(Box::new(cast_iron_schema::CreatureFields {
            cr: cast_iron_schema::ChallengeRating::parse("1"),
            ..Default::default()
        }));
        creature.stat_sets = vec![set("a", "1"), set("b", "5"), set("c", "1/2"), set("d", "5")];
        let facets = canonical_facets(&[creature]);
        assert_eq!(
            facets[&EntryId::parse("ref/monster/air-elemental").unwrap()],
            vec![
                ("creature_group".into(), "monster".into()),
                ("cr".into(), "1".into()),
                (cast_iron_search::RATED_SETS_FACET.into(), "4".into()),
                ("cr".into(), "5".into()),
                ("cr".into(), "1/2".into()),
            ]
        );
    }

    #[test]
    fn an_alignment_in_prose_is_found_under_each_alignment_it_names() {
        assert_eq!(alignments("neutral"), ["neutral"]);
        assert_eq!(alignments("neutral (but see below)"), ["neutral"]);
        assert_eq!(
            alignments("chaotic good or chaotic evil"),
            ["chaotic good", "chaotic evil"]
        );
        assert_eq!(alignments("Any alignment (same as creator)"), ALIGNMENTS);
        // Text that names no alignment is kept as printed, not guessed.
        assert_eq!(alignments("As its master"), ["As its master"]);
    }

    #[test]
    fn the_corpus_says_which_creatures_are_npcs_and_a_choice_of_subtypes_is_each_of_them() {
        let creature = |id: &str, tags: &[&str], subtypes: &[&str]| {
            let mut creature = entry(id, EntryKind::Creature, 0);
            creature.tags = tags.iter().map(|tag| tag.to_string()).collect();
            creature.fields = TypedFields::Creature(Box::new(cast_iron_schema::CreatureFields {
                subtypes: subtypes.iter().map(|s| s.to_string()).collect(),
                ..Default::default()
            }));
            creature
        };
        let facets = canonical_facets(&[
            creature("ref/npc/guard", &[], &[]),
            creature("ref/carried/squire", &["humanoid", "npc"], &["human"]),
            creature(
                "ref/monster/guest",
                &[],
                &["air, earth, fire, or water", "cold or fire"],
            ),
        ]);
        let of = |id: &str| -> Vec<String> {
            facets[&EntryId::parse(id).unwrap()]
                .iter()
                .map(|(name, value)| format!("{name}:{value}"))
                .collect()
        };
        assert_eq!(of("ref/npc/guard"), ["creature_group:npc"]);
        assert_eq!(
            of("ref/carried/squire"),
            ["creature_subtype:human", "creature_group:npc"]
        );
        assert_eq!(
            of("ref/monster/guest"),
            [
                "creature_subtype:air",
                "creature_subtype:earth",
                "creature_subtype:fire",
                "creature_subtype:water",
                "creature_subtype:cold",
                "creature_group:monster"
            ]
        );
    }

    #[test]
    fn facets_come_from_typed_fields_and_archetype_edges() {
        let mut spell = entry("ref/spell/fireball", EntryKind::Spell, 0);
        spell.fields = TypedFields::Spell(cast_iron_schema::SpellFields {
            school: "evocation".into(),
            descriptors: vec!["fire".into()],
            levels: vec![cast_iron_schema::SpellLevel {
                class: "Wizard".into(),
                level: 3,
            }],
            ..Default::default()
        });
        let mut archetype = entry("ref/arc-bard/buccaneer", EntryKind::Archetype, 0);
        archetype.relations = vec![cast_iron_schema::Relation {
            kind: RelationKind::Archetype,
            target: EntryId::parse("ref/class/bard").unwrap(),
            label: None,
        }];
        let mut race = entry("ref/race/hillfolk", EntryKind::Race, 0);
        race.race_group = Some(cast_iron_schema::RaceGroup::OtherRace);
        let facets = canonical_facets(&[spell, archetype, race]);
        assert_eq!(
            facets[&EntryId::parse("ref/race/hillfolk").unwrap()],
            vec![("race_group".into(), "other_race".into())]
        );
        assert_eq!(
            facets[&EntryId::parse("ref/spell/fireball").unwrap()],
            vec![
                ("school".into(), "evocation".into()),
                ("descriptor".into(), "fire".into()),
                ("class".into(), "Wizard".into()),
                ("spell_level".into(), "3".into()),
            ]
        );
        assert_eq!(
            facets[&EntryId::parse("ref/arc-bard/buccaneer").unwrap()],
            vec![("archetype_class".into(), "bard".into())]
        );
    }

    #[test]
    fn a_class_option_has_its_group_and_a_racial_trait_its_race() {
        let mut option = entry(
            "ref/rage-power/lesser-celestial-totem",
            EntryKind::ClassOption,
            0,
        );
        option.fields = TypedFields::ClassOption(cast_iron_schema::ClassOptionFields {
            group: "rage-power".into(),
            ..Default::default()
        });
        let part = |race: &str| cast_iron_schema::Relation {
            kind: RelationKind::Part,
            target: EntryId::parse(race).unwrap(),
            label: None,
        };
        let mut standard = entry(
            "ref/racial-trait/darkvision-dwarf",
            EntryKind::RacialTrait,
            0,
        );
        standard.fields = TypedFields::RacialTrait(cast_iron_schema::RacialTraitFields::default());
        standard.relations = vec![part("ref/race/dwarf")];
        let mut alternate = entry("ref/racial-trait/relic-seeker", EntryKind::RacialTrait, 0);
        alternate.fields = TypedFields::RacialTrait(cast_iron_schema::RacialTraitFields {
            alternate: true,
            ..Default::default()
        });
        alternate.relations = vec![part("ref/race/half-elf")];
        // A part of something that is not a racial trait gets no race facet.
        let mut other = entry("ref/rule/part", EntryKind::Rule, 0);
        other.relations = vec![part("ref/race/dwarf")];
        let facets = canonical_facets(&[option, standard, alternate, other]);
        assert_eq!(
            facets[&EntryId::parse("ref/rage-power/lesser-celestial-totem").unwrap()],
            vec![("group".into(), "rage-power".into())]
        );
        assert_eq!(
            facets[&EntryId::parse("ref/racial-trait/darkvision-dwarf").unwrap()],
            vec![("racial_trait_race".into(), "dwarf".into())]
        );
        assert_eq!(
            facets[&EntryId::parse("ref/racial-trait/relic-seeker").unwrap()],
            vec![("racial_trait_race".into(), "half-elf".into())]
        );
        assert!(!facets.contains_key(&EntryId::parse("ref/rule/part").unwrap()));

        // A trait that is part of two races carries both.
        let mut shared = entry("ref/racial-trait/keen-senses", EntryKind::RacialTrait, 0);
        shared.fields = TypedFields::RacialTrait(cast_iron_schema::RacialTraitFields::default());
        shared.relations = vec![part("ref/race/elf"), part("ref/race/half-elf")];
        let facets = canonical_facets(&[shared]);
        assert_eq!(
            facets[&EntryId::parse("ref/racial-trait/keen-senses").unwrap()],
            vec![
                ("racial_trait_race".into(), "elf".into()),
                ("racial_trait_race".into(), "half-elf".into()),
            ]
        );
    }

    #[test]
    fn an_affliction_has_one_type_facet_per_closed_type_tag() {
        let tagged = |id: &str, tags: &[&str]| {
            let mut e = entry(id, EntryKind::Affliction, 0);
            e.tags = tags.iter().map(|t| t.to_string()).collect();
            e
        };
        let poison = tagged("ref/affliction/poison-ex", &["poison"]);
        // A tag outside the closed list is not a type; an untagged affliction has no facet.
        let other = tagged("ref/affliction/other", &["poison", "magic"]);
        let none = tagged("ref/affliction/untagged", &[]);
        let unknown = tagged("ref/affliction/unknown", &["magic"]);
        // The same tag on another kind is no affliction type.
        let mut rule = entry("ref/rule/poison-rules", EntryKind::Rule, 0);
        rule.tags = vec!["poison".into()];
        let facets = canonical_facets(&[poison, other, none, unknown, rule]);
        assert_eq!(
            facets[&EntryId::parse("ref/affliction/poison-ex").unwrap()],
            vec![("affliction_type".into(), "poison".into())]
        );
        assert_eq!(
            facets[&EntryId::parse("ref/affliction/other").unwrap()],
            vec![("affliction_type".into(), "poison".into())]
        );
        for id in [
            "ref/affliction/untagged",
            "ref/affliction/unknown",
            "ref/rule/poison-rules",
        ] {
            assert!(!facets.contains_key(&EntryId::parse(id).unwrap()), "{id}");
        }
    }

    #[test]
    fn trap_and_affliction_facets_come_from_the_printed_rows() {
        let trap = |id: &str, kind: &str, cr: Option<&str>| {
            let mut trap = entry(id, EntryKind::Trap, 0);
            trap.trap = Some(Box::new(cast_iron_schema::TrapFields {
                trap_type: Some(kind.into()),
                cr: cr.and_then(cast_iron_schema::ChallengeRating::parse),
                ..Default::default()
            }));
            trap
        };
        let affliction = |id: &str, save: Option<&str>| {
            let mut affliction = entry(id, EntryKind::Affliction, 0);
            affliction.affliction = Some(Box::new(cast_iron_schema::AfflictionFields {
                save: save.map(Into::into),
                ..Default::default()
            }));
            affliction
        };
        let haunt = |id: &str, row: &str| {
            let text = format!(
                "+++\nid = \"{id}\"\nkind = \"haunt\"\ntitle = \"A\"\n\
                 source_ids = [\"core-rulebook\"]\n\n[fields]\nkind = \"none\"\n+++\n\n\
                 ::: statblock\n{row}\n:::\n"
            );
            let name = id.rsplit('/').next().unwrap();
            let path = std::path::PathBuf::from(format!("entries/haunt/{name}.md"));
            cast_iron_corpus::read_entry(&path, &text, &Default::default()).unwrap()
        };
        let facets = canonical_facets(&[
            trap("ref/trap/pit", "mechanical", Some("1/3")),
            trap("ref/trap/ray", "mechanical and technological", None),
            trap("ref/trap/rune", "magic and technological", Some("5")),
            affliction("ref/affliction/fort", Some("Fortitude DC 17")),
            affliction("ref/affliction/will", Some("Will DC 14")),
            affliction("ref/affliction/unnamed", Some("DC 22")),
            affliction("ref/affliction/unprinted", None),
            haunt("ref/haunt/spot", "CR: 3"),
            haunt("ref/haunt/dash", "CR: -"),
        ]);
        let of = |id: &str| {
            facets
                .get(&EntryId::parse(id).unwrap())
                .into_iter()
                .flatten()
                .map(|(field, value)| format!("{field}:{value}"))
                .collect::<Vec<_>>()
        };
        assert_eq!(of("ref/trap/pit"), ["trap_type:mechanical", "cr:1/3"]);
        assert_eq!(
            of("ref/trap/ray"),
            ["trap_type:mechanical", "trap_type:technological"]
        );
        assert_eq!(
            of("ref/trap/rune"),
            ["trap_type:magic", "trap_type:technological", "cr:5"]
        );
        assert_eq!(of("ref/affliction/fort"), ["affliction_save:Fortitude"]);
        assert_eq!(of("ref/affliction/will"), ["affliction_save:Will"]);
        // A save is never guessed: a bare DC and a missing row have none.
        assert!(of("ref/affliction/unnamed").is_empty());
        assert!(of("ref/affliction/unprinted").is_empty());
        assert_eq!(of("ref/haunt/spot"), ["cr:3"]);
        assert!(of("ref/haunt/dash").is_empty());
    }

    #[test]
    fn a_priced_item_has_its_band_and_its_exact_price() {
        let item = |id: &str, price_cp: Option<u64>| {
            let mut item = entry(id, EntryKind::Item, 0);
            item.price_cp = price_cp;
            item
        };
        let facets = canonical_facets(&[
            item("ref/item/rope", Some(100)),
            item("ref/item/lamp", Some(150_000)),
            item("ref/item/free", Some(0)),
            item("ref/item/artifact", None),
        ]);
        let of = |id: &str| {
            facets
                .get(&EntryId::parse(id).unwrap())
                .into_iter()
                .flatten()
                .map(|(field, value)| format!("{field}:{value}"))
                .collect::<Vec<_>>()
        };
        assert_eq!(of("ref/item/rope"), ["price_band:0-1", "price_cp:100"]);
        assert_eq!(
            of("ref/item/lamp"),
            ["price_band:1000-5000", "price_cp:150000"]
        );
        assert_eq!(of("ref/item/free"), ["price_band:0-1", "price_cp:0"]);
        assert!(of("ref/item/artifact").is_empty());
    }

    #[test]
    fn school_facet_counts_a_noted_school_under_the_school() {
        let mut spell = entry("ref/spell/align-weapon", EntryKind::Spell, 0);
        spell.fields = TypedFields::Spell(cast_iron_schema::SpellFields {
            school: "transmutation [see text]".into(),
            ..Default::default()
        });
        let facets = canonical_facets(&[spell]);
        assert_eq!(
            facets[&EntryId::parse("ref/spell/align-weapon").unwrap()],
            vec![("school".into(), "transmutation".into())]
        );
    }

    #[test]
    fn school_facet_drops_the_bracketed_note_and_the_subschool() {
        assert_eq!(school_facet("transmutation [see text]"), "transmutation");
        assert_eq!(school_facet("Transmutation [see text]"), "transmutation");
        assert_eq!(school_facet("evocation"), "evocation");
        assert_eq!(school_facet("  conjuration   [healing]  "), "conjuration");
        for (school, facet) in [
            ("conjuration (summoning) [see text]", "conjuration"),
            ("Conjuration (Creation Or Calling)", "conjuration"),
            ("multiple (see text)", "multiple"),
        ] {
            assert_eq!(school_facet(school), facet, "{school}");
        }
    }

    #[test]
    fn markup_leaks_reports_each_marker_with_context() {
        assert!(markup_leaks("clean [text] & more").is_empty());
        assert_eq!(markup_leaks("a ‹b› c &#91& d").len(), 3);
    }

    #[test]
    fn markup_gate_fails_on_a_leaked_tag_and_names_the_entry() {
        let mut clean = entry("ref/rule/clean", EntryKind::Rule, 0);
        clean.title = "Clean".into();
        let mut leaky = entry("ref/rule/leaky", EntryKind::Rule, 0);
        leaky.title = "Leaky ‹rule/x›".into();
        let coverage = CoverageReport::default();
        let facets = BTreeMap::new();
        let aliases = BTreeMap::new();
        assert!(check_no_markup_leaks(&[clean.clone()], &facets, &aliases, &coverage).is_ok());
        let error =
            check_no_markup_leaks(&[clean, leaky], &facets, &aliases, &coverage).unwrap_err();
        let text = error.lines.join("\n");
        assert!(text.contains("ref/rule/leaky"), "{text}");
        assert!(
            text.contains("2 occurrence") || text.contains("1 occurrence"),
            "{text}"
        );
    }

    #[test]
    fn shards_stay_under_target_and_keep_id_order() {
        let entries: Vec<RuleEntry> = (0..10)
            .map(|i| entry(&format!("a/e{i}"), EntryKind::Rule, 200_000))
            .chain([entry("a/spell", EntryKind::Spell, 10)])
            .collect();
        let (files, shard_of, largest) = shard(&entries).unwrap();
        let names: Vec<_> = files.iter().map(|(p, _)| p.as_str()).collect();
        assert_eq!(
            names,
            [
                "entries/rule-000.json",
                "entries/rule-001.json",
                "entries/rule-002.json",
                "entries/rule-003.json",
                "entries/rule-004.json",
                "entries/spell-000.json"
            ]
        );
        assert!(files.iter().all(|(_, b)| b.len() <= SHARD_TARGET_BYTES));
        assert_eq!(
            shard_of[&EntryId::parse("a/e0").unwrap()],
            "entries/rule-000.json"
        );
        assert_eq!(
            shard_of[&EntryId::parse("a/e9").unwrap()],
            "entries/rule-004.json"
        );
        assert!(largest.1 > 200_000);
        let parsed: Vec<RuleEntry> = serde_json::from_slice(&files[0].1).unwrap();
        assert_eq!(parsed.len(), 2);
    }

    #[test]
    fn a_single_oversized_entry_gets_its_own_shard() {
        let entries = vec![
            entry("a/big", EntryKind::Rule, 700_000),
            entry("a/small", EntryKind::Rule, 10),
        ];
        let (files, _, _) = shard(&entries).unwrap();
        assert_eq!(files.len(), 2);
        assert!(files[0].1.len() > SHARD_TARGET_BYTES);
    }
}
