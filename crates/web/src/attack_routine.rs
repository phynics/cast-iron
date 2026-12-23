//! Attack worksheet. The calculator has no browser or storage dependency. The weapons have a saved
//! form ([`saved`]); everything else lasts until a reload.

mod calculate;
pub(crate) mod saved;
pub(crate) use calculate::{Breakdown, NO_WEAPON, Sequence};

macro_rules! choices {
    ($name:ident { $first:ident => $first_label:literal, $($value:ident => $label:literal),+ $(,)? }) => {
        // The variant names are the saved values.
        #[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, serde::Serialize, serde::Deserialize)]
        pub(crate) enum $name {
            #[default]
            $first,
            $($value),+
        }

        impl $name {
            pub(crate) const ALL: &'static [Self] = &[Self::$first, $(Self::$value),+];

            pub(crate) const fn label(self) -> &'static str {
                match self {
                    Self::$first => $first_label,
                    $(Self::$value => $label),+
                }
            }
        }
    };
}

choices!(Routine {
    Full => "Full attack",
    Natural => "Full attack · Natural attacks",
    Single => "Single attack",
    Original => "Flurry · Original monk",
    Unchained => "Flurry · Unchained monk",
    SpellCombat => "Spell Combat",
});
choices!(Grip { One => "One-handed", Two => "Two-handed", Pair => "Two weapons" });
choices!(Handling { One => "One-handed", Light => "Light", Two => "Two-handed" });
choices!(Fighting { None => "None", Basic => "Two-Weapon Fighting", Improved => "Improved TWF", Greater => "Greater TWF" });
choices!(Spellstrike { None => "None", Before => "Before weapon attacks", After => "After weapon attacks" });
choices!(Family {
    Ordinary => "Ordinary",
    Thrown => "Thrown-capable",
    Monk => "Monk weapon",
    Bow => "Bow",
    Composite => "Composite bow",
    Crossbow => "Crossbow",
    Sling => "Sling",
    OtherProjectile => "Other projectile",
});
choices!(Use { Melee => "Melee", Thrown => "Thrown", Projectile => "Projectile" });
choices!(Ability { Auto => "Auto", Strength => "STR", Dexterity => "DEX", None => "None" });
choices!(Scaling { Auto => "Auto", Half => "Half", Full => "Full", OneAndHalf => "1½ ×" });
choices!(Timing { Hit => "Per hit", Roll => "Once per roll", Conditional => "Conditional" });

impl Routine {
    pub(crate) fn flurry(self) -> bool {
        matches!(self, Self::Original | Self::Unchained)
    }

    pub(crate) fn full(self) -> bool {
        self != Self::Single
    }

    pub(crate) fn iteratives(self) -> bool {
        self.full() && self != Self::Natural
    }
}

impl Family {
    pub(crate) fn projectile(self) -> bool {
        matches!(
            self,
            Self::Bow | Self::Composite | Self::Crossbow | Self::Sling | Self::OtherProjectile
        )
    }

    fn bow(self) -> bool {
        matches!(self, Self::Bow | Self::Composite)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub(crate) struct WeaponId(pub(crate) u32);

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct ExtraDamage {
    pub(crate) id: u32,
    pub(crate) expression: String,
    pub(crate) timing: Timing,
}

/// The field names are the saved names. A new field reads as its default from an older record.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Weapon {
    pub(crate) name: String,
    pub(crate) base: String,
    pub(crate) crit: String,
    pub(crate) family: Family,
    pub(crate) default_use: Use,
    pub(crate) handling: Handling,
    pub(crate) throwable: bool,
    pub(crate) monk: bool,
    pub(crate) unarmed: bool,
    pub(crate) shield: bool,
    pub(crate) rating: i32,
    pub(crate) enhancement: i32,
    pub(crate) attack: Ability,
    pub(crate) damage: Ability,
    pub(crate) scaling: [Scaling; 3],
    pub(crate) other_attack: i32,
    pub(crate) other_damage: i32,
    pub(crate) extra: Vec<ExtraDamage>,
    pub(crate) deadly_aim_excluded: bool,
    pub(crate) power_damage_excluded: bool,
    pub(crate) natural_power: bool,
}

impl Weapon {
    pub(crate) fn set_family(&mut self, family: Family) {
        if self.family != family {
            self.rating = 0;
            self.scaling.fill(Scaling::Auto);
            self.default_use = match family {
                family if family.projectile() => Use::Projectile,
                Family::Thrown => Use::Thrown,
                _ => Use::Melee,
            };
            self.family = family;
        }
    }

    pub(crate) fn can_throw(&self) -> bool {
        self.family == Family::Thrown || self.throwable
    }

    /// Throwing a weapon that is not made for it has a −4 penalty.
    pub(crate) fn improvised(&self, use_: Use) -> bool {
        use_ == Use::Thrown && !self.can_throw()
    }

