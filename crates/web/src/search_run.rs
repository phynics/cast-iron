//! One search run: from the index in hand to everything that a page draws. Nothing here waits or
//! touches the page, so tests run it natively.

use crate::discovery::{Ready, Shelf};
use crate::facets::{facet_fields_for, facet_label, rated, sort_facet_values};
use crate::linked::Linked;
use crate::revisions::{self, EffectiveRevisions};
use cast_iron_schema::EntryKind;
use cast_iron_search::{
    BOOK_SECTION_KIND, FilterCounts, Hit, HitSummary, NameMatch, Query, SearchIndex, Snippet,
};
use std::collections::BTreeMap;

#[derive(Debug, Clone)]
pub(crate) struct SearchHit {
    pub(crate) hit: Hit,
    pub(crate) variants: Vec<Hit>,
    /// The school of a spell. A list of spells shows it in the place of the kind.
    pub(crate) school: Option<String>,
    /// The title alone answers the query, so a spell can show its effect.
    pub(crate) spell_title: bool,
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

#[derive(Debug, Clone, Copy)]
pub(crate) struct Options<'a> {
    /// The kinds that the reader chose. The query can name every kind for a limited search.
    pub(crate) kinds: &'a [EntryKind],
    /// Add the matches of the inactive books after the others.
    pub(crate) include_inactive: bool,
    /// Sorted document ordinals named by the installed pack.
    pub(crate) names: &'a [u32],
    /// The query names a localized title. Give its exact matches the first rows.
    pub(crate) promote_names: bool,
}

/// The values that the filters offer depend on the library, the active books and whether the
/// inactive books are shown, not on the words. A page keeps them between runs.
type FacetCache = Option<((u64, bool), BTreeMap<String, Vec<String>>)>;

/// What the rows of each kind depend on: the active books, whether their revisions are known,
/// whether the inactive books are shown, the words, the books that the reader chose and the limit.
/// The chosen kinds and their filters are not part of it.
type KindKey = (
    u64,
    bool,
    bool,
    String,
    Vec<String>,
    Option<Linked>,
    Vec<u32>,
    bool,
);

