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
                { "t": "paragraph", "content": [{ "t": "text", "v": "The bell chimes once." }] },
                { "t": "heading", "level": 2, "anchor": "sounds", "content": [{ "t": "text", "v": "Sounds" }] },
                { "t": "paragraph", "content": [{ "t": "text", "v": "A high note." }] }
            ]
        },
        {
            "id": "ref/lantern", "kind": "item", "title": "Paper Lantern",
            "source_ids": ["fixture"], "body": [], "provenance": [], "license_refs": [],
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
    let (_, entries) = english_base(&base).unwrap();
    let digest = review_digest(entries.get(&EntryId::parse("ref/bell").unwrap()).unwrap()).unwrap();
    let source = dir.join("source");
    let de = dir.join("de");
    let ja = dir.join("ja");
    let mut german = json!({
        "title": "Blechglocke",
        "display": { "benefit": "Die Glocke klingt einmal." },
        "sections": { "sounds": { "title": "Klang", "body": [{
            "type": "table",
            "headings": [[{"type": "text", "text": "Klang"}]],
            "rows": [[[{"type": "link", "target": "ref/bell", "anchor": "sounds", "label": "Hoher Ton"}]]]
        }]}}
    });
    edit(&source, "de", &digest, "ref/bell", &german);
    compile(&base, &source, &de).unwrap();
    check(&base, &de).unwrap();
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
            "body": [{"type": "paragraph", "content": [{"type": "link", "target": "ref/lantern", "label": "紙の灯籠"}]}]
        }),
    );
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

    edit(&source, "de", &"0".repeat(64), "ref/bell", &german);
    let stale = dir.join("stale");
    compile(&base, &source, &stale).unwrap();
    check(&base, &stale).unwrap();
    let manifest: Value =
        serde_json::from_slice(&read(&stale.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["coverage"]["stale"], 1);
    assert_eq!(manifest["coverage"]["translated_entries"], 0);
    assert_eq!(manifest["coverage"]["sections"], 0);

    german["sections"]["sounds"]["body"][0]["rows"][0][0][0]["anchor"] = json!("absent");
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
