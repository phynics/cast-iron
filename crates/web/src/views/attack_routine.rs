//! The attack worksheet: a session above the router, of which the characters are saved.

use std::time::Duration;

use cast_iron_schema::EntryId;
use leptos::leptos_dom::helpers::{TimeoutHandle, set_timeout_with_handle};
use leptos::prelude::*;
use wasm_bindgen::JsCast;

use crate::attack_routine::*;
use crate::focus_guard::{focus_after_render, focus_by_id};
use crate::route::Route;
use crate::views::crumbs::{Crumb, Crumbs};
use crate::views::dialog_entries::DialogEntries;
use crate::views::fresh::IntoFresh;
use crate::views::icons;
use crate::views::util::set_title;

mod character;
mod editor;
mod fields;
mod roll;
mod rows;
mod session;
mod sheet;
mod turn;

use editor::Draft;
use fields::*;
pub(crate) use session::Session;
use sheet::{Sheet, Sheets};

/// The id of the page's H1, which can take the focus.
const TITLE: &str = "attack-routine-title";

/// From this size a roll shows its sum under the rolls, and needs no sheet.
const WIDE: &str = "(min-width: 48rem) and (min-height: 40rem)";

#[derive(Clone, Copy)]
struct Page {
    session: Session,
    routine: Memo<Routine>,
    sequence: Memo<Sequence>,
    /// The roll that the reader looks at. `None` is the single attack.
    chosen: RwSignal<Option<Source>>,
    /// That roll with its place. A roll that is gone gives way to the first.
    chosen_roll: Memo<(Option<usize>, Roll)>,
    sheets: Sheets,
    wide: ReadSignal<bool>,
    /// The values stand on the page: nobody had entered them when the page or a weapon was opened.
    values_open: RwSignal<bool>,
    draft: RwSignal<Draft>,
    change: RwSignal<roll::ChangeDraft>,
    named: RwSignal<Additional>,
}

impl Page {
    /// The name of a weapon, or what to do without one.
    fn weapon_name(self, id: Option<WeaponId>) -> String {
        let name = id.and_then(|id| {
            self.session
                .sheet
                .with(|s| s.weapon(id).map(|weapon| weapon.name.clone()))
        });
        name.unwrap_or_else(|| "Choose a weapon".into())
    }

    /// Every weapon that a hand can hold: its id, its name and its damage.
    fn hand_weapons(self) -> Vec<(WeaponId, String, String)> {
        self.session.sheet.with_untracked(|s| {
            let list = s
                .weapons
                .iter()
                .filter(|(_, weapon)| weapon.natural.is_none());
            list.map(|(id, weapon)| (*id, weapon.name.clone(), weapon_line(weapon)))
                .collect()
        })
    }

    /// The bonuses for the title of a sheet that changes them.
    fn short_result(self) -> impl IntoView + 'static {
        move || self.sequence.with(|s| s.bonuses().join("/"))
    }

    fn shows_values(self) -> bool {
        self.values_open.get() || self.session.sheet.with(|s| s.weapons.is_empty())
    }

    /// The values leave the page after a sheet closes, never while the reader enters them.
    fn settle_values(self) {
        if !self.session.sheet.with_untracked(Worksheet::has_no_values) {
            self.values_open.set(false);
        }
    }

    /// Moves the focus and leaves the page where it is.
    fn focus_in_place(self, id: &str) {
        let top = window().scroll_y().unwrap_or_default();
        focus_by_id(id);
        window().scroll_to_with_x_and_y(0.0, top);
    }

    fn choose(self, source: Option<Source>, opener: Option<web_sys::HtmlElement>) {
        self.chosen.set(source);
        if !self.wide.get_untracked() {
            self.sheets.open(Sheet::Roll, opener);
        }
    }
}

/// `1d8, 19–20/×2`
fn weapon_line(weapon: &Weapon) -> String {
    let crit = Breakdown::crit_of(&weapon.crit);
    match crit.as_str() {
        "" => weapon.base.clone(),
        crit => format!("{}, {crit}", weapon.base),
    }
}

