//! The list filters of deities and templates (#673), read from the printed labels.
//!
//! These kinds have no typed fields: the printed text is the only copy of a value
//! (`docs/decisions/2026-12-22-body-owns-printed-values.md`), and a value goes into the search
//! index alone. A value that the reader cannot read in full is reported and filters nothing; the
//! entry keeps its text.

use crate::printed_rows::{Reader, Refusal, Row, number, value_text};
use cast_iron_schema::headings::plain_text;
use cast_iron_schema::{Block, EntryId, EntryKind, Inline, RuleEntry};
use std::collections::BTreeMap;

const ALIGNMENTS: [(&str, &str); 9] = [
    ("LG", "lawful good"),
    ("NG", "neutral good"),
    ("CG", "chaotic good"),
    ("LN", "lawful neutral"),
    ("N", "neutral"),
    ("CN", "chaotic neutral"),
    ("LE", "lawful evil"),
    ("NE", "neutral evil"),
    ("CE", "chaotic evil"),
];

/// The domains of the game. A closed list, so that a typing error does not become a new filter.
const DOMAINS: [&str; 35] = [
    "Air",
    "Animal",
    "Artifice",
    "Chaos",
    "Charm",
    "Community",
    "Darkness",
    "Death",
    "Destruction",
    "Earth",
    "Evil",
    "Fire",
    "Glory",
    "Good",
    "Healing",
    "Knowledge",
    "Law",
    "Liberation",
    "Luck",
    "Madness",
    "Magic",
    "Nobility",
    "Plant",
    "Protection",
    "Repose",
    "Rune",
    "Scalykind",
    "Strength",
    "Sun",
    "Travel",
    "Trickery",
    "Void",
    "War",
    "Water",
    "Weather",
];

/// How a template is applied, as `**Template:** acquired or inherited, simple` states it. Data up to
/// v1.2.5 has a row for each type instead: `**Acquired:** present`.
const TEMPLATE_TYPES: [&str; 3] = ["Acquired", "Inherited", "Simple"];

/// Adds the filter values of every deity and template to `facets`.
pub fn read(
    entries: &[RuleEntry],
    facets: &mut BTreeMap<EntryId, Vec<(String, String)>>,
    refused: &mut Vec<Refusal>,
) {
    for entry in entries {
        let values = match entry.kind {
            EntryKind::Deity => deity(entry, refused),
            EntryKind::Template => template(entry, refused),
            _ => continue,
        };
        if !values.is_empty() {
            let own = facets.entry(entry.id.clone()).or_default();
            own.extend(
                values
                    .into_iter()
                    .map(|(field, value)| (field.to_string(), value)),
            );
        }
    }
}

/// The labelled rows of every paragraph at the top of the body. A deity prints a bold byline and
/// then a `Details` heading, so the rows do not end at a heading.
fn labelled_rows(body: &[Block]) -> Vec<Row> {
    let mut found = Vec::new();
    for block in body {
        let Block::Paragraph { content, .. } = block else {
            continue;
        };
        if !matches!(content.first(), Some(Inline::Strong { .. })) {
            continue;
        }
        for (start, inline) in content.iter().enumerate() {
            let Inline::Strong { c } = inline else {
                continue;
            };
            let rest = &content[start + 1..];
            let end = rest
                .iter()
                .position(|i| matches!(i, Inline::Break | Inline::Strong { .. }))
                .unwrap_or(rest.len());
            found.push(Row {
                label: plain_text(c).trim().trim_end_matches(':').to_string(),
                value: value_text(&rest[..end]),
            });
        }
    }
    found
}

