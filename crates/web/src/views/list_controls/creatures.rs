//! Direct controls for the two creature lists. A phone edits a sheet draft,
//! a wide screen edits the route in place. Both use the same choices and counts.
use super::*;
use crate::focus_guard::{FocusTicket, Verdict};
use crate::habitat::{self, FIELDS, PARTY, TERRAINS, has};
use crate::ui_language::use_ui_language;
use crate::views::browse::focus_heading_later;
use crate::views::discovery_language::{label as ui_label, translate as ui_text};
use crate::views::encounter::{Adding, limit};
use crate::views::tool::{derive, live, memo};
use cast_iron_search::HABITAT_FACET;

const TYPE: &str = "creature_type";
const TERRAIN: &str = "terrain";
const MORE: &str = "more";
const CR: &str = "cr";

fn fields(key: &'static str) -> Vec<&'static str> {
    match key {
        TERRAIN => FIELDS.to_vec(),
        CR => vec![CR, PARTY],
        _ => vec![key],
    }
}

fn without(choices: &Facets, key: &'static str) -> Facets {
    let drop = fields(key);
    choices
        .iter()
        .filter(|(k, _)| !drop.contains(&k.as_str()))
        .cloned()
        .collect()
}

fn party(choices: &Facets) -> Option<&str> {
    choices
        .iter()
        .find(|(k, _)| k == PARTY)
        .map(|(_, v)| v.as_str())
}

fn summary(language: UiLanguage, choices: &Facets, field: &str) -> String {
    let values = chosen_in(choices, field);
    if field == CR {
        if let Some(top) = party(choices) {
            return if top == "spent" {
                ui_text(language, "No room").into()
            } else {
                format!("{} {top}", language.text("Up to", "Bis"))
            };
        }
        if let Some((low, high)) = rating::range_of(&values)
            && low < high
        {
            let join = language.text("to", "bis");
            return format!("{} {join} {}", rating::SCALE[low], rating::SCALE[high]);
        }
    }
    let one = match values.as_slice() {
        [] => String::new(),
        [v] => ui_facet(language, field, &facet_label(field, v)).to_owned(),
        many => format!(
            "{} {}",
            many.len(),
            ui_text(
                language,
                match field {
                    TYPE => "types",
                    TERRAIN => "terrains",
                    "climate" => "climates",
                    _ => "chosen",
                }
            )
        ),
    };
    if field != TERRAIN {
        return one;
    }
    let climate = summary(language, choices, "climate");
    if climate.is_empty() {
        one
    } else if one.is_empty() {
        climate
    } else {
        match language {
            UiLanguage::English => format!("{climate} {}", one.to_lowercase()),
            UiLanguage::German => format!("{one} · {climate}"),
        }
    }
}

#[derive(Clone, Copy)]
struct Edit {
    choices: Signal<Facets>,
    change: Callback<Facets>,
}

impl Edit {
    fn toggle(self, field: &'static str, value: &str) {
        let a = self.choices.get_untracked();
        let values = toggled_choice(&chosen_in(&a, field), value);
        let mut next = with_choices(&a, field, &values);
        if !habitat::active(&next) {
            next.retain(|(k, _)| k != "include");
        }
        self.change.run(next);
    }

    fn picked(self, field: &'static str, value: String) -> Signal<bool> {
        derive(move || self.choices.with(|a| has(a, field, &value)))
    }

    fn ratings(self, controls: &Controls, adding: Option<Adding>) -> AnyView {
        let choices = self.choices;
        let chosen = derive(move || choices.with(|a| chosen_in(a, CR)));
        let noun = controls.noun;
        let controls = controls.fields();
        let counts = derive(move || choices.with(|a| controls.counts(CR, a)));
        let set = on(move |values: Vec<String>| {
            let other = without(&choices.get_untracked(), CR);
            self.change.run(with_choices(&other, CR, &values));
        });
        let language = use_ui_language();
        let cap = adding.map(|adding| {
            live(move || {
                let language = language.get();
                let result = adding.result();
                if result.goal.is_none() || result.apl.is_none() {
                    return ().into_any();
                }
                // Keep the switch in place when the last addition spends the
                // budget. On desktop this panel sits above the quantity buttons.
                let room = result.room();
                let label = room.map_or("spent", |top| top.label());
                let picked = self.picked(PARTY, label.into());
                let note = match room {
                    Some(_) => format!(
                        "{} · {} {label}",
                        result.toward_in(language),
                        language.text("up to CR", "bis HG"),
                    ),
                    None => ui_text(language, "No creature fits the remaining XP.").into(),
                };
                let toggle = on(move |yes| {
                    let mut next = without(&choices.get_untracked(), CR);
                    if yes {
                        next.extend(limit(room));
                    }
                    self.change.run(next);
                });
                rows(vec![
                    Row::switch(ui_text(language, "Limit to party XP"), picked, toggle)
                        .note(note)
                        .view(),
                ])
            })
        });
        view! {
            {cap}
            <p class="tool-note">{ui_label("Choose the first and last ratings to include everything between them.")}</p>
            {cr_grid(chosen,counts,set,noun)}
        }.into_any()
    }

    fn options(self, controls: &Controls, field: &'static str) -> AnyView {
        let choices = self.choices;
        let controls = controls.fields();
        let types = field == TYPE;
        let opts = if types {
            untrack(|| controls.options(TYPE, &chosen_in(&choices.get_untracked(), TYPE)))
        } else {
            TERRAINS
                .iter()
                .map(|v| (v.to_string(), facet_label(TERRAIN, v)))
                .collect()
        };
        let counts = memo(move || {
            choices.with(|a| {
                if types {
                    return controls.counts(TYPE, a);
                }
                let exact = with_choices(a, "include", &[]);
                TERRAINS
                    .iter()
                    .map(|v| {
                        let only = with_choices(&exact, TERRAIN, &[v.to_string()]);
                        (v.to_string(), controls.rows(&only))
                    })
                    .collect()
            })
        });
        let spec = if types {
            categories::CREATURE_TYPE_MENU
        } else {
            MenuSpec {
                field: TERRAIN,
                group: "Terrain",
                all_label: "All terrains",
                find_label: "Find a terrain",
                list_label: "Terrain",
                singular: "terrain",
                plural: "terrains",
            }
        };
        choice_list(
            spec,
            &Shared::new(opts),
            derive(move || choices.with(|a| chosen_in(a, field))),
            counts,
            on(move |value: String| self.toggle(field, &value)),
            controls.noun,
            "choice-list creature-choices",
        )
    }

    fn terrain(self, controls: &Controls) -> AnyView {
        let language = use_ui_language();
        let climate = chip_group(
            ui_text(language.get(), "Climate"),
            habitat::CLIMATES
                .into_iter()
                .map(|v| {
                    chip(
                        ui_facet(language.get(), "climate", &facet_label("climate", v)).to_owned(),
                        self.picked("climate", v.into()),
                        on(move |()| self.toggle("climate", v)),
                    )
                })
                .collect(),
        );
        let switches = habitat::INCLUDES
            .into_iter()
            .map(|key| {
                let controls = controls.clone();
                let (title, note) = if key == "broad" {
                    ("Broad habitats", "Any land, any terrain or no climate")
                } else {
                    (
                        "Unknown habitats",
                        "No environment or an unclear description",
                    )
                };
                Row::switch(
                    ui_text(language.get(), title),
                    self.picked("include", key.into()),
                    on(move |_| self.toggle("include", key)),
                )
                .note(derive(move || {
                    let n = self.choices.with(|a| extra(&controls, a, key));
                    let language = language.get();
                    let note = ui_text(language, note);
                    let count = fmt::pluralize(
                        n,
                        ui_text(language, "creature"),
                        ui_text(language, "creatures"),
                    );
                    format!("{note} · {count}")
                }))
                .view()
            })
            .collect();
        view! {
            {climate}
            <p class="sheet-group-title">{ui_label("Terrain")}</p>
            {self.options(controls,TERRAIN)}
            <div hidden=move || !self.choices.with(|a| habitat::active(a))>{rows(switches)}</div>
        }
        .into_any()
    }
}

fn extra(controls: &Controls, choices: &Facets, key: &str) -> usize {
    let exact = with_choices(choices, "include", &[]);
    let more = with_choices(&exact, "include", &[key.into()]);
    let controls = controls.fields();
    controls.rows(&more).saturating_sub(controls.rows(&exact))
}

fn body(key: &'static str, controls: &Controls, edit: Edit, adding: Option<Adding>) -> AnyView {
    match key {
        TYPE => view! {
            <p class="tool-note">{ui_label("A creature can match any selected type.")}</p>
            {edit.options(controls, TYPE)}
        }
        .into_any(),
        TERRAIN => edit.terrain(controls),
        _ => edit.ratings(controls, adding),
    }
}

fn open(
    controls: &Controls,
    filters: &Filters,
    key: &'static str,
    adding: Option<Adding>,
    draft: Draft,
    opener: Opener,
) {
    draft.choices.set(controls.applied.get_untracked());
    draft.sort.set(controls.sort.get_untracked());
    let sheets = filters.sheets;
    let controls = controls.clone();
    let filters = filters.clone();
    let language = use_ui_language();
    let sheet = Sheet::new(move || {
        if key == MORE {
            return filter_sheet(&controls, &filters, &filters.menus, draft);
        }
        let edit = Edit {
            choices: draft.choices.into(),
            change: on(move |a| draft.choices.set(a)),
        };
        let tab = RwSignal::new(key);
        // A library predating habitats has no Terrain tab.
        let terrain = controls.facets.with_untracked(
            |loaded| matches!(loaded, Some(Ok(f)) if !f.values(HABITAT_FACET).is_empty()),
        );
        let buttons = [(TYPE, "Type"), (TERRAIN, "Terrain"), (CR, "CR")]
            .into_iter()
            .filter(|(field, _)| *field != TERRAIN || terrain)
            .map(|(field, label)| {
                let value = memo(move || draft.choices.with(|a| summary(language.get(), a, field)));
                let text = derive(move || {
                    let v = value.get();
                    if v.is_empty() {
                        ui_text(language.get(), "Any").to_owned()
                    } else {
                        v
                    }
                });
                list_choices::field(
                    label,
                    text,
                    derive(move || !value.with(String::is_empty)),
                    Some(derive(move || tab.get() == field)),
                    on(move |_| tab.set(field)),
                )
            })
            .collect_view();
        let tabs = view! { <div class="field-row">{buttons}</div> }.into_any();
        let panel = {
            let controls = controls.clone();
            live(move || body(tab.get(), &controls, edit, adding))
        };
        let clear = on(move |_: Opener| {
            draft
                .choices
                .update(|a| *a = without(a, tab.get_untracked()));
        });
        sheets.frame(
            ui_label("Filter creatures").into_any(),
            ().into_any(),
            vec![tabs, panel],
            actions(&controls, draft, &filters, clear),
        )
    });
    sheets.open(sheet, opener);
}

fn editor(
    controls: &Controls,
    filters: &Filters,
    adding: Option<Adding>,
    draft: Draft,
    wide: bool,
) -> AnyView {
    let applied = controls.applied;
    let facets = controls.facets;
    let active = RwSignal::new("");
    let close = move || {
        let key = active.get_untracked();
        active.set("");
        focus_without_scroll(&format!("creature-{key}"));
    };
    // On a wide screen the Type column already stands beside these cells.
    let cell = |key: &'static str| {
        let controls = controls.clone();
        let filters = filters.clone();
        let menus = filters.menus.clone();
        let language = use_ui_language();
        let value = memo(move || {
            applied.with(|a| {
                if key != MORE {
                    return summary(language.get(), a, key);
                }
                let n = menus
                    .iter()
                    .filter(|s| a.iter().any(|(k, _)| k == s.field))
                    .count();
                if n == 0 { String::new() } else { n.to_string() }
            })
        });
        let label = move || {
            ui_text(
                language.get(),
                match key {
                    TYPE => "Type",
                    TERRAIN => "Terrain",
                    MORE => "More filters",
                    _ if applied.with(|a| party(a).is_some()) => "CR, party XP",
                    _ => "CR",
                },
            )
        };
        let text = move || {
            if value.with(String::is_empty) {
                ui_text(language.get(), "Any").into()
            } else {
                value.get()
            }
        };
        let accessible = move || match (key, value.get()) {
            (MORE, v) if v.is_empty() => label().to_owned(),
            (MORE, v) => format!(
                "{}, {v} {}",
                label(),
                language.get().text("in use", "aktiv")
            ),
            _ => format!("{}: {}", label(), text()),
        };
        let contents = if key == MORE {
            view! { {icons::filter()}<span>{move || value.get()}</span> }.into_any()
        } else {
            view! {
                <small>{label}</small><span>{text}</span>
                {icons::chevron_down("cell-arrow")}
            }
            .into_any()
        };
        let toggle = move |event: web_sys::MouseEvent| {
            filters.edit.flush();
            if !wide {
                open(&controls, &filters, key, adding, draft, pressed(&event));
            } else if active.get_untracked() == key {
                close();
            } else {
                active.set(key);
            }
        };
        let waits = move || {
            facets.with(|loaded| match loaded {
                Some(Ok(f)) => key == TERRAIN && f.values(HABITAT_FACET).is_empty(),
                _ => true,
            })
        };
        view! {
            <button type="button" id=format!("creature-{key}") class="creature-cell"
                class:cell-on=move || !value.with(String::is_empty) aria-label=accessible
                aria-haspopup=(!wide).then_some("dialog")
                aria-controls=wide.then(|| format!("creature-panel-{key}"))
                aria-expanded=move || wide.then(|| (active.get() == key).to_string())
                disabled=waits on:click=toggle>{contents}</button>
        }
    };
    let cells = [TYPE, TERRAIN, CR, MORE]
        .into_iter()
        .filter(|key| !wide || *key != TYPE)
        .map(cell)
        .collect_view();
    let parts = wide.then(|| {
        let controls = controls.clone();
        let mut filters = filters.clone();
        let sort = filters.order.take().map(|(_, orders)| {
            let controls = controls.clone();
            sort_select(controls.sort, &orders, move |sort| controls.push(applied.get_untracked(), sort))
        });
        let panel = live(move || {
            let key = active.get();
            if key.is_empty() { return ().into_any(); }
            let content = if key == MORE {
                wide_filters(&controls, &filters)
            } else {
                let edit = Edit {
                    choices: applied.into(),
                    change: on({
                        let controls = controls.clone();
                        move |a| controls.push(a, controls.sort.get_untracked())
                    }),
                };
                let clear = move |_| {
                    edit.change.run(without(&applied.get_untracked(), key));
                    close();
                };
                view! {
                    {body(key, &controls, edit, adding)}
                    <button type="button" class="text-btn" on:click=clear>{ui_label("Clear")}</button>
                }.into_any()
            };
            let ticket = FocusTicket::take();
            request_animation_frame(move || {
                use wasm_bindgen::JsCast;
                if ticket.verdict() == Verdict::Proceed
                    && let Some(node) = document().get_element_by_id(&format!("creature-panel-{key}"))
                    && let Ok(Some(first)) = node.query_selector("button:not([disabled]), input")
                    && let Some(el) = first.dyn_ref::<web_sys::HtmlElement>()
                {
                    let _ = el.focus();
                }
            });
            view! {
                <div class="filter-panel creature-panel" id=format!("creature-panel-{key}")>{content}</div>
            }.into_fresh()
        });
        (sort, panel)
    });
    view! {
        <div class="creature-edit" on:keydown=move |event| {
            if !event.default_prevented() && event.key() == "Escape" && !active.get_untracked().is_empty() {
                event.prevent_default();
                close();
            }
        }>
            <div class="creature-bar" role="group" aria-label=ui_label("Filters")>{cells}</div>
            {parts}
        </div>
    }.into_any()
}

