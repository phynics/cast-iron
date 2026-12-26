//! `race-facts.json` (phynics/cast-iron-data#663): the corpus states the facts in `[fields]` of a
//! race and of an alternate racial trait; this pass turns the alternates around to their races,
//! fills in what a race takes from its `base_race`, and takes the facts out of the entries. A
//! library entry holds no race fact: its `fields` stay `none` or `racial_trait`.

use cast_iron_corpus::{label_key, labelled};
use cast_iron_schema::race::{
    ABILITY_SCORES_KEY, ABILITY_SCORES_TITLE, RaceAlternate, RaceFactsIndex, RaceFields, RaceGives,
    RaceRecord, RaceTraitFact, RaceValues, Sense, TextAnchor,
};
use cast_iron_schema::{Block, EntryId, EntryKind, RuleEntry, TypedFields};
use std::collections::{BTreeMap, BTreeSet};

/// The facts of a compile, and what the report says about them.
#[derive(Debug, Default)]
pub struct RaceFacts {
    /// `None` when no race has facts: no file is written.
    pub index: Option<RaceFactsIndex>,
    /// The lines of the compiler notes.
    pub notes: Vec<String>,
    /// `race-facts.tsv`: one line for each race, with its values that are not stated.
    pub report: String,
}

/// Takes the facts out of `entries` (sorted by id) and builds the file from them.
pub fn take(entries: &mut [RuleEntry]) -> RaceFacts {
    let mut races: BTreeMap<EntryId, RaceFields> = BTreeMap::new();
    let mut alternates: BTreeMap<EntryId, Vec<RaceAlternate>> = BTreeMap::new();
    let mut bodies: BTreeMap<EntryId, Vec<Block>> = BTreeMap::new();
    let mut race_ids: BTreeSet<EntryId> = BTreeSet::new();
    for entry in entries.iter_mut() {
        if entry.kind == EntryKind::Race {
            race_ids.insert(entry.id.clone());
        }
        match &mut entry.fields {
            TypedFields::Race(fields) => {
                races.insert(entry.id.clone(), std::mem::take(&mut **fields));
                bodies.insert(entry.id.clone(), entry.body.clone());
                entry.fields = TypedFields::None;
            }
            TypedFields::RacialTrait(fields) => {
                let requires = std::mem::take(&mut fields.requires);
                let gives = fields.gives.take();
                for row in std::mem::take(&mut fields.alternate_for) {
                    alternates.entry(row.race).or_default().push(RaceAlternate {
                        title: entry.title.clone(),
                        entry: Some(entry.id.clone()),
                        replaces: row.replaces,
                        changes: row.changes,
                        note: row.note,
                        requires: requires.clone(),
                        gives: merge_gives(gives.clone(), row.gives),
                    });
                }
            }
            _ => {}
        }
    }

    let ids: BTreeSet<EntryId> = races.keys().chain(alternates.keys()).cloned().collect();
    let records: Vec<RaceRecord> = ids
        .iter()
        .map(|id| {
            let fields = races.get(id).cloned().unwrap_or_default();
            let mut list = alternates.remove(id).unwrap_or_default();
            list.extend(fields.alternates.iter().map(|row| RaceAlternate {
                title: row.title.clone(),
                entry: None,
                replaces: row.replaces.clone(),
                changes: row.changes.clone(),
                note: row.note.clone(),
                requires: row.requires.clone(),
                gives: row.gives.clone(),
            }));
            cast_iron_sort::sort_by_cached_key(&mut list, |row| {
                (row.title.to_lowercase(), row.entry.clone())
            });
            record(id, &fields, list, &races, &bodies)
        })
        .collect();

    let mut report = String::from("race\trelations_checked\tvalues_not_stated\n");
    for record in &records {
        report.push_str(&format!(
            "{}\t{}\t{}\n",
            record.id.as_ref().map(EntryId::as_str).unwrap_or_default(),
            record.relations_checked,
            not_stated(&record.values).join(", ")
        ));
    }
    let with_facts = races.len();
    let checked = records.iter().filter(|row| row.relations_checked).count();
    let notes = vec![format!(
        "race facts: {} races, {with_facts} with facts; relations checked for {checked}, not checked for {}; see race-facts.tsv",
        race_ids.len(),
        race_ids.len() - checked,
    )];
    RaceFacts {
        index: (!records.is_empty()).then_some(RaceFactsIndex { races: records }),
        notes,
        report,
    }
}