fn deity(entry: &RuleEntry, refused: &mut Vec<Refusal>) -> Vec<(&'static str, String)> {
    let mut reader = Reader::new(&entry.id, labelled_rows(&entry.body), refused);
    let mut values = Vec::new();
    if let Some(row) = reader.row(&["Alignment"]) {
        match ALIGNMENTS.iter().find(|(short, _)| *short == row.value) {
            Some((_, name)) => values.push(("deity_alignment", (*name).to_string())),
            None => reader.refuse(&row, "not one of the nine alignments"),
        }
    }
    if let Some(row) = reader.row(&["Domains"]) {
        let domains: Vec<&str> = row.value.split(',').map(str::trim).collect();
        if domains.iter().all(|domain| DOMAINS.contains(domain)) {
            values.extend(domains.iter().map(|d| ("domain", (*d).to_string())));
        } else {
            reader.refuse(&row, "not a list of known domains");
        }
    }
    if let Some(row) = reader.row(&["Pantheon"]) {
        if row.value.is_empty() || row.value.contains([',', ';']) {
            reader.refuse(&row, "not one pantheon");
        } else {
            values.push(("pantheon", row.value.clone()));
        }
    }
    values
}

fn template(entry: &RuleEntry, refused: &mut Vec<Refusal>) -> Vec<(&'static str, String)> {
    let mut reader = Reader::new(&entry.id, labelled_rows(&entry.body), refused);
    let mut values = Vec::new();
    if let Some(row) = reader.row(&["Template"]) {
        match template_types(&row.value) {
            Some(types) => values.extend(types.into_iter().map(|t| ("template_type", t))),
            None => reader.refuse(&row, "not a list of acquired, inherited and simple"),
        }
    }
    for label in TEMPLATE_TYPES {
        if let Some(row) = reader.row(&[label]) {
            if row.value == "present" {
                values.push(("template_type", label.to_lowercase()));
            } else {
                reader.refuse(&row, "not the printed word `present`");
            }
        }
    }
    if let Some(row) = reader.row(&["Challenge rating"]) {
        match cr_changes(&row.value) {
            Some(changes) => {
                values.extend(changes.into_iter().map(|c| ("template_cr", c)));
                values.push((cast_iron_search::PRINTED_CR_FACET, row.value));
            }
            None => reader.refuse(&row, "not a change of the CR"),
        }
    }
    values
}

/// The types that a `Template` row states, each once and in the order of [`TEMPLATE_TYPES`].
fn template_types(text: &str) -> Option<Vec<String>> {
    let stated: Vec<&str> = text
        .split(", ")
        .flat_map(|part| part.split(" or "))
        .collect();
    let known = TEMPLATE_TYPES.map(str::to_lowercase);
    stated
        .iter()
        .all(|word| known.iter().any(|t| t == word))
        .then(|| {
            known
                .into_iter()
                .filter(|t| stated.contains(&t.as_str()))
                .collect()
        })
}

