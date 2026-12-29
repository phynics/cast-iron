use super::*;

fn weapon(name: &str, family: Family) -> Weapon {
    let mut weapon = Weapon {
        name: name.into(),
        base: "1d6".into(),
        ..Weapon::default()
    };
    weapon.set_family(family);
    weapon
}

fn natural(name: &str, secondary: bool, attacks: u8) -> Weapon {
    Weapon {
        natural: Some(Natural {
            secondary,
            attacks,
            with_weapon: attacks,
        }),
        ..weapon(name, Family::Ordinary)
    }
}

fn armed() -> (Worksheet, WeaponId) {
    let mut sheet = Worksheet::default();
    sheet.who.bab = 6;
    sheet.who.strength = 4;
    sheet.who.dexterity = 3;
    let id = sheet.add_weapon(weapon("Axe", Family::Ordinary));
    sheet.who.primary = Some(id);
    (sheet, id)
}

fn bonuses(sequence: &Sequence) -> Vec<i32> {
    sequence
        .rows
        .iter()
        .map(|row| row.math.as_ref().unwrap().bonus())
        .collect()
}

fn math(sequence: &Sequence, source: Source) -> &Breakdown {
    sequence
        .rows
        .iter()
        .find(|row| row.source == source)
        .unwrap()
        .math
        .as_ref()
        .unwrap()
}

fn damage(math: &Breakdown, label: &str) -> Option<i32> {
    math.damage
        .iter()
        .find(|(term, _)| term == label)
        .map(|(_, value)| *value)
}

#[test]
fn iterative_thresholds_use_bab_before_any_modifiers() {
    let (mut sheet, _) = armed();
    sheet.combat.attack = -45;
    for (bab, count) in [
        (0, 1),
        (5, 1),
        (6, 2),
        (10, 2),
        (11, 3),
        (15, 3),
        (16, 4),
        (21, 4),
    ] {
        sheet.who.bab = bab;
        let sequence = sheet.sequence();
        assert_eq!(sequence.rows.len(), count, "BAB {bab}");
        for (offset, roll) in sequence.rows.iter().enumerate() {
            assert_eq!(
                roll.math.as_ref().unwrap().bonus(),
                bab - 5 * offset as i32 + 4 - 45
            );
        }
    }
}

#[test]
fn mixed_roll_uses_and_manual_overrides_stay_on_their_source() {
    let (mut sheet, axe) = armed();
    let iterative = Source::Primary(1);
    sheet.weapons[0].1.throwable = true;
    sheet.set_use(iterative, axe, Use::Thrown);
    assert_eq!(bonuses(&sheet.sequence()), [10, 4]);
    sheet.combat.extra = true;
    assert_eq!(bonuses(&sheet.sequence()), [10, 10, 4]);
    let bow = sheet.add_weapon(weapon("Bow", Family::Bow));
    sheet.who.primary = Some(bow);
    assert_eq!(sheet.sequence().rows[2].use_, Use::Projectile);
    sheet.who.primary = Some(axe);
    assert_eq!(sheet.sequence().rows[2].use_, Use::Thrown);
    sheet.roles_mut().pick(iterative, Some(bow));
    sheet.weapons[0].1.other_attack = 2;
    assert_eq!(bonuses(&sheet.sequence()), [12, 12, 4]);
    // The changes to rolls belong to their routine, and the weapon in hand to the character.
    sheet.choose_routine(Routine::Single);
    assert_eq!(sheet.sequence().rows[0].weapon, Some(axe));
    sheet.choose_routine(Routine::Full);
    assert_eq!(sheet.sequence().rows[2].weapon, Some(bow));
    sheet.undo_rolls();
    assert_eq!(bonuses(&sheet.sequence()), [12, 12, 7]);
    assert!(sheet.weapon(bow).is_some());
    assert!(sheet.combat.extra);
}

#[test]
fn power_attack_applies_on_each_melee_use_and_both_terms_reach_the_opportunity_attack() {
    let (mut sheet, axe) = armed();
    sheet.combat.power = true;
    sheet.combat.aim = true;
    sheet.set_use(Source::Primary(1), axe, Use::Thrown);
    sheet.combat.extra = true;
    let sequence = sheet.sequence();
    assert_eq!(bonuses(&sequence), [8, 8, -2]);
    assert!(sequence.rows[2].improvised);
    assert_eq!(
        damage(math(&sequence, Source::Primary(1)), "Power Attack"),
        None
    );
    assert_eq!(
        damage(math(&sequence, Source::Primary(1)), "Deadly Aim"),
        Some(4)
    );
    let follow_up = sequence.follow_up.math.as_ref().unwrap();
    assert_eq!(follow_up.bonus(), 8);
    assert_eq!(damage(follow_up, "Power Attack"), Some(4));
    assert!(sequence.copy_text().contains("Thrown, Improvised −4"));
    assert_eq!(sequence.copy_text().lines().count(), 3);
    for bab in [0, 1, 3, 4, 7, 8, 11, 12, 15, 16, 19, 20] {
        sheet.who.bab = bab;
        let sequence = sheet.sequence();
        let expected = if bab == 0 {
            None
        } else {
            Some(2 + 2 * (bab / 4))
        };
        assert_eq!(
            damage(math(&sequence, Source::Primary(0)), "Power Attack"),
            expected
        );
    }
}

#[test]
fn defense_and_primary_opportunity_are_independent_of_assignments() {
    let (mut sheet, _) = armed();
    let bow = sheet.add_weapon(weapon("Bow", Family::Bow));
    sheet.roles_mut().pick(Source::Primary(0), Some(bow));
    sheet.combat.expertise = true;
    sheet.combat.defensive = true;
    let sequence = sheet.sequence();
    assert_eq!(sequence.dodge, 4);
    assert_eq!(sequence.follow_up.name, "Axe");
    assert_eq!(sequence.follow_up.math.unwrap().bonus(), 4);
    sheet.who.acrobatics = true;
    assert_eq!(sheet.sequence().dodge, 5);
    sheet.who.primary = Some(bow);
    assert_eq!(sheet.sequence().dodge, 3);
    assert_eq!(sheet.sequence().follow_up.use_, Use::Projectile);
}

#[test]
fn twf_penalties_shield_master_and_damage_terms_are_independent() {
    let (mut sheet, axe) = armed();
    sheet.who.bab = 11;
    sheet.who.strength = 0;
    sheet.set_grip(Grip::Pair);
    let shield = sheet.add_weapon(Weapon {
        handling: Handling::Light,
        shield: true,
        enhancement: 1,
        ..weapon("Shield", Family::Ordinary)
    });
    sheet.who.off = Some(shield);
    for (fighting, primary, off) in [
        (Fighting::None, vec![7, 2, -3], vec![4]),
        (Fighting::Basic, vec![9, 4, -1], vec![10]),
        (Fighting::Improved, vec![9, 4, -1], vec![10, 5]),
        (Fighting::Greater, vec![9, 4, -1], vec![10, 5, 0]),
    ] {
        sheet.who.fighting = fighting;
        let sequence = sheet.sequence();
        for (index, bonus) in primary.iter().enumerate() {
            assert_eq!(
                math(&sequence, Source::Primary(index as u8)).bonus(),
                *bonus
            );
        }
        for (index, bonus) in off.iter().enumerate() {
            assert_eq!(math(&sequence, Source::Off(index as u8)).bonus(), *bonus);
        }
    }

    sheet.who.bab = 8;
    sheet.who.strength = 5;
    sheet.combat.power = true;
    sheet.who.shield_master = true;
    sheet.who.fighting = Fighting::Basic;
    let sequence = sheet.sequence();
    assert_eq!(math(&sequence, Source::Off(0)).bonus(), 11);
    assert_eq!(math(&sequence, Source::Primary(0)).bonus(), 8);
    let off = math(&sequence, Source::Off(0));
    assert_eq!(damage(off, "Half Strength"), Some(2));
    assert_eq!(damage(off, "Power Attack"), Some(3));
    assert_eq!(damage(off, "Enhancement"), Some(1));
    sheet.who.double_slice = true;
    assert_eq!(
        damage(math(&sheet.sequence(), Source::Off(0)), "Strength"),
        Some(5)
    );
    sheet.who.strength = -3;
    sheet.who.double_slice = false;
    assert_eq!(
        damage(math(&sheet.sequence(), Source::Off(0)), "Strength"),
        Some(-3)
    );

    // A thrown shield loses its TWF penalty while keeping the sequence-wide Rapid Shot penalty.
    sheet.set_use(Source::Off(0), shield, Use::Thrown);
    sheet.combat.rapid = true;
    let sequence = sheet.sequence();
    let off = math(&sequence, Source::Off(0));
    assert!(
        off.attack
            .iter()
            .any(|(label, value)| label == "Rapid Shot" && *value == -2)
    );
    assert!(
        off.attack
            .iter()
            .all(|(label, _)| label != "Two-Weapon Fighting")
    );
    assert_eq!(damage(off, "Power Attack"), None);
    sheet.combat.rapid = false;
    sheet.roles_mut().restore(Source::Off(0));

    // If a shield becomes primary, the waiver follows it and the off-hand attack is heavy.
    let who = &mut sheet.who;
    std::mem::swap(&mut who.primary, &mut who.off);
    assert_eq!(sheet.who.off, Some(axe));
    assert!(
        math(&sheet.sequence(), Source::Primary(0))
            .notes
            .iter()
            .any(|note| note.starts_with("Shield Master"))
    );
    assert!(
        math(&sheet.sequence(), Source::Off(0))
            .attack
            .iter()
            .any(|(label, value)| label == "Two-Weapon Fighting" && *value == -4)
    );
}

