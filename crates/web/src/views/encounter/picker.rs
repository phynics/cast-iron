//! The creature list that adds to the encounter: what its rows, its headings and its last line are.
//! The list itself, with its filters, is `views/live_list.rs`.

use crate::views::tool::ui;
use cast_iron_schema::EntryStub;

use super::*;
use crate::habitat::PARTY;
use crate::rating::SCALE;
use crate::route::{self, GroupKey, ListSort};
use crate::views::util::Shared;

/// The history field of the entries that the reader made from the encounter on: 1 for the list as it
/// opened, one more for each choice in it. `Done` goes back over them, so the encounter is where the
/// reader left it.
const STEP: &str = "encounterStep";

/// The list for an encounter: with a goal, the creatures that it has room for, the strongest first.
fn list_for(result: &Outcome) -> Route {
    if result.goal.is_none() || result.apl.is_none() {
        return Route::encounter_creatures(Vec::new());
    }
    Route::encounter_creatures(limit(result.room())).with_sort(ListSort::RatingDown)
}

/// Keep the initial limit stable as quantities change. A manual choice
/// has no marker, even if it happens to cover the same ratings.
pub(crate) fn limit(room: Option<Cr>) -> Vec<(String, String)> {
    let mut choices = vec![(PARTY.into(), room.map_or("spent", Cr::label).into())];
    if let Some(top) = room {
        choices.extend(
            SCALE[..=top.place()]
                .iter()
                .map(|cr| ("cr".into(), cr.to_string())),
        );
    }
    choices
}

/// Goes from the encounter to the list.
pub(super) fn open(session: Session) {
    route::push(&list_for(&untrack(|| session.result())));
    route::set_entry_mark(STEP, 1);
}

/// The list while it adds.
#[derive(Clone, Copy)]
pub(crate) struct Adding {
    session: Session,
    pub(crate) ready: Memo<bool>,
    /// The number in [`STEP`] of the entry on screen. 0 when the reader did not come from the
    /// encounter, such as with a link.
    step: StoredValue<u32>,
}

impl Adding {
    pub(crate) fn start() -> Self {
        let session: Session = expect_context();
        let keeper = session.keeper;
        let step = StoredValue::new(0);
        let current = route::use_route();
        crate::views::util::effect(move || {
            let here = current.with(|route| matches!(route, Route::BrowseKind { adds: true, .. }));
            if !here {
                return;
            }
            let last = step.get_value();
            let mark = route::current_entry_mark(STEP);
            // A new choice, or the first one after a link, which has no way back.
            let mark = mark.or_else(|| (last > 0).then(|| route::set_entry_mark(STEP, last + 1)));
            step.set_value(mark.unwrap_or(0));
        });
        session.refresh_on_mount();
        let ready = memo(move || keeper.is_ready());
        // The page of the encounter says what is wrong with its record.
        crate::views::util::effect(move || {
            if keeper.has_failed() && !ready.get() {
                route::replace_as_new_page(&Route::Encounter);
            }
        });
        Self {
            session,
            ready,
            step,
        }
    }

    pub(crate) fn result(self) -> Outcome {
        self.session.result()
    }

    /// What stands beside a rating in its heading.
    pub(crate) fn heading(self, key: GroupKey) -> Option<Signal<String>> {
        let GroupKey::Rating(Some(rating)) = key else {
            return None;
        };
        let cr = Cr::parse(&rating.display())?;
        Some(derive(move || self.session.result().fit(cr)))
    }

    /// The result, and the way back. It stays in view.
    pub(crate) fn foot(self) -> AnyView {
        let session = self.session;
        let result = memo(move || session.result());
        let done = move |_| match self.step.get_value() {
            0 => route::push(&Route::Encounter),
            steps => route::go_back_by(steps),
        };
        view! {
            <div class="encounter-adds">
                {result_line(result)}
                {button("btn btn-primary", ui("Done", "Fertig"), on(done))}
            </div>
            {announcer(
                "encounter-announcement",
                self.ready.into(),
                memo(move || result.with(Outcome::spoken)),
            )}
        }
        .into_fresh()
    }
}

/// What the list knows of its rows, in their order.
#[derive(Clone)]
pub struct Adds {
    adding: Adding,
    rows: Shared<Vec<Listed>>,
    /// The headings say the rating, so the rows do not.
    by_rating: bool,
}

/// A creature of the library.
struct Listed {
    /// The printed ratings. Several stat sets have several.
    ratings: Vec<Cr>,
    /// The book, when another creature of the list has the same name.
    book: Option<String>,
}

impl Adds {
    /// `ratings` and `books` are those of `stubs`.
    pub(crate) fn new(
        adding: Adding,
        stubs: &[EntryStub],
        ratings: Vec<Vec<Cr>>,
        books: &[Option<String>],
        by_rating: bool,
    ) -> Self {
        let title = |at: usize| stubs.get(at).map(|stub| stub.title.as_str());
        let rows = ratings.into_iter().enumerate().map(|(at, ratings)| {
            let is_same = |other: Option<usize>| other.and_then(title) == title(at);
            let has_twin = is_same(Some(at + 1)) || is_same(at.checked_sub(1));
            Listed {
                ratings,
                book: books[at].clone().filter(|_| has_twin),
            }
        });
        Self {
            adding,
            rows: Shared::new(rows.collect()),
            by_rating,
        }
    }

    pub(crate) fn heading(&self, key: GroupKey) -> Option<Signal<String>> {
        self.adding.heading(key)
    }

