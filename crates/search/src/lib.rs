//! Offline search: normalization, deterministic index building, BM25 ranking
//! with title boosts, prefix matching, filters, and highlighted snippets.
//! Compiles for native and `wasm32-unknown-unknown`.

// Tests do not ship in the WASM, so `clippy.toml` does not bind them.
#![cfg_attr(test, allow(clippy::disallowed_methods))]
#![cfg_attr(not(test), deny(clippy::unwrap_used))]

mod build;
mod correct;
mod excerpts;
mod lookups;
mod mask;
mod metadata;
mod query;
mod store;
mod text;

#[cfg(test)]
mod tests;

pub use build::IndexBuilder;
pub use correct::{CORRECTION_MAX_HITS, Correction, CorrectionWarmer};
pub use mask::EligibleMask;
#[cfg(feature = "profile")]
pub use query::SearchTiming;
pub use query::{Highlighter, HitSummary, NameMatch};
pub use store::{IndexError, IndexLoader};
pub use text::{for_each_word, normalize, tokenize};

use metadata::MetaSection;
use std::sync::Arc;
use store::{PostingsSection, TextSection};

/// Bumped whenever the serialized layout changes.
///
/// 3: compact postings and v3 metadata/text layout. Version 2 remains readable through the
/// explicit legacy decoder while installed libraries are upgraded.
pub const INDEX_FORMAT_VERSION: u32 = 3;

/// A facet that only orders a list (#943): the exact price of an item. No result counts it.
pub const ORDER_FACET: &str = "price_cp";

/// A facet that only a row shows (#1171): the CR change of a template as printed.
pub const PRINTED_CR_FACET: &str = "template_cr_printed";

/// Printed environment and paired alternatives for the two creature lists.
pub const HABITAT_FACET: &str = "creature_habitat";

/// Number of separately addable stat sets, even when their ratings coincide.
pub const RATED_SETS_FACET: &str = "rated_sets";

/// Whether results are counted by `field`. No filter offers the values of the others.
pub(crate) fn is_counted(field: &str) -> bool {
    !matches!(
        field,
        ORDER_FACET | PRINTED_CR_FACET | HABITAT_FACET | RATED_SETS_FACET
    )
}

/// The kind of a book-section document: a node of a book's contents tree. Its id is not an
/// entry id; the result opens `chapter` at `anchor` on the book's chapter page.
pub const BOOK_SECTION_KIND: &str = "book-section";

/// The rank of a source that has no assigned rank. A lower rank sorts first on a relevance tie,
/// so the neutral rank sorts last. See [`SearchIndex::set_source_ranks`].
pub const NEUTRAL_SOURCE_RANK: u8 = u8::MAX;

/// A document to index.
#[derive(Debug, Clone, Default)]
pub struct DocInput {
    pub id: String,
    pub title: String,
    pub aliases: Vec<String>,
    pub kind: String,
    pub source: String,
    pub section: String,
    pub facets: Vec<(String, String)>,
    pub text: String,
    /// For a book-section document, the permanent id of the chapter page it opens.
    pub chapter: String,
    /// For a book-section document, the anchor of its row on that page. Empty for the chapter.
    pub anchor: String,
}

/// Borrowed view of a stored document's metadata.
#[derive(Debug, Clone, Copy)]
pub struct DocView<'a> {
    pub id: &'a str,
    pub title: &'a str,
    pub kind: &'a str,
    pub source: &'a str,
    pub section: &'a str,
    pub facets: &'a [(Arc<str>, Arc<str>)],
    pub chapter: &'a str,
    pub anchor: &'a str,
}

/// Kinds and sources are OR within a list, AND across lists. Facets are OR
/// within one field and AND across fields. Comparison is case-insensitive.
#[derive(Default, Clone, Debug)]
pub struct Filters {
    pub kinds: Vec<String>,
    pub sources: Vec<String>,
    pub facets: Vec<(String, String)>,
}

