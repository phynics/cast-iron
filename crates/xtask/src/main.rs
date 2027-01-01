//! Repository automation. Run `cargo xtask help`.

mod aon_coverage;
mod docs_index;
mod feature_map;
mod language_pack;
mod legacy_sections;
mod library_site;
mod notices;
mod single_file;
mod stylesheet;

use base64::{Engine, engine::general_purpose::STANDARD};
use cast_iron_corpus::Changelog;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const HELP: &str = "\
cargo xtask <command>

  fetch-sources              Download the pinned plain-text corpus (cast-iron-data) into
                             .cache/sources, verified by tree hash (see sources/corpus.toml)
  corpus-tree-hash <dir>     Print the tree hash of a directory (the pin algorithm in sources/corpus.toml)
  content                    Compile the library from the pinned corpus into generated/content;
                             fails when an id in sources/published-ids.txt stops resolving
  spell-parity               Compare spell bodies with format 4 and rebuild under target/spell-parity
                             for a byte comparison with generated/content (run content first)
  published-ids              Add the ids of generated/content to sources/published-ids.txt
  published-books            Append the books of the pinned corpus that have no slot yet to
                             sources/published-books.txt (`content` fails until you do)
  legacy-sections --books <books.json> --catalog <catalog.json> [--check]
                             Write sources/legacy-sections.json from the books.json and
                             catalog.json of a published library: the stable anchor of every
                             row that its chapter pages rendered, by positional anchor. Run once,
                             for the last library that made positional anchors (corpus v0.1.31)
  aon-coverage [--check]     Write docs/research/aon-path-coverage.{md,tsv}: every canonical entry
                             of the pinned corpus without an Archives of Nethys path, with
                             per-kind matched/missing/total counts. --check writes nothing and
                             fails when the committed files differ. Reads the corpus only
  check-book-slots [--base REF]
                             Fail unless sources/published-books.txt keeps every id line that
                             REF (default origin/main) has, in place; only appends are allowed
  decode-catalog             Decode catalog.bin from stdin to JSON using the client reader
  entries-round-trip [dir]   Read every entry shard of a compiled library (default
                             generated/content) with the client's reader, write it again and
                             fail unless the bytes match. `content` runs it after the compile
  stat-blocks [dir]          Lay out the statistics of every entry of a compiled library (default
                             generated/content) as the client does and fail when a word or a link
                             is lost, drawn twice or drawn under another label. `content` runs it after
                             the compile
  language-pack digest <english dir> <entry id>
                             Print the English review digest for an entry
  language-pack conversion-context <english dir>
                             Export verified English entries, review digests and section keys as JSON lines
  language-pack compile <english dir> <source dir> <new output dir>
                             Compile editable records against an exact English library
  language-pack check <english dir> <pack dir>
                             Verify an offline pack against an exact English library
  language-pack compile-pilot <english dir> <source dir> <new local output dir>
                             Compile the chunked local pilot, including draft records.
  language-pack check-pilot <english dir> <pack dir>
                             Verify the pilot and report stored and decoded sizes.
  language-pack compile-provisional <english dir> <source dir> <new local output dir>
  language-pack check-provisional <english dir> <pack dir>
  language-pack lookup-pilot <english dir> <pack dir> <title>
                             Verify the pilot and match a whole title in either language.
  build-site                 Build dist/ from generated/content (dist/content gets the manifest
                             and the stored .gz files only). Every address in dist/ is
                             relative, so the site runs in any folder of a host
  library-site <site.tar>    Write dist/ for a library release: the released site from its archive
                             (cast-iron-site-v<version>.tar of the workspace version), with the
                             library of generated/content as its content/. Nothing else changes
                             (docs/releasing.md)
  single-file                Build Prepared Cast Iron: the app and the library of generated/content
                             as one HTML file that opens from disk,
                             target/single-file/prepared-cast-iron-<version>.html. It does not
                             touch dist/ (docs/releasing.md)
  search-golden              Regenerate crates/search/tests/golden/canonical-top50.txt (the top-50
                             ranking of 50 queries) from generated/content, for the pinned
                             corpus. Run it in every corpus-pin PR, after `content`, and read the
                             diff for ranking regressions. The queries are the file's `query:` lines
  size-budget                Fail when the library (measured from the manifest of generated/content:
                             the stored size, and the largest decoded file) or the WASM binary in
                             dist/ is larger than sources/size-budget.toml allows (run after
                             build-site)
  stamp-shell                Stamp dist/sw.js with the app shell file list and version
  corpus-check <dir> [--drift-report <file>]
                             Read a plain-text corpus and validate ids, paths, sources,
                             and licences; exits non-zero and names the file and line.
                             Fails on fields-versus-body disagreements (drift)
  corpus-fmt <dir> [--check] Rewrite every corpus file into its canonical form, or with --check
                             list the first differing line of each file that is not canonical
  corpus-migrate <dir>       Apply registered migrations (formats 1 to 3 require v1.4.0)
  decisions-index            Render the index of docs/decisions/ (by area) into target/docs-index/decisions.md;
                             nothing is committed or overwritten
  status-index               Render the index of docs/status/ into target/docs-index/status.md
  check                      Run fmt, clippy, tests, the feature-map check, the decisions, status and
                             changelog checks, and the AoN coverage check
";

type Result<T = ()> = std::result::Result<T, String>;

fn decode_catalog() -> Result {
    let mut data = Vec::new();
    std::io::stdin()
        .read_to_end(&mut data)
        .map_err(|e| e.to_string())?;
    let catalog = cast_iron_schema::Catalog::decode_binary(&data)?;
    serde_json::to_writer(std::io::stdout().lock(), &catalog).map_err(|e| e.to_string())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("fetch-sources") => fetch_sources(),
        Some("corpus-tree-hash") => corpus_tree_hash(&args[1..]),
        Some("content") => content(&args[1..]),
        Some("spell-parity") if args.len() == 1 => spell_parity(),
        Some("decode-catalog") if args.len() == 1 => decode_catalog(),
        Some("entries-round-trip") => match &args[1..] {
            [] => entries_round_trip(&root().join("generated/content")),
            [dir] => entries_round_trip(Path::new(dir)),
            _ => Err("usage: entries-round-trip [content dir]".into()),
        },
        Some("language-pack") => language_pack::command(&args[1..]),
        Some("stat-blocks") => match &args[1..] {
            [] => stat_blocks(&root().join("generated/content")),
            [dir] => stat_blocks(Path::new(dir)),
            _ => Err("usage: stat-blocks [content dir]".into()),
        },
        Some("published-ids") => published_ids(),
        Some("published-books") => published_books(),
        Some("legacy-sections") => legacy_sections::run(&args[1..]),
        Some("aon-coverage") => aon_coverage::run(&args[1..]),
        Some("check-book-slots") => check_book_slots(&args[1..]),
        Some("build-site") => build_site(&args[1..]),
        Some("library-site") => library_site::run(&args[1..]),
        Some("single-file") => build_single_file(&args[1..]),
        Some("search-golden") => search_golden(&args[1..]),
        Some("size-budget") => size_budget(&args[1..]),
        Some("stamp-shell") => finish_shell(&root().join("dist")),
        Some("corpus-check") => corpus_check(&args[1..]),
        Some("corpus-fmt") => corpus_fmt(&args[1..]),
        Some("corpus-migrate") => cast_iron_corpus::cli::run_migrate(&args[1..]),
        Some("decisions-index") => docs_index::decisions_index(&root()),
        Some("status-index") => docs_index::status_index(&root()),
        Some("check") => check(),
        Some("help") | None => {
            print!("{HELP}");
            Ok(())
        }
        Some(other) => Err(format!("unknown command {other:?}\n\n{HELP}")),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn run(program: &str, args: &[&str]) -> Result {
    println!("$ {program} {}", args.join(" "));
    let status = Command::new(program)
        .args(args)
        .current_dir(root())
        .status()
        .map_err(|e| format!("cannot start {program}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{program} {} failed: {status}", args.join(" ")))
    }
}

/// `cargo install` writes to `~/.cargo/bin`, which is not on every PATH.
fn trunk_program() -> String {
    if Command::new("trunk").arg("--version").output().is_ok() {
        return "trunk".into();
    }
    match std::env::var("HOME") {
        Ok(home) => format!("{home}/.cargo/bin/trunk"),
        Err(_) => "trunk".into(),
    }
}

/// Reads `key = "value"` from a TOML file without a TOML parser in this tool.
fn toml_string(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let (name, value) = line.split_once('=')?;
        (name.trim() == key).then(|| value.trim().trim_matches('"').to_string())
    })
}

fn fetch_sources() -> Result {
    fetch_corpus()
}

/// The pinned plain-text corpus: `sources/corpus.toml`.
struct CorpusPin {
    repository: String,
    tag: Option<String>,
    commit: String,
    tree_sha256: String,
}

fn read_corpus_pin() -> Result<CorpusPin> {
    let path = root().join("sources/corpus.toml");
    let text =
        fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let field = |key: &str| -> Result<String> {
        toml_string(&text, key)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| format!("sources/corpus.toml has no {key}"))
    };
    let pin = CorpusPin {
        repository: field("repository")?,
        tag: toml_string(&text, "tag").filter(|value| !value.is_empty()),
        commit: field("commit")?.to_ascii_lowercase(),
        tree_sha256: field("tree_sha256")?.to_ascii_lowercase(),
    };
    let hex_of = |value: &str, length: usize| {
        value.len() == length && value.bytes().all(|byte| byte.is_ascii_hexdigit())
    };
    if !hex_of(&pin.commit, 40) {
        return Err("sources/corpus.toml commit must be 40 hexadecimal characters".into());
    }
    if !hex_of(&pin.tree_sha256, 64) {
        return Err("sources/corpus.toml tree_sha256 must be 64 hexadecimal characters".into());
    }
    Ok(pin)
}

fn corpus_cache() -> PathBuf {
    root().join(".cache/sources/cast-iron-data")
}

/// The tree hash that `sources/corpus.toml` pins: SHA-256 over one line per regular file,
/// `<sha256 of the contents>  <relative path>\n`, in byte order of the path, with `/`
/// separators and no leading `./`. It is the hash of
/// `find . -type f | sed 's|^\./||' | LC_ALL=C sort | xargs sha256sum`, so the
/// pin does not depend on archive bytes, which GitHub does not promise to keep stable.
/// A symbolic link or other special file is an error.
fn tree_hash(dir: &Path) -> Result<String> {
    let mut paths = Vec::new();
    collect_tree(dir, dir, &mut paths)?;
    paths.sort();
    let mut listing = Sha256::new();
    for (relative, path) in &paths {
        let bytes = fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        listing.update(format!("{}  {relative}\n", hex(&Sha256::digest(&bytes))));
    }
    Ok(hex(&listing.finalize()))
}

