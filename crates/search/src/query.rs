use crate::build::cap_text;
use crate::excerpts::{MAX_QUERY_WORDS, QueryWords};
use crate::lookups::{TitleLookup, is_condition, title_lookups};
use crate::text::{Tok, scan};
use crate::{DocView, FilterCounts, Filters, Hit, Query, SearchIndex, Snippet, normalize};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::Arc;

const DEFAULT_LIMIT: usize = 50;
const MAX_PREFIX_TERMS: usize = 512;
const PREFIX_WEIGHT: f32 = 0.5;
const W_TITLE: f32 = 5.0;
const W_ALIAS: f32 = 3.0;
const W_TEXT: f32 = 1.0;
const K1: f32 = 1.2;
const B: f32 = 0.75;

const BOOST_EXACT_TITLE: f32 = 1000.0;
/// The rule entry of a condition stands above another entry with the same title, such as the
/// paladin mercy that ends it (#975).
const BOOST_CONDITION: f32 = 50.0;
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
const INFLECTION_WEIGHT: f32 = 0.7;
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

#[derive(Clone, Copy, Default)]
struct TokHit {
    score: f32,
    in_title: bool,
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
    /// Inflection stems `(stem, query_token_index)` for highlighting (#793).
    stems: Vec<(String, usize)>,
}

impl Matcher {
    fn is_match(&self, t: &str) -> bool {
        self.exact.iter().any(|q| q == t)
            || self.prefix.iter().any(|p| t.starts_with(p.as_str()))
            || self.stems.iter().any(|(s, _)| s == t)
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
                self.stems
                    .iter()
                    .find_map(|(s, idx)| (s == t).then_some(*idx))
            })
    }

    /// Marks the words of the other names that the query was looked up by.
    fn mark_lookups(&mut self, lookups: &[TitleLookup]) {
        for word in lookups.iter().flat_map(|lookup| &lookup.words) {
            if !self.is_match(word) {
                self.stems.push((word.clone(), 0));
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
    pub kind: Arc<str>,
    pub source: Arc<str>,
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
            kind: self.kind.to_string(),
            source: self.source.to_string(),
            score: self.score,
            title_matches: Vec::new(),
            snippet: Snippet::default(),
            alias: None,
        }
    }
}

/// Document ordinals with their scores.
type Scored = Vec<(u32, f32)>;

/// Reusable query pattern for [`SearchIndex::materialize_hit`].
#[derive(Clone, Debug)]
pub struct Highlighter {
    matcher: Matcher,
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

    /// (term index, weight) pairs for one query token.
    fn expand(&self, q: &str, allow_prefix_always: bool) -> (Vec<(usize, f32)>, bool) {
        let terms = &self.postings.terms;
        let mut out = Vec::new();
        let exact = terms.binary_search_by(|t| t.as_str().cmp(q)).ok();
        if let Some(i) = exact {
            out.push((i, 1.0));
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
            out.extend(found.into_iter().map(|i| (i, PREFIX_WEIGHT)));
        }
        // Query-time morphological fallback (#793): preserves exact/prefix priority while
        // recovering singular/base forms ("grappling" -> "grapple", "spells" -> "spell").
        for stem in inflection_stems(q) {
            if let Ok(i) = terms.binary_search_by(|t| t.as_str().cmp(stem.as_str()))
                && !out.iter().any(|&(existing, _)| existing == i)
            {
                out.push((i, INFLECTION_WEIGHT));
            }
        }
        (out, use_prefix)
    }

