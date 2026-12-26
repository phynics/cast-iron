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
        let out = Self {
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
    pub fn summary(self) -> String {
        [
            self.template.map(Template::name),
            self.augment.then_some("Augment Summoning"),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" and ")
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
