use super::reader::{Pick, Picker, Purpose, Read, ReadSpell, Review};
use super::{Mode, Page, act_id, level_id, level_name};
use crate::spellcasting::{
    Change, Conversion, MAX_COUNT, MAX_TRANSFER_BYTES, SlotNotes, Style, Transfer, Worksheet,
};
use crate::views::{fresh::IntoFresh, quick_search::wrap_tab_focus};
use cast_iron_schema::{EntryId, EntryKind, SpellLists};
use leptos::prelude::*;

#[derive(Clone)]
pub(super) enum Screen {
    Setup,
    AddLevel,
    Capacity(u8),
    Notes(u8, u32),
    Pick(Pick),
    Review(Pick, EntryId),
    Read(Read),
    Conversion(Conversion),
    StartingLists,
    Transfer,
    Confirm(Confirm),
}

#[derive(Clone)]
pub(super) struct Confirm {
    heading: &'static str,
    detail: String,
    label: &'static str,
    action: Accept,
}

#[derive(Clone)]
enum Accept {
    Change {
        change: Change,
        message: &'static str,
        focus: Option<String>,
        undo: bool,
    },
    Import(Transfer),
    UndoImport,
    Reset(bool),
}

impl Confirm {
    pub fn change(
        heading: &'static str,
        detail: String,
        label: &'static str,
        change: Change,
        message: &'static str,
        focus: Option<String>,
    ) -> Self {
        Self {
            heading,
            detail,
            label,
            action: Accept::Change {
                change,
                message,
                focus,
                undo: true,
            },
        }
    }

    pub fn restore(spent: usize) -> Self {
        Self::change(
            "Restore all slots?",
            format!(
                "Restore {spent} spent slots. Prepared and known spells stay on the worksheet."
            ),
            "Restore all",
            Change::RestoreAll,
            "All slots restored.",
            Some("worksheet-heading".into()),
        )
    }

    pub fn reset(backup: bool) -> Self {
        Self {
            heading: "Reset worksheet?",
            detail: if backup {
                "This clears the current worksheet so you can set up a new one. A copy is kept in Transfer worksheet.".into()
            } else {
                "This removes the unreadable saved worksheet so you can start fresh.".into()
            },
            label: "Reset worksheet",
            action: Accept::Reset(backup),
        }
    }

    fn accept(&self, page: Page) {
        match &self.action {
            Accept::Change {
                change,
                message,
                focus,
                undo,
            } => page.change(change.clone(), *message, focus.clone(), *undo),
            Accept::Import(transfer) => {
                page.close();
                page.set_mode(Mode::Play);
                page.session.import(transfer.clone());
            }
            Accept::UndoImport => {
                page.close();
                page.set_mode(Mode::Play);
                page.session.undo_import();
            }
            Accept::Reset(backup) => {
                page.close();
                page.set_mode(Mode::Play);
                page.session.reset(*backup);
            }
        }
    }
}

impl Screen {
    fn heading(&self, page: Page) -> (String, String) {
        let heading = match self {
            Self::Setup if page.sheet.get_untracked().is_none() => "Set up spellcasting",
            Self::Setup => "Casting setup",
            Self::AddLevel => "Add a level",
            Self::Capacity(level) => return ("Edit pool size".into(), level_name(*level)),
            Self::Notes(level, _) => return ("Edit spell row".into(), level_name(*level)),
            Self::Pick(pick) => return pick.heading(page),
            Self::Review(pick, spell) => {
                let (action, destination) = pick.heading(page);
                return (
                    page.title(spell),
                    if destination.is_empty() {
                        action
                    } else {
                        format!("{action} · {destination}")
                    },
                );
            }
            Self::Read(read) => return (page.title(&read.spell), read.subtitle.clone()),
            Self::Conversion(item) if item.key == 0 => {
                return ("Add a conversion".into(), page.title(&item.spell));
            }
            Self::Conversion(item) => return ("Edit conversion".into(), page.title(&item.spell)),
            Self::StartingLists => "Add a starting list",
            Self::Transfer => "Transfer worksheet",
            Self::Confirm(confirm) => confirm.heading,
        };
        (heading.into(), String::new())
    }
}

