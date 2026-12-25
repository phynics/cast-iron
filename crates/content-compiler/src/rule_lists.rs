//! `rule-lists.json` and the mythic lines of `lists.json` (phynics/cast-iron#1168): the corpus
//! marks an entry as a row with `kind = "list_row"`; this pass builds the rows and leaves `none`
//! in the library entry.

use crate::lists::{gist, line};
use cast_iron_corpus::{ability_types, mythic_base, ritual_group};
use cast_iron_schema::rule_lists::{MonsterRuleRow, RitualRow, RuleList, RuleLists, StatTermRow};
use cast_iron_schema::{Block, EntryId, RuleEntry, SpellListSpell, TypedFields};
use std::collections::BTreeMap;

/// The lists of a compile.
#[derive(Debug, Default)]
pub struct Taken {
    /// `None` when no entry is a ritual, a monster rule, a stat term or a family page: no file is written.
    pub lists: Option<RuleLists>,
    /// The mythic versions of spells for `lists.json`, by the position of the spell.
    pub mythic: Vec<(u32, EntryId, String)>,
    /// The line of the compiler notes; `None` when no entry is a row.
    pub note: Option<String>,
}

/// Takes the rows out of `entries` (sorted by id); `spells` is the table of `lists.json`. The
/// corpus check has refused a row that
/// cannot be read; the error here names it for a caller that did not run the check.
pub fn take(entries: &mut [RuleEntry], spells: &[SpellListSpell]) -> Result<Taken, String> {
    let positions: BTreeMap<&EntryId, u32> = spells
        .iter()
        .enumerate()
        .map(|(at, spell)| (&spell.0, at as u32))
        .collect();
    let mut lists = RuleLists::default();
    let mut mythic = Vec::new();
    let mut untagged: Vec<String> = Vec::new();
    for entry in entries.iter_mut() {
        if let TypedFields::Creature(fields) = &mut entry.fields
            && std::mem::take(&mut fields.family_page)
        {
            lists.family_pages.push(entry.id.clone());
        }
        if !matches!(entry.fields, TypedFields::ListRow(_)) {
            continue;
        }
        let TypedFields::ListRow(fields) = std::mem::replace(&mut entry.fields, TypedFields::None)
        else {
            continue;
        };
        let written = fields.summary.as_ref().map(line);
        match fields.list {
            RuleList::Ritual => {
                let (level, school) = ritual_group(&entry.body)
                    .ok_or_else(|| format!("{}: no readable school and level", entry.id))?;
                lists.rituals.push(RitualRow {
                    id: entry.id.clone(),
                    level,
                    school,
                    summary: written.unwrap_or_else(|| gist(description(&entry.body))),
                });
            }
            RuleList::UniversalMonsterRule => {
                let types = ability_types(&entry.body);
                if types.is_empty() {
                    untagged.push(entry.id.to_string());
                }
                lists.universal_monster_rules.push(MonsterRuleRow {
                    id: entry.id.clone(),
                    ability_types: types,
                    summary: written.unwrap_or_else(|| gist(&entry.body)),
                });
            }
            RuleList::StatTerm => lists.stat_terms.push(StatTermRow {
                id: entry.id.clone(),
                summary: written.ok_or_else(|| format!("{}: no summary", entry.id))?,
            }),
            RuleList::MythicSpell => {
                let position = mythic_base(entry)
                    .and_then(|base| positions.get(base))
                    .ok_or_else(|| format!("{}: no spell of the spell lists", entry.id))?;
                mythic.push((*position, entry.id.clone(), written.unwrap_or_default()));
            }
        }
    }
    cast_iron_sort::sort_by_cached_key(&mut mythic, |row| (row.0, row.1.clone()));
    let rows = lists.rituals.len() + lists.universal_monster_rules.len() + lists.stat_terms.len();
    let note = (rows + mythic.len() + lists.family_pages.len() > 0).then(|| {
        let mut note = format!(
            "rule lists: {} rituals, {} universal monster rules, {} mythic versions of spells ({} with a line), {} family pages",
            lists.rituals.len(),
            lists.universal_monster_rules.len(),
            mythic.len(),
            mythic.iter().filter(|row| !row.2.is_empty()).count(),
            lists.family_pages.len()
        );
        if !lists.stat_terms.is_empty() {
            note.push_str(&format!(", {} stat terms", lists.stat_terms.len()));
        }
        if !untagged.is_empty() {
            note.push_str(&format!("; no Ex, Su or Sp: {}", untagged.join(", ")));
        }
        note
    });
    Ok(Taken {
        lists: (rows + lists.family_pages.len() > 0).then_some(lists),
        mythic,
        note,
    })
}

/// The body of a ritual from its first heading: the statistics stand before it.
fn description(body: &[Block]) -> &[Block] {
    let start = body
        .iter()
        .position(|block| matches!(block, Block::Heading { .. }))
        .unwrap_or(0);
    &body[start..]
}
