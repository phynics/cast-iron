//! Challenge ratings of the creature and trap lists (#910, #931): the scale of the grid, and which
//! ratings a press chooses.
//!
//! A range is a shortcut for ticks. Choosing 5 to 8 ticks 5, 6, 7 and 8, so the route holds plain
//! `facet=cr:…` pairs, search reads them as they are, and an old link is a range of one. Everything
//! here is pure, so the rules are tested natively.

use cast_iron_schema::ChallengeRating;

/// The printed ratings in order: the five fractions, then 1 to 30.
pub const SCALE: [&str; 35] = [
    "1/8", "1/6", "1/4", "1/3", "1/2", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11",
    "12", "13", "14", "15", "16", "17", "18", "19", "20", "21", "22", "23", "24", "25", "26", "27",
    "28", "29", "30",
];

/// The order of a rating, from the text the index holds.
pub fn rank(value: &str) -> Option<u32> {
    ChallengeRating::parse(value).map(|rating| rating.twenty_fourths)
}

/// The lowest and the highest position on [`SCALE`] when the choices are one unbroken run, in any
/// order. `None` when nothing is chosen, when a rating between them is not, or when a value is no
/// rating of the scale.
pub fn range_of(chosen: &[String]) -> Option<(usize, usize)> {
    let mut on = [false; SCALE.len()];
    for value in chosen {
        on[SCALE.iter().position(|rating| rating == value)?] = true;
    }
    let low = on.iter().position(|&on| on)?;
    let high = on.iter().rposition(|&on| on)?;
    on[low..=high].iter().all(|&on| on).then_some((low, high))
}

/// `5 to 8` for a run of two or more ratings.
pub fn range_label(chosen: &[String]) -> Option<String> {
    let (low, high) = range_of(chosen)?;
    (low < high).then(|| format!("{} to {}", SCALE[low], SCALE[high]))
}

/// The choices after the reader presses the rating at a position on [`SCALE`]. With one rating chosen,
/// another one is the other end of a range, and the same one clears the choice. Any other choice
/// starts anew with the pressed rating.
pub fn tapped(chosen: &[String], at: usize) -> Vec<String> {
    let (low, high) = match range_of(chosen) {
        Some((one, end)) if one == end && one == at => return Vec::new(),
        Some((one, end)) if one == end => (one.min(at), one.max(at)),
        _ => (at, at),
    };
    SCALE[low..=high].iter().map(|r| r.to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(values: &[&str]) -> Vec<String> {
        values.iter().map(|v| v.to_string()).collect()
    }

    fn at(value: &str) -> usize {
        SCALE.iter().position(|r| *r == value).unwrap()
    }

    #[test]
    fn the_scale_is_in_numeric_order() {
        let ranks: Vec<u32> = SCALE.iter().map(|r| rank(r).unwrap()).collect();
        assert!(ranks.windows(2).all(|pair| pair[0] < pair[1]));
        assert_eq!(rank("neutral"), None);
    }

    #[test]
    fn a_run_of_ratings_is_a_range_and_a_gap_is_not() {
        assert_eq!(range_label(&of(&["7", "5", "6"])).unwrap(), "5 to 7");
        assert_eq!(range_label(&of(&["1", "1/2"])).unwrap(), "1/2 to 1");
        assert_eq!(range_of(&of(&["10"])), Some((at("10"), at("10"))));
        assert_eq!(range_label(&of(&["10"])), None);
        assert_eq!(range_of(&of(&["5", "7"])), None);
        assert_eq!(range_of(&of(&["5", "varies"])), None);
        assert_eq!(range_of(&[]), None);
    }

    #[test]
    fn two_presses_choose_a_range_and_the_third_starts_anew() {
        let five = tapped(&[], at("5"));
        assert_eq!(five, of(&["5"]));
        assert_eq!(tapped(&five, at("7")), of(&["5", "6", "7"]));
        // The lower end can come second.
        assert_eq!(tapped(&five, at("3")), of(&["3", "4", "5"]));
        assert_eq!(tapped(&five, at("5")), Vec::<String>::new());
        assert_eq!(tapped(&of(&["5", "6", "7"]), at("6")), of(&["6"]));
        // Ratings with a gap, from an old address, are no range to extend.
        assert_eq!(tapped(&of(&["5", "7"]), at("9")), of(&["9"]));
    }
}
