//! The statistics of afflictions and traps, read from their printed rows (#670).
//!
//! The reader is strict. Every value has a closed list or a closed grammar; a row outside it
//! gives no value and is reported. A missing label, or a printed dash, gives no value and no
//! report. See `docs/corpus-format.md`, "Affliction and trap statistics".

use crate::printed_rows::{Refusal, Row, row, rows};
use cast_iron_corpus::AFFLICTION_TYPES;
use cast_iron_schema::{AfflictionFields, ChallengeRating, EntryKind, RuleEntry, TrapFields};

/// The last word of a delivery: how the affliction reaches its victim. `Sting-injury` and
/// `Contact, inhaled, or injury` end in one; `bite` and `Regional curse` do not.
const DELIVERY_METHODS: [&str; 8] = [
    "contact",
    "gaze",
    "ingested",
    "ingestion",
    "inhaled",
    "injury",
    "spell",
    "touch",
];
const ADDICTION_LEVELS: [&str; 4] = ["minor", "moderate", "major", "severe"];
const SAVES: [&str; 3] = ["Fortitude", "Reflex", "Will"];
const TIME_UNITS: [&str; 7] = ["round", "minute", "hour", "day", "week", "month", "year"];
const ABILITIES: [&str; 6] = [
    "Strength",
    "Dexterity",
    "Constitution",
    "Intelligence",
    "Wisdom",
    "Charisma",
];
const TRAP_TYPES: [&str; 5] = [
    "magic",
    "mechanical",
    "technological",
    "magic and technological",
    "mechanical and technological",
];
const TRIGGERS: [&str; 6] = ["location", "proximity", "sight", "sound", "touch", "visual"];
/// A technological trigger is printed with a second one: `genetic, proximity`.
const EXTRA_TRIGGERS: [&str; 1] = ["genetic"];
const RESETS: [&str; 4] = ["none", "manual", "repair", "automatic"];

/// Sets [`RuleEntry::affliction`] or [`RuleEntry::trap`] of `entry` from its body, and adds the
/// rows it refuses to `refused`. Other kinds are left as they are.
pub fn read(entry: &mut RuleEntry, refused: &mut Vec<Refusal>) {
    match entry.kind {
        EntryKind::Affliction => {
            let fields = affliction(&mut Reader::new(entry, refused));
            entry.affliction = (fields != AfflictionFields::default()).then(|| Box::new(fields));
        }
        EntryKind::Trap => {
            let fields = trap(&mut Reader::new(entry, refused));
            entry.trap = (fields != TrapFields::default()).then(|| Box::new(fields));
        }
        _ => {}
    }
}

struct Reader<'a> {
    entry: &'a RuleEntry,
    rows: Vec<Row>,
    refused: &'a mut Vec<Refusal>,
}

impl<'a> Reader<'a> {
    fn new(entry: &'a RuleEntry, refused: &'a mut Vec<Refusal>) -> Self {
        Reader {
            entry,
            rows: rows(&entry.body),
            refused,
        }
    }

    /// The first row with one of `labels`; a printed dash states that there is no value.
    fn row(&self, labels: &[&str]) -> Option<Row> {
        row(&self.rows, labels)
            .filter(|row| !matches!(row.value.as_str(), "—" | "–" | "-"))
            .cloned()
    }

    fn refuse(&mut self, row: &Row, reason: &'static str) {
        self.refused.push(Refusal {
            id: self.entry.id.clone(),
            label: row.label.clone(),
            printed: row.value.clone(),
            reason,
        });
    }

    /// The value that `parse` reads from `row`, or a refusal.
    fn parse<T>(
        &mut self,
        row: &Row,
        parse: impl FnOnce(&str) -> Option<T>,
        reason: &'static str,
    ) -> Option<T> {
        let value = parse(&row.value);
        if value.is_none() {
            self.refuse(row, reason);
        }
        value
    }

