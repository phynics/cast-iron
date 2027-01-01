//! One spell: what a press does with it, its rules, and what it takes in the place of a prepared one.

use crate::ui_language::use_ui_language;
use crate::views::tool::{ui, words};
use cast_iron_schema::{Block, Inline, StatRow};

use super::*;
use crate::spellcasting::Replacement;
use crate::views::{rich, sources, util};

/// A row of the page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Target {
    pub class_id: u32,
    pub number: u8,
    /// The key of the slot, the known spell or the saved replacement.
    pub key: u32,
    /// The spell takes the slot of another. The key 0 stands for the ability of the class.
    pub replaces: bool,
}

/// What a press on a row does now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Act {
    /// A cantrip costs nothing.
    #[default]
    Free,
    /// Casts with a slot of this level.
    Cast(u8),
    /// Casts, but no slot is left.
    Full,
    Restore,
    Prepare,
}

impl Act {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Free => "",
            Self::Cast(_) | Self::Full => "Cast",
            Self::Restore => "Restore",
            Self::Prepare => "Prepare",
        }
    }
}

fn replacement(sheet: &Worksheet, target: Target) -> Option<Replacement> {
    let found = sheet.replacements(target.class_id, target.number);
    found.into_iter().find(|item| item.key == target.key)
}

fn act(sheet: &Worksheet, target: Target) -> Act {
    let Target {
        class_id, number, ..
    } = target;
    if target.replaces {
        let any = replacement(sheet, target).is_some_and(|item| {
            !sheet
                .slots_to_give(class_id, item.minimum, item.open)
                .is_empty()
        });
        return if any { Act::Cast(number) } else { Act::Full };
    }
    if number == 0 {
        return Act::Free;
    }
    if !sheet.class_is_individual(class_id, number) {
        let level = sheet.level_to_cast(class_id, number);
        return level.map_or(Act::Full, Act::Cast);
    }
    match sheet.row(number, target.key) {
        Some(row) if row.spent => Act::Restore,
        Some(row) if row.spell.is_none() => Act::Prepare,
        _ => Act::Cast(number),
    }
}

impl Page {
    pub(super) fn spell_in(self, sheet: &Worksheet, target: Target) -> Option<EntryId> {
        if target.replaces {
            return Some(replacement(sheet, target)?.spell);
        }
        sheet.row(target.number, target.key)?.spell.clone()
    }

    /// Whether the worksheet still has the row.
    pub(super) fn there(self, target: Target) -> Signal<bool> {
        self.of(move |sheet| match target.replaces {
            true => replacement(sheet, target).is_some(),
            false => sheet.row(target.number, target.key).is_some(),
        })
    }

    pub(super) fn title_of(self, target: Target) -> Signal<String> {
        memo(move || {
            let spell = self.session.with(|sheet| self.spell_in(sheet, target));
            let spell = spell.flatten();
            spell.map_or_else(|| "Open slot".into(), |spell| self.title(&spell))
        })
        .into()
    }

    /// `Domain · Close · Will save`
    pub(super) fn note_of(self, target: Target) -> Signal<String> {
        memo(move || {
            let parts = self.session.with(|sheet| {
                let spell = self.spell_in(sheet, target);
                let mut parts = vec![spell.map_or_else(String::new, |spell| {
                    let spell = self.canonical(&spell);
                    self.facts
                        .with(|facts| facts.get(&spell).cloned().unwrap_or_default())
                })];
                if let Some(item) = replacement(sheet, target).filter(|_| target.replaces) {
                    parts.push(item.source);
                } else if let Some(row) = sheet.row(target.number, target.key) {
                    let badge = if row.is_extra(sheet) {
                        "Extra spell"
                    } else {
                        row.badge().unwrap_or_default()
                    };
                    parts.insert(0, badge.into());
                    parts.push(row.notes.label.clone());
                    if row.spent && row.spell.is_none() {
                        parts.push("Used".into());
                    }
                }
                parts
            });
            dots(parts.unwrap_or_default())
        })
        .into()
    }

