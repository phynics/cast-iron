//! Apply deltas to printed totals, preserving the rest of each line. A rule
//! that cannot be reconciled with the printed numbers leaves a manual check.
use super::{Projection, Stats, modifier};

fn number(s: &str) -> Option<(i32, &str)> {
    let digits = s.strip_prefix(['+', '-']).unwrap_or(s);
    let n = digits.bytes().take_while(u8::is_ascii_digit).count();
    let (num, rest) = s.split_at(s.len() - digits.len() + n);
    Some((num.parse().ok()?, rest))
}

fn bonus(n: i32) -> String {
    if n == 0 {
        String::new()
    } else {
        format!("{n:+}")
    }
}

/// CMB and CMD also print conditional totals such as 11 (15 vs. trip).
pub(super) fn totals(line: &str, delta: i32, signed: bool) -> Option<String> {
    let (n, rest) = number(line)?;
    let show = |n: i32| {
        if signed {
            format!("{:+}", n + delta)
        } else {
            (n + delta).to_string()
        }
    };
    let mut out = show(n);
    if let Some((left, paren)) = rest.split_once('(')
        && let Some((n, end)) = number(paren)
    {
        out.push_str(&format!("{left}({}{end}", show(n)));
    } else {
        out.push_str(rest);
    }
    Some(out)
}

fn hp(line: &str, delta: i32) -> Option<String> {
    let (n, rest) = number(line)?;
    let (lead, dice) = rest.split_once('(')?;
    let (die, end) = dice.split_once(')')?;
    let (count, sides) = die.split_once('d')?;
    let (sides, extra) = number(sides)?;
    let old = if extra.is_empty() {
        0
    } else {
        extra.parse().ok()?
    };
    Some(format!(
        "{}{lead}({count}d{sides}{}){end}",
        n + delta,
        bonus(old + delta)
    ))
}

fn damage_mod(strength: i32, halves: i32) -> i32 {
    if strength < 0 {
        strength
    } else {
        strength * halves / 2
    }
}

struct Strength {
    old: i32,
    new: i32,
    finesse: Option<i32>,
}

impl Strength {
    fn hit(&self) -> i32 {
        self.finesse.map_or(self.new - self.old, |dex| {
            self.new.max(dex) - self.old.max(dex)
        })
    }

    // Natural Attacks, Bestiary pp. 301–302. Do not infer a weapon's
    // handedness or its enhancement from an attack total.
    fn attack(&self, text: &str, sole: bool, ranged: bool, powerful: bool) -> Option<String> {
        let (prefix, damage) = text.split_once(" (")?;
        let prefix = prefix.strip_suffix(" melee").unwrap_or(prefix);
        let (weapon, attack) = prefix.rsplit_once(' ')?;
        let name = weapon.trim_start_matches(|c: char| c.is_ascii_digit() || c == ' ');
        let halves = match name {
            "bite" if powerful => 4,
            "rock" if ranged => 3,
            "dart" | "javelins" if ranged => 2,
            _ if ranged => return None,
            "greatsword" | "greataxe" | "greatclub" | "morningstar" => 3,
            "flails" => 2,
            "hooves" | "hoof" => 1, // Docile horse and pony
            "tail slap" | "tentacles" | "foreclaws" | "wings" | "pincers" if !sole => 1,
            "bite" | "claw" | "claws" | "talons" | "talon" | "gore" | "slam" | "slams"
            | "sting" | "tail" | "arms" | "dagger" => {
                if sole && name != "dagger" {
                    3
                } else {
                    2
                }
            }
            _ => return None,
        };
        let mut rolls = vec![];
        for roll in attack.split('/') {
            let (n, end) = number(roll)?;
            if !end.is_empty() {
                return None;
            }
            let delta = if ranged { 0 } else { self.hit() };
            rolls.push(format!("{:+}", n + delta));
        }
        let roll = rolls.join("/");
        let (dice, rest) = damage.split_at(
            damage
                .bytes()
                .take_while(|c| c.is_ascii_digit() || *c == b'd')
                .count(),
        );
        if !dice.contains('d') {
            return None;
        }
        let (printed, end) = if rest.starts_with(['+', '-']) {
            number(rest)?
        } else {
            (0, rest)
        };
        if printed != damage_mod(self.old, halves) {
            return None;
        }
        Some(format!(
            "{weapon} {roll} ({dice}{}{end}",
            bonus(damage_mod(self.new, halves))
        ))
    }

