//! One search run: from the index in hand to everything that a page draws. Nothing here waits or
//! touches the page, so tests run it natively. The results page and Quick search both call
//! [`find`].

use crate::discovery::{Ready, Shelf};
use crate::facets::{facet_fields_for, rated, row_facet_tags, sort_facet_values};
use crate::revisions::{self, EffectiveRevisions};
use crate::views::quick_rows::{dedupe_hits, shortest_completion_first};
use cast_iron_schema::EntryKind;
use cast_iron_search::{
    BOOK_SECTION_KIND, FilterCounts, Hit, HitSummary, Query, SearchIndex, Snippet,
};
use std::collections::BTreeMap;

/// How many book sections the results page lists before the entry results.
const SECTION_LIMIT: usize = 8;

#[derive(Debug, Clone)]
pub(crate) struct SearchHit {
    pub(crate) hit: Hit,
    pub(crate) variants: Vec<Hit>,
    pub(crate) tags: Vec<String>,
    /// For a folded group whose title does not match: the heading that does, with its marks.
    pub(crate) heading: Option<Snippet>,
}

/// One book-section row. The target comes from the document metadata, not from an entry id.
#[derive(Debug, Clone)]
pub(crate) struct SectionHit {
    pub(crate) hit: Hit,
    pub(crate) chapter: String,
    pub(crate) anchor: String,
}

/// What a run makes of its matches.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Shape<'a> {
    /// The results page: the printings of a title and kind folded into one row, the book
    /// sections, the counts of the filters and the values that they offer. `kinds` are the kinds
    /// that the reader chose. The query can name every kind for a limited search.
    Page { kinds: &'a [EntryKind] },
    /// Quick search: at most `rows` names, the shortest completion first, one row for each title
    /// and kind. The limit of the query is how far it looks.
    Names { rows: usize },
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Options<'a> {
    pub(crate) shape: Shape<'a>,
    /// Add the matches of the inactive books after the others.
    pub(crate) include_inactive: bool,
}

/// The values that the filters offer depend on the library, the active books and whether the
/// inactive books are shown, not on the words. A page keeps them between runs.
pub(crate) type FacetCache = Option<((u64, bool), BTreeMap<String, Vec<String>>)>;

/// Everything that a run found.
#[derive(Debug, Default)]
pub(crate) struct Found {
    /// The rows of the active books, then those of the inactive books if they are asked for. The
    /// highlights, excerpts and tags are not filled: [`materialize_search_hits`] fills the ones
    /// that go on screen.
    pub(crate) rows: Vec<SearchHit>,
    /// How many of `rows` are of the active books.
    pub(crate) active_rows: usize,
    /// How many matches `rows` were folded from.
    pub(crate) total: usize,
    /// How many rows the inactive books add. A [`Shape::Names`] run whose look stopped at its
    /// limit reports that limit.
    pub(crate) inactive_count: usize,
    /// The inactive book with the most matches, and how many other books hold some. Page only.
    pub(crate) inactive_book: Option<(String, usize)>,
    /// The first book sections, with their highlights. Page only.
    pub(crate) sections: Vec<SectionHit>,
    pub(crate) section_total: usize,
    /// A corrected spelling of the query, when it found little and a near name exists.
    pub(crate) correction: Option<String>,
    /// When the chosen kinds have no match: the other kinds that hold an entry of the typed name,
    /// with their number of matches. Page only.
    pub(crate) named_kinds: Vec<(EntryKind, u32)>,
    /// Page only.
    pub(crate) counts: Option<FilterCounts>,
    /// The values of each filter of the chosen kinds. Page only.
    pub(crate) facets: Vec<(String, Vec<String>)>,
    /// The part of the run that ranks, without the counts and filter values.
    pub(crate) engine_ms: f64,
}