#[test]
fn secondary_roles_and_scoped_modifiers_keep_identity() {
    let (mut sheet, axe) = armed();
    sheet.who.bab = 11;
    sheet.who.strength = 5;
    sheet.who.double_slice = true;
    let claw = sheet.add_weapon(natural("Claw", false, 2));
    sheet.combat.natural = true;
    let source = Source::Natural(claw, 0);
    assert_eq!(math(&sheet.sequence(), source).bonus(), 11);
    assert_eq!(
        damage(math(&sheet.sequence(), source), "Half Strength"),
        Some(2)
    );
    sheet.who.multiattack = true;
    assert_eq!(math(&sheet.sequence(), source).bonus(), 14);
    sheet.roles_mut().pick(source, Some(axe));
    sheet.modifiers.push((
        10,
        Modifier {
            scope: Scope::Roll(Routine::Full, source),
            name: "Named".into(),
            attack: 4,
            damage: -2,
            extra: ExtraDamage::default(),
        },
    ));
    assert_eq!(math(&sheet.sequence(), source).bonus(), 18);
    assert_eq!(
        math(&sheet.sequence(), Source::Natural(claw, 1)).bonus(),
        14
    );
    // The change was for this roll alone, so it goes with the changes to rolls.
    sheet.undo_rolls();
    assert_eq!(sheet.sequence().rows[3].weapon, Some(claw));
    assert_eq!(math(&sheet.sequence(), source).bonus(), 14);
}

#[test]
fn bow_strength_limits_match_in_preview_breakdown_and_copy() {
    use Family::{Bow, Composite};
    use Scaling::{Auto, Half, OneAndHalf};

    const BOW: &str = "Strength";
    const COMPOSITE: &str = "Strength";
    const HALF: &str = "Half Strength";
    const ONE_AND_HALF: &str = "1½ × Strength";
    let (mut sheet, id) = armed();
    for (family, strength, rating, scaling, bonus, label, expected, capped) in [
        (Bow, 4, 0, Auto, 9, BOW, 0, false),
        (Bow, -3, 0, Half, 9, BOW, -3, false),
        (Composite, 4, 2, Auto, 9, COMPOSITE, 2, true),
        (Composite, 2, 2, Auto, 9, COMPOSITE, 2, false),
        (Composite, 1, 2, Auto, 7, COMPOSITE, 1, false),
        (Composite, -3, 2, Half, 7, COMPOSITE, -3, false),
        (Composite, 4, 0, Auto, 9, COMPOSITE, 0, true),
        (Composite, 4, 2, Half, 9, HALF, 1, true),
        (Composite, 2, 2, OneAndHalf, 9, ONE_AND_HALF, 2, true),
    ] {
        sheet.who.strength = strength;
        for ability in [Ability::Auto, Ability::Strength] {
            let mut bow = weapon("Bow", family);
            bow.rating = rating;
            bow.damage = ability;
            bow.scaling[Use::Projectile as usize] = scaling;
            let preview = sheet.preview(&bow, Some(id));
            sheet.weapons[0].1 = bow;
            let sequence = sheet.sequence();
            let roll = math(&sequence, Source::Primary(0));
            assert_eq!(&preview, roll);
            assert_eq!(roll.bonus(), bonus);
            assert_eq!(damage(roll, label), Some(expected));
            assert_eq!(
                roll.attack
                    .iter()
                    .any(|(label, value)| label == "Below strength rating" && *value == -2),
                bonus == 7
            );
            assert_eq!(
                roll.notes
                    .contains(&"The bow adds no more Strength than its rating."),
                capped
            );
            let dice = if expected == 0 {
                "1d6".into()
            } else {
                format!("1d6{}", signed(expected))
            };
            assert_eq!(roll.damage_text(), dice);
            assert_eq!(
                sequence.copy_text().lines().next().unwrap(),
                format!("1. Bow [Projectile] {} ({dice}) · Primary", signed(bonus))
            );
        }
    }

    sheet.who.strength = -3;
    let primary = &mut sheet.weapons[0].1;
    primary.damage = Ability::Dexterity;
    primary.scaling[Use::Projectile as usize] = Scaling::Auto;
    assert_eq!(bonuses(&sheet.sequence()), [7, 2]);
    assert_eq!(
        damage(math(&sheet.sequence(), Source::Primary(0)), "Dexterity"),
        Some(3)
    );
    sheet.weapons[0].1.default_use = Use::Melee;
    sheet.weapons[0].1.damage = Ability::Strength;
    assert_eq!(
        damage(math(&sheet.sequence(), Source::Primary(0)), "Strength"),
        Some(-3)
    );
}

#[test]
fn other_projectile_families_and_explicit_choices() {
    let (mut sheet, _) = armed();
    sheet.who.strength = -3;
    sheet.weapons[0].1.set_family(Family::Crossbow);
    assert_eq!(bonuses(&sheet.sequence()), [9, 4]);
    assert!(!sheet.sequence().many_available);
    sheet.weapons[0].1.damage = Ability::Dexterity;
    assert_eq!(
        damage(math(&sheet.sequence(), Source::Primary(0)), "Dexterity"),
        Some(3)
    );
    sheet.weapons[0].1.set_family(Family::Sling);
    sheet.weapons[0].1.damage = Ability::Auto;
    assert_eq!(
        damage(math(&sheet.sequence(), Source::Primary(0)), "Strength"),
        Some(-3)
    );
    sheet.weapons[0].1.set_family(Family::Ordinary);
    sheet.weapons[0].1.attack = Ability::Dexterity;
    assert_eq!(bonuses(&sheet.sequence()), [9, 4]);
    assert_eq!(
        damage(math(&sheet.sequence(), Source::Primary(0)), "Strength"),
        Some(-3)
    );
}

