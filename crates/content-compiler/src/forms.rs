//! Animal forms (#1231). Read the first printed stat block only. Rules come from
//! ref/spelldef/polymorph and ref/spell/beast-shape-{1,2}, Core Rulebook pp. 211, 247.

use crate::printed_rows::{row, stat_blocks};
use cast_iron_schema::forms::{AnimalForm, Grant};
use cast_iron_schema::stat_sets::first_stat_set_region;
use cast_iron_schema::{RuleEntry, TypedFields};

pub fn animal(entry: &RuleEntry) -> Option<AnimalForm> {
    let TypedFields::Creature(fields) = &entry.fields else {
        return None;
    };
    let size = fields.size.as_ref()?.to_ascii_lowercase();
    if fields.creature_type.as_deref() != Some("animal")
        || !matches!(size.as_str(), "tiny" | "small" | "medium" | "large")
        || fields.family_page
        || fields.subtypes.iter().any(|s| s == "swarm")
        // The Monster Codex encounters give individual mounts and companions, including a
        // fiendish rhinoceros. They are not the base forms in the bestiaries.
        || entry.id.as_str().starts_with("ref/carried/monster-codex/")
    {
        return None;
    }
    let rows = stat_blocks(first_stat_set_region(&entry.body)).concat();
    let read = |labels: &[&str]| {
        row(&rows, labels)
            .map(|r| r.value.to_ascii_lowercase())
            .unwrap_or_default()
    };
    let mut form = AnimalForm {
        id: entry.id.clone(),
        size,
        land: None,
        attacks: String::new(),
        grants: vec![],
        withheld: vec![],
        check: vec![],
    };
    movement(&mut form, &read(&["Speed"]));
    senses(&mut form, &read(&["Senses"]));
    melee(&mut form, &read(&["Melee"]));
    for labels in [
        &["Spec Att", "Special Attacks"][..],
        &["Special Qualities", "SQ"],
        &["Defensive Abilities"],
    ] {
        // A rider inside another ability (death roll, rake, etc.) does not stand alone.
        let mut depth = 0u32;
        let text = read(labels);
        for part in text.split(|c| {
            match c {
                '(' => depth += 1,
                ')' => depth = depth.saturating_sub(1),
                _ => (),
            }
            c == ',' && depth == 0
        }) {
            let name = part.split(['(', '+']).next().unwrap_or_default().trim();
            match name {
                "pounce" | "grab" | "trip" if !form.grants.iter().any(|g| g.ability == name) => {
                    special(&mut form, name, name.to_string());
                    if name != "pounce" {
                        form.check.push(format!("which attack triggers {name}"));
                    }
                }
                "" | "grab" | "trip" | "pounce" | "low-light vision" | "scent" => (),
                _ => withhold(&mut form, name),
            }
        }
    }
    qualify_flight(&mut form);
    Some(form)
}

// The Speed line (Chicken) or SQ names the restriction. With a printed fly speed,
// the corresponding Ex text limits that speed. Standalone Glide (e.g. Kakapo)
// stays withheld and never puts a creature in the Fly filter.
fn qualify_flight(form: &mut AnimalForm) {
    let Some(fly) = form.grants.iter_mut().find(|g| g.ability == "fly") else {
        return;
    };
    form.withheld.retain(|ability| {
        let limit = match ability.as_str() {
            "glide" => "end each move at least 5 ft. lower",
            "drift" => "land or perch on a solid surface by the end of each move action",
            "gliding flight" => "ascend at most 45° and end the turn on the ground",
            "weak flier" => "ascend at most 45°",
            _ => return true,
        };
        for text in fly.first.iter_mut().chain([&mut fly.second]) {
            text.push_str(" — no hovering, ");
            text.push_str(limit);
        }
        false
    });
}

fn withhold(form: &mut AnimalForm, name: &str) {
    if !form.withheld.iter().any(|n| n == name) {
        form.withheld.push(name.into());
    }
}

fn special(form: &mut AnimalForm, ability: &str, second: String) {
    form.grants.push(Grant {
        ability: ability.into(),
        first: None,
        second,
    });
}

fn feet(text: &str) -> Option<u16> {
    let (n, unit) = text.split_once(' ')?;
    unit.starts_with("ft").then(|| n.parse().ok())?
}

