//! Creature-list choices, evaluated over distinct prints from the index.
//! Every terrain and its climate stay together until both have matched.
use crate::list_filter::FacetValue;

type Choices = [(String, String)];
pub const FIELDS: [&str; 3] = ["terrain", "climate", "include"];
pub const PARTY: &str = "party_xp";
pub const CLIMATES: [&str; 3] = ["cold", "temperate", "warm"];
pub const INCLUDES: [&str; 2] = ["broad", "unknown"];
pub const TERRAINS: [&str; 14] = [
    "forest",
    "jungle",
    "mountains",
    "hills",
    "plains",
    "desert",
    "swamp",
    "coast",
    "water",
    "underground",
    "urban",
    "ruins",
    "sky",
    "plane",
];

pub fn active(choices: &Choices) -> bool {
    choices
        .iter()
        .any(|(k, _)| k == "terrain" || k == "climate")
}

pub fn has(choices: &Choices, field: &str, value: &str) -> bool {
    choices
        .iter()
        .any(|(k, v)| k == field && v.eq_ignore_ascii_case(value))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Match {
    Exact,
    Broad,
    Unknown,
    Other,
}

impl Match {
    fn allowed(self, choices: &Choices) -> bool {
        match self {
            Self::Exact => true,
            Self::Broad => has(choices, "include", "broad"),
            Self::Unknown => has(choices, "include", "unknown"),
            Self::Other => false,
        }
    }
}

fn classify(pairs: &str, choices: &Choices) -> Match {
    if pairs.is_empty() {
        return Match::Unknown;
    }
    let terrain = choices.iter().any(|(k, _)| k == "terrain");
    let climate = choices.iter().any(|(k, _)| k == "climate");
    let mut result = Match::Other;
    for pair in pairs.split_whitespace() {
        let Some((place, zone)) = pair.split_once(':') else {
            continue;
        };
        let here = !terrain || has(choices, "terrain", place);
        let weather = !climate || has(choices, "climate", zone);
        if here && weather {
            return Match::Exact;
        }
        // A plane by itself says nothing about a terrestrial climate.
        let wider = choices.iter().any(|(k, v)| {
            k == "terrain"
                && !v.eq_ignore_ascii_case("plane")
                && (place == "any"
                    || place == "land"
                        && !["water", "sky", "underground"]
                            .iter()
                            .any(|excluded| v.eq_ignore_ascii_case(excluded)))
        });
        if (here || wider) && (weather || zone == "any" && (place != "plane" || terrain)) {
            result = Match::Broad;
        }
    }
    result
}

/// Only rows with evidence pass. An old library receiving a new link cannot
/// silently return an unfiltered list.
pub fn matches(values: &[FacetValue], choices: &Choices, n: usize) -> Vec<bool> {
    if !active(choices) {
        return vec![true; n];
    }
    let mut keep = vec![false; n];
    for value in values {
        if let Some((pairs, _)) = value.value.split_once('|')
            && classify(pairs, choices).allowed(choices)
        {
            for &row in &value.rows {
                keep[row] = true;
            }
        }
    }
    keep
}

pub fn evidence(value: &str, choices: &Choices) -> String {
    let Some((pairs, printed)) = value.split_once('|') else {
        return String::new();
    };
    match classify(pairs, choices) {
        Match::Broad => format!("{printed} · broad habitat"),
        Match::Unknown if printed.is_empty() => "No environment in print".into(),
        Match::Unknown => format!("{printed} · unknown habitat"),
        _ => printed.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::list_filter::RowFacets;
    use cast_iron_search::HABITAT_FACET;

    #[test]
    fn pairing_broad_unknown_and_plane() {
        let mut cold = vec![
            ("terrain".into(), "forest".into()),
            ("climate".into(), "cold".into()),
        ];
        assert_eq!(
            classify("forest:cold forest:temperate", &cold),
            Match::Exact
        );
        assert_eq!(classify("forest:warm mountains:cold", &cold), Match::Other);
        assert_eq!(classify("mountains:cold", &cold), Match::Other);
        assert_eq!(classify("land:warm", &cold), Match::Other);
        assert_eq!(classify("plane:any", &cold), Match::Other);
        for broad in ["any:any", "forest:any", "land:any"] {
            assert_eq!(classify(broad, &cold), Match::Broad);
        }
        assert_eq!(classify("", &cold), Match::Unknown);
        for excluded in ["water", "Water", "SKY", "UnderGround", "Plane"] {
            cold[0].1 = excluded.into();
            assert_eq!(classify("land:any", &cold), Match::Other);
        }
        assert_eq!(classify("any:any", &cold), Match::Other);
        cold.remove(0);
        assert_eq!(classify("plane:any", &cold), Match::Other);
        assert_eq!(classify("mountains:cold", &cold), Match::Exact);
    }

    #[test]
    fn counts_and_missing_cr_respect_habitat_and_query() {
        let mut prints = Vec::new();
        for (i, t) in [
            "forest:cold|cold forests",
            "land:any|any land",
            "|",
            "mountains:cold|cold mountains",
            "|",
        ]
        .iter()
        .enumerate()
        {
            FacetValue::put(&mut prints, t, i);
        }
        let mut cr = Vec::new();
        for i in 1..5 {
            FacetValue::put(&mut cr, "1", i);
        }
        let facets = RowFacets::new(vec![(HABITAT_FACET, prints), ("cr", cr)]);
        let named = [true, true, true, true, false];
        let mut choices = vec![
            ("terrain".into(), "forest".into()),
            ("cr".into(), "1".into()),
        ];
        assert!(facets.rows(&choices, &named).is_empty());
        assert_eq!(facets.unknown(&choices, &named, |_| "cr").0, [0]);
        choices.push(("include".into(), "unknown".into()));
        assert_eq!(facets.rows(&choices, &named), [2]);
        choices.push(("include".into(), "broad".into()));
        assert_eq!(facets.counts("cr", &choices, &named)[0].1, 2);
        assert_eq!(facets.rows(&choices, &named), [1, 2]);
        assert!(RowFacets::default().rows(&choices[..1], &named).is_empty());
    }
}