#[component]
pub(crate) fn AttackRoutine() -> impl IntoView {
    set_title("Attack routine");
    let session = expect_context::<Session>();
    let sheet = session.sheet;
    let sequence = Memo::new(move |_| sheet.with(Worksheet::sequence));
    let chosen = RwSignal::new(Some(Source::Primary(0)));
    let page = Page {
        session,
        routine: Memo::new(move |_| sheet.with(|s| s.routine)),
        sequence,
        chosen,
        chosen_roll: Memo::new(move |_| {
            sequence.with(|s| {
                let Some(source) = chosen.get() else {
                    return (None, s.follow_up.clone());
                };
                let index = s
                    .rows
                    .iter()
                    .position(|roll| roll.source == source)
                    .unwrap_or(0);
                match s.rows.get(index) {
                    Some(roll) => (Some(index), roll.clone()),
                    None => (None, s.follow_up.clone()),
                }
            })
        }),
        sheets: Sheets::new(),
        wide: crate::views::util::matches_media(WIDE),
        values_open: RwSignal::new(false),
        draft: RwSignal::new(Draft::default()),
        change: RwSignal::new(roll::ChangeDraft::default()),
        named: RwSignal::new(Additional::default()),
    };
    provide_context(page);
    session.refresh_on_mount();
    // Another tab may have changed the characters while this one was out of view.
    let shown =
        window_event_listener_untyped("visibilitychange", move |_| session.refresh_on_mount());
    on_cleanup(move || shown.remove());
    let ready = Memo::new(move |_| session.can_edit() || session.error().is_some());
    crate::views::util::effect(move || {
        if ready.get() {
            page.values_open
                .set(sheet.with_untracked(Worksheet::has_no_values));
        }
    });
    let corrupt = Memo::new(move |_| session.corrupt());
    let empty = Memo::new(move |_| sheet.with(|s| s.weapons.is_empty()));
    view! {
        <div class="wide tool-page attack-page">
            <div class="attack-view">
                <div class="tool-head">
                    <Crumbs items=vec![Crumb::new("Tools", Route::Quick)] />
                    <h1 id=TITLE tabindex="-1">"Attack routine"</h1>
                </div>
                <div class="attack-notices">
                    <p class="error" role="alert">{move || session.error()}</p>
                    <button type="button" class="btn" hidden=move || !session.can_retry()
                        on:click=move |_| {
                            // The button goes away when the retry works.
                            focus_by_id(TITLE);
                            session.retry();
                        }>"Retry"</button>
                    {move || corrupt.get().map(|(message, raw)| crate::views::saved_record::recovery(
                        "Your saved characters can't be read",
                        "Copy the saved data below if you want to keep a copy, then delete the saved characters to start fresh.",
                        view! {
                            <div class="actions">
                                <button type="button" class="btn" on:click=move |_| page.sheets.open(Sheet::Reset, None)>
                                    "Delete saved characters"
                                </button>
                            </div>
                        }.into_any(),
                        &message,
                        &raw,
                    ))}
                </div>
                <Announcer />
                {move || (ready.get() && corrupt.with(Option::is_none)).then(|| view! {
                    <Bar />
                    <section class="attack-result" aria-label="Rolls">
                        <div class="attack-card">
                            {move || if empty.get() {
                                view! { <p class="tool-rows attack-first">"Add a weapon and your base attack to see your rolls."</p> }.into_any()
                            } else {
                                view! { <Rolls /> }.into_any()
                            }}
                        </div>
                        {move || (page.wide.get() && !empty.get()).then(|| view! {
                            <section class="attack-panel" aria-labelledby="attack-panel-title">
                                <div class="tool-rows-head">
                                    <h2 id="attack-panel-title">{roll::roll_title(page)}</h2>
                                    <span>{move || page.chosen_roll.with(|(index, _)| match index {
                                        Some(index) => format!("Roll {} of {}", index + 1, page.sequence.with(|s| s.rows.len())),
                                        None => "Single".into(),
                                    })}</span>
                                </div>
                                <roll::RollPanel />
                            </section>
                        })}
                    </section>
                    <div class="attack-inputs">
                        <turn::Turn />
                        <turn::Setup />
                    </div>
                }.into_fresh())}
                <Toast />
            </div>
            <sheet::SheetHost />
        </div>
    }
}

