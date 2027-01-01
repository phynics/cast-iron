//! The list that a reader picks spells from: for the slots of a level one after the other, for the
//! spells that a class knows, for a spellbook, or for one spell.

use crate::ui_language::{UiLanguage, use_ui_language};
use crate::views::tool::{move_ui, ui};
use std::collections::BTreeSet;
use std::sync::Arc;

use cast_iron_search::normalize;

use super::lists::{Scope, Shelf, options};
use super::*;
use crate::spell_row;

/// The spells that a list shows at first, and that `Show more` adds.
const PAGE_SIZE: usize = 40;

/// What a press on a spell does.
#[derive(Clone)]
pub(super) enum Purpose {
    /// Fills the slot, and goes on to the next open one of its level.
    Slot(RwSignal<Target>),
    /// Adds the spell to those that the class knows or prepares at a level, or takes it away.
    Known { class_id: u32, number: u8 },
    /// Records the spell, or takes it out of the book.
    Book,
    /// Takes one spell of a class.
    One { class_id: u32, take: Take },
}

type Take = Arc<dyn Fn(EntryId) + Send + Sync>;

impl Purpose {
    fn level(&self) -> Option<u8> {
        match self {
            Self::Slot(slot) => Some(slot.get().number),
            Self::Known { number, .. } => Some(*number),
            Self::Book | Self::One { .. } => None,
        }
    }

    /// The class whose list comes first. The spellbook belongs to the class that writes one.
    fn class<'a>(&self, sheet: &'a Worksheet) -> Option<&'a CasterClass> {
        match self {
            Self::Slot(slot) => sheet.class(slot.get().class_id),
            Self::Known { class_id, .. } | Self::One { class_id, .. } => sheet.class(*class_id),
            Self::Book => sheet.classes.iter().find(|class| class.show_book),
        }
    }

    /// The scope that the list opens with.
    fn scope(&self, sheet: &Worksheet) -> Scope {
        let is_special = match self {
            Self::Slot(slot) => {
                let slot = slot.get();
                let row = sheet.row(slot.number, slot.key);
                // A domain, a school or a spirit adds spells that the class list does not have.
                row.is_some_and(|row| {
                    row.notes.kind.is_specialty() && row.notes.kind != SlotKind::School
                })
            }
            _ => false,
        };
        let Some(class) = self.class(sheet).filter(|_| !is_special) else {
            return if self.level().is_some() {
                Scope::Level
            } else {
                Scope::All
            };
        };
        let from_book = class.show_book && !sheet.book.is_empty();
        if from_book && matches!(self, Self::Slot(_) | Self::Known { .. }) {
            Scope::Book
        } else if class.list.trim().is_empty() {
            if self.level().is_some() {
                Scope::Level
            } else {
                Scope::All
            }
        } else {
            Scope::Class(class.list.trim().into())
        }
    }
}

/// What the list and its rows share.
#[derive(Clone, Copy)]
struct Picker {
    page: Page,
    purpose: StoredValue<Purpose>,
    query: RwSignal<String>,
    /// The scope that the reader chose, in the place of the first one.
    chosen: RwSignal<Option<Scope>>,
    limit: RwSignal<usize>,
    /// The canonical ids of the spells that a press takes away again.
    taken: Memo<BTreeSet<EntryId>>,
}

pub(super) fn open(page: Page, purpose: Purpose, opener: Opener) {
    page.sheets
        .open(Sheet::new(move || sheet(page, purpose.clone())), opener);
}

