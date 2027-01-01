//! What changes between the days of play: the classes with their slots, and the ways to the other
//! sheets. The first visit is the form of a class on the page.

use crate::ui_language::{UiLanguage, use_ui_language};
use crate::views::tool::{move_ui, ui, words};
use std::sync::Arc;

use super::forms::Form;
use super::*;
use crate::spellcasting::{ClassDraft, ClassProgression, parse_class_progression};
use crate::views::spells::picker_groups;

/// The rows below the levels.
pub(super) fn setup(page: Page) -> AnyView {
    let classes = page.of(|sheet| {
        sheet
            .classes
            .iter()
            .map(|class| class.id)
            .collect::<Vec<_>>()
    });
    let with_swaps = page.of(Worksheet::classes_with_replacements);
    let class_row = move |id| {
        let open = move |opener| open_class(page, id, opener);
        let value = page.of_class(id, CasterClass::summary_label);
        Row::open(ui("Class", "Klasse"), on(open))
            .value(value)
            .view()
    };
    let swaps_row = move |id| {
        let open = move |opener| swaps::open(page, id, opener);
        Row::open(ui("Spontaneous casting", "Spontanes Zaubern"), on(open))
            .note(page.class_label(id))
            .value(page.of(move |sheet| swaps::summary(sheet, id)))
            .view()
    };
    let has_book = page.of(|sheet| sheet.show_book() || !sheet.book.is_empty());
    let can_add = page.of(|sheet| sheet.classes.len() < MAX_CLASSES);
    let add = move |opener| {
        page.open_form(ClassForm::new(), opener);
    };
    let book = move |opener| keep::open_book(page, opener);
    let copies = move |opener| keep::open_copies(page, opener);
    view! {
        <section class="cast-setup" aria-labelledby="cast-setup">
            <h2 id="cast-setup">{words(ui("Setup", "Einrichtung"))}</h2>
            {rows(vec![
                keyed(classes, class_row),
                keyed(with_swaps, swaps_row),
                when(has_book, vec![Row::open(ui("Spellbook", "Zauberbuch"), on(book)).value(page.of(keep::book_size)).view()]),
                when(can_add, vec![Row::open(ui("Add a class", "Klasse hinzufügen"), on(add)).calls(true).view()]),
                Row::open(ui("Copy, import, reset", "Kopieren, importieren, zurücksetzen"), on(copies)).view(),
            ])}
        </section>
    }
    .into_fresh()
}

/// The form of a class. The state of its class table is there too, so that a form that Back put away
/// does not take what the table says a second time.
#[derive(Clone, Default)]
pub(super) struct ClassForm {
    open: bool,
    start: ClassDraft,
    draft: ClassDraft,
    table: Table,
    error: String,
}

/// The class table of a list.
#[derive(Clone, Default)]
pub(super) enum Table {
    #[default]
    Unread,
    Reading,
    Read(Option<Arc<ClassProgression>>),
}

impl Table {
    fn progression(&self) -> Option<&ClassProgression> {
        match self {
            Table::Read(table) => table.as_deref(),
            _ => None,
        }
    }
}

impl ClassForm {
    fn new() -> Self {
        Self {
            start: ClassDraft::new(),
            draft: ClassDraft::new(),
            ..Self::default()
        }
    }

    fn table(&self) -> Option<&ClassProgression> {
        self.table.progression()
    }

    fn is_new(&self) -> bool {
        self.draft.id.is_none()
    }
}

impl Form for ClassForm {
    fn state(page: Page) -> RwSignal<Self> {
        page.forms.class
    }

    fn view(page: Page) -> AnyView {
        class_form(page)
    }

    fn is_open(&self) -> bool {
        self.open
    }

    fn set_open(&mut self, open: bool) {
        self.open = open;
    }

    fn is_changed(&self) -> bool {
        if self.is_new() {
            !self.draft.list.is_empty() || !self.draft.name.is_empty()
        } else {
            self.draft != self.start
        }
    }

