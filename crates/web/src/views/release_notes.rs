//! What a release changed, in the rows of "Version & updates" (#1008). The notes are plain text
//! in lists (AGENTS.md rule 2). Without notes there is no disclosure and no heading.

use crate::fmt;
use crate::views::icons;
use cast_iron_schema::ReleaseNotes;
use leptos::prelude::*;

/// "What’s new in 1.1.0", with the earlier releases behind a second disclosure. `None` when the
/// notes do not cover the installed `version`.
pub fn installed(mut releases: Vec<ReleaseNotes>, version: Option<&str>) -> Option<AnyView> {
    let at = releases
        .iter()
        .position(|release| Some(release.version.as_str()) == version)?;
    let earlier = releases.split_off(at + 1);
    let current = releases.pop()?;
    let earlier =
        (!earlier.is_empty()).then(|| fold("Earlier releases".to_string(), by_release(earlier)));
    let summary = format!("What’s new in {}", current.version);
    Some(fold(
        summary,
        view! { {sentences(current.notes)}{earlier} }.into_any(),
    ))
}

/// What an update changes. `releases` are those after the installed one, newest first; `row`
/// (`app` or `library`) keeps the names of the two rows apart.
pub fn waiting(mut releases: Vec<ReleaseNotes>, row: &str) -> Option<AnyView> {
    if releases.len() > 1 {
        let summary = format!("What changes in {} {row} releases", releases.len());
        return Some(fold(summary, by_release(releases)));
    }
    let only = releases.pop()?;
    let summary = format!("What changes in {}", only.version);
    Some(fold(summary, sentences(only.notes)))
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
