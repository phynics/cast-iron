//! Fractional bonuses: the four totals on top, one row for each class, and how a class advances
//! behind its name. The classes are saved.

use crate::views::tool::{move_ui, ui, words};
use cast_iron_schema::EntryId;
use leptos::prelude::*;

use crate::fractional_bonuses::*;
use crate::library::use_library;
use crate::route::Route;
use crate::views::fresh::IntoFresh;
use crate::views::tool::*;
use saved::{ClassRow, Classes, Field, MAX_LEVELS, OWN_CLASS};

mod add;
mod session;

use session::Open;
pub(crate) use session::Session;

const RULE: &str = "ref/rule/fractional-base-bonuses";

/// The id of the page's H1, which can take the focus.
const TITLE: &str = "fractional-title";
/// The id of the row that adds a class.
const ADD: &str = "fractional-add";

/// From this size the form of a class stands below its row, and needs no sheet.
const WIDE: &str = "(min-width: 48rem) and (min-height: 40rem)";

const BONUS_NAMES: [(&str, &str); 4] = [
    ("BAB", "GAB"),
    ("Fortitude", "Zähigkeit"),
    ("Reflex", "Reflex"),
    ("Will", "Wille"),
];

#[derive(Clone, Copy)]
struct Page {
    session: Session,
    total: Memo<Option<Summary>>,
    sheets: Sheets,
    wide: ReadSignal<bool>,
    choices: StoredValue<Vec<add::ClassChoice>>,
    library: StoredValue<crate::library::Library, LocalStorage>,
}

impl Page {
    /// Opens a sheet, or the form of a class below its row where there is room.
    fn open(self, open: Open, opener: Opener) {
        if let (Open::Class(id), true) = (open, self.wide.get_untracked()) {
            self.session.below.set(Some(id));
            return;
        }
        let shown = self.session.sheet;
        shown.set(Some(open));
        let sheet = Sheet::new(move || match open {
            Open::Class(id) => class_sheet(self, id),
            Open::Sums => sums_sheet(self),
        });
        let sheet = sheet.closed(move |_| shown.set(None));
        self.sheets.open(sheet, opener);
    }

    /// The address of an entry that the library has.
    fn href(self, id: &EntryId) -> Option<String> {
        self.library
            .with_value(|library| library.stub(id).map(|_| Route::entry(id.clone()).href()))
    }

    fn rule(self) -> Option<AnyView> {
        let href = self.href(&EntryId::parse(RULE).ok()?)?;
        Some(
            Row::link(
                ui(
                    "Rule: fractional base bonuses",
                    "Regel: anteilige Grundboni",
                ),
                href,
            )
            .view(),
        )
    }

    fn level(self) -> Signal<String> {
        derive(move || {
            let level = self.total.get().map(|total| total.total_levels);
            level.map_or_else(String::new, |level| format!("Level {level}"))
        })
    }
}

/// The row that adds a class, for the focus of a sheet that opened over it.
fn add_row() -> Opener {
    use wasm_bindgen::JsCast;
    document().get_element_by_id(ADD)?.dyn_into().ok()
}

