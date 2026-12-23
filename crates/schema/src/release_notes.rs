//! What a release changed, in the words of a reader (#1008).
//!
//! The app shell carries the notes of the app ([`APP_NOTES_FILE`]), and `content/manifest.json`
//! those of the library ([`crate::ContentManifest::releases`]). Both come from
//! `sources/changelog.toml`.

use serde::{Deserialize, Serialize};

/// The file in the app shell that holds the notes of the app: a JSON list of [`ReleaseNotes`],
/// newest first.
pub const APP_NOTES_FILE: &str = "changelog.json";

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

/// The releases after `installed`, in the order they came. All of them when the installed version
/// is not known, because only a release from before the notes has none.
pub fn notes_since(releases: &[ReleaseNotes], installed: Option<&str>) -> Vec<ReleaseNotes> {
    let installed = installed.and_then(version_numbers);
    releases
        .iter()
        // `None` sorts before every version.
        .filter(|release| version_numbers(&release.version) > installed)
        .cloned()
        .collect()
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
}