#[test]
fn rapid_shot_and_manyshot_use_separate_roll_and_hit_counts() {
    let (mut sheet, axe) = armed();
    let bow = sheet.add_weapon(Weapon {
        extra: vec![
            ExtraDamage {
                expression: "1d6 fire".into(),
                timing: Timing::Hit,
                ..ExtraDamage::default()
            },
            ExtraDamage {
                expression: "2d6 sneak attack".into(),
                timing: Timing::Roll,
                ..ExtraDamage::default()
            },
            ExtraDamage {
                expression: "2 on first hit".into(),
                timing: Timing::Conditional,
                ..ExtraDamage::default()
            },
        ],
        ..weapon("Bow", Family::Bow)
    });
    sheet.who.primary = Some(bow);
    sheet.who.dexterity = 4;
    sheet.combat.rapid = true;
    sheet.combat.many = true;
    sheet.combat.extra = true;
    sheet.combat.attack = 1;
    let sequence = sheet.sequence();
    assert_eq!(bonuses(&sequence), [9, 9, 9, 4]);
    assert!(sequence.rows[0].math.as_ref().unwrap().arrows);
    assert_eq!(
        sequence
            .rows
            .iter()
            .filter(|row| row.math.as_ref().unwrap().arrows)
            .count(),
        1
    );
    assert_eq!(
        sequence.rows[0].math.as_ref().unwrap().damage_text(),
        "2 × (1d6 + 1d6 fire) + 2d6 sneak attack (once per roll) + 2 on first hit (conditional)"
    );
    sheet.roles_mut().pick(Source::Primary(0), Some(axe));
    sheet.roles_mut().pick(Source::Rapid, Some(axe));
    assert_eq!(
        sheet
            .sequence()
            .rows
            .iter()
            .find(|roll| roll.source == Source::Rapid)
            .unwrap()
            .use_,
        Use::Thrown
    );
    let sequence = sheet.sequence();
    assert!(!sequence.many_available);
    assert!(
        sequence
            .rows
            .iter()
            .all(|row| !row.math.as_ref().unwrap().arrows)
    );
    sheet.set_use(Source::Primary(0), axe, Use::Thrown);
    assert!(!sheet.sequence().many_available);
    sheet.choose_routine(Routine::Single);
    assert!(!sheet.sequence().many_available);
    assert!(!sheet.sequence().rapid_available);
}

#[test]
fn both_flurry_progressions_and_ki_thresholds() {
    let (mut sheet, _) = armed();
    sheet.weapons[0].1.set_family(Family::Monk);
    sheet.choose_routine(Routine::Original);
    for (level, expected) in [
        (1, vec![-1, -1]),
        (5, vec![3, 3]),
        (6, vec![4, 4, -1]),
        (7, vec![5, 5, 0]),
        (8, vec![6, 6, 1, 1]),
        (14, vec![12, 12, 7, 7, 2]),
        (15, vec![13, 13, 8, 8, 3, 3]),
    ] {
        sheet.who.monk_level = level;
        sheet.who.strength = 0;
        assert_eq!(bonuses(&sheet.sequence()), expected);
    }
    sheet.set_grip(Grip::Two);
    sheet.who.monk_level = 3;
    sheet.who.strength = 4;
    sheet.combat.power = true;
    sheet.combat.ki = true;
    let sequence = sheet.sequence();
    assert_eq!(bonuses(&sequence), [4, 4]);
    let primary = math(&sequence, Source::Primary(0));
    assert_eq!(damage(primary, "Strength"), Some(4));
    assert_eq!(damage(primary, "Power Attack"), Some(3));
    sheet.who.monk_level = 4;
    sheet.who.other_bab = 4;
    assert_eq!(bonuses(&sheet.sequence()), [7, 7, 7, 2]);
    assert_eq!(
        damage(math(&sheet.sequence(), Source::Primary(0)), "Power Attack"),
        Some(9)
    );
    assert_eq!(
        damage(
            sheet.sequence().follow_up.math.as_ref().unwrap(),
            "Power Attack"
        ),
        Some(6)
    );

    sheet.choose_routine(Routine::Unchained);
    sheet.combat.power = false;
    sheet.combat.ki = false;
    sheet.who.strength = 0;
    sheet.who.other_bab = 0;
    sheet.who.monk_level = 10;
    assert_eq!(bonuses(&sheet.sequence()), [10, 10, 5]);
    sheet.who.monk_level = 11;
    sheet.set_grip(Grip::Pair);
    assert_eq!(bonuses(&sheet.sequence()), [11, 11, 11, 6, 1]);
    let fist = sheet.add_weapon(Weapon {
        unarmed: true,
        ..weapon("Unarmed", Family::Ordinary)
    });
    sheet.combat.ki = true;
    sheet.who.monk_level = 2;
    assert_eq!(sheet.sequence().rows.len(), 2);
    sheet.who.monk_level = 3;
    assert_eq!(
        sheet
            .sequence()
            .rows
            .iter()
            .find(|roll| roll.source == Source::Ki)
            .unwrap()
            .weapon,
        Some(fist)
    );
    sheet.choose_routine(Routine::Full);
    assert_eq!(sheet.grip(), Grip::Pair);
}

#[test]
fn named_flurry_rolls_use_the_chosen_hand_for_scoped_modifiers() {
    let (mut sheet, id) = armed();
    sheet.weapons[0].1.set_family(Family::Monk);
    sheet.who.monk_level = 3;
    sheet.combat.power = true;
    for (scope, name, attack, damage) in [
        (Scope::Primary, "Primary training", 1, 2),
        (Scope::Off, "Off-hand training", 3, 5),
    ] {
        let id = sheet.id();
        sheet.modifiers.push((
            id,
            Modifier {
                scope,
                name: name.into(),
                attack,
                damage,
                extra: ExtraDamage::default(),
            },
        ));
    }
    for (routine, primary_bonus, off_bonus) in
        [(Routine::Original, 5, 7), (Routine::Unchained, 7, 9)]
    {
        sheet.choose_routine(routine);
        sheet.set_grip(Grip::Two);
        let manual = sheet.id();
        sheet.roles_mut().manual.push(Additional {
            id: manual,
            name: "Named strike".into(),
            weapon: Some(id),
            hand: Hand::Off,
            ..Additional::default()
        });
        let sequence = sheet.sequence();
        let primary = math(&sequence, Source::Primary(0));
        assert_eq!(sheet.preview(sheet.weapon(id).unwrap(), Some(id)), *primary);
        assert_eq!(primary.bonus(), primary_bonus);
        assert_eq!(damage(primary, "Primary training"), Some(2));
        assert_eq!(
            damage(math(&sequence, Source::Flurry(0)), "Off-hand training"),
            None
        );
        let off = math(&sequence, Source::Manual(manual));
        assert_eq!(off.bonus(), off_bonus);
        assert_eq!(damage(off, "Primary training"), None);
        assert_eq!(damage(off, "Off-hand training"), Some(5));
        assert_eq!(damage(off, "Strength"), Some(4));
        assert_eq!(damage(off, "Power Attack"), Some(3));
        assert!(sequence.copy_text().contains(&format!(
            "Named strike · Axe [Melee] {} (1d6+12)",
            signed(off_bonus)
        )));
        sheet.roles_mut().manual[0].hand = Hand::Primary;
        assert_eq!(math(&sheet.sequence(), Source::Manual(manual)), primary);
    }
}

#[test]
fn spell_combat_has_no_implicit_attack_and_spellstrike_keeps_the_penalty() {
    let (mut sheet, _) = armed();
    sheet.who.strength = 0;
    sheet.choose_routine(Routine::SpellCombat);
    assert_eq!(bonuses(&sheet.sequence()), [4, -1]);
    sheet.combat.spellstrike = Spellstrike::Before;
    assert_eq!(bonuses(&sheet.sequence()), [4, 4, -1]);
    assert_eq!(sheet.sequence().rows[0].source, Source::Spellstrike);
    sheet.combat.casting_penalty = 2;
    sheet.combat.spellstrike = Spellstrike::After;
    assert_eq!(bonuses(&sheet.sequence()), [2, -3, 2]);
    assert_eq!(sheet.sequence().rows[2].source, Source::Spellstrike);
    sheet.set_grip(Grip::Two);
    assert_eq!(bonuses(&sheet.sequence()), [6, 1]);
}

#[test]
fn preview_uses_the_primary_role_and_profile_removal_leaves_a_gap() {
    let (mut sheet, axe) = armed();
    sheet.set_grip(Grip::Pair);
    sheet.who.off = Some(axe);
    let draft = Weapon {
        enhancement: 3,
        ..sheet.weapon(axe).unwrap().clone()
    };
    let sequence = sheet.sequence();
    assert_eq!(
        sheet.preview(&draft, Some(axe)).bonus(),
        math(&sequence, Source::Primary(0)).bonus() + 3
    );
    assert_eq!(sheet.weapon(axe).unwrap().enhancement, 0);
    sheet.roles_mut().pick(Source::Primary(1), Some(axe));
    sheet.weapons.clear();
    assert!(sheet.sequence().rows.iter().all(|row| row.math.is_none()));
    let replacement = sheet.add_weapon(weapon("Replacement", Family::Ordinary));
    sheet.who.primary = Some(replacement);
    assert!(
        sheet
            .sequence()
            .rows
            .iter()
            .find(|row| row.source == Source::Primary(1))
            .unwrap()
            .math
            .is_none()
    );
    sheet.undo_rolls();
    assert_eq!(
        sheet
            .sequence()
            .rows
            .iter()
            .find(|row| row.source == Source::Primary(1))
            .unwrap()
            .weapon,
        Some(replacement)
    );
}