    fn name(&self) -> String {
        self.draft.shown_name().to_string()
    }

    fn stands(&self, sheet: Option<&Worksheet>) -> bool {
        // The form of the first visit is the page, which has no other.
        let Some(sheet) = sheet else { return false };
        let id = self.draft.id;
        id.is_none_or(|id| sheet.class(id).is_some())
    }

    fn is_like(&self, other: &Self) -> bool {
        self.draft.id == other.draft.id
    }
}

pub(super) fn open_class(page: Page, id: u32, opener: Opener) {
    let draft = page.session.with(|sheet| ClassDraft::of(sheet, id));
    if let Some(draft) = draft.flatten() {
        let form = ClassForm {
            start: draft.clone(),
            draft,
            ..ClassForm::default()
        };
        page.open_form(form, opener);
    }
}

impl Page {
    /// Look up the table by list, never by the name the reader gave the class.
    fn table(self, list: &str) -> Table {
        self.tables.with(|tables| {
            tables
                .iter()
                .find(|(name, _)| name == list)
                .map(|(_, table)| table.clone())
                .unwrap_or_default()
        })
    }

    pub(super) fn known(
        self,
        sheet: &Worksheet,
        class_id: u32,
        number: u8,
        language: UiLanguage,
    ) -> String {
        let Some(class) = sheet.class(class_id) else {
            return String::new();
        };
        sheet.known_line(
            class,
            number,
            self.table(&class.list).progression(),
            language,
        )
    }
}

/// Read each list once for both the form and the saved worksheet, including after import or Undo.
/// An old result stays with its list if the reader has already chosen another class.
pub(super) fn read_tables(page: Page) {
    let form = page.forms.class;
    effect(move || {
        if !page.has_read.get() {
            return;
        }
        let load = |list: &str| {
            let table = page.table(list);
            if !matches!(table, Table::Unread) {
                return table;
            }
            let class = page.lists.with_untracked(|lists| {
                crate::graph::find_list(lists.as_deref()?, list)?
                    .class
                    .clone()
            });
            let Some(class) = class else {
                return Table::Read(None);
            };
            let at = page.tables.with_untracked(Vec::len);
            page.tables
                .update(|tables| tables.push((list.into(), Table::Reading)));
            let library = page.library.get_value();
            spawn_local(async move {
                let entry = library.entry(&class).await.ok();
                let table = entry.and_then(|entry| parse_class_progression(&entry));
                page.tables
                    .try_update(|tables| tables[at].1 = Table::Read(table.map(Arc::new)));
            });
            Table::Reading
        };
        let unread =
            form.with(|form| matches!(form.table, Table::Unread).then(|| form.draft.list.clone()));
        if let Some(list) = unread
            && let Table::Read(table) = load(&list)
        {
            form.update(|form| {
                if let Some(table) = &table {
                    form.draft.take_defaults(table);
                }
                form.table = Table::Read(table);
            });
        }
        page.session.with(|sheet| {
            for class in &sheet.classes {
                if class.style == Style::Known && class.class_level.is_some() {
                    load(&class.list);
                }
            }
        });
    });
}

/// One value of the form.
fn of<V: PartialEq + Send + Sync + 'static>(page: Page, get: fn(&ClassForm) -> V) -> Signal<V> {
    let form = page.forms.class;
    memo(move || form.with(get)).into()
}

/// The way back of `of`. A change ends the error.
fn set<V: Send + Sync + 'static>(page: Page, set: fn(&mut ClassDraft, V)) -> Callback<V> {
    let form = page.forms.class;
    on(move |value| {
        form.update(|form| {
            set(&mut form.draft, value);
            form.error.clear();
        });
    })
}

/// The number of slots of each level, `5 / 4 / 3`, or why there are none.
fn slots_line(form: &ClassForm) -> String {
    let slots = form.draft.slots(&form.start, form.table());
    if slots.is_empty() {
        return "None".into();
    }
    let counts = slots.iter().map(|slot| slot.total().to_string());
    counts.collect::<Vec<_>>().join(" / ")
}

