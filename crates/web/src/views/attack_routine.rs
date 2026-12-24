//! The attack worksheet: a session above the router, of which the characters are saved.

use std::time::Duration;

use cast_iron_schema::EntryId;
use leptos::leptos_dom::helpers::{TimeoutHandle, set_timeout_with_handle};
use leptos::prelude::*;

use crate::attack_routine::*;
use crate::focus_guard::{focus_after_render, focus_by_id};
use crate::route::Route;
use crate::views::crumbs::{Crumb, Crumbs};
use crate::views::fresh::IntoFresh;
use crate::views::icons;
use crate::views::tool::*;
use crate::views::util::set_title;

mod character;
mod editor;
mod forms;
mod roll;
mod session;
mod turn;

use editor::Draft;
pub(crate) use session::Session;

/// The id of the page's H1, which can take the focus.
const TITLE: &str = "attack-routine-title";

/// From this size a roll shows its sum under the rolls, and needs no sheet.
const WIDE: &str = "(min-width: 48rem) and (min-height: 40rem)";

#[derive(Clone, Copy)]
struct Page {
    session: Session,
    routine: Memo<Routine>,
    sequence: Memo<Sequence>,
    /// The roll that the reader looks at, with its place. A roll that is gone gives way to the first.
    chosen_roll: Memo<(Option<usize>, Roll)>,
    sheets: Sheets,
    wide: ReadSignal<bool>,
    /// The values stand on the page: nobody had entered them when the page or a weapon was opened.
    values_open: RwSignal<bool>,
    draft: RwSignal<Draft>,
    change: RwSignal<roll::ChangeDraft>,
    named: RwSignal<roll::NamedDraft>,
    /// The form on screen was put away before, and the reader asked for another.
    form_waits: RwSignal<bool>,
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
    fn short_result(self) -> AnyView {
        words(derive(move || {
            self.sequence.with(|s| s.bonuses().join("/"))
        }))
    }

    /// What a row does that opens a sheet whose rows act at once.
    fn opens(self, view: fn(Page) -> AnyView) -> Callback<Opener> {
        on(move |opener| self.sheets.open(Sheet::new(move || view(self)), opener))
    }

    fn shows_values(self) -> bool {
        self.values_open.get() || self.session.sheet.with(|s| s.weapons.is_empty())
    }

    fn choose(self, source: Option<Source>, opener: Opener) {
        self.session.chosen.set(source);
        if !self.wide.get_untracked() {
            self.open_sum(opener);
        }
    }

    fn open_sum(self, opener: Opener) {
        let open = self.session.sum_open;
        open.set(true);
        let sheet = Sheet::new(move || roll::roll_sheet(self)).closed(move |_| open.set(false));
        self.sheets.open(sheet, opener);
    }
}

/// The parts that are not empty, in one line.
fn joined(parts: &[&str]) -> String {
    let parts: Vec<_> = parts
        .iter()
        .filter(|part| !part.is_empty())
        .copied()
        .collect();
    parts.join(" · ")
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
    let sequence = memo(move || sheet.with(Worksheet::sequence));
    let chosen = session.chosen;
    let values_open = RwSignal::new(false);
    let page = Page {
        session,
        routine: memo(move || sheet.with(|s| s.routine)),
        sequence,
        chosen_roll: memo(move || {
            sequence.with(|s| {
                let single = (None, s.follow_up.clone());
                let Some(source) = chosen.get() else {
                    return single;
                };
                let place = s.rows.iter().position(|roll| roll.source == source);
                let index = place.unwrap_or(0);
                match s.rows.get(index) {
                    Some(roll) => (Some(index), roll.clone()),
                    None => single,
                }
            })
        }),
        // The values leave the page after a sheet closes, never while the reader enters them.
        sheets: Sheets::new(
            TITLE,
            on(move |()| {
                if !sheet.with_untracked(Worksheet::has_no_values) {
                    values_open.set(false);
                }
            }),
        ),
        wide: crate::views::util::matches_media(WIDE),
        values_open,
        draft: RwSignal::new(Draft::default()),
        change: RwSignal::new(roll::ChangeDraft::default()),
        named: RwSignal::new(roll::NamedDraft::default()),
        form_waits: RwSignal::new(false),
    };
    // The reader followed a link in the sum of a roll and comes back.
    if session.sum_open.get_untracked() {
        session.sum_open.set(false);
        if page.sheets.come_back() && !page.wide.get_untracked() {
            page.open_sum(None);
        }
    }
    session.refresh_on_mount();
    // Another tab may have changed the characters while this one was out of view.
    let shown =
        window_event_listener_untyped("visibilitychange", move |_| session.refresh_on_mount());
    on_cleanup(move || shown.remove());
    // It stays while the record is read again, so that the page keeps its rows and what is open.
    let ready = memo(move || session.can_edit() || session.error().is_some());
    crate::views::util::effect(move || {
        if ready.get() {
            page.values_open
                .set(sheet.with_untracked(Worksheet::has_no_values));
        }
    });
    let corrupt = memo(move || session.corrupt());
    let tool = live(move || {
        if ready.get() && corrupt.with(Option::is_none) {
            main_parts(page)
        } else {
            ().into_any()
        }
    });
    let notices = vec![
        page.kept_notice::<Draft>(),
        page.kept_notice::<roll::ChangeDraft>(),
        page.kept_notice::<roll::NamedDraft>(),
        derive(move || undo_notice(page)),
    ];
    let head = view! {
        <div class="tool-head">
            <Crumbs items=vec![Crumb::new("Tools", Route::Quick)] />
            <h1 id=TITLE tabindex="-1">"Attack routine"</h1>
        </div>
    };
    let parts = vec![
        head.into_fresh(),
        problems(page, corrupt),
        announcer(page),
        tool,
        toasts(notices.clone()),
    ];
    view! {
        <div class="wide tool-page attack-page">
            <div class="attack-view">{parts}</div>
            {page.sheets.dialog_with(notices, move || page.resume_any())}
        </div>
    }
    .into_fresh()
}

