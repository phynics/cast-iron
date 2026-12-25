//! The checks of the race facts (phynics/cast-iron-data#663) and of the spell summary lines
//! (phynics/cast-iron-data#669) that need more than one `[fields]` table.
//!
//! See `docs/corpus-format.md`, "Race facts" and "Spell summary line".

use crate::check::{Report, line_of};
use crate::load::{Corpus, Stored};
use crate::race_text::{self, Read, Source};
use cast_iron_schema::headings::plain_text;
use cast_iron_schema::race::{
    ABILITY_SCORES_KEY, EXTRA_SUBTYPES, RaceFields, RaceGives, RaceTrait, RaceValues,
};
use cast_iron_schema::{Block, EntryKind, RelationKind, RuleEntry, SpellSummary, TypedFields};
use std::collections::{BTreeMap, BTreeSet};

/// Longest line written for this library, in characters: a main part that a Compact row shows, and
/// a detail that an Expanded row has room for.
const WRITTEN_SUMMARY_CHARS: usize = 96;

/// The races that a racial trait belongs to: the targets of its `part` relations and its parent,
/// as far as they are races.
pub fn races_of_trait<'a>(
    entry: &'a RuleEntry,
    is_race: &dyn Fn(&str) -> bool,
) -> BTreeSet<&'a str> {
    entry
        .relations
        .iter()
        .filter(|relation| relation.kind == RelationKind::Part)
        .map(|relation| relation.target.as_str())
        .chain(entry.parent.iter().map(|parent| parent.as_str()))
        .filter(|id| is_race(id))
        .collect()
}

fn race_fields(entry: &RuleEntry) -> Option<&RaceFields> {
    match &entry.fields {
        TypedFields::Race(fields) => Some(fields),
        _ => None,
    }
}

/// The traits of a race with those of its `base_race` that it does not state itself.
fn traits_of<'a>(corpus: &'a Corpus, fields: &'a RaceFields) -> BTreeMap<&'a str, &'a RaceTrait> {
    let base = fields
        .base_race
        .as_ref()
        .and_then(|base| corpus.entries.get(base.as_str()))
        .and_then(|stored| race_fields(&stored.entry));
    let mut out = BTreeMap::new();
    for row in base
        .iter()
        .flat_map(|base| &base.traits)
        .chain(&fields.traits)
    {
        out.insert(row.key.as_str(), row);
    }
    out
}

struct Checker<'a> {
    corpus: &'a Corpus,
    subtypes: BTreeSet<String>,
    /// Values that no sentence compares, by race.
    unread: BTreeMap<String, Vec<&'static str>>,
}

