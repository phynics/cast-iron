//! What a level holds: its slots or spells, and the form of one of them.

use super::forms::Form;
use super::picker::{self, Purpose};
use super::*;
use crate::spellcasting::SlotNotes;

impl Page {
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
    let keys = page.of(move |sheet| {
        let rows = sheet
            .level(number)
            .into_iter()
            .flat_map(|level| &level.rows);
        let own = rows.filter(|row| row.class_id == class_id);
        own.map(|row| row.key).collect::<Vec<_>>()
    });
    let label = page.class_label(class_id);
    let title = derive(move || dots([level_name(number), label.get()]));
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
    let add_spells = move |opener| {
        picker::open(page, Purpose::Known { class_id, number }, opener);
    };
    let spells = if number == 0 {
        "Choose cantrips"
    } else {
        "Choose spells"
    };
    let how_many = when(
        derive(move || !own_slots.get() && number > 0),
        vec![
            Row::open(
                "Slots",
                on(move |opener| setup::open_class(page, class_id, opener)),
            )
            .value(result)
            .view(),
        ],
    );
    let body = vec![rows(vec![
        keyed(keys, row),
        when(own_slots, vec![Row::act("Add a slot", on(add_slot)).view()]),
        when(
            derive(move || !own_slots.get()),
            vec![Row::open(spells, on(add_spells)).calls(true).view()],
        ),
        how_many,
    ])];
    (page.sheets).frame(words(title), words(result), body, page.sheets.done())
}

/// A slot, which opens the list of spells, and its form behind `Edit`. A known spell opens the form
/// alone, as another spell stands in a row of its own.
fn slot_row(page: Page, target: Target) -> AnyView {
    let Target { number, key, .. } = target;
    let own_slot = page.of(move |sheet| sheet.class_is_individual(target.class_id, number));
    let name = page.of(move |sheet| sheet.slot_name(number, key));
    let spell = page.title_of(target);
    let note = page.of(move |sheet| {
        let row = sheet.row(number, key);
        row.map(|row| {
            let kept = if row.notes.nonconvertible && !row.notes.kind.is_specialty() {
                "Cannot be given up"
            } else {
                ""
            };
            let used = if row.spent { "Used" } else { "" };
            dots([row.notes.label.clone(), kept.into(), used.into()])
        })
        .unwrap_or_default()
    });
    let is_open = page.of(move |sheet| sheet.row(number, key).is_some_and(|row| row.is_open()));
    let edit = move |event: web_sys::MouseEvent| {
        let form = page.session.with(|sheet| SlotForm::of(sheet, target));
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
        (_, true) => "Open".into(),
        _ => spell.get(),
    };
    view! {
        <div class="tool-row cast-slot">
            <button type="button" on:click=press>
                <span class="tool-row-name">{title}<small>{words(note)}</small></span>
                <span class="tool-row-value" data-open=move || is_open.get().then_some("")>{value}</span>
            </button>
            <button type="button" class="cast-slot-edit" aria-label=move || format!("Edit {}", title()) on:click=edit>"Edit"</button>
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
    fn of(sheet: &Worksheet, target: Target) -> Option<Self> {
        let row = sheet.row(target.number, target.key)?;
        Some(Self {
            open: false,
            target,
            title: sheet.slot_name(target.number, target.key),
            start: row.notes.clone(),
            notes: row.notes.clone(),
            class_id: row.class_id,
        })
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
    let SlotForm { target, title, .. } = form.get_untracked();
    let Target {
        class_id,
        number,
        key,
        ..
    } = target;
    let own_slot = untrack(|| {
        page.of(move |s| s.class_is_individual(class_id, number))
            .get()
    });
    let spell = page.title_of(target);
    let title = if own_slot { words(title) } else { words(spell) };
    let note = entry(
        "Note",
        "None",
        read(form, |form| form.notes.label.clone()),
        write(form, |form, label| form.notes.label = label),
    );
    let mut fields = Vec::new();
    if own_slot {
        let kinds = SlotKind::ALL.iter().map(|kind| kind.label().to_string());
        let kind = read(form, |form| {
            let kind = SlotKind::ALL
                .iter()
                .position(|kind| *kind == form.notes.kind);
            kind.unwrap_or_default()
        });
        let set = write(form, |form: &mut SlotForm, index: usize| {
            form.notes.kind = SlotKind::ALL.get(index).copied().unwrap_or_default();
        });
        let kinds = derive(move || kinds.clone().enumerate().collect());
        fields.push(choice("Kind", kinds, kind, set));
    }
    fields.push(note.view());
    if own_slot {
        fields.push(
            Row::switch(
                "Can be given up",
                read(form, |form| !form.notes.nonconvertible),
                write(form, |form, can| form.notes.nonconvertible = !can),
            )
            .note("For a cure, a summons or a preferred spell")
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
    let state = page.of(move |sheet| {
        let row = sheet.row(number, key);
        row.map(|row| (row.spent, row.spell.is_some()))
            .unwrap_or_default()
    });
    let finish = move || page.sheets.close(Close::Done);
    let leave = move |_| {
        let message = format!("{} left open", spell.get_untracked());
        if session.act(message, Change::LeaveOpen(number, key), None) {
            finish();
        }
    };
    let remove = move |_| {
        let message = if state.get_untracked().1 {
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
            derive(move || own_slot && state.get() == (false, true)),
            vec![Row::act("Leave open", on(leave)).view()],
        ),
        when(
            derive(move || !state.get().0),
            vec![
                Row::act(
                    if own_slot {
                        "Remove slot"
                    } else {
                        "Remove spell"
                    },
                    on(remove),
                )
                .view(),
            ],
        ),
        when(
            derive(move || state.get().0),
            vec![unusable("Remove slot", "Restore the slot first")],
        ),
    ];
    let save = move |()| {
        let SlotForm {
            notes,
            class_id: to,
            ..
        } = form.get_untracked();
        let change = Change::Notes {
            number,
            key,
            notes,
            class_id: (number == 0 && to != class_id).then_some(to),
        };
        if session.change(change) {
            finish();
        }
    };
    let result = if own_slot {
        spell
    } else {
        derive(move || level_name(number))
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
    let ids = page.of(|sheet| {
        let classes = sheet.classes.iter();
        classes
            .map(|class| (class.id, class.name.clone()))
            .collect::<Vec<_>>()
    });
    let names = derive(move || {
        let names = ids.get().into_iter().map(|class| class.1);
        names.enumerate().collect::<Vec<_>>()
    });
    let at = derive(move || {
        let at = ids.with(|ids| ids.iter().position(|class| class.0 == value.get()));
        at.unwrap_or(usize::MAX)
    });
    let choose = move |index: usize| {
        if let Some(id) = ids.with_untracked(|ids| ids.get(index).map(|class| class.0)) {
            set.run(id);
        }
    };
    choice("Class", names, at, on(choose))
}