fn sheet(page: Page, purpose: Purpose) -> AnyView {
    let session = page.session;
    if let Purpose::Slot(slot) = &purpose {
        let slot = *slot;
        page.picking.set(true);
        on_cleanup(move || {
            page.picking.try_set(false);
        });
        // Another tab can take the slot away.
        let is_there = page.of(move |sheet| {
            let slot = slot.get();
            sheet.row(slot.number, slot.key).is_some()
        });
        page.sheets.needs(is_there);
    }
    if let Purpose::Known { class_id, .. } | Purpose::One { class_id, .. } = purpose {
        page.sheets
            .needs(page.of(move |sheet| sheet.class(class_id).is_some()));
    }
    let purpose = StoredValue::new(purpose);
    let taken = memo(move || {
        let ids = session.with(|sheet| match purpose.get_value() {
            Purpose::Slot(slot) => {
                let slot = slot.get();
                page.spell_in(sheet, slot).into_iter().collect()
            }
            Purpose::Known { class_id, number } => sheet
                .rows_of(class_id, number)
                .filter_map(|row| row.spell.clone())
                .collect(),
            Purpose::Book => sheet.book.clone(),
            Purpose::One { .. } => Vec::new(),
        });
        let ids = ids.unwrap_or_default();
        cast_iron_sort::set_of(ids.iter().map(|id| page.canonical(id)))
    });
    let picker = Picker {
        page,
        purpose,
        query: RwSignal::new(String::new()),
        chosen: RwSignal::new(None),
        limit: RwSignal::new(PAGE_SIZE),
        taken,
    };
    page.sheets.frame(
        words(picker.title()),
        view! { <span role="status">{words(picker.result())}</span> }.into_any(),
        picker.body(),
        picker.foot(),
    )
}

impl Picker {
    fn title(self) -> Signal<String> {
        let page = self.page;
        let language = use_ui_language();
        let record = move_ui("Record spells", "Zauber eintragen");
        let choose = move_ui("Choose a spell", "Zauber auswählen");
        page.of(move |sheet| match self.purpose.get_value() {
            Purpose::Book => record().into(),
            Purpose::One { .. } => choose().into(),
            purpose => {
                let class = purpose.class(sheet).filter(|_| sheet.is_multiclass());
                let class = class.map(|class| class.name.clone()).unwrap_or_default();
                dots([
                    level_name_in(purpose.level().unwrap_or_default(), language.get()),
                    class,
                ])
            }
        })
    }

    fn result(self) -> Signal<String> {
        let language = use_ui_language();
        self.page.of(move |sheet| match self.purpose.get_value() {
            Purpose::Slot(slot) => {
                let slot = slot.get();
                let name = sheet.slot_name(slot.number, slot.key, language.get());
                let slots = sheet.slots(slot.class_id, slot.number).unwrap_or_default();
                match sheet.row(slot.number, slot.key) {
                    Some(row) if !row.notes.kind.is_specialty() => {
                        let of = language.get().text("of", "von");
                        format!("{name} {of} {}", slots.total)
                    }
                    _ => name,
                }
            }
            Purpose::One { .. } => String::new(),
            purpose => {
                if let Purpose::Known { class_id, number } = purpose {
                    let known = self.page.known(sheet, class_id, number, language.get());
                    if !known.is_empty() {
                        return known;
                    }
                }
                let count = self.taken.with(BTreeSet::len);
                match language.get() {
                    UiLanguage::English => crate::fmt::pluralize(count, "spell", "spells"),
                    UiLanguage::German => format!("{count} Zauber"),
                }
            }
        })
    }

    fn scope(self) -> Memo<Scope> {
        memo(move || {
            let chosen = self.chosen.get();
            let first = || {
                let purpose = self.purpose.get_value();
                (self.page.session).with(|sheet| purpose.scope(sheet))
            };
            chosen.or_else(first).unwrap_or(Scope::All)
        })
    }