pub(in crate::views) fn bar(
    controls: &Controls,
    mut filters: Filters,
    field: AnyView,
    adding: Option<Adding>,
) -> AnyView {
    filters.strip = None;
    filters.menus.retain(|spec| spec.field != CR);
    let wide = crate::views::util::at_least_64rem();
    // A phone sheet can outlive its opener when the viewport becomes wide.
    let draft = Draft::new();
    let parts = {
        let controls = controls.clone();
        live(move || editor(&controls, &filters, adding, draft, wide.get()))
    };
    let controls = controls.clone();
    let language = use_ui_language();
    let note = move || {
        let language = language.get();
        let a = controls.applied.get();
        let mut lines = Vec::new();
        if let [first, second] = chosen_in(&a, TYPE).as_slice() {
            let first = facet_label(TYPE, first);
            let second = facet_label(TYPE, second);
            lines.push(format!(
                "{} {} {}",
                ui_facet(language, TYPE, &first),
                language.text("or", "oder"),
                ui_facet(language, TYPE, &second),
            ));
        }
        // The live budget belongs in the footer and the CR picker. A new
        // line here would move the quantity controls under the GM's finger.
        if party(&a) == Some("spent") {
            lines.push(
                ui_text(
                    language,
                    "No creature fits the remaining XP. Adding one will exceed the goal.",
                )
                .into(),
            );
        }
        controls.facets.with(|loaded| match loaded {
            Some(Err(_)) => {
                lines.push(ui_text(language, "The filters could not be loaded.").into())
            }
            Some(Ok(f)) if f.values(HABITAT_FACET).is_empty() => {
                lines.push(ui_text(language, "Terrain needs a newer rules library.").into())
            }
            Some(Ok(_)) if habitat::active(&a) => {
                for key in habitat::INCLUDES {
                    let n = extra(&controls, &a, key);
                    let included = has(&a, "include", key);
                    if n != 0 || included {
                        let note = match language {
                            UiLanguage::English => format!(
                                "{} {key} {} {}",
                                fmt::count(n),
                                if n == 1 { "habitat" } else { "habitats" },
                                if included { "included" } else { "left out" },
                            ),
                            UiLanguage::German => {
                                let (one, many) = if key == "broad" {
                                    ("allgemeiner Lebensraum", "allgemeine Lebensräume")
                                } else {
                                    ("unbekannter Lebensraum", "unbekannte Lebensräume")
                                };
                                let count = fmt::pluralize(n, one, many);
                                let state = if included {
                                    "einbezogen"
                                } else {
                                    "ausgeschlossen"
                                };
                                format!("{count} {state}")
                            }
                        };
                        lines.push(note);
                    }
                }
            }
            _ => {}
        });
        lines.join(" · ")
    };
    view! {<div class="list-controls">{field}{parts}</div>
    <p class="muted habitat-note" role="status">{note}</p>}
    .into_any()
}

