//! The saved encounters: their names, which one is on screen, a new one, a copy and removal.

use super::*;
use crate::views::tool::ui;

/// The way to the other encounters and to the text of this one. A first visit has neither.
pub(super) fn more(page: Page) -> AnyView {
    let session = page.session;
    let saved = session.saved;
    let several =
        derive(move || saved.with(|saved| saved.ids().len() > 1 || !saved.open().is_blank()));
    let number = derive(move || saved.with(|saved| saved.ids().len().to_string()));
    let open = on(move |opener| {
        (page.sheets).open(Sheet::new(move || sheet(page)), opener);
    });
    let [copy, by_hand] = copy_row(
        "Copy as text",
        "Encounter to copy",
        session.of(Encounter::copy_text),
    );
    let has_creatures = session.of(|encounter| !encounter.creatures().is_empty());
    when(
        several,
        vec![
            rows(vec![
                Row::open(ui("Saved encounters", "Gespeicherte Begegnungen"), open)
                    .value(number)
                    .view(),
                when(has_creatures, vec![copy]),
            ]),
            when(has_creatures, vec![by_hand]),
        ],
    )
}

/// The button of the page for the next encounter. It goes when there is nothing to leave.
pub(super) fn new_button(page: Page) -> AnyView {
    let shown = page.session.of(|encounter| !encounter.is_blank());
    let add = move |_| {
        page.sheets.focus_title();
        page.session.add();
    };
    live(move || {
        shown
            .get()
            .then(|| button("text-btn encounter-new", ui("New", "Neu"), on(add)))
            .into_any()
    })
}

fn sheet(page: Page) -> AnyView {
    let session = page.session;
    let saved = session.saved;
    let name = entry(
        "Name",
        "",
        session.of(|encounter| encounter.name().into()),
        session.change(Encounter::set_name),
    );
    let group = own_id();
    let row = move |id: u32| {
        let of = move |get: fn(&Encounter) -> String| {
            derive(move || {
                saved
                    .with(|saved| saved.get(id).map(get))
                    .unwrap_or_default()
            })
        };
        let is_open = derive(move || saved.with(|saved| saved.open().id() == id));
        let choose = move |()| saved.update(|saved| saved.choose(id));
        Row::pick(
            group.clone(),
            of(Encounter::shown_name),
            is_open,
            on(choose),
        )
        .note(of(|encounter| encounter.result().list_text()))
        .value(of(|encounter| {
            let word = encounter.result().difficulty().map(Difficulty::label);
            word.unwrap_or_default().into()
        }))
        .view()
    };
    let shown_name = session.of(Encounter::shown_name);
    let named = move |verb: &'static str| derive(move || format!("{verb} {}", shown_name.get()));
    let is_used = session.of(|encounter| !encounter.is_blank());
    let can_go = derive(move || is_used.get() || saved.with(|saved| saved.ids().len() > 1));
    let new = move |_| {
        page.sheets.close(Close::Done);
        session.add();
    };
    // The rows go away with the encounter that they name, so the focus goes to the title.
    let remove = move |_| {
        page.sheets.focus_title();
        session.remove_open();
    };
    let duplicate = move |_| session.duplicate();
    let body = vec![
        rows(vec![name.view()]),
        rows(vec![keyed(
            derive(move || saved.with(Encounters::ids)),
            row,
        )]),
        when(
            can_go,
            vec![rows(vec![
                when(
                    is_used,
                    vec![
                        Row::act(ui("New encounter", "Neue Begegnung"), on(new)).view(),
                        Row::act(named("Duplicate"), on(duplicate)).view(),
                    ],
                ),
                Row::act(named("Remove"), on(remove)).view(),
            ])],
        ),
    ];
    let title = words(ui("Saved encounters", "Gespeicherte Begegnungen"));
    (page.sheets).frame(title, ().into_any(), body, page.sheets.done())
}
