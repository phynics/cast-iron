//! Which rows of a kind list stay under its filters, and how many rows each choice holds (#919).
//!
//! A list that filters in place holds its rows once, as positions `0..n`. Values of one field
//! combine with OR (a feat of either type stays), two fields combine with AND, and the name narrows
//! the rest. The facet values come from the search index; everything here is pure and tested
//! natively, and it knows no kind, so another kind list reads its fields the same way.

use crate::habitat;
use cast_iron_search::{HABITAT_FACET, SearchIndex, normalize};

/// One value of a field, with the positions of the rows that carry it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FacetValue {
    pub value: String,
    pub rows: Vec<usize>,
}

impl FacetValue {
    /// Adds `row` to the value of a field that is read row by row.
    pub fn put(values: &mut Vec<FacetValue>, value: &str, row: usize) {
        let at = values.iter().position(|held| held.value == value);
        let at = at.unwrap_or_else(|| {
            values.push(FacetValue {
                value: value.to_string(),
                rows: Vec::new(),
            });
            values.len() - 1
        });
        if values[at].rows.last() != Some(&row) {
            values[at].rows.push(row);
        }
    }
}

/// The values of the fields that a list filters by, over the rows of that list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RowFacets {
    fields: Vec<(&'static str, Vec<FacetValue>)>,
    /// Fields that the installed library does not index. A choice of one narrows nothing.
    absent: Vec<&'static str>,
}

