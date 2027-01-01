//! Spontaneous casting: the ability of a class, the spells of Preferred Spell, and any other spell
//! that takes the slot of a prepared one.

use crate::views::tool::{ui, words};
use std::sync::Arc;

use super::forms::Form;
use super::picker::{self, Purpose};
use super::*;
use crate::spellcasting::{Conversion, PREFERRED};

pub(super) fn open(page: Page, class_id: u32, opener: Opener) {
    page.sheets
        .open(Sheet::new(move || sheet(page, class_id)), opener);
}

/// `Cure, Preferred Spell`, for the row that opens the sheet.
pub(super) fn summary(sheet: &Worksheet, class_id: u32) -> String {
    let ability = sheet.class(class_id).and_then(|class| class.spontaneous);
    let own = || (sheet.conversions.iter()).filter(|item| item.is_of(class_id));
    let others = own().filter(|item| !item.is_preferred()).count();
    let mut parts = Vec::new();
    parts.extend(ability.map(|ability| ability.label().to_string()));
    if own().any(Conversion::is_preferred) {
        parts.push(PREFERRED.into());
    }
    if others > 0 {
        parts.push(format!("{others} more"));
    }
    if parts.is_empty() {
        return "None".into();
    }
    parts.join(", ")
}

/// Every row acts at once, so the sheet has no `Save`.
fn sheet(page: Page, class_id: u32) -> AnyView {
    page.sheets
        .needs(page.of(move |sheet| sheet.class(class_id).is_some()));
    let session = page.session;
    let abilities = page.of_class(class_id, |class| {
        let known = Ability::of_class(&class.list);
        let choices = Ability::ALL.iter().copied();
        let choices = choices.filter(|one| known.contains(one) || class.spontaneous == Some(*one));
        choices.collect::<Vec<_>>()
    });
    let ability = live(move || {
        let abilities = abilities.get();
        let mut names: Vec<_> = abilities.iter().map(|one| one.label()).collect();
        names.push("None");
        let none = abilities.len();
        let set = {
            let abilities = abilities.clone();
            move |index: usize| {
                session.change(Change::Spontaneous {
                    class_id,
                    ability: abilities.get(index).copied(),
                });
            }
        };
        let value = derive(move || {
            let own = session
                .with(|sheet| sheet.class(class_id)?.spontaneous)
                .flatten();
            let at = own.and_then(|own| abilities.iter().position(|one| *one == own));
            at.unwrap_or(none)
        });
        segments(
            ui("Class ability", "Klassenmerkmal"),
            &names,
            value,
            on(set),
        )
    });
    let keys = move |preferred: bool| {
        page.of(move |sheet| {
            let own = sheet
                .conversions
                .iter()
                .filter(|item| item.is_of(class_id) && item.is_preferred() == preferred);
            own.map(|item| item.key).collect::<Vec<_>>()
        })
    };
    let row = move |key: u32| swap_row(page, class_id, key);
    let add_preferred = move |opener| {
        let take = move |spell: EntryId| {
            let level = page.level_of(class_id, &spell);
            session.change(Change::Conversion(Conversion::preferred(
                class_id, spell, level,
            )));
        };
        let take = Arc::new(take);
        picker::open(page, Purpose::One { class_id, take }, opener);
    };
    let add_other = move |opener| page.open_form(SwapForm::new(class_id), opener);
    let label = page.of_class(class_id, CasterClass::summary_label);
    // A class that shares its slots has no prepared spell to give up. What it has from before stays
    // until the reader removes it.
    let prepares = page.of_class(class_id, |class| class.style == Style::Individual);
    let idle = view! {
        <p class="tool-note" hidden=prepares>{words(ui("This class prepares no spells, so it cannot cast these now. They are kept until you remove them.", "Diese Klasse bereitet keine Zauber vor und kann diese daher gerade nicht wirken. Sie bleiben erhalten, bis du sie entfernst."))}</p>
    };
    let add_preferred =
        Row::open(ui("Add a spell", "Zauber hinzufügen"), on(add_preferred)).calls(true);
    let add_other = Row::open(
        ui(
            "Add a spell with its rule",
            "Zauber mit Regeleintrag hinzufügen",
        ),
        on(add_other),
    )
    .calls(true);
    let part = move |title: &'static str, preferred: bool, add: Row| {
        let keys = keys(preferred);
        let shown = derive(move || prepares.get() || keys.with(|keys| !keys.is_empty()));
        let add = when(prepares, vec![add.view()]);
        when(
            shown,
            vec![rows_title(title), rows(vec![keyed(keys, row), add])],
        )
    };
    let body = vec![
        idle.into_fresh(),
        when(prepares, vec![rows(vec![ability])]),
        part(PREFERRED, true, add_preferred),
        part("Other", false, add_other),
    ];
    (page.sheets).frame(
        words(ui("Spontaneous casting", "Spontanes Zaubern")),
        words(label),
        body,
        page.sheets.done(),
    )
}

