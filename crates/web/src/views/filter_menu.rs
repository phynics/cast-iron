//! The filter menu: one button that opens an in-flow panel of choices, for a filter group that
//! is too large for a row of pills (DESIGN.md, "Filter menu").
//!
//! The panel is not a dialog. It sits in the page under the filter row, so the page keeps its
//! scroll and the phone's keyboard cannot cover it, and it needs no focus trap. Every choice is
//! a link to the filtered list, so the route stays the only state: choosing navigates, Back
//! undoes it. The rules for the labels and the find field are plain functions, tested natively.
//!
//! A multi-select menu ([`MultiFilterMenuPanel`]) is the same button and panel with checkbox rows.
//! The panel stays open while the reader ticks several rows. List pages put each choice in
//! history. A casting keeps its choices in the sheet so Back still closes one sheet.

use crate::fmt;
use crate::ui_language::{UiLanguage, use_ui_language};
use crate::views::discovery_language::label as ui_label;
use crate::views::discovery_language::{facet as ui_facet, facet_matches, translate as ui_text};
use crate::views::icons;
use crate::views::util::scroll_nearest;
use cast_iron_search::normalize;
use leptos::prelude::*;
use std::cell::Cell;
use wasm_bindgen::JsCast;

/// A group with more options than this gets a find field.
pub const FIND_THRESHOLD: usize = 10;

/// What a menu says about itself, in the words of its group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuSpec {
    /// The facet field the menu filters, such as `feat_type`.
    pub field: &'static str,
    /// The word before the value on the button: `Type`.
    pub group: &'static str,
    /// The first choice, and the button's value while nothing is chosen: `All types`.
    pub all_label: &'static str,
    /// The find field's name and placeholder: `Find a type`.
    pub find_label: &'static str,
    /// The accessible name of the list of choices: `Feat type`.
    pub list_label: &'static str,
    /// How the find status counts the choices: `type`, `types`.
    pub singular: &'static str,
    pub plural: &'static str,
}

/// One choice. `href` is the filtered list; `count` is how many entries it holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuOption {
    pub value: String,
    pub label: String,
    pub count: u32,
    pub href: String,
}

pub fn needs_find(options: usize) -> bool {
    options > FIND_THRESHOLD
}

/// The option for the route's value. The index compares values without regard to case, so a
/// shared link with `combat` finds `Combat`.
pub fn current_option<'a>(
    options: &'a [MenuOption],
    value: Option<&str>,
) -> Option<&'a MenuOption> {
    let value = value?;
    options
        .iter()
        .find(|option| option.value.eq_ignore_ascii_case(value))
}

/// The options whose label contains `query`, folded as the search folds text, in their given order.
fn matching<'a>(
    language: UiLanguage,
    field: &str,
    options: &'a [MenuOption],
    query: &str,
) -> Vec<&'a MenuOption> {
    let query = normalize(query);
    options
        .iter()
        .filter(|option| facet_matches(language, field, &option.label, &query))
        .collect()
}

/// The find field's status line: `38 types`, or what to do when nothing matches.
pub fn find_status(language: UiLanguage, spec: &MenuSpec, shown: usize, query: &str) -> String {
    if shown == 0 {
        let query = query.trim();
        match language {
            UiLanguage::English => format!("No {} match \"{query}\".", spec.plural),
            UiLanguage::German => format!("Keine Treffer für „{query}“."),
        }
    } else {
        format!(
            "{} {}",
            fmt::count(shown),
            if shown == 1 {
                ui_text(language, spec.singular)
            } else {
                ui_text(language, spec.plural)
            }
        )
    }
}

/// One row of a multi-select menu: the value the route carries, its label and its count.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MultiOption {
    pub value: String,
    pub label: String,
    pub count: usize,
}

