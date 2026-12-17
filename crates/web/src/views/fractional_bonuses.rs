use crate::class_summary::{Rate, progression_rates};
use crate::fractional_bonuses::{
    ATTACK_RATES, Bonuses, Class, SAVE_NAMES, fraction, integer, total,
};
use crate::library::use_library;
use crate::route::Route;
use crate::views::util::set_title;
use cast_iron_schema::{EntryId, EntryKind};
use leptos::{prelude::*, task::spawn_local};
use wasm_bindgen::JsCast;

const RULE: &str = "ref/rule/fractional-base-bonuses";
const BONUS_NAMES: [&str; 4] = ["BAB", SAVE_NAMES[0], SAVE_NAMES[1], SAVE_NAMES[2]];

#[derive(Clone)]
struct Draft {
    key: u32,
    title: Option<String>,
    loading: bool,
    levels: String,
    attack: Option<Rate>,
    saves: [Option<bool>; 3],
}

impl Draft {
    fn new(key: u32) -> Self {
        Self {
            key,
            title: None,
            loading: false,
            levels: "1".into(),
            attack: None,
            saves: [None; 3],
        }
    }

    fn class(&self) -> Option<Class> {
        let [fortitude, reflex, will] = self.saves;
        Some(Class {
            levels: self.levels.parse().ok()?,
            attack: self.attack?,
            good_saves: [fortitude?, reflex?, will?],
        })
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Session {
    rows: RwSignal<Vec<Draft>>,
    next: StoredValue<u32>,
}

impl Session {
    pub(crate) fn provide() {
        // Retain the current calculation while the reader opens a linked rule and comes back.
        provide_context(Self {
            rows: RwSignal::new(vec![Draft::new(1)]),
            next: StoredValue::new(2),
        });
    }

    fn read<T>(self, key: u32, read: impl FnOnce(&Draft) -> T) -> Option<T> {
        self.rows
            .with(|rows| rows.iter().find(|row| row.key == key).map(read))
    }

    fn edit(self, key: u32, change: impl FnOnce(&mut Draft)) {
        self.rows.try_update(|rows| {
            if let Some(row) = rows.iter_mut().find(|row| row.key == key) {
                change(row);
            }
        });
    }

    fn add(self) -> u32 {
        let key = self.next.get_value();
        self.next.set_value(key + 1);
        self.rows.update(|rows| rows.push(Draft::new(key)));
        key
    }

    fn combined(self) -> Option<Bonuses> {
        self.rows.with(|rows| {
            if rows.is_empty() {
                return None;
            }
            let classes = rows.iter().map(Draft::class).collect::<Option<Vec<_>>>()?;
            Some(total(classes))
        })
    }
}

fn focus_after_render(id: String) {
    request_animation_frame(move || {
        let element = web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| document.get_element_by_id(&id))
            .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok());
        if let Some(element) = element {
            let _ = element.focus();
        }
    });
}

struct ClassChoice {
    id: EntryId,
    title: String,
    search: String,
}

#[component]
pub fn FractionalBonuses() -> impl IntoView {
    set_title("Fractional bonuses");
    let session = expect_context::<Session>();
    let library = use_library();
    let rule = EntryId::parse(RULE)
        .ok()
        .filter(|id| library.stub(id).is_some())
        .map(|id| {
            Route::Entry {
                id,
                anchor: None,
                book: None,
                section: None,
                arch: Default::default(),
            }
            .href()
        });
    let mut choices: Vec<ClassChoice> = library
        .catalog()
        .entries
        .iter()
        .filter(|entry| matches!(entry.kind, EntryKind::Class | EntryKind::PrestigeClass))
        .map(|entry| ClassChoice {
            id: entry.id.clone(),
            search: entry.title.to_lowercase(),
            title: entry.title.clone(),
        })
        .collect();
    cast_iron_sort::sort_by(&mut choices, |a, b| a.search.cmp(&b.search));
    let choices = StoredValue::new(choices);
    let combined = Memo::new(move |_| session.combined());
    view! {
        <div class="fractional-bonuses">
            <a class="worksheet-link" href=Route::Quick.href()>"‹ Tools"</a>
            <h1>"Fractional bonuses"</h1>
            <p>
                "Combine class levels using the optional Pathfinder Unchained rule. "
                "Add the fractions before rounding down. Each good save gets its +2 bonus once."
                {rule.map(|href| view! { " " <a href=href>"Read the rule"</a> })}
            </p>
            <section class="fractional-total" aria-labelledby="fractional-total">
                <h2 id="fractional-total">"Combined base bonuses"</h2>
                <div aria-live="polite">
                    <BonusValues values=Signal::derive(move || combined.get()) rounded=true />
                    <Show when=move || combined.get().is_none()>
                        <p class="subtle">"Enter levels and progressions for each class to see the totals."</p>
                    </Show>
                </div>
            </section>
            <div class="worksheet-heading">
                <h2>"Classes"</h2>
                <button type="button" class="btn" id="fractional-add" on:click=move |_| {
                    let key = session.add();
                    focus_after_render(format!("fractional-levels-{key}"));
                }>"Add class"</button>
            </div>
            <For each=move || session.rows.with(|rows| rows.iter().map(|row| row.key).collect::<Vec<_>>())
                key=|key| *key
                children=move |key| view! { <ClassRow session key choices /> } />
        </div>
    }
}