/// A saved replacement, which opens its form.
fn swap_row(page: Page, class_id: u32, key: u32) -> AnyView {
    // Only editing needs a copy of the whole record. The row tracks its three labels.
    fn item(sheet: &Worksheet, key: u32) -> Option<&Conversion> {
        sheet.conversions.iter().find(|item| item.key == key)
    }
    let label = move |text: fn(Page, &Conversion) -> String| {
        page.of(move |sheet| {
            item(sheet, key)
                .map(|item| text(page, item))
                .unwrap_or_default()
        })
    };
    let name = label(|page, item| page.title(&item.spell));
    let note = label(|_, item| {
        if item.is_preferred() {
            String::new()
        } else {
            item.source.clone()
        }
    });
    let level = label(|_, item| ordinal(item.minimum));
    let edit = move |opener| {
        let saved = page.session.with(|sheet| item(sheet, key).cloned());
        if let Some(saved) = saved.flatten() {
            page.open_form(SwapForm::of(class_id, saved), opener);
        }
    };
    Row::open(name, on(edit)).note(note).value(level).view()
}

impl Page {
    /// The level of a spell for a class, as a slot has it.
    fn level_of(self, class_id: u32, spell: &EntryId) -> u8 {
        let list = untrack(|| self.of_class(class_id, |class| class.list.clone()).get());
        self.lists.with_untracked(|lists| {
            let level = lists
                .as_deref()
                .and_then(|lists| lists::spell_level(lists, spell, [list.as_str()]));
            level.unwrap_or(1).clamp(1, 9)
        })
    }
}

/// The form of a replacement.
#[derive(Clone, Default)]
pub(super) struct SwapForm {
    open: bool,
    class_id: u32,
    start: Option<Conversion>,
    spell: Option<EntryId>,
    key: u32,
    minimum: u8,
    source: String,
    conditions: String,
    takes_open: bool,
    /// Why the form cannot be saved.
    error: &'static str,
}

impl SwapForm {
    fn new(class_id: u32) -> Self {
        Self {
            class_id,
            minimum: 1,
            ..Self::default()
        }
    }

    fn of(class_id: u32, item: Conversion) -> Self {
        Self {
            class_id,
            start: Some(item.clone()),
            key: item.key,
            minimum: item.minimum,
            source: item.source,
            conditions: item.conditions,
            takes_open: item.open,
            spell: Some(item.spell),
            ..Self::default()
        }
    }

    /// The replacement of the form, or what is missing.
    fn item(&self) -> Result<Conversion, &'static str> {
        let spell = self.spell.clone().ok_or("Choose a spell.")?;
        if self.source.trim().is_empty() {
            return Err("Name the rule that lets you cast it.");
        }
        Ok(Conversion {
            key: self.key,
            spell,
            minimum: self.minimum,
            source: self.source.trim().into(),
            conditions: self.conditions.trim().into(),
            // One of an old worksheet that stands for every class stays so.
            class_id: match &self.start {
                Some(start) => start.class_id,
                None => Some(self.class_id),
            },
            open: self.takes_open,
        })
    }
}

impl Form for SwapForm {
    fn state(page: Page) -> RwSignal<Self> {
        page.forms.swap
    }

    fn view(page: Page) -> AnyView {
        swap_form(page)
    }

    fn is_open(&self) -> bool {
        self.open
    }

    fn set_open(&mut self, open: bool) {
        self.open = open;
    }

    fn is_changed(&self) -> bool {
        match &self.start {
            Some(start) => self.item().as_ref() != Ok(start),
            None => {
                self.spell.is_some()
                    || !self.source.trim().is_empty()
                    || !self.conditions.trim().is_empty()
            }
        }
    }