/// The button's text of a multi-select menu: `School: All schools`, `School: Evocation` for one
/// choice, `School: 2 chosen` for more. `labels` are the labels of the chosen rows.
pub fn multi_trigger_text(language: UiLanguage, spec: &MenuSpec, labels: &[String]) -> String {
    let group = ui_text(language, spec.group);
    // A run of ratings is a range, which says more than how many were ticked.
    if spec.field == "cr"
        && let Some(range) = crate::rating::range_label(labels)
    {
        return format!("{group}: {range}");
    }
    match labels {
        [] => format!("{group}: {}", ui_text(language, spec.all_label)),
        [one] => format!("{group}: {}", ui_facet(language, spec.field, one)),
        many => format!(
            "{group}: {} {}",
            fmt::count(many.len()),
            language.text("chosen", "ausgewählt")
        ),
    }
}

/// A row's accessible name: the group, the label, and the count when there is one: `CR 10, 4
/// creatures`, `School Evocation, 12 spells`. The group comes first so a reader of a screen reader
/// hears which menu a bare value such as `10` belongs to. `count` is `None` while counts load.
pub fn row_name(
    language: UiLanguage,
    spec: &MenuSpec,
    label: &str,
    count: Option<usize>,
    noun: (&str, &str),
) -> String {
    let group = ui_text(language, spec.group);
    let label = ui_facet(language, spec.field, label);
    match count {
        Some(n) => format!(
            "{group} {label}, {}",
            fmt::pluralize(n, ui_text(language, noun.0), ui_text(language, noun.1))
        ),
        None => format!("{group} {label}"),
    }
}

/// The chosen values with `value` ticked or unticked. A new choice goes last, so the route lists
/// the choices in the order they were made; values compare without regard to case, and a new
/// choice keeps the case it was given (a facet value such as `CR 1/2` is not a slug).
pub fn toggled_choice(chosen: &[String], value: &str) -> Vec<String> {
    if chosen.iter().any(|c| c.eq_ignore_ascii_case(value)) {
        chosen
            .iter()
            .filter(|c| !c.eq_ignore_ascii_case(value))
            .cloned()
            .collect()
    } else {
        let mut next = chosen.to_vec();
        next.push(value.to_string());
        next
    }
}

// ---- focus after a choice ---------------------------------------------------------------

thread_local! {
    /// Set when a choice is made, so the list page that the choice opens puts focus on that
    /// menu's button. The field names the menu: a page with two menus must focus only the one
    /// that changed. The page is rebuilt for the new route, so the request has to outlive it.
    static FOCUS_BUTTON_NEXT: Cell<Option<&'static str>> = const { Cell::new(None) };
}

/// Reads and clears the field of the menu whose choice opened the page. Call it once, when the
/// list page is built, so a request that nothing used cannot reach a later page.
pub fn take_focus_request() -> Option<&'static str> {
    FOCUS_BUTTON_NEXT.with(Cell::take)
}

fn request_focus(field: &'static str) {
    FOCUS_BUTTON_NEXT.with(|slot| slot.set(Some(field)));
}

pub(crate) fn button_id(spec: &MenuSpec) -> String {
    format!("filter-btn-{}", spec.field)
}

pub(crate) fn panel_id(spec: &MenuSpec) -> String {
    format!("filter-panel-{}", spec.field)
}

pub(crate) fn find_id(spec: &MenuSpec) -> String {
    format!("filter-find-{}", spec.field)
}

pub(crate) fn focus_without_scroll(id: &str) {
    let Some(element) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.get_element_by_id(id))
        .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
    else {
        return;
    };
    let options = web_sys::FocusOptions::new();
    options.set_prevent_scroll(true);
    let _ = element.focus_with_options(&options);
}

/// Focuses `id` in a panel that has just opened and scrolls it into view. A panel opens under its
/// button, so at the end of a short view nothing but the chevron would show that it did (#979).
fn open_at(id: &str) {
    focus_without_scroll(id);
    if let Some(element) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.get_element_by_id(id))
    {
        scroll_nearest(&element);
    }
}

/// Focuses `id` after the browser has painted twice. The route frame moves focus to the page
/// in the first frame after a route change, and the button must be focused after that.
fn focus_by_id_later(id: String) {
    let ticket = crate::focus_guard::FocusTicket::take();
    request_animation_frame(move || {
        request_animation_frame(move || {
            if ticket.verdict() != crate::focus_guard::Verdict::Stale
                && !ticket.reader_moved_focus()
            {
                focus_without_scroll(&id);
            }
        });
    });
}

