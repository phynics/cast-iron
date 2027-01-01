//! The spell lists that a slot, a class or a spellbook picks from.

use std::collections::BTreeSet;

use cast_iron_schema::SpellListClass;
use cast_iron_search::normalize;

use super::*;
use crate::graph::find_list;
use crate::views::spells::picker_groups;

/// Which spells the reader looks through.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Scope {
    All,
    /// The spells that some class has at the level of the slot.
    Level,
    /// The recorded spells at the level of the slot, and all of them.
    Book,
    BookAll,
    /// The list of a class: at the level of the slot, and at or below it.
    Class(String),
    Lower(String),
}

/// The lists to choose from for a slot of `level`, or without a level.
pub(super) fn options(
    lists: Option<&SpellLists>,
    book: bool,
    level: Option<u8>,
    language: UiLanguage,
) -> Vec<(Scope, String)> {
    let mut options = Vec::new();
    let spellbook = language.text("Spellbook", "Zauberbuch");
    let all_spells = language.text("All spells", "Alle Zauber");
    let name = level
        .map(|level| level_name_in(level, language))
        .unwrap_or_default();
    let at_level = |list: &str| dots([list.to_string(), name.clone()]);
    if book {
        options.push((Scope::Book, at_level(spellbook)));
        if level.is_some() {
            options.push((
                Scope::BookAll,
                language
                    .text("Spellbook · All levels", "Zauberbuch · Alle Grade")
                    .into(),
            ));
        }
    }
    if let Some(lists) = lists {
        if level.is_some() {
            options.push((Scope::Level, at_level(all_spells)));
        }
        options.push((Scope::All, all_spells.into()));
        let (common, other) = picker_groups(lists);
        for class in common.into_iter().chain(other) {
            let class = class.name.clone();
            options.push((Scope::Class(class.clone()), at_level(&class)));
            if level.is_some_and(|level| level > 0) {
                let lower = language.text("or lower", "oder niedriger");
                let label = format!("{} {lower}", at_level(&class));
                options.push((Scope::Lower(class), label));
            }
        }
    } else {
        options.push((Scope::All, all_spells.into()));
    }
    options
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Candidate {
    pub id: EntryId,
    /// The name as the search reads it.
    pub folded: String,
}

/// What a search reads besides the scope.
pub(super) struct Shelf<'a> {
    pub lists: Option<&'a SpellLists>,
    /// The class of the slot. Its list says which level a recorded spell has.
    pub class: &'a str,
    pub level: Option<u8>,
    /// The recorded spells.
    pub book: &'a BTreeSet<EntryId>,
}

impl Shelf<'_> {
    /// The spells of a scope, by name.
    ///
    /// A recorded spell stays when its book is off; every other one has to be `active`. A class that
    /// the lists do not know has no spells. `every` gives the spells of a library without lists.
    pub(super) fn spells(
        &self,
        scope: &Scope,
        active: impl Fn(&EntryId) -> bool,
        every: impl FnOnce() -> Vec<(EntryId, String)>,
    ) -> Vec<Candidate> {
        let recorded = matches!(scope, Scope::Book | Scope::BookAll);
        let mut found = Vec::new();
        let mut push = |id: &EntryId, title: &str| {
            let found_here = if recorded {
                self.book.contains(id)
            } else {
                active(id)
            };
            if found_here {
                found.push(Candidate {
                    id: id.clone(),
                    folded: normalize(title),
                });
            }
        };
        let Some(lists) = self.lists else {
            for (id, title) in every() {
                push(&id, &title);
            }
            return sorted(found);
        };
        let (classes, or_lower): (Vec<&SpellListClass>, bool) = match scope {
            Scope::All | Scope::BookAll => (Vec::new(), false),
            Scope::Level => (lists.classes.iter().collect(), false),
            Scope::Book if self.class.trim().is_empty() => (lists.classes.iter().collect(), false),
            Scope::Book => (find_list(lists, self.class).into_iter().collect(), false),
            Scope::Class(name) => (find_list(lists, name).into_iter().collect(), false),
            Scope::Lower(name) => (find_list(lists, name).into_iter().collect(), true),
        };
        let everything =
            matches!(scope, Scope::All | Scope::BookAll) || recorded && self.level.is_none();
        if everything {
            for spell in &lists.spells {
                push(&spell.0, &spell.1);
            }
            return sorted(found);
        }
        for class in classes {
            let wanted = class.levels.iter().filter(|list| {
                self.level
                    .is_none_or(|level| list.level == level || or_lower && list.level < level)
            });
            for &index in wanted.flat_map(|list| &list.spells) {
                if let Some(spell) = lists.spells.get(index as usize) {
                    push(&spell.0, &spell.1);
                }
            }
        }
        sorted(found)
    }
}

