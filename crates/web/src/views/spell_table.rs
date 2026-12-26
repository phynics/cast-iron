//! The Spell Table of a class page (#1159; DESIGN.md, "Spell Table"). The rules are in
//! [`crate::spell_table`]; this file draws them.
//!
//! The strip is the head of the table: the chosen level, the spell levels, and one line of numbers for
//! each table. A line's name shows its table below, and a row of the table chooses the level. From 64rem
//! two tables stand side by side, and there is no strip.

use crate::class_sections::Section;
use crate::spell_table::{Content, Numbers, Part, SpellSet, is_dash};
use crate::views::progression::names_again_before;
use crate::views::rich::spell_columns;
use crate::views::util::{Shared, at_least_64rem, effect};
use leptos::ev;
use leptos::html;
use leptos::prelude::*;

/// `known` opens the part at its second table.
#[component]
pub fn SpellTable(part: Part, known: bool) -> impl IntoView {
    // The address of the heading that the second table had (`?a=sec-spells-known`).
    let old_id = part.old_key.map(|key| format!("h-{key}"));
    let content = match part.content {
        Content::Numbers(numbers) => view! { <Control numbers known /> }.into_any(),
        Content::Printed(table) => spell_columns(&table),
    };
    view! {
        <section class="spell-table" aria-labelledby="spell-table">
            <h2 id="spell-table" data-class-section=Section::SpellTable.slug() data-printed-level="3" tabindex="-1">
                <span id=old_id>"Spell Table"</span>
            </h2>
            {content}
        </section>
    }
}

/// The text of a cell. A dash is quiet, and a sum such as `4+1` takes a smaller type.
fn number(cell: Option<&str>) -> AnyView {
    let text = cell.unwrap_or_default().to_string();
    let class = match text.as_str() {
        dash if is_dash(dash) => Some("dash"),
        sum if sum.len() > 2 => Some("sum"),
        _ => None,
    };
    match class {
        Some(class) => view! { <span class=class>{text}</span> }.into_any(),
        None => text.into_any(),
    }
}

fn names(first: AnyView, columns: &[String]) -> AnyView {
    let columns: Vec<AnyView> = columns
        .iter()
        .map(|name| view! { <th scope="col">{name.clone()}</th> }.into_any())
        .collect();
    view! { <thead><tr>{first}{columns}</tr></thead> }.into_any()
}

#[component]
fn Control(numbers: Numbers, known: bool) -> impl IntoView {
    let numbers = Shared::new(numbers);
    let two = numbers.sets.len() > 1;
    let last = numbers.levels.len() - 1;
    let wide = at_least_64rem();
    let beside = move || two && wide.get();
    // `Prepared` needs a wider first column than `Known`.
    let long = numbers.sets.iter().any(|set| set.name.len() > 7);
    let level = RwSignal::new(0usize);
    let shown = RwSignal::new(usize::from(two && known));
    // Said when the reader picks a level. The page opens in silence.
    let said = RwSignal::new(String::new());
    let pick = {
        let numbers = numbers.clone();
        Callback::new(move |to: usize| {
            level.set(to);
            said.set(numbers.spoken(to));
        })
    };
    // With large text the strip and the table are wider than the page, and they scroll as one.
    let boxes: Vec<NodeRef<html::Div>> = (0..=numbers.sets.len()).map(|_| NodeRef::new()).collect();
    let together = {
        let boxes = boxes.clone();
        Callback::new(move |from: usize| {
            // The page can be gone when the frame below comes.
            let own = boxes[from].try_get_untracked().flatten();
            let Some(left) = own.map(|own| own.scroll_left()) else {
                return;
            };
            for other in boxes
                .iter()
                .filter_map(|other| other.try_get_untracked().flatten())
            {
                if other.scroll_left() != left {
                    other.set_scroll_left(left);
                }
            }
        })
    };
    // A table that is not shown can have no box, and then it keeps no scroll. It takes the one of the
    // strip in the frame that shows it, before the paint.
    effect(move || {
        shown.track();
        beside();
        // The page can be gone by then.
        request_animation_frame(move || {
            let _ = together.try_run(0);
        });
    });

    let lines: Vec<AnyView> = numbers
        .sets
        .iter()
        .enumerate()
        .map(|(index, set)| {
            let name = match two {
                true => view! {
                    <button type="button" aria-pressed=move || (shown.get() == index).to_string()
                        on:click=move |_| shown.set(index)>{set.name}</button>
                }
                .into_any(),
                false => set.name.into_any(),
            };
            let numbers = numbers.clone();
            let cells = move || {
                numbers.sets[index].rows[level.get()]
                    .iter()
                    .map(|cell| view! { <td>{number(cell.as_deref())}</td> }.into_any())
                    .collect::<Vec<_>>()
            };
            view! { <tr><th scope="row">{name}</th>{cells}</tr> }.into_any()
        })
        .collect();
    let corner = view! { <th scope="col">{move || format!("Level {}", level.get() + 1)}</th> };
    let head = names(corner.into_any(), &numbers.columns);
    let strip = view! {
        <div class="spell-strip">
            <div class="table-wrap" role="region" tabindex="0" aria-label="Spells of the chosen level"
                node_ref=boxes[0] on:scroll=move |_| together.run(0)>
                <table class="rules-table progression-table">{head}<tbody>{lines}</tbody></table>
            </div>
        </div>
    };

    let panels: Vec<AnyView> = numbers
        .sets
        .iter()
        .enumerate()
        .map(|(index, set)| {
            let table = panel(&numbers, set, level, pick, last);
            // Find in page still searches the table that is not shown, and shows it for a match.
            view! {
                <div class="spell-panel" hidden=move || (!beside() && shown.get() != index).then_some("until-found")
                    on:beforematch=move |_: ev::Event| shown.set(index)>
                    {two.then(|| view! { <h3 data-printed-level="4">{set.title}</h3> })}
                    <div class="table-wrap" role="region" tabindex="0" aria-label=set.title
                        node_ref=boxes[index + 1] on:scroll=move |_| together.run(index + 1)>
                        {table}
                    </div>
                </div>
            }
            .into_any()
        })
        .collect();
    view! {
        <div class="spell-control" class:is-two=two class:is-beside=beside class:is-long=long
            style:--n=numbers.columns.len().to_string()>
            {strip}
            <div class="spell-panels">{panels}</div>
            <p class="sr-only" role="status">{said}</p>
        </div>
    }
}

