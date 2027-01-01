//! Encounter: the result on top with the five budgets, then the party and the creatures by their
//! rating. The encounters are saved.

use crate::ui_language::{UiLanguage, use_ui_language};
use cast_iron_schema::{EntryId, EntryStub};
use leptos::prelude::*;

use crate::encounter::saved::{
    Away, Creature, Encounter, Encounters, Found, MAX_CHARACTERS, MAX_NUMBER, Outcome, range_text,
    rating_text, ratings,
};
use crate::encounter::{Budget, Cr, Difficulty, Level, ToGoal};
use crate::fmt::count;
use crate::library::{Library, use_library};
use crate::route::Route;
use crate::views::fresh::IntoFresh;
use crate::views::icons;
use crate::views::tool::*;

mod by_cr;
mod creature;
mod list;
mod party;
mod picker;
mod session;

pub(crate) use picker::{Adding, Adds, limit};
use session::Open;
pub(crate) use session::Session;

/// The id of the page's H1, which can take the focus.
const TITLE: &str = "encounter-title";

const RULES: [(&str, &str); 2] = [
    (
        "Rule: designing encounters",
        "ref/rule/designing-encounters",
    ),
    ("Rule: awarding experience", "ref/rule/awarding-experience"),
];

#[derive(Clone, Copy)]
struct Page {
    session: Session,
    result: Memo<Outcome>,
    sheets: Sheets,
    /// The party stands in one row. It stays one until the reader leaves the page, so that no
    /// creature moves when the last one goes.
    settled: RwSignal<bool>,
    /// The former ids of the library are read. They are read only for a creature that
    /// the catalog does not have.
    knows_ids: RwSignal<bool>,
    /// The input of the form that adds by CR.
    draft: RwSignal<by_cr::Draft>,
    library: StoredValue<Library, LocalStorage>,
}

impl Page {
    /// The entry of a creature in the library, also after it has moved to another id.
    fn stub(self, entry: &EntryId) -> Option<EntryStub> {
        self.knows_ids.track();
        self.library.with_value(|library| {
            let entry = library.canonical_target(entry);
            library.stub(&entry).cloned()
        })
    }

    /// Why the lists of the reader do not have a creature. A missing one says nothing until the
    /// former ids are read.
    fn away(self, id: u32) -> Option<Away> {
        let entry = |saved: &Encounters| saved.open().creature(id)?.entry.clone();
        let Some(stub) = self.stub(&self.session.saved.with(entry)?) else {
            return self.knows_ids.get().then_some(Away::Gone);
        };
        self.library.with_value(|library| {
            let book = || Some(library.source(library.row_book(&stub)?)?.title.clone());
            (!library.is_stub_active(&stub)).then(|| Away::Off(book().unwrap_or_default()))
        })
    }

    fn away_text(self, id: u32) -> Signal<String> {
        derive(move || self.away(id).as_ref().map(Away::text).unwrap_or_default())
    }

    /// Reads the former ids when a creature is not in the catalog.
    fn look_for_missing(self) {
        let missing = memo(move || {
            self.session.saved.with(|saved| {
                let entries = saved.open().creatures().iter();
                let mut entries = entries.filter_map(|creature| creature.entry.as_ref());
                (self.library).with_value(|library| entries.any(|id| library.stub(id).is_none()))
            })
        });
        crate::views::util::effect(move || {
            if !missing.get() || self.knows_ids.get_untracked() {
                return;
            }
            let library = self.library.get_value();
            leptos::task::spawn_local(async move {
                // Without them an old id would read as gone.
                if library.ensure_aliases().await.is_ok() {
                    self.knows_ids.try_set(true);
                }
            });
        });
    }

    /// Opens a sheet that has a link.
    fn open(self, open: Open, opener: Opener) {
        let shown = self.session.sheet;
        shown.set(Some(open));
        let sheet = Sheet::new(move || match open {
            Open::Creature(id) => creature::sheet(self, id),
            Open::Sum => sum_sheet(self),
        });
        self.sheets
            .open(sheet.closed(move |_| shown.set(None)), opener);
    }

    /// The last line of a sheet that changes the result, with the result.
    fn foot(self) -> Vec<AnyView> {
        let mut foot = vec![result_line(self.result)];
        foot.extend(self.sheets.done());
        foot
    }
}

/// `Challenging · CR 8` over `4,800 XP · 1,600 to Hard`
fn result_line(result: Memo<Outcome>) -> AnyView {
    view! {
        <p class="encounter-foot">
            <b>{words(derive(move || result.with(Outcome::headline)))}</b>
            <span>{words(derive(move || result.with(Outcome::short_text)))}</span>
        </p>
    }
    .into_fresh()
}