fn collect_tree(base: &Path, dir: &Path, found: &mut Vec<(String, PathBuf)>) -> Result {
    for item in fs::read_dir(dir).map_err(|e| format!("cannot read {}: {e}", dir.display()))? {
        let item = item.map_err(|e| e.to_string())?;
        let path = item.path();
        let kind = item.file_type().map_err(|e| e.to_string())?;
        if kind.is_dir() {
            collect_tree(base, &path, found)?;
        } else if kind.is_file() {
            let relative = path
                .strip_prefix(base)
                .map_err(|e| e.to_string())?
                .components()
                .map(|part| {
                    part.as_os_str()
                        .to_str()
                        .map(str::to_owned)
                        .ok_or_else(|| format!("non-UTF-8 path under {}", base.display()))
                })
                .collect::<Result<Vec<_>>>()?
                .join("/");
            found.push((relative, path));
        } else {
            return Err(format!(
                "{} is not a regular file or directory; the tree hash does not allow links",
                path.display()
            ));
        }
    }
    Ok(())
}

fn corpus_tree_hash(args: &[String]) -> Result {
    match args {
        [dir] => {
            println!("{}", tree_hash(Path::new(dir))?);
            Ok(())
        }
        _ => Err("usage: corpus-tree-hash <dir>".into()),
    }
}

fn tree_hash_mismatch(what: &str, expected: &str, actual: &str) -> String {
    format!(
        "{what} tree hash mismatch: sources/corpus.toml pins {expected}, found {actual}.\n\
         The pinned commit must yield exactly the pinned files. If you bumped the pin on purpose, \
         update tree_sha256 with `cargo xtask corpus-tree-hash <extracted dir>`."
    )
}

/// Downloads the pinned corpus commit into `.cache/sources/cast-iron-data` and verifies the
/// tree hash. The cache is replaced only after the new tree verifies.
fn fetch_corpus() -> Result {
    let pin = read_corpus_pin()?;
    let target = corpus_cache();
    if target.is_dir() && tree_hash(&target).is_ok_and(|found| found == pin.tree_sha256) {
        println!("Corpus {} is already present", pin.commit);
        return Ok(());
    }
    let repo = pin.repository.trim_end_matches('/');
    let name = repo
        .strip_prefix("https://github.com/")
        .filter(|rest| rest.split('/').count() == 2 && !rest.contains(".."))
        .ok_or("sources/corpus.toml repository must be an https://github.com/<owner>/<name> URL")?;
    let parent = target.parent().ok_or("invalid cache target")?;
    fs::create_dir_all(parent).map_err(|e| format!("cannot create cache parent: {e}"))?;
    let unique = format!(
        "{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    );
    let stage = parent.join(format!(".cast-iron-data-stage-{unique}"));
    let archive = parent.join(format!(".cast-iron-data-{unique}.tar.gz"));
    let url = format!("https://codeload.github.com/{name}/tar.gz/{}", pin.commit);
    let archive_str = archive.to_str().ok_or("non-UTF-8 archive path")?;
    let operation = (|| -> Result {
        run("curl", &["-fsSL", "--retry", "3", "-o", archive_str, &url])?;
        fs::create_dir(&stage).map_err(|e| format!("cannot create staging directory: {e}"))?;
        let stage_str = stage.to_str().ok_or("non-UTF-8 staging path")?;
        run(
            "tar",
            &["xzf", archive_str, "--strip-components=1", "-C", stage_str],
        )?;
        let actual = tree_hash(&stage)?;
        if actual != pin.tree_sha256 {
            return Err(tree_hash_mismatch(
                "downloaded corpus",
                &pin.tree_sha256,
                &actual,
            ));
        }
        Ok(())
    })();
    let _ = fs::remove_file(&archive);
    if let Err(error) = operation {
        let _ = fs::remove_dir_all(&stage);
        return Err(error);
    }
    let backup = parent.join(format!(".cast-iron-data-old-{unique}"));
    let had_target = target.exists();
    if had_target {
        fs::rename(&target, &backup).map_err(|e| format!("cannot preserve existing cache: {e}"))?;
    }
    if let Err(error) = fs::rename(&stage, &target) {
        if had_target {
            let _ = fs::rename(&backup, &target);
        }
        let _ = fs::remove_dir_all(&stage);
        return Err(format!("cannot activate downloaded cache: {error}"));
    }
    if had_target {
        fs::remove_dir_all(&backup)
            .map_err(|e| format!("new cache is active but old cache cleanup failed: {e}"))?;
    }
    println!("Fetched corpus {}", pin.commit);
    Ok(())
}

/// Fails unless the cached corpus is exactly the pinned tree.
fn verify_corpus_cache() -> Result {
    let pin = read_corpus_pin()?;
    let target = corpus_cache();
    if !target.is_dir() {
        return Err(
            "the pinned corpus is not in .cache/sources/cast-iron-data; run `cargo xtask fetch-sources`"
                .into(),
        );
    }
    let actual = tree_hash(&target)?;
    if actual != pin.tree_sha256 {
        return Err(format!(
            "{}\nRun `cargo xtask fetch-sources` to replace the cache.",
            tree_hash_mismatch("cached corpus", &pin.tree_sha256, &actual)
        ));
    }
    Ok(())
}

/// Compiles the library from the pinned corpus into `generated/content`.
fn content(args: &[String]) -> Result {
    if let Some(argument) = args.first() {
        return Err(format!(
            "unknown argument {argument:?} for content\nusage: content"
        ));
    }
    verify_corpus_cache()?;
    let tag = read_corpus_pin()?.tag.unwrap_or_default();
    run(
        "cargo",
        &[
            "run",
            "--quiet",
            "--release",
            "--package",
            "cast-iron-content-compiler",
            "--bin",
            "cast-iron-compile",
            "--",
            "--corpus",
            ".cache/sources/cast-iron-data",
            "--out",
            "generated/content",
            "--reports",
            "generated/reports",
            "--published",
            PUBLISHED_IDS,
            "--book-slots",
            PUBLISHED_BOOKS,
            "--legacy-sections",
            legacy_sections::TABLE,
            "--corpus-tag",
            &tag,
        ],
    )?;
    // The compiler wrote the library. Read every entry back through the client's reader.
    entries_round_trip(&root().join("generated/content"))?;
    stat_blocks(&root().join("generated/content"))
}

/// Recompile with only the printed spell fields replaced, away from generated/.
/// Identical manifests cover all entry shards, the spell lists and the search index.
/// Verify both layers of each file before trusting those hashes.
fn spell_parity() -> Result {
    verify_corpus_cache()?;
    let tag = read_corpus_pin()?.tag.unwrap_or_default();
    let baseline = root().join("generated/content");
    let candidate = root().join("target/spell-parity/content");
    let files = verify_generated_content(&baseline)
        .map_err(|e| format!("{e}\nrun `cargo xtask content` first"))?;
    run(
        "cargo",
        &[
            "run",
            "--quiet",
            "--release",
            "--package",
            "cast-iron-content-compiler",
            "--example",
            "spell_parity",
            "--",
            ".cache/sources/cast-iron-data",
            PUBLISHED_IDS,
            PUBLISHED_BOOKS,
            legacy_sections::TABLE,
            &tag,
        ],
    )?;
    verify_generated_content(&candidate)?;
    let manifest = |path: &Path| fs::read(path.join("manifest.json")).map_err(|e| e.to_string());
    if manifest(&baseline)? != manifest(&candidate)? {
        return Err("the spell candidate and generated/content manifests differ".into());
    }
    println!("Spell parity: identical manifest and {files} verified files, stored and decoded");
    Ok(())
}

/// The decoded bytes of the library file that `file` lists in `content`.
///
/// A plain row is the file at its path. A gzip row (schema 8) has its decoded file at the logical
/// path in `generated/content`, which holds both layers; a library that has only the stored file
/// (a copy of `dist/content`, or of a released site) is decoded from the `.gz` file. Neither
/// result is checked against the manifest here: `verify_generated_content` does that.
fn read_library_file(content: &Path, file: &cast_iron_schema::ManifestFile) -> Result<Vec<u8>> {
    let read = |path: &str| {
        let path = content.join(path);
        fs::read(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))
    };
    if file.gzip.is_none() {
        return read(&file.path);
    }
    if content.join(file.logical_path()).is_file() {
        return read(file.logical_path());
    }
    let mut decoded = Vec::new();
    flate2::read::GzDecoder::new(read(&file.path)?.as_slice())
        .read_to_end(&mut decoded)
        .map_err(|e| format!("{}: cannot decode the gzip file: {e}", file.path))?;
    Ok(decoded)
}

/// Reads every `entries/*.json` shard of the library in `content` as the client does
/// (`Vec<RuleEntry>`), writes it again, and fails unless the bytes are the same.
///
/// The reader of `Block`, `Inline` and `TypedFields` is written by hand and requires the tag to
/// be the first key (`crates/schema/src/tagged.rs`). Its unit tests use small values; this runs
/// it on every entry of a real library. A shard the reader refuses, or reads into something that
/// writes differently, fails here and not on a reader's device. `content` runs it on the library
/// it just compiled; `cargo xtask entries-round-trip <dir>` runs it on any library on disk, such
/// as a retained copy of a released one.
fn entries_round_trip(content: &Path) -> Result {
    let manifest_path = content.join("manifest.json");
    let manifest: cast_iron_schema::ContentManifest = serde_json::from_slice(
        &fs::read(&manifest_path)
            .map_err(|e| format!("cannot read {}: {e}", manifest_path.display()))?,
    )
    .map_err(|e| format!("{} is not a content manifest: {e}", manifest_path.display()))?;
    let mut shards = 0usize;
    let mut entries = 0usize;
    for file in &manifest.files {
        if !file.logical_path().contains("/entries/") {
            continue;
        }
        let path = content.join(file.logical_path());
        let written = read_library_file(content, file)?;
        let read: Vec<cast_iron_schema::RuleEntry> = serde_json::from_slice(&written)
            .map_err(|e| format!("{}: the entry reader refuses it: {e}", path.display()))?;
        let again = serde_json::to_vec(&read).map_err(|e| e.to_string())?;
        if again != written {
            let at = again
                .iter()
                .zip(&written)
                .position(|(a, b)| a != b)
                .unwrap_or(again.len().min(written.len()));
            return Err(format!(
                "{}: read and written again, the bytes differ from byte {at} ({} bytes on disk, {} written again)",
                path.display(),
                written.len(),
                again.len()
            ));
        }
        let hidden = read.iter().find(|entry| {
            let states = |weapon: &cast_iron_schema::WeaponFields| {
                !weapon.damage.is_empty() && !weapon.critical.is_empty()
            };
            entry.weapon.as_deref().is_some_and(states)
                && !cast_iron_schema::can_state_weapon(&entry.id)
        });
        if let Some(entry) = hidden {
            return Err(format!(
                "{} is a weapon that Attack routine cannot find: add its kind of id to `can_state_weapon` (crates/schema/src/equipment.rs)",
                entry.id
            ));
        }
        shards += 1;
        entries += read.len();
    }
    if shards == 0 {
        return Err(format!("{} lists no entry shard", manifest_path.display()));
    }
    println!(
        "entry round trip: {entries} entries in {shards} shards of schema {} read and written back byte for byte",
        manifest.schema_version
    );
    Ok(())
}

