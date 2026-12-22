//! The statistics of a creature that has no typed `hp`, read from its printed text (#926): the
//! type line, the defense, offense and statistics rows.
//!
//! The reader is strict. Type, subtypes, size and alignment must be values that the typed
//! creatures already use, so that a badly read line cannot add a filter value. A typed field is
//! never replaced. See `docs/corpus-format.md`, "Creature statistics".

use crate::printed_rows::{Reader, Refusal, Row, is_dash, value_text};
use cast_iron_schema::headings::plain_text;
use cast_iron_schema::stat_sets::first_stat_set_region;
use cast_iron_schema::{Block, CreatureFields, Inline, RuleEntry, TypedFields};
use std::collections::{BTreeMap, BTreeSet};

const SIZES: [&str; 9] = [
    "Fine",
    "Diminutive",
    "Tiny",
    "Small",
    "Medium",
    "Large",
    "Huge",
    "Gargantuan",
    "Colossal",
];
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
/// The sections of a stat block. `Tactics` prints other numbers (base statistics), and the
/// sections after the statistics describe the creature.
const SECTIONS: [&str; 3] = ["Defense", "Offense", "Statistics"];
const ABILITIES: [&str; 6] = ["Str", "Dex", "Con", "Int", "Wis", "Cha"];

/// The creature types and subtypes that the typed creatures use, by their lower case form.
struct Vocabulary {
    types: BTreeSet<String>,
    subtypes: BTreeMap<String, String>,
}

/// Fills the missing fields of each creature that has no typed `hp`, and adds what it refuses to
/// `refused`.
pub fn read(entries: &mut [RuleEntry], refused: &mut Vec<Refusal>) {
    let mut known = Vocabulary {
        types: BTreeSet::new(),
        subtypes: BTreeMap::new(),
    };
    for entry in entries.iter() {
        let TypedFields::Creature(fields) = &entry.fields else {
            continue;
        };
        if fields.hp.is_none() {
            continue;
        }
        known.types.extend(fields.creature_type.clone());
        for subtype in &fields.subtypes {
            // A printed choice (`cold or fire`) is not a subtype of its own.
            if !subtype.contains(',') && !subtype.contains(" or ") {
                known
                    .subtypes
                    .entry(subtype.to_lowercase())
                    .or_insert_with(|| subtype.clone());
            }
        }
    }
    for entry in entries {
        let TypedFields::Creature(fields) = &entry.fields else {
            continue;
        };
        if fields.hp.is_some() {
            continue;
        }
        let mut fields = fields.clone();
        let printed = Printed::of(&entry.body);
        let mut reader = Reader::new(&entry.id, printed.rows, refused);
        type_line(&mut reader, &printed.lines, &known, &mut fields);
        statistics(&mut reader, &mut fields);
        entry.fields = TypedFields::Creature(fields);
    }
}

/// What the first stat set prints: its rows, and the lines above its first section.
struct Printed {
    rows: Vec<Row>,
    lines: Vec<String>,
}

impl Printed {
    fn of(body: &[Block]) -> Printed {
        let mut rows = Vec::new();
        let mut lines = Vec::new();
        // `None` above the first section, then whether the section holds statistics.
        let mut section: Option<bool> = None;
        for block in first_stat_set_region(body) {
            match block {
                Block::Heading { level, content, .. } if *level > 2 => {
                    let title = plain_text(content);
                    section = Some(SECTIONS.contains(&title.trim()));
                }
                _ if section == Some(false) => {}
                Block::StatBlock { rows: stated, .. } => {
                    rows.extend(stated.iter().map(|row| Row {
                        label: row.label.trim().to_string(),
                        value: value_text(&row.value),
                    }));
                }
                Block::Paragraph { content, .. } => {
                    if section.is_none() {
                        lines.extend(
                            content
                                .split(|inline| matches!(inline, Inline::Break))
                                .map(value_text),
                        );
                    }
                    rows.extend(bold_rows(content));
                }
                _ => {}
            }
        }
        Printed { rows, lines }
    }
}

/// The bold labels of a paragraph, each with the text up to the next label or line end.
fn bold_rows(content: &[Inline]) -> impl Iterator<Item = Row> + '_ {
    content.iter().enumerate().filter_map(|(start, inline)| {
        let Inline::Strong { c } = inline else {
            return None;
        };
        let rest = &content[start + 1..];
        let end = rest
            .iter()
            .position(|i| matches!(i, Inline::Break | Inline::Strong { .. }))
            .unwrap_or(rest.len());
        Some(Row {
            label: plain_text(c).trim().trim_end_matches(':').to_string(),
            value: value_text(&rest[..end]),
        })
    })
}

