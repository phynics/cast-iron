use crate::build::cap_text;
use crate::lookups::{TitleLookup, is_condition, title_lookups};
use crate::text::{Tok, any_word, scan};
use crate::{DocView, FilterCounts, Filters, Hit, Query, SearchIndex, Snippet, normalize};
use std::collections::BTreeMap;

const DEFAULT_LIMIT: usize = 50;
const MAX_PREFIX_TERMS: usize = 512;
const W_TITLE: f32 = 5.0;
const W_ALIAS: f32 = 3.0;
const W_TEXT: f32 = 1.0;
const K1: f32 = 1.2;
const B: f32 = 0.75;

const BOOST_EXACT_TITLE: f32 = 1000.0;
/// The rule entry of a condition stands above another entry with the same title, such as the
/// paladin mercy that ends it (#975).
const BOOST_CONDITION: f32 = 50.0;
/// What the rule loses when a class, race or skill has the same name: `wizard` means the class, and
/// the rule is often only the introduction to its archetypes in one book (#1149). The rule goes down
/// and the page does not go up, so a creature and a race of one name keep their order.
const RULE_BELOW_PAGE: f32 = 50.0;
const PAGE_KINDS: [&str; 4] = ["class", "prestige_class", "race", "skill"];
const BOOST_RULE_ALIAS: f32 = 600.0;
const BOOST_TITLE_WORD_PREFIX: f32 = 500.0;
const BOOST_RULE_ALIAS_PREFIX: f32 = 450.0;
const BOOST_TITLE_MID_PREFIX: f32 = 420.0;
const BOOST_ALL_IN_TITLE: f32 = 200.0;
/// An entry that a class feature of it names (#540): below every entry whose title holds all the
/// query words (owner ruling, 2026-11-24). Rule aliases keep their own boost.
const BOOST_FEATURE_ALIAS: f32 = 100.0;
const BOOST_FEATURE_ALIAS_PREFIX: f32 = 75.0;
const BOOST_PHRASE: f32 = 40.0;
const PROXIMITY_TOP_K: usize = 200;
/// The share of its score that a document keeps when another name of the query found it.
const OTHER_NAME_SCALE: f32 = 0.85;
/// A book-section document is a contents row, not a rule: it takes only this share of the title
/// boost an entry would get (#691). An exact title still lifts a section above every body match,
/// but a close-scoring entry (the spell `summon` names, the feat `Burn! Burn! Burn!`) stays ahead.
const BOOK_SECTION_BOOST_SCALE: f32 = 0.4;

const SNIP_BEFORE: usize = 50;
const SNIP_LEN: usize = 200;
const SNIP_SNAP: usize = 20;

/// Query phases that the native benchmark can time separately.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Tokenize,
    Lookup,
    Scoring,
    Sort,
    Materialize,
    Snippets,
}

/// Phase recorder. Release builds use [`NoTimer`], whose methods inline away.
trait PhaseTimer {
    #[inline]
    fn enter(&mut self, _phase: Phase) {}

    #[inline]
    fn exit(&mut self, _phase: Phase) {}
}

struct NoTimer;

impl PhaseTimer for NoTimer {}

/// Per-query timings from [`SearchIndex::search_profiled`]. Native only.
#[cfg(feature = "profile")]
#[derive(Clone, Copy, Debug, Default)]
pub struct SearchTiming {
    pub tokenize: std::time::Duration,
    pub lookup: std::time::Duration,
    pub scoring: std::time::Duration,
    pub sort: std::time::Duration,
    pub materialize: std::time::Duration,
    pub snippets: std::time::Duration,
    pub total: std::time::Duration,
    pub hits: usize,
}

#[cfg(feature = "profile")]
struct ProfilingTimer {
    at: std::time::Instant,
    timing: SearchTiming,
}

#[cfg(feature = "profile")]
impl PhaseTimer for ProfilingTimer {
    #[inline]
    fn enter(&mut self, _phase: Phase) {
        self.at = std::time::Instant::now();
    }

    #[inline]
    fn exit(&mut self, phase: Phase) {
        let elapsed = self.at.elapsed();
        let field = match phase {
            Phase::Tokenize => &mut self.timing.tokenize,
            Phase::Lookup => &mut self.timing.lookup,
            Phase::Scoring => &mut self.timing.scoring,
            Phase::Sort => &mut self.timing.sort,
            Phase::Materialize => &mut self.timing.materialize,
            Phase::Snippets => &mut self.timing.snippets,
        };
        *field += elapsed;
    }
}

/// How a term of the index matches a word of the query.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TermMatch {
    Exact,
    /// The term starts with the word.
    Prefix,
    /// The term is another form of the word: singular, plural, possessive, base form (#793).
    Form,
}

