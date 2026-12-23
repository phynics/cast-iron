//! The saved form of the weapon profiles: one versioned record outside the library, so a content
//! update keeps it. Base values, assignments and turn options are not in it.

use serde::{Deserialize, Serialize};

use super::{Weapon, WeaponId, Worksheet};

/// A new field needs a new version when an older app must not read the record. Without one it needs
/// a default, and an older app then refuses the record instead of dropping the field.
pub(crate) const VERSION: u8 = 1;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SavedWeapon {
    id: u32,
    profile: Weapon,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SavedWeapons {
    version: u8,
    /// The last identity given out, so a removed weapon's identity is not used again.
    last_id: u32,
    weapons: Vec<SavedWeapon>,
}

#[derive(Deserialize)]
struct VersionOnly {
    version: u8,
}

impl SavedWeapons {
    /// Reads the record. No record is an empty list. A failure never says what to write instead:
    /// the caller keeps the text until the reader decides.
    pub(crate) fn parse(raw: Option<&str>) -> Result<Self, String> {
        let Some(raw) = raw else {
            return Ok(Self {
                version: VERSION,
                last_id: 0,
                weapons: Vec::new(),
            });
        };
        let head: VersionOnly = serde_json::from_slice(raw.as_bytes())
            .map_err(|error| format!("The saved weapons are invalid. {error}"))?;
        if head.version != VERSION {
            return Err("The saved weapons are invalid. Unsupported version.".into());
        }
        let saved: Self = serde_json::from_slice(raw.as_bytes())
            .map_err(|error| format!("The saved weapons are invalid. {error}"))?;
        let repeated = saved.weapons.iter().enumerate().any(|(index, weapon)| {
            weapon.id > saved.last_id || saved.weapons[..index].iter().any(|w| w.id == weapon.id)
        });
        if repeated {
            return Err("The saved weapons are invalid. Weapon identities conflict.".into());
        }
        Ok(saved)
    }
}

impl Worksheet {
    pub(crate) fn saved_weapons(&self) -> SavedWeapons {
        SavedWeapons {
            version: VERSION,
            last_id: self.next_id,
            weapons: self
                .weapons
                .iter()
                .map(|(id, profile)| SavedWeapon {
                    id: id.0,
                    profile: profile.clone(),
                })
                .collect(),
        }
    }

    /// Takes the saved weapons in place of the ones in memory. On a worksheet that has none, the
    /// first becomes the primary weapon, as the first weapon that a reader adds does.
    pub(crate) fn restore_weapons(&mut self, saved: SavedWeapons) {
        let first_load = self.weapons.is_empty();
        self.next_id = self.next_id.max(saved.last_id);
        self.weapons = saved
            .weapons
            .into_iter()
            .map(|weapon| (WeaponId(weapon.id), weapon.profile))
            .collect();
        if first_load && self.roles().primary.is_none() {
            self.roles_mut().primary = self.weapons.first().map(|(id, _)| *id);
        }
    }

    /// Clears everything. Identities go on, so another tab's assignments meet no new weapon.
    pub(crate) fn reset(&mut self) {
        *self = Self {
            next_id: self.next_id,
            ..Self::default()
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::attack_routine::{ExtraDamage, Family, Timing, Use};

    fn sheet() -> Worksheet {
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
        sheet.add_weapon(bow);
        sheet.add_weapon(Weapon {
            name: "Axe".into(),
            base: "1d6".into(),
            ..Weapon::default()
        });
        sheet
    }

    #[test]
    fn weapons_come_back_and_the_first_is_the_primary_weapon() {
        let raw = serde_json::to_string(&sheet().saved_weapons()).unwrap();
        let mut next = Worksheet::default();
        next.restore_weapons(SavedWeapons::parse(Some(&raw)).unwrap());
        assert_eq!(serde_json::to_string(&next.saved_weapons()).unwrap(), raw);
        assert_eq!(next.roles().primary, Some(next.weapons[0].0));
        assert_eq!(next.weapons[0].1.default_use, Use::Projectile);
        // A later read, after another tab saved, leaves the assignments alone.
        next.roles_mut().primary = None;
        next.restore_weapons(SavedWeapons::parse(Some(&raw)).unwrap());
        assert_eq!(next.roles().primary, None);
    }

    #[test]
    fn a_removed_weapons_identity_is_not_used_again() {
        let mut first = sheet();
        let removed = first.weapons.pop().unwrap().0;
        let raw = serde_json::to_string(&first.saved_weapons()).unwrap();
        let mut next = Worksheet::default();
        next.restore_weapons(SavedWeapons::parse(Some(&raw)).unwrap());
        assert!(next.add_weapon(Weapon::default()).0 > removed.0);
        next.reset();
        assert!(next.weapons.is_empty());
        assert!(next.add_weapon(Weapon::default()).0 > removed.0 + 1);
    }

    #[test]
    fn a_missing_field_has_its_default_and_an_unknown_one_is_refused() {
        let read = |profile: &str, version: u8| {
            SavedWeapons::parse(Some(&format!(
                r#"{{"version":{version},"last_id":3,"weapons":[{{"id":3,"profile":{profile}}}]}}"#
            )))
        };
        let short = read(r#"{"name":"Club","base":"1d6"}"#, 1).unwrap();
        assert_eq!(short.weapons[0].profile.default_use, Use::Melee);
        // An older app must not write a record back without a field it does not know.
        assert!(read(r#"{"name":"Club","base":"1d6","material":"iron"}"#, 1).is_err());
        assert!(
            read(r#"{"name":"Club","base":"1d6"}"#, 2)
                .unwrap_err()
                .contains("Unsupported version")
        );
        assert!(SavedWeapons::parse(Some("{broken")).is_err());
        assert!(SavedWeapons::parse(None).unwrap().weapons.is_empty());
    }
}
