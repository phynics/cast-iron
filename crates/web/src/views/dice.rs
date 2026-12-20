use super::{fresh::IntoFresh, icons, util::set_title};
use crate::dice::{Die, POOL_LIMIT, POOL_SEPARATOR, Pool, Roll, roll, uniform_below};
use leptos::prelude::*;
use std::time::Duration;
use wasm_bindgen::JsCast;

const HOLD: Duration = Duration::from_millis(500);

#[derive(Default)]
struct LastRoll {
    serial: u32,
    outcome: Option<Result<Roll, ()>>,
}

type ResultSignal = RwSignal<LastRoll>;

fn browser_roll(pool: Pool, result: ResultSignal) {
    let outcome = (|| {
        let crypto = window().crypto().ok()?;
        let mut failed = false;
        let rolled = roll(&pool, &mut |sides| {
            uniform_below(sides, || {
                let mut bytes = [0; 4];
                crypto.get_random_values_with_u8_array(&mut bytes).ok()?;
                Some(u32::from_le_bytes(bytes))
            })
            .unwrap_or_else(|| {
                failed = true;
                0
            })
        });
        (!failed).then_some(rolled)
    })();
    result.update(|result| {
        result.serial = result.serial.wrapping_add(1);
        result.outcome = Some(outcome.ok_or(()));
    });
}

#[derive(Default)]
struct Press {
    timer: Option<TimeoutHandle>,
    rolled: bool,
    origin: (i32, i32),
}

impl Press {
    fn cancel_timer(&mut self) {
        if let Some(timer) = self.timer.take() {
            timer.clear();
        }
    }
}

fn die_button(die: Die, pool: RwSignal<Pool>, result: ResultSignal) -> impl IntoView {
    let press = StoredValue::new(Press::default());
    let cancel = move || {
        press.try_update_value(Press::cancel_timer);
    };
    on_cleanup(cancel);
    let quick_roll = move || browser_roll(Pool::one(die), result);
    let at_limit = move || pool.with(|pool| pool.len() == POOL_LIMIT);
    let count = move || pool.with(|pool| pool.count(die));

    view! {
        <button
            type="button"
            class="btn"
            id=die.label()
            aria-label=die.label()
            aria-keyshortcuts="Shift+Enter Shift+Space"
            aria-disabled=move || if at_limit() { "true" } else { "false" }
            on:pointerdown=move |event| {
                if event.is_primary() && event.button() == 0 {
                    cancel();
                    let timer = set_timeout_with_handle(move || {
                        if press.try_update_value(|press| {
                            press.timer = None;
                            press.rolled = true;
                        }).is_some() {
                            quick_roll();
                        }
                    }, HOLD);
                    press.update_value(|press| {
                        press.rolled = false;
                        press.timer = timer.ok();
                        press.origin = (event.client_x(), event.client_y());
                    });
                }
            }
            on:pointermove=move |event| {
                if event.is_primary() {
                    press.update_value(|press| {
                        let (x, y) = press.origin;
                        if x.abs_diff(event.client_x()) > 12 || y.abs_diff(event.client_y()) > 12 {
                            press.cancel_timer();
                        }
                    });
                }
            }
            on:pointerup=move |event| { if event.is_primary() { cancel(); } }
            on:pointerleave=move |event| { if event.is_primary() { cancel(); } }
            on:pointercancel=move |event| { if event.is_primary() { cancel(); } }
            on:contextmenu=move |event| event.prevent_default()
            on:keydown=move |event| {
                if event.shift_key() && matches!(event.key().as_str(), "Enter" | " ") {
                    event.prevent_default();
                    if !event.repeat() {
                        quick_roll();
                    }
                }
            }
            on:click=move |event| {
                // Keyboard and assistive activations have no pointer click count.
                if event.detail() == 0 || !press.with_value(|press| press.rolled) {
                    pool.update(|pool| pool.add(die));
                }
            }
        >
            {die.label()}
            <span class="dice-count" aria-hidden="true" hidden=move || count() == 0>{count}</span>
        </button>
    }
}

fn focus_die(die: Die) {
    if let Some(button) = document()
        .get_element_by_id(die.label())
        .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
    {
        let _ = button.focus();
    }
}

fn pool_term(die: Die, pool: RwSignal<Pool>) -> impl IntoView {
    let count = move || pool.with(|pool| pool.count(die));
    let term_id = format!("dice-term-{}", die.label());
    let described_by = term_id.clone();
    view! {
        <span class="dice-term" hidden=move || count() == 0>
            <span aria-hidden="true" hidden=move || pool.with(|pool| {
                pool.groups().next().is_none_or(|(first, _)| first == die)
            })>{POOL_SEPARATOR}</span>
            <button
                type="button"
                class="btn"
                aria-label=format!("Remove {}", die.label())
                aria-describedby=described_by
                on:click=move |_| {
                    if count() == 1 {
                        focus_die(die);
                    }
                    pool.update(|pool| pool.remove(die));
                }
            ><span id=term_id>{move || die.term(count())}</span></button>
        </span>
    }
}

fn rolled_faces(outcome: &Roll) -> impl IntoView + use<> {
    let total = (outcome.faces.len() > 1).then_some(outcome.total);
    let faces = outcome
        .faces
        .iter()
        .map(|&(die, face)| {
            view! {
                <span class="dice-face">
                    {icons::die(die)}
                    <span>{face}</span>
                </span>
            }
        })
        .collect_view();
    view! {
        <div class="dice-outcome">
            <span class="sr-only">{outcome.announcement()}</span>
            <div aria-hidden="true">
                {total.map(|total| view! { <div class="dice-total">{total}</div> })}
                <div class="dice-faces">{faces}</div>
            </div>
        </div>
    }
}

#[component]
pub fn Dice() -> impl IntoView {
    set_title("Dice");
    let pool = RwSignal::new(Pool::default());
    let result = RwSignal::new(LastRoll::default());
    let empty = move || pool.with(|pool| pool.len() == 0);
    let terms = Die::DESCENDING
        .into_iter()
        .map(|die| pool_term(die, pool))
        .collect_view();
    let picker = Die::DESCENDING
        .into_iter()
        .rev()
        .map(|die| die_button(die, pool, result))
        .collect_view();

    view! {
        <div class="dice-page">
            <h1>"Dice"</h1>
            <div class="dice-result" role="status" aria-live="polite" aria-atomic="true">
                // A new key replaces the result even when the same faces come up.
                <For
                    each=move || result.with(|last| last.outcome.as_ref().map(|_| last.serial))
                    key=|serial| *serial
                    children=move |_| result.with_untracked(|last| {
                        last.outcome.as_ref().map(|outcome| match outcome {
                            Ok(rolled) => rolled_faces(rolled).into_fresh(),
                            Err(()) => view! { <span class="error">"Couldn't roll the dice."</span> }.into_fresh(),
                        })
                    })
                />
            </div>
            <div class="dice-pool">
                <div class="dice-terms" role="group" aria-label="Dice pool">{terms}</div>
                <button
                    type="button" class="btn" aria-label="Clear pool" disabled=empty
                    on:click=move |_| {
                        focus_die(Die::D4);
                        pool.set(Pool::default());
                    }
                >{icons::close()}</button>
            </div>
            <div class="dice-picker" role="group" aria-label="Add dice">{picker}</div>
            <button
                type="button" class="btn btn-primary dice-roll" disabled=empty
                on:click=move |_| {
                    let current = pool.get_untracked();
                    if current.len() > 0 {
                        browser_roll(current, result);
                    }
                }
            >"Roll"</button>
        </div>
    }
}
