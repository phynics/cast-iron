use super::*;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Breakdown {
    pub(crate) attack: Vec<(String, i32)>,
    pub(crate) damage: Vec<(String, i32)>,
    /// The terms of `Conditional` modifiers. The totals leave them out and name them beside.
    pub(crate) conditional_attack: Vec<(String, i32)>,
    pub(crate) conditional_damage: Vec<(String, i32)>,
    pub(crate) extra: Vec<ExtraDamage>,
    pub(crate) notes: Vec<&'static str>,
    pub(crate) base: String,
    crit: String,
    pub(crate) arrows: bool,
}

impl Breakdown {
    pub(crate) fn bonus(&self) -> i32 {
        self.attack.iter().map(|(_, value)| value).sum()
    }

    /// The attack bonus, then what a condition adds to it: `+12, +4 Smite (conditional)`.
    pub(crate) fn attack_text(&self) -> String {
        let mut text = signed(self.bonus());
        for (label, value) in &self.conditional_attack {
            text.push_str(&format!(", {} {label}", signed(*value)));
        }
        text
    }

    /// The base damage with its numbers: `1d8+9`.
    pub(crate) fn damage_total(&self) -> String {
        let flat: i32 = self.damage.iter().map(|(_, value)| value).sum();
        let mut total = self.base.clone();
        if flat != 0 {
            total.push_str(&signed(flat));
        }
        total
    }

    /// Extra damage with this timing, without the condition or limit.
    pub(crate) fn extras(&self, timing: Timing) -> impl Iterator<Item = &str> {
        self.extra
            .iter()
            .filter(move |extra| extra.timing == timing)
            .map(|extra| extra.expression.trim())
            .filter(|expression| !expression.is_empty())
    }

    /// What the damage of every hit is: `2 × (1d8+4 + 1d6 fire)`.
    pub(crate) fn damage_per_hit(&self) -> String {
        let mut text = self.damage_total();
        for extra in self.extras(Timing::Hit) {
            push_extra(&mut text, extra);
        }
        if self.arrows {
            text = format!("2 × ({text})");
        }
        text
    }

    /// The critical range and multiplier as print writes them: `19–20/×2`.
    pub(crate) fn crit_text(&self) -> String {
        Self::crit_of(&self.crit)
    }

    pub(crate) fn crit_of(crit: &str) -> String {
        let text = crit.trim().replace('-', "–");
        text.replace(['x', 'X'], "×")
    }

    /// The damage of a roll in one line. A condition is no part of it.
    pub(crate) fn damage_line(&self) -> String {
        self.with_crit(self.damage(false))
    }

    /// The damage of a roll, with what a condition adds to it.
    pub(crate) fn damage_text(&self) -> String {
        self.with_crit(self.damage(true))
    }

    fn with_crit(&self, damage: String) -> String {
        match self.crit_text().as_str() {
            "" => damage,
            crit => format!("{damage}, {crit}"),
        }
    }

    /// The damage, without the critical.
    pub(crate) fn damage(&self, conditions: bool) -> String {
        let mut text = self.damage_per_hit();
        for extra in self.extras(Timing::Roll) {
            push_extra(&mut text, extra);
            text.push_str(" (once per roll)");
        }
        if conditions {
            for (label, value) in &self.conditional_damage {
                text.push_str(&format!(" {} {label}", signed(*value)));
            }
            for extra in self.extras(Timing::Conditional) {
                push_extra(&mut text, extra);
                text.push_str(" (conditional)");
            }
        }
        text
    }

    /// What each condition adds: `+4 Smite (conditional), damage +6`.
    pub(crate) fn conditions(&self) -> Vec<String> {
        let mut lines: Vec<String> = Vec::new();
        let mut damage: Vec<_> = self.conditional_damage.iter().collect();
        for (label, value) in &self.conditional_attack {
            let mut line = format!("{} {label}", signed(*value));
            if let Some(index) = damage.iter().position(|(other, _)| other == label) {
                line.push_str(&format!(", damage {}", signed(damage.remove(index).1)));
            }
            lines.push(line);
        }
        for (label, value) in damage {
            lines.push(format!("Damage {} {label}", signed(*value)));
        }
        for extra in self.extras(Timing::Conditional) {
            lines.push(format!("Damage {extra} (conditional)"));
        }
        lines
    }
}