#[component]
pub(crate) fn EncounterBuilder() -> impl IntoView {
    crate::views::tool::title("Encounter", "Begegnung");
    let session = expect_context::<Session>();
    let saved = session.saved;
    let page = Page {
        session,
        result: memo(move || session.result()),
        // A level without characters keeps its row until the sheet of the party closes.
        sheets: Sheets::new(
            TITLE,
            on(move |()| {
                if !saved.with_untracked(|saved| saved.open().is_tidy()) {
                    saved.update(|saved| saved.open_mut().tidy());
                }
            }),
        ),
        settled: RwSignal::new(false),
        knows_ids: RwSignal::new(false),
        draft: RwSignal::new(by_cr::Draft::default()),
        library: StoredValue::new_local(use_library()),
    };
    // The reader followed a link in a sheet and comes back.
    if let Some(open) = session.sheet.get_untracked() {
        session.sheet.set(None);
        if page.sheets.come_back() {
            page.open(open, None);
        }
    }
    page.look_for_missing();
    let settles = session.of(|open| open.even().is_none() || !open.creatures().is_empty());
    let open = memo(move || saved.with(|saved| saved.open().id()));
    let shown = StoredValue::new(open.get_untracked());
    crate::views::util::effect(move || {
        // Another encounter starts with rows of its own.
        let is_other = shown.try_update_value(|shown| std::mem::replace(shown, open.get()));
        if settles.get() || is_other != Some(open.get()) {
            page.settled.set(settles.get());
        }
    });
    // The way back from dropped input ends with the next change, as every Undo does.
    crate::views::util::effect(move || {
        saved.track();
        let is_dropped =
            |away: &Option<by_cr::PutAway>| away.as_ref().is_some_and(|away| !away.is_kept());
        if session.put_away.with_untracked(is_dropped) {
            session.put_away.set(None);
        }
    });
    let keeper = session.keeper;
    session.refresh_on_mount();
    // Another tab may have changed the encounters while this one was out of view.
    let shown =
        window_event_listener_untyped("visibilitychange", move |_| session.refresh_on_mount());
    on_cleanup(move || shown.remove());

    let ready = memo(move || keeper.is_ready());
    let tool = live(move || {
        if ready.get() {
            main_parts(page)
        } else {
            ().into_any()
        }
    });
    let ask_delete = move |opener| {
        page.sheets.ask(
            ui(
                "Delete saved encounters",
                "Gespeicherte Begegnungen löschen",
            ),
            ui(
                "Delete every encounter on this device? You cannot undo this.",
                "Alle Begegnungen auf diesem Gerät endgültig löschen?",
            ),
            ui("Delete", "Löschen"),
            move || session.reset(),
            opener,
        );
    };
    let undo = derive(move || {
        let undo = move |_| {
            page.sheets.focus_title();
            session.undo();
        };
        Some(Notice {
            text: session.undo_message()?,
            actions: vec![("Undo", on(undo))],
        })
    });
    let notices = vec![page.form_notice(), undo];
    let head = view! {
        <div class="tool-head">
            {crate::views::tool::breadcrumb()}
            <h1 id=TITLE tabindex="-1">{words(ui("Encounter", "Begegnung"))}</h1>
            {live(move || ready.get().then(|| list::new_button(page)).into_any())}
        </div>
    };
    let parts = vec![
        head.into_fresh(),
        keeper.problems(TITLE, on(ask_delete)),
        announcer(
            "encounter-announcement",
            ready.into(),
            memo(move || page.result.with(Outcome::spoken)),
        ),
        tool,
        toasts(notices.clone()),
    ];
    let forward = move || {
        let kept = (session.put_away)
            .with_untracked(|away| away.as_ref().is_some_and(by_cr::PutAway::is_kept));
        kept && page.resume_form()
    };
    view! {
        <div class="wide tool-page encounter-page">
            <div class="encounter-view">{parts}</div>
            {page.sheets.dialog_with(notices, forward)}
        </div>
    }
    .into_fresh()
}

/// The result, the party and the creatures.
fn main_parts(page: Page) -> AnyView {
    let session = page.session;
    let creatures = session.of(Encounter::order);
    let creatures_label = move_ui("Creatures", "Kreaturen");
    let name = derive(move || {
        session.saved.with(|saved| {
            let encounter = saved.open();
            if encounter.has_name() {
                encounter.shown_name()
            } else {
                creatures_label().into()
            }
        })
    });
    // `Done` in the list puts the focus back on the row with this id.
    let add = Row::act(
        ui("Add a creature", "Kreatur hinzufügen"),
        on(move |_| picker::open(session)),
    );
    let add = add.id("encounter-add".into());
    let by_cr = Row::act(
        ui("Add by CR", "Nach HG hinzufügen"),
        on(move |opener| page.add_by_cr(opener)),
    );
    view! {
        <div class="encounter-side">{vec![result(page), party::party(page)]}</div>
        <section class="encounter-creatures" aria-labelledby="encounter-creatures">
            <div class="tool-rows-head"><h2 id="encounter-creatures">{words(name)}</h2></div>
            {rows(vec![
                keyed(creatures, move |id| creature::creature_row(page, id)),
                add.view(),
                by_cr.view(),
            ])}
            {list::more(page)}
        </section>
    }
    .into_fresh()
}

