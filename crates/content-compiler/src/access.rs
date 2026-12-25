//! `access.json` (phynics/cast-iron#1168): the `access` of the corpus entries, apart from the
//! library entries.

use cast_iron_corpus::Corpus;
use cast_iron_schema::access::{AccessIndex, AccessStrength};

/// The index and the line of the compiler notes; `None` when no entry has a mark.
pub fn take(corpus: &Corpus) -> Option<(AccessIndex, String)> {
    // The corpus map is sorted by id.
    let entries: Vec<_> = corpus
        .entries
        .values()
        .filter(|stored| !stored.access.is_empty())
        .map(|stored| (stored.entry.id.clone(), stored.access.clone()))
        .collect();
    if entries.is_empty() {
        return None;
    }
    let counts = AccessStrength::ALL.map(|strength| {
        let count = entries
            .iter()
            .flat_map(|(_, marks)| marks)
            .filter(|mark| mark.strength == strength)
            .count();
        format!("{count} {}", strength.slug())
    });
    let note = format!(
        "access: {} entries; marks: {}",
        entries.len(),
        counts.join(", ")
    );
    Some((AccessIndex { entries }, note))
}