    fn token_hits<T: PhaseTimer>(&self, expansion: &[(usize, f32)], timer: &mut T) -> TokenHits {
        let n = self.meta.docs.len() as f32;
        let m = &self.meta;
        let avg = |a: f32| a.max(1.0);
        let idf_of = |df: f32| (1.0 + (n - df + 0.5) / (df + 0.5)).ln();
        // A prefix such as "fire" expands to completions such as "firewood". Scoring each
        // completion with its own IDF lets the rarest completion win, which is noise. All
        // completions share the IDF of the set of documents that the prefix matches, computed in
        // one pass over the postings without decoding any term twice (#790).
        let mut map = TokenHits::new(m.docs.len());
        let mut prefix_docs: Vec<u32> = Vec::new();
        let mut prefix_scores: Vec<f32> = Vec::new();
        let mut has_prefix = false;
        for &(ti, weight) in expansion {
            let is_inflection = weight == INFLECTION_WEIGHT;
            let is_prefix = weight < 1.0;
            if is_prefix && !has_prefix {
                has_prefix = true;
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
                if is_inflection && map.get(p.doc).is_some() {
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
                let s = part(p.tf_title, d.len_title, m.avg_title, W_TITLE)
                    + part(p.tf_alias, d.len_alias, m.avg_alias, W_ALIAS)
                    + part(p.tf_text, d.len_text, m.avg_text, W_TEXT);
                if is_prefix {
                    let slot = &mut prefix_scores[p.doc as usize];
                    if *slot == 0.0 && s == 0.0 {
                        // Still track unique doc for prefix_idf even if s == 0.
                        prefix_docs.push(p.doc);
                    } else if *slot == 0.0 {
                        prefix_docs.push(p.doc);
                    }
                    *slot += s * weight;
                    map.entry(p.doc).in_title |= p.tf_title > 0;
                } else {
                    let e = map.entry(p.doc);
                    e.score += s * exact_idf * weight;
                    e.in_title |= p.tf_title > 0;
                }
                timer.exit(Phase::Scoring);
                timer.enter(Phase::Lookup);
            }
            timer.exit(Phase::Lookup);
        }
        if has_prefix {
            // Deduplicate prefix_docs using a dense bit/bool check only if needed; prefix_docs
            // may have duplicates across multiple prefix terms, so sort/dedup or count via map.
            // Actually `map.docs` holds every doc touched by prefix (plus exact if any).
            // Use a fast seen check over prefix_docs to compute exact unique count!
            let mut seen = vec![false; m.docs.len()];
            let mut unique_count = 0u32;
            for &doc in &prefix_docs {
                if !seen[doc as usize] {
                    seen[doc as usize] = true;
                    unique_count += 1;
                }
            }
            let prefix_idf = idf_of(unique_count as f32);
            for &doc in &prefix_docs {
                if seen[doc as usize] {
                    seen[doc as usize] = false;
                    let raw = prefix_scores[doc as usize];
                    if raw != 0.0 {
                        map.entry(doc).score += raw * prefix_idf;
                    }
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

    fn doc_matches_phrases(&self, ord: usize, phrases: &Phrases<'_>) -> bool {
        let d = &self.meta.docs[ord];
        phrases.0.iter().all(|phrase| {
            let mut words = phrase.borrow_mut();
            let held = |name: &str| phrase_in(words.len(), |each| words.walk_text(name, each));
            held(&d.title)
                || d.aliases.iter().any(|alias| held(alias))
                || phrase_in(words.len(), |each| self.texts.walk(ord, &mut words, each))
        })
    }

    /// The quoted phrases of a query, ready to be looked for in many documents.
    fn phrases<'q>(&self, phrases: &'q [Vec<String>]) -> Phrases<'q> {
        let words = |phrase: &'q [String]| RefCell::new(self.texts.words_of(phrase, false));
        // A phrase of more words than one walk can follow is looked for in parts.
        let parts = phrases
            .iter()
            .flat_map(|words| words.chunks(MAX_QUERY_WORDS));
        Phrases(parts.map(words).collect())
    }

    /// [`SearchIndex::filter_counts_eligible`] over a mask that the caller built once for its
    /// selection. The mask is read, not rebuilt.
    pub fn filter_counts_masked(
        &self,
        text: &str,
        filters: &Filters,
        mask: &crate::EligibleMask,
    ) -> FilterCounts {
        let n = self.meta.docs.len();

        // Nothing is filtered: the precomputed library totals are the answer.
        if filters.is_empty() && text.trim().is_empty() && mask.len() == n && mask.allows_all() {
            return self.doc_lists().totals.clone();
        }

        let (raw_tokens, quoted) = parse_query_text(text);
        let phrases = self.phrases(&quoted);
        let qtokens = self.resolve_tokens(raw_tokens);
        let base: Vec<u32> = if qtokens.is_empty() {
            (0..n)
                .filter(|&i| mask.allows(i))
                .map(|i| i as u32)
                .collect()
        } else {
            let mut docs = self.matching_doc_ids(&qtokens, |doc| {
                mask.allows(doc) && self.doc_matches_phrases(doc, &phrases)
            });
            if quoted.is_empty()
                && qtokens.len() == 1
                && let Some(abbr) = expand_abbreviation(&qtokens[0])
            {
                let abbr_tokens: Vec<String> = abbr.iter().map(|s| (*s).to_owned()).collect();
                let extra = self.matching_doc_ids(&abbr_tokens, |doc| mask.allows(doc));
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
        };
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
        for (field, values) in lists
            .facets
            .iter()
            .filter(|(f, _)| *f != crate::ORDER_FACET)
        {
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

    /// One search over several document sets that do not overlap, such as the entries of the active
    /// books, those of the other books, and the book sections. Each set gets the list that
    /// [`SearchIndex::search_summaries_masked_ranked`] gives for its mask and ranks, and the words
    /// are looked up and scored once.
    pub fn search_summaries_split(
        &self,
        query: &Query,
        sets: &[(&crate::EligibleMask, &[u8])],
    ) -> Vec<Vec<HitSummary>> {
        let ranks: Vec<&[u8]> = sets.iter().map(|(_, ranks)| *ranks).collect();
        let set_of = |ord: usize| sets.iter().position(|(mask, _)| mask.allows(ord));
        let limit = result_limit(query);
        let Some((ranked, _)) = self.ranked_sets(query, &set_of, &mut NoTimer, limit, &ranks)
        else {
            return vec![Vec::new(); sets.len()];
        };
        ranked.into_iter().map(|set| self.summaries(set)).collect()
    }

    /// The source rank of each document, which breaks a tie between equal scores.
    pub fn source_ranks(&self) -> &[u8] {
        &self.doc_ranks
    }

    fn summaries(&self, ranked: Vec<(u32, f32)>) -> Vec<HitSummary> {
        ranked
            .into_iter()
            .map(|(ord, score)| self.summary(ord, score))
            .collect()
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
        self.summaries(ranked)
    }

    /// Builds a highlighted snippet from caller-supplied text (e.g. full rule body when a match
    /// fell past the 6 KB stored text cap) (#792).
    pub fn snippet_for(&self, highlighter: &Highlighter, text: &str) -> Snippet {
        snippet(text, &highlighter.matcher)
    }

    /// Builds the reusable highlighter for materializing summary hits.
    pub fn highlighter(&self, query: &Query) -> Highlighter {
        let (raw_tokens, _) = parse_query_text(&query.text);
        let qtokens = self.resolve_tokens(raw_tokens);
        let mut matcher = self.matcher(&qtokens).unwrap_or_else(empty_matcher);
        if qtokens.len() == 1
            && let Some(abbr) = expand_abbreviation(&qtokens[0])
        {
            for &word in abbr {
                if !matcher.exact.iter().any(|e| e == word) {
                    matcher.exact.push(word.to_owned());
                }
            }
        }
        matcher.mark_lookups(&title_lookups(&query.text));
        Highlighter { matcher }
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
        let set_of = |ord: usize| accept(ord).then_some(0);
        let (mut sets, matcher) = self.ranked_sets(query, &set_of, timer, limit, &[ranks])?;
        Some((sets.pop().unwrap_or_default(), matcher))
    }

    /// Ranks the matching documents of each set by itself: `set_of` names the set of a document, as
    /// a position in `ranks`, or none to leave the document out.
    fn ranked_sets<T: PhaseTimer>(
        &self,
        query: &Query,
        set_of: &dyn Fn(usize) -> Option<usize>,
        timer: &mut T,
        limit: usize,
        ranks: &[&[u8]],
    ) -> Option<(Vec<Scored>, Matcher)> {
        let accept = |ord: usize| set_of(ord).is_some();
        let into_sets = |found: Scored| {
            let mut sets = vec![Vec::new(); ranks.len()];
            if let [only] = sets.as_mut_slice() {
                *only = found;
                return sets;
            }
            for hit in found {
                if let Some(set) = set_of(hit.0 as usize) {
                    sets[set].push(hit);
                }
            }
            sets
        };
        timer.enter(Phase::Tokenize);
        let (raw_tokens, quoted) = parse_query_text(&query.text);
        let phrases = self.phrases(&quoted);
        let qtokens = self.resolve_tokens(raw_tokens);
        timer.exit(Phase::Tokenize);
        if qtokens.is_empty() {
            if query.filters.is_empty() {
                return Some((into_sets(Vec::new()), empty_matcher()));
            }
            timer.enter(Phase::Scoring);
            let found = (0..self.meta.docs.len())
                .filter(|&i| accept(i) && self.passes(i, &query.filters))
                .map(|i| (i as u32, 0.0))
                .collect();
            let mut sets = into_sets(found);
            timer.exit(Phase::Scoring);
            timer.enter(Phase::Sort);
            for (set, ranks) in sets.iter_mut().zip(ranks) {
                self.sort_by_title(set, ranks);
                set.truncate(limit);
            }
            timer.exit(Phase::Sort);
            return Some((sets, empty_matcher()));
        }

        let accept_doc = &|doc: usize| {
            accept(doc)
                && self.passes(doc, &query.filters)
                && self.doc_matches_phrases(doc, &phrases)
        };
        let base = self.score_query(&qtokens, quoted.is_empty(), accept_doc, timer);
        let lookups = title_lookups(&query.text);
        let (scored, matcher) = if lookups.is_empty() {
            base?
        } else {
            let (mut scored, mut matcher) = base.unwrap_or_else(|| (Vec::new(), empty_matcher()));
            for lookup in &lookups {
                let accept_name = |doc: usize| accept_doc(doc) && lookup.fits(&self.meta.docs[doc]);
                if let Some((named, _)) = self.score_docs(&lookup.words, &accept_name, timer) {
                    merge_other_scores(&mut scored, named);
                }
            }
            matcher.mark_lookups(&lookups);
            (scored, matcher)
        };
        let mut sets = into_sets(scored);
        for (scored, ranks) in sets.iter_mut().zip(ranks) {
            // Top-K proximity reranking for multi-word queries (#793): adjacent occurrences in
            // stored text rank above scattered matches without bumping `INDEX_FORMAT_VERSION`.
            if qtokens.len() >= 2 && scored.len() > 1 {
                timer.enter(Phase::Scoring);
                let top_k = PROXIMITY_TOP_K.min(scored.len());
                if top_k < scored.len() {
                    scored.select_nth_unstable_by(top_k, |a, b| b.1.total_cmp(&a.1));
                }
                let mut words = self.texts.words_of(&qtokens, true);
                let near = words.len();
                for (ord, score) in scored[..top_k].iter_mut() {
                    *score += proximity_bonus(near, |each| {
                        self.texts.walk(*ord as usize, &mut words, each);
                    });
                }
                timer.exit(Phase::Scoring);
            }
            timer.enter(Phase::Sort);
            sort_scored(
                scored,
                &self.meta.docs,
                Tiebreaks {
                    ranks,
                    recency: &self.doc_recency,
                },
                limit,
            );
            timer.exit(Phase::Sort);
        }
        Some((sets, matcher))
    }

    /// The order of a list without a query. Equal titles order like equal scores do: product line,
    /// then the newest printing, then id, so a filtered list agrees with ranked results and with
    /// list folds.
    fn sort_by_title(&self, found: &mut [(u32, f32)], ranks: &[u8]) {
        cast_iron_sort::sort_by_cached_key(found, |&(ord, _)| {
            let i = ord as usize;
            (
                normalize(&self.meta.docs[i].title),
                ranks.get(i).copied().unwrap_or(crate::NEUTRAL_SOURCE_RANK),
                std::cmp::Reverse(self.doc_recency.get(i).copied().unwrap_or(0)),
                self.meta.docs[i].id.as_str(),
            )
        });
    }

    /// The documents that hold every query word, and for a known abbreviation those that hold the
    /// words it stands for. `None` when a word matches no term at all.
    fn score_query<T: PhaseTimer>(
        &self,
        qtokens: &[String],
        abbreviates: bool,
        accept: &dyn Fn(usize) -> bool,
        timer: &mut T,
    ) -> Option<(Vec<(u32, f32)>, Matcher)> {
        let base = self.score_docs(qtokens, accept, timer);
        let Some(abbr) = qtokens
            .first()
            .filter(|_| abbreviates && qtokens.len() == 1)
            .and_then(|q| expand_abbreviation(q))
        else {
            return base;
        };
        let words: Vec<String> = abbr.iter().map(|s| (*s).to_owned()).collect();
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
        for word in words {
            if !matcher.exact.contains(&word) {
                matcher.exact.push(word);
            }
        }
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
            kind: d.kind.clone(),
            source: d.source.clone(),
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
            for stem in inflection_stems(q) {
                if self
                    .postings
                    .terms
                    .binary_search_by(|t| t.as_str().cmp(stem.as_str()))
                    .is_ok()
                {
                    matcher.stems.push((stem, i));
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
        self.score_docs(words, &accept, &mut NoTimer)
            .map(|(scored, _)| scored)
    }

    /// Scores every document that holds all query tokens and that `accept` allows. `None` when a
    /// token matches no term at all.
    fn score_docs<T: PhaseTimer>(
        &self,
        qtokens: &[String],
        accept: &dyn Fn(usize) -> bool,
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
            for stem in inflection_stems(q) {
                if self
                    .postings
                    .terms
                    .binary_search_by(|t| t.as_str().cmp(stem.as_str()))
                    .is_ok()
                {
                    matcher.stems.push((stem, i));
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
            // Most titles start with another letter than the query and need no closer look.
            if may_start_with(&d.title, &qn) {
                crate::text::normalize_into(&d.title, &mut nt);
            } else {
                nt.clear();
            }
            let mut boost = 0.0f32;
            if nt == qn {
                boost = BOOST_EXACT_TITLE;
                if d.kind.as_ref() == "rule" && is_condition(&nt) {
                    boost += BOOST_CONDITION;
                }
            } else {
                let mut exact_alias = false;
                let mut prefix_alias = false;
                for a in d.aliases.iter().filter(|a| may_start_with(a, &qn)) {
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
        let mut sets: Vec<Vec<u32>> = Vec::with_capacity(qtokens.len());
        let mut seen = vec![0u32; n];
        let mut stamp = 0u32;
        for (i, q) in qtokens.iter().enumerate() {
            let (exp, _) = self.expand(q, i == last);
            if exp.is_empty() {
                return Vec::new();
            }
            stamp += 1;
            let mut docs = Vec::new();
            for (ti, _) in exp {
                for p in self.postings.iter(ti) {
                    let d = p.doc as usize;
                    if d < n && seen[d] != stamp {
                        seen[d] = stamp;
                        docs.push(p.doc);
                    }
                }
            }
            if docs.is_empty() {
                return Vec::new();
            }
            sets.push(docs);
        }
        if sets.len() == 1 {
            return sets
                .into_iter()
                .next()
                .unwrap()
                .into_iter()
                .filter(|&d| accept(d as usize))
                .collect();
        }
        let min_idx = sets
            .iter()
            .enumerate()
            .min_by_key(|(_, s)| s.len())
            .map(|(i, _)| i)
            .unwrap_or(0);
        // Count membership across the remaining sets using `seen`.
        seen.fill(0);
        for (idx, set) in sets.iter().enumerate() {
            if idx == min_idx {
                continue;
            }
            for &d in set {
                seen[d as usize] += 1;
            }
        }
        let needed = (sets.len() - 1) as u32;
        sets[min_idx]
            .iter()
            .copied()
            .filter(|&d| seen[d as usize] == needed && accept(d as usize))
            .collect()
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

/// False when `name`, once normalized, cannot start with the normalized `query`: both begin with an
/// ASCII letter or digit, and not with the same one.
fn may_start_with(name: &str, query: &str) -> bool {
    match (name.as_bytes().first(), query.as_bytes().first()) {
        (Some(a), Some(b)) if a.is_ascii_alphanumeric() && b.is_ascii() => {
            a.to_ascii_lowercase() == *b
        }
        _ => true,
    }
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
        stems: Vec::new(),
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

/// Quoted phrases, each with what is known about the words of the stored texts.
struct Phrases<'q>(Vec<RefCell<QueryWords<'q>>>);

/// Whether the words that `walk` hands on hold all `words` of a phrase, adjacent and in order.
fn phrase_in(words: usize, walk: impl FnOnce(&mut dyn FnMut(u32) -> bool)) -> bool {
    let last = 1u32 << (words - 1);
    let mut live = 0u32;
    walk(&mut |hits| {
        live = hits & ((live << 1) | 1);
        live & last == 0
    });
    live & last != 0
}

/// The bonus for the words of a text that `walk` hands on: for each word, the query words it
/// matches as bits. `walk` stops when it is told that nothing after a word can change the answer.
fn proximity_bonus(words: usize, walk: impl FnOnce(&mut dyn FnMut(u32) -> bool)) -> f32 {
    let last = 1u32 << (words - 1);
    // Bit `i`: the first `i + 1` query words end at the current word, adjacent and in order.
    let mut live = 0u32;
    let mut positions: Vec<(usize, usize)> = Vec::new();
    let mut pos = 0;
    walk(&mut |hits| {
        live = hits & ((live << 1) | 1);
        if hits != 0 {
            for i in (0..words).rev() {
                if hits & (1 << i) != 0 {
                    positions.push((pos, i));
                }
            }
        }
        pos += 1;
        live & last == 0
    });
    if live & last != 0 {
        return BOOST_PHRASE;
    }
    // Tightest span covering all query tokens.
    if positions.len() < words {
        return 0.0;
    }
    let mut counts = vec![0usize; words];
    let mut covered = 0usize;
    let mut best_span = usize::MAX;
    let mut l = 0usize;
    for r in 0..positions.len() {
        let qi = positions[r].1;
        if counts[qi] == 0 {
            covered += 1;
        }
        counts[qi] += 1;
        while covered == words {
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
        let extra = best_span.saturating_sub(words);
        25.0 / (1.0 + extra as f32)
    }
}

fn inflection_stems(q: &str) -> Vec<String> {
    let mut stems = Vec::new();
    if q.len() < 4 || !q.is_ascii() {
        return stems;
    }
    if q.ends_with("ies") && q.len() > 4 {
        stems.push(format!("{}y", &q[..q.len() - 3]));
    } else if q.ends_with("es") && q.len() > 4 {
        stems.push(q[..q.len() - 2].to_owned());
    } else if q.ends_with('s') && !q.ends_with("ss") {
        stems.push(q[..q.len() - 1].to_owned());
    }
    if q.ends_with("ed") && q.len() > 4 {
        let s = &q[..q.len() - 2];
        stems.push(s.to_owned());
        stems.push(format!("{s}e"));
        if s.len() >= 2 && s.as_bytes()[s.len() - 1] == s.as_bytes()[s.len() - 2] {
            stems.push(s[..s.len() - 1].to_owned());
        }
    }
    if q.ends_with("ing") && q.len() > 5 {
        let s = &q[..q.len() - 3];
        stems.push(s.to_owned());
        stems.push(format!("{s}e"));
        if s.len() >= 2 && s.as_bytes()[s.len() - 1] == s.as_bytes()[s.len() - 2] {
            stems.push(s[..s.len() - 1].to_owned());
        }
    }
    stems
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
        "bab" => Some(&["base", "attack", "bonus"]),
        _ => None,
    }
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
    let matched: Vec<(usize, usize, usize)> = scan(body)
        .into_iter()
        .filter_map(|t| m.token_index(&t.norm).map(|qi| (t.start, t.end, qi)))
        .collect();
    let mut anchor = matched.first().map_or(0, |m| m.0);
    let (mut start, mut end) = if m.exact.len() <= 1 || matched.is_empty() {
        window_bounds(body, anchor)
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

    /// Every text of the test as an index stores it, and as a name that is walked directly.
    fn text_holds(text: &str, phrase: &[String]) -> bool {
        let texts = crate::excerpts::TextSection::pack(&[text.to_owned()]);
        let mut words = texts.words_of(phrase, false);
        let stored = phrase_in(phrase.len(), |each| texts.walk(0, &mut words, each));
        let name = phrase_in(phrase.len(), |each| words.walk_text(text, each));
        assert_eq!(stored, name, "{phrase:?} in {text:?}");
        stored
    }

    fn text_bonus(text: &str, query: &[String]) -> f32 {
        let texts = crate::excerpts::TextSection::pack(&[text.to_owned()]);
        let mut words = texts.words_of(query, true);
        proximity_bonus(query.len(), |each| texts.walk(0, &mut words, each))
    }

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
                    text_holds(&text, query),
                    plain_contains(&text, query),
                    "{query:?} in {text:?}"
                );
                if query.len() > 1 {
                    assert_eq!(
                        text_bonus(&text, query),
                        plain_bonus(&text, query),
                        "{query:?} near in {text:?}"
                    );
                }
            }
        }
    }
}