    fn light(&self) -> bool {
        self.unarmed || self.handling == Handling::Light
    }

    fn monk(&self) -> bool {
        self.family == Family::Monk || self.monk || self.unarmed
    }

    /// The base damage does not start as dice or a number do. Any text is kept: this is a hint.
    pub(crate) fn unusual_base(&self) -> bool {
        let text = self.base.trim();
        let rest = text.trim_start_matches(|c: char| c.is_ascii_digit());
        let count = &text[..text.len() - rest.len()];
        let zero = |digits: &str| !digits.is_empty() && digits.chars().all(|c| c == '0');
        let Some(sides) = rest.strip_prefix(['d', 'D']) else {
            return count.is_empty() && !text.is_empty();
        };
        let after = sides.trim_start_matches(|c: char| c.is_ascii_digit());
        let digits = &sides[..sides.len() - after.len()];
        zero(count) || zero(digits) || (digits.is_empty() && !after.is_empty())
    }

    /// The critical text is no range or multiplier: `often`, `25-30/x0`.
    pub(crate) fn unusual_crit(&self) -> bool {
        self.crit
            .split(['-', '–', '−', '/', '×', 'x', 'X', ' '])
            .filter(|part| !part.is_empty())
            .any(|part| !part.parse::<u8>().is_ok_and(|n| (1..=20).contains(&n)))
    }

    pub(crate) fn uses(&self) -> &'static [Use] {
        if self.family.projectile() {
            Use::ALL
        } else {
            &Use::ALL[..2]
        }
    }

    pub(crate) fn choice(&self) -> String {
        use std::fmt::Write as _;

        let mut label = format!("{} · {} · {}", self.name, self.base, self.family.label());
        if self.enhancement != 0 {
            let _ = write!(label, " · {:+} enhancement", self.enhancement);
        }
        if self.other_attack != 0 || self.other_damage != 0 {
            let _ = write!(
                label,
                " · {:+} attack / {:+} damage",
                self.other_attack, self.other_damage
            );
        }
        label
    }
}

/// Source identity is independent of visual order and of the assigned profile.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub(crate) enum Source {
    Primary(u8),
    Off(u8),
    Flurry(u8),
    Secondary(u32),
    Extra,
    Rapid,
    Ki,
    Spellstrike,
    Manual(u32),
}