fn slots_note(form: &ClassForm) -> String {
    if matches!(form.table, Table::Unread) {
        return "Reading the class table…".into();
    }
    let slots = form.draft.slots(&form.start, form.table());
    match form.table() {
        _ if form.draft.by_hand.is_some() => "Counted by hand".into(),
        Some(table) if slots.is_empty() => table.no_slots(form.draft.level.max(1)),
        Some(_) if form.draft != form.start || form.is_new() => "From the class table".into(),
        _ if slots.is_empty() => "Count them yourself".into(),
        _ => String::new(),
    }
}

/// The rows that the first visit and the sheet of a class share.
fn fields(page: Page) -> Vec<AnyView> {
    let form = page.forms.class;
    let start = form.with_untracked(|form| form.start.clone());
    let is_new = start.id.is_none();
    let own_list = start.list.clone();
    let names = memo(move || {
        let mut names = vec![String::new()];
        page.lists.with(|lists| {
            if let Some(lists) = lists.as_deref() {
                let (common, other) = picker_groups(lists);
                names.extend(
                    common
                        .into_iter()
                        .chain(other)
                        .map(|class| class.name.clone()),
                );
            }
        });
        // The list of an old worksheet stays, also when the library has no such class.
        if !names
            .iter()
            .any(|name| name.eq_ignore_ascii_case(own_list.trim()))
        {
            names.push(own_list.clone());
        }
        names
    });
    let choose_class = move_ui("Choose", "Auswählen");
    let no_class = move_ui("No class", "Keine Klasse");
    let labels = derive(move || {
        let names = names.get().into_iter().map(|name| match name.as_str() {
            "" if is_new => choose_class().into(),
            "" => no_class().into(),
            _ => name,
        });
        names.enumerate().collect::<Vec<_>>()
    });
    let at = derive(move || {
        let list = form.with(|form| form.draft.list.trim().to_lowercase());
        let at = names.with(|names| names.iter().position(|name| name.to_lowercase() == list));
        at.unwrap_or_default()
    });
    let choose = move |index: usize| {
        let Some(list) = names.with_untracked(|names| names.get(index).cloned()) else {
            return;
        };
        form.update(|form| {
            form.draft.choose_list(list);
            form.table = Table::Unread;
            form.error.clear();
        });
    };
    let ability_score = move_ui("Ability score", "Attributswert");
    let score_name = derive(move || {
        let name = form.with(|form| form.table().and_then(|table| table.ability));
        name.unwrap_or_else(&ability_score).to_string()
    });
    let score = step(
        score_name,
        of(page, |form| i32::from(form.draft.score)),
        set(page, |draft, score: i32| draft.score = score as u8),
    );
    let individual = of(page, |form| form.draft.style == Style::Individual);
    let kinds = std::iter::once("None".to_string())
        .chain(SlotKind::SPECIALTIES.iter().map(|kind| kind.label().into()));
    let kinds: Vec<_> = kinds.enumerate().collect();
    let kind = of(page, |form| {
        let kind = form.draft.specialty;
        let at = SlotKind::SPECIALTIES
            .iter()
            .position(|one| Some(*one) == kind);
        at.map_or(0, |at| at + 1)
    });
    let set_kind = set(page, |draft, index: usize| {
        let kind = index.checked_sub(1);
        draft.choose_specialty(kind.and_then(|at| SlotKind::SPECIALTIES.get(at).copied()));
    });
    let by_hand = move |opener| {
        let sheet = Sheet::new(move || by_hand_sheet(page));
        page.sheets.open(sheet, opener);
    };
    let first = rows(vec![
        choice(ui("Class", "Klasse"), labels, at, on(choose)),
        step(
            ui("Level", "Stufe"),
            of(page, |form| i32::from(form.draft.level)),
            set(page, |draft, level: i32| draft.level = level as u8),
        )
        .count(if start.level == 0 && !is_new { 0 } else { 1 }, 20)
        .view(),
        score.count(0, 99).blank(10).view(),
        Row::open(
            ui("Slots for each level", "Zauberplätze pro Grad"),
            on(by_hand),
        )
        .note(of(page, slots_note))
        .value(of(page, slots_line))
        .view(),
    ]);
    let styles = Style::ALL.map(|style| {
        ui(
            style.label(),
            match style {
                Style::Individual => "Vorbereitet",
                Style::Known => "Spontan",
                Style::Hybrid => "Kombiniert",
            },
        )
    });
    let style = of(page, |form| {
        let style = Style::ALL
            .iter()
            .position(|style| *style == form.draft.style);
        style.unwrap_or_default()
    });
    let prepared = move_ui("A spell in each slot", "Ein Zauber pro Zauberplatz");
    let known = move_ui(
        "Every known spell, from the slots of its level",
        "Bekannte Zauber nutzen einen Platz des passenden Grades",
    );
    let hybrid = move_ui(
        "The prepared spells, from the slots of their level",
        "Vorbereitete Zauber nutzen einen Platz des passenden Grades",
    );
    let style_note = derive(move || {
        form.with(|form| match form.draft.style {
            Style::Individual => prepared(),
            Style::Known => known(),
            Style::Hybrid => hybrid(),
        })
        .to_owned()
    });
    let more = rows(vec![
        segments_noted(
            ui("Casting", "Zauberwirken"),
            style_note,
            false,
            &styles,
            style,
            set(page, |draft, index: usize| {
                draft.choose_style(Style::ALL.get(index).copied().unwrap_or_default());
            }),
        ),
        when(
            individual,
            vec![choice(
                ui(
                    "Domain, school or spirit slot",
                    "Platz für Domäne, Schule oder Geist",
                ),
                derive(move || kinds.clone()),
                kind,
                set_kind,
            )],
        ),
        Row::switch(
            ui("Cantrips", "Zaubertricks"),
            of(page, |form| form.draft.cantrips),
            set(page, |draft, on| draft.cantrips = on),
        )
        .view(),
        Row::switch(
            ui("Spellbook", "Zauberbuch"),
            of(page, |form| form.draft.book),
            set(page, ClassDraft::choose_book),
        )
        .view(),
        entry(
            "Name",
            ui("As the class", "Wie die Klasse"),
            of(page, |form| form.draft.name.clone()),
            set(page, |draft, name| draft.name = name),
        )
        .view(),
    ]);
    let more = if is_new {
        let note = of(page, |form| {
            let draft = &form.draft;
            let mut parts = vec![draft.style.label().to_string()];
            parts.extend(draft.specialty.map(|kind| format!("{} slot", kind.label())));
            parts.extend(draft.book.then(|| "spellbook".to_string()));
            parts.extend(draft.cantrips.then(|| "cantrips".to_string()));
            parts.join(", ")
        });
        fold(ui("More", "Mehr"), note, false, vec![more])
    } else {
        more
    };
    let language = use_ui_language();
    let error = move || {
        form.with(|form| {
            let message = form.error.as_str();
            if language.get() == UiLanguage::English {
                return message.to_owned();
            }
            match message {
                "The class table is still being read." => "Die Klassentabelle wird noch geladen.",
                "Give the class at least one spell slot." => {
                    "Gib der Klasse mindestens einen Zauberplatz."
                }
                "Keep at least one spell slot on the worksheet." => {
                    "Lass mindestens einen Zauberplatz auf dem Zauberbogen."
                }
                _ => message,
            }
            .to_owned()
        })
    };
    let error = view! {
        <p class="error" role="alert" hidden=move || form.with(|form| form.error.is_empty())>{error}</p>
    };
    vec![first, more, error.into_fresh()]
}

