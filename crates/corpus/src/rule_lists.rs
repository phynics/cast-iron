//! `[fields]` of `kind = "list_row"` (phynics/cast-iron#1168): reading, writing, the values that
//! are read from the printed text, and the checks.
//!
//! See `docs/corpus-format.md`, "Rule lists and mythic lines".

use crate::check::{Report, line_of};
use crate::error::{Error, Result};
use crate::load::{Corpus, Stored};
use crate::tomlutil;
use cast_iron_schema::headings::plain_text;
use cast_iron_schema::rule_lists::{ABILITY_TAGS, ListRowFields, RuleList};
use cast_iron_schema::stat_sets::derive_stat_sets;
use cast_iron_schema::{
    Block, EntryId, EntryKind, Inline, RelationKind, RelationLabel, RuleEntry, TypedFields,
};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The schools that a ritual may print, without subschool and descriptors.
const RITUAL_SCHOOLS: [&str; 9] = [
    "abjuration",
    "conjuration",
    "divination",
    "enchantment",
    "evocation",
    "illusion",
    "necromancy",
    "transmutation",
    "universal",
];

pub(crate) fn read_list_row(
    path: &Path,
    table: &toml::Table,
    line: &dyn Fn(&str) -> usize,
) -> Result<ListRowFields> {
    let word = table.get("list").and_then(toml::Value::as_str);
    let list = RuleList::ALL
        .into_iter()
        .find(|list| Some(list.slug()) == word)
        .ok_or_else(|| {
            let known: Vec<&str> = RuleList::ALL.iter().map(|list| list.slug()).collect();
            Error::new(
                path,
                line("list"),
                format!("`list_row` needs `list`, one of {}", known.join(", ")),
            )
        })?;
    Ok(ListRowFields {
        list,
        summary: crate::race_fields::read_summary(path, table, line("summary"))?,
    })
}

pub(crate) fn write_list_row(out: &mut String, fields: &ListRowFields) {
    out.push_str("list = ");
    out.push_str(&tomlutil::string(fields.list.slug()));
    out.push('\n');
    if let Some(summary) = &fields.summary {
        crate::race_fields::write_summary(out, summary);
    }
}

/// The level and the school of a ritual, from its printed line
/// `**School** divination [mind-affecting]; **Level** 6`.
pub fn ritual_group(body: &[Block]) -> Option<(u8, String)> {
    let text = body.iter().find_map(|block| match block {
        Block::Paragraph { content, .. } if starts_with_school(content) => {
            Some(plain_text(content))
        }
        _ => None,
    })?;
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let (school, rest) = text.strip_prefix("School ")?.split_once("; Level ")?;
    let school = school
        .split(['[', '('])
        .next()
        .unwrap_or_default()
        .trim()
        .to_lowercase();
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    let level: u8 = digits.parse().ok()?;
    (RITUAL_SCHOOLS.contains(&school.as_str()) && (1..=9).contains(&level))
        .then_some((level, school))
}

fn starts_with_school(content: &[Inline]) -> bool {
    matches!(content.first(), Some(Inline::Strong { c }) if plain_text(c).trim() == "School")
}

/// The rules that print no Ex, Su or Sp: any other rule without one is reported.
const UNTYPED_RULES: [&str; 4] = [
    "ref/umr/natural-attacks",
    "ref/umr/simple-arcane-spellcasting",
    "ref/umr/simple-divine-spellcasting",
    "ref/umr/spells",
];

/// The words of `Ex`, `Su` and `Sp` that a monster rule prints: those of the first heading, as
/// in `Name (Ex or Su)`, or else those of the bold names of the abilities that the page holds.
pub fn ability_types(body: &[Block]) -> Vec<String> {
    let heading = body.iter().find_map(|block| match block {
        Block::Heading { content, .. } => Some(plain_text(content)),
        _ => None,
    });
    let mut found = BTreeSet::new();
    if let Some(heading) = heading {
        tags_of(&heading, &mut found);
    }
    if found.is_empty() {
        for_each_bold_start(body, &mut |name| tags_of(name, &mut found));
    }
    ABILITY_TAGS
        .iter()
        .filter(|tag| found.contains(*tag))
        .map(|tag| tag.to_string())
        .collect()
}

