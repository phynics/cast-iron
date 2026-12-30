use super::*;
use cast_iron_schema::{ManifestFile, SCHEMA_VERSION, manifest_check::REQUIRED_FILES};
use serde_json::{Value, json};

fn english(dir: &Path) {
    let version = "vfixture";
    let shard = "entries/fixture.json";
    let records = br#"[
        {
            "id": "ref/bell", "kind": "feat", "title": "Tin Bell",
            "source_ids": ["fixture"], "provenance": [], "license_refs": [],
            "fields": { "kind": "feat", "benefit": "The bell chimes once." },
            "body": [
                { "t": "stat_block", "rows": [] },
                { "t": "paragraph", "content": [{ "t": "text", "v": "The bell chimes once." }] },
                { "t": "heading", "level": 2, "anchor": "sounds", "content": [{ "t": "text", "v": "Sounds" }] },
                { "t": "stat_block", "rows": [] },
                { "t": "table",
                  "head": [{"cells": [{"header": true, "content": [{"t": "text", "v": "Sound"}]},
                                       {"header": true, "content": [{"t": "text", "v": "Indicator"}]}]}],
                  "body": [{"cells": [{"content": [{"t": "text", "v": "High note"}]},
                                       {"content": [{"t": "link", "target": "ref/lantern", "anchor": "glow", "c": [{"t": "text", "v": "Paper Lantern"}]}]}]},
                           {"cells": [{"content": [{"t": "text", "v": "2 m"}]},
                                       {"content": [{"t": "text", "v": "2d4+1 "}, {"t": "link", "target": "ref/lantern", "c": [{"t": "text", "v": "Lantern"}]}]}]}] }
            ]
        },
        {
            "id": "ref/lantern", "kind": "item", "title": "Paper Lantern",
            "source_ids": ["fixture"], "provenance": [], "license_refs": [],
            "body": [{"t": "heading", "level": 2, "anchor": "glow", "content": [{"t": "text", "v": "Glow"}]}],
            "fields": { "kind": "none" }
        }
    ]"#;
    fs::create_dir_all(dir.join(version).join("entries")).unwrap();
    let files: Vec<_> = REQUIRED_FILES
        .into_iter()
        .chain([shard])
        .map(|name| {
            let path = format!("{version}/{name}");
            let payload = if name == shard {
                records.as_slice()
            } else {
                &[]
            };
            fs::write(dir.join(&path), payload).unwrap();
            ManifestFile {
                path,
                bytes: payload.len() as u64,
                sha256: hash(payload),
                gzip: None,
            }
        })
        .collect();
    let manifest = ContentManifest {
        schema_version: SCHEMA_VERSION,
        content_version: version.into(),
        total_bytes: files.iter().map(|f| f.bytes).sum(),
        files,
        entry_count: 2,
        datasets: vec![],
        corpus_tag: None,
        corpus_date: None,
        releases: vec![],
    };
    fs::write(dir.join("manifest.json"), json(&manifest).unwrap()).unwrap();
}

fn edit(dir: &Path, locale: &str, digest: &str, target: &str, content: &Value) {
    fs::create_dir_all(dir.join("records")).unwrap();
    fs::write(dir.join("pack.toml"), format!(
        "format_version = 1\nlocale = {locale:?}\nrevision = \"1\"\n[notices]\noriginal = \"Original test fixture\"\n"
    )).unwrap();
    fs::write(dir.join("records/bell.translation"), format!(
        "+++\ntarget = {target:?}\nsource_locator = \"handwritten/bell\"\nsource_revision = \"1\"\nedition = \"fixture\"\nrights_basis = \"original\"\nnotice = \"original\"\nreview = \"reviewed\"\nenglish_sha256 = {digest:?}\n+++\n{content}\n"
    )).unwrap();
}

