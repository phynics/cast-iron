//! The class summary card and the spell list box under it (#1083, #1082).
//!
//! The card holds the facts a reader checks first, in the parts of a stat block (`.stat-block`),
//! between its two rules: one strip of the short values, then lines. The values come from
//! `class_summary`. A value that is not reliable is not drawn.
//!
//! The box opens the spell list of the class, or one level of it.

use crate::class_sections::Section;
use crate::class_summary::{ClassSummary, Rate};
use crate::fmt;
use crate::graph::{level_counts, list_total};
use crate::route::Route;
use crate::views::fresh::IntoFresh as _;
use crate::views::spells::spells_noun;
use cast_iron_schema::SpellListClass;
use leptos::prelude::*;

fn row(label: &'static str, value: impl IntoView + 'static) -> impl IntoView {
    view! {
        <div class="stat-row">
            <dt>{label}</dt>
            " "
            <dd>{value}</dd>
        </div>
    }
}

/// A value of the strip. `spoken` replaces a value that a screen reader would not say well.
fn cell(label: &'static str, value: String, spoken: Option<&'static str>) -> impl IntoView {
    let value = match spoken {
        Some(spoken) => view! {
            <span aria-hidden="true">{value}</span><span class="sr-only">{spoken}</span>
        }
        .into_any(),
        None => value.into_any(),
    };
    view! {
        <div class="stat-cell">
            <dt>{label}</dt>
            <dd>{value}</dd>
        </div>
    }
}

/// The attack bonus of one level, as the class tables count it.
fn attack_step(rate: Rate) -> &'static str {
    match rate {
        Rate::Good => "+1",
        Rate::Medium => "+¾",
        Rate::Poor => "+½",
    }
}

fn short_save(save: &str) -> &str {
    match save {
        "Fortitude" => "Fort",
        "Reflex" => "Ref",
        other => other,
    }
}

/// `2 + Int`, from `2 + Int modifier`.
fn short_ranks(ranks: &str) -> String {
    ranks.trim_end_matches("modifier").trim_end().to_string()
}

/// Share the label only between adjacent Knowledge skills in the same ability group.
fn skill_line(skills: &[String]) -> String {
    let mut line = String::new();
    let mut in_knowledge = false;
    for skill in skills {
        let subject = skill
            .strip_prefix("Knowledge (")
            .filter(|s| s.ends_with(')'));
        let label = if in_knowledge && let Some(subject) = subject {
            line.pop(); // Reopen the preceding Knowledge (...).
            subject
        } else {
            skill.as_str()
        };
        if !line.is_empty() {
            line.push_str(", ");
        }
        line.push_str(label);
        in_knowledge = subject.is_some();
    }
    line
}

/// `None` when the card would have no value.
pub fn class_card(summary: &ClassSummary) -> Option<AnyView> {
    if summary.is_empty() {
        return None;
    }
    let hit_die = summary
        .hit_die
        .clone()
        .map(|die| cell("Hit Die", die, None).into_any());
    let attack = summary
        .attack
        .map(|rate| cell("Attack", attack_step(rate).into(), Some(rate.per_level())).into_any());
    let saves = summary.good_saves.as_ref().map(|saves| {
        let text = match saves.is_empty() {
            true => "None".to_string(),
            false => saves
                .iter()
                .map(|save| short_save(save))
                .collect::<Vec<_>>()
                .join(", "),
        };
        cell("Good saves", text, None).into_any()
    });
    let ranks = summary
        .skill_ranks
        .as_deref()
        .map(|ranks| cell("Skill ranks", short_ranks(ranks), None).into_any());
    let cells: Vec<AnyView> = [hit_die, attack, saves, ranks]
        .into_iter()
        .flatten()
        .collect();
    let strip = (!cells.is_empty()).then(|| {
        view! { <dl class="stat-strip strip-class">{cells}</dl> }
    });
    // One run of text: the abilities in the muted ink divide it.
    let skills = (!summary.skills.is_empty()).then(|| {
        let last = summary.skills.len() - 1;
        let groups = summary
            .skills
            .iter()
            .enumerate()
            .map(|(at, group)| {
                let ability = (!group.ability.is_empty())
                    .then(|| view! { <span class="muted">{group.ability.clone()}" "</span> });
                let end = if at < last { "; " } else { "" };
                view! { {ability}{skill_line(&group.skills)}{end} }
            })
            .collect_view();
        row("Class skills", groups)
    });
    let alignment = summary
        .alignment
        .clone()
        .map(|value| row("Alignment", value));
    let wealth = summary
        .wealth
        .clone()
        .map(|value| row("Starting wealth", value));
    let casting =
        (!summary.casting.is_empty()).then(|| row("Spellcasting", summary.casting.line()));
    let has_lines =
        skills.is_some() || alignment.is_some() || wealth.is_some() || casting.is_some();
    let lines = has_lines.then(|| {
        view! { <dl class="stat-lines">{skills}{alignment}{wealth}{casting}</dl> }
    });
    Some(
        view! {
            <section class="stat-block class-card" aria-label="Class summary">
                <div class="stat-frame">{strip}{lines}</div>
            </section>
        }
        .into_any(),
    )
}

