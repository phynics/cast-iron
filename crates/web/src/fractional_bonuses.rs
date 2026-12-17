//! Pathfinder Unchained's Fractional Base Bonuses, pp. 40–41.
use crate::class_summary::Rate;
use std::num::NonZeroU16;

pub const ATTACK_RATES: [Rate; 3] = [Rate::Good, Rate::Medium, Rate::Poor];
pub const SAVE_NAMES: [&str; 3] = ["Fortitude", "Reflex", "Will"];

/// The BAB and each save's contribution, measured in exact twelfths.
pub type Bonuses = [u64; 4];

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

pub fn total(classes: impl IntoIterator<Item = Class>) -> Bonuses {
    let mut sum = [0; 4];
    let mut good_saves = [false; 3];
    for class in classes {
        for (total, contribution) in sum.iter_mut().zip(class.contribution()) {
            *total += contribution;
        }
        for (total, good) in good_saves.iter_mut().zip(class.good_saves) {
            *total |= good;
        }
    }
    for (total, good) in sum[1..].iter_mut().zip(good_saves) {
        if good {
            *total += 24;
        }
    }
    sum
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
}
