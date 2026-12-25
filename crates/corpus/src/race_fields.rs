//! Reading and writing of the race facts (phynics/cast-iron-data#663) and of the spell summary
//! line (phynics/cast-iron-data#669) in `[fields]`.
//!
//! The reader refuses a wrong shape and an unknown key. A word outside a closed list is an error
//! that names the list. What needs another entry is in [`crate::check_race`].

use crate::check::{CREATURE_TYPES, SIZE_CATEGORIES};
use crate::error::{Error, Result};
use crate::tomlutil;
use cast_iron_schema::race::{
    ABILITIES, AbilityScores, AlternateFor, FLY_MANEUVERABILITIES, RaceFields, RaceGives,
    RaceTrait, RaceValues, SENSES, SPEED_NAMES, Sense, Speeds, TextAlternate,
};
use cast_iron_schema::{EntryId, RacialTraitFields, SpellSummary};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;

/// The keys of `[fields]` of a race, in the order that the writer uses.
pub(crate) const RACE_KEYS: &[&str] = &[
    "kind",
    "base_race",
    "ability_modifiers",
    "ability_choice",
    "ability_choice_from",
    "ability_note",
    "size",
    "speeds",
    "fly_maneuverability",
    "creature_type",
    "subtypes",
    "senses",
    "languages",
    "bonus_languages",
    "bonus_languages_any",
    "traits",
    "alternates",
    "relations_checked",
];

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct RawValues {
    ability_modifiers: Option<BTreeMap<String, i8>>,
    ability_choice: Option<u8>,
    #[serde(default)]
    ability_choice_from: Vec<String>,
    ability_note: Option<String>,
    size: Option<String>,
    #[serde(default)]
    speeds: BTreeMap<String, u16>,
    fly_maneuverability: Option<String>,
    creature_type: Option<String>,
    #[serde(default)]
    subtypes: Vec<String>,
    #[serde(default)]
    senses: Vec<RawSense>,
    #[serde(default)]
    languages: Vec<String>,
    #[serde(default)]
    bonus_languages: Vec<String>,
    #[serde(default)]
    bonus_languages_any: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSense {
    sense: String,
    range: Option<u16>,
}

// `flatten` would hide an unknown key, so the keys of the values are listed again.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawGives {
    ability_modifiers: Option<BTreeMap<String, i8>>,
    ability_choice: Option<u8>,
    #[serde(default)]
    ability_choice_from: Vec<String>,
    ability_note: Option<String>,
    size: Option<String>,
    #[serde(default)]
    speeds: BTreeMap<String, u16>,
    fly_maneuverability: Option<String>,
    creature_type: Option<String>,
    #[serde(default)]
    subtypes: Vec<String>,
    #[serde(default)]
    senses: Vec<RawSense>,
    #[serde(default)]
    languages: Vec<String>,
    #[serde(default)]
    bonus_languages: Vec<String>,
    #[serde(default)]
    bonus_languages_any: bool,
    #[serde(default)]
    traits: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawTrait {
    key: String,
    title: Option<String>,
    entry: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawTextAlternate {
    title: String,
    #[serde(default)]
    replaces: Vec<String>,
    #[serde(default)]
    changes: Vec<String>,
    note: Option<String>,
    #[serde(default)]
    requires: Vec<RawSense>,
    gives: Option<RawGives>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawAlternateFor {
    race: String,
    #[serde(default)]
    replaces: Vec<String>,
    #[serde(default)]
    changes: Vec<String>,
    note: Option<String>,
    gives: Option<RawGives>,
}

/// Where a value stands, for an error.
#[derive(Clone, Copy)]
struct At<'a> {
    path: &'a Path,
    line: usize,
}

impl At<'_> {
    fn error(self, message: impl Into<String>) -> Error {
        Error::new(self.path, self.line, message.into())
    }

    fn word(self, key: &str, value: &str, list: &str, words: &[&str]) -> Result<()> {
        if words.contains(&value) {
            return Ok(());
        }
        Err(self.error(format!(
            "`{key}` {value:?} is not in the closed list `{list}`: {}",
            words.join(", ")
        )))
    }

    fn id(self, key: &str, value: &str) -> Result<EntryId> {
        EntryId::parse(value).map_err(|error| self.error(format!("`{key}`: {error}")))
    }

    /// Reads a table or an array of tables; an unknown key or a wrong type is an error.
    fn value<T: serde::de::DeserializeOwned>(self, key: &str, value: &toml::Value) -> Result<T> {
        value.clone().try_into::<T>().map_err(|error| {
            self.error(format!(
                "`{key}`: {}",
                error.to_string().trim().replace('\n', " ")
            ))
        })
    }

    fn senses(self, key: &str, raw: Vec<RawSense>) -> Result<Vec<Sense>> {
        raw.into_iter()
            .map(|raw| {
                self.word(key, &raw.sense, "SENSES", &SENSES)?;
                Ok(Sense {
                    sense: raw.sense,
                    range: raw.range,
                })
            })
            .collect()
    }

    fn values(self, raw: RawValues) -> Result<RaceValues> {
        let ability_modifiers = raw
            .ability_modifiers
            .map(|map| {
                let mut scores = AbilityScores::default();
                for (name, value) in map {
                    self.word("ability_modifiers", &name, "ABILITIES", &ABILITIES)?;
                    if let Some(slot) = scores.slot(&name) {
                        *slot = Some(value);
                    }
                }
                Ok::<_, Error>(scores)
            })
            .transpose()?;
        let mut speeds = Speeds::default();
        for (name, value) in raw.speeds {
            self.word("speeds", &name, "SPEED_NAMES", &SPEED_NAMES)?;
            if let Some(slot) = speeds.slot(&name) {
                *slot = Some(value);
            }
        }
        for name in &raw.ability_choice_from {
            self.word("ability_choice_from", name, "ABILITIES", &ABILITIES)?;
        }
        if let Some(size) = &raw.size {
            self.word("size", size, "SIZE_CATEGORIES", &SIZE_CATEGORIES)?;
        }
        if let Some(kind) = &raw.creature_type {
            self.word("creature_type", kind, "CREATURE_TYPES", &CREATURE_TYPES)?;
        }
        if let Some(maneuverability) = &raw.fly_maneuverability {
            self.word(
                "fly_maneuverability",
                maneuverability,
                "FLY_MANEUVERABILITIES",
                &FLY_MANEUVERABILITIES,
            )?;
        }
        Ok(RaceValues {
            ability_modifiers,
            ability_choice: raw.ability_choice,
            ability_choice_from: raw.ability_choice_from,
            ability_note: raw.ability_note,
            size: raw.size,
            speeds,
            fly_maneuverability: raw.fly_maneuverability,
            creature_type: raw.creature_type,
            subtypes: raw.subtypes,
            senses: self.senses("senses", raw.senses)?,
            languages: raw.languages,
            bonus_languages: raw.bonus_languages,
            bonus_languages_any: raw.bonus_languages_any,
        })
    }

    fn gives(self, raw: Option<RawGives>) -> Result<Option<RaceGives>> {
        let Some(raw) = raw else {
            return Ok(None);
        };
        let traits = raw
            .traits
            .iter()
            .map(|value| self.id("gives.traits", value))
            .collect::<Result<_>>()?;
        let values = self.values(RawValues {
            ability_modifiers: raw.ability_modifiers,
            ability_choice: raw.ability_choice,
            ability_choice_from: raw.ability_choice_from,
            ability_note: raw.ability_note,
            size: raw.size,
            speeds: raw.speeds,
            fly_maneuverability: raw.fly_maneuverability,
            creature_type: raw.creature_type,
            subtypes: raw.subtypes,
            senses: raw.senses,
            languages: raw.languages,
            bonus_languages: raw.bonus_languages,
            bonus_languages_any: raw.bonus_languages_any,
        })?;
        Ok(Some(RaceGives { values, traits }))
    }
}

pub(crate) fn read_race(
    path: &Path,
    table: &toml::Table,
    line: &dyn Fn(&str) -> usize,
) -> Result<RaceFields> {
    let at = |key: &str| At {
        path,
        line: line(key),
    };
    // One key at a time, so that an error names the line of its key.
    let mut values = RaceValues::default();
    for key in table.keys() {
        if matches!(
            key.as_str(),
            "kind" | "base_race" | "traits" | "alternates" | "relations_checked"
        ) {
            continue;
        }
        let mut one = toml::Table::new();
        one.insert(key.clone(), table[key].clone());
        let raw: RawValues = at(key).value(key, &toml::Value::Table(one))?;
        values = at(key).values(raw)?.over(&values);
    }
    let base_race = match table.get("base_race") {
        None => None,
        Some(value) => {
            let text: String = at("base_race").value("base_race", value)?;
            Some(at("base_race").id("base_race", &text)?)
        }
    };
    let traits = match table.get("traits") {
        None => Vec::new(),
        Some(value) => at("traits")
            .value::<Vec<RawTrait>>("traits", value)?
            .into_iter()
            .map(|raw| {
                Ok(RaceTrait {
                    key: raw.key,
                    title: raw.title,
                    entry: raw
                        .entry
                        .map(|entry| at("traits").id("traits.entry", &entry))
                        .transpose()?,
                })
            })
            .collect::<Result<_>>()?,
    };
    let alternates = match table.get("alternates") {
        None => Vec::new(),
        Some(value) => {
            let at = at("alternates");
            at.value::<Vec<RawTextAlternate>>("alternates", value)?
                .into_iter()
                .map(|raw| {
                    Ok(TextAlternate {
                        title: raw.title,
                        replaces: raw.replaces,
                        changes: raw.changes,
                        note: raw.note,
                        requires: at.senses("requires", raw.requires)?,
                        gives: at.gives(raw.gives)?,
                    })
                })
                .collect::<Result<_>>()?
        }
    };
    let relations_checked = match table.get("relations_checked") {
        None => false,
        Some(value) => at("relations_checked").value("relations_checked", value)?,
    };
    Ok(RaceFields {
        base_race,
        values,
        traits,
        alternates,
        relations_checked,
    })
}

pub(crate) fn read_alternate(
    path: &Path,
    table: &toml::Table,
    line: &dyn Fn(&str) -> usize,
    alternate: bool,
) -> Result<RacialTraitFields> {
    let at = |key: &str| At {
        path,
        line: line(key),
    };
    let alternate_for = match table.get("alternate_for") {
        None => Vec::new(),
        Some(value) => {
            let at = at("alternate_for");
            at.value::<Vec<RawAlternateFor>>("alternate_for", value)?
                .into_iter()
                .map(|raw| {
                    Ok(AlternateFor {
                        race: at.id("alternate_for.race", &raw.race)?,
                        replaces: raw.replaces,
                        changes: raw.changes,
                        note: raw.note,
                        gives: at.gives(raw.gives)?,
                    })
                })
                .collect::<Result<_>>()?
        }
    };
    let requires = match table.get("requires") {
        None => Vec::new(),
        Some(value) => {
            let at = at("requires");
            at.senses("requires", at.value("requires", value)?)?
        }
    };
    let gives = match table.get("gives") {
        None => None,
        Some(value) => {
            let at = at("gives");
            at.gives(Some(at.value("gives", value)?))?
        }
    };
    Ok(RacialTraitFields {
        alternate,
        alternate_for,
        requires,
        gives,
    })
}

pub(crate) fn read_summary(
    path: &Path,
    table: &toml::Table,
    line: usize,
) -> Result<Option<SpellSummary>> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Raw {
        text: String,
        publication: Option<String>,
        page: Option<String>,
        #[serde(default)]
        written: bool,
    }
    let Some(value) = table.get("summary") else {
        return Ok(None);
    };
    let raw: Raw = At { path, line }.value("summary", value)?;
    Ok(Some(SpellSummary {
        text: raw.text,
        publication: raw.publication,
        page: raw.page,
        written: raw.written,
    }))
}

