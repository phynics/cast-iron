use super::reader::{Pick, Picker, Purpose, Read, ReadSpell, Review};
use super::{KeyedControls, Mode, Page, act_id, level_id, level_name};
use crate::spellcasting::{
    Change, ClassProgression, Conversion, LevelTemplate, MAX_CLASSES, MAX_COUNT,
    MAX_TRANSFER_BYTES, SlotKind, SlotNotes, Style, Transfer, Worksheet, parse_class_progression,
};
use crate::views::{fresh::IntoFresh, icons, quick_search::wrap_tab_focus, spells, util};
use cast_iron_schema::{EntryId, EntryKind, SpellLists};
use cast_iron_search::normalize;
use leptos::{prelude::*, task::spawn_local};
use wasm_bindgen::JsCast;

#[derive(Clone)]
pub(super) enum Screen {
    Setup,
    Classes,
    AddClass,
    EditClass(u32),
    FillClass(u32),
    AddLevel,
    AddSlot(u8),
    Capacity(u32, u8),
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
    RestorePrevious,
    Reset(bool),
}

fn spent_slots(count: usize) -> String {
    crate::fmt::pluralize(count, "spent slot", "spent slots")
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
                "Restore {}. Prepared and known spells stay on the worksheet.",
                spent_slots(spent)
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
                "This clears the current worksheet so you can set up a new one. To get it back, choose Transfer worksheet, then Restore previous worksheet.".into()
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
            Accept::RestorePrevious => {
                page.close();
                page.set_mode(Mode::Play);
                page.session.restore_previous();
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
    /// Whether the screen takes input that a save keeps. A search for a spell is none.
    pub(super) fn is_form(&self) -> bool {
        match self {
            Self::Setup
            | Self::AddClass
            | Self::EditClass(_)
            | Self::FillClass(_)
            | Self::AddLevel
            | Self::AddSlot(_)
            | Self::Capacity(..)
            | Self::Notes(..)
            | Self::Conversion(_)
            | Self::Transfer => true,
            Self::Classes
            | Self::Pick(_)
            | Self::Review(..)
            | Self::Read(_)
            | Self::StartingLists
            | Self::Confirm(_) => false,
        }
    }

    fn heading(&self, page: Page) -> (String, String) {
        let heading = match self {
            Self::Setup => "Set up spellcasting",
            Self::Classes => "Casting classes",
            Self::AddClass => "Add a casting class",
            Self::EditClass(id) => {
                let name = page.class_name(*id);
                return ("Edit class".into(), name);
            }
            Self::FillClass(id) => {
                let name = page.class_name(*id);
                return ("Level and slots".into(), name);
            }
            Self::AddLevel => "Add a spell level",
            Self::AddSlot(0) => "Add cantrip",
            Self::AddSlot(level) => return ("Add open slot".into(), level_name(*level)),
            Self::Capacity(class_id, level) => {
                let name = page.class_name(*class_id);
                let subtitle = if page.is_multiclass() {
                    format!("{name} · {}", level_name(*level))
                } else {
                    level_name(*level)
                };
                return ("Edit pool size".into(), subtitle);
            }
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

/// The dialog's own error line.
const ERROR_ID: &str = "worksheet-dialog-error";

#[component]
pub(super) fn Dialog(page: Page) -> impl IntoView {
    let close_or_back = move || match page.screen.get_untracked() {
        Some(Screen::Review(pick, _)) => page.open(Screen::Pick(pick)),
        _ => page.close(),
    };
    // The error stands at the top of the body, and the button that set it can be a screen below.
    util::effect(move || {
        if page.error.with(String::is_empty) {
            return;
        }
        request_animation_frame(|| {
            if let Some(alert) = web_sys::window()
                .and_then(|window| window.document())
                .and_then(|document| document.get_element_by_id(ERROR_ID))
            {
                util::scroll_nearest(&alert);
            }
        });
    });
    let put_away = move || {
        let inside = page
            .screen
            .with_untracked(|screen| matches!(screen, Some(Screen::Review(..))));
        page.back_to(u32::from(inside));
    };
    view! {
        <dialog class="quick-search worksheet-dialog" node_ref=page.dialog
            aria-labelledby="worksheet-dialog-title" aria-modal="true"
            on:cancel=move |event: web_sys::Event| { event.prevent_default(); put_away(); }
            on:close=move |_| {
                // A browser can close the dialog on a second close request without asking. After a
                // close by the page this event comes late, when a next screen may be about to show.
                if page.shown.get_value()
                    && page.dialog.get_untracked().is_some_and(|dialog| !dialog.open()) {
                    page.back_to(0);
                }
            }
            on:input=move |_| page.touched.set_value(true)
            on:change=move |_| page.touched.set_value(true)
            on:click=move |event: web_sys::MouseEvent| {
                if event.target().and_then(|target| target.dyn_into::<web_sys::Element>().ok())
                    .is_some_and(|target| target.closest(".worksheet-choice-list button").is_ok_and(|button| button.is_some())) {
                    page.touched.set_value(true);
                }
            }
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
                <h2 id="worksheet-dialog-title" tabindex="-1" autofocus>{move || page.screen.with(|s| s.as_ref().map(|s| s.heading(page).0))}</h2>
                {move || page.screen.with(|s| s.as_ref().and_then(|s| {
                    let context = s.heading(page).1;
                    (!context.is_empty()).then(|| view! { <p class="worksheet-context worksheet-muted">{context}</p> })
                }))}
                <p role="alert" class="error worksheet-alert" id=ERROR_ID>{move || page.error.get()}</p>
                {move || {
                    if let Some(body) = web_sys::window().and_then(|w| w.document())
                        .and_then(|doc| doc.get_element_by_id("worksheet-dialog-body")) {
                        body.set_scroll_top(0);
                    }
                    match page.screen.get() {
                        Some(Screen::Setup) => view! { <ClassSetup page adding=false /> }.into_fresh(),
                        Some(Screen::Classes) => view! { <ClassesView page /> }.into_fresh(),
                        Some(Screen::AddClass) => view! { <ClassSetup page adding=true /> }.into_fresh(),
                        Some(Screen::EditClass(id)) => view! { <EditClass page class_id=id /> }.into_fresh(),
                        Some(Screen::FillClass(id)) => view! { <FillClassView page class_id=id /> }.into_fresh(),
                        Some(Screen::AddLevel) => view! { <AddLevel page /> }.into_fresh(),
                        Some(Screen::AddSlot(level)) => view! { <AddSlotView page level /> }.into_fresh(),
                        Some(Screen::Capacity(class_id, level)) => view! { <Capacity page class_id level /> }.into_fresh(),
                        Some(Screen::Notes(level, key)) => view! { <Notes page level row_key=key /> }.into_fresh(),
                        Some(Screen::Pick(pick)) => view! { <Picker page pick /> }.into_fresh(),
                        Some(Screen::Review(pick, spell)) => view! { <Review page pick spell /> }.into_fresh(),
                        Some(Screen::Read(request)) => view! { <ReadSpell page request /> }.into_fresh(),
                        Some(Screen::Conversion(item)) => view! { <EditConversion page item /> }.into_fresh(),
                        Some(Screen::StartingLists) => view! { <StartingLists page /> }.into_fresh(),
                        Some(Screen::Transfer) => view! { <TransferView page /> }.into_fresh(),
                        Some(Screen::Confirm(confirm)) => view! {
                            <p>{confirm.detail.clone()}</p>
                            <button class="btn btn-primary" aria-disabled=page.session.waits() on:click=move |_| confirm.accept(page)>{confirm.label}</button>
                        }.into_fresh(),
                        None => ().into_fresh(),
                    }
                }}
            </div>
        </dialog>
    }
}

fn load_progression(
    page: Page,
    list_name: String,
    out: RwSignal<Option<ClassProgression>, LocalStorage>,
    loading: RwSignal<bool>,
    wanted: impl Fn(&str) -> bool + 'static,
    on_loaded: impl Fn(Option<&ClassProgression>) + 'static,
) {
    let class_entry = page.lists.with_untracked(|lists| {
        let lists = lists.as_deref()?;
        crate::graph::find_list(lists, &list_name)?.class.clone()
    });
    let Some(entry_id) = class_entry else {
        out.set(None);
        loading.set(false);
        on_loaded(None);
        return;
    };
    let library = page.library.get_value();
    loading.set(true);
    spawn_local(async move {
        let parsed = library
            .entry(&entry_id)
            .await
            .ok()
            .and_then(|entry| parse_class_progression(&entry));
        // The reader can choose another class while this one loads.
        if !wanted(&list_name) {
            return;
        }
        if out.try_set(parsed.clone()).is_some() {
            return;
        }
        loading.try_set(false);
        on_loaded(parsed.as_ref());
    });
}

#[derive(Clone, PartialEq, Eq)]
struct TemplateRow {
    level: u8,
    base: u8,
    bonus: u8,
    specialty: Option<SlotKind>,
}

impl From<LevelTemplate> for TemplateRow {
    fn from(t: LevelTemplate) -> Self {
        Self {
            level: t.level,
            base: t.base,
            bonus: t.bonus,
            specialty: t.specialty,
        }
    }
}

impl From<TemplateRow> for LevelTemplate {
    fn from(t: TemplateRow) -> Self {
        Self {
            level: t.level,
            base: t.base,
            bonus: t.bonus,
            specialty: t.specialty,
        }
    }
}

/// Puts the counts of `old` into the new `rows`. A level that only `old` has stays while it has a
/// slot of its own.
fn keep_counts(rows: &mut Vec<TemplateRow>, old: &[TemplateRow]) {
    for was in old {
        if let Some(row) = rows.iter_mut().find(|row| row.level == was.level) {
            row.base = was.base;
            row.bonus = was.bonus;
        } else if was.base > 0 || was.bonus > 0 {
            let at = rows
                .iter()
                .position(|row| row.level > was.level)
                .unwrap_or(rows.len());
            rows.insert(
                at,
                TemplateRow {
                    specialty: None,
                    ..was.clone()
                },
            );
        }
    }
}

#[component]
fn TemplateEditor(
    rows: RwSignal<Vec<TemplateRow>>,
    specialty: Memo<Option<SlotKind>>,
    ability_score: RwSignal<String>,
    ability_name: Signal<Option<&'static str>>,
    progression: RwSignal<Option<ClassProgression>, LocalStorage>,
    class_level: RwSignal<u8>,
) -> impl IntoView {
    let score_warning = move || {
        let score: u8 = ability_score.get().trim().parse().ok()?;
        let max_lvl = rows.with(|r| r.iter().map(|t| t.level).max())?;
        let needed = 10u8.saturating_add(max_lvl);
        (score < needed).then(|| {
            format!(
                "{} {score} is below {needed} needed for {} spells.",
                ability_name.get().unwrap_or("Ability score"),
                level_name(max_lvl)
            )
        })
    };
    view! {
        <Show when=move || rows.with(Vec::is_empty)>
            <p class="notice" role="status">{move || no_slots(progression, class_level.get())}</p>
        </Show>
        <Show when=move || !rows.with(Vec::is_empty)>
            <div class="worksheet-template-list">
                <p class="worksheet-muted">"Slots per level (editable overrides):"</p>
                {move || score_warning().map(|msg| view! { <p class="worksheet-muted">{msg}</p> })}
                <KeyedControls keys=Signal::derive(move || rows.with(|items| items.iter().map(|t| u32::from(t.level)).collect()))
                    render=Callback::new(move |key| {
                        let lvl = key as u8;
                        let current = move || rows.with(|items| items.iter().find(|t| t.level == lvl).cloned());
                        view! {
                            <div class="worksheet-template-row">
                                <span class="worksheet-template-level">{level_name(lvl)}</span>
                                <label class="worksheet-mini-field">
                                    <span>"Base"</span>
                                    <input type="number" min="0" max=MAX_COUNT.to_string()
                                        aria-label=format!("{} base slots", level_name(lvl))
                                        prop:value=move || current().map_or(0, |t| t.base).to_string()
                                        on:input=move |ev| {
                                            if let Ok(v) = event_target_value(&ev).parse::<u8>() {
                                                rows.update(|items| {
                                                    if let Some(t) = items.iter_mut().find(|t| t.level == lvl) {
                                                        t.base = v.min(MAX_COUNT);
                                                    }
                                                });
                                            }
                                        } />
                                </label>
                                <label class="worksheet-mini-field">
                                    <span>"Bonus"</span>
                                    <input type="number" min="0" max=MAX_COUNT.to_string()
                                        aria-label=format!("{} bonus slots", level_name(lvl))
                                        prop:value=move || current().map_or(0, |t| t.bonus).to_string()
                                        on:input=move |ev| {
                                            if let Ok(v) = event_target_value(&ev).parse::<u8>() {
                                                rows.update(|items| {
                                                    if let Some(t) = items.iter_mut().find(|t| t.level == lvl) {
                                                        t.bonus = v.min(MAX_COUNT);
                                                    }
                                                });
                                            }
                                        } />
                                </label>
                                <Show when=move || specialty.get().is_some()>
                                    <label class="worksheet-mini-check">
                                        <input type="checkbox"
                                            prop:checked=move || current().is_some_and(|t| t.specialty.is_some())
                                            on:change=move |ev| {
                                                let on = event_target_checked(&ev);
                                                let spec = specialty.get_untracked();
                                                rows.update(|items| {
                                                    if let Some(t) = items.iter_mut().find(|t| t.level == lvl) {
                                                        t.specialty = if on { spec } else { None };
                                                    }
                                                });
                                            } />
                                        <span>{move || specialty.get().and_then(SlotKind::badge).unwrap_or("Spec")}</span>
                                    </label>
                                </Show>
                            </div>
                        }.into_fresh()
                    })
                />
            </div>
        </Show>
    }
}

/// Why the class table fills no slots, for the form and for the error when it is sent anyway.
fn no_slots(
    progression: RwSignal<Option<ClassProgression>, LocalStorage>,
    class_level: u8,
) -> Option<String> {
    progression.with(|prog| prog.as_ref().map(|prog| prog.no_slots(class_level)))
}

/// The domain, school or spirit slot that counts for a casting style. Shared pools hold none, and
/// their form does not show the choice.
fn specialty_of(style: Style, specialty: Option<SlotKind>) -> Option<SlotKind> {
    specialty.filter(|_| style == Style::Individual)
}

#[component]
fn SpecialtyPicker(value: RwSignal<Option<SlotKind>>) -> impl IntoView {
    let options = std::iter::once(("none".to_owned(), "None".to_owned()))
        .chain(
            SlotKind::SPECIALTIES
                .into_iter()
                .map(|kind| (kind.key(), format!("{} (+1/level)", kind.label()))),
        )
        .collect::<Vec<_>>();
    view! {
        <ChoiceMenu
            label="Domain, school or spirit slot"
            options=Signal::derive(move || options.clone())
            selected=Signal::derive(move || value.get().map_or_else(|| "none".into(), SlotKind::key))
            choose=Callback::new(move |key: String| value.set(SlotKind::from_key(&key)))
        />
    }
}

/// The list that a class picks its spells from. It also names the class table that fills slots.
const CLASS_LIST: &str = "Class (spell list)";

#[component]
fn StyleChoice(value: RwSignal<Style>, picked: Callback<()>) -> impl IntoView {
    view! {
        <fieldset class="worksheet-form">
            <legend>"How do you spend slots?"</legend>
            {Style::ALL.into_iter().map(|option| {
                let explanation = match option {
                    Style::Individual => "Prepare a spell in each slot or leave it open.",
                    Style::Known => "Every known spell uses the shared pool for its level.",
                    Style::Hybrid => "Prepare today's spells, then cast from shared pools.",
                };
                view! {
                    <label class="worksheet-check">
                        <input type="radio" name="casting-style" prop:checked=move || value.get() == option
                            on:change=move |_| {
                                picked.run(());
                                value.set(option);
                            } />
                        <span><strong>{option.label()}</strong><br/><span class="worksheet-muted">{explanation}</span></span>
                    </label>
                }
            }).collect_view()}
        </fieldset>
    }
}

#[component]
fn ClassSetup(page: Page, adding: bool) -> impl IntoView {
    let blank = !adding;
    let style = RwSignal::new(Style::Individual);
    let list = RwSignal::new(String::new());
    let name = RwSignal::new(String::new());
    let book = RwSignal::new(false);
    let cantrips = RwSignal::new(true);
    let use_class_table = RwSignal::new(false);
    let class_level = RwSignal::new(1u8);
    let ability_score = RwSignal::new(String::new());
    let specialty = RwSignal::new(None::<SlotKind>);
    let progression = RwSignal::new_local(None::<ClassProgression>);
    let loading_prog = RwSignal::new(false);
    let templates = RwSignal::new(Vec::<TemplateRow>::new());

    // Manual single-level fallback fields
    let manual_level = RwSignal::new(1u8);
    let manual_count = RwSignal::new(3u8);
    let manual_bonus = RwSignal::new(0u8);
    // What the reader set stays when a class is chosen after it. Typed slots also keep the class
    // table off.
    let typed_slots = RwSignal::new(false);
    let picked_style = RwSignal::new(false);
    let picked_book = RwSignal::new(false);
    let counted = Memo::new(move |_| specialty_of(style.get(), specialty.get()));

    // `keep_typed` holds on to the counts in the form, for a change that only moves the extra slot.
    let recompute_templates = move |keep_typed: bool| {
        let score = ability_score
            .with_untracked(|s| s.trim().parse::<u8>().ok())
            .filter(|&v| (1..=99).contains(&v));
        let lvl = class_level.get_untracked().clamp(1, 20);
        let spec = counted.get_untracked();
        progression.with_untracked(|prog| {
            if let Some(prog) = prog {
                let computed: Vec<TemplateRow> = prog
                    .templates(lvl, score, spec)
                    .into_iter()
                    .map(TemplateRow::from)
                    .collect();
                templates.update(|rows| {
                    let old = std::mem::replace(rows, computed);
                    if keep_typed {
                        keep_counts(rows, &old);
                    }
                });
            } else {
                templates.set(Vec::new());
            }
        });
    };

    util::effect(move || {
        let _ = class_level.get();
        let _ = ability_score.get();
        let _ = progression.with(Option::is_some);
        if use_class_table.get() {
            recompute_templates(false);
        }
    });
    // The extra slot changes with the casting style too, so it leaves the typed counts alone.
    util::effect(move || {
        let _ = counted.get();
        if use_class_table.get_untracked() {
            recompute_templates(true);
        }
    });

    let on_pick_list = move |chosen: String| {
        let prev_list = list.get_untracked();
        list.set(chosen.clone());
        if name.with_untracked(|n| n.trim().is_empty() || n.eq_ignore_ascii_case(prev_list.trim()))
        {
            name.set(chosen.clone());
        }
        let wanted = move |name: &str| {
            list.try_with_untracked(|list| list == name)
                .unwrap_or_default()
        };
        load_progression(
            page,
            chosen,
            progression,
            loading_prog,
            wanted,
            move |prog| {
                if let Some(prog) = prog {
                    if !typed_slots.get_untracked() {
                        if !picked_style.get_untracked() {
                            style.set(prog.style);
                        }
                        if !picked_book.get_untracked() {
                            book.set(prog.show_book);
                        }
                        cantrips.set(prog.has_cantrips);
                        specialty.set(prog.default_specialty);
                        use_class_table.set(true);
                    }
                } else {
                    use_class_table.set(false);
                }
            },
        );
    };

    let ability_label =
        Signal::derive(move || progression.with(|p| p.as_ref().and_then(|p| p.ability)));
    let busy = page.session.waits();

    view! {
        <form class="worksheet-form" on:submit=move |event| {
            event.prevent_default();
            if page.session.busy.get_untracked()
                || (blank && !untrack(|| page.session.can_configure(true)))
            {
                return;
            }
            let list_val = list.get_untracked();
            let class_name = name.with_untracked(|n| {
                let t = n.trim();
                if t.is_empty() {
                    if list_val.trim().is_empty() { "Spellcaster".into() } else { list_val.clone() }
                } else {
                    t.to_owned()
                }
            });
            let show_book = book.get_untracked();
            let style_val = style.get_untracked();
            let score = ability_score
                .with_untracked(|s| s.trim().parse::<u8>().ok())
                .filter(|&v| (1..=99).contains(&v));
            let spec = counted.get_untracked();
            let level = class_level.get_untracked().clamp(1, 20);
            let from_table = use_class_table.get_untracked()
                && progression.with_untracked(Option::is_some);
            if from_table && templates.with_untracked(Vec::is_empty) {
                page.error.set(untrack(|| no_slots(progression, level)).unwrap_or_default());
                return;
            }
            let (chosen_level, chosen_templates) = if from_table {
                (
                    Some(level),
                    templates.with_untracked(|rows| {
                        rows.iter().cloned().map(LevelTemplate::from).collect::<Vec<_>>()
                    }),
                )
            } else {
                let top = manual_level.get_untracked().clamp(1, 9);
                let base = manual_count.get_untracked();
                let bonus = manual_bonus.get_untracked();
                (
                    None,
                    (1..=top)
                        .map(|lvl| LevelTemplate {
                            level: lvl,
                            base,
                            bonus,
                            specialty: spec,
                        })
                        .collect(),
                )
            };
            if !chosen_templates.iter().any(|t| t.total() > 0) {
                page.error.set("Add at least one spell slot.".into());
                return;
            }
            let include_cantrips = cantrips.get_untracked();
            if blank {
                match Worksheet::new(
                    class_name,
                    style_val,
                    list_val,
                    show_book,
                    chosen_level,
                    score,
                    spec,
                    chosen_templates,
                    include_cantrips,
                ) {
                    Ok(worksheet) => {
                        page.set_mode(Mode::Prepare);
                        page.close();
                        page.session.create(worksheet);
                    }
                    Err(message) => page.error.set(message.into()),
                }
            } else {
                let _ = page.try_change(
                    Change::AddClass {
                        name: class_name,
                        style: style_val,
                        list: list_val,
                        show_book,
                        class_level: chosen_level,
                        ability_score: score,
                        specialty: spec,
                        templates: chosen_templates,
                        cantrips: include_cantrips,
                    },
                    "Casting class added.",
                    None,
                    false,
                );
            }
        }>
            <ChoiceMenu group_classes=true label=CLASS_LIST options=Signal::derive(move || spell_lists(page, false, None))
                selected=Signal::derive(move || list.get()) choose=Callback::new(on_pick_list) />
            <p class="worksheet-muted">"Choose a class here to fill in its slots. The label below is only a name."</p>
            <label>"Class label"
                <input type="text" maxlength="60" placeholder="For example, Evoker"
                    prop:value=move || name.get()
                    on:input=move |ev| name.set(event_target_value(&ev)) />
            </label>
            <StyleChoice value=style picked=Callback::new(move |()| picked_style.set(true)) />
            <Show when=move || loading_prog.get()>
                <p class="worksheet-muted" role="status">"Loading class progression…"</p>
            </Show>
            <Show when=move || progression.with(Option::is_some)>
                <Check value=use_class_table label="Fill slots from class progression" />
            </Show>
            <Show when=move || use_class_table.get() && progression.with(Option::is_some)
                fallback=move || view! {
                    <LevelSelect choices=(1..=9).collect() value=manual_level label="Highest spell level" />
                    <Show when=move || manual_level.get() != 1>
                        <p class="worksheet-muted">{move || format!("Includes 1st through {}.", level_name(manual_level.get()))}</p>
                    </Show>
                    <div class="worksheet-inline-fields">
                        <label>{move || if style.get() == Style::Individual { "Slots" } else { "Shared slots" }}
                            <input type="number" min="0" max=MAX_COUNT.to_string() required
                                prop:value=move || manual_count.get().to_string() on:input=move |event| {
                                    if let Ok(number) = event_target_value(&event).parse() {
                                        typed_slots.set(true);
                                        manual_count.set(number);
                                    }
                                } />
                        </label>
                        <Count value=manual_bonus min=0 label=Signal::derive(|| "Ability bonus") />
                    </div>
                    <Show when=move || style.get() == Style::Individual>
                        <SpecialtyPicker value=specialty />
                    </Show>
                }>
                <div class="worksheet-inline-fields">
                    <label>"Class level"
                        <input type="number" min="1" max="20" required
                            prop:value=move || class_level.get().to_string()
                            on:input=move |ev| {
                                if let Ok(v) = event_target_value(&ev).parse::<u8>() {
                                    class_level.set(v.clamp(1, 20));
                                }
                            } />
                    </label>
                    <label>{move || ability_label.get().map_or_else(|| "Ability score".into(), |a| format!("{a} score"))}
                        <input type="number" min="1" max="99" placeholder="Optional"
                            prop:value=move || ability_score.get()
                            on:input=move |ev| ability_score.set(event_target_value(&ev)) />
                    </label>
                </div>
                <Show when=move || style.get() == Style::Individual>
                    <SpecialtyPicker value=specialty />
                </Show>
                <TemplateEditor rows=templates specialty=counted ability_score ability_name=ability_label
                    progression class_level />
            </Show>
            <Check value=cantrips label="Include reusable cantrips" />
            <label class="worksheet-check">
                <input type="checkbox" prop:checked=move || book.get()
                    on:change=move |event| {
                        picked_book.set(true);
                        book.set(event_target_checked(&event));
                    } />
                "Track a spellbook"
            </label>
            <button class="btn btn-primary" type="submit" aria-disabled=busy
                disabled=move || blank && !page.session.can_configure(true)>
                {if blank { "Create worksheet" } else { "Add class" }}
            </button>
        </form>
    }
}

#[component]
fn ClassesView(page: Page) -> impl IntoView {
    let busy = page.session.waits();
    let classes = Signal::derive(move || {
        page.sheet.with(|sheet| {
            sheet
                .iter()
                .flat_map(|sheet| sheet.classes.iter().map(|class| class.id))
                .collect::<Vec<_>>()
        })
    });
    let can_add = move || classes.with(|classes| classes.len() < MAX_CLASSES);
    view! {
        <ul class="worksheet-rows">
            <KeyedControls keys=classes
                render=Callback::new(move |id| {
                    let Some(class) = page.sheet.with_untracked(|sheet| sheet.as_ref()?.class(id).cloned()) else {
                        return ().into_fresh();
                    };
                    let summary = format!(
                        "{} · {}",
                        class.summary_label(),
                        class.style.label()
                    );
                    let meta = {
                        let mut parts = Vec::new();
                        if let Some(score) = class.ability_score {
                            parts.push(format!("Ability {score}"));
                        }
                        if let Some(spec) = class.specialty.and_then(SlotKind::badge) {
                            parts.push(format!("{spec} slot"));
                        }
                        if class.show_book {
                            parts.push("Spellbook".into());
                        }
                        parts.join(" · ")
                    };
                    view! {
                        <li class="worksheet-row">
                            <div>
                                <strong>{summary}</strong>
                                {(!meta.is_empty()).then(|| view! { <span class="worksheet-muted worksheet-note">{meta}</span> })}
                            </div>
                            <div class="worksheet-row-actions">
                                <button type="button" class="btn" aria-disabled=busy
                                    on:click=move |_| page.open(Screen::FillClass(id))>"Level and slots"</button>
                                <button type="button" class="btn" aria-disabled=busy
                                    on:click=move |_| page.open(Screen::EditClass(id))>"Edit"</button>
                            </div>
                        </li>
                    }.into_fresh()
                })
            />
        </ul>
        <div class="worksheet-tools">
            <button type="button" class="btn btn-primary" aria-disabled=busy disabled=move || !can_add()
                on:click=move |_| page.open(Screen::AddClass)>"Add casting class"</button>
            <button type="button" class="btn" aria-disabled=busy
                on:click=move |_| page.open(Screen::Confirm(Confirm::reset(true)))>"Reset worksheet"</button>
        </div>
    }
}

#[component]
fn EditClass(page: Page, class_id: u32) -> impl IntoView {
    let initial = page
        .sheet
        .with_untracked(|s| s.as_ref()?.class(class_id).cloned());
    let Some(initial) = initial else {
        return ().into_fresh();
    };
    let name = RwSignal::new(initial.name.clone());
    let list = RwSignal::new(initial.list.clone());
    let book = RwSignal::new(initial.show_book);
    let saved_style = initial.style;
    let style = RwSignal::new(saved_style);
    // Prepared slots and shared pools are stored differently, so this change converts them.
    let converts = move || (saved_style == Style::Individual) != (style.get() == Style::Individual);
    let busy = page.session.waits();
    let can_remove = move || {
        page.sheet.with(|s| {
            s.as_ref()
                .is_some_and(|s| s.classes.len() > 1 && s.class_spent(class_id) == 0)
        })
    };
    view! {
        <form class="worksheet-form" on:submit=move |event| {
            event.prevent_default();
            let trimmed = name.with_untracked(|s| s.trim().to_owned());
            if trimmed.is_empty() {
                page.error.set("Enter a class label.".into());
                return;
            }
            let _ = page.try_change(
                Change::UpdateClass {
                    class_id,
                    name: trimmed,
                    style: style.get_untracked(),
                    list: list.get_untracked(),
                    show_book: book.get_untracked(),
                },
                "Class settings saved.",
                None,
                style.get_untracked() != saved_style,
            );
        }>
            <label>"Class label"
                <input type="text" required maxlength="60"
                    prop:value=move || name.get()
                    on:input=move |ev| name.set(event_target_value(&ev)) />
            </label>
            <ChoiceMenu group_classes=true label=CLASS_LIST options=Signal::derive(move || spell_lists(page, false, None))
                selected=Signal::derive(move || list.get()) choose=Callback::new(move |v| list.set(v)) />
            <StyleChoice value=style picked=Callback::new(|()| ()) />
            <Show when=converts>
                <p class="worksheet-muted">{move || if style.get() == Style::Individual {
                    "Each known spell takes a slot of its own. Open slots fill the rest."
                } else {
                    "Your slots become shared pools of the same size. Your spells and spent slots stay."
                }}</p>
            </Show>
            <Check value=book label="Track a spellbook" />
            <button type="submit" class="btn btn-primary" aria-disabled=busy>"Save"</button>
        </form>
        <div class="worksheet-tools">
            <button type="button" class="btn" aria-disabled=busy
                on:click=move |_| page.open(Screen::FillClass(class_id))>"Level and slots"</button>
            <Show when=move || page.is_multiclass()>
                <button type="button" class="btn" aria-disabled=busy disabled=move || !can_remove()
                    on:click=move |_| page.open(Screen::Confirm(Confirm::change(
                        "Remove this class?",
                        "This removes the class and all of its slots from the worksheet.".into(),
                        "Remove class",
                        Change::RemoveClass(class_id),
                        "Class removed.",
                        Some("worksheet-heading".into()),
                    )))>"Remove class"</button>
            </Show>
        </div>
    }
    .into_fresh()
}

#[component]
fn FillClassView(page: Page, class_id: u32) -> impl IntoView {
    let initial = page
        .sheet
        .with_untracked(|s| s.as_ref()?.class(class_id).cloned());
    let Some(initial) = initial else {
        return ().into_fresh();
    };
    let class_level = RwSignal::new(initial.class_level.unwrap_or(1));
    let ability_score = RwSignal::new(
        initial
            .ability_score
            .map(|s| s.to_string())
            .unwrap_or_default(),
    );
    let specialty = RwSignal::new(initial.specialty);
    let cantrips = RwSignal::new(
        page.sheet
            .with_untracked(|s| s.as_ref().is_some_and(|s| s.level(0).is_some())),
    );
    let progression = RwSignal::new_local(None::<ClassProgression>);
    let loading = RwSignal::new(false);
    let templates = RwSignal::new(Vec::<TemplateRow>::new());
    let style = initial.style;
    let counted = Memo::new(move |_| specialty_of(style, specialty.get()));

    let list_name = if initial.list.is_empty() {
        initial.name.clone()
    } else {
        initial.list.clone()
    };
    load_progression(
        page,
        list_name,
        progression,
        loading,
        |_| true,
        move |prog| {
            if let Some(prog) = prog {
                if specialty.get_untracked().is_none() && initial.class_level.is_none() {
                    specialty.set(prog.default_specialty);
                }
                if prog.has_cantrips {
                    cantrips.set(true);
                }
            }
        },
    );

    util::effect(move || {
        let lvl = class_level.get().clamp(1, 20);
        let score = ability_score
            .with(|s| s.trim().parse::<u8>().ok())
            .filter(|&v| (1..=99).contains(&v));
        let spec = counted.get();
        progression.with(|prog| {
            if let Some(prog) = prog {
                templates.set(
                    prog.templates(lvl, score, spec)
                        .into_iter()
                        .map(TemplateRow::from)
                        .collect(),
                );
            }
        });
    });

    let ability_label =
        Signal::derive(move || progression.with(|p| p.as_ref().and_then(|p| p.ability)));
    let busy = page.session.waits();

    view! {
        <p class="worksheet-muted">"One-time fill from the class table. Existing prepared spells and spent slots are kept."</p>
        <Show when=move || loading.get()>
            <p class="worksheet-muted" role="status">"Loading class progression…"</p>
        </Show>
        <Show when=move || !loading.get() && progression.with(Option::is_none)>
            <p class="notice">"This class has no printed spells-per-day table. Add or edit spell levels manually."</p>
        </Show>
        <Show when=move || progression.with(Option::is_some)>
            <form class="worksheet-form" on:submit=move |ev| {
                ev.prevent_default();
                let score = ability_score
                    .with_untracked(|s| s.trim().parse::<u8>().ok())
                    .filter(|&v| (1..=99).contains(&v));
                let chosen = templates.with_untracked(|rows| {
                    rows.iter().cloned().map(LevelTemplate::from).collect::<Vec<_>>()
                });
                if chosen.is_empty() {
                    let level = class_level.get_untracked().clamp(1, 20);
                    page.error.set(untrack(|| no_slots(progression, level)).unwrap_or_default());
                    return;
                }
                if !chosen.iter().any(|t| t.total() > 0) {
                    page.error.set("At least one spell level must have slots.".into());
                    return;
                }
                let _ = page.try_change(
                    Change::FillClass {
                        class_id,
                        class_level: Some(class_level.get_untracked().clamp(1, 20)),
                        ability_score: score,
                        specialty: counted.get_untracked(),
                        templates: chosen,
                        cantrips: cantrips.get_untracked(),
                    },
                    "Class slots filled.",
                    None,
                    true,
                );
            }>
                <div class="worksheet-inline-fields">
                    <label>"Class level"
                        <input type="number" min="1" max="20" required
                            prop:value=move || class_level.get().to_string()
                            on:input=move |ev| {
                                if let Ok(v) = event_target_value(&ev).parse::<u8>() {
                                    class_level.set(v.clamp(1, 20));
                                }
                            } />
                    </label>
                    <label>{move || ability_label.get().map_or_else(|| "Ability score".into(), |a| format!("{a} score"))}
                        <input type="number" min="1" max="99" placeholder="Optional"
                            prop:value=move || ability_score.get()
                            on:input=move |ev| ability_score.set(event_target_value(&ev)) />
                    </label>
                </div>
                <Show when=move || style == Style::Individual>
                    <SpecialtyPicker value=specialty />
                </Show>
                <TemplateEditor rows=templates specialty=counted ability_score ability_name=ability_label
                    progression class_level />
                <Check value=cantrips label="Include reusable cantrips" />
                <button type="submit" class="btn btn-primary" aria-disabled=busy>"Apply slots"</button>
            </form>
        </Show>
    }
    .into_fresh()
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
        let (common, other) = spells::picker_groups(lists);
        for class in common.into_iter().chain(other) {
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

#[component]
pub(super) fn FilterField(
    #[prop(into)] label: String,
    value: Signal<String>,
    change: Callback<String>,
) -> impl IntoView {
    let placeholder = label.clone();
    view! {
        <input type="search" aria-label=label placeholder=placeholder autocomplete="off"
            prop:value=move || value.get()
            on:input=move |event| change.run(event_target_value(&event)) />
    }
}

fn move_choice(list: &web_sys::Element, origin: Option<&web_sys::Element>, key: &str) {
    let Ok(buttons) = list.query_selector_all("button") else {
        return;
    };
    let count = buttons.length();
    if count == 0 {
        return;
    }
    let current = origin.and_then(|origin| {
        (0..count).find(|&index| {
            buttons
                .item(index)
                .is_some_and(|button| button.is_same_node(Some(origin)))
        })
    });
    let index = match key {
        "Home" => 0,
        "End" => count - 1,
        "ArrowUp" => (current.unwrap_or(0) + count - 1) % count,
        _ => current.map_or(0, |index| (index + 1) % count),
    };
    if let Some(button) = buttons
        .item(index)
        .and_then(|node| node.dyn_into::<web_sys::HtmlElement>().ok())
    {
        let _ = button.focus();
    }
}

/// An in-flow choice list, like the app's directory filters. Creating a native select
/// dynamically makes WebKit try to apply an inline style inside the control under our CSP.
#[component]
pub(super) fn ChoiceMenu(
    label: &'static str,
    options: Signal<Vec<(String, String)>>,
    selected: Signal<String>,
    choose: Callback<String>,
    #[prop(optional)] group_classes: bool,
) -> impl IntoView {
    let options = Memo::new(move |_| options.get());
    let find_label = move || {
        if group_classes {
            "Find a class".to_owned()
        } else {
            format!("Find a {}", label.to_lowercase())
        }
    };
    let open = RwSignal::new(false);
    let query = RwSignal::new(String::new());
    let trigger = NodeRef::<leptos::html::Button>::new();
    let list = NodeRef::<leptos::html::Div>::new();
    let dismiss = move || {
        open.set(false);
        query.set(String::new());
        if let Some(trigger) = trigger.get_untracked() {
            let _ = trigger.focus();
        }
    };
    let open_menu = move |arrow: Option<String>| {
        open.set(true);
        request_animation_frame(move || {
            if open.try_get_untracked() != Some(true) {
                return;
            }
            if let Some(list) = list.try_get_untracked().flatten() {
                if let Some(key) = arrow {
                    move_choice(&list, None, &key);
                } else if let Some(target) = list
                    .parent_element()
                    .and_then(|parent| {
                        parent
                            .query_selector("input, .worksheet-choice-list [aria-pressed=true]")
                            .ok()
                            .flatten()
                    })
                    .and_then(|target| target.dyn_into::<web_sys::HtmlElement>().ok())
                {
                    let _ = target.focus();
                } else {
                    move_choice(&list, None, "ArrowDown");
                }
            }
        });
    };
    let filtered = Memo::new(move |_| {
        let needle = query.with(|query| normalize(query));
        options.with(|options| {
            options
                .iter()
                .filter(|(_, title)| needle.is_empty() || normalize(title).contains(&needle))
                .cloned()
                .collect::<Vec<_>>()
        })
    });
    view! {
        <div class="worksheet-choice" on:keydown=move |event: web_sys::KeyboardEvent| {
            let key = event.key();
            if key == "Escape" && open.get_untracked() {
                event.stop_propagation();
                event.prevent_default();
                dismiss();
            } else if matches!(key.as_str(), "ArrowDown" | "ArrowUp" | "Home" | "End" | "Enter") {
                let origin = event.target().and_then(|el| el.dyn_into::<web_sys::Element>().ok());
                let matches = |selector| origin.as_ref().is_some_and(|el| el.matches(selector).unwrap_or(false));
                if (matches!(key.as_str(), "Home" | "End") && !matches(".worksheet-choice-list button"))
                    || (key == "Enter" && !matches("input")) {
                    return;
                }
                event.prevent_default();
                if open.get_untracked() {
                    if let Some(list) = list.get_untracked() {
                        move_choice(&list, origin.as_ref(), &key);
                    }
                } else {
                    open_menu(Some(key));
                }
            }
        }>
            <button type="button" class="btn worksheet-choice-trigger" node_ref=trigger aria-expanded=move || open.get().to_string()
                on:click=move |_| {
                    if open.get_untracked() { dismiss(); } else { open_menu(None); }
                }>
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
                {icons::chevron_down("worksheet-choice-chevron")}
            </button>
            <Show when=move || open.get()>
                <Show when=move || options.with(|options| options.len() > 10)>
                    <FilterField label=find_label() value=Signal::derive(move || query.get())
                        change=Callback::new(move |value| query.set(value)) />
                    <p role="status" class="sr-only">{move || filtered.with(|rows|
                        crate::fmt::pluralize(rows.len(), "choice", "choices"))}</p>
                </Show>
                <div class="worksheet-choice-list" role="group" aria-label=label node_ref=list>
                    <Show when=move || filtered.with(Vec::is_empty)>
                        <p class="worksheet-muted">"No matching choices."</p>
                    </Show>
                    {move || {
                        let mut previous = None;
                        filtered.get().into_iter().map(|(key, name)| {
                            let class = key.strip_prefix(super::reader::LOWER).unwrap_or(&key);
                            let group = if !group_classes || key.is_empty() || class.starts_with('#') {
                                None
                            } else if spells::COMMON_CLASSES.iter().any(|name| class.eq_ignore_ascii_case(name)) {
                                Some("Common classes")
                            } else {
                                Some("Other classes")
                            };
                            let heading = if group != previous { group } else { None };
                            previous = group;
                            let pressed = key.clone();
                            view! {
                                {heading.map(|heading| view! { <p class="worksheet-choice-group">{heading}</p> })}
                                <button type="button" class="quick-search-row worksheet-result"
                                    aria-pressed=move || selected.with(|value| pressed.eq_ignore_ascii_case(value.trim()).to_string())
                                    on:click=move |_| {
                                        choose.run(key.clone());
                                        dismiss();
                                    }>{name}{icons::choice_check()}</button>
                            }
                        }).collect_view()
                    }}
                </div>
            </Show>
        </div>
    }
}

#[component]
fn ClassSelect(page: Page, value: RwSignal<u32>, label: &'static str) -> impl IntoView {
    let options = Signal::derive(move || {
        page.sheet.with(|s| {
            s.as_ref()
                .map(|s| {
                    s.classes
                        .iter()
                        .map(|c| (c.id.to_string(), c.summary_label()))
                        .collect()
                })
                .unwrap_or_default()
        })
    });
    view! {
        <ChoiceMenu
            label
            options
            selected=Signal::derive(move || value.get().to_string())
            choose=Callback::new(move |key: String| {
                if let Ok(id) = key.parse() {
                    value.set(id);
                }
            })
        />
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
                prop:value=move || value.get().to_string() on:input=move |event| {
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
    let first_class = page
        .sheet
        .with_untracked(|s| s.as_ref().map_or(0, |s| s.primary_class().id));
    let class_id = RwSignal::new(first_class);
    let choices: Vec<_> = (1..=9).chain([0]).collect();
    let default_level = page.sheet.with_untracked(|s| {
        (1..=9)
            .chain([0])
            .find(|n| s.as_ref().is_some_and(|s| s.level(*n).is_none()))
            .unwrap_or(1)
    });
    let level = RwSignal::new(default_level);
    let count = RwSignal::new(3);
    let bonus = RwSignal::new(0);
    let specialty = RwSignal::new(None::<SlotKind>);
    let busy = page.session.waits();
    let is_individual = move || {
        page.sheet.with(|s| {
            s.as_ref()
                .is_some_and(|s| s.class_is_individual(class_id.get(), level.get()))
        })
    };
    view! {
        <form class="worksheet-form" on:submit=move |event| {
            event.prevent_default();
            let number = level.get_untracked();
            let _ = page.try_change(
                Change::AddLevel {
                    class_id: class_id.get_untracked(),
                    number,
                    capacity: count.get_untracked(),
                    bonus: bonus.get_untracked(),
                    specialty: if is_individual() { specialty.get_untracked() } else { None },
                },
                "Spell level added.",
                Some(level_id(number)),
                false,
            );
        }>
            <Show when=move || page.is_multiclass()>
                <ClassSelect page value=class_id label="Class" />
            </Show>
            <LevelSelect choices value=level label="Spell level" />
            <Show when=move || level.get() != 0>
                <div class="worksheet-inline-fields">
                    <Count value=count min=0 label=Signal::derive(move || if is_individual() { "Base slots" } else { "Shared slots" }) />
                    <Count value=bonus min=0 label=Signal::derive(|| "Ability bonus") />
                </div>
                <Show when=is_individual>
                    <SpecialtyPicker value=specialty />
                </Show>
            </Show>
            <button type="submit" class="btn btn-primary" aria-disabled=busy>"Add spell level"</button>
        </form>
    }
}

#[component]
fn AddSlotView(page: Page, level: u8) -> impl IntoView {
    // Every class can have cantrips. Only a prepared class has slots to add one by one.
    let fits = move |style: Style| level == 0 || style == Style::Individual;
    let first_class = page.sheet.with_untracked(|s| {
        s.as_ref()
            .and_then(|s| s.classes.iter().find(|c| fits(c.style)))
            .map_or(0, |c| c.id)
    });
    let class_id = RwSignal::new(first_class);
    let kind = RwSignal::new(SlotKind::Standard);
    let busy = page.session.waits();
    let kind_options = SlotKind::ALL
        .into_iter()
        .map(|k| (k.key(), k.label().to_owned()))
        .collect::<Vec<_>>();
    let class_options = Signal::derive(move || {
        page.sheet.with(|s| {
            s.as_ref()
                .map(|s| {
                    s.classes
                        .iter()
                        .filter(|c| fits(c.style))
                        .map(|c| (c.id.to_string(), c.summary_label()))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        })
    });
    view! {
        <form class="worksheet-form" on:submit=move |ev| {
            ev.prevent_default();
            if level == 0 {
                if let Some(sheet) = page.sheet.get_untracked() {
                    let purpose = Purpose::Row { class_id: class_id.get_untracked(), number: 0, row: None };
                    page.open(Screen::Pick(Pick::new(purpose, &sheet)));
                }
                return;
            }
            let _ = page.try_change(
                Change::AddRow {
                    class_id: class_id.get_untracked(),
                    number: level,
                    spell: None,
                    kind: kind.get_untracked(),
                },
                "Open slot added.",
                None,
                false,
            );
        }>
            <Show when=move || class_options.with(|c| c.len() > 1)>
                <ChoiceMenu
                    label="Class"
                    options=class_options
                    selected=Signal::derive(move || class_id.get().to_string())
                    choose=Callback::new(move |k: String| {
                        if let Ok(id) = k.parse() { class_id.set(id); }
                    })
                />
            </Show>
            {(level != 0).then(|| view! {
                <ChoiceMenu
                    label="Slot type"
                    options=Signal::derive(move || kind_options.clone())
                    selected=Signal::derive(move || kind.get().key())
                    choose=Callback::new(move |k: String| {
                        kind.set(SlotKind::from_key(&k).unwrap_or_default());
                    })
                />
            })}
            <button type="submit" class="btn btn-primary" aria-disabled=busy>
                {if level == 0 { "Choose a cantrip" } else { "Add open slot" }}
            </button>
        </form>
    }
}

#[component]
fn Capacity(page: Page, class_id: u32, level: u8) -> impl IntoView {
    let (total, used, initial_bonus) = page.sheet.with_untracked(|s| {
        s.as_ref()
            .and_then(|s| s.level(level))
            .and_then(|l| l.pool(class_id))
            .map_or((0, 0, 0), |p| (p.capacity, p.used, p.bonus))
    });
    let count = RwSignal::new(total);
    let bonus = RwSignal::new(initial_bonus);
    let busy = page.session.waits();
    view! {
        <form class="worksheet-form" on:submit=move |event| {
            event.prevent_default();
            let _ = page.try_change(
                Change::Capacity {
                    class_id,
                    number: level,
                    total: count.get_untracked(),
                    bonus: bonus.get_untracked(),
                },
                "Pool size saved.",
                None,
                false,
            );
        }>
            <div class="worksheet-inline-fields">
                <Count value=count min=used label=Signal::derive(|| "Shared slots") />
                <Count value=bonus min=0 label=Signal::derive(|| "Ability bonus") />
            </div>
            <p class="worksheet-muted">"Keep at least as many slots as you have spent."</p>
            <button type="submit" class="btn btn-primary" aria-disabled=busy>"Save pool size"</button>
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
        let individual = worksheet.class_is_individual(row.class_id, level);
        Some((row, individual, level == 0 && worksheet.is_multiclass()))
    });
    let Some((row, individual, choose_class)) = saved else {
        return ().into_fresh();
    };
    let class_id = RwSignal::new(row.class_id);
    let kind = RwSignal::new(row.notes.kind);
    let label = RwSignal::new(row.notes.label);
    let lock = RwSignal::new(row.notes.nonconvertible);
    let busy = page.session.waits();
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
    let kind_options = SlotKind::ALL
        .into_iter()
        .map(|k| (k.key(), k.label().to_owned()))
        .collect::<Vec<_>>();
    view! {
        <p>{title}</p>
        <form class="worksheet-form" on:submit=move |event| {
            event.prevent_default();
            let _ = page.try_change(Change::Notes {
                number: level,
                key: row_key,
                notes: SlotNotes {
                    kind: kind.get_untracked(),
                    label: label.with_untracked(|s| s.trim().to_owned()),
                    nonconvertible: lock.get_untracked(),
                },
                class_id: choose_class.then(|| class_id.get_untracked()),
            }, "Row updated.", Some(act_id(row_key)), false);
        }>
            {choose_class.then(|| view! { <ClassSelect page value=class_id label="Class" /> })}
            {individual.then(|| view! {
                <ChoiceMenu
                    label="Slot type"
                    options=Signal::derive(move || kind_options.clone())
                    selected=Signal::derive(move || kind.get().key())
                    choose=Callback::new(move |k: String| {
                        let next = SlotKind::from_key(&k).unwrap_or_default();
                        kind.set(next);
                        if next == SlotKind::Domain {
                            lock.set(true);
                        }
                    })
                />
            })}
            <label>{if individual { "Slot label" } else { "Spell note" }}<input type="text" value=label.get_untracked() maxlength="100"
                on:input=move |event| label.set(event_target_value(&event)) /></label>
            {individual.then(|| view! { <Check value=lock label="Mark as nonconvertible" /> })}
            <button type="submit" class="btn btn-primary" aria-disabled=busy>"Save row"</button>
        </form>
        <div class="worksheet-tools">
            {(individual && assigned && !spent).then(|| view! {
                <button class="btn" aria-disabled=busy
                    on:click=move |_| page.change(Change::LeaveOpen(level, row_key),
                    "Slot left open.", Some(act_id(row_key)), true)>"Leave slot open"</button>
            })}
            <button class="btn" aria-disabled=busy disabled=spent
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
    let busy = page.session.waits();
    let (key, class_id, open) = (item.key, item.class_id, item.open);
    let current_spell = item.spell.clone();
    view! {
        <form class="worksheet-form" on:submit=move |event| {
            event.prevent_default();
            let _ = page.try_change(Change::Conversion(Conversion {
                key, spell: item.spell.clone(), minimum: minimum.get_untracked(),
                source: source.with_untracked(|s| s.trim().to_owned()),
                conditions: conditions.with_untracked(|s| s.trim().to_owned()),
                class_id, open,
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
            <button class="btn btn-primary" type="submit" aria-disabled=busy>"Save conversion"</button>
        </form>
        {(key > 0).then(|| view! {
            <div class="worksheet-tools">
                <button class="btn" aria-disabled=busy
                    on:click=move |event| page.pick(event, Purpose::Conversion(Some(Conversion {
                        key,
                        spell: current_spell.clone(),
                        minimum: minimum.get_untracked(),
                        source: source.get_untracked(),
                        conditions: conditions.get_untracked(),
                        class_id,
                        open,
                    })))>"Change spell"</button>
                <button class="btn" aria-disabled=busy
                    on:click=move |_| page.open(Screen::Confirm(Confirm::change(
                    "Remove conversion?", "This removes the reference.".into(), "Remove conversion",
                    Change::RemoveConversion(key), "Conversion removed.", Some("worksheet-conversions".into()),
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
                    class_id: None,
                    open: false,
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
    let busy = page.session.waits();
    view! {
        <p>"Add the spells that a cleric or druid can cast in place of a prepared spell, up to your highest spell level. You can edit each one. The conversions you already have stay."</p>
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
                    <button class="btn" aria-disabled=busy disabled=empty
                        on:click=move |_| {
                            page.change(Change::AddConversions(items.clone()), message.clone(), None, true);
                        }>{source}</button>
                }
            }).collect_view()}
        </div>
    }
}

fn review_transfer(page: Page, input: &str) -> Result<Transfer, &'static str> {
    let mut transfer = Transfer::parse(input)?;
    page.library.with_value(|library| {
        transfer.canonicalize_spells(|id| {
            let spell = library.canonical_target(id);
            if library
                .stub(&spell)
                .is_some_and(|stub| stub.kind != EntryKind::Spell)
            {
                return Err("A worksheet reference points to an entry that is not a spell.");
            }
            Ok(spell)
        })
    })?;
    Ok(transfer)
}

fn restore_previous(page: Page) -> Confirm {
    let mut detail = match untrack(|| page.session.backup_roster()) {
        Some(roster) => format!("This opens {roster}."),
        None => "This removes the worksheet from the page.".into(),
    };
    if let Some(current) = page
        .sheet
        .with_untracked(|sheet| sheet.as_ref().map(Worksheet::roster_summary))
    {
        detail.push_str(&format!(
            " The current worksheet, {current}, is kept, so you can switch back."
        ));
    }
    Confirm {
        heading: "Restore the previous worksheet?",
        detail,
        label: "Restore",
        action: Accept::RestorePrevious,
    }
}

#[component]
fn TransferView(page: Page) -> impl IntoView {
    let data = page
        .sheet
        .get_untracked()
        .and_then(|s| serde_json::to_string(&Transfer::new(s)).ok());
    let input = RwSignal::new(String::new());
    let copied = RwSignal::new("");
    view! {
        {data.map(|data| {
            let export = StoredValue::new(data.clone());
            view! {
            <label class="worksheet-form">"Export worksheet"
                <textarea readonly rows="4" prop:value=data on:focus=move |event| {
                    let element: web_sys::HtmlTextAreaElement = event_target(&event);
                    element.select();
                } />
            </label>
            <button class="btn" on:click=move |_| {
                let data = export.get_value();
                copied.set("");
                spawn_local(async move {
                    let message = if crate::js::copy_text(&data).await.is_ok() {
                        "Worksheet copied."
                    } else {
                        "Could not copy. Select the export text and use your device’s Copy command."
                    };
                    copied.try_set(message);
                });
            }>"Copy"</button>
            <p class="worksheet-muted worksheet-alert" role="status">{copied}</p>
        }})}
        <form class="worksheet-form" on:submit=move |event| {
            event.prevent_default();
            match input.with_untracked(|input| review_transfer(page, input)) {
                Ok(transfer) => {
                    let count = transfer.worksheet.levels.len();
                    let spent = transfer.worksheet.spent();
                    let classes = transfer.worksheet.roster_summary();
                    let styles = transfer
                        .worksheet
                        .classes
                        .iter()
                        .map(|c| c.style.label())
                        .collect::<Vec<_>>()
                        .join(", ");
                    page.open(Screen::Confirm(Confirm {
                        heading: "Replace this worksheet?",
                        detail: format!("The import ({classes} · {styles}) has {} and {}. The current worksheet will be kept for recovery.",
                            crate::fmt::pluralize(count, "level", "levels"), spent_slots(spent)),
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
            <button type="submit" class="btn btn-primary" aria-disabled=page.session.waits() disabled=move || !page.aliases_ready.get()>"Review import"</button>
        </form>
        <Show when=move || page.session.has_backup()>
            <p class="worksheet-muted">{move || match page.session.backup_roster() {
                Some(roster) => format!("Previous worksheet: {roster}. The latest reset, import or restore replaced it."),
                None => "The page had no worksheet before the latest import or restore.".into(),
            }}</p>
            <button class="btn" aria-disabled=page.session.waits()
                on:click=move |_| page.open(Screen::Confirm(restore_previous(page)))>"Restore previous worksheet"</button>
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
    fn a_style_change_keeps_the_typed_counts_of_each_level() {
        let row = |level, base, bonus, specialty| TemplateRow {
            level,
            base,
            bonus,
            specialty,
        };
        let domain = Some(SlotKind::Domain);
        let shape = |rows: &[TemplateRow]| -> Vec<_> {
            rows.iter()
                .map(|t| (t.level, t.base, t.bonus, t.specialty))
                .collect()
        };
        // The domain slot goes: 1st level keeps its typed 6. 2nd level had the domain slot alone and
        // goes too. The reader typed a slot at 3rd level, so that level stays.
        let old = [
            row(1, 6, 1, domain),
            row(2, 0, 0, domain),
            row(3, 2, 0, domain),
        ];
        let mut rows = vec![row(1, 3, 1, None), row(4, 1, 0, None)];
        keep_counts(&mut rows, &old);
        assert_eq!(
            shape(&rows),
            [(1, 6, 1, None), (3, 2, 0, None), (4, 1, 0, None)]
        );
        // The domain slot comes: a level that only it opens appears.
        let mut rows = vec![row(1, 3, 1, domain), row(2, 0, 0, domain)];
        keep_counts(&mut rows, &[row(1, 6, 1, None)]);
        assert_eq!(shape(&rows), [(1, 6, 1, domain), (2, 0, 0, domain)]);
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
                    "Cleric · 1st level or lower".into()
                ),
            ]
        );
    }
}
