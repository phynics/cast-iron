//! The values of weapons and armor, read from the stat blocks of an item (#671).
//!
//! The compiler writes them into the library, and `corpus-check` reads them to judge the
//! reviewed `weapon_kind` of an item (#1042).
//!
//! The reader is strict, as [`crate::hazard_rows`]: a cell outside its closed list or grammar
//! gives no value and is reported; a missing label or a printed dash gives no value and no
//! report. See `docs/corpus-format.md`, "Weapon and armor statistics".

use crate::printed_rows::{Reader, Refusal, Row, is_amount, is_dash, number, stat_blocks};
use cast_iron_schema::{
    ArmorClass, ArmorFields, Critical, DamageSize, EntryKind, PhysicalDamage, RuleEntry,
    TypedFields, TypesJoin, WeaponClass, WeaponDamage, WeaponFields, WeaponProficiency,
};

/// A stat block with one of these labels states a weapon.
const WEAPON_MARKERS: [&str; 7] = [
    "damage",
    "critical",
    "dmg(s)",
    "dmg(m)",
    "dmg(s)/(m)",
    "misfire",
    "weaponclass",
];
/// A stat block with one of these labels states armor or a shield.
const ARMOR_MARKERS: [&str; 8] = [
    "armorbonus",
    "armor/shieldbonus",
    "shieldbonus",
    "armorcheckpenalty",
    "maxdexbonus",
    "maximumdexbonus",
    "arcanespellfailure",
    "arcanespellfailurechance",
];
/// Siege engines are out of scope; only their stat blocks print a crew.
const SIEGE_MARKER: &str = "crew";

/// The special qualities that the weapon tables print.
const SPECIAL: [&str; 22] = [
    "automatic",
    "blocking",
    "brace",
    "deadly",
    "disarm",
    "distracting",
    "double",
    "fragile",
    "grapple",
    "monk",
    "nonlethal",
    "performance",
    "reach",
    "scatter",
    "see description",
    "see text",
    "semi-automatic",
    "single shot",
    "slow-firing",
    "sunder",
    "touch",
    "trip",
];
const GROUPS: [&str; 15] = [
    "Axes",
    "Blades, Heavy",
    "Blades, Light",
    "Bows",
    "Close",
    "Crossbows",
    "Double",
    "Firearms",
    "Flails",
    "Hammers",
    "Monk",
    "Polearms",
    "Spears",
    "Thrown",
    "Tribal",
];
/// The kinds of exotic proficiency that the Technology Guide adds in parentheses.
const EXOTIC_KINDS: [&str; 2] = ["firearms", "heavy weaponry"];

/// Sets [`RuleEntry::weapon`] and [`RuleEntry::armor`] of an item from its stat blocks, and
/// adds the rows it refuses to `refused`. Other kinds and siege engines are left as they are.
///
/// The reviewed `weapon_kind` of the corpus moves from the fields into the weapon, so the
/// library states it once, as `weapon.kind`. An item without weapon statistics keeps it in the
/// fields, which `corpus-check` refuses.
pub fn read(entry: &mut RuleEntry, refused: &mut Vec<Refusal>) {
    if entry.kind != EntryKind::Item || entry.id.as_str().starts_with("ref/eq-siegeengine/") {
        return;
    }
    let blocks = stat_blocks(&entry.body);
    if blocks
        .iter()
        .flatten()
        .any(|row| key(&row.label).ends_with(SIEGE_MARKER))
    {
        return;
    }
    let weapon = group(entry, &blocks, &WEAPON_MARKERS, "weapon", refused)
        .map(|rows| weapon(&mut Reader::new(&entry.id, rows, refused)))
        .filter(|fields| *fields != WeaponFields::default());
    let armor = group(entry, &blocks, &ARMOR_MARKERS, "armor", refused)
        .map(|rows| armor(&mut Reader::new(&entry.id, rows, refused)))
        .filter(|fields| *fields != ArmorFields::default());
    entry.weapon = weapon.map(|mut weapon| {
        if let TypedFields::Item(fields) = &mut entry.fields {
            weapon.kind = fields.weapon_kind.take();
        }
        Box::new(weapon)
    });
    entry.armor = armor.map(Box::new);
}