/// Runs `query` against `ready`. `revisions` are those in force for the active books, and `now`
/// is the clock of [`Found::engine_ms`].
pub(crate) fn find<S: Shelf>(
    ready: &Ready<S>,
    revisions: Option<&EffectiveRevisions>,
    query: &Query,
    options: Options<'_>,
    cache: &mut FacetCache,
    now: impl Fn() -> f64,
) -> Found {
    let started = now();
    // A revision is a second indexed document with the same title. Rewrite it to the original id
    // and keep one row, so a search never shows the pair.
    let mut hits = ready.search_summaries(query);
    let searched_ms = now() - started;
    if let Some(revisions) = revisions {
        hits = revisions::effective_hits(hits, revisions.view(), |id| ready.is_eligible(id));
    }
    // Whether the reader can see the entry while the revisions are in force.
    let shown = |id: &str| revisions.is_none_or(|state| !state.hides(id));
    let kinds = match options.shape {
        Shape::Page { kinds } => kinds,
        Shape::Names { rows } => {
            let found = names(ready, query, options.include_inactive, rows, hits, shown);
            return Found {
                engine_ms: searched_ms,
                ..found
            };
        }
    };
    let include = options.include_inactive;
    let section_hits = ready.section_summaries(query);
    let mut extra = if ready.shelf.has_inactive_books() {
        ready.inactive_summaries(query)
    } else {
        Vec::new()
    };
    extra.retain(|hit| shown(&hit.id));
    let inactive_book = inactive_matches(
        &extra,
        |hit| ready.shelf.book_of(hit),
        |id| ready.shelf.tier(id),
    )
    .map(|(source, others)| {
        let title = ready.shelf.source_title(&source).unwrap_or(source);
        (title, others)
    });
    let total = hits.len() + if include { extra.len() } else { 0 };
    // Fold printings within each set so inactive rows never displace active ones. The hint counts
    // the folded rows, which is what Show adds to the count above it.
    let hidden = grouped_hits(extra);
    let inactive_count = hidden.len();
    let correction = ready
        .suggest_correction(
            &query.text,
            &query.filters,
            true,
            total + section_hits.len(),
        )
        .map(|correction| correction.text);
    let counted = |id: &str| ready.counts(revisions, id);
    // The chosen kind has nothing: find the kinds that hold an entry of this name.
    let mut named_kinds = Vec::new();
    if total == 0 && !kinds.is_empty() {
        named_kinds = ready.named_kinds(query, counted);
        named_kinds.retain(|(kind, _)| !kinds.contains(kind));
    }
    let mut rows = grouped_hits(hits);
    let active_rows = rows.len();
    if include {
        rows.extend(hidden);
    }
    // Only the sections that the page lists scan their text for highlights.
    let highlighter = ready.index.highlighter(query);
    let section_total = section_hits.len();
    let sections = section_hits
        .into_iter()
        .take(SECTION_LIMIT)
        .filter_map(|summary| {
            let mut hit = summary.into_hit();
            let doc = ready.index.doc(hit.ord)?;
            let (chapter, anchor) = (doc.chapter.to_string(), doc.anchor.to_string());
            ready.index.materialize_hit(&highlighter, &mut hit);
            Some(SectionHit {
                hit,
                chapter,
                anchor,
            })
        })
        .collect();
    let engine_ms = now() - started;
    let counts = if include {
        let mask = ready.index.eligible_mask(|doc| {
            doc.kind != BOOK_SECTION_KIND && ready.in_limit(doc.id) && counted(doc.id)
        });
        ready
            .index
            .filter_counts_masked(&query.text, &query.filters, &mask)
    } else {
        let has_revisions = u64::from(revisions.is_some());
        ready.filter_counts_counted_cached(&query.text, &query.filters, has_revisions, counted)
    };
    Found {
        rows,
        active_rows,
        total,
        inactive_count,
        inactive_book,
        sections,
        section_total,
        correction,
        named_kinds,
        counts: Some(counts),
        facets: facet_values(ready, kinds, include, shown, cache),
        engine_ms,
    }
}

/// The values that each filter of `kinds` offers, from `cache` when it has them.
fn facet_values<S: Shelf>(
    ready: &Ready<S>,
    kinds: &[EntryKind],
    include: bool,
    shown: impl Fn(&str) -> bool,
    cache: &mut FacetCache,
) -> Vec<(String, Vec<String>)> {
    let key = (ready.revision, include);
    let mut facets = Vec::new();
    for (field, _) in facet_fields_for(kinds) {
        // The values are of every kind, so an older library would offer the creature ratings for
        // traps or haunts that it has none for.
        if field == "cr" && !rated(kinds, &ready.index) {
            continue;
        }
        if !matches!(cache, Some((cached, _)) if *cached == key) {
            *cache = Some((key, BTreeMap::new()));
        }
        let Some((_, known)) = cache else {
            continue;
        };
        let values = known.entry(field.to_owned()).or_insert_with(|| {
            let pairs = ready
                .index
                .facet_values_eligible(field, |id| (include || ready.is_eligible(id)) && shown(id));
            let mut values = pairs.into_iter().map(|(v, _)| v).collect::<Vec<_>>();
            sort_facet_values(field, &mut values);
            values
        });
        facets.push((field.to_owned(), values.clone()));
    }
    facets
}