/// `{ a, b }`.
fn inline(parts: &[String]) -> String {
    if parts.is_empty() {
        "{}".to_string()
    } else {
        format!("{{ {} }}", parts.join(", "))
    }
}

/// `key = [` with one row on each line.
fn write_rows(out: &mut String, key: &str, rows: &[String]) {
    if rows.is_empty() {
        return;
    }
    out.push_str(key);
    out.push_str(" = [\n");
    for row in rows {
        out.push_str("  ");
        out.push_str(row);
        out.push_str(",\n");
    }
    out.push_str("]\n");
}

fn part(key: &str, value: &str) -> String {
    format!("{key} = {}", tomlutil::string(value))
}

fn optional_part(parts: &mut Vec<String>, key: &str, value: &Option<String>) {
    if let Some(value) = value {
        parts.push(part(key, value));
    }
}

fn list_part(parts: &mut Vec<String>, key: &str, values: &[String]) {
    if !values.is_empty() {
        parts.push(format!("{key} = {}", tomlutil::string_array(values)));
    }
}

fn sense(sense: &Sense) -> String {
    let mut parts = vec![part("sense", &sense.sense)];
    if let Some(range) = sense.range {
        parts.push(format!("range = {range}"));
    }
    inline(&parts)
}

fn senses_part(parts: &mut Vec<String>, key: &str, values: &[Sense]) {
    if !values.is_empty() {
        let values: Vec<String> = values.iter().map(sense).collect();
        parts.push(format!("{key} = [{}]", values.join(", ")));
    }
}