/// What a page keeps between runs.
#[derive(Default)]
pub(crate) struct RunCache {
    facets: FacetCache,
    kinds: Option<(KindKey, Vec<(EntryKind, usize)>)>,
}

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
    /// How many rows the inactive books add.
    pub(crate) inactive_count: usize,
    /// The book sections, best first. [`section_rows`] fills the ones that go on screen.
    pub(crate) sections: Vec<HitSummary>,
    /// A corrected spelling of the query, when it found little and a near name exists.
    pub(crate) correction: Option<String>,
    /// How many rows each kind has for these words and books, whatever kind is chosen. A kind
    /// without a row is not in it. The printings of a title are one row, as in the list.
    pub(crate) kind_rows: Vec<(EntryKind, usize)>,
    pub(crate) counts: Option<FilterCounts>,
    /// The values of each filter of the chosen kinds.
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
    cache: &mut RunCache,
    now: impl Fn() -> f64,
) -> Found {
    let started = now();
    // A revision is a second indexed document with the same title. Rewrite it to the original id
    // and keep one row, so a search never shows the pair.
    let mut hits = ready.search_summaries(query);
    if let Some(revisions) = revisions {
        hits = revisions::effective_hits(hits, revisions.view(), |id| ready.is_eligible(id));
    }
    names_first(&mut hits, &query.text);
    add_names(ready, query, options, revisions, false, &mut hits);
    // Whether the reader can see the entry while the revisions are in force.
    let shown = |id: &str| revisions.is_none_or(|state| !state.hides(id));
    let Options {
        kinds,
        include_inactive: include,
        names,
        ..
    } = options;
    // The strip names the sections beside every kind, whichever is chosen.
    let mut of_books = query.clone();
    of_books.filters.kinds.clear();
    of_books.filters.facets.clear();
    let sections = ready.section_summaries(&of_books);
    // The hint needs only the number of distinct rows. Rank and materialize the
    // inactive printings only when the reader asks to see them.
    let mut total = hits.len();
    let mut rows = grouped_named_hits(hits, names, |id| {
        ready.shelf.printing_version(id, &query.filters.sources)
    });
    let active_rows = rows.len();
    let inactive_count = if !ready.shelf.has_inactive_books() {
        0
    } else if include || query.limit != usize::MAX || !names.is_empty() {
        let mut extra = ready.inactive_summaries(query);
        add_names(ready, query, options, None, true, &mut extra);
        extra.retain(|hit| shown(&hit.id));
        let n = extra.len();
        let hidden = grouped_named_hits(extra, names, |_| None);
        let count = hidden.len();
        if include {
            total += n;
            rows.extend(hidden);
        }
        count
    } else {
        let hidden = ready
            .index
            .matching_documents(query, &ready.masks.inactive)
            .filter(|doc| shown(doc.id))
            .map(|doc| fold_key(doc.kind, doc.title, None));
        cast_iron_sort::set_of(hidden).len()
    };
    let correction = ready
        .suggest_correction(
            &query.text,
            &query.filters,
            total + if kinds.is_empty() { sections.len() } else { 0 },
        )
        .map(|correction| correction.text);
    let counted = |id: &str| ready.counts(revisions, id);
    let kind_rows = kind_rows(
        ready,
        revisions,
        query,
        &rows,
        shown,
        options,
        &mut cache.kinds,
    );
    let engine_ms = now() - started;
    let counted_names = names_for_counts(ready, revisions, options);
    let counts = if include {
        let mask = ready.index.eligible_mask(|doc| {
            doc.kind != BOOK_SECTION_KIND && ready.in_limit(doc.id) && counted(doc.id)
        });
        ready
            .index
            .filter_counts_with_names(&query.text, &query.filters, &mask, &counted_names)
    } else {
        let has_revisions = u64::from(revisions.is_some());
        ready.filter_counts_counted_cached(
            &query.text,
            &query.filters,
            &counted_names,
            has_revisions,
            counted,
        )
    };
    // A named revision can supply a choice absent from the canonical printing.
    // Extend the returned menu only, so the next English query sees the cached values.
    let mut facets = facet_values(ready, kinds, include, shown, &mut cache.facets);
    for hit in counted_names.iter().filter(|hit| hit.replaces.is_some()) {
        let Some(doc) = ready.index.doc(hit.ordinal) else {
            continue;
        };
        for (field, values) in &mut facets {
            let before = values.len();
            for (key, value) in doc.facets {
                if key.as_ref() == field.as_str() && !values.iter().any(|v| v == value.as_ref()) {
                    values.push(value.to_string());
                }
            }
            if values.len() != before {
                sort_facet_values(field, values);
            }
        }
    }
    Found {
        rows,
        active_rows,
        total,
        inactive_count,
        sections,
        correction,
        kind_rows,
        counts: Some(counts),
        facets,
        engine_ms,
    }
}

/// Count a named revision through its printable document, under the same canonical row.
fn names_for_counts<S: Shelf>(
    ready: &Ready<S>,
    revisions: Option<&EffectiveRevisions>,
    options: Options<'_>,
) -> Vec<NameMatch> {
    options
        .names
        .iter()
        .copied()
        .filter_map(|ordinal| {
            let doc = ready.index.doc(ordinal)?;
            if ready.masks.entries.allows(ordinal as usize) {
                let replaces = revisions.and_then(|state| {
                    let id = cast_iron_schema::EntryId::parse(doc.id).ok()?;
                    let view = state.view();
                    let revision = view.for_revision(&id)?;
                    let base = revision.base.as_str();
                    (view.in_force(&revision.base).is_some()
                        && ready.is_eligible(base)
                        && ready.in_limit(base))
                    .then(|| ready.index.ordinals(base).next())
                    .flatten()
                });
                Some(NameMatch { ordinal, replaces })
            } else if options.include_inactive
                && ready.masks.inactive.allows(ordinal as usize)
                && revisions.is_none_or(|state| !state.hides(doc.id))
            {
                Some(NameMatch {
                    ordinal,
                    replaces: None,
                })
            } else {
                None
            }
        })
        .collect()
}