    pub(super) fn act_of(self, target: Target) -> Signal<Act> {
        self.of(move |sheet| act(sheet, target))
    }

    /// `Bless cast. 3 of 4 left at 1st level.`
    pub(super) fn left(
        self,
        done: String,
        class_id: u32,
        number: u8,
        language: UiLanguage,
    ) -> String {
        let slots = untrack(|| self.session.with(|sheet| sheet.slots(class_id, number)));
        let slots = slots.flatten().unwrap_or_default();
        let name = level_name_in(number, language);
        let left = slots.left;
        let total = slots.total;
        match language {
            UiLanguage::English => format!("{done}. {left} of {total} left at {name}."),
            UiLanguage::German => {
                format!("{done}. {name}: {left} von {total} Zauberplätzen übrig.")
            }
        }
    }

    /// Does what the button of a row says. `beside` is false for a button away from the row, so that
    /// what to give up opens in a sheet. Returns whether the spell is cast or restored now.
    pub(super) fn press(self, target: Target, opener: Opener, beside: bool) -> bool {
        match untrack(|| self.act_of(target).get()) {
            Act::Prepare => prepare::pick_for(self, target, opener),
            Act::Cast(_) if target.replaces => self.give(target, opener, beside),
            Act::Cast(level) => return self.cast(target, level),
            Act::Restore => {
                let restore = Change::Restore {
                    class_id: None,
                    number: target.number,
                    key: target.key,
                };
                return self.say_done(
                    target,
                    target.number,
                    ("restored", "wiederhergestellt"),
                    restore,
                );
            }
            Act::Free | Act::Full => {}
        }
        false
    }

    /// Casts a spell with a slot of its own, or one of the level that the reader chose.
    fn cast(self, target: Target, level: u8) -> bool {
        let class_id = target.class_id;
        let shared = untrack(|| {
            self.session
                .with(|sheet| !sheet.class_is_individual(class_id, target.number))
        });
        let change = if shared == Some(true) {
            Change::ExpendPool {
                class_id,
                number: level,
            }
        } else {
            Change::Expend(target.number, target.key)
        };
        self.say_done(target, level, ("cast", "gewirkt"), change)
    }

    fn say_done(self, target: Target, level: u8, done: (&str, &str), change: Change) -> bool {
        let title = untrack(|| self.title_of(target).get());
        let changed = self.session.change(change);
        if changed {
            let language = use_ui_language().get_untracked();
            let done = format!("{title} {}", language.text(done.0, done.1));
            (self.session).say(self.left(done, target.class_id, level, language));
        }
        changed
    }

    /// Asks which slot a spell takes: below its row where there is room, else in a sheet.
    fn give(self, target: Target, opener: Opener, beside: bool) {
        if beside && self.wide.get_untracked() {
            let open = self.giving.get_untracked() == Some(target);
            self.giving.set((!open).then_some(target));
            return;
        }
        let sheet = move || {
            self.sheets.needs(self.there(target));
            let done = on(move |()| self.sheets.close_all(Close::Done));
            let foot = vec![button(
                "btn",
                ui("Cancel", "Abbrechen"),
                on(move |_| self.sheets.close(Close::Done)),
            )];
            (self.sheets).frame(
                words(self.title_of(target)),
                words(ui("Give up", "Aufgeben")),
                vec![to_give(self, target, done)],
                foot,
            )
        };
        self.sheets.open(Sheet::new(sheet), opener);
    }

    /// Shows the rules of a spell: beside the levels where there is room, else in a sheet.
    pub(super) fn open_spell(self, target: Target, opener: Opener) {
        let shown = self.session.spell;
        if self.wide.get_untracked() {
            let open = shown.get_untracked() == Some(target);
            shown.set((!open).then_some(target));
            return;
        }
        shown.set(Some(target));
        let sheet = Sheet::new(move || spell_sheet(self, target)).closed(move |_| shown.set(None));
        self.sheets.open(sheet, opener);
    }
}