/// The worksheet with the class of the form, or nothing when the form says why not.
fn save(page: Page) -> Option<(Worksheet, String)> {
    let form = page.forms.class;
    if form.with_untracked(|form| matches!(form.table, Table::Unread)) {
        form.update(|form| form.error = "The class table is still being read.".into());
        return None;
    }
    let saved = form.with_untracked(|form| {
        let sheet = page.session.with(Worksheet::clone);
        let next = form.draft.save(&form.start, sheet.as_ref(), form.table());
        let name = form.draft.shown_name().to_string();
        next.map(|next| (next, name)).map_err(|error| {
            // The class table knows why it has no slots.
            let slots = form.draft.slots(&form.start, form.table());
            match form.table() {
                Some(table) if slots.is_empty() => table.no_slots(form.draft.level.max(1)),
                _ => error.into(),
            }
        })
    });
    match saved {
        Ok(saved) => Some(saved),
        Err(error) => {
            form.update(|form| form.error = error);
            None
        }
    }
}

fn class_form(page: Page) -> AnyView {
    let form = page.forms.class;
    let session = page.session;
    let id = form.with_untracked(|form| form.draft.id);
    let name = of(page, |form| form.draft.shown_name().to_string());
    let several = page.of(Worksheet::is_multiclass);
    let remove = move |_| {
        let Some(id) = id else { return };
        let message = format!("Removed {}", name.get_untracked());
        if session.act(message, Change::RemoveClass(id), None) {
            page.sheets.close_all(Close::Done);
        }
    };
    let actions = id.map(|_| {
        when(
            several,
            vec![rows(vec![
                Row::act(ui("Remove class", "Klasse entfernen"), on(remove)).view(),
            ])],
        )
    });
    let save = move |()| {
        let Some((next, name)) = save(page) else {
            return;
        };
        let done = if id.is_some() { "changed" } else { "added" };
        page.sheets.close(Close::Done);
        if session.with(|sheet| *sheet != next) == Some(true) {
            session.put(format!("{name} {done}"), Some(next), None);
        }
    };
    let mut body = vec![page.form_note()];
    body.extend(fields(page));
    body.push(actions.into_any());
    let title = if id.is_some() {
        words(name)
    } else {
        words(ui("Add a class", "Klasse hinzufügen"))
    };
    (page.sheets).form(title, words(of(page, slots_line)), body, on(save))
}