#[component]
pub fn FractionalBonuses() -> impl IntoView {
    crate::views::tool::title("Fractional bonuses", "Anteilige Boni");
    let session = expect_context::<Session>();
    let classes = session.classes;
    let library = use_library();
    let page = Page {
        session,
        total: memo(move || classes.with(Classes::total)),
        sheets: Sheets::new(TITLE, on(|()| {})),
        wide: crate::views::util::matches_media(WIDE),
        choices: StoredValue::new(add::choices(&library)),
        library: StoredValue::new_local(library),
    };
    // The reader followed a link in a sheet and comes back.
    if let Some(open) = session.sheet.get_untracked() {
        session.sheet.set(None);
        if page.sheets.come_back() {
            page.open(open, None);
        }
    }
    let keeper = session.keeper;
    session.refresh_on_mount();
    // Another tab may have changed the classes while this one was out of view.
    crate::views::util::on_return(move || session.refresh_on_mount());
    session.read_tables(page.library);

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
            ui("Delete saved classes", "Gespeicherte Klassen löschen"),
            ui(
                "Delete every class on this device? You cannot undo this.",
                "Alle Klassen auf diesem Gerät endgültig löschen?",
            ),
            ui("Delete", "Löschen"),
            move || session.reset(),
            opener,
        );
    };
    let notices = vec![derive(move || {
        let undo = move |_| {
            page.sheets.focus_title();
            session.undo();
        };
        Some(Notice {
            text: session.undo_message()?,
            actions: vec![("Undo", on(undo))],
        })
    })];
    let head = view! {
        <div class="tool-head">
            {crate::views::tool::breadcrumb()}
            <h1 id=TITLE tabindex="-1">{words(ui("Fractional bonuses", "Anteilige Boni"))}</h1>
        </div>
    };
    let parts = vec![
        head.into_fresh(),
        keeper.problems(TITLE, on(ask_delete)),
        announcer(
            "fractional-announcement",
            ready.into(),
            memo(move || classes.with(Classes::spoken)),
        ),
        tool,
        toasts(notices.clone()),
    ];
    view! {
        <div class="wide tool-page fractional-page">
            <div class="fractional-view">{parts}</div>
            {page.sheets.dialog_with(notices, || false)}
        </div>
    }
    .into_fresh()
}

/// The totals, then the classes.
fn main_parts(page: Page) -> AnyView {
    let classes = page.session.classes;
    let total = page.total;
    let numbers = BONUS_NAMES
        .into_iter()
        .enumerate()
        .map(|(index, (en, de))| {
            let name = move_ui(en, de);
            let value = move || total.get().map_or("—".into(), |t| whole(t, index));
            view! { <div><dt>{name}</dt><dd>{value}</dd></div> }
        });
    let numbers: Vec<_> = numbers.collect();
    let any = derive(move || classes.with(|classes| !classes.rows.is_empty()));
    let reset = move |_| {
        page.session.below.set(None);
        page.sheets.focus_title();
        (page.session).act("Removed all classes".into(), |classes| classes.rows.clear());
    };
    let ids = read(classes, |classes| {
        classes.rows.iter().map(|row| row.id).collect()
    });
    let add = Row::act(
        ui("Add a class", "Klasse hinzufügen"),
        on(move |opener| {
            (page.sheets).open(Sheet::new(move || add::sheet(page)), opener);
        }),
    );
    let counted = derive(move || total.with(Option::is_some));
    let sums_row = Row::open(
        ui("Sum of each class", "Summe je Klasse"),
        on(move |opener| page.open(Open::Sums, opener)),
    );
    let more = view! {
        <div class="tool-rows">
            <div class="fractional-sums-row" hidden=move || !counted.get()>{sums_row.view()}</div>
            {page.rule()}
        </div>
    };
    view! {
        <section class="fractional-result" aria-label=move_ui("Totals", "Gesamtwerte") data-counted=move || counted.get().then_some("")>
            <dl class="tool-result">{numbers}</dl>
            <div class="fractional-sums">{sums(page, true)}</div>
        </section>
        <section class="fractional-classes" aria-labelledby="fractional-classes">
            <div class="tool-rows-head">
                <h2 id="fractional-classes">{words(ui("Classes", "Klassen"))}</h2>
                <span>{words(page.level())}</span>
                {when(any, vec![button("text-btn", ui("Reset", "Zurücksetzen"), on(reset))])}
            </div>
            {rows(vec![
                keyed(ids, move |id| class_row(page, id)),
                add.id(ADD.into()).view(),
            ])}
            {more.into_fresh()}
        </section>
    }
    .into_fresh()
}

/// `+6`
fn whole(total: Summary, index: usize) -> String {
    format!("+{}", integer(total.bonuses[index]))
}