fn record(
    id: &EntryId,
    fields: &RaceFields,
    alternates: Vec<RaceAlternate>,
    races: &BTreeMap<EntryId, RaceFields>,
    bodies: &BTreeMap<EntryId, Vec<Block>>,
) -> RaceRecord {
    let base = fields
        .base_race
        .as_ref()
        .and_then(|base| Some((base, races.get(base)?)));
    let values = match base {
        Some((_, base)) => fields.values.over(&base.values),
        None => fields.values.clone(),
    };
    // The traits of the base race, each replaced by the race's own of the same key, then the
    // race's further traits.
    let mut traits = base
        .map(|(_, base)| base.traits.clone())
        .unwrap_or_default();
    for own in &fields.traits {
        match traits.iter_mut().find(|row| row.key == own.key) {
            Some(row) => *row = own.clone(),
            None => traits.push(own.clone()),
        }
    }
    let own_labels = bodies
        .get(id)
        .map(|body| labelled(body))
        .unwrap_or_default();
    let base_labels = base.and_then(|(base, _)| Some((base, labelled(bodies.get(base)?))));
    let traits = traits
        .into_iter()
        .map(|row| {
            let ability_scores = row.key == ABILITY_SCORES_KEY;
            let title = row
                .title
                .unwrap_or_else(|| ABILITY_SCORES_TITLE.to_string());
            let anchor = if row.entry.is_some() {
                None
            } else {
                let wanted = label_key(&title);
                // The ability line is labelled with its numbers, not with a title.
                let holds = |label: &str| {
                    label_key(label) == wanted || (ability_scores && label.starts_with(['+', '-']))
                };
                let find = |rows: &[cast_iron_corpus::Labelled], race: Option<&EntryId>| {
                    rows.iter()
                        .find(|found| holds(&found.label))
                        .map(|found| TextAnchor {
                            race: race.cloned(),
                            block: found.block,
                            item: found.item,
                        })
                };
                find(&own_labels, None).or_else(|| {
                    base_labels
                        .as_ref()
                        .and_then(|(base, rows)| find(rows, Some(base)))
                })
            };
            RaceTraitFact {
                key: row.key,
                title,
                entry: row.entry,
                anchor,
            }
        })
        .collect();
    RaceRecord {
        id: Some(id.clone()),
        base_race: fields.base_race.clone(),
        values,
        traits,
        alternates,
        relations_checked: fields.relations_checked,
    }
}

/// What a relation gives on top of the trait's own `gives`: its values take the place of the
/// trait's, its senses and traits are added.
fn merge_gives(own: Option<RaceGives>, row: Option<RaceGives>) -> Option<RaceGives> {
    match (own, row) {
        (Some(own), Some(row)) => {
            let mut values = row.values.over(&own.values);
            values.senses = merge_senses(own.values.senses, row.values.senses);
            let mut traits = own.traits;
            for id in row.traits {
                if !traits.contains(&id) {
                    traits.push(id);
                }
            }
            Some(RaceGives { values, traits })
        }
        (own, row) => row.or(own),
    }
}

/// Both lists of senses; of a sense in both, the longer range counts.
fn merge_senses(mut senses: Vec<Sense>, more: Vec<Sense>) -> Vec<Sense> {
    for sense in more {
        match senses.iter_mut().find(|row| row.sense == sense.sense) {
            Some(row) => row.range = row.range.max(sense.range),
            None => senses.push(sense),
        }
    }
    senses
}

