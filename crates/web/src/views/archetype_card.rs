//! What an archetype changes, under its title (#1185): a line that says with how many others it
//! combines, and a card with a row for each feature. Both read the trades of the library, never the
//! text. The line is the count of the archetype list that it opens (`archetypes::fit`).

use crate::archetypes::{self, Fit};
use crate::class_sections::Section;
use crate::library::Library;
use crate::route::{ArchFilter, Route};
use crate::views::archetype_list::rows_of;
use crate::views::entry_contents::JumpLink;
use crate::views::icons;
use crate::views::related::Indexes;
use cast_iron_schema::headings::FeatureHead;
use cast_iron_schema::{EntryKind, RelationKind, RuleEntry, TradeOp, TradeRow};
use leptos::prelude::*;

/// A row of the card.
#[derive(Debug, PartialEq, Eq)]
struct TradeLine {
    /// The feature that states the trades. `None` for a trade that names none.
    feature: Option<FeatureHead>,
    /// `replaces Evasion`, `altered`, or `Replaces Evasion` where it stands alone.
    words: String,
}

/// The rows: first the trades that name no feature of the page, one row each, then a row for every
/// feature that states a trade, by level. `heads` are the features of the page in its order.
fn lines(row: &TradeRow, heads: &[FeatureHead]) -> Vec<TradeLine> {
    let mut out: Vec<TradeLine> = Vec::new();
    for trade in &row.trades {
        let stated = |head: &FeatureHead| trade.by.contains(&head.anchor);
        let words = format!("{} {}", trade.op.label(), trade.printed);
        if !heads.iter().any(stated) && !out.iter().any(|line| line.words == words) {
            out.push(TradeLine {
                feature: None,
                words,
            });
        }
    }
    let mut stated: Vec<&FeatureHead> = heads.iter().collect();
    cast_iron_sort::sort_by_key(&mut stated, |head| head.level.unwrap_or(0));
    out.extend(stated.into_iter().filter_map(|head| {
        let words: Vec<String> = [TradeOp::Replaces, TradeOp::Alters]
            .into_iter()
            .filter_map(|op| words_of(row, op, head))
            .collect();
        (!words.is_empty()).then(|| TradeLine {
            feature: Some(head.clone()),
            words: words.join("; "),
        })
    }));
    out
}

/// What `head` does with `op`: `replaces Bravery, Armor training 1`. A feature that alters the one it
/// shares its name with is `altered`.
fn words_of(row: &TradeRow, op: TradeOp, head: &FeatureHead) -> Option<String> {
    let mut names: Vec<&str> = Vec::new();
    for trade in &row.trades {
        let name = trade.printed.as_str();
        if trade.op == op && trade.by.contains(&head.anchor) && !names.contains(&name) {
            names.push(name);
        }
    }
    match names.as_slice() {
        [] => None,
        [name] if op == TradeOp::Alters && name.eq_ignore_ascii_case(&head.name) => {
            Some("altered".to_string())
        }
        _ => Some(format!("{} {}", op.slug(), names.join(", "))),
    }
}

/// The card. `None` for an archetype without recorded trades.
pub fn trade_card(
    entry: &RuleEntry,
    indexes: &Indexes,
    heads: &[FeatureHead],
    book: Option<&String>,
) -> Option<AnyView> {
    let row = indexes.trades.as_deref()?.row(&entry.id)?;
    let rows: Vec<AnyView> = lines(row, heads)
        .into_iter()
        .map(|line| {
            let Some(head) = line.feature else {
                return view! { <li><span class="trade-alone">{line.words}</span></li> }.into_any();
            };
            let level = head.level.filter(|level| *level > 0).map(|level| {
                view! {
                    <span class="trade-level"><span class="sr-only">"Level "</span>{level}</span>
                    " "
                }
            });
            view! {
                <li>
                    {level}
                    <JumpLink id=entry.id.clone() anchor=head.anchor book=book.cloned()>{head.name}</JumpLink>
                    " "
                    <span class="trade-words">{line.words}</span>
                </li>
            }
            .into_any()
        })
        .collect();
    (!rows.is_empty()).then(|| {
        view! {
            <section class="stat-block trade-card" aria-label="Replaced and altered features">
                <ul class="stat-frame">{rows}</ul>
            </section>
        }
        .into_any()
    })
}