    /// [`Self::parse`] of the first row with one of `labels`, if the body prints one.
    fn value<T>(
        &mut self,
        labels: &[&str],
        parse: impl FnOnce(&str) -> Option<T>,
        reason: &'static str,
    ) -> Option<T> {
        let row = self.row(labels)?;
        self.parse(&row, parse, reason)
    }

    /// A value kept as printed, when `accepts` holds.
    fn text(
        &mut self,
        labels: &[&str],
        accepts: impl FnOnce(&str) -> bool,
        reason: &'static str,
    ) -> Option<String> {
        self.value(
            labels,
            |value| accepts(value).then(|| value.to_string()),
            reason,
        )
    }
}

/// What a `Type` row names.
enum Type {
    /// An affliction type, with the parenthesis that follows it.
    Affliction(&'static str, Option<String>),
    Madness,
    /// No affliction type: a drug's row says how it is taken.
    Other,
}

fn type_of(printed: &str) -> Type {
    let (head, note) = split_note(printed);
    let head = head.to_lowercase();
    if matches!(head.as_str(), "lesser madness" | "greater madness") {
        return Type::Madness;
    }
    match AFFLICTION_TYPES.into_iter().find(|kind| *kind == head) {
        Some(kind) => Type::Affliction(kind, note.map(str::to_string)),
        None => Type::Other,
    }
}

/// `proximity (alarm)` as `proximity` and `alarm`.
fn split_note(printed: &str) -> (&str, Option<&str>) {
    match printed
        .strip_suffix(')')
        .and_then(|rest| rest.split_once(" ("))
    {
        Some((head, note)) => (head, Some(note)),
        None => (printed, None),
    }
}

fn is_delivery(printed: &str) -> bool {
    let last = printed
        .rsplit([' ', '-', '—', '–', ','])
        .next()
        .unwrap_or_default()
        .to_lowercase();
    DELIVERY_METHODS.contains(&last.as_str()) || printed.eq_ignore_ascii_case("variable")
}

fn affliction(reader: &mut Reader) -> AfflictionFields {
    let mut fields = AfflictionFields::default();
    let type_row = reader.row(&["Type"]);
    let printed_type = type_row.as_ref().map(|row| type_of(&row.value));

    let addiction_row = reader.row(&["Addiction"]);
    let named = match printed_type {
        Some(Type::Affliction(kind, _)) => Some(kind),
        Some(Type::Madness) => Some("insanity"),
        // A drug prints no affliction type, and its `Addiction` row says what it is.
        Some(Type::Other) | None if addiction_row.is_some() => Some("addiction"),
        Some(Type::Other) => {
            let row = type_row.as_ref().expect("a type has a row");
            reader.refuse(row, "not an affliction type");
            None
        }
        None => None,
    };
    if let Some(kind) = named {
        // The type tag stays, so the two must agree.
        let tagged = reader.entry.tags.iter().any(|tag| tag == kind);
        match type_row.as_ref().or(addiction_row.as_ref()) {
            Some(row) if !tagged => reader.refuse(row, "disagrees with the type tag"),
            _ => fields.affliction_type = Some(kind.to_string()),
        }
    }

    let delivery = "not a known delivery";
    fields.delivery = if reader.row(&["Contracted"]).is_some() {
        reader.text(&["Contracted"], is_delivery, delivery)
    } else {
        match (&type_row, type_row.as_ref().map(|row| type_of(&row.value))) {
            (Some(row), Some(Type::Affliction(_, Some(note)))) => {
                if is_delivery(&note) {
                    Some(note)
                } else {
                    reader.refuse(row, delivery);
                    None
                }
            }
            // A drug: the whole row. A row that names neither is already refused above.
            (Some(row), Some(Type::Other)) if addiction_row.is_some() => {
                reader.parse(row, |v| is_delivery(v).then(|| v.to_string()), delivery)
            }
            _ => None,
        }
    };

    let save = "not one saving throw and DC";
    // A drug prints `Fortitude DC: 14`, a madness `Save DC 22`.
    fields.save = match reader.row(&["Save", "Fortitude DC", "Save DC"]) {
        Some(row) if row.label.eq_ignore_ascii_case("Fortitude DC") => reader.parse(
            &row,
            |v| number(v).map(|dc| format!("Fortitude DC {dc}")),
            save,
        ),
        Some(row) if row.label.eq_ignore_ascii_case("Save DC") => {
            reader.parse(&row, |v| number(v).map(|dc| format!("DC {dc}")), save)
        }
        Some(row) => reader.parse(&row, |v| saving_throw(v).then(|| v.to_string()), save),
        None => None,
    };

    fields.onset = reader.text(
        &["Onset"],
        |v| v == "immediate" || is_duration(v),
        "not a length of time",
    );
    fields.frequency = reader.text(&["Frequency"], is_frequency, "not a plain frequency");
    fields.cure = reader.value(&["Cure"], cure, "not a number of saves");
    fields.addiction = reader.value(
        &["Addiction"],
        |v| {
            let level = v.to_lowercase();
            ADDICTION_LEVELS.contains(&level.as_str()).then_some(level)
        },
        "not an addiction level",
    );
    fields.price = reader.text(&["Price"], is_price, "not one price");
    fields.damage = reader.text(&["Damage"], is_damage, "not a list of ability damage");
    fields
}

fn trap(reader: &mut Reader) -> TrapFields {
    let trap_type = reader.value(
        &["Type"],
        |v| {
            let kind = v.to_lowercase();
            TRAP_TYPES.contains(&kind.as_str()).then_some(kind)
        },
        "not a trap type",
    );
    let cr = reader.value(
        &["CR", "Challenge rating"],
        ChallengeRating::parse,
        "not a challenge rating",
    );
    // The stat block prints `Perception: DC 20`, the paragraph form `Perception DC: 20`.
    let dc =
        |v: &str| number(v.strip_prefix("DC ").unwrap_or(v)).and_then(|n| u8::try_from(n).ok());
    let perception_dc = reader.value(&["Perception DC", "Perception"], dc, "not one DC");
    let disable_device_dc =
        reader.value(&["Disable Device DC", "Disable Device"], dc, "not one DC");
    let trigger = reader.text(
        &["Trigger"],
        |v| {
            split_note(v)
                .0
                .split(", ")
                .all(|part| TRIGGERS.contains(&part) || EXTRA_TRIGGERS.contains(&part))
        },
        "not a known trigger",
    );
    let reset = reader.text(
        &["Reset"],
        |v| RESETS.contains(&split_note(v).0),
        "not a known reset",
    );
    TrapFields {
        trap_type,
        cr,
        perception_dc,
        disable_device_dc,
        trigger,
        reset,
    }
}

/// Digits only: `u32::parse` also accepts a leading `+`.
fn number(text: &str) -> Option<u32> {
    text.bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| text.parse().ok())
        .flatten()
}