fn sorted(mut found: Vec<Candidate>) -> Vec<Candidate> {
    cast_iron_sort::sort_by(&mut found, |a, b| {
        a.folded.cmp(&b.folded).then_with(|| a.id.cmp(&b.id))
    });
    found.dedup();
    found
}

/// The level of a spell on the lists of these classes, else the lowest that a class has it at.
pub(super) fn spell_level<'a>(
    lists: &SpellLists,
    spell: &EntryId,
    classes: impl IntoIterator<Item = &'a str>,
) -> Option<u8> {
    let index = crate::spell_row::position(lists, spell.as_str())? as u32;
    let at = |class: &SpellListClass| {
        let mut levels = class.levels.iter();
        let level = levels.find(|level| level.spells.contains(&index));
        level.map(|level| level.level)
    };
    let mut own = classes.into_iter();
    let own = own.find_map(|name| at(find_list(lists, name)?));
    own.or_else(|| lists.classes.iter().filter_map(at).min())
}

#[cfg(test)]
mod tests {
    use super::*;
    use cast_iron_schema::{SpellListLevel, SpellListSpell};

    fn spell_id(slug: &str) -> EntryId {
        EntryId::parse(format!("ref/spell/{slug}")).unwrap()
    }

    fn sample_lists() -> SpellLists {
        // 0: Bless (Cleric 1, Paladin 1)
        // 1: Command (Cleric 1)
        // 2: Dispel Magic (Cleric 3, Paladin 3, Wizard 3)
        // 3: Fireball (Wizard 3)
        // 4: Hold Person (Cleric 2, Wizard 3)
        // 5: Invisibility (Wizard 2)
        // 6: Lesser Restoration (Cleric 2, Paladin 1)
        // 7: Magic Missile (Wizard 1)
        // 8: Virtue (Cleric 0, Wizard 0)
        SpellLists {
            spells: vec![
                SpellListSpell(spell_id("bless"), "Bless".into()),
                SpellListSpell(spell_id("command"), "Command".into()),
                SpellListSpell(spell_id("dispel-magic"), "Dispel Magic".into()),
                SpellListSpell(spell_id("fireball"), "Fireball".into()),
                SpellListSpell(spell_id("hold-person"), "Hold Person".into()),
                SpellListSpell(spell_id("invisibility"), "Invisibility".into()),
                SpellListSpell(spell_id("lesser-restoration"), "Lesser Restoration".into()),
                SpellListSpell(spell_id("magic-missile"), "Magic Missile".into()),
                SpellListSpell(spell_id("virtue"), "Virtue".into()),
            ],
            classes: vec![
                SpellListClass {
                    name: "Cleric".into(),
                    class: None,
                    levels: vec![
                        SpellListLevel {
                            level: 0,
                            spells: vec![8],
                        },
                        SpellListLevel {
                            level: 1,
                            spells: vec![0, 1],
                        },
                        SpellListLevel {
                            level: 2,
                            spells: vec![4, 6],
                        },
                        SpellListLevel {
                            level: 3,
                            spells: vec![2],
                        },
                    ],
                },
                SpellListClass {
                    name: "Paladin".into(),
                    class: None,
                    levels: vec![
                        SpellListLevel {
                            level: 1,
                            spells: vec![0, 6],
                        },
                        SpellListLevel {
                            level: 3,
                            spells: vec![2],
                        },
                    ],
                },
                SpellListClass {
                    name: "Wizard".into(),
                    class: None,
                    levels: vec![
                        SpellListLevel {
                            level: 0,
                            spells: vec![8],
                        },
                        SpellListLevel {
                            level: 1,
                            spells: vec![7],
                        },
                        SpellListLevel {
                            level: 2,
                            spells: vec![5],
                        },
                        SpellListLevel {
                            level: 3,
                            spells: vec![2, 3, 4],
                        },
                    ],
                },
            ],
            details: Vec::new(),
            mythic: Vec::new(),
        }
    }

    fn book(slugs: &[&str]) -> BTreeSet<EntryId> {
        cast_iron_sort::set_of(slugs.iter().map(|slug| spell_id(slug)))
    }

    /// The names of the spells that a slot of `class` and `level` finds.
    fn found(scope: Scope, class: &str, level: u8, recorded: &[&str]) -> Vec<String> {
        let lists = sample_lists();
        let shelf = Shelf {
            lists: Some(&lists),
            class,
            level: Some(level),
            book: &book(recorded),
        };
        // The book of these two is off.
        let active = |id: &EntryId| *id != spell_id("fireball") && *id != spell_id("command");
        let found = shelf.spells(&scope, active, Vec::new);
        found.into_iter().map(|spell| spell.folded).collect()
    }