    fn body(self) -> Vec<AnyView> {
        let page = self.page;
        let has_book = page.of(|sheet| sheet.classes.iter().any(|class| class.show_book));
        let is_book = self
            .purpose
            .with_value(|purpose| matches!(purpose, Purpose::Book));
        let level = memo(move || self.purpose.get_value().level());
        let language = use_ui_language();
        let choices = memo(move || {
            let book = has_book.get() && !is_book;
            page.lists
                .with(|lists| options(lists.as_deref(), book, level.get(), language.get()))
        });
        let scope = self.scope();
        let at = derive(move || {
            let scope = scope.get();
            let at = choices.with(|choices| choices.iter().position(|choice| choice.0 == scope));
            at.unwrap_or(usize::MAX)
        });
        let labels = derive(move || {
            let labels = choices.get().into_iter().map(|choice| choice.1);
            labels.enumerate().collect::<Vec<_>>()
        });
        let choose = move |index: usize| {
            let scope = choices.with_untracked(|choices| choices.get(index).cloned());
            self.chosen.set(scope.map(|scope| scope.0));
            self.limit.set(PAGE_SIZE);
        };
        let shelf = memo(move || self.shelf(scope, level));
        let found = memo(move || {
            let needle = self.query.with(|query| normalize(query));
            shelf.with(|spells| {
                let found = spells.iter().filter(|spell| spell.folded.contains(&needle));
                found.map(|spell| spell.id.clone()).collect::<Vec<_>>()
            })
        });
        let language = use_ui_language();
        let status = move || {
            let language = language.get();
            if !page.has_read.get() {
                return language
                    .text("Loading the spell lists…", "Zauberlisten werden geladen …")
                    .into();
            }
            match (language, found.with(Vec::len)) {
                (language, 0) => language.text("No matching spells. Try another name or list.", "Keine passenden Zauber. Probiere einen anderen Namen oder eine andere Liste.").into(),
                (UiLanguage::German, count) => format!("{count} Zauber"),
                (UiLanguage::English, count) => crate::fmt::pluralize(count, "spell", "spells"),
            }
        };
        let find = move |event| {
            self.query.set(event_target_value(&event));
            self.limit.set(PAGE_SIZE);
        };
        let shown = derive(move || {
            let limit = self.limit.get();
            found.with(|found| found.iter().take(limit).cloned().collect::<Vec<_>>())
        });
        let more = derive(move || found.with(Vec::len) > self.limit.get());
        let show_more = move |_| self.limit.update(|limit| *limit += PAGE_SIZE);
        vec![
            view! {
                <input type="search" class="tool-find" aria-label=move_ui("Find a spell", "Zauber suchen") placeholder=move_ui("Find a spell", "Zauber suchen")
                    autocomplete="off" prop:value=move || self.query.get() on:input=find />
            }
            .into_fresh(),
            rows(vec![choice(ui("List", "Liste"), labels, at, on(choose))]),
            view! { <p class="tool-note" class:sr-only=move || found.with(|found| !found.is_empty()) role="status">{status}</p> }
                .into_fresh(),
            view! {
                <div class="tool-rows">
                    <For each=move || shown.get() key=|id| id.clone() children=move |id| self.row(id, scope) />
                </div>
            }
            .into_fresh(),
            when(more, vec![button("btn", ui("Show more spells", "Mehr Zauber anzeigen"), on(show_more))]),
        ]
    }

    fn shelf(self, scope: Memo<Scope>, level: Memo<Option<u8>>) -> Vec<lists::Candidate> {
        let page = self.page;
        if !page.has_read.get() {
            return Vec::new();
        }
        page.library
            .with_value(|library| library.selection_revision().track());
        let (class, book) = page
            .session
            .with(|sheet| {
                let class = self.purpose.get_value();
                let class = class.class(sheet).map(|class| class.list.clone());
                let book = sheet.book.iter().map(|id| page.canonical(id));
                (class.unwrap_or_default(), cast_iron_sort::set_of(book))
            })
            .unwrap_or_default();
        page.lists.with(|lists| {
            let shelf = Shelf {
                lists: lists.as_deref(),
                class: &class,
                level: level.get(),
                book: &book,
            };
            page.library.with_value(|library| {
                let every = || {
                    let spells = library.entries_of_kind(EntryKind::Spell);
                    spells
                        .map(|stub| (stub.id.clone(), stub.title.clone()))
                        .collect()
                };
                scope.with(|scope| shelf.spells(scope, |id| library.is_entry_active(id), every))
            })
        })
    }

    fn row(self, id: EntryId, scope: Memo<Scope>) -> AnyView {
        let page = self.page;
        let title = page.title(&id);
        let note = self.note(&id, scope);
        let effect = self
            .page
            .lists
            .with_untracked(|lists| spell_row::effect(lists.as_deref()?, id.as_str()));
        let description = effect.as_ref().map(|_| format!("pick-{id}"));
        let effect = effect.map(|text| {
            view! {
                <small id=description.clone() aria-hidden="true">{text}</small>
            }
        });
        let is_one = (self.purpose).with_value(|purpose| matches!(purpose, Purpose::One { .. }));
        let is_on = {
            let id = id.clone();
            derive(move || self.taken.with(|taken| taken.contains(&id)))
        };
        let language = use_ui_language();
        let spell_title = title.clone();
        let label = move || match language.get() {
            UiLanguage::English => format!("Rules of {spell_title}"),
            UiLanguage::German => format!("Regeln zu {spell_title}"),
        };
        let spell = StoredValue::new(id);
        let press = move |_| {
            self.press(spell.get_value());
        };
        let read = move |event: web_sys::MouseEvent| self.read(spell.get_value(), pressed(&event));
        view! {
            <div class="tool-row cast-pick">
                <button type="button" class="tool-row-name" aria-describedby=description aria-pressed=move || (!is_one).then(|| is_on.get().to_string()) on:click=press>
                    <span>{title}</span><small>{words(note)}</small>
                    {effect}
                    {icons::check()}
                </button>
                <button type="button" class="cast-pick-rules" aria-label=label on:click=read>{icons::chevron_right("tool-row-chevron")}</button>
            </div>
        }
        .into_fresh()
    }

