//! "Did you mean": a query-time spelling correction over the words that name documents.
//!
//! Nothing here is stored. The name-term table is derived from the document metadata (titles
//! and aliases) the first time a correction is asked for, so the serialized index and
//! `INDEX_FORMAT_VERSION` do not change. Every ordering is total and breaks ties by term text,
//! so the same index and query always give the same answer.

use crate::lookups::title_lookups;
use crate::text::{for_each_word, scan, tokenize};
use crate::{DocView, Filters, SearchIndex, normalize};
use std::sync::OnceLock;

/// A query with at most this many results (entries and book sections together) is weak enough to
/// correct, provided none of them names every word of the query. Callers that already ran the
/// search compare their own total with this before asking, so a broad query costs nothing extra.
pub const CORRECTION_MAX_HITS: usize = 3;

/// Words shorter than this are never changed: one edit rewrites a short word into another one.
const MIN_WORD_LEN: usize = 4;
/// Longest query that is corrected, in words.
const MAX_WORDS: usize = 6;
/// Words that may be replaced in one query. More misspellings than this are not a typo.
const MAX_CHANGED_WORDS: usize = 3;
/// Replacement words tried per misspelled word.
const CANDIDATES_PER_WORD: usize = 3;
/// Shortest half of a word that a reader split in two (`long sword`).
const MIN_HALF_LEN: usize = 3;
/// Corrected queries that are searched, in order of total edit distance.
const MAX_COMBINATIONS: usize = 6;
/// Documents whose names one step of [`SearchIndex::warm_corrections_step`] reads.
const WARM_DOCS: usize = 2000;

/// A suggested replacement for a query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Correction {
    /// The corrected query: normalized words, with every unchanged word as the reader typed it.
    pub text: String,
    /// Total edit distance from the typed words, at least 1.
    pub distance: usize,
}

/// Every word of a title or alias, sorted, with the documents that carry it.
#[derive(Debug, Clone, Default)]
pub(crate) struct NameTerms {
    terms: Vec<String>,
    docs: Vec<Vec<u32>>,
}

/// [`NameTerms`] while it is read, one group of documents at a time.
#[derive(Debug, Default)]
pub struct CorrectionWarmer {
    next: usize,
    /// The documents that a term of the index names, by the position of the term.
    docs: Vec<Vec<u32>>,
}

impl CorrectionWarmer {
    /// Reads the names of the next `count` documents. False when none are left.
    fn read(&mut self, index: &SearchIndex, count: usize) -> bool {
        let all = &index.postings.terms;
        self.docs.resize_with(all.len(), Vec::new);
        let end = index.meta.docs.len().min(self.next + count);
        for ord in self.next..end {
            let doc = &index.meta.docs[ord];
            let ord = ord as u32;
            let names =
                std::iter::once(doc.title.as_str()).chain(doc.aliases.iter().map(String::as_str));
            for name in names {
                for_each_word(name, |word, _, _| {
                    // The index holds every word of a name, so a position stands for the word.
                    let Ok(term) = all.binary_search_by(|t| t.as_str().cmp(word)) else {
                        return;
                    };
                    if self.docs[term].last() != Some(&ord) {
                        self.docs[term].push(ord);
                    }
                });
            }
        }
        self.next = end;
        end < index.meta.docs.len()
    }

    fn finish(self, index: &SearchIndex) -> NameTerms {
        let mut names = NameTerms::default();
        for (term, docs) in self.docs.into_iter().enumerate() {
            if !docs.is_empty() {
                names.terms.push(index.postings.terms[term].clone());
                names.docs.push(docs);
            }
        }
        names
    }
}

impl NameTerms {
    /// Number of distinct name terms.
    pub(crate) fn len(&self) -> usize {
        self.terms.len()
    }
}

/// Lazily built [`NameTerms`]. Equality ignores it: it is a cache of the metadata, not state.
#[derive(Debug, Clone, Default)]
pub(crate) struct LazyNames(OnceLock<NameTerms>);

