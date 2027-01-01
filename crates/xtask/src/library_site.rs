//! `cargo xtask library-site <site.tar>`: the site of a library release (docs/releasing.md,
//! "Publish a new library only").
//!
//! It is the released site with another `content/`. Every other file is copied from the release
//! archive (`scripts/release-archive.py`), not built again, so an installed app sees no app update.

use crate::{
    APP_VERSION, Result, changelog_names_corpus, collect_tree, copy_library, read_changelog,
    read_corpus_pin, read_manifest, root, verify_generated_content, verify_published_content,
};
use std::fs;
use std::path::Path;
use std::process::Command;

pub(crate) fn run(args: &[String]) -> Result {
    let [archive] = args else {
        return Err("usage: library-site <cast-iron-site-vX.Y.Z.tar>".into());
    };
    let root = root();
    let changelog = read_changelog(&root.join("sources/changelog.toml"), APP_VERSION)?;
    let pin = read_corpus_pin()?;
    changelog_names_corpus(&changelog, pin.tag.as_deref())?;
    assemble(
        Path::new(archive),
        &root.join("generated/content"),
        &root.join("target/library-site"),
        &root.join("dist"),
        APP_VERSION,
        pin.tag.as_deref(),
    )
}

/// Writes `dist`: the site in `archive`, which is that of `version`, with the library of `content`,
/// which is that of the corpus `tag`. `stage` is where the archive is unpacked; it is removed.
fn assemble(
    archive: &Path,
    content: &Path,
    stage: &Path,
    dist: &Path,
    version: &str,
    tag: Option<&str>,
) -> Result {
    verify_generated_content(content)?;
    let library = read_manifest(content)?;
    if library.corpus_tag.as_deref() != tag {
        return Err(format!(
            "{} holds the library of {}, but sources/corpus.toml pins {}; run `cargo xtask content`",
            content.display(),
            library.corpus_tag.as_deref().unwrap_or("no tag"),
            tag.unwrap_or("no tag")
        ));
    }
    remove(stage)?;
    unpack(archive, stage)?;
    let mut files = Vec::new();
    collect_tree(stage, stage, &mut files)?;
    // The archive has one folder, and in it the site and the notices that release-archive.py adds.
    let top = format!("cast-iron-{version}/");
    let site = format!("{top}cast-iron/");
    if let Some((name, _)) = files.iter().find(|(name, _)| !name.starts_with(&top)) {
        return Err(format!(
            "{} is not the site archive of version {version}: it holds {name}",
            archive.display()
        ));
    }
    let files: Vec<_> = files
        .iter()
        .filter_map(|(name, path)| Some((name.strip_prefix(&site)?, path)))
        .collect();
    for needed in [
        "index.html",
        "sw.js",
        cast_iron_schema::APP_NOTES_FILE,
        "content/manifest.json",
    ] {
        if !files.iter().any(|(name, _)| *name == needed) {
            return Err(format!("{} has no {site}{needed}", archive.display()));
        }
    }

    let released = stage.join(&site);
    let built = built_version(&released.join(cast_iron_schema::APP_NOTES_FILE))?;
    if built != version {
        return Err(format!(
            "{} holds the site of version {built}, not {version}",
            archive.display()
        ));
    }
    // The released app reads the new library, so its format must be the one it was released with.
    let schema = read_manifest(&released.join("content"))?.schema_version;
    if library.schema_version != schema {
        return Err(format!(
            "the library has schema {}, but the released app has schema {schema}; this needs an app release",
            library.schema_version
        ));
    }

    remove(dist)?;
    for (name, path) in files {
        if name.starts_with("content/") {
            continue;
        }
        let target = dist.join(name);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        fs::copy(path, &target).map_err(|e| format!("cannot copy {name}: {e}"))?;
    }
    copy_library(content, &dist.join("content"))?;
    let count = verify_published_content(&dist.join("content"))?;
    remove(stage)?;
    println!(
        "library site: the app of {version} with the library of {} ({count} files) in {}",
        tag.unwrap_or("no tag"),
        dist.display()
    );
    Ok(())
}

fn remove(dir: &Path) -> Result {
    match fs::remove_dir_all(dir) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("{}: {e}", dir.display())),
    }
}