/// `4`, `1d4` or `2d6+1`.
fn is_amount(text: &str) -> bool {
    let (text, bonus) = text.split_once('+').unwrap_or((text, "0"));
    let dice = match text.split_once('d') {
        Some((count, sides)) => number(count).is_some() && number(sides).is_some(),
        None => number(text).is_some(),
    };
    dice && number(bonus).is_some()
}

/// `1 day`, `10 minutes`, `1d4 hours`. The unit of another amount than `1` is plural.
fn is_duration(text: &str) -> bool {
    let Some((amount, unit)) = text.split_once(' ') else {
        return false;
    };
    let singular = unit.strip_suffix('s').unwrap_or(unit);
    is_amount(amount) && TIME_UNITS.contains(&singular) && (amount == "1" || singular != unit)
}

/// `once`, a length of time, `1/day`, `1/2 days`, or `1/round for 6 rounds`.
fn is_frequency(text: &str) -> bool {
    if text == "once" || is_duration(text) {
        return true;
    }
    let (rate, length) = match text.split_once(" for ") {
        Some((rate, length)) => (rate, Some(length)),
        None => (text, None),
    };
    let rate_ok = rate.split_once('/').is_some_and(|(times, unit)| {
        number(times).is_some() && (TIME_UNITS.contains(&unit) || is_duration(unit))
    });
    rate_ok && length.is_none_or(is_duration)
}