impl Filters {
    pub fn is_empty(&self) -> bool {
        self.kinds.is_empty() && self.sources.is_empty() && self.facets.is_empty()
    }
}

/// A search request. `limit` 0 means the default of 50.
#[derive(Default, Clone, Debug)]
pub struct Query {
    pub text: String,
    pub filters: Filters,
    pub limit: usize,
}

/// Preview text with byte ranges of highlighted matches.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snippet {
    pub text: String,
    pub matches: Vec<(usize, usize)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub ord: u32,
    pub id: String,
    pub title: String,
    pub kind: String,
    pub source: String,
    pub score: f32,
    pub title_matches: Vec<(usize, usize)>,
    pub snippet: Snippet,
    /// The first alias of the document that holds every query word, when no word of the title
    /// matched.
    /// Filled by [`SearchIndex::materialize_hit`] and the full search. An alias is a name that
    /// the compiler added, such as a class feature heading (#540), so the caller can tell that
    /// the query named a part of the entry and open it there. Not part of the index format.
    pub alias: Option<String>,
}

/// Counts behind the filter chips; see [`SearchIndex::filter_counts_eligible`]. Facet keys are
/// `(lowercase field, value as indexed)`; kinds and sources are keyed as indexed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FilterCounts {
    /// Documents that match the query text and every active filter: the full result count.
    pub total: u32,
    pub kinds: std::collections::BTreeMap<String, u32>,
    pub sources: std::collections::BTreeMap<String, u32>,
    pub facets: std::collections::BTreeMap<(String, String), u32>,
}

impl FilterCounts {
    pub fn kind(&self, kind: &str) -> u32 {
        self.kinds.get(kind).copied().unwrap_or(0)
    }
    pub fn source(&self, source: &str) -> u32 {
        self.sources.get(source).copied().unwrap_or(0)
    }
    pub fn facet(&self, field: &str, value: &str) -> u32 {
        self.facets
            .get(&(field.to_lowercase(), value.to_string()))
            .copied()
            .unwrap_or(0)
    }
}

/// Document lists for every filter value, built once from the metadata. Counting a chip then
/// reads a membership list instead of scanning every document once per filter.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct DocLists {
    pub kinds: std::collections::BTreeMap<String, Vec<u32>>,
    pub sources: std::collections::BTreeMap<String, Vec<u32>>,
    /// Lowercase field -> value as indexed -> document ordinals, ascending.
    pub facets: std::collections::BTreeMap<String, std::collections::BTreeMap<String, Vec<u32>>>,
    /// Counts over every document, with no query and no filters.
    pub totals: FilterCounts,
}

/// The books a document belongs to beyond its own `source`, by document ordinal. Plain data
/// from the caller (see [`SearchIndex::set_extra_sources`]); never serialized.
pub(crate) type ExtraSources = std::collections::BTreeMap<u32, Vec<String>>;

impl DocLists {
    fn build(docs: &[store::DocMeta], extra: &ExtraSources) -> Self {
        let mut lists = Self::default();
        let mut seen: Vec<(&str, &str)> = Vec::new();
        for (ord, doc) in docs.iter().enumerate() {
            let ord = ord as u32;
            lists
                .kinds
                .entry(doc.kind.to_string())
                .or_default()
                .push(ord);
            // A topic page has no source (#989), so no book counts it.
            if !doc.source.is_empty() {
                lists
                    .sources
                    .entry(doc.source.to_string())
                    .or_default()
                    .push(ord);
            }
            for book in extra.get(&ord).into_iter().flatten() {
                lists.sources.entry(book.clone()).or_default().push(ord);
            }
            seen.clear();
            for (field, value) in &doc.facets {
                if seen.contains(&(field.as_ref(), value.as_ref())) {
                    continue;
                }
                seen.push((field.as_ref(), value.as_ref()));
                lists
                    .facets
                    .entry(field.to_lowercase())
                    .or_default()
                    .entry(value.to_string())
                    .or_default()
                    .push(ord);
            }
        }
        lists.totals.total = docs.len() as u32;
        for (kind, ords) in &lists.kinds {
            lists.totals.kinds.insert(kind.clone(), ords.len() as u32);
        }
        for (source, ords) in &lists.sources {
            lists
                .totals
                .sources
                .insert(source.clone(), ords.len() as u32);
        }
        for (field, values) in &lists.facets {
            if !is_counted(field) {
                continue;
            }
            for (value, ords) in values {
                lists
                    .totals
                    .facets
                    .insert((field.clone(), value.clone()), ords.len() as u32);
            }
        }
        lists
    }
}