    fn routine(&self, line: &str, ranged: bool, powerful: bool) -> Option<String> {
        let sole = !line.contains("), ")
            && !line.contains(") and ")
            && !line.contains(") or ")
            && !line.starts_with(|c: char| c.is_ascii_digit());
        let mut out = String::new();
        let mut rest = line;
        while !rest.is_empty() {
            let end = rest.find(')')? + 1;
            out.push_str(&self.attack(&rest[..end], sole, ranged, powerful)?);
            rest = &rest[end..];
            if !rest.is_empty() {
                let sep = [", ", " and ", " or "]
                    .into_iter()
                    .find(|s| rest.starts_with(s))?;
                out.push_str(sep);
                rest = &rest[sep.len()..];
            }
        }
        Some(out)
    }
}

impl Stats {
    /// Bestiary p. 16 prints the soldier and gives changes for two listed
    /// variants. Construct the variant first so filters and all later bonuses
    /// use the same CR, abilities and attacks. Refuse an unfamiliar routine.
    pub fn variant(&self, label: &str) -> Option<Self> {
        let drone = match label.trim_end_matches('*').to_ascii_lowercase().as_str() {
            "ant, giant (worker)" => false,
            "ant, giant (drone)" => true,
            _ => return Some(self.clone()),
        };
        let mut base = Projection {
            stats: self.clone(),
            checks: vec![],
        };
        let cr = self.get("CR").parse::<i32>().ok()?;
        let melee = self.get("Melee");
        let (bite, sting) = melee.split_once(" plus grab), sting ")?;
        if !bite.starts_with("bite ") || !sting.ends_with(" plus poison)") {
            return None;
        }
        if !drone {
            // Loss of grab removes its +4 grapple bonus. A lone primary bite
            // uses 1.5 × Strength rather than the soldier's 1 × Strength.
            let cmb = self.get("CMB").split_once(" (")?.0;
            let (lead, damage) = bite.rsplit_once('+')?;
            let strength = modifier(self.score("Str")?);
            if damage.parse::<i32>().ok()? != strength {
                return None;
            }
            base.set("CR", (cr - 1).to_string());
            base.set(
                "Melee",
                format!("{lead}{})", bonus(damage_mod(strength, 3))),
            );
            base.set("CMB", cmb);
            return Some(base.stats);
        }

        // Advanced rebuild (Bestiary p. 294). Its +4 Str and Con use the same
        // deltas as Augment but are part of the variant, not enhancement bonuses.
        if self.score("Int").is_some()
            || self.score("Dex")? != 10
            || self.get("AC modifiers") != "+5 natural"
        {
            return None;
        }
        base.str_con(self, [0, 0]);
        if !base.checks.is_empty() {
            return None;
        }
        let mut scores = base.stats.get("Ability scores").to_string();
        for key in ["Dex", "Wis", "Cha"] {
            let old = self.score(key)?;
            scores = scores.replace(&format!("{key} {old}"), &format!("{key} {}", old + 4));
        }
        base.set("Ability scores", scores);
        base.set("CR", (cr + 1).to_string());
        base.add("Speed", "fly 30 ft. (average)");
        base.set("AC modifiers", "+2 Dex, +7 natural");
        for key in ["Initiative", "Ref", "Will", "Perception"] {
            base.set(key, totals(self.get(key), 2, true)?);
        }
        for (key, delta) in [
            ("Armor class", 4),
            ("Touch", 2),
            ("Flat-footed", 2),
            ("CMD", 4),
        ] {
            base.set(key, totals(self.get(key), delta, false)?);
        }
        let mut skills = base.stats.get("Skills").to_string();
        for key in ["Perception", "Survival"] {
            let (before, rest) = skills.split_once(&format!("{key} "))?;
            skills = format!("{before}{key} {}", totals(rest, 2, true)?);
        }
        base.set("Skills", skills);
        Some(base.stats)
    }
}

impl Projection {
    pub(super) fn augment(&mut self, p: &Stats, existing: [i32; 2]) {
        self.str_con(p, existing);
        if p.ability_dc
            || !p.get("Special attacks").is_empty()
            || p.has("poison")
            || p.has("disease")
            || ["Melee", "Ranged"]
                .iter()
                .any(|key| p.get(key).contains(" plus "))
        {
            self.check("Special attacks and save DCs stay as printed. Check Strength and Constitution effects, including extra attacks, damage and poison.");
        }
    }