/// `1 save`, `2 saves`, `3 consecutive saves` or `none`.
fn cure(text: &str) -> Option<String> {
    if text.eq_ignore_ascii_case("none") {
        return Some("none".into());
    }
    let (count, rest) = text.split_once(' ')?;
    let rest = rest.strip_prefix("consecutive ").unwrap_or(rest);
    let saves = if count == "1" { "save" } else { "saves" };
    (number(count).is_some() && rest == saves).then(|| text.to_string())
}

/// `Fortitude DC 14`.
fn saving_throw(text: &str) -> bool {
    text.split_once(" DC ")
        .is_some_and(|(save, dc)| SAVES.contains(&save) && number(dc).is_some())
}

/// `25 gp` or `1,500 gp`.
fn is_price(text: &str) -> bool {
    text.split_once(' ').is_some_and(|(amount, coin)| {
        matches!(coin, "cp" | "sp" | "gp" | "pp")
            && amount.starts_with(|c: char| c.is_ascii_digit())
            && amount.bytes().all(|b| b.is_ascii_digit() || b == b',')
    })
}

/// `Wisdom 1d2` or `Constitution 1d4, Wisdom 1d4`.
fn is_damage(text: &str) -> bool {
    text.split(", ").all(|part| {
        part.split_once(' ')
            .is_some_and(|(ability, amount)| ABILITIES.contains(&ability) && is_amount(amount))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use cast_iron_corpus::{Config, read_entry};
    use std::path::PathBuf;

    fn load(kind: &str, tag: &str, body: &str) -> (RuleEntry, Vec<(String, &'static str)>) {
        let text = format!(
            "+++\nid = \"ref/{kind}/a\"\nkind = \"{kind}\"\ntitle = \"A\"\nsource_ids = [\"core-rulebook\"]\ntags = [\"{tag}\"]\n\n[fields]\nkind = \"none\"\n+++\n\n{body}"
        );
        let path = PathBuf::from(format!("entries/{kind}/a.md"));
        let mut entry = read_entry(&path, &text, &Config::default()).unwrap();
        let mut refused = Vec::new();
        read(&mut entry, &mut refused);
        let refused = refused.into_iter().map(|r| (r.label, r.reason)).collect();
        (entry, refused)
    }

    fn some(value: &str) -> Option<String> {
        Some(value.to_string())
    }

    #[test]
    fn a_poison_reads_the_same_in_both_forms() {
        let block = "::: statblock\nType: poison\nContracted: injury\nSave: Fortitude DC 14\nOnset: —\nFrequency: 1/round for 4 rounds\nEffect: 1d2 Dex damage\nCure: 1 save\n:::\n";
        let paragraphs = "**Type:** Poison (Sting-injury)\n\n**Save:** Fortitude DC 14\n\n**Frequency:** 1/round for 4 rounds\n\n**Effect:** 1d2 Dex damage\n\n**Cure:** 1 save\n";
        for (body, delivery) in [(block, "injury"), (paragraphs, "Sting-injury")] {
            let (entry, refused) = load("affliction", "poison", body);
            let expected = AfflictionFields {
                affliction_type: some("poison"),
                delivery: some(delivery),
                save: some("Fortitude DC 14"),
                frequency: some("1/round for 4 rounds"),
                cure: some("1 save"),
                ..Default::default()
            };
            assert_eq!(entry.affliction.as_deref(), Some(&expected));
            assert_eq!(refused, []);
        }
    }

    #[test]
    fn a_drug_and_a_madness_read_their_own_rows() {
        let drug = "**Type:** ingested\n\n**Addiction:** minor\n\n**Fortitude DC:** 14\n\n**Price:** 25 gp\n\n**Damage:** Wisdom 1d2\n";
        let (entry, refused) = load("affliction", "addiction", drug);
        let expected = AfflictionFields {
            affliction_type: some("addiction"),
            delivery: some("ingested"),
            save: some("Fortitude DC 14"),
            addiction: some("minor"),
            price: some("25 gp"),
            damage: some("Wisdom 1d2"),
            ..Default::default()
        };
        assert_eq!(entry.affliction.as_deref(), Some(&expected));
        assert_eq!(refused, []);

        let madness = "**Type** greater madness; **Save DC** 22\\\n**Effect** text\n\nProse.\n\n### Original rules\n\n**Type** insanity; **Save** Will DC 20\\\n**Onset** 1 day\n";
        let (entry, refused) = load("affliction", "insanity", madness);
        let expected = AfflictionFields {
            affliction_type: some("insanity"),
            save: some("DC 22"),
            ..Default::default()
        };
        assert_eq!(entry.affliction.as_deref(), Some(&expected));
        assert_eq!(refused, []);
    }

    #[test]
    fn a_row_outside_its_grammar_gives_no_value_and_is_reported() {
        let body = "**Type:** Curse (bite)\n\n**Save:** Fortitude DC 13 (see text)\n\n**Onset:** 10 minute\n\n**Frequency:** 1/round fo 6 rounds\n\n**Cure:** 2 consecutive saves or amputation\n\n**Addiction:** special\n\n**Price:** varies\n\n**Damage:** see Effects\n";
        let (entry, refused) = load("affliction", "curse", body);
        assert_eq!(entry.affliction.unwrap().affliction_type, some("curse"));
        let labels: Vec<&str> = refused.iter().map(|(label, _)| label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "Type",
                "Save",
                "Onset",
                "Frequency",
                "Cure",
                "Addiction",
                "Price",
                "Damage"
            ]
        );
    }

    #[test]
    fn a_type_that_disagrees_with_the_tag_is_refused() {
        let (entry, refused) = load("affliction", "disease", "**Type:** Poison\n");
        assert_eq!(entry.affliction, None);
        assert_eq!(refused, [("Type".into(), "disagrees with the type tag")]);
    }

    #[test]
    fn a_trap_reads_both_forms() {
        let block = "::: statblock\nType: mechanical\nCR: 1/3\nPerception: DC 20\nDisable Device: DC 25\nTrigger: location\nReset: repair\n:::\n";
        let (entry, refused) = load("trap", "mechanical", block);
        let expected = TrapFields {
            trap_type: some("mechanical"),
            cr: ChallengeRating::parse("1/3"),
            perception_dc: Some(20),
            disable_device_dc: Some(25),
            trigger: some("location"),
            reset: some("repair"),
        };
        assert_eq!(entry.trap.as_deref(), Some(&expected));
        assert_eq!(refused, []);

        let paragraphs = "**Type:** Magic\n\n**Challenge rating:** 3\n\n**Perception DC:** 27\n\n**Disable Device DC:** +2\n\n**Trigger:** proximity (alarm)\n\n**Reset:** automatic (1 minute; see text)\n";
        let (entry, refused) = load("trap", "magic", paragraphs);
        let expected = TrapFields {
            trap_type: some("magic"),
            cr: ChallengeRating::parse("3"),
            perception_dc: Some(27),
            trigger: some("proximity (alarm)"),
            reset: some("automatic (1 minute; see text)"),
            ..Default::default()
        };
        assert_eq!(entry.trap.as_deref(), Some(&expected));
        assert_eq!(refused, [("Disable Device DC".into(), "not one DC")]);
    }

    /// The body owns the values: a corpus file cannot state one as a key.
    #[test]
    fn a_corpus_file_cannot_hold_a_statistic() {
        let text = "+++\nid = \"ref/trap/a\"\nkind = \"trap\"\ntitle = \"A\"\n\n[fields]\nkind = \"none\"\nreset = \"none\"\n+++\n";
        let error = read_entry(
            &PathBuf::from("entries/trap/a.md"),
            text,
            &Config::default(),
        )
        .unwrap_err();
        assert!(
            error.to_string().contains("unexpected field `reset`"),
            "{error}"
        );
    }
}
