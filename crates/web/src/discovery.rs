//! Lightweight eligibility snapshot for ordinary discovery.

use crate::graph::{Relations, filtered_spell_lists};
use crate::library::{Library, LibraryError};
use crate::linked::{Limit, Linked};
use crate::revisions::EffectiveRevisions;
use crate::views::book_tier::Tier;
use cast_iron_schema::SpellLists;
use cast_iron_schema::rule_lists::RuleLists;
use cast_iron_schema::{EntryId, EntryKind, EntryStub};
use cast_iron_search::{
    BOOK_SECTION_KIND, CORRECTION_MAX_HITS, Correction, EligibleMask, FilterCounts, Filters, Hit,
    HitSummary, Query, SearchIndex, normalize,
};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

/// What one book selection allows in the search index, by document ordinal. The search page
/// runs up to four passes per keystroke; each reads one of these instead of looking up every
/// candidate's id.
pub(crate) struct SelectionMasks {
    /// Catalog entries with an active member book.
    pub(crate) entries: EligibleMask,
    /// Only entries with no active member book. Sections never participate in reveal.
    inactive: EligibleMask,
    /// Book-section documents of active books.
    pub(crate) sections: EligibleMask,
    /// The two together: what a correction searches when it includes sections.
    pub(crate) both: EligibleMask,
    /// Best (lowest) tie-break rank among each document's active member books (#792).
    pub(crate) ranks: Vec<u8>,
}

impl SelectionMasks {
    /// Evaluates the selection once for every document of `index`.
    pub(crate) fn build(
        index: &SearchIndex,
        ids: &BTreeSet<String>,
        book_active: impl Fn(&str) -> bool,
    ) -> Self {
        // One pass, because a lookup among the ids is what the masks cost.
        let [entries, inactive, sections] = index.group_masks(|doc| {
            if doc.kind == BOOK_SECTION_KIND {
                if book_active(doc.source) { 2 } else { 3 }
            } else {
                usize::from(!ids.contains(doc.id))
            }
        });
        Self {
            both: entries.or(&sections),
            entries,
            inactive,
            sections,
            ranks: index.active_doc_ranks(book_active),
        }
    }

    /// The same masks for the documents of `ids` alone. No book section is one of them.
    fn within(&self, index: &SearchIndex, ids: &BTreeSet<String>) -> Self {
        let entries = index.narrow_mask(&self.entries, |doc| ids.contains(doc.id));
        Self {
            inactive: index.narrow_mask(&self.inactive, |doc| ids.contains(doc.id)),
            sections: index.eligible_mask(|_| false),
            both: entries.clone(),
            entries,
            ranks: self.ranks.clone(),
        }
    }
}

/// Whether a count includes the entry. Without a limit, a revision stands for nothing beside its
/// base. A limit can hold the revision alone, and the list then shows it as the base's row, so it
/// counts; a removed feat in the limit is a row too (#1012).
fn counts_row(
    revisions: &EffectiveRevisions,
    eligible: &BTreeSet<String>,
    limit: Option<&BTreeSet<String>>,
    id: &str,
) -> bool {
    match limit {
        None => !revisions.hides(id),
        Some(limit) => !revisions
            .view()
            .repeats(id, |base| eligible.contains(base) && limit.contains(base)),
    }
}

/// What a counted mask depends on besides the selection: the caller's own number, and the limit of
/// the search.
pub(crate) type CountedKey = (u64, Option<Linked>);

/// One value of the newest selection revision that asked for it.
pub(crate) struct PerRevision<T>(RefCell<Option<(u64, Rc<T>)>>);

impl<T> Default for PerRevision<T> {
    fn default() -> Self {
        Self(RefCell::new(None))
    }
}

impl<T> PerRevision<T> {
    /// The value for `revision`, built only when the cache is empty or holds another revision.
    pub(crate) fn get(&self, revision: u64, build: impl FnOnce() -> T) -> Rc<T> {
        if let Some((cached, value)) = self.0.borrow().as_ref()
            && *cached == revision
        {
            return Rc::clone(value);
        }
        let value = Rc::new(build());
        *self.0.borrow_mut() = Some((revision, Rc::clone(&value)));
        value
    }
}

/// What depends on one selection revision, shared by every [`Discovery`] at that revision.
/// `Library::discovery` keeps one of these, so a page that asks once per entry kind does not
/// rebuild the id set each time, and a keystroke does not rebuild the masks. A new library has its
/// own cache, so an installed library never reads the old one's ids.
#[derive(Default)]
pub(crate) struct DiscoveryCache {
    pub(crate) ids: PerRevision<BTreeSet<String>>,
    pub(crate) masks: PerRevision<SelectionMasks>,
    /// The totals per kind over the ids, without a look at the revisions.
    pub(crate) kind_counts: PerRevision<Vec<(EntryKind, usize)>>,
    pub(crate) spell_lists: PerRevision<SpellLists>,
    /// The masks of the last limited search (#1012). They have a place of their own, so that a search
    /// without the limit still finds its masks.
    limited: RefCell<Option<(u64, Linked, Rc<SelectionMasks>)>>,
    counted_mask: RefCell<Option<(u64, CountedKey, Rc<EligibleMask>)>>,
}