/// The line with the way to the archetype list of the class, or of the familiar or animal companion,
/// with this archetype chosen. `None` when that page has no such list, and when the list does not
/// have the archetype: its book is off.
pub fn combines_line(library: &Library, entry: &RuleEntry, indexes: &Indexes) -> Option<AnyView> {
    let of = &entry
        .relations
        .iter()
        .find(|relation| relation.kind == RelationKind::Archetype)?
        .target;
    // A prestige class page has no archetype list.
    if !matches!(library.stub(of)?.kind, EntryKind::Class | EntryKind::Rule) {
        return None;
    }
    let rows = rows_of(
        library,
        of,
        indexes.relations.as_deref()?,
        indexes.trades.as_deref(),
    );
    let (text, note) = fit_words(&archetypes::fit(&rows, &entry.id)?);
    let href = Route::Entry {
        id: of.clone(),
        anchor: None,
        book: None,
        chain: None,
        section: Some(Section::Archetypes),
        arch: ArchFilter {
            with: Some(entry.id.clone()),
            ..Default::default()
        },
    }
    .href();
    Some(
        view! {
            <p class="opt-link entry-use combines">
                <a class="page-link" href=href>
                    <span>{text}</span>
                    {icons::chevron_right_large()}
                </a>
                {note.map(|note| view! { " "<span class="muted">{note}</span> })}
            </p>
        }
        .into_any(),
    )
}

/// The words of the line, and what it says about the archetypes that the data cannot place.
fn fit_words(fit: &Fit) -> (String, Option<String>) {
    if !fit.checked {
        return ("Combinations not checked".to_string(), None);
    }
    let count = |n: usize| match n {
        0 => "none".to_string(),
        _ => crate::fmt::count(n),
    };
    (
        format!(
            "Combines with {} of {}",
            count(fit.fits),
            crate::fmt::pluralize(fit.others, "archetype", "archetypes")
        ),
        (fit.unchecked > 0).then(|| format!("{} not checked", count(fit.unchecked))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use cast_iron_schema::{EntryId, Trade};

    fn trade(op: TradeOp, printed: &str, by: &[&str]) -> Trade {
        Trade {
            by: by.iter().map(|anchor| anchor.to_string()).collect(),
            ..Trade::unresolved(op, printed)
        }
    }

    fn head(anchor: &str, level: Option<u8>, name: &str) -> FeatureHead {
        FeatureHead {
            anchor: anchor.into(),
            level,
            printed: format!("{name} (Ex)"),
            name: name.into(),
        }
    }

    fn drawn(trades: Vec<Trade>, heads: &[FeatureHead]) -> Vec<(String, String)> {
        let row = TradeRow {
            id: EntryId::parse("ref/arc-monk/zen-archer").unwrap(),
            trades,
        };
        lines(&row, heads)
            .into_iter()
            .map(|line| {
                let name = line.feature.map(|head| head.name).unwrap_or_default();
                (name, line.words)
            })
            .collect()
    }

    fn row(name: &str, words: &str) -> (String, String) {
        (name.into(), words.into())
    }

    #[test]
    fn trades_without_a_feature_stand_first_and_the_rest_go_by_level() {
        use TradeOp::{Alters, Replaces};
        let heads = [
            head("ki-pool", Some(4), "Ki Pool"),
            head("flurry", Some(1), "Flurry of Blows"),
            head("code", None, "Code of Conduct"),
            head("bonus", Some(1), "Bonus Feats"),
        ];
        let found = drawn(
            vec![
                trade(Replaces, "Still mind", &["ki-pool"]),
                trade(Replaces, "Evasion", &["ki-pool"]),
                trade(Replaces, "Evasion", &["ki-pool"]),
                trade(Replaces, "Bonus feats", &[]),
                trade(Replaces, "Bonus feats", &["gone"]),
                trade(Alters, "Ki pool", &["ki-pool"]),
                trade(Alters, "Flurry of blows", &["flurry"]),
                trade(Alters, "Conduct", &["code"]),
            ],
            &heads,
        );
        assert_eq!(
            found,
            [
                row("", "Replaces Bonus feats"),
                row("Code of Conduct", "alters Conduct"),
                row("Flurry of Blows", "altered"),
                row("Ki Pool", "replaces Still mind, Evasion; altered"),
            ]
        );
    }

    #[test]
    fn a_trade_that_two_features_state_is_in_the_row_of_each() {
        let heads = [head("a", Some(8), "First"), head("b", Some(16), "Second")];
        let found = drawn(vec![trade(TradeOp::Replaces, "Bombs", &["a", "b"])], &heads);
        assert_eq!(
            found,
            [
                row("First", "replaces Bombs"),
                row("Second", "replaces Bombs")
            ]
        );
    }

    #[test]
    fn the_line_says_how_many_combine_and_how_many_are_not_checked() {
        let fit = |fits, others, unchecked, checked| {
            let (text, note) = fit_words(&Fit {
                fits,
                others,
                unchecked,
                checked,
            });
            (text, note.unwrap_or_default())
        };
        assert_eq!(
            fit(33, 62, 0, true),
            row("Combines with 33 of 62 archetypes", "")
        );
        assert_eq!(
            fit(0, 55, 3, true),
            row("Combines with none of 55 archetypes", "3 not checked")
        );
        assert_eq!(fit(1, 1, 0, true).0, "Combines with 1 of 1 archetype");
        assert_eq!(fit(0, 9, 9, false), row("Combinations not checked", ""));
    }
}
