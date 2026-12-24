//! The standalone Dice pool and roll, independent of the browser and worksheets.

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Die {
    D100,
    D20,
    D12,
    D10,
    D8,
    D6,
    D4,
}

impl Die {
    // Pool groups, result tiles and the announcement all read largest first.
    pub const DESCENDING: [Self; 7] = [
        Self::D100,
        Self::D20,
        Self::D12,
        Self::D10,
        Self::D8,
        Self::D6,
        Self::D4,
    ];

    pub fn label(self) -> &'static str {
        ["d100", "d20", "d12", "d10", "d8", "d6", "d4"][self as usize]
    }

    fn sides(self) -> u32 {
        [100, 20, 12, 10, 8, 6, 4][self as usize]
    }

    pub fn term(self, count: u8) -> String {
        let mut term = if count > 1 {
            count.to_string()
        } else {
            String::new()
        };
        term.push_str(self.label());
        term
    }
}

pub const POOL_LIMIT: u8 = 20;
const POOL_SEPARATOR: &str = " + ";

#[derive(Clone, Copy, Default)]
pub struct Pool {
    counts: [u8; Die::DESCENDING.len()],
}

impl Pool {
    pub fn one(die: Die) -> Self {
        let mut pool = Self::default();
        pool.counts[die as usize] = 1;
        pool
    }

    pub fn count(&self, die: Die) -> u8 {
        self.counts[die as usize]
    }

    pub fn len(&self) -> u8 {
        self.counts.iter().sum()
    }

    pub fn add(&mut self, die: Die) {
        if self.len() < POOL_LIMIT {
            self.counts[die as usize] += 1;
        }
    }

    pub fn remove(&mut self, die: Die) {
        let count = &mut self.counts[die as usize];
        *count = count.saturating_sub(1);
    }

    pub fn groups(&self) -> impl Iterator<Item = (Die, u8)> + '_ {
        Die::DESCENDING
            .into_iter()
            .zip(self.counts)
            .filter(|&(_, count)| count > 0)
    }

    /// The dice in words: `2d20 + d8`. Empty for an empty pool.
    pub fn expression(&self) -> String {
        let mut text = String::new();
        for (die, count) in self.groups() {
            if !text.is_empty() {
                text.push_str(POOL_SEPARATOR);
            }
            text.push_str(&die.term(count));
        }
        text
    }

    /// What a screen reader hears after a change of the pool.
    pub fn status(&self) -> String {
        match self.len() {
            0 => "Pool empty".to_string(),
            POOL_LIMIT => format!("{}. {POOL_LIMIT} dice maximum", self.expression()),
            _ => self.expression(),
        }
    }
}

pub struct Roll {
    pool: Pool,
    pub faces: Vec<(Die, u8)>,
    pub total: u16,
}

impl Roll {
    /// The dice that were rolled. The page's pool can have changed since.
    pub fn expression(&self) -> String {
        self.pool.expression()
    }

    pub fn announcement(&self) -> String {
        let mut text = self.expression();
        for (index, (_, face)) in self.faces.iter().enumerate() {
            text.push_str(if index == 0 { ": " } else { ", " });
            text.push_str(&face.to_string());
        }
        if self.faces.len() > 1 {
            text.push_str(", total ");
            text.push_str(&self.total.to_string());
        }
        text
    }
}

/// How many rolls the list beside the result keeps.
pub const LAST_ROLLS: usize = 10;

/// The dice and the total of the last rolls, the newest first. The page holds them, so they go
/// when the reader leaves it.
#[derive(Default)]
pub struct LastRolls(Vec<(String, u16)>);

impl LastRolls {
    pub fn push(&mut self, roll: &Roll) {
        self.0.truncate(LAST_ROLLS - 1);
        self.0.insert(0, (roll.expression(), roll.total));
    }

    pub fn iter(&self) -> impl Iterator<Item = &(String, u16)> {
        self.0.iter()
    }
}

/// `rng(sides)` supplies a zero-based outcome in `0..sides`.
pub fn roll(pool: &Pool, rng: &mut impl FnMut(u32) -> u32) -> Roll {
    let mut faces = Vec::with_capacity(usize::from(pool.len()));
    let mut total = 0;
    for (die, count) in pool.groups() {
        for _ in 0..count {
            let face = (1 + rng(die.sides())) as u8;
            faces.push((die, face));
            total += u16::from(face);
        }
    }
    Roll {
        pool: *pool,
        faces,
        total,
    }
}