    fn name(&self) -> String {
        "Spontaneous casting".into()
    }

    fn stands(&self, sheet: Option<&Worksheet>) -> bool {
        sheet.is_some_and(|sheet| {
            sheet.class(self.class_id).is_some()
                && (self.key == 0 || sheet.conversions.iter().any(|item| item.key == self.key))
        })
    }

    fn is_like(&self, other: &Self) -> bool {
        (self.class_id, self.key) == (other.class_id, other.key)
    }
}

fn swap_form(page: Page) -> AnyView {
    let form = page.forms.swap;
    let session = page.session;
    let SwapForm { class_id, key, .. } = form.get_untracked();
    let spell = derive(move || {
        let spell = form.with(|form| form.spell.clone());
        spell.map_or_else(|| "Choose".into(), |spell| page.title(&spell))
    });
    let pick = move |opener| {
        let take = move |spell: EntryId| {
            let level = page.level_of(class_id, &spell);
            form.update(|form| {
                form.spell = Some(spell);
                form.minimum = level;
                form.error = "";
            });
        };
        let take = Arc::new(take);
        picker::open(page, Purpose::One { class_id, take }, opener);
    };
    let levels = (1..=9).map(|level| (usize::from(level), ordinal(level)));
    let levels: Vec<_> = levels.collect();
    let conditions = entry(
        "Condition",
        "None",
        read(form, |form| form.conditions.clone()),
        write(form, |form, text| form.conditions = text),
    );
    let source = entry(
        "Rule",
        "Feat, domain or class feature",
        read(form, |form| form.source.clone()),
        write(form, |form, text| {
            form.source = text;
            form.error = "";
        }),
    );
    let fields = vec![
        Row::open(ui("Spell", "Zauber"), on(pick))
            .value(spell)
            .view(),
        choice(
            ui("Lowest slot", "Niedrigster Zauberplatz"),
            derive(move || levels.clone()),
            read(form, |form| usize::from(form.minimum)),
            write(form, |form, level: usize| form.minimum = level as u8),
        ),
        source.view(),
        conditions.view(),
        Row::switch(
            ui(
                "Takes an open slot too",
                "Verbraucht auch einen freien Zauberplatz",
            ),
            read(form, |form| form.takes_open),
            write(form, |form, on| form.takes_open = on),
        )
        .view(),
    ];
    let remove = move |_| {
        let message = format!("Removed {}", spell.get_untracked());
        if session.act(message, Change::RemoveConversion(key), None) {
            page.sheets.close(Close::Done);
        }
    };
    let actions =
        (key > 0).then(|| rows(vec![Row::act(ui("Remove", "Entfernen"), on(remove)).view()]));
    let save = move |()| match form.with_untracked(SwapForm::item) {
        Ok(item) => {
            if session.change(Change::Conversion(item)) {
                page.sheets.close(Close::Done);
            }
        }
        Err(error) => form.update(|form| form.error = error),
    };
    let error = view! {
        <p class="error" role="alert" hidden=move || form.with(|form| form.error.is_empty())>{move || form.with(|form| form.error)}</p>
    };
    (page.sheets).form(
        words(ui("Spontaneous casting", "Spontanes Zaubern")),
        words(page.of_class(class_id, CasterClass::summary_label)),
        vec![
            page.form_note(),
            rows(fields),
            error.into_fresh(),
            actions.into_any(),
        ],
        on(save),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_form_says_what_is_missing_and_keeps_an_old_replacement_for_every_class() {
        let bless = EntryId::parse("ref/spell/bless").unwrap();
        let mut form = SwapForm::new(4);
        assert!(form.item().is_err() && !form.is_changed());
        form.spell = Some(bless.clone());
        assert!(form.item().is_err() && form.is_changed());
        form.source = " Domain ".into();
        let item = form.item().unwrap();
        assert_eq!((item.source.as_str(), item.class_id), ("Domain", Some(4)));

        let mut old = Conversion::preferred(4, bless, 1);
        old.class_id = None;
        let mut form = SwapForm::of(4, old.clone());
        assert!(!form.is_changed());
        form.minimum = 2;
        assert!(form.is_changed());
        assert_eq!(form.item().unwrap().class_id, None);
    }
}
