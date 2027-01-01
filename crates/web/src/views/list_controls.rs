//! The controls of a list that filters in place (#1182, #1041): the strip of one field above the
//! list, and one row with the name field and the filters.
//!
//! The parts read and write the same state as the menus of `filter_menu`: the choices, the name and
//! the order are the route's. From 64rem the strip is a column beside the list and each filter is a
//! menu in the row. Below that the filters stand in one sheet, whose choices are a draft until
//! `Show N`: a choice of three values is then one history entry, and the list does not move behind
//! the sheet.

pub(super) mod creatures;

use crate::facets::{facet_label, sort_facet_pairs};
use crate::fmt;
use crate::list_filter::RowFacets;
use crate::rating;
use crate::route::{self, GroupKey, ListSort, Route, push};
use crate::ui_language::{UiLanguage, use_ui_language};
use crate::views::categories;
use crate::views::discovery_language::label as ui_label;
use crate::views::discovery_language::{
    facet as ui_facet, facet_matches, group_heading as ui_group_heading, translate as ui_text,
};
use crate::views::filter_menu::{
    MenuSpec, MenuState, MultiFilterMenuPanel, MultiOption, button_id, focus_without_scroll,
    menu_button, multi_trigger_text, needs_find, one_open, panel_id, row_name, toggled_choice,
};
use crate::views::fresh::IntoFresh as _;
use crate::views::live_list::{
    Facets, LoadedFacets, RouteWith, sort_label, sort_select, with_choices,
};
use crate::views::tool::{Close, Opener, Row, Sheet, Sheets, button, on, pressed, rows};
use crate::views::util::{Shared, reveal_current};
use crate::views::{icons, list_choices};
use cast_iron_search::normalize;
use leptos::prelude::*;

/// The element that a new choice of the strip goes back to: the strip and the list.
pub(crate) const LIST_ID: &str = "list-parts";
/// The title of the page. It takes the focus when the opener of a sheet has gone.
pub(crate) const TITLE_ID: &str = "list-title";

/// A strip with more values than this can hold a name that the reader looks for, not one that
/// describes many entries, so it goes A to Z.
const BY_COUNT_LIMIT: usize = 12;

/// The state of the list, and the address of any other state.
#[derive(Clone)]
pub(crate) struct Controls {
    /// What the counts count: `creature`, `creatures`.
    pub noun: (&'static str, &'static str),
    pub facets: LoadedFacets,
    pub applied: Memo<Facets>,
    pub name: Memo<String>,
    pub sort: Memo<ListSort>,
    /// Which rows the name leaves.
    pub named: Memo<Vec<bool>>,
    pub route_with: RouteWith,
}

/// The chosen values of one field.
fn chosen_in(facets: &Facets, field: &str) -> Vec<String> {
    facets
        .iter()
        .filter(|(name, _)| name == field)
        .map(|(_, value)| value.clone())
        .collect()
}

/// The row data shared by routed lists and menus in a tool sheet.
#[derive(Clone, Copy)]
pub(super) struct MenuFields {
    pub facets: LoadedFacets,
    pub named: Memo<Vec<bool>>,
    pub applied: Memo<Facets>,
    pub noun: (&'static str, &'static str),
}

impl MenuFields {
    fn read<T>(&self, read: impl FnOnce(&RowFacets) -> T) -> Option<T> {
        self.facets.with(|loaded| match loaded {
            Some(Ok(facets)) => Some(read(facets)),
            _ => None,
        })
    }

    /// The values of a field with their labels, in the order of the field. Every rating of the
    /// scale is one, so that a range reads without gaps, and so is a chosen value that no row has:
    /// the reader can clear it.
    fn options(&self, field: &str, chosen: &[String]) -> Vec<(String, String)> {
        let mut values: Vec<(String, u32)> = self
            .read(|facets| {
                let values = facets.values(field).iter();
                values.map(|value| (value.value.clone(), 0)).collect()
            })
            .unwrap_or_default();
        let scale = (field == "cr" && !values.is_empty())
            .then(|| rating::SCALE.iter().map(|rating| rating.to_string()));
        for value in scale.into_iter().flatten().chain(chosen.iter().cloned()) {
            if !values
                .iter()
                .any(|(known, _)| known.eq_ignore_ascii_case(&value))
            {
                values.push((value, 0));
            }
        }
        sort_facet_pairs(field, &mut values);
        values
            .into_iter()
            .map(|(value, _)| (value.clone(), facet_label(field, &value)))
            .collect()
    }

    fn holds(&self, field: &str) -> bool {
        // Keep a sole book in the filter data for incoming links, but don't offer
        // a menu with no choice unless the reader needs it to clear a selection.
        self.read(|facets| facets.values(field).len() > usize::from(field == "book"))
            .unwrap_or(false)
            || (field == "book" && self.applied.with(|a| a.iter().any(|(k, _)| k == field)))
    }

    /// The rows of each value of `field` under `choices`: what one more tick adds.
    fn counts(&self, field: &str, choices: &Facets) -> Vec<(String, usize)> {
        self.named.with(|named| {
            self.read(|facets| facets.counts(field, choices, named))
                .unwrap_or_default()
        })
    }

    fn rows(&self, choices: &Facets) -> usize {
        self.named
            .with(|named| self.read(|facets| facets.rows(choices, named).len()))
            .unwrap_or(0)
    }
}

impl Controls {
    fn fields(&self) -> MenuFields {
        MenuFields {
            facets: self.facets,
            named: self.named,
            applied: self.applied,
            noun: self.noun,
        }
    }