/// A label as the reader compares it: lower case, without spaces (carried entries print both
/// `Max Dex Bonus` and `MaxDex Bonus`) and without the `Weapon:` or `Armor:` prefix.
fn key(label: &str) -> String {
    let key: String = label
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_lowercase();
    ["weapon:", "armor:"]
        .iter()
        .find_map(|prefix| key.strip_prefix(prefix))
        .map(str::to_string)
        .unwrap_or(key)
}

/// The one stat block that states `what`. An entry that states it for several variants, in
/// several blocks or in rows such as `Leather: Armor Bonus`, gets one refusal and no value.
fn group(
    entry: &RuleEntry,
    blocks: &[Vec<Row>],
    markers: &[&str],
    what: &'static str,
    refused: &mut Vec<Refusal>,
) -> Option<Vec<Row>> {
    let is_marker = |label: &str| markers.contains(&key(label).as_str());
    let mut stating = blocks
        .iter()
        .filter(|rows| rows.iter().any(|row| is_marker(&row.label)));
    let first = stating.next();
    let variant = blocks.iter().flatten().find(|row| {
        key(&row.label)
            .rsplit_once(':')
            .is_some_and(|(_, last)| markers.contains(&last))
    });
    let several = stating
        .next()
        .and_then(|rows| rows.iter().find(|row| is_marker(&row.label)))
        .or(variant);
    if let Some(row) = several {
        refused.push(Refusal {
            id: entry.id.clone(),
            label: row.label.clone(),
            printed: row.value.clone(),
            reason: match what {
                "weapon" => "the entry states several weapons",
                _ => "the entry states several armors",
            },
        });
        return None;
    }
    first.cloned()
}

/// The row with one of `keys`, the first key first. A row with the `Weapon:` or `Armor:`
/// prefix wins: a carried block can print `Type` for the block and `Weapon: Type` for the cell.
fn find(reader: &Reader, keys: &[&str]) -> Option<Row> {
    keys.iter().find_map(|wanted| {
        let mut matches = reader.rows.iter().filter(|row| key(&row.label) == *wanted);
        let first = matches.next()?;
        std::iter::once(first)
            .chain(matches)
            .find(|row| row.label.contains(':'))
            .or(Some(first))
            .filter(|row| !is_dash(&row.value))
            .cloned()
    })
}

/// The value that `parse` reads from the row with one of `keys`, or a refusal.
fn value<T>(
    reader: &mut Reader,
    keys: &[&str],
    parse: impl FnOnce(&str) -> Option<T>,
    reason: &'static str,
) -> Option<T> {
    let row = find(reader, keys)?;
    reader.parse(&row, parse, reason)
}