/// Lays out the statistics of every entry of the library in `content` as the client does, and
/// fails when a value is lost, drawn twice or drawn under the label of another row, or when a
/// heading stays without its text (#1013, #911). `stat_layout::faults` says what it does not see.
/// Headings that have nothing under them in the corpus are listed, and do not fail the check.
fn stat_blocks(content: &Path) -> Result {
    let manifest_path = content.join("manifest.json");
    let manifest: cast_iron_schema::ContentManifest = serde_json::from_slice(
        &fs::read(&manifest_path)
            .map_err(|e| format!("cannot read {}: {e}", manifest_path.display()))?,
    )
    .map_err(|e| format!("{} is not a content manifest: {e}", manifest_path.display()))?;
    let (mut blocks, mut rows) = (0usize, 0usize);
    let mut faults = Vec::new();
    let mut bare = Vec::new();
    for file in &manifest.files {
        if !file.logical_path().contains("/entries/") {
            continue;
        }
        let entries: Vec<cast_iron_schema::RuleEntry> =
            serde_json::from_slice(&read_library_file(content, file)?)
                .map_err(|e| format!("{}: {e}", file.logical_path()))?;
        for entry in &entries {
            for block in &entry.body {
                if let cast_iron_schema::Block::StatBlock { rows: own, .. } = block {
                    blocks += 1;
                    rows += own.len();
                }
            }
            bare.extend(
                cast_iron_schema::stat_layout::bare_headings(&entry.body)
                    .into_iter()
                    .map(|title| format!("  {}: {title}", entry.id)),
            );
            faults.extend(
                cast_iron_schema::stat_layout::faults(&entry.body)
                    .into_iter()
                    .map(|fault| format!("{}: {fault}", entry.id)),
            );
        }
    }
    if blocks == 0 {
        return Err(format!("{} has no stat block", manifest_path.display()));
    }
    if !faults.is_empty() {
        let shown = faults
            .iter()
            .take(40)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n");
        return Err(format!(
            "the layout of the stat blocks loses, repeats or mislabels values ({} findings):\n{shown}",
            faults.len()
        ));
    }
    if !bare.is_empty() {
        println!(
            "headings with nothing under them in the corpus: {}\n{}",
            bare.len(),
            bare.join("\n")
        );
    }
    println!(
        "stat blocks: the values of {rows} rows of {blocks} blocks are each drawn once, under their label"
    );
    Ok(())
}

/// Every id that a published library has used. `content` fails when one stops resolving.
const PUBLISHED_IDS: &str = "sources/published-ids.txt";

const PUBLISHED_IDS_HEADER: &str = "\
# Every id that a published Cast Iron library has used, one per line, sorted by byte order.
# A reader's bookmarks can hold any of them, so `cargo xtask content` fails when one no longer
# resolves to an entry, directly or through a row of `aliases.toml` in the corpus.
#
# Made by `cargo xtask published-ids` from a compiled library: every entry id in catalog.json and
# every `old` id in aliases.json. The legacy ids are those of the PSRD library; they match the
# frozen snapshot at the git tag psrd-last-buildable (sources/canonical/legacy-ids.json).
#
# The file only grows. After a library is published: run `cargo xtask content`, run
# `cargo xtask published-ids`, and commit the added lines. Never delete or edit a line.
";

/// Adds the ids of `generated/content` to `sources/published-ids.txt`, keeping the file sorted.
fn published_ids() -> Result {
    let content = root().join("generated/content");
    let manifest: serde_json::Value = read_json(&content.join("manifest.json"))?;
    let version = manifest["content_version"]
        .as_str()
        .ok_or("manifest.json has no content_version")?;
    let version_dir = content.join(version);
    let path = root().join(PUBLISHED_IDS);
    let existing = fs::read_to_string(&path).unwrap_or_default();
    let mut ids: std::collections::BTreeSet<String> = existing
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_string)
        .collect();
    let before = ids.len();
    let catalog = if manifest["schema_version"].as_u64().is_some_and(|v| v >= 9) {
        let data = fs::read(version_dir.join(cast_iron_schema::compact::CATALOG_FILE))
            .map_err(|e| e.to_string())?;
        cast_iron_schema::Catalog::decode_binary(&data)?
    } else {
        serde_json::from_value(read_json(&version_dir.join("catalog.json"))?)
            .map_err(|e| e.to_string())?
    };
    for entry in catalog.entries {
        ids.insert(entry.id.as_str().to_owned());
    }
    let aliases_path = version_dir.join("aliases.json");
    if aliases_path.is_file() {
        let aliases: serde_json::Value = read_json(&aliases_path)?;
        for list in ["entries", "retired"] {
            for row in aliases[list].as_array().into_iter().flatten() {
                ids.insert(
                    row["old"]
                        .as_str()
                        .ok_or("an alias has no old id")?
                        .to_string(),
                );
            }
        }
    }
    let header: String = if existing.starts_with('#') {
        existing
            .lines()
            .take_while(|line| line.starts_with('#'))
            .map(|line| format!("{line}\n"))
            .collect()
    } else {
        PUBLISHED_IDS_HEADER.to_string()
    };
    let mut text = header;
    for id in &ids {
        text.push_str(id);
        text.push('\n');
    }
    fs::write(&path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    println!(
        "{PUBLISHED_IDS}: {} ids ({} added)",
        ids.len(),
        ids.len() - before
    );
    Ok(())
}

/// Every book that a library has shipped, one id per line; the line number is the book's
/// permanent share slot (#408). `content` fails when a book of the corpus has no line.
const PUBLISHED_BOOKS: &str = "sources/published-books.txt";

const PUBLISHED_BOOKS_HEADER: &str = "\
# Every book id of a Cast Iron library, one per line. A book's slot is its position among the
# id lines, counted from 0. Share codes (the Books page, #408) name slots, so a code keeps its
# meaning when the library gains books or changes order. See
# docs/decisions/2026-11-16-book-share-codes.md.
#
# The file only grows, and its order is the data. `cargo xtask content` fails when a book of the
# pinned corpus has no line; run `cargo xtask published-books` and commit the added lines. Never
# edit, move or delete a line: that would change what every code already shared means.
# `cargo xtask check-book-slots` enforces this by comparing the file with its version on the
# base branch (CI runs it on every pull request, and `cargo xtask check` runs it against
# origin/main). A book that leaves the library keeps its line, and a code that names it is
# skipped on the receiver.
#
# The first lines are in Books order (tier, then oldest first), so a preset is a few runs of
# neighbouring slots and its code stays short. Later books are appended oldest first.
";