/// The values as `key = value` parts, in canonical order.
fn value_parts(values: &RaceValues) -> Vec<String> {
    let mut parts = Vec::new();
    if let Some(scores) = &values.ability_modifiers {
        let scores: Vec<String> = ABILITIES
            .iter()
            .zip(scores.values())
            .filter_map(|(name, value)| Some(format!("{name} = {}", value?)))
            .collect();
        parts.push(format!("ability_modifiers = {}", inline(&scores)));
    }
    if let Some(choice) = values.ability_choice {
        parts.push(format!("ability_choice = {choice}"));
    }
    list_part(
        &mut parts,
        "ability_choice_from",
        &values.ability_choice_from,
    );
    optional_part(&mut parts, "ability_note", &values.ability_note);
    optional_part(&mut parts, "size", &values.size);
    if !values.speeds.is_empty() {
        let speeds: Vec<String> = SPEED_NAMES
            .iter()
            .zip(values.speeds.values())
            .filter_map(|(name, value)| Some(format!("{name} = {}", value?)))
            .collect();
        parts.push(format!("speeds = {}", inline(&speeds)));
    }
    optional_part(
        &mut parts,
        "fly_maneuverability",
        &values.fly_maneuverability,
    );
    optional_part(&mut parts, "creature_type", &values.creature_type);
    list_part(&mut parts, "subtypes", &values.subtypes);
    senses_part(&mut parts, "senses", &values.senses);
    list_part(&mut parts, "languages", &values.languages);
    list_part(&mut parts, "bonus_languages", &values.bonus_languages);
    if values.bonus_languages_any {
        parts.push("bonus_languages_any = true".to_string());
    }
    parts
}