pub(in crate::views) fn empty(
    controls: &Controls,
    a: &Facets,
    name: &str,
    book: Option<&str>,
    scope: crate::views::stat_search::Scope,
) -> AnyView {
    let language = use_ui_language().get();
    let fields = controls.fields();
    let mut ways = Vec::new();
    let mut offer = |label: &str, choices: Facets, query: &str| {
        let n = if query.is_empty() && !name.is_empty() {
            fields.named.with(|rows| {
                fields
                    .read(|f| f.rows(&choices, &vec![true; rows.len()]).len())
                    .unwrap_or(0)
            })
        } else {
            fields.rows(&choices)
        };
        if n > 0 {
            let href = (controls.route_with)(choices, query.into(), controls.sort.get()).href();
            ways.push(
                Row::link(ui_text(language, label), href)
                    .click(on(focus_heading_later))
                    .value(fmt::count(n))
                    .view(),
            );
        }
    };
    if habitat::active(a) {
        for (key, label) in [
            ("broad", "Include broad habitats"),
            ("unknown", "Include unknown habitats"),
        ] {
            let mut next = a.clone();
            next.push(("include".into(), key.into()));
            offer(label, next, name);
        }
    }
    for (k, label) in [
        (TYPE, "Any type"),
        (TERRAIN, "Any terrain and climate"),
        (CR, "Any CR"),
        ("size", "Any size"),
        (categories::BOOK_MENU.field, "Any book"),
        (categories::CREATURE_ALIGNMENT_MENU.field, "Any alignment"),
        (categories::CREATURE_SUBTYPE_MENU.field, "Any subtype"),
        (categories::CREATURE_GROUP_MENU.field, "Monsters and NPCs"),
    ] {
        let next = without(a, k);
        if next.len() != a.len() {
            offer(label, next, name);
        }
    }
    if !name.is_empty() {
        let clear = if scope.active.get() {
            "Clear the stat block search"
        } else {
            "Clear the name"
        };
        offer(clear, a.clone(), "");
    }
    let plain: Facets = a
        .iter()
        .filter(|(k, _)| !FIELDS.contains(&k.as_str()) && k != PARTY)
        .cloned()
        .collect();
    let mut line = crate::views::live_list::empty_line(
        language,
        cast_iron_schema::EntryKind::Creature,
        &plain,
        name,
        book,
    );
    if party(a) == Some("spent") {
        line = ui_text(
            language,
            "Choose another CR limit or adjust the goal in Encounter.",
        )
        .into();
    } else if habitat::active(a) {
        let habitat = summary(language, a, TERRAIN);
        line = match language {
            UiLanguage::English => format!(
                "No matches for {} with these filters.",
                habitat.to_lowercase()
            ),
            UiLanguage::German => format!("{habitat}: Keine Treffer mit diesen Filtern."),
        };
    }
    if party(a).is_some() && party(a) != Some("spent") {
        line.push_str(ui_text(language, " The CR limit comes from party XP."));
    }
    view!{
        <p>{line}</p>
        {scope.suggestion()}
        {(!ways.is_empty()).then(||rows(ways))}
        <p class="empty-actions"><a class="count-action" href=Route::books_manage().href()>{ui_label("Manage books")}</a></p>
    }.into_any()
}
