//! The optional keys of afflictions and traps (#670): read, write and drift, in the stat block
//! form and in the bold paragraph form.

use cast_iron_corpus::{Config, Stored, find_drift, read_entry, write_entry};
use std::path::PathBuf;

fn text(kind: &str, fields: &str, body: &str, tags: &str) -> String {
    format!(
        "+++\nid = \"ref/{kind}/a\"\nkind = \"{kind}\"\ntitle = \"A\"\nsource_ids = [\"core-rulebook\"]\n{tags}\n[fields]\nkind = \"none\"\n{fields}+++\n\n{body}"
    )
}

fn load(kind: &str, fields: &str, body: &str) -> Stored {
    let tags = if kind == "affliction" {
        "tags = [\"poison\"]\n"
    } else {
        ""
    };
    let text = text(kind, fields, body, tags);
    let path = PathBuf::from(format!("entries/{kind}/a.md"));
    let entry = read_entry(&path, &text, &Config::default()).unwrap();
    Stored {
        entry,
        path,
        text,
        block_lines: vec![],
    }
}

/// The fields that drift, in the order they are compared.
fn drifts(stored: &Stored) -> Vec<&'static str> {
    find_drift(stored).iter().map(|d| d.field).collect()
}

const AFFLICTION_BLOCK: &str = "::: statblock\nType: poison\nContracted: injury\nSave: Fortitude DC 14\nOnset: 1 minute\nFrequency: 1/round for 4 rounds\nEffect: 1d2 Dex damage\nCure: 1 save\n:::\n";
const AFFLICTION_PARAGRAPHS: &str = "**Type:** Poison (Sting-injury)\n\n**Save:** Fortitude DC 14\n\n**Onset:** 1 minute\n\n**Frequency:** 1/round for 4 rounds\n\n**Effect:** 1d2 Dex damage\n\n**Cure:** 1 save\n";
const TRAP_BLOCK: &str = "::: statblock\nType: mechanical\nCR: 1/3\nPerception: DC 20\nDisable Device: DC 25\nTrigger: location\nReset: repair\nEffect: Atk +15.\n:::\n";
const TRAP_PARAGRAPHS: &str = "**Type:** Magic\n\n**Challenge rating:** 3\n\n**Perception DC:** 27\n\n**Disable Device DC:** 28\n\n**Trigger:** proximity (alarm)\n\n**Effect:** spell effect\n\n**Reset:** none\n";

fn affliction_fields(delivery: &str) -> String {
    format!(
        "affliction_type = \"poison\"\ndelivery = \"{delivery}\"\nsave = \"Fortitude DC 14\"\nonset = \"1 minute\"\nfrequency = \"1/round for 4 rounds\"\ncure = \"1 save\"\n"
    )
}

const TRAP_BLOCK_FIELDS: &str = "trap_type = \"mechanical\"\ncr = \"1/3\"\nperception_dc = 20\ndisable_device_dc = 25\ntrigger = \"location\"\nreset = \"repair\"\n";
const TRAP_PARAGRAPH_FIELDS: &str = "trap_type = \"magic\"\ncr = \"3\"\nperception_dc = 27\ndisable_device_dc = 28\ntrigger = \"proximity (alarm)\"\nreset = \"none\"\n";

#[test]
fn keys_round_trip_and_matching_rows_do_not_drift() {
    for (kind, fields, body) in [
        ("affliction", affliction_fields("injury"), AFFLICTION_BLOCK),
        (
            "affliction",
            affliction_fields("Sting-injury"),
            AFFLICTION_PARAGRAPHS,
        ),
        ("trap", TRAP_BLOCK_FIELDS.to_string(), TRAP_BLOCK),
        ("trap", TRAP_PARAGRAPH_FIELDS.to_string(), TRAP_PARAGRAPHS),
    ] {
        let stored = load(kind, &fields, body);
        assert_eq!(write_entry(&stored.entry, &Config::default()), stored.text);
        assert_eq!(find_drift(&stored), vec![], "{body}");
    }
}