/// What went wrong with the saved characters, and the way out.
fn problems(page: Page, corrupt: Memo<Option<(String, String)>>) -> AnyView {
    let session = page.session;
    let retry = button(
        "btn",
        "Retry",
        on(move |_| {
            // The button goes away when the retry works.
            focus_by_id(TITLE);
            session.retry();
        }),
    );
    let recovery = live(move || {
        let recovery = corrupt.get().map(|(message, raw)| {
            let delete = button("btn", "Delete saved characters", on(move |opener| page.ask_reset(opener)));
            crate::views::saved_record::recovery(
                "Your saved characters can't be read",
                "Copy the saved data below if you want to keep a copy, then delete the saved characters to start fresh.",
                view! { <div class="actions">{delete}</div> }.into_any(),
                &message,
                &raw,
            )
        });
        recovery.into_any()
    });
    let error = derive(move || session.error().unwrap_or_default());
    view! {
        <div class="attack-notices">
            <p class="error" role="alert" hidden=move || error.with(String::is_empty)>{words(error)}</p>
            {when(derive(move || session.can_retry()), vec![retry])}
            {recovery}
        </div>
    }
    .into_fresh()
}

/// The rolls, then what changes them.
fn main_parts(page: Page) -> AnyView {
    let empty = memo(move || page.session.sheet.with(|s| s.weapons.is_empty()));
    let card = live(move || {
        if empty.get() {
            let note = "Add a weapon and your base attack to see your rolls.";
            view! { <p class="tool-rows attack-first">{note}</p> }.into_any()
        } else {
            rolls(page)
        }
    });
    // On a wide screen the sum of a roll stands here and needs no sheet.
    let panel = live(move || {
        if !page.wide.get() || empty.get() {
            return ().into_any();
        }
        view! {
            <section class="attack-panel" aria-labelledby="attack-panel-title">
                <div class="tool-rows-head">
                    <h2 id="attack-panel-title">{roll::roll_title(page)}</h2>
                    <span>{words(roll::roll_place(page))}</span>
                </div>
                {roll::roll_panel(page)}
            </section>
        }
        .into_fresh()
    });
    view! {
        {bar(page)}
        <section class="attack-result" aria-label="Rolls">
            <div class="attack-card">{card}</div>
            {panel}
        </section>
        <div class="attack-inputs">{vec![turn::turn(page), turn::setup(page)]}</div>
    }
    .into_fresh()
}

/// The rolls, and the single attack beside the routine.
fn rolls(page: Page) -> AnyView {
    let sequence = page.sequence;
    let places = derive(move || {
        let count = sequence.with(|s| s.rows.len());
        (0..count as u32).collect::<Vec<_>>()
    });
    let conditions = live(move || {
        let lines = sequence.with(Sequence::conditions).into_iter();
        let lines: Vec<_> = lines.map(|line| view! { <p>{line}</p> }).collect();
        lines.into_any()
    });
    let none = derive(move || sequence.with(|s| s.conditions().is_empty()));
    view! {
        <div class="tool-rows attack-rolls">
            <ol>{keyed(places, move |place| view! { <li>{roll_row(page, Some(place as usize))}</li> }.into_any())}</ol>
            <div class="attack-conditions" hidden=move || none.get()>{conditions}</div>
            {roll_row(page, None)}
        </div>
    }
    .into_fresh()
}

