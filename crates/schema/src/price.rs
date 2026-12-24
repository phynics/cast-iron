//! The price bands of the item list (#943). The compiler indexes the band of each item's
//! `price_cp`, and the client names, orders and heads the bands with the same table.

/// The amounts over the band before this one, up to and including its own limit.
pub struct PriceBand {
    /// The facet value, which routes hold.
    pub slug: &'static str,
    pub label: &'static str,
    /// The button of the jump bar.
    pub short: &'static str,
    max_cp: u64,
}

const fn band(
    max_gp: u64,
    slug: &'static str,
    label: &'static str,
    short: &'static str,
) -> PriceBand {
    PriceBand {
        slug,
        label,
        short,
        max_cp: max_gp.saturating_mul(100),
    }
}

/// Cheapest first.
pub const PRICE_BANDS: [PriceBand; 10] = [
    band(1, "0-1", "Up to 1 gp", "≤1"),
    band(10, "1-10", "Over 1, up to 10 gp", "≤10"),
    band(100, "10-100", "Over 10, up to 100 gp", "≤100"),
    band(1_000, "100-1000", "Over 100, up to 1,000 gp", "≤1k"),
    band(5_000, "1000-5000", "Over 1,000, up to 5,000 gp", "≤5k"),
    band(10_000, "5000-10000", "Over 5,000, up to 10,000 gp", "≤10k"),
    band(
        25_000,
        "10000-25000",
        "Over 10,000, up to 25,000 gp",
        "≤25k",
    ),
    band(
        50_000,
        "25000-50000",
        "Over 25,000, up to 50,000 gp",
        "≤50k",
    ),
    band(
        100_000,
        "50000-100000",
        "Over 50,000, up to 100,000 gp",
        "≤100k",
    ),
    band(u64::MAX, "over-100000", "Over 100,000 gp", ">100k"),
];

/// The position in [`PRICE_BANDS`] of the band that holds an amount of copper pieces.
pub fn price_band(copper: u64) -> usize {
    PRICE_BANDS
        .iter()
        .position(|band| copper <= band.max_cp)
        .unwrap_or(PRICE_BANDS.len() - 1)
}

/// The position in [`PRICE_BANDS`] of the band with this facet value, in any case.
pub fn price_band_named(slug: &str) -> Option<usize> {
    PRICE_BANDS
        .iter()
        .position(|band| band.slug.eq_ignore_ascii_case(slug))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_limit_belongs_to_the_band_that_ends_on_it() {
        let label = |copper| PRICE_BANDS[price_band(copper)].label;
        assert_eq!(label(0), "Up to 1 gp");
        assert_eq!(label(100), "Up to 1 gp");
        assert_eq!(label(101), "Over 1, up to 10 gp");
        assert_eq!(label(1_000), "Over 1, up to 10 gp");
        assert_eq!(label(1_001), "Over 10, up to 100 gp");
        for (at, band) in PRICE_BANDS.iter().enumerate().take(PRICE_BANDS.len() - 1) {
            assert_eq!(price_band(band.max_cp), at, "{}", band.label);
            assert_eq!(price_band(band.max_cp + 1), at + 1, "{}", band.label);
        }
        assert_eq!(label(10_000_000), "Over 50,000, up to 100,000 gp");
        assert_eq!(label(10_000_001), "Over 100,000 gp");
        assert_eq!(label(u64::MAX), "Over 100,000 gp");
    }

    #[test]
    fn every_band_is_found_by_its_value() {
        for (at, band) in PRICE_BANDS.iter().enumerate() {
            assert_eq!(price_band_named(band.slug), Some(at));
        }
        assert_eq!(price_band_named("OVER-100000"), Some(9));
        assert_eq!(price_band_named("1,000"), None);
    }
}