fn weapon(reader: &mut Reader) -> WeaponFields {
    let proficiency = value(
        reader,
        &["proficiency"],
        proficiency,
        "not simple, martial or exotic",
    );
    // The Technology Guide prints the class as `Type` and the damage type as `Damage Type`.
    let technology = find(reader, &["damagetype"]).is_some()
        || find(reader, &["type"]).is_some_and(|row| weapon_class(&row.value).is_some());
    let class_keys: &[&str] = if technology {
        &["type"]
    } else {
        &["category", "weaponclass"]
    };
    let type_keys: &[&str] = if technology {
        &["damagetype"]
    } else {
        &["type"]
    };
    let class = value(reader, class_keys, weapon_class, "not a weapon class");
    let damage = damage(reader);
    let critical = value(reader, &["critical"], critical, "not a critical").unwrap_or_default();
    let range = value(reader, &["range"], feet, "not a range increment in feet");
    let (types, types_join) = value(
        reader,
        type_keys,
        damage_types,
        "not bludgeoning, piercing or slashing",
    )
    .unwrap_or_default();
    let special = value(
        reader,
        &["special"],
        |text| list(text, ',', |word| word.to_lowercase(), &SPECIAL),
        "not a list of special qualities",
    )
    .unwrap_or_default();
    let groups = value(
        reader,
        &["weapongroup"],
        |text| list(text, ';', str::to_string, &GROUPS),
        "not a list of weapon groups",
    )
    .unwrap_or_default();
    let misfire = value(
        reader,
        &["misfire"],
        |text| is_misfire(text).then(|| text.to_string()),
        "not a misfire value",
    );
    let capacity = value(reader, &["capacity"], number, "not a whole number");
    WeaponFields {
        // Reviewed, not printed: [`read`] takes it from the fields.
        kind: None,
        proficiency,
        class,
        damage,
        critical,
        range,
        types,
        types_join,
        special,
        groups,
        misfire,
        capacity,
    }
}

/// `Simple`, `Martial Weapons` or `exotic (firearms)`.
fn proficiency(text: &str) -> Option<WeaponProficiency> {
    let text = text.to_lowercase();
    let text = text.strip_suffix(" weapons").unwrap_or(&text);
    let exotic_kind = text
        .strip_prefix("exotic (")
        .and_then(|rest| rest.strip_suffix(')'));
    match text {
        "simple" => Some(WeaponProficiency::Simple),
        "martial" => Some(WeaponProficiency::Martial),
        "exotic" => Some(WeaponProficiency::Exotic),
        _ => exotic_kind
            .is_some_and(|kind| EXOTIC_KINDS.contains(&kind))
            .then_some(WeaponProficiency::Exotic),
    }
}

/// `Two-Handed`, `Light Melee Weapons`, `Ranged Weapons` or `one-handed ranged`.
fn weapon_class(text: &str) -> Option<WeaponClass> {
    let text = text.to_lowercase();
    let text = text.strip_suffix(" weapons").unwrap_or(&text);
    let text = text.strip_suffix(" melee").unwrap_or(text);
    match text {
        "light" => Some(WeaponClass::Light),
        "one-handed" => Some(WeaponClass::OneHanded),
        "two-handed" => Some(WeaponClass::TwoHanded),
        "ranged" | "one-handed ranged" | "two-handed ranged" => Some(WeaponClass::Ranged),
        _ => None,
    }
}

/// The dice of each end: `1d8`, or `1d8/1d6` for a double weapon.
fn ends(text: &str) -> Option<Vec<String>> {
    let ends: Vec<&str> = text.split('/').map(str::trim).collect();
    (ends.len() <= 2 && ends.iter().all(|end| is_amount(end)))
        .then(|| ends.iter().map(ToString::to_string).collect())
}

/// The damage of the two table sizes, from one `Damage` row such as
/// `1d4 (small), 1d6 (medium)` or from the rows `Dmg (S)` and `Dmg (M)`. Larger and smaller
/// sizes that a carried entry adds stay in the body.
fn damage(reader: &mut Reader) -> Vec<WeaponDamage> {
    let found = if find(reader, &["damage"]).is_some() {
        value(
            reader,
            &["damage"],
            sized_damage,
            "not plain dice for Small and Medium",
        )
        .unwrap_or_default()
    } else {
        if let Some(row) = find(reader, &["dmg(s)/(m)"]) {
            reader.refuse(&row, "two sizes in one cell");
        }
        [
            ("dmg(s)", DamageSize::Small),
            ("dmg(m)", DamageSize::Medium),
        ]
        .into_iter()
        .filter_map(|(label, size)| {
            let ends = value(reader, &[label], ends, "not plain dice")?;
            Some(WeaponDamage { size, ends })
        })
        .collect()
    };
    // Both sizes of one weapon have the same number of ends.
    if found.windows(2).any(|w| w[0].ends.len() != w[1].ends.len()) {
        if let Some(row) = find(reader, &["damage", "dmg(m)"]) {
            reader.refuse(&row, "the sizes differ in the number of ends");
        }
        return Vec::new();
    }
    found
}