#[component]
pub(super) fn Dialog(page: Page) -> impl IntoView {
    let close_or_back = move || match page.screen.get_untracked() {
        Some(Screen::Review(pick, _)) => page.open(Screen::Pick(pick)),
        _ => page.close(),
    };
    view! {
        <dialog class="quick-search worksheet-dialog" node_ref=page.dialog
            aria-labelledby="worksheet-dialog-title" aria-modal="true"
            on:cancel=move |event: web_sys::Event| { event.prevent_default(); close_or_back(); }
            on:keydown=move |event: web_sys::KeyboardEvent| {
                if event.key() == "Escape" {
                    event.prevent_default();
                    close_or_back();
                } else if event.key() == "Tab" && let Some(dialog) = page.dialog.get_untracked() {
                    wrap_tab_focus(&dialog, &event);
                }
            }>
            <header class="quick-search-bar worksheet-heading">
                <span class="worksheet-muted">"Spellcasting"</span>
                <button class="quick-search-cancel" id="worksheet-dialog-close" on:click=move |_| page.close()>"Close"</button>
            </header>
            <div class="quick-search-body" id="worksheet-dialog-body">
                <h2 id="worksheet-dialog-title">{move || page.screen.with(|s| s.as_ref().map(|s| s.heading(page).0))}</h2>
                {move || page.screen.with(|s| s.as_ref().and_then(|s| {
                    let context = s.heading(page).1;
                    (!context.is_empty()).then(|| view! { <p class="worksheet-context worksheet-muted">{context}</p> })
                }))}
                <p role="alert" class="error" hidden=move || page.error.with(String::is_empty)>{move || page.error.get()}</p>
                {move || {
                    if let Some(body) = web_sys::window().and_then(|w| w.document())
                        .and_then(|doc| doc.get_element_by_id("worksheet-dialog-body")) {
                        body.set_scroll_top(0);
                    }
                    match page.screen.get() {
                        Some(Screen::Setup) => view! { <Setup page /> }.into_fresh(),
                        Some(Screen::AddLevel) => view! { <AddLevel page /> }.into_fresh(),
                        Some(Screen::Capacity(level)) => view! { <Capacity page level /> }.into_fresh(),
                        Some(Screen::Notes(level, key)) => view! { <Notes page level row_key=key /> }.into_fresh(),
                        Some(Screen::Pick(pick)) => view! { <Picker page pick /> }.into_fresh(),
                        Some(Screen::Review(pick, spell)) => view! { <Review page pick spell /> }.into_fresh(),
                        Some(Screen::Read(request)) => view! { <ReadSpell page request /> }.into_fresh(),
                        Some(Screen::Conversion(item)) => view! { <EditConversion page item /> }.into_fresh(),
                        Some(Screen::StartingLists) => view! { <StartingLists page /> }.into_fresh(),
                        Some(Screen::Transfer) => view! { <TransferView page /> }.into_fresh(),
                        Some(Screen::Confirm(confirm)) => view! {
                            <p>{confirm.detail.clone()}</p>
                            <button class="btn btn-primary" disabled=page.session.busy.read_only() on:click=move |_| confirm.accept(page)>{confirm.label}</button>
                        }.into_fresh(),
                        None => ().into_fresh(),
                    }
                }}
            </div>
        </dialog>
    }
}