/// The row with one of `labels`, unless it prints a dash.
fn find(reader: &Reader, labels: &[&str]) -> Option<Row> {
    reader.row(labels).filter(|row| !row.value.is_empty())
}

/// A type line in its parts: `NG Medium humanoid (aquatic)`, or the `Race` row of a dragon,
/// `ln dragon (extraplanar, water)`, which prints no size.
struct TypeLine<'a> {
    alignment: &'static str,
    size: Option<&'static str>,
    creature_type: &'a str,
    subtypes: Vec<&'a str>,
}

fn parse_type_line(line: &str, sized: bool) -> Option<TypeLine<'_>> {
    let (alignment, rest) = line.split_once(' ')?;
    let alignment = ALIGNMENTS
        .iter()
        .find(|(short, _)| match sized {
            true => *short == alignment,
            false => short.eq_ignore_ascii_case(alignment),
        })?
        .1;
    let (size, rest) = if sized {
        let (size, rest) = rest.split_once(' ')?;
        (Some(*SIZES.iter().find(|known| **known == size)?), rest)
    } else {
        (None, rest)
    };
    let (creature_type, subtypes) = match rest.split_once(" (") {
        Some((creature_type, rest)) => {
            (creature_type, rest.strip_suffix(')')?.split(", ").collect())
        }
        None => (rest, Vec::new()),
    };
    Some(TypeLine {
        alignment,
        size,
        creature_type,
        subtypes,
    })
}

/// Whether a line was meant as a type line: it starts with an alignment and names a size.
fn looks_like_type_line(line: &str) -> bool {
    let mut words = line.split(' ');
    let first = words.next().unwrap_or("");
    ALIGNMENTS.iter().any(|(short, _)| *short == first)
        && words.next().is_some_and(|word| SIZES.contains(&word))
}

fn type_line(
    reader: &mut Reader,
    lines: &[String],
    known: &Vocabulary,
    fields: &mut CreatureFields,
) {
    let (row, sized) = match lines.iter().find(|line| looks_like_type_line(line)) {
        Some(line) => {
            let row = Row {
                label: "type line".to_string(),
                value: line.clone(),
            };
            (row, true)
        }
        None => match find(reader, &["Race"]) {
            Some(row) => (row, false),
            None => return,
        },
    };
    let Some(line) = parse_type_line(&row.value, sized) else {
        reader.refuse(&row, "not alignment, size, type and subtypes");
        return;
    };
    if !known.types.contains(line.creature_type) {
        // A line with an unknown type was not read, so none of its parts is taken.
        reader.refuse(&row, "a creature type that no typed creature uses");
        return;
    }
    if fields.creature_type.is_none() {
        fields.creature_type = Some(line.creature_type.to_string());
    }
    if fields.size.is_none() {
        fields.size = line.size.map(str::to_lowercase);
    }
    if fields.alignment.is_none() {
        fields.alignment = Some(line.alignment.to_string());
    }
    if fields.subtypes.is_empty() {
        let subtypes: Option<Vec<String>> = line
            .subtypes
            .iter()
            .map(|subtype| known.subtypes.get(&subtype.to_lowercase()).cloned())
            .collect();
        match subtypes {
            Some(subtypes) => fields.subtypes = subtypes,
            None => reader.refuse(&row, "a subtype that no typed creature uses"),
        }
    }
}

/// The value of the row with one of `labels`, when `field` is empty and `parse` reads it.
fn fill(
    reader: &mut Reader,
    field: &mut Option<String>,
    labels: &[&str],
    parse: impl FnOnce(&str) -> Option<String>,
    reason: &'static str,
) {
    if field.is_some() {
        return;
    }
    if let Some(row) = find(reader, labels) {
        *field = reader.parse(&row, parse, reason);
    }
}