/// `1d4 (small), 1d6 (medium)`, or one of the two. A dash for a size states no damage.
fn sized_damage(text: &str) -> Option<Vec<WeaponDamage>> {
    let mut found = Vec::new();
    let mut last = None;
    for part in text.split(", ") {
        let (dice, size) = part.strip_suffix(')')?.rsplit_once(" (")?;
        let size = match size {
            "small" => DamageSize::Small,
            "medium" => DamageSize::Medium,
            _ => return None,
        };
        if last == Some(DamageSize::Medium) || last == Some(size) {
            return None;
        }
        last = Some(size);
        if !is_dash(dice) {
            found.push(WeaponDamage {
                size,
                ends: ends(dice)?,
            });
        }
    }
    Some(found)
}

/// `×2`.
fn multiplier(text: &str) -> Option<u8> {
    let n = number(text.strip_prefix('×')?)?;
    u8::try_from(n).ok().filter(|n| (2..=6).contains(n))
}

/// `×2`, `19-20/×2`, or one multiplier for each end: `×3/×4`.
fn critical(text: &str) -> Option<Vec<Critical>> {
    let text = text.replace('–', "-");
    let (first, rest) = text.split_once('/').unwrap_or((&text, ""));
    let plain = |multiplier| Critical {
        from: 20,
        multiplier,
    };
    if let Some(one) = multiplier(first) {
        let mut found = vec![plain(one)];
        if !rest.is_empty() {
            found.push(plain(multiplier(rest)?));
        }
        return Some(found);
    }
    let from = match first.split_once('-') {
        Some((from, "20")) => number(from).filter(|n| (15..20).contains(n))?,
        None => number(first).filter(|n| *n == 20)?,
        _ => return None,
    };
    Some(vec![Critical {
        from: u8::try_from(from).ok()?,
        multiplier: multiplier(rest)?,
    }])
}

/// `30 ft.` or `30 ft`, the end point already being trimmed.
fn feet(text: &str) -> Option<u32> {
    number(text.strip_suffix(" ft")?).filter(|n| *n > 0)
}

/// `P`, `P or S`, `B and P`, `P & S` or `B or P or S`.
fn damage_types(text: &str) -> Option<(Vec<PhysicalDamage>, Option<TypesJoin>)> {
    let one = |word: &str| match word {
        "B" => Some(PhysicalDamage::B),
        "P" => Some(PhysicalDamage::P),
        "S" => Some(PhysicalDamage::S),
        _ => None,
    };
    let joins = [
        (" or ", TypesJoin::Any),
        (" and ", TypesJoin::All),
        (" & ", TypesJoin::All),
    ];
    let Some((separator, join)) = joins.into_iter().find(|(sep, _)| text.contains(sep)) else {
        return Some((vec![one(text)?], None));
    };
    let types: Option<Vec<_>> = text.split(separator).map(one).collect();
    Some((types?, Some(join)))
}

/// The words of a list, when each is in `known`.
fn list(
    text: &str,
    separator: char,
    form: impl Fn(&str) -> String,
    known: &[&str],
) -> Option<Vec<String>> {
    text.split(separator)
        .map(|word| {
            let word = form(word.trim());
            known.contains(&word.as_str()).then_some(word)
        })
        .collect()
}

/// `1`, `1-2`, `1-2 (5 ft.)` or `1 (see text)`.
fn is_misfire(text: &str) -> bool {
    let (rolls, note) = match text.split_once(" (") {
        Some((rolls, note)) => (rolls, note.strip_suffix(')')),
        None => (text, Some("")),
    };
    let (low, high) = rolls.split_once('-').unwrap_or((rolls, rolls));
    let note_ok = note.is_some_and(|note| {
        note.is_empty()
            || note == "see text"
            || note
                .strip_suffix(" ft.")
                .is_some_and(|feet| number(feet).is_some())
    });
    number(low).is_some() && number(high).is_some() && note_ok
}