#[component]
fn Setup(page: Page) -> impl IntoView {
    let initial = page.sheet.get_untracked();
    let blank = initial.is_none();
    let style = RwSignal::new(initial.as_ref().map_or(Style::Individual, |s| s.style));
    let list = RwSignal::new(
        initial
            .as_ref()
            .map_or_else(String::new, |s| s.list.clone()),
    );
    let book = RwSignal::new(initial.as_ref().is_some_and(|s| s.show_book));
    let cantrips = RwSignal::new(true);
    let level = RwSignal::new(1);
    let count = RwSignal::new(3);
    let busy = page.session.busy.read_only();
    view! {
        <form class="worksheet-form" on:submit=move |event| {
            event.prevent_default();
            if !untrack(|| page.session.can_configure(blank)) {
                return;
            }
            let list = list.get_untracked();
            let show_book = book.get_untracked();
            if blank {
                match Worksheet::new(style.get_untracked(), list, show_book, level.get_untracked(),
                    count.get_untracked(), cantrips.get_untracked()) {
                    Ok(worksheet) => {
                        page.set_mode(Mode::Prepare);
                        page.close();
                        page.session.create(worksheet);
                    }
                    Err(message) => page.error.set(message.into()),
                }
            } else {
                let _ = page.try_change(
                    Change::Settings { list, show_book },
                    "Casting setup saved.",
                    None,
                    false,
                );
            }
        }>
            {if blank {
                view! {
                    <fieldset class="worksheet-form">
                        <legend>"How do you spend slots?"</legend>
                        {Style::ALL.into_iter().map(|option| {
                            let explanation = match option {
                                Style::Individual => "Prepare a spell in each slot or leave it open.",
                                Style::Known => "Every known spell uses the shared pool for its level.",
                                Style::Hybrid => "Select today's preparations, then spend from shared pools.",
                            };
                            view! {
                                <label class="worksheet-check">
                                    <input type="radio" name="casting-style" prop:checked=move || style.get() == option
                                        on:change=move |_| style.set(option) />
                                    <span><strong>{option.label()}</strong><br/><span class="worksheet-muted">{explanation}</span></span>
                                </label>
                            }
                        }).collect_view()}
                    </fieldset>
                }.into_fresh()
            } else {
                view! { <p>{style.get_untracked().label()}</p> }.into_fresh()
            }}
            <ChoiceMenu label="Default spell list" options=Signal::derive(move || spell_lists(page, false, None))
                selected=Signal::derive(move || list.get()) choose=Callback::new(move |value| list.set(value)) />
            {blank.then(|| view! {
                <LevelSelect choices=(1..=9).collect() value=level label="First level" />
                <Count value=count min=1 label=Signal::derive(move || if style.get() == Style::Individual { "Slots" } else { "Shared slots" }) />
                <Check value=cantrips label="Include reusable cantrips" />
            })}
            <Check value=book label="Track a spellbook" />
            <button class="btn btn-primary" type="submit" disabled=move || !page.session.can_configure(blank)>
                {if blank { "Create worksheet" } else { "Save" }}
            </button>
        </form>
        {(!blank).then(|| view! {
            <div class="worksheet-tools">
                <button type="button" class="btn" disabled=busy
                    on:click=move |_| page.open(Screen::Confirm(Confirm::reset(true)))>"Reset worksheet"</button>
            </div>
        })}
    }
}

pub(super) fn spell_list_options(
    lists: Option<&SpellLists>,
    book: bool,
    level: Option<u8>,
) -> Vec<(String, String)> {
    let mut options = vec![(String::new(), "All spells".into())];
    if book {
        if let Some(level) = level {
            options.push((
                super::reader::BOOK.into(),
                format!("My spellbook · {}", level_name(level)),
            ));
            options.push((
                super::reader::BOOK_ALL.into(),
                "My spellbook · All levels".into(),
            ));
        } else {
            options.push((super::reader::BOOK.into(), "My spellbook".into()));
        }
    }
    if let Some(lists) = lists {
        for class in &lists.classes {
            let name = class.name.clone();
            match level {
                Some(n) if n > 0 => {
                    let level_text = level_name(n);
                    options.push((name.clone(), format!("{name} · {level_text}")));
                    options.push((
                        format!("{}{name}", super::reader::LOWER),
                        format!("{name} · {level_text} or lower"),
                    ));
                }
                Some(n) => {
                    let label = format!("{name} · {}", level_name(n));
                    options.push((name, label));
                }
                None => options.push((name.clone(), name)),
            }
        }
    }
    options
}

pub(super) fn spell_lists(page: Page, book: bool, level: Option<u8>) -> Vec<(String, String)> {
    page.lists
        .with(|lists| spell_list_options(lists.as_deref(), book, level))
}