impl DiscoveryCache {
    /// The masks for `(revision, limit)`, built only when the cache holds another pair.
    pub(crate) fn limited(
        &self,
        revision: u64,
        limit: &Linked,
        build: impl FnOnce() -> SelectionMasks,
    ) -> Rc<SelectionMasks> {
        if let Some((cached_revision, cached_limit, masks)) = self.limited.borrow().as_ref()
            && *cached_revision == revision
            && cached_limit == limit
        {
            return Rc::clone(masks);
        }
        let masks = Rc::new(build());
        *self.limited.borrow_mut() = Some((revision, limit.clone(), Rc::clone(&masks)));
        masks
    }

    /// The narrowed `entries` mask for `(revision, key)`, built once and reused across keystrokes (#790).
    pub(crate) fn counted_mask(
        &self,
        revision: u64,
        key: CountedKey,
        build: impl FnOnce() -> EligibleMask,
    ) -> Rc<EligibleMask> {
        if let Some((cached_revision, cached_key, mask)) = self.counted_mask.borrow().as_ref()
            && *cached_revision == revision
            && *cached_key == key
        {
            return Rc::clone(mask);
        }
        let mask = Rc::new(build());
        *self.counted_mask.borrow_mut() = Some((revision, key, Rc::clone(&mask)));
        mask
    }
}

/// The kinds of `hits` that hold an entry titled exactly `text`, best hit first, each with its
/// number of hits.
fn kinds_of_name(hits: &[HitSummary], text: &str) -> Vec<(EntryKind, u32)> {
    let name = normalize(text);
    let mut kinds: Vec<(EntryKind, u32)> = Vec::new();
    for hit in hits.iter().filter(|hit| normalize(&hit.title) == name) {
        if let Some(kind) = EntryKind::from_slug(&hit.kind)
            && !kinds.iter().any(|(known, _)| *known == kind)
        {
            let count = hits.iter().filter(|other| other.kind == hit.kind).count();
            kinds.push((kind, u32::try_from(count).unwrap_or(u32::MAX)));
        }
    }
    kinds
}

/// What a search run asks of the library besides the index: the books of the matches, and the
/// place that keeps a narrowed mask for the next key. A test gives its own.
pub(crate) trait Shelf {
    fn has_inactive_books(&self) -> bool;
    /// The book that a match of an inactive book is named after.
    fn book_of(&self, hit: &HitSummary) -> String;
    fn source_title(&self, source: &str) -> Option<String>;
    fn tier(&self, source: &str) -> Tier;
    fn counted_mask(
        &self,
        revision: u64,
        key: CountedKey,
        build: impl FnOnce() -> EligibleMask,
    ) -> Rc<EligibleMask>;
}

impl Shelf for Library {
    fn has_inactive_books(&self) -> bool {
        Library::has_inactive_books(self)
    }

    fn book_of(&self, hit: &HitSummary) -> String {
        EntryId::parse(hit.id.clone())
            .ok()
            .and_then(|id| {
                // A topic page is in no book. Turning on the book of its first topic shows the
                // page, so the hint names that book.
                let stub = self.stub(&id)?;
                let listed = || stub.listed_books.first().map(String::as_str);
                self.row_book(stub).or_else(listed).map(str::to_owned)
            })
            .unwrap_or_else(|| hit.source.clone())
    }

    fn source_title(&self, source: &str) -> Option<String> {
        self.source(source).map(|s| s.title.clone())
    }

    fn tier(&self, source: &str) -> Tier {
        self.source(source).map_or(Tier::Other, Tier::of)
    }

    fn counted_mask(
        &self,
        revision: u64,
        key: CountedKey,
        build: impl FnOnce() -> EligibleMask,
    ) -> Rc<EligibleMask> {
        Library::counted_mask(self, revision, key, build)
    }
}

/// A [`Discovery`] with its index and masks in hand, so that nothing here waits.
pub(crate) struct Ready<S> {
    pub(crate) index: Rc<SearchIndex>,
    pub(crate) masks: Rc<SelectionMasks>,
    pub(crate) eligible_ids: Rc<BTreeSet<String>>,
    pub(crate) limit: Option<Rc<Limit>>,
    pub(crate) revision: u64,
    pub(crate) shelf: S,
}