fn statistics(reader: &mut Reader, fields: &mut CreatureFields) {
    fill(
        reader,
        &mut fields.ac,
        &["AC"],
        armor_class,
        "not total, touch and flat-footed numbers",
    );
    fill(
        reader,
        &mut fields.hp,
        &["hp"],
        hit_points,
        "not hit points with their dice",
    );
    for (field, label) in [
        (&mut fields.fortitude, "Fort"),
        (&mut fields.reflex, "Ref"),
        (&mut fields.will, "Will"),
    ] {
        fill(reader, field, &[label], save, "not a saving throw bonus");
    }
    for (field, labels) in [
        (&mut fields.melee, &["Melee"][..]),
        (&mut fields.ranged, &["Ranged"]),
        (&mut fields.special_attacks, &["Special Attacks"]),
        (&mut fields.special_qualities, &["SQ", "Special Qualities"]),
    ] {
        fill(
            reader,
            field,
            labels,
            |text| Some(text.to_string()),
            "not text",
        );
    }
    if fields.abilities.is_none() {
        fields.abilities = abilities(reader);
    }
}

/// The six scores, or none: a printed score that is missing or unreadable is reported.
fn abilities(reader: &mut Reader) -> Option<[String; 6]> {
    let rows: Vec<Option<Row>> = ABILITIES
        .iter()
        .map(|name| crate::printed_rows::row(&reader.rows, &[name]).cloned())
        .collect();
    let first = rows.iter().flatten().next()?.clone();
    if rows.iter().any(Option::is_none) {
        reader.refuse(&first, "not all six ability scores are printed");
        return None;
    }
    let mut scores: [String; 6] = Default::default();
    for (score, row) in scores.iter_mut().zip(rows.into_iter().flatten()) {
        *score = if is_dash(&row.value) {
            "-".to_string()
        } else {
            reader.parse(
                &row,
                |text| number(text).map(|_| text.to_string()),
                "not an ability score",
            )?
        };
    }
    Some(scores)
}

fn number(text: &str) -> Option<u32> {
    crate::printed_rows::number(text)
}

/// `26, touch 14, flat-footed 23 (+6 armor, +3 Dex)` as `26/14/23`, the form of the typed
/// creatures. The breakdown stays in the body.
fn armor_class(text: &str) -> Option<String> {
    let (numbers, rest) = match text.split_once(" (") {
        Some((numbers, rest)) => (numbers, rest.strip_suffix(')')?),
        None => (text, ""),
    };
    // A second remark after the breakdown would be lost.
    if rest.contains(')') {
        return None;
    }
    let mut parts = numbers.split(", ");
    let total = parts.next()?;
    let touch = parts.next()?.strip_prefix("touch ")?;
    let flat = parts.next()?.strip_prefix("flat-footed ")?;
    if parts.next().is_some() || [total, touch, flat].iter().any(|n| number(n).is_none()) {
        return None;
    }
    Some(format!("{total}/{touch}/{flat}"))
}

/// `112 (15d10+25)` as `112~15d10+25`, the form of the typed creatures. A form with hit dice or
/// a remark after the dice, such as fast healing, stays as printed, as theirs does.
fn hit_points(text: &str) -> Option<String> {
    let (total, rest) = text.split_once(" (")?;
    number(total)?;
    let (dice, after) = rest.split_once(')')?;
    if !dice.contains(|c: char| c.is_ascii_digit()) || !(after.is_empty() || after.starts_with(';'))
    {
        return None;
    }
    let plain = after.is_empty()
        && dice.contains('d')
        && dice
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, 'd' | '+' | '-'));
    Some(match plain {
        true => format!("{total}~{dice}"),
        false => text.to_string(),
    })
}