/// One table: a row for each class level, with a button that chooses it. One button of the table takes
/// Tab, and the arrow keys move the choice.
fn panel(
    numbers: &Numbers,
    set: &SpellSet,
    level: RwSignal<usize>,
    pick: Callback<usize>,
    last: usize,
) -> AnyView {
    let mut rows: Vec<AnyView> = Vec::new();
    for (index, (name, cells)) in numbers.levels.iter().zip(&set.rows).enumerate() {
        if names_again_before(index) {
            let labels: Vec<AnyView> = std::iter::once("Level")
                .chain(numbers.columns.iter().map(String::as_str))
                .map(|name| view! { <td data-label=name.to_string()></td> }.into_any())
                .collect();
            rows.push(view! { <tr class="head-again" aria-hidden="true">{labels}</tr> }.into_any());
        }
        let chosen = move || level.get() == index;
        let on_key = move |event: ev::KeyboardEvent| {
            let to = match event.key().as_str() {
                "ArrowDown" => (index + 1).min(last),
                "ArrowUp" => index.saturating_sub(1),
                "Home" => 0,
                "End" => last,
                _ => return,
            };
            event.prevent_default();
            pick.run(to);
            focus_level(&event, to);
        };
        let cells: Vec<AnyView> = cells
            .iter()
            .map(|cell| view! { <td>{number(cell.as_deref())}</td> }.into_any())
            .collect();
        rows.push(
            view! {
                <tr class:is-even=index % 2 == 1 class:is-chosen=chosen on:click=move |_| pick.run(index)>
                    <th scope="row">
                        <button type="button" aria-label=format!("{name} level")
                            aria-pressed=move || chosen().to_string()
                            tabindex=move || if chosen() { "0" } else { "-1" }
                            on:keydown=on_key>{name.clone()}</button>
                    </th>
                    {cells}
                </tr>
            }
            .into_any(),
        );
    }
    let level_name = view! { <th scope="col">"Level"</th> }.into_any();
    let head = names(level_name, &numbers.columns);
    view! { <table class="rules-table progression-table">{head}<tbody>{rows}</tbody></table> }
        .into_any()
}

/// Moves the focus to the button of a level in the table of the key press.
fn focus_level(event: &ev::KeyboardEvent, level: usize) {
    use wasm_bindgen::JsCast;
    let button = event
        .current_target()
        .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
        .and_then(|own| own.closest("tbody").ok().flatten())
        .and_then(|table| table.query_selector_all("button").ok())
        .and_then(|buttons| buttons.item(level as u32))
        .and_then(|button| button.dyn_into::<web_sys::HtmlElement>().ok());
    if let Some(button) = button {
        let _ = button.focus();
    }
}