impl TermMatch {
    fn weight(self) -> f32 {
        match self {
            Self::Exact => 1.0,
            Self::Prefix => 0.5,
            Self::Form => 0.7,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct TokHit {
    score: f32,
    in_title: bool,
    has_prefix: bool,
}

/// Per-token matches indexed by document ordinal. A dense table beats a tree
/// for common terms such as "of", whose postings cover most of the corpus.
#[derive(Default)]
struct TokenHits {
    by_doc: Vec<Option<TokHit>>,
    docs: Vec<u32>,
}

impl TokenHits {
    fn new(docs: usize) -> Self {
        Self {
            by_doc: vec![None; docs],
            docs: Vec::new(),
        }
    }

    #[inline]
    fn entry(&mut self, doc: u32) -> &mut TokHit {
        let slot = &mut self.by_doc[doc as usize];
        if slot.is_none() {
            *slot = Some(TokHit::default());
            self.docs.push(doc);
        }
        slot.as_mut().expect("just inserted")
    }

    #[inline]
    fn get(&self, doc: u32) -> Option<TokHit> {
        self.by_doc[doc as usize]
    }
}

/// Decides which text tokens count as query matches for highlighting.
#[derive(Clone, Debug)]
struct Matcher {
    exact: Vec<String>,
    prefix: Vec<String>,
    /// Other forms `(form, query_token_index)` for highlighting (#793).
    forms: Vec<(String, usize)>,
}

impl Matcher {
    fn is_match(&self, t: &str) -> bool {
        self.exact.iter().any(|q| q == t)
            || self.prefix.iter().any(|p| t.starts_with(p.as_str()))
            || self.forms.iter().any(|(s, _)| s == t)
    }

    fn token_index(&self, t: &str) -> Option<usize> {
        self.exact
            .iter()
            .position(|q| q == t)
            .or_else(|| {
                self.prefix.iter().find_map(|p| {
                    t.starts_with(p.as_str())
                        .then(|| self.exact.iter().position(|q| q == p).unwrap_or(0))
                })
            })
            .or_else(|| {
                self.forms
                    .iter()
                    .find_map(|(s, idx)| (s == t).then_some(*idx))
            })
    }

    /// Marks the words that the abbreviations of the query stand for.
    fn mark_written_out(&mut self, words: Vec<String>) {
        for word in words {
            if !self.exact.contains(&word) {
                self.exact.push(word);
            }
        }
    }

    /// Marks the words of the other names that the query was looked up by.
    fn mark_lookups(&mut self, lookups: &[TitleLookup]) {
        for word in lookups.iter().flat_map(|lookup| &lookup.words) {
            if !self.is_match(word) {
                self.forms.push((word.clone(), 0));
            }
        }
    }

    fn ranges(&self, toks: &[Tok]) -> Vec<(usize, usize)> {
        toks.iter()
            .filter(|t| self.is_match(&t.norm))
            .map(|t| (t.start, t.end))
            .collect()
    }
}

/// Ranking-only result: enough to group, count, and order results without
/// scanning document text for a snippet. `SearchIndex::materialize_hit` fills
/// the highlighted title and snippet for the rows that the page displays.
#[derive(Clone, Debug, PartialEq)]
pub struct HitSummary {
    pub ord: u32,
    pub id: String,
    pub title: String,
    pub kind: String,
    pub source: String,
    pub score: f32,
}

impl HitSummary {
    /// Converts to a display hit with an empty snippet. Fill it with
    /// [`SearchIndex::materialize_hit`] before rendering.
    pub fn into_hit(self) -> Hit {
        Hit {
            ord: self.ord,
            id: self.id,
            title: self.title,
            kind: self.kind,
            source: self.source,
            score: self.score,
            title_matches: Vec::new(),
            snippet: Snippet::default(),
            alias: None,
        }
    }
}

/// Reusable query pattern for [`SearchIndex::materialize_hit`].
#[derive(Clone, Debug)]
pub struct Highlighter {
    matcher: Matcher,
    /// Only needed when highlighting includes extra words. Otherwise the
    /// matcher itself already describes the entire query.
    title_groups: Vec<Matcher>,
    phrases: Vec<Vec<String>>,
}

impl Highlighter {
    /// Keep the body excerpt unless the title covers one whole reading of
    /// the query (as typed or written out), including every quoted phrase.
    pub fn covers_title(&self, title: &str) -> bool {
        let groups = if self.title_groups.is_empty() {
            std::slice::from_ref(&self.matcher)
        } else {
            &self.title_groups
        };
        let words = scan(title);
        groups.iter().any(|m| {
            !m.exact.is_empty()
                && m.exact.iter().enumerate().all(|(i, q)| {
                    words.iter().any(|word| {
                        word.norm == *q
                            || (m.prefix.contains(q) && word.norm.starts_with(q))
                            || m.forms
                                .iter()
                                .any(|(form, at)| *at == i && *form == word.norm)
                    })
                })
        }) && self
            .phrases
            .iter()
            .all(|phrase| contains_phrase(title, phrase))
    }
}

/// A title match that the caller has already checked against its selection.
#[derive(Clone, Copy)]
pub struct NameMatch {
    pub ordinal: u32,
    /// The counted document this printing replaces under the same canonical route.
    pub replaces: Option<u32>,
}

impl SearchIndex {
    pub(crate) fn passes(&self, ord: usize, f: &Filters) -> bool {
        let d = &self.meta.docs[ord];
        if !f.kinds.is_empty() && !f.kinds.iter().any(|k| k.eq_ignore_ascii_case(&d.kind)) {
            return false;
        }
        if !f.sources.is_empty() && !f.sources.iter().any(|s| self.in_source(ord, s)) {
            return false;
        }
        // Facets are OR within one field and AND across fields. Compare in place: the old
        // implementation lowercased every field and value for every document, which allocated
        // millions of strings over one full-library count.
        for (i, (field, _)) in f.facets.iter().enumerate() {
            if f.facets[..i]
                .iter()
                .any(|(earlier, _)| earlier.eq_ignore_ascii_case(field))
            {
                continue;
            }
            let found = f.facets.iter().any(|(filter_field, filter_value)| {
                filter_field.eq_ignore_ascii_case(field)
                    && d.facets.iter().any(|(doc_field, doc_value)| {
                        doc_field.eq_ignore_ascii_case(field)
                            && doc_value.eq_ignore_ascii_case(filter_value)
                    })
            });
            if !found {
                return false;
            }
        }
        true
    }

    /// The terms that match one query token, exact match first and other forms last.
    fn expand(&self, q: &str, allow_prefix_always: bool) -> (Vec<(usize, TermMatch)>, bool) {
        let terms = &self.postings.terms;
        let mut out = Vec::new();
        let exact = terms.binary_search_by(|t| t.as_str().cmp(q)).ok();
        if let Some(i) = exact {
            out.push((i, TermMatch::Exact));
        }
        let use_prefix = allow_prefix_always || exact.is_none();
        if use_prefix {
            let start = terms.partition_point(|t| t.as_str() < q);
            let end = start
                + terms[start..]
                    .iter()
                    .take_while(|t| t.starts_with(q))
                    .count();
            let mut found: Vec<usize> = (start..end).filter(|&i| Some(i) != exact).collect();
            if found.len() > MAX_PREFIX_TERMS {
                // A short prefix has more completions than the cap. Keep the ones that occur in
                // the most documents, so "ma" keeps "magic" and "man" instead of whatever sorts
                // first. Equal frequencies keep the alphabetically earlier term, so the choice
                // does not depend on the sort algorithm.
                let dfs = &self.postings.dfs;
                let df = |i: usize| dfs.get(i).copied().unwrap_or(0);
                found.select_nth_unstable_by(MAX_PREFIX_TERMS, |&a, &b| {
                    df(b).cmp(&df(a)).then(a.cmp(&b))
                });
                found.truncate(MAX_PREFIX_TERMS);
                // Back to term order: scores add up in this order, and a stable order keeps the
                // floating-point sums the same between runs.
                cast_iron_sort::sort(&mut found);
            }
            out.extend(found.into_iter().map(|i| (i, TermMatch::Prefix)));
        }
        for form in word_forms(q) {
            if let Ok(i) = terms.binary_search(&form)
                && !out.iter().any(|&(existing, _)| existing == i)
            {
                out.push((i, TermMatch::Form));
            }
        }
        (out, use_prefix)
    }

    fn token_hits<T: PhaseTimer>(
        &self,
        expansion: &[(usize, TermMatch)],
        timer: &mut T,
    ) -> TokenHits {
        let n = self.meta.docs.len() as f32;
        let m = &self.meta;
        let avg = |a: f32| a.max(1.0);
        let idf_of = |df: f32| (1.0 + (n - df + 0.5) / (df + 0.5)).ln();
        // A prefix such as "fire" expands to completions such as "firewood". Scoring each
        // completion with its own IDF lets the rarest completion win, which is noise. All
        // completions share the IDF of the set of documents that the prefix matches, computed in
        // one pass over the postings without decoding any term twice (#790).
        let mut map = TokenHits::new(m.docs.len());
        let mut prefix_count = 0usize;
        let mut prefix_scores: Vec<f32> = Vec::new();
        for &(ti, how) in expansion {
            let weight = how.weight();
            // Completions and other forms share one IDF.
            let is_prefix = how != TermMatch::Exact;
            if is_prefix && prefix_scores.is_empty() {
                prefix_scores.resize(m.docs.len(), 0.0);
            }
            let exact_idf = if is_prefix {
                1.0
            } else {
                idf_of(self.postings.dfs[ti] as f32)
            };
            timer.enter(Phase::Lookup);
            for p in self.postings.iter(ti) {
                timer.exit(Phase::Lookup);
                timer.enter(Phase::Scoring);
                // Another form adds nothing to a document that the word already found, unless the
                // form is in the title and the word is not: `cat` in the text of Cat's Grace.
                let found = if how == TermMatch::Form {
                    map.get(p.doc)
                } else {
                    None
                };
                if found.is_some_and(|hit| hit.in_title || p.tf_title == 0) {
                    timer.exit(Phase::Scoring);
                    timer.enter(Phase::Lookup);
                    continue;
                }
                let Some(d) = m.docs.get(p.doc as usize) else {
                    timer.exit(Phase::Scoring);
                    timer.enter(Phase::Lookup);
                    continue;
                };
                let part = |tf: u32, len: u32, a: f32, w: f32| {
                    if tf == 0 {
                        return 0.0;
                    }
                    let tf = tf as f32;
                    w * tf * (K1 + 1.0) / (tf + K1 * (1.0 - B + B * len as f32 / avg(a)))
                };
                let mut s = part(p.tf_title, d.len_title, m.avg_title, W_TITLE);
                if found.is_none() {
                    s += part(p.tf_alias, d.len_alias, m.avg_alias, W_ALIAS)
                        + part(p.tf_text, d.len_text, m.avg_text, W_TEXT);
                }
                let hit = map.entry(p.doc);
                hit.in_title |= p.tf_title > 0;
                if is_prefix {
                    if !hit.has_prefix {
                        hit.has_prefix = true;
                        prefix_count += 1;
                    }
                    prefix_scores[p.doc as usize] += s * weight;
                } else {
                    hit.score += s * exact_idf * weight;
                }
                timer.exit(Phase::Scoring);
                timer.enter(Phase::Lookup);
            }
            timer.exit(Phase::Lookup);
        }
        if prefix_count > 0 {
            let prefix_idf = idf_of(prefix_count as f32);
            for &doc in &map.docs {
                let raw = prefix_scores[doc as usize];
                if raw != 0.0 {
                    map.by_doc[doc as usize]
                        .as_mut()
                        .expect("document has a hit")
                        .score += raw * prefix_idf;
                }
            }
        }
        map
    }

    /// Counts for the filter chips of a search. The base set is every eligible document that
    /// matches the query text (all eligible documents for empty text). A kind, source or facet
    /// value counts the base documents that carry it and pass every *other* active filter, so a
    /// chip shows what choosing it would add or swap. With no text and no filters this is the
    /// library total of the eligible documents.
    pub fn filter_counts_eligible(
        &self,
        text: &str,
        filters: &Filters,
        eligible: impl Fn(&str) -> bool,
    ) -> FilterCounts {
        self.filter_counts_masked(text, filters, &self.eligible_mask_ids(eligible))
    }

    /// Splits unknown compound tokens (e.g. `"flatfooted"` -> `["flat", "footed"]`) (#793).
    fn resolve_tokens(&self, tokens: Vec<String>) -> Vec<String> {
        let last = tokens.len().saturating_sub(1);
        let mut out = Vec::with_capacity(tokens.len());
        for (i, q) in tokens.into_iter().enumerate() {
            if q.len() >= 6
                && self.expand(&q, i == last).0.is_empty()
                && let Some((left, right)) = split_compound(&self.postings.terms, &q)
            {
                out.push(left.to_owned());
                out.push(right.to_owned());
                continue;
            }
            out.push(q);
        }
        out
    }

    fn doc_matches_phrases(&self, ord: usize, phrases: &[Vec<String>]) -> bool {
        if phrases.is_empty() {
            return true;
        }
        let d = &self.meta.docs[ord];
        let text = self.texts.get(ord);
        phrases.iter().all(|phrase| {
            contains_phrase(&d.title, phrase)
                || d.aliases.iter().any(|a| contains_phrase(a, phrase))
                || contains_phrase(&text, phrase)
        })
    }

    /// The ordinals of a permanent ID in the index's ID-sorted document table.
    pub fn ordinals(&self, id: &str) -> std::ops::Range<u32> {
        let docs = &self.meta.docs;
        let start = docs.partition_point(|doc| doc.id.as_str() < id);
        let len = docs[start..].iter().take_while(|doc| doc.id == id).count();
        start as u32..(start + len) as u32
    }

    /// Additional title matches, subject to the same scope and filters as text results.
    pub fn named_summaries(
        &self,
        named: &[u32],
        filters: &Filters,
        mask: &crate::EligibleMask,
    ) -> impl Iterator<Item = HitSummary> {
        named
            .iter()
            .copied()
            .filter(move |&ord| {
                let i = ord as usize;
                i < self.meta.docs.len() && mask.allows(i) && self.passes(i, filters)
            })
            .map(move |ord| self.summary(ord, 0.0))
    }

    /// Every matching document, without scoring, sorting, or applying a page limit.
    /// The caller can count folded rows without making a hit for each hidden printing.
    pub fn matching_documents<'a>(
        &'a self,
        query: &'a Query,
        mask: &crate::EligibleMask,
    ) -> impl Iterator<Item = DocView<'a>> {
        self.text_matches(&query.text, mask, !query.filters.is_empty())
            .into_iter()
            .filter(move |&ord| self.passes(ord as usize, &query.filters))
            .map(|ord| self.view(ord as usize))
    }

    // With no words, filter counts cover the whole selection. Results need at least one filter.
    fn text_matches(
        &self,
        text: &str,
        mask: &crate::EligibleMask,
        all_when_empty: bool,
    ) -> Vec<u32> {
        let (raw_tokens, phrases) = parse_query_text(text);
        let qtokens = self.resolve_tokens(raw_tokens);
        if qtokens.is_empty() {
            if !all_when_empty {
                return Vec::new();
            }
            (0..self.meta.docs.len())
                .filter(|&i| mask.allows(i))
                .map(|i| i as u32)
                .collect()
        } else {
            let mut docs = self.matching_doc_ids(&qtokens, |doc| {
                mask.allows(doc) && self.doc_matches_phrases(doc, &phrases)
            });
            if phrases.is_empty()
                && let Some(written) = written_out(&qtokens)
            {
                let extra = self.matching_doc_ids(&written, |doc| mask.allows(doc));
                if !extra.is_empty() {
                    docs.extend(extra);
                    cast_iron_sort::sort(&mut docs);
                    docs.dedup();
                }
            }
            let named = self.lookup_doc_ids(&title_lookups(text), |doc| mask.allows(doc));
            if !named.is_empty() {
                docs.extend(named);
                cast_iron_sort::sort(&mut docs);
                docs.dedup();
            }
            docs
        }
    }

    /// [`SearchIndex::filter_counts_eligible`] over a mask that the caller built once for its
    /// selection. The mask is read, not rebuilt.
    pub fn filter_counts_masked(
        &self,
        text: &str,
        filters: &Filters,
        mask: &crate::EligibleMask,
    ) -> FilterCounts {
        self.filter_counts_with_names(text, filters, mask, &[])
    }

    /// Counts the union of text matches and additional title matches.
    pub fn filter_counts_with_names(
        &self,
        text: &str,
        filters: &Filters,
        mask: &crate::EligibleMask,
        named: &[NameMatch],
    ) -> FilterCounts {
        let n = self.meta.docs.len();

        // Nothing is filtered: the precomputed library totals are the answer.
        if filters.is_empty() && text.trim().is_empty() && mask.len() == n && mask.allows_all() {
            return self.doc_lists().totals.clone();
        }

        let mut base = self.text_matches(text, mask, true);
        if !named.is_empty() {
            base.extend(
                named
                    .iter()
                    .filter(|hit| hit.replaces.is_none())
                    .map(|hit| hit.ordinal),
            );
            for hit in named.iter().filter(|hit| hit.replaces.is_some()) {
                if let Some(base_ord) = hit.replaces
                    && base.contains(&base_ord)
                {
                    // Keep the base when it alone passes the current filters. Otherwise the
                    // matching revision supplies the publication and facet values.
                    if !self.passes(hit.ordinal as usize, filters) {
                        continue;
                    }
                    base.retain(|&ord| ord != base_ord);
                }
                base.push(hit.ordinal);
            }
            cast_iron_sort::sort(&mut base);
            base.dedup();
        }
        if base.is_empty() {
            return FilterCounts::default();
        }

        // Each active filter group gets one bit. A document's failure mask then answers every
        // chip at once: the full result passes no bit, and a chip ignores its own group, so a
        // document counts for it when it fails no group or only that one. This replaces one
        // `passes` call per document per group with one evaluation per document.
        let mut next_bit = 0u32;
        let mut take_bit = || {
            let bit = 1u64 << next_bit;
            next_bit += 1;
            bit
        };
        let kind_bit = (!filters.kinds.is_empty()).then(&mut take_bit);
        let source_bit = (!filters.sources.is_empty()).then(&mut take_bit);
        let mut facet_bits: std::collections::BTreeMap<String, u64> = Default::default();
        for (field, _) in &filters.facets {
            facet_bits
                .entry(field.to_lowercase())
                .or_insert_with(&mut take_bit);
        }
        debug_assert!(next_bit < 64, "too many active filter groups");

        let fail_mask = |ord: u32, doc: &crate::store::DocMeta| {
            let mut fail = 0u64;
            if let Some(bit) = kind_bit
                && !filters
                    .kinds
                    .iter()
                    .any(|kind| kind.eq_ignore_ascii_case(&doc.kind))
            {
                fail |= bit;
            }
            if let Some(bit) = source_bit
                && !filters
                    .sources
                    .iter()
                    .any(|source| self.in_source(ord as usize, source))
            {
                fail |= bit;
            }
            for (field, bit) in &facet_bits {
                let found = filters.facets.iter().any(|(filter_field, filter_value)| {
                    filter_field.eq_ignore_ascii_case(field)
                        && doc.facets.iter().any(|(doc_field, doc_value)| {
                            doc_field.eq_ignore_ascii_case(field)
                                && doc_value.eq_ignore_ascii_case(filter_value)
                        })
                });
                if !found {
                    fail |= bit;
                }
            }
            fail
        };

        // What each document fails, and `OUT` for a document that the text does not match. The
        // index holds the documents of every kind, source and facet value, so one walk over
        // those lists counts every chip, however many documents match.
        const OUT: u64 = u64::MAX;
        let mut fails = vec![OUT; n];
        let mut counts = FilterCounts::default();
        for ord in base {
            let fail = fail_mask(ord, &self.meta.docs[ord as usize]);
            fails[ord as usize] = fail;
            counts.total += u32::from(fail == 0);
        }
        // A chip leaves out its own group, so a document counts that fails nothing else.
        let count = |ords: &[u32], own: Option<u64>| {
            let own = own.unwrap_or(0);
            let passes = |&&ord: &&u32| fails[ord as usize] == 0 || fails[ord as usize] == own;
            ords.iter().filter(passes).count() as u32
        };
        let lists = self.doc_lists();
        let named = |lists: &BTreeMap<String, Vec<u32>>, own| {
            let mut out = BTreeMap::new();
            for (name, ords) in lists {
                let found = count(ords, own);
                if found > 0 {
                    out.insert(name.clone(), found);
                }
            }
            out
        };
        counts.kinds = named(&lists.kinds, kind_bit);
        counts.sources = named(&lists.sources, source_bit);
        // Some 1,500 prices that no filter shows are left out.
        for (field, values) in lists.facets.iter().filter(|(f, _)| crate::is_counted(f)) {
            let own = facet_bits.get(field).copied();
            for (value, found) in named(values, own) {
                counts.facets.insert((field.clone(), value), found);
            }
        }
        counts
    }

    pub fn search(&self, query: &Query) -> Vec<Hit> {
        self.search_eligible(query, |_| true)
    }

    /// Search only eligible document IDs, applying eligibility before the result limit.
    pub fn search_eligible(&self, query: &Query, eligible: impl Fn(&str) -> bool) -> Vec<Hit> {
        self.search_eligible_docs(query, |ord| eligible(&self.meta.docs[ord].id), &mut NoTimer)
    }

    /// Ranked results without snippets, for callers that only show a page.
    /// [`SearchIndex::materialize_hit`] fills the rows that are rendered.
    pub fn search_summaries(&self, query: &Query) -> Vec<HitSummary> {
        self.search_summaries_eligible(query, |_| true)
    }

    /// Summary-only search over eligible IDs, applying eligibility before the limit.
    pub fn search_summaries_eligible(
        &self,
        query: &Query,
        eligible: impl Fn(&str) -> bool,
    ) -> Vec<HitSummary> {
        self.search_summaries_docs(query, |doc| eligible(doc.id))
    }

    /// Summary-only search over the documents that `accept` allows. Applies the test before the
    /// result limit, so a caller can search one document kind without the others displacing it.
    pub fn search_summaries_docs(
        &self,
        query: &Query,
        accept: impl Fn(DocView<'_>) -> bool,
    ) -> Vec<HitSummary> {
        self.search_summaries_by(query, |ord| accept(self.view(ord)), &self.doc_ranks)
    }

    /// Ranked results without snippets over the documents that `mask` allows. The mask is built
    /// once per book selection with [`SearchIndex::eligible_mask`]; a keystroke reads it by
    /// ordinal and looks up no id.
    pub fn search_summaries_masked(
        &self,
        query: &Query,
        mask: &crate::EligibleMask,
    ) -> Vec<HitSummary> {
        self.search_summaries_masked_ranked(query, mask, &self.doc_ranks)
    }

    /// Like [`SearchIndex::search_summaries_masked`], using caller-supplied per-document ranks
    /// (e.g. best tier among active member books for the current selection) (#792).
    pub fn search_summaries_masked_ranked(
        &self,
        query: &Query,
        mask: &crate::EligibleMask,
        ranks: &[u8],
    ) -> Vec<HitSummary> {
        self.search_summaries_by(query, |ord| mask.allows(ord), ranks)
    }

    /// [`SearchIndex::search_eligible`] over a prebuilt mask.
    pub fn search_masked(&self, query: &Query, mask: &crate::EligibleMask) -> Vec<Hit> {
        self.search_eligible_docs(query, |ord| mask.allows(ord), &mut NoTimer)
    }

    fn search_summaries_by(
        &self,
        query: &Query,
        accept: impl Fn(usize) -> bool,
        ranks: &[u8],
    ) -> Vec<HitSummary> {
        let limit = result_limit(query);
        let Some((ranked, _)) = self.ranked_with_ranks(query, accept, &mut NoTimer, limit, ranks)
        else {
            return Vec::new();
        };
        ranked
            .into_iter()
            .map(|(ord, score)| self.summary(ord, score))
            .collect()
    }

    /// Builds a highlighted snippet from caller-supplied text (e.g. full rule body when a match
    /// fell past the 6 KB stored text cap) (#792).
    pub fn snippet_for(&self, highlighter: &Highlighter, text: &str) -> Snippet {
        snippet(text, &highlighter.matcher)
    }

    /// Builds the reusable highlighter for materializing summary hits.
    pub fn highlighter(&self, query: &Query) -> Highlighter {
        let (raw_tokens, phrases) = parse_query_text(&query.text);
        let qtokens = self.resolve_tokens(raw_tokens);
        let mut matcher = self.matcher(&qtokens).unwrap_or_else(empty_matcher);
        let written = phrases.is_empty().then(|| written_out(&qtokens)).flatten();
        let lookups = title_lookups(&query.text);
        let mut title_groups = Vec::new();
        if written.is_some() || !lookups.is_empty() {
            // Save the query before adding highlights. Lookup aliases can mark
            // words on a hit without satisfying any of the typed terms.
            title_groups.push(matcher.clone());
            if let Some(words) = written {
                title_groups.extend(self.matcher(&words));
                matcher.mark_written_out(words);
            }
            matcher.mark_lookups(&lookups);
        }
        Highlighter {
            matcher,
            title_groups,
            phrases,
        }
    }

    /// Fills a hit's highlighted title and snippet. The hit fields, score, and
    /// order must come from the same query and index.
    pub fn materialize_hit(&self, highlighter: &Highlighter, hit: &mut Hit) {
        self.fill_highlight(hit, &highlighter.matcher, &mut NoTimer);
    }

    /// [`Self::materialize_hit`] without the snippet, for a list that shows names only. It reads no
    /// stored text.
    pub fn materialize_name(&self, highlighter: &Highlighter, hit: &mut Hit) {
        let d = &self.meta.docs[hit.ord as usize];
        let matcher = &highlighter.matcher;
        hit.title_matches = matcher.ranges(&scan(&d.title));
        hit.alias = if hit.title_matches.is_empty() {
            matched_alias(&d.aliases, matcher)
        } else {
            None
        };
    }

    /// Runs a search and reports the time spent in each phase. Native measurements only.
    #[cfg(feature = "profile")]
    pub fn search_profiled(
        &self,
        query: &Query,
        eligible: impl Fn(&str) -> bool,
    ) -> (Vec<Hit>, SearchTiming) {
        let started = std::time::Instant::now();
        let mut timer = ProfilingTimer {
            at: started,
            timing: SearchTiming::default(),
        };
        let hits = self.search_eligible_timed(query, eligible, &mut timer);
        let mut timing = timer.timing;
        timing.total = started.elapsed();
        timing.hits = hits.len();
        (hits, timing)
    }

    /// Summary-only search with per-phase timings. Native measurements only.
    #[cfg(feature = "profile")]
    pub fn search_summaries_profiled(
        &self,
        query: &Query,
        eligible: impl Fn(&str) -> bool,
    ) -> (Vec<HitSummary>, SearchTiming) {
        let started = std::time::Instant::now();
        let mut timer = ProfilingTimer {
            at: started,
            timing: SearchTiming::default(),
        };
        let limit = result_limit(query);
        let summaries = match self.ranked(
            query,
            |ord| eligible(&self.meta.docs[ord].id),
            &mut timer,
            limit,
        ) {
            Some((ranked, _)) => ranked
                .into_iter()
                .map(|(ord, score)| self.summary(ord, score))
                .collect(),
            None => Vec::new(),
        };
        let mut timing = timer.timing;
        timing.total = started.elapsed();
        timing.hits = summaries.len();
        (summaries, timing)
    }

    #[cfg(feature = "profile")]
    fn search_eligible_timed<T: PhaseTimer>(
        &self,
        query: &Query,
        eligible: impl Fn(&str) -> bool,
        timer: &mut T,
    ) -> Vec<Hit> {
        self.search_eligible_docs(query, |ord| eligible(&self.meta.docs[ord].id), timer)
    }

    fn search_eligible_docs<T: PhaseTimer>(
        &self,
        query: &Query,
        accept: impl Fn(usize) -> bool,
        timer: &mut T,
    ) -> Vec<Hit> {
        let limit = result_limit(query);
        let Some((ranked, matcher)) = self.ranked(query, accept, timer, limit) else {
            return Vec::new();
        };
        ranked
            .into_iter()
            .map(|(ord, score)| self.make_hit(ord, score, &matcher, timer))
            .collect()
    }

    /// Ranks matching documents and keeps the best `limit`, in final display
    /// order. `None` when a query token matches no term at all.
    fn ranked<T: PhaseTimer>(
        &self,
        query: &Query,
        accept: impl Fn(usize) -> bool,
        timer: &mut T,
        limit: usize,
    ) -> Option<(Vec<(u32, f32)>, Matcher)> {
        self.ranked_with_ranks(query, accept, timer, limit, &self.doc_ranks)
    }

    fn ranked_with_ranks<T: PhaseTimer>(
        &self,
        query: &Query,
        accept: impl Fn(usize) -> bool,
        timer: &mut T,
        limit: usize,
        ranks: &[u8],
    ) -> Option<(Vec<(u32, f32)>, Matcher)> {
        timer.enter(Phase::Tokenize);
        let (raw_tokens, phrases) = parse_query_text(&query.text);
        let qtokens = self.resolve_tokens(raw_tokens);
        timer.exit(Phase::Tokenize);
        if qtokens.is_empty() {
            if query.filters.is_empty() {
                return Some((Vec::new(), empty_matcher()));
            }
            timer.enter(Phase::Scoring);
            // Equal titles order like equal scores do: product line, then the newest printing,
            // then id, so a filtered list agrees with ranked results and with list folds.
            let mut ords: Vec<(String, u8, std::cmp::Reverse<u32>, &str, u32)> =
                (0..self.meta.docs.len())
                    .filter(|&i| accept(i) && self.passes(i, &query.filters))
                    .map(|i| {
                        (
                            normalize(&self.meta.docs[i].title),
                            ranks.get(i).copied().unwrap_or(crate::NEUTRAL_SOURCE_RANK),
                            std::cmp::Reverse(self.doc_recency.get(i).copied().unwrap_or(0)),
                            self.meta.docs[i].id.as_str(),
                            i as u32,
                        )
                    })
                    .collect();
            timer.exit(Phase::Scoring);
            timer.enter(Phase::Sort);
            cast_iron_sort::sort(&mut ords);
            timer.exit(Phase::Sort);
            let ranked = ords
                .into_iter()
                .take(limit)
                .map(|(.., ord)| (ord, 0.0))
                .collect();
            return Some((ranked, empty_matcher()));
        }

        let accept_doc = |doc: usize| {
            accept(doc)
                && self.passes(doc, &query.filters)
                && self.doc_matches_phrases(doc, &phrases)
        };
        let base = self.score_query(&qtokens, phrases.is_empty(), accept_doc, timer);
        let lookups = title_lookups(&query.text);
        let (mut scored, matcher) = if lookups.is_empty() {
            base?
        } else {
            let (mut scored, mut matcher) = base.unwrap_or_else(|| (Vec::new(), empty_matcher()));
            for lookup in &lookups {
                let accept_name = |doc: usize| accept_doc(doc) && lookup.fits(&self.meta.docs[doc]);
                if let Some((named, _)) = self.score_docs(&lookup.words, accept_name, timer) {
                    merge_other_scores(&mut scored, named);
                }
            }
            matcher.mark_lookups(&lookups);
            (scored, matcher)
        };
        // Top-K proximity reranking for multi-word queries (#793): adjacent occurrences in
        // stored text rank above scattered matches without bumping `INDEX_FORMAT_VERSION`.
        if qtokens.len() >= 2 && scored.len() > 1 {
            timer.enter(Phase::Scoring);
            let top_k = PROXIMITY_TOP_K.min(scored.len());
            if top_k < scored.len() {
                scored.select_nth_unstable_by(top_k, |a, b| b.1.total_cmp(&a.1));
            }
            for (ord, score) in scored[..top_k].iter_mut() {
                let text = self.texts.get(*ord as usize);
                *score += phrase_proximity_bonus(&text, &qtokens);
            }
            timer.exit(Phase::Scoring);
        }
        timer.enter(Phase::Sort);
        sort_scored(
            &mut scored,
            &self.meta.docs,
            Tiebreaks {
                ranks,
                recency: &self.doc_recency,
            },
            limit,
        );
        timer.exit(Phase::Sort);
        Some((scored, matcher))
    }

    /// The documents that hold every query word, and for a known abbreviation those that hold the
    /// words it stands for. `None` when a word matches no term at all.
    fn score_query<T: PhaseTimer>(
        &self,
        qtokens: &[String],
        abbreviates: bool,
        accept: impl Fn(usize) -> bool + Copy,
        timer: &mut T,
    ) -> Option<(Vec<(u32, f32)>, Matcher)> {
        let base = self.score_docs(qtokens, accept, timer);
        let Some(words) = abbreviates.then(|| written_out(qtokens)).flatten() else {
            return base;
        };
        let extra = self.score_docs(&words, accept, timer);
        let Some((mut scored, mut matcher)) = base else {
            let (mut scored, matcher) = extra?;
            for (_, s) in &mut scored {
                *s *= OTHER_NAME_SCALE;
            }
            return Some((scored, matcher));
        };
        if let Some((extra, _)) = extra {
            merge_other_scores(&mut scored, extra);
        }
        matcher.mark_written_out(words);
        Some((scored, matcher))
    }

    /// The documents that one of `lookups` names and that `accept` allows.
    pub(crate) fn lookup_doc_ids(
        &self,
        lookups: &[TitleLookup],
        accept: impl Fn(usize) -> bool,
    ) -> Vec<u32> {
        let mut docs = Vec::new();
        for lookup in lookups {
            docs.extend(self.matching_doc_ids(&lookup.words, |doc| {
                accept(doc) && lookup.fits(&self.meta.docs[doc])
            }));
        }
        docs
    }

    pub(crate) fn view(&self, ord: usize) -> DocView<'_> {
        let d = &self.meta.docs[ord];
        DocView {
            id: &d.id,
            title: &d.title,
            kind: &d.kind,
            source: &d.source,
            section: &d.section,
            facets: &d.facets,
            chapter: &d.chapter,
            anchor: &d.anchor,
        }
    }

    fn summary(&self, ord: u32, score: f32) -> HitSummary {
        let d = &self.meta.docs[ord as usize];
        HitSummary {
            ord,
            id: d.id.clone(),
            title: d.title.clone(),
            kind: d.kind.to_string(),
            source: d.source.to_string(),
            score,
        }
    }

    fn matcher(&self, qtokens: &[String]) -> Option<Matcher> {
        let last = qtokens.len().checked_sub(1)?;
        let mut matcher = empty_matcher();
        for (i, q) in qtokens.iter().enumerate() {
            let (exp, prefixed) = self.expand(q, i == last);
            if exp.is_empty() {
                return None;
            }
            matcher.exact.push(q.clone());
            if prefixed {
                matcher.prefix.push(q.clone());
            }
            for form in word_forms(q) {
                if self.postings.terms.binary_search(&form).is_ok() {
                    matcher.forms.push((form, i));
                }
            }
        }
        Some(matcher)
    }

    /// Every document that holds all `words` (the last as a prefix) and that `accept` allows,
    /// with its score. `None` when a word matches no term at all. Used by corrections.
    pub(crate) fn matching_docs(
        &self,
        words: &[String],
        accept: impl Fn(usize) -> bool,
    ) -> Option<Vec<(u32, f32)>> {
        if words.is_empty() {
            return None;
        }
        self.score_docs(words, accept, &mut NoTimer)
            .map(|(scored, _)| scored)
    }

    /// Scores every document that holds all query tokens and that `accept` allows. `None` when a
    /// token matches no term at all.
    fn score_docs<T: PhaseTimer>(
        &self,
        qtokens: &[String],
        accept: impl Fn(usize) -> bool,
        timer: &mut T,
    ) -> Option<(Vec<(u32, f32)>, Matcher)> {
        let last = qtokens.len() - 1;
        let mut per_token = Vec::with_capacity(qtokens.len());
        let mut matcher = empty_matcher();
        for (i, q) in qtokens.iter().enumerate() {
            timer.enter(Phase::Lookup);
            let (exp, prefixed) = self.expand(q, i == last);
            timer.exit(Phase::Lookup);
            if exp.is_empty() {
                return None;
            }
            matcher.exact.push(q.clone());
            for form in word_forms(q) {
                if self.postings.terms.binary_search(&form).is_ok() {
                    matcher.forms.push((form, i));
                }
            }
            if prefixed {
                matcher.prefix.push(q.clone());
            }
            per_token.push(self.token_hits(&exp, timer));
        }
        let qn = qtokens.join(" ");
        // Drive intersection from the smallest token hit list, while summing scores in original
        // token order so floating-point sums stay identical (#790).
        let min_idx = per_token
            .iter()
            .enumerate()
            .min_by_key(|(_, m)| m.docs.len())
            .map(|(i, _)| i)
            .unwrap_or(0);
        let mut scored: Vec<(u32, f32)> = Vec::new();
        let mut nt = String::new();
        let mut alias_buf = String::new();
        // Where the rules that the query names are in `scored`, and whether it names a page too.
        let mut named_rules: Vec<usize> = Vec::new();
        let mut names_page = false;
        timer.enter(Phase::Scoring);
        for &doc in &per_token[min_idx].docs {
            let mut score = 0.0f32;
            let mut all_title = true;
            let mut ok = true;
            for m in &per_token {
                match m.get(doc) {
                    Some(h) => {
                        score += h.score;
                        all_title &= h.in_title;
                    }
                    None => {
                        ok = false;
                        break;
                    }
                }
            }
            // `accept` can read the document's text (a quoted phrase), so it goes last.
            if !ok || !accept(doc as usize) {
                continue;
            }
            let d = &self.meta.docs[doc as usize];
            crate::text::normalize_into(&d.title, &mut nt);
            let mut boost = 0.0f32;
            if nt == qn {
                boost = BOOST_EXACT_TITLE;
                if d.kind.as_ref() == "rule" {
                    if is_condition(&nt) {
                        boost += BOOST_CONDITION;
                    }
                    named_rules.push(scored.len());
                }
                names_page |= PAGE_KINDS.contains(&d.kind.as_ref());
            } else {
                let mut exact_alias = false;
                let mut prefix_alias = false;
                for a in &d.aliases {
                    crate::text::normalize_into(a, &mut alias_buf);
                    if alias_buf == qn {
                        exact_alias = true;
                        break;
                    }
                    if !qn.is_empty() && alias_buf.starts_with(&qn) {
                        prefix_alias = true;
                    }
                }
                if d.kind.as_ref() == "rule" && exact_alias {
                    // Exact named rule sections should beat a longer item title sharing the prefix.
                    boost = BOOST_RULE_ALIAS;
                } else if !qn.is_empty() && nt.starts_with(&qn) {
                    // Word-boundary title prefixes ("fire bolt") outrank mid-word compounds
                    // ("firebrand") (#792).
                    let at_boundary = nt.as_bytes().get(qn.len()) == Some(&b' ');
                    boost = if at_boundary {
                        BOOST_TITLE_WORD_PREFIX
                    } else {
                        BOOST_TITLE_MID_PREFIX
                    };
                } else if d.kind.as_ref() == "rule" && prefix_alias {
                    boost = BOOST_RULE_ALIAS_PREFIX;
                } else if all_title {
                    boost = BOOST_ALL_IN_TITLE;
                } else if exact_alias {
                    boost = BOOST_FEATURE_ALIAS;
                } else if prefix_alias {
                    boost = BOOST_FEATURE_ALIAS_PREFIX;
                }
            }
            if d.kind.as_ref() == crate::BOOK_SECTION_KIND {
                boost *= BOOK_SECTION_BOOST_SCALE;
            }
            scored.push((doc, score + boost));
        }
        if names_page {
            for at in named_rules {
                scored[at].1 -= RULE_BELOW_PAGE;
            }
        }
        timer.exit(Phase::Scoring);
        Some((scored, matcher))
    }

    /// Intersects postings for `qtokens` without computing BM25 scores or title boosts (#790).
    pub(crate) fn matching_doc_ids(
        &self,
        qtokens: &[String],
        accept: impl Fn(usize) -> bool,
    ) -> Vec<u32> {
        let last = qtokens.len() - 1;
        let n = self.meta.docs.len();
        // A document advances at most once per word, even when several of its terms
        // share a prefix. Only documents that matched every previous word can advance.
        let mut matched = vec![0usize; n];
        let mut docs = Vec::new();
        for (i, q) in qtokens.iter().enumerate() {
            let (exp, _) = self.expand(q, i == last);
            let mut any = false;
            for (ti, _) in exp {
                for p in self.postings.iter(ti) {
                    let d = p.doc as usize;
                    if d < n && matched[d] == i {
                        matched[d] += 1;
                        any = true;
                        if i == last && accept(d) {
                            docs.push(p.doc);
                        }
                    }
                }
            }
            if !any {
                break;
            }
        }
        docs
    }

    fn make_hit<T: PhaseTimer>(&self, ord: u32, score: f32, m: &Matcher, timer: &mut T) -> Hit {
        let d = &self.meta.docs[ord as usize];
        timer.enter(Phase::Materialize);
        let (id, title, kind, source) = (
            d.id.clone(),
            d.title.clone(),
            d.kind.to_string(),
            d.source.to_string(),
        );
        timer.exit(Phase::Materialize);
        let mut hit = Hit {
            ord,
            id,
            title,
            kind,
            source,
            score,
            title_matches: Vec::new(),
            snippet: Snippet::default(),
            alias: None,
        };
        self.fill_highlight(&mut hit, m, timer);
        hit
    }

    fn fill_highlight<T: PhaseTimer>(&self, hit: &mut Hit, m: &Matcher, timer: &mut T) {
        timer.enter(Phase::Snippets);
        let d = &self.meta.docs[hit.ord as usize];
        let title_matches = m.ranges(&scan(&d.title));
        let stored = self.texts.get(hit.ord as usize);
        let body = cap_text(&stored);
        let mut snippet = snippet(body, m);
        timer.exit(Phase::Snippets);
        let alias = if title_matches.is_empty() {
            matched_alias(&d.aliases, m)
        } else {
            None
        };
        if snippet.matches.is_empty()
            && !m.exact.is_empty()
            && title_matches.is_empty()
            && alias.is_none()
            && body.len() >= crate::build::TEXT_CAP.saturating_sub(4)
        {
            snippet = Snippet {
                text: "Match appears later in this entry.".to_owned(),
                matches: Vec::new(),
            };
        }
        hit.alias = alias;
        hit.title_matches = title_matches;
        hit.snippet = snippet;
    }
}

/// The alias the query names: the one whose words are exactly the query's, else the first that
/// holds every query word (each exact word as a word of the alias, and the last word, when the
/// reader may still be typing it, as the start of one). So `weapon training` names `Weapon
/// Training` and not `Advanced Weapon Training`, whatever their order. A query that matched
/// nothing (an empty matcher) names no alias.
fn matched_alias(aliases: &[String], m: &Matcher) -> Option<String> {
    if m.exact.is_empty() {
        return None;
    }
    let words_of =
        |alias: &String| -> Vec<String> { scan(alias).into_iter().map(|t| t.norm).collect() };
    let holds_all = |words: &[String]| {
        m.exact.iter().all(|q| {
            words
                .iter()
                .any(|w| w == q || (m.prefix.contains(q) && w.starts_with(q.as_str())))
        })
    };
    aliases
        .iter()
        .find(|alias| words_of(alias) == m.exact)
        .or_else(|| aliases.iter().find(|alias| holds_all(&words_of(alias))))
        .cloned()
}

fn result_limit(query: &Query) -> usize {
    if query.limit == 0 {
        DEFAULT_LIMIT
    } else {
        query.limit
    }
}

fn empty_matcher() -> Matcher {
    Matcher {
        exact: Vec::new(),
        prefix: Vec::new(),
        forms: Vec::new(),
    }
}

/// Parses `text` into normalized query tokens and any `"quoted phrases"` of 2+ tokens (#793).
fn parse_query_text(text: &str) -> (Vec<String>, Vec<Vec<String>>) {
    let mut tokens = Vec::new();
    let mut phrases = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find('"') {
        for t in scan(&rest[..open]) {
            tokens.push(t.norm);
        }
        let after_open = &rest[open + 1..];
        let Some(close) = after_open.find('"') else {
            for t in scan(after_open) {
                tokens.push(t.norm);
            }
            return (tokens, phrases);
        };
        let mut phrase = Vec::new();
        for t in scan(&after_open[..close]) {
            tokens.push(t.norm.clone());
            phrase.push(t.norm);
        }
        if phrase.len() >= 2 {
            phrases.push(phrase);
        }
        rest = &after_open[close + 1..];
    }
    for t in scan(rest) {
        tokens.push(t.norm);
    }
    (tokens, phrases)
}

fn contains_phrase(haystack: &str, phrase: &[String]) -> bool {
    if haystack.is_empty() || phrase.is_empty() {
        return false;
    }
    // `live[i]`: the first `i + 1` words of the phrase end at the current word.
    let last = phrase.len() - 1;
    let mut live = vec![false; phrase.len()];
    any_word(haystack, |word, _, _| {
        for i in (0..=last).rev() {
            live[i] = (i == 0 || live[i - 1]) && word == phrase[i];
        }
        live[last]
    })
}

fn phrase_proximity_bonus(text: &str, qtokens: &[String]) -> f32 {
    if text.is_empty() || qtokens.len() < 2 {
        return 0.0;
    }
    let last = qtokens.len() - 1;
    // `live[i]`: the first `i + 1` query words end at the current word, adjacent and in order.
    let mut live = vec![false; qtokens.len()];
    let mut positions: Vec<(usize, usize)> = Vec::new();
    let mut pos = 0;
    let adjacent = any_word(text, |word, _, _| {
        for (i, q) in qtokens.iter().enumerate().rev() {
            let hit = word == q || (i == last && word.starts_with(q.as_str()));
            live[i] = hit && (i == 0 || live[i - 1]);
            if hit {
                positions.push((pos, i));
            }
        }
        pos += 1;
        live[last]
    });
    if adjacent {
        return BOOST_PHRASE;
    }
    // Tightest span covering all query tokens.
    if positions.len() < qtokens.len() {
        return 0.0;
    }
    let mut counts = vec![0usize; qtokens.len()];
    let mut covered = 0usize;
    let mut best_span = usize::MAX;
    let mut l = 0usize;
    for r in 0..positions.len() {
        let qi = positions[r].1;
        if counts[qi] == 0 {
            covered += 1;
        }
        counts[qi] += 1;
        while covered == qtokens.len() {
            let span = positions[r].0 - positions[l].0 + 1;
            if span < best_span {
                best_span = span;
            }
            let lqi = positions[l].1;
            counts[lqi] -= 1;
            if counts[lqi] == 0 {
                covered -= 1;
            }
            l += 1;
        }
    }
    if best_span == usize::MAX {
        0.0
    } else {
        let extra = best_span.saturating_sub(qtokens.len());
        25.0 / (1.0 + extra as f32)
    }
}

/// Other forms of a query word that the index may hold instead: the plural and the possessive, whose
/// apostrophe the index drops (`mage` for Mage's Disjunction), the singular, and the base form of a
/// verb (`grappling` for `grapple`).
fn word_forms(q: &str) -> Vec<String> {
    let mut forms = Vec::new();
    if q.len() < 3 || !q.bytes().all(|b| b.is_ascii_alphabetic()) {
        return forms;
    }
    // `ss` is not a plural, and a word that ends in a hiss takes `es`.
    let hisses = |w: &str| ["s", "x", "z", "ch", "sh"].iter().any(|e| w.ends_with(e));
    if !q.ends_with('s') {
        forms.push(format!("{q}s"));
        if let Some(stem) = q.strip_suffix('y') {
            forms.push(format!("{stem}ies"));
        }
    }
    if hisses(q) && (!q.ends_with('s') || q.ends_with("ss")) {
        forms.push(format!("{q}es"));
    }
    if q.len() < 4 {
        return forms;
    }
    if !q.ends_with("ss")
        && let Some(one) = q.strip_suffix('s')
    {
        forms.push(one.to_owned());
        if let Some(stem) = one.strip_suffix("ie") {
            forms.push(format!("{stem}y"));
        } else if let Some(stem) = one.strip_suffix('e')
            && (hisses(stem) || stem.ends_with('o'))
        {
            forms.push(stem.to_owned());
        }
    }
    if q.ends_with("ed") && q.len() > 4 {
        let s = &q[..q.len() - 2];
        forms.push(s.to_owned());
        forms.push(format!("{s}e"));
        if s.len() >= 2 && s.as_bytes()[s.len() - 1] == s.as_bytes()[s.len() - 2] {
            forms.push(s[..s.len() - 1].to_owned());
        }
    }
    if q.ends_with("ing") && q.len() > 5 {
        let s = &q[..q.len() - 3];
        forms.push(s.to_owned());
        forms.push(format!("{s}e"));
        if s.len() >= 2 && s.as_bytes()[s.len() - 1] == s.as_bytes()[s.len() - 2] {
            forms.push(s[..s.len() - 1].to_owned());
        }
    }
    forms
}

fn expand_abbreviation(q: &str) -> Option<&'static [&'static str]> {
    match q {
        "ac" => Some(&["armor", "class"]),
        "aoo" => Some(&["attack", "of", "opportunity"]),
        "cmb" => Some(&["combat", "maneuver", "bonus"]),
        "cmd" => Some(&["combat", "maneuver", "defense"]),
        "dr" => Some(&["damage", "reduction"]),
        "sr" => Some(&["spell", "resistance"]),
        "twf" => Some(&["two", "weapon", "fighting"]),
        "itwf" => Some(&["improved", "two", "weapon", "fighting"]),
        "gtwf" => Some(&["greater", "two", "weapon", "fighting"]),
        "clw" => Some(&["cure", "light", "wounds"]),
        "cmw" => Some(&["cure", "moderate", "wounds"]),
        "csw" => Some(&["cure", "serious", "wounds"]),
        "ccw" => Some(&["cure", "critical", "wounds"]),
        "bab" => Some(&["base", "attack", "bonus"]),
        _ => None,
    }
}