/// Whether the panel is open, and the text in its find field. Local to the list page: a new
/// route builds a new page, which starts closed.
#[derive(Clone, Copy)]
pub struct MenuState {
    pub(crate) open: RwSignal<bool>,
    pub(crate) query: RwSignal<String>,
}

impl MenuState {
    pub fn new() -> Self {
        Self {
            open: RwSignal::new(false),
            query: RwSignal::new(String::new()),
        }
    }

    /// Closes the panel, wherever the focus is.
    pub(crate) fn close(self) {
        self.open.set(false);
        self.query.set(String::new());
    }

    /// Closes the panel and puts focus back on its button.
    pub(crate) fn dismiss(self, spec: &MenuSpec) {
        self.close();
        focus_without_scroll(&button_id(spec));
    }
}

/// Keeps one panel of a filter row open: a menu that opens closes the others. The panels stand under
/// the row one after another, so a second one would open below the first and out of view (#976).
pub fn one_open(menus: &[MenuState]) {
    for (i, menu) in menus.iter().enumerate() {
        let open = menu.open;
        let mut others = menus.to_vec();
        others.remove(i);
        crate::views::util::effect(move || {
            if open.get() {
                for other in &others {
                    if other.open.get_untracked() {
                        other.close();
                    }
                }
            }
        });
    }
}

impl Default for MenuState {
    fn default() -> Self {
        Self::new()
    }
}

/// Closes `menu` when `pick`, the route's choice for it, changes under it (a choice, Back or
/// Forward), and drops the focus request that the choice's link left. A list page that a choice
/// does not rebuild never reads that request, so it is read here. The first run only reads `pick`.
pub fn dismiss_on_change(menu: MenuState, spec: MenuSpec, pick: Box<dyn Fn() -> Option<String>>) {
    Effect::new(move |previous: Option<Option<String>>| {
        let now = pick();
        if previous.is_some_and(|before| before != now) {
            take_focus_request();
            if menu.open.get_untracked() {
                menu.dismiss(&spec);
            }
        }
        now
    });
}

/// A button's text in the two parts that a narrow button chooses between, and whether it keeps the
/// first. A value says more than its group (`All alignments`, `Neutral Good`), but a number needs
/// the group (`Alignment: 2`). The parts together are always the whole text.
fn split_label(text: &str) -> (String, String, bool) {
    let Some(colon) = text.find(": ") else {
        return (String::new(), text.to_string(), false);
    };
    let value = colon + 2;
    let number = text[value..]
        .strip_suffix(" chosen")
        .or_else(|| text[value..].strip_suffix(" ausgewählt"))
        .filter(|number| {
            number
                .chars()
                .all(|digit| digit.is_ascii_digit() || digit == ',')
        });
    let at = number.map_or(value, |number| value + number.len());
    (text[..at].into(), text[at..].into(), number.is_some())
}