impl RowFacets {
    pub fn new(fields: Vec<(&'static str, Vec<FacetValue>)>) -> Self {
        Self {
            fields,
            absent: Vec::new(),
        }
    }

    /// Reads `fields` from the index for the rows `ids`, which are in the order of the list. Only
    /// values that a row of the list carries are kept.
    pub fn read(index: &SearchIndex, fields: &[&'static str], ids: &[&str]) -> Self {
        let mut position: Vec<usize> = (0..ids.len()).collect();
        cast_iron_sort::sort_by_key(&mut position, |&i| ids[i]);
        let row_of = |id: &str| {
            position
                .binary_search_by(|&i| ids[i].cmp(id))
                .ok()
                .map(|at| position[at])
        };
        let known = index.facet_fields();
        let absent = fields
            .iter()
            .copied()
            .filter(|field| !known.iter().any(|known| known == field))
            .collect();
        let fields = fields
            .iter()
            .map(|field| {
                let values = index
                    .facet_rows(field, row_of)
                    .into_iter()
                    .map(|(value, rows)| FacetValue { value, rows })
                    .collect();
                (*field, values)
            })
            .collect();
        Self { fields, absent }
    }

    /// Adds a field that the index does not hold, such as the books of the rows.
    pub fn add(&mut self, field: &'static str, values: Vec<FacetValue>) {
        self.absent.retain(|name| *name != field);
        self.fields.retain(|(name, _)| *name != field);
        self.fields.push((field, values));
    }

    /// Treats `field` as one the library does not index for this list: it has no value, and a
    /// choice of it narrows nothing.
    pub fn ignore(&mut self, field: &'static str) {
        self.fields.retain(|(name, _)| *name != field);
        self.absent.push(field);
    }

    /// The values of `field`, in index order. Empty for a field the library does not hold.
    pub fn values(&self, field: &str) -> &[FacetValue] {
        self.fields
            .iter()
            .find(|(name, _)| *name == field)
            .map_or(&[], |(_, values)| values)
    }

    /// Which rows pass the choices of every field but `skip`. A field with no choice passes all; a
    /// choice that no row carries matches none.
    fn passing(&self, n: usize, chosen: &[(String, String)], skip: Option<&str>) -> Vec<bool> {
        if skip != Some("cr") && habitat::has(chosen, habitat::PARTY, "spent") {
            return vec![false; n];
        }
        let mut pass = habitat::matches(self.values(HABITAT_FACET), chosen, n);
        for (i, (field, _)) in chosen.iter().enumerate() {
            let seen = chosen[..i].iter().any(|(earlier, _)| earlier == field);
            if habitat::FIELDS.contains(&field.as_str())
                || field == habitat::PARTY
                || seen
                || skip == Some(field.as_str())
                || self.absent.contains(&field.as_str())
            {
                continue;
            }
            let mut any = vec![false; n];
            for value in self.values(field) {
                let picked = chosen
                    .iter()
                    .any(|(f, v)| f == field && v.eq_ignore_ascii_case(&value.value));
                if picked {
                    for &row in &value.rows {
                        any[row] = true;
                    }
                }
            }
            for (pass, any) in pass.iter_mut().zip(any) {
                *pass &= any;
            }
        }
        pass
    }

    /// The positions that stay, in list order. `named` is [`Names::matching`].
    pub fn rows(&self, chosen: &[(String, String)], named: &[bool]) -> Vec<usize> {
        self.passing(named.len(), chosen, None)
            .iter()
            .zip(named)
            .enumerate()
            .filter_map(|(row, (pass, named))| (*pass && *named).then_some(row))
            .collect()
    }

    /// The rows that are left out only because the library has no value for them: under the name,
    /// each chosen field either keeps the row or has nothing to judge it by. The second list names
    /// the fields without a value, in the order chosen. `proof` gives the field that shows whether
    /// a row has the data at all, for a field that a complete row may leave empty. An empty proof
    /// says that every row has it.
    pub fn unknown(
        &self,
        chosen: &[(String, String)],
        named: &[bool],
        proof: fn(&str) -> &str,
    ) -> (Vec<usize>, Vec<String>) {
        if habitat::has(chosen, habitat::PARTY, "spent") {
            return (Vec::new(), Vec::new());
        }
        let mut left_out = habitat::matches(self.values(HABITAT_FACET), chosen, named.len());
        for (out, named) in left_out.iter_mut().zip(named) {
            *out &= named;
        }
        let mut missing: Vec<(String, Vec<bool>)> = Vec::new();
        for (i, (field, _)) in chosen.iter().enumerate() {
            if habitat::FIELDS.contains(&field.as_str())
                || field == habitat::PARTY
                || chosen[..i].iter().any(|(earlier, _)| earlier == field)
                || self.absent.contains(&field.as_str())
            {
                continue;
            }
            let own: Vec<(String, String)> =
                chosen.iter().filter(|(f, _)| f == field).cloned().collect();
            let kept = self.passing(named.len(), &own, None);
            let proof = proof(field);
            let mut empty = vec![!proof.is_empty(); named.len()];
            for value in self.values(proof) {
                for &row in &value.rows {
                    empty[row] = false;
                }
            }
            for (row, out) in left_out.iter_mut().enumerate() {
                *out &= kept[row] || empty[row];
                empty[row] &= !kept[row];
            }
            missing.push((field.clone(), empty));
        }
        let rows: Vec<usize> = (0..named.len())
            .filter(|&row| left_out[row] && missing.iter().any(|(_, empty)| empty[row]))
            .collect();
        missing.retain(|(_, empty)| rows.iter().any(|&row| empty[row]));
        (rows, missing.into_iter().map(|(field, _)| field).collect())
    }

    /// For each of `n` rows, the lowest rank among its values of `field` that the choices of that
    /// field keep; every value when none is chosen. `None` for a row without one.
    pub fn lowest(
        &self,
        field: &str,
        n: usize,
        chosen: &[(String, String)],
        rank: fn(&str) -> Option<u64>,
    ) -> Vec<Option<u64>> {
        let picks: Vec<&str> = chosen
            .iter()
            .filter(|(f, _)| f == field)
            .map(|(_, value)| value.as_str())
            .collect();
        let mut lowest: Vec<Option<u64>> = vec![None; n];
        for value in self.values(field) {
            let picked =
                picks.is_empty() || picks.iter().any(|p| p.eq_ignore_ascii_case(&value.value));
            let Some(rank) = rank(&value.value).filter(|_| picked) else {
                continue;
            };
            for &row in &value.rows {
                lowest[row] = Some(lowest[row].map_or(rank, |held| held.min(rank)));
            }
        }
        lowest
    }

    /// How many rows each value of `field` would show: under the name and the other fields, not
    /// under the field's own choices, because those combine with OR.
    pub fn counts(
        &self,
        field: &str,
        chosen: &[(String, String)],
        named: &[bool],
    ) -> Vec<(String, usize)> {
        let pass = self.passing(named.len(), chosen, Some(field));
        self.values(field)
            .iter()
            .map(|value| {
                let count = value
                    .rows
                    .iter()
                    .filter(|&&row| pass[row] && named[row])
                    .count();
                (value.value.clone(), count)
            })
            .collect()
    }
}

/// The titles of a list, ready to compare with a typed name.
#[derive(Debug, Clone, Default)]
pub struct Names(Vec<String>);

impl Names {
    pub fn new<'a>(titles: impl Iterator<Item = &'a str>) -> Self {
        Self(titles.map(normalize).collect())
    }

    /// Which rows hold `needle` (see [`needle`]) in their title. An empty needle matches every row.
    pub fn matching(&self, needle: &str) -> Vec<bool> {
        self.0.iter().map(|title| title.contains(needle)).collect()
    }

    /// Which rows hold every word of `needle` in their title, in any order.
    pub fn matching_words(&self, needle: &str) -> Vec<bool> {
        self.0
            .iter()
            .map(|title| contains_words(title, needle))
            .collect()
    }
}

fn contains_words(title: &str, needle: &str) -> bool {
    needle.split(' ').all(|word| title.contains(word))
}

/// Include translated titles from the verified installation in a list's name mask.
#[cfg(not(feature = "single-file"))]
pub(crate) fn include_localized_names<'a>(
    language: crate::rules_language::RulesLanguage,
    needle: &str,
    words_in_any_order: bool,
    mask: &mut [bool],
    ids: impl Iterator<
        Item = (
            &'a cast_iron_schema::EntryId,
            Option<&'a cast_iron_schema::EntryId>,
        ),
    >,
) {
    if let Some(pack) = language.installed() {
        for (matched, (id, revision)) in mask.iter_mut().zip(ids) {
            if !*matched {
                *matched = std::iter::once(id).chain(revision).any(|id| {
                    pack.overlay(id)
                        .and_then(|overlay| overlay.title.as_deref())
                        .is_some_and(|title| {
                            let title = normalize(title);
                            if words_in_any_order {
                                contains_words(&title, needle)
                            } else {
                                title.contains(needle)
                            }
                        })
                });
            }
        }
    }
}