#[test]
fn original_language_packs_round_trip_and_fail_closed() {
    let dir = crate::tests::temp_tree("language-packs");
    let base = dir.join("english");
    english(&base);
    let (_, _, entries) = english_base(&base).unwrap();
    let digest = review_digest(entries.get(&EntryId::parse("ref/bell").unwrap()).unwrap()).unwrap();
    let source = dir.join("source");
    let de = dir.join("de");
    let ja = dir.join("ja");
    let mut german: Value = serde_json::from_str(include_str!(
        "../../../../scripts/fixtures/foundry-conversion/bell-overlay.json"
    ))
    .unwrap();
    german["title"] = json!("Blechglocke");
    german["display"] = json!({"benefit": "Die Glocke klingt einmal."});
    edit(&source, "de", &digest, "ref/bell", &german);
    compile(&base, &source, &de).unwrap();
    check(&base, &de).unwrap();
    let manifest: Manifest = parse(&de, &read(&de.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(
        serde_json::to_value(manifest.coverage).unwrap()["translated_entries"],
        1
    );
    let mut context = Vec::new();
    conversion_context(&base, &mut context).unwrap();
    let context: Vec<Value> = String::from_utf8(context)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(context[1]["english_sha256"], digest);
    assert_eq!(context[2]["headings"], json!([["glow", 0]]));
    let repeat = dir.join("repeat");
    compile(&base, &source, &repeat).unwrap();
    for name in ["manifest.json", RECORDS] {
        assert_eq!(read(&de.join(name)), read(&repeat.join(name)));
    }
    edit(
        &source,
        "ja",
        &digest,
        "ref/bell",
        &json!({
            "title": "ブリキの鐘",
            "body": [{"type": "list", "ordered": false, "items": [[{"type": "paragraph", "content": [{"type": "link", "target": "ref/lantern", "label": "紙の灯籠"}, {"type": "break"}, {"type": "text", "text": "明かり"}]}]]}]
        }),
    );
    let lantern_digest = review_digest(
        entries
            .get(&EntryId::parse("ref/lantern").unwrap())
            .unwrap(),
    )
    .unwrap();
    let bell = source.join("records/bell.translation");
    let bell_source = read(&bell).unwrap();
    edit(
        &source,
        "ja",
        &lantern_digest,
        "ref/lantern",
        &json!({"title": "紙の灯籠"}),
    );
    let lantern = fs::read_to_string(&bell)
        .unwrap()
        .replace("reviewed", "draft");
    fs::write(source.join("records/a-lantern.translation"), lantern).unwrap();
    fs::write(bell, bell_source).unwrap();
    compile(&base, &source, &ja).unwrap();
    check(&base, &ja).unwrap();
    for pack in [&de, &ja] {
        let path = pack.join(RECORDS);
        let payload = read(&path).unwrap();
        let records: Vec<Record> = parse(&path, &payload).unwrap();
        assert_eq!(json(&records).unwrap(), payload);
    }
    let payload = read(&ja.join(RECORDS)).unwrap();
    assert!(String::from_utf8_lossy(&payload).contains("紙の灯籠"));

    let ordered: Value = serde_json::from_slice(&payload).unwrap();
    assert_eq!(ordered[0]["metadata"]["target"], "ref/bell");
    assert_eq!(ordered[1]["metadata"]["target"], "ref/lantern");
    let ja_manifest: Value =
        serde_json::from_slice(&read(&ja.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(ja_manifest["coverage"]["translated_entries"], 1);
    assert_eq!(ja_manifest["coverage"]["draft"], 1);
    assert_eq!(ja_manifest["coverage"]["titles"], 1);
    fs::remove_file(source.join("records/a-lantern.translation")).unwrap();
    let invalid_pack = dir.join("invalid-pack");
    fs::create_dir(&invalid_pack).unwrap();
    let mut invalid_manifest = ja_manifest.clone();
    invalid_manifest["coverage"]["draft"] = json!(0);
    fs::write(
        invalid_pack.join("manifest.json"),
        json(&invalid_manifest).unwrap(),
    )
    .unwrap();
    fs::write(invalid_pack.join(RECORDS), &payload).unwrap();
    assert!(
        check(&base, &invalid_pack)
            .unwrap_err()
            .contains("coverage does not match")
    );

    let mut reordered: Vec<Record> = parse(Path::new(RECORDS), &payload).unwrap();
    reordered.reverse();
    let reordered = json(&reordered).unwrap();
    invalid_manifest["files"] = json!([inventory(&reordered)]);
    fs::write(
        invalid_pack.join("manifest.json"),
        json(&invalid_manifest).unwrap(),
    )
    .unwrap();
    fs::write(invalid_pack.join(RECORDS), reordered).unwrap();
    assert!(
        check(&base, &invalid_pack)
            .unwrap_err()
            .contains("unsorted target")
    );

    let other = dir.join("different-base");
    english(&other);
    let other_path = other.join("manifest.json");
    let mut bytes = read(&other_path).unwrap();
    bytes.push(b'\n');
    fs::write(&other_path, bytes).unwrap();
    assert!(
        check(&other, &ja)
            .unwrap_err()
            .contains("different English manifest")
    );
    fs::write(ja.join(RECORDS), b"[]").unwrap();
    assert!(
        check(&base, &ja)
            .unwrap_err()
            .contains("size or hash mismatch")
    );

    edit(&source, "de", &digest, "ref/bell", &german);
    let edited_base = dir.join("edited-english");
    english(&edited_base);
    let manifest_path = edited_base.join("manifest.json");
    let mut english_manifest: ContentManifest =
        parse(&manifest_path, &read(&manifest_path).unwrap()).unwrap();
    let shard = english_manifest
        .files
        .iter_mut()
        .find(|file| file.path.ends_with("entries/fixture.json"))
        .unwrap();
    let shard_path = edited_base.join(&shard.path);
    let changed = fs::read_to_string(&shard_path)
        .unwrap()
        .replace("Tin Bell", "New Bell");
    assert_eq!(changed.len() as u64, shard.bytes);
    shard.sha256 = hash(changed.as_bytes());
    fs::write(shard_path, changed).unwrap();
    fs::write(manifest_path, json(&english_manifest).unwrap()).unwrap();
    let stale = dir.join("stale");
    compile(&edited_base, &source, &stale).unwrap();
    check(&edited_base, &stale).unwrap();
    let manifest: Value =
        serde_json::from_slice(&read(&stale.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["coverage"]["stale"], 1);
    assert_eq!(manifest["coverage"]["translated_entries"], 0);
    assert_eq!(manifest["coverage"]["sections"], 0);

    german["sections"]["sounds"]["body"][0]["rows"][0][1][0]["anchor"] = json!("absent");
    edit(&source, "de", &digest, "ref/bell", &german);
    let invalid = dir.join("invalid");
    assert!(
        compile(&base, &source, &invalid)
            .unwrap_err()
            .contains("unknown English link anchor")
    );
    edit(
        &source,
        "de",
        &digest,
        "ref/missing",
        &json!({"title": "Glocke"}),
    );
    assert!(
        compile(&base, &source, &invalid)
            .unwrap_err()
            .contains("unknown permanent English ID")
    );
    edit(
        &source,
        "de",
        &digest,
        "ref/bell",
        &json!({"title": "Glocke"}),
    );
    fs::copy(
        source.join("records/bell.translation"),
        source.join("records/copy.translation"),
    )
    .unwrap();
    assert!(
        compile(&base, &source, &invalid)
            .unwrap_err()
            .contains("duplicate target")
    );
    assert!(!invalid.exists());
    fs::remove_dir_all(&dir).unwrap();
}