impl<S: Shelf> Ready<S> {
    pub(crate) fn is_eligible(&self, id: &str) -> bool {
        self.eligible_ids.contains(id)
    }

    /// Whether the filter counts include the entry while `revisions` are in force.
    pub(crate) fn counts(&self, revisions: Option<&EffectiveRevisions>, id: &str) -> bool {
        let limit = self.limit.as_ref().map(|limit| &limit.ids);
        revisions.is_none_or(|state| counts_row(state, &self.eligible_ids, limit, id))
    }

    /// Whether the limit of the search, if it has one, holds the entry.
    pub(crate) fn in_limit(&self, id: &str) -> bool {
        self.limit
            .as_ref()
            .is_none_or(|limit| limit.ids.contains(id))
    }

    /// Ranking data for the whole result set, without snippets. The page materializes only the
    /// rows it shows.
    pub(crate) fn search_summaries(&self, query: &Query) -> Vec<HitSummary> {
        self.index
            .search_summaries_masked_ranked(query, &self.masks.entries, &self.masks.ranks)
    }

    /// Rank inactive entries by their own publications. Apply the mask before Quick search's limit.
    pub(crate) fn inactive_summaries(&self, query: &Query) -> Vec<HitSummary> {
        self.index
            .search_summaries_masked(query, &self.masks.inactive)
    }

    /// Ranking data for book-section documents in active books, without snippets. A section
    /// document is not an entry id, so it is accepted by its kind and its book's state instead
    /// of the catalog id set. An inactive book contributes no section.
    pub(crate) fn section_summaries(&self, query: &Query) -> Vec<HitSummary> {
        self.index
            .search_summaries_masked_ranked(query, &self.masks.sections, &self.masks.ranks)
    }

    /// A corrected spelling for a query that finds little, over the entries of the active books
    /// (and, with `sections`, the sections of active books). `None` when nothing needs fixing
    /// or no near name is in an active book. The caller keeps its own filters and scope.
    ///
    /// `found` is how many results the caller has. A query that found more than
    /// [`CORRECTION_MAX_HITS`] is not searched again for a typo; it can still hold one name typed
    /// as two words (`long sword`), which costs a term lookup per pair of words (#975).
    pub(crate) fn suggest_correction(
        &self,
        text: &str,
        filters: &Filters,
        sections: bool,
        found: usize,
    ) -> Option<Correction> {
        if text.trim().is_empty() {
            return None;
        }
        let mask = if sections {
            &self.masks.both
        } else {
            &self.masks.entries
        };
        if found <= CORRECTION_MAX_HITS {
            self.index.suggest_correction_masked(text, filters, mask)
        } else {
            self.index.suggest_joined_words_masked(text, filters, mask)
        }
    }

    /// The kinds that hold an entry with exactly the title that `query` types, each with its
    /// number of matches. It leaves out the kind and facet filters and keeps the publications, so
    /// a search that found nothing in one kind can offer the kind that has the entry (#974).
    /// `counted` is the caller's own test for a row, as for the chip counts.
    pub(crate) fn named_kinds(
        &self,
        query: &Query,
        counted: impl Fn(&str) -> bool,
    ) -> Vec<(EntryKind, u32)> {
        let mut wide = query.clone();
        wide.filters.kinds.clear();
        wide.filters.facets.clear();
        let mut hits = self.search_summaries(&wide);
        hits.retain(|hit| counted(&hit.id));
        kinds_of_name(&hits, &wide.text)
    }

    /// Counts over the rows a caller also counts, caching the narrowed mask per `(revision, key)`
    /// (#790).
    pub(crate) fn filter_counts_counted_cached(
        &self,
        text: &str,
        filters: &Filters,
        key: u64,
        counted: impl Fn(&str) -> bool,
    ) -> FilterCounts {
        let limit = self.limit.as_ref().map(|limit| limit.linked.clone());
        let narrowed = self.shelf.counted_mask(self.revision, (key, limit), || {
            self.index
                .narrow_mask(&self.masks.entries, |doc| counted(doc.id))
        });
        self.index.filter_counts_masked(text, filters, &narrowed)
    }
}

#[derive(Clone)]
pub struct Discovery {
    library: Library,
    /// Shared with every other snapshot at the same selection revision.
    eligible_ids: Rc<BTreeSet<String>>,
    /// The selection revision the ids belong to; it keys the search masks.
    revision: u64,
    /// Every search, count and correction stays within these entries.
    limit: Option<Rc<Limit>>,
}

impl Discovery {
    pub(crate) fn new(library: Library, eligible_ids: Rc<BTreeSet<String>>, revision: u64) -> Self {
        Self {
            library,
            eligible_ids,
            revision,
            limit: None,
        }
    }