    /// `Evoc. · Reflex save, half`, with the level where the list has several.
    fn note(self, id: &EntryId, scope: Memo<Scope>) -> Signal<String> {
        let page = self.page;
        let id = id.clone();
        let note = move || {
            page.lists.with(|lists| {
                let Some(lists) = lists.as_deref() else {
                    return String::new();
                };
                let level = self.level_in(lists, &id, scope.get());
                let level = level.map(|level| match level {
                    0 => "Cantrip".into(),
                    _ => ordinal(level),
                });
                let detail = spell_row::detail(lists, id.as_str());
                let school = detail.map(|detail| crate::spell_row::school_short(&detail.school));
                let save =
                    detail.map(|detail| crate::spell_row::saving_throw(&detail.saving_throw));
                let save = save.filter(|save| save != "No save");
                dots([
                    level.unwrap_or_default(),
                    school.unwrap_or_default().to_string(),
                    save.unwrap_or_default(),
                ])
            })
        };
        memo(note).into()
    }

    /// The level of a spell, where the spells of the list do not all have the same.
    fn level_in(self, lists: &SpellLists, id: &EntryId, scope: Scope) -> Option<u8> {
        let purpose = self.purpose.get_value();
        let of_scope = match scope {
            Scope::Class(_) | Scope::Level | Scope::Book if purpose.level().is_some() => {
                return None;
            }
            Scope::Class(name) | Scope::Lower(name) => Some(name),
            _ => None,
        };
        let classes = (self.page.session).with(|sheet| {
            let classes = purpose.class(sheet).into_iter().chain(&sheet.classes);
            classes.map(|class| class.list.clone()).collect::<Vec<_>>()
        });
        let classes = of_scope.into_iter().chain(classes.unwrap_or_default());
        let classes: Vec<String> = classes.collect();
        lists::spell_level(lists, id, classes.iter().map(String::as_str))
    }

    /// Shows the rules of a spell over the list, with the same choice.
    fn read(self, id: EntryId, opener: Opener) {
        let page = self.page;
        let sheet = move || {
            let spell = id.clone();
            let rules = spell::rules(page, id.clone());
            let label = {
                let id = id.clone();
                let language = use_ui_language();
                derive(move || {
                    let (english, german) = match self.purpose.get_value() {
                        Purpose::Slot(_) | Purpose::One { .. } => ("Choose", "Auswählen"),
                        _ if self.taken.with(|taken| taken.contains(&id)) => {
                            ("Remove", "Entfernen")
                        }
                        Purpose::Book => ("Record", "Eintragen"),
                        Purpose::Known { .. } => ("Add", "Hinzufügen"),
                    };
                    language.get().text(english, german).to_owned()
                })
            };
            let choose = move |_| {
                page.sheets.close(Close::Done);
                self.press(spell.clone());
            };
            let foot = vec![
                button(
                    "btn",
                    ui("Back", "Zurück"),
                    on(move |_| page.sheets.close(Close::Done)),
                ),
                button("btn btn-primary tool-sheet-end", label, on(choose)),
            ];
            let title = page.title(&id);
            (page.sheets).frame(words(title), ().into_any(), vec![rules], foot)
        };
        page.sheets.open(Sheet::new(sheet), opener);
    }

