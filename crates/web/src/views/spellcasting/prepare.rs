//! What a level holds: its slots or spells, and the form of one of them.

use super::forms::Form;
use super::picker::{self, Purpose};
use super::*;
use crate::spellcasting::SlotNotes;
use crate::ui_language::{UiLanguage, use_ui_language};
use crate::views::tool::{ui, words};

impl Page {
    pub(super) fn row_keys(self, class_id: u32, number: u8) -> Signal<Vec<u32>> {
        self.of(move |sheet| sheet.rows_of(class_id, number).map(|row| row.key).collect())
    }

    /// Goes back to a slot in the list of spells that is open, after its spell was taken back.
    pub(super) fn pick_slot(self, slot: Target) {
        if self.picking.get_untracked() {
            self.slot.set(slot);
        }
    }
}

/// Opens the list of spells for a slot.
pub(super) fn pick_for(page: Page, target: Target, opener: Opener) {
    page.slot.set(target);
    picker::open(page, Purpose::Slot(page.slot), opener);
}

/// Opens what a class has at a level.
pub(super) fn open_level(page: Page, class_id: u32, number: u8, opener: Opener) {
    let sheet = Sheet::new(move || level_sheet(page, class_id, number));
    page.sheets.open(sheet, opener);
}

fn level_sheet(page: Page, class_id: u32, number: u8) -> AnyView {
    page.sheets
        .needs(page.of(move |sheet| sheet.class(class_id).is_some()));
    let own_slots = page.of(move |sheet| sheet.class_is_individual(class_id, number));
    let keys = page.row_keys(class_id, number);
    let label = page.class_label(class_id);
    let language = use_ui_language();
    let title = derive(move || dots([level_name_in(number, language.get()), label.get()]));
    let result = page.of(move |sheet| match sheet.slots(class_id, number) {
        Some(found) => slots(found.total),
        None => String::new(),
    });
    let row = move |key| {
        let target = Target {
            class_id,
            number,
            key,
            replaces: false,
        };
        slot_row(page, target)
    };
    let add_slot = move |_| {
        page.session.change(Change::AddRow {
            class_id,
            number,
            spell: None,
            kind: SlotKind::Standard,
        });
    };
    let how_many = when(
        derive(move || !own_slots.get() && number > 0),
        vec![
            Row::open(
                ui("Slots", "Zauberplätze"),
                on(move |opener| setup::open_class(page, class_id, opener)),
            )
            .value(result)
            .view(),
        ],
    );
    let body = vec![rows(vec![
        keyed(keys, row),
        when(
            own_slots,
            vec![Row::act(ui("Add a slot", "Zauberplatz hinzufügen"), on(add_slot)).view()],
        ),
        when(
            derive(move || !own_slots.get()),
            vec![choose(page, class_id, number)],
        ),
        how_many,
    ])];
    let summary = page.of(move |sheet| {
        let known = page.known(sheet, class_id, number, language.get());
        if known.is_empty() {
            result.get()
        } else {
            known
        }
    });
    (page.sheets).frame(words(title), words(summary), body, page.sheets.done())
}

pub(super) fn choose(page: Page, class_id: u32, number: u8) -> AnyView {
    let add_spells = move |opener| {
        picker::open(page, Purpose::Known { class_id, number }, opener);
    };
    let spells = if number == 0 {
        ui("Choose cantrips", "Zaubertricks auswählen")
    } else {
        ui("Choose spells", "Zauber auswählen")
    };
    Row::open(spells, on(add_spells)).calls(true).view()
}