/// The typed name ready to compare: lower case, without accents or punctuation, as `Find a book`
/// compares. Empty when the text holds nothing that can match, which is no filter.
pub fn needle(text: &str) -> String {
    normalize(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(value: &str, rows: &[usize]) -> FacetValue {
        FacetValue {
            value: value.into(),
            rows: rows.to_vec(),
        }
    }

    fn facets() -> RowFacets {
        RowFacets::new(vec![
            (
                "feat_type",
                vec![
                    value("Combat", &[0, 1, 2]),
                    value("Teamwork", &[2, 3]),
                    value("General", &[4]),
                ],
            ),
            ("size", vec![value("large", &[1, 3, 4])]),
        ])
    }

    fn pick(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(f, v)| (f.to_string(), v.to_string()))
            .collect()
    }

    const ALL: [bool; 5] = [true; 5];

    #[test]
    fn values_of_one_field_combine_with_or_and_fields_with_and() {
        let f = facets();
        assert_eq!(f.rows(&[], &ALL), [0, 1, 2, 3, 4]);
        assert_eq!(f.rows(&pick(&[("feat_type", "combat")]), &ALL), [0, 1, 2]);
        let two = pick(&[("feat_type", "Combat"), ("feat_type", "Teamwork")]);
        assert_eq!(f.rows(&two, &ALL), [0, 1, 2, 3]);
        let across = pick(&[
            ("feat_type", "Combat"),
            ("size", "large"),
            ("feat_type", "Teamwork"),
        ]);
        assert_eq!(f.rows(&across, &ALL), [1, 3]);
    }

    #[test]
    fn a_value_no_row_carries_matches_none_and_adds_none() {
        let f = facets();
        assert!(f.rows(&pick(&[("feat_type", "Nonesuch")]), &ALL).is_empty());
        let mixed = pick(&[("feat_type", "Nonesuch"), ("feat_type", "General")]);
        assert_eq!(f.rows(&mixed, &ALL), [4]);
        assert!(f.rows(&pick(&[("absent_field", "x")]), &ALL).is_empty());
    }

    #[test]
    fn counts_follow_the_name_and_the_other_fields_but_not_their_own() {
        let f = facets();
        let named = [true, false, true, true, false];
        let of = |chosen: &[(String, String)]| -> Vec<usize> {
            f.counts("feat_type", chosen, &named)
                .into_iter()
                .map(|(_, n)| n)
                .collect()
        };
        assert_eq!(of(&[]), [2, 2, 0]);
        assert_eq!(of(&pick(&[("feat_type", "General")])), [2, 2, 0]);
        assert_eq!(of(&pick(&[("size", "large")])), [0, 1, 0]);
    }

    #[test]
    fn rows_without_a_value_are_told_apart_from_rows_that_do_not_match() {
        // Row 0 has a type and no size, row 2 has both, row 1 is large but of another type.
        let f = RowFacets::new(vec![
            ("kind", vec![value("undead", &[0, 2]), value("ooze", &[1])]),
            ("size", vec![value("large", &[1, 2]), value("small", &[4])]),
            ("sub", vec![value("evil", &[2])]),
        ]);
        fn proof(field: &str) -> &str {
            if field == "sub" { "kind" } else { field }
        }
        let both = pick(&[("kind", "undead"), ("size", "large")]);
        assert_eq!(f.rows(&both, &ALL), [2]);
        // 0 lacks a size, 3 lacks both; 4 lacks a type but is small, so it does not match.
        assert_eq!(
            f.unknown(&both, &ALL, proof),
            (vec![0, 3], vec!["kind".to_string(), "size".to_string()])
        );
        // The name narrows first.
        let named = [true, true, true, false, true];
        assert_eq!(
            f.unknown(&both, &named, proof),
            (vec![0], vec!["size".to_string()])
        );
        // A complete row may have no `sub`: only the rows without a kind are unknown.
        assert_eq!(f.unknown(&pick(&[("sub", "evil")]), &ALL, proof).0, [3, 4]);
        assert!(f.unknown(&[], &ALL, proof).0.is_empty());
        // Every row is known to have or not to have a field without a proof.
        let sizes = pick(&[("size", "large")]);
        assert!(f.unknown(&sizes, &ALL, |_| "").0.is_empty());
    }

    #[test]
    fn a_row_with_several_values_ranks_by_the_lowest_one_that_the_choices_keep() {
        let f = RowFacets::new(vec![(
            "cr",
            vec![value("1", &[0]), value("5", &[0, 1]), value("7", &[0, 2])],
        )]);
        let rank = |v: &str| v.parse().ok();
        assert_eq!(
            f.lowest("cr", 4, &[], rank),
            [Some(1), Some(5), Some(7), None]
        );
        let kept = pick(&[("cr", "5"), ("cr", "7")]);
        assert_eq!(
            f.lowest("cr", 4, &kept, rank),
            [Some(5), Some(5), Some(7), None]
        );
    }

    #[test]
    fn a_name_matches_without_regard_to_case_accents_or_punctuation() {
        let names = Names::new(["Power Attack", "Gorgon's Fist", "Two-Weapon Feint"].into_iter());
        assert_eq!(names.matching(&needle(" POWER ")), [true, false, false]);
        assert_eq!(names.matching(&needle("two weapon")), [false, false, true]);
        assert_eq!(names.matching(&needle("gorgon’s")), [false, true, false]);
        assert_eq!(names.matching(&needle("  ")), [true, true, true]);
    }

    #[test]
    fn the_index_gives_the_rows_of_the_list_and_no_other() {
        let mut builder = cast_iron_search::IndexBuilder::new();
        for (id, kinds) in [
            ("ref/feat/c", vec!["Combat"]),
            ("ref/feat/a", vec!["Combat", "Teamwork"]),
            ("ref/feat/hidden", vec!["Style"]),
        ] {
            builder.add(cast_iron_search::DocInput {
                id: id.into(),
                title: id.into(),
                aliases: vec![],
                kind: "feat".into(),
                source: "book".into(),
                section: String::new(),
                facets: kinds
                    .into_iter()
                    .map(|v| ("feat_type".to_string(), v.to_string()))
                    .collect(),
                text: String::new(),
                chapter: String::new(),
                anchor: String::new(),
            });
        }
        let index = builder.build();
        let read = RowFacets::read(&index, &["feat_type"], &["ref/feat/c", "ref/feat/a"]);
        let mut values = read.values("feat_type").to_vec();
        for value in &mut values {
            value.rows.sort_unstable();
        }
        assert_eq!(values, [value("Combat", &[0, 1]), value("Teamwork", &[1])]);
        // A field that this library does not index narrows nothing; one it has still does.
        let ids = ["ref/feat/c", "ref/feat/a"];
        let read = RowFacets::read(&index, &["feat_type", "size"], &ids);
        let both = pick(&[("size", "large"), ("feat_type", "Teamwork")]);
        assert_eq!(read.rows(&both, &[true, true]), [1]);
    }
}