/// Adds the tags of each pair of parentheses of `text` that holds tags only.
fn tags_of(text: &str, found: &mut BTreeSet<&'static str>) {
    for group in text.split('(').skip(1) {
        let Some((inner, _)) = group.split_once(')') else {
            continue;
        };
        let words = inner
            .split([' ', ',', '/'])
            .filter(|word| !matches!(*word, "" | "or" | "and"));
        let tags: Option<Vec<&str>> = words
            .map(|word| ABILITY_TAGS.into_iter().find(|tag| *tag == word))
            .collect();
        found.extend(tags.unwrap_or_default());
    }
}

/// Calls `f` with the bold text that starts a paragraph, in the blocks and in their lists.
fn for_each_bold_start(blocks: &[Block], f: &mut dyn FnMut(&str)) {
    for block in blocks {
        match block {
            Block::Paragraph { content, .. } => {
                if let Some(Inline::Strong { c }) = content.first() {
                    f(&plain_text(c));
                }
            }
            Block::List { items, .. } => {
                for item in items {
                    for_each_bold_start(item, f);
                }
            }
            _ => {}
        }
    }
}

/// The spell that `entry` is the mythic version of: the target of its `mythic` add-on relation.
pub fn mythic_base(entry: &RuleEntry) -> Option<&EntryId> {
    entry
        .relations
        .iter()
        .find(|relation| {
            relation.kind == RelationKind::Addon && relation.label == Some(RelationLabel::Mythic)
        })
        .map(|relation| &relation.target)
}

pub(crate) fn check_rule_lists(corpus: &Corpus, report: &mut Report) {
    report_unmarked_mythic(corpus, report);
    let publications = crate::check_race::publication_ids(corpus);
    let mut mythic: BTreeMap<&str, &str> = BTreeMap::new();
    let mut untagged: Vec<&str> = Vec::new();
    for stored in corpus.entries.values() {
        let TypedFields::ListRow(fields) = &stored.entry.fields else {
            continue;
        };
        let entry = &stored.entry;
        let at = |needle: &str| location(stored, needle);
        let problems = &mut report.problems;
        if let Some(summary) = &fields.summary {
            crate::check_race::check_summary(problems, &publications, &at("summary ="), summary);
        }
        match fields.list {
            RuleList::Ritual => {
                if ritual_group(&entry.body).is_none() {
                    problems.push(format!(
                        "{}: a ritual needs a printed line `**School** <school>; **Level** <1-9>`",
                        at("list =")
                    ));
                }
            }
            RuleList::UniversalMonsterRule => {
                if ability_types(&entry.body).is_empty()
                    && !UNTYPED_RULES.contains(&entry.id.as_str())
                {
                    untagged.push(entry.id.as_str());
                }
            }
            // No printed sentence is a short text, so the corpus has to give one.
            RuleList::StatTerm => {
                if fields.summary.is_none() {
                    problems.push(format!(
                        "{}: a `stat_term` row needs a `summary`",
                        at("list =")
                    ));
                }
            }
            RuleList::MythicSpell => {
                let base = mythic_base(entry).filter(|base| {
                    corpus
                        .entries
                        .get(base.as_str())
                        .is_some_and(|stored| stored.entry.kind == EntryKind::Spell)
                });
                match base {
                    None => problems.push(format!(
                        "{}: a `mythic_spell` row needs a `mythic` add-on relation to a spell",
                        at("list =")
                    )),
                    Some(base) => {
                        // The row holds the position of the spell in the spell lists.
                        if !has_class_level(corpus, base) {
                            problems.push(format!(
                                "{}: `{base}` is on no class list, so a row cannot name it",
                                at("list =")
                            ));
                        }
                        if let Some(other) = mythic.insert(base.as_str(), entry.id.as_str()) {
                            problems.push(format!(
                                "{}: `{base}` already has the mythic line of `{other}`",
                                at("list =")
                            ));
                        }
                    }
                }
            }
        }
    }
    if !untagged.is_empty() {
        report.info.push(format!(
            "{} universal monster rules print no Ex, Su or Sp and are not known to: {}",
            untagged.len(),
            untagged.join(", ")
        ));
    }
}

