//! A weapon of the library, as the form takes it.

use cast_iron_schema::{Critical, DamageSize, WeaponClass, WeaponEntry, WeaponKind};
use cast_iron_search::normalize;

use super::{Handling, Kind, Size, Weapon};

/// The unarmed strike has no class in print, so nothing in its values says what it is.
const UNARMED: [&str; 2] = [
    "ref/eq-weapon/unarmed-strike",
    "ref/carried/core-rulebook/rules/equipment/weapons/weapon-descriptions/strike/unarmed",
];

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Found {
    pub(crate) title: String,
    /// The title as the find field compares it.
    folded: String,
    /// The dice of a Small and of a Medium weapon, one for each end.
    small: Vec<String>,
    medium: Vec<String>,
    /// One for both ends, or one for each.
    crits: Vec<String>,
    /// What the form fills in, without the values that depend on a size.
    profile: Weapon,
    /// The library says how the weapon attacks. If not, the form asks.
    pub(crate) states_kind: bool,
}

fn crit_text(crit: &Critical) -> String {
    match crit.from {
        20 => format!("×{}", crit.multiplier),
        from => format!("{from}–20/×{}", crit.multiplier),
    }
}

impl Found {
    /// Nothing without damage or a critical: ammunition, or a weapon that prints no values.
    pub(crate) fn new(entry: WeaponEntry) -> Option<Self> {
        let weapon = entry.weapon?;
        let (mut small, mut medium) = (Vec::new(), Vec::new());
        for damage in weapon.damage {
            match damage.size {
                DamageSize::Small => small = damage.ends,
                DamageSize::Medium => medium = damage.ends,
            }
        }
        if (small.is_empty() && medium.is_empty()) || weapon.critical.is_empty() {
            return None;
        }
        let handling = match weapon.class {
            Some(WeaponClass::Light) => Some(Handling::Light),
            Some(WeaponClass::OneHanded) => Some(Handling::One),
            Some(WeaponClass::TwoHanded) => Some(Handling::Two),
            Some(WeaponClass::Ranged) | None => None,
        };
        let melee = handling.map(|handling| match handling {
            Handling::Light => Kind::Light,
            Handling::One => Kind::One,
            Handling::Two => Kind::Two,
        });
        let is_thrown = weapon.kind == Some(WeaponKind::Thrown);
        let kind = match weapon.kind {
            // A weapon of a hand that can also be thrown.
            Some(WeaponKind::Thrown) => melee.or(Some(Kind::Thrown)),
            Some(WeaponKind::Sling) => Some(Kind::Sling),
            Some(WeaponKind::CompositeBow) => Some(Kind::Composite),
            Some(WeaponKind::Bow) => Some(Kind::Bow),
            Some(WeaponKind::Crossbow) => Some(Kind::Crossbow),
            Some(WeaponKind::Firearm | WeaponKind::Projectile) => Some(Kind::Other),
            None if UNARMED.contains(&entry.id.as_str()) => Some(Kind::Unarmed),
            None => melee,
        };
        let mut profile = Weapon {
            throwable: is_thrown && kind != Some(Kind::Thrown),
            monk: weapon.special.iter().any(|word| word == "monk"),
            shield: entry.armor.is_some_and(|armor| armor.is_shield()),
            ..Weapon::default()
        };
        if let Some(kind) = kind {
            profile.set_kind(kind);
            if let Some(handling) = handling {
                profile.handling = handling;
            } else if entry.id.as_str() == "ref/eq-weapon/hand-crossbow" {
                // The hand crossbow specifies light penalties for firing one in each hand.
                profile.handling = Handling::Light;
            }
        }
        Some(Self {
            folded: normalize(&entry.title),
            title: entry.title,
            small,
            medium,
            crits: weapon.critical.iter().map(crit_text).collect(),
            profile,
            states_kind: kind.is_some(),
        })
    }

    /// The dice of the ends for a size. A weapon that prints one size has the same for both.
    fn ends(&self, is_small: bool) -> &[String] {
        let (own, other) = if is_small {
            (&self.small, &self.medium)
        } else {
            (&self.medium, &self.small)
        };
        if own.is_empty() { other } else { own }
    }

    /// Whether the size of the weapon is a choice.
    pub(crate) fn has_sizes(&self) -> bool {
        !self.small.is_empty() && !self.medium.is_empty()
    }

    pub(crate) fn weapon(&self, is_small: bool) -> Weapon {
        Weapon {
            name: self.title.clone(),
            base: self.ends(is_small)[0].clone(),
            crit: self.crits[0].clone(),
            ..self.profile.clone()
        }
    }

    /// The other end of a double weapon: a light weapon for the off hand, without the enhancement of
    /// the first end, because each end has its own.
    pub(crate) fn second_end(&self, is_small: bool, name: &str) -> Option<Weapon> {
        let base = self.ends(is_small).get(1)?.clone();
        let mut weapon = Weapon {
            name: format!("{name}, second end"),
            base,
            crit: self.crits.last()?.clone(),
            monk: self.profile.monk,
            ..Weapon::default()
        };
        weapon.set_kind(Kind::Light);
        Some(weapon)
    }