/// The run of [`Shape::Names`].
fn names<S: Shelf>(
    ready: &Ready<S>,
    query: &Query,
    include: bool,
    limit: usize,
    hits: Vec<HitSummary>,
    shown: impl Fn(&str) -> bool,
) -> Found {
    let correction = ready
        .suggest_correction(&query.text, &query.filters, false, hits.len())
        .map(|correction| correction.text);
    let mut hits = dedupe_hits(shortest_completion_first(hits, &query.text), limit);
    let active_rows = hits.len();
    let total = active_rows;
    // Apply the inactive predicate before the limit, even when active hits fill the list.
    let mut inactive_count = 0;
    if ready.shelf.has_inactive_books() {
        let mut extra = ready.inactive_summaries(query);
        let capped = extra.len() >= query.limit;
        extra.retain(|hit| shown(&hit.id));
        // One count per title and kind, as the rows and the results page show them.
        let extra = dedupe_hits(shortest_completion_first(extra, &query.text), usize::MAX);
        // A capped lookup stays capped when a revision hides some of its hits.
        inactive_count = match extra.len() {
            1.. if capped => query.limit,
            n => n,
        };
        if include {
            hits.extend(extra.into_iter().take(limit));
        }
    }
    Found {
        rows: hits.into_iter().map(SearchHit::from).collect(),
        active_rows,
        total,
        inactive_count,
        correction,
        ..Found::default()
    }
}

impl From<HitSummary> for SearchHit {
    fn from(summary: HitSummary) -> Self {
        Self {
            hit: summary.into_hit(),
            variants: Vec::new(),
            tags: Vec::new(),
            heading: None,
        }
    }
}

/// What folds results into one row: the kind and the title. The reference panels of an entry count
/// with the same key, so that their number is the number of rows here.
pub(crate) fn fold_key(kind: &str, title: &str) -> (String, String) {
    (
        kind.to_string(),
        crate::views::source_variants::normalized_title(title),
    )
}

/// Keep the best ranked record as the group position, retaining every publication choice.
pub(crate) fn grouped_hits(hits: Vec<HitSummary>) -> Vec<SearchHit> {
    let mut positions = BTreeMap::<(String, String), usize>::new();
    let mut groups: Vec<SearchHit> = Vec::new();
    for summary in hits {
        let key = fold_key(&summary.kind, &summary.title);
        if let Some(&position) = positions.get(&key) {
            groups[position].variants.push(summary.into_hit());
        } else {
            positions.insert(key, groups.len());
            groups.push(summary.into());
        }
    }
    groups
}

/// The book to name for the hidden matches, and how many other books hold some: the one with the
/// most hidden matches, then the higher-priority `Tier`, then the source id ascending, so a tie
/// is deterministic. `None` when nothing is hidden.
pub(crate) fn inactive_matches<T: Ord>(
    hits: &[HitSummary],
    source_of: impl Fn(&HitSummary) -> String,
    tier_of: impl Fn(&str) -> T,
) -> Option<(String, usize)> {
    let mut counts = BTreeMap::<String, usize>::new();
    for hit in hits {
        *counts.entry(source_of(hit)).or_default() += 1;
    }
    let (source, _) = counts.iter().max_by(|a, b| {
        a.1.cmp(b.1)
            .then_with(|| tier_of(b.0).cmp(&tier_of(a.0)))
            .then_with(|| b.0.cmp(a.0))
    })?;
    Some((source.clone(), counts.len() - 1))
}

/// Fills the highlights, the excerpts and the facet tags of the rows that go on screen (#790, #794).
/// Everything comes from the index: a list never waits for a file.
pub(crate) fn materialize_search_hits(idx: &SearchIndex, query: &Query, hits: &mut [SearchHit]) {
    let highlighter = idx.highlighter(query);
    for result in hits.iter_mut() {
        idx.materialize_hit(&highlighter, &mut result.hit);
        if let Some(doc) = idx.doc(result.hit.ord) {
            result.tags = row_facet_tags(doc.kind, doc.facets);
        }
        for hit in &mut result.variants {
            idx.materialize_hit(&highlighter, hit);
        }
        if !result.variants.is_empty() {
            result.heading = std::iter::once(&result.hit)
                .chain(&result.variants)
                .find_map(|hit| hit.alias.as_deref())
                .map(|alias| idx.snippet_for(&highlighter, alias));
        }
    }
}