/// The button. Its whole text is its accessible name, also where a narrow button shows a part of
/// it (`split_label`). `text` is `None` while the choices
/// load, which disables it.
#[component]
pub fn FilterMenuButton(
    spec: MenuSpec,
    state: MenuState,
    #[prop(into)] text: Signal<Option<String>>,
    narrowed: Signal<bool>,
    /// True when a choice just opened this page: take focus, so the reader keeps their place.
    focus: bool,
    /// The button shows its group alone while nothing is chosen: `CR` for `CR: All CRs`.
    #[prop(optional)]
    short: bool,
) -> impl IntoView {
    if focus {
        // The button is disabled while the choices load, and a disabled button cannot take focus.
        let mut done = false;
        crate::views::util::effect(move || {
            if done {
                return;
            }
            if text.with(Option::is_some) {
                focus_by_id_later(button_id(&spec));
                done = true;
            }
        });
    }
    let language = use_ui_language();
    let label =
        Memo::new(move |_| {
            let language = language.get();
            let group = ui_text(language, spec.group);
            let whole = text.get();
            if short && !narrowed.get() {
                // `Choose several` names no group.
                let words = whole.filter(|text| !text.starts_with(group));
                return split_label(words.as_deref().unwrap_or(group));
            }
            split_label(&whole.unwrap_or_else(|| {
                format!("{group}: {}", language.text("Loading…", "Wird geladen …"))
            }))
        });
    view! {
        <button
            id=button_id(&spec)
            type="button"
            class="filter-btn"
            class:filter-btn-on=move || narrowed.get()
            aria-expanded=move || state.open.get().to_string()
            aria-controls=panel_id(&spec)
            // The whole text where the button shows a part of it.
            aria-label=move || short.then(|| text.get()).flatten()
            disabled=move || text.with(Option::is_none)
            on:click=move |_| {
                if state.open.get_untracked() {
                    state.open.set(false);
                    state.query.set(String::new());
                } else {
                    state.open.set(true);
                }
            }
            on:keydown=move |event| {
                if event.key() == "Escape" && state.open.get_untracked() {
                    event.prevent_default();
                    state.dismiss(&spec);
                }
            }
        >
            <span class="filter-btn-text" class:filter-btn-count=move || label.with(|label| label.2)>
                <span>
                    <span>{move || label.with(|label| label.0.clone())}</span>
                    <wbr />
                    <span>{move || label.with(|label| label.1.clone())}</span>
                </span>
            </span>
            {icons::chevron_down("filter-btn-chevron")}
        </button>
    }
}

/// A menu's button in its `filter-menu` cell of the filter row, with no focus request. A list page
/// builds each of its buttons through this one function.
pub fn menu_button(
    spec: MenuSpec,
    state: MenuState,
    text: Signal<Option<String>>,
    narrowed: Signal<bool>,
) -> AnyView {
    view! {
        <div class="filter-menu">
            <FilterMenuButton spec state text narrowed focus=false short=true />
        </div>
    }
    .into_any()
}

/// A single-choice panel of a list page, from the choices that the page worked out.
pub fn menu_panel(
    spec: MenuSpec,
    state: MenuState,
    options: Vec<MenuOption>,
    current: Option<String>,
    all_href: String,
) -> AnyView {
    view! { <FilterMenuPanel spec state options current all_href /> }.into_any()
}

/// The panel under the filter row: the find field above ten options, then the choices.
#[component]
pub fn FilterMenuPanel(
    spec: MenuSpec,
    state: MenuState,
    options: Vec<MenuOption>,
    /// The route's value, if the list is narrowed.
    current: Option<String>,
    /// The unfiltered list.
    all_href: String,
) -> impl IntoView {
    let language = use_ui_language();
    let find = needs_find(options.len());
    let current_value = current
        .as_deref()
        .and_then(|value| current_option(&options, Some(value)))
        .map(|option| option.value.clone());
    let options = crate::views::util::Shared::new(options);

    // Opening puts focus in the find field, or on the current choice when there is no field.
    crate::views::util::effect(move || {
        if state.open.get() {
            let target = if find {
                find_id(&spec)
            } else {
                format!("{}-current", panel_id(&spec))
            };
            request_animation_frame(move || open_at(&target));
        }
    });

    // A value the library lacks leaves no row current: the list is empty, not "all".
    let all_current = current.is_none();
    let check = icons::choice_check;
    let row = {
        let current_value = current_value.clone();
        move |option: &MenuOption| {
            let is_current = current_value.as_deref() == Some(option.value.as_str());
            let label = ui_facet(language.get(), spec.field, &option.label).to_owned();
            let name = format!("{label}, {}", fmt::count(option.count));
            view! {
                <li>
                    <a
                        class="choice-row"
                        href=option.href.clone()
                        id=is_current.then(|| format!("{}-current", panel_id(&spec)))
                        aria-current=is_current.then_some("true")
                        aria-label=name
                        on:click=move |event| choose(event, is_current, state, &spec)
                    >
                        <span class="choice-label">{label}</span>
                        <span class="choice-count">{fmt::count(option.count)}</span>
                        {is_current.then(check)}
                    </a>
                </li>
            }
        }
    };
    let rows = {
        let options = options.clone();
        move || {
            let query = state.query.get();
            let shown = matching(language.get(), spec.field, &options, &query);
            shown.into_iter().map(&row).collect_view()
        }
    };
    let status = {
        let options = options.clone();
        move || {
            let query = state.query.get();
            find_status(
                language.get(),
                &spec,
                matching(language.get(), spec.field, &options, &query).len(),
                &query,
            )
        }
    };
    let none_match = {
        let options = options.clone();
        move || matching(language.get(), spec.field, &options, &state.query.get()).is_empty()
    };
    let all_row = move || {
        state.query.with(|query| query.trim().is_empty()).then(|| {
            let id = all_current.then(|| format!("{}-current", panel_id(&spec)));
            view! {
                <li>
                    <a
                        class="choice-row"
                        href=all_href.clone()
                        id=id
                        aria-current=all_current.then_some("true")
                        on:click=move |event| choose(event, all_current, state, &spec)
                    >
                        <span class="choice-label">{ui_label(spec.all_label)}</span>
                        {all_current.then(check)}
                    </a>
                </li>
            }
        })
    };

    let find = find.then(|| FindProps {
        status: Signal::derive(status),
        none_match: Signal::derive(none_match),
    });
    panel_shell(
        spec,
        state,
        None,
        find,
        "",
        view! { {all_row} {rows} }.into_any(),
    )
}

