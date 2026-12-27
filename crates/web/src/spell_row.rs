//! The short wording of a spell row: the school, the casting time, only when it is unusual, and the
//! saving throw (`docs/decisions/2026-12-24-spell-rows-lead-with-the-summary.md`). The entry page shows
//! them as printed.

use cast_iron_schema::{EntryKind, SpellListDetail, SpellLists};

/// Mythic spells are stored as rules. Their lines are keyed by their own id.
pub fn is_spell(kind: &str, id: &str) -> bool {
    kind == EntryKind::Spell.slug() || (id.starts_with("ref/spell/") && id.ends_with("/mythic"))
}

pub fn position(lists: &SpellLists, id: &str) -> Option<usize> {
    lists
        .spells
        .binary_search_by(|spell| spell.0.as_str().cmp(id))
        .ok()
}

pub fn detail<'a>(lists: &'a SpellLists, id: &str) -> Option<&'a SpellListDetail> {
    lists.details.get(position(lists, id)?)
}

/// The list already holds the printed first sentence for a spell without a
/// summary. Older libraries can have no details or a sentence cut short.
pub fn line<'a>(lists: &'a SpellLists, id: &str) -> Option<&'a str> {
    let text = if id.ends_with("/mythic") {
        &lists
            .mythic
            .iter()
            .find(|(_, spell, _)| spell.as_str() == id)?
            .2
    } else {
        &detail(lists, id)?.gist
    };
    let text = text.trim();
    (!text.is_empty() && !text.ends_with('…') && !text.ends_with("...")).then_some(text)
}

/// Keep the separator with the detail so the two parts also reproduce
/// the original list row when drawn together.
pub fn main_sentence(line: &str) -> (&str, &str) {
    for (at, _) in line.match_indices(". ") {
        let next = &line[at + 2..];
        // “20-ft. radius”, “vs. CMD” and “100 ft. + 10 ft./level”
        // continue. A detail can start with a number or a signed bonus.
        if next.starts_with(|c: char| c.is_ascii_lowercase())
            || next.starts_with("+ ")
            || line[..at].ends_with(" vs")
            // A printed class restriction precedes the effect on three spells.
            || matches!(&line[..at], "Wizard only" | "Oracle only")
        {
            continue;
        }
        return line.split_at(at);
    }
    (line, "")
}

pub fn effect(lists: &SpellLists, id: &str) -> Option<String> {
    Some(punctuated(main_sentence(line(lists, id)?).0))
}

/// The compiler removes the last period from list rows. Restore it in prose.
pub fn punctuated(text: &str) -> String {
    if text.ends_with(['.', '!', '?', '”', '"']) {
        text.to_string()
    } else {
        format!("{text}.")
    }
}

/// The school as a phone row and the spellcasting worksheet name it. Another school stays whole.
pub fn school_short(school: &str) -> &str {
    match school {
        "abjuration" => "Abj.",
        "conjuration" => "Conj.",
        "divination" => "Div.",
        "enchantment" => "Ench.",
        "evocation" => "Evoc.",
        "illusion" => "Illus.",
        "necromancy" => "Necro.",
        "transmutation" => "Transm.",
        "universal" => "Univ.",
        school => school,
    }
}

/// The casting time that a row leaves out. The note above the rows says so.
const USUAL: &str = "1 standard action";

/// The casting time for a row, or nothing for the usual one. A plain time says that it is one
/// (`1 round to cast`), so that it does not read as a duration. A wording that fits no rule stays
/// whole.
pub fn casting_time(printed: &str) -> String {
    if printed == USUAL {
        return String::new();
    }
    match printed {
        "" => return "Casting time not given".into(),
        "1 swift action" => return "Swift action".into(),
        "1 immediate action" => return "Immediate action".into(),
        "1 full-round action" => return "Full-round action".into(),
        _ => {}
    }
    let time = ["; see text", ", see text", " (see text)"]
        .iter()
        .find_map(|tail| printed.strip_suffix(tail))
        .unwrap_or(printed);
    let plain = time.split_once(' ').is_some_and(|(n, unit)| {
        n.bytes().all(|b| b.is_ascii_digit())
            && matches!(
                unit.strip_suffix('s').unwrap_or(unit),
                "round" | "minute" | "hour" | "day" | "week"
            )
    });
    if plain {
        [time, " to cast"].concat()
    } else {
        ["Casting time: ", printed].concat()
    }
}