fn armor(reader: &mut Reader) -> ArmorFields {
    let stated = value(
        reader,
        &["armortype", "category", "type"],
        armor_class,
        "not an armor class",
    );
    // A shield table prints `Shield Bonus` in place of a class.
    let class = stated.or_else(|| {
        (find(reader, &["armortype", "category", "type"]).is_none()
            && find(reader, &["shieldbonus"]).is_some())
        .then_some(ArmorClass::Shield)
    });
    let bonus = value(
        reader,
        &["armorbonus", "armor/shieldbonus", "shieldbonus"],
        |text| signed(text, '+'),
        "not a plain bonus",
    );
    let max_dex = value(
        reader,
        &["maxdexbonus", "maximumdexbonus"],
        |text| signed(text, '+'),
        "not a plain bonus",
    );
    let check_penalty = value(
        reader,
        &["armorcheckpenalty"],
        penalty,
        "not a plain penalty",
    );
    let spell_failure = value(
        reader,
        &["arcanespellfailurechance", "arcanespellfailure"],
        percent,
        "not a percentage",
    )
    .flatten();
    // The Core Rulebook form prints one cell, `30 ft./20 ft.`; other books print two.
    let both = value(
        reader,
        &["speed"],
        |text| {
            let (thirty, twenty) = text.split_once('/')?;
            Some((speed(thirty)?, speed(twenty)?))
        },
        "not two speeds in feet",
    );
    let one =
        |reader: &mut Reader, label: &str| value(reader, &[label], speed, "not a speed in feet");
    let speed_30 = both
        .map(|both| both.0)
        .or_else(|| one(reader, "speed(30ft.)"));
    let speed_20 = both
        .map(|both| both.1)
        .or_else(|| one(reader, "speed(20ft.)"));
    ArmorFields {
        class,
        bonus,
        max_dex,
        check_penalty,
        spell_failure,
        speed_30,
        speed_20,
    }
}

/// `Light armor`, `Heavy Armor`, `Shield` or `Shields`.
fn armor_class(text: &str) -> Option<ArmorClass> {
    match text.to_lowercase().as_str() {
        "light" | "light armor" => Some(ArmorClass::Light),
        "medium" | "medium armor" => Some(ArmorClass::Medium),
        "heavy" | "heavy armor" => Some(ArmorClass::Heavy),
        "shield" | "shields" => Some(ArmorClass::Shield),
        _ => None,
    }
}

/// `+4`, or `0`.
fn signed(text: &str, sign: char) -> Option<u8> {
    let digits = match text.strip_prefix(sign) {
        Some(digits) => digits,
        None => (text == "0").then_some(text)?,
    };
    u8::try_from(number(digits)?).ok()
}

/// `-4`, `–4` or `0`.
fn penalty(text: &str) -> Option<i8> {
    let size = signed(text, '-').or_else(|| signed(text, '–'))?;
    i8::try_from(size).ok().map(|size| -size)
}

/// `25%`. `—%` is a printed dash: no value, and no report.
fn percent(text: &str) -> Option<Option<u8>> {
    let digits = text.strip_suffix('%')?;
    if is_dash(digits) {
        return Some(None);
    }
    u8::try_from(number(digits)?)
        .ok()
        .filter(|n| *n <= 100)
        .map(Some)
}