impl<'a> Checker<'a> {
    fn entry(&self, id: &str) -> Option<&'a RuleEntry> {
        self.corpus.entries.get(id).map(|stored| &stored.entry)
    }

    fn is_race(&self, id: &str) -> bool {
        self.entry(id)
            .is_some_and(|entry| entry.kind == EntryKind::Race)
    }

    fn racial_trait(&self, id: &str) -> Option<&'a RuleEntry> {
        self.entry(id)
            .filter(|entry| entry.kind == EntryKind::RacialTrait)
    }

    fn values(&self, problems: &mut Vec<String>, at: &str, values: &RaceValues) {
        for word in &values.subtypes {
            if !self.subtypes.contains(word) {
                problems.push(format!(
                    "{at}: `subtypes` {word:?} is not in the closed list of subtypes: the `ref/subtype` entries and `EXTRA_SUBTYPES` ({})",
                    EXTRA_SUBTYPES.join(", ")
                ));
            }
        }
    }

    fn gives(&self, problems: &mut Vec<String>, at: &str, gives: Option<&RaceGives>) {
        let Some(gives) = gives else { return };
        self.values(problems, at, &gives.values);
        for id in &gives.traits {
            if self.racial_trait(id.as_str()).is_none() {
                problems.push(format!(
                    "{at}: `gives.traits`: `{id}` is not a racial trait"
                ));
            }
        }
    }

    /// `replaces` and `changes` of one relation against the keys of one race.
    fn keys(
        &self,
        problems: &mut Vec<String>,
        at: &str,
        race: &str,
        traits: &BTreeMap<&str, &RaceTrait>,
        replaces: &[String],
        changes: &[String],
    ) {
        for (name, keys) in [("replaces", replaces), ("changes", changes)] {
            for key in keys {
                if !traits.contains_key(key.as_str()) {
                    problems.push(format!(
                        "{at}: `{name}`: `{key}` is not a `key` of the `traits` of `{race}`"
                    ));
                }
            }
        }
        for key in replaces {
            if changes.contains(key) {
                problems.push(format!(
                    "{at}: `{key}` stands in both `replaces` and `changes` for `{race}`"
                ));
            }
        }
    }

    fn race(&mut self, problems: &mut Vec<String>, stored: &Stored, fields: &RaceFields) {
        let entry = &stored.entry;
        let id = entry.id.as_str();
        let at = |needle: &str| {
            format!(
                "{}:{}",
                stored.path.display(),
                line_of(&stored.text, needle)
            )
        };
        self.values(problems, &at("subtypes"), &fields.values);

        let mut base_body: &[Block] = &[];
        if let Some(base) = &fields.base_race {
            let at = at("base_race");
            match self.entry(base.as_str()) {
                _ if *base == entry.id => problems.push(format!(
                    "{at}: `base_race` of `{id}` is the race itself; a cycle is not allowed"
                )),
                Some(target) if target.kind == EntryKind::Race => match race_fields(target) {
                    None => problems.push(format!(
                        "{at}: `base_race` `{base}` has no race facts (`kind = \"race\"`)"
                    )),
                    Some(other) if other.base_race.is_some() => problems.push(format!(
                        "{at}: `base_race` `{base}` has a `base_race` of its own; no chain and no cycle is allowed"
                    )),
                    Some(_) => base_body = &target.body,
                },
                _ => problems.push(format!("{at}: `base_race` `{base}` is not a race")),
            }
        }

        let labels: BTreeSet<String> = race_text::labelled(&entry.body)
            .iter()
            .chain(&race_text::labelled(base_body))
            .map(|row| race_text::label_key(&row.label))
            .collect();
        let mut keys = BTreeSet::new();
        for row in &fields.traits {
            let at = at(&format!("key = \"{}\"", row.key));
            if row.key.is_empty() || cast_iron_schema::headings::slugify(&row.key) != row.key {
                problems.push(format!(
                    "{at}: trait `key` {:?} must be lower-case words joined by `-`",
                    row.key
                ));
            }
            if !keys.insert(row.key.as_str()) {
                problems.push(format!("{at}: trait `key` `{}` stands twice", row.key));
            }
            let title = row.title.as_deref().map(str::trim).unwrap_or_default();
            if title.is_empty() && row.key != ABILITY_SCORES_KEY {
                problems.push(format!("{at}: trait `{}` needs a `title`", row.key));
            }
            if let Some(target) = &row.entry {
                let standard = self.racial_trait(target.as_str()).filter(|found| {
                    matches!(&found.fields, TypedFields::RacialTrait(fields) if !fields.alternate)
                });
                let ours = standard.is_some_and(|found| {
                    let races = races_of_trait(found, &|race| self.is_race(race));
                    races.contains(id)
                        || fields
                            .base_race
                            .as_ref()
                            .is_some_and(|base| races.contains(base.as_str()))
                });
                if !ours {
                    problems.push(format!(
                        "{at}: `traits.entry` `{target}` is not a standard racial trait of `{id}`"
                    ));
                }
            } else if row.key != ABILITY_SCORES_KEY
                && !title.is_empty()
                && !labels.contains(&race_text::label_key(title))
            {
                problems.push(format!(
                    "{at}: trait `{}` has no `entry`, and no paragraph or list item of the race starts with the bold label `{title}`",
                    row.key
                ));
            }
        }

        let traits = traits_of(self.corpus, fields);
        for row in &fields.alternates {
            let at = at(&format!("title = \"{}\"", row.title));
            if row.title.trim().is_empty() {
                problems.push(format!("{at}: an alternate needs a `title`"));
            }
            self.keys(problems, &at, id, &traits, &row.replaces, &row.changes);
            self.gives(problems, &at, row.gives.as_ref());
        }

        if fields.relations_checked {
            let at = at("relations_checked");
            if traits.is_empty() {
                problems.push(format!("{at}: `relations_checked = true` needs `traits`"));
            }
            for row in &fields.alternates {
                if row.replaces.is_empty() && row.changes.is_empty() && row.note.is_none() {
                    problems.push(format!(
                        "{at}: `relations_checked = true`, but the alternate `{}` has no `replaces`, `changes` or `note`",
                        row.title
                    ));
                }
            }
            for other in self.corpus.entries.values() {
                let TypedFields::RacialTrait(alternate) = &other.entry.fields else {
                    continue;
                };
                if !alternate.alternate
                    || !races_of_trait(&other.entry, &|race| self.is_race(race)).contains(id)
                {
                    continue;
                }
                let settled = alternate.alternate_for.iter().any(|row| {
                    row.race == entry.id
                        && (!row.replaces.is_empty()
                            || !row.changes.is_empty()
                            || row.note.is_some())
                });
                if !settled {
                    problems.push(format!(
                        "{at}: `relations_checked = true`, but `{}` has no `alternate_for` row for `{id}` with `replaces`, `changes` or `note`",
                        other.entry.id
                    ));
                }
            }
        }

        self.compare(problems, stored, fields);
    }

    /// Compares each value that the race states with what a rule reads from its sentences. A
    /// difference is a problem; a value that nothing reads is listed.
    fn compare(&mut self, problems: &mut Vec<String>, stored: &Stored, fields: &RaceFields) {
        let entry = &stored.entry;
        let mut sources: Vec<Source> = race_text::labelled(&entry.body)
            .into_iter()
            .map(|row| Source {
                label: row.label,
                text: row.text,
            })
            .collect();
        for row in &fields.traits {
            let Some(found) = row.entry.as_ref().and_then(|id| self.entry(id.as_str())) else {
                continue;
            };
            let text = found.body.iter().find_map(|block| match block {
                Block::Paragraph { content, .. } => Some(plain_text(content)),
                _ => None,
            });
            sources.extend(text.map(|text| Source {
                label: row.title.clone().unwrap_or_default(),
                text: text.split_whitespace().collect::<Vec<_>>().join(" "),
            }));
        }
        let read: Read = race_text::read(&sources);
        let values = &fields.values;
        let mut unread = Vec::new();
        let mut judge =
            |key: &'static str, stated: String, printed: Option<(bool, String)>| match printed {
                None => unread.push(key),
                Some((true, _)) => {}
                Some((false, printed)) => problems.push(format!(
                    "{}:{}: `{key}` is {stated}, but the text of the race says {printed}",
                    stored.path.display(),
                    line_of(&stored.text, &format!("{key} ="))
                )),
            };
        let both = |same: bool, printed: String| Some((same, printed));
        let show_scores = |scores: &cast_iron_schema::race::AbilityScores| {
            cast_iron_schema::race::ABILITIES
                .iter()
                .zip(scores.values())
                .filter_map(|(name, value)| Some(format!("{name} {:+}", value?)))
                .collect::<Vec<_>>()
                .join(", ")
        };
        if let Some(scores) = &values.ability_modifiers {
            // A printed condition says why the values are not one list.
            let printed = read
                .abilities
                .as_ref()
                .filter(|_| values.ability_note.is_none());
            judge(
                "ability_modifiers",
                show_scores(scores),
                printed.and_then(|printed| both(printed == scores, show_scores(printed))),
            );
        }
        if let Some(choice) = values.ability_choice {
            judge(
                "ability_choice",
                choice.to_string(),
                read.ability_choice
                    .and_then(|printed| both(printed == choice, printed.to_string())),
            );
        }
        if let Some(size) = &values.size {
            judge(
                "size",
                format!("{size:?}"),
                read.size
                    .as_ref()
                    .and_then(|printed| both(printed == size, format!("{printed:?}"))),
            );
        }
        if !values.speeds.is_empty() {
            let names = cast_iron_schema::race::SPEED_NAMES;
            for (name, value) in names.iter().zip(values.speeds.values()) {
                let Some(value) = value else { continue };
                judge(
                    "speeds",
                    format!("{name} {value}"),
                    read.speeds
                        .get(name)
                        .and_then(|printed| both(*printed == value, format!("{name} {printed}"))),
                );
            }
        }
        if let Some(kind) = &values.creature_type {
            judge(
                "creature_type",
                format!("{kind:?}"),
                read.creature_type
                    .as_ref()
                    .and_then(|printed| both(printed == kind, format!("{printed:?}"))),
            );
        }
        let joined = |set: &BTreeSet<String>| set.iter().cloned().collect::<Vec<_>>().join(", ");
        for (key, stated, printed) in [
            ("subtypes", &values.subtypes, &read.subtypes),
            ("languages", &values.languages, &read.languages),
            (
                "bonus_languages",
                &values.bonus_languages,
                &read.bonus_languages,
            ),
        ] {
            if stated.is_empty() {
                continue;
            }
            let stated = cast_iron_sort::set_of(stated.iter().cloned());
            judge(
                key,
                joined(&stated),
                printed
                    .as_ref()
                    .and_then(|printed| both(*printed == stated, joined(printed))),
            );
        }
        if !values.senses.is_empty() {
            // Only a sense with a label of its own is read, so a stated sense can be more.
            for (name, range) in &read.senses {
                let found = values.senses.iter().find(|sense| sense.sense == *name);
                let same = found.is_some_and(|sense| {
                    range.is_none() || sense.range.is_none() || sense.range == *range
                });
                let printed = match range {
                    Some(range) => format!("{name} {range}"),
                    None => (*name).to_string(),
                };
                let stated = match found.map(|sense| sense.range) {
                    Some(Some(range)) => format!("{name} {range}"),
                    Some(None) => (*name).to_string(),
                    None => format!("without {name}"),
                };
                judge("senses", stated, Some((same, printed)));
            }
            if values
                .senses
                .iter()
                .any(|sense| !read.senses.contains_key(sense.sense.as_str()))
            {
                judge("senses", String::new(), None);
            }
        }
        if !unread.is_empty() {
            unread.dedup();
            self.unread.insert(entry.id.to_string(), unread);
        }
    }

    fn alternate(&self, problems: &mut Vec<String>, stored: &Stored) {
        let TypedFields::RacialTrait(fields) = &stored.entry.fields else {
            return;
        };
        let at = |needle: &str| {
            format!(
                "{}:{}",
                stored.path.display(),
                line_of(&stored.text, needle)
            )
        };
        if !fields.alternate {
            for (key, stated) in [
                ("alternate_for", !fields.alternate_for.is_empty()),
                ("requires", !fields.requires.is_empty()),
                ("gives", fields.gives.is_some()),
            ] {
                if stated {
                    problems.push(format!(
                        "{}: `{key}` is a key of an alternate racial trait (`alternate = true`)",
                        at(key)
                    ));
                }
            }
            return;
        }
        self.gives(problems, &at("gives"), fields.gives.as_ref());
        let races = races_of_trait(&stored.entry, &|race| self.is_race(race));
        let mut seen = BTreeSet::new();
        for row in &fields.alternate_for {
            let race = row.race.as_str();
            let at = at(&format!("race = \"{race}\""));
            if !races.contains(race) {
                problems.push(format!(
                    "{at}: `alternate_for`: `{race}` is not one of the races of this trait ({})",
                    races.iter().copied().collect::<Vec<_>>().join(", ")
                ));
                continue;
            }
            if !seen.insert(race) {
                problems.push(format!("{at}: `alternate_for`: `{race}` stands twice"));
            }
            self.gives(problems, &at, row.gives.as_ref());
            if row.replaces.is_empty() && row.changes.is_empty() {
                continue;
            }
            let traits = self
                .entry(race)
                .and_then(race_fields)
                .map(|fields| traits_of(self.corpus, fields))
                .unwrap_or_default();
            self.keys(problems, &at, race, &traits, &row.replaces, &row.changes);
        }
    }
}

