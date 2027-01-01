//! UI labels only. Lookups, data and stat layouts keep their canonical text.
use leptos::prelude::*;

pub(super) fn german() -> bool {
    #[cfg(not(feature = "single-file"))]
    {
        use_context::<crate::rules_language::RulesLanguage>()
            .and_then(|language| language.active())
            .is_some_and(|pack| pack.locale() == "de")
    }
    #[cfg(feature = "single-file")]
    false
}

pub(super) fn text<'a>(german: bool, english: &'a str, deutsch: &'a str) -> &'a str {
    if german { deutsch } else { english }
}

// The original field name remains available as a tooltip and accessible description.
pub(super) fn mechanic(english: &str, german: bool) -> AnyView {
    if !german {
        return english.to_owned().into_any();
    }
    let (label, colon) = english
        .strip_suffix(':')
        .map_or((english, ""), |label| (label, ":"));
    let deutsch = match label.to_ascii_lowercase().as_str() {
        "spell statistics" => "Zauberwerte",
        "school" => "Schule",
        "casting time" => "Zeitaufwand",
        "components" => "Komponenten",
        "range" => "Reichweite",
        "target" => "Ziel",
        "targets" => "Ziele",
        "area" => "Wirkungsbereich",
        "effect" => "Effekt",
        "duration" => "Wirkungsdauer",
        "saving throw" => "Rettungswurf",
        "spell resistance" => "Zauberresistenz",
        "prerequisite" | "prerequisites" => "Voraussetzungen",
        "benefit" => "Vorteil",
        "normal" => "Normal",
        "special" => "Speziell",
        "defense" => "Verteidigung",
        "offense" => "Angriff",
        "statistics" => "Spielwerte",
        "cr" => "HG",
        "ac" => "RK",
        "touch" => "Berührung",
        "flat-footed" => "Auf dem falschen Fuß",
        "hp" => "TP",
        "fort" => "Zäh",
        "ref" => "Ref",
        "will" => "Wil",
        "dr" => "SR",
        "sr" => "ZR",
        "initiative" | "init" => "Initiative",
        "speed" => "Bewegungsrate",
        "melee" => "Nahkampf",
        "ranged" => "Fernkampf",
        "special attacks" => "Besondere Angriffe",
        "skills" => "Fertigkeiten",
        "feats" => "Talente",
        "languages" => "Sprachen",
        "base atk" => "GAB",
        "cmb" => "KMB",
        "cmd" => "KMV",
        _ => return english.to_owned().into_any(),
    };
    if deutsch != label {
        let english = english.to_owned();
        let deutsch = format!("{deutsch}{colon}");
        view! { <span lang="de" title=english>{deutsch}</span> }.into_any()
    } else {
        english.to_owned().into_any()
    }
}