/// A family page has no challenge rating; every other creature page without one and without a
/// stat set is listed (phynics/cast-iron-data#683).
pub(crate) fn check_family_pages(corpus: &Corpus, report: &mut Report) {
    let mut unrated: Vec<&str> = Vec::new();
    for stored in corpus.entries.values() {
        let TypedFields::Creature(fields) = &stored.entry.fields else {
            continue;
        };
        let sets = derive_stat_sets(&stored.entry.body);
        if fields.family_page {
            if fields.cr.is_some() || sets.iter().any(|set| set.cr.is_some()) {
                report.problems.push(format!(
                    "{}: a `family_page` has no challenge rating, in `cr` or in a stat set",
                    location(stored, "family_page =")
                ));
            }
        } else if fields.cr.is_none() && sets.is_empty() {
            unrated.push(stored.entry.id.as_str());
        }
    }
    if !unrated.is_empty() {
        report.info.push(format!(
            "{} creature pages have no CR, no stat set and no `family_page`: {}",
            unrated.len(),
            unrated.join(", ")
        ));
    }
}

fn has_class_level(corpus: &Corpus, id: &EntryId) -> bool {
    corpus.entries.get(id.as_str()).is_some_and(|stored| {
        matches!(&stored.entry.fields, TypedFields::Spell(fields) if !fields.levels.is_empty())
    })
}

/// The mythic versions of spells that carry no mark, so that none is forgotten.
fn report_unmarked_mythic(corpus: &Corpus, report: &mut Report) {
    let unmarked: Vec<&str> = corpus
        .entries
        .values()
        .map(|stored| &stored.entry)
        .filter(|entry| {
            !matches!(&entry.fields, TypedFields::ListRow(fields) if fields.list == RuleList::MythicSpell)
                && mythic_base(entry).is_some_and(|base| {
                    corpus
                        .entries
                        .get(base.as_str())
                        .is_some_and(|stored| stored.entry.kind == EntryKind::Spell)
                })
        })
        .map(|entry| entry.id.as_str())
        .collect();
    if !unmarked.is_empty() {
        report.info.push(format!(
            "{} mythic versions of spells are not marked with `list = \"mythic_spell\"`: {}",
            unmarked.len(),
            unmarked.join(", ")
        ));
    }
}