impl Source {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Primary(0) => "Primary",
            Self::Primary(_) => "Iterative",
            Self::Off(_) => "Off hand",
            Self::Flurry(_) => "Flurry",
            Self::Secondary(_) => "Secondary natural",
            Self::Extra => "Extra attack",
            Self::Rapid => "Rapid Shot",
            Self::Ki => "Ki",
            Self::Spellstrike => "Spellstrike",
            Self::Manual(_) => "Additional attack",
        }
    }

    /// The first choice is the fallback if an edit invalidates both the override and default.
    pub(crate) fn allowed_uses(self, weapon: &Weapon) -> &'static [Use] {
        match self {
            Self::Secondary(_) | Self::Spellstrike => &[Use::Melee],
            Self::Rapid if weapon.family.projectile() => &[Use::Projectile, Use::Thrown],
            Self::Rapid => &[Use::Thrown],
            _ => weapon.uses(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum Hand {
    #[default]
    Primary,
    Off,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Scope {
    Primary,
    Off,
    Weapon(WeaponId),
    Roll(Routine, Source),
}

#[derive(Clone, Debug)]
pub(crate) struct Modifier {
    pub(crate) scope: Scope,
    pub(crate) name: String,
    pub(crate) attack: i32,
    pub(crate) damage: i32,
    pub(crate) extra: ExtraDamage,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Additional {
    pub(crate) id: u32,
    pub(crate) name: String,
    pub(crate) weapon: Option<WeaponId>,
    pub(crate) hand: Hand,
    pub(crate) step: i32,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Combat {
    pub(crate) power: bool,
    pub(crate) expertise: bool,
    pub(crate) defensive: bool,
    pub(crate) acrobatics: bool,
    pub(crate) aim: bool,
    pub(crate) rapid: bool,
    pub(crate) many: bool,
    pub(crate) extra: bool,
    pub(crate) ki: bool,
    pub(crate) attack: i32,
    pub(crate) damage: i32,
    pub(crate) casting_penalty: i32,
    pub(crate) spellstrike: Spellstrike,
}

#[derive(Clone, Debug)]
pub(crate) struct Override {
    source: Source,
    /// None follows the role, Some points to an explicit profile, even if later deleted.
    weapon: Option<WeaponId>,
    uses: Vec<(WeaponId, Use)>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Assignments {
    pub(crate) primary: Option<WeaponId>,
    pub(crate) off: Option<WeaponId>,
    pub(crate) grip: Grip,
    pub(crate) secondary: Vec<(u32, Option<WeaponId>)>,
    pub(crate) manual: Vec<Additional>,
    overrides: Vec<Override>,
    visited: bool,
}

impl Assignments {
    fn assignment(&self, source: Source) -> Option<&Override> {
        self.overrides.iter().find(|item| item.source == source)
    }

    fn edit(&mut self, source: Source) -> &mut Override {
        let index = self.overrides.iter().position(|item| item.source == source);
        let index = index.unwrap_or_else(|| {
            self.overrides.push(Override {
                source,
                weapon: None,
                uses: Vec::new(),
            });
            self.overrides.len() - 1
        });
        &mut self.overrides[index]
    }

    pub(crate) fn pick(&mut self, source: Source, weapon: Option<WeaponId>) {
        let entry = self.edit(source);
        if let Some(id) = weapon {
            entry.uses.retain(|(current, _)| *current != id);
        }
        entry.weapon = weapon;
    }

    pub(crate) fn set_use(&mut self, source: Source, id: WeaponId, use_: Use) {
        let entry = self.edit(source);
        entry.uses.retain(|(current, _)| *current != id);
        entry.uses.push((id, use_));
    }

    pub(crate) fn restore(&mut self, source: Source) {
        self.overrides.retain(|entry| entry.source != source);
    }

    pub(crate) fn restore_all(&mut self) {
        self.overrides.clear();
    }

    pub(crate) fn has_overrides(&self) -> bool {
        !self.overrides.is_empty()
    }

    pub(crate) fn explicit_weapon(&self, source: Source) -> Option<WeaponId> {
        self.assignment(source).and_then(|item| item.weapon)
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Worksheet {
    pub(crate) bab: i32,
    pub(crate) strength: i32,
    pub(crate) dexterity: i32,
    pub(crate) size: i32,
    pub(crate) monk_level: i32,
    pub(crate) other_bab: i32,
    pub(crate) routine: Routine,
    pub(crate) fighting: Fighting,
    pub(crate) shield_master: bool,
    pub(crate) double_slice: bool,
    pub(crate) multiattack: bool,
    pub(crate) combat: Combat,
    pub(crate) modifiers: Vec<(u32, Modifier)>,
    pub(crate) weapons: Vec<(WeaponId, Weapon)>,
    assignments: [Assignments; Routine::ALL.len()],
    next_id: u32,
}

impl Worksheet {
    pub(crate) fn roles(&self) -> &Assignments {
        &self.assignments[self.routine as usize]
    }

    pub(crate) fn roles_mut(&mut self) -> &mut Assignments {
        &mut self.assignments[self.routine as usize]
    }

    pub(crate) fn id(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id
    }

    pub(crate) fn add_weapon(&mut self, weapon: Weapon) -> WeaponId {
        let id = WeaponId(self.id());
        self.weapons.push((id, weapon));
        id
    }

    pub(crate) fn weapon(&self, id: WeaponId) -> Option<&Weapon> {
        self.weapons
            .iter()
            .find(|(key, _)| *key == id)
            .map(|(_, weapon)| weapon)
    }

    pub(crate) fn twf(&self) -> bool {
        self.routine == Routine::Full && self.roles().grip == Grip::Pair
    }

    /// The hand that a new weapon fills unless the reader chooses otherwise.
    pub(crate) fn empty_hand(&self) -> Option<Hand> {
        let roles = self.roles();
        let empty = |id: Option<WeaponId>| id.and_then(|id| self.weapon(id)).is_none();
        if empty(roles.primary) {
            Some(Hand::Primary)
        } else if self.twf() && empty(roles.off) {
            Some(Hand::Off)
        } else {
            None
        }
    }

    pub(crate) fn choose_routine(&mut self, routine: Routine) {
        if routine.flurry() && self.monk_level == 0 {
            self.monk_level = 1;
        }
        if self.routine != routine {
            let previous = self.roles();
            let next = &self.assignments[routine as usize];
            let initial = !next.visited;
            let primary = previous.primary;
            let off = previous.off;
            let grip = previous.grip;
            self.roles_mut().visited = true;
            self.routine = routine;
            if initial {
                let roles = self.roles_mut();
                roles.primary = primary;
                roles.off = off;
                roles.grip = if routine == Routine::SpellCombat {
                    Grip::One
                } else {
                    grip
                };
            }
            self.roles_mut().visited = true;
        }
    }

    pub(crate) fn clear_turn(&mut self) {
        self.combat = Combat::default();
        self.modifiers.clear();
        for roles in &mut self.assignments {
            roles.manual.clear();
            roles
                .overrides
                .retain(|entry| !matches!(entry.source, Source::Manual(_)));
        }
    }
}

#[cfg(test)]
mod tests;