    fn str_con(&mut self, p: &Stats, existing: [i32; 2]) {
        let mut scores = p.get("Ability scores").to_owned();
        for (name, enhancement) in ["Str", "Con"].into_iter().zip(existing) {
            let Some(score) = p.score(name) else {
                self.check(&format!(
                    "No numeric {name} score. Its dependent values stay as printed."
                ));
                continue;
            };
            let now = score + (4 - enhancement.clamp(0, 4));
            if score == now {
                self.check(&format!(
                    "{name} already has an equal or larger enhancement bonus."
                ));
                continue;
            }
            scores = scores.replace(&format!("{name} {score}"), &format!("{name} {now}"));
            let delta = modifier(now) - modifier(score);
            if delta == 0 {
                continue;
            }
            if name == "Con" {
                if let Some(changed) = p.hd().and_then(|hd| hp(p.get("hp"), hd * delta)) {
                    self.set("hp", changed);
                } else {
                    self.check("Check hit points and Hit Dice by hand.");
                }
                self.adjust(p, "Fort", delta, true);
            } else {
                let finesse = p.get("Feats").contains("Weapon Finesse");
                let str_mod = Strength {
                    old: modifier(score),
                    new: modifier(now),
                    finesse: finesse.then(|| p.score("Dex").map(modifier)).flatten(),
                };
                if !matches!(
                    p.get("Size").to_ascii_lowercase().as_str(),
                    "tiny" | "diminutive" | "fine"
                ) && !p.get("Feats").contains("Agile Maneuvers")
                {
                    self.adjust(p, "CMB", delta, true);
                }
                self.adjust(p, "CMD", delta, false);
                self.skills(p, delta);
                let melee = p.get("Melee");
                if !melee.is_empty() {
                    let powerful = p.get("Special qualities").contains("powerful bite");
                    if let Some(changed) = str_mod.routine(melee, false, powerful) {
                        self.set("Melee", changed);
                    } else {
                        self.check(&format!("Melee stays as printed. Check weapon use, attack bonuses and damage with Str {:+} (was {:+}).",str_mod.new,str_mod.old));
                    }
                }
                let ranged = p.get("Ranged");
                if !ranged.is_empty() {
                    if let Some(changed) = str_mod.routine(ranged, true, false) {
                        self.set("Ranged", changed);
                    } else {
                        self.check("Check Strength damage on thrown weapons and bow limits. Ranged stays as printed.");
                    }
                }
            }
        }
        if !scores.is_empty() {
            self.set("Ability scores", scores);
        }
    }

    fn adjust(&mut self, p: &Stats, key: &str, delta: i32, signed: bool) {
        if let Some(v) = totals(p.get(key), delta, signed) {
            self.set(key, v);
        } else {
            self.check(&format!("Check {key} by hand."));
        }
    }