impl PartialEq for LazyNames {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// One replacement for a misspelled word.
#[derive(Debug, Clone)]
struct Candidate {
    term: usize,
    cost: usize,
    /// The term matched only through its leading letters, not as a whole word.
    prefix_only: bool,
}

impl SearchIndex {
    fn name_terms(&self) -> &NameTerms {
        self.names.0.get_or_init(|| {
            let mut warmer = CorrectionWarmer::default();
            warmer.read(self, usize::MAX);
            warmer.finish(self)
        })
    }

    /// Builds the table of name terms now instead of at the first correction, and says how many
    /// distinct terms it holds. For benchmarks.
    pub fn warm_corrections(&self) -> usize {
        self.name_terms().len()
    }

    /// Does one part of the work of [`SearchIndex::warm_corrections`], and says whether more is
    /// left. The caller pauses between the parts, so that a slow phone can answer a tap (#1151). A
    /// correction that is asked for in between builds the table itself, and the rest is left out.
    pub fn warm_corrections_step(&self, warmer: &mut CorrectionWarmer) -> bool {
        if self.names.0.get().is_some() {
            return false;
        }
        if warmer.read(self, WARM_DOCS) {
            return true;
        }
        let names = std::mem::take(warmer).finish(self);
        // Nothing else can have built it since the check above: the client has one thread.
        let _ = self.names.0.set(names);
        false
    }