#[component]
fn BonusValues(
    values: Signal<Option<Bonuses>>,
    #[prop(default = false)] rounded: bool,
) -> impl IntoView {
    view! {
        <dl class="fractional-values">
            {BONUS_NAMES.into_iter().enumerate().map(move |(index, name)| view! {
                <div>
                    <dt>{name}</dt>
                    <dd>{move || match values.get() {
                        Some(values) if rounded => format!("+{}", integer(values[index])),
                        Some(values) => fraction(values[index]),
                        None => "—".into(),
                    }}</dd>
                    {rounded.then(|| view! {
                        <dd class="subtle">{move || values.get().map(|values| fraction(values[index]))}</dd>
                    })}
                </div>
            }).collect_view()}
        </dl>
    }
}

#[component]
fn ClassRow(session: Session, key: u32, choices: StoredValue<Vec<ClassChoice>>) -> impl IntoView {
    let contribution = Memo::new(move |_| {
        session
            .read(key, Draft::class)
            .flatten()
            .map(Class::contribution)
    });
    let invalid_levels = move || {
        session
            .read(key, |row| {
                row.levels.parse::<std::num::NonZeroU16>().is_err()
            })
            .unwrap_or(false)
    };
    view! {
        <section class="fractional-row" aria-label=format!("Class {key}")>
            <div class="worksheet-heading">
                <h3>{move || session.read(key, |row| row.title.clone())
                    .flatten().unwrap_or_else(|| format!("Class {key}"))}</h3>
                <button type="button" class="btn" on:click=move |_| {
                    session.rows.update(|rows| rows.retain(|row| row.key != key));
                    focus_after_render("fractional-add".into());
                }>"Remove class"</button>
            </div>
            <ClassPicker session key choices />
            <label class="fractional-level">
                "Levels"
                <input type="number" min="1" max="65535" step="1" inputmode="numeric"
                    id=format!("fractional-levels-{key}")
                    aria-invalid=move || invalid_levels().to_string()
                    prop:value=move || session.read(key, |row| row.levels.clone()).unwrap_or_default()
                    on:input=move |event| session.edit(key, |row| row.levels = event_target_value(&event)) />
            </label>
            <Show when=invalid_levels>
                <p class="error">"Enter a whole number of levels between 1 and 65,535."</p>
            </Show>
            <div class="fractional-rates">
                <RateChoice session key field=Field::Attack />
                {(0..3).map(move |index| view! { <RateChoice session key field=Field::Save(index) /> }).collect_view()}
            </div>
            <h4>"Class contribution"</h4>
            <BonusValues values=Signal::derive(move || contribution.get()) />
        </section>
    }
}