/// What the find field of a panel shows: its status line, and whether no choice matches.
struct FindProps {
    status: Signal<String>,
    none_match: Signal<bool>,
}

/// The panel that both menus share: the `div` that hides while the menu is shut and closes it on
/// Escape, any controls that `lead`, the find field (`find` is `None` for a short list), an optional hint, and
/// the list of choices.
fn panel_shell(
    spec: MenuSpec,
    state: MenuState,
    lead: Option<AnyView>,
    find: Option<FindProps>,
    hint: &'static str,
    items: AnyView,
) -> AnyView {
    let hint_id = format!("filter-hint-{}", spec.field);
    view! {
        <div
            id=panel_id(&spec)
            class="filter-panel"
            hidden=move || !state.open.get()
            on:keydown=move |event| {
                if event.key() == "Escape" {
                    event.prevent_default();
                    state.dismiss(&spec);
                }
            }
        >
            {lead}
            {find.map(|FindProps { status, none_match }| {
                // As `Show` did: the button is rebuilt when the answer changes, not on every keystroke.
                let none_match = Memo::new(move |_| none_match.get());
                view! {
                <div class="filter-find">
                    <input
                        id=find_id(&spec)
                        type="search"
                        class="filter-find-input"
                        placeholder=ui_label(spec.find_label)
                        aria-label=ui_label(spec.find_label)
                        autocomplete="off"
                        autocapitalize="off"
                        spellcheck="false"
                        enterkeyhint="search"
                        prop:value=move || state.query.get()
                        on:input=move |event| state.query.set(event_target_value(&event))
                    />
                    <p class="filter-find-status" role="status">{move || status.get()}</p>
                    {move || none_match.get().then(|| view! {
                        <button type="button" class="filter-find-clear"
                            on:click=move |_| {
                                state.query.set(String::new());
                                focus_without_scroll(&find_id(&spec));
                            }>{ui_label("Clear")}</button>
                    })}
                </div>
                }
            })}
            {(!hint.is_empty()).then(|| view! {
                <p class="hint filter-panel-hint" id=hint_id.clone()>{ui_label(hint)}</p>
            })}
            <ul class="choice-list" aria-label=ui_label(spec.list_label)
                aria-describedby=(!hint.is_empty()).then_some(hint_id)>{items}</ul>
        </div>
    }
    .into_any()
}

