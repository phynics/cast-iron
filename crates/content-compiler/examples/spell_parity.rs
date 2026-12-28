//! Run through `cargo xtask spell-parity`, which verifies both libraries and the pin.
//! The candidate build only ever writes under target/spell-parity.

use cast_iron_content_compiler::{corpus_build, pipeline, publish};
use cast_iron_corpus::{Corpus, printed_rows::refusals_tsv, spell_rows};
use cast_iron_schema::{EntryKind, TypedFields};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Default)]
struct Counts {
    present: usize,
    different: usize,
    refused: usize,
}

/// Compare before any indexes are built. Keep the corpus-only summary for lists.json.
/// Never use a format 4 value as a fallback for a missing or unreadable row.
fn replace_spells(corpus: &mut Corpus) -> Result<(), String> {
    let mut counts: BTreeMap<&str, Counts> = BTreeMap::new();
    let mut refused = Vec::new();
    let mut spells = 0;
    let mut exact = 0;
    for stored in corpus.entries.values_mut() {
        let entry = &mut stored.entry;
        if entry.kind != EntryKind::Spell {
            continue;
        }
        let TypedFields::Spell(old) = &mut entry.fields else {
            return Err(format!("{} has no spell fields", entry.id));
        };
        spells += 1;
        let before = refused.len();
        let mut new = spell_rows::read(&entry.id, &entry.body, &mut refused);
        new.summary = old.summary.clone();
        // The summary is not a printed row. Compare only the keys that ship in an entry.
        let expected = serde_json::json!(old);
        let derived = serde_json::json!(new);
        for key in [
            "school",
            "subschools",
            "descriptors",
            "levels",
            "casting_time",
            "components",
            "range",
            "effects",
            "duration",
            "saving_throw",
            "spell_resistance",
        ] {
            let count = counts.entry(key).or_default();
            if !expected[key].is_null() {
                count.present += 1;
            }
            if expected[key] != derived[key] {
                count.different += 1;
                println!(
                    "{} {key}: format 4 = {}, body = {}",
                    entry.id, expected[key], derived[key]
                );
            }
        }
        if before == refused.len() && *old == new {
            exact += 1;
        }
        *old = new;
    }
    for row in &refused {
        let key = spell_rows::field(&row.label).unwrap_or("unrecognized row or block");
        counts.entry(key).or_default().refused += 1;
    }
    if !refused.is_empty() {
        print!("{}", refusals_tsv(&refused));
    }
    println!("field\tpresent in format 4\tdifferent\trefused rows");
    for (field, count) in counts {
        println!(
            "{field}\t{}\t{}\t{}",
            count.present, count.different, count.refused
        );
    }
    println!("{exact}/{spells} spells match exactly without refusals");
    if spells == 0 || exact != spells {
        return Err("spell parity failed, no candidate library written".into());
    }
    Ok(())
}

fn compile() -> Result<(), pipeline::Failure> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [dir, published, slots, legacy, tag] = args.as_slice() else {
        return Err("run cargo xtask spell-parity".to_string().into());
    };
    let mut corpus = Corpus::load(Path::new(dir)).map_err(|errors| pipeline::Failure {
        lines: errors.iter().map(ToString::to_string).collect(),
    })?;
    replace_spells(&mut corpus)?;
    let target = Path::new("target/spell-parity");
    let lock = publish::OutLock::acquire(&target.join("content"))?;
    publish::recover_out(&lock)?;
    let library = corpus_build::build_loaded(
        corpus,
        Some(Path::new(published)),
        Some(Path::new(slots)),
        Some(Path::new(legacy)),
        (!tag.is_empty()).then_some(tag.as_str()),
    )?;
    pipeline::package(library, &lock, &target.join("reports"))?;
    Ok(())
}

fn main() -> Result<(), String> {
    // Use the same stack as cast-iron-compile for deeply nested bodies.
    std::thread::Builder::new()
        .stack_size(256 * 1024 * 1024)
        .spawn(compile)
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|_| "spell parity thread failed")?
        .map_err(|failure| failure.lines.join("\n"))
}