#[test]
fn original_flurry_expertise_uses_improved_bab_only_inside_the_flurry() {
    let (mut sheet, _) = armed();
    sheet.choose_routine(Routine::Original);
    sheet.weapons[0].1.set_family(Family::Monk);
    sheet.combat.expertise = true;
    sheet.combat.power = true;
    for (level, sequence_step, normal_step) in [(3, 1, 1), (4, 2, 1), (7, 2, 2), (8, 3, 2)] {
        sheet.who.monk_level = level;
        let sequence = sheet.sequence();
        assert_eq!(sequence.dodge, sequence_step);
        let expertise = |math: &Breakdown| {
            math.attack
                .iter()
                .find(|(label, _)| label == "Combat Expertise")
                .map(|(_, value)| *value)
        };
        assert_eq!(
            expertise(math(&sequence, Source::Primary(0))),
            Some(-sequence_step)
        );
        assert_eq!(
            expertise(sequence.follow_up.math.as_ref().unwrap()),
            Some(-normal_step)
        );
    }
}

#[test]
fn damage_scaling_can_be_overridden_independently_for_each_use() {
    let (mut sheet, axe) = armed();
    sheet.weapons[0].1.throwable = true;
    sheet.weapons[0].1.scaling[Use::Thrown as usize] = Scaling::Half;
    sheet.set_use(Source::Primary(1), axe, Use::Thrown);
    let sequence = sheet.sequence();
    assert_eq!(
        damage(math(&sequence, Source::Primary(0)), "Strength"),
        Some(4)
    );
    assert_eq!(
        damage(math(&sequence, Source::Primary(1)), "Half Strength"),
        Some(2)
    );
}

#[test]
fn changing_weapon_family_clears_every_scaling_override() {
    let mut bow = weapon("Bow", Family::Composite);
    bow.rating = 2;
    let overrides = [Scaling::Half, Scaling::Full, Scaling::OneAndHalf];
    bow.scaling = overrides;
    bow.set_family(Family::Composite);
    assert_eq!(bow.scaling, overrides);
    assert_eq!(bow.rating, 2);
    bow.set_family(Family::Thrown);
    assert_eq!(bow.scaling, [Scaling::Auto; 3]);
    assert_eq!(bow.rating, 0);
    assert_eq!(bow.default_use, Use::Thrown);
    bow.set_family(Family::Composite);
    assert_eq!(bow.scaling, [Scaling::Auto; 3]);
    assert_eq!(bow.default_use, Use::Projectile);
}

#[test]
fn rapid_shot_stays_ranged_when_an_explicit_projectile_profile_is_edited() {
    let (mut sheet, _) = armed();
    sheet.weapons[0].1.set_family(Family::Bow);
    let second = sheet.add_weapon(weapon("Second", Family::Bow));
    sheet.combat.rapid = true;
    sheet.combat.power = true;
    sheet.roles_mut().pick(Source::Rapid, Some(second));
    sheet.set_use(Source::Rapid, second, Use::Projectile);
    sheet.weapons[1].1.set_family(Family::Ordinary);
    let sequence = sheet.sequence();
    let rapid = sequence
        .rows
        .iter()
        .find(|r| r.source == Source::Rapid)
        .unwrap();
    assert_eq!(rapid.use_, Use::Thrown);
    assert!(rapid.improvised);
    assert_eq!(damage(math(&sequence, Source::Rapid), "Power Attack"), None);
    assert!(
        sequence
            .copy_text()
            .contains("Second [Thrown, Improvised −4]")
    );
}

#[test]
fn combat_expertise_starts_at_zero_bab_without_enabling_power_attack() {
    let (mut sheet, _) = armed();
    sheet.who.bab = 0;
    sheet.combat.expertise = true;
    sheet.combat.power = true;
    let sequence = sheet.sequence();
    assert_eq!(sequence.dodge, 1);
    assert_eq!(bonuses(&sequence), [3]);
    assert_eq!(sequence.follow_up.math.unwrap().bonus(), 3);
    sheet.weapons[0].1.set_family(Family::Monk);
    sheet.choose_routine(Routine::Original);
    sheet.who.monk_level = 1;
    assert_eq!(sheet.sequence().follow_up.math.unwrap().bonus(), 3);
}

#[test]
fn off_hand_penalties_use_each_assigned_profile_including_unarmed_strikes() {
    let (mut sheet, heavy) = armed();
    sheet.who.bab = 11;
    sheet.who.strength = 0;
    sheet.set_grip(Grip::Pair);
    sheet.who.fighting = Fighting::Improved;
    let light = sheet.add_weapon(Weapon {
        handling: Handling::Light,
        ..weapon("Light", Family::Ordinary)
    });
    let unarmed = sheet.add_weapon(Weapon {
        unarmed: true,
        ..weapon("Unarmed", Family::Ordinary)
    });
    sheet.who.off = Some(light);
    sheet.roles_mut().pick(Source::Off(1), Some(heavy));
    let sequence = sheet.sequence();
    assert_eq!(math(&sequence, Source::Off(0)).bonus(), 9);
    assert_eq!(math(&sequence, Source::Off(1)).bonus(), 2);
    sheet.who.off = Some(heavy);
    sheet.roles_mut().pick(Source::Off(1), Some(unarmed));
    let sequence = sheet.sequence();
    assert_eq!(math(&sequence, Source::Off(0)).bonus(), 7);
    assert_eq!(math(&sequence, Source::Off(1)).bonus(), 4);
    sheet.who.off = Some(unarmed);
    let sequence = sheet.sequence();
    assert_eq!(math(&sequence, Source::Primary(0)).bonus(), 9);
    assert_eq!(math(&sequence, Source::Off(0)).bonus(), 9);
}

#[test]
fn deadly_aim_uses_flurry_bab_and_normal_bab_on_the_separate_attack() {
    let (mut sheet, _) = armed();
    sheet.choose_routine(Routine::Original);
    sheet.who.monk_level = 4;
    sheet.combat.aim = true;
    let profile = &mut sheet.weapons[0].1;
    profile.set_family(Family::Thrown);
    profile.monk = true;
    let sequence = sheet.sequence();
    assert_eq!(bonuses(&sequence), [3, 3]);
    assert_eq!(
        damage(math(&sequence, Source::Flurry(0)), "Deadly Aim"),
        Some(4)
    );
    sheet.weapons[0].1.set_family(Family::Bow);
    let sequence = sheet.sequence();
    assert_eq!(
        damage(math(&sequence, Source::Primary(0)), "Deadly Aim"),
        Some(4)
    );
    let follow_up = sequence.follow_up.math.unwrap();
    assert_eq!(damage(&follow_up, "Deadly Aim"), Some(2));
    assert_eq!(follow_up.bonus(), 5);
}

#[test]
fn conditional_damage_keeps_its_name_in_the_breakdown_and_copy() {
    let (mut sheet, _) = armed();
    let source = Source::Primary(0);
    sheet.modifiers.push((
        1,
        Modifier {
            scope: Scope::Roll(Routine::Full, source),
            name: "On first hit".into(),
            attack: 0,
            damage: 0,
            extra: ExtraDamage {
                expression: "2d6".into(),
                timing: Timing::Conditional,
                ..ExtraDamage::default()
            },
        },
    ));
    let sequence = sheet.sequence();
    let text = math(&sequence, source).damage_text();
    assert!(text.contains("On first hit") && text.contains("2d6") && text.contains("conditional"));
    assert!(sequence.copy_text().contains(&text));
    assert_eq!(sequence.copy_text().matches("On first hit").count(), 1);
}

