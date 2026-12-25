//! Attack worksheet. The calculator has no browser or storage dependency. A [`Character`] and its
//! weapons have a saved form ([`saved`]); the turn lasts until a reload.

macro_rules! choices {
    ($name:ident { $first:ident => $first_label:literal, $($value:ident => $label:literal),+ $(,)? }) => {
        choices!($name = $first { $first => $first_label, $($value => $label),+ });
    };
    ($name:ident = $default:ident { $first:ident => $first_label:literal, $($value:ident => $label:literal),+ $(,)? }) => {
        // The variant names are the saved values.
        #[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, serde::Serialize, serde::Deserialize)]
        pub(crate) enum $name {
            $first,
            $($value),+
        }

        impl Default for $name {
            fn default() -> Self {
                Self::$default
            }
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

mod calculate;
mod found;
mod kind;
pub(crate) mod saved;
mod undo;
pub(crate) use calculate::{Breakdown, NO_WEAPON, Roll, Sequence, rule};
pub(crate) use found::{Found, find, shelf, takes_small};
pub(crate) use kind::Kind;
pub(crate) use undo::{Roster, Undo};

choices!(Routine {
    Full => "Full attack",
    Natural => "Natural attacks",
    Single => "Single attack",
    Original => "Flurry of blows",
    Unchained => "Flurry of blows",
    SpellCombat => "Spell Combat",
});
choices!(Grip { One => "One-handed", Two => "Two-handed", Pair => "Two weapons" });
choices!(Handling { One => "One-handed", Light => "Light", Two => "Two-handed" });
choices!(Fighting { None => "None", Basic => "Two-Weapon Fighting", Improved => "Improved Two-Weapon Fighting", Greater => "Greater Two-Weapon Fighting" });
choices!(Flurry { None => "None", Original => "Original monk", Unchained => "Unchained monk" });
choices!(Size = Medium {
    Fine => "Fine",
    Diminutive => "Diminutive",
    Tiny => "Tiny",
    Small => "Small",
    Medium => "Medium",
    Large => "Large",
    Huge => "Huge",
    Gargantuan => "Gargantuan",
    Colossal => "Colossal",
});
choices!(Spellstrike { None => "None", Before => "Before weapon attacks", After => "After weapon attacks" });
/// The saved type of a weapon. The reader sees its [`Kind`]. The variant names are the saved values.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) enum Family {
    #[default]
    Ordinary,
    /// A weapon that is thrown first of all.
    Thrown,
    /// Only a record of version 1.2 and older has it: [`Weapon::monk`] says the same.
    Monk,
    Bow,
    Composite,
    Crossbow,
    Sling,
    OtherProjectile,
}

choices!(Use { Melee => "Melee", Thrown => "Thrown", Projectile => "Projectile" });
choices!(Ability { Auto => "Auto", Strength => "Strength", Dexterity => "Dexterity", None => "None" });
choices!(Scaling { Auto => "Auto", Half => "½", Full => "1", OneAndHalf => "1½" });
choices!(Timing { Hit => "Per hit", Roll => "Once per roll", Conditional => "Conditional" });

choices!(Feat {
    Power => "Power Attack",
    Aim => "Deadly Aim",
    Rapid => "Rapid Shot",
    Many => "Manyshot",
    Expertise => "Combat Expertise",
});

/// A number with its sign, as print writes it.
pub(crate) fn signed(value: i32) -> String {
    if value < 0 {
        format!("−{}", -value)
    } else {
        format!("+{value}")
    }
}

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

impl Size {
    /// The size modifier to attack rolls.
    pub(crate) fn attack(self) -> i32 {
        [8, 4, 2, 1, 0, -1, -2, -4, -8][self as usize]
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

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
pub(crate) struct WeaponId(pub(crate) u32);

/// What makes a profile a natural attack: a claw, a bite.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Natural {
    pub(crate) secondary: bool,
    /// How many attacks it makes with the natural attacks alone.
    pub(crate) attacks: u8,
    /// How many are left while a hand holds a weapon.
    pub(crate) with_weapon: u8,
}

impl Default for Natural {
    fn default() -> Self {
        Self {
            secondary: false,
            attacks: 1,
            with_weapon: 1,
        }
    }
}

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
    /// The attack adds 1½ times the Strength modifier.
    pub(crate) natural_power: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) natural: Option<Natural>,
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
}

/// Source identity is independent of visual order and of the assigned profile.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub(crate) enum Source {
    Primary(u8),
    Off(u8),
    Flurry(u8),
    /// One attack of a natural attack, by its profile and its count.
    Natural(WeaponId, u8),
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
            Self::Natural(..) => "Natural attack",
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
            Self::Natural(..) | Self::Spellstrike => &[Use::Melee],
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
    All,
    Primary,
    Off,
    Weapon(WeaponId),
    Roll(Routine, Source),
}

