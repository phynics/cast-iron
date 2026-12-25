//! The lists of rules and the mythic lines of spells (phynics/cast-iron#1168): the corpus says in
//! `[fields]` that an entry is a row of a list, and the compiler writes the rows to
//! `rule-lists.json` and the mythic lines to `lists.json`.
//!
//! The library entry keeps `none` in its `fields`, because an installed app refuses a `kind` that
//! it does not know. The file and the key are optional and additive, as `race-facts.json` is, so
//! they need no schema change.

use crate::EntryId;
#[cfg(feature = "printed-fields")]
use crate::SpellSummary;
use serde::{Deserialize, Serialize};

pub const RULE_LISTS_FILE: &str = "rule-lists.json";

/// The special ability tags that a universal monster rule prints, in the order of a row.
pub const ABILITY_TAGS: [&str; 3] = ["Ex", "Su", "Sp"];

/// The closed set of `list` in `[fields]` of `kind = "list_row"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleList {
    Ritual,
    UniversalMonsterRule,
    /// The mythic version of a spell. Its line goes to `lists.json`, not to `rule-lists.json`.
    MythicSpell,
    /// A short text for a term of a stat block, such as CMB. It explains a value, not an ability.
    StatTerm,
}

impl RuleList {
    pub const ALL: [RuleList; 4] = [
        Self::Ritual,
        Self::UniversalMonsterRule,
        Self::MythicSpell,
        Self::StatTerm,
    ];

    /// The word of the corpus.
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Ritual => "ritual",
            Self::UniversalMonsterRule => "universal_monster_rule",
            Self::MythicSpell => "mythic_spell",
            Self::StatTerm => "stat_term",
        }
    }
}

/// `[fields]` of `kind = "list_row"`.
#[cfg(feature = "printed-fields")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListRowFields {
    pub list: RuleList,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<SpellSummary>,
}

/// One occult ritual.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RitualRow {
    pub id: EntryId,
    pub level: u8,
    /// Lower case, without subschool and descriptors.
    pub school: String,
    /// The summary line of the corpus, or else the first sentence. It has no final period.
    pub summary: String,
}

/// One universal monster rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonsterRuleRow {
    pub id: EntryId,
    /// Words of [`ABILITY_TAGS`] as printed, such as `Ex` and `Su`; empty when the rule prints
    /// none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ability_types: Vec<String>,
    pub summary: String,
}

/// One term of a stat block, on the rule that prints it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatTermRow {
    pub id: EntryId,
    pub summary: String,
}

/// `rule-lists.json`: the rows of each list, sorted by id.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RuleLists {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rituals: Vec<RitualRow>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub universal_monster_rules: Vec<MonsterRuleRow>,
    /// Creature pages that describe a family (phynics/cast-iron-data#683).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub family_pages: Vec<EntryId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stat_terms: Vec<StatTermRow>,
}
