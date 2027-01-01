//! `sources/changelog.toml`: what each release changed, for a reader (#1008).
//!
//! The site build writes the app notes into the app shell, and the compiler writes the library
//! notes into the manifest. Both read the file here, so one set of rules holds for both.

use cast_iron_schema::{ReleaseNotes, version_numbers};
use serde::Deserialize;

/// How many library releases the manifest carries. The daily check downloads the manifest, so the
/// list must stay small.
const LIBRARY_RELEASES: usize = 10;

/// The longest note, in characters: about four lines on a phone.
const MAX_NOTE: usize = 240;

/// One `[[release]]` block. A block with a version is an app release. A block without one is a
/// library release: a new rules library under the app version that is live (docs/releasing.md).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Release {
    /// The app version, such as `1.1.0`. A library release has none.
    pub version: Option<String>,
    /// `YYYY-MM-DD`. Only the newest release can be without one.
    pub date: Option<String>,
    /// The corpus tag that the release ships.
    pub corpus: String,
    /// The notes of the app. A library release has none.
    pub app: Option<Vec<String>>,
    pub library: Vec<String>,
}

/// A valid changelog: at least one app release, newest first. The oldest block is an app release.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Changelog {
    #[serde(rename = "release")]
    releases: Vec<Release>,
}

impl Changelog {
    /// Reads and validates the file. The error lists every problem.
    pub fn parse(text: &str) -> Result<Self, String> {
        let changelog: Self =
            toml::from_str(text).map_err(|e| format!("sources/changelog.toml: {e}"))?;
        let problems = changelog.problems();
        if problems.is_empty() {
            Ok(changelog)
        } else {
            Err(format!("sources/changelog.toml: {}", problems.join("; ")))
        }
    }

    /// The app version of the newest app release.
    pub fn newest(&self) -> &str {
        self.releases
            .iter()
            .find_map(|release| release.version.as_deref())
            .expect("a valid changelog has an app release")
    }

    /// The corpus tag of the newest release, of either kind.
    pub fn newest_corpus(&self) -> &str {
        &self.releases[0].corpus
    }

    /// The notes of the app, one item per app release. A release that changed only the library has
    /// an empty list, so that the app can say so. Library releases are left out, so that they do not
    /// change the files of the app.
    pub fn app_notes(&self) -> Vec<ReleaseNotes> {
        self.releases
            .iter()
            .filter_map(|release| {
                Some(ReleaseNotes {
                    version: release.version.clone()?,
                    date: release.date.clone(),
                    notes: release.app.clone().unwrap_or_default(),
                })
            })
            .collect()
    }

    /// The notes of the library whose corpus tag is `tag` and of the ones before it, under their
    /// corpus tags. `date` gives the day of a tag.
    pub fn library_notes(
        &self,
        tag: &str,
        date: impl Fn(&str) -> Option<String>,
    ) -> Vec<ReleaseNotes> {
        self.releases
            .iter()
            .filter(|release| !release.library.is_empty())
            .filter(|release| version_numbers(&release.corpus) <= version_numbers(tag))
            .take(LIBRARY_RELEASES)
            .map(|release| ReleaseNotes {
                version: release.corpus.clone(),
                date: date(&release.corpus),
                notes: release.library.clone(),
            })
            .collect()
    }

    fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        if self.releases.is_empty() {
            problems.push("it has no release".to_string());
        }
        for (index, release) in self.releases.iter().enumerate() {
            let library_release = release.version.is_none();
            let name = release
                .version
                .clone()
                .unwrap_or_else(|| format!("library {}", release.corpus));
            let mut problem = |text: String| problems.push(format!("{name}: {text}"));
            let older = self.releases.get(index + 1);
            let app = release.app.as_deref().unwrap_or_default();
            if let Some(version) = &release.version {
                let number = version_numbers(version);
                if number.is_none_or(|[a, b, c]| format!("{a}.{b}.{c}") != *version) {
                    problem("the version is not three numbers such as 1.1.0".into());
                }
                if release.app.is_none() {
                    problem("it has no `app` list".into());
                }
                let below = self.releases[index + 1..]
                    .iter()
                    .find_map(|older| older.version.as_ref());
                if let Some(below) = below
                    && number <= version_numbers(below)
                {
                    problem(format!("it is not newer than {below} below it"));
                }
            } else {
                if older.is_none() {
                    problem("a library release needs a release below it".into());
                }
                if !app.is_empty() {
                    problem("a library release has no app notes".into());
                }
            }
            let corpus = version_numbers(&release.corpus);
            if corpus.is_none() || !release.corpus.starts_with('v') {
                problem(format!("{:?} is not a corpus tag", release.corpus));
            }
            match &release.date {
                None if index > 0 => problem("only the newest release can have no date".into()),
                Some(date) if !is_date(date) => problem(format!("{date:?} is not YYYY-MM-DD")),
                _ => {}
            }
            if let Some(older) = older {
                if corpus < version_numbers(&older.corpus) {
                    problem("its corpus is older than that of the release below it".into());
                }
                if library_release && corpus == version_numbers(&older.corpus) {
                    problem(
                        "a library release needs a higher corpus tag than the one below".into(),
                    );
                }
                if release.date.is_some() && release.date < older.date {
                    problem("its date is before that of the release below it".into());
                }
            }
            let new_library = older.is_none_or(|older| older.corpus != release.corpus);
            if new_library && release.library.is_empty() {
                problem("a new corpus tag needs library notes".into());
            }
            if !new_library && !release.library.is_empty() {
                problem("it has library notes, but its corpus tag did not change".into());
            }
            if app.is_empty() && release.library.is_empty() {
                problem("it has no notes".into());
            }
            for note in app.iter().chain(&release.library) {
                if !is_plain(note) {
                    problem(format!(
                        "{note:?} is not one plain sentence of 1 to {MAX_NOTE} characters without #, `, [ or <"
                    ));
                }
            }
        }
        problems
    }
}

/// Text that Settings can show as it is: no issue numbers, Markdown or HTML.
fn is_plain(note: &str) -> bool {
    !note.is_empty()
        && note.trim() == note
        && note.chars().count() <= MAX_NOTE
        && !note.contains(|c: char| c.is_control() || matches!(c, '#' | '`' | '[' | '<'))
}