    fn push(&self, choices: Facets, sort: ListSort) {
        push(&(*self.route_with)(
            choices,
            self.name.get_untracked(),
            sort,
        ));
    }

    fn choose(&self, field: &str, values: &[String]) {
        let choices = self
            .applied
            .with_untracked(|a| with_choices(a, field, values));
        self.push(choices, self.sort.get_untracked());
    }

    fn href(&self, field: &str, values: &[String]) -> String {
        let choices = self.applied.with(|a| with_choices(a, field, values));
        (*self.route_with)(choices, self.name.get(), self.sort.get()).href()
    }
}

// ---- the strip --------------------------------------------------------------------------

/// The frame of a strip: a row that scrolls sideways, and a column beside the list from 64rem.
/// `track` says when another item is current.
pub(crate) fn strip_frame(
    label: String,
    class: &'static str,
    items: AnyView,
    track: Signal<()>,
) -> AnyView {
    let row = NodeRef::<leptos::html::Ul>::new();
    reveal_current(row, move || track.track());
    view! {
        <nav class=["book-strip list-strip", class].join(" ") aria-label=label>
            <ul class="opt-chips" node_ref=row>{items}</ul>
        </nav>
    }
    .into_any()
}

/// One item of a strip. `count` is live, and an item without rows stays in its place.
pub(crate) fn strip_item(
    label: AnyView,
    count: Signal<usize>,
    noun: (&'static str, &'static str),
    href: Signal<String>,
    current: Signal<bool>,
) -> AnyView {
    view! {
        <li>
            <a class="jump" class:choice-empty=move || count.get() == 0 href=move || href.get()
                aria-current=move || current.get().then_some("true") on:click=|_| back_to_list()>
                <span>{label}</span>" "
                <span class="jump-count" aria-hidden="true">{move || fmt::count(count.get())}</span>
                <span class="sr-only">{move || fmt::pluralize(count.get(), noun.0, noun.1)}</span>
            </a>
        </li>
    }
    .into_any()
}

/// Shows the first rows of the new list under the strip, when the page is scrolled past them. It
/// waits for the frame that follows the new address, which keeps the page where it is.
fn back_to_list() {
    request_animation_frame(|| {
        request_animation_frame(|| {
            let list = document().get_element_by_id(LIST_ID);
            if list.is_some_and(|list| list.get_bounding_client_rect().top() < 0.0) {
                route::scroll_to_anchor(LIST_ID);
            }
        });
    });
}

/// Puts the values of a field in an order of their own.
pub(crate) type Ordered = fn(&[String]) -> Vec<String>;

/// The strip of the field `spec` with `All` first. The values with most rows come next; a long
/// strip goes A to Z.
pub(crate) fn field_strip(
    controls: &Controls,
    spec: MenuSpec,
    ordered: Option<Ordered>,
) -> AnyView {
    let language = use_ui_language();
    let chosen = {
        let applied = controls.applied;
        Memo::new(move |_| applied.with(|applied| chosen_in(applied, spec.field)))
    };
    let counts = {
        let controls = controls.fields();
        let applied = controls.applied;
        Memo::new(move |_| applied.with(|applied| controls.counts(spec.field, applied)))
    };
    let all = {
        let controls = controls.fields();
        Signal::derive(move || {
            let others = controls.applied.with(|a| with_choices(a, spec.field, &[]));
            // The name alone needs no index, so the first number is there with the page.
            if others.is_empty() {
                return (controls.named).with(|named| named.iter().filter(|on| **on).count());
            }
            controls.rows(&others)
        })
    };
    let href = |values: Vec<String>| {
        let controls = controls.clone();
        Signal::derive(move || controls.href(spec.field, &values))
    };
    let first = strip_item(
        ui_label("All").into_any(),
        all,
        controls.noun,
        href(Vec::new()),
        Signal::derive(move || chosen.with(Vec::is_empty)),
    );
    let rest = {
        let controls = controls.clone();
        move || {
            let held: Vec<(String, usize)> = controls
                .fields()
                .read(|facets| {
                    let values = facets.values(spec.field).iter();
                    values
                        .map(|value| (value.value.clone(), value.rows.len()))
                        .collect()
                })
                .unwrap_or_default();
            let order: Vec<String> = match ordered {
                Some(ordered) => {
                    let values: Vec<String> = held.into_iter().map(|(value, _)| value).collect();
                    ordered(&values)
                }
                None => {
                    let by_name = held.len() > BY_COUNT_LIMIT
                        && spec.field != "feat_type"
                        && spec.field != "creature_type";
                    let mut held = held;
                    cast_iron_sort::sort_by_cached_key(&mut held, |(value, n)| {
                        let label = facet_label(spec.field, value).to_lowercase();
                        (if by_name { 0 } else { usize::MAX - n }, label)
                    });
                    held.into_iter().map(|(value, _)| value).collect()
                }
            };
            order
                .into_iter()
                .map(|value| {
                    let controls = controls.clone();
                    let (own, only) = (value.clone(), vec![value.clone()]);
                    let named = value.clone();
                    let count = Signal::derive(move || {
                        counts.with(|counts| {
                            let held = counts.iter().find(|(known, _)| *known == own);
                            held.map_or(0, |(_, count)| *count)
                        })
                    });
                    strip_item(
                        ui_facet(language.get(), spec.field, &facet_label(spec.field, &value))
                            .to_owned()
                            .into_any(),
                        count,
                        controls.noun,
                        Signal::derive({
                            let controls = controls.clone();
                            move || controls.href(spec.field, &only)
                        }),
                        Signal::derive(move || {
                            chosen.with(|c| c.iter().any(|v| v.eq_ignore_ascii_case(&named)))
                        }),
                    )
                })
                .collect_view()
        }
    };
    let loaded = controls.facets;
    let track = Signal::derive(move || {
        chosen.track();
        loaded.with(|_| ());
    });
    strip_frame(
        ui_text(language.get(), spec.list_label).to_string(),
        "",
        view! { {first}{rest} }.into_any(),
        track,
    )
}

