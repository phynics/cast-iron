//! What a release changed, in the rows of "Version & updates" (#1008). The notes are plain text
//! in lists (AGENTS.md rule 2). Without notes there is no disclosure and no heading.

use crate::fmt;
use crate::views::icons;
use cast_iron_schema::{NotesSince, ReleaseNotes};
use leptos::prelude::*;

/// "What’s new in 1.1.0", with the earlier releases behind a second disclosure. `None` when the
/// notes do not cover the installed `version`. `row` (`app` or `library`) keeps the names of the
/// disclosures of the two rows apart.
pub fn installed(
    mut releases: Vec<ReleaseNotes>,
    version: Option<&str>,
    row: &str,
) -> Option<AnyView> {
    let at = releases
        .iter()
        .position(|release| Some(release.version.as_str()) == version)?;
    let earlier = releases.split_off(at + 1);
    let current = releases.pop()?;
    let earlier =
        (!earlier.is_empty()).then(|| fold(format!("Earlier {row} releases"), by_release(earlier)));
    let summary = format!("What’s new in {}", current.version);
    Some(fold(
        summary,
        view! { {sentences(current.notes)}{earlier} }.into_any(),
    ))
}

/// The space of a closed disclosure, so that the notes do not move the page when they arrive.
pub fn placeholder() -> AnyView {
    fold("What’s new".to_string(), ().into_any())
}

/// What an update changes.
pub fn waiting(mut since: NotesSince, row: &str) -> Option<AnyView> {
    let summary = waiting_summary(&since, row)?;
    let body = if since.releases.len() > 1 {
        by_release(since.releases)
    } else {
        sentences(since.releases.pop()?.notes)
    };
    Some(fold(summary, body))
}

fn waiting_summary(since: &NotesSince, row: &str) -> Option<String> {
    let first = since.releases.first()?;
    let count = since.releases.len();
    Some(if count == 1 {
        format!("What changes in {}", first.version)
    } else {
        let last = if since.complete { "" } else { "the last " };
        format!("What changes in {last}{count} {row} releases")
    })
}

fn fold(summary: String, body: AnyView) -> AnyView {
    view! {
        <details class="release-notes">
            <summary>{icons::chevron_right("disclosure-chevron")}<span>{summary}</span></summary>
            {body}
        </details>
    }
    .into_any()
}

fn by_release(releases: Vec<ReleaseNotes>) -> AnyView {
    releases
        .into_iter()
        .map(|release| {
            let date = release
                .date
                .as_deref()
                .and_then(fmt::day_month_year)
                .map(|date| view! { <span class="muted">{format!(" · {date}")}</span> });
            view! {
                <h4>{release.version}{date}</h4>
                {sentences(release.notes)}
            }
        })
        .collect_view()
        .into_any()
}

fn sentences(notes: Vec<String>) -> AnyView {
    if notes.is_empty() {
        return view! { <p>"Only the rules library changed."</p> }.into_any();
    }
    view! { <ul>{notes.into_iter().map(|note| view! { <li>{note}</li> }).collect_view()}</ul> }
        .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;
    use cast_iron_schema::notes_since;

    #[test]
    fn a_list_that_was_cut_says_so() {
        // A manifest holds ten releases, here v0.2.12 down to v0.2.3.
        let releases: Vec<ReleaseNotes> = (3..=12)
            .rev()
            .map(|n| ReleaseNotes {
                version: format!("v0.2.{n}"),
                date: None,
                notes: vec!["Rules.".into()],
            })
            .collect();
        let summary = |installed| waiting_summary(&notes_since(&releases, installed), "library");
        assert_eq!(
            summary(Some("v0.2.1")).as_deref(),
            Some("What changes in the last 10 library releases")
        );
        assert_eq!(
            summary(Some("v0.2.3")).as_deref(),
            Some("What changes in 9 library releases")
        );
        assert_eq!(
            summary(Some("v0.2.11")).as_deref(),
            Some("What changes in v0.2.12")
        );
        assert_eq!(summary(Some("v0.2.12")), None);
    }
}