    /// The same snapshot for a search that is limited to the entries of `limit`. Which entries are
    /// active does not change.
    pub fn within(&self, limit: Option<Rc<Limit>>) -> Self {
        Self {
            limit,
            ..self.clone()
        }
    }

    /// Whether the filter counts include the entry while `revisions` are in force.
    pub fn counts(&self, revisions: Option<&EffectiveRevisions>, id: &str) -> bool {
        let limit = self.limit.as_ref().map(|limit| &limit.ids);
        revisions.is_none_or(|state| counts_row(state, &self.eligible_ids, limit, id))
    }

    /// Whether the limit of the search, if it has one, holds the entry.
    pub fn in_limit(&self, id: &str) -> bool {
        self.limit
            .as_ref()
            .is_none_or(|limit| limit.ids.contains(id))
    }

    /// The index and the masks of this selection, loaded and built. The masks are built on the
    /// first search at a revision and read by every search after it.
    pub(crate) async fn ready(&self) -> Result<Ready<Library>, LibraryError> {
        let index = self.library.search_index().await?;
        let masks = self.masks(&index);
        Ok(Ready {
            index,
            masks,
            eligible_ids: Rc::clone(&self.eligible_ids),
            limit: self.limit.clone(),
            revision: self.revision,
            shelf: self.library.clone(),
        })
    }

    async fn index_and_masks(&self) -> Result<(Rc<SearchIndex>, Rc<SelectionMasks>), LibraryError> {
        let index = self.library.search_index().await?;
        let masks = self.masks(&index);
        Ok((index, masks))
    }

    /// Builds what the first search of this selection would otherwise wait for.
    pub(crate) fn warm(&self, index: &SearchIndex) {
        self.masks(index);
    }

    fn masks(&self, index: &SearchIndex) -> Rc<SelectionMasks> {
        let whole = self.library.per_selection(
            self.revision,
            |cache| &cache.masks,
            || {
                SelectionMasks::build(index, &self.eligible_ids, |source| {
                    self.library.book_active(source)
                })
            },
        );
        match &self.limit {
            None => whole,
            Some(limit) => self
                .library
                .limited_masks(self.revision, &limit.linked, || {
                    whole.within(index, &limit.ids)
                }),
        }
    }

    pub fn active_ids(&self) -> &BTreeSet<String> {
        self.eligible_ids.as_ref()
    }
    pub(crate) fn shared_ids(&self) -> Rc<BTreeSet<String>> {
        Rc::clone(&self.eligible_ids)
    }
    pub fn is_eligible(&self, id: &str) -> bool {
        self.eligible_ids.contains(id)
    }
    pub fn entries(&self) -> impl Iterator<Item = &EntryStub> {
        self.library
            .catalog()
            .entries
            .iter()
            .filter(|stub| self.is_eligible(stub.id.as_str()))
    }
    pub fn entries_of_kind(&self, kind: EntryKind) -> impl Iterator<Item = &EntryStub> {
        self.entries().filter(move |stub| stub.kind == kind)
    }
    pub fn entries_of_source<'a>(&'a self, source: &'a str) -> impl Iterator<Item = &'a EntryStub> {
        self.entries()
            .filter(move |stub| self.library.stub_is_in_source(stub, source))
    }
    /// Kind totals over the active entries, counted once for each choice of books. With
    /// `revisions`, a revision and a removed or merged base count for nothing, as in
    /// [`Self::kind_counts_counted`]; only that part is worked out again.
    pub fn kind_counts(&self, revisions: Option<&EffectiveRevisions>) -> Vec<(EntryKind, usize)> {
        let counts = self.library.per_selection(
            self.revision,
            |cache| &cache.kind_counts,
            || self.kind_counts_counted(|_| true),
        );
        let hidden = revisions.into_iter().flat_map(|state| {
            let ids = state.rows().hidden_ids();
            ids.filter(|id| self.is_eligible(id.as_str()))
                .filter_map(|id| self.library.stub(id))
                .map(|stub| stub.kind)
        });
        without_hidden(&counts, hidden)
    }
    /// Kind totals over the rows a caller also counts. A revision selection hides the revision
    /// row and a removed or merged base, so neither inflates a chip total.
    pub fn kind_counts_counted(&self, counted: impl Fn(&str) -> bool) -> Vec<(EntryKind, usize)> {
        count_kinds(
            self.entries()
                .filter(|stub| counted(stub.id.as_str()))
                .map(|stub| stub.kind),
        )
    }
    pub async fn search(&self, query: &Query) -> Result<Vec<Hit>, LibraryError> {
        let (index, masks) = self.index_and_masks().await?;
        Ok(index.search_masked(query, &masks.entries))
    }
    /// Counts for the search filter chips: kinds, sources and facet values over the eligible
    /// entries that match `text`, each applying every active filter except its own group.
    pub async fn filter_counts(
        &self,
        text: &str,
        filters: &Filters,
    ) -> Result<FilterCounts, LibraryError> {
        let (index, masks) = self.index_and_masks().await?;
        Ok(index.filter_counts_masked(text, filters, &masks.entries))
    }
    /// Counts over the rows a caller also counts. A revision selection passes its hidden set
    /// here so a base and its revision count once, and a removed or merged feat counts not at
    /// all while its book is active.
    pub async fn filter_counts_counted(
        &self,
        text: &str,
        filters: &Filters,
        counted: impl Fn(&str) -> bool,
    ) -> Result<FilterCounts, LibraryError> {
        let (index, masks) = self.index_and_masks().await?;
        // The caller's own test narrows the shared mask; it runs only for eligible documents.
        let narrowed = index.narrow_mask(&masks.entries, |doc| counted(doc.id));
        Ok(index.filter_counts_masked(text, filters, &narrowed))
    }
    pub async fn facet_fields(&self) -> Result<Vec<String>, LibraryError> {
        let index = self.library.search_index().await?;
        Ok(index.facet_fields_eligible(|id| self.is_eligible(id)))
    }
    pub async fn facet_values(&self, field: &str) -> Result<Vec<(String, u32)>, LibraryError> {
        self.facet_values_counted(field, |_| true).await
    }
    pub async fn facet_values_counted(
        &self,
        field: &str,
        counted: impl Fn(&str) -> bool,
    ) -> Result<Vec<(String, u32)>, LibraryError> {
        let index = self.library.search_index().await?;
        Ok(index.facet_values_eligible(field, |id| self.is_eligible(id) && counted(id)))
    }

