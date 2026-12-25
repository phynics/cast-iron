//! The kind of a weapon: one choice for what the saved record holds in three fields, the type, the
//! size in the hand and the unarmed strike.

use super::{Family, Handling, Weapon};

choices!(Kind {
    Light => "Light melee",
    One => "One-handed melee",
    Two => "Two-handed melee",
    Unarmed => "Unarmed strike",
    Thrown => "Thrown",
    Bow => "Bow",
    Composite => "Composite bow",
    Crossbow => "Crossbow",
    Sling => "Sling",
    Other => "Gun or other ranged",
});

impl Kind {
    /// The last kinds of the list attack at range. They can be of any size in the hand.
    pub(crate) fn is_ranged(self) -> bool {
        self as usize >= Self::Thrown as usize
    }
}

impl Weapon {
    pub(crate) fn kind(&self) -> Kind {
        match self.family {
            _ if self.unarmed => Kind::Unarmed,
            Family::Ordinary | Family::Monk => match self.handling {
                Handling::Light => Kind::Light,
                Handling::One => Kind::One,
                Handling::Two => Kind::Two,
            },
            Family::Thrown => Kind::Thrown,
            Family::Bow => Kind::Bow,
            Family::Composite => Kind::Composite,
            Family::Crossbow => Kind::Crossbow,
            Family::Sling => Kind::Sling,
            Family::OtherProjectile => Kind::Other,
        }
    }

    pub(crate) fn set_kind(&mut self, kind: Kind) {
        let before = self.kind();
        if before == kind {
            return;
        }
        // A monk weapon was a type of its own in version 1.0.
        self.monk |= self.family == Family::Monk;
        self.unarmed = kind == Kind::Unarmed;
        self.set_family(match kind {
            Kind::Light | Kind::One | Kind::Two | Kind::Unarmed => Family::Ordinary,
            Kind::Thrown => Family::Thrown,
            Kind::Bow => Family::Bow,
            Kind::Composite => Family::Composite,
            Kind::Crossbow => Family::Crossbow,
            Kind::Sling => Family::Sling,
            Kind::Other => Family::OtherProjectile,
        });
        match kind {
            Kind::Light | Kind::Unarmed => self.handling = Handling::Light,
            Kind::Two => self.handling = Handling::Two,
            Kind::One => self.handling = Handling::One,
            _ if !before.is_ranged() => self.handling = Handling::One,
            _ => {}
        }
    }

    pub(crate) fn is_monk(&self) -> bool {
        self.monk || self.family == Family::Monk
    }

    pub(crate) fn set_monk(&mut self, on: bool) {
        self.monk = on;
        if self.family == Family::Monk {
            self.family = Family::Ordinary;
        }
    }

    /// The name without the enhancement at its end.
    pub(crate) fn plain_name(&self) -> &str {
        let name = self.name.trim();
        match self.enhancement {
            0 => name,
            value => name.strip_suffix(&format!(" +{value}")).unwrap_or(name),
        }
    }

    /// Changes the enhancement. The number at the end of the name goes with it: from `Longsword +1`
    /// to `Longsword +2`. `names` adds it to a name that has none yet.
    pub(crate) fn enhance(&mut self, enhancement: i32, names: bool) {
        let suffix = |value: i32| match value {
            0 => String::new(),
            value => format!(" +{value}"),
        };
        let old = suffix(self.enhancement);
        self.enhancement = enhancement;
        let plain = self.name.strip_suffix(old.as_str());
        let follows = names || !old.is_empty();
        if let Some(plain) = plain.filter(|plain| follows && !plain.is_empty()) {
            self.name = format!("{plain}{}", suffix(enhancement));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::attack_routine::Use;

    #[test]
    fn every_kind_can_be_chosen_after_every_other() {
        for &from in Kind::ALL {
            for &to in Kind::ALL {
                let mut weapon = Weapon::default();
                weapon.set_kind(from);
                weapon.set_kind(to);
                assert_eq!(weapon.kind(), to, "{from:?} to {to:?}");
                assert_eq!(weapon.unarmed, to == Kind::Unarmed);
                let usual = match to {
                    Kind::Thrown => Use::Thrown,
                    to if to.is_ranged() => Use::Projectile,
                    _ => Use::Melee,
                };
                assert_eq!(weapon.default_use, usual);
                if to.is_ranged() {
                    assert_eq!(weapon.handling, Handling::One);
                }
            }
        }
        // The hand of a ranged weapon stays with another ranged kind, and its rating does not.
        let mut weapon = Weapon::default();
        weapon.set_kind(Kind::Composite);
        weapon.rating = 2;
        weapon.handling = Handling::Light;
        weapon.set_kind(Kind::Crossbow);
        assert_eq!((weapon.rating, weapon.handling), (0, Handling::Light));
    }

    #[test]
    fn a_monk_weapon_of_an_older_record_keeps_its_mark() {
        let old = Weapon {
            family: Family::Monk,
            ..Weapon::default()
        };
        assert!(old.is_monk());
        let mut other = old.clone();
        other.set_kind(Kind::Two);
        assert!(other.is_monk() && other.monk());
        let mut plain = old;
        plain.set_monk(false);
        assert!(!plain.is_monk() && !plain.monk());
        assert_eq!(plain.kind(), Kind::One);
    }

    #[test]
    fn the_enhancement_at_the_end_of_a_name_follows() {
        let named = |name: &str, enhancement| Weapon {
            name: name.into(),
            enhancement,
            ..Weapon::default()
        };
        for (name, from, to, names, after) in [
            ("Longsword", 0, 1, true, "Longsword +1"),
            ("Longsword +1", 1, 0, true, "Longsword"),
            ("Longsword +1", 1, 2, false, "Longsword +2"),
            ("Old faithful", 0, 1, false, "Old faithful"),
            ("Old faithful", 1, 2, false, "Old faithful"),
            ("Dagger +12", 2, 3, false, "Dagger +12"),
            ("", 0, 1, true, ""),
        ] {
            let mut weapon = named(name, from);
            weapon.enhance(to, names);
            assert_eq!((weapon.name.as_str(), weapon.enhancement), (after, to));
        }
        assert_eq!(named("Longsword +1", 1).plain_name(), "Longsword");
        assert_eq!(named("Longsword", 1).plain_name(), "Longsword");
    }
}