/// The menu under the column of the strip: a press on the strip chooses one value, and here the
/// reader chooses several. On a phone the sheet of the filters holds the same choice.
pub(crate) fn several(controls: &Controls, spec: MenuSpec) -> AnyView {
    let state = MenuState::new();
    let (_, panel) = menu(controls, spec, state);
    let loaded = controls.facets;
    let text = Signal::derive(move || {
        loaded
            .with(Option::is_some)
            .then(|| "Choose several".to_string())
    });
    let applied = controls.applied;
    let on = Signal::derive(move || applied.with(|a| chosen_in(a, spec.field).len() > 1));
    let button = {
        let controls = controls.fields();
        move || {
            (loaded.with(Option::is_none) || controls.holds(spec.field))
                .then(|| menu_button(spec, state, text, on))
        }
    };
    view! { <div class="strip-several">{button}{panel}</div> }.into_any()
}

// ---- the menus of a wide screen ---------------------------------------------------------

/// One menu of the filter row: its button, and the panel that goes under the row. The counts
/// follow the name and the other menus, so each one is what a tick adds.
pub(crate) fn menu(controls: &Controls, spec: MenuSpec, state: MenuState) -> (AnyView, AnyView) {
    let on_change = {
        let controls = controls.clone();
        Callback::new(move |next: Vec<String>| controls.choose(spec.field, &next))
    };
    let all_href = {
        let controls = controls.clone();
        Signal::derive(move || controls.href(spec.field, &[]))
    };
    choice_menu(controls.fields(), spec, state, on_change, Some(all_href))
}

/// In a sheet, both ticking a choice and clearing the field edit the sheet in place.
pub(super) fn choice_menu(
    controls: MenuFields,
    spec: MenuSpec,
    state: MenuState,
    on_change: Callback<Vec<String>>,
    all_href: Option<Signal<String>>,
) -> (AnyView, AnyView) {
    let language = use_ui_language();
    let applied = controls.applied;
    let facets = controls.facets;
    let chosen = Signal::derive(move || applied.with(|applied| chosen_in(applied, spec.field)));
    let text = {
        Signal::derive(move || {
            if facets.with(Option::is_none) {
                return None;
            }
            // The values as the index spells them, so a link with another case still reads as its
            // label.
            let known = controls.options(spec.field, &[]);
            let labels: Vec<String> = chosen
                .get()
                .iter()
                .map(|value| {
                    known
                        .iter()
                        .find(|(known, _)| known.eq_ignore_ascii_case(value))
                        .map_or_else(
                            || facet_label(spec.field, value),
                            |(_, label)| label.clone(),
                        )
                })
                .collect();
            Some(multi_trigger_text(language.get(), &spec, &labels))
        })
    };
    let narrowed = Signal::derive(move || chosen.with(|chosen| !chosen.is_empty()));
    let counts = Memo::new(move |_| applied.with(|applied| controls.counts(spec.field, applied)));
    let noun = controls.noun;
    // Built once, when the index has answered: a tick or a key changes only what the rows show.
    let panel = {
        move || {
            if !controls.holds(spec.field) && chosen.with_untracked(Vec::is_empty) {
                return None;
            }
            if facets.with(Option::is_none) {
                return None;
            }
            if spec.field == "cr" {
                return Some(cr_panel(spec, state, chosen, counts, on_change, noun));
            }
            let options = controls
                .options(spec.field, &chosen.get_untracked())
                .into_iter()
                .map(|(value, label)| MultiOption {
                    value,
                    label,
                    count: 0,
                })
                .collect();
            let count_of = Callback::new(move |value: String| {
                counts.with(|counts| {
                    let held = counts.iter().find(|(known, _)| *known == value);
                    Some(held.map_or(0, |(_, count)| *count))
                })
            });
            Some(
                view! {
                    <MultiFilterMenuPanel spec state options chosen all_href
                        count_noun=noun on_change count_of hint=categories::OR_HINT />
                }
                .into_any(),
            )
        }
    };
    // A library without the field has no menu, and neither has one whose index failed to load.
    let button = {
        move || {
            (facets.with(Option::is_none) || controls.holds(spec.field))
                .then(|| menu_button(spec, state, text, narrowed))
        }
    };
    (button.into_any(), panel.into_any())
}

