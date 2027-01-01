//! The weapons of the library, from which the weapon form takes one.

use crate::ui_language::{UiLanguage, use_ui_language};
use crate::views::tool::{move_ui, ui};
use std::sync::Arc;

use super::*;
use crate::library::{Library, use_library};
use crate::views::util::{update_link, verify_link};

/// The weapons that the list shows at first, and that `Show more weapons` adds.
const PAGE_SIZE: usize = 40;

/// The list of weapons. It is read when the form first shows it.
#[derive(Clone)]
pub(super) enum Shelf {
    Closed,
    Loading,
    Open(Arc<Vec<Found>>),
    /// Why the library cannot be read.
    Failed(&'static str),
}

impl Shelf {
    fn all(&self) -> &[Found] {
        match self {
            Self::Open(all) => all,
            _ => &[],
        }
    }
}

fn load(page: Page, library: Library) {
    page.session
        .shelf_revision
        .set_value(library.selection_revision().get_untracked());
    page.shelf.set(Shelf::Loading);
    leptos::task::spawn_local(async move {
        let read = match library.weapons().await {
            Ok(entries) => Shelf::Open(Arc::new(shelf(entries))),
            Err(error) => Shelf::Failed(error.reader_message()),
        };
        page.shelf.try_set(read);
    });
}

pub(super) fn picker(page: Page) -> AnyView {
    let library = use_library();
    let shelf = page.shelf;
    // The list holds the weapons of the active books, so another choice reads it again.
    let revision = library.selection_revision().get_untracked();
    let stored = page.session.shelf_revision;
    if stored.get_value() != revision
        || shelf.with_untracked(|shelf| matches!(shelf, Shelf::Closed | Shelf::Failed(_)))
    {
        load(page, library.clone());
    }
    let is_small = (page.session.sheet).with_untracked(|s| takes_small(s.who.size));
    let query = RwSignal::new(String::new());
    let limit = RwSignal::new(PAGE_SIZE);
    let found = memo(move || {
        let query = query.get();
        shelf.with(|shelf| find(shelf.all(), &query))
    });
    let shown = derive(move || {
        let limit = limit.get();
        found.with(|found| found.iter().take(limit).copied().collect::<Vec<_>>())
    });
    let row = move |place: u32| {
        let Some(found) = shelf.with_untracked(|shelf| shelf.all().get(place as usize).cloned())
        else {
            return ().into_any();
        };
        let weapon = found.weapon(is_small);
        let press = move |_| page.pick(found.clone(), is_small);
        Row::open(weapon.name.clone(), on(press))
            .value(weapon_line(&weapon))
            .view()
    };
    let language = use_ui_language();
    let status = derive(move || {
        let language = language.get();
        shelf.with(|shelf| match shelf {
            Shelf::Closed | Shelf::Loading => language
                .text("Loading weapons…", "Waffen werden geladen …")
                .to_owned(),
            Shelf::Failed(why) => match language {
                UiLanguage::English => why.to_string(),
                UiLanguage::German => format!("Waffen konnten nicht geladen werden. {why}"),
            },
            Shelf::Open(all) if all.is_empty() => language
                .text(
                    "Your library states no weapon values.",
                    "Deine Bibliothek enthält keine Waffenwerte.",
                )
                .into(),
            Shelf::Open(_) => {
                let count = found.with(Vec::len);
                match language {
                    UiLanguage::English => crate::fmt::pluralize(count, "weapon", "weapons"),
                    UiLanguage::German => format!("{count} Waffen"),
                }
            }
        })
    });
    let has_some = derive(move || shelf.with(|shelf| !shelf.all().is_empty()));
    let failed = derive(move || shelf.with(|shelf| matches!(shelf, Shelf::Failed(_))));
    let none = derive(move || {
        let is_empty = found.with(Vec::is_empty);
        has_some.get() && is_empty
    });
    let own = move |natural: bool| {
        let name = derive(move || {
            query.with(|query| {
                let name = query.trim();
                match (language.get(), natural) {
                    (UiLanguage::English, false) => format!("Add “{name}” as my own weapon"),
                    (UiLanguage::English, true) => format!("Add “{name}” as a natural attack"),
                    (UiLanguage::German, false) => format!("„{name}“ als eigene Waffe hinzufügen"),
                    (UiLanguage::German, true) => {
                        format!("„{name}“ als natürlichen Angriff hinzufügen")
                    }
                }
            })
        });
        let press = move |_| page.name_own(query.with_untracked(|q| q.trim().to_string()), natural);
        Row::act(name, on(press)).view()
    };
    let find = move |event| {
        query.set(event_target_value(&event));
        limit.set(PAGE_SIZE);
    };
    let retry = move |_| {
        // The button goes away with its press.
        page.sheets.focus_title();
        load(page, library.clone());
    };
    vec![
        view! {
            <input type="search" class="tool-find" aria-label=move_ui("Find a weapon", "Waffe suchen") placeholder=move_ui("Find a weapon", "Waffe suchen") autofocus
                autocomplete="off" autocapitalize="off" spellcheck="false" on:input=find />
        }
        .into_fresh(),
        view! { <p class="tool-note" class:sr-only=move || has_some.get() role="status">{words(status)}</p> }
            .into_fresh(),
        when(failed, vec![button("btn", ui("Retry", "Erneut versuchen"), on(retry)), verify_link()]),
        when(
            derive(move || shelf.with(|shelf| matches!(shelf, Shelf::Open(all) if all.is_empty()))),
            vec![update_link()],
        ),
        when(
            derive(move || found.with(|found| !found.is_empty())),
            vec![rows(vec![keyed(shown, row)])],
        ),
        when(
            derive(move || found.with(Vec::len) > limit.get()),
            vec![button(
                "btn",
                ui("Show more weapons", "Mehr Waffen anzeigen"),
                on(move |_| limit.update(|limit| *limit += PAGE_SIZE)),
            )],
        ),
        when(
            none,
            vec![rows(vec![
                unusable(ui("Not in your books", "In deinen Büchern nicht gefunden"), ""),
                own(false),
                own(true),
            ])],
        ),
    ]
    .into_any()
}