/// `+13`, or `+3; +2 vs. enchantment`, as printed.
fn save(text: &str) -> Option<String> {
    let digits = text.strip_prefix(['+', '-', '–'])?;
    let end = digits
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(digits.len());
    let after = &digits[end..];
    (end > 0 && (after.is_empty() || after.starts_with(" (") || after.starts_with([';', ','])))
        .then(|| text.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use cast_iron_corpus::{Config, read_entry};
    use std::path::PathBuf;

    fn creature(id: &str, fields: &str, body: &str) -> RuleEntry {
        let text = format!(
            "+++\nid = \"ref/npc/{id}\"\nkind = \"creature\"\ntitle = \"A\"\nsource_ids = [\"core-rulebook\"]\n\n[fields]\nkind = \"creature\"\n{fields}+++\n\n{body}"
        );
        let path = PathBuf::from(format!("entries/npc/{id}.md"));
        read_entry(&path, &text, &Config::default()).unwrap()
    }

    /// A typed creature that gives the vocabulary.
    fn known() -> RuleEntry {
        creature(
            "known",
            "creature_type = \"humanoid\"\nsubtypes = [\"human\", \"orc\"]\nhp = \"4~1d8\"\n",
            "Text.\n",
        )
    }

    fn load(fields: &str, body: &str) -> (CreatureFields, Vec<(String, &'static str)>) {
        let mut entries = vec![known(), creature("a", fields, body)];
        let typed = entries[0].clone();
        let mut refused = Vec::new();
        read(&mut entries, &mut refused);
        assert_eq!(entries[0], typed);
        let TypedFields::Creature(fields) = &entries[1].fields else {
            panic!("not a creature");
        };
        let refused = refused.into_iter().map(|r| (r.label, r.reason)).collect();
        ((**fields).clone(), refused)
    }

    fn some(value: &str) -> Option<String> {
        Some(value.to_string())
    }

    const NPC: &str = "Half-orc ranger 15\\\nCE Medium humanoid (human, orc)\n\n### Defense\n\n::: statblock\nAC: 26, touch 14, flat-footed 23 (+6 armor, +3 Dex)\nhp: 112 (15d10+25)\nFort: +13\nWill: +3; +2 vs. enchantment\n:::\n\n### Tactics\n\n**Base Statistics** the statistics are **Ref** +15; **AC** 19, touch 12, flat-footed 18.\n\n### Statistics\n\n::: statblock\nStr: 22\nDex: 17\nCon: -\nInt: 10\nWis: 14\nCha: 8\n:::\n";

    #[test]
    fn the_type_line_and_the_rows_of_an_npc_are_read_without_its_tactics() {
        let (fields, refused) = load("cr = \"14\"\n", NPC);
        assert_eq!(fields.alignment, some("chaotic evil"));
        assert_eq!(fields.size, some("medium"));
        assert_eq!(fields.creature_type, some("humanoid"));
        assert_eq!(fields.subtypes, ["human", "orc"]);
        assert_eq!(fields.ac, some("26/14/23"));
        assert_eq!(fields.hp, some("112~15d10+25"));
        assert_eq!(fields.fortitude, some("+13"));
        assert_eq!(fields.reflex, None);
        assert_eq!(fields.will, some("+3; +2 vs. enchantment"));
        assert_eq!(
            fields.abilities,
            Some(["22", "17", "-", "10", "14", "8"].map(String::from))
        );
        assert_eq!(refused, []);
    }

    #[test]
    fn a_typed_field_is_kept_and_a_creature_with_hp_is_left_alone() {
        let (fields, refused) = load("size = \"large\"\nalignment = \"neutral\"\n", NPC);
        assert_eq!(fields.size, some("large"));
        assert_eq!(fields.alignment, some("neutral"));
        assert_eq!(fields.creature_type, some("humanoid"));
        assert_eq!(refused, []);
        let (fields, _) = load("hp = \"1~1d1\"\n", NPC);
        assert_eq!(fields.creature_type, None);
        assert_eq!(fields.ac, None);
    }

    #[test]
    fn a_line_with_an_unknown_value_adds_no_filter_value() {
        let (fields, refused) = load("", "N Medium humanoids (human)\n");
        assert_eq!((fields.creature_type, fields.alignment), (None, None));
        assert_eq!(
            refused,
            [(
                "type line".into(),
                "a creature type that no typed creature uses"
            )]
        );
        let (fields, refused) = load("", "N Medium humanoid (human, elff)\n");
        assert_eq!(fields.creature_type, some("humanoid"));
        assert_eq!(fields.subtypes, Vec::<String>::new());
        assert_eq!(
            refused,
            [("type line".into(), "a subtype that no typed creature uses")]
        );
    }

    #[test]
    fn a_dragon_reads_its_race_row() {
        let (fields, refused) = load(
            "size = \"tiny\"\n",
            "::: statblock\nRace: ce humanoid (orc)\n:::\n",
        );
        assert_eq!(fields.alignment, some("chaotic evil"));
        assert_eq!(fields.subtypes, ["orc"]);
        assert_eq!(fields.size, some("tiny"));
        assert_eq!(refused, []);
    }

    #[test]
    fn values_outside_their_form_are_refused() {
        assert_eq!(
            armor_class("12, touch 10, flat-footed 12 (+2 armor); +2 vs. good"),
            None
        );
        assert_eq!(armor_class("15, touch 10, flat-footed 15 (+5) (+4)"), None);
        assert_eq!(hit_points("112"), None);
        assert_eq!(hit_points("23 (3 HD; 1d6+9)"), some("23 (3 HD; 1d6+9)"));
        assert_eq!(save("0"), None);
        assert_eq!(save("+2 (+1 vs. traps)"), some("+2 (+1 vs. traps)"));
    }
}