#[test]
fn thrown_weapons_never_get_one_and_half_str_from_two_handed_grip_or_natural_power() {
    let (mut sheet, spear) = armed();
    sheet.who.strength = 4;
    let profile = &mut sheet.weapons[0].1;
    profile.set_family(Family::Thrown);
    profile.natural_power = true;
    sheet.set_grip(Grip::Two);
    let sequence = sheet.sequence();
    assert_eq!(
        damage(math(&sequence, Source::Primary(0)), "Strength"),
        Some(4)
    );

    sheet.set_use(Source::Primary(0), spear, Use::Melee);
    let melee_seq = sheet.sequence();
    assert_eq!(
        damage(math(&melee_seq, Source::Primary(0)), "1½ × Strength"),
        Some(6)
    );
}

#[test]
fn dex_to_damage_follows_standard_scaling_except_projectile() {
    let (mut sheet, primary_id) = armed();
    sheet.who.bab = 6;
    sheet.who.strength = 1;
    sheet.who.dexterity = 6;
    sheet.weapons[0].1.damage = Ability::Dexterity;
    sheet.set_grip(Grip::Two);
    assert_eq!(
        damage(
            math(&sheet.sequence(), Source::Primary(0)),
            "1½ × Dexterity"
        ),
        Some(9)
    );

    sheet.set_grip(Grip::Pair);
    let off = sheet.add_weapon(Weapon {
        handling: Handling::Light,
        damage: Ability::Dexterity,
        ..weapon("Shortsword", Family::Ordinary)
    });
    sheet.who.off = Some(off);
    let claw = sheet.add_weapon(Weapon {
        damage: Ability::Dexterity,
        ..natural("Claw", true, 1)
    });
    sheet.combat.natural = true;
    let sequence = sheet.sequence();
    assert_eq!(
        damage(math(&sequence, Source::Primary(0)), "Dexterity"),
        Some(6)
    );
    assert_eq!(
        damage(math(&sequence, Source::Off(0)), "Half Dexterity"),
        Some(3)
    );
    assert_eq!(
        damage(math(&sequence, Source::Natural(claw, 0)), "Half Dexterity"),
        Some(3)
    );

    sheet.who.double_slice = true;
    let sequence = sheet.sequence();
    assert_eq!(
        damage(math(&sequence, Source::Off(0)), "Dexterity"),
        Some(6)
    );
    assert_eq!(
        damage(math(&sequence, Source::Natural(claw, 0)), "Half Dexterity"),
        Some(3)
    );

    sheet.weapons[0].1.set_family(Family::Bow);
    sheet.weapons[0].1.damage = Ability::Dexterity;
    assert_eq!(
        damage(math(&sheet.sequence(), Source::Primary(0)), "Dexterity"),
        Some(6)
    );
    let _ = primary_id;
}

#[test]
fn natural_routine_omits_bab_iteratives_and_supports_haste_and_secondary() {
    let (mut sheet, _) = armed();
    sheet.who.bab = 16;
    sheet.who.strength = 4;
    let bite = sheet.weapons[0].0;
    sheet.weapons[0].1 = Weapon {
        natural_power: true,
        ..natural("Bite", false, 1)
    };
    let claw = sheet.add_weapon(natural("Claw", false, 1));
    let wing = sheet.add_weapon(natural("Wing", true, 1));
    sheet.choose_routine(Routine::Natural);
    sheet.set_grip(Grip::Two);
    sheet.combat.extra = true;
    let sequence = sheet.sequence();
    let sources: Vec<Source> = sequence.rows.iter().map(|r| r.source).collect();
    let [bite, claw, wing] = [bite, claw, wing].map(|id| Source::Natural(id, 0));
    assert_eq!(sources, vec![bite, claw, Source::Extra, wing]);
    assert_eq!(bonuses(&sequence), [20, 20, 20, 15]);
    assert_eq!(damage(math(&sequence, bite), "1½ × Strength"), Some(6));
    assert_eq!(damage(math(&sequence, claw), "Strength"), Some(4));
    assert_eq!(damage(math(&sequence, wing), "Half Strength"), Some(2));
    assert_eq!(sequence.rows[3].role(false), "Secondary natural");
}

#[test]
fn spell_combat_allows_secondary_naturals_and_keeps_extra_attack_in_sync() {
    let (mut sheet, _) = armed();
    sheet.who.bab = 6;
    sheet.who.strength = 4;
    let bite = sheet.add_weapon(natural("Bite", false, 1));
    sheet.choose_routine(Routine::SpellCombat);
    sheet.combat.natural = true;
    sheet.combat.extra = true;

    let active = sheet.sequence();
    assert!(sheet.allows_naturals());
    assert_eq!(
        active.rows.iter().map(|r| r.source).collect::<Vec<_>>(),
        vec![
            Source::Primary(0),
            Source::Extra,
            Source::Primary(1),
            Source::Natural(bite, 0),
        ]
    );
    assert_eq!(bonuses(&active), [8, 8, 3, 3]);
    let secondary = math(&active, Source::Natural(bite, 0));
    assert_eq!(damage(secondary, "Half Strength"), Some(2));
    assert!(secondary.notes.is_empty());

    sheet.set_grip(Grip::Two);
    let inactive = sheet.sequence();
    assert!(!sheet.allows_naturals());
    assert_eq!(
        inactive.rows.iter().map(|r| r.source).collect::<Vec<_>>(),
        vec![Source::Primary(0), Source::Extra, Source::Primary(1)]
    );
    assert_eq!(bonuses(&inactive), [10, 10, 5]);
}

#[test]
fn the_headline_has_every_bonus_and_the_damage_of_the_first_roll() {
    assert_eq!(Worksheet::default().sequence().spoken(), None);
    let (mut sheet, _) = armed();
    let line = |sheet: &Worksheet| {
        let sequence = sheet.sequence();
        (
            sequence.bonuses().join("/"),
            sequence.first_damage().unwrap(),
        )
    };
    assert_eq!(line(&sheet), ("+10/+5".into(), "1d6+4".into()));
    sheet.combat.power = true;
    assert_eq!(line(&sheet), ("+8/+3".into(), "1d6+8".into()));
    // Another roll with other damage: the line says which roll it shows.
    let club = sheet.add_weapon(Weapon {
        base: "1d8".into(),
        ..weapon("Club", Family::Ordinary)
    });
    sheet.roles_mut().pick(Source::Primary(1), Some(club));
    assert_eq!(line(&sheet).1, "1d6+8 (roll 1)");
}

#[test]
fn an_improvised_throw_has_the_critical_of_an_improvised_weapon() {
    let (mut sheet, axe) = armed();
    sheet.weapons[0].1.crit = "19-20/x2".into();
    let source = Source::Primary(0);
    assert_eq!(
        math(&sheet.sequence(), source).damage_text(),
        "1d6+4, 19–20/×2"
    );
    sheet.set_use(source, axe, Use::Thrown);
    let sequence = sheet.sequence();
    let roll = math(&sequence, source);
    assert_eq!(roll.damage_text(), "1d6+4, ×2");
    assert!(roll.notes.iter().any(|note| note.contains("natural 20")));
    assert!(
        sequence
            .copy_text()
            .starts_with("1. Axe [Thrown, Improvised −4] +5 (1d6+4, ×2)")
    );
    // A weapon made for it keeps its own, and a weapon without the text gets none.
    sheet.weapons[0].1.throwable = true;
    assert!(
        math(&sheet.sequence(), source)
            .damage_text()
            .ends_with("19–20/×2")
    );
    sheet.weapons[0].1.throwable = false;
    sheet.weapons[0].1.crit.clear();
    assert_eq!(math(&sheet.sequence(), source).damage_text(), "1d6+4");
}

