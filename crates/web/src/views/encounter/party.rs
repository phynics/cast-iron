//! The characters: two numbers on a first visit, one row and its sheet after it.

use super::*;
use crate::views::tool::ui;

/// The party of an encounter that has no creatures yet, in place. It becomes one row with the first
/// creature, and stays one until the reader leaves the page.
pub(super) fn party(page: Page) -> AnyView {
    let session = page.session;
    let in_place = derive(move || !page.settled.get());
    let characters = step(
        ui("Characters", "Charaktere"),
        session.of(|encounter| encounter.even().map_or(1, |group| group.characters.into())),
        session.change(|encounter, characters| {
            if let Some(group) = encounter.even() {
                encounter.set_characters(group.level, characters);
            }
        }),
    );
    let level = step(
        ui("Level", "Stufe"),
        session.of(|encounter| encounter.even().map_or(1, |group| group.level.get().into())),
        session.change(Encounter::set_level),
    );
    let mixed = Row::act(
        ui("Mixed levels", "Unterschiedliche Stufen"),
        on(move |opener| open(page, opener)),
    );
    let language = use_ui_language();
    let party_text = derive(move || {
        session.saved.with(|saved| {
            let encounter = saved.open();
            if language.get() == UiLanguage::English {
                return encounter.party_text();
            }
            let groups: Vec<_> = encounter
                .party()
                .iter()
                .filter(|group| group.characters > 0)
                .map(|group| format!("{} auf Stufe {}", group.characters, group.level.get()))
                .collect();
            groups.join(", ")
        })
    });
    let row = Row::open(ui("Party", "Gruppe"), on(move |opener| open(page, opener)))
        .note(party_text)
        .value(apl(page));
    view! {
        <div class="encounter-party">
            {when(in_place, vec![rows(vec![
                characters.count(1, MAX_CHARACTERS.into()).view(),
                level.count(1, Level::HIGHEST.into()).view(),
                mixed.view(),
            ])])}
            {when(page.settled, vec![rows(vec![row.view()])])}
        </div>
    }
    .into_fresh()
}

fn apl(page: Page) -> Signal<String> {
    let label = move_ui("APL", "Durchschnittsstufe");
    derive(move || {
        let value = page
            .result
            .get()
            .apl
            .map_or_else(|| "—".into(), |apl| apl.get().to_string());
        format!("{} {value}", label())
    })
}

fn open(page: Page, opener: Opener) {
    let sheet = Sheet::new(move || sheet(page));
    page.sheets.open(sheet, opener);
}

/// How many characters each level has.
fn sheet(page: Page) -> AnyView {
    let session = page.session;
    let levels = session.of(|encounter| {
        let levels = encounter.party().iter();
        levels.map(|group| group.level.get().into()).collect()
    });
    let level_name = move_ui("Level", "Stufe");
    let row = move |number: u32| {
        let Some(level) = Level::new(number as u8) else {
            return ().into_any();
        };
        let characters =
            derive(move || (session.saved).with(|saved| saved.open().characters(level)));
        let set = on(move |characters| {
            (session.saved).update(|saved| saved.open_mut().set_characters(level, characters));
        });
        let level_name = level_name.clone();
        let label = derive(move || format!("{} {number}", level_name()));
        step(label, characters, set)
            .count(0, MAX_CHARACTERS.into())
            .view()
    };
    let another = on(move |opener| {
        (page.sheets).open(Sheet::new(move || another_level(page)), opener);
    });
    let up = on(move |_| session.change(|encounter, ()| encounter.level_up()).run(()));
    let body = vec![rows(vec![
        keyed(levels, row),
        Row::act(ui("Another level", "Weitere Stufe"), another).view(),
        Row::act(ui("Everybody one level up", "Alle eine Stufe höher"), up).view(),
    ])];
    (page.sheets).frame(
        words(ui("Party", "Gruppe")),
        words(apl(page)),
        body,
        page.foot(),
    )
}

/// The levels that the party does not have yet. A press adds one character.
fn another_level(page: Page) -> AnyView {
    let party = (page.session.saved).with_untracked(|saved| saved.open().party().to_vec());
    let levels = (1..=Level::HIGHEST).filter_map(Level::new);
    let free = levels.filter(|level| party.iter().all(|group| group.level != *level));
    let level_name = move_ui("Level", "Stufe");
    let choices = free.map(|level| {
        let add = move |_| {
            page.sheets.close(Close::Done);
            (page.session.saved).update(|saved| saved.open_mut().set_characters(level, 1));
        };
        let level_name = level_name.clone();
        let label = derive(move || format!("{} {}", level_name(), level.get()));
        Row::act(label, on(add)).view()
    });
    let body = vec![rows(choices.collect())];
    let title = words(ui("Another level", "Weitere Stufe"));
    (page.sheets).frame(title, ().into_any(), body, page.sheets.back())
}