fn gives_part(parts: &mut Vec<String>, gives: &Option<RaceGives>) {
    let Some(gives) = gives else { return };
    let mut inner = value_parts(&gives.values);
    let traits: Vec<String> = gives.traits.iter().map(|id| id.to_string()).collect();
    list_part(&mut inner, "traits", &traits);
    parts.push(format!("gives = {}", inline(&inner)));
}

pub(crate) fn write_race(out: &mut String, fields: &RaceFields) {
    if let Some(base) = &fields.base_race {
        out.push_str(&part("base_race", base.as_str()));
        out.push('\n');
    }
    for line in value_parts(&fields.values) {
        out.push_str(&line);
        out.push('\n');
    }
    let traits: Vec<String> = fields
        .traits
        .iter()
        .map(|row| {
            let mut parts = vec![part("key", &row.key)];
            optional_part(&mut parts, "title", &row.title);
            if let Some(entry) = &row.entry {
                parts.push(part("entry", entry.as_str()));
            }
            inline(&parts)
        })
        .collect();
    write_rows(out, "traits", &traits);
    let alternates: Vec<String> = fields
        .alternates
        .iter()
        .map(|row| {
            let mut parts = vec![part("title", &row.title)];
            list_part(&mut parts, "replaces", &row.replaces);
            list_part(&mut parts, "changes", &row.changes);
            optional_part(&mut parts, "note", &row.note);
            senses_part(&mut parts, "requires", &row.requires);
            gives_part(&mut parts, &row.gives);
            inline(&parts)
        })
        .collect();
    write_rows(out, "alternates", &alternates);
    if fields.relations_checked {
        out.push_str("relations_checked = true\n");
    }
}

pub(crate) fn write_alternate(out: &mut String, fields: &RacialTraitFields) {
    let rows: Vec<String> = fields
        .alternate_for
        .iter()
        .map(|row| {
            let mut parts = vec![part("race", row.race.as_str())];
            list_part(&mut parts, "replaces", &row.replaces);
            list_part(&mut parts, "changes", &row.changes);
            optional_part(&mut parts, "note", &row.note);
            gives_part(&mut parts, &row.gives);
            inline(&parts)
        })
        .collect();
    write_rows(out, "alternate_for", &rows);
    let mut parts = Vec::new();
    senses_part(&mut parts, "requires", &fields.requires);
    gives_part(&mut parts, &fields.gives);
    for line in parts {
        out.push_str(&line);
        out.push('\n');
    }
}

pub(crate) fn write_summary(out: &mut String, summary: &SpellSummary) {
    let mut parts = vec![part("text", &summary.text)];
    optional_part(&mut parts, "publication", &summary.publication);
    optional_part(&mut parts, "page", &summary.page);
    if summary.written {
        parts.push("written = true".to_string());
    }
    out.push_str(&format!("summary = {}\n", inline(&parts)));
}
