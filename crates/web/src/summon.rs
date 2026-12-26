//! A casting is a temporary projection of one printed stat set. No entry, saved
//! character or bookmark ever acquires the changes made here.
mod augment;
mod list;
pub(crate) mod template;

use cast_iron_schema::{Block, headings::plain_text};
pub(crate) use list::{Row, Spell, sets};
pub(crate) use template::Template;

#[derive(Clone, Debug)]
pub(crate) struct Stats {
    pub title: String,
    pub anchor: Option<String>,
    pub lines: Vec<(String, String)>,
    // Special abilities can live entirely in prose outside the stat block.
    ability_dc: bool,
}

impl Stats {
    fn read(title: String, anchor: Option<String>, body: &[Block]) -> Option<Self> {
        let mut lines = Vec::new();
        for b in body {
            if let Block::StatBlock { rows, .. } = b {
                for r in rows {
                    if r.label.eq_ignore_ascii_case("Environment") {
                        break;
                    }
                    let key = match r.label.to_ascii_lowercase().as_str() {
                        "challenge rating" => "CR",
                        "hit points" => "hp",
                        "combat maneuver bonus" => "CMB",
                        "combat maneuver defense" => "CMD",
                        "spec att" => "Special attacks",
                        "ability scores" => "Ability scores",
                        "racial modifiers" => "Racial modifiers",
                        "experience points" | "xp" => continue,
                        _ => &r.label,
                    };
                    lines.push((key.to_owned(), plain_text(&r.value)));
                }
            }
        }
        let ability_dc = body.iter().any(|b| match b {
            Block::Paragraph { content, .. } => plain_text(content).contains("DC "),
            _ => false,
        });
        let out = Self {
            ability_dc,
            title,
            anchor,
            lines,
        };
        (!out.get("CR").is_empty() && !out.get("hp").is_empty()).then_some(out)
    }
    pub fn get(&self, key: &str) -> &str {
        self.lines
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map_or("", |(_, v)| v)
    }
    pub fn kind(&self) -> String {
        self.get("Type")
            .split('(')
            .next()
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase()
    }
    pub fn has(&self, ability: &str) -> bool {
        if ability == "low-light vision" {
            return self.get("Senses").to_ascii_lowercase().contains(ability);
        }
        self.lines.iter().any(|(k, v)| {
            matches!(
                k.to_ascii_lowercase().as_str(),
                "speed"
                    | "senses"
                    | "melee"
                    | "special attacks"
                    | "sq"
                    | "special qualities"
                    | "defensive abilities"
            ) && v
                .to_ascii_lowercase()
                .split(|c: char| !c.is_ascii_alphabetic())
                .any(|w| w == ability)
        })
    }
    fn score(&self, name: &str) -> Option<i32> {
        self.get("Ability scores")
            .split(',')
            .find_map(|p| p.trim().strip_prefix(name)?.trim().parse().ok())
    }
    fn hd(&self) -> Option<i32> {
        let (_, rest) = self.get("hp").split_once('(')?;
        let (n, dice) = rest.split_once('d')?;
        if !dice.starts_with(|c: char| c.is_ascii_digit()) || dice.split(')').next()?.contains('d')
        {
            return None;
        }
        n.parse().ok().filter(|n| *n > 0)
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub(crate) struct Choice {
    pub template: Option<Template>,
    pub augment: bool,
}

impl Choice {
    pub fn pick(self, template: Option<Template>, spell: Spell) -> Self {
        Self {
            template,
            augment: self.augment && !(spell.nature && template.is_some()),
        }
    }
    pub fn switch(self, augment: bool, spell: Spell) -> Self {
        Self {
            augment,
            template: if spell.nature && augment {
                None
            } else {
                self.template
            },
        }
    }
}

/// The roll is the reader's. One kind can appear up to five times (1d4+1).
/// Each Monster slot remembers its own template while comparing eligible kinds.
/// Nature's Ally always uses slot zero. Augment applies to the entire casting.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Plan {
    templates: [Option<Template>; 5],
    pub augment: bool,
    // Index in the unfiltered list (one row per target and stat set), slot.
    bonuses: Vec<((usize, usize), [i32; 2])>,
}

impl Plan {
    pub fn choice(&self, slot: usize) -> Choice {
        Choice {
            template: self.templates[slot],
            augment: self.augment,
        }
    }
    pub fn set(&mut self, slot: usize, choice: Choice) {
        self.templates[slot] = choice.template;
        self.augment = choice.augment;
    }
    pub fn existing(&self, key: (usize, usize)) -> [i32; 2] {
        self.bonuses
            .iter()
            .find(|(k, _)| *k == key)
            .map_or([0, 0], |(_, v)| *v)
    }
    pub fn record(&mut self, key: (usize, usize), index: usize, value: i32) {
        let mut scores = self.existing(key);
        scores[index] = value;
        self.bonuses.retain(|(k, _)| *k != key);
        if scores != [0, 0] {
            self.bonuses.push((key, scores));
        }
    }
    pub fn summary(&self) -> String {
        let numbered = self.templates[1..].iter().any(Option::is_some);
        let mut parts = vec![];
        for (i, t) in self.templates.iter().enumerate() {
            if let Some(t) = t {
                parts.push(if numbered {
                    format!("{} · {}", i + 1, t.name())
                } else {
                    t.name().into()
                });
            }
        }
        if self.augment {
            parts.push("Augment Summoning".into());
        }
        if !self.bonuses.is_empty() {
            parts.push("existing bonuses saved".into());
        }
        parts.join(", ")
    }
}

pub(crate) struct Projection {
    pub stats: Stats,
    pub checks: Vec<String>,
}

fn modifier(n: i32) -> i32 {
    (n - 10).div_euclid(2)
}

impl Projection {
    pub fn new(printed: &Stats, choice: Choice, existing: [i32; 2]) -> Self {
        let mut result = Self {
            stats: printed.clone(),
            checks: Vec::new(),
        };
        if choice.augment {
            result.augment(printed, existing);
        }
        if let Some(t) = choice.template {
            result.apply(t);
        }
        result
    }
    fn check(&mut self, text: &str) {
        if !self.checks.iter().any(|c| c == text) {
            self.checks.push(text.to_owned());
        }
    }
    fn set(&mut self, key: &str, value: impl Into<String>) {
        if let Some((_, v)) = self
            .stats
            .lines
            .iter_mut()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
        {
            *v = value.into();
        } else {
            self.stats.lines.push((key.to_owned(), value.into()));
        }
    }
    fn add(&mut self, key: &str, value: &str) {
        let printed = self.stats.get(key);
        if printed.is_empty() {
            self.set(key, value);
        } else {
            self.set(key, format!("{printed}, {value}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn templates_by_creature_and_bonuses_by_stat_set() {
        let spell = Spell {
            nature: false,
            level: 2,
        };
        let mut plan = Plan::default();
        plan.set(0, plan.choice(0).pick(Some(Template::Aerial), spell));
        plan.set(1, plan.choice(1).pick(Some(Template::Fiery), spell));
        plan.set(1, plan.choice(1).switch(true, spell));
        assert_eq!(plan.choice(0).template, Some(Template::Aerial));
        assert_eq!(plan.choice(1).template, Some(Template::Fiery));
        assert_eq!(plan.choice(2).template, None);
        assert!(plan.choice(0).augment);
        plan.record((12, 1), 0, 4);
        plan.record((12, 1), 1, 2);
        assert_eq!(plan.existing((12, 1)), [4, 2]);
        assert_eq!(plan.existing((13, 1)), [0, 0]);
        assert_eq!(plan.existing((12, 0)), [0, 0]);
    }
}