/// The slots that a spell can take, one row for each.
pub(super) fn to_give(page: Page, target: Target, done: Callback<()>) -> AnyView {
    let keys = page.of(move |sheet| {
        let Some(item) = replacement(sheet, target) else {
            return Vec::new();
        };
        sheet
            .slots_to_give(target.class_id, item.minimum, item.open)
            .into_iter()
            .map(|(_, row)| row.key)
            .collect::<Vec<_>>()
    });
    let row = move |key: u32| {
        // Keys are unique across levels. Only look up the level when building the row.
        let number = untrack(|| {
            page.session.with(|sheet| {
                sheet
                    .levels
                    .iter()
                    .find(|level| level.rows.iter().any(|row| row.key == key))
                    .map_or(0, |level| level.number)
            })
        })
        .unwrap_or_default();
        let slot = Target {
            number,
            key,
            replaces: false,
            ..target
        };
        let name = page.title_of(slot);
        let note = page.of(move |sheet| {
            let row = sheet.row(number, key);
            let badge = row.and_then(|row| row.badge());
            badge.unwrap_or_default().to_string()
        });
        let take = move |_| {
            let spell = untrack(|| page.title_of(target).get());
            let is_open = page
                .session
                .with(|sheet| page.spell_in(sheet, slot).is_none());
            let message = if is_open == Some(true) {
                format!("{spell} cast from an open slot")
            } else {
                format!("{spell} cast for {}", name.get_untracked())
            };
            page.session.act(message, Change::GiveUp(number, key), None);
            done.run(());
        };
        view! {
            <button type="button" class="tool-row" on:click=take>
                <span class="tool-row-name">{words(name)}<small>{words(note)}</small></span>
                <span class="tool-row-value">{ordinal(number)}</span>
            </button>
        }
        .into_fresh()
    };
    rows(vec![keyed(keys, row)])
}

/// The name of the level of a spell, and what is left there.
fn result(page: Page, target: Target) -> Signal<String> {
    let language = use_ui_language();
    page.of(move |sheet| {
        let language = language.get();
        let name = level_name_in(target.number, language);
        match (language, sheet.slots(target.class_id, target.number)) {
            (_, None) => name,
            (UiLanguage::English, Some(slots)) => {
                format!("{name} · {} of {} left", slots.left, slots.total)
            }
            (UiLanguage::German, Some(slots)) => {
                format!("{name} · {} von {} übrig", slots.left, slots.total)
            }
        }
    })
}

/// The way to the page of a spell, which leads back here.
pub(super) fn page_link(page: Page, spell: &EntryId) -> AnyView {
    let id = untrack(|| page.canonical(spell));
    let has_page = (page.library).with_value(|library| library.stub(&id).is_some());
    let to = Route::entry(id);
    let href = to.href();
    let click = move |event: web_sys::MouseEvent| {
        if plain_click(&event) {
            event.prevent_default();
            route::remember_scroll();
            route::push_flagged(&to, FROM_WORKSHEET);
        }
    };
    let link = has_page
        .then(|| Row::link(ui("Open the spell page", "Zauberseite öffnen"), href).click(on(click)));
    link.map(Row::view).into_any()
}

/// The rules, the slot to cast with, and the ways on.
fn parts(page: Page, target: Target, slot: RwSignal<u8>) -> Vec<AnyView> {
    let spell = page.session.with(|sheet| page.spell_in(sheet, target));
    let spell = untrack(|| spell.flatten());
    let rules = spell.clone().map(|spell| rules(page, spell));
    let link = spell.map(|spell| page_link(page, &spell));
    // Swapping a slot is for a slot of its own that is not spent.
    let can_change = page.of(move |sheet| {
        !target.replaces
            && sheet.class_is_individual(target.class_id, target.number)
            && sheet
                .row(target.number, target.key)
                .is_some_and(|row| !row.spent)
    });
    let change = move |opener| prepare::pick_for(page, target, opener);
    let conditions = page.of(move |sheet| {
        let item = sheet.conversions.iter().find(|item| item.key == target.key);
        let item = item.filter(|_| target.replaces);
        item.map(|item| item.conditions.clone()).unwrap_or_default()
    });
    vec![
        when(
            derive(move || !conditions.with(String::is_empty)),
            vec![view! { <p class="tool-note">{words(conditions)}</p> }.into_fresh()],
        ),
        rules.into_any(),
        slot_choice(page, target, slot),
        rows(vec![
            when(
                can_change,
                vec![
                    Row::open(
                        ui("Change this slot", "Diesen Zauberplatz ändern"),
                        on(change),
                    )
                    .view(),
                ],
            ),
            link.into_any(),
        ]),
    ]
}