/// The panel of the ratings on a wide screen: the grid of the phone's sheet, whose choices take
/// effect at once.
fn cr_panel(
    spec: MenuSpec,
    state: MenuState,
    chosen: Signal<Vec<String>>,
    counts: Memo<Vec<(String, usize)>>,
    on_change: Callback<Vec<String>>,
    noun: (&'static str, &'static str),
) -> AnyView {
    let grid = NodeRef::<leptos::html::Div>::new();
    crate::views::util::effect(move || {
        if state.open.get() {
            request_animation_frame(move || {
                if let Some(grid) = grid.try_get_untracked().flatten() {
                    use wasm_bindgen::JsCast as _;
                    let first = grid.query_selector("[aria-pressed='true'], button");
                    if let Ok(Some(first)) = first
                        && let Some(first) = first.dyn_ref::<web_sys::HtmlElement>()
                    {
                        let _ = first.focus();
                    }
                }
            });
        }
    });
    view! {
        <div id=panel_id(&spec) class="filter-panel cr-panel" hidden=move || !state.open.get()
            on:keydown=move |event| {
                if event.key() == "Escape" {
                    event.prevent_default();
                    state.dismiss(&spec);
                }
            }>
            <div node_ref=grid>{cr_grid(chosen, counts.into(), on_change, noun)}</div>
            <button type="button" class="text-btn" disabled=move || chosen.with(Vec::is_empty)
                on:click=move |_| {
                    on_change.run(Vec::new());
                    focus_without_scroll(&button_id(&spec));
                }>{ui_label("Clear")}</button>
        </div>
    }
    .into_any()
}

/// The ratings of the scale. One press chooses a rating and the second press the other end.
fn cr_grid(
    chosen: Signal<Vec<String>>,
    counts: Signal<Vec<(String, usize)>>,
    on_change: Callback<Vec<String>>,
    noun: (&'static str, &'static str),
) -> AnyView {
    let language = use_ui_language();
    let cells = rating::SCALE
        .into_iter()
        .enumerate()
        .map(|(at, rating)| {
            let count = Signal::derive(move || {
                counts.with(|counts| {
                    let held = counts.iter().find(|(value, _)| value == rating);
                    held.map_or(0, |(_, n)| *n)
                })
            });
            let on = move || chosen.with(|chosen| chosen.iter().any(|value| value == rating));
            view! {
                <button type="button" class="cr-cell" class:choice-empty=move || count.get() == 0
                    aria-pressed=move || on().to_string()
                    aria-label=move || {
                        let language = language.get();
                        let cr = ui_text(language, "CR");
                        let count = fmt::pluralize(count.get(), ui_text(language, noun.0), ui_text(language, noun.1));
                        format!("{cr} {rating}, {count}")
                    }
                    on:click=move |_| on_change.run(rating::tapped(&chosen.get_untracked(), at))>
                    <span>{rating}</span>
                    <span class="cr-count">{move || fmt::count(count.get())}</span>
                </button>
            }
        })
        .collect_view();
    view! { <div class="cr-grid" role="group" aria-label=ui_label("Challenge rating")>{cells}</div> }
        .into_any()
}

// ---- the sheets of a phone --------------------------------------------------------------

/// What the reader has chosen in an open sheet. The list follows at `Show N`.
#[derive(Clone, Copy)]
struct Draft {
    choices: RwSignal<Facets>,
    sort: RwSignal<ListSort>,
}

impl Draft {
    fn new() -> Self {
        Self {
            choices: RwSignal::new(Facets::new()),
            sort: RwSignal::new(ListSort::Name),
        }
    }
}

