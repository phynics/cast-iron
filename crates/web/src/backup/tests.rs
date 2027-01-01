use super::*;

const FIRST: &str = include_str!("format-1.json");

fn id(id: &str) -> EntryId {
    EntryId::parse(id).unwrap()
}

/// A library with four books, one alias and one entry.
fn here<R>(run: impl FnOnce(&Here<'_>) -> R) -> R {
    let canonical = |stored: &EntryId| match stored.as_str() {
        "legacy/fireball" => id("ref/spell/fireball"),
        _ => stored.clone(),
    };
    let kind =
        |entry: &EntryId| (entry.as_str() == "ref/spell/fireball").then_some(EntryKind::Spell);
    run(&Here {
        books: vec!["core", "apg", "game-mastery-guide", "third"],
        canonical: &canonical,
        kind: &kind,
    })
}

fn star(id: &str, kind: &str, at: f64) -> String {
    to_json(&serde_json::json!({
        "entry_id": id, "title_snapshot": "A \"title\"", "kind": kind, "added_at": at,
    }))
}

/// Text, because the order of the keys that `json!` gives depends on the features of other crates.
fn weapons(names: &[&str]) -> String {
    let weapon = |(id, name): (usize, &&str)| {
        format!(r#"{{"id":{id},"profile":{{"name":"{name}","base":"1d6"}}}}"#)
    };
    let weapons: Vec<String> = (1..).zip(names).map(weapon).collect();
    format!(
        r#"{{"version":2,"current":0,"characters":[{{"id":0,"last_id":9,"values":{{}},"weapons":[{}]}}]}}"#,
        weapons.join(",")
    )
}

fn classes(count: u32) -> String {
    let mut classes = fractional_bonuses::saved::Classes::default();
    for _ in 0..count {
        classes.add(None);
    }
    classes.text()
}

fn device(stars: &[String], meta: &[(&str, String)]) -> Device {
    Device {
        stars: stars.to_vec(),
        meta: meta
            .iter()
            .map(|(key, value)| (key.to_string(), value.clone()))
            .collect(),
    }
}

/// A device with something of every kind.
fn full() -> Device {
    let cleric = include_str!("../spellcasting/version-1.1.0.json");
    device(
        &[
            star("ref/spell/fireball", "spell", 2.0),
            star("ref/rule/not-in-this-library", "rule", 1.0),
        ],
        &[
            (store::KEY_THEME, "\"dark\"".into()),
            (store::KEY_SPELL_DENSITY, "\"compact\"".into()),
            (store::KEY_AUTO_UPDATE_CHECK, "false".into()),
            (store::KEY_DISABLED_BOOKS, r#"["apg","gone"]"#.into()),
            (store::KEY_KNOWN_THIRD_PARTY, r#"["third"]"#.into()),
            (
                store::KEY_ATTACK_ROUTINE,
                to_json(&weapons(&["Axe", "Bow"])),
            ),
            (store::KEY_SPELLCASTING, to_json(cleric.trim_end())),
            (store::KEY_FRACTIONAL_BONUSES, to_json(&classes(2))),
            (
                "tool:encounters",
                to_json(r#"{"version":1,"list":[{"b":1,"a":2}]}"#),
            ),
        ],
    )
}

fn file(device: &Device) -> String {
    here(|here| write(device, here, "1.4.0", "2026-12-25"))
}

fn planned(text: &str, device: &Device) -> Plan {
    here(|here| plan(&read(text).unwrap(), device, here))
}

/// What the store does with a plan.
fn restored(plan: &Plan, device: &Device) -> Device {
    let mut next = device.clone();
    next.stars
        .extend(plan.stars.iter().map(|(_, row)| row.clone()));
    for value in plan.writes.iter().flat_map(|write| &write.values) {
        next.meta.insert(value.key.clone(), value.after.clone());
    }
    next
}

fn lines(plan: &Plan) -> Vec<String> {
    let line = |line: &Line| format!("{}: {}", line.label, line.text);
    plan.lines.iter().map(line).collect()
}

#[test]
fn a_new_device_gets_everything_and_a_second_restore_changes_nothing() {
    let old = full();
    let text = file(&old);
    let empty = Device::default();
    let first = planned(&text, &empty);
    let shown = lines(&first);
    assert_eq!(shown[0], "Stars: 2 new");
    assert_eq!(shown[1], "Books: Turns off 1, 1 not in this library");
    assert_eq!(shown[2], "Attack routine: 2 weapons");
    assert!(
        shown[3].starts_with("Spellcasting: ") && shown[3].contains(" and a previous worksheet")
    );
    assert_eq!(
        shown[4..],
        [
            "Fractional bonuses: 2 classes",
            "Encounters: Kept for a newer app version",
            "Automatic update check: Off",
            "Spell rows: Compact",
            "Theme: Dark",
        ]
    );
    assert!(first.left_out.is_empty());

    let new = restored(&first, &empty);
    for (key, value) in &old.meta {
        // Which third-party books the profile has seen is not a choice, and not in the file.
        if key != store::KEY_KNOWN_THIRD_PARTY {
            assert_eq!(new.meta.get(key), Some(value), "{key}");
        }
    }
    assert_eq!(new.stars.len(), 2);
    let second = planned(&text, &new);
    assert_eq!(
        (second.lines, second.stars, second.writes),
        Default::default()
    );
    // Nor does a file change the device that saved it, or its own copy.
    assert!(planned(&text, &old).lines.is_empty());
    assert!(planned(&file(&new), &new).lines.is_empty());
}

#[test]
fn heading_stars_survive_restore_and_undo_independently_of_the_parent() {
    let parent = star("ref/spell/fireball", "spell", 2.0);
    let text = file(&device(
        &[
            parent.clone(),
            star("legacy/fireball#effect", "spell", 3.0),
            star("ref/spell/fireball#effect-2", "spell", 4.0),
        ],
        &[],
    ));
    let old = device(&[parent], &[]);
    let plan = planned(&text, &old);
    let new = restored(&plan, &old);
    assert_eq!(plan.stars.len(), 2);
    assert!(planned(&file(&new), &new).lines.is_empty());
    let undo = plan.into_undo();
    assert_eq!(
        undo.stars_to_remove(&new),
        ["ref/spell/fireball#effect", "ref/spell/fireball#effect-2"]
    );
    assert_eq!(
        read(&text.replace("#effect", "#")).unwrap_err(),
        Refusal::Damaged
    );
}

#[test]
fn stars_are_added_by_what_their_id_means_now() {
    let text = file(&device(
        &[
            star("legacy/fireball", "rule", 5.0),
            star("ref/spell/fireball", "spell", 4.0),
            star("ref/vehicle/airship", "vehicle", 3.0),
        ],
        &[],
    ));
    let plan = planned(&text, &Device::default());
    let ids: Vec<_> = plan.stars.iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(ids, ["ref/spell/fireball", "ref/vehicle/airship"]);
    // The library says the kind, and a kind that this version does not know is kept.
    assert!(plan.stars[0].1.contains(r#""kind":"spell""#));
    assert!(plan.stars[1].1.contains(r#""kind":"vehicle""#));

    // A star under the old id is the same star, and those of the device stay.
    let old = device(
        &[
            star("legacy/fireball", "spell", 1.0),
            star("ref/feat/dodge", "feat", 1.0),
        ],
        &[],
    );
    let plan = planned(&text, &old);
    assert_eq!(lines(&plan), ["Stars: 1 new"]);
}

#[test]
fn books_take_the_state_of_the_file_and_an_unknown_book_keeps_its_own() {
    let plan_for = |books: &str, off: &str, known: &str| {
        let text = format!(r#"{{"cast_iron_backup":1,"books":{books}}}"#);
        let meta = [
            (store::KEY_DISABLED_BOOKS, off.to_string()),
            (store::KEY_KNOWN_THIRD_PARTY, known.to_string()),
        ];
        planned(&text, &device(&[], &meta))
    };
    // `third` came with a later library than that of the file.
    let plan = plan_for(
        r#"{"on":["core"],"off":["apg"]}"#,
        r#"["core","third"]"#,
        r#"["third"]"#,
    );
    assert_eq!(lines(&plan), ["Books: Turns on 1, turns off 1"]);
    let off = |plan: &Plan| plan.writes[0].values[0].after.clone();
    assert_eq!(off(&plan), r#"["apg","third"]"#);
    assert_eq!(plan.writes[0].values.len(), 1);

    // A book that is on in the file stays on when a later library brings it.
    let plan = plan_for(r#"{"on":["later"],"off":[]}"#, "[]", r#"["third"]"#);
    assert_eq!(lines(&plan), ["Books: 1 not in this library"]);
    assert_eq!(plan.writes[0].values[1].after, r#"["later","third"]"#);

    // The state of a merged tree goes to the book that holds it now.
    let merged = r#"{"on":["game-mastery-guide"],"off":["gamemastery-guide"]}"#;
    assert_eq!(
        off(&plan_for(merged, "[]", "[]")),
        r#"["game-mastery-guide"]"#
    );
}

#[test]
fn a_tool_is_replaced_with_a_word_and_never_by_nothing() {
    let attack = |record: String| device(&[], &[(store::KEY_ATTACK_ROUTINE, to_json(&record))]);
    let three = file(&attack(weapons(&["Axe", "Bow", "Club"])));
    let two = attack(weapons(&["Axe", "Bow"]));
    let of = |plan: &Plan| lines(plan).join("; ");
    assert_eq!(
        of(&planned(&three, &two)),
        "Attack routine: 3 weapons, replaces 2 weapons"
    );
    // Nothing in the file, and nothing on the device.
    let nothing = attack(attack_routine::Roster::default().record());
    assert_eq!(of(&planned(&file(&nothing), &two)), "");
    assert_eq!(of(&planned(&three, &nothing)), "Attack routine: 3 weapons");
    assert_eq!(of(&planned(r#"{"cast_iron_backup":1}"#, &two)), "");
    // Another character on screen is no other work.
    let shown = file(&two).replace(r#""current":0"#, r#""current":7"#);
    assert_eq!(of(&planned(&shown, &two)), "");
    let broken = attack("{broken".into());
    assert!(of(&planned(&three, &broken)).ends_with("replaces data that can’t be read"));

    let other = |record: &str| device(&[], &[("tool:encounters", to_json(record))]);
    let text = file(&other(r#"{"a":1}"#));
    assert_eq!(
        of(&planned(&text, &other(r#"{"a":2}"#))),
        "Encounters: Kept for a newer app version, replaces the one here"
    );
}

#[test]
fn a_backup_holds_every_encounter() {
    use crate::encounter::{Cr, saved::Encounters};
    let mut saved = Encounters::default();
    for name in ["Crypt door", "Hill ambush", ""] {
        saved.add();
        saved.open_mut().set_name(name.into());
        saved.add_by_cr("Pit", Cr::ONE, 2);
    }
    let old = device(
        &[],
        &[(store::KEY_ENCOUNTER_BUILDER, to_json(&saved.text()))],
    );
    let empty = Device::default();
    let plan = planned(&file(&old), &empty);
    assert_eq!(plan.lines[0].label, "Encounter");
    assert_eq!(plan.lines[0].text, "3 encounters");
    let new = restored(&plan, &empty);
    let text: String = parse(&new.meta[store::KEY_ENCOUNTER_BUILDER]).unwrap();
    assert_eq!(Encounters::parse(&text), Ok(saved));
}

#[test]
fn a_backup_holds_the_alternate_traits_of_every_race() {
    let mut saved = crate::picks::Picks::default();
    saved.set(
        "ref/race/elf",
        vec!["ref/racial-trait/elf/fleet-footed".into()],
    );
    saved.set("ref/race/human", vec!["ref/racial-trait/human/gone".into()]);
    let old = device(&[], &[(store::KEY_RACIAL_TRAITS, to_json(&saved.text()))]);
    let empty = Device::default();
    let plan = planned(&file(&old), &empty);
    assert_eq!(plan.lines[0].label, "Alternate racial traits");
    assert_eq!(plan.lines[0].text, "2 races");
    let new = restored(&plan, &empty);
    let text: String = parse(&new.meta[store::KEY_RACIAL_TRAITS]).unwrap();
    assert_eq!(crate::picks::Picks::parse(&text), Ok(saved));
}

/// The rule of the tools: a record with a field that this version does not know is not taken, so
/// that no later write drops the field.
#[test]
fn what_this_version_cannot_read_is_left_out_and_named() {
    let text = file(&full())
        .replace(
            r#""version":2,"current":0"#,
            r#""version":2,"luck":1,"current":0"#,
        )
        .replace(
            r#""theme": "dark""#,
            "\"theme\": \"sepia\",\n    \"text_size\": 3",
        )
        .replace("\n  \"stars\"", "\n  \"house_rules\": [],\n  \"stars\"");
    let plan = planned(&text, &Device::default());
    assert_eq!(
        plan.left_out,
        ["Attack routine", "Text size", "Theme", "House rules"]
    );
    assert!(!lines(&plan).iter().any(|line| line.starts_with("Attack")));
    assert!(plan.writes.iter().all(|write| write.label != "Theme"));

    // A damaged record on the device goes into the file as a text and comes out as it was.
    let broken = device(&[], &[(store::KEY_SPELLCASTING, to_json("{broken \"\n"))]);
    let backup = read(&file(&broken)).unwrap();
    assert_eq!(backup.tools["spellcasting"], "{broken \"\n");
}

#[test]
fn a_damaged_cut_empty_huge_or_wrong_file_is_refused() {
    let good = file(&full());
    assert!(read(&good).is_ok());
    assert!(read(&format!("\u{feff}{good}")).is_ok());
    // A file that was cut anywhere, also in the middle of a character.
    let end = good.trim_end().len();
    for at in 0..end {
        let cut = String::from_utf8_lossy(&good.as_bytes()[..at]);
        assert!(read(&cut).is_err(), "cut at {at}");
    }
    assert_eq!(read(&good[..end - 1]).unwrap_err(), Refusal::Damaged);
    assert_eq!(read(&good[..200]).unwrap_err(), Refusal::Damaged);
    for empty in ["", " \n", "\u{feff}"] {
        assert_eq!(read(empty).unwrap_err(), Refusal::Empty);
    }
    assert_eq!(
        read(&" ".repeat(MAX_BYTES + 1)).unwrap_err(),
        Refusal::TooLarge
    );
    for other in [
        "{}",
        "[]",
        "null",
        "\u{fffd}PNG",
        r#"{"version":3,"worksheet":{}}"#,
    ] {
        assert_eq!(read(other).unwrap_err(), Refusal::NotABackup, "{other}");
    }
    let deep = format!(r#"{{"cast_iron_backup":1,"tools":{}"#, "[".repeat(100_000));
    assert_eq!(read(&deep).unwrap_err(), Refusal::Damaged);

    for (from, to) in [
        (r#""cast_iron_backup": 1"#, r#""cast_iron_backup": "1""#),
        (r#""cast_iron_backup": 1"#, r#""cast_iron_backup": 0"#),
        ("ref/spell/fireball", "ref/spell/Fire ball"),
        (r#""kind":"spell""#, r#""kind":4"#),
        (r#""added":2.0"#, r#""added":1e999"#),
        (r#""added":2.0"#, r#""added":null"#),
        (r#""on":["#, r#""on":[1,"#),
        (r#""encounters""#, r#""../encounters""#),
        ("2026-12-25", "2026\"-12-25"),
        (r#""stars": ["#, r#""stars": {"#),
    ] {
        assert!(good.contains(from), "{from}");
        let bad = good.replacen(from, to, 1);
        assert_eq!(read(&bad).unwrap_err(), Refusal::Damaged, "{to}");
    }
    let newer = r#"{"cast_iron_backup":2,"stars":{"by":"another form"}}"#;
    assert_eq!(read(newer).unwrap_err(), Refusal::Newer);
}

#[test]
fn a_restore_goes_back_but_not_over_later_work() {
    let old = device(
        &[star("ref/feat/dodge", "feat", 1.0)],
        &[
            (store::KEY_DISABLED_BOOKS, r#"["core"]"#.into()),
            (store::KEY_ATTACK_ROUTINE, to_json(&weapons(&["Club"]))),
        ],
    );
    let plan = planned(&file(&full()), &old);
    let mut now = restored(&plan, &old);
    let undo = plan.into_undo();
    let (back, stay) = undo.split(&now);
    assert!(stay.is_empty());
    let back = |key: &str| {
        let value = back.iter().find(|value| value.key == key).unwrap();
        value.before.clone()
    };
    assert_eq!(back(store::KEY_DISABLED_BOOKS), Some(r#"["core"]"#.into()));
    assert_eq!(
        back(store::KEY_ATTACK_ROUTINE),
        Some(to_json(&weapons(&["Club"])))
    );
    // An open page takes over a record without work. It would keep what it shows if the record went.
    let empty: String = parse(&back(store::KEY_FRACTIONAL_BONUSES).unwrap()).unwrap();
    let read = |key: &str| TOOLS.iter().find(|tool| tool.key == key).unwrap().read;
    assert!(
        read(store::KEY_FRACTIONAL_BONUSES)(&empty)
            .unwrap()
            .summary
            .is_none()
    );
    assert_eq!(back(store::KEY_THEME), Some("\"system\"".into()));
    assert_eq!(back("tool:encounters"), None);
    assert_eq!(undo.stars_to_remove(&now).len(), 2);

    // The reader adds a weapon, turns on a book, and stars an entry again.
    now.meta.insert(
        store::KEY_ATTACK_ROUTINE.into(),
        to_json(&weapons(&["Axe", "Bow", "Net"])),
    );
    now.meta
        .insert(store::KEY_DISABLED_BOOKS.into(), "[]".into());
    now.stars.retain(|row| !row.contains("fireball"));
    now.stars.push(star("ref/spell/fireball", "spell", 9.0));
    let (back, stay) = undo.split(&now);
    assert_eq!(stay, ["Books", "Attack routine"]);
    assert!(
        back.iter()
            .all(|value| value.key != store::KEY_KNOWN_THIRD_PARTY)
    );
    assert_eq!(undo.stars_to_remove(&now), ["ref/rule/not-in-this-library"]);
}

#[test]
fn each_tool_has_an_empty_record_that_it_reads() {
    for tool in &TOOLS {
        let empty: String = parse(&empty_record(tool.key).unwrap()).unwrap();
        assert!(
            (tool.read)(&empty).unwrap().summary.is_none(),
            "{}",
            tool.name
        );
    }
}

/// The file that the first version with a backup wrote. It must stay readable: add a file for a new
/// format, and never change this one.
#[test]
fn the_first_format_reads() {
    let plan = planned(FIRST, &Device::default());
    assert_eq!(plan.left_out, Vec::<String>::new());
    assert_eq!(plan.stars.len(), 2);
    assert_eq!(plan.writes.len(), 8);
    // The writer still gives the same text for the same data.
    assert_eq!(file(&full()), FIRST);
}

// ---- every key is in or out -----------------------------------------------------------------

/// The keys that a backup leaves out. The decision file has the reasons.
const OUT: &[&str] = &[
    // The library, which the app downloads.
    store::KEY_ACTIVE_LIBRARY,
    store::KEY_PENDING_INSTALL,
    // What the reader has read and looked for.
    store::KEY_RECENT,
    store::KEY_CONTINUE_POINTS,
    store::KEY_RECENT_SEARCHES,
    store::KEY_SAVED_SEARCHES,
    // Measurements of this device, and the last update check.
    store::KEY_DIAGNOSTICS,
    store::KEY_UPDATE_CHECK,
    // Marks of what this profile has gone through once.
    store::KEY_CACHE_CLEANUP,
    store::KEY_BOOK_DEFAULTS,
    store::KEY_THIRD_PARTY_NOTICE,
    store::KEY_ID_MIGRATION,
    store::KEY_BOOK_SOURCE_MIGRATION,
    // `localStorage` and `sessionStorage`: copies of the theme and the density, the launches, the
    // place of a page that closed, and the places for Back.
    "cast-iron-theme",
    "cast-iron-spell-density",
    "cast-iron.launches",
    "cast-iron.launch-counted",
    "cast-iron.reading-place",
    "cast-iron.places",
    // The interface language stays with the receiving device.
    "cast-iron-ui-language",
];

/// The names and values of the constants in the source of the app that name a stored record.
fn keys_in_the_source() -> Vec<(String, String)> {
    fn walk(folder: &std::path::Path, found: &mut Vec<(String, String)>) {
        for file in std::fs::read_dir(folder).unwrap() {
            let path = file.unwrap().path();
            if path.is_dir() {
                walk(&path, found);
            } else if path.extension().is_some_and(|end| end == "rs") {
                for line in std::fs::read_to_string(&path).unwrap().lines() {
                    let line = line.trim_start().trim_start_matches("pub ");
                    let line = line.trim_start_matches("pub(crate) ");
                    let Some((name, value)) = line
                        .strip_prefix("const ")
                        .and_then(|line| line.split_once(": &str = \""))
                    else {
                        continue;
                    };
                    if name.split('_').any(|word| word == "KEY") {
                        let value = value.split('"').next().unwrap();
                        found.push((name.to_string(), value.to_string()));
                    }
                }
            }
        }
    }
    let mut found = Vec::new();
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    walk(&source, &mut found);
    found
}

#[test]
fn every_stored_key_is_in_a_backup_or_left_out_on_purpose() {
    let keys = keys_in_the_source();
    assert!(keys.len() > 20, "the constants were not found: {keys:?}");
    for (name, key) in &keys {
        assert_ne!(
            is_in(key),
            OUT.contains(&key.as_str()),
            "{name} ({key}) must be in backup.rs or in OUT, and in the decision file"
        );
        // A tool must have its row, so that the list of a restore can say what is in it.
        if key.starts_with(TOOL_PREFIX) && key != TOOL_PREFIX {
            assert!(TOOLS.iter().any(|tool| tool.key == key), "{name}");
        }
    }
    // A record that came later is in the decision of its feature.
    let decision = [
        include_str!("../../../../docs/decisions/2026-12-25-one-backup-file-for-a-readers-data.md"),
        include_str!("../../../../docs/decisions/2026-12-26-alternate-racial-traits-in-a-cart.md"),
        include_str!("../../../../docs/decisions/2026-12-26-library-cache-cleanup.md"),
        include_str!("../../../../docs/decisions/2026-12-28-local-saved-searches.md"),
        include_str!("../../../../docs/decisions/2027-01-01-interface-language-is-device-local.md"),
    ]
    .concat();
    for (name, key) in &keys {
        assert!(decision.contains(&format!("`{key}`")), "{name} ({key})");
    }
}

#[test]
fn equal_counts_do_not_authorize_different_writes() {
    let text = file(&full());
    let make = |name: &str, entry: &str| {
        planned(
            &text,
            &device(
                &[star(entry, "spell", 1.0)],
                &[(store::KEY_ATTACK_ROUTINE, to_json(&weapons(&[name])))],
            ),
        )
    };
    let first = make("Club", "ref/spell/fireball");
    for changed in [
        make("Blade", "ref/spell/fireball"),
        make("Club", "ref/rule/not-in-this-library"),
    ] {
        assert_eq!(first.lines, changed.lines);
        assert_ne!(first, changed);
    }
}

#[test]
fn reject_a_book_that_is_both_on_and_off_even_if_unknown() {
    let text = r#"{"cast_iron_backup":1,"books":{"on":["new"],"off":["new"]}}"#;
    assert_eq!(read(text).unwrap_err(), Refusal::Damaged);
}