/// The subtype words: the ids of the `ref/subtype` entries with `-` as a space, and
/// [`EXTRA_SUBTYPES`].
fn subtype_words(corpus: &Corpus) -> BTreeSet<String> {
    cast_iron_sort::set_of(
        corpus
            .entries
            .keys()
            .filter_map(|id| id.strip_prefix("ref/subtype/"))
            .map(|slug| slug.replace('-', " "))
            .chain(EXTRA_SUBTYPES.iter().map(|word| word.to_string())),
    )
}

pub(crate) fn check_race_facts(corpus: &Corpus, report: &mut Report) {
    let mut checker = Checker {
        corpus,
        subtypes: subtype_words(corpus),
        unread: BTreeMap::new(),
    };
    for stored in corpus.entries.values() {
        match &stored.entry.fields {
            TypedFields::Race(fields) => checker.race(&mut report.problems, stored, fields),
            TypedFields::RacialTrait(_) => checker.alternate(&mut report.problems, stored),
            _ => {}
        }
    }
    if !checker.unread.is_empty() {
        let rows: Vec<String> = checker
            .unread
            .iter()
            .map(|(id, keys)| format!("{id} ({})", keys.join(", ")))
            .collect();
        report.info.push(format!(
            "{} races state values that no printed sentence compares: {}",
            rows.len(),
            rows.join(", ")
        ));
    }
}

