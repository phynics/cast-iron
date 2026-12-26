//! Rebuild rules from the linked templates. The feat controls access, never
//! an inferred character alignment or a previously visited feat page.
use super::{Projection, Spell, Stats, augment::totals, modifier};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Template {
    Celestial,
    Fiendish,
    Entropic,
    Resolute,
    Counterpoised,
    Aerial,
    Aqueous,
    Chthonic,
    Dark,
    Fiery,
    Primordial,
}
use Template::*;

pub(crate) const MONSTER: &str = "ref/feat/versatile-summon-monster";
pub(crate) const NATURE: &str = "ref/feat/versatile-summon-natures-ally";
pub(crate) const NEUTRAL: &str = "ref/feat/summon-neutral-monster";
pub(crate) const AUGMENT: &str = "ref/feat/augment-summoning";

impl Template {
    pub const ALL: [Self; 11] = [
        Celestial,
        Fiendish,
        Aerial,
        Aqueous,
        Chthonic,
        Dark,
        Fiery,
        Primordial,
        Counterpoised,
        Entropic,
        Resolute,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Celestial => "Celestial",
            Fiendish => "Fiendish",
            Entropic => "Entropic",
            Resolute => "Resolute",
            Counterpoised => "Counterpoised",
            Aerial => "Aerial",
            Aqueous => "Aqueous",
            Chthonic => "Chthonic",
            Dark => "Dark",
            Fiery => "Fiery",
            Primordial => "Primordial",
        }
    }
    pub fn id(self) -> String {
        format!("ref/template/{}", self.name().to_ascii_lowercase())
    }
    pub fn source(self, nature: bool) -> &'static str {
        match self {
            Celestial | Fiendish => "ref/spell/summon-monster-1",
            Entropic | Resolute => "", // Bestiary 2 note in the spell
            Counterpoised => NEUTRAL,
            _ if nature => NATURE,
            _ => MONSTER,
        }
    }
    pub fn hint(self) -> &'static str {
        match self {
            Celestial => "Smite evil, resist acid, cold and electricity",
            Fiendish => "Smite good, resist cold and fire",
            Entropic => "Smite law, resist acid and fire",
            Resolute => "Smite chaos, resist acid, cold and fire",
            Counterpoised => "Smite bias, resist cold, electricity and fire, +2 Will",
            Aerial => "Fly, resist electricity, deal electricity damage",
            Aqueous => "Swim, resist cold, deal cold damage",
            Chthonic => "Burrow, resist acid, deal acid damage",
            Dark => "Low-light vision, resist cold and electricity, spell resistance",
            Fiery => "Fire immunity, cold vulnerability, fire damage",
            Primordial => "Faster movement, larger damage dice, spell-like abilities",
        }
    }
    pub fn offered(self, spell: Spell, marked: bool) -> bool {
        if spell.nature {
            matches!(self, Aerial | Aqueous | Chthonic | Fiery | Primordial)
        } else {
            marked
        }
    }
    pub fn blocked(
        self,
        spell: Spell,
        marked: bool,
        subtype: &str,
        s: &Stats,
    ) -> Option<&'static str> {
        if !self.offered(spell, marked) {
            return Some("The spell does not mark this row with *.");
        }
        let kind = s.kind();
        if spell.nature && !matches!(kind.as_str(), "animal" | "humanoid" | "vermin") {
            return Some(
                "Versatile Summon Nature’s Ally covers only animals, humanoids and vermin.",
            );
        }
        if matches!(self, Aerial | Aqueous | Chthonic | Dark | Fiery) {
            if kind.is_empty() || kind == "outsider" {
                return Some("Requires a known non-outsider type.");
            }
            let sub = format!("{} {}", s.get("Type"), s.get("Subtype")).to_ascii_lowercase();
            let excluded =
                |word: &str| matches!(word, "air" | "cold" | "earth" | "fire" | "water" | "varies");
            let words = |c: char| !c.is_ascii_alphabetic();
            if subtype
                .to_ascii_lowercase()
                .split(words)
                .any(|word| excluded(word) && !sub.split(words).any(|w| w == word))
            {
                return Some(
                    "The spell lists an excluded subtype absent from the stat block. Check with your GM.",
                );
            }
            if sub.split(words).any(excluded) {
                return Some("Check subtype. Air, cold, earth, fire and water are excluded.");
            }
            if self == Fiery && (s.has("swim") || s.get("Speed").is_empty()) {
                return Some("Requires a creature without a swim speed.");
            }
        }
        None
    }
}