/// The changes that a template is found under (#1171): each one of a choice, and every one of a
/// range. A remark in parentheses does not count. A CR without a sign is no change; the printed
/// text says what it is, and the template is with those whose change varies.
fn cr_changes(text: &str) -> Option<Vec<String>> {
    let text = text.split('(').next().unwrap_or_default().trim();
    if text == "Varies" || number(text).is_some() {
        return Some(vec!["Varies".to_string()]);
    }
    let signed = |word: &str| {
        let word = word.trim_end_matches(',');
        (word.starts_with(['+', '-'])).then(|| word.parse::<i32>().ok())?
    };
    let mut changes = Vec::new();
    let mut range = false;
    for word in text.split(' ') {
        match word {
            "or" => {}
            "to" => range = true,
            word => changes.push(signed(word)?),
        }
    }
    if range {
        let [low, high] = changes[..] else {
            return None;
        };
        changes = (low..=high).collect();
    }
    (!changes.is_empty()).then(|| changes.iter().map(|c| format!("{c:+}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(kind: &str, rows: &[(&str, &str)]) -> RuleEntry {
        let body: Vec<serde_json::Value> = rows
            .iter()
            .map(|(label, value)| {
                serde_json::json!({"t": "paragraph", "content": [
                    {"t": "strong", "c": [{"t": "text", "v": label}]},
                    {"t": "text", "v": format!(" {value}")},
                ]})
            })
            .collect();
        serde_json::from_value(serde_json::json!({
            "id": "ref/faith/x", "kind": kind, "title": "X", "source_ids": ["s"],
            "body": body, "fields": {"kind": "none"}, "provenance": [], "license_refs": [],
        }))
        .unwrap()
    }

    fn values(entry: RuleEntry) -> (Vec<(String, String)>, Vec<String>) {
        let mut facets = BTreeMap::new();
        let mut refused = Vec::new();
        let id = entry.id.clone();
        read(&[entry], &mut facets, &mut refused);
        (
            facets.remove(&id).unwrap_or_default(),
            refused.into_iter().map(|r| r.label).collect(),
        )
    }

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    }

    #[test]
    fn a_deity_is_filtered_by_its_printed_rows() {
        let (facets, refused) = values(entry(
            "deity",
            &[
                ("Alignment", "LN"),
                ("Pantheon", "Core Deities"),
                ("Domains", "Earth, Law"),
            ],
        ));
        assert_eq!(
            facets,
            pairs(&[
                ("deity_alignment", "lawful neutral"),
                ("domain", "Earth"),
                ("domain", "Law"),
                ("pantheon", "Core Deities"),
            ])
        );
        assert!(refused.is_empty());
    }

    #[test]
    fn a_value_that_cannot_be_read_in_full_is_reported_and_gives_no_filter() {
        let (facets, refused) = values(entry(
            "deity",
            &[("Alignment", "Varies"), ("Domains", "Earth, Lwa")],
        ));
        assert!(facets.is_empty());
        assert_eq!(refused, ["Alignment", "Domains"]);
    }

    #[test]
    fn a_template_is_filtered_by_how_it_is_applied_and_a_rule_is_not_read() {
        let rows = [("Acquired:", "present"), ("Simple:", "present")];
        assert_eq!(
            values(entry("template", &rows)).0,
            pairs(&[("template_type", "acquired"), ("template_type", "simple")])
        );
        assert!(values(entry("rule", &rows)).0.is_empty());
    }

    #[test]
    fn a_template_row_states_every_type_and_an_unknown_word_is_refused() {
        let of = |text: &str| template_types(text).map(|types| types.join(" "));
        for (printed, types) in [
            ("acquired", "acquired"),
            ("inherited, simple", "inherited simple"),
            ("acquired or inherited", "acquired inherited"),
            ("acquired or inherited, simple", "acquired inherited simple"),
        ] {
            assert_eq!(of(printed).as_deref(), Some(types), "{printed}");
        }
        for printed in ["", "Acquired", "acquired, rare", "a creature you control"] {
            assert_eq!(of(printed), None, "{printed}");
        }
        let (facets, refused) = values(entry("template", &[("Template:", "simple")]));
        assert_eq!(facets, pairs(&[("template_type", "simple")]));
        assert!(refused.is_empty());
        let (facets, refused) = values(entry("template", &[("Template:", "special")]));
        assert!(facets.is_empty());
        assert_eq!(refused, ["Template"]);
    }

    #[test]
    fn a_template_is_found_under_every_cr_change_that_it_prints() {
        let of = |text: &str| cr_changes(text).map(|changes| changes.join(" "));
        for (printed, changes) in [
            ("+1", "+1"),
            ("-1", "-1"),
            ("+0 or -1", "+0 -1"),
            ("+1, +2, or +3", "+1 +2 +3"),
            ("+1 +2 or +3", "+1 +2 +3"),
            ("+0, -1, or -2", "+0 -1 -2"),
            ("+1 to +3", "+1 +2 +3"),
            ("+1 (minimum 2)", "+1"),
            ("Varies", "Varies"),
            ("1", "Varies"),
        ] {
            assert_eq!(of(printed).as_deref(), Some(changes), "{printed}");
        }
        for printed in ["+1 per level", "special", "+1 to +2 or +4", ""] {
            assert_eq!(of(printed), None, "{printed}");
        }
        let (facets, refused) = values(entry("template", &[("Challenge rating:", "+0 or +1")]));
        assert_eq!(
            facets,
            pairs(&[
                ("template_cr", "+0"),
                ("template_cr", "+1"),
                ("template_cr_printed", "+0 or +1"),
            ])
        );
        assert!(refused.is_empty());
        let (facets, refused) = values(entry("template", &[("Challenge rating:", "special")]));
        assert!(facets.is_empty());
        assert_eq!(refused, ["Challenge rating"]);
    }
}