fn push_extra(text: &mut String, expression: &str) {
    text.push_str(if expression.starts_with(['+', '-', '−']) {
        " "
    } else {
        " + "
    });
    text.push_str(expression);
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Roll {
    pub(crate) source: Source,
    pub(crate) hand: Hand,
    /// A secondary natural attack.
    pub(crate) secondary: bool,
    pub(crate) name: String,
    pub(crate) weapon: Option<WeaponId>,
    pub(crate) use_: Use,
    pub(crate) improvised: bool,
    pub(crate) math: Option<Breakdown>,
}

impl Roll {
    /// What the roll is, beside its weapon: `Off hand`.
    pub(crate) fn role(&self, haste: bool) -> &'static str {
        match self.source {
            Source::Extra if haste => "Haste",
            _ if self.secondary => "Secondary natural",
            source => source.label(),
        }
    }

    /// The role where it says more than the number of the roll does.
    pub(crate) fn tag(&self, haste: bool) -> &'static str {
        match self.source {
            Source::Primary(_) | Source::Natural(..) if !self.secondary => "",
            _ if self.secondary => "Secondary",
            _ => self.role(haste),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Sequence {
    pub(crate) rows: Vec<Roll>,
    pub(crate) follow_up: Roll,
    pub(crate) dodge: i32,
    pub(crate) rapid_available: bool,
    pub(crate) many_available: bool,
    pub(crate) power_available: bool,
    pub(crate) aim_available: bool,
    pub(crate) melee: bool,
    pub(crate) spell_combat: bool,
    pub(crate) haste: bool,
}

/// Stands for the bonus of a roll without a weapon.
pub(crate) const NO_WEAPON: char = '—';

const ONE_HANDED_GRIP: &str =
    "Two-handed weapon in one hand: Strength and Power Attack count as for one hand.";

/// The rule of a part of a sum, by the name of the part.
pub(crate) fn rule(part: &str, roll: &Roll, routine: Routine) -> Option<&'static str> {
    Some(match part {
        "Second attack" | "Third attack" | "Fourth attack" => "ref/rule/full-attack",
        "Dexterity" if roll.use_ == Use::Melee => "ref/feat/weapon-finesse",
        "Improvised throw" => "ref/rule/weapons",
        "Two-Weapon Fighting" => "ref/rule/two-weapon-fighting",
        "Secondary natural attack" => "ref/umr/natural-attacks",
        "Multiattack" => "ref/feat/multiattack",
        "Haste" => "ref/spell/haste",
        "Power Attack" => "ref/feat/power-attack",
        "Combat Expertise" => "ref/feat/combat-expertise",
        "Fight defensively" => "ref/misc/fighting-defensively",
        "Deadly Aim" => "ref/feat/deadly-aim",
        "Rapid Shot" => "ref/feat/rapid-shot",
        "Manyshot" => "ref/feat/manyshot",
        "Spell Combat" => "ref/class/magus",
        "Flurry base attack" | "Flurry of blows" if routine == Routine::Unchained => {
            "ref/class/unchained-monk"
        }
        "Flurry base attack" | "Flurry of blows" => "ref/class/monk",
        _ => return None,
    })
}

impl Sequence {
    /// The attack bonuses: `+10/+5`. A roll without a weapon is a dash.
    pub(crate) fn bonuses(&self) -> Vec<String> {
        let bonus = |roll: &Roll| match &roll.math {
            Some(math) => signed(math.bonus()),
            None => NO_WEAPON.to_string(),
        };
        self.rows.iter().map(bonus).collect()
    }

    /// What each condition adds, once for all rolls that have it.
    pub(crate) fn conditions(&self) -> Vec<String> {
        let maths = || self.rows.iter().filter_map(|roll| roll.math.as_ref());
        let mut lines: Vec<String> = Vec::new();
        for line in maths().flat_map(Breakdown::conditions) {
            if !lines.contains(&line) {
                lines.push(line);
            }
        }
        for line in &mut lines {
            if maths().any(|math| !math.conditions().contains(line)) {
                line.push_str(" on some rolls");
            }
        }
        lines
    }

    /// The damage of the first roll that has a weapon. It names its roll when another roll deals
    /// other damage.
    pub(crate) fn first_damage(&self) -> Option<String> {
        let mut rolls = (self.rows.iter().enumerate())
            .filter_map(|(index, roll)| Some((index + 1, roll.math.as_ref()?.damage_line())));
        let (number, mut first) = rolls.next()?;
        if rolls.any(|(_, damage)| damage != first) {
            first.push_str(&format!(" (roll {number})"));
        }
        Some(first)
    }

    /// The routine for a screen reader, when it has a weapon.
    pub(crate) fn spoken(&self) -> Option<String> {
        let damage = self.first_damage()?;
        let mut text = self.bonuses().join("/").replace(NO_WEAPON, "no weapon");
        for line in self.conditions() {
            text.push_str(", ");
            text.push_str(&line);
        }
        Some(format!("Attack {text}, damage {damage}"))
    }

    pub(crate) fn copy_text(&self) -> String {
        self.rows
            .iter()
            .enumerate()
            .map(|(index, roll)| {
                let use_ = roll.use_.label();
                let improvised = if roll.improvised {
                    ", Improvised −4"
                } else {
                    ""
                };
                let result = roll
                    .math
                    .as_ref()
                    .map(|math| format!(" {} ({})", math.attack_text(), math.damage_text()))
                    .unwrap_or_default();
                format!(
                    "{}. {} [{use_}{improvised}]{result} · {}",
                    index + 1,
                    roll.name,
                    roll.role(self.haste)
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

#[derive(Clone, Copy)]
struct Slot {
    source: Source,
    hand: Hand,
    step: i32,
    weapon: Option<WeaponId>,
    use_: Use,
    secondary: bool,
}

#[derive(Clone, Copy, Default)]
struct Effects {
    rapid: bool,
    many: Option<Source>,
    expertise: i32,
    spell_combat: bool,
    first_off_light: bool,
}

fn term(terms: &mut Vec<(String, i32)>, label: &str, value: i32) {
    if value != 0 {
        terms.push((label.into(), value));
    }
}

fn expertise_step(bab: i32) -> i32 {
    1 + bab / 4
}

fn damage_feat_step(bab: i32) -> i32 {
    if bab >= 1 { 1 + bab / 4 } else { 0 }
}

impl Worksheet {
    fn with(&self, set: impl FnOnce(&mut Combat)) -> Sequence {
        let mut sheet = self.clone();
        set(&mut sheet.combat);
        sheet.sequence()
    }

    /// What a feat does to the rolls on screen: `−2 to hit, +4 damage; off hand +2`.
    pub(crate) fn effect(&self, feat: Feat) -> String {
        let label = feat.label();
        match feat {
            Feat::Rapid => return "−2 to hit, one more roll".into(),
            Feat::Many => return "Two arrows on the first roll".into(),
            _ => {}
        }
        let sequence = self.with(|combat| combat.set_feat(feat, true));
        let value = |terms: &[(String, i32)]| {
            (terms.iter().find(|(name, _)| name == label)).map(|(_, value)| *value)
        };
        let rolls: Vec<(&Roll, i32, i32)> = (sequence.rows.iter())
            .chain(std::iter::once(&sequence.follow_up))
            .filter_map(|roll| {
                let math = roll.math.as_ref()?;
                let hit = value(&math.attack)?;
                Some((roll, hit, value(&math.damage).unwrap_or_default()))
            })
            .collect();
        let Some((_, hit, damage)) = rolls.first() else {
            return String::new();
        };
        let mut text = format!("{} to hit", signed(*hit));
        if feat == Feat::Expertise {
            text.push_str(&format!(", {} AC", signed(-hit)));
            return text;
        }
        text.push_str(&format!(", {} damage", signed(*damage)));
        if let Some((roll, _, other)) = rolls.iter().find(|(_, _, other)| other != damage) {
            let who = if roll.secondary {
                "natural attacks"
            } else if roll.hand == Hand::Off {
                "off hand"
            } else {
                return text;
            };
            text.push_str(&format!("; {who} {}", signed(*other)));
        }
        text
    }

    /// Why a feat does nothing now.
    pub(crate) fn blocked(&self, feat: Feat, sequence: &Sequence) -> Option<&'static str> {
        let full = self.routine == Routine::Full;
        let (open, reason) = match feat {
            Feat::Power if self.sequence_bab() < 1 => (false, "Needs base attack +1"),
            Feat::Aim if self.sequence_bab() < 1 => (false, "Needs base attack +1"),
            Feat::Power => (sequence.power_available, "Needs a melee weapon"),
            Feat::Expertise => (sequence.melee, "Needs a melee weapon"),
            Feat::Aim => (sequence.aim_available, "Needs a ranged weapon"),
            Feat::Rapid if self.routine == Routine::SpellCombat => (false, "Not with Spell Combat"),
            Feat::Rapid if !self.routine.full() => (false, "Needs a full attack"),
            Feat::Rapid => (sequence.rapid_available, "Needs a ranged weapon"),
            Feat::Many if !full => (false, "Needs a full attack"),
            Feat::Many => (sequence.many_available, "Needs a bow on the first roll"),
        };
        (!open).then_some(reason)
    }

    /// The monk level from which the flurry on screen has the ki attack.
    pub(crate) fn has_ki(&self) -> bool {
        let level = self.who.flurry_level();
        match self.routine {
            Routine::Original => level >= 4,
            Routine::Unchained => level >= 3,
            _ => false,
        }
    }

    /// `One more roll at +8`.
    pub(crate) fn ki_effect(&self) -> String {
        let sequence = self.with(|combat| combat.ki = true);
        let math = (sequence.rows.iter())
            .find(|roll| roll.source == Source::Ki)
            .and_then(|roll| roll.math.as_ref());
        math.map_or_else(
            || "One more roll".into(),
            |math| format!("One more roll at {}", signed(math.bonus())),
        )
    }

    pub(crate) fn sequence_bab(&self) -> i32 {
        if self.routine.flurry() {
            self.who.other_bab + self.who.flurry_level()
        } else {
            self.base_attack()
        }
    }

    fn slot(
        &self,
        source: Source,
        hand: Hand,
        step: i32,
        fallback: Option<WeaponId>,
        default: Option<Use>,
    ) -> Slot {
        let choice = self.roles().assignment(source);
        let weapon = choice.and_then(|choice| choice.weapon).or(fallback);
        let use_ = weapon
            .and_then(|id| {
                let weapon = self.weapon(id)?;
                let custom = choice
                    .and_then(|choice| choice.uses.iter().find(|(key, _)| *key == id))
                    .map(|(_, use_)| *use_);
                let default = if choice.is_some_and(|choice| choice.weapon.is_some()) {
                    None
                } else {
                    default
                };
                let allowed = source.allowed_uses(weapon);
                custom
                    .or(default)
                    .filter(|use_| allowed.contains(use_))
                    .or_else(|| {
                        allowed
                            .contains(&weapon.default_use)
                            .then_some(weapon.default_use)
                    })
                    .or_else(|| allowed.first().copied())
            })
            .unwrap_or_default();
        Slot {
            source,
            hand,
            step,
            weapon,
            use_,
            secondary: false,
        }
    }

    /// A roll of the weapon in hand. The routine of natural attacks, and a single attack with an
    /// empty hand, take the first natural attack.
    fn primary(&self, source: Source, step: i32) -> Slot {
        let empty = self.routine == Routine::Single && !self.is_armed();
        match self.lead_natural() {
            Some((id, natural)) if empty || self.routine == Routine::Natural => {
                self.natural(source, id, natural.secondary)
            }
            _ => self.slot(source, Hand::Primary, step, self.who.primary, None),
        }
    }

    fn is_armed(&self) -> bool {
        self.who.primary.and_then(|id| self.weapon(id)).is_some()
    }

    fn natural(&self, source: Source, id: WeaponId, secondary: bool) -> Slot {
        let (hand, step) = match secondary {
            true if self.who.multiattack => (Hand::Off, -2),
            true => (Hand::Off, -5),
            false => (Hand::Primary, 0),
        };
        Slot {
            secondary,
            ..self.slot(source, hand, step, Some(id), None)
        }
    }

    pub(crate) fn spell_combat(&self) -> bool {
        self.routine == Routine::SpellCombat && self.grip() == Grip::One
    }

    /// Whether natural attacks can stand in the routine.
    pub(crate) fn allows_naturals(&self) -> bool {
        matches!(self.routine, Routine::Full | Routine::Natural) || self.spell_combat()
    }

    /// The profile needs two hands and the grip gives it one. The player resolves the hands, so
    /// the grip stays and a note says what it does. Spell Combat has a note of its own.
    fn one_handed_grip(&self, weapon: &Weapon) -> bool {
        weapon.handling == Handling::Two
            && !weapon.unarmed
            && self.grip() == Grip::One
            && !matches!(self.routine, Routine::Natural | Routine::SpellCombat)
    }

    /// The note that stands beside the grip.
    pub(crate) fn grip_note(&self) -> Option<&'static str> {
        self.who
            .primary
            .and_then(|id| self.weapon(id))
            .is_some_and(|weapon| weapon.default_use == Use::Melee && self.one_handed_grip(weapon))
            .then_some(ONE_HANDED_GRIP)
    }

    fn slots(&self) -> Vec<Slot> {
        let alone = self.routine == Routine::Natural;
        let mut slots = Vec::new();
        if alone {
            for (id, natural) in self.naturals() {
                slots.extend(
                    (0..natural.attacks)
                        .map(|n| self.natural(Source::Natural(id, n), id, natural.secondary)),
                );
            }
        }
        if slots.is_empty() {
            slots.push(self.primary(Source::Primary(0), 0));
        }
        if self.routine.iteratives() {
            let iteratives = ((self.sequence_bab() - 1) / 5).clamp(0, 3) as u8;
            for index in 1..=iteratives {
                slots.push(self.primary(Source::Primary(index), -5 * i32::from(index)));
            }
        }
        if self.twf() {
            for index in 0..=match self.who.fighting {
                Fighting::None | Fighting::Basic => 0,
                Fighting::Improved => 1,
                Fighting::Greater => 2,
            } {
                slots.push(self.slot(
                    Source::Off(index),
                    Hand::Off,
                    -5 * i32::from(index),
                    self.who.off,
                    None,
                ));
            }
        }
        if self.routine.flurry() {
            let thresholds: &[(i32, i32)] = match self.routine {
                Routine::Original => &[(1, 0), (8, -5), (15, -10)],
                _ => &[(1, 0), (11, 0)],
            };
            for (index, &(level, step)) in thresholds.iter().enumerate() {
                if self.who.flurry_level() >= level {
                    slots.push(self.primary(Source::Flurry(index as u8), step));
                }
            }
            if self.combat.ki
                && self.who.flurry_level()
                    >= if self.routine == Routine::Original {
                        4
                    } else {
                        3
                    }
            {
                let fallback = if self.routine == Routine::Original {
                    self.who.primary
                } else {
                    self.who
                        .primary
                        .filter(|id| self.weapon(*id).is_some_and(|weapon| weapon.unarmed))
                        .or_else(|| {
                            self.weapons
                                .iter()
                                .find(|(_, weapon)| weapon.unarmed)
                                .map(|(id, _)| *id)
                        })
                };
                slots.push(self.slot(Source::Ki, Hand::Primary, 0, fallback, None));
            }
        }
        if self.routine.full() && (self.combat.extra || self.combat.haste) {
            slots.push(self.primary(Source::Extra, 0));
        }
        for extra in &self.roles().manual {
            slots.push(self.slot(
                Source::Manual(extra.id),
                extra.hand,
                extra.step,
                extra.weapon,
                None,
            ));
        }
        if !alone && self.combat.natural && self.allows_naturals() {
            // With an attack of a weapon, every natural attack is a secondary one.
            let armed = slots.iter().any(|slot| {
                (slot.weapon.and_then(|id| self.weapon(id)))
                    .is_some_and(|weapon| weapon.natural.is_none())
            });
            for (id, natural) in self.naturals() {
                let count = if armed {
                    natural.with_weapon
                } else {
                    natural.attacks
                };
                let secondary = armed || natural.secondary;
                slots.extend(
                    (0..count).map(|n| self.natural(Source::Natural(id, n), id, secondary)),
                );
            }
        }
        slots
    }

    fn order(slots: &mut [Slot]) {
        // Secondary attacks follow the manufactured routine. Ties preserve source order.
        cast_iron_sort::sort_by_key(slots, |slot| (slot.secondary, -slot.step));
    }

    fn has_weapon(&self, slot: &Slot) -> bool {
        slot.weapon.and_then(|id| self.weapon(id)).is_some()
    }

    pub(crate) fn sequence(&self) -> Sequence {
        let mut slots = self.slots();
        Self::order(&mut slots);
        let ranged = self
            .routine
            .full()
            .then(|| {
                slots
                    .iter()
                    .copied()
                    .find(|slot| slot.use_ != Use::Melee && self.has_weapon(slot))
            })
            .flatten();
        let rapid = ranged.is_some() && self.combat.rapid && self.routine != Routine::SpellCombat;
        if rapid && let Some(ranged) = ranged {
            slots.push(self.slot(
                Source::Rapid,
                ranged.hand,
                0,
                ranged.weapon,
                Some(ranged.use_),
            ));
            Self::order(&mut slots);
        }
        if self.spell_combat() && self.combat.spellstrike != Spellstrike::None {
            let spellstrike = self.primary(Source::Spellstrike, 0);
            if self.combat.spellstrike == Spellstrike::Before {
                slots.insert(0, spellstrike);
            } else {
                slots.push(spellstrike);
            }
        }
        let many = slots
            .first()
            .filter(|slot| {
                self.routine == Routine::Full
                    && slot.use_ == Use::Projectile
                    && slot
                        .weapon
                        .and_then(|id| self.weapon(id))
                        .is_some_and(|weapon| weapon.family.bow())
            })
            .map(|slot| slot.source);
        let melee = slots
            .iter()
            .any(|slot| slot.use_ == Use::Melee && self.has_weapon(slot));
        let expertise = if melee && self.combat.expertise {
            expertise_step(self.sequence_bab())
        } else {
            0
        };
        let effects = Effects {
            rapid,
            many: many.filter(|_| self.combat.many),
            expertise,
            spell_combat: self.spell_combat(),
            first_off_light: slots
                .iter()
                .find(|slot| slot.source == Source::Off(0))
                .and_then(|slot| slot.weapon)
                .and_then(|id| self.weapon(id))
                .is_some_and(Weapon::light),
        };
        let follow_up = self.follow_up();
        // The separate attack also uses these feats, so it counts beside the rolls.
        let armed = |melee: bool| {
            slots
                .iter()
                .chain(std::iter::once(&follow_up))
                .any(|slot| (slot.use_ == Use::Melee) == melee && self.has_weapon(slot))
        };
        let power_available = armed(true);
        let aim_available = armed(false);
        Sequence {
            rows: slots
                .into_iter()
                .map(|slot| self.roll(slot, effects, false))
                .collect(),
            follow_up: self.roll(follow_up, effects, true),
            dodge: expertise
                + if self.combat.defensive {
                    if self.who.acrobatics { 3 } else { 2 }
                } else {
                    0
                }
                + i32::from(self.combat.haste),
            rapid_available: ranged.is_some() && self.routine != Routine::SpellCombat,
            many_available: many.is_some(),
            power_available,
            aim_available,
            melee,
            spell_combat: effects.spell_combat,
            haste: self.combat.haste,
        }
    }

    /// The single attack beside the routine. Changes to one roll do not touch it.
    fn follow_up(&self) -> Slot {
        let lead = self
            .lead_natural()
            .filter(|_| self.routine == Routine::Natural || !self.is_armed());
        let (weapon, secondary) = match lead {
            Some((id, natural)) => (Some(id), natural.secondary),
            None => (self.who.primary, false),
        };
        let projectile = weapon
            .and_then(|id| self.weapon(id))
            .is_some_and(|weapon| weapon.default_use == Use::Projectile);
        Slot {
            source: Source::Primary(0),
            hand: if secondary { Hand::Off } else { Hand::Primary },
            step: match secondary {
                true if self.who.multiattack => -2,
                true => -5,
                false => 0,
            },
            weapon,
            use_: if projectile {
                Use::Projectile
            } else {
                Use::Melee
            },
            secondary,
        }
    }

    pub(crate) fn preview(&self, weapon: &Weapon, id: Option<WeaponId>) -> Breakdown {
        // Replace the hypothetical primary through the same pipeline so feat availability and
        // weapon-scoped modifiers reflect the draft. The actual worksheet is never mutated.
        let mut staged = self.clone();
        let id = if let Some(id) = id {
            if let Some((_, entry)) = staged.weapons.iter_mut().find(|(key, _)| *key == id) {
                *entry = weapon.clone();
            }
            id
        } else {
            staged.add_weapon(weapon.clone())
        };
        let natural = weapon.natural;
        if natural.is_some() {
            // Its own first roll, among the natural attacks alone.
            staged.routine = Routine::Natural;
            staged.weapons.retain(|(key, _)| *key == id);
        } else {
            staged.who.primary = Some(id);
            staged
                .weapons
                .retain(|(_, weapon)| weapon.natural.is_none());
        }
        staged.roles_mut().restore(Source::Primary(0));
        staged
            .sequence()
            .rows
            .into_iter()
            .find(|roll| natural.is_some() || roll.source == Source::Primary(0))
            .and_then(|roll| roll.math)
            .unwrap_or_default()
    }

    fn roll(&self, slot: Slot, effects: Effects, follow_up: bool) -> Roll {
        let weapon = slot.weapon.and_then(|id| self.weapon(id));
        let name = match slot.source {
            Source::Manual(id) => self
                .roles()
                .manual
                .iter()
                .find(|entry| entry.id == id)
                .filter(|entry| !entry.name.trim().is_empty())
                .map(|entry| {
                    format!(
                        "{} · {}",
                        entry.name,
                        weapon.map_or("Choose a weapon", |w| &w.name)
                    )
                }),
            _ => None,
        }
        .unwrap_or_else(|| weapon.map_or("Choose a weapon", |w| w.name.as_str()).into());
        Roll {
            source: slot.source,
            hand: slot.hand,
            secondary: slot.secondary,
            name,
            weapon: slot.weapon,
            use_: slot.use_,
            improvised: weapon.is_some_and(|weapon| weapon.improvised(slot.use_)),
            math: weapon.map(|weapon| self.calculate(slot, weapon, effects, follow_up)),
        }
    }

    fn calculate(
        &self,
        slot: Slot,
        weapon: &Weapon,
        effects: Effects,
        follow_up: bool,
    ) -> Breakdown {
        let mut result = Breakdown {
            base: weapon.base.clone(),
            crit: weapon.crit.clone(),
            arrows: !follow_up && effects.many == Some(slot.source),
            extra: weapon.extra.clone(),
            ..Breakdown::default()
        };
        let melee = slot.use_ == Use::Melee;
        let secondary = slot.secondary;
        let natural = matches!(slot.source, Source::Natural(..));
        // Flurry uses its own damage rules. A named roll still has a hand for scoped modifiers.
        let off_hand = slot.hand == Hand::Off && !secondary;
        let off = off_hand && !self.routine.flurry();
        let two_handed = melee
            && !off
            && !secondary
            && self.routine != Routine::Natural
            && !natural
            && self.grip() == Grip::Two
            && !weapon.light();
        let flurry = !follow_up && self.routine.flurry();
        let bab = if follow_up {
            self.base_attack()
        } else {
            self.sequence_bab()
        };
        let (auto_attack, auto_damage) = match slot.use_ {
            Use::Melee => (Ability::Strength, Ability::Strength),
            Use::Thrown => (Ability::Dexterity, Ability::Strength),
            Use::Projectile => (
                Ability::Dexterity,
                match weapon.family {
                    Family::Bow | Family::Composite | Family::Sling => Ability::Strength,
                    _ => Ability::None,
                },
            ),
        };
        let attack = if weapon.attack == Ability::Auto {
            auto_attack
        } else {
            weapon.attack
        };
        let damage = if weapon.damage == Ability::Auto {
            auto_damage
        } else {
            weapon.damage
        };
        result.attack.push((
            if flurry {
                "Flurry base attack"
            } else {
                "Base attack"
            }
            .into(),
            bab,
        ));
        term(
            &mut result.attack,
            if secondary {
                if self.who.multiattack {
                    "Multiattack"
                } else {
                    "Secondary natural attack"
                }
            } else if matches!(slot.source, Source::Manual(_)) {
                "Chosen step"
            } else {
                match slot.step {
                    -5 => "Second attack",
                    -10 => "Third attack",
                    _ => "Fourth attack",
                }
            },
            slot.step,
        );
        if attack != Ability::None {
            result
                .attack
                .push((attack.label().into(), self.ability(attack)));
        }
        term(&mut result.attack, "Size", self.who.size.attack());
        term(&mut result.attack, "Enhancement", weapon.enhancement);
        term(&mut result.attack, "Weapon bonus", weapon.other_attack);
        if self.combat.haste {
            term(&mut result.attack, "Haste", 1);
        }
        term(&mut result.attack, "Other to hit", self.combat.attack);
        if weapon.improvised(slot.use_) {
            term(&mut result.attack, "Improvised throw", -4);
            result.notes.push("This weapon is not made to be thrown.");
            // Weapon Types: such an attack threatens only on a 20 and deals double damage.
            if !result.crit.trim().is_empty() {
                result.crit = "×2".into();
                result
                    .notes
                    .push("An improvised throw threatens only on a natural 20 and deals ×2.");
            }
        }
        if result.arrows {
            result
                .notes
                .push("Only one arrow’s damage is multiplied on a critical hit.");
        }
        if melee && !off && !secondary && self.one_handed_grip(weapon) {
            result.notes.push(ONE_HANDED_GRIP);
        }
        if slot.use_ == Use::Projectile
            && weapon.family == Family::Composite
            && self.who.strength < weapon.rating
        {
            term(&mut result.attack, "Below strength rating", -2);
            result
                .notes
                .push("Strength is below the rating of the bow.");
        }
        if !follow_up {
            if flurry && self.routine == Routine::Original {
                term(&mut result.attack, "Flurry of blows", -2);
            }
            if flurry
                && (!weapon.monk()
                    || (slot.source == Source::Ki
                        && self.routine == Routine::Unchained
                        && !weapon.unarmed))
            {
                result.notes.push(
                    if slot.source == Source::Ki && self.routine == Routine::Unchained {
                        "Unchained ki requires an unarmed strike."
                    } else {
                        "Flurry requires an unarmed strike or monk weapon."
                    },
                );
            }
            if self.twf() && !secondary && !natural {
                if self.who.shield_master && weapon.shield {
                    result
                        .notes
                        .push("Shield Master removes the two-weapon penalty.");
                } else {
                    // Primary attacks use the opening off-hand profile. An off-hand
                    // override affects only the roll that uses it.
                    let light = if off {
                        weapon.light()
                    } else {
                        effects.first_off_light
                    };
                    let penalty = match (self.who.fighting, off) {
                        (Fighting::None, true) => -10,
                        (Fighting::None, false) => -6,
                        _ => -4,
                    } + if light { 2 } else { 0 };
                    term(&mut result.attack, "Two-Weapon Fighting", penalty);
                    if off && !light {
                        result
                            .notes
                            .push("This off-hand weapon is not light, so the penalty is 2 higher.");
                    }
                }
            }
            if effects.rapid {
                term(&mut result.attack, "Rapid Shot", -2);
            }
            if effects.spell_combat {
                term(&mut result.attack, "Spell Combat", -2);
                term(
                    &mut result.attack,
                    "Defensive casting",
                    -self.combat.casting_penalty,
                );
                if !secondary && (!melee || weapon.handling == Handling::Two) {
                    result.notes.push("Spell Combat calls for a light or one-handed melee weapon and a free hand.");
                }
            }
        }
        if melee && effects.expertise != 0 {
            term(&mut result.attack, "Combat Expertise", -expertise_step(bab));
        }
        if self.combat.defensive {
            term(&mut result.attack, "Fight defensively", -4);
        }

        if damage != Ability::None {
            let (label, cap) = match (slot.use_, damage, weapon.family) {
                (Use::Projectile, Ability::Strength, Family::Bow) => ("Strength", 0),
                (Use::Projectile, Ability::Strength, Family::Composite) => {
                    ("Strength", weapon.rating)
                }
                _ => (damage.label(), i32::MAX),
            };
            let modifier = self.ability(damage);
            let value = modifier.min(cap);
            let scaling = match weapon.scaling[slot.use_ as usize] {
                Scaling::Auto if off && damage == Ability::Strength && !self.who.double_slice => {
                    Scaling::Half
                }
                Scaling::Auto if slot.use_ == Use::Projectile => Scaling::Full,
                Scaling::Auto if flurry && (self.routine == Routine::Original || weapon.monk()) => {
                    Scaling::Full
                }
                Scaling::Auto if secondary || (off && !self.who.double_slice) => Scaling::Half,
                Scaling::Auto if two_handed || (melee && !off && weapon.natural_power) => {
                    Scaling::OneAndHalf
                }
                Scaling::Auto => Scaling::Full,
                explicit => explicit,
            };
            let (label, scaled) = match (scaling, value > 0) {
                (Scaling::Half, true) => (format!("Half {label}"), value / 2),
                (Scaling::OneAndHalf, true) => (format!("1½ × {label}"), value * 3 / 2),
                _ => (label.into(), value),
            };
            // The printed rating is the ceiling even with an explicit scaling override.
            if weapon.family == Family::Composite && modifier.max(scaled) > cap {
                result
                    .notes
                    .push("The bow adds no more Strength than its rating.");
            }
            result.damage.push((label, scaled.min(cap)));
        }
        term(&mut result.damage, "Enhancement", weapon.enhancement);
        term(&mut result.damage, "Weapon bonus", weapon.other_damage);
        term(&mut result.damage, "Other damage", self.combat.damage);

        if melee && self.combat.power {
            let step = damage_feat_step(bab);
            term(&mut result.attack, "Power Attack", -step);
            let multiplier = if off || secondary {
                1
            } else if two_handed || weapon.natural_power {
                3
            } else {
                2
            };
            if weapon.power_damage_excluded {
                result
                    .notes
                    .push("Power Attack damage is excluded on this profile.");
            } else {
                term(&mut result.damage, "Power Attack", multiplier * step);
            }
        }
        if !melee && self.combat.aim {
            let step = damage_feat_step(bab);
            term(&mut result.attack, "Deadly Aim", -step);
            if weapon.deadly_aim_excluded {
                result
                    .notes
                    .push("Deadly Aim damage is excluded on this profile.");
            } else {
                term(&mut result.damage, "Deadly Aim", 2 * step);
            }
        }

        for (_, modifier) in &self.modifiers {
            let applies = match modifier.scope {
                Scope::All => true,
                Scope::Primary => slot.hand == Hand::Primary,
                Scope::Off => off_hand,
                Scope::Weapon(id) => slot.weapon == Some(id),
                Scope::Roll(routine, source) => {
                    !follow_up && routine == self.routine && source == slot.source
                }
            };
            if applies {
                let label = if modifier.name.trim().is_empty() {
                    "Change"
                } else {
                    modifier.name.trim()
                };
                if modifier.extra.timing == Timing::Conditional {
                    let label = format!("{} (conditional)", label.trim());
                    term(&mut result.conditional_attack, &label, modifier.attack);
                    term(&mut result.conditional_damage, &label, modifier.damage);
                } else {
                    term(&mut result.attack, label, modifier.attack);
                    // Manyshot multiplies the hit, not once-per-roll damage.
                    if result.arrows
                        && modifier.extra.timing == Timing::Roll
                        && modifier.damage != 0
                    {
                        result.extra.push(ExtraDamage {
                            expression: format!("{} {label}", signed(modifier.damage)),
                            timing: Timing::Roll,
                            ..ExtraDamage::default()
                        });
                    } else {
                        term(&mut result.damage, label, modifier.damage);
                    }
                }
                let expression = modifier.extra.expression.trim();
                if !expression.is_empty() {
                    let name = modifier.name.trim();
                    let mut extra = modifier.extra.clone();
                    if !name.is_empty() && !has_damage_label(expression, name) {
                        extra.expression = format!("{expression} {name}");
                    }
                    result.extra.push(extra);
                }
            }
        }
        result
    }

    fn ability(&self, ability: Ability) -> i32 {
        match ability {
            Ability::Strength => self.who.strength,
            Ability::Dexterity => self.who.dexterity,
            _ => 0,
        }
    }
}

fn has_damage_label(expression: &str, label: &str) -> bool {
    expression
        .len()
        .checked_sub(label.len())
        .and_then(|start| expression.split_at_checked(start))
        .is_some_and(|(prefix, suffix)| {
            suffix.eq_ignore_ascii_case(label)
                && (prefix.is_empty() || prefix.ends_with(char::is_whitespace))
        })
}