/// An in-flow choice list, like the app's directory filters. Creating a native select
/// dynamically makes WebKit try to apply an inline style inside the control under our CSP.
#[component]
pub(super) fn ChoiceMenu(
    label: &'static str,
    options: Signal<Vec<(String, String)>>,
    selected: Signal<String>,
    choose: Callback<String>,
) -> impl IntoView {
    let open = RwSignal::new(false);
    let trigger = NodeRef::<leptos::html::Button>::new();
    let dismiss = move || {
        open.set(false);
        if let Some(trigger) = trigger.get_untracked() {
            let _ = trigger.focus();
        }
    };
    view! {
        <div class="worksheet-choice" on:keydown=move |event: web_sys::KeyboardEvent| {
            if event.key() == "Escape" && open.get_untracked() {
                event.stop_propagation();
                event.prevent_default();
                dismiss();
            }
        }>
            <button type="button" class="btn" node_ref=trigger aria-expanded=move || open.get().to_string()
                on:click=move |_| open.update(|open| *open = !*open)>
                {move || {
                    let selected = selected.get();
                    let trimmed = selected.trim();
                    options.with(|options| options.iter().find(|(key, _)| key.eq_ignore_ascii_case(trimmed))
                        .map(|(_, value)| format!("{label} · {value}"))
                        .unwrap_or_else(|| if trimmed.is_empty() {
                            options.first().map_or_else(|| label.into(), |(_, value)| format!("{label} · {value}"))
                        } else {
                            format!("{label} · {trimmed}")
                        }))
                }}
            </button>
            <Show when=move || open.get()>
                <div class="worksheet-choice-list" role="group" aria-label=label>
                    {move || options.get().into_iter().map(|(key, name)| {
                        let pressed = key.clone();
                        view! {
                            <button type="button" class="quick-search-row worksheet-result"
                                aria-pressed=move || selected.with(|value| pressed.eq_ignore_ascii_case(value.trim()).to_string())
                                on:click=move |_| {
                                    choose.run(key.clone());
                                    dismiss();
                                }>{name}</button>
                        }
                    }).collect_view()}
                </div>
            </Show>
        </div>
    }
}

#[component]
fn LevelSelect(choices: Vec<u8>, value: RwSignal<u8>, label: &'static str) -> impl IntoView {
    let options: Vec<_> = choices
        .into_iter()
        .map(|n| (n.to_string(), level_name(n)))
        .collect();
    view! {
        <ChoiceMenu label options=Signal::derive(move || options.clone())
            selected=Signal::derive(move || value.get().to_string())
            choose=Callback::new(move |key: String| {
                if let Ok(number) = key.parse() { value.set(number); }
            }) />
    }
}

#[component]
fn Count(value: RwSignal<u8>, min: u8, label: Signal<&'static str>) -> impl IntoView {
    view! {
        <label>{move || label.get()}
            <input type="number" min=min.to_string() max=MAX_COUNT.to_string() required
                value=value.get_untracked().to_string() on:input=move |event| {
                    if let Ok(number) = event_target_value(&event).parse() { value.set(number); }
                } />
        </label>
    }
}

#[component]
fn Check(value: RwSignal<bool>, label: &'static str) -> impl IntoView {
    view! {
        <label class="worksheet-check">
            <input type="checkbox" prop:checked=move || value.get()
                on:change=move |event| value.set(event_target_checked(&event)) />
            {label}
        </label>
    }
}

#[component]
fn AddLevel(page: Page) -> impl IntoView {
    let choices: Vec<_> = page.sheet.with_untracked(|s| {
        (1..=9)
            .chain([0])
            .filter(|n| s.as_ref().is_some_and(|s| s.level(*n).is_none()))
            .collect()
    });
    let level = RwSignal::new(choices.first().copied().unwrap_or_default());
    let count = RwSignal::new(3);
    let busy = page.session.busy.read_only();
    let label = page.sheet.with_untracked(|s| {
        if s.as_ref().is_some_and(|s| s.style == Style::Individual) {
            "Slots"
        } else {
            "Shared slots"
        }
    });
    view! {
        <form class="worksheet-form" on:submit=move |event| {
            event.prevent_default();
            let number = level.get_untracked();
            let _ = page.try_change(
                Change::AddLevel(number, count.get_untracked()),
                "Level added.",
                Some(level_id(number)),
                false,
            );
        }>
            <LevelSelect choices value=level label="Spell level" />
            <Show when=move || level.get() != 0>
                <Count value=count min=1 label=Signal::derive(move || label) />
            </Show>
            <button type="submit" class="btn btn-primary" disabled=busy>"Add level"</button>
        </form>
    }
}

#[component]
fn Capacity(page: Page, level: u8) -> impl IntoView {
    let (total, used) = page.sheet.with_untracked(|s| {
        s.as_ref()
            .and_then(|s| s.level(level))
            .map_or((0, 0), |l| (l.capacity, l.used))
    });
    let count = RwSignal::new(total);
    let busy = page.session.busy.read_only();
    view! {
        <form class="worksheet-form" on:submit=move |event| {
            event.prevent_default();
            let _ = page.try_change(
                Change::Capacity(level, count.get_untracked()),
                "Pool size saved.",
                None,
                false,
            );
        }>
            <Count value=count min=used label=Signal::derive(|| "Shared slots") />
            <p>"Keep at least as many slots as you have spent."</p>
            <button type="submit" class="btn btn-primary" disabled=busy>"Save pool size"</button>
        </form>
    }
}