#[test]
fn a_conditional_modifier_stands_beside_the_totals() {
    let (mut sheet, _) = armed();
    let smite = |scope, timing| Modifier {
        scope,
        name: "Smite".into(),
        attack: 4,
        damage: 3,
        extra: ExtraDamage {
            expression: "1d6".into(),
            timing,
            ..ExtraDamage::default()
        },
    };
    sheet
        .modifiers
        .push((1, smite(Scope::Primary, Timing::Conditional)));
    let sequence = sheet.sequence();
    assert_eq!(bonuses(&sequence), [10, 5]);
    let roll = math(&sequence, Source::Primary(0));
    assert_eq!(roll.attack_text(), "+10, +4 Smite (conditional)");
    assert_eq!(
        roll.damage_text(),
        "1d6+4 +3 Smite (conditional) + 1d6 Smite (conditional)"
    );
    assert_eq!(damage(roll, "Smite"), None);
    let copy = sequence.copy_text();
    assert!(copy.starts_with("1. Axe [Melee] +10, +4 Smite (conditional) (1d6+4 +3 Smite"));
    let conditions = [
        "+4 Smite (conditional), damage +3",
        "Damage 1d6 Smite (conditional)",
    ];
    assert_eq!(sequence.conditions(), conditions);
    assert_eq!(
        sequence.spoken().unwrap(),
        format!("Attack +10/+5, {}, damage 1d6+4", conditions.join(", "))
    );

    // One roll has it: the short result says that not every roll does.
    sheet.modifiers[0].1.scope = Scope::Roll(Routine::Full, Source::Primary(1));
    assert_eq!(
        sheet.sequence().conditions(),
        conditions.map(|line| format!("{line} on some rolls"))
    );

    sheet.modifiers[0].1 = smite(Scope::Primary, Timing::Hit);
    let sequence = sheet.sequence();
    assert_eq!(bonuses(&sequence), [14, 9]);
    assert_eq!(
        math(&sequence, Source::Primary(0)).damage_text(),
        "1d6+7 + 1d6 Smite"
    );
}

#[test]
fn a_manyshot_roll_says_that_one_arrow_is_multiplied() {
    let (mut sheet, _) = armed();
    sheet.weapons[0].1.set_family(Family::Bow);
    let one_arrow = |math: &Breakdown| {
        math.notes
            .iter()
            .any(|note| note.starts_with("Only one arrow"))
    };
    assert!(!one_arrow(math(&sheet.sequence(), Source::Primary(0))));
    sheet.combat.many = true;
    let sequence = sheet.sequence();
    assert!(one_arrow(math(&sequence, Source::Primary(0))));
    assert!(!one_arrow(math(&sequence, Source::Primary(1))));
    assert!(!one_arrow(sequence.follow_up.math.as_ref().unwrap()));
}

#[test]
fn a_two_handed_weapon_in_a_one_handed_grip_says_what_the_grip_does() {
    let (mut sheet, _) = armed();
    let source = Source::Primary(0);
    assert_eq!(sheet.grip_note(), None);
    sheet.weapons[0].1.handling = Handling::Two;
    sheet.combat.power = true;
    let note = sheet.grip_note().unwrap();
    let sequence = sheet.sequence();
    let roll = math(&sequence, source);
    assert!(roll.notes.contains(&note));
    assert_eq!(damage(roll, "Strength"), Some(4));
    assert_eq!(damage(roll, "Power Attack"), Some(4));

    sheet.set_grip(Grip::Two);
    let sequence = sheet.sequence();
    let roll = math(&sequence, source);
    assert_eq!(sheet.grip_note(), None);
    assert!(roll.notes.is_empty());
    assert_eq!(damage(roll, "1½ × Strength"), Some(6));
    assert_eq!(damage(roll, "Power Attack"), Some(6));

    // Hands do not count for natural attacks or for a bow.
    sheet.choose_routine(Routine::Natural);
    sheet.set_grip(Grip::One);
    assert_eq!(sheet.grip_note(), None);
    sheet.choose_routine(Routine::Single);
    sheet.set_grip(Grip::One);
    assert!(sheet.grip_note().is_some());
    sheet.weapons[0].1.set_family(Family::Bow);
    assert_eq!(sheet.grip_note(), None);
}

#[test]
fn an_off_hand_weapon_that_is_not_light_explains_its_penalty() {
    let (mut sheet, axe) = armed();
    sheet.set_grip(Grip::Pair);
    sheet.who.off = Some(axe);
    let explained = |sheet: &Worksheet| {
        math(&sheet.sequence(), Source::Off(0))
            .notes
            .iter()
            .any(|note| note.contains("not light"))
    };
    assert!(explained(&sheet));
    sheet.weapons[0].1.handling = Handling::Light;
    assert!(!explained(&sheet));
}

#[test]
fn power_attack_and_deadly_aim_need_a_roll_that_they_change() {
    let mut sheet = Worksheet::default();
    let available = |sheet: &Worksheet| {
        let sequence = sheet.sequence();
        (sequence.power_available, sequence.aim_available)
    };
    assert_eq!(available(&sheet), (false, false));
    let axe = sheet.add_weapon(weapon("Axe", Family::Ordinary));
    sheet.who.primary = Some(axe);
    assert_eq!(available(&sheet), (true, false));
    // All rolls are thrown, but the attack of opportunity is still a melee attack.
    sheet.set_use(Source::Primary(0), axe, Use::Thrown);
    assert_eq!(available(&sheet), (true, true));
    sheet.undo_rolls();
    sheet.weapons[0].1.set_family(Family::Bow);
    assert_eq!(available(&sheet), (false, true));
}

#[test]
fn a_roll_without_a_weapon_is_a_dash_in_the_headline() {
    let (mut sheet, axe) = armed();
    sheet.set_grip(Grip::Pair);
    sheet.who.fighting = Fighting::Basic;
    let line = |sheet: &Worksheet| {
        let sequence = sheet.sequence();
        (
            sequence.bonuses().join("/"),
            sequence.first_damage().unwrap(),
        )
    };
    assert_eq!(line(&sheet).0, "+6/—/+1");
    sheet.who.off = Some(axe);
    sheet.who.primary = None;
    assert_eq!(line(&sheet), ("—/+6/—".into(), "1d6+2".into()));
}

#[test]
fn unusual_damage_and_critical_text_is_noticed_and_a_half_typed_one_is_not() {
    let unusual = |base: &str, crit: &str| {
        let weapon = Weapon {
            base: base.into(),
            crit: crit.into(),
            ..Weapon::default()
        };
        (weapon.unusual_base(), weapon.unusual_crit())
    };
    for text in ["", "1", "1d", "1d8", "d6", "2D6", "1d8/1d6", "1d6 +2 fire"] {
        assert!(!unusual(text, "").0, "{text}");
    }
    for text in ["banana", "dagger", "-5d0", "1d0", "0d6"] {
        assert!(unusual(text, "").0, "{text}");
    }
    for text in ["", "1", "19-", "19–20/×2", "18-20/x2", "x3", "×3/×4", "20"] {
        assert!(!unusual("", text).1, "{text}");
    }
    for text in ["often", "25-30/x0", "×0"] {
        assert!(unusual("", text).1, "{text}");
    }
}

#[test]
fn haste_adds_one_to_every_roll_and_does_not_add_to_an_extra_attack() {
    let (mut sheet, _) = armed();
    sheet.combat.haste = true;
    let sequence = sheet.sequence();
    assert_eq!(bonuses(&sequence), [11, 11, 6]);
    assert_eq!(sequence.rows[1].role(sequence.haste), "Haste");
    assert_eq!(sequence.follow_up.math.as_ref().unwrap().bonus(), 11);
    // The spell also gives a dodge bonus of +1 to AC.
    assert_eq!(sequence.dodge, 1);
    sheet.combat.extra = true;
    assert_eq!(sheet.sequence().rows, sequence.rows);
    sheet.combat.haste = false;
    let sequence = sheet.sequence();
    assert_eq!(bonuses(&sequence), [10, 10, 5]);
    assert_eq!(sequence.rows[1].role(sequence.haste), "Extra attack");
    // A single attack has the bonus and no more rolls.
    sheet.combat.haste = true;
    sheet.choose_routine(Routine::Single);
    assert_eq!(bonuses(&sheet.sequence()), [11]);
}