/// A slot, which opens the list of spells, and its form behind `Edit`. A known spell opens the form
/// alone, as another spell stands in a row of its own.
fn slot_row(page: Page, target: Target) -> AnyView {
    let Target { number, key, .. } = target;
    let own_slot = page.of(move |sheet| sheet.class_is_individual(target.class_id, number));
    let language = use_ui_language();
    let name = page.of(move |sheet| sheet.slot_name(number, key, language.get()));
    let spell = page.title_of(target);
    let note = page.of(move |sheet| {
        let language = language.get();
        let row = sheet.row(number, key);
        row.map(|row| {
            // Of a domain slot it goes without saying, so the other case is said.
            let kept = match (row.notes.kind, row.notes.nonconvertible) {
                _ if row.is_extra(sheet) => language.text("Extra spell", "Zusätzlicher Zauber"),
                (SlotKind::Domain, false) => {
                    language.text("Can be given up", "Kann aufgegeben werden")
                }
                (SlotKind::Domain, true) | (_, false) => "",
                _ => language.text("Cannot be given up", "Kann nicht aufgegeben werden"),
            };
            let used = if row.spent {
                language.text("Used", "Verbraucht")
            } else {
                ""
            };
            dots([row.notes.label.clone(), kept.into(), used.into()])
        })
        .unwrap_or_default()
    });
    let is_open = page.of(move |sheet| sheet.row(number, key).is_some_and(|row| row.is_open()));
    let edit = move |event: web_sys::MouseEvent| {
        let form = page
            .session
            .with(|sheet| SlotForm::of(sheet, target, language.get_untracked()));
        if let Some(form) = form.flatten() {
            page.open_form(form, pressed(&event));
        }
    };
    let press = move |event: web_sys::MouseEvent| {
        if own_slot.get_untracked() {
            pick_for(page, target, pressed(&event));
        } else {
            edit(event);
        }
    };
    let title = move || {
        if own_slot.get() {
            name.get()
        } else {
            spell.get()
        }
    };
    let value = move || match (own_slot.get(), is_open.get()) {
        (false, _) => String::new(),
        (_, true) => language.get().text("Open", "Frei").into(),
        _ => spell.get(),
    };
    view! {
        <div class="tool-row cast-slot">
            <button type="button" on:click=press>
                <span class="tool-row-name">{title}<small>{words(note)}</small></span>
                <span class="tool-row-value" data-open=move || is_open.get().then_some("")>{value}</span>
            </button>
            <button type="button" class="cast-slot-edit" aria-label=move || match language.get() {
                UiLanguage::English => format!("Edit {}", title()),
                UiLanguage::German => format!("{} bearbeiten", title()),
            } on:click=edit>{words(ui("Edit", "Bearbeiten"))}</button>
        </div>
    }
    .into_fresh()
}

/// The form of a slot or a known spell.
#[derive(Clone, Default)]
pub(super) struct SlotForm {
    open: bool,
    target: Target,
    title: String,
    start: SlotNotes,
    notes: SlotNotes,
    /// The class that the row moves to. Only a cantrip can.
    class_id: u32,
}

impl SlotForm {
    fn of(sheet: &Worksheet, target: Target, language: UiLanguage) -> Option<Self> {
        let row = sheet.row(target.number, target.key)?;
        Some(Self {
            open: false,
            target,
            title: sheet.slot_name(target.number, target.key, language),
            start: row.notes.clone(),
            notes: row.notes.clone(),
            class_id: row.class_id,
        })
    }

    fn change(self) -> Change {
        let Target { number, key, .. } = self.target;
        let moved = number == 0 && self.class_id != self.target.class_id;
        Change::Notes {
            number,
            key,
            notes: self.notes,
            class_id: moved.then_some(self.class_id),
        }
    }
}

impl Form for SlotForm {
    fn state(page: Page) -> RwSignal<Self> {
        page.forms.slot
    }

    fn view(page: Page) -> AnyView {
        slot_form(page)
    }

    fn is_open(&self) -> bool {
        self.open
    }

    fn set_open(&mut self, open: bool) {
        self.open = open;
    }

    fn is_changed(&self) -> bool {
        self.notes != self.start || self.class_id != self.target.class_id
    }

    fn name(&self) -> String {
        self.title.clone()
    }

    fn stands(&self, sheet: Option<&Worksheet>) -> bool {
        sheet.is_some_and(|sheet| sheet.row(self.target.number, self.target.key).is_some())
    }