/// Take one slice per set so active groups never use up the inactive page allowance.
pub(crate) fn next_hits(
    grouped: &[SearchHit],
    active_groups: usize,
    active: usize,
    inactive: usize,
    limit: usize,
) -> (Vec<SearchHit>, usize) {
    let (first, second) = grouped.split_at(active_groups);
    let mut next = first[active..limit.min(first.len())].to_vec();
    let added_active = next.len();
    next.extend_from_slice(&second[inactive..limit.min(second.len())]);
    (next, added_active)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::discovery::{CountedKey, SelectionMasks};
    use crate::graph::Relations;
    use crate::views::book_tier::Tier;
    use cast_iron_schema::EntryId;
    use cast_iron_schema::{RelationEdge, RelationIndex, RelationKind};
    use cast_iron_search::{DocInput, EligibleMask, IndexBuilder};
    use std::collections::BTreeSet;
    use std::rc::Rc;

    const BASE: &str = "ref/feat/base";
    const REVISION: &str = "ref/feat/base/revised";

    /// Books `a` and `b` are on and `c` is off.
    struct Books {
        inactive: bool,
    }

    impl Shelf for Books {
        fn has_inactive_books(&self) -> bool {
            self.inactive
        }
        fn book_of(&self, hit: &HitSummary) -> String {
            hit.source.clone()
        }
        fn source_title(&self, source: &str) -> Option<String> {
            Some(format!("Book {}", source.to_uppercase()))
        }
        fn tier(&self, _: &str) -> Tier {
            Tier::Other
        }
        fn counted_mask(
            &self,
            _: u64,
            _: CountedKey,
            build: impl FnOnce() -> EligibleMask,
        ) -> Rc<EligibleMask> {
            Rc::new(build())
        }
    }

    fn index() -> SearchIndex {
        let mut builder = IndexBuilder::new();
        let docs = [
            ("ref/feat/power", "Power Attack", "feat", "a"),
            ("ref/feat/power/b", "Power Attack", "feat", "b"),
            (BASE, "Dodge", "feat", "a"),
            (REVISION, "Dodge", "feat", "b"),
            ("ref/feat/hidden", "Power Critical", "feat", "c"),
            ("ref/rule/flanking", "Flanking", "rule", "a"),
            ("section:a", "Flanking in melee", BOOK_SECTION_KIND, "a"),
        ];
        for (id, title, kind, source) in docs {
            builder.add(DocInput {
                id: id.into(),
                title: title.into(),
                kind: kind.into(),
                source: source.into(),
                text: "strike a foe".into(),
                facets: vec![("feat_type".into(), "Combat".into())],
                chapter: "ref/rule/combat".into(),
                anchor: "melee".into(),
                ..DocInput::default()
            });
        }
        builder.build()
    }

    fn eligible() -> BTreeSet<String> {
        cast_iron_sort::set_of(
            [
                "ref/feat/power",
                "ref/feat/power/b",
                BASE,
                REVISION,
                "ref/rule/flanking",
            ]
            .map(str::to_owned),
        )
    }

    fn ready() -> Ready<Books> {
        let index = Rc::new(index());
        let ids = eligible();
        let masks = SelectionMasks::build(&index, &ids, |book| book != "c");
        Ready {
            index,
            masks: Rc::new(masks),
            eligible_ids: Rc::new(ids),
            limit: None,
            revision: 0,
            shelf: Books { inactive: true },
        }
    }

    fn revisions() -> EffectiveRevisions {
        let relations = Rc::new(Relations::new(RelationIndex {
            counts: BTreeMap::new(),
            edges: vec![RelationEdge(
                EntryId::parse(REVISION).unwrap(),
                RelationKind::Revision,
                EntryId::parse(BASE).unwrap(),
                None,
            )],
        }));
        let ids = Rc::new(eligible());
        EffectiveRevisions::build(
            relations,
            |id| ids.contains(id.as_str()),
            |_| None,
            |_| None,
            Rc::clone(&ids),
        )
    }

    fn query(text: &str) -> Query {
        Query {
            text: text.into(),
            limit: usize::MAX,
            ..Query::default()
        }
    }

    fn page(text: &str, kinds: &[EntryKind], include_inactive: bool) -> Found {
        let mut query = query(text);
        query.filters.kinds = kinds.iter().map(|k| k.slug().to_owned()).collect();
        find(
            &ready(),
            Some(&revisions()),
            &query,
            Options {
                shape: Shape::Page { kinds },
                include_inactive,
            },
            &mut None,
            || 0.0,
        )
    }

    fn ids(found: &Found) -> Vec<&str> {
        let mut ids: Vec<&str> = found.rows.iter().map(|row| row.hit.id.as_str()).collect();
        cast_iron_sort::sort(&mut ids);
        ids
    }

    #[test]
    fn a_page_folds_the_printings_and_the_revision_and_lists_the_sections() {
        let found = page("strike", &[], false);
        // Dodge and its revision are one row under the original id, and so are the two printings
        // of Power Attack.
        assert_eq!(found.rows.len(), 3);
        assert!(ids(&found).contains(&BASE));
        assert!(!ids(&found).contains(&REVISION));
        let group = found
            .rows
            .iter()
            .find(|row| row.hit.title == "Power Attack")
            .unwrap();
        assert_eq!(group.variants.len(), 1);
        assert_eq!(found.active_rows, 3);
        assert_eq!(found.section_total, 1);
        assert_eq!(found.sections[0].chapter, "ref/rule/combat");
        assert_eq!(found.sections[0].anchor, "melee");
        assert_eq!(found.counts.as_ref().unwrap().total, 4);
        assert!(found.facets.is_empty());
    }

    #[test]
    fn a_page_says_what_the_inactive_books_hold_and_adds_it_when_asked() {
        let found = page("strike", &[], false);
        assert_eq!(found.inactive_count, 1);
        assert_eq!(found.inactive_book, Some(("Book C".to_string(), 0)));
        assert!(!ids(&found).contains(&"ref/feat/hidden"));
        let shown = page("strike", &[], true);
        assert_eq!(shown.rows.len(), 4);
        assert_eq!(shown.active_rows, 3);
        assert_eq!(shown.rows[3].hit.id, "ref/feat/hidden");
        assert_eq!(shown.total, found.total + 1);
    }

    #[test]
    fn a_page_offers_a_correction_the_filter_values_and_the_kind_of_the_name() {
        let found = page("flankng", &[], false);
        assert!(found.rows.is_empty());
        assert_eq!(found.correction.as_deref(), Some("flanking"));
        let spells = page("power attack", &[EntryKind::Spell], false);
        assert!(spells.rows.is_empty());
        assert_eq!(spells.named_kinds, [(EntryKind::Feat, 2)]);
        let feats = page("strike", &[EntryKind::Feat], false);
        assert_eq!(
            feats.facets,
            [("feat_type".to_string(), vec!["Combat".to_string()])]
        );
        assert!(feats.named_kinds.is_empty());
    }

    #[test]
    fn filter_values_are_read_from_the_cache_on_the_next_run() {
        let ready = ready();
        let kinds = [EntryKind::Feat];
        let mut cache = None;
        let options = Options {
            shape: Shape::Page { kinds: &kinds },
            include_inactive: false,
        };
        find(&ready, None, &query("strike"), options, &mut cache, || 0.0);
        // A value that only the cache holds shows that the next run did not read the index.
        let (_, values) = cache.as_mut().unwrap();
        values.insert("feat_type".to_string(), vec!["Kept".to_string()]);
        let found = find(&ready, None, &query("foe"), options, &mut cache, || 0.0);
        assert_eq!(found.facets[0].1, ["Kept"]);
    }

    #[test]
    fn names_are_limited_without_doubles_or_sections() {
        let mut query = query("power");
        query.limit = 64;
        let run = |rows, include_inactive| {
            find(
                &ready(),
                Some(&revisions()),
                &query,
                Options {
                    shape: Shape::Names { rows },
                    include_inactive,
                },
                &mut None,
                || 0.0,
            )
        };
        let found = run(8, false);
        assert_eq!(found.rows.len(), 1);
        assert_eq!(found.rows[0].hit.title, "Power Attack");
        assert!(found.rows[0].variants.is_empty());
        assert!(found.sections.is_empty());
        assert_eq!(found.inactive_count, 1);
        assert_eq!(run(8, true).rows.len(), 2);
        assert!(run(0, false).rows.is_empty());
    }
}
