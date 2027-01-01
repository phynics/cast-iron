//! Encounter rules (#912): challenge ratings and their XP, the average party level, the five XP
//! budgets, the difficulty of a total and each character's share.
//!
//! Everything here is pure. The printed reason for each rule is in
//! `docs/decisions/2026-12-24-encounter-rules.md`.

use serde::{Deserialize, Serialize};

use crate::rating::SCALE;

pub(crate) mod saved;

/// Total XP of each rating, in the order of [`SCALE`]: Table 12-2 of the Core Rulebook, then
/// Table 4-1 of Mythic Adventures for CR 26 to 30.
const XP: [u32; SCALE.len()] = [
    50, 65, 100, 135, 200, // 1/8 to 1/2
    400, 600, 800, 1_200, 1_600, 2_400, 3_200, 4_800, 6_400, 9_600, // 1 to 10
    12_800, 19_200, 25_600, 38_400, 51_200, 76_800, 102_400, 153_600, 204_800,
    307_200, // to 20
    409_600, 614_400, 819_200, 1_228_800, 1_638_400, // 21 to 25
    2_457_600, 3_276_800, 4_915_200, 6_553_600, 9_830_400, // 26 to 30
];

/// The position of CR 1/2 on [`SCALE`]. One place on the scale is one step of difficulty, so
/// 1/2 counts as 0, 1 as 1, and 1/8 as -4.
const HALF: i8 = 4;

/// A challenge rating from 1/8 to 30: a position on [`SCALE`]. A record holds its text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "&'static str")]
pub struct Cr(u8);

impl TryFrom<String> for Cr {
    type Error = &'static str;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        Cr::parse(&text).ok_or("unknown challenge rating")
    }
}

impl From<Cr> for &'static str {
    fn from(cr: Cr) -> Self {
        cr.label()
    }
}

impl Cr {
    #[cfg(test)]
    pub const LOWEST: Cr = Cr(0);
    pub const HIGHEST: Cr = Cr(SCALE.len() as u8 - 1);
    /// CR 1, where a rating that nobody has said starts.
    pub const ONE: Cr = Cr(HALF as u8 + 1);

    /// The rating at a place on [`SCALE`], held inside it.
    pub fn at(place: usize) -> Cr {
        Cr(place.min(SCALE.len() - 1) as u8)
    }

    pub fn place(self) -> usize {
        usize::from(self.0)
    }

    /// A rating as the search index writes it. `None` for any other text.
    pub fn parse(text: &str) -> Option<Cr> {
        SCALE
            .iter()
            .position(|rating| *rating == text)
            .map(|at| Cr(at as u8))
    }

    pub fn label(self) -> &'static str {
        SCALE[usize::from(self.0)]
    }

    pub fn xp(self) -> u64 {
        u64::from(XP[usize::from(self.0)])
    }

    /// The highest rating whose XP the total reaches. `None` below the XP of CR 1/8. A total above
    /// CR 30 stays CR 30.
    pub fn of_xp(total: u64) -> Option<Cr> {
        let reached = XP.iter().take_while(|&&xp| u64::from(xp) <= total).count();
        reached.checked_sub(1).map(|at| Cr(at as u8))
    }

    fn step(self) -> i8 {
        self.0 as i8 - HALF
    }

    /// The rating `step` steps from CR 1/2, held inside the scale.
    fn at_step(step: i8) -> Cr {
        let at = step.saturating_add(HALF).clamp(0, Cr::HIGHEST.0 as i8);
        Cr(at as u8)
    }
}

/// The XP of an encounter from its rows of equal creatures: how many, and their rating.
pub fn total_xp(rows: impl IntoIterator<Item = (u32, Cr)>) -> u64 {
    rows.into_iter().fold(0, |total, (number, cr)| {
        total.saturating_add(u64::from(number).saturating_mul(cr.xp()))
    })
}

/// A character level, 1 to 20.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct Level(u8);

impl TryFrom<u8> for Level {
    type Error = &'static str;

    fn try_from(level: u8) -> Result<Self, Self::Error> {
        Level::new(level).ok_or("unknown character level")
    }
}

impl From<Level> for u8 {
    fn from(level: Level) -> Self {
        level.0
    }
}

impl Level {
    pub const HIGHEST: u8 = 20;

    pub fn new(level: u8) -> Option<Level> {
        (1..=Self::HIGHEST).contains(&level).then_some(Level(level))
    }

    pub fn get(self) -> u8 {
        self.0
    }
}

/// The average party level, from 0 (three or fewer at 1st) to 21 (six or more at 20th).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Apl(u8);