    fn is_like(&self, other: &Self) -> bool {
        self.target == other.target
    }
}

fn slot_form(page: Page) -> AnyView {
    let form = page.forms.slot;
    let session = page.session;
    let SlotForm { target, .. } = form.get_untracked();
    let Target {
        class_id,
        number,
        key,
        ..
    } = target;
    let style =
        untrack(|| session.with(|sheet| sheet.class(class_id).map(|class| class.style))).flatten();
    let own_slot = number > 0 && style == Some(Style::Individual);
    let spell = page.title_of(target);
    let language = use_ui_language();
    let title = if own_slot {
        words(page.of(move |sheet| sheet.slot_name(number, key, language.get())))
    } else {
        words(spell)
    };
    let note = entry(
        ui("Note", "Notiz"),
        ui("None", "Keine"),
        read(form, |form| form.notes.label.clone()),
        write(form, |form, label| form.notes.label = label),
    );
    let mut fields = Vec::new();
    if own_slot {
        let language = use_ui_language();
        let kinds = derive(move || {
            let language = language.get();
            SlotKind::ALL
                .into_iter()
                .enumerate()
                .map(|(index, kind)| {
                    let german = match kind {
                        SlotKind::Standard => "Standard",
                        SlotKind::Bonus => "Bonus",
                        SlotKind::Domain => "Domäne",
                        SlotKind::School => "Schule",
                        SlotKind::Spirit => "Geist",
                    };
                    (index, language.text(kind.label(), german).to_owned())
                })
                .collect::<Vec<_>>()
        });
        let kind = read(form, |form| {
            let kind = SlotKind::ALL
                .iter()
                .position(|kind| *kind == form.notes.kind);
            kind.unwrap_or_default()
        });
        let set = write(form, |form: &mut SlotForm, index: usize| {
            let kind = SlotKind::ALL.get(index).copied();
            form.notes.set_kind(kind.unwrap_or_default());
        });
        fields.push(choice(ui("Kind", "Art"), kinds, kind, set));
    } else if style == Some(Style::Known) {
        fields.push(
            Row::switch(
                ui("Extra spell", "Zusätzlicher Zauber"),
                read(form, |form| form.notes.kind == SlotKind::Bonus),
                write(form, |form, extra| {
                    form.notes.kind = if extra {
                        SlotKind::Bonus
                    } else {
                        SlotKind::Standard
                    }
                }),
            )
            .note(ui(
                "Outside the class limit, like a bloodline spell",
                "Außerhalb der Klassengrenze, etwa ein Blutlinienzauber",
            ))
            .view(),
        );
    }
    fields.push(note.view());
    if own_slot {
        fields.push(
            Row::switch(
                ui("Can be given up", "Kann aufgegeben werden"),
                read(form, |form| !form.notes.nonconvertible),
                write(form, |form, can| form.notes.nonconvertible = !can),
            )
            .note(ui(
                "For a cure, a summons or a preferred spell",
                "Für einen Heilzauber, eine Herbeizauberung oder einen bevorzugten Zauber",
            ))
            .view(),
        );
    }
    if number == 0 {
        fields.push(when(
            page.of(Worksheet::is_multiclass),
            vec![class_choice(
                page,
                read(form, |form| form.class_id),
                write(form, |form, id| form.class_id = id),
            )],
        ));
    }
    let spent = page.of(move |sheet| sheet.row(number, key).is_some_and(|row| row.spent));
    let filled = page.of(move |sheet| {
        sheet
            .row(number, key)
            .is_some_and(|row| row.spell.is_some())
    });
    let finish = move || page.sheets.close(Close::Done);
    let leave = move |_| {
        let message = format!("{} left open", spell.get_untracked());
        if session.act(message, Change::LeaveOpen(number, key), None) {
            finish();
        }
    };
    let remove = move |_| {
        let message = if filled.get_untracked() {
            format!("Removed {}", spell.get_untracked())
        } else {
            "Removed the slot".into()
        };
        if session.act(message, Change::Remove(number, key), None) {
            finish();
        }
    };
    let actions = vec![
        when(
            derive(move || own_slot && !spent.get() && filled.get()),
            vec![Row::act(ui("Leave open", "Freilassen"), on(leave)).view()],
        ),
        when(
            derive(move || !spent.get()),
            vec![
                Row::act(
                    if own_slot {
                        ui("Remove slot", "Zauberplatz entfernen")
                    } else {
                        ui("Remove spell", "Zauber entfernen")
                    },
                    on(remove),
                )
                .view(),
            ],
        ),
        when(
            spent,
            vec![unusable(
                ui("Remove slot", "Zauberplatz entfernen"),
                ui(
                    "Restore the slot first",
                    "Stelle zuerst den Zauberplatz wieder her.",
                ),
            )],
        ),
    ];
    let save = move |()| {
        if session.change(form.get_untracked().change()) {
            finish();
        }
    };
    let result = if own_slot {
        spell
    } else {
        derive(move || level_name_in(number, language.get()))
    };
    (page.sheets).form(
        title,
        words(result),
        vec![page.form_note(), rows(fields), rows(actions)],
        on(save),
    )
}