/// The save that a printed word names, in the short form of a stat block.
fn save_name(word: &str) -> Option<&'static str> {
    match word {
        "Fort" | "Fortitude" => Some("Fort"),
        "Ref" | "Reflex" => Some("Reflex"),
        "Will" => Some("Will"),
        _ => None,
    }
}

/// The values of the filters by saving throw and by casting time, in the order that the reader sees.
pub const FILTER_ORDER: [&str; 8] = [
    "fort", "reflex", "will", "none", "swift", "standard", "full", "longer",
];

/// The saves that a filter finds the printed text under. `Will half or none` is under both; a text
/// that names no save, such as `see text`, is under none.
pub fn saves(printed: &str) -> Vec<&'static str> {
    let mut found = Vec::new();
    let words = printed.split(|c: char| !c.is_ascii_alphabetic());
    for (i, word) in words.filter(|word| !word.is_empty()).enumerate() {
        let save = match save_name(word) {
            Some("Fort") => Some("fort"),
            Some("Reflex") => Some("reflex"),
            Some(_) => Some("will"),
            None => (word == "none" || (i == 0 && word == "no")).then_some("none"),
        };
        push_new(&mut found, save);
    }
    found
}

/// The groups that a filter finds the printed casting time under: a text with a choice, such as `1
/// standard action or 1 minute`, is under each.
pub fn cast_groups(printed: &str) -> Vec<&'static str> {
    let mut found = Vec::new();
    for part in printed.split(" or ") {
        let has = |word: &str| part.contains(word);
        push_new(
            &mut found,
            match () {
                () if has("swift") || has("immediate") => Some("swift"),
                () if has("standard action") => Some("standard"),
                () if has("full-round") || part == "1 round" => Some("full"),
                () if ["round", "minute", "hour", "day", "week"]
                    .iter()
                    .any(|unit| has(unit)) =>
                {
                    Some("longer")
                }
                () => None,
            },
        );
    }
    found
}

/// What a successful save does, when a printed word says it.
fn outcome(word: &str) -> Option<&'static str> {
    match word {
        "negate" | "negates" => Some("negates"),
        "half" | "halves" => Some("half"),
        "partial" => Some("partial"),
        "disbelief" | "disbelieve" | "disbelieves" => Some("disbelief"),
        _ => None,
    }
}

fn push_new(list: &mut Vec<&'static str>, item: Option<&'static str>) {
    if let Some(item) = item.filter(|item| !list.contains(item)) {
        list.push(item);
    }
}

/// The saving throw for a row: `Will save` when a success negates the spell, else with the other
/// outcome (`Reflex save, half`), or `see text` when no single outcome is true. Two saves name no outcome,
/// because it can belong to only one of them (`Reflex and Will saves, see text`). `(harmless)` stays when
/// it is true of every save, else `(object)` when the save has it: they say who saves. `or none` at the
/// end means that some uses of the spell allow no save. The printed `see text` beside a named save goes.
/// The word `save` is always there (#976).
pub fn saving_throw(printed: &str) -> String {
    if printed.is_empty() {
        return String::new();
    }
    let (mut names, mut outcomes) = (Vec::new(), Vec::new());
    let mut none = false;
    let mut saves = 0;
    for (i, word) in printed
        .split(|c: char| !c.is_ascii_alphabetic())
        .filter(|w| !w.is_empty())
        .enumerate()
    {
        none |= word == "none" || (i == 0 && word == "no");
        let name = save_name(word);
        saves += usize::from(name.is_some());
        push_new(&mut names, name);
        push_new(&mut outcomes, outcome(word));
    }
    let harmless = printed.matches("harmless").count();
    let who = if harmless > 0 && harmless >= saves {
        " (harmless)"
    } else if harmless == 0 && printed.contains("(object") && !printed.contains("none (object") {
        " (object)"
    } else {
        ""
    };
    // `Will disbelief, then Fortitude or Will negates` asks for both saves.
    let either = printed.contains(" or ") && !printed.contains(" then ");
    let joined = names.join(if none || either { " or " } else { " and " });
    // What a success does, when the name alone does not say it.
    let (comma, result) = match outcomes[..] {
        _ if printed.contains("varies") || printed.contains("special") => (", ", "see text"),
        [] => ("", ""),
        ["negates"] if !printed.contains(" only)") => ("", ""),
        // Beside two saves the outcome can belong to only one of them.
        [one] if one != "negates" && names.len() == 1 => (", ", one),
        _ => (", ", "see text"),
    };
    match (names.len(), none) {
        (0, true) if printed.contains("see ") => "No save, see text".into(),
        (0, true) => "No save".into(),
        (0, false) => ["Save: ", printed].concat(),
        (_, true) => [
            &joined,
            " save",
            comma,
            result,
            who,
            comma.trim_end(),
            " or none",
        ]
        .concat(),
        (1, false) => [&joined, " save", comma, result, who].concat(),
        (_, false) => {
            let save = if either { " save" } else { " saves" };
            [&joined, save, comma, result].concat()
        }
    }
}