impl Apl {
    /// One level for each character. The average rounds to the nearest whole number, a half up;
    /// then six or more characters add one and three or fewer take one away. `None` for a party
    /// without characters.
    pub fn of(party: &[Level]) -> Option<Apl> {
        let size = party.len();
        let sum: usize = party.iter().map(|level| usize::from(level.0)).sum();
        let mean = (2 * sum + size).checked_div(2 * size)? as u8;
        Some(Apl(match size {
            1..=3 => mean - 1,
            4..=5 => mean,
            _ => mean + 1,
        }))
    }

    pub fn get(self) -> u8 {
        self.0
    }

    /// The rating that a budget asks of this party. Below CR 1 one step is one row of the table.
    pub fn budget(self, budget: Budget) -> Cr {
        Cr::at_step(self.0 as i8 + budget.offset())
    }

    /// The steps from this level up to the rating of a total. `None` when the total has no rating.
    pub fn steps_to(self, total: u64) -> Option<i8> {
        Some(Cr::of_xp(total)?.step() - self.0 as i8)
    }

    /// How hard a total is for this party. `None` when the total has no rating.
    pub fn difficulty(self, total: u64) -> Option<Difficulty> {
        let over = self.steps_to(total)?;
        Some(match Budget::ALL.into_iter().find(|b| b.offset() == over) {
            Some(budget) => Difficulty::Within(budget),
            None if over < Budget::Easy.offset() => Difficulty::BelowEasy,
            None => Difficulty::BeyondEpic,
        })
    }
}

/// The five printed difficulties, which are also the goals a reader can choose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Budget {
    Easy,
    Average,
    Challenging,
    Hard,
    Epic,
}

impl Budget {
    pub const ALL: [Budget; 5] = [
        Budget::Easy,
        Budget::Average,
        Budget::Challenging,
        Budget::Hard,
        Budget::Epic,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Budget::Easy => "Easy",
            Budget::Average => "Average",
            Budget::Challenging => "Challenging",
            Budget::Hard => "Hard",
            Budget::Epic => "Epic",
        }
    }

    pub(crate) fn german_label(self) -> &'static str {
        match self {
            Self::Easy => "Leicht",
            Self::Average => "Durchschnittlich",
            Self::Challenging => "Herausfordernd",
            Self::Hard => "Schwer",
            Self::Epic => "Episch",
        }
    }

    /// CR minus APL.
    fn offset(self) -> i8 {
        match self {
            Budget::Easy => -1,
            Budget::Average => 0,
            Budget::Challenging => 1,
            Budget::Hard => 2,
            Budget::Epic => 3,
        }
    }
}

/// What an encounter is for a party, the five difficulties and both sides of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Difficulty {
    BelowEasy,
    Within(Budget),
    BeyondEpic,
}

impl Difficulty {
    pub fn label(self) -> &'static str {
        match self {
            Difficulty::BelowEasy => "Below easy",
            Difficulty::Within(budget) => budget.label(),
            Difficulty::BeyondEpic => "Beyond epic",
        }
    }
}

/// Each character's part of the XP, rounded down. `None` for no characters.
pub fn share(total: u64, characters: usize) -> Option<u64> {
    total.checked_div(characters as u64)
}

/// Where a total stands against the XP of a goal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToGoal {
    /// XP that the encounter can still take; 0 when the goal is met.
    Left(u64),
    /// XP above the goal.
    Over(u64),
}