fn add_names<S: Shelf>(
    ready: &Ready<S>,
    query: &Query,
    options: Options<'_>,
    revisions: Option<&EffectiveRevisions>,
    inactive: bool,
    hits: &mut Vec<HitSummary>,
) {
    if options.names.is_empty() {
        return;
    }
    let mask = if inactive {
        &ready.masks.inactive
    } else {
        &ready.masks.entries
    };
    let mut extra: Vec<_> = ready
        .index
        .named_summaries(options.names, &query.filters, mask)
        .collect();
    if let Some(revisions) = revisions {
        extra = revisions::effective_hits(extra, revisions.view(), |id| ready.is_eligible(id));
    }
    merge_names(hits, extra, options.promote_names);
}

/// Put exact translated-title rows first. The English engine's other rows keep their order.
fn merge_names(hits: &mut Vec<HitSummary>, mut named: Vec<HitSummary>, promote: bool) {
    if promote {
        hits.retain(|ranked| !named.iter().any(|hit| hit.id == ranked.id));
        named.append(hits);
        *hits = named;
    } else {
        for hit in named {
            if !hits.iter().any(|ranked| ranked.id == hit.id) {
                hits.push(hit);
            }
        }
    }
}

/// The printing that supplied the title, even when the route points at its base.
#[cfg(not(feature = "single-file"))]
pub(crate) fn printing_id(index: &SearchIndex, hit: &Hit) -> Option<cast_iron_schema::EntryId> {
    cast_iron_schema::EntryId::parse(index.doc(hit.ord)?.id).ok()
}

/// How many of `rows` each kind has, in the order of the first one.
fn count_kinds<'a>(rows: impl Iterator<Item = &'a SearchHit>) -> Vec<(EntryKind, usize)> {
    let mut counts: Vec<(EntryKind, usize)> = Vec::new();
    for row in rows {
        let Some(kind) = EntryKind::from_slug(&row.hit.kind) else {
            continue;
        };
        match counts.iter_mut().find(|(known, _)| *known == kind) {
            Some((_, count)) => *count += 1,
            None => counts.push((kind, 1)),
        }
    }
    counts
}

/// The rows of every kind. A search over everything has them in `rows`. One that is narrowed to a
/// kind asks again without the kind, once for the same words.
fn kind_rows<S: Shelf>(
    ready: &Ready<S>,
    revisions: Option<&EffectiveRevisions>,
    query: &Query,
    rows: &[SearchHit],
    shown: impl Fn(&str) -> bool,
    options: Options<'_>,
    cache: &mut Option<(KindKey, Vec<(EntryKind, usize)>)>,
) -> Vec<(EntryKind, usize)> {
    let Options {
        names,
        kinds,
        include_inactive: include,
        ..
    } = options;
    let has_words = query.text.contains(char::is_alphanumeric);
    let every = || EntryKind::ALL.map(|kind| kind.slug().to_string()).to_vec();
    let mut wide = query.clone();
    wide.filters.facets.clear();
    wide.filters.kinds = if has_words { Vec::new() } else { every() };
    let key = (
        ready.revision,
        revisions.is_some(),
        include,
        wide.text.clone(),
        wide.filters.sources.clone(),
        ready.limit.as_ref().map(|limit| limit.linked.clone()),
        names.to_vec(),
        options.promote_names,
    );
    if let Some((cached, counts)) = cache
        && *cached == key
    {
        return counts.clone();
    }
    let counts = if kinds.is_empty() && query.filters.facets.is_empty() {
        count_kinds(rows.iter())
    } else {
        let mut hits = ready.search_summaries(&wide);
        if let Some(revisions) = revisions {
            hits = revisions::effective_hits(hits, revisions.view(), |id| ready.is_eligible(id));
        }
        add_names(ready, &wide, options, revisions, false, &mut hits);
        let mut all = grouped_named_hits(hits, names, |id| {
            ready.shelf.printing_version(id, &query.filters.sources)
        });
        if include && ready.shelf.has_inactive_books() {
            let mut extra = ready.inactive_summaries(&wide);
            add_names(ready, &wide, options, None, true, &mut extra);
            extra.retain(|hit| shown(&hit.id));
            all.extend(grouped_named_hits(extra, names, |_| None));
        }
        count_kinds(all.iter())
    };
    *cache = Some((key, counts.clone()));
    counts
}