#[test]
fn a_monk_has_the_base_attack_of_the_class_outside_a_flurry() {
    let (mut sheet, _) = armed();
    sheet.weapons[0].1.set_family(Family::Monk);
    sheet.who.strength = 0;
    sheet.who.flurry = Flurry::Original;
    assert_eq!(sheet.who.flurry_level(), 1);
    sheet.who.monk_level = 8;
    sheet.who.other_bab = 1;
    // Three quarters of 8, and 1: a full attack at +7/+2. The flurry has the full level.
    assert_eq!(bonuses(&sheet.sequence()), [7, 2]);
    sheet.choose_routine(Routine::Original);
    assert_eq!(bonuses(&sheet.sequence()), [7, 7, 2, 2]);
    sheet.who.flurry = Flurry::Unchained;
    sheet.choose_routine(Routine::Full);
    assert_eq!(bonuses(&sheet.sequence()), [9, 4]);
    sheet.who.flurry = Flurry::None;
    assert_eq!(bonuses(&sheet.sequence()), [6, 1]);
}

#[test]
fn a_flurry_routine_does_not_change_the_class_of_the_character() {
    let (mut sheet, _) = armed();
    sheet.who.bab = 11;
    sheet.who.strength = 0;
    let before = (sheet.who.clone(), bonuses(&sheet.sequence()));
    for routine in [Routine::Original, Routine::Unchained] {
        sheet.choose_routine(routine);
        assert_ne!(sheet.flurry(), Flurry::None);
        assert_eq!(sheet.sequence_bab(), 1);
        sheet.choose_routine(Routine::Full);
        assert_eq!((sheet.who.clone(), bonuses(&sheet.sequence())), before);
    }
    assert_eq!(before.1, [11, 6, 1]);
}

#[test]
fn a_weapon_that_becomes_a_natural_attack_leaves_the_hands() {
    let (mut sheet, axe) = armed();
    sheet.who.off = Some(axe);
    sheet.combat.natural = true;
    let id = sheet.save_weapon(Some(axe), natural("Claw", false, 1));
    assert_eq!((id, sheet.who.primary, sheet.who.off), (axe, None, None));
    let rolls = sheet.sequence().rows;
    assert_eq!(rolls.iter().filter(|r| r.weapon == Some(axe)).count(), 1);
    let sword = sheet.save_weapon(None, weapon("Sword", Family::Ordinary));
    sheet.who.primary = Some(sword);
    sheet.save_weapon(Some(axe), natural("Bite", false, 1));
    assert_eq!(sheet.who.primary, Some(sword));
}

#[test]
fn natural_attacks_without_a_weapon_attack_are_primary() {
    let (mut sheet, axe) = armed();
    let mut claws = natural("Claw", false, 2);
    claws.natural.as_mut().unwrap().with_weapon = 1;
    let claw = sheet.add_weapon(claws);
    sheet.combat.natural = true;
    let own = |sheet: &Worksheet| {
        let sequence = sheet.sequence();
        let claws = (sequence.rows.iter()).filter(|r| matches!(r.source, Source::Natural(..)));
        claws
            .map(|r| {
                let math = r.math.as_ref().unwrap();
                (r.secondary, math.bonus(), math.damage_text())
            })
            .collect::<Vec<_>>()
    };
    let source = Source::Natural(claw, 0);
    let half = damage(math(&sheet.sequence(), source), "Half Strength");
    assert!(half.is_some());
    assert_eq!(own(&sheet).len(), 1);
    // An empty hand: each claw has the full bonus and Strength, whatever the grip is.
    sheet.who.primary = None;
    let bonus = sheet.who.bab + sheet.who.strength;
    for grip in [Grip::One, Grip::Two, Grip::Pair] {
        sheet.set_grip(grip);
        let claws = own(&sheet);
        assert_eq!(claws.len(), 2);
        assert!(claws.iter().all(|c| !c.0 && c.1 == bonus));
        let full = damage(math(&sheet.sequence(), source), "Strength");
        assert_eq!(full, Some(sheet.who.strength));
    }
    // A weapon in the off hand alone is a weapon attack too.
    sheet.who.off = Some(axe);
    assert!(own(&sheet).iter().all(|c| c.0));
}

#[test]
fn a_weapon_in_hand_takes_the_place_of_natural_attacks() {
    let (mut sheet, axe) = armed();
    let mut claws = natural("Claw", false, 2);
    claws.natural.as_mut().unwrap().with_weapon = 1;
    let claw = sheet.add_weapon(claws);
    let tail = sheet.add_weapon(natural("Tail slap", true, 1));
    sheet.who.multiattack = true;
    // The turn does not use them until the reader says so.
    assert_eq!(bonuses(&sheet.sequence()), [10, 5]);
    sheet.combat.natural = true;
    let sequence = sheet.sequence();
    assert_eq!(bonuses(&sequence), [10, 5, 8, 8]);
    assert!(sequence.rows[2].secondary && sequence.rows[3].secondary);
    assert_eq!(sequence.follow_up.weapon, Some(axe));
    sheet.choose_routine(Routine::Natural);
    let sequence = sheet.sequence();
    assert_eq!(bonuses(&sequence), [10, 10, 8]);
    assert_eq!(sequence.rows[2].weapon, Some(tail));
    assert_eq!(sequence.follow_up.weapon, Some(claw));

    // With an empty hand, a single attack is a natural one. A full attack still needs a weapon.
    sheet.who.primary = None;
    sheet.combat.natural = false;
    sheet.choose_routine(Routine::Single);
    assert_eq!(bonuses(&sheet.sequence()), [10]);
    sheet.choose_routine(Routine::Full);
    let sequence = sheet.sequence();
    assert!(sequence.rows.iter().all(|row| row.math.is_none()));
    assert_eq!(sequence.follow_up.math.unwrap().bonus(), 10);

    // The preview of a natural attack is its own roll, whatever the routine.
    let mut draft = natural("Tail slap", true, 1);
    draft.enhancement = 1;
    assert_eq!(sheet.preview(&draft, Some(tail)).bonus(), 9);
    assert_eq!(
        sheet
            .preview(&weapon("Club", Family::Ordinary), None)
            .bonus(),
        10
    );
}

#[test]
fn a_change_to_all_rolls_reaches_every_hand_and_the_single_attack() {
    let (mut sheet, axe) = armed();
    sheet.set_grip(Grip::Pair);
    sheet.who.off = Some(axe);
    sheet.add_weapon(natural("Bite", false, 1));
    sheet.combat.natural = true;
    let before = sheet.sequence();
    sheet.modifiers.push((
        1,
        Modifier {
            scope: Scope::All,
            name: "Bless".into(),
            attack: 1,
            damage: 0,
            extra: ExtraDamage::default(),
        },
    ));
    let after = sheet.sequence();
    let raised: Vec<i32> = bonuses(&before).iter().map(|bonus| bonus + 1).collect();
    assert_eq!(bonuses(&after), raised);
    let single = |sequence: &Sequence| sequence.follow_up.math.as_ref().unwrap().bonus();
    assert_eq!(single(&after), single(&before) + 1);
}

#[test]
fn only_a_choice_of_the_reader_marks_a_roll_as_changed() {
    let (mut sheet, axe) = armed();
    let second = Source::Primary(1);
    let club = sheet.add_weapon(weapon("Club", Family::Ordinary));
    assert!(!sheet.is_changed(second));
    sheet.roles_mut().pick(second, Some(club));
    assert!(sheet.is_changed(second) && !sheet.is_changed(Source::Primary(0)));
    sheet.roles_mut().pick(second, None);
    assert!(!sheet.is_changed(second));
    // To throw and then not to throw is no change.
    sheet.set_use(second, axe, Use::Thrown);
    assert!(sheet.is_changed(second));
    sheet.set_use(second, axe, Use::Melee);
    assert!(!sheet.is_changed(second));

    sheet.set_use(second, axe, Use::Thrown);
    for scope in [Scope::Roll(Routine::Full, second), Scope::All] {
        let id = sheet.id();
        sheet.modifiers.push((
            id,
            Modifier {
                scope,
                name: String::new(),
                attack: 2,
                damage: 0,
                extra: ExtraDamage::default(),
            },
        ));
    }
    sheet.undo_roll(second);
    assert!(!sheet.is_changed(second));
    // The change to all rolls stays.
    assert_eq!(bonuses(&sheet.sequence()), [12, 7]);
}