/// A change of the reader's own to the rolls of its scope.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Modifier {
    pub(crate) scope: Scope,
    pub(crate) name: String,
    pub(crate) attack: i32,
    pub(crate) damage: i32,
    pub(crate) extra: ExtraDamage,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Additional {
    pub(crate) id: u32,
    pub(crate) name: String,
    pub(crate) weapon: Option<WeaponId>,
    pub(crate) hand: Hand,
    pub(crate) step: i32,
}

impl Modifier {
    /// What it adds: `+4 / +6`, `+2 to hit`, `1d6 fire`.
    pub(crate) fn sum(&self) -> String {
        let mut text = match (self.attack, self.damage) {
            (0, 0) => String::new(),
            (attack, 0) => format!("{} to hit", signed(attack)),
            (0, damage) => format!("{} damage", signed(damage)),
            (attack, damage) => format!("{} / {}", signed(attack), signed(damage)),
        };
        let extra = self.extra.expression.trim();
        if !extra.is_empty() {
            if !text.is_empty() {
                text.push_str(", ");
            }
            text.push_str(extra);
        }
        text
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.name.trim().is_empty() && self.sum().is_empty()
    }
}

/// The options of one turn.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Combat {
    pub(crate) power: bool,
    pub(crate) expertise: bool,
    pub(crate) defensive: bool,
    pub(crate) aim: bool,
    pub(crate) rapid: bool,
    pub(crate) many: bool,
    /// One more attack at the full bonus, and +1 to hit on every roll.
    pub(crate) haste: bool,
    /// One more attack from an effect like haste. It does not add to haste.
    pub(crate) extra: bool,
    /// The natural attacks beside those of a weapon.
    pub(crate) natural: bool,
    pub(crate) ki: bool,
    pub(crate) attack: i32,
    pub(crate) damage: i32,
    pub(crate) casting_penalty: i32,
    pub(crate) spellstrike: Spellstrike,
}

impl Combat {
    pub(crate) fn feat(&self, feat: Feat) -> bool {
        match feat {
            Feat::Power => self.power,
            Feat::Aim => self.aim,
            Feat::Rapid => self.rapid,
            Feat::Many => self.many,
            Feat::Expertise => self.expertise,
        }
    }

    pub(crate) fn set_feat(&mut self, feat: Feat, on: bool) {
        *match feat {
            Feat::Power => &mut self.power,
            Feat::Aim => &mut self.aim,
            Feat::Rapid => &mut self.rapid,
            Feat::Many => &mut self.many,
            Feat::Expertise => &mut self.expertise,
        } = on;
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Override {
    source: Source,
    /// None follows the role, Some points to an explicit profile, even if later deleted.
    weapon: Option<WeaponId>,
    uses: Vec<(WeaponId, Use)>,
}

/// What the reader changed on the rolls of one routine.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Assignments {
    pub(crate) manual: Vec<Additional>,
    overrides: Vec<Override>,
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
        self.drop_empty();
    }

    fn set_use(&mut self, source: Source, id: WeaponId, use_: Option<Use>) {
        let entry = self.edit(source);
        entry.uses.retain(|(current, _)| *current != id);
        entry.uses.extend(use_.map(|use_| (id, use_)));
        self.drop_empty();
    }

    /// A roll with no choice of its own is not a changed roll.
    fn drop_empty(&mut self) {
        self.overrides
            .retain(|entry| entry.weapon.is_some() || !entry.uses.is_empty());
    }

    pub(crate) fn restore(&mut self, source: Source) {
        self.overrides.retain(|entry| entry.source != source);
    }

    pub(crate) fn explicit_weapon(&self, source: Source) -> Option<WeaponId> {
        self.assignment(source).and_then(|item| item.weapon)
    }
}

/// The feats and ways to attack that a character has. The turn offers these and no others.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Checklist {
    /// The reader has seen the list, so an empty one is an answer.
    pub(crate) seen: bool,
    pub(crate) power: bool,
    pub(crate) expertise: bool,
    pub(crate) aim: bool,
    pub(crate) rapid: bool,
    pub(crate) many: bool,
    pub(crate) natural: bool,
    pub(crate) spell_combat: bool,
}

impl Checklist {
    pub(crate) fn feat(&self, feat: Feat) -> bool {
        match feat {
            Feat::Power => self.power,
            Feat::Aim => self.aim,
            Feat::Rapid => self.rapid,
            Feat::Many => self.many,
            Feat::Expertise => self.expertise,
        }
    }