/// Like the spelling cache, filter lists are derived from metadata and extra
/// memberships. Warming the cache must leave index equality unchanged.
#[derive(Debug, Clone, Default)]
struct LazyDocLists(std::sync::OnceLock<DocLists>);

impl PartialEq for LazyDocLists {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// An immutable, queryable index.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchIndex {
    pub(crate) meta: MetaSection,
    pub(crate) postings: PostingsSection,
    pub(crate) texts: TextSection,
    doc_lists: LazyDocLists,
    /// Source ranks by source id, kept so `set_extra_sources` and `active_doc_ranks` can
    /// compute the best tier across all active member books (#792).
    pub(crate) source_ranks: std::collections::BTreeMap<String, u8>,
    /// Tie-break rank per document ordinal, empty until [`SearchIndex::set_source_ranks`] runs.
    /// Not serialized: the client derives it from the catalog, so the format is unchanged.
    pub(crate) doc_ranks: Vec<u8>,
    /// Printing recency per document ordinal, empty until [`SearchIndex::set_printing_recency`]
    /// runs. A larger value is a newer printing; 0 is undated. Not serialized.
    pub(crate) doc_recency: Vec<u32>,
    /// The other books a document belongs to, besides its own `source`. Empty until
    /// [`SearchIndex::set_extra_sources`] runs. Not serialized, so the format is unchanged.
    pub(crate) extra_sources: ExtraSources,
    /// The words of titles and aliases, built when the first correction is asked for. Not
    /// serialized, so the format is unchanged.
    pub(crate) names: correct::LazyNames,
    pub(crate) format_version: u32,
}

impl SearchIndex {
    pub(crate) fn from_parts(
        meta: MetaSection,
        postings: PostingsSection,
        texts: TextSection,
        format_version: u32,
    ) -> Self {
        Self {
            meta,
            postings,
            texts,
            doc_lists: Default::default(),
            source_ranks: std::collections::BTreeMap::new(),
            doc_ranks: Vec::new(),
            doc_recency: Vec::new(),
            extra_sources: ExtraSources::new(),
            names: correct::LazyNames::default(),
            format_version,
        }
    }