    /// The ids of the eligible entries that carry `value` in facet `field`. A list page filters
    /// its A to Z list with them.
    pub async fn facet_entry_ids(
        &self,
        field: &str,
        value: &str,
    ) -> Result<std::collections::HashSet<String>, LibraryError> {
        let index = self.library.search_index().await?;
        Ok(index
            .facet_ids_eligible(field, value, |id| self.is_eligible(id))
            .into_iter()
            .map(str::to_owned)
            .collect())
    }

    /// Relationship graph projected for ordinary discovery. Both endpoints must be active.
    pub async fn relations(&self) -> Result<Option<Rc<Relations>>, LibraryError> {
        Ok(self
            .library
            .relations()
            .await?
            .map(|graph| Rc::new(graph.filtered(|id| self.is_eligible(id.as_str())))))
    }

    /// Spell lists projected for ordinary discovery. Spell positions remain canonical, while
    /// disabled spells and empty levels/lists are removed. A disabled class link is cleared.
    pub async fn spell_lists(&self) -> Result<Option<Rc<SpellLists>>, LibraryError> {
        Ok(self.library.spell_lists().await?.map(|lists| {
            self.library.per_selection(
                self.revision,
                |cache| &cache.spell_lists,
                || filtered_spell_lists(&lists, |id| self.is_eligible(id.as_str())),
            )
        }))
    }

    /// The lists of rules with the rows of the active books. `None` for a library without them.
    pub async fn rule_lists(&self) -> Result<Option<RuleLists>, LibraryError> {
        Ok(self.library.rule_lists().await?.map(|lists| {
            let mut lists = RuleLists::clone(&lists);
            lists
                .rituals
                .retain(|row| self.is_eligible(row.id.as_str()));
            lists
                .universal_monster_rules
                .retain(|row| self.is_eligible(row.id.as_str()));
            lists
        }))
    }
}

/// Totals per kind in `EntryKind::ALL` order, without empty kinds. One pass: the caller's tests
/// for a row (a set lookup among 31,000 ids) run once for each entry, not once for each kind.
pub(crate) fn count_kinds(kinds: impl Iterator<Item = EntryKind>) -> Vec<(EntryKind, usize)> {
    let mut totals = [0usize; EntryKind::ALL.len()];
    for kind in kinds {
        if let Some(at) = EntryKind::ALL.iter().position(|known| *known == kind) {
            totals[at] += 1;
        }
    }
    EntryKind::ALL
        .into_iter()
        .zip(totals)
        .filter(|(_, count)| *count > 0)
        .collect()
}

