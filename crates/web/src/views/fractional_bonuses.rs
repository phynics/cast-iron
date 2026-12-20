use crate::class_summary::{ProgressionRates, Rate, SAVE_NAMES, progression_rates};
use crate::focus_guard::{FocusTicket, Verdict};
use crate::fractional_bonuses::{
    ATTACK_RATES, Bonuses, Class, Summary, fraction, integer, summarize,
};
use crate::library::{LibraryError, use_library};
use crate::route::Route;
use crate::views::crumbs::{Crumb, Crumbs};
use crate::views::util::{kind_name, set_title};
use cast_iron_schema::{EntryId, EntryKind};
use leptos::{prelude::*, task::spawn_local};
use wasm_bindgen::JsCast;

const RULE: &str = "ref/rule/fractional-base-bonuses";
const BONUS_NAMES: [&str; 4] = ["BAB", SAVE_NAMES[0], SAVE_NAMES[1], SAVE_NAMES[2]];

#[derive(Clone)]
struct Draft {
    key: u32,
    entry: Option<EntryId>,
    title: Option<String>,
    loading: bool,
    load_seq: u32,
    load_error: bool,
    levels: String,
    attack: Option<Rate>,
    saves: [Option<bool>; 3],
}

impl Draft {
    fn new(key: u32) -> Self {
        Self {
            key,
            entry: None,
            title: None,
            loading: false,
            load_seq: 0,
            load_error: false,
            levels: "1".into(),
            attack: None,
            saves: [None; 3],
        }
    }

    fn start_load(&mut self, id: EntryId, title: String) -> u32 {
        self.entry = Some(id);
        self.title = Some(title);
        self.attack = None;
        self.saves = [None; 3];
        self.loading = true;
        self.load_error = false;
        self.load_seq += 1;
        self.load_seq
    }