/// Appends the books of the pinned corpus that have no line in `sources/published-books.txt`,
/// oldest first (undated last, ties by id), after the lines that exist.
fn published_books() -> Result {
    verify_corpus_cache()?;
    let corpus = root().join(".cache/sources/cast-iron-data/publications.toml");
    let text = fs::read_to_string(&corpus)
        .map_err(|e| format!("cannot read {}: {e}", corpus.display()))?;
    let publications = cast_iron_corpus::read_publications(&corpus, &text)
        .map_err(|e| format!("{}: {e}", corpus.display()))?;
    let path = root().join(PUBLISHED_BOOKS);
    let existing = fs::read_to_string(&path).unwrap_or_default();
    let listed: std::collections::BTreeSet<&str> = existing
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect();
    let mut new: Vec<&cast_iron_corpus::Publication> = publications
        .iter()
        .filter(|publication| !listed.contains(publication.id.as_str()))
        .collect();
    new.sort_by(|a, b| {
        (a.publication_date.is_none(), &a.publication_date, &a.id).cmp(&(
            b.publication_date.is_none(),
            &b.publication_date,
            &b.id,
        ))
    });
    let mut text = if existing.is_empty() {
        PUBLISHED_BOOKS_HEADER.to_string()
    } else {
        existing.clone()
    };
    if !text.ends_with('\n') {
        text.push('\n');
    }
    for publication in &new {
        text.push_str(&publication.id);
        text.push('\n');
    }
    fs::write(&path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    println!(
        "{PUBLISHED_BOOKS}: {} books ({} added)",
        listed.len() + new.len(),
        new.len()
    );
    Ok(())
}

/// The id lines of a `published-books.txt`: everything except blank lines and `#` comments.
fn book_slot_lines(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect()
}

/// One line per way `current` breaks the slots that `base` established. Every id line of `base`
/// must be at the same position in `current`; `current` may only add lines at the end. Empty
/// when that holds, including when `current` equals `base`.
fn book_slot_problems(base: &str, current: &str) -> Vec<String> {
    let established = book_slot_lines(base);
    let now = book_slot_lines(current);
    let mut problems = Vec::new();
    for (slot, id) in established.iter().enumerate() {
        match now.get(slot) {
            Some(found) if found == id => {}
            Some(found) => {
                let moved = now.iter().position(|line| line == id);
                problems.push(match moved {
                    Some(at) => format!(
                        "slot {slot} was {id:?}, now {found:?}; {id:?} moved to slot {at} (a reorder)"
                    ),
                    // The next established line took its place: the line was deleted.
                    None if established.get(slot + 1) == Some(found) => format!(
                        "slot {slot} ({id:?}) was removed, so every later slot moved up"
                    ),
                    None => format!("slot {slot} was {id:?}, now {found:?} (a replacement)"),
                });
            }
            None => problems.push(format!("slot {slot} ({id:?}) was removed")),
        }
    }
    problems
}

/// Reads what `git ls-tree --name-only <base> -- <path>` said: `true` when the file is in the
/// base's tree, `false` when the base has no such file (the change that introduces it), and an
/// error for any git failure, with git's own message.
fn baseline_present(success: bool, stdout: &str, stderr: &str, base: &str) -> Result<bool> {
    if !success {
        return Err(format!(
            "check-book-slots: cannot list the tree of {base} ({}); fetch it, or pass a base that is here",
            stderr.trim()
        ));
    }
    Ok(!stdout.trim().is_empty())
}

/// Fails unless `sources/published-books.txt` only appends to the file at `--base` (default
/// `origin/main`). A slot is permanent: a share code names slots, so a reorder, replacement or
/// deletion would silently change what every code already shared means. A base that does not
/// have the file yet (the change that introduces it) passes. With no `--base` and no
/// `origin/main` to compare with, the check says so and passes: CI always names the base.
fn check_book_slots(args: &[String]) -> Result {
    let mut base: Option<String> = None;
    let mut rest = args.iter();
    while let Some(argument) = rest.next() {
        match argument.as_str() {
            "--base" => {
                base = Some(rest.next().ok_or("--base needs a ref")?.clone());
            }
            other => {
                return Err(format!(
                    "unknown argument {other:?} for check-book-slots\nusage: check-book-slots [--base REF]"
                ));
            }
        }
    }
    let explicit = base.is_some();
    let base = base.unwrap_or_else(|| "origin/main".to_string());
    let git = |args: &[&str]| {
        Command::new("git")
            .args(args)
            .current_dir(root())
            .output()
            .map_err(|e| format!("cannot start git: {e}"))
    };
    let commit = format!("{base}^{{commit}}");
    if !git(&["rev-parse", "--verify", "--quiet", &commit])?
        .status
        .success()
    {
        if explicit {
            return Err(format!(
                "check-book-slots: {base} is not a commit here; fetch it first"
            ));
        }
        println!("check-book-slots: no {base} to compare with, skipped (CI passes --base)");
        return Ok(());
    }
    let spec = format!("{base}:{PUBLISHED_BOOKS}");
    // Ask the tree whether the file exists before reading it, so that "absent at base" is the
    // only thing that passes: a git failure (a tree that is not here, a broken repository) must
    // not look like a base without the file.
    let listed = git(&["ls-tree", "--name-only", &base, "--", PUBLISHED_BOOKS])?;
    let present = baseline_present(
        listed.status.success(),
        &String::from_utf8_lossy(&listed.stdout),
        &String::from_utf8_lossy(&listed.stderr),
        &base,
    )?;
    if !present {
        println!("check-book-slots: {base} has no {PUBLISHED_BOOKS} yet; nothing to keep");
        return Ok(());
    }
    let shown = git(&["show", &spec])?;
    if !shown.status.success() {
        return Err(format!(
            "check-book-slots: cannot read {spec}: {}",
            String::from_utf8_lossy(&shown.stderr).trim()
        ));
    }
    let base_text = String::from_utf8(shown.stdout).map_err(|_| format!("{spec} is not UTF-8"))?;
    let path = root().join(PUBLISHED_BOOKS);
    let current =
        fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let problems = book_slot_problems(&base_text, &current);
    if problems.is_empty() {
        println!(
            "check-book-slots: {PUBLISHED_BOOKS} keeps all {} slots of {base}",
            book_slot_lines(&base_text).len()
        );
        return Ok(());
    }
    let mut message = format!(
        "{PUBLISHED_BOOKS} changes slots that {base} already established; a share code names slots, so it only appends:"
    );
    for problem in problems.iter().take(20) {
        message.push_str(&format!("\n  {problem}"));
    }
    if problems.len() > 20 {
        message.push_str(&format!("\n  ... and {} more", problems.len() - 20));
    }
    Err(message)
}

fn read_json(path: &Path) -> Result<serde_json::Value> {
    serde_json::from_slice(
        &fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?,
    )
    .map_err(|e| format!("{}: {e}", path.display()))
}

/// Trunk copies every snippet directory that wasm-bindgen ever wrote here. The name of one changes
/// with the workspace version, so an earlier build would leave a second, dead bridge in the shell.
fn clear_snippets() -> Result {
    let bindgen = root().join("target/wasm-bindgen");
    if bindgen.is_dir() {
        fs::remove_dir_all(&bindgen).map_err(|e| format!("{}: {e}", bindgen.display()))?;
    }
    Ok(())
}

fn build_site(args: &[String]) -> Result {
    if !args.is_empty() {
        return Err("usage: build-site".into());
    }
    let generated = "generated/content";
    if !root().join(generated).join("manifest.json").exists() {
        fetch_sources()?;
        content(&[])?;
    }
    // The compiler writes the manifest only after every gate has passed, and moves the whole
    // library into place at once. This check refuses a library that is partly there or that
    // changed after the compile, whatever wrote it.
    verify_generated_content(&root().join(generated))?;
    clear_snippets()?;
    let trunk = trunk_program();
    run(&trunk, &["build", "--release", "--public-url", "./"])?;
    let dist = root().join("dist");
    copy_library(&root().join(generated), &dist.join("content"))?;
    // What the site serves must be the library that was verified: every stored file against the
    // copied manifest, and nothing else in the directory.
    verify_published_content(&dist.join("content"))?;
    fs::write(dist.join(".nojekyll"), "").map_err(|e| e.to_string())?;
    content_address_snippets(&dist)?;
    stylesheet::publish(&dist)?;
    drop_wasm_preload(&dist)?;
    // A shell file, so the worker stores it and the Legal page can show it offline.
    write_licenses(&dist)?;
    finish_shell(&dist)
}

/// Builds the app with the feature `single-file` and packs it with the library of
/// `generated/content` into one HTML file. It writes nothing into `dist/`.
fn build_single_file(args: &[String]) -> Result {
    if !args.is_empty() {
        return Err("usage: single-file".into());
    }
    let content = root().join("generated/content");
    verify_generated_content(&content)?;
    let relative = "target/single-file/dist";
    let dist = root().join(relative);
    clear_snippets()?;
    #[rustfmt::skip]
    let options = [
        "build", "--release", "--public-url", "./", "--dist", relative, "--features", "single-file",
    ];
    run(&trunk_program(), &options)?;
    stylesheet::publish(&dist)?;
    write_licenses(&dist)?;
    write_app_notes(&dist)?;
    let page = single_file::pack(&dist, &content, &root().join("web"))?;
    let out = root().join(format!(
        "target/single-file/prepared-cast-iron-{APP_VERSION}.html"
    ));
    fs::write(&out, page).map_err(|e| format!("{}: {e}", out.display()))?;
    println!("wrote {}", out.display());
    Ok(())
}

/// The version of the app: the workspace version, which this crate shares.
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Reads `sources/changelog.toml`. Its first app release must be `version`, so that the app
/// never shows a number without its notes.
fn read_changelog(path: &Path, version: &str) -> Result<Changelog> {
    let text =
        fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let changelog = Changelog::parse(&text)?;
    if changelog.newest() != version {
        return Err(format!(
            "the newest app release of sources/changelog.toml is {}, but the workspace version in Cargo.toml is {version}",
            changelog.newest()
        ));
    }
    Ok(changelog)
}

/// The newest block must name the pinned corpus, so that a pin cannot go out without its notes.
fn changelog_names_corpus(changelog: &Changelog, pinned: Option<&str>) -> Result {
    let named = changelog.newest_corpus();
    if pinned == Some(named) {
        return Ok(());
    }
    Err(format!(
        "the newest block of sources/changelog.toml names corpus {named}, but sources/corpus.toml pins {}: \
         set `corpus` and write the `library` notes (docs/releasing.md, \"Prepare the version and its notes\")",
        pinned.unwrap_or("no tag")
    ))
}

/// Adds the app notes to the shell in `dist` and stamps `sw.js`. The notes come first: they are a
/// shell file, so the shell hash and the file list of the worker must cover them.
fn finish_shell(dist: &Path) -> Result {
    write_app_notes(dist)?;
    stamp_shell(dist, APP_VERSION, commit_date().as_deref())
}

fn write_app_notes(dist: &Path) -> Result {
    let changelog = read_changelog(&root().join("sources/changelog.toml"), APP_VERSION)?;
    let notes = serde_json::to_vec(&changelog.app_notes()).map_err(|e| e.to_string())?;
    let path = dist.join(cast_iron_schema::APP_NOTES_FILE);
    fs::write(&path, notes).map_err(|e| format!("{}: {e}", path.display()))
}

fn write_licenses(dist: &Path) -> Result {
    let path = dist.join(cast_iron_schema::CRATE_LICENSES_FILE);
    fs::write(&path, notices::generate()?).map_err(|e| format!("{}: {e}", path.display()))
}

/// Checks the library in `content` against its `manifest.json`: the manifest first, then every
/// file it lists. Returns the number of files checked.
///
/// The manifest must pass the structural check that the installer applies before it downloads
/// (`cast_iron_schema::manifest_check`): a known schema version, a valid content version, safe
/// and unique paths, valid checksums, the required files, and a total that equals the sum of the
/// sizes. Each listed file must then exist with the listed size and SHA-256. This establishes that
/// the directory is the library its manifest describes. It cannot tell a library that passed the
/// compile gates from one that did not: the compiler guarantees that by writing no manifest when
/// a gate fails.
fn verify_generated_content(content: &Path) -> Result<usize> {
    verify_library(content, true)
}

/// Checks the library as published in `dist/content` against its own `manifest.json`: the same
/// checks as [`verify_generated_content`] for the stored files, without the decoded layer (the site
/// ships none), and then that the directory holds no file that the manifest does not list.
fn verify_published_content(content: &Path) -> Result<usize> {
    let count = verify_library(content, false)?;
    let manifest = read_manifest(content)?;
    // Section 1 of docs/decisions/2026-11-27-precompressed-library.md: the compiler gzips every
    // library file except `manifest.json`, which is no row of the manifest. So each row of the
    // published manifest is a gzip row. The shared validator also allows plain rows, for the
    // installed libraries of schema 1 to 7; the site ships none.
    let plain: Vec<&str> = manifest
        .files
        .iter()
        .filter(|file| file.gzip.is_none())
        .map(|file| file.path.as_str())
        .collect();
    if !plain.is_empty() {
        return Err(format!(
            "{} lists files that are not gzip rows; only manifest.json ships uncompressed: {}",
            content.join("manifest.json").display(),
            plain.join(", ")
        ));
    }
    let listed: std::collections::BTreeSet<PathBuf> = manifest
        .files
        .iter()
        .map(|file| PathBuf::from(&file.path))
        .chain([PathBuf::from("manifest.json")])
        .collect();
    let mut found = Vec::new();
    list_files(content, &mut found)?;
    let unlisted: Vec<String> = found
        .iter()
        .filter_map(|path| path.strip_prefix(content).ok())
        .filter(|relative| !listed.contains(*relative))
        .map(|relative| relative.display().to_string())
        .collect();
    if unlisted.is_empty() {
        return Ok(count);
    }
    Err(format!(
        "{} holds files that its manifest does not list: {}",
        content.display(),
        unlisted.join(", ")
    ))
}

/// The checks of both verifiers. `decoded_layer` also checks the decoded file of each gzip row.
fn verify_library(content: &Path, decoded_layer: bool) -> Result<usize> {
    let manifest_path = content.join("manifest.json");
    let manifest: cast_iron_schema::ContentManifest = serde_json::from_slice(
        &fs::read(&manifest_path)
            .map_err(|e| format!("cannot read {}: {e}", manifest_path.display()))?,
    )
    .map_err(|e| format!("{} is not a content manifest: {e}", manifest_path.display()))?;
    cast_iron_schema::manifest_check::validate_manifest(&manifest).map_err(|e| {
        format!(
            "{}: {e} Run `cargo xtask content` again",
            manifest_path.display()
        )
    })?;
    for file in &manifest.files {
        // The stored file, and for a gzip row the decoded file beside it. The decoded layer is
        // checked by its hash and size, never by decompressing: the compiler wrote both from the
        // same bytes, and the hashes tie them to the manifest.
        check_library_file(
            content,
            &manifest_path,
            &file.path,
            file.bytes,
            &file.sha256,
        )?;
        if let Some(decoded) = file.gzip.as_ref().filter(|_| decoded_layer) {
            check_library_file(
                content,
                &manifest_path,
                file.logical_path(),
                decoded.bytes,
                &decoded.sha256,
            )?;
        }
    }
    Ok(manifest.files.len())
}

/// Fails unless the file at `path` under `content` has the size and SHA-256 that the manifest lists.
fn check_library_file(
    content: &Path,
    manifest_path: &Path,
    path: &str,
    bytes: u64,
    sha256: &str,
) -> Result {
    let data = fs::read(content.join(path)).map_err(|e| {
        format!(
            "{} lists {path}, which cannot be read ({e}); run `cargo xtask content` again",
            manifest_path.display(),
        )
    })?;
    if data.len() as u64 != bytes || hex(&Sha256::digest(&data)) != sha256 {
        return Err(format!(
            "{path} does not match {}; the library is partly written or changed after the compile. Run `cargo xtask content` again",
            manifest_path.display()
        ));
    }
    Ok(())
}

/// Copies what a visitor downloads from the library in `generated` into `to` (`dist/content`):
/// `manifest.json` and every stored file the manifest lists, which are the `.gz` files of a schema-8
/// library. The decoded files of `generated/content` stay behind, so the site ships no decoded
/// file. The caller has verified the library with [`verify_generated_content`].
fn copy_library(generated: &Path, to: &Path) -> Result {
    let manifest = read_manifest(generated)?;
    if to.exists() {
        fs::remove_dir_all(to).map_err(|e| e.to_string())?;
    }
    let copy = |relative: &str| -> Result {
        let target = to.join(relative);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        fs::copy(generated.join(relative), &target)
            .map(drop)
            .map_err(|e| format!("cannot copy {relative}: {e}"))
    };
    copy("manifest.json")?;
    for file in &manifest.files {
        copy(&file.path)?;
    }
    Ok(())
}

fn read_manifest(content: &Path) -> Result<cast_iron_schema::ContentManifest> {
    let path = content.join("manifest.json");
    serde_json::from_slice(
        &fs::read(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?,
    )
    .map_err(|e| format!("{} is not a content manifest: {e}", path.display()))
}

/// The two library sizes of the budget, from the manifest and the size of `manifest.json`:
/// what a device downloads and stores (the stored files and the manifest), and the largest
/// decoded file, which sets the memory peak of a read.
fn library_sizes(manifest: &cast_iron_schema::ContentManifest, manifest_bytes: u64) -> (u64, u64) {
    let stored = manifest.files.iter().map(|file| file.bytes).sum::<u64>();
    let largest_decoded = manifest
        .files
        .iter()
        .map(|file| {
            file.gzip
                .as_ref()
                .map_or(file.bytes, |decoded| decoded.bytes)
        })
        .max()
        .unwrap_or(0);
    (stored + manifest_bytes, largest_decoded)
}

/// The size limits in `sources/size-budget.toml`.
const SIZE_BUDGET: &str = "sources/size-budget.toml";

/// Compares `measured` (name, bytes) with the limits in `budget_text`. Returns one report line
/// per measure, or every overrun in one message.
fn compare_budget(
    budget_text: &str,
    measured: &[(&str, u64)],
) -> std::result::Result<Vec<String>, String> {
    let budget: toml::Table =
        toml::from_str(budget_text).map_err(|e| format!("invalid {SIZE_BUDGET}: {e}"))?;
    let mut report = Vec::new();
    let mut over = Vec::new();
    for &(name, bytes) in measured {
        let value = budget.get(name);
        if name == "wasm_bytes" && value.and_then(toml::Value::as_str) == Some("report-only") {
            report.push(format!("{name}: {bytes} bytes (report only)"));
            continue;
        }
        let limit = value
            .and_then(toml::Value::as_integer)
            .and_then(|n| u64::try_from(n).ok())
            .ok_or_else(|| format!("{SIZE_BUDGET} has no integer `{name}`"))?;
        let percent = bytes as f64 * 100.0 / limit.max(1) as f64;
        report.push(format!(
            "{name}: {bytes} of {limit} bytes ({percent:.1}% of the budget)"
        ));
        if bytes > limit {
            over.push(format!(
                "{name} is {bytes} bytes, {} over the budget of {limit}",
                bytes - limit
            ));
        }
    }
    if over.is_empty() {
        Ok(report)
    } else {
        Err(format!(
            "the build is over its size budget:\n  {}\nIf the growth is intended, raise the value in {SIZE_BUDGET} in the same pull request; a reviewer approves that line (docs/releasing.md, \"Size budget\")",
            over.join("\n  ")
        ))
    }
}

const SEARCH_GOLDEN: &str = "crates/search/tests/golden/canonical-top50.txt";

/// Rewrites the canonical top-50 ranking golden from the compiled library. The queries stay: they
/// are the `query: ` lines of the file itself. The header records the corpus commit (which the
/// always-run test compares with `sources/corpus.toml`) and the content version.
fn search_golden(args: &[String]) -> Result {
    if let Some(argument) = args.first() {
        return Err(format!(
            "unknown argument {argument:?} for search-golden\nusage: search-golden"
        ));
    }
    let manifest: serde_json::Value = read_json(&root().join("generated/content/manifest.json"))
        .map_err(|e| format!("{e}\nrun `cargo xtask content` first"))?;
    let version = manifest["content_version"]
        .as_str()
        .ok_or("manifest.json has no content_version")?;
    let index = format!("generated/content/{version}/search.bin");
    let pin = read_corpus_pin()?;
    let golden = root().join(SEARCH_GOLDEN);
    println!("$ cargo run --release -p cast-iron-search --example dump_rankings");
    let output = Command::new("cargo")
        .args([
            "run",
            "--quiet",
            "--release",
            "--package",
            "cast-iron-search",
            "--example",
            "dump_rankings",
            "--",
            &index,
            SEARCH_GOLDEN,
        ])
        .current_dir(root())
        .output()
        .map_err(|e| format!("cannot start cargo: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "dump_rankings failed: {}\n{}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let blocks = String::from_utf8(output.stdout).map_err(|e| e.to_string())?;
    let tag = pin.tag.as_deref().unwrap_or("untagged");
    let text = format!(
        "# Top-50 result ids for the 50 queries of tests/e2e/measure-library.mjs.\n\
         # Regenerate with `cargo xtask search-golden` (after `cargo xtask content`) in every corpus-pin PR.\n\
         # corpus {commit}\n\
         # tag {tag}\n\
         # content {version}\n\
         # Format: `query: <text>` starts a block; each other line is a result id.\n\
         {blocks}",
        commit = pin.commit
    );
    fs::write(&golden, text).map_err(|e| format!("cannot write {}: {e}", golden.display()))?;
    println!(
        "wrote {SEARCH_GOLDEN} for corpus {} ({tag}), content {version}",
        pin.commit
    );
    Ok(())
}

/// Measures the library of `generated/content` (by its manifest) and the WASM binary in `dist/`
/// against `sources/size-budget.toml`.
fn size_budget(args: &[String]) -> Result {
    if let Some(argument) = args.first() {
        return Err(format!(
            "unknown argument {argument:?} for size-budget\nusage: size-budget"
        ));
    }
    // The library is measured from its manifest, not from the files on disk: `generated/content`
    // holds both layers (decoded and stored), and only the stored one is downloaded and kept.
    let content = root().join("generated/content");
    let manifest =
        read_manifest(&content).map_err(|e| format!("{e}; run `cargo xtask content` first"))?;
    let manifest_bytes = fs::metadata(content.join("manifest.json"))
        .map_err(|e| format!("cannot read generated/content/manifest.json: {e}"))?
        .len();
    let (library_bytes, largest_file_bytes) = library_sizes(&manifest, manifest_bytes);
    let mut wasm = Vec::new();
    for item in fs::read_dir(root().join("dist"))
        .map_err(|e| format!("cannot read dist: {e}; run `cargo xtask build-site` first"))?
    {
        let path = item.map_err(|e| e.to_string())?.path();
        if path.to_string_lossy().ends_with("_bg.wasm") {
            wasm.push(path);
        }
    }
    let [wasm] = wasm.as_slice() else {
        return Err(format!(
            "expected one *_bg.wasm in dist, found {}",
            wasm.len()
        ));
    };
    let wasm_bytes = fs::metadata(wasm)
        .map_err(|e| format!("{}: {e}", wasm.display()))?
        .len();
    let budget = fs::read_to_string(root().join(SIZE_BUDGET))
        .map_err(|e| format!("cannot read {SIZE_BUDGET}: {e}"))?;
    let report = compare_budget(
        &budget,
        &[
            ("library_bytes", library_bytes),
            ("largest_file_bytes", largest_file_bytes),
            ("wasm_bytes", wasm_bytes),
        ],
    )?;
    for line in report {
        println!("{line}");
    }
    Ok(())
}

/// Takes the preload of the WASM file out of the page. Chrome hands compiled code over once, to
/// whoever listens when the answer arrives: that would be the preload, and not the app (#1135).
/// The scripts keep theirs.
fn drop_wasm_preload(dist: &Path) -> Result {
    let index = dist.join("index.html");
    let html = fs::read_to_string(&index).map_err(|e| e.to_string())?;
    let html = without_wasm_preload(&html)?;
    fs::write(&index, html).map_err(|e| e.to_string())
}

/// `html` without its one `<link rel="preload">` of a WASM file. None, or a second one, means that
/// Trunk writes its page another way now.
fn without_wasm_preload(html: &str) -> Result<String> {
    let links = html.match_indices("<link ").filter_map(|(at, _)| {
        let link = &html[at..=at + html[at..].find('>')?];
        let is_wasm = link.contains("rel=\"preload\"") && link.contains("application/wasm");
        is_wasm.then_some(at..at + link.len())
    });
    match links.collect::<Vec<_>>().as_slice() {
        [link] => Ok(format!("{}{}", &html[..link.start], &html[link.end..])),
        other => Err(format!(
            "index.html has {} preloads of a WASM file, expected the one that Trunk writes",
            other.len()
        )),
    }
}

/// Gives every wasm-bindgen snippet directory a content-derived name.
///
/// Trunk names snippets from the crate, and names the glue before we rewrite
/// its imports. Give both their final URLs before stamping the shell (#851).
/// Otherwise a bridge-only edit can leave old imports cached at the new glue URL.
fn content_address_snippets(dist: &Path) -> Result {
    let snippets = dist.join("snippets");
    if !snippets.is_dir() {
        return Ok(());
    }
    let mut renames: Vec<(String, String)> = Vec::new();
    let mut dirs: Vec<PathBuf> = fs::read_dir(&snippets)
        .map_err(|e| format!("{}: {e}", snippets.display()))?
        .map(|item| item.map(|item| item.path()).map_err(|e| e.to_string()))
        .collect::<std::result::Result<_, _>>()?;
    dirs.sort();
    for dir in dirs.into_iter().filter(|dir| dir.is_dir()) {
        let mut files = Vec::new();
        list_files(&dir, &mut files)?;
        files.sort();
        let mut digest = Sha256::new();
        for file in &files {
            let relative = file.strip_prefix(&dir).map_err(|e| e.to_string())?;
            digest.update(relative.to_string_lossy().replace('\\', "/").as_bytes());
            digest.update(b"\0");
            digest.update(fs::read(file).map_err(|e| e.to_string())?);
            digest.update(b"\0");
        }
        let old = dir
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or("non-UTF-8 snippet directory")?
            .to_string();
        let new = format!("{old}-{}", &hex(&digest.finalize())[..12]);
        fs::rename(&dir, snippets.join(&new)).map_err(|e| e.to_string())?;
        renames.push((format!("snippets/{old}/"), format!("snippets/{new}/")));
    }
    if renames.is_empty() {
        return Ok(());
    }
    let index = dist.join("index.html");
    let mut html = fs::read_to_string(&index).map_err(|e| e.to_string())?;
    let old_hash = boot_script_hash(&html)?;
    for (old, new) in &renames {
        html = html.replace(old, new);
    }
    let mut rewritten = false;
    for item in fs::read_dir(dist).map_err(|e| e.to_string())? {
        let path = item.map_err(|e| e.to_string())?.path();
        if path.extension().is_none_or(|ext| ext != "js")
            || !path.is_file()
            || path.file_name().is_some_and(|n| n == "sw.js")
        {
            continue;
        }
        let text = fs::read_to_string(&path).map_err(|e| e.to_string())?;
        let mut updated = text.clone();
        for (old, new) in &renames {
            // Keep the original imports['./snippets/...'] keys compiled into WASM.
            for quote in ['\'', '"'] {
                for lead in ["from ", "import("] {
                    updated = updated.replace(
                        &format!("{lead}{quote}./{old}"),
                        &format!("{lead}{quote}./{new}"),
                    );
                }
            }
        }
        if updated == text {
            continue;
        }
        let old = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("invalid glue filename")?;
        if !html.contains(old) {
            return Err(format!("index.html does not reference {old}"));
        }
        let digest = hex(&Sha256::digest(updated.as_bytes()));
        let new = format!("{}-{}.js", old.trim_end_matches(".js"), &digest[..16]);
        fs::write(dist.join(&new), updated).map_err(|e| e.to_string())?;
        fs::remove_file(&path).map_err(|e| e.to_string())?;
        html = html.replace(old, &new);
        rewritten = true;
    }
    if !rewritten {
        return Err("snippet directories were renamed but no glue imported them".into());
    }
    // Trunk's post-build hook already signed the original inline module.
    // Only that module changed. Leave the style hash and all directives intact.
    let new_hash = boot_script_hash(&html)?;
    if old_hash == new_hash || !html.contains(&old_hash) {
        return Err("expected a rewritten boot script and its original CSP hash".into());
    }
    fs::write(index, html.replace(&old_hash, &new_hash)).map_err(|e| e.to_string())
}

fn boot_script_hash(html: &str) -> Result<String> {
    let (_, tail) = html
        .split_once("<script type=\"module\">")
        .ok_or("missing boot module")?;
    let (script, _) = tail
        .split_once("</script>")
        .ok_or("unterminated boot module")?;
    Ok(format!(
        "sha256-{}",
        STANDARD.encode(Sha256::digest(script.as_bytes()))
    ))
}

fn list_files(dir: &Path, found: &mut Vec<PathBuf>) -> Result {
    for item in fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let path = item.map_err(|e| e.to_string())?.path();
        if path.is_dir() {
            list_files(&path, found)?;
        } else {
            found.push(path);
        }
    }
    Ok(())
}

/// Replaces the placeholders in `dist/sw.js`. A browser installs a new service worker
/// only when the bytes of `sw.js` change, so the version derives from the shell's bytes.
/// `release` is the app version. `date` is the ISO date of the commit being built; `None` leaves
/// it empty, so Settings shows no date.
fn stamp_shell(dist: &Path, release: &str, date: Option<&str>) -> Result {
    let sw_path = dist.join("sw.js");
    let template =
        fs::read_to_string(&sw_path).map_err(|e| format!("{}: {e}", sw_path.display()))?;
    let mut files = Vec::new();
    list_files(dist, &mut files)?;
    let mut shell: Vec<(String, String)> = Vec::new();
    for file in files {
        let relative = file
            .strip_prefix(dist)
            .map_err(|e| e.to_string())?
            .to_str()
            .ok_or("non-UTF-8 path")?
            .replace('\\', "/");
        // Dotfiles (.nojekyll, Trunk's .trunk-lock) are not part of the app.
        let hidden = relative.split('/').any(|part| part.starts_with('.'));
        if relative == "sw.js" || hidden || relative.starts_with("content/") {
            continue;
        }
        let bytes = fs::read(&file).map_err(|e| e.to_string())?;
        shell.push((relative, hex(&Sha256::digest(&bytes))));
    }
    shell.sort();
    let mut digest = Sha256::new();
    for (path, sha) in &shell {
        digest.update(format!("{path}:{sha}\n"));
    }
    let version = hex(&digest.finalize())[..16].to_string();
    // The worker reuses a file it has when the hash matches, and refuses other bytes.
    let list = serde_json::to_string(&shell).map_err(|e| e.to_string())?;
    for placeholder in [
        "__SHELL_VERSION__",
        "__SHELL_FILES__",
        "__SHELL_DATE__",
        "__SHELL_RELEASE__",
    ] {
        if !template.contains(placeholder) {
            return Err(format!("{placeholder} is missing from dist/sw.js"));
        }
    }
    let stamped = template
        .replace("__SHELL_VERSION__", &version)
        .replace("\"__SHELL_FILES__\"", &list)
        .replace("__SHELL_DATE__", date.unwrap_or(""))
        .replace("__SHELL_RELEASE__", release);
    fs::write(&sw_path, stamped).map_err(|e| e.to_string())?;
    println!("shell {release} {version}: {} files", shell.len());
    Ok(())
}

/// The commit date of `HEAD` as ISO `YYYY-MM-DD`, or `None` when git is unavailable (a tarball
/// build). The date comes from the commit, never from the wall clock, so a build is reproducible.
fn commit_date() -> Option<String> {
    let output = Command::new("git")
        .args(["log", "-1", "--format=%cs", "HEAD"])
        .current_dir(root())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let date = String::from_utf8(output.stdout).ok()?;
    let date = date.trim();
    is_iso_date(date).then(|| date.to_string())
}

fn is_iso_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(index, byte)| matches!(index, 4 | 7) || byte.is_ascii_digit())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn corpus_check(args: &[String]) -> Result {
    cast_iron_corpus::cli::run_check(args)
}

fn corpus_fmt(args: &[String]) -> Result {
    cast_iron_corpus::cli::run_fmt(args)
}

fn check() -> Result {
    feature_map::check(&root())?;
    docs_index::check(&root())?;
    let changelog = read_changelog(&root().join("sources/changelog.toml"), APP_VERSION)?;
    changelog_names_corpus(&changelog, read_corpus_pin()?.tag.as_deref())?;
    // Fails for a license that may not ship and for a notice that is missing.
    notices::generate()?;
    run("cargo", &["fmt", "--all", "--", "--check"])?;
    run(
        "cargo",
        &[
            "clippy",
            "--workspace",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ],
    )?;
    run(
        "cargo",
        &[
            "clippy",
            "--package",
            "cast-iron-web",
            "--target",
            "wasm32-unknown-unknown",
            "--",
            "-D",
            "warnings",
        ],
    )?;
    // The same for the build of the single HTML file, which nothing else here compiles.
    run(
        "cargo",
        &[
            "clippy",
            "--package",
            "cast-iron-web",
            "--target",
            "wasm32-unknown-unknown",
            "--features",
            "single-file",
            "--",
            "-D",
            "warnings",
        ],
    )?;
    run("cargo", &["test", "--workspace"])?;
    check_book_slots(&[])?;
    check_aon_coverage()
}

/// The AoN coverage report against the pinned corpus. `check` normally runs without a fetched
/// corpus (a fresh clone has no `.cache`), so the step says that it skipped rather than failing;
/// run `cargo xtask fetch-sources` to include it.
fn check_aon_coverage() -> Result {
    if !corpus_cache().is_dir() {
        println!(
            "skip: the AoN coverage report needs .cache/sources/cast-iron-data; run `cargo xtask fetch-sources` to compare it"
        );
        return Ok(());
    }
    aon_coverage::check()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const BASE: &str = "# header\nalpha\nbeta\ngamma\n";

    const BUDGET: &str =
        "# comment\nlibrary_bytes = 1_000\nlargest_file_bytes = 400\nwasm_bytes = 50\n";

    #[test]
    fn a_build_under_the_size_budget_passes() {
        let report = compare_budget(
            BUDGET,
            &[
                ("library_bytes", 1_000),
                ("largest_file_bytes", 10),
                ("wasm_bytes", 49),
            ],
        )
        .unwrap();
        assert_eq!(report.len(), 3);
        assert!(report[0].contains("100.0%"), "{report:?}");
    }

    #[test]
    fn a_build_over_the_size_budget_fails_and_names_every_overrun() {
        let error = compare_budget(
            BUDGET,
            &[
                ("library_bytes", 1_001),
                ("largest_file_bytes", 400),
                ("wasm_bytes", 90),
            ],
        )
        .unwrap_err();
        assert!(
            error.contains("library_bytes is 1001 bytes, 1 over"),
            "{error}"
        );
        assert!(error.contains("wasm_bytes is 90 bytes, 40 over"), "{error}");
        assert!(!error.contains("largest_file_bytes is"), "{error}");
        assert!(error.contains("sources/size-budget.toml"), "{error}");
    }

    #[test]
    fn only_wasm_can_be_report_only() {
        let budget = BUDGET.replace("50", r#""report-only""#);
        let report = compare_budget(&budget, &[("wasm_bytes", 6_000_000)]).unwrap();
        assert_eq!(report, ["wasm_bytes: 6000000 bytes (report only)"]);
        for name in ["library_bytes", "largest_file_bytes"] {
            let error =
                compare_budget(&budget, &[("wasm_bytes", 6_000_000), (name, 1_001)]).unwrap_err();
            assert!(error.contains(&format!("{name} is 1001 bytes")));
            let invalid = format!(r#"{name} = "report-only""#);
            assert!(compare_budget(&invalid, &[(name, 1)]).is_err());
        }
        assert!(compare_budget(r#"wasm_bytes = "off""#, &[("wasm_bytes", 1)]).is_err());
    }

    #[test]
    fn a_missing_budget_line_fails() {
        let error = compare_budget("library_bytes = 5\n", &[("wasm_bytes", 1)]).unwrap_err();
        assert!(error.contains("no integer `wasm_bytes`"), "{error}");
    }

    #[test]
    fn the_committed_size_budget_names_every_measure() {
        let text = fs::read_to_string(root().join(SIZE_BUDGET)).unwrap();
        let report = compare_budget(
            &text,
            &[
                ("library_bytes", 0),
                ("largest_file_bytes", 0),
                ("wasm_bytes", 0),
            ],
        );
        assert!(report.is_ok(), "{report:?}");
    }

    /// A library on disk whose manifest lists the four required files.
    fn write_library(dir: &Path) -> cast_iron_schema::ContentManifest {
        let version = "vabc";
        let mut files = Vec::new();
        for name in cast_iron_schema::manifest_check::REQUIRED_FILES {
            let data = format!("{{\"{name}\":1}}");
            fs::create_dir_all(dir.join(version)).unwrap();
            fs::write(dir.join(version).join(name), &data).unwrap();
            files.push(cast_iron_schema::ManifestFile {
                path: format!("{version}/{name}"),
                sha256: hex(&Sha256::digest(data.as_bytes())),
                bytes: data.len() as u64,
                gzip: None,
            });
        }
        let manifest = cast_iron_schema::ContentManifest {
            schema_version: cast_iron_schema::SCHEMA_VERSION,
            content_version: version.into(),
            total_bytes: files.iter().map(|f| f.bytes).sum(),
            files,
            entry_count: 0,
            datasets: vec![],
            corpus_tag: None,
            corpus_date: None,
            releases: vec![],
        };
        write_manifest(dir, &manifest);
        manifest
    }

    pub(crate) fn write_manifest(dir: &Path, manifest: &cast_iron_schema::ContentManifest) {
        fs::write(
            dir.join("manifest.json"),
            serde_json::to_vec(manifest).unwrap(),
        )
        .unwrap();
    }

    #[test]
    fn a_library_that_matches_its_manifest_passes() {
        let dir = temp_tree("verify-ok");
        write_library(&dir);
        assert_eq!(verify_generated_content(&dir), Ok(4));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_manifest_with_the_wrong_structure_is_refused_before_any_file_is_read() {
        let dir = temp_tree("verify-structure");
        // Not a manifest at all, and the empty file list the first version of this check accepted.
        fs::write(dir.join("manifest.json"), r#"{"files":[]}"#).unwrap();
        let error = verify_generated_content(&dir).unwrap_err();
        assert!(error.contains("is not a content manifest"), "{error}");
        let good = write_library(&dir);

        let mut empty = good.clone();
        empty.files.clear();
        empty.total_bytes = 0;
        write_manifest(&dir, &empty);
        let error = verify_generated_content(&dir).unwrap_err();
        assert!(error.contains("does not list the required file"), "{error}");

        // A required row removed together with its file.
        let mut missing = good.clone();
        let removed = missing.files.remove(0);
        missing.total_bytes -= removed.bytes;
        fs::remove_file(dir.join(&removed.path)).unwrap();
        write_manifest(&dir, &missing);
        let error = verify_generated_content(&dir).unwrap_err();
        assert!(error.contains("required file"), "{error}");
        fs::write(dir.join(&removed.path), "x").unwrap();

        let mut unsafe_path = good.clone();
        unsafe_path.files[0].path = "vabc/../x".into();
        write_manifest(&dir, &unsafe_path);
        assert!(
            verify_generated_content(&dir)
                .unwrap_err()
                .contains("invalid file path")
        );

        let mut duplicate = good.clone();
        duplicate.files.push(duplicate.files[0].clone());
        duplicate.total_bytes += duplicate.files[0].bytes;
        write_manifest(&dir, &duplicate);
        assert!(
            verify_generated_content(&dir)
                .unwrap_err()
                .contains("twice")
        );

        let mut total = good.clone();
        total.total_bytes += 1;
        write_manifest(&dir, &total);
        assert!(
            verify_generated_content(&dir)
                .unwrap_err()
                .contains("declares")
        );

        let mut version = good.clone();
        version.content_version = "ABC".into();
        write_manifest(&dir, &version);
        assert!(
            verify_generated_content(&dir)
                .unwrap_err()
                .contains("invalid version")
        );

        let mut schema = good.clone();
        schema.schema_version = cast_iron_schema::SCHEMA_VERSION + 1;
        write_manifest(&dir, &schema);
        assert!(
            verify_generated_content(&dir)
                .unwrap_err()
                .contains("content format")
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    /// A schema-8 library on disk: each required file as a decoded file and a stored `.gz` file
    /// (not real gzip: the checks hash both layers and decode neither).
    pub(crate) fn write_gzip_library(dir: &Path) -> cast_iron_schema::ContentManifest {
        let version = "vabc";
        let mut files = Vec::new();
        for name in cast_iron_schema::manifest_check::REQUIRED_FILES {
            let decoded = format!("{{\"{name}\":1}}");
            let stored = format!("stored:{decoded}");
            fs::create_dir_all(dir.join(version)).unwrap();
            fs::write(dir.join(version).join(name), &decoded).unwrap();
            fs::write(dir.join(version).join(format!("{name}.gz")), &stored).unwrap();
            files.push(cast_iron_schema::ManifestFile {
                path: format!("{version}/{name}.gz"),
                sha256: hex(&Sha256::digest(stored.as_bytes())),
                bytes: stored.len() as u64,
                gzip: Some(cast_iron_schema::Decoded {
                    sha256: hex(&Sha256::digest(decoded.as_bytes())),
                    bytes: decoded.len() as u64,
                }),
            });
        }
        let manifest = cast_iron_schema::ContentManifest {
            schema_version: cast_iron_schema::SCHEMA_VERSION,
            content_version: version.into(),
            total_bytes: files.iter().map(|f| f.bytes).sum(),
            files,
            entry_count: 0,
            datasets: vec![],
            corpus_tag: None,
            corpus_date: None,
            releases: vec![],
        };
        write_manifest(dir, &manifest);
        manifest
    }

    #[test]
    fn both_layers_of_a_gzip_library_are_checked() {
        let dir = temp_tree("verify-gzip");
        let manifest = write_gzip_library(&dir);
        assert_eq!(verify_generated_content(&dir), Ok(4));

        // The stored layer, same length.
        let stored = dir.join(&manifest.files[0].path);
        let good = fs::read(&stored).unwrap();
        let mut bad = good.clone();
        bad[8] ^= 1;
        fs::write(&stored, &bad).unwrap();
        let error = verify_generated_content(&dir).unwrap_err();
        assert!(error.contains(&manifest.files[0].path), "{error}");
        fs::write(&stored, &good).unwrap();
        assert_eq!(verify_generated_content(&dir), Ok(4));

        // The decoded layer, same length, then missing.
        let decoded = dir.join(manifest.files[0].logical_path());
        let good = fs::read(&decoded).unwrap();
        let mut bad = good.clone();
        bad[2] ^= 1;
        fs::write(&decoded, &bad).unwrap();
        let error = verify_generated_content(&dir).unwrap_err();
        assert!(
            error.contains("does not match") && error.contains(manifest.files[0].logical_path()),
            "{error}"
        );
        fs::remove_file(&decoded).unwrap();
        let error = verify_generated_content(&dir).unwrap_err();
        assert!(error.contains("cannot be read"), "{error}");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_site_gets_the_manifest_and_the_stored_files_only() {
        let from = temp_tree("copy-from");
        let to = temp_tree("copy-to").join("content");
        let manifest = write_gzip_library(&from);
        copy_library(&from, &to).unwrap();
        let mut copied = Vec::new();
        list_files(&to, &mut copied).unwrap();
        let mut copied: Vec<String> = copied
            .iter()
            .map(|path| {
                path.strip_prefix(&to)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        copied.sort();
        let mut expected: Vec<String> = manifest
            .files
            .iter()
            .map(|file| file.path.clone())
            .chain(["manifest.json".to_string()])
            .collect();
        expected.sort();
        assert_eq!(copied, expected);
        assert!(
            copied
                .iter()
                .all(|path| path == "manifest.json" || path.ends_with(".gz"))
        );
        // A second copy replaces the first.
        fs::write(to.join("stale.txt"), "x").unwrap();
        copy_library(&from, &to).unwrap();
        assert!(!to.join("stale.txt").exists());
        fs::remove_dir_all(&from).unwrap();
        fs::remove_dir_all(to.parent().unwrap()).unwrap();
    }

    #[test]
    fn the_published_copy_is_verified_against_its_own_manifest() {
        let from = temp_tree("publish-from");
        let to = temp_tree("publish-to").join("content");
        let manifest = write_gzip_library(&from);
        copy_library(&from, &to).unwrap();
        assert_eq!(verify_published_content(&to), Ok(4));

        // A stored file changed after the copy (same length).
        let stored = to.join(&manifest.files[0].path);
        let good = fs::read(&stored).unwrap();
        let mut bad = good.clone();
        bad[8] ^= 1;
        fs::write(&stored, &bad).unwrap();
        let error = verify_published_content(&to).unwrap_err();
        assert!(error.contains("does not match"), "{error}");
        fs::write(&stored, &good).unwrap();

        // A manifest that lists a plain (non-gzip) file, even when the file matches its row.
        let plain_dir = temp_tree("publish-plain");
        write_library(&plain_dir);
        let error = verify_published_content(&plain_dir).unwrap_err();
        assert!(error.contains("not gzip rows"), "{error}");
        assert!(error.contains("vabc/catalog.bin"), "{error}");
        fs::remove_dir_all(&plain_dir).unwrap();

        // A file the manifest does not list, such as a decoded file.
        fs::write(to.join("vabc/catalog.bin"), "{}").unwrap();
        let error = verify_published_content(&to).unwrap_err();
        assert!(error.contains("vabc/catalog.bin"), "{error}");
        fs::remove_file(to.join("vabc/catalog.bin")).unwrap();
        assert_eq!(verify_published_content(&to), Ok(4));

        // A stored file that is missing.
        fs::remove_file(&stored).unwrap();
        assert!(
            verify_published_content(&to)
                .unwrap_err()
                .contains("cannot be read")
        );
        fs::remove_dir_all(&from).unwrap();
        fs::remove_dir_all(to.parent().unwrap()).unwrap();
    }

    #[test]
    fn the_library_budget_counts_stored_bytes_and_the_largest_decoded_file() {
        let dir = temp_tree("sizes");
        let manifest = write_gzip_library(&dir);
        let stored: u64 = manifest.files.iter().map(|file| file.bytes).sum();
        let largest = manifest
            .files
            .iter()
            .map(|file| file.gzip.as_ref().unwrap().bytes)
            .max()
            .unwrap();
        assert!(largest < manifest.files.iter().map(|f| f.bytes).max().unwrap());
        assert_eq!(library_sizes(&manifest, 100), (stored + 100, largest));
        // A row without gzip counts as stored and decoded alike.
        let plain = write_library(&dir);
        let plain_total: u64 = plain.files.iter().map(|file| file.bytes).sum();
        let plain_largest = plain.files.iter().map(|file| file.bytes).max().unwrap();
        assert_eq!(library_sizes(&plain, 7), (plain_total + 7, plain_largest));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_library_with_only_stored_files_is_read_decoded_for_the_round_trip() {
        use std::io::Write;
        let dir = temp_tree("decode");
        let decoded = br#"[{"a":1}]"#;
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::new(6));
        encoder.write_all(decoded).unwrap();
        let stored = encoder.finish().unwrap();
        fs::create_dir_all(dir.join("vabc")).unwrap();
        fs::write(dir.join("vabc/x.json.gz"), &stored).unwrap();
        let row = cast_iron_schema::ManifestFile {
            path: "vabc/x.json.gz".into(),
            sha256: hex(&Sha256::digest(&stored)),
            bytes: stored.len() as u64,
            gzip: Some(cast_iron_schema::Decoded {
                sha256: hex(&Sha256::digest(decoded)),
                bytes: decoded.len() as u64,
            }),
        };
        assert_eq!(read_library_file(&dir, &row).unwrap(), decoded);
        // With the decoded file beside it, that file is read.
        fs::write(dir.join("vabc/x.json"), b"[]").unwrap();
        assert_eq!(read_library_file(&dir, &row).unwrap(), b"[]");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_listed_file_that_changed_or_is_missing_is_refused() {
        let dir = temp_tree("verify-files");
        let manifest = write_library(&dir);
        let first = dir.join(&manifest.files[0].path);
        fs::write(&first, "[]").unwrap();
        let error = verify_generated_content(&dir).unwrap_err();
        assert!(error.contains("does not match"), "{error}");
        fs::remove_file(&first).unwrap();
        let error = verify_generated_content(&dir).unwrap_err();
        assert!(error.contains("cannot be read"), "{error}");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn book_slots_may_only_be_appended() {
        // The same file, a different header, and a valid append all keep the slots.
        assert!(book_slot_problems(BASE, BASE).is_empty());
        assert!(book_slot_problems(BASE, "# other header\n\nalpha\nbeta\ngamma\n").is_empty());
        assert!(
            book_slot_problems(BASE, "# header\nalpha\nbeta\ngamma\ndelta\nepsilon\n").is_empty()
        );
        // The change that introduces the file has nothing to keep.
        assert!(book_slot_problems("", BASE).is_empty());
    }

    #[test]
    fn only_an_absent_baseline_file_passes() {
        // The tree lists the file: compare. The tree is fine but has no file: nothing to keep.
        assert_eq!(
            baseline_present(true, "sources/published-books.txt\n", "", "b"),
            Ok(true)
        );
        assert_eq!(baseline_present(true, "", "", "b"), Ok(false));
        // Any git failure is an error that carries git's message, never a pass.
        let failed =
            baseline_present(false, "", "fatal: bad object abc123\n", "abc123").unwrap_err();
        assert!(
            failed.contains("fatal: bad object abc123") && failed.contains("abc123"),
            "{failed}"
        );
    }

    #[test]
    fn a_reorder_a_replacement_and_a_deletion_are_named() {
        let reorder = book_slot_problems(BASE, "alpha\ngamma\nbeta\n");
        assert_eq!(reorder.len(), 2, "{reorder:?}");
        assert!(
            reorder[0].contains("slot 1") && reorder[0].contains("reorder"),
            "{reorder:?}"
        );
        let replacement = book_slot_problems(BASE, "alpha\nBETA\ngamma\n");
        assert_eq!(replacement.len(), 1, "{replacement:?}");
        assert!(replacement[0].contains("replacement"), "{replacement:?}");
        // Deleting a line in the middle shifts the rest: every later slot is wrong.
        let middle = book_slot_problems(BASE, "alpha\ngamma\n");
        assert!(
            middle
                .iter()
                .any(|p| p.contains("slot 2") && p.contains("removed")),
            "{middle:?}"
        );
        // Deleting the last line.
        let last = book_slot_problems(BASE, "alpha\nbeta\n");
        assert_eq!(last.len(), 1, "{last:?}");
        assert!(
            last[0].contains("gamma") && last[0].contains("removed"),
            "{last:?}"
        );
        // Deleting everything.
        assert_eq!(book_slot_problems(BASE, "# only a header\n").len(), 3);
    }

    #[test]
    fn reads_toml_strings() {
        let text = "[dataset]\ncommit = \"abc\"\nother = \"x\"";
        assert_eq!(toml_string(text, "commit").as_deref(), Some("abc"));
        assert_eq!(toml_string(text, "missing"), None);
    }

    pub(super) fn temp_tree(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("cast-iron-xtask-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("entries")).unwrap();
        fs::write(dir.join("entries/a.md"), "alpha").unwrap();
        fs::write(dir.join("b.toml"), "beta").unwrap();
        dir
    }

    #[test]
    fn tree_hash_follows_the_documented_listing() {
        let dir = temp_tree("listing");
        let a = hex(&Sha256::digest(b"alpha"));
        let b = hex(&Sha256::digest(b"beta"));
        // Byte order of the path: "b.toml" sorts before "entries/a.md".
        let listing = format!("{b}  b.toml\n{a}  entries/a.md\n");
        assert_eq!(
            tree_hash(&dir).unwrap(),
            hex(&Sha256::digest(listing.as_bytes()))
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn tree_hash_changes_with_content_and_with_path() {
        let dir = temp_tree("change");
        let before = tree_hash(&dir).unwrap();
        fs::write(dir.join("b.toml"), "gamma").unwrap();
        let edited = tree_hash(&dir).unwrap();
        assert_ne!(before, edited);
        fs::write(dir.join("b.toml"), "beta").unwrap();
        fs::rename(dir.join("b.toml"), dir.join("c.toml")).unwrap();
        assert_ne!(before, tree_hash(&dir).unwrap());
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn tree_hash_refuses_a_symbolic_link() {
        let dir = temp_tree("link");
        std::os::unix::fs::symlink("b.toml", dir.join("link")).unwrap();
        assert!(tree_hash(&dir).unwrap_err().contains("not a regular file"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_committed_corpus_pin_is_well_formed() {
        let pin = read_corpus_pin().unwrap();
        assert_eq!(pin.commit.len(), 40);
        assert_eq!(pin.tree_sha256.len(), 64);
        assert!(pin.repository.starts_with("https://github.com/"));
        assert!(pin.tag.as_deref().is_some_and(|tag| tag.starts_with('v')));
    }

    #[test]
    fn content_takes_no_arguments() {
        assert!(content(&["--psrd".to_string()]).is_err());
        assert!(content(&["--from-upstream".to_string()]).is_err());
    }

    #[test]
    fn only_the_preload_of_the_wasm_file_leaves_the_page() {
        let scripts = r#"<link rel="modulepreload" href="./web.js" crossorigin="anonymous">"#;
        let wasm = r#"<link rel="preload" href="./web_bg.wasm" crossorigin="anonymous" as="fetch" type="application/wasm">"#;
        let page = |links: &str| format!("<head><link rel=\"icon\" href=\"i.svg\">{links}</head>");
        assert_eq!(
            without_wasm_preload(&page(&format!("{scripts}{wasm}"))),
            Ok(page(scripts))
        );
        assert!(without_wasm_preload(&page(scripts)).is_err());
        assert!(without_wasm_preload(&page(&format!("{wasm}{wasm}"))).is_err());
    }

    #[test]
    fn snippet_directories_take_a_content_hash_and_references_follow() {
        let build = |bridge: &str| {
            let dir = std::env::temp_dir().join(format!(
                "xtask-snip-{}-{}",
                std::process::id(),
                bridge.len()
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(dir.join("snippets/web-1/js")).unwrap();
            fs::write(dir.join("snippets/web-1/js/bridge.js"), bridge).unwrap();
            fs::write(
                dir.join("web-abc.js"),
                "import * as b from './snippets/web-1/js/bridge.js';\nimports['./snippets/web-1/js/bridge.js'] = b;",
            )
            .unwrap();
            fs::write(dir.join("index.html"), {
                let page = r#"<link rel="modulepreload" href="/x/snippets/web-1/js/bridge.js">
<link rel="modulepreload" href="/x/web-abc.js">
<script type="module">import init from '/x/web-abc.js';</script>"#;
                format!(
                    "script-src 'self' '{}'; style-src 'self' 'sha256-untouched'; {page}",
                    boot_script_hash(page).unwrap()
                )
            })
            .unwrap();
            fs::write(dir.join("sw.js"), "snippets/web-1/").unwrap();
            content_address_snippets(&dir).unwrap();
            let names: Vec<String> = fs::read_dir(dir.join("snippets"))
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect();
            assert_eq!(names.len(), 1);
            let name = names[0].clone();
            assert!(name.starts_with("web-1-") && name.len() == "web-1-".len() + 12);
            let index = fs::read_to_string(dir.join("index.html")).unwrap();
            let module = index
                .split_once("import init from '/x/")
                .unwrap()
                .1
                .split_once('\'')
                .unwrap()
                .0;
            let glue = fs::read_to_string(dir.join(module)).unwrap();
            assert!(!dir.join("web-abc.js").exists());
            assert_eq!(index.matches(module).count(), 2);
            assert!(index.contains(&boot_script_hash(&index).unwrap()));
            assert!(index.contains("style-src 'self' 'sha256-untouched'"));
            assert!(glue.contains("imports['./snippets/web-1/js/bridge.js']"));
            assert!(
                glue.contains(&format!("./snippets/{name}/js/bridge.js")),
                "{glue}"
            );
            assert!(index.contains(&format!("/x/snippets/{name}/js/bridge.js")));
            // sw.js is stamped afterwards from the directory listing, not rewritten here.
            assert_eq!(
                fs::read_to_string(dir.join("sw.js")).unwrap(),
                "snippets/web-1/"
            );
            fs::remove_dir_all(&dir).unwrap();
            module.to_owned()
        };
        let first = build("export function a() {}");
        assert_eq!(first, build("export function a() {}"), "deterministic");
        assert_ne!(
            first,
            build("export function a() {} export function b() {}")
        );
    }

    #[test]
    fn stamping_lists_shell_files_and_excludes_content() {
        let dir = std::env::temp_dir().join(format!("xtask-stamp-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("content/v1")).unwrap();
        fs::write(
            dir.join("sw.js"),
            "v='__SHELL_VERSION__';f=\"__SHELL_FILES__\";d='__SHELL_DATE__';r='__SHELL_RELEASE__';",
        )
        .unwrap();
        fs::write(dir.join("index.html"), "x").unwrap();
        fs::write(dir.join(".trunk-lock"), "").unwrap();
        fs::write(dir.join("content/v1/a.json"), "{}").unwrap();
        stamp_shell(&dir, "1.2.3", Some("2026-11-07")).unwrap();
        let stamped = fs::read_to_string(dir.join("sw.js")).unwrap();
        let sha = hex(&Sha256::digest("x"));
        assert!(
            stamped.contains(&format!("f=[[\"index.html\",\"{sha}\"]];")),
            "{stamped}"
        );
        assert!(stamped.contains("d='2026-11-07';"), "{stamped}");
        assert!(stamped.contains("r='1.2.3';"), "{stamped}");
        assert!(!stamped.contains("__SHELL_VERSION__"));
        assert!(!stamped.contains("__SHELL_DATE__"));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn stamping_without_a_commit_date_leaves_the_date_empty() {
        let dir = std::env::temp_dir().join(format!("xtask-stamp-nodate-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("sw.js"),
            "v='__SHELL_VERSION__';f=\"__SHELL_FILES__\";d='__SHELL_DATE__';r='__SHELL_RELEASE__';",
        )
        .unwrap();
        fs::write(dir.join("index.html"), "x").unwrap();
        stamp_shell(&dir, "1.2.3", None).unwrap();
        let stamped = fs::read_to_string(dir.join("sw.js")).unwrap();
        assert!(stamped.contains("d='';"), "{stamped}");
        assert!(!stamped.contains("__SHELL_DATE__"));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_changelog_starts_with_the_workspace_version() {
        let path = root().join("sources/changelog.toml");
        read_changelog(&path, APP_VERSION).unwrap();
        let error = read_changelog(&path, "99.0.0").unwrap_err();
        assert!(error.contains("Cargo.toml is 99.0.0"), "{error}");
    }

    #[test]
    fn a_corpus_pin_without_its_changelog_line_fails() {
        let changelog =
            read_changelog(&root().join("sources/changelog.toml"), APP_VERSION).unwrap();
        let named = changelog.newest_corpus().to_string();
        changelog_names_corpus(&changelog, Some(&named)).unwrap();
        let error = changelog_names_corpus(&changelog, Some("v99.0.0")).unwrap_err();
        assert!(error.contains("pins v99.0.0"), "{error}");
        assert!(changelog_names_corpus(&changelog, None).is_err());
    }

    #[test]
    fn only_an_iso_commit_date_is_accepted() {
        assert!(is_iso_date("2026-11-07"));
        for bad in [
            "",
            "2026-1-7",
            "2026/11/07",
            "07 Nov 2026",
            "2026-11-07T00:00",
        ] {
            assert!(!is_iso_date(bad), "{bad:?}");
        }
    }
}