/// The filters of a list.
#[derive(Clone)]
pub(crate) struct Filters {
    pub(super) edit: super::name_filter::NameEdit,
    /// The menus of the row. The ratings have a button of their own.
    pub menus: Vec<MenuSpec>,
    /// The field of the strip, which the sheet offers for several values.
    pub strip: Option<MenuSpec>,
    /// The orders besides the name, and the field that they go by.
    pub order: Option<(&'static str, [ListSort; 2])>,
    pub(super) spell_rows: Option<super::spells::SpellRows>,
    pub sheets: Sheets,
}

/// The row under the strip. The name field stays the same element when the screen gets wider.
pub(crate) fn controls_row(controls: &Controls, filters: Filters, field: AnyView) -> AnyView {
    let wide = crate::views::util::at_least_64rem();
    // The dialog stays mounted when a resize replaces the phone controls with wide menus.
    // Its draft and the selected field must live as long as the list.
    let draft = Draft::new();
    let tab = RwSignal::new(0);
    let rest = {
        let controls = controls.clone();
        move || {
            if wide.get() {
                wide_filters(&controls, &filters)
            } else {
                named_filters(&controls, &filters, draft, tab)
            }
        }
    };
    let failed = {
        let facets = controls.facets;
        move || {
            facets.with(|loaded| matches!(loaded, Some(Err(_)))).then(|| {
                view! { <p class="hint">{ui_label("The filters could not be loaded. Search still works.")}</p> }
            })
        }
    };
    view! { <div class="list-controls">{field}{rest}{failed}</div> }.into_any()
}

fn order_held(controls: &Controls, field: &'static str) -> Memo<bool> {
    let facets = controls.facets;
    // A library without the field for this kind has no order to offer.
    Memo::new(move |_| {
        facets.with(|loaded| !matches!(loaded, Some(Ok(f)) if f.values(field).is_empty()))
    })
}

fn wide_filters(controls: &Controls, filters: &Filters) -> AnyView {
    let (mut buttons, mut panels, mut states) = (Vec::new(), Vec::new(), Vec::new());
    for spec in &filters.menus {
        let state = MenuState::new();
        let (button, panel) = menu(controls, *spec, state);
        buttons.push(button);
        panels.push(panel);
        states.push(state);
    }
    one_open(&states);
    let sort = filters.order.map(|(field, orders)| {
        let held = order_held(controls, field);
        let controls = controls.clone();
        move || {
            let controls = controls.clone();
            held.get().then(|| {
                sort_select(controls.sort, &orders, move |sort| {
                    controls.push(controls.applied.get_untracked(), sort);
                })
            })
        }
    });
    view! { <div class="filter-row">{buttons}{sort}</div>{panels} }.into_fresh()
}

/// Direct fields and the remaining filters share one draft, including across field switches.
#[derive(Clone)]
struct Fields {
    controls: Controls,
    filters: Filters,
    direct: Vec<MenuSpec>,
    draft: Draft,
    tab: RwSignal<usize>,
}

fn named_filters(
    controls: &Controls,
    filters: &Filters,
    draft: Draft,
    tab: RwSignal<usize>,
) -> AnyView {
    let facets = controls.facets;
    let (controls, filters) = (controls.clone(), filters.clone());
    let fields = move || {
        if !facets.with(|f| matches!(f, Some(Ok(_)))) {
            return ().into_any();
        }
        let mut filters = filters.clone();
        let mut direct = Vec::new();
        let mut specs = filters.strip.take().into_iter().chain(filters.menus);
        // The school of a class spell list is its first menu on a wide screen.
        if let Some(first) = specs.next() {
            direct.push(first);
        }
        filters.menus = specs
            .filter(|spec| {
                // Animal forms and rituals each have just two fields. Name both on the page.
                let pair = matches!(
                    (direct.first().map(|first| first.field), spec.field),
                    (Some("size"), "ability") | (Some("ritual_level"), "school")
                );
                let plain = pair || matches!(spec.field, "cr" | "book");
                if plain && direct.len() < 2 {
                    direct.push(*spec);
                    false
                } else {
                    true
                }
            })
            .collect();
        let available = |spec: &MenuSpec| {
            controls.fields().holds(spec.field)
                || controls
                    .applied
                    .with_untracked(|a| a.iter().any(|(f, _)| f == spec.field))
        };
        direct.retain(available);
        filters.menus.retain(available);
        filters.order = filters
            .order
            .filter(|(field, _)| controls.fields().holds(field));
        let fields = Shared::new(Fields {
            controls: controls.clone(),
            filters,
            direct,
            draft,
            tab,
        });
        Fields::buttons(&fields, false)
    };
    let bar = NodeRef::<leptos::html::Div>::new();
    list_choices::measure_bar(move || bar.get().map(Into::into));
    view! {
        <div class="named-fields" node_ref=bar aria-busy=move || facets.with(Option::is_none).to_string()>
            {fields}
        </div>
    }
    .into_fresh()
}

impl Fields {
    fn buttons(this: &Shared<Self>, editing: bool) -> AnyView {
        let language = use_ui_language();
        let more = !this.filters.menus.is_empty()
            || this.filters.order.is_some()
            || this.filters.spell_rows.is_some();
        let buttons = (0..this.direct.len() + usize::from(more))
            .map(|at| {
                let (tab, sheets) = (this.tab, this.filters.sheets);
                let spec = this.direct.get(at).copied();
                let name = spec.map_or("More", |spec| spec.group);
                let fields = this.clone();
                let summary = Memo::new(move |_| {
                    let choices = if editing {
                        fields.draft.choices.get()
                    } else {
                        fields.controls.applied.get()
                    };
                    if let Some(spec) = spec {
                        return fields.value(language.get(), spec, &choices);
                    }
                    let order = if editing {
                        fields.draft.sort.get()
                    } else {
                        fields.controls.sort.get()
                    };
                    let used = fields
                        .filters
                        .menus
                        .iter()
                        .filter(|spec| choices.iter().any(|(f, _)| f == spec.field))
                        .count()
                        + usize::from(order != ListSort::Name);
                    if used == 0 {
                        ui_text(language.get(), "Filters").into()
                    } else {
                        format!("{used} {}", language.get().text("in use", "aktiv"))
                    }
                });
                let active = Signal::derive(move || {
                    summary.with(|v| {
                        v != ui_text(language.get(), "Any")
                            && v != ui_text(language.get(), "Filters")
                    })
                });
                let fields = this.clone();
                let open = on(move |opener| {
                    tab.set(at);
                    if editing {
                        return;
                    }
                    fields.filters.edit.flush();
                    fields
                        .draft
                        .choices
                        .set(fields.controls.applied.get_untracked());
                    fields.draft.sort.set(fields.controls.sort.get_untracked());
                    if let Some(rows) = fields.filters.spell_rows {
                        rows.reset();
                    }
                    let fields = fields.clone();
                    sheets.open(Sheet::new(move || Self::sheet(&fields)), opener);
                });
                let selected = editing.then(|| Signal::derive(move || tab.get() == at));
                list_choices::field(name, summary.into(), active, selected, open)
            })
            .collect_view();
        view! { <div class="field-row">{buttons}</div> }.into_any()
    }

    fn value(&self, language: UiLanguage, spec: MenuSpec, choices: &Facets) -> String {
        let chosen = chosen_in(choices, spec.field);
        if spec.field == "cr"
            && let Some(range) = rating::range_label(&chosen)
        {
            return range;
        }
        match chosen.len() {
            0 => ui_text(language, "Any").into(),
            1 | 2 => self
                .controls
                .fields()
                .options(spec.field, &chosen)
                .into_iter()
                .filter(|(v, _)| chosen.iter().any(|c| c.eq_ignore_ascii_case(v)))
                .map(|(_, label)| ui_facet(language, spec.field, &label).to_owned())
                .collect::<Vec<_>>()
                .join(language.text(" or ", " oder ")),
            n => format!("{} {}", fmt::count(n), ui_text(language, spec.plural)),
        }
    }