/// Samples `0..sides` from uniform words. Discard the incomplete bucket at the
/// bottom of the range so each residue has the same number of representatives.
pub fn uniform_below(sides: u32, mut word: impl FnMut() -> Option<u32>) -> Option<u32> {
    let threshold = sides.wrapping_neg() % sides;
    loop {
        let sample = word()?;
        if sample >= threshold {
            return Some(sample % sides);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixed_pool_groups_faces_and_announcement_share_the_same_order() {
        let mut pool = Pool::one(Die::D8);
        pool.add(Die::D20);
        pool.add(Die::D20);
        let terms: Vec<_> = pool.groups().map(|(die, count)| die.term(count)).collect();
        assert_eq!(terms, ["2d20", "d8"]);
        assert_eq!(pool.expression(), "2d20 + d8");

        let mut fixed = [(20, 13), (20, 6), (8, 2)].into_iter();
        let result = roll(&pool, &mut |sides| {
            let (expected_sides, value) = fixed.next().unwrap();
            assert_eq!(sides, expected_sides);
            value
        });
        assert_eq!(result.total, 24);
        // The result keeps the name of its own roll when the pool changes.
        pool.remove(Die::D8);
        assert_eq!(pool.expression(), "2d20");
        assert_eq!(result.expression(), "2d20 + d8");
        assert_eq!(result.announcement(), "2d20 + d8: 14, 7, 3, total 24");
        assert_eq!(
            roll(&Pool::one(Die::D8), &mut |_| 7).announcement(),
            "d8: 8"
        );
    }

    #[test]
    fn adding_at_the_cap_and_removing_an_absent_die_are_no_ops() {
        let mut pool = Pool::default();
        for _ in 0..POOL_LIMIT {
            pool.add(Die::D100);
        }
        pool.add(Die::D4);
        pool.remove(Die::D4);
        assert_eq!(pool.len(), POOL_LIMIT);
        assert_eq!(pool.count(Die::D4), 0);
        assert_eq!(roll(&pool, &mut |sides| sides - 1).total, 2000);
        pool.remove(Die::D100);
        pool.add(Die::D4);
        assert_eq!(pool.count(Die::D4), 1);
    }

    #[test]
    fn the_pool_status_names_the_dice_an_empty_pool_and_the_limit() {
        let mut pool = Pool::default();
        assert_eq!(pool.status(), "Pool empty");
        pool.add(Die::D20);
        pool.add(Die::D20);
        assert_eq!(pool.status(), "2d20");
        for _ in pool.len()..POOL_LIMIT {
            pool.add(Die::D6);
        }
        assert_eq!(pool.status(), "2d20 + 18d6. 20 dice maximum");
        pool.remove(Die::D20);
        assert_eq!(pool.status(), "d20 + 18d6");
    }

    #[test]
    fn the_last_rolls_stand_newest_first_and_the_oldest_leaves() {
        let mut last = LastRolls::default();
        for face in 0..=LAST_ROLLS as u32 {
            last.push(&roll(&Pool::one(Die::D20), &mut |_| face));
        }
        let mut pair = Pool::one(Die::D6);
        pair.add(Die::D6);
        last.push(&roll(&pair, &mut |_| 3));
        let rows: Vec<_> = last.iter().map(|(dice, total)| (&**dice, *total)).collect();
        assert_eq!(rows.len(), LAST_ROLLS);
        assert_eq!(rows[..3], [("2d6", 8), ("d20", 11), ("d20", 10)]);
        assert_eq!(rows[LAST_ROLLS - 1], ("d20", 3));
    }

    #[test]
    fn sampler_accepts_both_face_bounds_and_rejects_the_incomplete_bucket() {
        for die in Die::DESCENDING {
            let sides = die.sides();
            let threshold = ((1_u64 << 32) % u64::from(sides)) as u32;
            if threshold > 0 {
                let mut words = [threshold - 1, threshold].into_iter();
                assert_eq!(uniform_below(sides, || words.next()), Some(threshold));
                let mut words = [threshold - 1].into_iter();
                assert_eq!(uniform_below(sides, || words.next()), None);
            }
            assert_eq!(uniform_below(sides, || Some(sides)), Some(0));
            assert_eq!(
                uniform_below(sides, || Some(u32::MAX - threshold)),
                Some(sides - 1)
            );
        }
    }
}