/// The words of a query with every known abbreviation written out. `None` when it has none.
fn written_out(words: &[String]) -> Option<Vec<String>> {
    if !words.iter().any(|word| expand_abbreviation(word).is_some()) {
        return None;
    }
    let mut out = Vec::new();
    for word in words {
        match expand_abbreviation(word) {
            Some(long) => out.extend(long.iter().map(|w| (*w).to_owned())),
            None => out.push(word.clone()),
        }
    }
    Some(out)
}

fn split_compound<'a>(terms: &[String], q: &'a str) -> Option<(&'a str, &'a str)> {
    if !q.is_ascii() || q.len() < 6 {
        return None;
    }
    for k in 3..=q.len() - 3 {
        let (left, right) = (&q[..k], &q[k..]);
        if terms.binary_search_by(|t| t.as_str().cmp(left)).is_ok()
            && terms.binary_search_by(|t| t.as_str().cmp(right)).is_ok()
        {
            return Some((left, right));
        }
    }
    None
}

/// Adds the documents that another name of the query found: an abbreviation written out, or a
/// title lookup. They rank below the same kind of match on the words as typed.
fn merge_other_scores(base: &mut Vec<(u32, f32)>, extra: Vec<(u32, f32)>) {
    let mut map: std::collections::HashMap<u32, usize> =
        base.iter().enumerate().map(|(i, &(d, _))| (d, i)).collect();
    for (doc, score) in extra {
        let scaled = score * OTHER_NAME_SCALE;
        if let Some(&idx) = map.get(&doc) {
            if scaled > base[idx].1 {
                base[idx].1 = scaled;
            }
        } else {
            map.insert(doc, base.len());
            base.push((doc, scaled));
        }
    }
}

