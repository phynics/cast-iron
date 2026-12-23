//! Pathfinder Unchained's Fractional Base Bonuses, pp. 40–41.
use crate::class_summary::Rate;
use std::num::NonZeroU16;

pub const ATTACK_RATES: [Rate; 3] = [Rate::Good, Rate::Medium, Rate::Poor];

/// The BAB and each save's contribution, measured in exact twelfths.
pub type Bonuses = [u64; 4];

/// Combined totals for a set of classes, along with which saves received the
/// one-time +2 good-save bonus and the sum of class levels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Summary {
    pub bonuses: Bonuses,
    pub good_save_bonus: [bool; 3],
    pub total_levels: u64,
}

#[derive(Debug, Clone, Copy)]
pub struct Class {
    pub levels: NonZeroU16,
    pub attack: Rate,
    pub good_saves: [bool; 3],
}

impl Class {
    pub fn contribution(self) -> Bonuses {
        let levels = u64::from(self.levels.get());
        let attack = match self.attack {
            Rate::Good => 12,
            Rate::Medium => 9,
            Rate::Poor => 6,
        };
        let [fortitude, reflex, will] = self.good_saves.map(|good| if good { 6 } else { 4 });
        [attack, fortitude, reflex, will].map(|rate| rate * levels)
    }
}

pub fn summarize(classes: impl IntoIterator<Item = Class>) -> Summary {
    let mut bonuses = [0; 4];
    let mut good_save_bonus = [false; 3];
    let mut total_levels = 0;
    for class in classes {
        total_levels += u64::from(class.levels.get());
        for (total, contribution) in bonuses.iter_mut().zip(class.contribution()) {
            *total += contribution;
        }
        for (total, good) in good_save_bonus.iter_mut().zip(class.good_saves) {
            *total |= good;
        }
    }
    for (total, good) in bonuses[1..].iter_mut().zip(good_save_bonus) {
        if good {
            *total += 24;
        }
    }
    Summary {
        bonuses,
        good_save_bonus,
        total_levels,
    }
}

/// Names the classes that a total leaves out, and says how to count them. Empty when there are none.
pub fn not_counted(names: &[String]) -> String {
    let Some((last, rest)) = names.split_last() else {
        return String::new();
    };
    if rest.is_empty() {
        format!("Not counted yet: {last}. Enter its levels and progressions.")
    } else {
        let rest = rest.join(", ");
        format!("Not counted yet: {rest} and {last}. Enter their levels and progressions.")
    }
}

pub fn integer(twelfths: u64) -> u64 {
    twelfths / 12
}

pub fn fraction(twelfths: u64) -> String {
    const FRACTIONS: [&str; 12] = [
        "", "1/12", "1/6", "1/4", "1/3", "5/12", "1/2", "7/12", "2/3", "3/4", "5/6", "11/12",
    ];
    let whole = integer(twelfths);
    let remainder = FRACTIONS[(twelfths % 12) as usize];
    if remainder.is_empty() {
        whole.to_string()
    } else if whole == 0 {
        remainder.into()
    } else {
        format!("{whole} {remainder}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn class(levels: u16, attack: Rate, good_saves: [bool; 3]) -> Class {
        Class {
            levels: NonZeroU16::new(levels).unwrap(),
            attack,
            good_saves,
        }
    }

    fn total(classes: impl IntoIterator<Item = Class>) -> Bonuses {
        summarize(classes).bonuses
    }

    #[test]
    fn the_book_examples_round_once_after_addition() {
        let wizard = class(1, Rate::Poor, [false, false, true]);
        let rogue = class(1, Rate::Medium, [false, true, false]);
        let combined = total([wizard, rogue]);
        assert_eq!(fraction(combined[0]), "1 1/4");
        assert_eq!(combined.map(integer), [1, 0, 2, 2]);

        let barbarian = class(1, Rate::Good, [true, false, false]);
        let fighter = class(1, Rate::Good, [true, false, false]);
        assert_eq!(total([barbarian, fighter]).map(integer), [2, 3, 0, 0]);

        let cleric = class(5, Rate::Medium, [true, false, true]);
        let fighter = class(2, Rate::Good, [true, false, false]);
        assert_eq!(total([cleric, fighter]).map(integer), [5, 5, 2, 5]);
    }

    #[test]
    fn the_prestige_class_uses_the_same_fractional_progression() {
        let wizard = class(5, Rate::Poor, [false, false, true]);
        let eldritch_knight = class(2, Rate::Good, [true, false, false]);
        assert_eq!(total([wizard, eldritch_knight]).map(integer), [4, 4, 2, 5]);
    }

    #[test]
    fn thirds_add_without_floating_point_rounding() {
        let class = class(1, Rate::Poor, [false; 3]);
        assert_eq!(total([class; 3]).map(integer), [1, 1, 1, 1]);
        assert_eq!(fraction(8), "2/3");
        assert_eq!(fraction(0), "0");
    }

    #[test]
    fn empty_input_returns_zero_summary() {
        assert_eq!(
            summarize([]),
            Summary {
                bonuses: [0; 4],
                good_save_bonus: [false; 3],
                total_levels: 0,
            }
        );
    }

    #[test]
    fn summary_tracks_levels_and_one_time_good_save_bonus() {
        let all_poor = [
            class(2, Rate::Poor, [false; 3]),
            class(3, Rate::Medium, [false; 3]),
        ];
        assert_eq!(
            summarize(all_poor),
            Summary {
                bonuses: [39, 20, 20, 20],
                good_save_bonus: [false, false, false],
                total_levels: 5,
            }
        );

        let all_good = [
            class(1, Rate::Good, [true; 3]),
            class(2, Rate::Good, [true; 3]),
        ];
        assert_eq!(
            summarize(all_good),
            Summary {
                bonuses: [36, 42, 42, 42],
                good_save_bonus: [true, true, true],
                total_levels: 3,
            }
        );

        let mixed = [
            class(1, Rate::Poor, [true, false, false]),
            class(2, Rate::Medium, [false, false, true]),
        ];
        assert_eq!(
            summarize(mixed),
            Summary {
                bonuses: [24, 38, 12, 40],
                good_save_bonus: [true, false, true],
                total_levels: 3,
            }
        );
    }

    #[test]
    fn a_total_names_every_class_that_it_leaves_out() {
        let names = ["Rogue", "Class 2", "Fighter"].map(String::from);
        assert_eq!(not_counted(&[]), "");
        assert_eq!(
            not_counted(&names[1..2]),
            "Not counted yet: Class 2. Enter its levels and progressions."
        );
        assert_eq!(
            not_counted(&names),
            "Not counted yet: Rogue, Class 2 and Fighter. Enter their levels and progressions."
        );
    }

    #[test]
    fn fraction_formats_all_twelve_remainders() {
        let expected = [
            "0", "1/12", "1/6", "1/4", "1/3", "5/12", "1/2", "7/12", "2/3", "3/4", "5/6", "11/12",
        ];
        for (twelfths, want) in expected.iter().enumerate() {
            assert_eq!(fraction(twelfths as u64), *want);
            let with_whole = if twelfths == 0 {
                "1".to_string()
            } else {
                format!("1 {want}")
            };
            assert_eq!(fraction(12 + twelfths as u64), with_whole);
        }
    }
}