fn is_date(text: &str) -> bool {
    let parts: Vec<&str> = text.split('-').collect();
    let number = |at: usize, digits: usize| {
        parts
            .get(at)
            .filter(|part| part.len() == digits && part.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|part| part.parse::<u32>().ok())
    };
    parts.len() == 3
        && number(0, 4).is_some()
        && number(1, 2).is_some_and(|month| (1..=12).contains(&month))
        && number(2, 2).is_some_and(|day| (1..=31).contains(&day))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = r#"
[[release]]
version = "1.2.1"
corpus = "v0.1.90"
app = []
library = ["Newer rules."]

[[release]]
version = "1.2.0"
date = "2027-01-05"
corpus = "v0.1.86"
app = ["A feature."]
library = []

[[release]]
version = "1.0.0"
date = "2026-12-23"
corpus = "v0.1.86"
app = ["The first release."]
library = ["The first rules."]
"#;

    fn versions(notes: &[ReleaseNotes]) -> Vec<&str> {
        notes.iter().map(|r| r.version.as_str()).collect()
    }

    #[test]
    fn the_app_gets_every_release_and_the_library_its_own_tags() {
        let changelog = Changelog::parse(FILE).unwrap();
        assert_eq!(changelog.newest(), "1.2.1");
        let app = changelog.app_notes();
        assert_eq!(versions(&app), ["1.2.1", "1.2.0", "1.0.0"]);
        assert!(app[0].notes.is_empty() && app[0].date.is_none());

        let day = |tag: &str| (tag == "v0.1.86").then(|| "2026-12-22".to_string());
        let library = changelog.library_notes("v0.1.90", day);
        assert_eq!(versions(&library), ["v0.1.90", "v0.1.86"]);
        assert_eq!(library[0].date, None);
        assert_eq!(library[1].date.as_deref(), Some("2026-12-22"));
        // A library never announces a later one.
        assert_eq!(
            versions(&changelog.library_notes("v0.1.86", day)),
            ["v0.1.86"]
        );
        assert!(changelog.library_notes("v0.1.6", day).is_empty());
    }

    #[test]
    fn the_manifest_gets_a_limited_number_of_releases() {
        let file: String = (1..=30)
            .rev()
            .map(|n| {
                format!(
                    "[[release]]\nversion = \"1.{n}.0\"\ndate = \"2027-01-01\"\ncorpus = \"v0.2.{n}\"\napp = []\nlibrary = [\"Rules {n}.\"]\n"
                )
            })
            .collect();
        let notes = Changelog::parse(&file)
            .unwrap()
            .library_notes("v0.2.30", |_| None);
        assert_eq!(notes.len(), LIBRARY_RELEASES);
        assert_eq!(notes[0].version, "v0.2.30");
    }

    const LIBRARY: &str = r#"
[[release]]
corpus = "v0.1.92"
date = "2027-01-09"
library = ["Rules of a library release."]
"#;

    #[test]
    fn a_library_release_changes_the_library_and_not_the_app() {
        let released = Changelog::parse(FILE).unwrap();
        let file = FILE.replacen(
            "corpus = \"v0.1.90\"",
            "date = \"2027-01-06\"\ncorpus = \"v0.1.90\"",
            1,
        );
        let changelog = Changelog::parse(&format!("{LIBRARY}{file}")).unwrap();
        assert_eq!(changelog.newest(), "1.2.1");
        assert_eq!(changelog.newest_corpus(), "v0.1.92");
        assert_eq!(
            versions(&changelog.app_notes()),
            versions(&released.app_notes())
        );
        let library = changelog.library_notes("v0.1.92", |_| None);
        assert_eq!(versions(&library), ["v0.1.92", "v0.1.90", "v0.1.86"]);
        assert_eq!(library[0].notes, ["Rules of a library release."]);

        // Without a date while it is prepared, and `app = []` says the same as no list.
        let undated = LIBRARY.replace("date = \"2027-01-09\"", "app = []");
        Changelog::parse(&format!("{undated}{file}")).unwrap();

        // An app release above it, under the same rules.
        let above = "[[release]]\nversion = \"1.3.0\"\ncorpus = \"v0.1.92\"\napp = [\"A feature.\"]\nlibrary = []\n";
        let changelog = Changelog::parse(&format!("{above}{LIBRARY}{file}")).unwrap();
        assert_eq!(changelog.newest(), "1.3.0");
        // Its version is still compared with the app release further down.
        let error = Changelog::parse(&format!(
            "{}{LIBRARY}{file}",
            above.replace("1.3.0", "1.2.1")
        ))
        .unwrap_err();
        assert!(error.contains("not newer than 1.2.1"), "{error}");
    }

    #[test]
    fn a_wrong_library_release_names_its_problem() {
        let file = FILE.replacen(
            "corpus = \"v0.1.90\"",
            "date = \"2027-01-06\"\ncorpus = \"v0.1.90\"",
            1,
        );
        let refused = |from: &str, to: &str, reason: &str| {
            assert!(LIBRARY.contains(from), "{from:?}");
            let error =
                Changelog::parse(&format!("{}{file}", LIBRARY.replacen(from, to, 1))).unwrap_err();
            assert!(error.contains(reason), "{error}");
        };
        refused("v0.1.92", "v0.1.90", "needs a higher corpus tag");
        refused("v0.1.92", "v0.1.80", "its corpus is older");
        refused("v0.1.92", "main", "not a corpus tag");
        refused("2027-01-09", "2027-01-05", "its date is before");
        refused(
            "[\"Rules of a library release.\"]",
            "[]",
            "needs library notes",
        );
        refused(
            "library =",
            "app = [\"A feature.\"]\nlibrary =",
            "no app notes",
        );
        refused("library release.", "#12.", "not one plain sentence");

        let error = Changelog::parse(LIBRARY).unwrap_err();
        assert!(error.contains("needs a release below it"), "{error}");
        // An app release names both lists.
        let error = Changelog::parse(&FILE.replacen("app = []\n", "", 1)).unwrap_err();
        assert!(error.contains("no `app` list"), "{error}");
    }

    #[test]
    fn a_wrong_file_names_its_problem() {
        let refused = |from: &str, to: &str, reason: &str| {
            assert!(FILE.contains(from), "{from:?}");
            let error = Changelog::parse(&FILE.replacen(from, to, 1)).unwrap_err();
            assert!(error.contains(reason), "{error}");
        };
        refused("1.2.1", "1.2", "not three numbers");
        refused("1.2.1", "01.2.1", "not three numbers");
        refused("1.2.1", "1.2.0", "not newer than 1.2.0");
        refused("1.2.0", "1.10.0", "not newer than 1.10.0");
        refused("date = \"2027-01-05\"\n", "", "only the newest release");
        refused("2027-01-05", "2027-13-05", "not YYYY-MM-DD");
        refused("2027-01-05", "2026-12-01", "its date is before");
        refused("v0.1.90", "main", "not a corpus tag");
        refused("v0.1.90", "v0.1.80", "its corpus is older");
        refused("[\"Newer rules.\"]", "[]", "needs library notes");
        refused("v0.1.90", "v0.1.86", "did not change");
        refused("A feature.", "Fixes #12.", "not one plain sentence");
        refused("A feature.", " ", "not one plain sentence");
        refused("app = []", "apps = []", "unknown field");
        assert!(
            Changelog::parse("release = []")
                .unwrap_err()
                .contains("no release")
        );
    }
}