impl Projection {
    pub(super) fn apply(&mut self, t: Template) {
        let Some(hd) = self.stats.hd() else {
            self.check("Hit Dice unclear. Apply the linked template by hand.");
            return;
        };
        let tier = usize::from(hd >= 5) + usize::from(hd >= 11);
        let cr = self
            .stats
            .get("CR")
            .parse::<i32>()
            .ok()
            .map(|n| n + i32::from(hd >= 5));
        if let Some(n) = cr {
            self.set("CR", n.to_string());
        } else if tier > 0 {
            self.check("Add 1 to the printed challenge rating for 5 or more Hit Dice.");
        }
        if t != Primordial {
            let senses = self.stats.get("Senses").to_ascii_lowercase();
            if !senses.contains("darkvision") {
                self.add("Senses", "darkvision 60 ft.");
            } else if !senses.contains("darkvision 60 ft.") {
                self.check("Compare the printed darkvision with the template’s 60 ft.");
            }
            if t == Dark && !senses.contains("low-light") {
                self.add("Senses", "low-light vision");
            }
        }
        let (resist, dr, smite) = match t {
            Celestial => ("acid, cold, electricity", "evil", "evil"),
            Fiendish => ("cold, fire", "good", "good"),
            Resolute => ("acid, cold, fire", "chaotic", "chaos"),
            Entropic => ("acid, fire", "lawful", "law"),
            Counterpoised => ("cold, electricity, fire", "adamantine", "bias"),
            Dark => ("cold, electricity", "magic", ""),
            Primordial => ("", "cold iron", ""),
            Aerial => ("electricity", "-", ""),
            Aqueous => ("cold", "-", ""),
            Chthonic => ("acid", "-", ""),
            Fiery => ("", "-", ""),
        };
        if tier > 0 {
            let amount = if dr == "-" { [0, 3, 5] } else { [0, 5, 10] };
            self.add("DR", &format!("{}/{dr}", amount[tier]));
        }
        if !resist.is_empty() {
            let value = if dr == "-" { [10, 15, 20] } else { [5, 10, 15] };
            self.add("Resist", &format!("{resist} {} each", value[tier]));
        }
        if dr != "-" {
            let sr = if t == Primordial { 6 } else { 5 };
            if let Some(n) = cr {
                self.add("SR", &(n + sr).to_string());
            } else {
                self.add("SR", &format!("new CR + {sr}"));
                self.check("Check how to handle fractional CR for spell resistance.");
            }
        }
        if !smite.is_empty() {
            let cha = self
                .stats
                .score("Cha")
                .map(|n| format!("{:+}", modifier(n).max(0)))
                .unwrap_or_else(|| "Cha bonus to".into());
            self.add(
                "Special attacks",
                &format!("smite {smite} 1/day (swift, {cha} attack, +{hd} damage)"),
            );
        }
        if t == Counterpoised {
            if let Some(will) = totals(self.stats.get("Will"), 2, true) {
                self.set("Will", will);
            }
            self.check("Smite bias targets CE, CG, LE and LG foes. The feat’s +2 Will resistance bonus overlaps other resistance bonuses.");
        }
        if t == Primordial {
            self.primordial(tier);
        }
        if dr == "-" {
            let (sub, energy) = match t {
                Aerial => ("air", "electricity"),
                Aqueous => ("water", "cold"),
                Chthonic => ("earth", "acid"),
                _ => ("fire", "fire"),
            };
            self.add("Subtype", sub);
            let damage = if t == Fiery {
                ["1", "2d6", "3d6"]
            } else {
                ["1", "1d6", "2d6"]
            };
            let weapons = if t == Chthonic {
                "natural weapons"
            } else {
                "natural and metal weapons"
            };
            self.set(
                "Extra damage",
                format!("+{} {energy} on {weapons}", damage[tier]),
            );
            if t == Fiery {
                self.add("Immune", "fire");
                self.add("Weaknesses", "vulnerable to cold");
            } else {
                self.movement(t, hd);
            }
        }
    }

    fn movement(&mut self, t: Template, hd: i32) {
        let speed = self.stats.get("Speed");
        let Some(high) = speed.split(';').next().and_then(|main| {
            main.split(" ft.")
                .filter_map(|s| s.split_whitespace().last()?.parse::<i32>().ok())
                .max()
        }) else {
            self.check("Check the highest printed speed before adding movement.");
            return;
        };
        let (kind, movement) = match t {
            Aerial => ("fly", format!("fly {} ft. (perfect)", high.min(hd * 10))),
            Aqueous => ("swim", format!("swim {} ft.", high + 10)),
            _ => (
                "burrow",
                format!("burrow {} ft. (tunnels collapse)", high as f64 / 2.0),
            ),
        };
        if speed.contains(kind) {
            self.check("Both movement rates are shown. Check which one applies.");
        }
        self.add("Speed", &movement);
        self.check(match t {
            Aerial => "Check Fly with perfect maneuverability.",
            Aqueous => "Check Swim with the new swim speed.",
            _ => "The earth subtype grants tremorsense with a burrow speed. Check its range.",
        });
    }