    pub(crate) fn set_feat(&mut self, feat: Feat, on: bool) {
        *match feat {
            Feat::Power => &mut self.power,
            Feat::Aim => &mut self.aim,
            Feat::Rapid => &mut self.rapid,
            Feat::Many => &mut self.many,
            Feat::Expertise => &mut self.expertise,
        } = on;
    }
}

/// What lasts between sessions, beside the weapons. The field names are the saved names. A new
/// field reads as its default from an older record.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Character {
    pub(crate) name: String,
    pub(crate) bab: i32,
    pub(crate) strength: i32,
    pub(crate) dexterity: i32,
    pub(crate) size: Size,
    pub(crate) flurry: Flurry,
    pub(crate) monk_level: i32,
    /// The base attack from other classes than monk.
    pub(crate) other_bab: i32,
    pub(crate) has: Checklist,
    pub(crate) fighting: Fighting,
    pub(crate) shield_master: bool,
    pub(crate) double_slice: bool,
    pub(crate) multiattack: bool,
    pub(crate) acrobatics: bool,
    pub(crate) primary: Option<WeaponId>,
    pub(crate) off: Option<WeaponId>,
    pub(crate) grip: Grip,
}

impl Character {
    /// The monk level that a flurry counts. It is at least 1, also before the reader enters one.
    pub(crate) fn flurry_level(&self) -> i32 {
        self.monk_level.max(1)
    }
}

