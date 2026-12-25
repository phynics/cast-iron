//! One row of creatures: its number, its rating and its stat set.

use super::*;

/// The id of the button that opens a row, where the focus goes back to.
fn name_id(id: u32) -> String {
    format!("encounter-creature-{id}")
}

pub(super) fn creature_row(page: Page, id: u32) -> AnyView {
    let session = page.session;
    let name = session.of_creature(id, Creature::shown_name);
    let uncounted = session.of_creature(id, |creature| creature.cr.is_none());
    let press = move |event: web_sys::MouseEvent| page.open(Open::Creature(id), pressed(&event));
    let head = view! {
        <button type="button" class="tool-row-name encounter-name" id=name_id(id) on:click=press>
            <span>{words(name)}</span>
            <small data-calls=move || uncounted.get().then_some("")>{words(session.of_creature(id, Creature::note))}</small>
        </button>
    };
    // One less than one takes the row away.
    let remove = move |()| {
        use wasm_bindgen::JsCast;
        let row = document().get_element_by_id(&name_id(id));
        page.sheets
            .keep_focus(row.and_then(|row| row.dyn_into().ok()));
        session.remove(id);
    };
    step(
        name,
        session.of_creature(id, Creature::number),
        session.change_creature(id, Creature::set_number),
    )
    .count(1, MAX_NUMBER.into())
    .below(on(remove))
    .head(head.into_fresh())
    .view()
}

/// What can be changed about a row.
pub(super) fn sheet(page: Page, id: u32) -> AnyView {
    let session = page.session;
    // Another tab can remove the creature.
    page.sheets.needs(session.of_creature(id, |_| true));
    let creature = (session.saved).with_untracked(|saved| saved.open().creature(id).cloned());
    let Some(Creature { entry, set, .. }) = creature else {
        return (page.sheets).frame(().into_any(), ().into_any(), Vec::new(), page.foot());
    };
    let first = match (&entry, set) {
        (None, _) => Some(name_entry(page, id)),
        (Some(entry), Some(_)) => {
            let entry = entry.clone();
            let open = move |opener| {
                let entry = entry.clone();
                let sheet = Sheet::new(move || sets_sheet(page, entry.clone(), Some(id)));
                page.sheets.open(sheet, opener);
            };
            let value = session.of_creature(id, Creature::shown_name);
            Some(Row::open("Stat set", on(open)).value(value).view())
        }
        (Some(_), None) => None,
    };
    let href = derive(move || {
        let place = |creature: &Creature| Some((creature.entry.clone()?, creature.set.clone()));
        let (entry, anchor) =
            (session.saved).with(|saved| saved.open().creature(id).and_then(place))?;
        (page.library)
            .with_value(|library| library.stub(&entry).is_some())
            .then(|| Route::entry_at(entry, anchor).href())
    });
    let link = live(move || {
        let href = href.get();
        href.map(|href| Row::link("Open the page", href).view())
            .into_any()
    });
    let remove = move |_| {
        page.sheets.close(Close::Done);
        session.remove(id);
    };
    let body = vec![rows(vec![
        first.into_any(),
        cr_step(
            session.of_creature(id, Creature::printed_note).into(),
            session.of_creature(id, |creature| creature.cr),
            session.change_creature(id, |creature, cr| creature.cr = Some(cr)),
        ),
        step(
            "Number",
            session.of_creature(id, Creature::number),
            session.change_creature(id, Creature::set_number),
        )
        .count(1, MAX_NUMBER.into())
        .view(),
        link,
        Row::act("Remove", on(remove)).view(),
    ])];
    (page.sheets).frame(
        words(session.of_creature(id, Creature::shown_name)),
        words(session.of_creature(id, Creature::amount)),
        body,
        page.foot(),
    )
}

fn name_entry(page: Page, id: u32) -> AnyView {
    let session = page.session;
    entry(
        "Name",
        "",
        session.of_creature(id, |creature| creature.name.clone()),
        session.change_creature(id, |creature, name| creature.name = name),
    )
    .view()
}