/// The runtime tie-break keys of a ranked index, both indexed by document ordinal and both
/// empty until the caller sets them.
#[derive(Clone, Copy)]
struct Tiebreaks<'a> {
    ranks: &'a [u8],
    recency: &'a [u32],
}

/// Final result order: score, then source rank, then printing recency (newest first, undated
/// last), then title, then id. The source rank and the recency only separate exactly equal
/// scores. A document without a rank counts as neutral, one without a recency as undated.
fn sort_scored(
    scored: &mut Vec<(u32, f32)>,
    docs: &[crate::store::DocMeta],
    keys: Tiebreaks<'_>,
    limit: usize,
) {
    let Tiebreaks { ranks, recency } = keys;
    let newest = |ord: u32| recency.get(ord as usize).copied().unwrap_or(0);
    let rank = |ord: u32| {
        ranks
            .get(ord as usize)
            .copied()
            .unwrap_or(crate::NEUTRAL_SOURCE_RANK)
    };
    let bucket = |s: f32| (s * 2.0).round() as i64;
    let order = |a: &(u32, f32), b: &(u32, f32)| {
        let (da, db) = (&docs[a.0 as usize], &docs[b.0 as usize]);
        bucket(b.1)
            .cmp(&bucket(a.1))
            .then_with(|| rank(a.0).cmp(&rank(b.0)))
            .then_with(|| newest(b.0).cmp(&newest(a.0)))
            .then_with(|| b.1.total_cmp(&a.1))
            .then_with(|| da.title.cmp(&db.title))
            .then_with(|| da.id.cmp(&db.id))
    };
    if limit < scored.len() {
        // Keep only the best `limit` rows before the final ordering pass.
        scored.select_nth_unstable_by(limit, order);
        scored.truncate(limit);
    }
    cast_iron_sort::sort_by(scored, order);
}

