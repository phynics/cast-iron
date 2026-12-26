//! Read only the Environment rows. The index interns a single value per distinct
//! print, with its alternatives in front, e.g. "forest:cold forest:temperate|…".

use crate::printed_rows::Refusal;
use cast_iron_schema::{Block, EntryId, EntryKind, RuleEntry, headings::plain_text};
use cast_iron_search::HABITAT_FACET;
use std::collections::BTreeMap;

pub fn read(
    entries: &[RuleEntry],
    facets: &mut BTreeMap<EntryId, Vec<(String, String)>>,
    refused: &mut Vec<Refusal>,
) {
    for entry in entries.iter().filter(|e| e.kind == EntryKind::Creature) {
        let mut prints = Vec::new();
        for block in &entry.body {
            if let Block::StatBlock { rows, .. } = block {
                for row in rows
                    .iter()
                    .filter(|r| r.label.trim().eq_ignore_ascii_case("Environment"))
                {
                    let text = plain_text(&row.value).trim().to_string();
                    if !prints.contains(&text) {
                        prints.push(text);
                    }
                }
            }
        }
        let printed = prints.join(" / ");
        let (pairs, partial) = match prints.as_slice() {
            [one] => alternatives(one),
            _ => (None, false),
        };
        if pairs.is_none() || partial {
            refused.push(Refusal {
                id: entry.id.clone(),
                label: "Environment".into(),
                printed: printed.clone(),
                reason: match prints.len() {
                    0 => "no printed environment",
                    1 if partial => "unclassified alternative in habitat",
                    1 => "unclassified or ambiguous habitat",
                    _ => "different environments in one entry",
                },
            });
        }
        // Even a missing row gets a value. Absence of the field means an older library.
        let value = format!("{}|{printed}", pairs.unwrap_or_default());
        facets
            .entry(entry.id.clone())
            .or_default()
            .push((HABITAT_FACET.into(), value));
    }
}

/// Do not lose a whole known habitat beside an unsupported one. Only
/// separate complete alternatives, never split a modifier or qualifier.
fn alternatives(text: &str) -> (Option<String>, bool) {
    if let Some(all) = parse(text) {
        return (Some(all), false);
    }
    if !text.contains('(')
        && let Some((a, b)) = text.split_once(" or ").or_else(|| text.split_once(" and "))
    {
        let known = match (a, b) {
            ("any volcano" | "any volcanoes", _) => parse(b),
            (_, "vacuum" | "glaciers" | "battlefield") => parse(a),
            (_, "elemental plane") => return (parse(a).map(|p| format!("{p} plane:any")), false),
            _ => None,
        };
        let partial = known.is_some();
        return (known, partial);
    }
    (None, false)
}

fn plane(text: &str) -> bool {
    text.split(|c: char| !c.is_alphabetic()).any(|word| {
        matches!(
            word,
            "plane"
                | "planes"
                | "extraplanar"
                | "abyss"
                | "abaddon"
                | "axis"
                | "boneyard"
                | "elysium"
                | "heaven"
                | "hell"
                | "limbo"
                | "maelstrom"
                | "nirvana"
                | "purgatory"
        )
    }) || text.contains("first world")
        || text.contains("dimension of ")
}

/// A new climate after a terrain starts a new phrase. A list of climates
/// before a terrain, or of terrains after a climate, shares that modifier.
fn parse(printed: &str) -> Option<String> {
    let lower = printed.trim_end_matches('.').to_ascii_lowercase();
    let (base, qualifier) = lower.split_once(" (").unwrap_or((&lower, ""));
    if plane(qualifier) || plane(base) && !base.contains(" or ") {
        return Some("plane:any".into());
    }
    if base == "any" {
        return qualifier.is_empty().then(|| "any:any".into());
    }
    let mut climates = Vec::new();
    let mut pairs = Vec::new();
    let mut has_terrain = false;
    for word in base.split([' ', ',']) {
        let terrain = match word {
            "" | "and" | "or" | "deep" | "fresh" | "rocky" | "volcanic" | "valleys" => continue,
            "cold" | "temperate" | "warm" | "hot" | "tropical" | "any" => {
                if has_terrain {
                    climates.clear();
                    has_terrain = false;
                }
                if word != "any" {
                    climates.push(match word {
                        "hot" | "tropical" => "warm",
                        _ => word,
                    });
                }
                continue;
            }
            "forest" | "forests" | "woodlands" => "forest",
            "jungle" | "jungles" => "jungle",
            "mountain" | "mountains" | "mountainous" => "mountains",
            "hill" | "hills" | "badlands" => "hills",
            "plain" | "plains" | "tundra" => "plains",
            "desert" | "deserts" | "wastelands" => "desert",
            "swamp" | "swamps" | "marsh" | "marshes" | "wetlands" => "swamp",
            "coast" | "coasts" | "coastal" | "coastline" | "coastlines" | "shore"
            | "shorelines" | "island" | "islands" => "coast",
            "aquatic" | "water" | "waters" | "underwater" | "freshwater" | "saltwater"
            | "ocean" | "oceans" | "lake" | "lakes" | "river" | "rivers" | "ponds" => "water",
            "sky" | "skies" | "air" => "sky",
            "ruin" | "ruins" => "ruins",
            "land" | "urban" | "underground" => word,
            _ => return None,
        };
        has_terrain = true;
        if climates.is_empty() {
            pairs.push(format!("{terrain}:any"));
        } else {
            pairs.extend(climates.iter().map(|c| format!("{terrain}:{c}")));
        }
    }
    if !has_terrain {
        if !pairs.is_empty() || climates.is_empty() || !base.starts_with("any ") {
            return None;
        }
        pairs.extend(climates.iter().map(|c| format!("any:{c}")));
    }
    Some(pairs.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_habitats_keep_known_terrain_and_report_the_gap() {
        assert_eq!(
            alternatives("cold forests or vacuum"),
            (Some("forest:cold".into()), true)
        );
        assert_eq!(
            alternatives("cold deserts and glaciers"),
            (Some("desert:cold".into()), true)
        );
        assert_eq!(
            alternatives("any desert or elemental plane"),
            (Some("desert:any plane:any".into()), false)
        );
        assert_eq!(
            alternatives("any volcano or underground"),
            (Some("underground:any".into()), true)
        );
    }

    #[test]
    fn consecutive_climates_and_terrains_share_only_their_phrase() {
        for (printed, expected) in [
            ("cold or temperate forests", "forest:cold forest:temperate"),
            ("cold forest and warm hills", "forest:cold hills:warm"),
            (
                "temperate hills, mountains, or underground",
                "hills:temperate mountains:temperate underground:temperate",
            ),
            (
                "any underground or warm deserts",
                "underground:any desert:warm",
            ),
            ("tropical forest or any urban", "forest:warm urban:any"),
            ("any land", "land:any"),
            ("any", "any:any"),
            ("any cold", "any:cold"),
            ("any (Plane of Fire)", "plane:any"),
            ("any land (Hell)", "plane:any"),
            ("any water (Plane of Water)", "plane:any"),
            ("temperate forests (Andoran)", "forest:temperate"),
        ] {
            assert_eq!(parse(printed).as_deref(), Some(expected), "{printed}");
        }
        for unknown in [
            "any (Numeria)",
            "any non-cold underground",
            "any near ghouls",
            "cold forests or warm",
        ] {
            assert_eq!(parse(unknown), None, "{unknown}");
        }
    }
}