/// One class of the worksheet.
pub(super) fn class_choice(page: Page, value: Signal<u32>, set: Callback<u32>) -> AnyView {
    let names = page.of(|sheet| {
        sheet
            .classes
            .iter()
            .map(|class| class.name.clone())
            .collect::<Vec<_>>()
    });
    let labels = derive(move || names.get().into_iter().enumerate().collect());
    let at = derive(move || {
        let id = value.get();
        let at = page
            .session
            .with(|sheet| sheet.classes.iter().position(|class| class.id == id));
        at.flatten().unwrap_or(usize::MAX)
    });
    let choose = move |index: usize| {
        let id = page
            .session
            .with(|sheet| sheet.classes.get(index).map(|class| class.id));
        if let Some(id) = id.flatten() {
            set.run(id);
        }
    };
    choice(ui("Class", "Klasse"), labels, at, on(choose))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spellcasting::ClassDraft;

    #[test]
    fn the_form_of_a_cantrip_moves_it_to_another_class() {
        let class = |sheet: Option<&Worksheet>, list: &str| {
            let mut draft = ClassDraft::new();
            let start = draft.clone();
            draft.choose_list(list.into());
            draft.count(&start, None, 1, 2);
            draft.save(&start, sheet, None).unwrap()
        };
        let mut sheet = class(Some(&class(None, "Cleric")), "Wizard");
        let [cleric, wizard] = [0, 1].map(|at| sheet.classes[at].id);
        for class_id in [wizard, cleric] {
            let spell = if class_id == wizard {
                "ray-of-frost"
            } else {
                "light"
            };
            let add = Change::AddRow {
                class_id,
                number: 0,
                spell: EntryId::parse(format!("ref/spell/{spell}")).ok(),
                kind: SlotKind::Standard,
            };
            sheet = sheet.apply(add).unwrap();
        }
        let row = |sheet: &Worksheet| {
            let mut rows = sheet.level(0).unwrap().rows.iter();
            rows.find(|row| {
                let spell = row.spell.as_ref();
                spell.is_some_and(|spell| spell.as_str().ends_with("ray-of-frost"))
            })
            .cloned()
            .unwrap()
        };
        let target = Target {
            class_id: wizard,
            number: 0,
            key: row(&sheet).key,
            replaces: false,
        };
        let mut form = SlotForm::of(&sheet, target, UiLanguage::English).unwrap();
        assert!(!form.is_changed());
        form.class_id = cleric;
        form.notes.label = "from a trait".into();
        assert!(form.is_changed());
        let moved = sheet.apply(form.change()).unwrap();
        assert_eq!(row(&moved).class_id, cleric);
        assert_eq!(row(&moved).notes.label, "from a trait");
        assert_eq!(row(&moved).key, target.key);
    }
}