    /// Whether the title has every word of a text, in any order: `heavy shield` finds
    /// `Shield, Heavy`. The text is as [`normalize`] gives it.
    fn has(&self, text: &str) -> bool {
        text.split(' ').all(|word| self.folded.contains(word))
    }
}

/// The weapons by name. A printing that fills in the same as another stands there once.
pub(crate) fn shelf(entries: Vec<WeaponEntry>) -> Vec<Found> {
    let mut all: Vec<Found> = entries.into_iter().filter_map(Found::new).collect();
    cast_iron_sort::sort_by(&mut all, |a, b| a.folded.cmp(&b.folded));
    all.dedup();
    all
}

/// The places of the weapons that a text finds. The titles that start with it come first.
pub(crate) fn find(shelf: &[Found], text: &str) -> Vec<u32> {
    let text = normalize(text);
    let mut first = Vec::new();
    let mut rest = Vec::new();
    for (place, found) in shelf.iter().enumerate() {
        if found.folded.starts_with(&text) {
            first.push(place as u32);
        } else if found.has(&text) {
            rest.push(place as u32);
        }
    }
    first.append(&mut rest);
    first
}

/// Whether a character of this size starts with a Small weapon.
pub(crate) fn takes_small(size: Size) -> bool {
    (size as usize) < Size::Medium as usize
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::attack_routine::{Grip, Use, Worksheet, signed};

    fn entries(json: &str) -> Vec<WeaponEntry> {
        serde_json::from_str(json).unwrap()
    }

    /// Entries of the library with the keys that it writes, and without most of their text.
    fn library() -> Vec<Found> {
        shelf(entries(
            r#"[
            {"id":"ref/eq-weapon/longsword","title":"Longsword","body":[{"type":"rule"}],"weapon":{"proficiency":"martial","class":"one-handed","damage":[{"size":"small","ends":["1d6"]},{"size":"medium","ends":["1d8"]}],"critical":[{"from":19,"multiplier":2}],"types":["S"],"groups":["Blades, Heavy"]}},
            {"id":"ref/eq-weapon/composite-longbow","title":"Composite longbow","weapon":{"kind":"composite-bow","class":"ranged","damage":[{"size":"small","ends":["1d6"]},{"size":"medium","ends":["1d8"]}],"critical":[{"from":20,"multiplier":3}],"range":110}},
            {"id":"ref/eq-weapon/quarterstaff","title":"Quarterstaff","weapon":{"class":"two-handed","damage":[{"size":"small","ends":["1d4","1d4"]},{"size":"medium","ends":["1d6","1d6"]}],"critical":[{"from":20,"multiplier":2}],"special":["double","monk"]}},
            {"id":"ref/eq-weapon/gnome-hooked-hammer","title":"Gnome hooked hammer","weapon":{"class":"two-handed","damage":[{"size":"small","ends":["1d6","1d4"]},{"size":"medium","ends":["1d8","1d6"]}],"critical":[{"from":20,"multiplier":3},{"from":20,"multiplier":4}],"special":["double"]}},
            {"id":"ref/eq-weapon/halfling-stitched-sling","title":"Halfling stitched sling","weapon":{"class":"ranged","damage":[{"size":"small","ends":["1d4"]},{"size":"medium","ends":["1d6"]}],"critical":[{"from":20,"multiplier":2}]}},
            {"id":"ref/eq-weapon/dagger","title":"Dagger","weapon":{"kind":"thrown","class":"light","damage":[{"size":"small","ends":["1d3"]},{"size":"medium","ends":["1d4"]}],"critical":[{"from":19,"multiplier":2}]}},
            {"id":"ref/eq-weapon/javelin","title":"Javelin","weapon":{"kind":"thrown","class":"ranged","damage":[{"size":"medium","ends":["1d6"]}],"critical":[{"from":20,"multiplier":2}]}},
            {"id":"ref/tech-weapon/rifle","title":"Rifle","weapon":{"kind":"firearm","class":"two-handed","damage":[{"size":"medium","ends":["1d10"]}],"critical":[{"from":20,"multiplier":4}]}},
            {"id":"ref/eq-weapon/unarmed-strike","title":"Unarmed Strike","weapon":{"damage":[{"size":"small","ends":["1d2"]},{"size":"medium","ends":["1d3"]}],"critical":[{"from":20,"multiplier":2}]}},
            {"id":"ref/eq-armor/shield/heavy","title":"Shield, Heavy","weapon":{"class":"one-handed","damage":[{"size":"medium","ends":["1d4"]}],"critical":[{"from":20,"multiplier":2}]},"armor":{"class":"shield","bonus":2}},
            {"id":"ref/carried/harpoon","title":"Harpoon","weapon":{"class":"one-handed","damage":[{"size":"medium","ends":["1d8"]}],"critical":[{"from":20,"multiplier":3}]}},
            {"id":"ref/eq-weapon/harpoon","title":"Harpoon","weapon":{"class":"one-handed","damage":[{"size":"medium","ends":["1d8"]}],"critical":[{"from":20,"multiplier":3}]}},
            {"id":"ref/carried/arrows","title":"Arrows","weapon":{"class":"ranged"}}
            ]"#,
        ))
    }

    fn named<'a>(all: &'a [Found], title: &str) -> &'a Found {
        all.iter().find(|found| found.title == title).unwrap()
    }

    #[test]
    fn a_weapon_fills_in_what_the_library_states() {
        let all = library();
        for (title, base, crit, kind) in [
            ("Longsword", "1d8", "19–20/×2", Kind::One),
            ("Composite longbow", "1d8", "×3", Kind::Composite),
            ("Quarterstaff", "1d6", "×2", Kind::Two),
            ("Dagger", "1d4", "19–20/×2", Kind::Light),
            ("Javelin", "1d6", "×2", Kind::Thrown),
            ("Rifle", "1d10", "×4", Kind::Other),
            ("Unarmed Strike", "1d3", "×2", Kind::Unarmed),
            ("Shield, Heavy", "1d4", "×2", Kind::One),
        ] {
            let found = named(&all, title);
            let weapon = found.weapon(false);
            assert!(found.states_kind);
            assert_eq!(
                (
                    weapon.name.as_str(),
                    weapon.base.as_str(),
                    weapon.crit.as_str()
                ),
                (title, base, crit)
            );
            assert_eq!(weapon.kind(), kind, "{title}");
            assert!(!weapon.unusual_base() && !weapon.unusual_crit());
        }
        let weapon = |title| named(&all, title).weapon(false);
        assert!(weapon("Dagger").can_throw() && weapon("Dagger").default_use == Use::Melee);
        assert!(!weapon("Longsword").can_throw());
        assert_eq!(weapon("Javelin").default_use, Use::Thrown);
        assert_eq!(weapon("Rifle").handling, Handling::Two);
        assert!(weapon("Quarterstaff").monk() && weapon("Unarmed Strike").monk());
        assert!(weapon("Shield, Heavy").shield && !weapon("Longsword").shield);
    }

    #[test]
    fn a_weapon_without_a_kind_is_not_given_one() {
        let all = library();
        assert!(!named(&all, "Halfling stitched sling").states_kind);
        // Two printings with the same values are one weapon, and ammunition is none.
        let titles = |title: &str| all.iter().filter(|found| found.title == title).count();
        assert_eq!((titles("Harpoon"), titles("Arrows")), (1, 0));
    }

    #[test]
    fn the_size_decides_the_dice() {
        let all = library();
        let sword = named(&all, "Longsword");
        assert!(sword.has_sizes() && takes_small(Size::Small) && takes_small(Size::Tiny));
        assert_eq!(sword.weapon(true).base, "1d6");
        assert!(!takes_small(Size::Medium) && !takes_small(Size::Large));
        let javelin = named(&all, "Javelin");
        assert!(!javelin.has_sizes());
        assert_eq!(javelin.weapon(true).base, "1d6");
    }

    #[test]
    fn the_second_end_is_a_light_weapon_for_the_off_hand() {
        let all = library();
        assert!(named(&all, "Longsword").second_end(false, "").is_none());
        let hammer = named(&all, "Gnome hooked hammer");
        let end = hammer.second_end(false, "Hammer").unwrap();
        assert_eq!(
            (end.name.as_str(), end.base.as_str(), end.crit.as_str()),
            ("Hammer, second end", "1d6", "×4")
        );
        let staff = named(&all, "Quarterstaff");
        let mut sheet = Worksheet::default();
        sheet.who.bab = 1;
        sheet.who.strength = 3;
        sheet.who.fighting = crate::attack_routine::Fighting::Basic;
        sheet.who.grip = Grip::Pair;
        sheet.who.primary = Some(sheet.add_weapon(staff.weapon(false)));
        let end = staff.second_end(false, "Quarterstaff").unwrap();
        assert!(end.monk() && end.kind() == Kind::Light);
        sheet.who.off = Some(sheet.add_weapon(end));
        let rolls = sheet.sequence().rows.into_iter().map(|roll| {
            let math = roll.math.unwrap();
            format!("{} {}", signed(math.bonus()), math.damage_line())
        });
        // Both ends take −2, and the second adds half the Strength.
        assert_eq!(rolls.collect::<Vec<_>>(), ["+2 1d6+3, ×2", "+2 1d6+1, ×2"]);
    }

    #[test]
    fn a_text_finds_the_titles_that_start_with_it_first() {
        let all = library();
        let titles = |text| {
            let found = find(&all, text).into_iter();
            let titles = found.map(|place| all[place as usize].title.as_str());
            titles.collect::<Vec<_>>()
        };
        assert_eq!(titles("long"), ["Longsword", "Composite longbow"]);
        assert_eq!(titles(" Heavy  shield "), ["Shield, Heavy"]);
        assert!(titles("bite").is_empty());
        assert_eq!(titles("").len(), all.len());
        assert_eq!(titles("")[0], "Composite longbow");
    }
}
