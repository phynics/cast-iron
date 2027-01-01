//! What a release changed, in the rows of About and in a sheet of Settings (#1008). The notes are plain text
//! in lists (AGENTS.md rule 2). Without notes there is no disclosure and no heading.

use crate::fmt;
use crate::ui_language::{UiLanguage, label, use_ui_language};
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
    let language = use_ui_language();
    let earlier_title = match row {
        "app" => ("Earlier app releases", "Frühere App-Versionen"),
        _ => ("Earlier library releases", "Frühere Bibliotheksversionen"),
    };
    let earlier = (!earlier.is_empty())
        .then(|| fold(label(earlier_title.0, earlier_title.1), by_release(earlier)));
    let summary = move || {
        format!(
            "{} {}",
            language.get().text("What’s new in", "Neu in"),
            current.version
        )
    };
    Some(fold(
        summary,
        view! { {sentences(current.notes)}{earlier} }.into_any(),
    ))
}

/// The space of a closed disclosure, so that the notes do not move the page when they arrive.
pub fn placeholder() -> AnyView {
    view! { <div class="notes-pending">{fold(label("What’s new", "Neuigkeiten"), ().into_any())}</div> }
        .into_any()
}

/// What an update changes, for a sheet under `waiting_summary`.
pub fn waiting(mut since: NotesSince) -> AnyView {
    if since.releases.len() > 1 {
        return by_release(since.releases);
    }
    let Some(release) = since.releases.pop() else {
        return ().into_any();
    };
    let language = use_ui_language();
    let date = (release.date.as_deref()).and_then(fmt::day_month_year);
    view! {
        {date.map(|date| view! { <p class="muted">{move || format!("{} {date}", language.get().text("Released", "Veröffentlicht"))}</p> })}
        {sentences(release.notes)}
    }
    .into_any()
}

/// For an update that has no notes because its rules have the installed tag (#1044): the library
/// was only prepared again, and the download needs a reason.
pub fn same_rules(
    since: &NotesSince,
    installed: Option<&str>,
    offered: Option<&str>,
    language: UiLanguage,
) -> Option<&'static str> {
    (since.releases.is_empty() && installed.is_some() && installed == offered).then_some(
        language.text(
            "The rules are the same. They were prepared again for new features.",
            "Die Regeln sind unverändert. Die Bibliothek wurde für neue Funktionen aufbereitet.",
        ),
    )
}

/// The name of what an update changes. `None` without notes.
pub fn waiting_summary(since: &NotesSince, row: &str, language: UiLanguage) -> Option<String> {
    let first = since.releases.first()?;
    let count = since.releases.len();
    Some(if count == 1 {
        format!(
            "{} {}",
            language.text("What changes in", "Änderungen in"),
            first.version
        )
    } else {
        let releases = if row == "app" {
            "App-Versionen"
        } else {
            "Bibliotheksversionen"
        };
        match language {
            UiLanguage::English => {
                let last = if since.complete { "" } else { "the last " };
                format!("What changes in {last}{count} {row} releases")
            }
            UiLanguage::German => {
                let last = if since.complete { "" } else { "letzten " };
                format!("Änderungen in {last}{count} {releases}")
            }
        }
    })
}

fn fold(summary: impl IntoView, body: AnyView) -> AnyView {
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
                <h3>{release.version}{date}</h3>
                {sentences(release.notes)}
            }
        })
        .collect_view()
        .into_any()
}

fn sentences(notes: Vec<String>) -> AnyView {
    if notes.is_empty() {
        return view! { <p>{label("Only the rules library changed.", "Nur die Regelbibliothek wurde geändert.")}</p> }.into_any();
    }
    view! { <ul>{notes.into_iter().map(|note| view! { <li lang="en">{note}</li> }).collect_view()}</ul> }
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
        let summary = |installed| {
            waiting_summary(
                &notes_since(&releases, installed),
                "library",
                UiLanguage::English,
            )
        };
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

    #[test]
    fn only_an_update_with_the_installed_rules_and_no_notes_says_so() {
        let release = |version: &str| ReleaseNotes {
            version: version.to_string(),
            date: None,
            notes: vec!["New rules.".to_string()],
        };
        let says = |releases: &[ReleaseNotes], installed, offered| {
            same_rules(
                &notes_since(releases, installed),
                installed,
                offered,
                UiLanguage::English,
            )
            .is_some()
        };
        let old = [release("v0.1.87")];
        let new = [release("v0.1.88"), release("v0.1.87")];
        // The same tag.
        assert!(says(&old, Some("v0.1.87"), Some("v0.1.87")));
        // A new tag with notes, and without them.
        assert!(!says(&new, Some("v0.1.87"), Some("v0.1.88")));
        assert!(!says(&old, Some("v0.1.87"), Some("v0.1.88")));
        // No installed library tag.
        assert!(!says(&old, None, Some("v0.1.87")));
        // An old manifest or saved check without a tag, on one side or both.
        assert!(!says(&[], Some("v0.1.87"), None));
        assert!(!says(&[], None, None));
    }
}
