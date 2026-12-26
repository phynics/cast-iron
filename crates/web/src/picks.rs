//! What a reader has picked on a page with a cart: one versioned record outside the library, so a
//! content update keeps it. It knows no races. The alternate racial traits use it now, and the
//! archetypes of a class can (#1105) with a record of their own.
//!
//! A pick is an id. One that the library no longer has, or whose book is off, stays in the record:
//! only the reader removes it.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A new field needs a new version when an older app must not read the record.
const VERSION: u8 = 1;

/// A link can name this many picks. A page has fewer things to choose between that fit together.
pub const MAX_IN_LINK: usize = 24;

/// The picks of each page, by the id of its entry. A page without a pick has no row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Picks {
    version: u8,
    pages: BTreeMap<String, Vec<String>>,
}

impl Default for Picks {
    fn default() -> Self {
        Self {
            version: VERSION,
            pages: BTreeMap::new(),
        }
    }
}

impl Picks {
    pub fn parse(raw: &str) -> Result<Self, String> {
        let picks: Self =
            serde_json::from_slice(raw.as_bytes()).map_err(|error| error.to_string())?;
        match picks.version {
            VERSION => Ok(picks),
            other => Err(format!("Version {other} is not known.")),
        }
    }

    pub fn text(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    pub fn of(&self, page: &str) -> &[String] {
        self.pages.get(page).map_or(&[], Vec::as_slice)
    }

    pub fn set(&mut self, page: &str, picks: Vec<String>) {
        if picks.is_empty() {
            self.pages.remove(page);
        } else {
            self.pages.insert(page.to_string(), picks);
        }
    }

    /// How many pages have a pick.
    pub fn len(&self) -> usize {
        self.pages.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pages.is_empty()
    }
}

/// What a page does with the picks of a link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Offer {
    /// The reader has the same ones, in any order.
    Same,
    /// The reader has none.
    Take,
    /// The reader has others, which only an answer replaces.
    Ask,
}

pub fn offer(own: &[String], link: &[String]) -> Offer {
    if own.is_empty() {
        Offer::Take
    } else if own.len() == link.len() && link.iter().all(|pick| own.contains(pick)) {
        Offer::Same
    } else {
        Offer::Ask
    }
}

/// A name for a pick that the library does not have: `Arcane Focus` for
/// `ref/racial-trait/elf/arcane-focus`.
pub fn name_from_id(id: &str) -> String {
    let last = id.rsplit('/').next().unwrap_or(id);
    let words = last.split('-').filter(|word| !word.is_empty());
    let mut name = String::new();
    for word in words {
        if !name.is_empty() {
            name.push(' ');
        }
        let mut chars = word.chars();
        name.extend(chars.next().map(|first| first.to_ascii_uppercase()));
        name.push_str(chars.as_str());
    }
    name
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(names: &[&str]) -> Vec<String> {
        names.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn a_record_keeps_the_picks_of_each_page_and_reads_back() {
        let mut picks = Picks::default();
        assert!(picks.is_empty());
        picks.set("ref/race/elf", ids(&["b", "a"]));
        picks.set("ref/race/trox", ids(&["tremorsense"]));
        picks.set("ref/race/trox", Vec::new());
        assert_eq!(picks.of("ref/race/elf"), ids(&["b", "a"]));
        assert!(picks.of("ref/race/trox").is_empty());
        assert_eq!(picks.len(), 1);
        assert_eq!(
            picks.text(),
            r#"{"version":1,"pages":{"ref/race/elf":["b","a"]}}"#
        );
        assert_eq!(Picks::parse(&picks.text()), Ok(picks));
    }

    #[test]
    fn a_record_of_a_newer_app_is_refused_and_not_cut_down() {
        assert!(Picks::parse(r#"{"version":2,"pages":{}}"#).is_err());
        assert!(Picks::parse(r#"{"version":1,"pages":{},"more":1}"#).is_err());
        assert!(Picks::parse("").is_err());
    }

    #[test]
    fn a_link_replaces_only_nothing_without_a_question() {
        assert_eq!(offer(&[], &ids(&["a"])), Offer::Take);
        assert_eq!(offer(&ids(&["a", "b"]), &ids(&["b", "a"])), Offer::Same);
        assert_eq!(offer(&ids(&["a", "b"]), &ids(&["a"])), Offer::Ask);
        assert_eq!(offer(&ids(&["a"]), &ids(&["b"])), Offer::Ask);
    }

    #[test]
    fn a_missing_pick_has_a_name() {
        assert_eq!(
            name_from_id("ref/racial-trait/elf/arcane-focus"),
            "Arcane Focus"
        );
        assert_eq!(name_from_id("tremorsense"), "Tremorsense");
    }
}