    fn sheet(this: &Shared<Self>) -> AnyView {
        let title = filter_title(use_ui_language().get(), this.controls.noun.1);
        let (draft, sheets) = (this.draft, this.filters.sheets);
        let tabs = Self::buttons(this, true);
        let fields = this.clone();
        let panel = move || {
            let controls = &fields.controls;
            match fields.direct.get(fields.tab.get()).copied() {
                Some(spec) if spec.field == "cr" => cr_body(controls, draft),
                Some(spec) => {
                    let chosen = draft.choices.with_untracked(|c| chosen_in(c, spec.field));
                    let mut options = controls.fields().options(spec.field, &chosen);
                    // Keep the initial ticks first without moving a row under the finger.
                    cast_iron_sort::sort_by_key(&mut options, |(v, _)| {
                        !chosen.iter().any(|c| c.eq_ignore_ascii_case(v))
                    });
                    values_body(controls, spec, &Shared::new(options), draft)
                }
                None => filter_body(controls, &fields.filters, &fields.filters.menus, draft)
                    .0
                    .into_any(),
            }
        };
        let fields = this.clone();
        let clear = on(move |_: Opener| {
            let direct = fields.direct.get(fields.tab.get_untracked());
            draft.choices.update(|choices| {
                choices.retain(|(f, _)| match direct {
                    Some(spec) => *f != spec.field,
                    None => !fields.filters.menus.iter().any(|spec| *f == spec.field),
                })
            });
            if direct.is_none() {
                draft.sort.set(ListSort::Name);
            }
        });
        let foot = actions(&this.controls, draft, &this.filters, clear);
        sheets.frame(
            title.into_any(),
            ().into_any(),
            vec![tabs, panel.into_any()],
            foot,
        )
    }
}

/// The last line of a sheet: `Clear` for the fields that it shows, and the button that applies the
/// draft and says how many rows it leaves.
fn foot(
    controls: &Controls,
    draft: Draft,
    filters: &Filters,
    fields: Vec<&'static str>,
) -> Vec<AnyView> {
    let clear = {
        let fields = fields.clone();
        on(move |_: Opener| {
            draft
                .choices
                .update(|c| c.retain(|(field, _)| !fields.contains(&field.as_str())));
            draft.sort.set(ListSort::Name);
        })
    };
    actions(controls, draft, filters, clear)
}

fn actions(
    controls: &Controls,
    draft: Draft,
    filters: &Filters,
    clear: Callback<Opener>,
) -> Vec<AnyView> {
    let sheets = filters.sheets;
    let language = use_ui_language();
    let spell_rows = filters.spell_rows;
    let count = {
        let controls = controls.fields();
        Signal::derive(move || {
            let n = draft.choices.with(|choices| controls.rows(choices));
            let language = language.get();
            let count = fmt::pluralize(
                n,
                ui_text(language, controls.noun.0),
                ui_text(language, controls.noun.1),
            );
            match language {
                UiLanguage::English => format!("Show {count}"),
                UiLanguage::German => format!("{count} anzeigen"),
            }
        })
    };
    let show = {
        let controls = Shared::new(controls.clone());
        on(move |_: Opener| {
            let choices = draft.choices.get_untracked();
            let sort = draft.sort.get_untracked();
            let changed = controls.applied.with_untracked(|a| *a != choices)
                || controls.sort.get_untracked() != sort;
            if let Some(rows) = spell_rows {
                rows.apply();
            }
            sheets.close_all(Close::Done);
            if changed {
                let controls = controls.clone();
                on_page_entry(
                    move || {
                        controls.push(choices, sort);
                        back_to_list();
                    },
                    60,
                );
            }
        })
    };
    vec![
        button(
            "text-btn",
            crate::ui_language::words("Clear", "Leeren"),
            clear,
        ),
        button("btn btn-primary tool-sheet-end", count, show),
    ]
}

/// Runs `then` when the history is back on the entry of the page. A sheet that closes goes back
/// over its own entry, and the browser does that a moment later; an entry pushed before would be
/// the one that it goes back over.
pub(crate) fn on_page_entry(then: impl FnOnce() + 'static, tries: u32) {
    if route::layer_level(route::DIALOG_FIELD) == 0 || tries == 0 {
        then();
    } else {
        request_animation_frame(move || on_page_entry(then, tries - 1));
    }
}

fn cr_body(controls: &Controls, draft: Draft) -> AnyView {
    let chosen = Signal::derive(move || draft.choices.with(|choices| chosen_in(choices, "cr")));
    let counts = {
        let controls = controls.fields();
        Signal::derive(move || draft.choices.with(|choices| controls.counts("cr", choices)))
    };
    cr_grid(chosen, counts, set_field(draft, "cr"), controls.noun)
}

fn set_field(draft: Draft, field: &'static str) -> Callback<Vec<String>> {
    Callback::new(move |next: Vec<String>| {
        draft
            .choices
            .update(|choices| *choices = with_choices(choices, field, &next));
    })
}

/// A group of the sheet: a name and its choices as chips.
pub(crate) fn chip_group(title: &'static str, chips: Vec<AnyView>) -> AnyView {
    view! {
        <div class="sheet-group" role="group" aria-label=title>
            <p class="sheet-group-title" aria-hidden="true">{title}</p>
            <div class="sheet-chips">{chips}</div>
        </div>
    }
    .into_any()
}

/// One chip that is on or off.
pub(crate) fn chip(label: String, on: Signal<bool>, press: Callback<()>) -> AnyView {
    view! {
        <button type="button" class="sheet-chip" aria-pressed=move || on.get().to_string()
            on:click=move |_| press.run(())>{label}</button>
    }
    .into_any()
}

fn filter_title(language: UiLanguage, noun: &str) -> String {
    match language {
        UiLanguage::English => format!("Filter {noun}"),
        UiLanguage::German => format!("{} filtern", ui_text(language, noun)),
    }
}

fn filter_sheet(
    controls: &Controls,
    filters: &Filters,
    specs: &[MenuSpec],
    draft: Draft,
) -> AnyView {
    let (body, fields) = filter_body(controls, filters, specs, draft);
    let sheets = filters.sheets;
    let title = filter_title(use_ui_language().get(), controls.noun.1);
    sheets.frame(
        title.into_any(),
        ().into_any(),
        body,
        foot(controls, draft, filters, fields),
    )
}

fn filter_body(
    controls: &Controls,
    filters: &Filters,
    specs: &[MenuSpec],
    draft: Draft,
) -> (Vec<AnyView>, Vec<&'static str>) {
    let language = use_ui_language();
    let sheets = filters.sheets;
    let mut body = Vec::new();
    let mut long = Vec::new();
    let mut fields = Vec::new();
    for (spec, of_strip) in specs
        .iter()
        .map(|spec| (*spec, false))
        .chain(filters.strip.map(|spec| (spec, true)))
    {
        let chosen = draft
            .choices
            .with_untracked(|choices| chosen_in(choices, spec.field));
        let options = untrack(|| controls.fields().options(spec.field, &chosen));
        if options.is_empty() {
            continue;
        }
        fields.push(spec.field);
        // The field of the strip stands below as one row: its values are on the page already.
        if of_strip || needs_find(options.len()) {
            long.push((spec, options, of_strip));
            continue;
        }
        let set = set_field(draft, spec.field);
        let chips = options
            .into_iter()
            .map(|(value, label)| {
                let own = value.clone();
                let on = Signal::derive(move || {
                    draft.choices.with(|choices| {
                        choices
                            .iter()
                            .any(|(f, v)| f == spec.field && v.eq_ignore_ascii_case(&own))
                    })
                });
                let press = Callback::new(move |()| {
                    let now = draft
                        .choices
                        .with_untracked(|choices| chosen_in(choices, spec.field));
                    set.run(toggled_choice(&now, &value));
                });
                chip(
                    ui_facet(language.get(), spec.field, &label).to_owned(),
                    on,
                    press,
                )
            })
            .collect();
        body.push(chip_group(ui_text(language.get(), spec.group), chips));
    }
    if let Some((field, orders)) = filters.order
        && untrack(|| controls.fields().holds(field))
    {
        let chips = std::iter::once(ListSort::Name)
            .chain(orders)
            .map(|order| {
                chip(
                    ui_text(language.get(), sort_label(order, &orders)).to_string(),
                    Signal::derive(move || draft.sort.get() == order),
                    Callback::new(move |()| draft.sort.set(order)),
                )
            })
            .collect();
        body.push(chip_group(
            language.get().text("Order", "Reihenfolge"),
            chips,
        ));
    }
    if let Some(rows) = filters.spell_rows {
        body.push(rows.chips());
    }
    // The strip's row leads the long ones.
    cast_iron_sort::sort_by_key(&mut long, |(_, _, of_strip)| !*of_strip);
    let lines: Vec<AnyView> = long
        .into_iter()
        .map(|(spec, options, _)| {
            let total = options.len();
            let labels = Shared::new(options);
            let value = {
                let labels = labels.clone();
                Signal::derive(move || {
                    let chosen = draft.choices.with(|choices| chosen_in(choices, spec.field));
                    match chosen.as_slice() {
                        [] => format!("{} {total}", ui_text(language.get(), "All")),
                        [one] => labels
                            .iter()
                            .find(|(value, _)| value.eq_ignore_ascii_case(one))
                            .map_or_else(
                                || one.clone(),
                                |(_, label)| ui_facet(language.get(), spec.field, label).to_owned(),
                            ),
                        many => fmt::count(many.len()),
                    }
                })
            };
            let parts = Shared::new((controls.clone(), labels));
            let open = on(move |opener: Opener| {
                let parts = parts.clone();
                let sheet =
                    Sheet::new(move || values_sheet(&parts.0, spec, &parts.1, draft, sheets));
                sheets.open(sheet, opener);
            });
            Row::open(
                Signal::derive(move || plural_title(language.get(), &spec)),
                open,
            )
            .value(value)
            .view()
        })
        .collect();
    if !lines.is_empty() {
        body.push(rows(lines));
    }
    (body, fields)
}

fn plural_title(language: UiLanguage, spec: &MenuSpec) -> String {
    let mut chars = ui_text(language, spec.plural).chars();
    let first = chars.next().map(|first| first.to_ascii_uppercase());
    first.into_iter().chain(chars).collect()
}

/// The values of a long field, over the sheet of the filters.
fn values_sheet(
    controls: &Controls,
    spec: MenuSpec,
    options: &Shared<Vec<(String, String)>>,
    draft: Draft,
    sheets: Sheets,
) -> AnyView {
    let body = values_body(controls, spec, options, draft);
    let language = use_ui_language();
    sheets.frame(
        (move || plural_title(language.get(), &spec)).into_any(),
        ().into_any(),
        vec![body],
        vec![button(
            "btn tool-sheet-end",
            crate::ui_language::words("Done", "Fertig"),
            on(move |_| sheets.close(Close::Done)),
        )],
    )
}

fn values_body(
    controls: &Controls,
    spec: MenuSpec,
    options: &Shared<Vec<(String, String)>>,
    draft: Draft,
) -> AnyView {
    let chosen =
        Signal::derive(move || draft.choices.with(|choices| chosen_in(choices, spec.field)));
    let counts = {
        let controls = controls.fields();
        Memo::new(move |_| {
            draft
                .choices
                .with(|choices| controls.counts(spec.field, choices))
        })
    };
    let set = set_field(draft, spec.field);
    choice_list(
        spec,
        options,
        chosen,
        counts,
        on(move |value: String| set.run(toggled_choice(&chosen.get_untracked(), &value))),
        controls.noun,
        "choice-list sheet-values",
    )
}

/// Searching labels only narrows the visible rows. The caller owns the choices,
/// including checked values that the current query hides.
fn choice_list(
    spec: MenuSpec,
    options: &Shared<Vec<(String, String)>>,
    chosen: Signal<Vec<String>>,
    counts: Memo<Vec<(String, usize)>>,
    toggle: Callback<String>,
    noun: (&'static str, &'static str),
    class: &'static str,
) -> AnyView {
    let language = use_ui_language();
    let query = RwSignal::new(String::new());
    let list = {
        let options = options.clone();
        move || {
            let wanted = query.with(|query| normalize(query));
            let current_language = language.get();
            let found: Vec<AnyView> = options
                .iter()
                .filter(|(_, label)| facet_matches(current_language, spec.field, label, &wanted))
                .map(|(value, label)| {
                    let (own, tick, name) = (value.clone(), value.clone(), label.clone());
                    let count_value = value.clone();
                    let count = Signal::derive(move || {
                        counts.with(|counts| {
                            let held = counts.iter().find(|(known, _)| *known == count_value);
                            held.map_or(0, |(_, n)| *n)
                        })
                    });
                    view! {
                        <li>
                            <label class="choice-row" class:choice-empty=move || count.get() == 0>
                                <input type="checkbox"
                                    aria-label=move || row_name(language.get(), &spec, &name, Some(count.get()), noun)
                                    prop:checked=move || chosen.with(|c| c.iter().any(|v| v.eq_ignore_ascii_case(&own)))
                                    on:change=move |_| toggle.run(tick.clone()) />
                                <span class="choice-label">{ui_facet(current_language, spec.field, label).to_owned()}</span>
                                <span class="choice-count">{move || fmt::count(count.get())}</span>
                            </label>
                        </li>
                    }
                    .into_any()
                })
                .collect();
            if found.is_empty() {
                let text = query.get();
                return view! {
                    <li class="hint">{super::filter_menu::find_status(current_language, &spec, 0, &text)}</li>
                }
                .into_any();
            }
            found.into_any()
        }
    };
    let find = needs_find(options.len()).then(|| {
        view! {
            <input type="search" class="filter-find-input" placeholder=ui_label(spec.find_label)
                aria-label=ui_label(spec.find_label) autocomplete="off" autocapitalize="off"
                spellcheck="false" prop:value=move || query.get()
                on:input=move |event| query.set(event_target_value(&event)) />
        }
    });
    view! {
        {find}
        <ul class=class aria-label=ui_label(spec.list_label)>{list}</ul>
    }
    .into_any()
}

// ---- the letters of a phone -------------------------------------------------------------

/// The button beside the heading of the open group, and the sheet with a link to each group. From
/// 64rem the groups stand in one line above the list instead.
#[derive(Clone)]
pub struct GroupJump {
    pub(crate) base: Route,
    pub(crate) keys: Shared<Vec<GroupKey>>,
    pub(crate) selected: Option<GroupKey>,
    pub(crate) sheets: Sheets,
}

impl GroupJump {
    pub(crate) fn button(&self) -> AnyView {
        let title = match self.keys.first() {
            Some(GroupKey::Rating(_)) => "By CR",
            Some(GroupKey::Price(_)) => "By price",
            _ => "A to Z",
        };
        let jump = Shared::new(self.clone());
        let sheets = self.sheets;
        let open = move |event: web_sys::MouseEvent| {
            let jump = jump.clone();
            sheets.open(Sheet::new(move || jump.sheet(title)), pressed(&event));
        };
        view! {
            <button type="button" class="group-jump" aria-haspopup="dialog" on:click=open>
                {ui_label(title)}{icons::chevron_down("filter-btn-chevron")}
            </button>
        }
        .into_any()
    }