/// One roll by its place, or the single attack.
fn roll_row(page: Page, place: Option<usize>) -> AnyView {
    let roll = memo(move || {
        page.sequence.with(|s| match place {
            Some(place) => s.rows.get(place).cloned(),
            None => Some(s.follow_up.clone()),
        })
    });
    let source =
        move || place.and_then(|_| roll.with(|roll| roll.as_ref().map(|roll| roll.source)));
    let text = move |get: fn(&Roll, bool) -> String| {
        words(derive(move || {
            let haste = page.sequence.with(|s| s.haste);
            roll.with(|roll| roll.as_ref().map(|roll| get(roll, haste)))
                .unwrap_or_default()
        }))
    };
    let changed = derive(move || {
        source().is_some_and(|source| page.session.sheet.with(|s| s.is_changed(source)))
    });
    let current = move || page.wide.get() && page.chosen_roll.with(|(chosen, _)| *chosen == place);
    let missing = move || roll.with(|roll| roll.as_ref().is_some_and(|roll| roll.math.is_none()));
    let name = text(match place {
        Some(_) => |roll, _| roll.name.clone(),
        None => |roll, _| {
            if roll.use_ == Use::Projectile {
                "Single attack".into()
            } else {
                "Single or opportunity attack".into()
            }
        },
    });
    let note = text(|roll, haste| {
        let damage = roll.math.as_ref().map(Breakdown::damage_line);
        joined(&[roll.tag(haste), &damage.unwrap_or_default()])
    });
    let bonus = text(|roll, _| match &roll.math {
        Some(math) => signed(math.bonus()),
        None => NO_WEAPON.into(),
    });
    view! {
        <button type="button" class="tool-row attack-roll" aria-current=move || current().then_some("true")
            on:click=move |event| page.choose(untrack(source), pressed(&event))>
            {place.map(|place| view! { <span class="attack-number">{place + 1}</span> })}
            <span class="tool-row-name">
                <span data-calls=move || missing().then_some("")>{name}</span>
                {roll::changed_tag(changed)}
                <small>{note}</small>
            </span>
            <b>{bonus}</b>
            {icons::chevron_right("tool-row-chevron")}
        </button>
    }
    .into_fresh()
}

/// The rolls in one line, which stays at the top while the inputs scroll. It lies behind the rolls
/// until they have left. It repeats them, so it is only for the eye and the finger.
fn bar(page: Page) -> AnyView {
    let sequence = page.sequence;
    let none = derive(move || sequence.with(|s| s.first_damage().is_none()));
    let many = derive(move || sequence.with(|s| s.rows.len() > 4));
    let bonuses = live(move || {
        let bonuses = sequence.with(Sequence::bonuses);
        let last = bonuses.len();
        let parts = bonuses.into_iter().enumerate().map(|(index, bonus)| {
            let more = if index + 1 < last { "/" } else { "" };
            view! { <span>{format!("{bonus}{more}")}</span><wbr /> }
        });
        parts.collect::<Vec<_>>().into_any()
    });
    let damage = derive(move || sequence.with(Sequence::first_damage).unwrap_or_default());
    view! {
        <div class="attack-bar" aria-hidden="true" hidden=move || none.get()>
            <button type="button" tabindex="-1" data-many=move || many.get().then_some("")
                on:click=move |_| window().scroll_to_with_x_and_y(0.0, 0.0)>
                <b>{bonuses}</b>
                <small>{words(damage)}</small>
                {icons::chevron_right("tool-row-chevron")}
            </button>
        </div>
    }
    .into_fresh()
}

/// What just happened, with the way back.
fn undo_notice(page: Page) -> Option<Notice> {
    let undo = move |_| {
        page.sheets.focus_title();
        page.session.undo();
    };
    Some(Notice {
        text: page.session.undo_message()?,
        actions: vec![("Undo", on(undo))],
    })
}

/// How long the result must stand still before it is announced: a number is typed digit by digit.
const ANNOUNCE_DELAY: Duration = Duration::from_millis(900);

/// Says a new result, at every width.
fn announcer(page: Page) -> AnyView {
    let headline = memo(move || page.sequence.with(Sequence::spoken));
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
    view! {
        <p class="sr-only" role="status" id="attack-announcement">{words(read(spoken, String::clone))}</p>
    }
    .into_fresh()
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
