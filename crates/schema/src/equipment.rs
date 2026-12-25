//! Typed values of weapons and armor (#671), and the numeric price of an item (#672).
//!
//! The corpus does not store them: the compiler reads them from the printed stat blocks of an
//! item (`docs/decisions/2026-12-22-weapon-and-armor-statistics.md`). An entry can have both
//! groups, as a shield does. The one exception is [`WeaponKind`], which print does not state: the
//! corpus stores it as the reviewed `weapon_kind` of an item.
//!
//! Without the `printed-fields` feature these fields of [`crate::RuleEntry`] are zero-sized and
//! skipped, as for [`crate::hazards`]. The client leaves it off, and reads what a tool needs of a
//! weapon with [`WeaponEntry`], which passes over the rest of an entry.

use crate::EntryId;
#[cfg(not(feature = "printed-fields"))]
use crate::hazards::Absent;
use serde::{Deserialize, Serialize};

/// What [`crate::RuleEntry::weapon`] holds.
#[cfg(feature = "printed-fields")]
pub type Weapon = Box<WeaponFields>;
/// What [`crate::RuleEntry::armor`] holds.
#[cfg(feature = "printed-fields")]
pub type Armor = Box<ArmorFields>;
#[cfg(not(feature = "printed-fields"))]
pub type Weapon = Absent;
#[cfg(not(feature = "printed-fields"))]
pub type Armor = Absent;

/// What [`crate::RuleEntry::price_cp`] holds: whole copper pieces (1 gp = 100). The printed
/// price stays in the entry; this is the number to sort and filter by.
#[cfg(feature = "printed-fields")]
pub type PriceCp = u64;
#[cfg(not(feature = "printed-fields"))]
pub type PriceCp = AbsentNumber;
/// [`Absent`] for a key whose type is `Copy` when the feature is on, so that one line of code
/// copies it in both builds.
#[cfg(not(feature = "printed-fields"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AbsentNumber {}

#[cfg(feature = "printed-fields")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WeaponProficiency {
    Simple,
    Martial,
    Exotic,
}

/// How a weapon attacks at range, which its printed rows do not say: it decides the Strength
/// bonus on damage, among other things. A melee weapon that can be thrown is [`Self::Thrown`]
/// and keeps its [`WeaponClass`]. A weapon without a kind is used in melee, or makes no ranged
/// attack roll.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WeaponKind {
    /// Full Strength bonus on damage.
    Thrown,
    /// Full Strength bonus on damage.
    Sling,
    /// Strength bonus up to the rating of the bow.
    CompositeBow,
    /// Only a Strength penalty.
    Bow,
    /// No Strength on damage.
    Crossbow,
    /// No Strength on damage.
    Firearm,
    /// Fired, and none of the above: a blowgun, a wrist launcher, heavy weaponry. No Strength on
    /// damage, apart from a spear-sling with a strength rating.
    Projectile,
}

#[cfg(feature = "printed-fields")]
impl WeaponKind {
    pub const ALL: [Self; 7] = [
        Self::Thrown,
        Self::Sling,
        Self::CompositeBow,
        Self::Bow,
        Self::Crossbow,
        Self::Firearm,
        Self::Projectile,
    ];

    /// The spelling in the corpus and in the library.
    pub fn slug(self) -> &'static str {
        match self {
            Self::Thrown => "thrown",
            Self::Sling => "sling",
            Self::CompositeBow => "composite-bow",
            Self::Bow => "bow",
            Self::Crossbow => "crossbow",
            Self::Firearm => "firearm",
            Self::Projectile => "projectile",
        }
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.slug() == slug)
    }
}

/// The group of the weapon table. A ranged weapon is `Ranged`, whatever hands it takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WeaponClass {
    Light,
    OneHanded,
    TwoHanded,
    Ranged,
}

/// The two sizes that the weapon tables print.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DamageSize {
    Small,
    Medium,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeaponDamage {
    pub size: DamageSize,
    /// Dice as printed, such as `1d8`: one for each end of a double weapon.
    pub ends: Vec<String>,
}

/// A threat range and a multiplier: `19-20/×2` is from 19, times 2; `×3` is from 20.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Critical {
    pub from: u8,
    pub multiplier: u8,
}

/// Bludgeoning, piercing or slashing.
#[cfg(feature = "printed-fields")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PhysicalDamage {
    B,
    P,
    S,
}

/// How two or more damage types apply: `P or S` is `Any`, `B and P` is `All`.
#[cfg(feature = "printed-fields")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TypesJoin {
    Any,
    All,
}

