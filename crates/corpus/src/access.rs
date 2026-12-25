//! `access` in the front matter (phynics/cast-iron#1168): reading, writing and the checks.
//!
//! See `docs/corpus-format.md`, "Access".

use crate::check::{Report, line_of};
use crate::error::{Error, Result};
use crate::load::Corpus;
use crate::tomlutil;
use cast_iron_schema::access::{Access, AccessStrength};
use cast_iron_schema::{EntryId, RelationKind};
use std::path::Path;

/// Reads the items of `access`; `line` is the line of the key.
pub(crate) fn read_access(
    path: &Path,
    items: Option<Vec<toml::Table>>,
    line: usize,
) -> Result<Vec<Access>> {
    let Some(items) = items else {
        return Ok(Vec::new());
    };
    let error = |message: String| Error::new(path, line, message);
    if items.is_empty() {
        return Err(error("`access` is empty; leave the key out".into()));
    }
    items
        .iter()
        .map(|item| {
            if let Some(key) = item
                .keys()
                .find(|key| !matches!(key.as_str(), "who" | "name" | "strength"))
            {
                return Err(error(format!("unexpected key `{key}` in `access`")));
            }
            let text = |key: &str| match item.get(key) {
                None => Ok(None),
                Some(value) => value
                    .as_str()
                    .map(Some)
                    .ok_or_else(|| error(format!("`{key}` of `access` must be a string"))),
            };
            let who = text("who")?
                .map(|who| EntryId::parse(who).map_err(|e| error(e.to_string())))
                .transpose()?;
            let name = text("name")?.map(str::to_string);
            if who.is_some() == name.is_some() {
                return Err(error(
                    "an `access` item needs exactly one of `who` and `name`".into(),
                ));
            }
            let strength = AccessStrength::ALL
                .into_iter()
                .find(|strength| {
                    item.get("strength").and_then(|v| v.as_str()) == Some(strength.slug())
                })
                .ok_or_else(|| {
                    let known: Vec<&str> = AccessStrength::ALL.iter().map(|s| s.slug()).collect();
                    error(format!(
                        "an `access` item needs `strength`, one of {}",
                        known.join(", ")
                    ))
                })?;
            Ok(Access {
                who,
                name,
                strength,
            })
        })
        .collect()
}

/// Writes `access`, one item per line, in the stored order.
pub(crate) fn write_access(out: &mut String, access: &[Access]) {
    if access.is_empty() {
        return;
    }
    out.push_str("access = [\n");
    for item in access {
        out.push_str("  { ");
        if let Some(who) = &item.who {
            out.push_str("who = ");
            out.push_str(&tomlutil::id(who));
        }
        if let Some(name) = &item.name {
            out.push_str("name = ");
            out.push_str(&tomlutil::string(name));
        }
        out.push_str(", strength = ");
        out.push_str(&tomlutil::string(item.strength.slug()));
        out.push_str(" },\n");
    }
    out.push_str("]\n");
}