    /// Offers a corrected spelling for a query that finds little.
    ///
    /// A correction is offered only when all of these hold:
    /// - the query has at most [`CORRECTION_MAX_HITS`] results among the documents that `accept`
    ///   allows and `filters` keep, and none of them names every query word (a *strong* result is
    ///   one that does, with the last word allowed to be a prefix);
    /// - at least one word of four or more letters is not the start of any name that the same
    ///   documents carry, so a word that is already right is never changed;
    /// - replacing those words with names that are within one edit (two for words of eight
    ///   letters or more; a swap of neighbours counts as one) finds a strong result.
    ///
    /// Numbers and words under four letters stay as typed. `accept` is where the caller applies
    /// its active books: a name that only turned-off books carry is never suggested. The
    /// corrected query keeps the caller's filters, so the caller runs it with its current scope.
    ///
    /// The cost is one search of the typed query plus at most a few of corrected ones. It decodes
    /// the postings of the query's words, so a caller that has the result count already should
    /// skip the call when that count exceeds [`CORRECTION_MAX_HITS`].
    pub fn suggest_correction(
        &self,
        text: &str,
        filters: &Filters,
        accept: impl Fn(DocView<'_>) -> bool,
    ) -> Option<Correction> {
        self.suggest_correction_by(text, filters, |ord| accept(self.view(ord)))
    }

    /// [`SearchIndex::suggest_correction`] over a mask that the caller built once for its
    /// selection.
    pub fn suggest_correction_masked(
        &self,
        text: &str,
        filters: &Filters,
        mask: &crate::EligibleMask,
    ) -> Option<Correction> {
        self.suggest_correction_by(text, filters, |ord| mask.allows(ord))
    }

    fn suggest_correction_by(
        &self,
        text: &str,
        filters: &Filters,
        accept: impl Fn(usize) -> bool,
    ) -> Option<Correction> {
        let words: Vec<String> = scan(text).into_iter().map(|t| t.norm).collect();
        if words.is_empty() || words.len() > MAX_WORDS {
            return None;
        }
        let allowed = |ord: u32| {
            let ord = ord as usize;
            ord < self.meta.docs.len() && accept(ord) && self.passes(ord, filters)
        };

        // A query that already has a strong result needs nothing.
        if let Some(scored) = self.matching_docs(&words, |doc| allowed(doc as u32))
            && (scored.len() > CORRECTION_MAX_HITS
                || scored
                    .iter()
                    .any(|&(doc, _)| self.names_every_word(doc, &words)))
        {
            return None;
        }
        // So does one that a title lookup found (`prone condition` finds Prone).
        if !self
            .lookup_doc_ids(&title_lookups(text), |doc| allowed(doc as u32))
            .is_empty()
        {
            return None;
        }

        let names = self.name_terms();
        let last = words.len() - 1;
        // For each word: the replacements to try, or `None` when it stays as typed.
        let mut options: Vec<Option<Vec<Candidate>>> = Vec::with_capacity(words.len());
        let mut changed = 0;
        for (i, word) in words.iter().enumerate() {
            if !is_correctable(word) || self.is_known(names, word, i == last, &allowed) {
                options.push(None);
                continue;
            }
            changed += 1;
            if changed > MAX_CHANGED_WORDS {
                return None;
            }
            let found = self.candidates(names, word, i == last, &allowed);
            if found.is_empty() {
                return self.suggest_word_splits(names, &words, &allowed);
            }
            options.push(Some(found));
        }
        if changed == 0 {
            return self.suggest_real_word_or_compound(names, &words, &allowed);
        }

        // Try the cheapest combinations first. Equal totals fall back to each word's rank.
        let mut picks: Vec<(usize, Vec<usize>)> = vec![(0, Vec::new())];
        for option in &options {
            let mut next = Vec::new();
            for (cost, chosen) in &picks {
                match option {
                    None => {
                        let mut chosen = chosen.clone();
                        chosen.push(0);
                        next.push((*cost, chosen));
                    }
                    Some(candidates) => {
                        for (rank, candidate) in candidates.iter().enumerate() {
                            let mut chosen = chosen.clone();
                            chosen.push(rank);
                            next.push((cost + candidate.cost, chosen));
                        }
                    }
                }
            }
            picks = next;
        }
        cast_iron_sort::sort(&mut picks);
        for (distance, chosen) in picks.into_iter().take(MAX_COMBINATIONS) {
            let corrected: Vec<String> = words
                .iter()
                .zip(&options)
                .zip(&chosen)
                .map(|((word, option), &rank)| match option {
                    None => word.clone(),
                    Some(candidates) => names.terms[candidates[rank].term].clone(),
                })
                .collect();
            let Some(scored) = self.matching_docs(&corrected, |doc| allowed(doc as u32)) else {
                continue;
            };
            if scored
                .iter()
                .any(|&(doc, _)| self.names_every_word(doc, &corrected))
            {
                return Some(Correction {
                    text: corrected.join(" "),
                    distance,
                });
            }
        }
        self.suggest_word_splits(names, &words, &allowed)
    }

    /// Offers one name for two words that the reader typed apart: `longsword` for `long sword`,
    /// `greataxe` for `great axe` (#975). Such a query finds many entries, because common words
    /// match, so [`SearchIndex::suggest_correction_masked`] never sees it.
    ///
    /// Two neighbours of three or more letters are joined when the joined word is one that the
    /// index holds, no title holds every word as typed (the last as a prefix), and a title holds
    /// the corrected words, all among the documents that `mask` and `filters` keep. An ordinary
    /// query costs one term lookup per pair of words.
    pub fn suggest_joined_words_masked(
        &self,
        text: &str,
        filters: &Filters,
        mask: &crate::EligibleMask,
    ) -> Option<Correction> {
        let words = tokenize(text);
        if words.len() < 2 || words.len() > MAX_WORDS || text.contains('"') {
            return None;
        }
        let allowed = |doc: usize| mask.allows(doc) && self.passes(doc, filters);
        let named = |words: &[String], last_is_prefix: bool| {
            self.matching_doc_ids(words, allowed)
                .into_iter()
                .any(|doc| self.title_holds(doc, words, last_is_prefix))
        };
        let mut checked = false;
        for i in 0..words.len() - 1 {
            if words[i].len() < MIN_HALF_LEN || words[i + 1].len() < MIN_HALF_LEN {
                continue;
            }
            let joined = format!("{}{}", words[i], words[i + 1]);
            if self.postings.terms.binary_search(&joined).is_err() {
                continue;
            }
            if !checked && named(&words, true) {
                return None;
            }
            checked = true;
            let mut candidate = words[..i].to_vec();
            candidate.push(joined);
            candidate.extend_from_slice(&words[i + 2..]);
            if named(&candidate, false) {
                return Some(Correction {
                    text: candidate.join(" "),
                    distance: 1,
                });
            }
        }
        None
    }

    /// Whether the title of `doc` holds every word.
    fn title_holds(&self, doc: u32, words: &[String], last_is_prefix: bool) -> bool {
        let title = normalize(&self.meta.docs[doc as usize].title);
        let last = words.len() - 1;
        words.iter().enumerate().all(|(i, word)| {
            title.split(' ').any(|held| {
                held == word || (last_is_prefix && i == last && held.starts_with(word.as_str()))
            })
        })
    }

    /// Whether the title or an alias of `doc` holds every word, the last as a prefix.
    fn names_every_word(&self, doc: u32, words: &[String]) -> bool {
        let Some(meta) = self.meta.docs.get(doc as usize) else {
            return false;
        };
        let mut name_words: Vec<String> = scan(&meta.title).into_iter().map(|t| t.norm).collect();
        for alias in &meta.aliases {
            name_words.extend(scan(alias).into_iter().map(|t| t.norm));
        }
        let last = words.len() - 1;
        words.iter().enumerate().all(|(i, word)| {
            name_words
                .iter()
                .any(|name| name == word || (i == last && name.starts_with(word.as_str())))
        })
    }

    /// Whether `word` is already a name that the allowed documents carry. The last word counts
    /// when it starts one, because the reader may still be typing it.
    fn is_known(
        &self,
        names: &NameTerms,
        word: &str,
        is_last: bool,
        allowed: &impl Fn(u32) -> bool,
    ) -> bool {
        let viable = |term: usize| names.docs[term].iter().any(|&ord| allowed(ord));
        if let Ok(term) = names.terms.binary_search_by(|t| t.as_str().cmp(word))
            && viable(term)
        {
            return true;
        }
        if !is_last {
            return false;
        }
        let start = names.terms.partition_point(|t| t.as_str() < word);
        // The whole contiguous range, stopping at the first allowed carrier. A cap here would
        // call a correct but rare prefix a typo when its only allowed completion sorts late.
        names.terms[start..]
            .iter()
            .take_while(|t| t.starts_with(word))
            .enumerate()
            .any(|(k, _)| viable(start + k))
    }

    /// Fallback when every typed word is known in isolation (`changed == 0`), yet the query
    /// has no strong title/alias match (#793): tries adjacent-word merges ("fire ball" ->
    /// "fireball"), single-word splits ("magicmissile" -> "magic missile"), and 1-edit neighbors
    /// of known words in multi-word queries ("armor glass" -> "armor class").
    fn suggest_real_word_or_compound(
        &self,
        names: &NameTerms,
        words: &[String],
        allowed: &impl Fn(u32) -> bool,
    ) -> Option<Correction> {
        let last = words.len().checked_sub(1)?;
        let verify = |candidate: Vec<String>| -> Option<Correction> {
            let scored = self.matching_docs(&candidate, |doc| allowed(doc as u32))?;
            if scored
                .iter()
                .any(|&(doc, _)| self.names_every_word(doc, &candidate))
            {
                Some(Correction {
                    text: candidate.join(" "),
                    distance: 1,
                })
            } else {
                None
            }
        };

        // 1. Adjacent-word merges ("fire ball" -> "fireball").
        if words.len() >= 2 {
            for i in 0..words.len() - 1 {
                let merged = format!("{}{}", words[i], words[i + 1]);
                if self.is_known(names, &merged, i + 1 == last, allowed) {
                    let mut candidate = Vec::with_capacity(words.len() - 1);
                    candidate.extend_from_slice(&words[..i]);
                    candidate.push(merged);
                    candidate.extend_from_slice(&words[i + 2..]);
                    if let Some(corr) = verify(candidate) {
                        return Some(corr);
                    }
                }
            }
        }

        // 2. Single-word splits ("magicmissile" -> "magic missile").
        if let Some(corr) = self.suggest_word_splits(names, words, allowed) {
            return Some(corr);
        }

        // 3. 1-edit neighbors of exact known words in multi-word queries ("armor glass" -> "armor class").
        // Skip prefix-only words (like an unfinished last token "zebr") so a rare prefix is not
        // rewritten into another word while the user is still typing it.
        if words.len() >= 2 {
            for (i, word) in words.iter().enumerate() {
                if !is_correctable(word)
                    || names
                        .terms
                        .binary_search_by(|t| t.as_str().cmp(word.as_str()))
                        .is_err()
                {
                    continue;
                }
                for cand in self.candidates_with_budget(names, word, i == last, allowed, Some(1)) {
                    let replacement = &names.terms[cand.term];
                    if replacement == word || cand.prefix_only {
                        continue;
                    }
                    let mut candidate = words.to_vec();
                    candidate[i] = replacement.clone();
                    if let Some(corr) = verify(candidate) {
                        return Some(corr);
                    }
                }
            }
        }
        None
    }

    fn suggest_word_splits(
        &self,
        names: &NameTerms,
        words: &[String],
        allowed: &impl Fn(u32) -> bool,
    ) -> Option<Correction> {
        let last = words.len().checked_sub(1)?;
        for (i, word) in words.iter().enumerate() {
            if !word.is_ascii() || word.len() < 4 {
                continue;
            }
            for k in 2..=word.len() - 2 {
                let (left, right) = (&word[..k], &word[k..]);
                if self.is_known(names, left, false, allowed)
                    && self.is_known(names, right, i == last, allowed)
                {
                    let mut candidate = Vec::with_capacity(words.len() + 1);
                    candidate.extend_from_slice(&words[..i]);
                    candidate.push(left.to_owned());
                    candidate.push(right.to_owned());
                    candidate.extend_from_slice(&words[i + 1..]);
                    if let Some(scored) = self.matching_docs(&candidate, |doc| allowed(doc as u32))
                        && scored
                            .iter()
                            .any(|&(doc, _)| self.names_every_word(doc, &candidate))
                    {
                        return Some(Correction {
                            text: candidate.join(" "),
                            distance: 1,
                        });
                    }
                }
            }
        }
        None
    }

    /// Replacements for a misspelled word, best first, each carried by an allowed document.
    fn candidates(
        &self,
        names: &NameTerms,
        word: &str,
        is_last: bool,
        allowed: &impl Fn(u32) -> bool,
    ) -> Vec<Candidate> {
        self.candidates_with_budget(names, word, is_last, allowed, None)
    }

    fn candidates_with_budget(
        &self,
        names: &NameTerms,
        word: &str,
        is_last: bool,
        allowed: &impl Fn(u32) -> bool,
        max_budget: Option<usize>,
    ) -> Vec<Candidate> {
        let typed: Vec<char> = word.chars().collect();
        let budget = max_budget.unwrap_or_else(|| edit_budget(typed.len()));
        let mut buffer: Vec<char> = Vec::new();
        let mut scratch: Vec<usize> = Vec::new();
        let mut found: Vec<Candidate> = Vec::new();
        for (term, name) in names.terms.iter().enumerate() {
            buffer.clear();
            buffer.extend(name.chars());
            let whole = if buffer.len().abs_diff(typed.len()) <= budget {
                edit_distance_with_scratch(&typed, &buffer, budget, &mut scratch)
            } else {
                None
            };
            // The last word may be unfinished: compare it with the start of the name too, but
            // only one edit away, since a prefix is a looser match than a whole word.
            let prefix = if is_last && whole.is_none() {
                (typed.len().saturating_sub(1)..=typed.len() + 1)
                    .filter(|&k| k <= buffer.len())
                    .filter_map(|k| {
                        edit_distance_with_scratch(&typed, &buffer[..k], 1, &mut scratch)
                    })
                    .min()
            } else {
                None
            };
            let (cost, prefix_only) = match (whole, prefix) {
                (Some(cost), _) => (cost, false),
                (None, Some(cost)) => (cost, true),
                (None, None) => continue,
            };
            // A word cannot be corrected into itself.
            if cost == 0 && !prefix_only {
                continue;
            }
            found.push(Candidate {
                term,
                cost,
                prefix_only,
            });
        }
        // Fewest edits, then whole words before prefixes, then the name that more documents
        // carry, then the term text: a total order, so ties never depend on how it was built.
        cast_iron_sort::sort_by(&mut found, |a, b| {
            a.cost
                .cmp(&b.cost)
                .then(a.prefix_only.cmp(&b.prefix_only))
                .then(names.docs[b.term].len().cmp(&names.docs[a.term].len()))
                .then(names.terms[a.term].cmp(&names.terms[b.term]))
        });
        found
            .into_iter()
            .filter(|candidate| names.docs[candidate.term].iter().any(|&ord| allowed(ord)))
            .take(CANDIDATES_PER_WORD)
            .collect()
    }
}

/// A word is corrected only if it is long enough and holds a letter. A number in any script
/// (`4d6`, `١٢٣٤`) is alphanumeric but not alphabetic, so a digit string is never rewritten.
fn is_correctable(word: &str) -> bool {
    word.chars().count() >= MIN_WORD_LEN && word.chars().any(char::is_alphabetic)
}

/// Edits allowed for a word of `len` letters.
fn edit_budget(len: usize) -> usize {
    if len >= 8 { 2 } else { 1 }
}

/// Optimal string alignment distance (insert, delete, substitute, swap neighbours), or `None`
/// when it exceeds `max`, reusing `scratch` across calls (#790).
fn edit_distance_with_scratch(
    a: &[char],
    b: &[char],
    max: usize,
    scratch: &mut Vec<usize>,
) -> Option<usize> {
    if a.len().abs_diff(b.len()) > max {
        return None;
    }
    let width = b.len() + 1;
    scratch.clear();
    scratch.resize(width * 3, 0);
    let (r0_base, r1_base, r2_base) = (0, width, width * 2);
    let mut idx = [r0_base, r1_base, r2_base];
    for j in 0..width {
        scratch[idx[1] + j] = j;
    }
    // idx[0] holds i-2, idx[1] holds i-1, idx[2] is being filled.
    for i in 1..=a.len() {
        let cur = idx[2];
        let prev = idx[1];
        let prev2 = idx[0];
        scratch[cur] = i;
        let mut row_min = i;
        for j in 1..=b.len() {
            let same = usize::from(a[i - 1] != b[j - 1]);
            let mut best = (scratch[prev + j] + 1)
                .min(scratch[cur + j - 1] + 1)
                .min(scratch[prev + j - 1] + same);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(scratch[prev2 + j - 2] + 1);
            }
            scratch[cur + j] = best;
            row_min = row_min.min(best);
        }
        if row_min > max {
            return None;
        }
        idx.rotate_left(1);
    }
    let distance = scratch[idx[1] + b.len()];
    (distance <= max).then_some(distance)
}

#[cfg(test)]
pub(crate) fn edit_distance_for_tests(a: &str, b: &str, max: usize) -> Option<usize> {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut scratch = Vec::new();
    edit_distance_with_scratch(&a, &b, max, &mut scratch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DocInput, IndexBuilder};

    /// More documents than one step reads, with words that repeat in a name and between names.
    fn index() -> SearchIndex {
        let mut builder = IndexBuilder::new();
        for n in 0..WARM_DOCS * 2 + 7 {
            builder.add(DocInput {
                id: format!("spell:{n:05}"),
                title: format!("Mage's Hand, Hand {}", n % 50),
                aliases: vec![format!("Alias {}", n % 7)],
                text: "Words that name nothing.".into(),
                ..Default::default()
            });
        }
        builder.build()
    }

    #[test]
    fn the_table_of_names_is_the_same_in_steps_and_at_once() {
        let (stepped, whole) = (index(), index());
        let mut warmer = CorrectionWarmer::default();
        let mut steps = 1;
        while stepped.warm_corrections_step(&mut warmer) {
            steps += 1;
        }
        assert_eq!(steps, 3);
        let mut expected = std::collections::BTreeMap::<String, Vec<u32>>::new();
        for (ord, doc) in whole.meta.docs.iter().enumerate() {
            let mut words = tokenize(&doc.title);
            words.extend(doc.aliases.iter().flat_map(|alias| tokenize(alias)));
            words.sort();
            words.dedup();
            for word in words {
                expected.entry(word).or_default().push(ord as u32);
            }
        }
        for names in [stepped.names.0.get().unwrap(), whole.name_terms()] {
            assert!(names.terms.iter().eq(expected.keys()));
            assert!(names.docs.iter().eq(expected.values()));
        }
    }

    #[test]
    fn a_correction_in_the_middle_of_the_steps_ends_them() {
        let index = index();
        let mut warmer = CorrectionWarmer::default();
        assert!(index.warm_corrections_step(&mut warmer));
        let fixed = index.suggest_correction("hamd", &Filters::default(), |_| true);
        assert_eq!(fixed.unwrap().text, "hand");
        assert!(!index.warm_corrections_step(&mut warmer));
    }
}