/// Why `text` is not one line of plain text.
pub(crate) fn not_plain(text: &str) -> Option<&'static str> {
    if text.trim().trim_end_matches('.').is_empty() {
        return Some("is empty");
    }
    if text.contains(['\n', '\r']) {
        return Some("holds more than one line");
    }
    if text.contains("](") || text.contains(['*', '_', '`', '<', '>', '\\']) || text.contains("{#")
    {
        return Some("holds markup; write plain text without links");
    }
    if text.trim() != text {
        return Some("starts or ends with a space");
    }
    if !crate::check::entity_references(text).is_empty() {
        return Some("holds an HTML entity; write the character");
    }
    None
}

pub(crate) fn publication_ids(corpus: &Corpus) -> BTreeSet<&str> {
    corpus
        .publications
        .iter()
        .map(|publication| publication.id.as_str())
        .collect()
}

/// The checks of one summary line. `location` is `<file>:<line>`.
pub(crate) fn check_summary(
    problems: &mut Vec<String>,
    publications: &BTreeSet<&str>,
    location: &str,
    summary: &SpellSummary,
) {
    let at = format!("{location}: `summary`");
    if let Some(why) = not_plain(&summary.text) {
        problems.push(format!("{at}: `text` {why}"));
    }
    let cites = summary.publication.is_some() || summary.page.is_some();
    if summary.written && cites {
        problems.push(format!(
            "{at} has both `written = true` and a book; a written line names no book"
        ));
    } else if !summary.written && !cites {
        problems.push(format!(
            "{at} has neither `written = true` nor a book; give the `publication` and `page` of a printed line"
        ));
    } else if !summary.written {
        match &summary.publication {
            None => problems.push(format!("{at}: a printed line needs a `publication`")),
            Some(publication) if !publications.contains(publication.as_str()) => {
                problems.push(format!(
                    "{at}: `publication` `{publication}` has no row in publications.toml"
                ));
            }
            Some(_) => {}
        }
        if summary
            .page
            .as_deref()
            .is_none_or(|page| page.trim().is_empty())
        {
            problems.push(format!("{at}: a printed line needs a `page`"));
        }
    }
    let length = summary.text.chars().count();
    if summary.written && length > WRITTEN_SUMMARY_CHARS {
        problems.push(format!(
            "{at}: a written line has at most {WRITTEN_SUMMARY_CHARS} characters; this one has {length}"
        ));
    }
}

