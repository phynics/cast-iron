//! The saved characters: one versioned record outside the library, so a content update keeps it.
//! The options of the turn, named attacks and changes to rolls are not in it.

use serde::{Deserialize, Serialize};

use super::{Character, Natural, Roster, Weapon, WeaponId, Worksheet};

/// A new field needs a new version when an older app must not read the record. Without one it needs
/// a default, and an older app then refuses the record instead of dropping the field.
pub(crate) const VERSION: u8 = 2;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SavedWeapon {
    id: WeaponId,
    profile: Weapon,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SavedCharacter {
    id: u32,
    /// The last identity given out, so a removed weapon's identity is not used again.
    last_id: u32,
    values: Character,
    weapons: Vec<SavedWeapon>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SavedCharacters {
    version: u8,
    /// The character that was on screen last.
    current: u32,
    characters: Vec<SavedCharacter>,
}

/// The record of version 1.0: weapons, and no character.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FirstVersion {
    #[serde(rename = "version")]
    _version: u8,
    last_id: u32,
    weapons: Vec<SavedWeapon>,
}

impl FirstVersion {
    /// The weapons go to the first character. The first of them is in hand, as it was after each
    /// reload. The one way to call a weapon a natural attack was its 1½ times Strength.
    fn upgrade(mut self) -> SavedCharacters {
        let mut values = Character::default();
        for weapon in &mut self.weapons {
            if weapon.profile.natural_power {
                weapon.profile.natural = Some(Natural::default());
                values.has.natural = true;
            }
        }
        values.primary = (self.weapons.iter())
            .find(|weapon| weapon.profile.natural.is_none())
            .map(|weapon| weapon.id);
        SavedCharacters {
            version: VERSION,
            current: 0,
            characters: vec![SavedCharacter {
                id: 0,
                last_id: self.last_id,
                values,
                weapons: self.weapons,
            }],
        }
    }
}

#[derive(Deserialize)]
struct VersionOnly {
    version: u8,
}

impl SavedCharacters {
    /// Reads the record. A failure never says what to write instead: the caller keeps the text
    /// until the reader decides.
    pub(crate) fn parse(raw: &str) -> Result<Self, String> {
        fn read<'a, T: Deserialize<'a>>(raw: &'a str) -> Result<T, String> {
            serde_json::from_slice(raw.as_bytes())
                .map_err(|error| format!("The saved characters are invalid. {error}"))
        }
        let saved: Self = match read::<VersionOnly>(raw)?.version {
            1 => read::<FirstVersion>(raw)?.upgrade(),
            VERSION => read(raw)?,
            _ => return Err("The saved characters are invalid. Unsupported version.".into()),
        };
        fn repeats(ids: impl Iterator<Item = u32>) -> bool {
            let mut seen = Vec::new();
            ids.into_iter().any(|id| {
                let repeated = seen.contains(&id);
                seen.push(id);
                repeated
            })
        }
        let conflict = repeats(saved.characters.iter().map(|one| one.id))
            || saved.characters.iter().any(|one| {
                repeats(one.weapons.iter().map(|weapon| weapon.id.0))
                    || one.weapons.iter().any(|weapon| weapon.id.0 > one.last_id)
            });
        if conflict || saved.characters.is_empty() {
            return Err("The saved characters are invalid. Identities conflict.".into());
        }
        Ok(saved)
    }

    /// The characters stand in the order in which they were added.
    pub(crate) fn of(current: &Worksheet, others: &[Worksheet]) -> Self {
        let mut characters: Vec<SavedCharacter> = std::iter::once(current)
            .chain(others)
            .map(|sheet| SavedCharacter {
                id: sheet.id,
                last_id: sheet.next_id,
                values: sheet.who.clone(),
                weapons: (sheet.weapons.iter())
                    .map(|(id, profile)| SavedWeapon {
                        id: *id,
                        profile: profile.clone(),
                    })
                    .collect(),
            })
            .collect();
        cast_iron_sort::sort_by_key(&mut characters, |one| one.id);
        Self {
            version: VERSION,
            current: current.id,
            characters,
        }
    }
}

impl SavedCharacters {
    /// `3 weapons`, for the list of a restore. Nothing when the reader has entered nothing.
    pub(crate) fn summary(&self) -> Option<String> {
        let weapons: usize = self.characters.iter().map(|one| one.weapons.len()).sum();
        let of_weapons = crate::fmt::pluralize(weapons, "weapon", "weapons");
        let characters = crate::fmt::pluralize(self.characters.len(), "character", "characters");
        match (&self.characters[..], weapons) {
            ([one], 0) if one.values == Character::default() => None,
            (_, 0) => Some(characters),
            ([_], _) => Some(of_weapons),
            _ => Some(format!("{characters} and {of_weapons}")),
        }
    }

    /// The record without the character that was on screen last, which is no work of the reader.
    pub(crate) fn work(mut self) -> String {
        self.current = 0;
        serde_json::to_string(&self).unwrap_or_default()
    }
}

impl Roster {
    /// Takes the saved characters in place of those in memory. A character that is in both keeps
    /// its turn, and stays on screen.
    pub(crate) fn restore(self, saved: SavedCharacters) -> Self {
        let first_load = self == Self::default();
        let shown = self.current.id;
        let mut turns = self.others;
        if !first_load {
            turns.push(self.current);
        }
        let mut sheets: Vec<Worksheet> = (saved.characters.into_iter())
            .map(|one| {
                let known = turns.iter().position(|sheet| sheet.id == one.id);
                let is_new = known.is_none();
                let turn = known.map(|at| turns.swap_remove(at)).unwrap_or_default();
                let mut sheet = Worksheet {
                    id: one.id,
                    who: one.values,
                    weapons: (one.weapons.into_iter())
                        .map(|weapon| (weapon.id, weapon.profile))
                        .collect(),
                    next_id: turn.next_id.max(one.last_id),
                    ..turn
                };
                if is_new {
                    // A record of version 1.0 has natural attacks and no list of what is used.
                    sheet.who.has.natural |=
                        !sheet.who.has.seen && sheet.naturals().next().is_some();
                    sheet.routine = sheet.opening_routine();
                } else {
                    // Another tab can remove a feat or weapon while this turn is still open.
                    sheet.settle();
                }
                sheet
            })
            .collect();
        let at = |id| sheets.iter().position(|sheet| sheet.id == id);
        let current = (!first_load)
            .then(|| at(shown))
            .flatten()
            .or_else(|| at(saved.current))
            .unwrap_or(0);
        Self {
            current: sheets.remove(current),
            others: sheets,
        }
    }

    /// The text of the saved record.
    pub(crate) fn record(&self) -> String {
        let saved = SavedCharacters::of(&self.current, &self.others);
        serde_json::to_string(&saved).unwrap_or_default()
    }

    /// Clears everything. The new character has an identity of its own, so a turn that another tab
    /// still holds does not meet it.
    pub(crate) fn reset(&mut self) {
        let last = (self.others.iter()).fold(self.current.id, |last, sheet| last.max(sheet.id));
        *self = Self::default();
        self.current.id = last + 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::attack_routine::{
        ExtraDamage, Family, Grip, Kind, Routine, Size, Source, Timing, Use,
    };

    fn text(roster: &Roster) -> String {
        roster.record()
    }

    fn roster() -> Roster {
        let mut sheet = Worksheet::default();
        let mut bow = Weapon {
            name: "Bow".into(),
            base: "1d8".into(),
            enhancement: 1,
            ..Weapon::default()
        };
        bow.set_family(Family::Composite);
        bow.extra.push(ExtraDamage {
            id: 1,
            expression: "1d6 fire".into(),
            timing: Timing::Roll,
        });
        sheet.who.primary = Some(sheet.add_weapon(bow));
        sheet.add_weapon(Weapon {
            name: "Axe".into(),
            base: "1d6".into(),
            ..Weapon::default()
        });
        sheet.who.bab = 6;
        sheet.who.size = Size::Small;
        sheet.who.grip = Grip::Two;
        sheet.who.has.power = true;
        let mut wolf = Worksheet {
            id: 1,
            ..Worksheet::default()
        };
        wolf.who.name = "Wolf".into();
        wolf.who.has.natural = true;
        wolf.add_weapon(Weapon {
            name: "Bite".into(),
            natural: Some(Natural::default()),
            ..Weapon::default()
        });
        Roster {
            current: sheet,
            others: vec![wolf],
        }
    }

    fn load(raw: &str) -> Roster {
        Roster::default().restore(SavedCharacters::parse(raw).unwrap())
    }

    #[test]
    fn characters_come_back_with_their_values_and_the_weapon_in_hand() {
        let mut first = roster();
        let raw = text(&first);
        let next = load(&raw);
        assert_eq!(text(&next), raw);
        assert_eq!(next.current.who, first.current.who);
        assert_eq!(next.current.weapons[0].1.default_use, Use::Projectile);
        // Without a weapon in hand, the wolf opens with its natural attacks.
        assert_eq!(next.current.routine, Routine::Full);
        assert_eq!(next.others[0].routine, Routine::Natural);

        // The character that was on screen comes back, and the order stays.
        std::mem::swap(&mut first.current, &mut first.others[0]);
        let next = load(&text(&first));
        assert_eq!(next.current.who.name, "Wolf");
        assert_eq!(next.others[0].id, 0);
    }

    #[test]
    fn audit_a_removed_feat_stops_affecting_the_retained_turn() {
        let mut here = roster();
        here.current.who.bab = 4;
        here.current.who.primary = Some(here.current.weapons[1].0);
        here.current.combat.power = true;
        let mut there = here.clone();
        there.current.who.has.power = false;
        let next = here.restore(SavedCharacters::parse(&text(&there)).unwrap());
        assert!(!next.current.combat.power);
        there.current.combat.power = false;
        assert_eq!(next.current.sequence(), there.current.sequence());
    }

    #[test]
    fn a_later_read_keeps_the_turn_and_the_character_on_screen() {
        let mut here = roster();
        let mut there = roster();
        there.current.who.strength = 3;
        std::mem::swap(&mut there.current, &mut there.others[0]);
        here.current.combat.power = true;
        here.others[0].combat.defensive = true;
        let bow = here.current.weapons[0].0;
        here.current.set_use(Source::Primary(0), bow, Use::Melee);
        let next = here.restore(SavedCharacters::parse(&text(&there)).unwrap());
        assert_eq!((next.current.id, next.current.who.strength), (0, 3));
        assert!(next.current.combat.power && next.others[0].combat.defensive);
        assert!(next.current.is_changed(Source::Primary(0)));
    }

    #[test]
    fn the_weapons_of_version_1_become_those_of_the_first_character() {
        // The text that version 1.0.0 stored.
        let raw = r#"{"version":1,"last_id":4,"weapons":[
            {"id":4,"profile":{"name":"Bite","base":"1d6","crit":"","family":"Ordinary","default_use":"Melee","handling":"One","throwable":false,"monk":false,"unarmed":false,"shield":false,"rating":0,"enhancement":0,"attack":"Auto","damage":"Auto","scaling":["Auto","Auto","Auto"],"other_attack":0,"other_damage":0,"extra":[],"deadly_aim_excluded":false,"power_damage_excluded":false,"natural_power":true}},
            {"id":2,"profile":{"name":"Axe","base":"1d6","extra":[{"id":1,"expression":"1d6 fire","timing":"Roll"}]}}]}"#;
        let roster = load(raw);
        let sheet = &roster.current;
        assert!(roster.others.is_empty());
        assert_eq!(sheet.weapons.len(), 2);
        assert_eq!(sheet.weapons[1].1.extra[0].expression, "1d6 fire");
        assert_eq!(sheet.who.primary, Some(WeaponId(2)));
        assert_eq!(sheet.weapons[0].1.natural, Some(Natural::default()));
        assert!(sheet.who.has.natural);
        assert_eq!(sheet.next_id, 4);
        // The next write is a record of this version.
        assert!(text(&roster).starts_with(r#"{"version":2,"#));
        let none = load(r#"{"version":1,"last_id":7,"weapons":[]}"#);
        assert_eq!(none.current.who, Character::default());
    }

    /// A record as version 1.2.0 wrote it, with each type of weapon that its form had.
    #[test]
    fn the_weapons_of_version_1_2_come_back_unchanged() {
        let raw = include_str!("version-1.2.0.json").trim_end();
        let roster = load(raw);
        assert_eq!(text(&roster), raw);
        let kinds = roster.current.weapons.iter().map(|(_, weapon)| {
            // What the form shows of a weapon changes nothing in it.
            let mut same = weapon.clone();
            same.set_kind(weapon.kind());
            same.enhance(weapon.enhancement, false);
            assert_eq!(same, *weapon);
            (weapon.name.as_str(), weapon.kind())
        });
        let kinds: Vec<_> = kinds.collect();
        assert_eq!(
            kinds,
            [
                ("Longsword +1", Kind::One),
                ("Dagger", Kind::Thrown),
                ("Kama", Kind::Light),
                ("Greatsword", Kind::Two),
                ("Longbow", Kind::Bow),
                ("Composite longbow +2", Kind::Composite),
                ("Hand crossbow", Kind::Crossbow),
                ("Sling", Kind::Sling),
                ("Musket", Kind::Other),
                ("Unarmed strike", Kind::Unarmed),
                ("Heavy shield", Kind::One),
                ("Claw", Kind::One),
                ("Wing", Kind::One),
            ]
        );
    }

    #[test]
    fn a_removed_weapons_identity_is_not_used_again() {
        let mut first = roster();
        let removed = first.current.weapons.pop().unwrap().0;
        let mut next = load(&text(&first));
        assert!(next.current.add_weapon(Weapon::default()).0 > removed.0);
        next.reset();
        assert!(next.current.weapons.is_empty() && next.others.is_empty());
        // Another tab still has a turn for the characters 0 and 1.
        assert_eq!(next.current.id, 2);
    }

    #[test]
    fn a_missing_field_has_its_default_and_an_unknown_one_is_refused() {
        let read = |version: u8, values: &str, profile: &str| {
            SavedCharacters::parse(&format!(
                r#"{{"version":{version},"current":0,"characters":[{{"id":0,"last_id":3,"values":{values},"weapons":[{{"id":3,"profile":{profile}}}]}}]}}"#
            ))
        };
        let club = r#"{"name":"Club","base":"1d6"}"#;
        let short = read(2, r#"{"bab":4}"#, club).unwrap();
        assert_eq!(short.characters[0].values.size, Size::Medium);
        assert_eq!(
            short.characters[0].weapons[0].profile.default_use,
            Use::Melee
        );
        // An older app must not write a record back without a field it does not know.
        assert!(read(2, "{}", r#"{"name":"Club","material":"iron"}"#).is_err());
        assert!(read(2, r#"{"charisma":2}"#, club).is_err());
        assert!(read(2, r#"{"has":{"cleave":true}}"#, club).is_err());
        let newer = read(3, "{}", club).unwrap_err();
        assert!(newer.contains("Unsupported version"));
        assert!(SavedCharacters::parse("{broken").is_err());
        assert!(SavedCharacters::parse(r#"{"version":2,"current":0,"characters":[]}"#).is_err());
        let raw = text(&roster());
        assert!(
            SavedCharacters::parse(&raw.replace(r#""id":1,"last"#, r#""id":0,"last"#)).is_err()
        );
    }
}