pub fn to_goal(total: u64, goal: Cr) -> ToGoal {
    match goal.xp().checked_sub(total) {
        Some(left) => ToGoal::Left(left),
        None => ToGoal::Over(total - goal.xp()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cr(text: &str) -> Cr {
        Cr::parse(text).unwrap()
    }

    fn all() -> impl Iterator<Item = Cr> {
        (0..SCALE.len() as u8).map(Cr)
    }

    /// `(number, level)` groups.
    fn party(groups: &[(usize, u8)]) -> Vec<Level> {
        groups
            .iter()
            .flat_map(|&(number, level)| vec![Level::new(level).unwrap(); number])
            .collect()
    }

    fn apl(groups: &[(usize, u8)]) -> Apl {
        Apl::of(&party(groups)).unwrap()
    }

    fn total(rows: &[(u32, &str)]) -> u64 {
        total_xp(rows.iter().map(|&(number, text)| (number, cr(text))))
    }

    fn rated(total: u64) -> &'static str {
        Cr::of_xp(total).unwrap().label()
    }

    fn difficulty(apl: Apl, total: u64) -> &'static str {
        apl.difficulty(total).unwrap().label()
    }

    /// Table 12-2 and Table 4-1 as printed: total XP, then the award of each character for 1-3,
    /// 4-5 and 6 or more.
    const PRINTED: [(&str, u64, [u64; 3]); 35] = [
        ("1/8", 50, [15, 15, 10]),
        ("1/6", 65, [20, 15, 10]),
        ("1/4", 100, [35, 25, 15]),
        ("1/3", 135, [45, 35, 25]),
        ("1/2", 200, [65, 50, 35]),
        ("1", 400, [135, 100, 65]),
        ("2", 600, [200, 150, 100]),
        ("3", 800, [265, 200, 135]),
        ("4", 1_200, [400, 300, 200]),
        ("5", 1_600, [535, 400, 265]),
        ("6", 2_400, [800, 600, 400]),
        ("7", 3_200, [1_070, 800, 535]),
        ("8", 4_800, [1_600, 1_200, 800]),
        ("9", 6_400, [2_130, 1_600, 1_070]),
        ("10", 9_600, [3_200, 2_400, 1_600]),
        ("11", 12_800, [4_270, 3_200, 2_130]),
        ("12", 19_200, [6_400, 4_800, 3_200]),
        ("13", 25_600, [8_530, 6_400, 4_270]),
        ("14", 38_400, [12_800, 9_600, 6_400]),
        ("15", 51_200, [17_100, 12_800, 8_530]),
        ("16", 76_800, [25_600, 19_200, 12_800]),
        ("17", 102_400, [34_100, 25_600, 17_100]),
        ("18", 153_600, [51_200, 38_400, 25_600]),
        ("19", 204_800, [68_300, 51_200, 34_100]),
        ("20", 307_200, [102_000, 76_800, 51_200]),
        ("21", 409_600, [137_000, 102_400, 68_300]),
        ("22", 614_400, [205_000, 153_600, 102_400]),
        ("23", 819_200, [273_000, 204_800, 137_000]),
        ("24", 1_228_800, [410_000, 307_200, 204_800]),
        ("25", 1_638_400, [546_000, 409_600, 273_000]),
        ("26", 2_457_600, [820_000, 614_400, 409_600]),
        ("27", 3_276_800, [1_092_000, 819_200, 546_000]),
        ("28", 4_915_200, [1_640_000, 1_228_800, 819_200]),
        ("29", 6_553_600, [2_184_000, 1_638_400, 1_092_000]),
        ("30", 9_830_400, [3_280_000, 2_457_600, 1_638_400]),
    ];

    #[test]
    fn every_rating_has_its_printed_xp() {
        for (at, (text, xp, _)) in all().zip(PRINTED) {
            assert_eq!((at.label(), at.xp()), (text, xp));
            assert_eq!(Cr::parse(text), Some(at));
            assert_eq!(Cr::of_xp(xp), Some(at));
        }
        assert_eq!((Cr::LOWEST, Cr::HIGHEST), (cr("1/8"), cr("30")));
        for text in ["", "0", "31", "1/5", "+1", "CR 1", "varies"] {
            assert_eq!(Cr::parse(text), None, "{text}");
        }
    }

    #[test]
    fn a_total_is_the_highest_row_that_it_reaches() {
        for pair in PRINTED.windows(2) {
            assert_eq!(rated(pair[1].1 - 1), pair[0].0);
        }
        assert_eq!(Cr::of_xp(0), None);
        assert_eq!(Cr::of_xp(49), None);
        assert_eq!(Cr::of_xp(2 * cr("30").xp()), Some(Cr::HIGHEST));
        assert_eq!(Cr::of_xp(u64::MAX), Some(Cr::HIGHEST));
    }

    #[test]
    fn table_12_3_holds_for_every_rating_from_1() {
        let table = [
            (1, 0),
            (2, 2),
            (3, 3),
            (4, 4),
            (6, 5),
            (8, 6),
            (12, 7),
            (16, 8),
        ];
        for (number, up) in table {
            for each in all().filter(|at| at.step() >= 1) {
                let got = Cr::of_xp(total_xp([(number, each)]));
                assert_eq!(
                    got,
                    Some(Cr::at_step(each.step() + up)),
                    "{number} of CR {}",
                    each.label()
                );
            }
        }
    }

    #[test]
    fn the_printed_examples() {
        let six = apl(&[(6, 8)]);
        assert_eq!(six.get(), 9);
        let goal = six.budget(Budget::Challenging);
        assert_eq!(goal.xp(), 9_600);
        let giant = total(&[(1, "8"), (4, "4")]);
        assert_eq!((giant, rated(giant)), (9_600, "10"));
        assert_eq!(difficulty(six, giant), "Challenging");
        assert_eq!(to_goal(giant, goal), ToGoal::Left(0));
        let three = total(&[(1, "8"), (3, "4")]);
        assert_eq!(to_goal(three, goal), ToGoal::Left(1_200));
        assert_eq!(total(&[(1, "8"), (3, "4"), (3, "1")]), 9_600);
        // Core Rulebook: two 4th and four 5th.
        assert_eq!(apl(&[(2, 4), (4, 5)]).get(), 6);
        // GameMastery Guide 41.
        let npcs = total(&[(4, "1")]);
        assert_eq!(rated(npcs), "5");
        assert_eq!(difficulty(apl(&[(4, 6)]), npcs), "Easy");
        assert_eq!(difficulty(apl(&[(4, 4)]), cr("7").xp()), "Epic");
        // Core Rulebook: four CR 8 are CR 12.
        assert_eq!(rated(total(&[(4, "8")])), "12");
    }

    #[test]
    fn between_rows_and_below_1() {
        let four = apl(&[(4, 5)]);
        assert_eq!(total(&[(3, "3")]), 2_400);
        assert_eq!(
            (rated(2_400), difficulty(four, 2_400)),
            ("6", "Challenging")
        );
        assert_eq!((rated(3_200), difficulty(four, 3_200)), ("7", "Hard"));
        assert_eq!(total(&[(5, "3")]), 4_000);
        assert_eq!((rated(4_000), difficulty(four, 4_000)), ("7", "Hard"));
        assert_eq!((total(&[(3, "1/3")]), rated(405)), (405, "1"));
        assert_eq!((total(&[(1, "1/4"), (1, "1/2")]), rated(300)), (300, "1/2"));
        assert_eq!((total(&[(8, "1/8")]), rated(400)), (400, "1"));
    }

    #[test]
    fn the_average_party_level() {
        assert_eq!(apl(&[(2, 2), (2, 3)]).get(), 3);
        assert_eq!(apl(&[(3, 2), (1, 3)]).get(), 2);
        assert_eq!(apl(&[(1, 1)]).get(), 0);
        assert_eq!(apl(&[(3, 4)]).get(), 3);
        assert_eq!(apl(&[(4, 4)]).get(), 4);
        assert_eq!(apl(&[(5, 4)]).get(), 4);
        assert_eq!(apl(&[(6, 4)]).get(), 5);
        assert_eq!(apl(&[(100, 20)]).get(), 21);
        assert_eq!(Apl::of(&[]), None);
        assert_eq!((Level::new(0), Level::new(21)), (None, None));
        assert_eq!(Level::new(20).map(Level::get), Some(20));
    }

    #[test]
    fn budgets_and_difficulty_at_the_ends() {
        let lowest = apl(&[(3, 1)]);
        assert_eq!(lowest.get(), 0);
        let easy = lowest.budget(Budget::Easy);
        assert_eq!((easy.label(), easy.xp()), ("1/3", 135));
        assert_eq!(difficulty(lowest, 200), "Average");
        assert_eq!(difficulty(lowest, 50), "Below easy");
        assert_eq!(lowest.difficulty(0), None);

        let highest = apl(&[(7, 20)]);
        assert_eq!(highest.get(), 21);
        assert_eq!(highest.budget(Budget::Epic), cr("24"));
        assert_eq!(difficulty(highest, u64::MAX), "Beyond epic");

        assert_eq!(difficulty(apl(&[(4, 9)]), cr("5").xp()), "Below easy");
        assert_eq!(difficulty(apl(&[(4, 5)]), cr("9").xp()), "Beyond epic");
        let five = apl(&[(4, 5)]);
        for (budget, text) in Budget::ALL.into_iter().zip(["4", "5", "6", "7", "8"]) {
            assert_eq!(five.budget(budget), cr(text));
            assert_eq!(
                five.difficulty(cr(text).xp()),
                Some(Difficulty::Within(budget))
            );
        }
    }

    #[test]
    fn a_share_is_the_exact_division_rounded_down() {
        assert_eq!(share(9_600, 5), Some(1_920));
        assert_eq!(share(100, 3), Some(33));
        assert_eq!(share(100, 0), None);
        // From CR 1 up, the printed columns are the total divided by 3, 4 and 6, rounded by
        // less than 3%.
        for (text, xp, printed) in PRINTED.into_iter().filter(|row| cr(row.0).step() >= 1) {
            for (size, column) in [3, 4, 6].into_iter().zip(printed) {
                let exact = xp as f64 / size as f64;
                assert!((column as f64 / exact - 1.0).abs() < 0.03, "CR {text}");
            }
        }
    }

    #[test]
    fn a_goal_has_xp_left_or_over() {
        assert_eq!(to_goal(0, cr("1")), ToGoal::Left(400));
        assert_eq!(to_goal(401, cr("1")), ToGoal::Over(1));
        let huge = total_xp([(u32::MAX, Cr::HIGHEST); 3]);
        assert_eq!(
            to_goal(huge, Cr::LOWEST),
            ToGoal::Over(huge - Cr::LOWEST.xp())
        );
    }
}
