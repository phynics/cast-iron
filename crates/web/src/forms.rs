//! The spell is part of the route, independent of every optional filter (#1231).

use crate::route::Route;
use cast_iron_schema::forms::Grant;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spell {
    First,
    Second,
    Polymorph,
}

impl Spell {
    pub fn parse(slug: &str) -> Option<Self> {
        match slug {
            "beast-shape-1" => Some(Self::First),
            "beast-shape-2" => Some(Self::Second),
            "polymorph" => Some(Self::Polymorph),
            _ => None,
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            Self::First => "beast-shape-1",
            Self::Second => "beast-shape-2",
            Self::Polymorph => "polymorph",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::First => "Beast Shape I",
            Self::Second => "Beast Shape II",
            Self::Polymorph => "Polymorph",
        }
    }

    pub fn list(self) -> Route {
        Route::Forms {
            spell: self,
            facets: vec![],
            name: String::new(),
        }
    }

    pub fn grant(self, grant: &Grant) -> Option<&str> {
        match self {
            Self::First => grant.first.as_deref(),
            _ => Some(&grant.second),
        }
    }

    // Small and Medium keep the bonuses of I even when the spell grants the abilities of II.
    pub fn bonuses(self, size: &str) -> Option<(&'static str, u8, Self)> {
        match size {
            "small" => Some(("+2 Dexterity", 1, Self::First)),
            "medium" => Some(("+2 Strength", 2, Self::First)),
            "tiny" if self != Self::First => Some(("+4 Dexterity, −2 Strength", 1, Self::Second)),
            "large" if self != Self::First => Some(("+4 Strength, −2 Dexterity", 4, Self::Second)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Spell::*;

    #[test]
    fn inherited_bonuses_do_not_change_the_scope() {
        for spell in [Second, Polymorph] {
            assert_eq!(spell.bonuses("medium"), Some(("+2 Strength", 2, First)));
            assert_eq!(spell.bonuses("small"), First.bonuses("small"));
            assert_eq!(
                spell.bonuses("large"),
                Some(("+4 Strength, −2 Dexterity", 4, Second))
            );
            assert_eq!(
                spell.bonuses("tiny"),
                Some(("+4 Dexterity, −2 Strength", 1, Second))
            );
            assert!(spell.bonuses("huge").is_none());
        }
        assert!(First.bonuses("large").is_none());
        assert!(First.bonuses("tiny").is_none());
    }
}