/// The values of the card that a race does not state.
fn not_stated(values: &RaceValues) -> Vec<&'static str> {
    [
        (
            "ability_modifiers",
            values.ability_modifiers.is_none() && values.ability_choice.is_none(),
        ),
        ("size", values.size.is_none()),
        ("speeds", values.speeds.is_empty()),
        ("creature_type", values.creature_type.is_none()),
        ("languages", values.languages.is_empty()),
    ]
    .into_iter()
    .filter_map(|(name, missing)| missing.then_some(name))
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use cast_iron_schema::race::{AlternateFor, RaceTrait, Speeds, TextAlternate};
    use cast_iron_schema::{Inline, ParagraphStyle, RacialTraitFields};

    fn id(value: &str) -> EntryId {
        EntryId::parse(value).unwrap()
    }

    fn entry(path: &str, kind: EntryKind, fields: TypedFields, body: Vec<Block>) -> RuleEntry {
        RuleEntry {
            id: id(path),
            kind,
            title: path.rsplit('/').next().unwrap().to_string(),
            aon: None,
            source_ids: vec!["book".into()],
            sources: vec![],
            expanded_in: vec![],
            stat_sets: vec![],
            stat_terms: vec![],
            section: vec![],
            parent: None,
            body,
            fields,
            tags: vec![],
            race_group: None,
            affliction: None,
            trap: None,
            weapon: None,
            armor: None,
            price_cp: None,
            links: vec![],
            provenance: vec![],
            license_refs: vec![],
            relations: vec![],
        }
    }

    fn labelled_paragraph(label: &str) -> Block {
        Block::Paragraph {
            style: ParagraphStyle::Normal,
            content: vec![
                Inline::Strong {
                    c: vec![Inline::text(label)],
                },
                Inline::text(" Text."),
            ],
        }
    }

    fn sense(sense: &str, range: Option<u16>) -> Sense {
        Sense {
            sense: sense.into(),
            range,
        }
    }

    fn gives(senses: Vec<Sense>) -> RaceGives {
        RaceGives {
            values: RaceValues {
                senses,
                ..Default::default()
            },
            traits: vec![],
        }
    }

    fn speed(land: u16) -> RaceValues {
        RaceValues {
            speeds: Speeds {
                land: Some(land),
                ..Default::default()
            },
            ..Default::default()
        }
    }

    fn entries() -> Vec<RuleEntry> {
        let drow = RaceFields {
            values: RaceValues {
                size: Some("medium".into()),
                ..speed(30)
            },
            traits: vec![
                RaceTrait {
                    key: "ability-scores".into(),
                    ..Default::default()
                },
                RaceTrait {
                    key: "poison-use".into(),
                    title: Some("Poison Use".into()),
                    entry: None,
                },
            ],
            relations_checked: true,
            ..Default::default()
        };
        let noble = RaceFields {
            base_race: Some(id("ref/race/drow")),
            values: speed(20),
            traits: vec![RaceTrait {
                key: "magic".into(),
                title: Some("Magic".into()),
                entry: None,
            }],
            alternates: vec![TextAlternate {
                title: "Blind".into(),
                replaces: vec!["magic".into()],
                ..Default::default()
            }],
            ..Default::default()
        };
        let trait_fields = RacialTraitFields {
            alternate: true,
            requires: vec![sense("low-light vision", None)],
            gives: Some(gives(vec![sense("darkvision", Some(60))])),
            alternate_for: vec![AlternateFor {
                race: id("ref/race/noble"),
                replaces: vec!["magic".into()],
                changes: vec![],
                note: None,
                gives: Some(gives(vec![
                    sense("darkvision", Some(90)),
                    sense("scent", None),
                ])),
            }],
        };
        vec![
            entry(
                "ref/race/drow",
                EntryKind::Race,
                TypedFields::Race(Box::new(drow)),
                vec![
                    labelled_paragraph("+2 Dexterity:"),
                    labelled_paragraph("Poison Use (Ex):"),
                ],
            ),
            entry(
                "ref/race/noble",
                EntryKind::Race,
                TypedFields::Race(Box::new(noble)),
                vec![labelled_paragraph("Magic:")],
            ),
            entry("ref/race/orc", EntryKind::Race, TypedFields::None, vec![]),
            entry(
                "ref/racial-trait/dusk",
                EntryKind::RacialTrait,
                TypedFields::RacialTrait(trait_fields),
                vec![],
            ),
        ]
    }

    #[test]
    fn the_facts_are_turned_around_filled_in_and_taken_out_of_the_entries() {
        let mut entries = entries();
        let facts = take(&mut entries);
        for entry in &entries {
            match &entry.fields {
                TypedFields::RacialTrait(fields) => assert_eq!(
                    *fields,
                    RacialTraitFields {
                        alternate: true,
                        ..Default::default()
                    }
                ),
                fields => assert_eq!(*fields, TypedFields::None),
            }
        }
        let index = facts.index.unwrap();
        assert_eq!(index.races.len(), 2);
        let noble = index.of(&id("ref/race/noble")).unwrap();
        assert_eq!(noble.values.size.as_deref(), Some("medium"));
        assert_eq!(noble.values.speeds.land, Some(20));
        assert!(!noble.relations_checked);
        let keys: Vec<&str> = noble.traits.iter().map(|row| row.key.as_str()).collect();
        assert_eq!(keys, ["ability-scores", "poison-use", "magic"]);
        let drow = Some(id("ref/race/drow"));
        assert_eq!(noble.traits[0].title, "Ability Scores");
        assert_eq!(
            noble.traits[0].anchor,
            Some(TextAnchor {
                race: drow.clone(),
                block: 0,
                item: None
            })
        );
        assert_eq!(noble.traits[1].anchor.as_ref().unwrap().block, 1);
        assert_eq!(
            noble.traits[2].anchor,
            Some(TextAnchor {
                race: None,
                block: 0,
                item: None
            })
        );
        let titles: Vec<&str> = noble
            .alternates
            .iter()
            .map(|row| row.title.as_str())
            .collect();
        assert_eq!(titles, ["Blind", "dusk"]);
        let dusk = &noble.alternates[1];
        assert_eq!(dusk.requires, [sense("low-light vision", None)]);
        assert_eq!(
            dusk.gives.as_ref().unwrap().values.senses,
            [sense("darkvision", Some(90)), sense("scent", None)]
        );
        assert_eq!(
            facts.notes,
            [
                "race facts: 3 races, 2 with facts; relations checked for 1, not checked for 2; see race-facts.tsv"
            ]
        );
        assert!(
            facts
                .report
                .contains("ref/race/drow\ttrue\tability_modifiers, creature_type, languages")
        );
    }

    #[test]
    fn a_library_without_race_facts_gets_no_file() {
        let mut entries = vec![entry(
            "ref/race/orc",
            EntryKind::Race,
            TypedFields::None,
            vec![],
        )];
        assert!(take(&mut entries).index.is_none());
    }
}