    fn list(name: &str) -> Scope {
        Scope::Class(name.into())
    }

    #[test]
    fn a_class_has_its_own_level_for_a_spell() {
        assert_eq!(found(list("Cleric"), "Cleric", 1, &[]), ["bless"]);
        assert_eq!(
            found(list("paladin"), "Paladin", 1, &[]),
            ["bless", "lesser restoration"]
        );
        assert_eq!(
            found(list("Cleric"), "Cleric", 2, &[]),
            ["hold person", "lesser restoration"]
        );
        assert_eq!(
            found(Scope::Lower("Cleric".into()), "Cleric", 2, &[]),
            ["bless", "hold person", "lesser restoration", "virtue"]
        );
        assert!(found(list("Unknown"), "Cleric", 1, &[]).is_empty());
    }

    #[test]
    fn a_domain_slot_finds_the_spells_that_any_class_has_at_its_level() {
        assert_eq!(
            found(Scope::Level, "Cleric", 1, &[]),
            ["bless", "lesser restoration", "magic missile"]
        );
        assert_eq!(found(Scope::All, "Cleric", 1, &[]).len(), 7);
    }

    #[test]
    fn a_spellbook_keeps_its_spells_when_their_book_is_off() {
        let recorded = ["bless", "lesser-restoration", "magic-missile", "fireball"];
        assert_eq!(
            found(Scope::Book, "Wizard", 1, &recorded),
            ["magic missile"]
        );
        assert_eq!(found(Scope::Book, "Wizard", 3, &recorded), ["fireball"]);
        // Without a class, a spell counts at the level of any class.
        assert_eq!(
            found(Scope::Book, "", 1, &recorded),
            ["bless", "lesser restoration", "magic missile"]
        );
        assert!(found(Scope::Book, "Unknown", 1, &recorded).is_empty());
        assert_eq!(found(Scope::BookAll, "Wizard", 1, &recorded).len(), 4);
    }

    #[test]
    fn a_library_without_lists_offers_every_spell() {
        let shelf = Shelf {
            lists: None,
            class: "",
            level: Some(1),
            book: &book(&["bless"]),
        };
        let every = || {
            let spells = ["light", "bless"];
            spells.map(|slug| (spell_id(slug), slug.to_string())).into()
        };
        assert_eq!(shelf.spells(&Scope::All, |_| true, every).len(), 2);
        assert_eq!(shelf.spells(&Scope::Book, |_| true, every).len(), 1);
    }

    #[test]
    fn the_level_of_a_spell_is_that_of_the_class_first() {
        let lists = sample_lists();
        let level = |slug, classes: &[&str]| spell_level(&lists, &spell_id(slug), classes.to_vec());
        assert_eq!(level("lesser-restoration", &["Cleric", "Paladin"]), Some(2));
        assert_eq!(level("lesser-restoration", &["Paladin", "Cleric"]), Some(1));
        assert_eq!(level("fireball", &["Cleric"]), Some(3));
        assert_eq!(level("virtue", &["Cleric"]), Some(0));
        assert_eq!(level("missing", &["Cleric"]), None);
    }

    #[test]
    fn a_slot_offers_the_lists_at_its_level() {
        let lists = sample_lists();
        let labels = |book, level| {
            let options = options(Some(&lists), book, level, UiLanguage::English);
            options
                .into_iter()
                .map(|option| option.1)
                .collect::<Vec<_>>()
        };
        let slot = labels(true, Some(1));
        assert_eq!(
            slot[..3],
            [
                "Spellbook · 1st level",
                "Spellbook · All levels",
                "All spells · 1st level"
            ]
        );
        assert!(slot.contains(&"Cleric · 1st level or lower".into()));
        let cantrips = labels(false, Some(0));
        assert!(cantrips.contains(&"Wizard · Cantrips".into()));
        assert!(!cantrips.iter().any(|label| label.ends_with("or lower")));
        assert_eq!(labels(false, None)[..2], ["All spells", "Wizard"]);
    }

    /// A phone types a curly apostrophe, and the library prints a straight one (#975).
    #[test]
    fn a_name_is_found_with_either_apostrophe_or_none() {
        for query in ["bull's str", "bull\u{2019}s str", "bulls str"] {
            assert!(
                normalize("Bull's Strength").contains(&normalize(query)),
                "{query}"
            );
        }
    }
}