pub(crate) fn check_spell_summaries(corpus: &Corpus, report: &mut Report) {
    let publications = publication_ids(corpus);
    for stored in corpus.entries.values() {
        let TypedFields::Spell(fields) = &stored.entry.fields else {
            continue;
        };
        let Some(summary) = &fields.summary else {
            continue;
        };
        let location = format!(
            "{}:{}",
            stored.path.display(),
            line_of(&stored.text, "summary =")
        );
        check_summary(&mut report.problems, &publications, &location, summary);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::entry::{entry_path, read_entry, write_entry};
    use crate::testkit::{corpus, paragraph, rule};
    use cast_iron_schema::race::{AbilityScores, AlternateFor, Sense, Speeds, TextAlternate};
    use cast_iron_schema::{EntryId, Inline, RacialTraitFields, Relation, SpellFields};

    fn id(value: &str) -> EntryId {
        EntryId::parse(value).unwrap()
    }

    fn bold(label: &str, rest: &str) -> Block {
        paragraph(vec![
            Inline::Strong {
                c: vec![Inline::text(label)],
            },
            Inline::text(rest),
        ])
    }

    fn row(key: &str, title: &str, entry: Option<&str>) -> RaceTrait {
        RaceTrait {
            key: key.into(),
            title: (!title.is_empty()).then(|| title.to_string()),
            entry: entry.map(id),
        }
    }

    fn race(name: &str, fields: RaceFields, body: Vec<Block>) -> RuleEntry {
        let mut entry = rule(&format!("ref/race/{name}"), body);
        entry.kind = EntryKind::Race;
        entry.fields = TypedFields::Race(Box::new(fields));
        entry
    }

    fn racial(path: &str, races: &[&str], fields: RacialTraitFields) -> RuleEntry {
        let mut entry = rule(&format!("ref/racial-trait/{path}"), vec![]);
        entry.kind = EntryKind::RacialTrait;
        entry.fields = TypedFields::RacialTrait(fields);
        entry.relations = races
            .iter()
            .map(|race| Relation {
                kind: RelationKind::Part,
                target: id(&format!("ref/race/{race}")),
                label: None,
            })
            .collect();
        entry
    }

    fn alternate(rows: Vec<AlternateFor>) -> RacialTraitFields {
        RacialTraitFields {
            alternate: true,
            alternate_for: rows,
            ..Default::default()
        }
    }

    fn relation(race: &str, replaces: &[&str], changes: &[&str]) -> AlternateFor {
        AlternateFor {
            race: id(&format!("ref/race/{race}")),
            replaces: replaces.iter().map(|key| key.to_string()).collect(),
            changes: changes.iter().map(|key| key.to_string()).collect(),
            note: None,
            gives: None,
        }
    }

    /// The race problems and information lines of a corpus of `entries`.
    fn check(entries: Vec<RuleEntry>) -> Report {
        let mut report = Report::default();
        let corpus = corpus(entries);
        check_race_facts(&corpus, &mut report);
        check_spell_summaries(&corpus, &mut report);
        report
    }

    #[track_caller]
    fn has(report: &Report, message: &str) {
        assert!(
            report.problems.iter().any(|p| p.contains(message)),
            "no problem holds {message:?}: {:#?}",
            report.problems
        );
    }

    /// An elf with every shape of value and trait, a subrace, and their traits.
    fn good() -> Vec<RuleEntry> {
        let values = RaceValues {
            ability_modifiers: Some(AbilityScores {
                dexterity: Some(2),
                constitution: Some(-2),
                ..Default::default()
            }),
            size: Some("medium".into()),
            speeds: Speeds {
                land: Some(30),
                ..Default::default()
            },
            creature_type: Some("humanoid".into()),
            subtypes: vec!["elf".into(), "strix".into()],
            senses: vec![
                Sense {
                    sense: "low-light vision".into(),
                    range: None,
                },
                Sense {
                    sense: "scent".into(),
                    range: None,
                },
            ],
            languages: vec!["Common".into(), "Elven".into()],
            ..Default::default()
        };
        let elf = race(
            "elf",
            RaceFields {
                values,
                traits: vec![
                    row("ability-scores", "", None),
                    row(
                        "keen-senses",
                        "Keen Senses",
                        Some("ref/racial-trait/elf/keen"),
                    ),
                    row("burrow", "Burrow", None),
                    row("poison-use", "Poison Use (Ex)", None),
                ],
                alternates: vec![TextAlternate {
                    title: "Tremorsense".into(),
                    replaces: vec!["burrow".into()],
                    ..Default::default()
                }],
                relations_checked: true,
                ..Default::default()
            },
            vec![
                bold("+2 Dexterity, -2 Constitution:", " Text."),
                bold("Medium:", " Medium creatures."),
                bold("Normal Speed:", " They have a base speed of 30 feet."),
                Block::List {
                    ordered: false,
                    items: vec![vec![bold("Burrow (Ex):", " They burrow.")]],
                },
                bold("Poison Use:", " Text."),
                bold("Languages:", " They begin play speaking Common and Elven."),
            ],
        );
        let noble = race(
            "noble",
            RaceFields {
                base_race: Some(id("ref/race/elf")),
                ..Default::default()
            },
            vec![],
        );
        let mut subtype = rule("ref/subtype/elf", vec![]);
        subtype.title = "Elf".into();
        vec![
            elf,
            noble,
            subtype,
            racial("elf/keen", &["elf"], RacialTraitFields::default()),
            racial(
                "elf/sighted",
                &["elf", "noble"],
                alternate(vec![
                    relation("elf", &["keen-senses"], &["burrow"]),
                    relation("noble", &["keen-senses"], &[]),
                ]),
            ),
        ]
    }

    #[test]
    fn good_facts_have_no_problem() {
        let report = check(good());
        assert!(report.problems.is_empty(), "{:#?}", report.problems);
    }

    #[test]
    fn every_entry_of_the_good_facts_is_written_in_canonical_form() {
        let config = Config::default();
        for entry in good() {
            let path = entry_path(&entry.id);
            let text = write_entry(&entry, &config);
            let read = read_entry(&path, &text, &config).unwrap_or_else(|e| panic!("{e}\n{text}"));
            assert_eq!(read.fields, entry.fields, "{text}");
            assert_eq!(write_entry(&read, &config), text);
        }
    }

    fn race_text(fields: &str) -> String {
        format!(
            "+++\nid = \"ref/race/elf\"\nkind = \"race\"\ntitle = \"Elf\"\n\n[fields]\nkind = \"race\"\n{fields}\n+++\n"
        )
    }

    fn read_error(fields: &str) -> String {
        read_entry(
            std::path::Path::new("entries/race/elf.md"),
            &race_text(fields),
            &Config::default(),
        )
        .unwrap_err()
        .to_string()
    }

    #[test]
    fn a_word_outside_a_closed_list_names_the_list() {
        for (fields, list) in [
            ("size = \"big\"", "SIZE_CATEGORIES"),
            ("creature_type = \"beast\"", "CREATURE_TYPES"),
            ("senses = [{ sense = \"sight\" }]", "SENSES"),
            ("speeds = { run = 30 }", "SPEED_NAMES"),
            ("ability_modifiers = { luck = 2 }", "ABILITIES"),
            ("ability_choice_from = [\"luck\"]", "ABILITIES"),
            ("fly_maneuverability = \"bad\"", "FLY_MANEUVERABILITIES"),
            (
                "alternates = [{ title = \"A\", gives = { speeds = { run = 1 } } }]",
                "SPEED_NAMES",
            ),
        ] {
            let error = read_error(fields);
            assert!(error.contains(&format!("closed list `{list}`")), "{error}");
        }
        let mut entries = good();
        let TypedFields::Race(fields) = &mut entries[0].fields else {
            panic!("race")
        };
        fields.values.subtypes = vec!["moon".into()];
        has(
            &check(entries),
            "\"moon\" is not in the closed list of subtypes",
        );
    }

    #[test]
    fn an_unknown_key_is_an_error() {
        assert!(read_error("colour = \"red\"").contains("unexpected field `colour`"));
        for fields in [
            "traits = [{ key = \"a\", title = \"A\", page = 1 }]",
            "alternates = [{ title = \"A\", extra = 1 }]",
            "senses = [{ sense = \"scent\", feet = 1 }]",
        ] {
            assert!(read_error(fields).contains("unknown field"), "{fields}");
        }
    }

    /// The good facts after `change` to the fields of the elf.
    fn with_elf(change: impl FnOnce(&mut RaceFields)) -> Report {
        let mut entries = good();
        let TypedFields::Race(fields) = &mut entries[0].fields else {
            panic!("race")
        };
        change(fields);
        check(entries)
    }

    #[test]
    fn traits_are_checked() {
        has(
            &with_elf(|f| f.traits.push(row("burrow", "Burrow", None))),
            "trait `key` `burrow` stands twice",
        );
        has(
            &with_elf(|f| f.traits.push(row("Bad Key", "Burrow", None))),
            "must be lower-case words",
        );
        has(
            &with_elf(|f| f.traits.push(row("x", "", None))),
            "trait `x` needs a `title`",
        );
        has(
            &with_elf(|f| f.traits.push(row("x", "Glide", None))),
            "no paragraph or list item of the race starts with the bold label `Glide`",
        );
        // An alternate trait and an entry that is not there are not standard traits.
        for entry in ["ref/racial-trait/elf/sighted", "ref/racial-trait/elf/none"] {
            has(
                &with_elf(|f| f.traits.push(row("x", "X", Some(entry)))),
                "is not a standard racial trait of `ref/race/elf`",
            );
        }
    }

    #[test]
    fn a_base_race_is_a_race_with_facts_and_no_base_of_its_own() {
        let base = |name: &str| {
            let mut entries = good();
            let TypedFields::Race(fields) = &mut entries[1].fields else {
                panic!("race")
            };
            fields.base_race = Some(id(name));
            entries
        };
        has(
            &check(base("ref/race/noble")),
            "is the race itself; a cycle",
        );
        has(&check(base("ref/subtype/elf")), "is not a race");
        let mut entries = base("ref/race/elf");
        let TypedFields::Race(fields) = &mut entries[0].fields else {
            panic!("race")
        };
        fields.base_race = Some(id("ref/race/noble"));
        has(&check(entries), "no chain and no cycle");
        let mut entries = base("ref/race/elf");
        entries[0].fields = TypedFields::None;
        has(&check(entries), "has no race facts");
    }

    /// The good facts after `change` to the alternate trait.
    fn with_alternate(change: impl FnOnce(&mut RacialTraitFields)) -> Report {
        let mut entries = good();
        let TypedFields::RacialTrait(fields) = &mut entries[4].fields else {
            panic!("trait")
        };
        change(fields);
        check(entries)
    }

    #[test]
    fn a_relation_of_an_alternate_is_checked() {
        has(
            &with_alternate(|f| f.alternate_for.push(relation("elf", &[], &[]))),
            "`ref/race/elf` stands twice",
        );
        has(
            &with_alternate(|f| f.alternate_for.push(relation("orc", &[], &[]))),
            "`ref/race/orc` is not one of the races of this trait",
        );
        has(
            &with_alternate(|f| f.alternate_for[0].replaces.push("wings".into())),
            "`replaces`: `wings` is not a `key` of the `traits` of `ref/race/elf`",
        );
        has(
            &with_alternate(|f| f.alternate_for[0].changes.push("wings".into())),
            "`changes`: `wings` is not a `key`",
        );
        has(
            &with_alternate(|f| f.alternate_for[0].changes.push("keen-senses".into())),
            "`keen-senses` stands in both `replaces` and `changes`",
        );
        has(
            &with_alternate(|f| {
                f.gives = Some(RaceGives {
                    values: RaceValues::default(),
                    traits: vec![id("ref/race/elf")],
                })
            }),
            "`gives.traits`: `ref/race/elf` is not a racial trait",
        );
        let mut entries = good();
        entries[3].fields = TypedFields::RacialTrait(RacialTraitFields {
            alternate: false,
            requires: vec![Sense {
                sense: "scent".into(),
                range: None,
            }],
            ..Default::default()
        });
        has(
            &check(entries),
            "`requires` is a key of an alternate racial trait",
        );
    }

    #[test]
    fn checked_relations_need_traits_and_every_alternate() {
        has(
            &with_elf(|f| f.traits.clear()),
            "`relations_checked = true` needs `traits`",
        );
        has(
            &with_elf(|f| f.alternates[0].replaces.clear()),
            "the alternate `Tremorsense` has no `replaces`, `changes` or `note`",
        );
        has(
            &with_alternate(|f| {
                f.alternate_for.remove(0);
            }),
            "`ref/racial-trait/elf/sighted` has no `alternate_for` row for `ref/race/elf`",
        );
        // A note settles a relation.
        let report = with_alternate(|f| {
            f.alternate_for[0].replaces.clear();
            f.alternate_for[0].changes.clear();
            f.alternate_for[0].note = Some("Taken as a hag trait.".into());
        });
        assert!(report.problems.is_empty(), "{:#?}", report.problems);
    }

    #[test]
    fn a_value_must_agree_with_the_sentence_that_is_read() {
        has(
            &with_elf(|f| f.values.speeds.land = Some(20)),
            "`speeds` is land 20, but the text of the race says land 30",
        );
        has(
            &with_elf(|f| f.values.size = Some("small".into())),
            "`size` is \"small\", but the text of the race says \"medium\"",
        );
        has(
            &with_elf(|f| f.values.languages.push("Orc".into())),
            "`languages` is Common, Elven, Orc, but the text",
        );
        has(
            &with_elf(|f| {
                f.values.ability_modifiers.as_mut().unwrap().dexterity = Some(4);
            }),
            "`ability_modifiers` is dexterity +4, constitution -2",
        );
        // A value that no sentence compares is listed and is no problem.
        let report = with_elf(|f| f.values.speeds.fly = Some(40));
        assert!(report.problems.is_empty(), "{:#?}", report.problems);
        assert!(
            report
                .info
                .iter()
                .any(|line| line.contains("ref/race/elf (") && line.contains("speeds")),
            "{:#?}",
            report.info
        );
    }

    fn spell(summary: SpellSummary) -> RuleEntry {
        let mut entry = rule("ref/spell/bless", vec![]);
        entry.kind = EntryKind::Spell;
        entry.fields = TypedFields::Spell(SpellFields {
            school: "enchantment".into(),
            summary: Some(summary),
            ..Default::default()
        });
        entry
    }

    fn printed(text: &str) -> SpellSummary {
        SpellSummary {
            text: text.into(),
            publication: Some("core-rulebook".into()),
            page: Some("10".into()),
            written: false,
        }
    }

    fn written(text: &str) -> SpellSummary {
        SpellSummary {
            text: text.into(),
            written: true,
            ..Default::default()
        }
    }

    #[test]
    fn a_summary_is_a_printed_or_a_written_line() {
        for good in [
            printed("Allies gain +1 on attack rolls."),
            printed("long ".repeat(30).trim()),
            written(&"a".repeat(96)),
        ] {
            let entry = spell(good);
            let config = Config::default();
            let text = write_entry(&entry, &config);
            let read = read_entry(&entry_path(&entry.id), &text, &config).unwrap();
            assert_eq!(read.fields, entry.fields, "{text}");
            let report = check(vec![entry]);
            assert!(report.problems.is_empty(), "{:#?}", report.problems);
        }
    }

    #[test]
    fn a_wrong_summary_is_an_error() {
        let cases: Vec<(SpellSummary, &str)> = vec![
            (
                SpellSummary {
                    written: true,
                    ..printed("A.")
                },
                "has both `written = true` and a book",
            ),
            (
                SpellSummary {
                    text: "A.".into(),
                    ..Default::default()
                },
                "has neither `written = true` nor a book",
            ),
            (
                SpellSummary {
                    publication: Some("no-book".into()),
                    ..printed("A.")
                },
                "`no-book` has no row in publications.toml",
            ),
            (
                SpellSummary {
                    page: None,
                    ..printed("A.")
                },
                "a printed line needs a `page`",
            ),
            (
                SpellSummary {
                    publication: None,
                    ..printed("A.")
                },
                "a printed line needs a `publication`",
            ),
            (written(""), "`text` is empty"),
            (written("A [link](ref/spell/x)."), "`text` holds markup"),
            (written("A *bold* line."), "`text` holds markup"),
            (written("One.\nTwo."), "`text` holds more than one line"),
            (
                written(&"a".repeat(97)),
                "at most 96 characters; this one has 97",
            ),
        ];
        for (summary, message) in cases {
            has(&check(vec![spell(summary)]), message);
        }
    }
}