/// `counts` less one for each kind in `hidden`, without the kinds that end empty.
fn without_hidden(
    counts: &[(EntryKind, usize)],
    hidden: impl Iterator<Item = EntryKind>,
) -> Vec<(EntryKind, usize)> {
    let mut counts = counts.to_vec();
    for kind in hidden {
        if let Some((_, count)) = counts.iter_mut().find(|(known, _)| *known == kind) {
            *count = count.saturating_sub(1);
        }
    }
    counts.retain(|(_, count)| *count > 0);
    counts
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn the_counts_less_the_hidden_rows_are_the_counts_over_the_rows_that_show() {
        use cast_iron_schema::{EntryId, RelationEdge, RelationIndex, RelationKind, RelationLabel};
        // Three feats of the base book and a spell. The third-party book revises one feat, removes
        // another, and prints a feat of its own.
        let base = [
            ("one", "feat"),
            ("two", "feat"),
            ("three", "feat"),
            ("light", "spell"),
        ];
        let third_party = [("one/new", "feat"), ("two/new", "feat"), ("own", "feat")];
        let id = |name: &str, kind: &str| format!("ref/{kind}/{name}");
        let edge = |from: &str, label, to: &str| {
            RelationEdge(
                EntryId::parse(id(from, "feat")).unwrap(),
                RelationKind::Revision,
                EntryId::parse(id(to, "feat")).unwrap(),
                label,
            )
        };
        let relations = Rc::new(Relations::new(RelationIndex {
            counts: Default::default(),
            edges: vec![
                edge("one/new", None, "one"),
                edge("two/new", Some(RelationLabel::Removed), "two"),
            ],
        }));
        let kind_of = |id: &str| match id.split('/').nth(1) {
            Some("spell") => EntryKind::Spell,
            _ => EntryKind::Feat,
        };
        for on in [false, true] {
            let books = base
                .iter()
                .chain(on.then_some(&third_party).into_iter().flatten());
            let active: BTreeSet<String> =
                cast_iron_sort::set_of(books.map(|(name, kind)| id(name, kind)));
            let state = EffectiveRevisions::build(
                Rc::clone(&relations),
                |id| active.contains(id.as_str()),
                |_| None,
                |_| None,
                Rc::new(active.clone()),
            );
            let all = count_kinds(active.iter().map(|id| kind_of(id)));
            let hidden = state.rows().hidden_ids().map(|id| kind_of(id.as_str()));
            let shown = without_hidden(&all, hidden);
            assert_eq!(shown, [(EntryKind::Spell, 1), (EntryKind::Feat, 3)]);
            let rows = active.iter().filter(|id| !state.hides(id));
            assert_eq!(shown, count_kinds(rows.map(|id| kind_of(id))));
        }
        // A kind without a row leaves.
        let hidden = [EntryKind::Spell].into_iter();
        assert!(without_hidden(&[(EntryKind::Spell, 1)], hidden).is_empty());
    }

    #[test]
    fn kinds_are_counted_in_the_fixed_order_without_the_empty_ones() {
        let found = [
            EntryKind::Trait,
            EntryKind::Spell,
            EntryKind::Rule,
            EntryKind::Spell,
        ];
        assert_eq!(
            count_kinds(found.into_iter()),
            [
                (EntryKind::Rule, 1),
                (EntryKind::Spell, 2),
                (EntryKind::Trait, 1)
            ]
        );
        assert!(count_kinds(std::iter::empty()).is_empty());
        // Every kind has a total of its own, the first and the last of the order included.
        let all = count_kinds(EntryKind::ALL.into_iter());
        assert_eq!(all, EntryKind::ALL.map(|kind| (kind, 1)));
    }

    #[test]
    fn the_same_revision_reuses_the_cached_ids() {
        let cache = DiscoveryCache::default();
        let builds = Cell::new(0);
        let first = cache.ids.get(7, || {
            builds.set(builds.get() + 1);
            BTreeSet::from(["a".to_string()])
        });
        // A second call at the same revision must not run its builder at all.
        let second = cache.ids.get(7, || {
            builds.set(builds.get() + 1);
            BTreeSet::from(["b".to_string()])
        });
        assert_eq!(builds.get(), 1);
        assert!(Rc::ptr_eq(&first, &second));
        assert!(second.contains("a"));
        assert!(!second.contains("b"));
    }

    #[test]
    fn a_new_revision_rebuilds_the_ids() {
        let cache = DiscoveryCache::default();
        let builds = Cell::new(0);
        let build = |value: &str| {
            let value = value.to_string();
            let builds = &builds;
            move || {
                builds.set(builds.get() + 1);
                BTreeSet::from([value.clone()])
            }
        };
        cache.ids.get(1, build("a"));
        let next = cache.ids.get(2, build("b"));
        assert_eq!(builds.get(), 2);
        assert_eq!(next.as_ref(), &BTreeSet::from(["b".to_string()]));
    }

    #[test]
    fn a_library_swap_starts_with_no_cached_ids() {
        // A new library has a new `Inner` and so a new cache. Its first call must build, even
        // at the revision number the old library ended on.
        let old = DiscoveryCache::default();
        old.ids.get(3, || BTreeSet::from(["old".to_string()]));
        let swapped = DiscoveryCache::default();
        let built = Cell::new(false);
        let ids = swapped.ids.get(3, || {
            built.set(true);
            BTreeSet::from(["new".to_string()])
        });
        assert!(built.get());
        assert_eq!(ids.as_ref(), &BTreeSet::from(["new".to_string()]));
    }

    #[test]
    fn the_kinds_of_a_name_are_those_with_an_entry_of_exactly_that_title() {
        let hit = |title: &str, kind: &str| HitSummary {
            ord: 0,
            id: title.into(),
            title: title.into(),
            kind: kind.into(),
            source: "core".into(),
            score: 1.0,
        };
        let hits = [
            hit("Spring Attack", "feat"),
            hit("Spring Attack, Mythic", "rule"),
            hit("Wolf", "creature"),
            hit("Dodge", "feat"),
        ];
        assert_eq!(
            kinds_of_name(&hits, " spring  ATTACK "),
            [(EntryKind::Feat, 2)]
        );
        assert!(kinds_of_name(&hits, "spring").is_empty());
        assert!(kinds_of_name(&hits, "").is_empty());
    }

    fn masks_index() -> SearchIndex {
        use cast_iron_search::{DocInput, IndexBuilder};
        let mut builder = IndexBuilder::new();
        let docs = [
            ("a/one", "Fire One", "rule", "book-a"),
            ("a/two", "Fire Two", "rule", "book-b"),
            ("section:a", "Fire Section A", BOOK_SECTION_KIND, "book-a"),
            ("section:b", "Fire Section B", BOOK_SECTION_KIND, "book-b"),
        ];
        for (id, title, kind, source) in docs {
            builder.add(DocInput {
                id: id.into(),
                title: title.into(),
                kind: kind.into(),
                source: source.into(),
                section: "S".into(),
                text: "flame".into(),
                ..DocInput::default()
            });
        }
        builder.build()
    }

    #[test]
    fn the_masks_are_built_once_per_selection_revision() {
        let cache = DiscoveryCache::default();
        let index = masks_index();
        let builds = Cell::new(0);
        let build = || {
            builds.set(builds.get() + 1);
            SelectionMasks::build(&index, &BTreeSet::from(["a/one".to_string()]), |source| {
                source == "book-a"
            })
        };
        let first = cache.masks.get(4, build);
        // Searches at the same revision read the cached masks and never build again.
        for _ in 0..5 {
            let again = cache
                .masks
                .get(4, || unreachable!("the revision did not change"));
            assert!(Rc::ptr_eq(&first, &again));
        }
        assert_eq!(builds.get(), 1);
        // A changed selection is a new revision, and builds again.
        let next = cache.masks.get(5, build);
        assert_eq!(builds.get(), 2);
        assert!(!Rc::ptr_eq(&first, &next));
    }

    #[test]
    fn a_limit_narrows_every_mask_and_has_its_own_place_in_the_cache() {
        use crate::linked::Way;
        let index = masks_index();
        let whole = SelectionMasks::build(&index, &BTreeSet::from(["a/one".to_string()]), |_| true);
        let limit = |id: &str| Linked {
            way: Way::Mentions,
            id: id.into(),
        };
        let cache = DiscoveryCache::default();
        let allowed = |mask: &EligibleMask| {
            (0..index.doc_count())
                .filter(|&ord| mask.allows(ord))
                .map(|ord| index.doc(ord as u32).unwrap().id.to_string())
                .collect::<Vec<_>>()
        };
        let ids = |id: &str| BTreeSet::from([id.to_string()]);
        let one = cache.limited(1, &limit("x"), || whole.within(&index, &ids("a/one")));
        assert_eq!(allowed(&one.entries), ["a/one"]);
        assert!(allowed(&one.inactive).is_empty());
        assert!(allowed(&one.sections).is_empty());
        assert_eq!(allowed(&one.both), ["a/one"]);
        // The entry of an inactive book stays a hidden match of the limited search.
        let two = whole.within(&index, &ids("a/two"));
        assert!(allowed(&two.entries).is_empty());
        assert_eq!(allowed(&two.inactive), ["a/two"]);
        // The same limit reads the cache. Another entry, the other way, or another selection builds.
        let again = cache.limited(1, &limit("x"), || unreachable!("nothing changed"));
        assert!(Rc::ptr_eq(&one, &again));
        let builds = Cell::new(0);
        let build = || {
            builds.set(builds.get() + 1);
            whole.within(&index, &ids("a/one"))
        };
        cache.limited(1, &limit("y"), build);
        cache.limited(2, &limit("y"), build);
        let other_way = Linked {
            way: Way::MentionedIn,
            id: "y".into(),
        };
        cache.limited(2, &other_way, build);
        assert_eq!(builds.get(), 3);
        // The counts of a limited search are not those of the whole selection.
        let count = |key: CountedKey, mask: &EligibleMask| {
            cache.counted_mask(1, key, || mask.clone()).allowed_count()
        };
        assert_eq!(count((0, None), &whole.both), 3);
        assert_eq!(count((0, Some(limit("x"))), &one.both), 1);
        assert_eq!(count((0, None), &whole.both), 3);
    }

    #[test]
    fn a_limited_count_is_the_number_of_rows_when_only_a_revision_is_in_the_limit() {
        use crate::revisions::effective_hits;
        use crate::search_run::grouped_hits;
        use cast_iron_schema::{EntryId, RelationEdge, RelationIndex, RelationKind, RelationLabel};
        use cast_iron_search::{DocInput, IndexBuilder};
        use std::collections::BTreeMap;
        const BASE: &str = "ref/feat/base";
        const REVISION: &str = "ref/feat/base/revised";
        let mut builder = IndexBuilder::new();
        for (id, source) in [(BASE, "book-a"), (REVISION, "book-b")] {
            builder.add(DocInput {
                id: id.into(),
                title: "Power Attack".into(),
                kind: "feat".into(),
                source: source.into(),
                text: "strike".into(),
                ..DocInput::default()
            });
        }
        let index = builder.build();
        let ids = |ids: &[&str]| cast_iron_sort::set_of(ids.iter().map(|id| id.to_string()));
        let query = Query {
            text: "strike".into(),
            limit: 50,
            ..Default::default()
        };
        for label in [None, Some(RelationLabel::Removed)] {
            let relations = Rc::new(Relations::new(RelationIndex {
                counts: BTreeMap::new(),
                edges: vec![RelationEdge(
                    EntryId::parse(REVISION).unwrap(),
                    RelationKind::Revision,
                    EntryId::parse(BASE).unwrap(),
                    label,
                )],
            }));
            // The base's book is on, or off.
            for eligible in [ids(&[BASE, REVISION]), ids(&[REVISION])] {
                let state = EffectiveRevisions::build(
                    Rc::clone(&relations),
                    |id| eligible.contains(id.as_str()),
                    |_| None,
                    |_| None,
                    Rc::new(eligible.clone()),
                );
                let whole = SelectionMasks::build(&index, &eligible, |_| true);
                for limit in [ids(&[REVISION]), ids(&[BASE]), ids(&[BASE, REVISION])] {
                    let masks = whole.within(&index, &limit);
                    let hits = index.search_summaries_masked(&query, &masks.entries);
                    let rows = grouped_hits(effective_hits(hits, state.view(), |id| {
                        eligible.contains(id)
                    }));
                    let mask = index.narrow_mask(&masks.entries, |doc| {
                        counts_row(&state, &eligible, Some(&limit), doc.id)
                    });
                    let counts = index.filter_counts_masked("strike", &Filters::default(), &mask);
                    let total =
                        |group: &BTreeMap<String, u32>| group.values().sum::<u32>() as usize;
                    assert_eq!(total(&counts.kinds), rows.len(), "{label:?} {limit:?}");
                    assert_eq!(total(&counts.sources), rows.len(), "{label:?} {limit:?}");
                }
                // Without a limit the hidden revision still counts for nothing.
                assert_eq!(
                    counts_row(&state, &eligible, None, REVISION),
                    !eligible.contains(BASE)
                );
            }
        }
    }

    #[test]
    fn the_masks_follow_the_ids_and_the_active_books() {
        let index = masks_index();
        let masks =
            SelectionMasks::build(&index, &BTreeSet::from(["a/one".to_string()]), |source| {
                source == "book-a"
            });
        let allowed = |mask: &EligibleMask| {
            (0..index.doc_count())
                .filter(|&ord| mask.allows(ord))
                .map(|ord| index.doc(ord as u32).unwrap().id.to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(allowed(&masks.entries), ["a/one"]);
        assert_eq!(allowed(&masks.inactive), ["a/two"]);
        assert_eq!(allowed(&masks.sections), ["section:a"]);
        assert_eq!(allowed(&masks.both), ["a/one", "section:a"]);
        // The masked search answers like the closure search it replaces.
        let query = Query {
            text: "fire".into(),
            limit: 50,
            ..Default::default()
        };
        assert_eq!(
            index.search_summaries_masked(&query, &masks.entries),
            index.search_summaries_eligible(&query, |id| id == "a/one")
        );
        assert_eq!(
            index.search_summaries_masked(&query, &masks.sections),
            index.search_summaries_docs(&query, |doc| {
                doc.kind == BOOK_SECTION_KIND && doc.source == "book-a"
            })
        );
    }
}