pub(crate) fn check_access(corpus: &Corpus, report: &mut Report) {
    for stored in corpus.entries.values() {
        let entry = &stored.entry;
        let mut seen: Vec<&str> = Vec::new();
        for item in &stored.access {
            let group = match (&item.who, &item.name) {
                (Some(who), _) => who.as_str(),
                (None, name) => name.as_deref().unwrap_or_default(),
            };
            let mut problem = |why: String| {
                report.problems.push(format!(
                    "{}:{}: `access`: {why}",
                    stored.path.display(),
                    line_of(&stored.text, &format!("\"{group}\""))
                ));
            };
            if seen.contains(&group) {
                problem(format!("`{group}` is named twice"));
            }
            seen.push(group);
            if let Some(who) = &item.who {
                if who == &entry.id {
                    problem("`who` is the entry itself".into());
                } else if !corpus.entries.contains_key(who.as_str()) {
                    problem(format!("unknown entry `{who}`"));
                }
                if item.strength == AccessStrength::Required
                    && entry.relations.iter().any(|relation| {
                        relation.kind == RelationKind::Prerequisite && &relation.target == who
                    })
                {
                    problem(format!(
                        "`{who}` is a prerequisite already; do not state it as `required` too"
                    ));
                }
            }
            if let Some(name) = &item.name {
                if name.starts_with("ref/") || corpus.entries.contains_key(name) {
                    problem(format!("`name` `{name}` is an id; write `who`"));
                } else if let Some(why) = crate::check_race::not_plain(name) {
                    problem(format!("`name` {why}"));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::entry::{entry_path, read_entry_with_lines, write_entry_with_access};
    use crate::testkit::{corpus, rule};
    use cast_iron_schema::Relation;

    fn who(id: &str, strength: AccessStrength) -> Access {
        Access {
            who: Some(EntryId::parse(id).unwrap()),
            name: None,
            strength,
        }
    }

    fn name(name: &str) -> Access {
        Access {
            who: None,
            name: Some(name.into()),
            strength: AccessStrength::Typical,
        }
    }

    #[test]
    fn access_reads_back_what_the_writer_wrote() {
        let config = Config::default();
        let entry = rule("ref/feat/a", vec![]);
        let access = [
            who("ref/faith/gorum", AccessStrength::Common),
            name("Varisia"),
        ];
        let text = write_entry_with_access(&entry, &access, &config);
        assert!(
            text.contains("  { name = \"Varisia\", strength = \"typical\" },\n]\n"),
            "{text}"
        );
        let read = read_entry_with_lines(&entry_path(&entry.id), &text, &config).unwrap();
        assert_eq!(read.2, access);
    }

    #[test]
    fn a_wrong_access_item_is_an_error_with_a_line() {
        let config = Config::default();
        let entry = rule("ref/feat/a", vec![]);
        let good = write_entry_with_access(&entry, &[name("Varisia")], &config);
        let item = "  { name = \"Varisia\", strength = \"typical\" },\n";
        for (from, to, message) in [
            ("\"typical\"", "\"usual\"", "needs `strength`, one of"),
            (", strength = \"typical\"", "", "needs `strength`, one of"),
            ("name = \"Varisia\", ", "", "exactly one of"),
            ("name =", "who = \"ref/a\", name =", "exactly one of"),
            ("name =", "note = 1, name =", "unexpected key `note`"),
            (item, "", "is empty"),
        ] {
            let text = good.replace(from, to);
            let error = read_entry_with_lines(&entry_path(&entry.id), &text, &config).unwrap_err();
            assert!(error.to_string().contains(message), "{error}");
            assert!(error.line > 1, "{error}");
        }
    }

    #[test]
    fn a_wrong_group_is_a_problem() {
        let mut feat = rule("ref/feat/a", vec![]);
        feat.relations = vec![Relation {
            kind: RelationKind::Prerequisite,
            target: EntryId::parse("ref/feat/b").unwrap(),
            label: None,
        }];
        let mut corpus = corpus(vec![feat, rule("ref/feat/b", vec![])]);
        let mut check = |access: Vec<Access>| {
            corpus.entries.get_mut("ref/feat/a").unwrap().access = access;
            let mut report = Report::default();
            check_access(&corpus, &mut report);
            report.problems
        };
        assert!(
            check(vec![
                who("ref/feat/b", AccessStrength::Typical),
                name("Varisia")
            ])
            .is_empty()
        );
        for (access, message) in [
            (who("ref/feat/c", AccessStrength::Common), "unknown entry"),
            (
                who("ref/feat/a", AccessStrength::Common),
                "the entry itself",
            ),
            (
                who("ref/feat/b", AccessStrength::Required),
                "prerequisite already",
            ),
            (name("ref/feat/b"), "is an id"),
            (name("[Varisia](ref/a)"), "holds markup"),
            (name("Elves &amp; dwarves"), "HTML entity"),
        ] {
            let problems = check(vec![access]);
            assert!(
                problems.len() == 1 && problems[0].contains(message),
                "{problems:?}"
            );
        }
        let problems = check(vec![name("Varisia"), name("Varisia")]);
        assert!(problems[0].contains("named twice"), "{problems:?}");
    }
}