fn movement(form: &mut AnimalForm, speed: &str) {
    if speed.is_empty() {
        form.check.push("missing speed".into());
    }
    for part in speed
        .split([',', ';'])
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        if let Some(n) = feet(part) {
            form.land = Some(n);
            continue;
        }
        let (kind, rest) = part.split_once(' ').unwrap_or((part, ""));
        if !matches!(kind, "climb" | "swim" | "fly") {
            withhold(form, if feet(rest).is_some() { kind } else { part });
            continue;
        }
        let Some(n) = feet(rest) else {
            form.check.push(format!("{kind} speed"));
            continue;
        };
        let flight = ["clumsy", "poor", "average", "good", "perfect"];
        let rank = flight.iter().position(|m| rest.contains(m));
        if kind == "fly" && rank.is_none() {
            form.check.push("flight maneuverability".into());
        }
        let cap = |limit, best: usize| {
            let mut value = format!("{kind} {} ft.", n.min(limit));
            if kind == "fly"
                && let Some(rank) = rank
            {
                value.push_str(&format!(" ({})", flight[rank.min(best)]));
            }
            value
        };
        form.grants.push(Grant {
            ability: kind.into(),
            first: Some(cap(30, 2)),
            second: cap(60, 3),
        });
    }
}

fn senses(form: &mut AnimalForm, printed: &str) {
    if printed.is_empty() {
        form.check.push("missing senses".into());
    }
    for sense in printed
        .split(';')
        .next()
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
    {
        let (ability, text) = match sense {
            "" => continue,
            "low-light vision" | "scent" => (sense, sense.to_string()),
            _ if sense.starts_with("darkvision ") => {
                let Some(n) = feet(&sense["darkvision ".len()..]) else {
                    form.check.push("darkvision range".into());
                    continue;
                };
                ("darkvision", format!("darkvision {} ft.", n.min(60)))
            }
            "keen scent" if !printed.split(',').any(|s| s.trim() == "scent") => {
                form.check
                    .push("whether keen scent gives ordinary scent".into());
                continue;
            }
            _ => {
                withhold(form, sense);
                continue;
            }
        };
        form.grants.push(Grant {
            ability: ability.into(),
            first: Some(text.clone()),
            second: text,
        });
    }
}

