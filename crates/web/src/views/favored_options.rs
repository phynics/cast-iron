//! The race list of a class page's Favored Class Bonuses section (#942): each race with an option
//! for the class, under its name, with the text its entry prints. The rows are read from the race
//! entries after the page has rendered. The rules are in [`crate::favored_options`].

use crate::class_sections::Section;
use crate::favored_options::{Listed, option_blocks};
use crate::fmt;
use crate::library::Library;
use crate::route::Route;
use crate::views::option_list::Hold;
use crate::views::rich::{blocks, favored_rules_link};
use crate::views::util::sort_key;
use cast_iron_schema::{Block, EntryId};
use leptos::prelude::*;

#[derive(Clone)]
struct Row {
    title: String,
    href: String,
    text: Vec<Block>,
}

async fn load(library: &Library, races: &[(EntryId, Vec<String>)]) -> Result<Vec<Row>, String> {
    let ids: Vec<EntryId> = races.iter().map(|(id, _)| id.clone()).collect();
    let read = library
        .read_entries(&ids, |entry| {
            let keys = races.iter().find(|(id, _)| *id == entry.id);
            keys.map_or_else(Vec::new, |(_, keys)| {
                keys.iter()
                    .flat_map(|key| option_blocks(&entry.body, key).iter().cloned())
                    .collect()
            })
        })
        .await
        .map_err(|error| error.to_string())?;
    let mut rows: Vec<Row> = read
        .into_iter()
        .filter_map(|(id, text)| {
            let title = library.stub(&id)?.title.clone();
            let anchor = races.iter().find(|race| race.0 == id)?.1.first()?.clone();
            let href = Route::Entry {
                id,
                anchor: Some(anchor),
                book: None,
                section: None,
                arch: Default::default(),
            }
            .href();
            Some(Row { title, href, text })
        })
        .collect();
    cast_iron_sort::sort_by_key(&mut rows, |row| sort_key(&row.title));
    Ok(rows)
}

/// `own_heading` when the class's text has no `Favored Class Bonuses` heading for the list to
/// follow.
#[component]
pub fn FavoredOptions(listed: Listed, own_heading: bool) -> impl IntoView {
    let library = crate::library::use_library();
    let rules = favored_rules_link(&library);
    let Listed { races, hidden } = listed;
    let count = (!races.is_empty()).then(|| {
        view! { <p class="list-count">{fmt::pluralize(races.len(), "race", "races")}</p> }
    });
    let hidden = (hidden > 0).then(|| {
        let (are, their) = match hidden {
            1 => ("is", "its"),
            _ => ("are", "their"),
        };
        let who = fmt::pluralize(hidden, "race", "races");
        view! { <p class="hint">{format!("{who} {are} not listed: {their} books are turned off.")}</p> }
    });
    let section_ref = NodeRef::<leptos::html::Section>::new();
    let (rows, set_rows) = signal_local(None::<Result<Vec<Row>, String>>);
    if !races.is_empty() {
        leptos::task::spawn_local(async move {
            let result = load(&library, &races).await;
            // A page that is gone takes no rows, and holds nothing in place.
            if section_ref.try_get_untracked().is_none() {
                return;
            }
            let held = Hold::take(section_ref);
            set_rows.try_set(Some(result));
            request_animation_frame(move || {
                if let Some(held) = held {
                    held.settle();
                }
            });
            // Continue reading can open at a place among these rows (#921).
            crate::route::finish_restore();
        });
    } else {
        set_rows.set(Some(Ok(Vec::new())));
    }
    let list = move || {
        rows.with(|rows| match rows {
            None => view! { <p class="hint">"Loading…"</p> }.into_any(),
            Some(Err(_)) => {
                view! { <p class="hint">"The favored class options could not be loaded."</p> }
                    .into_any()
            }
            Some(Ok(rows)) => {
                let items = rows
                    .iter()
                    .map(|row| {
                        view! {
                            <li>
                                <h3><a href=row.href.clone()>{row.title.clone()}</a></h3>
                                {blocks(&row.text)}
                            </li>
                        }
                    })
                    .collect_view();
                view! { <ul class="fcb-list">{items}</ul> }.into_any()
            }
        })
    };
    view! {
        <section class="fcb-section" node_ref=section_ref>
            {own_heading.then(|| view! {
                <h2 data-class-section=Section::FavoredClassBonuses.slug() data-printed-level="3" tabindex="-1">
                    "Favored Class Bonuses"
                </h2>
            })}
            {rules}
            {count}
            {hidden}
            {list}
        </section>
    }
}