    fn primordial(&mut self, tier: usize) {
        self.add(
            "Spell-like abilities",
            &format!(
                "1/day each: {}",
                [
                    "dancing lights",
                    "dancing lights, faerie fire",
                    "dancing lights, faerie fire, lesser confusion"
                ][tier]
            ),
        );
        let speed = self.stats.get("Speed");
        let mut updated = String::new();
        let mut rest = speed;
        while let Some((before, after)) = rest.split_once(" ft.") {
            let start = before.trim_end_matches(|c: char| c.is_ascii_digit()).len();
            if let Ok(n) = before[start..].parse::<i32>()
                && !before[..start].ends_with("jet ")
            {
                updated.push_str(&format!("{}{} ft.", &before[..start], n + 10));
            } else {
                updated.push_str(&format!("{before} ft."));
            }
            rest = after;
        }
        updated.push_str(rest);
        if speed.contains("jet") || updated == speed {
            self.check("Check the +10 ft. bonus on unusual movement modes.");
        }
        self.set("Speed", updated);
        if let Some(melee) = larger(self.stats.get("Melee")) {
            self.set("Melee", melee);
        } else {
            self.check("Increase one primary natural weapon by one size. Check multiple weapons and damage dice by hand.");
        }
        self.check("Spell-like save DCs use 10 + Charisma bonus + spell level.");
    }
}

fn larger(melee: &str) -> Option<String> {
    let at = ["bite", "claw", "slam", "gore", "talon", "sting"]
        .iter()
        .find_map(|name| melee.find(name))?;
    if melee[..at].ends_with("2 ") || melee.contains(" or ") {
        return None;
    }
    let start = at + melee[at..].find('(')? + 1;
    let dice = &melee[start..];
    let end = dice
        .bytes()
        .take_while(|c| c.is_ascii_digit() || *c == b'd')
        .count();
    let next = match &dice[..end] {
        "1d2" => "1d3",
        "1d3" => "1d4",
        "1d4" => "1d6",
        "1d6" => "1d8",
        "1d8" => "2d6",
        "1d10" => "2d8",
        "2d6" => "3d6",
        "2d8" => "3d8",
        "3d6" => "4d6",
        "4d6" => "6d6",
        _ => return None,
    };
    Some(format!("{}{next}{}", &melee[..start], &dice[end..]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::summon::Choice;
    fn animal(hd: i32) -> Stats {
        Stats {
            title: "Animal".into(),
            anchor: None,
            ability_dc: false,
            lines: vec![
                ("Type".into(), "animal".into()),
                ("hp".into(), format!("12 ({hd}d8+2)")),
                ("CR".into(), "4".into()),
                ("Speed".into(), "40 ft., swim 20 ft.".into()),
                ("Melee".into(), "bite +2 (1d4+1)".into()),
            ],
        }
    }
    #[test]
    fn access_and_exclusion_are_rechecked() {
        let nature = Spell {
            nature: true,
            level: 3,
        };
        let monster = Spell {
            nature: false,
            level: 3,
        };
        let p = animal(1);
        assert!(Fiery.blocked(nature, false, "-", &p).is_some());
        assert!(Dark.blocked(nature, false, "-", &p).is_some());
        assert!(Celestial.blocked(monster, false, "-", &p).is_some());
        let aug = Choice::default().switch(true, nature);
        let temp = aug.pick(Some(Aerial), nature);
        assert!(!temp.augment);
        assert_eq!(temp.switch(true, nature), aug);
        assert!(aug.pick(Some(Aerial), monster).augment);
    }
    #[test]
    fn giant_subtypes_from_either_source_exclude_elemental_templates() {
        let spell = Spell {
            nature: true,
            level: 8,
        };
        let mut p = animal(12);
        p.lines[0].1 = "humanoid".into();
        p.lines.push(("Subtype".into(), "Giant".into()));
        for subtype in ["Earth", "Air", "Fire", "Cold", "Water"] {
            let why = Aerial.blocked(spell, false, subtype, &p).unwrap();
            assert!(why.contains("spell lists"));
            assert!(Primordial.blocked(spell, false, subtype, &p).is_none());
        }
        assert!(Aerial.blocked(spell, false, "-", &p).is_none());
        p.lines.last_mut().unwrap().1 = "Giant, Earth".into();
        assert!(Aerial.blocked(spell, false, "-", &p).is_some());
    }

    #[test]
    fn defenses_and_damage_follow_hit_dice_not_spell_level() {
        let project = |t, n| {
            Projection::new(
                &animal(n),
                Choice {
                    augment: false,
                    template: Some(t),
                },
                [0, 0],
            )
            .stats
        };
        assert_eq!(
            project(Aerial, 1).get("Speed"),
            "40 ft., swim 20 ft., fly 10 ft. (perfect)"
        );
        assert_eq!(project(Celestial, 4).get("DR"), "");
        assert_eq!(project(Celestial, 5).get("DR"), "5/evil");
        assert_eq!(project(Celestial, 11).get("SR"), "10");
        assert_eq!(project(Resolute, 11).get("DR"), "10/chaotic");
        assert_eq!(
            project(Fiery, 10).get("Extra damage"),
            "+2d6 fire on natural and metal weapons"
        );
        assert_eq!(project(Primordial, 5).get("Speed"), "50 ft., swim 30 ft.");
        assert_eq!(project(Primordial, 5).get("Melee"), "bite +2 (1d6+1)");
    }
}
