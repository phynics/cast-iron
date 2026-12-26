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
        let (pairs, gap) = match prints.as_slice() {
            [one] => alternatives(one),
            _ => (None, None),
        };
        if pairs.is_none() || gap.is_some() {
            refused.push(Refusal {
                id: entry.id.clone(),
                label: "Environment".into(),
                printed: printed.clone(),
                reason: match prints.len() {
                    0 => "no printed environment",
                    1 => gap.unwrap_or("unclassified or ambiguous habitat"),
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

const PARTIAL: &str = "unclassified alternative in habitat";
const AMBIGUOUS: &str = "ambiguous climate of final terrain";

/// Do not lose a known habitat beside an unsupported one. Split only
/// complete alternatives, never a modifier or a planar qualifier.
fn alternatives(text: &str) -> (Option<String>, Option<&'static str>) {
    let lower = text.trim_end_matches('.').to_ascii_lowercase();
    let text = lower.as_str();
    if !text.contains('(') {
        // "forest or plains, or urban" ends one coordinated list before
        // introducing another place. Keep the last place without inferring
        // its climate. An ordinary Oxford comma has no preceding "or".
        if let Some((list, last)) = text.rsplit_once(", or ")
            && let Some((_, previous)) = list.rsplit_once(" or ")
            && terrain(previous).is_some()
            && let Some(place) = terrain(last)
            && let Some(pairs) = parse(list)
        {
            return (Some(format!("{pairs} {place}:any")), Some(AMBIGUOUS));
        }
        if let Some((a, b)) = text.split_once(" or ").or_else(|| text.split_once(" and ")) {
            let known = match (a, b) {
                ("any volcano" | "any volcanoes", _) => parse(b),
                (_, "vacuum" | "glaciers" | "battlefield") => parse(a),
                (_, "elemental plane") => {
                    return (parse(a).map(|p| format!("{p} plane:any")), None);
                }
                _ => None,
            };
            if known.is_some() {
                return (known, Some(PARTIAL));
            }
        }
    }
    (parse(text), None)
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Planes {
    Unspecified,
    Material,
    Other,
    Both,
}

fn planes(qualifier: &str) -> Planes {
    // A mention of the Material Plane permits the terrestrial print. Its
    // own word "plane" is not evidence for the Another plane filter.
    let mut material = false;
    let mut other = false;
    for part in qualifier
        .split([',', ';'])
        .flat_map(|s| s.split(" or "))
        .flat_map(|s| s.split(" and "))
    {
        let part = part.trim().trim_start_matches("the ");
        if matches!(part, "material plane" | "material plane only") {
            material = true;
        } else if plane(part) {
            other = true;
        }
    }
    match (material, other) {
        (false, false) => Planes::Unspecified,
        (true, false) => Planes::Material,
        (false, true) => Planes::Other,
        (true, true) => Planes::Both,
    }
}

fn parse(printed: &str) -> Option<String> {
    let (base, qualifier) = printed.split_once(" (").unwrap_or((printed, ""));
    let scope = planes(qualifier.trim_end_matches(')'));
    if scope == Planes::Other {
        return Some("plane:any".into());
    }
    if qualifier.is_empty() && plane(base) {
        return match planes(base) {
            Planes::Material => Some("any:any".into()),
            Planes::Both => Some("any:any plane:any".into()),
            Planes::Other if !base.contains(" or ") => Some("plane:any".into()),
            _ => None,
        };
    }
    let mut pairs = if base == "any" {
        if !qualifier.is_empty() && scope == Planes::Unspecified {
            return None;
        }
        "any:any".into()
    } else {
        terrestrial(base)?
    };
    if scope == Planes::Both {
        pairs.push_str(" plane:any");
    }
    Some(pairs)
}

fn terrain(word: &str) -> Option<&str> {
    Some(match word {
        "forest" | "forests" | "woodlands" => "forest",
        "jungle" | "jungles" => "jungle",
        "mountain" | "mountains" | "mountainous" => "mountains",
        "hill" | "hills" | "badlands" => "hills",
        "plain" | "plains" | "tundra" => "plains",
        "desert" | "deserts" | "wastelands" => "desert",
        "swamp" | "swamps" | "marsh" | "marshes" | "wetlands" => "swamp",
        "coast" | "coasts" | "coastal" | "coastline" | "coastlines" | "shore" | "shorelines"
        | "island" | "islands" => "coast",
        "aquatic" | "water" | "waters" | "underwater" | "freshwater" | "saltwater" | "ocean"
        | "oceans" | "lake" | "lakes" | "river" | "rivers" | "ponds" => "water",
        "sky" | "skies" | "air" => "sky",
        "ruin" | "ruins" => "ruins",
        "land" | "urban" | "underground" => word,
        _ => return None,
    })
}

/// Climates preceding a noun share it ("cold or temperate forests").
/// A separator *between* the last climate and the first terrain instead
/// closes a climate-only alternative ("any temperate or underground").
fn terrestrial(base: &str) -> Option<String> {
    let mut climates = Vec::new();
    let mut pairs = Vec::new();
    let mut has_terrain = false;
    let mut joined = false;
    let words = base.replace(',', " , ");
    for word in words.split_whitespace() {
        match word {
            "," | "and" | "or" => {
                joined = true;
                continue;
            }
            "deep" | "fresh" | "rocky" | "volcanic" | "valleys" => continue,
            "cold" | "temperate" | "warm" | "hot" | "tropical" | "any" => {
                joined = false;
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
            _ => {}
        }
        let terrain = terrain(word)?;
        if joined && !has_terrain && !climates.is_empty() {
            if !base.starts_with("any ") {
                return None;
            }
            pairs.extend(climates.drain(..).map(|c| format!("any:{c}")));
        }
        joined = false;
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
            (Some("forest:cold".into()), Some(PARTIAL))
        );
        assert_eq!(
            alternatives("cold deserts and glaciers"),
            (Some("desert:cold".into()), Some(PARTIAL))
        );
        assert_eq!(
            alternatives("any desert or elemental plane"),
            (Some("desert:any plane:any".into()), None)
        );
        assert_eq!(
            alternatives("any volcano or underground"),
            (Some("underground:any".into()), Some(PARTIAL))
        );
    }

    #[test]
    fn material_and_other_planes_are_independent() {
        for (printed, expected) in [
            ("Material Plane", "any:any"),
            ("any (Material Plane)", "any:any"),
            ("any (Material Plane only)", "any:any"),
            (
                "any (Ethereal Plane or Material Plane)",
                "any:any plane:any",
            ),
            (
                "any (Material Plane or Positive Energy Plane)",
                "any:any plane:any",
            ),
            (
                "any sky (Plane of Air or Material Plane)",
                "sky:any plane:any",
            ),
            (
                "cold mountains (Material Plane or the Abyss)",
                "mountains:cold plane:any",
            ),
            ("any (Hell or Ethereal Plane)", "plane:any"),
            ("any (the Abyss; battlefields or graveyards)", "plane:any"),
            ("cold mountains (the Abyss)", "plane:any"),
            ("any (Elemental Planes or Ethereal Plane)", "plane:any"),
            ("Plane of Air", "plane:any"),
        ] {
            assert_eq!(
                alternatives(printed),
                (Some(expected.into()), None),
                "{printed}"
            );
        }
    }

    #[test]
    fn independent_habitats_do_not_borrow_modifiers() {
        for (printed, expected) in [
            (
                "any temperate or underground",
                "any:temperate underground:any",
            ),
            (
                "any temperate, warm, or urban",
                "any:temperate any:warm urban:any",
            ),
            ("any temperate or tropical", "any:temperate any:warm"),
            ("any temperate or warm land", "land:temperate land:warm"),
            ("cold or temperate forests", "forest:cold forest:temperate"),
            (
                "cold or temperate coasts, hills, or marshes",
                "coast:cold coast:temperate hills:cold hills:temperate swamp:cold swamp:temperate",
            ),
        ] {
            assert_eq!(
                alternatives(printed),
                (Some(expected.into()), None),
                "{printed}"
            );
        }
        assert_eq!(
            alternatives("any temperate or warm forest or plains, or urban"),
            (
                Some("forest:temperate forest:warm plains:temperate plains:warm urban:any".into()),
                Some(AMBIGUOUS)
            )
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
            assert_eq!(
                alternatives(printed).0.as_deref(),
                Some(expected),
                "{printed}"
            );
        }
        for unknown in [
            "any (Numeria)",
            "any non-cold underground",
            "any near ghouls",
            "cold forests or warm",
        ] {
            assert_eq!(alternatives(unknown).0, None, "{unknown}");
        }
    }
}