    pub(crate) fn row(
        &self,
        at: usize,
        stub: &EntryStub,
        tag: Option<&crate::views::browse::RowTag>,
    ) -> AnyView {
        let Listed { ratings, book } = &self.rows[at];
        let session = self.adding.session;
        let note = |rating: String| {
            let parts = [
                Some(rating),
                book.clone(),
                tag.map(|t| t.environment.clone()),
            ]
            .into_iter()
            .flatten();
            let parts: Vec<_> = parts.filter(|part| !part.is_empty()).collect();
            parts.join(" · ")
        };
        let sets = tag.map_or(0, |t| t.rated_sets).max(ratings.len());
        if sets > 1 {
            let count = format!("{} · {sets} stat sets", range_text(ratings));
            return sets_row(session, stub, note(count));
        }
        let cr = ratings.first().copied();
        let rating = match cr {
            Some(_) if self.by_rating => String::new(),
            _ => rating_text(cr),
        };
        let found = Found {
            entry: stub.id.clone(),
            name: stub.title.clone(),
            set: None,
            cr,
        };
        let href = Route::entry(stub.id.clone()).href();
        found_row(session, found, note(rating), Some(href))
    }
}

/// A creature that prints several stat sets. They are read when the row opens.
fn sets_row(session: Session, stub: &EntryStub, note: String) -> AnyView {
    let id = StoredValue::new(stub.id.clone());
    let library = StoredValue::new_local(use_library());
    let count = derive(move || {
        let number = id.with_value(|id| session.saved.with(|s| s.open().number_of_entry(id)));
        match number {
            0 => String::new(),
            number => number.to_string(),
        }
    });
    let summary = StoredValue::new(own_id());
    let opened = RwSignal::new(false);
    let list = live(move || {
        if !opened.get() {
            return ().into_any();
        }
        let entry = id.get_value();
        let page = Route::entry(entry.clone()).href();
        // Before 1.6 a creature with several sets at the same CR was saved
        // without an anchor. Keep each such row editable without guessing
        // which printed set the reader meant, including a custom CR.
        let key = entry.clone();
        let unspecified = memo(move || {
            session.saved.with(|saved| {
                saved
                    .open()
                    .creatures()
                    .iter()
                    .filter(|row| row.set.is_none() && row.entry.as_ref() == Some(&key))
                    .map(|row| row.id)
                    .collect::<Vec<_>>()
            })
        });
        let legacy = live(move || {
            unspecified
                .get()
                .into_iter()
                .map(|row| {
                    let label = session.of_creature(row, |c| {
                        format!("No stat set chosen · {}", rating_text(c.cr))
                    });
                    let change = session.change_creature(row, Creature::set_number);
                    let set = on(move |number| {
                        if number == 0 {
                            session.remove(row);
                            summary.with_value(|id| crate::focus_guard::focus_by_id(id));
                        } else {
                            change.run(number);
                        }
                    });
                    step(label, session.of_creature(row, Creature::number), set)
                        .count(0, MAX_NUMBER.into())
                        .view()
                })
                .collect_view()
                .into_any()
        });
        let sets = creature::with_sets(library.get_value(), entry, move |found| {
            let note = rating_text(found.cr);
            found_row(session, found, note, None)
        });
        view! { {legacy}{sets}{Row::link(ui("Open the page", "Seite öffnen"), page).view()} }
            .into_any()
    });
    let toggle = move |event: web_sys::Event| {
        let fold: web_sys::HtmlDetailsElement = event_target(&event);
        if fold.open() {
            opened.set(true);
        }
    };
    view! {
        <details class="encounter-sets" data-keep=stub.id.to_string() on:toggle=toggle>
            <summary class="tool-row" id=summary.get_value()>
                <span class="tool-row-name">{stub.title.clone()}<small>{note}</small></span>
                <span class="tool-row-value">{words(count)}</span>
                {icons::chevron_down("tool-row-chevron")}
            </summary>
            {list}
        </details>
    }
    .into_fresh()
}

/// A creature with its number. The room for minus and the number is there from the start, so that
/// nothing moves with the first press on plus. With `href` its name leads to its page.
fn found_row(session: Session, found: Found, note: String, href: Option<String>) -> AnyView {
    let saved = session.saved;
    let name = found.name.clone();
    let found = StoredValue::new(found);
    let number =
        derive(move || found.with_value(|found| saved.with(|s| s.open().number_of(found))));
    let set = on(move |number| {
        found.with_value(|found| saved.update(|saved| saved.set_number_of(found, number)));
    });
    let text = view! { <span>{name.clone()}</span><small>{note}</small> };
    let head = match href {
        Some(href) => {
            view! { <a class="tool-row-name encounter-name" href=href>{text}</a> }.into_any()
        }
        None => view! { <span class="tool-row-name">{text}</span> }.into_any(),
    };
    let step = step(name, number, set)
        .count(0, MAX_NUMBER.into())
        .head(head);
    view! {
        <div class="encounter-found" data-none=move || (number.get() == 0).then_some("")>{step.view()}</div>
    }
    .into_fresh()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_goal_opens_the_list_at_what_it_has_room_for() {
        let mut saved = Encounters::default();
        let list = |saved: &Encounters| list_for(&saved.open().result()).href();
        assert_eq!(list(&saved), "#/quick/encounter/creatures");
        saved.open_mut().goal = Some(Budget::Easy);
        // Easy for level 1 is CR 1/2.
        let rest = "facet=cr:1%2F8&facet=cr:1%2F6&facet=cr:1%2F4&facet=cr:1%2F3&facet=cr:1%2F2";
        assert_eq!(
            list(&saved),
            format!("#/quick/encounter/creatures?facet=party_xp:1%2F2&{rest}&sort=cr-desc")
        );
        saved.add_by_cr("", Cr::ONE, 1);
        assert_eq!(
            list(&saved),
            "#/quick/encounter/creatures?facet=party_xp:spent&sort=cr-desc"
        );
    }
}