fn window_bounds(body: &str, anchor: usize) -> (usize, usize) {
    let mut start = body[..anchor]
        .char_indices()
        .rev()
        .nth(SNIP_BEFORE - 1)
        .map_or(0, |(i, _)| i);
    if start > 0 {
        // Snap forward to a word start, within a small slack.
        let tail = &body[start..anchor];
        if let Some((i, c)) = tail
            .char_indices()
            .take(SNIP_SNAP)
            .find(|(_, c)| c.is_whitespace())
        {
            start += i + c.len_utf8();
        }
    }
    let rest = &body[start..];
    let mut end = rest
        .char_indices()
        .nth(SNIP_LEN)
        .map_or(body.len(), |(i, _)| start + i);
    if end < body.len() {
        let head = &body[start..end];
        if let Some((i, _)) = head
            .char_indices()
            .rev()
            .take(SNIP_SNAP)
            .find(|(_, c)| c.is_whitespace())
            && start + i > start
        {
            end = start + i;
        }
    }
    (start, end)
}

/// The row of table text that holds `at`, as its byte range. The compiler writes a table with one
/// row per line and ` | ` between the cells. `None` outside a table.
fn table_row(body: &str, at: usize) -> Option<(usize, usize)> {
    let start = body[..at].rfind('\n').map_or(0, |i| i + 1);
    let end = body[at..].find('\n').map_or(body.len(), |i| at + i);
    body[start..end].contains(" | ").then_some((start, end))
}