/// A rating between minus and plus, which go along the printed scale. The list of the system has all
/// of them. A creature without one shows a dash, and both buttons start at CR 1.
pub(super) fn cr_step(note: Words, value: Signal<Option<Cr>>, set: Callback<Cr>) -> AnyView {
    let nudge = |up: bool, label: &'static str, sign: &'static str| {
        let press = move |_| {
            let next = value.get_untracked().map_or(Cr::ONE, |cr| {
                Cr::at(if up {
                    cr.place() + 1
                } else {
                    cr.place().saturating_sub(1)
                })
            });
            set.run(next);
        };
        view! { <button type="button" tabindex="-1" aria-label=label on:click=press>{sign}</button> }
    };
    let options = move || {
        let chosen = value.get();
        let none = chosen
            .is_none()
            .then(|| view! { <option value="" selected=true>"—"</option> });
        let ratings: Vec<_> = ratings()
            .map(|(cr, label)| {
                let on = chosen == Some(cr);
                view! { <option value=cr.place() selected=on prop:selected=on>{label}</option> }
            })
            .collect();
        (none, ratings)
    };
    let choose = move |event| {
        if let Ok(place) = event_target_value(&event).parse() {
            set.run(Cr::at(place));
        }
    };
    let id = own_id();
    view! {
        <div class="tool-row tool-step">
            <span class="tool-row-name"><span aria-hidden="true">"CR"</span><small id=id.clone()>{words(note)}</small></span>
            <span class="tool-nudge">
                {nudge(false, "CR: one less", "−")}
                <label class="tool-number encounter-cr">
                    <select aria-label="CR" aria-describedby=id on:change=choose>{options}</select>
                </label>
                {nudge(true, "CR: one more", "+")}
            </span>
        </div>
    }
    .into_fresh()
}

/// The stat sets of a creature that prints several. They add creatures, or one of them becomes that
/// of a row.
pub(super) fn sets_sheet(page: Page, entry: EntryId, of: Option<u32>) -> AnyView {
    if let Some(id) = of {
        page.sheets.needs(page.session.of_creature(id, |_| true));
    }
    let title = (page.library).with_value(|library| library.stub(&entry).map(|s| s.title.clone()));
    let sets = RwSignal::new(None::<Result<Vec<Found>, &'static str>>);
    let library = page.library.get_value();
    leptos::task::spawn_local(async move {
        let read = match library.entry(&entry).await {
            Ok(read) => {
                let sets = read.stat_sets.into_iter().filter_map(|set| {
                    // A set without a rating is a mount or another form.
                    let cr = Cr::parse(&set.cr?.display());
                    Some(Found {
                        entry: entry.clone(),
                        name: set.title,
                        set: Some(set.anchor),
                        cr,
                    })
                });
                Ok(sets.collect())
            }
            Err(error) => Err(error.reader_message()),
        };
        sets.try_set(Some(read));
    });
    let group = own_id();
    let list = live(move || {
        let Some(read) = sets.get() else {
            return view! { <p class="tool-note" role="status">"Loading stat sets…"</p> }
                .into_any();
        };
        let found = match read {
            Ok(found) => found,
            Err(why) => {
                return view! { <p class="tool-note" role="status">{why}</p> }.into_any();
            }
        };
        let lines = found.into_iter().map(|found| {
            let note = rating_text(found.cr);
            match of {
                None => picker::found_row(page, found, note),
                Some(id) => set_choice(page, id, group.clone(), found, note),
            }
        });
        rows(lines.collect())
    });
    (page.sheets).frame(
        words(title.unwrap_or_default()),
        ().into_any(),
        vec![list],
        page.foot(),
    )
}

fn set_choice(page: Page, id: u32, group: String, found: Found, note: String) -> AnyView {
    let session = page.session;
    let set = found.set.clone();
    let checked = derive(move || {
        let is = |saved: &Encounters| (saved.open().creature(id)).is_some_and(|row| row.set == set);
        session.saved.with(is)
    });
    let name = found.name.clone();
    let take = move |()| (session.change_creature(id, Creature::take)).run(found.clone());
    Row::pick(group, name, checked, on(take)).note(note).view()
}
