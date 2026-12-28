//! The card of a race page (#1084): the facts that a reader checks first, in the parts of a stat
//! block (`.stat-block`). A strip holds the six ability scores, lines hold the rest, and the last
//! line leads to each trait that the card does not say in full. The values come from
//! `race_summary`; one that the page does not print plainly is not drawn.

use crate::race_summary::{ABILITIES, RaceSummary, Scores};
use crate::route::Route;
use cast_iron_schema::EntryId;
use leptos::prelude::*;

/// A line of labels and values. A pair without a value is left out, and so is a line without one.
/// A number and its unit stay on one line.
fn line(pairs: Vec<(&'static str, Option<String>)>) -> Option<AnyView> {
    let pairs: Vec<_> = pairs
        .into_iter()
        .filter_map(|(label, value)| Some((label, value?.replace(" ft.", "\u{a0}ft."))))
        .collect();
    (!pairs.is_empty()).then(|| {
        let pairs = pairs
            .into_iter()
            .map(|(label, value)| view! { <dt>{label}</dt>" "<dd>{value}</dd>" " })
            .collect_view();
        view! { <div class="stat-row">{pairs}</div> }.into_any()
    })
}

fn joined(values: &[String]) -> Option<String> {
    (!values.is_empty()).then(|| values.join(", "))
}

/// `+2`, `−4`, with the minus sign of the figures.
fn modifier(value: i8) -> String {
    match value {
        0.. => format!("+{value}"),
        _ => format!("−{}", value.unsigned_abs()),
    }
}

fn strip(scores: &Scores) -> AnyView {
    match scores {
        Scores::Fixed(values) => {
            let cells = ABILITIES
                .into_iter()
                .zip(values)
                .map(|(ability, value)| match value {
                    0 => view! {
                        <div class="stat-cell off">
                            <dt>{ability}</dt>
                            <dd><span aria-hidden="true">"–"</span><span class="sr-only">"none"</span></dd>
                        </div>
                    }
                    .into_any(),
                    _ => view! {
                        <div class="stat-cell"><dt>{ability}</dt><dd>{modifier(*value)}</dd></div>
                    }
                    .into_any(),
                })
                .collect_view();
            view! { <dl class="stat-strip strip-abilities strip-race">{cells}</dl> }.into_any()
        }
        Scores::Choice(words) => view! {
            <dl class="stat-strip strip-race strip-choice">
                <div class="stat-cell"><dt>"Ability scores"</dt><dd>{words.clone()}</dd></div>
            </dl>
        }
        .into_any(),
    }
}

/// A trait in the last line of the card.
pub struct CardName {
    pub name: String,
    /// The key of its heading.
    pub anchor: String,
    /// Whether the reader picked it (#1104).
    pub chosen: bool,
}

/// `None` when the page prints no value plainly. `score_notes` say what the ability scores do not say
/// in numbers. `id` and `book` are the page's own address.
pub fn race_card(
    summary: &RaceSummary,
    score_notes: &[String],
    names: &[CardName],
    id: &EntryId,
    book: Option<&String>,
) -> Option<AnyView> {
    if summary.is_empty() {
        return None;
    }
    let last = names.len().saturating_sub(1);
    let links = names
        .iter()
        .enumerate()
        .map(|(at, item)| {
            let href = Route::Entry {
                id: id.clone(),
                anchor: Some(item.anchor.clone()),
                book: book.cloned(),
                chain: None,
                section: None,
                arch: Default::default(),
            }
            .href();
            let end = if at < last { ", " } else { "" };
            view! { <a class="spec" class:is-chosen=item.chosen href=href>{item.name.to_lowercase()}</a>{end} }
        })
        .collect_view();
    let traits = (!names.is_empty()).then(|| {
        view! { <div class="stat-row race-specs"><dt>"Traits"</dt>" "<dd>{links}</dd></div> }
    });
    let notes: Vec<_> = score_notes
        .iter()
        .map(|note| view! { <p class="score-note">{note.clone()}</p> }.into_any())
        .collect();
    Some(
        view! {
            <section class="stat-block race-card" aria-label="Race summary">
                <div class="stat-frame">
                    {summary.scores.as_ref().map(strip)}
                    {notes}
                    <dl class="stat-lines">
                        {line(vec![("Size", summary.size.clone()), ("Speed", joined(&summary.speed))])}
                        {line(vec![("Type", summary.kind.clone()), ("Vision", joined(&summary.vision))])}
                        {line(vec![
                            ("Languages", summary.languages.clone()),
                            ("bonus", summary.bonus_languages.clone()),
                        ])}
                        {traits}
                    </dl>
                </div>
            </section>
        }
        .into_any(),
    )
}