#[test]
fn absent_keys_are_not_written_and_not_compared() {
    for (kind, body) in [
        ("affliction", AFFLICTION_BLOCK),
        ("affliction", AFFLICTION_PARAGRAPHS),
        ("trap", TRAP_BLOCK),
        ("trap", TRAP_PARAGRAPHS),
    ] {
        let stored = load(kind, "", body);
        assert!(stored.entry.affliction.is_none() && stored.entry.trap.is_none());
        assert_eq!(write_entry(&stored.entry, &Config::default()), stored.text);
        assert_eq!(find_drift(&stored), vec![]);
    }
}

#[test]
fn a_changed_row_names_the_field() {
    for (body, delivery) in [
        (AFFLICTION_BLOCK, "injury"),
        (AFFLICTION_PARAGRAPHS, "Sting-injury"),
    ] {
        let changed = body.replace("1/round for 4", "1/round for 6");
        let stored = load("affliction", &affliction_fields(delivery), &changed);
        assert_eq!(drifts(&stored), ["frequency"]);
        let wrong = affliction_fields("contact").replace("DC 14", "DC 15");
        assert_eq!(
            drifts(&load("affliction", &wrong, body)),
            ["delivery", "save"]
        );
    }
    for (body, fields) in [
        (TRAP_BLOCK, TRAP_BLOCK_FIELDS),
        (TRAP_PARAGRAPHS, TRAP_PARAGRAPH_FIELDS),
    ] {
        let wrong = fields
            .replace("cr = \"", "cr = \"1")
            .replace("perception_dc = 2", "perception_dc = 3");
        let wrong = wrong.replace("cr = \"11/3\"", "cr = \"1/2\"");
        assert_eq!(
            drifts(&load("trap", &wrong, body)),
            ["cr", "perception_dc"],
            "{body}"
        );
    }
}

#[test]
fn a_drug_states_its_save_and_delivery_in_its_own_rows() {
    let body = "**Type:** ingested\n\n**Addiction:** minor\n\n**Fortitude DC:** 14\n\n**Price:** 25 gp\n\n**Damage:** Wisdom 1d2\n";
    let fields = "affliction_type = \"poison\"\ndelivery = \"ingested\"\nsave = \"Fortitude DC 14\"\naddiction = \"minor\"\nprice = \"25 gp\"\ndamage = \"Wisdom 1d2\"\n";
    assert_eq!(find_drift(&load("affliction", fields, body)), vec![]);
}

#[test]
fn a_madness_reads_the_first_version_only() {
    let body = "**Type** greater madness; **Save DC** 22\\\n**Onset** immediate\n\n### Original rules\n\n**Type** insanity; **Save** Will DC 20\\\n**Onset** 1 day\n";
    let fields = "affliction_type = \"insanity\"\nsave = \"DC 22\"\nonset = \"immediate\"\n";
    let text = text("affliction", fields, body, "tags = [\"insanity\"]\n");
    let entry = read_entry(
        &PathBuf::from("entries/affliction/a.md"),
        &text,
        &Config::default(),
    )
    .unwrap();
    let stored = Stored {
        entry,
        path: "entries/affliction/a.md".into(),
        text,
        block_lines: vec![],
    };
    assert_eq!(find_drift(&stored), vec![]);
}

#[test]
fn the_type_must_agree_with_the_tag() {
    let stored = load("affliction", "affliction_type = \"curse\"\n", "Body.\n");
    let found = find_drift(&stored);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].source, "type tag");
}

#[test]
fn a_key_of_the_other_kind_or_a_wrong_value_is_refused() {
    for (kind, fields, message) in [
        (
            "affliction",
            "reset = \"none\"\n",
            "unexpected field `reset`",
        ),
        ("trap", "onset = \"1 day\"\n", "unexpected field `onset`"),
        ("trap", "perception_dc = \"20\"\n", "must be a whole number"),
        ("trap", "cr = \"+1\"\n", "unreadable challenge rating"),
    ] {
        let text = text(kind, fields, "Body.\n", "");
        let path = PathBuf::from(format!("entries/{kind}/a.md"));
        let error = read_entry(&path, &text, &Config::default()).unwrap_err();
        assert!(error.to_string().contains(message), "{error}");
    }
}
