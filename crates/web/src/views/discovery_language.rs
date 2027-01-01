//! Display text for search, categories, filters and book navigation.
use crate::route::GroupKey;
use crate::ui_language::{UiLanguage, use_ui_language};
use leptos::prelude::*;

pub(super) fn label(english: &'static str) -> impl Fn() -> &'static str + Clone + Send + Sync {
    let language = use_ui_language();
    move || translate(language.get(), english)
}

pub(super) fn translate(language: UiLanguage, english: &str) -> &str {
    let german = match english {
        " (unavailable)" => " (nicht verfügbar)",
        "Couldn’t read saved searches on this device." => {
            "Gespeicherte Suchen konnten auf diesem Gerät nicht gelesen werden."
        }
        "Saved searches changed in another tab. Reopen Search and try again." => {
            "Die gespeicherten Suchen wurden in einem anderen Tab geändert. Öffne die Suche erneut und versuche es noch einmal."
        }
        "Enter a name for this search." => "Gib einen Namen für diese Suche ein.",
        "That name is already taken. Choose another name." => {
            "Dieser Name ist bereits vergeben. Wähle einen anderen Namen."
        }
        "Couldn’t save the change on this device. Try again." => {
            "Die Änderung konnte auf diesem Gerät nicht gespeichert werden. Versuche es erneut."
        }
        "Saved in Search." => "In der Suche gespeichert.",
        "Share this entry" => "Diesen Eintrag teilen",
        "Link to" => "Link zu",
        "Whole entry" => "Ganzer Eintrag",
        "Visitors see the original rule. Readers with the library installed see the version from their own active books." => {
            "Besucher sehen die ursprüngliche Regel. In einer installierten Bibliothek erscheint die Fassung aus den jeweils aktiven Büchern."
        }
        "Share…" => "Teilen …",
        "Copy Cast Iron link" => "Cast-Iron-Link kopieren",
        "Cast Iron link" => "Cast-Iron-Link",
        "Couldn’t share. Copy the link instead." => {
            "Teilen fehlgeschlagen. Kopiere stattdessen den Link."
        }
        "Link copied." => "Link kopiert.",
        "Select the link below and copy it." => "Markiere und kopiere den Link unten.",
        "Include broad habitats" => "Allgemeine Lebensräume einbeziehen",
        "Include unknown habitats" => "Unbekannte Lebensräume einbeziehen",
        "Any type" => "Beliebige Art",
        "Any terrain and climate" => "Beliebiges Gelände und Klima",
        "Any CR" => "Beliebiger HG",
        "Any size" => "Beliebige Größe",
        "Any book" => "Beliebiges Buch",
        "Any alignment" => "Beliebige Gesinnung",
        "Any subtype" => "Beliebige Unterart",
        "Monsters and NPCs" => "Monster und NSC",
        "Clear the stat block search" => "Statblocksuche leeren",
        "Clear the name" => "Namensfilter leeren",
        "Filter creatures" => "Kreaturen filtern",
        "No room" => "Kein Spielraum",
        "CR, party XP" => "HG, Gruppen-EP",
        "chosen" => "ausgewählt",
        "Choose another CR limit or adjust the goal in Encounter." => {
            "Wähle einen anderen Höchst-HG oder passe das Ziel im Begegnungswerkzeug an."
        }
        " The CR limit comes from party XP." => " Der Höchst-HG ergibt sich aus den Gruppen-EP.",
        "Choose more than one to list entries of any of them." => {
            "Einträge müssen nur eine der gewählten Optionen erfüllen."
        }
        "No creature fits the remaining XP." => "Keine Kreatur passt zu den verbleibenden EP.",
        "Limit to party XP" => "Auf Gruppen-EP begrenzen",
        "Choose the first and last ratings to include everything between them." => {
            "Wähle den niedrigsten und höchsten Herausforderungsgrad, um den gesamten Bereich einzubeziehen."
        }
        "Broad habitats" => "Allgemeine Lebensräume",
        "Any land, any terrain or no climate" => {
            "Beliebiges Land, beliebiges Gelände oder keine Klimaangabe"
        }
        "Unknown habitats" => "Unbekannte Lebensräume",
        "No environment or an unclear description" => "Keine oder unklare Angabe zum Lebensraum",
        "A creature can match any selected type." => {
            "Eine Kreatur muss nur einer der gewählten Arten entsprechen."
        }
        "No creature fits the remaining XP. Adding one will exceed the goal." => {
            "Keine Kreatur passt zu den verbleibenden EP. Eine weitere Kreatur würde das Ziel überschreiten."
        }
        "The filters could not be loaded." => "Die Filter konnten nicht geladen werden.",
        "Terrain needs a newer rules library." => {
            "Der Geländefilter benötigt eine neuere Regelbibliothek."
        }
        "Add creatures" => "Kreaturen hinzufügen",
        "Animal companions" => "Tiergefährten",
        "All class options" => "Alle Klassenoptionen",
        "Recently viewed" => "Zuletzt angesehen",
        "Presets" => "Voreinstellungen",
        "Undo" => "Rückgängig",
        "More" => "Weitere",
        "Section" => "Abschnitt",
        "Show all" => "Alle anzeigen",
        "Title or series" => "Titel oder Reihe",

        "A to Z" => "A bis Z",
        "Adventure Paths" => "Abenteuerpfade",
        "Adventures" => "Abenteuer",
        "Affliction type" => "Art des Leidens",
        "Afflictions" => "Leiden",
        "Alignment" => "Gesinnung",
        "All" => "Alle",
        "All CRs" => "Alle HG",
        "All alignments" => "Alle Gesinnungen",
        "All books" => "Alle Bücher",
        "All casting times" => "Alle Zeitaufwände",
        "All categories" => "Alle Kategorien",
        "All changes" => "Alle Änderungen",
        "All class types" => "Alle Klassenarten",
        "All classes" => "Alle Klassen",
        "All creatures" => "Alle Kreaturen",
        "All domains" => "Alle Domänen",
        "All groups" => "Alle Gruppen",
        "All kinds" => "Alle Kategorien",
        "All levels" => "Alle Grade",
        "All pantheons" => "Alle Pantheons",
        "All prices" => "Alle Preise",
        "All races" => "Alle Völker",
        "All saves" => "Alle Rettungswürfe",
        "All schools" => "Alle Schulen",
        "All sizes" => "Alle Größen",
        "All slots" => "Alle Ausrüstungsplätze",
        "All subtypes" => "Alle Unterarten",
        "All terrains" => "Jedes Gelände",
        "All types" => "Alle Arten",
        "All, A to Z" => "Alle, A bis Z",
        "All, by CR" => "Alle, nach HG",
        "All, by price" => "Alle, nach Preis",
        "Any" => "Beliebig",
        "Apply" => "Anwenden",
        "Archetype class" => "Archetypenklasse",
        "Archetypes" => "Archetypen",
        "Book" => "Buch",
        "Book sections" => "Buchabschnitte",
        "Book unavailable" => "Buch nicht verfügbar",
        "Chapter unavailable" => "Kapitel nicht verfügbar",
        "This book isn't in your library. The link may be old or mistyped." => {
            "Dieses Buch fehlt in deiner Bibliothek. Der Link ist möglicherweise veraltet oder falsch."
        }
        "This chapter isn't in this book. The link may be old or mistyped." => {
            "Dieses Kapitel fehlt in diesem Buch. Der Link ist möglicherweise veraltet oder falsch."
        }
        "go to Home" => "zur Startseite",

        "Books" => "Bücher",
        "Browse all books" => "Alle Bücher anzeigen",
        "By CR" => "Nach HG",
        "By price" => "Nach Preis",
        "CR" => "HG",
        "CR change" => "HG-Änderung",
        "Campaign Setting" => "Kampagnenwelt",
        "Cancel" => "Abbrechen",
        "Casting time" => "Zeitaufwand",
        "Category" => "Kategorie",
        "Challenge rating" => "Herausforderungsgrad",
        "Chapters" => "Kapitel",
        "Check the spelling, or use fewer words." => {
            "Prüfe die Schreibweise oder verwende weniger Wörter."
        }
        "Check the spelling, use fewer words, or clear a filter." => {
            "Prüfe die Schreibweise, verwende weniger Wörter oder entferne einen Filter."
        }
        "Choose several" => "Mehrere auswählen",
        "Class" => "Klasse",
        "Class option group" => "Gruppe von Klassenoptionen",
        "Class options" => "Klassenoptionen",
        "Class type" => "Klassenart",
        "Classes" => "Klassen",
        "Clear" => "Leeren",
        "Clear search" => "Suche leeren",
        "Climate" => "Klima",
        "Close" => "Schließen",
        "Companion rules" => "Gefährtenregeln",
        "Copy link" => "Link kopieren",
        "Creature alignment" => "Gesinnung der Kreatur",
        "Creature size" => "Kreaturengröße",
        "Creature subtype" => "Kreaturenunterart",
        "Creature type" => "Kreaturenart",
        "Creatures" => "Kreaturen",
        "Deities" => "Gottheiten",
        "Deity alignment" => "Gesinnung der Gottheit",
        "Deity domain" => "Domäne",
        "Domain" => "Domäne",
        "Done" => "Fertig",
        "Edit" => "Bearbeiten",
        "Feat" => "Talent",
        "Feat chains" => "Talentketten",
        "Feat type" => "Talentart",
        "Feats" => "Talente",
        "Filter publications by name" => "Publikationen nach Namen filtern",
        "Filters" => "Filter",
        "Find a CR" => "HG suchen",
        "Find a book" => "Buch suchen",
        "Find a casting time" => "Zeitaufwand suchen",
        "Find a category" => "Kategorie suchen",
        "Find a change" => "Änderung suchen",
        "Find a class" => "Klasse suchen",
        "Find a class type" => "Klassenart suchen",
        "Find a domain" => "Domäne suchen",
        "Find a group" => "Gruppe suchen",
        "Find a level" => "Grad suchen",
        "Find a pantheon" => "Pantheon suchen",
        "Find a price" => "Preis suchen",
        "Find a publication" => "Publikation suchen",
        "Find a race" => "Volk suchen",
        "Find a save" => "Rettungswurf suchen",
        "Find a school" => "Schule suchen",
        "Find a size" => "Größe suchen",
        "Find a slot" => "Ausrüstungsplatz suchen",
        "Find a subtype" => "Unterart suchen",
        "Find a terrain" => "Gelände suchen",
        "Find a type" => "Art suchen",
        "Find an alignment" => "Gesinnung suchen",
        "Find by name" => "Nach Namen suchen",
        "Find in stat blocks" => "In Statblöcken suchen",
        "Group" => "Gruppe",
        "Haunts" => "Spukerscheinungen",
        "Hide inactive books" => "Inaktive Bücher ausblenden",
        "Highest CR" => "Höchster HG",
        "Highest price" => "Höchster Preis",
        "In this chapter" => "In diesem Kapitel",
        "Inactive" => "Inaktiv",
        "Item category" => "Gegenstandskategorie",
        "Item price" => "Gegenstandspreis",
        "Item slot" => "Ausrüstungsplatz",
        "Items" => "Gegenstände",
        "Jump to challenge rating" => "Zum Herausforderungsgrad springen",
        "Jump to inactive matches" => "Zu Treffern in inaktiven Büchern springen",
        "Jump to letter" => "Zum Buchstaben springen",
        "Jump to price" => "Zum Preis springen",
        "Kind" => "Kategorie",
        "Kinds" => "Kategorien",
        "Legal and attribution" => "Rechtliche Hinweise und Quellen",
        "Level" => "Grad",
        "Loading chapter…" => "Kapitel wird geladen …",
        "Loading contents…" => "Inhalt wird geladen …",
        "Loading search index…" => "Suchindex wird geladen …",
        "Loading…" => "Wird geladen …",
        "Lowest CR" => "Niedrigster HG",
        "Lowest price" => "Niedrigster Preis",
        "Manage books" => "Bücher verwalten",
        "Modules" => "Module",
        "Monster or NPC" => "Monster oder NSC",
        "Monster rules" => "Monsterregeln",
        "More filters" => "Weitere Filter",
        "No results" => "Keine Ergebnisse",
        "Open link" => "Link öffnen",
        "Open the book" => "Buch öffnen",
        "Other" => "Sonstige",
        "Page order" => "Seitenreihenfolge",
        "Parts of this book" => "Abschnitte dieses Buches",
        "Player Companions" => "Spielerhandbücher",
        "Position in the book" => "Position im Buch",
        "Prestige classes" => "Prestigeklassen",
        "Price" => "Preis",
        "Race" => "Volk",
        "Race group" => "Volksgruppe",
        "Races" => "Völker",
        "Racial trait race" => "Volk",
        "Racial traits" => "Volksmerkmale",
        "Recent searches" => "Letzte Suchen",
        "Related lists" => "Verwandte Listen",
        "Remove search" => "Suche entfernen",
        "Remove the missing book from this search" => "Fehlendes Buch aus der Suche entfernen",
        "Reset" => "Zurücksetzen",
        "Reset filters" => "Filter zurücksetzen",
        "Results" => "Ergebnisse",
        "Rituals" => "Rituale",
        "Rulebooks" => "Regelbücher",
        "Rules" => "Regeln",
        "Rules by topic" => "Regeln nach Thema",
        "Save" => "Rettungswurf",
        "Save search" => "Suche speichern",
        "Saved searches" => "Gespeicherte Suchen",
        "Saving throw" => "Rettungswurf",
        "School" => "Schule",
        "Search" => "Suche",
        "Search name" => "Name der Suche",
        "Search or paste a link" => "Suchen oder Link einfügen",
        "Search the rules" => "Regeln durchsuchen",
        "Search these entries" => "Diese Einträge durchsuchen",
        "Search without this limit" => "Ohne diese Einschränkung suchen",
        "Share list" => "Liste teilen",
        "Show" => "Anzeige",
        "Show the inactive matches, or use fewer words." => {
            "Zeige Treffer in inaktiven Büchern oder verwende weniger Wörter."
        }
        "Show the inactive matches, use fewer words, or clear a filter." => {
            "Zeige Treffer in inaktiven Büchern, verwende weniger Wörter oder entferne einen Filter."
        }
        "Size" => "Größe",
        "Skills" => "Fertigkeiten",
        "Slot" => "Ausrüstungsplatz",
        "Sort" => "Sortieren",
        "Spell class" => "Zauberklasse",
        "Spell level" => "Zaubergrad",
        "Spell lists" => "Zauberlisten",
        "Spell school" => "Zauberschule",
        "Spells" => "Zauber",
        "Subtype" => "Unterart",
        "Template type" => "Schablonenart",
        "Templates" => "Schablonen",
        "Terrain" => "Gelände",
        "The filters could not be loaded. Search still works." => {
            "Die Filter konnten nicht geladen werden. Die Suche funktioniert weiterhin."
        }
        "Third party" => "Drittanbieter",
        "This book has no entries to show." => "Dieses Buch enthält keine Einträge.",
        "This library has no chapter order for this book." => {
            "Für dieses Buch ist keine Kapitelreihenfolge hinterlegt."
        }
        "This list uses your active books. Your results may differ." => {
            "Diese Liste verwendet deine aktiven Bücher. Deine Ergebnisse können abweichen."
        }
        "Trait category" => "Wesenszugkategorie",
        "Traits" => "Wesenszüge",
        "Trap type" => "Fallenart",
        "Traps" => "Fallen",
        "Type" => "Art",
        "Use a Cast Iron link to a rule, heading or filtered list." => {
            "Verwende einen Cast-Iron-Link zu einer Regel, Überschrift oder gefilterten Liste."
        }
        "Use fewer words, or clear a filter." => {
            "Verwende weniger Wörter oder entferne einen Filter."
        }
        "Use fewer words." => "Verwende weniger Wörter.",
        "affliction" => "Leiden",
        "afflictions" => "Leiden",
        "alignment" => "Gesinnung",
        "alignments" => "Gesinnungen",
        "archetype" => "Archetyp",
        "archetypes" => "Archetypen",
        "book" => "Buch",
        "books" => "Bücher",
        "casting time" => "Zeitaufwand",
        "casting times" => "Zeitaufwände",
        "categories" => "Kategorien",
        "category" => "Kategorie",
        "change" => "Änderung",
        "changes" => "Änderungen",
        "class" => "Klasse",
        "class option" => "Klassenoption",
        "class options" => "Klassenoptionen",
        "class type" => "Klassenart",
        "class types" => "Klassenarten",
        "classes" => "Klassen",
        "climate" => "Klima",
        "climates" => "Klimazonen",
        "creature" => "Kreatur",
        "creatures" => "Kreaturen",
        "deities" => "Gottheiten",
        "deity" => "Gottheit",
        "domain" => "Domäne",
        "domains" => "Domänen",
        "entries" => "Einträge",
        "entry" => "Eintrag",
        "feat" => "Talent",
        "feats" => "Talente",
        "group" => "Gruppe",
        "groups" => "Gruppen",
        "haunt" => "Spukerscheinung",
        "haunts" => "Spukerscheinungen",
        "in active books" => "in aktiven Büchern",
        "item" => "Gegenstand",
        "items" => "Gegenstände",
        "level" => "Grad",
        "levels" => "Grade",
        "pantheon" => "Pantheon",
        "pantheons" => "Pantheons",
        "prestige class" => "Prestigeklasse",
        "prestige classes" => "Prestigeklassen",
        "price" => "Preis",
        "prices" => "Preise",
        "race" => "Volk",
        "races" => "Völker",
        "racial trait" => "Volksmerkmal",
        "racial traits" => "Volksmerkmale",
        "rating" => "Grad",
        "ratings" => "Grade",
        "result" => "Ergebnis",
        "results" => "Ergebnisse",
        "save" => "Rettungswurf",
        "saves" => "Rettungswürfe",
        "school" => "Schule",
        "schools" => "Schulen",
        "size" => "Größe",
        "sizes" => "Größen",
        "skill" => "Fertigkeit",
        "skills" => "Fertigkeiten",
        "slot" => "Ausrüstungsplatz",
        "slots" => "Ausrüstungsplätze",
        "spell" => "Zauber",
        "spells" => "Zauber",
        "subtype" => "Unterart",
        "subtypes" => "Unterarten",
        "template" => "Schablone",
        "templates" => "Schablonen",
        "terrain" => "Gelände",
        "terrains" => "Gelände",
        "trait" => "Wesenszug",
        "traits" => "Wesenszüge",
        "trap" => "Falle",
        "traps" => "Fallen",
        "type" => "Art",
        "types" => "Arten",
        _ => english,
    };
    language.text(english, german)
}

/// Closed rules vocabulary. Titles from the library (including book titles) keep their own text.
pub(super) fn facet<'a>(language: UiLanguage, field: &str, english: &'a str) -> &'a str {
    if matches!(
        field,
        "book" | "group" | "racial_trait_race" | "archetype_class" | "class"
    ) {
        return english;
    }
    let german = match english {
        "Aberration" => "Aberration",
        "Animal" => "Tier",
        "Construct" => "Konstrukt",
        "Dragon" => "Drache",
        "Fey" => "Feenwesen",
        "Humanoid" => "Humanoider",
        "Magical Beast" => "Magische Bestie",
        "Monstrous Humanoid" => "Monströser Humanoider",
        "Ooze" => "Schlick",
        "Outsider" => "Externar",
        "Plant" => "Pflanze",
        "Undead" => "Untoter",
        "Vermin" => "Ungeziefer",
        "Lawful Good" => "Rechtschaffen gut",
        "Neutral Good" => "Neutral gut",
        "Chaotic Good" => "Chaotisch gut",
        "Lawful Neutral" => "Rechtschaffen neutral",
        "Chaotic Neutral" => "Chaotisch neutral",
        "Lawful Evil" => "Rechtschaffen böse",
        "Neutral Evil" => "Neutral böse",
        "Chaotic Evil" => "Chaotisch böse",
        "Faith" => "Glaube",
        "Magic" => "Magie",
        "Regional" => "Regional",
        "Social" => "Sozial",
        "Campaign" => "Kampagne",
        "Full round" => "Volle Runde",
        "Swift or immediate" => "Schnell oder augenblicklich",
        "Up to 1 gp" => "Bis 1 GM",
        "Over 1, up to 10 gp" => "Über 1 bis 10 GM",
        "Over 10, up to 100 gp" => "Über 10 bis 100 GM",
        "Over 100, up to 1,000 gp" => "Über 100 bis 1.000 GM",
        "Over 1,000, up to 5,000 gp" => "Über 1.000 bis 5.000 GM",
        "Over 5,000, up to 10,000 gp" => "Über 5.000 bis 10.000 GM",
        "Over 10,000, up to 25,000 gp" => "Über 10.000 bis 25.000 GM",
        "Over 25,000, up to 50,000 gp" => "Über 25.000 bis 50.000 GM",
        "Over 50,000, up to 100,000 gp" => "Über 50.000 bis 100.000 GM",
        "Over 100,000 gp" => "Über 100.000 GM",
        "Forest" => "Wald",
        "Jungle" => "Dschungel",
        "Mountains" => "Gebirge",
        "Hills" => "Hügel",
        "Plains" => "Ebenen",
        "Desert" => "Wüste",
        "Swamp" => "Sumpf",
        "Coast" => "Küste",
        "Water" => "Wasser",
        "Underground" => "Unterirdisch",
        "Urban" => "Stadt",
        "Ruins" => "Ruinen",
        "Sky" => "Himmel",
        "Another plane" => "Andere Ebene",
        "Cold" => "Kalt",
        "Temperate" => "Gemäßigt",
        "Warm" => "Warm",
        "Abjuration" => "Bannmagie",
        "Acquired" => "Erworben",
        "Alternate" => "Alternative Klassen",
        "Base" => "Basisklassen",
        "Cantrips" => "Zaubertricks",
        "Colossal" => "Kolossal",
        "Combat" => "Kampf",
        "Conjuration" => "Beschwörung",
        "Core" => "Grundklassen",
        "Core Rulebook races" => "Völker des Grundregelwerks",
        "Core races" => "Grundvölker",
        "Core races (Advanced Race Guide)" => "Grundvölker (Völkerkompendium)",
        "Curse" => "Fluch",
        "Diminutive" => "Winzig",
        "Disease" => "Krankheit",
        "Divination" => "Erkenntnismagie",
        "Enchantment" => "Verzauberung",
        "Evocation" => "Hervorrufung",
        "Featured races" => "Besondere Völker",
        "Fine" => "Mini",
        "Fortitude" => "Zähigkeit",
        "Gargantuan" => "Gigantisch",
        "General" => "Allgemein",
        "Huge" => "Riesig",
        "Hybrid" => "Hybridklassen",
        "Inherited" => "Angeboren",
        "Item Creation" => "Erschaffung von Gegenständen",
        "Item creation" => "Erschaffung von Gegenständen",
        "Large" => "Groß",
        "Magical" => "Magisch",
        "Mechanical" => "Mechanisch",
        "Medium" => "Mittelgroß",
        "Metamagic" => "Metamagie",
        "Monster races" => "Monströse Völker",
        "Monsters" => "Monster",
        "NPC" => "NSC",
        "NPCs" => "NSC",
        "Necromancy" => "Nekromantie",
        "No save" => "Kein Rettungswurf",
        "Occult" => "Okkulte Klassen",
        "Other races" => "Weitere Völker",
        "Other slots" => "Andere Ausrüstungsplätze",
        "Poison" => "Gift",
        "Simple" => "Einfach",
        "Small" => "Klein",
        "Technological" => "Technologisch",
        "Tiny" => "Sehr klein",
        "Transmutation" => "Verwandlung",
        "Unchained" => "Entfesselte Klassen",
        "Uncommon races" => "Ungewöhnliche Völker",
        "Universalist" => "Universal",
        "Will" => "Wille",
        _ => english,
    };
    language.text(english, german)
}

pub(super) fn facet_matches(language: UiLanguage, field: &str, english: &str, query: &str) -> bool {
    use cast_iron_search::normalize;
    let translated = facet(language, field, english);
    normalize(english).contains(query)
        || (translated != english && normalize(translated).contains(query))
}

pub(super) fn group_heading(language: UiLanguage, key: GroupKey) -> String {
    if language == UiLanguage::English {
        return key.heading();
    }
    match key {
        GroupKey::Rating(Some(rating)) => format!("HG {}", rating.display()),
        GroupKey::Rating(None) => "Ohne HG".into(),
        GroupKey::Price(None) => "Ohne festen Preis".into(),
        GroupKey::Price(Some(_)) => facet(language, "price_band", &key.heading()).to_owned(),
        GroupKey::Letter(_) => key.heading(),
    }
}