/// The multi-select panel under the filter row: an `All` action, then one checkbox row per option,
/// each with its count. A tick calls `on_change` with the new set of values.
/// Above ten options a find field narrows the rows by label (the nine
/// schools of a spell list have none).
#[component]
pub fn MultiFilterMenuPanel(
    spec: MenuSpec,
    state: MenuState,
    options: Vec<MultiOption>,
    /// The values the route chooses now.
    chosen: Signal<Vec<String>>,
    /// The list with nothing chosen. A signal, because the page's other state, such as a name
    /// filter, changes under the open panel.
    /// Without an address, clear via the same callback as the checkboxes.
    #[prop(optional_no_strip, into)]
    all_href: Option<Signal<String>>,
    /// What a row's count counts, for its accessible name: `spell`, `spells`.
    count_noun: (&'static str, &'static str),
    on_change: Callback<Vec<String>>,
    /// Live counts by value, for a page whose counts follow its results. The rows are not
    /// rebuilt when a count changes, so a ticked row keeps focus. `None` for a value says the
    /// count is not known yet: the row shows no count. Without it the rows use `options`.
    #[prop(optional)]
    count_of: Option<Callback<String, Option<usize>>>,
    /// One sentence above the rows that says how several choices combine. Empty for none.
    #[prop(optional)]
    hint: &'static str,
    /// Controls above the rows that set many of them at once, such as a range. It takes the place
    /// of the find field.
    #[prop(optional_no_strip)]
    lead: Option<AnyView>,
) -> impl IntoView {
    let language = use_ui_language();
    let all_id = format!("{}-all", panel_id(&spec));
    // Above ten options the panel has a find field, as a single-choice menu does.
    let find = needs_find(options.len()) && lead.is_none();
    // Opening puts focus in the find field, on a leading control, on the first ticked row, or on `All`.
    crate::views::util::effect({
        let all_id = all_id.clone();
        move || {
            if state.open.get() {
                // A pending name edit may replace the URL without closing this panel.
                // Compare focus directly: a tap can leave it on the body in Safari.
                let before = document().active_element();
                let all_id = all_id.clone();
                request_animation_frame(move || {
                    // A reader who already reached a checkbox keeps it.
                    if state.open.try_get_untracked() != Some(true)
                        || document().active_element() != before
                    {
                        return;
                    }
                    if find {
                        open_at(&find_id(&spec));
                    } else {
                        focus_first_checked(&panel_id(&spec), &all_id);
                    }
                });
            }
        }
    });
    let options = crate::views::util::Shared::new(options);
    let matches = {
        let options = options.clone();
        move || -> Vec<MultiOption> {
            let query = normalize(&state.query.get());
            let language = language.get();
            options
                .iter()
                .filter(|option| facet_matches(language, spec.field, &option.label, &query))
                .cloned()
                .collect()
        }
    };
    let rows = {
        let matches = matches.clone();
        move || {
            matches()
                .into_iter()
                .map(|option| {
                    let value = option.value.clone();
                    let for_checked = option.value.clone();
                    let for_count = option.value.clone();
                    let (label, fallback) = (option.label.clone(), option.count);
                    // The count the row shows: the live one, or the one it was built with.
                    let count = Signal::derive(move || match count_of {
                        Some(live) => live.run(for_count.clone()),
                        None => Some(fallback),
                    });
                    let name = {
                        let label = label.clone();
                        move || row_name(language.get(), &spec, &label, count.get(), count_noun)
                    };
                    view! {
                        <li>
                            <label class="choice-row" class:choice-empty=move || count.get() == Some(0)>
                                <input
                                    type="checkbox"
                                    aria-label=name
                                    prop:checked=move || {
                                        chosen.with(|c| c.iter().any(|v| v.eq_ignore_ascii_case(&for_checked)))
                                    }
                                    on:change=move |_| on_change.run(toggled_choice(&chosen.get_untracked(), &value))
                                />
                                <span class="choice-label">{ui_facet(language.get(), spec.field, &label).to_owned()}</span>
                                <span class="choice-count">{move || count.get().map(fmt::count)}</span>
                            </label>
                        </li>
                    }
                })
                .collect_view()
        }
    };
    let status = {
        let matches = matches.clone();
        move || find_status(language.get(), &spec, matches().len(), &state.query.get())
    };
    let none_match = move || matches().is_empty();
    let none_chosen = move || chosen.with(Vec::is_empty);
    let find = find.then(|| FindProps {
        status: Signal::derive(status),
        none_match: Signal::derive(none_match),
    });
    let label = view! {
        <span class="choice-box" aria-hidden="true">
            {move || none_chosen().then(icons::choice_check)}
        </span>
        <span class="choice-label">{ui_label(spec.all_label)}</span>
    };
    let all = if let Some(href) = all_href {
        view! {
            <a class="choice-row" id=all_id href=move || href.get()
                aria-current=move || none_chosen().then_some("true")
                on:click=move |event| {
                    if none_chosen() {
                        event.prevent_default();
                        state.dismiss(&spec);
                    }
                }>{label}</a>
        }
        .into_any()
    } else {
        view! {
            <button type="button" class="choice-row" id=all_id
                aria-current=move || none_chosen().then_some("true")
                on:click=move |_| {
                    on_change.run(Vec::new());
                    state.dismiss(&spec);
                }>{label}</button>
        }
        .into_any()
    };
    let items = view! { <li>{all}</li>{rows} };
    panel_shell(spec, state, lead, find, hint, items.into_any())
}