/// One character with its weapons and its turn.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Worksheet {
    /// Tells the characters of a [`Roster`] apart.
    pub(crate) id: u32,
    pub(crate) who: Character,
    pub(crate) weapons: Vec<(WeaponId, Weapon)>,
    pub(crate) routine: Routine,
    pub(crate) combat: Combat,
    pub(crate) modifiers: Vec<(u32, Modifier)>,
    /// The grip during Spell Combat, which needs a free hand. The saved grip stays as it is.
    casting_grip: Grip,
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

    /// Replaces a weapon, or adds it without an id. A natural attack leaves the hands: it stands in
    /// the list of natural attacks, and would roll twice.
    pub(crate) fn save_weapon(&mut self, id: Option<WeaponId>, weapon: Weapon) -> WeaponId {
        let natural = weapon.natural.is_some();
        let id = match id {
            Some(id) => {
                if let Some((_, stored)) = self.weapons.iter_mut().find(|(key, _)| *key == id) {
                    *stored = weapon;
                }
                id
            }
            None => self.add_weapon(weapon),
        };
        if natural {
            self.who.has.natural = true;
            for hand in [&mut self.who.primary, &mut self.who.off] {
                *hand = hand.filter(|held| *held != id);
            }
        }
        id
    }

    pub(crate) fn weapon(&self, id: WeaponId) -> Option<&Weapon> {
        self.weapons
            .iter()
            .find(|(key, _)| *key == id)
            .map(|(_, weapon)| weapon)
    }

    /// The natural attacks in the order of the list.
    pub(crate) fn naturals(&self) -> impl Iterator<Item = (WeaponId, Natural)> {
        self.weapons
            .iter()
            .filter_map(|(id, weapon)| Some((*id, weapon.natural?)))
    }

    /// The weapon that the Tools page names: the one in the hand, or what the character has.
    pub(crate) fn main_weapon(&self) -> Option<&Weapon> {
        let lead = || self.lead_natural().map(|(id, _)| id);
        let id = self.who.primary.or_else(lead);
        id.and_then(|id| self.weapon(id))
            .or_else(|| self.weapons.first().map(|(_, weapon)| weapon))
    }

    /// The natural attack that stands for all in a single attack: the first primary one.
    fn lead_natural(&self) -> Option<(WeaponId, Natural)> {
        self.naturals()
            .find(|(_, natural)| !natural.secondary)
            .or_else(|| self.naturals().next())
    }

    pub(crate) fn grip(&self) -> Grip {
        if self.routine == Routine::SpellCombat {
            self.casting_grip
        } else {
            self.who.grip
        }
    }

    pub(crate) fn set_grip(&mut self, grip: Grip) {
        if self.routine == Routine::SpellCombat {
            self.casting_grip = grip;
        } else {
            self.who.grip = grip;
        }
    }

    pub(crate) fn twf(&self) -> bool {
        self.routine == Routine::Full && self.grip() == Grip::Pair
    }

    pub(crate) fn choose_routine(&mut self, routine: Routine) {
        self.routine = routine;
    }

    /// The monk that the values are for: that of the flurry on screen, or the character's own. A
    /// flurry routine does not make the character a monk.
    pub(crate) fn flurry(&self) -> Flurry {
        match self.routine {
            Routine::Original => Flurry::Original,
            Routine::Unchained => Flurry::Unchained,
            _ => self.who.flurry,
        }
    }

    /// The base attack outside a flurry. An original monk has three quarters of the monk level.
    pub(crate) fn base_attack(&self) -> i32 {
        let level = self.who.flurry_level();
        match self.flurry() {
            Flurry::None => self.who.bab,
            Flurry::Original => self.who.other_bab + level * 3 / 4,
            Flurry::Unchained => self.who.other_bab + level,
        }
    }

    /// Whether the character attacks with natural attacks.
    pub(crate) fn has_naturals(&self) -> bool {
        self.who.has.natural
    }

    /// The routines that the character has. Everybody has the first two.
    pub(crate) fn routines(&self) -> Vec<Routine> {
        let mut list = vec![Routine::Full, Routine::Single];
        if self.has_naturals() {
            list.push(Routine::Natural);
        }
        match self.who.flurry {
            Flurry::None => {}
            Flurry::Original => list.push(Routine::Original),
            Flurry::Unchained => list.push(Routine::Unchained),
        }
        if self.who.has.spell_combat {
            list.push(Routine::SpellCombat);
        }
        list
    }

    /// Takes from the turn what the character no longer has.
    pub(crate) fn settle(&mut self) {
        for &feat in Feat::ALL {
            if !self.who.has.feat(feat) {
                self.combat.set_feat(feat, false);
            }
        }
        if !self.has_naturals() {
            self.combat.natural = false;
        }
        let routines = self.routines();
        if !routines.contains(&self.routine) {
            // Another kind of monk keeps the flurry.
            self.routine = routines
                .into_iter()
                .find(|routine| self.routine.flurry() && routine.flurry())
                .unwrap_or_default();
        }
    }

    /// The values as nobody has entered them yet.
    pub(crate) fn has_no_values(&self) -> bool {
        let who = &self.who;
        self.base_attack() == 0 && who.strength == 0 && who.dexterity == 0
    }

    /// The routine that a character opens with: natural attacks when it holds no weapon.
    fn opening_routine(&self) -> Routine {
        let armed = self.who.primary.and_then(|id| self.weapon(id)).is_some();
        if !armed && self.naturals().next().is_some() {
            Routine::Natural
        } else {
            Routine::Full
        }
    }

    /// Sets the use of a weapon on one roll. The usual use of the weapon is no change. Rapid Shot
    /// follows another roll, so each choice counts there.
    pub(crate) fn set_use(&mut self, source: Source, id: WeaponId, use_: Use) {
        let usual = source != Source::Rapid
            && (self.weapon(id)).is_some_and(|weapon| weapon.default_use == use_);
        self.roles_mut()
            .set_use(source, id, (!usual).then_some(use_));
    }

    /// Whether the roll differs from the other rolls by the reader's own choice.
    pub(crate) fn is_changed(&self, source: Source) -> bool {
        self.roles().assignment(source).is_some()
            || (self.modifiers.iter()).any(|(_, m)| m.scope == Scope::Roll(self.routine, source))
    }

    pub(crate) fn undo_roll(&mut self, source: Source) {
        self.roles_mut().restore(source);
        let scope = Scope::Roll(self.routine, source);
        self.modifiers.retain(|(_, m)| m.scope != scope);
    }

    /// Whether [`Self::undo_rolls`] has something to do.
    pub(crate) fn has_changed_rolls(&self) -> bool {
        (self.assignments.iter()).any(|roles| !roles.overrides.is_empty())
            || (self.modifiers.iter()).any(|(_, m)| matches!(m.scope, Scope::Roll(..)))
    }

    /// Takes back what the reader changed in single rolls, in every routine: the weapon, its use and
    /// the changes for that roll alone.
    pub(crate) fn undo_rolls(&mut self) {
        for roles in &mut self.assignments {
            roles.overrides.clear();
        }
        self.modifiers
            .retain(|(_, m)| !matches!(m.scope, Scope::Roll(..)));
    }

    /// Whether the turn has something that [`Self::clear_turn`] takes away.
    pub(crate) fn has_turn(&self) -> bool {
        self.combat != Combat::default()
            || !self.modifiers.is_empty()
            || self.has_changed_rolls()
            || (self.assignments.iter()).any(|roles| !roles.manual.is_empty())
    }

    pub(crate) fn clear_turn(&mut self) {
        self.combat = Combat::default();
        self.undo_rolls();
        self.modifiers.clear();
        for roles in &mut self.assignments {
            roles.manual.clear();
        }
    }
}

#[cfg(test)]
mod tests;