/// The level of the slot, for a metamagic feat or an empty level. Only a class that shares its slots
/// has the choice.
fn slot_choice(page: Page, target: Target, slot: RwSignal<u8>) -> AnyView {
    // Keep the menu in place when only the number of slots left changes. The keys and the
    // labels use the same signals as the other level and class pickers.
    let numbers = page.of(move |sheet| {
        if target.replaces || target.number == 0 {
            return Vec::new();
        }
        sheet
            .levels_to_cast(target.class_id, target.number)
            .map(u32::from)
            .collect::<Vec<_>>()
    });
    let chosen = derive(move || {
        let slot = u32::from(slot.get());
        numbers.with(|numbers| {
            numbers
                .iter()
                .position(|&number| number == slot)
                .unwrap_or_default()
        })
    });
    let set = on(move |index: usize| {
        if let Some(number) = numbers.with_untracked(|numbers| numbers.get(index).copied()) {
            slot.set(number as u8);
        }
    });
    live(move || {
        if numbers.with(Vec::len) < 2 {
            return ().into_any();
        }
        let choices = derive(move || {
            let mut choices = Vec::new();
            page.session.with(|sheet| {
                for number in sheet.levels_to_cast(target.class_id, target.number) {
                    let left = sheet
                        .slots(target.class_id, number)
                        .unwrap_or_default()
                        .left;
                    choices.push((choices.len(), format!("{} · {left}", ordinal(number))));
                }
            });
            choices
        });
        rows(vec![choice(
            ui("Slot", "Zauberplatz"),
            choices,
            chosen,
            set,
        )])
    })
}

/// The level that `Cast` in the rules takes.
fn level_of(page: Page, target: Target, slot: RwSignal<u8>) -> Option<u8> {
    untrack(|| match page.act_of(target).get() {
        Act::Cast(level) if !target.replaces => {
            let chosen = slot.get();
            let can = page.session.with(|sheet| {
                (sheet.levels_to_cast(target.class_id, target.number)).any(|level| level == chosen)
            });
            Some(if can == Some(true) { chosen } else { level })
        }
        _ => None,
    })
}

/// The button of the rules. `done` runs after the spell is cast or restored.
fn act_button(
    page: Page,
    target: Target,
    slot: RwSignal<u8>,
    done: impl Fn() + Send + Sync + 'static,
) -> AnyView {
    let act = page.act_of(target);
    let press = move |event: web_sys::MouseEvent| {
        let cast = match level_of(page, target, slot) {
            Some(level) => page.cast(target, level),
            None => page.press(target, pressed(&event), false),
        };
        if cast {
            done();
        }
    };
    view! {
        <button type="button" class="btn btn-primary tool-sheet-end" hidden=move || act.get() == Act::Free
            aria-disabled=move || (act.get() == Act::Full).then_some("true")
            on:click=press>{move || if act.get() == Act::Full { "No slot left" } else { act.get().label() }}</button>
    }
    .into_fresh()
}

fn spell_sheet(page: Page, target: Target) -> AnyView {
    page.sheets.needs(page.there(target));
    let slot = RwSignal::new(target.number);
    let close = move || page.sheets.close(Close::Done);
    let foot = vec![
        button("btn", ui("Close", "Schließen"), on(move |_| close())),
        act_button(page, target, slot, close),
    ];
    (page.sheets).frame(
        words(page.title_of(target)),
        words(result(page, target)),
        parts(page, target, slot),
        foot,
    )
}