/// `20 ft.`, with or without its point.
fn speed(text: &str) -> Option<u16> {
    let text = text.strip_suffix('.').unwrap_or(text);
    u16::try_from(feet(text)?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Config, read_entry};
    use cast_iron_schema::WeaponKind;
    use std::path::PathBuf;

    fn load(body: &str) -> (RuleEntry, Vec<(String, &'static str)>) {
        let text = format!(
            "+++\nid = \"ref/eq-weapon/a\"\nkind = \"item\"\ntitle = \"A\"\nsource_ids = [\"core-rulebook\"]\n\n[fields]\nkind = \"item\"\n+++\n\n{body}"
        );
        let path = PathBuf::from("entries/eq-weapon/a.md");
        let mut entry = read_entry(&path, &text, &Config::default()).unwrap();
        let mut refused = Vec::new();
        read(&mut entry, &mut refused);
        let refused = refused.into_iter().map(|r| (r.label, r.reason)).collect();
        (entry, refused)
    }

    fn block(rows: &[&str]) -> String {
        format!("::: statblock\n{}\n:::\n", rows.join("\n"))
    }

    fn damage(size: DamageSize, ends: &[&str]) -> WeaponDamage {
        WeaponDamage {
            size,
            ends: ends.iter().map(ToString::to_string).collect(),
        }
    }

    fn critical_of(from: u8, multiplier: u8) -> Critical {
        Critical { from, multiplier }
    }

    #[test]
    fn the_reviewed_kind_moves_into_the_weapon() {
        let (mut entry, _) = load(&block(&[
            "Critical: ×4",
            "Category: Ranged",
            "Weapon Group: Firearms",
        ]));
        let TypedFields::Item(fields) = &mut entry.fields else {
            panic!("item fields");
        };
        fields.weapon_kind = Some(WeaponKind::Firearm);
        let mut refused = Vec::new();
        read(&mut entry, &mut refused);
        assert!(refused.is_empty(), "{refused:?}");
        let weapon = entry.weapon.as_deref().unwrap();
        assert_eq!(weapon.kind, Some(WeaponKind::Firearm));
        assert_eq!(weapon.groups, ["Firearms"]);
        let TypedFields::Item(fields) = &entry.fields else {
            panic!("item fields");
        };
        assert_eq!(fields.weapon_kind, None);
    }

    #[test]
    fn a_double_weapon_reads_both_ends() {
        let body = block(&[
            "Damage: 1d6/1d4 (small), 1d8/1d6 (medium)",
            "Critical: ×3/×4",
            "Range: -",
            "Type: B or P",
            "Special: double, Trip",
            "Category: Two-Handed",
            "Proficiency: exotic (firearms)",
            "Weapon Group: Blades, Light; Double",
        ]);
        let (entry, refused) = load(&body);
        let expected = WeaponFields {
            kind: None,
            proficiency: Some(WeaponProficiency::Exotic),
            class: Some(WeaponClass::TwoHanded),
            damage: vec![
                damage(DamageSize::Small, &["1d6", "1d4"]),
                damage(DamageSize::Medium, &["1d8", "1d6"]),
            ],
            critical: vec![critical_of(20, 3), critical_of(20, 4)],
            types: vec![PhysicalDamage::B, PhysicalDamage::P],
            types_join: Some(TypesJoin::Any),
            special: vec!["double".into(), "trip".into()],
            groups: vec!["Blades, Light".into(), "Double".into()],
            ..Default::default()
        };
        assert_eq!(entry.weapon.as_deref(), Some(&expected));
        assert_eq!(entry.armor, None);
        assert_eq!(refused, []);
    }

    #[test]
    fn a_technological_weapon_reads_the_class_from_type() {
        let body = block(&[
            "Type: two-handed ranged",
            "Damage: 1d10 (medium)",
            "Damage Type: fire",
            "Critical: 19–20/×2",
            "Range: 80 ft. (see text)",
            "Capacity: 1 nanite canister",
            "Misfire: 1-2 (5 ft.)",
        ]);
        let (entry, refused) = load(&body);
        let expected = WeaponFields {
            class: Some(WeaponClass::Ranged),
            damage: vec![damage(DamageSize::Medium, &["1d10"])],
            critical: vec![critical_of(19, 2)],
            misfire: Some("1-2 (5 ft.)".into()),
            ..Default::default()
        };
        assert_eq!(entry.weapon.as_deref(), Some(&expected));
        assert_eq!(
            refused,
            [
                ("Range".into(), "not a range increment in feet"),
                (
                    "Damage Type".into(),
                    "not bludgeoning, piercing or slashing"
                ),
                ("Capacity".into(), "not a whole number"),
            ]
        );
    }

    #[test]
    fn a_shield_reads_armor_and_weapon_from_their_own_blocks() {
        let armor = block(&[
            "Shield Bonus: +2",
            "Max Dex Bonus: —",
            "Armor Check Penalty: -2",
            "Arcane Spell Failure Chance: 15%",
        ]);
        let bash = block(&["Damage: - (small), - (medium)", "Range: 10 ft.", "Type: B"]);
        let (entry, refused) = load(&format!("{armor}\n{bash}"));
        let expected = ArmorFields {
            class: Some(ArmorClass::Shield),
            bonus: Some(2),
            check_penalty: Some(-2),
            spell_failure: Some(15),
            ..Default::default()
        };
        assert_eq!(entry.armor.as_deref(), Some(&expected));
        let weapon = entry.weapon.unwrap();
        assert_eq!((weapon.range, weapon.damage.len()), (Some(10), 0));
        assert_eq!(refused, []);
    }

    #[test]
    fn carried_labels_and_one_speed_cell() {
        let body = block(&[
            "Armor\\: MaximumDex Bonus: 0",
            "Armor\\: ArmorBonus: +8",
            "Armor\\: ArmorCheck Penalty: –7",
            "Armor\\: Arcane SpellFailure: —%",
            "Armor\\: Armor Type: Heavy Armor",
            "Speed: 20 ft./15 ft.",
        ]);
        let (entry, refused) = load(&body);
        let expected = ArmorFields {
            class: Some(ArmorClass::Heavy),
            bonus: Some(8),
            max_dex: Some(0),
            check_penalty: Some(-7),
            speed_30: Some(20),
            speed_20: Some(15),
            ..Default::default()
        };
        assert_eq!(entry.armor.as_deref(), Some(&expected));
        assert_eq!(refused, []);
    }

    #[test]
    fn several_variants_give_no_value() {
        let light = block(&["Damage: 1d4 (medium)"]);
        let heavy = block(&["Damage: 1d6 (medium)"]);
        let (entry, refused) = load(&format!("{light}\n{heavy}"));
        assert_eq!(entry.weapon, None);
        assert_eq!(
            refused,
            [("Damage".into(), "the entry states several weapons")]
        );
        let (entry, refused) = load(&block(&["Sweeper\\: Dmg (S): 1d4"]));
        assert_eq!(entry.weapon, None);
        assert_eq!(
            refused,
            [(
                "Sweeper: Dmg (S)".into(),
                "the entry states several weapons"
            )]
        );
    }

    #[test]
    fn siege_engines_and_values_outside_the_grammar_give_nothing() {
        let (entry, refused) = load(&block(&["Damage: 8d6", "Crew: 4"]));
        assert_eq!((entry.weapon, refused.len()), (None, 0));
        for bad in [
            "1d4 fire (small)",
            "2d8 (large)",
            "1d6 (medium), 1d4 (small)",
        ] {
            assert_eq!(sized_damage(bad), None, "{bad}");
        }
        for bad in ["19-20×2", "19-20/see text", "×2/×3/×4", "-"] {
            assert_eq!(critical(bad), None, "{bad}");
        }
        assert_eq!(damage_types("B (or S)"), None);
        assert_eq!(damage_types("B and fire"), None);
        assert_eq!(weapon_class("Unarmed Attacks"), None);
        assert_eq!(proficiency("Light Melee Weapons"), None);
    }
}
