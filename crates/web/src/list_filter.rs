//! Which rows of a kind list stay under its filters, and how many rows each choice holds (#919).
//!
//! A list that filters in place holds its rows once, as positions `0..n`. Values of one field
//! combine with OR (a feat of either type stays), two fields combine with AND, and the name narrows
//! the rest. The facet values come from the search index; everything here is pure and tested
//! natively, and it knows no kind, so another kind list reads its fields the same way.

use cast_iron_search::{SearchIndex, normalize};

/// One value of a field, with the positions of the rows that carry it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FacetValue {
    pub value: String,
    pub rows: Vec<usize>,
}

/// The values of the fields that a list filters by, over the rows of that list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RowFacets {
    fields: Vec<(&'static str, Vec<FacetValue>)>,
}

impl RowFacets {
    pub fn new(fields: Vec<(&'static str, Vec<FacetValue>)>) -> Self {
        Self { fields }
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
        let held = |id: &str| row_of(id).is_some();
        let fields = fields
            .iter()
            .map(|field| {
                let values = index
                    .facet_values_eligible(field, held)
                    .into_iter()
                    .map(|(value, _)| FacetValue {
                        rows: index
                            .facet_ids_eligible(field, &value, held)
                            .into_iter()
                            .filter_map(row_of)
                            .collect(),
                        value,
                    })
                    .collect();
                (*field, values)
            })
            .collect();
        Self { fields }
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
        let mut pass = vec![true; n];
        for (i, (field, _)) in chosen.iter().enumerate() {
            let seen = chosen[..i].iter().any(|(earlier, _)| earlier == field);
            if seen || skip == Some(field.as_str()) {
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
    }
}
