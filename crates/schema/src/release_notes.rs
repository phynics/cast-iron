//! What a release changed, in the words of a reader (#1008).
//!
//! The app shell carries the notes of the app ([`APP_NOTES_FILE`]), and `content/manifest.json`
//! those of the library ([`crate::ContentManifest::releases`]). Both come from
//! `sources/changelog.toml`.

use serde::{Deserialize, Serialize};

/// The file in the app shell that holds the notes of the app: a JSON list of [`ReleaseNotes`],
/// newest first.
pub const APP_NOTES_FILE: &str = "changelog.json";

/// The license notices of the Rust code in the app: a shell file that `xtask build-site`
/// writes and the Legal page shows.
pub const CRATE_LICENSES_FILE: &str = "crate-licenses.txt";

/// One release and its notes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseNotes {
    /// The app version (`1.1.0`), or the corpus tag of a library (`v0.1.86`).
    pub version: String,
    /// `YYYY-MM-DD`. Missing while the release is prepared.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    /// Plain sentences. Empty for an app release that changed only the library.
    #[serde(default)]
    pub notes: Vec<String>,
}

/// The three numbers of `1.1.0` or `v0.1.86`. They compare as versions do: `1.10.0` is newer
/// than `1.9.0`.
pub fn version_numbers(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.strip_prefix('v').unwrap_or(version).split('.');
    let mut next = || parts.next()?.parse::<u32>().ok();
    let numbers = [next()?, next()?, next()?];
    parts.next().is_none().then_some(numbers)
}

/// What an update changes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NotesSince {
    /// The releases after the installed one, newest first.
    pub releases: Vec<ReleaseNotes>,
    /// The list goes back to the installed version. It does not when the reader skipped more
    /// releases than a manifest holds, so `releases` are then only the last ones.
    pub complete: bool,
}

/// The releases after `installed`, in the order they came. All of them when the installed version
/// is not known, because only a release from before the notes has none.
pub fn notes_since(releases: &[ReleaseNotes], installed: Option<&str>) -> NotesSince {
    let installed = installed.and_then(version_numbers);
    // `None` sorts before every version.
    let newer = |release: &&ReleaseNotes| version_numbers(&release.version) > installed;
    NotesSince {
        releases: releases.iter().filter(newer).cloned().collect(),
        complete: !releases.iter().all(|release| newer(&release)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn releases(versions: &[&str]) -> Vec<ReleaseNotes> {
        versions
            .iter()
            .map(|version| ReleaseNotes {
                version: version.to_string(),
                date: None,
                notes: vec![],
            })
            .collect()
    }

    fn since(versions: &[&str], installed: Option<&str>) -> Vec<String> {
        notes_since(&releases(versions), installed)
            .releases
            .into_iter()
            .map(|release| release.version)
            .collect()
    }

    #[test]
    fn versions_compare_by_number() {
        assert!(version_numbers("1.10.0") > version_numbers("1.9.9"));
        assert_eq!(version_numbers("v0.1.86"), Some([0, 1, 86]));
        for bad in ["", "1.1", "1.1.0.0", "1.x.0", "v", "vv1.1.0"] {
            assert_eq!(version_numbers(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_reader_who_skipped_releases_gets_each_of_them() {
        let all = ["1.3.0", "1.2.1", "1.2.0", "1.1.0"];
        assert_eq!(since(&all, Some("1.1.0")), ["1.3.0", "1.2.1", "1.2.0"]);
        // An installed version that the list does not name still has its place.
        assert_eq!(since(&all, Some("1.2.5")), ["1.3.0"]);
        assert!(since(&all, Some("1.3.0")).is_empty());
        assert!(since(&all, Some("2.0.0")).is_empty());
        assert_eq!(since(&["v0.1.90", "v0.1.86"], Some("v0.1.86")), ["v0.1.90"]);
        assert_eq!(since(&all, None).len(), 4);
    }

    /// The corpus went from the `v0.1.N` tags to `v1.0.0`.
    #[test]
    fn the_first_version_one_library_is_newer_than_every_earlier_one() {
        assert!(version_numbers("v1.0.0") > version_numbers("v0.1.90"));
        assert_eq!(
            since(&["v1.0.0", "v0.1.90", "v0.1.86"], Some("v0.1.90")),
            ["v1.0.0"]
        );
        assert!(since(&["v1.0.0", "v0.1.90"], Some("v1.0.0")).is_empty());
    }

    #[test]
    fn a_list_that_stops_before_the_installed_version_is_not_complete() {
        let all = releases(&["v0.1.90", "v0.1.88"]);
        let complete = |installed| notes_since(&all, installed).complete;
        assert!(complete(Some("v0.1.88")) && complete(Some("v0.1.89")));
        assert!(!complete(Some("v0.1.86")));
        assert!(!complete(None));
    }
}