#[test]
fn undo_stands_until_the_next_change() {
    let (mut sheet, _) = armed();
    sheet.combat.power = true;
    assert!(sheet.has_turn());
    let roster = |sheet: &Worksheet| Roster {
        current: sheet.clone(),
        others: Vec::new(),
    };
    let before = roster(&sheet);
    sheet.clear_turn();
    assert!(!sheet.has_turn());
    let undo = Undo::new("Turn cleared.".into(), before, roster(&sheet));
    assert!(undo.stands(&sheet, &[]));
    assert!(undo.before.current.combat.power);
    sheet.who.strength += 1;
    assert!(!undo.stands(&sheet, &[]));
}

#[test]
fn a_size_has_its_modifier_and_a_character_starts_medium() {
    let (mut sheet, _) = armed();
    assert_eq!(sheet.who.size, Size::Medium);
    let sizes: Vec<i32> = Size::ALL.iter().map(|size| size.attack()).collect();
    assert_eq!(sizes, [8, 4, 2, 1, 0, -1, -2, -4, -8]);
    sheet.who.size = Size::Small;
    assert_eq!(bonuses(&sheet.sequence()), [11, 6]);
}

#[test]
fn an_option_says_what_it_does_to_the_rolls_on_screen() {
    let (mut sheet, axe) = armed();
    let effect = |sheet: &Worksheet, feat| sheet.effect(feat);
    assert_eq!(effect(&sheet, Feat::Power), "−2 to hit, +4 damage");
    assert_eq!(effect(&sheet, Feat::Expertise), "−2 to hit, +2 AC");
    sheet.set_grip(Grip::Two);
    assert_eq!(effect(&sheet, Feat::Power), "−2 to hit, +6 damage");
    sheet.set_grip(Grip::Pair);
    sheet.who.off = Some(axe);
    assert_eq!(
        effect(&sheet, Feat::Power),
        "−2 to hit, +4 damage; off hand +2"
    );
    let blocked = |sheet: &Worksheet, feat| sheet.blocked(feat, &sheet.sequence());
    assert_eq!(blocked(&sheet, Feat::Power), None);
    assert_eq!(blocked(&sheet, Feat::Rapid), Some("Needs a ranged weapon"));
    sheet.who.bab = 0;
    assert_eq!(blocked(&sheet, Feat::Power), Some("Needs base attack +1"));
}

#[test]
fn the_turn_loses_what_the_character_no_longer_has() {
    let (mut sheet, _) = armed();
    assert_eq!(sheet.routines(), [Routine::Full, Routine::Single]);
    sheet.who.has.power = true;
    sheet.who.flurry = Flurry::Original;
    sheet.combat.power = true;
    sheet.choose_routine(Routine::Original);
    sheet.settle();
    assert!(sheet.combat.power && sheet.routine == Routine::Original);
    // Another kind of monk keeps the flurry.
    sheet.who.flurry = Flurry::Unchained;
    sheet.settle();
    assert_eq!(sheet.routine, Routine::Unchained);
    sheet.who.flurry = Flurry::None;
    sheet.who.has.power = false;
    sheet.settle();
    assert_eq!(sheet.routine, Routine::Full);
    assert_eq!(sheet.combat, Combat::default());
}

#[test]
fn clear_turn_takes_the_changes_of_single_rolls_and_one_undo_brings_them_back() {
    let (mut sheet, axe) = armed();
    let club = sheet.add_weapon(weapon("Club", Family::Ordinary));
    let plain = sheet.clone();
    let change = |scope| Modifier {
        scope,
        name: String::new(),
        attack: 2,
        damage: 0,
        extra: ExtraDamage::default(),
    };
    let source = Source::Primary(0);
    let changes: [&dyn Fn(&mut Worksheet); 3] = [
        &|s| s.roles_mut().pick(source, Some(club)),
        &|s| s.set_use(source, axe, Use::Thrown),
        &|s| (s.modifiers).push((90, change(Scope::Roll(Routine::Full, source)))),
    ];
    for apply in changes {
        let mut sheet = plain.clone();
        apply(&mut sheet);
        assert!(sheet.is_changed(source) && sheet.has_changed_rolls() && sheet.has_turn());
        let changed = sheet.clone();
        sheet.clear_turn();
        assert!(!sheet.is_changed(source) && !sheet.has_turn());
        assert_eq!(sheet, plain);
        let roster = |current: &Worksheet| Roster {
            current: current.clone(),
            others: Vec::new(),
        };
        let undo = Undo::new("Turn cleared.".into(), roster(&changed), roster(&sheet));
        assert!(undo.stands(&sheet, &[]));
        assert_eq!(undo.before.current, changed);
    }
    // The rolls go back, and the turn stays.
    sheet.combat.haste = true;
    sheet.modifiers.push((91, change(Scope::All)));
    let turn = sheet.clone();
    for apply in changes {
        apply(&mut sheet);
    }
    sheet.undo_rolls();
    assert_eq!(sheet, turn);
}

#[test]
fn audit_manyshot_applies_flat_precision_once_per_roll() {
    let (mut sheet, _) = armed();
    sheet.who.primary = Some(sheet.add_weapon(Weapon {
        base: "1d8".into(),
        ..weapon("Bow", Family::Bow)
    }));
    sheet.combat.many = true;
    sheet.modifiers.push((
        1,
        Modifier {
            name: "Precision".into(),
            scope: Scope::All,
            attack: 1,
            damage: 4,
            extra: ExtraDamage {
                timing: Timing::Roll,
                ..ExtraDamage::default()
            },
        },
    ));
    let sequence = sheet.sequence();
    let first = math(&sequence, Source::Primary(0));
    assert_eq!(first.bonus(), 10);
    assert_eq!(
        first.damage(false),
        "2 × (1d8) +4 Precision (once per roll)"
    );
    assert_eq!(math(&sequence, Source::Primary(1)).damage_total(), "1d8+4");
    sheet.modifiers[0].1.extra.timing = Timing::Hit;
    assert_eq!(
        math(&sheet.sequence(), Source::Primary(0)).damage(false),
        "2 × (1d8+4)"
    );
}

#[test]
fn audit_hand_crossbows_use_two_light_weapon_penalties() {
    let entry = serde_json::from_str(r#"{"id":"ref/eq-weapon/hand-crossbow","title":"Hand crossbow","weapon":{"kind":"crossbow","class":"ranged","damage":[{"size":"medium","ends":["1d4"]}],"critical":[{"from":19,"multiplier":2}]}}"#).unwrap();
    let hand = Found::new(entry).unwrap().weapon(false);
    let mut sheet = Worksheet::default();
    sheet.who.bab = 1;
    sheet.who.dexterity = 3;
    sheet.who.primary = Some(sheet.add_weapon(hand.clone()));
    sheet.who.off = Some(sheet.add_weapon(hand));
    sheet.set_grip(Grip::Pair);
    sheet.who.fighting = Fighting::Basic;
    assert_eq!(bonuses(&sheet.sequence()), [2, 2]);
    sheet.weapons[1].1.handling = Handling::One;
    assert_eq!(bonuses(&sheet.sequence()), [0, 0]);
}

#[test]
fn audit_off_hand_sling_halves_only_positive_strength() {
    let (mut sheet, _) = armed();
    sheet.set_grip(Grip::Pair);
    sheet.who.off = Some(sheet.add_weapon(Weapon {
        base: "1d4".into(),
        ..weapon("Sling", Family::Sling)
    }));
    let damage = |sheet: &Worksheet| math(&sheet.sequence(), Source::Off(0)).damage_total();
    assert_eq!(damage(&sheet), "1d4+2");
    sheet.who.double_slice = true;
    assert_eq!(damage(&sheet), "1d4+4");
    sheet.who.double_slice = false;
    sheet.who.strength = -3;
    assert_eq!(damage(&sheet), format!("1d4{}", signed(-3)));
    sheet.who.strength = 4;
    sheet.weapons[1].1.scaling[Use::Projectile as usize] = Scaling::Full;
    assert_eq!(damage(&sheet), "1d4+4");
}