/// The columns of a narrow box, and how many of them its first cell takes. Up to four levels stand
/// in one row with it; more take two rows.
fn columns(levels: usize) -> (usize, usize) {
    let rows = if levels > 4 { 2 } else { 1 };
    let columns = (levels + 2).div_ceil(rows);
    (columns, columns * rows - levels)
}

/// Both the class page and the overview link directly to the level heading.
pub(super) fn level_cells(list: &SpellListClass) -> AnyView {
    let name = &list.name;
    level_counts(list)
        .into_iter()
        .map(|(level, n)| {
            let href = Route::spell_list(name.clone(), Some(level)).href();
            let label = format!(
                "{name} {}, {}",
                fmt::spell_level(level).to_lowercase(),
                spells_noun(n)
            );
            view! {
                <li>
                    <a class="lvl" href=href aria-label=label>
                        <span class="lvl-n">{level.to_string()}</span>
                        <span class="lvl-count">{fmt::count(n)}</span>
                    </a>
                </li>
            }
        })
        .collect_view()
        .into_fresh()
}

/// The spell list of a class and each of its levels, with the number of spells. The first cell
/// names the class when the list is another class's.
pub fn spell_box(list: &SpellListClass, borrowed: bool) -> AnyView {
    let name = list.name.clone();
    let levels = &list.levels;
    let (columns, first) = columns(levels.len());
    let count = levels.len();
    let title = match borrowed {
        true => format!("{name} spell list"),
        false => "Spell list".to_string(),
    };
    view! {
        <nav class="spell-box" aria-label=format!("{} spells", list.name) tabindex="-1"
            data-class-section=Section::Spells.slug()>
            // Set as properties: the content policy of the page refuses a `style` attribute.
            <ol
                style=("--c", columns.to_string())
                style=("--s", first.to_string())
                style=("--n", count.to_string())
            >
                <li class="spell-box-all">
                    <a href=Route::spell_list(list.name.clone(), None).href()>
                        <span>{title}</span>
                        " "
                        <span class="lvl-count">{spells_noun(list_total(list))}</span>
                    </a>
                </li>
                {level_cells(list)}
            </ol>
        </nav>
    }
    .into_fresh()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_adjacent_knowledge_skills_share_a_label() {
        let skills = [
            "Craft (any)",
            "Knowledge (arcana)",
            "Knowledge (history)",
            "Knowledge (planes)",
            "Spellcraft",
            "Knowledge (local)",
        ]
        .map(str::to_owned);
        assert_eq!(
            skill_line(&skills),
            "Craft (any), Knowledge (arcana, history, planes), Spellcraft, Knowledge (local)"
        );
    }

    #[test]
    fn the_strip_shortens_what_the_books_print() {
        assert_eq!(short_ranks("2 + Int modifier"), "2 + Int");
        assert_eq!(short_ranks("4 + Int"), "4 + Int");
        assert_eq!(
            ["Fortitude", "Reflex", "Will"].map(short_save),
            ["Fort", "Ref", "Will"]
        );
    }

    #[test]
    fn the_cells_of_the_box_fill_its_rows() {
        // A cleric has levels 0 to 9, a bard 0 to 6, a paladin 1 to 4.
        assert_eq!(columns(10), (6, 2));
        assert_eq!(columns(7), (5, 3));
        assert_eq!(columns(4), (6, 2));
        for levels in 1..=10 {
            let (columns, first) = columns(levels);
            assert_eq!((first + levels) % columns, 0);
            assert!((2..=columns).contains(&first), "{levels}");
        }
    }
}