/// The spell beside the levels. It stays there after it is cast.
pub(super) fn panel(page: Page) -> AnyView {
    let shown = page.session.spell;
    // The spell of a row can change below the reader, and the row can go.
    let spell = memo(move || {
        let target = shown.get()?;
        let spell = page.session.with(|sheet| page.spell_in(sheet, target));
        Some((target, spell??))
    });
    live(move || {
        let Some((target, _)) = spell.get().filter(|_| page.wide.get()) else {
            return ().into_any();
        };
        let slot = RwSignal::new(target.number);
        let close = move |_| {
            page.sheets.focus_title();
            shown.set(None);
        };
        view! {
            <section class="cast-spell" aria-labelledby="cast-spell">
                <div class="cast-spell-head">
                    <h2 id="cast-spell">{words(page.title_of(target))}</h2>
                    <span>{words(result(page, target))}</span>
                </div>
                <div class="cast-spell-body">{parts(page, target, slot)}</div>
                <div class="cast-spell-foot">
                    {button("btn", ui("Close", "Schließen"), on(close))}
                    {act_button(page, target, slot, || {})}
                </div>
            </section>
        }
        .into_fresh()
    })
}

/// The rules of a spell, with its statistics first.
pub(super) fn rules(page: Page, spell: EntryId) -> AnyView {
    let library = page.library.get_value();
    let id = page.canonical(&spell);
    let loader = library.clone();
    let entry = util::local_resource(async move { loader.entry(&id).await });
    live_local(move || {
        entry.with(|state| match state {
            None => view! { <p role="status">{words(ui("Loading the spell…", "Zauber wird geladen …"))}</p> }.into_any(),
            Some(Err(_)) => {
                view! { <p class="notice">{words(ui("This library has no rules for the spell.", "Dieser Zauber hat keinen Regeleintrag in der Bibliothek."))}</p> }.into_any()
            }
            Some(Ok(entry)) => {
                let (statistics, lists) = statistics(entry);
                let is_statistics = |block: &Block| matches!(block, Block::StatBlock { title: Some(title), .. } if title.eq_ignore_ascii_case("Spell statistics"));
                let body = entry.body.iter().filter(|block| !is_statistics(block));
                let body: Vec<_> = body.cloned().collect();
                let source = entry.source_ids.first().map(String::as_str);
                view! {
                    <div class="cast-rules">
                        <div class="rich">{rich::blocks(&statistics)}{rich::blocks(&body)}</div>
                        <p class="tool-note">{lists}</p>
                        {sources::source_line(&entry.sources, &library, source)}
                    </div>
                }
                .into_any()
            }
        })
    })
}

/// `live` for a view that reads what only the page's thread has.
fn live_local(view: impl Fn() -> AnyView + 'static) -> AnyView {
    let view = StoredValue::new_local(view);
    live(move || view.with_value(|view| view()))
}

/// The lines of a spell that a table wants to know, and its school with the lists that have it.
fn statistics(entry: &RuleEntry) -> (Vec<Block>, String) {
    let TypedFields::Spell(fields) = &entry.fields else {
        return (Vec::new(), String::new());
    };
    let mut rows = Vec::new();
    let mut add = |label: &str, value: &str| {
        if !value.is_empty() {
            rows.push(StatRow {
                label: label.into(),
                value: vec![Inline::text(value)],
            });
        }
    };
    for (label, value) in [
        ("Casting time", &fields.casting_time),
        ("Components", &fields.components),
        ("Range", &fields.range),
    ] {
        add(label, value.as_deref().unwrap_or_default());
    }
    for (label, value) in &fields.effects {
        add(label, value);
    }
    for (label, value) in [
        ("Duration", &fields.duration),
        ("Saving throw", &fields.saving_throw),
        ("Spell resistance", &fields.spell_resistance),
    ] {
        add(label, value.as_deref().unwrap_or_default());
    }
    let school = std::iter::once(&fields.school)
        .chain(&fields.subschools)
        .chain(&fields.descriptors);
    let lists = fields.levels.iter();
    let lists = lists.map(|rank| format!("{} {}", rank.class, rank.level));
    let lists = lists.collect::<Vec<_>>().join(", ");
    let about = dots(school.cloned().chain([lists]));
    (vec![Block::StatBlock { title: None, rows }], about)
}
