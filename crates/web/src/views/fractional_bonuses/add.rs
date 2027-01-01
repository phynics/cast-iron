//! The sheet that adds a class: one of the library, or one of the reader's own.

use crate::views::tool::{move_ui, ui};
use cast_iron_schema::EntryKind;
use cast_iron_search::normalize;

use super::*;
use crate::library::Library;
use crate::views::util::kind_name;

pub(super) struct ClassChoice {
    id: EntryId,
    title: String,
    search: String,
    /// `Class · Core Rulebook`
    detail: String,
}

/// The classes of the books that are on, by name.
pub(super) fn choices(library: &Library) -> Vec<ClassChoice> {
    let classes = library.catalog().entries.iter().filter(|entry| {
        matches!(entry.kind, EntryKind::Class | EntryKind::PrestigeClass)
            && library.is_stub_active(entry)
    });
    let mut choices: Vec<ClassChoice> = classes
        .map(|entry| {
            let kind = kind_name(entry.kind);
            let book = library.row_book(entry).and_then(|id| library.source(id));
            ClassChoice {
                id: entry.id.clone(),
                search: normalize(&entry.title),
                title: entry.title.clone(),
                detail: match book {
                    Some(book) => format!("{kind} · {}", book.title),
                    None => kind.to_string(),
                },
            }
        })
        .collect();
    cast_iron_sort::sort_by(&mut choices, |a, b| {
        a.search.cmp(&b.search).then_with(|| a.id.cmp(&b.id))
    });
    choices
}

/// The places of the classes with this text in their name. A name that starts with it is first.
fn matches(choices: &[ClassChoice], needle: &str) -> Vec<u32> {
    let mut found = Vec::new();
    for at_start in [true, false] {
        for (index, class) in choices.iter().enumerate() {
            if class.search.contains(needle) && class.search.starts_with(needle) == at_start {
                found.push(index as u32);
            }
        }
    }
    found
}

pub(super) fn sheet(page: Page) -> AnyView {
    let query = RwSignal::new(String::new());
    let choices = page.choices;
    let found = memo(move || {
        let needle = query.with(|query| normalize(query));
        choices.with_value(|choices| matches(choices, &needle))
    });
    let find = view! {
        <input type="search" class="tool-find" aria-label=move_ui("Find a class", "Klasse suchen") placeholder=move_ui("Find a class", "Klasse suchen")
            autocomplete="off" autofocus=true
            on:input=move |event| query.set(event_target_value(&event)) />
    };
    let count = move || match found.with(Vec::len) {
        0 => "No matching classes.".into(),
        1 => "1 matching class".into(),
        count => format!("{} matching classes", crate::fmt::count(count)),
    };
    let row = move |index: u32| {
        let (id, title, detail) = choices.with_value(|choices| {
            let class = &choices[index as usize];
            (class.id.clone(), class.title.clone(), class.detail.clone())
        });
        let name = title.clone();
        let add = move |_| {
            (page.session.classes).update(|classes| {
                classes.add(Some((id.clone(), title.clone())));
            });
            page.sheets.close(Close::Done);
        };
        view! {
            <button type="button" class="tool-row" on:click=add>
                <span class="tool-row-name">{name}<small>{detail}</small></span>
            </button>
        }
        .into_fresh()
    };
    let own = move |_| {
        let id = page.session.classes.try_update(|classes| classes.add(None));
        page.sheets.close(Close::Done);
        let Some(id) = id else { return };
        page.open(Open::Class(id), add_row());
        // After the sheet that closed has given the focus back.
        request_animation_frame(|| {
            focus_field(".fractional-form [autofocus]");
        });
    };
    let body = vec![
        find.into_fresh(),
        view! { <p class="tool-note" class:sr-only=move || found.with(|found| !found.is_empty()) role="status">{count}</p> }
            .into_fresh(),
        rows(vec![
            keyed(found.into(), row),
            Row::open(OWN_CLASS, on(own)).calls(true).view(),
        ]),
    ];
    let foot = vec![button(
        "btn",
        ui("Cancel", "Abbrechen"),
        on(move |_| page.sheets.close(Close::Done)),
    )];
    (page.sheets).frame(
        words(ui("Add a class", "Klasse hinzufügen")),
        ().into_any(),
        body,
        foot,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_that_starts_with_the_text_comes_first() {
        let choice = |title: &str| ClassChoice {
            id: EntryId::parse("ref/class/one").unwrap(),
            title: title.into(),
            search: normalize(title),
            detail: String::new(),
        };
        let choices = ["Arcane Trickster", "Rogue", "Unchained Rogue"].map(choice);
        assert_eq!(matches(&choices, "rog"), [1, 2]);
        assert_eq!(matches(&choices, "r"), [1, 0, 2]);
        assert_eq!(matches(&choices, ""), [0, 1, 2]);
        assert!(matches(&choices, "wizard").is_empty());
    }
}
