//! The class statistics that a trade may name like a feature (#940).
//!
//! A class page prints its class skills, skill ranks and alignment as rows and its base attack
//! bonus and saving throws in the class table, so no heading holds them. A [`Trade`](crate::Trade)
//! that changes one of them names a reserved anchor in [`FeatureRef::anchor`](crate::FeatureRef).
//! `corpus-check` keeps these anchors out of the headings of a class page, and no page has an
//! element with one of them, so they are never a link target.

pub const CLASS_SKILLS: &str = "class-skills";
pub const SKILL_RANKS: &str = "skill-ranks";
pub const ALIGNMENT: &str = "alignment";
pub const SAVING_THROWS: &str = "saving-throws";
pub const BASE_ATTACK_BONUS: &str = "base-attack-bonus";

/// Every reserved anchor.
pub const ALL: [&str; 5] = [
    CLASS_SKILLS,
    SKILL_RANKS,
    ALIGNMENT,
    SAVING_THROWS,
    BASE_ATTACK_BONUS,
];

/// Whether `anchor` names a class statistic and not a heading of a class page.
pub fn is_statistic(anchor: &str) -> bool {
    ALL.contains(&anchor)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reserved_anchor_is_a_statistic() {
        assert!(ALL.iter().all(|anchor| is_statistic(anchor)));
        assert!(!is_statistic("bonus-feat"));
        // A heading without an anchor of its own gets the `sec-` prefix, so it never collides.
        assert!(!is_statistic("sec-class-skills"));
    }
}