/// The fractions of each class, and their sum. Beside the classes it stands in the place of the four
/// numbers, so it shows them first.
fn sums(page: Page, with_total: bool) -> AnyView {
    live(move || {
        let Some(total) = page.total.get() else {
            return ().into_any();
        };
        let line = |class: &'static str, name: String, cells: [String; 4]| {
            let cells: Vec<_> = cells.map(|cell| view! { <td>{cell}</td> }).into();
            view! { <tr class=class><th scope="row">{name}</th>{cells}</tr> }
        };
        let mut lines = Vec::new();
        if with_total {
            let cells = std::array::from_fn(|index| whole(total, index));
            lines.push(line("fractional-total", "Total".into(), cells));
        }
        page.session.classes.with(|classes| {
            for row in &classes.rows {
                if let Some(class) = row.counted() {
                    let name = format!("{} {}", row.shown_name(), row.levels());
                    lines.push(line("", name, class.contribution().map(fraction)));
                }
            }
        });
        let good = total.good_save_bonus;
        if good.contains(&true) {
            let cells = std::array::from_fn(|index| {
                let is_good = index > 0 && good[index - 1];
                if is_good { "2".into() } else { String::new() }
            });
            lines.push(line("", "Good save, once".into(), cells));
        }
        let sum = total.bonuses.map(fraction);
        lines.push(line("fractional-sum", "Sum".into(), sum));
        let heads = BONUS_NAMES.map(|(en, de)| {
            // The sheet of a phone has no room for the long name.
            let name = if en == "Fortitude" && !with_total {
                move_ui("Fort", "Zäh")
            } else {
                move_ui(en, de)
            };
            view! { <th scope="col">{name}</th> }
        });
        view! {
            <table class="fractional-table">
                <thead><tr><td></td>{Vec::from(heads)}</tr></thead>
                <tbody>{lines}</tbody>
            </table>
        }
        .into_any()
    })
}

fn sums_sheet(page: Page) -> AnyView {
    let table = view! { <div class="fractional-scroll" tabindex="0" role="group" aria-label=move_ui("Sum of each class", "Summe je Klasse")>{sums(page, false)}</div> };
    let body = vec![table.into_fresh(), rows(page.rule().into_iter().collect())];
    (page.sheets).frame(
        words(ui("Sum of each class", "Summe je Klasse")),
        words(page.level()),
        body,
        page.sheets.done(),
    )
}

/// The name of a class, which opens how it advances, and its level.
fn class_row(page: Page, id: u32) -> AnyView {
    let session = page.session;
    let name = session.of(id, |row| row.shown_name().to_string());
    let counted = session.of(id, |row| row.counted().is_some());
    let reading = move_ui("Reading the class table…", "Klassentabelle wird geladen …");
    let failed = move_ui(
        "Couldn’t read the class table. Choose how it advances.",
        "Klassentabelle konnte nicht gelesen werden. Wähle die Steigerung aus.",
    );
    let excluded = move_ui(
        "Not counted: choose how it advances",
        "Nicht eingerechnet: Wähle die Steigerung aus",
    );
    let note = derive(move || match (counted.get(), session.read_of(id)) {
        (true, _) => "",
        (false, Some(false)) => reading(),
        (false, Some(true)) => failed(),
        (false, None) => excluded(),
    });
    let is_below = derive(move || page.wide.get() && session.below.get() == Some(id));
    let press = move |event: web_sys::MouseEvent| {
        if is_below.get_untracked() {
            session.below.set(None);
        } else {
            page.open(Open::Class(id), pressed(&event));
        }
    };
    let head = view! {
        <button type="button" class="tool-row-name fractional-name"
            aria-expanded=move || page.wide.get().then(|| is_below.get().to_string())
            on:click=press>
            <span>{words(name)}</span>
            <small data-calls="" data-wait=move || (session.read_of(id) == Some(false)).then_some("")>{note}</small>
        </button>
    };
    let language = crate::ui_language::use_ui_language();
    let level = derive(move || {
        let name = name.get();
        match language.get() {
            crate::ui_language::UiLanguage::English => format!("{name} level"),
            crate::ui_language::UiLanguage::German => format!("Stufe: {name}"),
        }
    });
    let step = step(
        level,
        session.of(id, ClassRow::levels),
        session.change(id, ClassRow::set_levels),
    );
    let form = live(move || {
        if !is_below.get() {
            return ().into_any();
        }
        let [fields, actions] = form(page, id);
        view! { <div class="fractional-form">{fields}{actions}</div> }.into_fresh()
    });
    view! {
        {step.count(1, MAX_LEVELS.into()).head(head.into_fresh()).view()}
        {form}
    }
    .into_any()
}