/// The rolls, and the single attack beside the routine.
#[component]
fn Rolls() -> impl IntoView {
    let page = expect_context::<Page>();
    let sequence = page.sequence;
    let sources = move || {
        let routine = page.routine.get();
        sequence.with(|s| {
            s.rows
                .iter()
                .map(|roll| (routine, roll.source))
                .collect::<Vec<_>>()
        })
    };
    let row = move |source: Option<Source>| {
        let roll = Memo::new(move |_| {
            sequence.with(|s| match source {
                Some(source) => (s.rows.iter().position(|roll| roll.source == source))
                    .map(|index| (index + 1, s.rows[index].clone())),
                None => Some((0, s.follow_up.clone())),
            })
        });
        let text = move |get: fn(&Roll, bool) -> String| {
            move || {
                let haste = sequence.with(|s| s.haste);
                roll.with(|roll| roll.as_ref().map(|(_, roll)| get(roll, haste)))
            }
        };
        let changed =
            move || source.is_some_and(|source| page.session.sheet.with(|s| s.is_changed(source)));
        let current = move || {
            page.wide.get()
                && match source {
                    Some(source) => page
                        .chosen_roll
                        .with(|(index, roll)| index.is_some() && roll.source == source),
                    None => page.chosen_roll.with(|(index, _)| index.is_none()),
                }
        };
        view! {
            <button type="button" class="tool-row attack-roll" aria-current=move || current().then_some("true")
                on:click=move |ev| {
                    let opener = ev.current_target().and_then(|node| node.dyn_into().ok());
                    page.choose(source, opener);
                }>
                {source.map(|_| view! { <span class="attack-number">{move || roll.with(|roll| roll.as_ref().map(|(index, _)| *index))}</span> })}
                <span class="tool-row-name">
                    <span data-calls=move || roll.with(|roll| roll.as_ref().is_some_and(|(_, roll)| roll.math.is_none())).then_some("")>
                        {text(match source {
                            Some(_) => |roll, _| roll.name.clone(),
                            None => |roll, _| if roll.use_ == Use::Projectile { "Single attack" } else { "Single or opportunity attack" }.into(),
                        })}
                    </span>
                    {move || changed().then(|| view! { " " <span class="tool-tag">"changed"</span> })}
                    <small>{text(|roll, haste| {
                        let damage = roll.math.as_ref().map(Breakdown::damage_line).unwrap_or_default();
                        [roll.tag(haste), damage.as_str()].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" · ")
                    })}</small>
                </span>
                <b>{text(|roll, _| roll.math.as_ref().map_or_else(|| NO_WEAPON.to_string(), |math| signed(math.bonus())))}</b>
                {icons::chevron_right("tool-row-chevron")}
            </button>
        }
        .into_fresh()
    };
    view! {
        <div class="tool-rows attack-rolls">
            <ol>
                <For each=sources key=|key| *key children=move |(_, source)| view! { <li>{row(Some(source))}</li> } />
            </ol>
            <div class="attack-conditions" hidden=move || sequence.with(|s| s.conditions().is_empty())>
                {move || sequence.with(Sequence::conditions).into_iter().map(|line| view! { <p>{line}</p> }).collect_view()}
            </div>
            {row(None)}
        </div>
    }
}

/// The rolls in one line, which stays at the top while the inputs scroll. It lies behind the rolls
/// until they have left. It repeats them, so it is only for the eye and the finger.
#[component]
fn Bar() -> impl IntoView {
    let page = expect_context::<Page>();
    let sequence = page.sequence;
    view! {
        <div class="attack-bar" aria-hidden="true" hidden=move || sequence.with(|s| s.first_damage().is_none())>
            <button type="button" tabindex="-1" data-many=move || sequence.with(|s| s.rows.len() > 4).then_some("")
                on:click=move |_| window().scroll_to_with_x_and_y(0.0, 0.0)>
                <b>{move || sequence.with(|s| {
                    let last = s.rows.len();
                    s.bonuses().into_iter().enumerate().map(|(index, bonus)| view! {
                        <span>{bonus}{(index + 1 < last).then_some("/")}</span><wbr />
                    }).collect_view()
                })}</b>
                <small>{move || sequence.with(Sequence::first_damage)}</small>
                {icons::chevron_right("tool-row-chevron")}
            </button>
        </div>
    }
}

/// What just happened, with the way back.
#[component]
fn Toast() -> impl IntoView {
    let page = expect_context::<Page>();
    let session = page.session;
    view! {
        <div class="tool-toast" role="status">
            {move || match (page.kept_form(), session.undo_message()) {
                (Some(name), _) => view! {
                    <p>
                        <span>{format!("{name} not saved")}</span>
                        <button type="button" class="text-btn" on:click=move |_| {
                            page.draft.set(Draft::default());
                            page.focus_in_place(TITLE);
                        }>"Discard"</button>
                        <button type="button" class="text-btn" on:click=move |_| { page.resume(None); }>"Continue"</button>
                    </p>
                }.into_any(),
                (None, Some(message)) => view! {
                    <p>
                        <span>{message}</span>
                        <button type="button" class="text-btn" on:click=move |_| {
                            page.focus_in_place(TITLE);
                            session.undo();
                        }>"Undo"</button>
                    </p>
                }.into_any(),
                (None, None) => ().into_any(),
            }}
        </div>
    }
}

