//! Challenge ratings of the creature list (#910): the scale of the range menu, and which ratings a
//! range chooses.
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

/// An end of the range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Low,
    High,
}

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

/// The choices after the reader sets one end of the range to a position on [`SCALE`]. The other
/// end keeps its place, moves with this one when they would cross, and is the end of the scale
/// when there was no range.
pub fn with_end(chosen: &[String], end: End, picked: usize) -> Vec<String> {
    let picked = picked.min(SCALE.len() - 1);
    let (low, high) = range_of(chosen).unwrap_or((0, SCALE.len() - 1));
    let (low, high) = match end {
        End::Low => (picked, high.max(picked)),
        End::High => (low.min(picked), picked),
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
    fn an_end_ticks_every_rating_between_the_two() {
        let from_5 = with_end(&[], End::Low, at("5"));
        assert_eq!((from_5[0].as_str(), from_5.len()), ("5", 26));
        assert_eq!(
            with_end(&from_5, End::High, at("8")),
            of(&["5", "6", "7", "8"])
        );
        assert_eq!(
            with_end(&[], End::High, at("1/4")),
            of(&["1/8", "1/6", "1/4"])
        );
        // The ends never cross: the other one follows.
        assert_eq!(with_end(&of(&["5", "6"]), End::Low, at("9")), of(&["9"]));
        assert_eq!(with_end(&of(&["5", "6"]), End::High, at("2")), of(&["2"]));
        // From ticks that are no run, the range starts anew.
        assert_eq!(
            with_end(&of(&["5", "7"]), End::High, at("1/8")),
            of(&["1/8"])
        );
    }
}