    fn skills(&mut self, p: &Stats, delta: i32) {
        let racial = p.get("Racial modifiers").to_ascii_lowercase();
        let mut skills = p.get("Skills").to_string();
        for skill in ["Climb", "Swim", "Intimidate"] {
            if skill == "Intimidate" && !p.get("Feats").contains("Intimidating Prowess") {
                continue;
            }
            let Some((before, after)) = skills.split_once(&format!("{skill} ")) else {
                continue;
            };
            if racial.contains("dex") && racial.contains(&skill.to_ascii_lowercase()) {
                continue;
            }
            let Some((value, rest)) = number(after) else {
                self.check("Check Climb and Swim bonuses by hand.");
                continue;
            };
            // Some animals use Dexterity even where the substitution is
            // unstated. A movement bonus plus Dex alone is ambiguous.
            if p.has(&skill.to_ascii_lowercase())
                && p.score("Dex").is_some_and(|d| {
                    modifier(d) + 8 == value && p.score("Str").map(modifier) != Some(modifier(d))
                })
            {
                self.check(&format!("Check whether {skill} uses Dexterity. Its printed bonus equals Dex + 8 and stays unchanged."));
                continue;
            }
            skills = format!("{before}{skill} {:+}{rest}", value + delta);
        }
        if !skills.is_empty() {
            self.set("Skills", skills);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::summon::Choice;

    fn apply(scores: &str, existing: [i32; 2]) -> Projection {
        let p = Stats {
            title: "Dog".into(),
            anchor: None,
            ability_dc: false,
            lines: [
                ("Ability scores", scores),
                ("hp", "6 (1d8+2)"),
                ("Fort", "+4"),
                ("CMB", "+0"),
                ("CMD", "11 (15 vs. trip)"),
                ("Melee", "bite +2 (1d4+1)"),
                ("Skills", "Climb +9, Perception +1, Swim +9"),
            ]
            .into_iter()
            .map(|(k, v)| (k.into(), v.into()))
            .collect(),
        };
        Projection::new(
            &p,
            Choice {
                augment: true,
                template: None,
            },
            existing,
        )
    }
    #[test]
    fn worker_precedes_augmentation_and_template() {
        let mut p = apply("Str 14, Dex 10, Con 17", [4, 4]).stats;
        p.lines
            .extend([("CR".into(), "2".into()), ("Type".into(), "vermin".into())]);
        for (key, value) in &mut p.lines {
            if key == "Melee" {
                *value = "bite +3 (1d6+2 plus grab), sting +3 (1d4+2 plus poison)".into();
            }
            if key == "CMB" {
                *value = "+3 (+7 grapple)".into();
            }
        }
        let worker = p.variant("Ant, giant (worker)*").unwrap();
        assert_eq!(worker.get("CR"), "1");
        assert_eq!(worker.get("Melee"), "bite +3 (1d6+3)");
        assert_eq!(worker.get("CMB"), "+3");
        let result = Projection::new(
            &worker,
            Choice {
                augment: true,
                template: Some(crate::summon::Template::Celestial),
            },
            [0, 0],
        );
        assert_eq!(result.stats.get("SR"), "6");
        assert_eq!(result.stats.get("Melee"), "bite +5 (1d6+6)");
        assert!(p.has("grab"));
    }

    #[test]
    fn alert_for_effects_outside_the_special_attacks_row() {
        let mut p = apply("Str 13, Dex 13, Con 15", [4, 4]).stats;
        for effect in ["stun", "allergic reaction", "other effect"] {
            p.lines.iter_mut().find(|(k, _)| k == "Melee").unwrap().1 =
                format!("bite +2 (1d4+1 plus {effect})");
            let result = Projection::new(
                &p,
                Choice {
                    augment: true,
                    template: None,
                },
                [0, 0],
            );
            assert!(result.checks.iter().any(|s| s.contains("save DCs")));
        }
    }

    #[test]
    fn dog_and_non_stacking() {
        let scores = "Str 13, Dex 13, Con 15";
        let dog = apply(scores, [0, 0]).stats;
        assert_eq!(dog.get("Ability scores"), "Str 17, Dex 13, Con 19");
        assert_eq!(dog.get("hp"), "8 (1d8+4)");
        assert_eq!(dog.get("Fort"), "+6");
        assert_eq!(dog.get("CMB"), "+2");
        assert_eq!(dog.get("CMD"), "13 (17 vs. trip)");
        assert_eq!(dog.get("Melee"), "bite +4 (1d4+4)");
        assert_eq!(dog.get("Skills"), "Climb +11, Perception +1, Swim +11");
        let dog = apply(scores, [2, 6]).stats;
        assert_eq!(dog.get("Ability scores"), "Str 15, Dex 13, Con 15");
        assert_eq!(dog.get("hp"), "6 (1d8+2)");
        assert_eq!(
            apply("Str -, Dex 12, Con -", [0, 0])
                .stats
                .get("Ability scores"),
            "Str -, Dex 12, Con -"
        );
    }
    #[test]
    fn secondary_finesse_and_unverified_damage() {
        let croc = Strength {
            old: 4,
            new: 6,
            finesse: None,
        };
        assert_eq!(
            croc.routine(
                "bite +5 (1d8+4 plus grab) and tail slap +0 (1d12+2)",
                false,
                false
            )
            .unwrap(),
            "bite +7 (1d8+6 plus grab) and tail slap +2 (1d12+3)"
        );
        assert!(croc.routine("bite +5 (1d8+8)", false, false).is_none());
        assert_eq!(
            croc.routine("rock +12 (2d6+6)", true, false).unwrap(),
            "rock +12 (2d6+9)"
        );
        assert_eq!(
            croc.routine("bite +8 (1d8+8)", false, true).unwrap(),
            "bite +10 (1d8+12)"
        );
        let eagle = Strength {
            old: 0,
            new: 2,
            finesse: Some(2),
        };
        assert_eq!(
            eagle
                .routine("2 talons +3 (1d4), bite +3 (1d4)", false, false)
                .unwrap(),
            "2 talons +3 (1d4+2), bite +3 (1d4+2)"
        );
    }
}