#[component]
fn Notes(page: Page, level: u8, row_key: u32) -> impl IntoView {
    let saved = page.sheet.with_untracked(|s| {
        let worksheet = s.as_ref()?;
        let row = worksheet
            .level(level)?
            .rows
            .iter()
            .find(|r| r.key == row_key)?
            .clone();
        Some((row, worksheet.individual(level)))
    });
    let Some((row, individual)) = saved else {
        return ().into_fresh();
    };
    let label = RwSignal::new(row.notes.label);
    let lock = RwSignal::new(row.notes.nonconvertible);
    let busy = page.session.busy.read_only();
    let spent = row.spent;
    let assigned = row.spell.is_some();
    let title = row
        .spell
        .as_ref()
        .map_or_else(|| "Open slot".into(), |spell| page.title(spell));
    let scope = if individual {
        "Remove slot"
    } else {
        "Remove spell"
    };
    view! {
        <p>{title}</p>
        <form class="worksheet-form" on:submit=move |event| {
            event.prevent_default();
            let _ = page.try_change(Change::Notes(level, row_key, SlotNotes {
                label: label.with_untracked(|s| s.trim().to_owned()), nonconvertible: lock.get_untracked(),
            }), "Row updated.", Some(act_id(row_key)), false);
        }>
            <label>"Slot label"<input type="text" value=label.get_untracked() maxlength="100"
                on:input=move |event| label.set(event_target_value(&event)) /></label>
            {individual.then(|| view! { <Check value=lock label="Mark as nonconvertible" /> })}
            <button type="submit" class="btn btn-primary" disabled=busy>"Save row"</button>
        </form>
        <div class="worksheet-tools">
            {(individual && assigned && !spent).then(|| view! {
                <button class="btn" disabled=busy
                    on:click=move |_| page.change(Change::LeaveOpen(level, row_key),
                    "Slot left open.", Some(act_id(row_key)), true)>"Leave slot open"</button>
            })}
            <button class="btn" disabled=move || spent || busy.get()
                on:click=move |_| page.open(Screen::Confirm(Confirm::change(
                if individual { "Remove this slot?" } else { "Remove this spell?" },
                if individual { "This reduces the level’s capacity by one slot.".into() }
                    else { "This removes the spell from this level.".into() },
                scope, Change::Remove(level, row_key), "Row removed.", Some(level_id(level)),
            )))>{scope}</button>
        </div>
        {spent.then(|| view! { <p class="worksheet-muted">"Restore this slot before removing it or leaving it open."</p> })}
    }.into_fresh()
}

#[component]
fn EditConversion(page: Page, item: Conversion) -> impl IntoView {
    let minimum = RwSignal::new(item.minimum);
    let source = RwSignal::new(item.source.clone());
    let conditions = RwSignal::new(item.conditions.clone());
    let busy = page.session.busy.read_only();
    let key = item.key;
    view! {
        <form class="worksheet-form" on:submit=move |event| {
            event.prevent_default();
            let _ = page.try_change(Change::Conversion(Conversion {
                key, spell: item.spell.clone(), minimum: minimum.get_untracked(),
                source: source.with_untracked(|s| s.trim().to_owned()),
                conditions: conditions.with_untracked(|s| s.trim().to_owned()),
            }), "Conversion saved.", None, false);
        }>
            <LevelSelect choices=(1..=9).collect() value=minimum label="Minimum slot level" />
            <label>"Source"<input type="text" required maxlength="100" value=source.get_untracked()
                placeholder="For example, Preferred Spell"
                on:input=move |event| {
                    source.set(event_target_value(&event));
                    page.error.update(|e| if !e.is_empty() { e.clear(); });
                } /></label>
            <label>"Conditions"<textarea maxlength="500" rows="3" prop:value=conditions.get_untracked()
                on:input=move |event| conditions.set(event_target_value(&event)) /></label>
            <button class="btn btn-primary" type="submit" disabled=busy>"Save conversion"</button>
        </form>
        {(key > 0).then(|| view! {
            <div class="worksheet-tools">
                <button class="btn" disabled=busy
                    on:click=move |_| page.pick(Purpose::Conversion(Some(key)))>"Change spell"</button>
                <button class="btn" disabled=busy
                    on:click=move |_| page.open(Screen::Confirm(Confirm::change(
                    "Remove conversion?", "This removes the reference.".into(), "Remove conversion",
                    Change::RemoveConversion(key), "Conversion removed.", None,
                )))>"Remove conversion"</button>
            </div>
        })}
    }
}