/// The slots of each level, for a class table that does not fit.
fn by_hand_sheet(page: Page) -> AnyView {
    let language = use_ui_language();
    let form = page.forms.class;
    let level = |level: u8| {
        let find = move |form: &ClassForm| {
            let slots = form.draft.slots(&form.start, form.table());
            slots.into_iter().find(|slot| slot.level == level)
        };
        let count = derive(move || {
            let slot = form.with(find);
            slot.map_or(0, |slot| i32::from(slot.base) + i32::from(slot.bonus))
        });
        let note = derive(move || {
            let Some(slot) = form.with(find) else {
                return String::new();
            };
            let language = language.get();
            let bonus = match (language, slot.bonus) {
                (_, 0) => String::new(),
                (UiLanguage::English, 1) => "1 bonus slot".into(),
                (UiLanguage::English, count) => format!("{count} bonus slots"),
                (UiLanguage::German, 1) => "1 Bonusplatz".into(),
                (UiLanguage::German, count) => format!("{count} Bonusplätze"),
            };
            let special = slot.specialty.map(|kind| match language {
                UiLanguage::English => format!("{} slot besides", kind.label()),
                UiLanguage::German => match kind {
                    SlotKind::Domain => "Zusätzlich ein Domänenplatz".into(),
                    SlotKind::School => "Zusätzlich ein Schulzauberplatz".into(),
                    SlotKind::Spirit => "Zusätzlich ein Geisterzauberplatz".into(),
                    SlotKind::Standard | SlotKind::Bonus => String::new(),
                },
            });
            dots([bonus, special.unwrap_or_default()])
        });
        let set = on(move |total: i32| {
            form.update(|form| {
                // Count from the slots on screen even while the class table is on its way.
                form.draft
                    .count(&form.start, form.table.progression(), level, total as u8);
                form.error.clear();
            });
        });
        let least = form.with_untracked(|form| form.draft.least(level));
        let name = derive(move || level_name_in(level, language.get()));
        let head = view! {
            <span class="tool-row-name"><span aria-hidden="true">{words(name)}</span><small>{words(note)}</small></span>
        };
        step(name, count, set)
            .count(least.into(), crate::spellcasting::MAX_COUNT.into())
            .head(head.into_any())
            .view()
    };
    let has_table = derive(move || form.with(|form| form.table().is_some()));
    let follow = move |opener| {
        page.sheets.keep_focus(opener);
        form.update(|form| {
            if let Table::Read(Some(table)) = &form.table {
                form.draft.follow_table(table);
            }
        });
    };
    let body = vec![
        rows((1..=9).map(level).collect()),
        when(
            has_table,
            vec![rows(vec![
                Row::act(ui("Take the slots of the class table", "Zauberplätze aus der Klassentabelle übernehmen"), on(follow)).view(),
            ])],
        ),
        view! { <p class="tool-note">{words(ui("A slot that holds a spell or is used stays.", "Belegte und verbrauchte Zauberplätze bleiben erhalten."))}</p> }
            .into_fresh(),
    ];
    (page.sheets).frame(
        words(ui("Slots for each level", "Zauberplätze pro Grad")),
        words(of(page, |form| {
            format!("{} {}", form.draft.shown_name(), form.draft.level.max(1))
        })),
        body,
        page.sheets.back(),
    )
}