fn snippet(body: &str, m: &Matcher) -> Snippet {
    let mut matched = Vec::new();
    // One query word fixes the window at its first match. Only a multi-word
    // query needs the rest of the body to choose between competing windows.
    let mut window = None;
    // A title lookup can supply forms even if the full query found no terms.
    if !m.exact.is_empty() || !m.prefix.is_empty() || !m.forms.is_empty() {
        any_word(body, |word, start, end| {
            if window.is_some_and(|(_, stop)| start >= stop) {
                return true;
            }
            if let Some(qi) = m.token_index(word) {
                if m.exact.len() <= 1 && matched.is_empty() {
                    window = Some(window_bounds(body, start));
                }
                matched.push((start, end, qi));
            }
            false
        });
    }
    let mut anchor = matched.first().map_or(0, |m| m.0);
    let (mut start, mut end) = if m.exact.len() <= 1 || matched.is_empty() {
        window.unwrap_or_else(|| window_bounds(body, anchor))
    } else {
        // Pick the 200-char window covering the most distinct query tokens, breaking ties by
        // tightest span and then earliest offset (#792).
        let mut best_key: Option<(usize, std::cmp::Reverse<usize>, std::cmp::Reverse<usize>)> =
            None;
        let mut best_bounds = window_bounds(body, anchor);
        let mut seen = vec![0u32; m.exact.len()];
        let mut stamp = 0u32;
        for (i, &(first_start, _, _)) in matched.iter().enumerate() {
            let (win_start, win_end) = window_bounds(body, first_start);
            stamp += 1;
            let mut distinct = 0usize;
            let mut last_end = first_start;
            for &(ms, me, qi) in &matched[i..] {
                if ms >= win_end {
                    break;
                }
                if me <= win_end {
                    last_end = me;
                    if seen[qi] != stamp {
                        seen[qi] = stamp;
                        distinct += 1;
                    }
                }
            }
            let span = last_end.saturating_sub(first_start);
            let key = (
                distinct,
                std::cmp::Reverse(span),
                std::cmp::Reverse(win_start),
            );
            if best_key.is_none_or(|b| key > b) {
                best_key = Some(key);
                best_bounds = (win_start, win_end);
                anchor = first_start;
            }
        }
        best_bounds
    };
    // A match in a table shows one row: the rows around it are numbers with no header (#974). The
    // window can start in a row that holds one query word while a later row holds them all.
    let words_in = |from: usize, to: usize| {
        let mut words: Vec<usize> = matched
            .iter()
            .filter(|hit| hit.0 >= from && hit.1 <= to)
            .map(|hit| hit.2)
            .collect();
        cast_iron_sort::sort(&mut words);
        words.dedup();
        words
    };
    if !matched.is_empty()
        && table_row(body, anchor).is_some()
        && let Some((row_start, row_end)) = matched
            .iter()
            .filter(|hit| hit.0 >= start && hit.1 <= end)
            .filter_map(|hit| table_row(body, hit.0))
            .max_by_key(|&(a, b)| (words_in(a, b.min(end)).len(), std::cmp::Reverse(a)))
    {
        // Prose of the window that holds a query word the row lacks keeps the full window.
        let row = words_in(row_start, row_end.min(end));
        let prose_adds = matched.iter().any(|hit| {
            hit.0 >= start
                && hit.1 <= end
                && !row.contains(&hit.2)
                && table_row(body, hit.0).is_none()
        });
        if !prose_adds {
            start = start.max(row_start);
            end = end.min(row_end);
        }
    }
    // The cell separator of the stored text reads as the app's own `·`, one byte longer.
    let bars = |at: usize| body[start..at].matches('|').count();
    let (pre, post) = (
        if start > 0 { "…" } else { "" },
        if end < body.len() { "…" } else { "" },
    );
    let shift = pre.len();
    let matches = matched
        .into_iter()
        .filter(|&(a, b, _)| a >= start && b <= end)
        .map(|(a, b, _)| {
            let shift = shift + bars(a);
            (a - start + shift, b - start + shift)
        })
        .collect();
    Snippet {
        text: format!("{pre}{}{post}", body[start..end].replace('|', "·")),
        matches,
    }
}