/// Focuses the first control that leads the panel, else its first ticked checkbox, else the element
/// `fallback`, and scrolls it into view as [`open_at`] does.
fn focus_first_checked(panel: &str, fallback: &str) {
    let ticked = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| {
            document
                .query_selector(&format!("#{panel} select, #{panel} input:checked"))
                .ok()
                .flatten()
        })
        .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok());
    match ticked {
        Some(element) => {
            let options = web_sys::FocusOptions::new();
            options.set_prevent_scroll(true);
            let _ = element.focus_with_options(&options);
            scroll_nearest(&element);
        }
        None => open_at(fallback),
    }
}

/// A click on a choice. The current choice only closes the panel (its link would not change the
/// route). Any other choice navigates, and asks the new page to focus the button.
fn choose(event: web_sys::MouseEvent, is_current: bool, state: MenuState, spec: &MenuSpec) {
    if is_current {
        event.prevent_default();
        state.dismiss(spec);
    } else {
        request_focus(spec.field);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TYPE: MenuSpec = MenuSpec {
        field: "feat_type",
        group: "Type",
        all_label: "All types",
        find_label: "Find a type",
        list_label: "Feat type",
        singular: "type",
        plural: "types",
    };

    fn option(value: &str, count: u32) -> MenuOption {
        MenuOption {
            value: value.into(),
            label: value.into(),
            count,
            href: format!("#/browse/kind/feat?facet=feat_type:{value}"),
        }
    }

    fn options() -> Vec<MenuOption> {
        vec![
            option("Combat", 1324),
            option("Critical", 28),
            option("Combination", 7),
            option("General", 600),
        ]
    }

    #[test]
    fn a_find_field_appears_above_ten_options() {
        assert!(!needs_find(0));
        assert!(!needs_find(10));
        assert!(needs_find(11));
    }

    #[test]
    fn a_shared_link_finds_the_option_whatever_its_case() {
        let options = options();
        assert_eq!(
            current_option(&options, Some("combat")).map(|o| o.value.as_str()),
            Some("Combat")
        );
        assert_eq!(current_option(&options, Some("Missing")), None);
        assert_eq!(current_option(&options, None), None);
    }

    #[test]
    fn typing_narrows_the_options_by_label_and_keeps_their_order() {
        let options = options();
        let labels = |query: &str| -> Vec<&str> {
            matching(UiLanguage::English, "feat_type", &options, query)
                .into_iter()
                .map(|o| o.label.as_str())
                .collect()
        };
        assert_eq!(labels(""), ["Combat", "Critical", "Combination", "General"]);
        assert_eq!(labels("comb"), ["Combat", "Combination"]);
        assert_eq!(labels("  CRIT "), ["Critical"]);
        assert_eq!(labels("ral"), ["General"]);
        let creed = [option("Hunter's Creed", 3)];
        assert_eq!(
            matching(UiLanguage::English, "feat_type", &creed, "hunter\u{2019}s").len(),
            1
        );
        assert!(labels("xyz").is_empty());
    }

    #[test]
    fn a_multi_select_button_names_one_choice_and_counts_several() {
        let schools = MenuSpec {
            field: "school",
            group: "School",
            all_label: "All schools",
            find_label: "Find a school",
            list_label: "Spell school",
            singular: "school",
            plural: "schools",
        };
        let one = |label: &str| vec![label.to_string()];
        assert_eq!(
            multi_trigger_text(UiLanguage::English, &schools, &[]),
            "School: All schools"
        );
        assert_eq!(
            multi_trigger_text(UiLanguage::English, &schools, &one("Evocation")),
            "School: Evocation"
        );
        let two = ["Evocation".to_string(), "Illusion".to_string()];
        assert_eq!(
            multi_trigger_text(UiLanguage::English, &schools, &two),
            "School: 2 chosen"
        );
        for (text, head, tail, first) in [
            ("School: 2 chosen", "School: 2", " chosen", true),
            ("School: All schools", "School: ", "All schools", false),
            ("Domain: The chosen", "Domain: ", "The chosen", false),
            ("Loading", "", "Loading", false),
        ] {
            assert_eq!(split_label(text), (head.into(), tail.into(), first));
        }
        // Ratings without a gap read as a range.
        let cr = MenuSpec {
            field: "cr",
            group: "CR",
            ..schools
        };
        let of = |values: &[&str]| values.iter().map(|v| v.to_string()).collect::<Vec<_>>();
        assert_eq!(
            multi_trigger_text(UiLanguage::English, &cr, &of(&["6", "5"])),
            "CR: 5 to 6"
        );
        assert_eq!(
            multi_trigger_text(UiLanguage::English, &cr, &of(&["5", "7"])),
            "CR: 2 chosen"
        );
    }

    #[test]
    fn ticking_a_row_adds_it_last_and_ticking_it_again_removes_it() {
        let chosen = vec!["evocation".to_string()];
        assert_eq!(
            toggled_choice(&chosen, "illusion"),
            ["evocation", "illusion"]
        );
        assert_eq!(toggled_choice(&chosen, "Evocation"), Vec::<String>::new());
        // A new choice keeps its case: a value such as `CR 1/2` is not a slug.
        assert_eq!(toggled_choice(&[], "Illusion"), ["Illusion"]);
        assert_eq!(
            toggled_choice(&["Combat".to_string()], "combat"),
            Vec::<String>::new()
        );
    }

    #[test]
    fn a_row_is_named_with_its_group_label_and_count() {
        let cr = MenuSpec {
            field: "cr",
            group: "CR",
            all_label: "All CRs",
            find_label: "Find a CR",
            list_label: "Challenge rating",
            singular: "rating",
            plural: "ratings",
        };
        let noun = ("creature", "creatures");
        assert_eq!(
            row_name(UiLanguage::English, &cr, "10", Some(4), noun),
            "CR 10, 4 creatures"
        );
        assert_eq!(
            row_name(UiLanguage::English, &cr, "1/2", Some(1), noun),
            "CR 1/2, 1 creature"
        );
        assert_eq!(
            row_name(UiLanguage::English, &cr, "10", Some(1234), noun),
            "CR 10, 1,234 creatures"
        );
        assert_eq!(
            row_name(UiLanguage::English, &cr, "10", Some(0), noun),
            "CR 10, 0 creatures"
        );
        // While counts load the row has a name and no count.
        assert_eq!(
            row_name(UiLanguage::English, &cr, "10", None, noun),
            "CR 10"
        );
    }

    #[test]
    fn the_status_counts_the_choices_or_says_none_match() {
        assert_eq!(find_status(UiLanguage::English, &TYPE, 38, ""), "38 types");
        assert_eq!(find_status(UiLanguage::English, &TYPE, 1, "crit"), "1 type");
        assert_eq!(
            find_status(UiLanguage::English, &TYPE, 1234, ""),
            "1,234 types"
        );
        assert_eq!(
            find_status(UiLanguage::English, &TYPE, 0, " xyz "),
            "No types match \"xyz\"."
        );
    }
}
