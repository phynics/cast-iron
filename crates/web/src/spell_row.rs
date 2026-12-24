//! The short wording of a spell row: the school, the casting time, only when it is unusual, and the
//! saving throw (`docs/decisions/2026-12-24-spell-rows-lead-with-the-summary.md`). The entry page shows
//! them as printed.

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

/// Longest summary in a worksheet row, in characters.
const REMINDER_CHARS: usize = 70;

/// The summary where the spellcasting worksheet reminds a reader of a chosen spell: only a whole
/// sentence, and only a short one, so that the rows of a level stay low.
pub fn reminder(gist: &str) -> Option<&str> {
    (!gist.is_empty() && !gist.ends_with('…') && gist.chars().count() <= REMINDER_CHARS)
        .then_some(gist)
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

/// The saving throw for a row: `Will save` when a success negates the spell, else with the one other
/// outcome (`Reflex save, half`). `(harmless)` and `(object)` stay, because they change who saves.
/// `see text` beside a named save goes. The word `save` is always there (#976).
pub fn saving_throw(printed: &str) -> String {
    if printed.is_empty() {
        return String::new();
    }
    let (mut names, mut outcomes) = (Vec::new(), Vec::new());
    let mut none = false;
    for (i, word) in printed
        .split(|c: char| !c.is_ascii_alphabetic())
        .filter(|w| !w.is_empty())
        .enumerate()
    {
        none |= word == "none" || (i == 0 && word == "no");
        push_new(&mut names, save_name(word));
        push_new(&mut outcomes, outcome(word));
    }
    let names_text = names.join(if none { " or " } else { " and " });
    match (names.len(), none) {
        (0, true) if printed.contains("see ") => "No save, see text".into(),
        (0, true) => "No save".into(),
        (0, false) => ["Save: ", printed].concat(),
        (_, true) => [&names_text, " save or none"].concat(),
        (1, false) => {
            let mut text = [&names_text, " save"].concat();
            if let [one] = outcomes[..]
                && one != "negates"
            {
                text.push_str(", ");
                text.push_str(one);
            }
            if printed.contains("harmless") {
                text.push_str(" (harmless)");
            } else if printed.contains("(object") {
                text.push_str(" (object)");
            }
            text
        }
        (_, false) => [&names_text, " saves"].concat(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_worksheet_shows_only_a_short_whole_summary() {
        let whole = "The transmuted creatures move and act more quickly than normal";
        assert_eq!(reminder(whole), Some(whole));
        let limit = "é".repeat(70);
        assert_eq!(reminder(&limit), Some(limit.as_str()));
        assert_eq!(reminder(&"é".repeat(71)), None);
        assert_eq!(reminder("The subject can fly at a speed of 60 feet…"), None);
        assert_eq!(reminder(""), None);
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
            // Two outcomes of one save: no outcome is named.
            ("Reflex half or negates, see text", "Reflex save"),
            (
                "Will disbelief, then Fortitude partial; see text",
                "Will and Fort saves",
            ),
            (
                "Reflex negates and Fortitude negates (see text)",
                "Reflex and Fort saves",
            ),
            ("none or Will negates; see text", "Will save or none"),
            (
                "Will negates (object) or none, see text",
                "Will save or none",
            ),
            ("no and Will negates (harmless)", "Will save or none"),
            ("see text", "Save: see text"),
            ("special, see below", "Save: special, see below"),
            ("yes (harmless)", "Save: yes (harmless)"),
        ] {
            assert_eq!(saving_throw(printed), shown, "{printed}");
        }
    }
}