const CURE: &[&str] = &[
    "cure-light-wounds",
    "cure-moderate-wounds",
    "cure-serious-wounds",
    "cure-critical-wounds",
    "cure-light-wounds-mass",
    "cure-moderate-wounds-mass",
    "cure-serious-wounds-mass",
    "cure-critical-wounds-mass",
];
const INFLICT: &[&str] = &[
    "inflict-light-wounds",
    "inflict-moderate-wounds",
    "inflict-serious-wounds",
    "inflict-critical-wounds",
    "inflict-light-wounds-mass",
    "inflict-moderate-wounds-mass",
    "inflict-serious-wounds-mass",
    "inflict-critical-wounds-mass",
];
const SUMMON: &[&str] = &[
    "summon-natures-ally-1",
    "summon-natures-ally-2",
    "summon-natures-ally-3",
    "summon-natures-ally-4",
    "summon-natures-ally-5",
    "summon-natures-ally-6",
    "summon-natures-ally-7",
    "summon-natures-ally-8",
    "summon-natures-ally-9",
];

fn starting_list(
    page: Page,
    source: &str,
    slugs: &[&str],
    condition: &str,
    max_level: u8,
) -> Vec<Conversion> {
    page.library.with_value(|library| {
        slugs
            .iter()
            .enumerate()
            .filter_map(|(index, slug)| {
                let minimum = (index + 1) as u8;
                if minimum > max_level {
                    return None;
                }
                let spell = EntryId::parse(format!("ref/spell/{slug}")).ok()?;
                if library
                    .stub(&spell)
                    .is_none_or(|stub| stub.kind != EntryKind::Spell)
                {
                    return None;
                }
                Some(Conversion {
                    key: 0,
                    spell,
                    minimum,
                    source: source.into(),
                    conditions: condition.into(),
                })
            })
            .collect()
    })
}

#[component]
fn StartingLists(page: Page) -> impl IntoView {
    let max_level = page.sheet.with_untracked(|s| {
        s.as_ref()
            .and_then(|s| s.levels.iter().map(|l| l.number).filter(|&n| n > 0).max())
            .unwrap_or(9)
    });
    let busy = page.session.busy.read_only();
    view! {
        <p>"Add editable references from your installed library up to your highest active spell level. Existing conversions stay on the worksheet."</p>
        <div class="worksheet-tools">
            {[
                ("Cleric cure", CURE, "Use a slot eligible for cure conversion."),
                ("Cleric inflict", INFLICT, "Use a slot eligible for inflict conversion."),
                ("Druid summon", SUMMON, "Use a slot eligible for summon nature’s ally."),
            ].into_iter().map(|(source, slugs, conditions)| {
                let items = starting_list(page, source, slugs, conditions, max_level);
                let message = format!("{source} references added.");
                let empty = items.is_empty();
                view! {
                    <button class="btn" disabled=move || busy.get() || empty
                        on:click=move |_| {
                            page.change(Change::AddConversions(items.clone()), message.clone(), None, true);
                        }>{source}</button>
                }
            }).collect_view()}
        </div>
    }
}

fn review_transfer(page: Page, input: &str) -> Result<Transfer, &'static str> {
    let transfer = Transfer::parse(input)?;
    let valid = page.library.with_value(|library| {
        transfer.worksheet.spell_ids().all(|id| {
            library
                .stub(&library.canonical_target(id))
                .is_none_or(|stub| stub.kind == EntryKind::Spell)
        })
    });
    valid
        .then_some(transfer)
        .ok_or("A worksheet reference points to an entry that is not a spell.")
}