    fn finish_load(&mut self, seq: u32, result: Result<ProgressionRates, LibraryError>) {
        if self.load_seq != seq {
            return;
        }
        self.loading = false;
        self.load_error = result.is_err();
        if let Ok((attack, saves)) = result {
            // Only fill fields the reader has left unset since selecting this class.
            self.attack = self.attack.or(attack);
            for (current, default) in self.saves.iter_mut().zip(saves) {
                *current = current.or(default);
            }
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

    fn edit<T>(self, key: u32, change: impl FnOnce(&mut Draft) -> T) -> Option<T> {
        self.rows
            .try_update(|rows| rows.iter_mut().find(|row| row.key == key).map(change))
            .flatten()
    }

    fn add(self) -> u32 {
        let key = self.next.get_value();
        self.next.set_value(key + 1);
        self.rows.update(|rows| rows.push(Draft::new(key)));
        key
    }

    fn remove(self, key: u32) -> Option<u32> {
        let mut next_focus = None;
        self.rows.update(|rows| {
            if let Some(pos) = rows.iter().position(|row| row.key == key) {
                rows.remove(pos);
                next_focus = rows.get(pos).or_else(|| rows.last()).map(|row| row.key);
            }
        });
        next_focus
    }

    fn position(self, key: u32) -> Option<usize> {
        self.rows
            .with(|rows| rows.iter().position(|row| row.key == key).map(|i| i + 1))
    }

    fn combined(self) -> Option<Summary> {
        self.rows.with(|rows| {
            if rows.is_empty() {
                return None;
            }
            let classes = rows.iter().map(Draft::class).collect::<Option<Vec<_>>>()?;
            Some(summarize(classes))
        })
    }
}

fn dom_id(prefix: &str, key: u32) -> String {
    format!("{prefix}-{key}")
}

fn focus_after_render(id: String) {
    let ticket = FocusTicket::take();
    request_animation_frame(move || {
        if ticket.verdict() != Verdict::Proceed {
            return;
        }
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
    detail: String,
}

fn class_choices(library: &crate::library::Library) -> Vec<ClassChoice> {
    let mut choices: Vec<ClassChoice> = library
        .catalog()
        .entries
        .iter()
        .filter(|entry| {
            matches!(entry.kind, EntryKind::Class | EntryKind::PrestigeClass)
                && library.is_stub_active(entry)
        })
        .map(|entry| {
            let kind = kind_name(entry.kind);
            let book = library
                .source(library.row_book(entry))
                .map(|source| source.title.as_str());
            let detail = match book {
                Some(book) => format!("{kind} · {book}"),
                None => kind.to_string(),
            };
            ClassChoice {
                id: entry.id.clone(),
                search: entry.title.to_lowercase(),
                title: entry.title.clone(),
                detail,
            }
        })
        .collect();
    cast_iron_sort::sort_by(&mut choices, |a, b| {
        a.search.cmp(&b.search).then_with(|| a.id.cmp(&b.id))
    });
    choices
}

#[component]
pub fn FractionalBonuses() -> impl IntoView {
    set_title("Fractional bonuses");
    let session = expect_context::<Session>();
    let library = use_library();
    let rule = EntryId::parse(RULE)
        .ok()
        .filter(|id| library.stub(id).is_some())
        .map(|id| Route::entry(id).href());
    let choices = StoredValue::new(class_choices(&library));
    let combined = Memo::new(move |_| session.combined());
    view! {
        <div class="fractional-bonuses">
            <Crumbs items=vec![Crumb::new("Tools", Route::Quick)] />
            <h1>"Fractional bonuses"</h1>
            <p>
                "Combine class levels using the optional Pathfinder Unchained rule. "
                "Add the fractions before rounding down. Each good save gets its +2 bonus once."
                {rule.map(|href| view! { " " <a href=href>"Read the rule"</a> })}
            </p>
            <section class="fractional-total" aria-labelledby="fractional-total">
                <h2 id="fractional-total">"Combined base bonuses"</h2>
                <div aria-live="polite">
                    <p class="subtle fractional-total-level">{move || {
                        combined
                            .get()
                            .map(|summary| format!("Total level: {}", summary.total_levels))
                            .unwrap_or_default()
                    }}</p>
                    <BonusValues summary=combined rounded=true />
                    <Show when=move || combined.get().is_none()>
                        <p class="subtle">"Enter levels and progressions for each class to see the totals."</p>
                    </Show>
                </div>
            </section>
            <div class="worksheet-heading">
                <h2>"Classes"</h2>
                <button type="button" class="btn" id="fractional-add" on:click=move |_| {
                    let key = session.add();
                    focus_after_render(dom_id("fractional-choose", key));
                }>"Add class"</button>
            </div>
            <For each=move || session.rows.with(|rows| rows.iter().map(|row| row.key).collect::<Vec<_>>())
                key=|key| *key
                children=move |key| view! { <ClassRow session key choices /> } />
        </div>
    }
}

fn bonus_detail(values: Bonuses, index: usize, summary: Option<Summary>) -> String {
    let base = fraction(values[index]);
    if let Some((save, summary)) = index.checked_sub(1).zip(summary)
        && summary.good_save_bonus[save]
    {
        return format!("{base} · Includes +2 once");
    }
    base
}

fn read_bonuses(
    values: Option<Memo<Option<Bonuses>>>,
    summary: Option<Memo<Option<Summary>>>,
) -> Option<Bonuses> {
    summary.map_or_else(
        || values.and_then(|v| v.get()),
        |s| s.get().map(|s| s.bonuses),
    )
}

#[component]
fn BonusValues(
    #[prop(optional)] values: Option<Memo<Option<Bonuses>>>,
    #[prop(optional)] summary: Option<Memo<Option<Summary>>>,
    #[prop(default = false)] rounded: bool,
) -> impl IntoView {
    view! {
        <dl class="fractional-values">
            {BONUS_NAMES.into_iter().enumerate().map(move |(index, name)| view! {
                <div>
                    <dt>{name}</dt>
                    <dd>{move || match read_bonuses(values, summary) {
                        Some(values) if rounded => format!("+{}", integer(values[index])),
                        Some(values) => fraction(values[index]),
                        None => "—".into(),
                    }}</dd>
                    {rounded.then(|| view! {
                        <dd class="subtle">{move || {
                            read_bonuses(values, summary)
                                .map(|values| bonus_detail(values, index, summary.and_then(|s| s.get())))
                        }}</dd>
                    })}
                </div>
            }).collect_view()}
        </dl>
    }
}

fn row_name(session: Session, key: u32) -> String {
    session
        .read(key, |row| row.title.clone())
        .flatten()
        .unwrap_or_else(|| {
            let pos = session.position(key).unwrap_or(1);
            format!("Class {pos}")
        })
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
    let heading_id = dom_id("fractional-heading", key);
    let heading_id_for_section = heading_id.clone();
    let error_id = dom_id("fractional-levels-error", key);
    let error_id_for_input = error_id.clone();
    view! {
        <section class="fractional-row" aria-labelledby=heading_id_for_section>
            <div class="worksheet-heading">
                <h3 id=heading_id>{move || row_name(session, key)}</h3>
                <button type="button" class="btn"
                    aria-label=move || format!("Remove {}", row_name(session, key))
                    on:click=move |_| {
                        let target = session
                            .remove(key)
                            .map_or_else(|| "fractional-add".into(), |next| dom_id("fractional-choose", next));
                        focus_after_render(target);
                    }>"Remove class"</button>
            </div>
            <ClassPicker session key choices />
            <label class="fractional-level">
                "Levels"
                <input type="number" min="1" max="65535" step="1" inputmode="numeric"
                    id=dom_id("fractional-levels", key)
                    aria-invalid=move || invalid_levels().to_string()
                    aria-describedby=move || invalid_levels().then(|| error_id_for_input.clone())
                    prop:value=move || session.read(key, |row| row.levels.clone()).unwrap_or_default()
                    on:input=move |event| {
                        session.edit(key, |row| row.levels = event_target_value(&event));
                    } />
            </label>
            <Show when=invalid_levels>
                <p class="error" id=error_id.clone() role="alert">"Enter a whole number of levels between 1 and 65,535."</p>
            </Show>
            <div class="fractional-rates">
                <RateChoice session key field=Field::Attack />
                {(0..3).map(move |index| view! { <RateChoice session key field=Field::Save(index) /> }).collect_view()}
            </div>
            <h4>"Class contribution"</h4>
            <BonusValues values=contribution />
        </section>
    }
}

fn select_class(
    library: StoredValue<crate::library::Library, LocalStorage>,
    session: Session,
    key: u32,
    id: EntryId,
    title: String,
) {
    let Some(seq) = session.edit(key, |row| row.start_load(id.clone(), title)) else {
        return;
    };
    let library = library.get_value();
    spawn_local(async move {
        let result = library
            .entry(&id)
            .await
            .map(|entry| progression_rates(&entry.body));
        session.edit(key, |row| row.finish_load(seq, result));
    });
}

#[component]
fn ClassPicker(
    session: Session,
    key: u32,
    choices: StoredValue<Vec<ClassChoice>>,
) -> impl IntoView {
    let library = StoredValue::new_local(use_library());
    let open = RwSignal::new(false);
    let query = RwSignal::new(String::new());
    let trigger = NodeRef::<leptos::html::Button>::new();
    let find_id = dom_id("fractional-find", key);
    let find_id_on_click = find_id.clone();
    let close = move || {
        open.set(false);
        query.set(String::new());
        if let Some(trigger) = trigger.get_untracked() {
            let _ = trigger.focus();
        }
    };
    let has_class = move || {
        session
            .read(key, |row| row.title.is_some())
            .unwrap_or(false)
    };
    let class_href = move || {
        session
            .read(key, |row| row.entry.clone())
            .flatten()
            .map(|id| Route::entry(id).href())
    };
    let class_link_label = move || {
        session
            .read(key, |row| {
                row.entry
                    .as_ref()
                    .and(row.title.as_ref())
                    .map(|title| format!("Open {title} rules"))
            })
            .flatten()
            .unwrap_or_default()
    };
    view! {
        <div class="fractional-picker" on:keydown=move |event: web_sys::KeyboardEvent| {
            if event.key() == "Escape" && open.get_untracked() {
                event.prevent_default();
                close();
            }
        }>
            <div class="fractional-picker-actions">
                <button type="button" class="btn" id=dom_id("fractional-choose", key)
                    node_ref=trigger aria-expanded=move || open.get().to_string()
                    on:click=move |_| {
                        if open.get_untracked() {
                            open.set(false);
                            query.set(String::new());
                        } else {
                            open.set(true);
                            focus_after_render(find_id_on_click.clone());
                        }
                    }>
                    {move || if has_class() { "Change class" } else { "Choose a class" }}
                </button>
                <a class="fractional-class-link" href=class_href>{class_link_label}</a>
            </div>
            <Show when=move || open.get()>
                <div class="fractional-picker-panel">
                    <label>"Find a class"
                        <input type="search" id=find_id.clone() prop:value=move || query.get()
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
                                        let detail = class.detail.clone();
                                        view! {
                                            <button type="button" class="quick-search-row worksheet-result"
                                                on:click=move |_| {
                                                    select_class(library, session, key, id.clone(), title.clone());
                                                    close();
                                                }>
                                                <span class="quick-search-name">{label}</span>
                                                <span class="quick-search-meta">{detail}</span>
                                            </button>
                                        }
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
                    } else if row.load_error {
                        "Couldn’t read the class table. Enter progressions manually or select the class again."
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
        <fieldset>
            <legend>{field.label()}</legend>
            {choices.iter().enumerate().map(|(index, label)| view! {
                <label>
                    <input type="radio" name=name.clone()
                        prop:checked=move || session.read(key, |row| field.choice(row)) == Some(Some(index))
                        on:change=move |_| {
                            session.edit(key, |row| field.set(row, index));
                        } />
                    {*label}
                </label>
            }).collect_view()}
        </fieldset>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wizard() -> EntryId {
        EntryId::parse("ref/class/wizard").unwrap()
    }

    #[test]
    fn only_the_latest_selection_can_finish_an_a_b_a_load() {
        let mut row = Draft::new(1);
        let first = row.start_load(wizard(), "Wizard".into());
        let other = row.start_load(EntryId::parse("ref/class/rogue").unwrap(), "Rogue".into());
        let latest = row.start_load(wizard(), "Wizard".into());

        row.finish_load(other, Ok((Some(Rate::Medium), [Some(false); 3])));
        assert!(row.loading);
        assert_eq!(row.attack, None);
        row.finish_load(
            latest,
            Ok((Some(Rate::Poor), [None, Some(false), Some(true)])),
        );
        row.finish_load(first, Err(LibraryError::Missing("wizard shard".into())));

        assert!(!row.loading);
        assert!(!row.load_error);
        assert_eq!(row.attack, Some(Rate::Poor));
        assert_eq!(row.saves, [None, Some(false), Some(true)]);
    }

    #[test]
    fn manual_edits_survive_a_failed_read_and_a_successful_read_fills_only_blanks() {
        let mut row = Draft::new(1);
        let first = row.start_load(wizard(), "Wizard".into());
        Field::Attack.set(&mut row, 0);
        row.finish_load(first, Err(LibraryError::Missing("wizard shard".into())));
        assert!(row.load_error);
        assert!(!row.loading);
        assert_eq!(row.attack, Some(Rate::Good));

        let retry = row.start_load(wizard(), "Wizard".into());
        assert!(!row.load_error);
        row.levels = "3".into();
        Field::Attack.set(&mut row, 1);
        Field::Save(2).set(&mut row, 1);
        row.finish_load(
            retry,
            Ok((Some(Rate::Poor), [Some(false), Some(false), Some(true)])),
        );
        assert!(!row.loading);
        assert_eq!(row.class().unwrap().contribution(), [27, 12, 12, 12]);
    }

    #[test]
    fn a_completion_for_a_removed_row_cannot_edit_its_replacement() {
        Owner::new().with(|| {
            Session::provide();
            let session = expect_context::<Session>();
            let seq = session
                .edit(1, |row| row.start_load(wizard(), "Wizard".into()))
                .unwrap();
            session.remove(1);
            let replacement = session.add();
            assert_eq!(
                session.edit(1, |row| row
                    .finish_load(seq, Ok((Some(Rate::Poor), [Some(false); 3])))),
                None
            );
            assert_eq!(session.read(replacement, |row| row.attack), Some(None));
        });
    }
}