/// How long the result must stand still before it is announced: a number is typed digit by digit.
const ANNOUNCE_DELAY: Duration = Duration::from_millis(900);

/// Says a new result, at every width.
#[component]
fn Announcer() -> impl IntoView {
    let page = expect_context::<Page>();
    let headline = Memo::new(move |_| page.sequence.with(Sequence::spoken));
    let spoken = RwSignal::new(String::new());
    let known = StoredValue::new(None::<Option<String>>);
    let timer = StoredValue::new_local(None::<TimeoutHandle>);
    let stop = move || {
        timer.try_update_value(|timer| {
            if let Some(timer) = timer.take() {
                timer.clear();
            }
        });
    };
    on_cleanup(stop);
    crate::views::util::effect(move || {
        let next = headline.get();
        let ready = page.session.can_edit();
        stop();
        // What the page opens with, saved weapons included, is no change.
        if !ready || known.with_value(Option::is_none) {
            known.set_value(ready.then_some(next));
            return;
        }
        let handle = set_timeout_with_handle(
            move || {
                if known.try_with_value(|known| known.as_ref() == Some(&next)) != Some(false) {
                    return;
                }
                spoken.try_set(next.clone().unwrap_or_default());
                known.try_set_value(Some(next));
            },
            ANNOUNCE_DELAY,
        );
        timer.set_value(handle.ok());
    });
    view! { <p class="sr-only" role="status" id="attack-announcement">{move || spoken.get()}</p> }
}

/// The uses of a weapon as visible choices. A choice says the improvised penalty before it is
/// taken. A single use is no choice and reads as text.
#[component]
fn UsePicker(
    /// The name of the group for a screen reader: `Roll 2 use`.
    label: Signal<String>,
    /// Unique on the page.
    name: String,
    choices: Memo<Vec<(Use, bool)>>,
    value: Signal<Use>,
    set: Callback<Use>,
) -> impl IntoView {
    let text = |(use_, improvised): (Use, bool)| {
        if improvised {
            format!("{} · Improvised −4", use_.label())
        } else {
            use_.label().into()
        }
    };
    move || {
        let choices = choices.get();
        if let [only] = choices[..] {
            return view! { <p class="attack-use attack-use-only">{text(only)}</p> }.into_any();
        }
        let none = choices.is_empty();
        let options = choices
            .into_iter()
            .map(|(use_, improvised)| {
                view! {
                    <label>
                        <input type="radio" name=name.clone() prop:checked=move || value.get() == use_
                            on:change=move |_| set.run(use_) />
                        <span>{text((use_, improvised))}</span>
                    </label>
                }
            })
            .collect_view();
        view! {
            <fieldset class="attack-use" hidden=none>
                <legend class="sr-only">{move || label.get()}</legend>
                {options}
            </fieldset>
        }
        .into_any()
    }
}

fn math_summary(math: &Breakdown) -> String {
    format!("{} · {}", math.attack_text(), math.damage_text())
}

#[cfg(test)]
#[test]
fn the_parts_of_a_roll_link_to_published_rules() {
    let published = include_str!("../../../../sources/published-ids.txt");
    let roll = Worksheet::default().sequence().follow_up;
    let mut found = 0;
    for part in [
        "Second attack",
        "Dexterity",
        "Improvised throw",
        "Two-Weapon Fighting",
        "Secondary natural attack",
        "Multiattack",
        "Haste",
        "Power Attack",
        "Combat Expertise",
        "Fight defensively",
        "Deadly Aim",
        "Rapid Shot",
        "Manyshot",
        "Spell Combat",
        "Flurry of blows",
    ] {
        for &routine in Routine::ALL {
            let id = rule(part, &roll, routine).unwrap();
            assert!(EntryId::parse(id).is_ok());
            assert!(published.lines().any(|line| line == id), "{id}");
            found += 1;
        }
    }
    assert!(found > 0 && rule("Flanking", &roll, Routine::Full).is_none());
}