    fn press(self, id: EntryId) {
        let page = self.page;
        let session = page.session;
        let title = untrack(|| page.title(&id));
        match self.purpose.get_value() {
            Purpose::One { take, .. } => {
                page.sheets.close(Close::Done);
                take(id);
            }
            Purpose::Slot(slot) => self.fill(slot, id, title),
            Purpose::Known { class_id, number } => {
                let key = session.with(|sheet| {
                    let row = sheet.rows_of(class_id, number).find(|row| {
                        let spell = row.spell.as_ref();
                        spell.is_some_and(|spell| untrack(|| page.canonical(spell)) == id)
                    });
                    row.map(|row| row.key)
                });
                match key.flatten() {
                    Some(key) => {
                        let remove = Change::Remove(number, key);
                        session.act(format!("Removed {title}"), remove, None);
                    }
                    None => {
                        session.change(Change::AddRow {
                            class_id,
                            number,
                            spell: Some(id),
                            kind: SlotKind::Standard,
                        });
                    }
                }
            }
            Purpose::Book => {
                let saved = session.with(|sheet| {
                    let same = |spell: &&EntryId| untrack(|| page.canonical(spell)) == id;
                    sheet.book.iter().find(same).cloned()
                });
                if let Some(saved) = saved.flatten() {
                    session.act(format!("Removed {title}"), Change::Forget(saved), None);
                } else {
                    session.change(Change::Record(id));
                }
            }
        }
    }

    /// Prepares the spell and goes on. A slot that had a spell is one that the reader wanted to
    /// change, so the list closes after it.
    fn fill(self, slot: RwSignal<Target>, id: EntryId, title: String) {
        let page = self.page;
        let session = page.session;
        let target = slot.get_untracked();
        let Target {
            class_id,
            number,
            key,
            ..
        } = target;
        let language = use_ui_language().get_untracked();
        let (name, was_open) = session
            .with(|sheet| {
                let open = sheet.row(number, key).is_some_and(|row| row.is_open());
                (sheet.slot_name(number, key, language), open)
            })
            .unwrap_or_default();
        let message = format!("{name}: {title}");
        if !session.act(message, Change::Assign(number, key, id), Some(target)) {
            return;
        }
        let next = session.with(|sheet| sheet.next_open(class_id, number, key, true));
        match next.flatten().filter(|_| was_open) {
            Some(next) => self.go_on(slot, next),
            None => page.sheets.close(Close::Done),
        }
    }

    /// Goes to another slot of the level. A search for the last spell is over then.
    fn go_on(self, slot: RwSignal<Target>, key: u32) {
        let scope = |slot| {
            let purpose = Purpose::Slot(slot);
            untrack(|| (self.page.session).with(|sheet| purpose.scope(sheet)))
        };
        let before = scope(slot);
        slot.update(|slot| slot.key = key);
        if before != scope(slot) {
            self.chosen.set(None);
        }
        if self.query.with_untracked(|query| !query.is_empty()) {
            self.query.set(String::new());
            focus_field(".tool-sheet:not([hidden]) .tool-find");
        }
    }

    fn foot(self) -> Vec<AnyView> {
        let page = self.page;
        let close = on(move |_| page.sheets.close(Close::Done));
        let Purpose::Slot(slot) = self.purpose.get_value() else {
            return match self.purpose.get_value() {
                Purpose::One { .. } => vec![button("btn", ui("Cancel", "Abbrechen"), close)],
                _ => page.sheets.done(),
            };
        };
        // For a spell that the reader prepares later in the day.
        let leave = move |_| {
            let target = slot.get_untracked();
            let Target {
                class_id,
                number,
                key,
                ..
            } = target;
            let is_open = page
                .session
                .with(|sheet| sheet.row(number, key).is_some_and(|row| row.is_open()));
            if is_open == Some(false) {
                let message = "Slot left open";
                let leave = Change::LeaveOpen(number, key);
                if page.session.act(message, leave, Some(target)) {
                    page.sheets.close(Close::Done);
                }
                return;
            }
            let next = (page.session).with(|sheet| sheet.next_open(class_id, number, key, false));
            match next.flatten() {
                Some(next) => self.go_on(slot, next),
                None => page.sheets.close(Close::Done),
            }
        };
        vec![
            button("btn", ui("Leave open", "Freilassen"), on(leave)),
            button("btn tool-sheet-end", ui("Done", "Fertig"), close),
        ]
    }
}