/// The page without a worksheet: the form of the first class.
pub(super) fn first_visit(page: Page) -> AnyView {
    let form = page.forms.class;
    form.set(ClassForm::new());
    let session = page.session;
    let numbers = page_numbers(page);
    let create = move |event: leptos::ev::SubmitEvent| {
        event.prevent_default();
        if let Some((next, _)) = save(page) {
            page.sheets.focus_title();
            form.set(ClassForm::default());
            session.put("Worksheet created".into(), Some(next), None);
        }
    };
    let restore = move |_| {
        page.sheets.focus_title();
        form.set(ClassForm::default());
        session.restore_previous();
    };
    let previous = derive(move || session.backup().unwrap_or_default());
    let others = rows(vec![
        keep::import_row(page),
        when(
            derive(move || !previous.with(String::is_empty)),
            vec![
                Row::act(
                    ui(
                        "Restore the previous worksheet",
                        "Vorherigen Zauberbogen wiederherstellen",
                    ),
                    on(restore),
                )
                .note(previous)
                .view(),
            ],
        ),
    ]);
    view! {
        <div class="cast-aside">{numbers}</div>
        <div class="cast-main cast-first">
            <form novalidate on:submit=create>
                {fields(page)}
                <button type="submit" class="btn btn-primary">{words(ui("Create", "Erstellen"))}</button>
            </form>
            {others}
        </div>
    }
    .into_fresh()
}

/// The slots that the form of the first visit gives.
fn page_numbers(page: Page) -> AnyView {
    let language = use_ui_language();
    let form = page.forms.class;
    live(move || {
        let slots = form.with(|form| form.draft.slots(&form.start, form.table()));
        if slots.is_empty() {
            let hint = move_ui(
                "Choose a class to see its slots. They are saved on this device.",
                "Wähle eine Klasse, um ihre Zauberplätze zu sehen. Sie werden auf diesem Gerät gespeichert.",
            );
            return view! { <p class="tool-note">{hint}</p> }.into_any();
        }
        let count = slots.len();
        let cells = slots.into_iter().map(|slot| {
            view! { <div class="cast-cell"><small>{move || ordinal_in(slot.level, language.get())}</small><span><b>{slot.total()}</b></span></div> }
        });
        let cells: Vec<_> = cells.collect();
        view! {
            <section class="cast-numbers" aria-label=move_ui("Slots for each level", "Zauberplätze pro Grad") data-classes="1"
                data-many=(count > 4).then_some("") style:--levels=count.to_string()
                style:--half=count.div_ceil(2).to_string()>
                <div class="cast-line">{cells}</div>
            </section>
        }
        .into_any()
    })
}