    fn sheet(&self, title: &'static str) -> AnyView {
        let language = use_ui_language();
        let links = self
            .keys
            .iter()
            .map(|key| {
                let href = self.base.with_group(Some(*key)).href();
                let current = (Some(*key) == self.selected).then_some("true");
                let sheets = self.sheets;
                let key = *key;
                let name = move || {
                    let language = language.get();
                    format!(
                        "{} {}",
                        language.text("Jump to", "Springe zu"),
                        ui_group_heading(language, key)
                    )
                };
                let short = move || {
                    let text = key.short();
                    if text == "None" {
                        language.get().text("None", "Ohne").to_owned()
                    } else {
                        text
                    }
                };
                view! {
                    <a class="letter-btn" href=href.clone() aria-current=current
                        aria-label=name
                        on:click=move |event| {
                            // The sheet goes first, so that Back from the letter is the list.
                            event.prevent_default();
                            sheets.close_all(Close::Done);
                            let route = Route::parse(&href);
                            on_page_entry(move || push(&route), 60);
                        }>{short}</a>
                }
            })
            .collect_view();
        self.sheets.frame(
            ui_label(title).into_any(),
            ().into_any(),
            vec![view! { <div class="letter-sheet">{links}</div> }.into_any()],
            Vec::new(),
        )
    }
}