/// The rows of a class: what it is, and what can be done with it.
fn form(page: Page, id: u32) -> [Vec<AnyView>; 2] {
    let session = page.session;
    let (title, unnamed, href) = session.classes.with_untracked(|classes| {
        let row = classes.row(id);
        let entry = row.and_then(ClassRow::entry);
        (
            row.map_or(OWN_CLASS, ClassRow::title).to_string(),
            row.is_some_and(|row| row.name.is_empty()),
            entry.and_then(|entry| page.href(entry)),
        )
    });
    let name = entry(
        "Name",
        title,
        session.of(id, |row| row.name.clone()),
        session.change(id, |row, name| row.name = name),
    );
    // A class of the reader's own starts with its name.
    let mut fields = vec![if unnamed { name.first() } else { name }.view()];
    for field in Field::ALL {
        let choice = derive(move || {
            let choice =
                (session.classes).with(|classes| classes.row(id).and_then(|row| row.choice(field)));
            // No segment has this place.
            choice.unwrap_or(usize::MAX)
        });
        let note = derive(move || {
            let says = (session.classes)
                .with(|classes| classes.row(id).and_then(|row| row.table_says(field)));
            says.map_or_else(String::new, |says| format!("The class table says {says}"))
        });
        let choose = on(move |option| {
            session.classes.update(|classes| {
                if let Some(row) = classes.row_mut(id) {
                    row.choose(field, option);
                }
            });
        });
        let label = match field {
            Field::Attack => ui(field.label(), "Grundangriffsbonus"),
            Field::Save(index) => {
                let (en, de) = BONUS_NAMES[index + 1];
                ui(en, de)
            }
        };
        let options: Vec<_> = match field {
            Field::Attack => vec![
                ui("Full", "Voll"),
                ui("Three-quarter", "Drei Viertel"),
                ui("Half", "Halb"),
            ],
            Field::Save(_) => vec![ui("Good", "Gut"), ui("Poor", "Schlecht")],
        };
        fields.push(segments_noted(
            label,
            note,
            field != Field::Attack,
            &options,
            choice,
            choose,
        ));
    }
    let remove = move |opener| {
        let name = session.of(id, |row| row.shown_name().to_string());
        let message = format!("Removed {}", name.get_untracked());
        if session.sheet.get_untracked().is_some() {
            page.sheets.close(Close::Done);
        } else {
            page.sheets.keep_focus(opener);
        }
        session.below.set(None);
        session.act(message, |classes| classes.rows.retain(|row| row.id != id));
    };
    let actions = vec![
        href.map(|href| Row::link(ui("Open the class page", "Klassenseite öffnen"), href).view())
            .into_any(),
        when(
            session.of(id, ClassRow::differs_from_table),
            vec![
                Row::act(
                    ui("Back to the class table", "Zurück zur Klassentabelle"),
                    on(move |opener| {
                        page.sheets.keep_focus(opener);
                        session.change(id, |row, ()| row.follow_table()).run(());
                    }),
                )
                .view(),
            ],
        ),
        when(
            derive(move || session.read_of(id) == Some(true)),
            vec![
                Row::act(
                    ui("Read the class table again", "Klassentabelle erneut lesen"),
                    on(move |opener| {
                        page.sheets.keep_focus(opener);
                        session.read_again(id);
                    }),
                )
                .view(),
            ],
        ),
        Row::act(ui("Remove class", "Klasse entfernen"), on(remove)).view(),
    ];
    [fields, actions]
}

fn class_sheet(page: Page, id: u32) -> AnyView {
    let session = page.session;
    let [fields, actions] = form(page, id);
    // Another tab can remove the class.
    let is_there = session.of(id, |_| true);
    crate::views::util::effect(move || {
        if !is_there.get() && session.sheet.get_untracked() == Some(Open::Class(id)) {
            page.sheets.close(Close::Done);
        }
    });
    let body = view! { <div class="fractional-form">{rows(fields)}{rows(actions)}</div> };
    (page.sheets).frame(
        words(session.of(id, |row| row.shown_name().to_string())),
        words(session.of(id, |row| format!("Level {}", row.levels()))),
        vec![body.into_fresh()],
        page.sheets.done(),
    )
}