/// The range for a row: the word of a range that grows with the caster level (`Close`), else the
/// printed text (`50 ft.`). What stands in brackets and `see text` are in the spell.
pub fn range(printed: &str) -> String {
    let mut text = String::new();
    let mut rest = printed.trim();
    while let Some((before, bracket)) = rest.split_once('(') {
        text.push_str(before.trim_end());
        rest = bracket.split_once(')').map_or("", |(_, after)| after);
    }
    text.push_str(rest);
    let text = text.strip_suffix("see text").unwrap_or(&text).trim_end();
    let text = [";", ",", " or", " and"]
        .iter()
        .find_map(|joint| text.strip_suffix(joint))
        .unwrap_or(text);
    let mut chars = text.chars();
    let first = chars.next();
    first.map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phone_summaries_keep_the_effect_and_desktop_keeps_the_rest() {
        let gist = "Plants entangle everyone in 40-ft. radius";
        assert_eq!(main_sentence(gist), (gist, ""));
        assert_eq!(
            main_sentence("Feeds you. It takes an hour"),
            ("Feeds you", ". It takes an hour")
        );
    }

    #[test]
    fn a_filter_finds_a_spell_under_each_save_and_casting_time_that_it_prints() {
        assert_eq!(saves("Will negates (harmless)"), ["will"]);
        assert_eq!(
            saves("Fortitude partial or Reflex half; see text"),
            ["fort", "reflex"]
        );
        assert_eq!(saves("none or Will disbelief"), ["none", "will"]);
        assert_eq!(saves("no"), ["none"]);
        assert!(saves("see text").is_empty() && saves("").is_empty());
        for (printed, groups) in [
            ("1 standard action", vec!["standard"]),
            ("1 immediate action", vec!["swift"]),
            ("1 full-round action", vec!["full"]),
            ("1 round", vec!["full"]),
            ("3 rounds", vec!["longer"]),
            ("10 minutes; see text", vec!["longer"]),
            ("1 standard action or 1 minute", vec!["standard", "longer"]),
            ("see text", vec![]),
        ] {
            assert_eq!(cast_groups(printed), groups, "{printed}");
        }
    }

    #[test]
    fn a_school_without_a_short_name_stays_whole() {
        assert_eq!(school_short("transmutation"), "Transm.");
        assert_eq!(school_short("elemental"), "elemental");
    }

    // Every value below is printed in the library.
    #[test]
    fn a_row_names_only_an_unusual_casting_time() {
        for (printed, shown) in [
            ("1 standard action", ""),
            ("", "Casting time not given"),
            ("1 round", "1 round to cast"),
            ("3 rounds", "3 rounds to cast"),
            ("10 minutes", "10 minutes to cast"),
            ("10 minutes; see text", "10 minutes to cast"),
            ("10 minutes (see text)", "10 minutes to cast"),
            ("1 week", "1 week to cast"),
            ("1 swift action", "Swift action"),
            ("1 immediate action", "Immediate action"),
            ("1 full-round action", "Full-round action"),
            ("see text", "Casting time: see text"),
            ("1 minute per page", "Casting time: 1 minute per page"),
            ("1 minute/lb. created", "Casting time: 1 minute/lb. created"),
            (
                "10 minutes or more; see text",
                "Casting time: 10 minutes or more; see text",
            ),
            (
                "1 round or 4 hours; see text",
                "Casting time: 1 round or 4 hours; see text",
            ),
            (
                "1 standard action or immediate action; see text",
                "Casting time: 1 standard action or immediate action; see text",
            ),
        ] {
            assert_eq!(casting_time(printed), shown, "{printed}");
        }
    }

    #[test]
    fn a_saving_throw_is_short_and_says_what_it_is() {
        for (printed, shown) in [
            ("", ""),
            ("none", "No save"),
            ("none (object", "No save"),
            ("none, see text", "No save, see text"),
            ("no, see below", "No save, see text"),
            ("Will negates", "Will save"),
            ("Will negates; see text", "Will save"),
            ("Will", "Will save"),
            ("Will negates (harmless)", "Will save (harmless)"),
            ("Will negates (harmless) (object)", "Will save (harmless)"),
            ("Will (harmless)", "Will save (harmless)"),
            ("Fort negates (harmless)", "Fort save (harmless)"),
            ("Will negates (object), see text", "Will save (object)"),
            ("Reflex negates (object, see text)", "Reflex save (object)"),
            ("Reflex half", "Reflex save, half"),
            ("Reflex for half, see text", "Reflex save, half"),
            ("Reflex halves (see text)", "Reflex save, half"),
            ("Will half (harmless)", "Will save, half (harmless)"),
            ("Fortitude partial (see text)", "Fort save, partial"),
            (
                "Will disbelief (if interacted with)",
                "Will save, disbelief",
            ),
            (
                "Will disbelief (harmless)",
                "Will save, disbelief (harmless)",
            ),
            // No single outcome is true of the save.
            ("Reflex half or negates, see text", "Reflex save, see text"),
            ("Will negates (blinding only)", "Will save, see text"),
            // Only one of the saves is harmless.
            (
                "Will negates or Will negates (harmless); see text",
                "Will save",
            ),
            (
                "Will negates (harmless) or Will half, see text",
                "Will save, see text",
            ),
            (
                "Will half (harmless) or Will half; see text",
                "Will save, half",
            ),
            (
                "Will negates or Fortitude negates; see text",
                "Will or Fort save",
            ),
            (
                "Will disbelief, then Fortitude or Will negates (see text)",
                "Will and Fort saves, see text",
            ),
            (
                "Will disbelief, then Fortitude partial; see text",
                "Will and Fort saves, see text",
            ),
            (
                "Reflex half and Will negates (see text)",
                "Reflex and Will saves, see text",
            ),
            (
                "Will partial and Fortitude partial, see text",
                "Will and Fort saves, see text",
            ),
            (
                "Fortitude partial or Reflex negates (object); see text",
                "Fort or Reflex save, see text",
            ),
            (
                "Fortitude negates, Will partial",
                "Fort and Will saves, see text",
            ),
            (
                "Fortitude negates (and Will special, see text)",
                "Fort and Will saves, see text",
            ),
            (
                "Reflex negates and Fortitude negates (see text)",
                "Reflex and Fort saves",
            ),
            ("none or Will negates; see text", "Will save or none"),
            (
                "none or Reflex half; see text",
                "Reflex save, half, or none",
            ),
            (
                "none or Reflex half, see text",
                "Reflex save, half, or none",
            ),
            (
                "none and Reflex partial (see text)",
                "Reflex save, partial, or none",
            ),
            (
                "none and Will partial (see text)",
                "Will save, partial, or none",
            ),
            (
                "none and Will partial (see below)",
                "Will save, partial, or none",
            ),
            (
                "none or Will disbelief (see text)",
                "Will save, disbelief, or none",
            ),
            (
                "none and Will disbelief (see text)",
                "Will save, disbelief, or none",
            ),
            (
                "none or Will disbelief (if interacted with); see text",
                "Will save, disbelief, or none",
            ),
            // The object belongs to the case without a save.
            (
                "none (object) or Will disbelief (if interacted with)",
                "Will save, disbelief, or none",
            ),
            (
                "none (object), Fortitude negates; see text",
                "Fort save or none",
            ),
            ("Will negates or none (object)", "Will save or none"),
            (
                "Will negates; see text or none (object)",
                "Will save or none",
            ),
            (
                "Will disbelief (if interacted with); varies; see text",
                "Will save, see text",
            ),
            (
                "Will disbelief (if interacted with), varies, see text",
                "Will save, see text",
            ),
            (
                "Will negates (object) or none, see text",
                "Will save (object) or none",
            ),
            (
                "no and Will negates (harmless)",
                "Will save (harmless) or none",
            ),
            (
                "none and Will negates (object)",
                "Will save (object) or none",
            ),
            ("see text", "Save: see text"),
            ("special, see below", "Save: special, see below"),
            ("yes (harmless)", "Save: yes (harmless)"),
        ] {
            assert_eq!(saving_throw(printed), shown, "{printed}");
        }
    }

    #[test]
    fn a_range_is_its_word_or_its_distance() {
        for (printed, short) in [
            ("close (25 ft. + 5 ft./2 levels)", "Close"),
            ("close (25 ft. + 5 ft./2 levels) or see text", "Close"),
            (
                "close (25 ft. + 5 ft./2 levels) or long (400 ft. + 40 ft./level); see text",
                "Close or long",
            ),
            ("touch; see text", "Touch"),
            ("touch (see text)", "Touch"),
            ("up to 1 mile/level, see text", "Up to 1 mile/level"),
            ("personal and 30 ft. (see text)", "Personal and 30 ft."),
            ("0 ft.; see text", "0 ft."),
            ("see text", ""),
            ("", ""),
        ] {
            assert_eq!(range(printed), short, "{printed}");
        }
    }

    #[test]
    fn the_main_sentence_keeps_units_and_modifiers() {
        for (line, main) in [
            ("20-ft. cone vs. CMD. Adds a bonus", "20-ft. cone vs. CMD."),
            ("Gain +2 nat. armor. +4 at level 10", "Gain +2 nat. armor."),
            (
                "Reach 100 ft. + 10 ft./level",
                "Reach 100 ft. + 10 ft./level.",
            ),
            ("See within 60 ft. Ignores darkness", "See within 60 ft."),
            (
                "Wizard only. Recalls a spell",
                "Wizard only. Recalls a spell.",
            ),
            ("One target", "One target."),
            ("One target.", "One target."),
        ] {
            let (first, rest) = main_sentence(line);
            assert_eq!(punctuated(first), main);
            assert_eq!(format!("{first}{rest}"), line);
            assert_eq!(punctuated(line), format!("{}.", line.trim_end_matches('.')));
        }
    }

    #[test]
    fn the_installed_lists_can_lack_a_whole_line_or_have_a_separate_mythic_one() {
        use cast_iron_schema::{EntryId, SpellListSpell};
        let id = "ref/spell/test";
        let mythic = "ref/spell/test/mythic";
        let mut lists = SpellLists {
            spells: vec![SpellListSpell(EntryId::parse(id).unwrap(), "Test".into())],
            ..Default::default()
        };
        assert_eq!(line(&lists, id), None);
        lists.details.push(SpellListDetail::default());
        for text in ["", "An old cut…", "A second cut..."] {
            lists.details[0].gist = text.into();
            assert_eq!(line(&lists, id), None);
        }
        lists.details[0].gist = "This spell functions like another".into();
        assert_eq!(line(&lists, id), Some("This spell functions like another"));
        assert_eq!(line(&lists, mythic), None);
        lists.mythic.push((
            0,
            EntryId::parse(mythic).unwrap(),
            "A different effect".into(),
        ));
        assert_eq!(line(&lists, mythic), Some("A different effect"));
    }
}