fn german_budget(budget: Budget) -> &'static str {
    match budget {
        Budget::Easy => "Leicht",
        Budget::Average => "Durchschnittlich",
        Budget::Challenging => "Herausfordernd",
        Budget::Hard => "Schwer",
        Budget::Epic => "Episch",
    }
}

/// The difficulty, which opens its sum, and the budgets, of which one can be the goal.
fn result(page: Page) -> AnyView {
    let result = page.result;
    let language = use_ui_language();
    let rating = move_ui("CR", "HG");
    let difficulty = move || {
        result.with(|outcome| match language.get() {
            UiLanguage::English => outcome.word(),
            UiLanguage::German => match outcome.difficulty() {
                None => "—",
                Some(Difficulty::BelowEasy) => "Unter leicht",
                Some(Difficulty::Within(budget)) => german_budget(budget),
                Some(Difficulty::BeyondEpic) => "Über episch",
            },
        })
    };
    let xp_text = move || {
        result.with(|outcome| match language.get() {
            UiLanguage::English => outcome.xp_text(),
            UiLanguage::German => {
                let (total, uncounted, each) = outcome.xp_amounts();
                let total = count(total);
                match (uncounted, each) {
                    (0, Some(each)) => format!("{total} EP · {} pro Charakter", count(each)),
                    (0, None) => format!("{total} EP"),
                    (uncounted, _) => format!("{total} EP · {uncounted} nicht eingerechnet"),
                }
            }
        })
    };
    let toward = move || {
        result.with(|outcome| match language.get() {
            UiLanguage::English => outcome.toward(),
            UiLanguage::German => {
                outcome
                    .goal_progress()
                    .map_or_else(String::new, |(goal, progress)| {
                        let goal = german_budget(goal);
                        match progress {
                            ToGoal::Left(0) => format!("Genau {goal}"),
                            ToGoal::Left(left) => format!("{} EP bis {goal}", count(left)),
                            ToGoal::Over(over) => format!("{} EP über {goal}", count(over)),
                        }
                    })
            }
        })
    };
    let none = derive(move || result.with(|result| result.difficulty().is_none()));
    let budgets = Budget::ALL.map(|budget| {
        let xp = derive(move || match result.get().apl {
            Some(apl) => count(apl.budget(budget).xp()),
            None => "—".into(),
        });
        let is_now = move || result.get().difficulty() == Some(Difficulty::Within(budget));
        let is_goal = move || result.get().goal == Some(budget);
        // A second press takes the goal back.
        let press = move |_| {
            (page.session.saved).update(|saved| {
                let encounter = saved.open_mut();
                encounter.goal = (encounter.goal != Some(budget)).then_some(budget);
            });
        };
        view! {
            <button type="button" aria-pressed=move || is_goal().to_string()
                data-now=move || is_now().then_some("") on:click=press>
                <span>{move || language.get().text(budget.label(), german_budget(budget))}</span>" "<b>{words(xp)}</b>
            </button>
        }
        .into_any()
    });
    let sum = move |event: web_sys::MouseEvent| page.open(Open::Sum, pressed(&event));
    view! {
        <section class="encounter-result" aria-label=move_ui("Result", "Ergebnis")>
            <button type="button" class="encounter-line" data-none=move || none.get().then_some("")
                aria-haspopup="dialog" on:click=sum>
                <b>{difficulty}</b>" "
                <b>{move || result.with(|outcome| format!("{} {}", rating(), outcome.cr().map_or("—", Cr::label)))}{icons::chevron_right("tool-row-chevron")}</b>" "
                <span>{xp_text}</span>" "
                <span>{toward}</span>
            </button>
            <div class="encounter-budgets" role="group" aria-label=move_ui("Goal", "Ziel")>{Vec::from(budgets)}</div>
        </section>
    }
    .into_fresh()
}

/// How the result comes about, with the rules.
fn sum_sheet(page: Page) -> AnyView {
    let saved = page.session.saved;
    let lines = live(move || {
        let parts = saved.with(|saved| saved.open().breakdown()).into_iter();
        let parts = parts.filter(|lines| !lines.is_empty()).map(|lines| {
            let lines = lines.into_iter().map(|(name, value)| fact(name, value));
            rows(lines.collect())
        });
        view! { <div class="encounter-sum">{parts.collect::<Vec<_>>()}</div> }.into_any()
    });
    let rules = RULES.iter().filter_map(|(name, id)| {
        let id = EntryId::parse(*id).ok()?;
        let is_there = (page.library).with_value(|library| library.stub(&id).is_some());
        is_there.then(|| Row::link(*name, Route::entry(id).href()).view())
    });
    let body = vec![lines, rows(rules.collect())];
    (page.sheets).frame(
        words(ui("Sum", "Summe")),
        ().into_any(),
        body,
        page.sheets.done(),
    )
}

#[cfg(test)]
#[test]
fn the_rules_of_the_sum_are_published() {
    let published = include_str!("../../../../sources/published-ids.txt");
    for (_, id) in RULES {
        assert!(published.lines().any(|line| line == id), "{id}");
    }
}