/// The first `limit` book sections with their highlights.
pub(crate) fn section_rows(
    idx: &SearchIndex,
    query: &Query,
    sections: &[HitSummary],
    limit: usize,
) -> Vec<SectionHit> {
    let highlighter = idx.highlighter(query);
    let rows = sections.iter().take(limit).filter_map(|summary| {
        let mut hit = summary.clone().into_hit();
        let doc = idx.doc(hit.ord)?;
        let (chapter, anchor) = (doc.chapter.to_string(), doc.anchor.to_string());
        idx.materialize_hit(&highlighter, &mut hit);
        Some(SectionHit {
            hit,
            chapter,
            anchor,
        })
    });
    rows.collect()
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

impl From<HitSummary> for SearchHit {
    fn from(summary: HitSummary) -> Self {
        Self {
            hit: summary.into_hit(),
            variants: Vec::new(),
            school: None,
            spell_title: false,
            heading: None,
        }
    }
}

/// The reference panels count the same rows. Two namesakes can have distinct
/// families, while older libraries only supply a kind and title.
pub(crate) fn fold_key(
    kind: &str,
    title: &str,
    version: Option<crate::printings::Version>,
) -> (String, String) {
    let key = match version {
        Some(v) => format!("\0{}", v.family),
        None => crate::views::source_variants::normalized_title(title),
    };
    (kind.to_string(), key)
}

/// How close two scores must be to count as a near tie: within this share of the best of the run.
/// `fireb` scores Firebrand 443.2 and Fireball 439.1.
const NEAR_TIE: f32 = 0.01;

/// How many of the best matches [`names_first`] looks at: about the first page of results.
const NAMES_LOOKED_AT: usize = 60;

/// The order of the names that the typed text begins, while the reader types. In a near tie the
/// shorter name is first (Fireball before Firebrand), and a name is before its own variants: Power
/// Attack before `Power Attack, Mythic` and `Power Attack (Stamina)`, which the engine puts first for
/// `power at` (#1081). Everything else keeps the order of the engine.
fn names_first(hits: &mut [HitSummary], typed: &str) {
    use crate::views::source_variants::normalized_title;
    let typed = normalized_title(typed);
    if typed.is_empty() {
        return;
    }
    let looked_at = hits.len().min(NAMES_LOOKED_AT);
    let hits = &mut hits[..looked_at];
    let mut start = 0;
    while start < hits.len() {
        let best = hits[start].score;
        let near = |hit: &HitSummary| (best - hit.score).abs() <= NEAR_TIE * best.abs().max(1.0);
        let run = hits[start..].iter().take_while(|hit| near(hit)).count();
        let end = start + run.max(1);
        cast_iron_sort::sort_by_cached_key(&mut hits[start..end], |hit| {
            let title = normalized_title(&hit.title);
            match title.starts_with(&typed) {
                true => (0, title.chars().count()),
                false => (1, 0),
            }
        });
        start = end;
    }
    let mut titles: Vec<String> = hits
        .iter()
        .map(|hit| normalized_title(&hit.title))
        .collect();
    for at in 1..hits.len() {
        if !titles[at].starts_with(&typed) {
            continue;
        }
        let is_variant = |title: &String| {
            title
                .strip_prefix(titles[at].as_str())
                .is_some_and(|rest| rest.starts_with(", ") || rest.starts_with(" ("))
        };
        if let Some(to) = titles[..at].iter().position(is_variant) {
            titles[to..=at].rotate_right(1);
            hits[to..=at].rotate_right(1);
        }
    }
}

/// Keep the first match's rank, but use the newest matching active record for a confirmed
/// family. An older printing that alone matches the query still opens its own text.
#[cfg(test)]
pub(crate) fn grouped_hits(
    hits: Vec<HitSummary>,
    version: impl Fn(&str) -> Option<crate::printings::Version>,
) -> Vec<SearchHit> {
    grouped_named_hits(hits, &[], version)
}

fn grouped_named_hits(
    hits: Vec<HitSummary>,
    names: &[u32],
    version: impl Fn(&str) -> Option<crate::printings::Version>,
) -> Vec<SearchHit> {
    let mut positions = BTreeMap::new();
    let mut groups: Vec<SearchHit> = Vec::new();
    for summary in hits {
        let printing = version(&summary.id);
        // A bilingual title may refer to unrelated rules. Preserve each matching canonical ID.
        let key = if names.len() > 1 && names.binary_search(&summary.ord).is_ok() {
            (String::new(), summary.id.clone())
        } else {
            fold_key(&summary.kind, &summary.title, printing)
        };
        let position = *positions.entry(key).or_insert(groups.len());
        if position == groups.len() {
            groups.push(summary.into());
        } else if let Some(v) = printing {
            if version(&groups[position].hit.id).is_some_and(|old| v.rank < old.rank) {
                groups[position] = summary.into();
            }
        } else {
            groups[position].variants.push(summary.into_hit());
        }
    }
    groups
}

/// Fills the highlights, the excerpts and the schools of the rows that go on screen (#790, #794).
/// Everything comes from the index: a list never waits for a file.
pub(crate) fn materialize_search_hits(idx: &SearchIndex, query: &Query, hits: &mut [SearchHit]) {
    let highlighter = idx.highlighter(query);
    for result in hits.iter_mut() {
        idx.materialize_hit(&highlighter, &mut result.hit);
        result.spell_title = crate::spell_row::is_spell(&result.hit.kind, &result.hit.id)
            && !result.hit.title_matches.is_empty()
            && highlighter.covers_title(&result.hit.title);
        if let Some(doc) = idx.doc(result.hit.ord) {
            let school = doc
                .facets
                .iter()
                .find(|(field, _)| field.as_ref() == "school");
            result.school = school.map(|(field, value)| facet_label(field, value));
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
            ("ref/feat/hidden/b", "Power Critical", "feat", "c"),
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
                facets: vec![(
                    "feat_type".into(),
                    if id == REVISION { "General" } else { "Combat" }.into(),
                )],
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
        page_limited(text, kinds, include_inactive, usize::MAX)
    }

    fn page_limited(
        text: &str,
        kinds: &[EntryKind],
        include_inactive: bool,
        limit: usize,
    ) -> Found {
        let mut query = query(text);
        query.limit = limit;
        query.filters.kinds = kinds.iter().map(|k| k.slug().to_owned()).collect();
        find(
            &ready(),
            Some(&revisions()),
            &query,
            Options {
                kinds,
                include_inactive,
                names: &[],
                promote_names: false,
            },
            &mut RunCache::default(),
            || 0.0,
        )
    }

    fn ids(found: &Found) -> Vec<&str> {
        let mut ids: Vec<&str> = found.rows.iter().map(|row| row.hit.id.as_str()).collect();
        cast_iron_sort::sort(&mut ids);
        ids
    }

    #[test]
    fn a_name_comes_before_its_variants_and_the_shorter_name_in_a_near_tie() {
        let ordered = |typed: &str, found: &[(&str, f32)]| -> Vec<String> {
            let mut hits: Vec<HitSummary> = found
                .iter()
                .map(|(title, score)| HitSummary {
                    ord: 0,
                    id: title.to_string(),
                    title: title.to_string(),
                    kind: "feat".into(),
                    source: "core".into(),
                    score: *score,
                })
                .collect();
            names_first(&mut hits, typed);
            hits.into_iter().map(|hit| hit.title).collect()
        };
        // The scores of the engine for the real library.
        let power = [
            ("Power Attack, Mythic", 475.84),
            ("Power Attack", 434.20),
            ("Power Attack", 432.75),
            ("Power Attack (Stamina)", 430.74),
            ("Qinggong Monk", 48.51),
        ];
        assert_eq!(
            ordered("power at", &power),
            [
                "Power Attack",
                "Power Attack",
                "Power Attack, Mythic",
                "Power Attack (Stamina)",
                "Qinggong Monk"
            ]
        );
        let fire = [
            ("Firebrand", 443.19),
            ("Fireball", 439.14),
            ("Firebelly", 435.11),
        ];
        assert_eq!(
            ordered("fireb", &fire),
            ["Fireball", "Firebrand", "Firebelly"]
        );
        // A real gap is not crossed, and without words nothing moves.
        let gap = [("Fire Shield", 300.0), ("Fire", 200.0)];
        assert_eq!(ordered("fire", &gap), ["Fire Shield", "Fire"]);
        assert_eq!(ordered(" ", &fire), ["Firebrand", "Fireball", "Firebelly"]);
        // The variant of a name that the text does not begin stays where it is.
        let other = [("Wall of Fire, Mythic", 60.0), ("Wall of Fire", 50.0)];
        assert_eq!(
            ordered("fire", &other),
            ["Wall of Fire, Mythic", "Wall of Fire"]
        );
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
        let sections = section_rows(&index(), &query("strike"), &found.sections, 8);
        assert_eq!(sections.len(), 1);
        assert_eq!(sections[0].chapter, "ref/rule/combat");
        assert_eq!(sections[0].anchor, "melee");
        assert_eq!(found.counts.as_ref().unwrap().total, 4);
        assert!(found.facets.is_empty());
    }

    #[test]
    fn a_page_says_what_the_inactive_books_hold_and_adds_it_when_asked() {
        let found = page("strike", &[], false);
        assert_eq!(found.inactive_count, 1);
        assert!(!ids(&found).contains(&"ref/feat/hidden"));
        let shown = page("strike", &[], true);
        assert_eq!(shown.rows.len(), 4);
        assert_eq!(shown.active_rows, 3);
        assert_eq!(shown.rows[3].hit.id, "ref/feat/hidden");
        assert_eq!(shown.rows[3].variants.len(), 1);
        assert_eq!(shown.total, found.total + 2);
        assert_eq!(shown.rows.len() - found.rows.len(), found.inactive_count);

        let limited = page_limited("strike", &[], false, 1);
        let revealed = page_limited("strike", &[], true, 1);
        assert_eq!(limited.inactive_count, 1);
        assert_eq!(
            revealed.rows.len() - limited.rows.len(),
            limited.inactive_count
        );
        assert_eq!(revealed.total, limited.total + 1);
    }

    #[test]
    fn verified_title_matches_share_the_filters_and_keep_distinct_ids() {
        let ready = ready();
        let named: Vec<_> = ["ref/feat/power", "ref/feat/power/b"]
            .into_iter()
            .flat_map(|id| ready.index.ordinals(id))
            .collect();
        let options = Options {
            kinds: &[EntryKind::Feat],
            include_inactive: false,
            names: &named,
            promote_names: true,
        };
        let mut cache = RunCache::default();
        let mut query = query("power attack");
        query.filters.kinds.push("feat".into());
        let found = find(&ready, None, &query, options, &mut cache, || 0.0);
        assert_eq!(ids(&found), ["ref/feat/power", "ref/feat/power/b"]);
        assert_eq!(found.counts.unwrap().total, 2);

        query.text = "Kraftprobe".into();
        query.filters.sources.push("a".into());
        let found = find(&ready, None, &query, options, &mut cache, || 0.0);
        assert_eq!(ids(&found), ["ref/feat/power"]);
        assert_eq!(found.kind_rows, [(EntryKind::Feat, 1)]);
        assert_eq!(found.counts.unwrap().total, 1);

        let removed = Options {
            names: &[],
            ..options
        };
        let found = find(&ready, None, &query, removed, &mut cache, || 0.0);
        assert!(found.rows.is_empty() && found.kind_rows.is_empty());
    }

    #[test]
    fn a_revision_title_keeps_its_printing_and_counts_under_the_original_route() {
        let ready = ready();
        let named: Vec<_> = ready.index.ordinals(REVISION).collect();
        let options = Options {
            kinds: &[EntryKind::Feat],
            include_inactive: false,
            names: &named,
            promote_names: true,
        };
        let revisions = revisions();
        let mut cache = RunCache::default();
        let mut query = query("Ausweichprobe");
        query.filters.kinds.push("feat".into());
        query.filters.sources.push("b".into());
        let found = find(
            &ready,
            Some(&revisions),
            &query,
            options,
            &mut cache,
            || 0.0,
        );
        assert_eq!(ids(&found), [BASE]);
        assert_eq!(found.kind_rows, [(EntryKind::Feat, 1)]);
        assert_eq!(ready.index.doc(found.rows[0].hit.ord).unwrap().id, REVISION);
        #[cfg(not(feature = "single-file"))]
        assert_eq!(
            printing_id(&ready.index, &found.rows[0].hit)
                .unwrap()
                .as_str(),
            REVISION
        );
        let counts = found.counts.unwrap();
        assert_eq!(counts.total, 1);
        assert_eq!(counts.sources.get("b"), Some(&1));

        // English body matches can still surface the same canonical ID. Its named
        // printing comes first and the existing English-only hits keep their order.
        query.text = "strike".into();
        query.filters.sources.clear();
        let baseline = find(
            &ready,
            Some(&revisions),
            &query,
            Options {
                names: &[],
                promote_names: false,
                ..options
            },
            &mut cache,
            || 0.0,
        );
        let found = find(
            &ready,
            Some(&revisions),
            &query,
            options,
            &mut cache,
            || 0.0,
        );
        assert_eq!(found.rows[0].hit.id, BASE);
        let counts = found.counts.unwrap();
        assert_eq!(counts.total, baseline.counts.unwrap().total);
        assert_eq!(counts.sources.get("b"), Some(&2));
        let rest = |rows: &[SearchHit]| {
            rows.iter()
                .filter(|row| row.hit.id != BASE)
                .map(|row| row.hit.id.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(rest(&found.rows), rest(&baseline.rows));

        for (source, matched_printing) in [("a", BASE), ("b", REVISION)] {
            query.filters.sources = vec![source.into()];
            let found = find(
                &ready,
                Some(&revisions),
                &query,
                options,
                &mut cache,
                || 0.0,
            );
            let counts = found.counts.unwrap();
            assert_eq!(counts.total, 2, "selected source {source}");
            assert_eq!(counts.sources.get("a"), Some(&2));
            assert_eq!(counts.sources.get("b"), Some(&2));
            let canonical = found.rows.iter().find(|row| row.hit.id == BASE).unwrap();
            assert_eq!(
                ready.index.doc(canonical.hit.ord).unwrap().id,
                matched_printing
            );
        }

        // Each alternative ignores its own facet selection, while the result
        // uses the printing that actually matches the selected value.
        query.filters.sources.clear();
        query.text = "Dodge".into();
        for (value, printing) in [("Combat", BASE), ("General", REVISION)] {
            query.filters.facets = vec![("feat_type".into(), value.into())];
            let found = find(
                &ready,
                Some(&revisions),
                &query,
                options,
                &mut cache,
                || 0.0,
            );
            assert_eq!(ids(&found), [BASE]);
            assert_eq!(ready.index.doc(found.rows[0].hit.ord).unwrap().id, printing);
            assert_eq!(found.facets[0].1, ["Combat", "General"]);
            let counts = found.counts.unwrap();
            assert_eq!(counts.total, 1);
            for alternative in ["Combat", "General"] {
                assert_eq!(
                    counts.facets.get(&("feat_type".into(), alternative.into())),
                    Some(&1)
                );
            }
        }
    }

    #[test]
    fn a_page_offers_a_correction_and_the_filter_values() {
        let found = page("flankng", &[], false);
        assert!(found.rows.is_empty());
        assert_eq!(found.correction.as_deref(), Some("flanking"));
        let feats = page("strike", &[EntryKind::Feat], false);
        assert_eq!(
            feats.facets,
            [("feat_type".to_string(), vec!["Combat".to_string()])]
        );
    }

    #[test]
    fn filter_values_are_read_from_the_cache_on_the_next_run() {
        let ready = ready();
        let kinds = [EntryKind::Feat];
        let mut cache = RunCache::default();
        let options = Options {
            kinds: &kinds,
            include_inactive: false,
            names: &[],
            promote_names: false,
        };
        find(&ready, None, &query("strike"), options, &mut cache, || 0.0);
        // A value that only the cache holds shows that the next run did not read the index.
        let (_, values) = cache.facets.as_mut().unwrap();
        values.insert("feat_type".to_string(), vec!["Kept".to_string()]);
        let found = find(&ready, None, &query("foe"), options, &mut cache, || 0.0);
        assert_eq!(found.facets[0].1, ["Kept"]);
    }

    #[test]
    fn the_count_of_a_kind_is_the_number_of_its_rows() {
        let counts = |found: &Found, kind| {
            let row = found.kind_rows.iter().find(|(known, _)| *known == kind);
            row.map_or(0, |(_, count)| *count)
        };
        for include in [false, true] {
            // Each pair of printings counts as one row, including the inactive pair.
            let all = page("strike", &[], include);
            let feats = page("strike", &[EntryKind::Feat], include);
            assert_eq!(counts(&all, EntryKind::Feat), feats.rows.len());
            // A chosen kind changes no count, its own or another's.
            assert_eq!(feats.kind_rows, all.kind_rows);
            assert_eq!(counts(&feats, EntryKind::Rule), 1);
            let total: usize = all.kind_rows.iter().map(|(_, count)| count).sum();
            assert_eq!(total, all.rows.len());
        }
        // The kinds that hold a name are known also when the chosen one does not.
        let spells = page("power attack", &[EntryKind::Spell], false);
        assert!(spells.rows.is_empty());
        assert_eq!(spells.kind_rows, [(EntryKind::Feat, 1)]);
    }

    #[test]
    fn the_rows_of_the_kinds_are_counted_once_for_the_same_words() {
        let ready = ready();
        let kinds = [EntryKind::Feat];
        let mut cache = RunCache::default();
        let options = Options {
            kinds: &kinds,
            include_inactive: false,
            names: &[],
            promote_names: false,
        };
        let mut narrowed = query("strike");
        narrowed.filters.kinds = vec!["feat".into()];
        find(&ready, None, &narrowed, options, &mut cache, || 0.0);
        cache.kinds.as_mut().unwrap().1 = vec![(EntryKind::Feat, 99)];
        let mut run = |query: &Query| find(&ready, None, query, options, &mut cache, || 0.0);
        assert_eq!(run(&narrowed).kind_rows, [(EntryKind::Feat, 99)]);
        narrowed.text = "foe".into();
        assert_ne!(run(&narrowed).kind_rows, [(EntryKind::Feat, 99)]);
    }
}