fn location(stored: &Stored, needle: &str) -> String {
    format!(
        "{}:{}",
        stored.path.display(),
        line_of(&stored.text, needle)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::entry::{entry_path, read_entry, write_entry};
    use crate::testkit::{corpus, paragraph, rule};
    use cast_iron_schema::{Relation, SpellFields, SpellLevel, SpellSummary};

    fn written(text: &str) -> Option<SpellSummary> {
        Some(SpellSummary {
            text: text.into(),
            written: true,
            ..Default::default()
        })
    }

    fn row(id: &str, list: RuleList, summary: Option<SpellSummary>, body: Vec<Block>) -> RuleEntry {
        let mut entry = rule(id, body);
        entry.fields = TypedFields::ListRow(ListRowFields { list, summary });
        entry
    }

    fn ritual_line(school: &str, level: &str) -> Block {
        let bold = |v: &str| Inline::Strong {
            c: vec![Inline::text(v)],
        };
        Block::Paragraph {
            style: Default::default(),
            content: vec![
                bold("School"),
                Inline::text(format!(" {school}; ")),
                bold("Level"),
                Inline::text(format!(" {level}")),
                Inline::Break,
                bold("Range"),
                Inline::text(" touch"),
            ],
        }
    }

    fn heading(text: &str) -> Block {
        Block::Heading {
            level: 2,
            anchor: None,
            content: vec![Inline::text(text)],
        }
    }

    fn mythic(spell: &str, summary: Option<SpellSummary>) -> RuleEntry {
        let mut entry = row(
            &format!("{spell}/mythic"),
            RuleList::MythicSpell,
            summary,
            vec![paragraph(vec![Inline::text("Add your tier.")])],
        );
        entry.relations = vec![Relation {
            kind: RelationKind::Addon,
            target: EntryId::parse(spell).unwrap(),
            label: Some(RelationLabel::Mythic),
        }];
        entry
    }

    fn spell(id: &str, levels: &[u8]) -> RuleEntry {
        let mut entry = rule(id, vec![]);
        entry.kind = EntryKind::Spell;
        entry.fields = TypedFields::Spell(SpellFields {
            school: "evocation".into(),
            levels: levels
                .iter()
                .map(|level| SpellLevel {
                    class: "Wizard".into(),
                    level: *level,
                })
                .collect(),
            ..Default::default()
        });
        entry
    }

    fn check(entries: Vec<RuleEntry>) -> Report {
        let mut report = Report::default();
        check_rule_lists(&corpus(entries), &mut report);
        report
    }

    #[test]
    fn every_list_reads_back_what_the_writer_wrote() {
        let config = Config::default();
        for list in RuleList::ALL {
            for summary in [written("One line."), None] {
                let entry = row("ref/umr/grab", list, summary, vec![]);
                let text = write_entry(&entry, &config);
                let read = read_entry(&entry_path(&entry.id), &text, &config).unwrap();
                assert_eq!(read.fields, entry.fields, "{text}");
                assert_eq!(write_entry(&read, &config), text);
            }
        }
    }

    #[test]
    fn a_stat_term_needs_a_summary() {
        let term = |summary| row("ref/rule/armor-class", RuleList::StatTerm, summary, vec![]);
        assert!(check(vec![term(written("Touch AC."))]).problems.is_empty());
        let problems = check(vec![term(None)]).problems;
        assert!(
            problems.len() == 1 && problems[0].contains("needs a `summary`"),
            "{problems:?}"
        );
    }

    #[test]
    fn a_wrong_list_or_key_is_an_error() {
        let config = Config::default();
        let entry = row("ref/umr/grab", RuleList::Ritual, None, vec![]);
        let good = write_entry(&entry, &config);
        for (from, to, message) in [
            ("\"ritual\"", "\"rituals\"", "needs `list`, one of"),
            ("list = \"ritual\"\n", "", "needs `list`, one of"),
            (
                "list = \"ritual\"",
                "list = \"ritual\"\nschool = \"x\"",
                "school",
            ),
        ] {
            let text = good.replace(from, to);
            let error = read_entry(&entry_path(&entry.id), &text, &config).unwrap_err();
            assert!(error.to_string().contains(message), "{error}");
        }
    }

    #[test]
    fn the_school_and_level_of_a_ritual_are_read_from_print() {
        let read = |school, level| ritual_group(&[ritual_line(school, level)]);
        assert_eq!(read("divination", "4"), Some((4, "divination".into())));
        assert_eq!(
            read("conjuration (teleportation) and divination", "8"),
            Some((8, "conjuration".into()))
        );
        assert_eq!(
            read("necromancy [evil]", "9"),
            Some((9, "necromancy".into()))
        );
        assert_eq!(read("cookery", "4"), None);
        assert_eq!(read("divination", "x"), None);
        assert_eq!(
            ritual_group(&[paragraph(vec![Inline::text("School divination; Level 4")])]),
            None
        );
    }

    #[test]
    fn the_ability_types_come_from_the_heading_or_from_the_abilities() {
        let types = |text: &str| ability_types(&[heading(text)]);
        assert_eq!(types("Grab (Ex)"), ["Ex"]);
        assert_eq!(types("Fear (Ex, Sp, or Su) [Mythic]"), ["Ex", "Su", "Sp"]);
        assert_eq!(types("Surge (Su) [Mythic]"), ["Su"]);
        assert!(types("Simple Arcane Spellcasting [Mythic]").is_empty());
        let named = |name: &str| Block::Paragraph {
            style: Default::default(),
            content: vec![Inline::Strong {
                c: vec![Inline::text(name)],
            }],
        };
        let abilities = Block::List {
            ordered: false,
            items: vec![vec![named("Walk (Su):")], vec![named("Aware (Ex):")]],
        };
        assert_eq!(ability_types(&[abilities]), ["Ex", "Su"]);
    }

    #[test]
    fn a_family_page_has_no_rating_and_an_unrated_page_is_listed() {
        let creature = |id: &str, cr: Option<&str>, family_page: bool| {
            let mut entry = rule(id, vec![]);
            entry.kind = EntryKind::Creature;
            entry.fields = TypedFields::Creature(Box::new(cast_iron_schema::CreatureFields {
                cr: cr.and_then(cast_iron_schema::ChallengeRating::parse),
                family_page,
                ..Default::default()
            }));
            entry
        };
        let config = Config::default();
        let family = creature("ref/monster/air-elemental", None, true);
        let text = write_entry(&family, &config);
        assert!(text.contains("family_page = true\n"), "{text}");
        let read = read_entry(&entry_path(&family.id), &text, &config).unwrap();
        assert_eq!(read.fields, family.fields);

        let mut report = Report::default();
        check_family_pages(
            &corpus(vec![
                family,
                creature("ref/monster/ogre", Some("3"), false),
                creature("ref/monster/horse", None, false),
                creature("ref/monster/wrong", Some("3"), true),
            ]),
            &mut report,
        );
        assert_eq!(report.problems.len(), 1, "{:#?}", report.problems);
        assert!(report.problems[0].contains("has no challenge rating"));
        assert_eq!(
            report.info,
            ["1 creature pages have no CR, no stat set and no `family_page`: ref/monster/horse"]
        );
    }

    #[test]
    fn rows_are_checked() {
        let good = check(vec![
            row(
                "ref/spell/a-ritual",
                RuleList::Ritual,
                written("It works."),
                vec![ritual_line("divination", "4")],
            ),
            row(
                "ref/umr/spells",
                RuleList::UniversalMonsterRule,
                None,
                vec![],
            ),
            spell("ref/spell/bless", &[1]),
            mythic("ref/spell/bless", None),
        ]);
        assert!(good.problems.is_empty(), "{:#?}", good.problems);
        assert!(good.info.is_empty(), "{:#?}", good.info);

        let mut skill = row("ref/umr/grab", RuleList::UniversalMonsterRule, None, vec![]);
        skill.kind = EntryKind::Skill;
        assert!(!crate::check::fields_match(skill.kind, &skill.fields));

        let mut unmarked = mythic("ref/spell/curse", None);
        unmarked.fields = TypedFields::None;
        let bad = check(vec![
            row(
                "ref/spell/a-ritual",
                RuleList::Ritual,
                written(&"a".repeat(97)),
                vec![],
            ),
            row("ref/umr/grab", RuleList::UniversalMonsterRule, None, vec![]),
            row("ref/rule/lone", RuleList::MythicSpell, None, vec![]),
            spell("ref/spell/bless", &[]),
            mythic("ref/spell/bless", None),
            spell("ref/spell/curse", &[1]),
            unmarked,
        ]);
        let all = format!("{:#?}{:#?}", bad.problems, bad.info);
        for message in [
            "at most 96 characters",
            "a ritual needs a printed line",
            "needs a `mythic` add-on relation to a spell",
            "`ref/spell/bless` is on no class list",
            "1 universal monster rules print no Ex, Su or Sp and are not known to: ref/umr/grab",
            "1 mythic versions of spells are not marked",
            "ref/spell/curse/mythic",
        ] {
            assert!(all.contains(message), "{message}: {all}");
        }
    }
}