#[component]
fn TransferView(page: Page) -> impl IntoView {
    let data = page
        .sheet
        .get_untracked()
        .and_then(|s| serde_json::to_string(&Transfer::new(s)).ok());
    let input = RwSignal::new(String::new());
    view! {
        {data.map(|data| view! {
            <label class="worksheet-form">"Export worksheet"
                <textarea readonly rows="4" prop:value=data on:focus=move |event| {
                    let element: web_sys::HtmlTextAreaElement = event_target(&event);
                    element.select();
                } />
            </label>
            <p class="worksheet-muted">"Select the export text and use your device’s Copy command."</p>
        })}
        <form class="worksheet-form" on:submit=move |event| {
            event.prevent_default();
            match input.with_untracked(|input| review_transfer(page, input)) {
                Ok(transfer) => {
                    let count = transfer.worksheet.levels.len();
                    let spent = transfer.worksheet.spent();
                    page.open(Screen::Confirm(Confirm {
                        heading: "Replace this worksheet?",
                        detail: format!("The import uses {} and has {count} levels and {spent} spent slots. The current worksheet will be kept for recovery.",
                            transfer.worksheet.style.label()),
                        label: "Replace worksheet",
                        action: Accept::Import(transfer),
                    }));
                }
                Err(message) => page.error.set(message.into()),
            }
        }>
            <label>"Import worksheet data"
                <textarea spellcheck="false" rows="5" required maxlength=MAX_TRANSFER_BYTES.to_string()
                    on:input=move |event| {
                        input.set(event_target_value(&event));
                        page.error.update(|e| if !e.is_empty() { e.clear(); });
                    } />
            </label>
            <button type="submit" class="btn btn-primary" disabled=page.session.busy.read_only()>"Review import"</button>
        </form>
        <Show when=move || page.session.has_backup()>
            <button class="btn" disabled=page.session.busy.read_only()
                on:click=move |_| page.open(Screen::Confirm(Confirm {
                heading: "Restore the pre-import worksheet?",
                detail: "This replaces the current worksheet with the copy saved before the latest import.".into(),
                label: "Restore previous worksheet", action: Accept::UndoImport,
            }))>"Undo import"</button>
        </Show>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cast_iron_schema::{SpellListClass, SpellListLevel, SpellListSpell};

    fn sample_lists() -> SpellLists {
        SpellLists {
            spells: vec![SpellListSpell(
                EntryId::parse("ref/spell/bless").unwrap(),
                "Bless".into(),
            )],
            classes: vec![SpellListClass {
                name: "Cleric".into(),
                class: None,
                levels: vec![SpellListLevel {
                    level: 1,
                    spells: vec![0],
                }],
            }],
            details: Vec::new(),
        }
    }

    #[test]
    fn spell_list_options_label_spellbook_overrides_and_lower_level_choices() {
        let lists = sample_lists();
        assert_eq!(
            spell_list_options(Some(&lists), true, Some(1)),
            vec![
                (String::new(), "All spells".into()),
                (
                    super::super::reader::BOOK.into(),
                    "My spellbook · 1st level".into()
                ),
                (
                    super::super::reader::BOOK_ALL.into(),
                    "My spellbook · All levels".into()
                ),
                ("Cleric".into(), "Cleric · 1st level".into()),
                (
                    format!("{}Cleric", super::super::reader::LOWER),
                    "Cleric · 1st level or lower".into(),
                ),
            ]
        );
        assert_eq!(
            spell_list_options(Some(&lists), false, Some(2)),
            vec![
                (String::new(), "All spells".into()),
                ("Cleric".into(), "Cleric · 2nd level".into()),
                (
                    format!("{}Cleric", super::super::reader::LOWER),
                    "Cleric · 2nd level or lower".into(),
                ),
            ]
        );
        assert_eq!(
            spell_list_options(Some(&lists), true, Some(0)),
            vec![
                (String::new(), "All spells".into()),
                (
                    super::super::reader::BOOK.into(),
                    "My spellbook · Cantrips".into()
                ),
                (
                    super::super::reader::BOOK_ALL.into(),
                    "My spellbook · All levels".into()
                ),
                ("Cleric".into(), "Cleric · Cantrips".into()),
            ]
        );
        assert_eq!(
            spell_list_options(Some(&lists), true, None),
            vec![
                (String::new(), "All spells".into()),
                (super::super::reader::BOOK.into(), "My spellbook".into()),
                ("Cleric".into(), "Cleric".into()),
            ]
        );
    }
}