#[cfg(test)]
mod word_walk_tests {
    //! The walks over a text's words against the plain form that collects them first.
    use super::*;

    fn plain_contains(text: &str, phrase: &[String]) -> bool {
        let words: Vec<String> = scan(text).into_iter().map(|t| t.norm).collect();
        !phrase.is_empty() && words.windows(phrase.len()).any(|w| w == phrase)
    }

    fn plain_bonus(text: &str, query: &[String]) -> f32 {
        let words = scan(text);
        let last = query.len() - 1;
        let is =
            |word: &str, i: usize| word == query[i] || (i == last && word.starts_with(&query[i]));
        let adjacent = words
            .windows(query.len())
            .any(|w| w.iter().enumerate().all(|(i, t)| is(&t.norm, i)));
        if adjacent {
            return BOOST_PHRASE;
        }
        // The shortest run of words that holds every query word, tried from every start.
        let holds = |run: &[Tok]| (0..query.len()).all(|i| run.iter().any(|t| is(&t.norm, i)));
        let span = (1..=words.len()).find(|&len| words.windows(len).any(holds));
        span.map_or(0.0, |span| {
            25.0 / (1.0 + span.saturating_sub(query.len()) as f32)
        })
    }

    #[test]
    fn a_word_has_the_forms_that_names_use() {
        let forms = |q: &str| word_forms(q).join(" ");
        assert_eq!(forms("mage"), "mages");
        assert_eq!(forms("cat"), "cats");
        assert_eq!(forms("witch"), "witchs witches");
        assert_eq!(forms("ability"), "abilitys abilities");
        assert_eq!(forms("blades"), "blade");
        assert_eq!(forms("runes"), "rune");
        assert_eq!(forms("abilities"), "abilitie ability");
        assert_eq!(forms("zombies"), "zombie zomby");
        assert_eq!(forms("torches"), "torche torch");
        assert_eq!(forms("potatoes"), "potatoe potato");
        assert_eq!(forms("cross"), "crosses");
        assert_eq!(forms("ac"), "");
        assert_eq!(forms("10th"), "");
    }

    #[test]
    fn a_walk_over_the_words_answers_as_the_collected_words_do() {
        // Every text and query of a small alphabet, so repeats, overlaps ("a a b" in "a a a b")
        // and words that match two query words ("ab" for "ab" and for the prefix "a") all occur.
        let alphabet = ["a", "ab", "É'b", "c"];
        let texts = |len: u32| {
            (0..alphabet.len().pow(len)).map(move |mut n| {
                let mut words = Vec::new();
                for _ in 0..len {
                    words.push(alphabet[n % alphabet.len()]);
                    n /= alphabet.len();
                }
                words.join(", ")
            })
        };
        let queries: Vec<Vec<String>> = (1..=3)
            .flat_map(texts)
            .map(|q| crate::tokenize(&q))
            .collect();
        for text in (0..=5).flat_map(texts) {
            for query in &queries {
                assert_eq!(
                    contains_phrase(&text, query),
                    plain_contains(&text, query),
                    "{query:?} in {text:?}"
                );
                if query.len() > 1 {
                    assert_eq!(
                        phrase_proximity_bonus(&text, query),
                        plain_bonus(&text, query),
                        "{query:?} near in {text:?}"
                    );
                }
            }
        }
    }
}