// Read only the weapon, multiplicity and leading damage die. Neither the attack roll nor
// any additive damage of the printed creature belongs to the subject.
fn melee(form: &mut AnimalForm, printed: &str) {
    let mut alternatives = vec![];
    for routine in printed.split(" or ") {
        let mut attacks = vec![];
        for text in routine.split(", ").flat_map(|s| s.split(") and ")) {
            let Some((weapon, damage)) = text.split_once(" (") else {
                form.check.push("missing or unclear melee line".into());
                continue;
            };
            let name = weapon
                .split(['+', '-', '–', '−'])
                .next()
                .unwrap_or_default()
                .trim();
            let bare = name.trim_start_matches(|c: char| c.is_ascii_digit() || c == ' ');
            let damage = damage.trim_end_matches(')');
            let (dice, riders) = damage.split_once(" plus ").unwrap_or((damage, ""));
            let die = dice
                .split(['+', '-', '/', '−', '–'])
                .next()
                .unwrap_or_default();
            let number = |s: &str| s.parse::<u16>().is_ok();
            let touch = if weapon.contains("touch") {
                " touch"
            } else {
                ""
            };
            // A tongue or tentacles with only (grab) have no independent damage.
            // Keep the trigger with the II grant, never in I’s natural weapons.
            if dice == "grab" {
                special(form, "grab", format!("grab with {bare}{touch} (no damage)"));
                form.check.push(format!(
                    "whether grab with {bare} requires a separate ability under Beast Shape II"
                ));
                continue;
            }
            // Electric Eel's tail delivers Electricity (Ex) and nothing else.
            // A physical attack with additional electricity (Giant Stargazer) still
            // has its own dice and can carry other riders.
            if dice.ends_with(" electricity") {
                withhold(form, &format!("electricity ({bare}{touch})"));
                continue;
            }
            if !(die
                .split_once('d')
                .is_some_and(|(n, d)| number(n) && number(d))
                || number(die))
            {
                form.check
                    .push(format!("whether {bare} is a natural attack"));
                continue;
            }
            attacks.push(format!("{name} ({die}){touch}"));
            for effect in riders.split(" and ").filter(|s| !s.is_empty()) {
                match effect {
                    "grab" | "trip" => special(form, effect, format!("{effect} with {bare}")),
                    _ => withhold(form, effect),
                }
            }
        }
        if !attacks.is_empty() {
            alternatives.push(attacks.join(", "));
        }
    }
    form.attacks = alternatives.join(" or ");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> AnimalForm {
        AnimalForm {
            id: cast_iron_schema::EntryId::parse("ref/monster/example").unwrap(),
            size: "medium".into(),
            land: None,
            attacks: String::new(),
            grants: vec![],
            withheld: vec![],
            check: vec![],
        }
    }

    #[test]
    fn only_the_weapon_and_dice_carry_over() {
        let mut form = sample();
        melee(
            &mut form,
            "bite +6 (1d6+3 plus trip), 2 claws +6 (1d3-2 plus poison)",
        );
        assert_eq!(form.attacks, "bite (1d6), 2 claws (1d3)");
        assert_eq!(form.grants.len(), 1);
        assert_eq!(form.grants[0].first, None);
        assert_eq!(form.grants[0].second, "trip with bite");
        assert_eq!(form.withheld, ["poison"]);
    }

    #[test]
    fn flight_limits_follow_both_speed_caps_but_glide_alone_does_not_grant_flight() {
        let mut form = sample();
        movement(&mut form, "20 ft., fly 40 ft. (clumsy)");
        withhold(&mut form, "glide");
        withhold(&mut form, "gliding charge");
        qualify_flight(&mut form);
        let fly = &form.grants[0];
        let limit = "no hovering, end each move at least 5 ft. lower";
        assert_eq!(
            fly.first.as_ref().unwrap(),
            &format!("fly 30 ft. (clumsy) — {limit}")
        );
        assert_eq!(fly.second, format!("fly 40 ft. (clumsy) — {limit}"));
        assert_eq!(form.withheld, ["gliding charge"]);

        let mut form = sample();
        movement(&mut form, "30 ft., climb 10 ft.; glide");
        qualify_flight(&mut form);
        assert_eq!(form.withheld, ["glide"]);
        assert!(!form.grants.iter().any(|g| g.ability == "fly"));
    }

    #[test]
    fn only_physical_attacks_keep_their_dice_and_riders() {
        let mut form = sample();
        melee(
            &mut form,
            "bite +3 (1d6+1) and tail -2 touch (1d6 electricity)",
        );
        assert_eq!(form.attacks, "bite (1d6)");
        assert_eq!(form.withheld, ["electricity (tail touch)"]);
        assert!(form.check.is_empty());

        let mut form = sample();
        melee(&mut form, "bite +8 (1d6+3 plus 1d6 electricity and grab)");
        assert_eq!(form.attacks, "bite (1d6)");
        assert_eq!(form.grants[0].second, "grab with bite");
        assert_eq!(form.withheld, ["1d6 electricity"]);

        let mut form = sample();
        melee(&mut form, "tail +1 (special plus trip)");
        assert!(form.attacks.is_empty());
        assert!(form.grants.is_empty());
        assert!(!form.check.is_empty());
    }

    #[test]
    fn a_grab_only_attack_belongs_to_the_second_spell() {
        let mut form = sample();
        melee(&mut form, "bite +5 (2d6+4) or tongue +5 touch (grab)");
        assert_eq!(form.attacks, "bite (2d6)");
        assert_eq!(form.grants[0].first, None);
        assert_eq!(form.grants[0].second, "grab with tongue touch (no damage)");
        assert!(!form.check.is_empty());
    }

    #[test]
    fn withheld_speeds_keep_the_ability_name_without_the_distance() {
        let mut form = sample();
        movement(&mut form, "50 ft., burrow 5 ft.; nimble footing");
        assert_eq!(form.land, Some(50));
        assert_eq!(form.withheld, ["burrow", "nimble footing"]);
        assert!(form.grants.is_empty());
    }

    #[test]
    fn cap_each_benefit_at_the_lesser_of_form_and_spell() {
        let mut form = sample();
        movement(
            &mut form,
            "50 ft., climb 10 ft., fly 80 ft. (good), burrow 5 ft.",
        );
        senses(&mut form, "darkvision 30 ft., scent; perception +12");
        assert_eq!(form.land, Some(50));
        assert_eq!(form.withheld, ["burrow"]);
        assert_eq!(form.grants[0].second, "climb 10 ft.");
        assert_eq!(
            form.grants[1].first.as_deref(),
            Some("fly 30 ft. (average)")
        );
        assert_eq!(form.grants[1].second, "fly 60 ft. (good)");
        assert_eq!(form.grants[2].second, "darkvision 30 ft.");
        assert_eq!(form.grants[3].first.as_deref(), Some("scent"));
    }
}