/// `tar` refuses members that would leave `into`; links are refused when the tree is read.
fn unpack(archive: &Path, into: &Path) -> Result {
    fs::create_dir_all(into).map_err(|e| format!("{}: {e}", into.display()))?;
    let status = Command::new("tar")
        .arg("-xf")
        .arg(archive)
        .arg("-C")
        .arg(into)
        .status()
        .map_err(|e| format!("cannot start tar: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("cannot unpack {}: {status}", archive.display()))
    }
}

/// The version of a built site: that of the first block of its app notes.
fn built_version(notes: &Path) -> Result<String> {
    let bytes = fs::read(notes).map_err(|e| format!("{}: {e}", notes.display()))?;
    let releases: Vec<cast_iron_schema::ReleaseNotes> =
        serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", notes.display()))?;
    releases
        .into_iter()
        .next()
        .map(|release| release.version)
        .ok_or_else(|| format!("{} names no release", notes.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{write_gzip_library, write_manifest};
    use crate::{hex, list_files};
    use sha2::{Digest, Sha256};
    use std::path::PathBuf;

    const VERSION: &str = "1.2.3";
    const APP: [(&str, &str); 4] = [
        ("index.html", "<base href=\"./\">"),
        ("sw.js", "const SHELL = '0123';"),
        ("changelog.json", r#"[{"version":"1.2.3","notes":[]}]"#),
        ("snippets/a/bridge.js", "export function a() {}"),
    ];

    struct Case {
        dir: PathBuf,
    }

    impl Drop for Case {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    impl Case {
        /// A released site in `release/` as the archive holds it, and a compiled library of the
        /// corpus `v9.9.9` in `library/`.
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "cast-iron-library-site-{name}-{}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&dir);
            let case = Self { dir };
            for (path, text) in APP {
                case.write(&format!("release/cast-iron-1.2.3/cast-iron/{path}"), text);
            }
            for path in ["README.txt", "NOTICE.txt", "LICENSE", "LICENSES/MIT.txt"] {
                case.write(&format!("release/cast-iron-1.2.3/{path}"), "notice");
            }
            let old = case.dir.join("release/cast-iron-1.2.3/cast-iron/content");
            write_gzip_library(&old);
            case.write(
                "release/cast-iron-1.2.3/cast-iron/content/old.txt",
                "old library",
            );

            let content = case.dir.join("library");
            let mut manifest = write_gzip_library(&content);
            manifest.corpus_tag = Some("v9.9.9".into());
            write_manifest(&content, &manifest);
            case.write("dist/stale.js", "from an earlier build");
            case
        }

        fn write(&self, path: &str, text: &str) {
            let path = self.dir.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }

        /// Packs `release/` and runs the command on it.
        fn assemble(&self) -> Result {
            let archive = self.dir.join("site.tar");
            let status = Command::new("tar")
                .arg("-cf")
                .arg(&archive)
                .arg("-C")
                .arg(self.dir.join("release"))
                .arg(".")
                .status()
                .unwrap();
            assert!(status.success());
            assemble(
                &archive,
                &self.dir.join("library"),
                &self.dir.join("stage"),
                &self.dir.join("dist"),
                VERSION,
                Some("v9.9.9"),
            )
        }

        fn refused(&self, reason: &str) {
            let error = self.assemble().unwrap_err();
            assert!(error.contains(reason), "{error}");
            // Nothing of an earlier build was touched.
            assert!(self.dir.join("dist/stale.js").exists());
        }

        /// The files of `dist/` with their hashes.
        fn dist(&self) -> Vec<(String, String)> {
            let dist = self.dir.join("dist");
            let mut found = Vec::new();
            list_files(&dist, &mut found).unwrap();
            let mut found: Vec<_> = found
                .iter()
                .map(|path| {
                    (
                        path.strip_prefix(&dist)
                            .unwrap()
                            .to_str()
                            .unwrap()
                            .to_string(),
                        hex(&Sha256::digest(fs::read(path).unwrap())),
                    )
                })
                .collect();
            found.sort();
            found
        }
    }

    #[test]
    fn only_the_library_differs_from_the_released_site() {
        let case = Case::new("ok");
        case.assemble().unwrap();
        let dist = case.dist();
        let (library, app): (Vec<_>, Vec<_>) = dist
            .into_iter()
            .partition(|(name, _)| name.starts_with("content/"));
        let mut expected: Vec<_> = APP
            .iter()
            .map(|(name, text)| (name.to_string(), hex(&Sha256::digest(text))))
            .collect();
        expected.sort();
        assert_eq!(app, expected);
        // The new manifest and its stored files, and nothing of the old library.
        assert_eq!(library.len(), 5, "{library:?}");
        assert_eq!(
            fs::read(case.dir.join("dist/content/manifest.json")).unwrap(),
            fs::read(case.dir.join("library/manifest.json")).unwrap()
        );
        assert!(!case.dir.join("stage").exists());
    }

    #[test]
    fn the_archive_of_another_version_is_refused() {
        let case = Case::new("other-notes");
        case.write(
            "release/cast-iron-1.2.3/cast-iron/changelog.json",
            r#"[{"version":"1.2.2","notes":[]}]"#,
        );
        case.refused("holds the site of version 1.2.2, not 1.2.3");

        let case = Case::new("other-folder");
        fs::rename(
            case.dir.join("release/cast-iron-1.2.3"),
            case.dir.join("release/cast-iron-1.2.2"),
        )
        .unwrap();
        case.refused("not the site archive of version 1.2.3");
    }

    #[test]
    fn an_archive_that_is_not_a_whole_site_is_refused() {
        let case = Case::new("no-worker");
        fs::remove_file(case.dir.join("release/cast-iron-1.2.3/cast-iron/sw.js")).unwrap();
        case.refused("has no cast-iron-1.2.3/cast-iron/sw.js");

        let case = Case::new("link");
        std::os::unix::fs::symlink(
            "index.html",
            case.dir.join("release/cast-iron-1.2.3/cast-iron/link"),
        )
        .unwrap();
        case.refused("not a regular file");
    }

    #[test]
    fn a_library_that_the_released_app_cannot_take_is_refused() {
        let case = Case::new("schema");
        let old = case.dir.join("release/cast-iron-1.2.3/cast-iron/content");
        let mut manifest = read_manifest(&old).unwrap();
        manifest.schema_version -= 1;
        write_manifest(&old, &manifest);
        case.refused("needs an app release");

        let case = Case::new("stale");
        let content = case.dir.join("library");
        let mut manifest = read_manifest(&content).unwrap();
        manifest.corpus_tag = Some("v9.9.8".into());
        write_manifest(&content, &manifest);
        case.refused("pins v9.9.9");

        let case = Case::new("changed");
        let manifest = read_manifest(&case.dir.join("library")).unwrap();
        case.write(&format!("library/{}", manifest.files[0].path), "changed");
        case.refused("does not match");
    }
}