    /// Assigns each source a rank for breaking ties between equally relevant results. A lower
    /// rank sorts first. Relevance always wins: the rank only orders documents whose scores are
    /// exactly equal, ahead of the title and id tie-breaks. A source that is not listed gets
    /// [`NEUTRAL_SOURCE_RANK`], and an index that never receives ranks ranks every document the
    /// same. The ranks are plain data from the caller and are not part of the serialized index.
    pub fn set_source_ranks<'a>(&mut self, ranks: impl IntoIterator<Item = (&'a str, u8)>) {
        let mut by_source = std::collections::BTreeMap::new();
        for (source, rank) in ranks {
            by_source.insert(source.to_owned(), rank);
        }
        self.source_ranks = by_source;
        self.recompute_doc_ranks();
    }

    fn recompute_doc_ranks(&mut self) {
        if self.source_ranks.is_empty() {
            self.doc_ranks = Vec::new();
            return;
        }
        self.doc_ranks = self.active_doc_ranks(|_| true);
    }

    /// Computes per-document tie-break ranks as the best (lowest) tier among each document's
    /// active member books (`doc.source` and `extra_sources`) (#792).
    pub fn active_doc_ranks(&self, book_active: impl Fn(&str) -> bool) -> Vec<u8> {
        if self.source_ranks.is_empty() {
            return Vec::new();
        }
        self.meta
            .docs
            .iter()
            .enumerate()
            .map(|(ord, doc)| {
                let mut best = if book_active(&doc.source) {
                    self.source_ranks
                        .get(doc.source.as_ref())
                        .copied()
                        .unwrap_or(NEUTRAL_SOURCE_RANK)
                } else {
                    NEUTRAL_SOURCE_RANK
                };
                if let Some(extras) = self.extra_sources.get(&(ord as u32)) {
                    for book in extras {
                        if book_active(book) {
                            let r = self
                                .source_ranks
                                .get(book)
                                .copied()
                                .unwrap_or(NEUTRAL_SOURCE_RANK);
                            best = best.min(r);
                        }
                    }
                }
                best
            })
            .collect()
    }

    /// Assigns each document a printing recency, as `(document id, recency)` pairs, for breaking
    /// ties between equally relevant results of the same rule printed in several books. A larger
    /// recency is a newer printing and sorts first; 0 means undated and sorts last. The recency
    /// is a further tie-break after the score and the source rank, ahead of the title and id
    /// tie-breaks, so relevance and product line still win. A document that is not listed counts
    /// as undated, and a pair whose id is not a document is ignored. Plain data from the caller
    /// (the catalog), so the serialized format is unchanged. Each call replaces the earlier pairs.
    pub fn set_printing_recency<'a>(&mut self, recency: impl IntoIterator<Item = (&'a str, u32)>) {
        let mut pairs = recency.into_iter().peekable();
        if pairs.peek().is_none() {
            self.doc_recency = Vec::new();
            return;
        }
        let ords: std::collections::HashMap<&str, usize> = self
            .meta
            .docs
            .iter()
            .enumerate()
            .map(|(ord, doc)| (doc.id.as_str(), ord))
            .collect();
        let mut by_doc = vec![0u32; self.meta.docs.len()];
        for (id, value) in pairs {
            if let Some(&ord) = ords.get(id) {
                by_doc[ord] = value;
            }
        }
        self.doc_recency = by_doc;
    }

    /// Tells the index which further books each entry belongs to, as `(document id, book)`
    /// pairs. The index records one `source` per document; an entry printed in several books
    /// belongs to all of them. A source filter then keeps a document that any of its books
    /// matches, and a source chip counts it once under each book. Ranking and `Hit::source`
    /// still use the document's own source. A pair whose id is not a document is ignored.
    /// Plain data from the caller (the catalog), so the serialized format is unchanged. Each
    /// call replaces the earlier pairs.
    pub fn set_extra_sources<'a>(&mut self, pairs: impl IntoIterator<Item = (&'a str, &'a str)>) {
        let mut ords: std::collections::HashMap<&str, u32> = std::collections::HashMap::new();
        let mut extra = ExtraSources::new();
        let mut wanted: Vec<(&str, &str)> = pairs.into_iter().collect();
        if !wanted.is_empty() {
            ords.extend(
                self.meta
                    .docs
                    .iter()
                    .enumerate()
                    .map(|(ord, doc)| (doc.id.as_str(), ord as u32)),
            );
        }
        cast_iron_sort::sort(&mut wanted);
        wanted.dedup();
        for (id, book) in wanted {
            let Some(&ord) = ords.get(id) else { continue };
            if self.meta.docs[ord as usize].source.as_ref() != book {
                extra.entry(ord).or_default().push(book.to_owned());
            }
        }
        self.doc_lists.0 = DocLists::build(&self.meta.docs, &extra).into();
        self.extra_sources = extra;
        self.recompute_doc_ranks();
    }

    /// Configures source ranks, printing recency, and extra member books in a single pass,
    /// building the document-id map once instead of three times (#790). The filter lists are built
    /// when they are first needed, or by [`Self::warm_filter_lists`].
    pub fn configure<'a>(
        &mut self,
        ranks: impl IntoIterator<Item = (&'a str, u8)>,
        recency: impl IntoIterator<Item = (&'a str, u32)>,
        extra_sources: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) {
        let mut by_source = std::collections::BTreeMap::new();
        for (source, rank) in ranks {
            by_source.insert(source.to_owned(), rank);
        }
        self.source_ranks = by_source;

        let ords: std::collections::HashMap<&str, u32> = self
            .meta
            .docs
            .iter()
            .enumerate()
            .map(|(ord, doc)| (doc.id.as_str(), ord as u32))
            .collect();

        let mut recency_pairs = recency.into_iter().peekable();
        if recency_pairs.peek().is_none() {
            self.doc_recency = Vec::new();
        } else {
            let mut by_doc = vec![0u32; self.meta.docs.len()];
            for (id, value) in recency_pairs {
                if let Some(&ord) = ords.get(id) {
                    by_doc[ord as usize] = value;
                }
            }
            self.doc_recency = by_doc;
        }

        let mut extra = ExtraSources::new();
        let mut wanted: Vec<(&str, &str)> = extra_sources.into_iter().collect();
        cast_iron_sort::sort(&mut wanted);
        wanted.dedup();
        for (id, book) in wanted {
            let Some(&ord) = ords.get(id) else { continue };
            if self.meta.docs[ord as usize].source.as_ref() != book {
                extra.entry(ord).or_default().push(book.to_owned());
            }
        }
        self.doc_lists = Default::default();
        self.extra_sources = extra;
        self.recompute_doc_ranks();
    }

    /// Builds the lists that filters and their counts read. A search without a filter does without
    /// them, so a caller on the main thread can put them in a task of their own.
    pub fn warm_filter_lists(&self) {
        self.doc_lists();
    }

    /// True when the document belongs to `source`: its own source, or an extra book. Case is
    /// ignored, like every filter.
    pub(crate) fn in_source(&self, ord: usize, source: &str) -> bool {
        self.meta.docs[ord].source.eq_ignore_ascii_case(source)
            || self
                .extra_sources
                .get(&(ord as u32))
                .is_some_and(|books| books.iter().any(|book| book.eq_ignore_ascii_case(source)))
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        store::encode(self.format_version, &self.meta, &self.postings, &self.texts)
    }

    /// Never panics; corrupt or truncated input yields `Err`.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, IndexError> {
        store::decode(INDEX_FORMAT_VERSION, bytes)
    }

    /// Starts to read an index in steps. `len` is the size of the file and `header` its first
    /// [`IndexLoader::HEADER_LEN`] bytes. `legacy_v2` as in [`Self::from_legacy_v2_bytes`].
    pub fn loader(len: usize, header: &[u8], legacy_v2: bool) -> Result<IndexLoader, IndexError> {
        let version = if legacy_v2 { 2 } else { INDEX_FORMAT_VERSION };
        IndexLoader::new(version, len, header)
    }

    /// Reads an installed version 2 search index during the schema-9 transition.
    /// Callers must select this path explicitly from the library manifest version.
    pub fn from_legacy_v2_bytes(bytes: &[u8]) -> Result<Self, IndexError> {
        store::decode(2, bytes)
    }

    pub fn doc_count(&self) -> usize {
        self.meta.docs.len()
    }

    pub fn doc(&self, ord: u32) -> Option<DocView<'_>> {
        let d = self.meta.docs.get(ord as usize)?;
        Some(DocView {
            id: &d.id,
            title: &d.title,
            kind: &d.kind,
            source: &d.source,
            section: &d.section,
            facets: &d.facets,
            chapter: &d.chapter,
            anchor: &d.anchor,
        })
    }

    // The app supplies extra memberships immediately after decoding. Building
    // before configure would populate and discard an entire set of filter lists.
    // Standalone callers without configuration still get the default lists.
    fn doc_lists(&self) -> &DocLists {
        self.doc_lists
            .0
            .get_or_init(|| DocLists::build(&self.meta.docs, &self.extra_sources))
    }

    /// Values of a facet field with the number of docs having each, sorted by value.
    pub fn facet_values(&self, field: &str) -> Vec<(String, u32)> {
        self.doc_lists()
            .facets
            .get(&field.to_lowercase())
            .map(|values| {
                values
                    .iter()
                    .map(|(value, ords)| (value.clone(), ords.len() as u32))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Whether a document of `kind` carries a value of `field`. An older library can index a
    /// field for some kinds and not for others, such as the CR of creatures and not of haunts.
    pub fn kind_has_facet(&self, kind: &str, field: &str) -> bool {
        self.doc_lists()
            .facets
            .get(&field.to_lowercase())
            .is_some_and(|values| {
                values.values().flatten().any(|&ord| {
                    self.meta
                        .docs
                        .get(ord as usize)
                        .is_some_and(|doc| &*doc.kind == kind)
                })
            })
    }

    pub fn facet_values_eligible(
        &self,
        field: &str,
        eligible: impl Fn(&str) -> bool,
    ) -> Vec<(String, u32)> {
        let Some(values) = self.doc_lists().facets.get(&field.to_lowercase()) else {
            return Vec::new();
        };
        values
            .iter()
            .filter_map(|(value, ords)| {
                let count = ords
                    .iter()
                    .filter(|&&ord| {
                        self.meta
                            .docs
                            .get(ord as usize)
                            .is_some_and(|doc| eligible(&doc.id))
                    })
                    .count() as u32;
                (count > 0).then(|| (value.clone(), count))
            })
            .collect()
    }

    /// The ids of the eligible documents that carry `value` in facet `field`, in index order.
    /// The field and the value match without regard to case, like a search filter does. A list
    /// page uses this to filter its A to Z list in place.
    pub fn facet_ids_eligible(
        &self,
        field: &str,
        value: &str,
        eligible: impl Fn(&str) -> bool,
    ) -> Vec<&str> {
        let Some(values) = self.doc_lists().facets.get(&field.to_lowercase()) else {
            return Vec::new();
        };
        let mut ords: Vec<u32> = values
            .iter()
            .filter(|(indexed, _)| indexed.eq_ignore_ascii_case(value))
            .flat_map(|(_, ords)| ords.iter().copied())
            .collect();
        cast_iron_sort::sort(&mut ords);
        ords.dedup();
        ords.into_iter()
            .filter_map(|ord| self.meta.docs.get(ord as usize))
            .filter(|doc| eligible(&doc.id))
            .map(|doc| doc.id.as_str())
            .collect()
    }

    /// Every value of a facet field with the rows of its documents, in index order. `row_of` gives
    /// the row of a document id, or `None` for one that the list leaves out. A value without a row
    /// is left out too. One walk over the field, where [`SearchIndex::facet_ids_eligible`] walks
    /// over all values for each value.
    pub fn facet_rows(
        &self,
        field: &str,
        row_of: impl Fn(&str) -> Option<usize>,
    ) -> Vec<(String, Vec<usize>)> {
        let Some(values) = self.doc_lists().facets.get(&field.to_lowercase()) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (value, ords) in values {
            let docs = ords
                .iter()
                .filter_map(|&ord| self.meta.docs.get(ord as usize));
            let rows: Vec<usize> = docs.filter_map(|doc| row_of(&doc.id)).collect();
            if !rows.is_empty() {
                out.push((value.clone(), rows));
            }
        }
        out
    }

    pub fn facet_fields(&self) -> Vec<String> {
        self.facet_fields_eligible(|_| true)
    }

    pub fn facet_fields_eligible(&self, eligible: impl Fn(&str) -> bool) -> Vec<String> {
        let set: std::collections::BTreeSet<&str> = cast_iron_sort::set_of(
            self.meta
                .docs
                .iter()
                .filter(|d| eligible(&d.id))
                .flat_map(|d| d.facets.iter().map(|(f, _)| f.as_ref())),
        );
        set.into_iter().map(String::from).collect()
    }
}
