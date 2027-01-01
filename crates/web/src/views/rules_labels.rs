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
    let deutsch = match english.to_ascii_lowercase().as_str() {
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
        _ => english,
    };
    if german && deutsch != english {
        let english = english.to_owned();
        let deutsch = deutsch.to_owned();
        view! { <span lang="de" title=english>{deutsch}</span> }.into_any()
    } else {
        english.to_owned().into_any()
    }
}