#[cfg(feature = "printed-fields")]
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct WeaponFields {
    /// Absent from a library of an older corpus, and on a weapon that has no kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<WeaponKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proficiency: Option<WeaponProficiency>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<WeaponClass>,
    /// Small before Medium.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub damage: Vec<WeaponDamage>,
    /// One item, or one for each end when the ends differ.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub critical: Vec<Critical>,
    /// Range increment in feet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub types: Vec<PhysicalDamage>,
    /// Present when `types` holds two or more.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub types_join: Option<TypesJoin>,
    /// Special qualities in lower case, such as `trip` and `see text`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub special: Vec<String>,
    /// Weapon groups as printed, such as `Blades, Light`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<String>,
    /// As printed, such as `1-2 (5 ft.)`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub misfire: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capacity: Option<u32>,
}

/// An entry as a list of weapons reads it. The text and the other values are passed over, so a
/// whole shard costs little.
#[derive(Debug, Clone, Deserialize)]
pub struct WeaponEntry {
    pub id: EntryId,
    pub title: String,
    #[serde(default)]
    pub weapon: Option<WeaponValues>,
    #[serde(default)]
    pub armor: Option<ArmorValues>,
}

/// The part of `WeaponFields` that an attack needs.
#[derive(Debug, Clone, Deserialize)]
pub struct WeaponValues {
    #[serde(default)]
    pub kind: Option<WeaponKind>,
    #[serde(default)]
    pub class: Option<WeaponClass>,
    #[serde(default)]
    pub damage: Vec<WeaponDamage>,
    #[serde(default)]
    pub critical: Vec<Critical>,
    #[serde(default)]
    pub special: Vec<String>,
}

/// The part of `ArmorFields` that tells a shield from armor.
#[derive(Debug, Clone, Deserialize)]
pub struct ArmorValues {
    #[serde(default)]
    pub class: Option<String>,
}

impl ArmorValues {
    pub fn is_shield(&self) -> bool {
        self.class.as_deref() == Some("shield")
    }
}

/// Whether the entry can state a weapon, by its id. The items fill dozens of shards and weapons are
/// in a few, so a list of weapons reads only the shards of these ids. `cargo xtask content` fails
/// when a weapon with damage and a critical has another id.
pub fn can_state_weapon(id: &EntryId) -> bool {
    [
        "ref/eq-weapon/",
        "ref/tech-weapon/",
        "ref/eq-armor/",
        "ref/eq-armorenh/",
        "ref/carried/",
    ]
    .iter()
    .any(|start| id.as_str().starts_with(start))
}

/// `Shield` says that the bonus is a shield bonus.
#[cfg(feature = "printed-fields")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ArmorClass {
    Light,
    Medium,
    Heavy,
    Shield,
}

#[cfg(feature = "printed-fields")]
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ArmorFields {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<ArmorClass>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bonus: Option<u8>,
    /// Absent when print gives no limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_dex: Option<u8>,
    /// Zero or negative, as printed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check_penalty: Option<i8>,
    /// Arcane spell failure in percent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spell_failure: Option<u8>,
    /// Speed in feet of a wearer whose base speed is 30 feet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed_30: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed_20: Option<u16>,
}

#[cfg(all(test, feature = "printed-fields"))]
mod tests {
    use super::*;

    #[test]
    fn a_list_of_weapons_reads_what_the_compiler_writes() {
        let fields = WeaponFields {
            kind: Some(WeaponKind::CompositeBow),
            proficiency: Some(WeaponProficiency::Martial),
            class: Some(WeaponClass::Ranged),
            damage: vec![WeaponDamage {
                size: DamageSize::Small,
                ends: vec!["1d6".into(), "1d4".into()],
            }],
            critical: vec![Critical {
                from: 19,
                multiplier: 2,
            }],
            range: Some(110),
            special: vec!["double".into()],
            ..WeaponFields::default()
        };
        let armor = ArmorFields {
            class: Some(ArmorClass::Shield),
            ..ArmorFields::default()
        };
        let entry = serde_json::json!({
            "id": "ref/eq-weapon/bow", "kind": "item", "title": "Bow", "body": [{"type": "rule"}],
            "weapon": fields, "armor": armor,
        });
        let read: WeaponEntry = serde_json::from_value(entry).unwrap();
        let weapon = read.weapon.unwrap();
        assert_eq!((weapon.kind, weapon.class), (fields.kind, fields.class));
        assert_eq!(
            (weapon.damage, weapon.critical),
            (fields.damage, fields.critical)
        );
        assert_eq!(weapon.special, fields.special);
        assert!(read.armor.unwrap().is_shield() && can_state_weapon(&read.id));
        let light: WeaponValues = serde_json::from_str(r#"{"class":"light"}"#).unwrap();
        assert!(light.kind.is_none() && light.damage.is_empty());
    }
}