#[component]
fn ClassPicker(
    session: Session,
    key: u32,
    choices: StoredValue<Vec<ClassChoice>>,
) -> impl IntoView {
    let library = use_library();
    let open = RwSignal::new(false);
    let query = RwSignal::new(String::new());
    let trigger = NodeRef::<leptos::html::Button>::new();
    let close = move || {
        open.set(false);
        if let Some(trigger) = trigger.get_untracked() {
            let _ = trigger.focus();
        }
    };
    let loading = move || session.read(key, |row| row.loading).unwrap_or(false);
    let select = Callback::new(move |(id, title): (EntryId, String)| {
        session.edit(key, |row| {
            row.title = Some(title);
            row.attack = None;
            row.saves = [None; 3];
            row.loading = true;
        });
        close();
        let library = library.clone();
        spawn_local(async move {
            let (attack, saves) = library
                .entry(&id)
                .await
                .map(|entry| progression_rates(&entry.body))
                .unwrap_or_default();
            session.edit(key, |row| {
                row.attack = attack;
                row.saves =
                    SAVE_NAMES.map(|name| saves.as_ref().map(|saves| saves.contains(&name)));
                row.loading = false;
            });
        });
    });
    view! {
        <div class="fractional-picker" on:keydown=move |event: web_sys::KeyboardEvent| {
            if event.key() == "Escape" && open.get_untracked() {
                event.prevent_default();
                close();
            }
        }>
            <button type="button" class="btn" node_ref=trigger aria-expanded=move || open.get().to_string()
                aria-disabled=move || loading().to_string()
                on:click=move |_| {
                    if !loading() { open.update(|open| *open = !*open); }
                }>"Choose a class"</button>
            <Show when=move || open.get()>
                <div class="fractional-picker-panel">
                    <label>"Find a class"
                        <input type="search" prop:value=move || query.get()
                            on:input=move |event| query.set(event_target_value(&event)) />
                    </label>
                    <div class="worksheet-choice-list" role="group" aria-label="Matching classes">
                        {move || {
                            let needle = query.with(|query| query.trim().to_lowercase());
                            choices.with_value(|choices| {
                                let matches = choices.iter().filter(|class| class.search.contains(&needle))
                                    .map(|class| {
                                        let id = class.id.clone();
                                        let title = class.title.clone();
                                        let label = title.clone();
                                        view! { <button type="button" class="quick-search-row worksheet-result"
                                            on:click=move |_| select.run((id.clone(), title.clone()))>{label}</button> }
                                    }).collect::<Vec<_>>();
                                if matches.is_empty() {
                                    view! { <p>"No matching classes."</p> }.into_any()
                                } else {
                                    matches.into_iter().collect_view().into_any()
                                }
                            })
                        }}
                    </div>
                </div>
            </Show>
            <p class="subtle fractional-status" role="status">{move || {
                session.read(key, |row| {
                    if row.loading {
                        "Reading the class table…"
                    } else if row.title.is_some() && (row.attack.is_none() || row.saves.contains(&None)) {
                        "Choose the remaining progressions from the class rules."
                    } else {
                        ""
                    }
                }).unwrap_or_default()
            }}</p>
        </div>
    }
}

#[derive(Clone, Copy)]
enum Field {
    Attack,
    Save(usize),
}

impl Field {
    fn label(self) -> &'static str {
        match self {
            Self::Attack => "Base attack",
            Self::Save(index) => SAVE_NAMES[index],
        }
    }

    fn choice(self, row: &Draft) -> Option<usize> {
        match self {
            Self::Attack => row
                .attack
                .and_then(|rate| ATTACK_RATES.iter().position(|item| *item == rate)),
            Self::Save(index) => row.saves[index].map(|good| usize::from(!good)),
        }
    }

    fn set(self, row: &mut Draft, choice: usize) {
        match self {
            Self::Attack => row.attack = Some(ATTACK_RATES[choice]),
            Self::Save(index) => row.saves[index] = Some(choice == 0),
        }
    }
}

#[component]
fn RateChoice(session: Session, key: u32, field: Field) -> impl IntoView {
    let choices: &[&str] = match field {
        Field::Attack => &["Full", "Three-quarter", "Half"],
        Field::Save(_) => &["Good", "Poor"],
    };
    let name = format!("fractional-{key}-{}", field.label());
    view! {
        <fieldset disabled=move || session.read(key, |row| row.loading).unwrap_or(false)>
            <legend>{field.label()}</legend>
            {choices.iter().enumerate().map(|(index, label)| view! {
                <label>
                    <input type="radio" name=name.clone()
                        prop:checked=move || session.read(key, |row| field.choice(row)) == Some(Some(index))
                        on:change=move |_| session.edit(key, |row| field.set(row, index)) />
                    {*label}
                </label>
            }).collect_view()}
        </fieldset>
    }
}
