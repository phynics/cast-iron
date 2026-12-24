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

mod editor;
mod fields;
mod session;
mod setup;

use editor::{Draft, WeaponEditor};
use fields::*;
pub(crate) use session::Session;

/// The id of the page's H1, which can take the focus.
const TITLE: &str = "attack-routine-title";
const CLEAR_TURN: &str = "attack-clear-turn";

/// Runs a change, then scrolls so that the control that made it stays where it was: the change
/// can take content away above it.
fn keep_in_place(control: web_sys::Element, change: impl FnOnce()) {
    let top = control.get_bounding_client_rect().top();
    change();
    request_animation_frame(move || {
        if !control.is_connected() {
            return;
        }
        let moved = control.get_bounding_client_rect().top() - top;
        if let Some(window) = web_sys::window() {
            window.scroll_by_with_x_and_y(0.0, moved);
        }
    });
}

fn disclosure_open(event: &web_sys::Event) -> bool {
    event_target::<web_sys::HtmlDetailsElement>(event).open()
}

fn add_modifier_id(source: Option<Source>) -> String {
    match source {
        None => "attack-add-scoped-modifier".into(),
        Some(Source::Primary(index)) => format!("attack-add-mod-primary-{index}"),
        Some(Source::Off(index)) => format!("attack-add-mod-off-{index}"),
        Some(Source::Flurry(index)) => format!("attack-add-mod-flurry-{index}"),
        Some(Source::Natural(id, index)) => format!("attack-add-mod-natural-{}-{index}", id.0),
        Some(Source::Extra) => "attack-add-mod-extra".into(),
        Some(Source::Rapid) => "attack-add-mod-rapid".into(),
        Some(Source::Ki) => "attack-add-mod-ki".into(),
        Some(Source::Spellstrike) => "attack-add-mod-spellstrike".into(),
        Some(Source::Manual(id)) => format!("attack-add-mod-manual-{id}"),
    }
}

#[derive(Clone, Copy)]
struct Page {
    session: Session,
    routine: Memo<Routine>,
    base_values: NodeRef<leptos::html::Details>,
    sequence: Memo<Sequence>,
    draft: RwSignal<Draft>,
    opener: StoredValue<Option<web_sys::HtmlElement>, LocalStorage>,
    status: RwSignal<String>,
}

impl Page {
    fn open_base_values(self) {
        if let Some(details) = self.base_values.get_untracked() {
            details.set_open(true);
        }
    }

    fn open(self, event: web_sys::MouseEvent, id: Option<WeaponId>, off_hand: bool) {
        if !untrack(|| self.session.can_edit()) {
            return;
        }
        let opener = event
            .target()
            .and_then(|node| node.dyn_into::<web_sys::Element>().ok())
            .and_then(|node| node.closest("button").ok().flatten())
            .and_then(|node| node.dyn_into::<web_sys::HtmlElement>().ok());
        self.opener.set_value(opener);
        self.status.set(String::new());
        if self.resume() {
            return;
        }
        let (profile, empty_hand) = self.session.sheet.with_untracked(|sheet| {
            let profile = id.and_then(|id| sheet.weapon(id).cloned().map(|weapon| (id, weapon)));
            (profile, sheet.empty_hand())
        });
        self.draft.set(Draft::open(profile, off_hand, empty_hand));
    }

    /// Whether Back put away a weapon form with unsaved input.
    fn has_kept_form(self) -> bool {
        self.draft
            .with(|draft| draft.is_kept(|id| self.session.sheet.with(|s| s.weapon(id).is_some())))
    }

    /// Shows the form that Back put away. Returns false when there is none.
    fn resume(self) -> bool {
        let kept = untrack(|| self.has_kept_form());
        if kept {
            self.draft.update(Draft::resume);
        }
        kept
    }
}

#[component]
pub(crate) fn AttackRoutine() -> impl IntoView {
    set_title("Attack routine");
    let session = expect_context::<Session>();
    let sheet = session.sheet;
    let page = Page {
        session,
        routine: Memo::new(move |_| sheet.with(|s| s.routine)),
        base_values: NodeRef::new(),
        sequence: Memo::new(move |_| sheet.with(Worksheet::sequence)),
        draft: RwSignal::new(Draft::default()),
        opener: StoredValue::new_local(None),
        status: RwSignal::new(String::new()),
    };
    provide_context(page);
    session.refresh_on_mount();
    // Another tab may have changed the characters while this one was out of view.
    let shown =
        window_event_listener_untyped("visibilitychange", move |_| session.refresh_on_mount());
    on_cleanup(move || shown.remove());
    let corrupt = Memo::new(move |_| session.corrupt());
    view! {
        <div class="attack-worksheet">
            <Crumbs items=vec![Crumb::new("Tools", Route::Quick)] />
            <h1 id=TITLE tabindex="-1">"Attack routine"</h1>
            <p class="subtle">"Your weapons and base values are saved offline on this device. The turn clears on reload."</p>
            <p class="error attack-alert" role="alert">{move || session.error()}</p>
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
                        <setup::Reset id="attack-reset-saved" label="Delete saved characters"
                            question="Delete the saved characters and weapons? You cannot undo this."
                            confirm="Delete characters" focus="attack-add-weapon" />
                    </div>
                }.into_any(),
                &message,
                &raw,
            ))}
            <WeaponEditor />
            <p class="sr-only" role="status">{move || page.status.get()}</p>
            <div class="attack-actions" hidden=move || !page.has_kept_form()>
                <span>"You have a weapon that is not saved."</span>
                <button type="button" class="btn" on:click=move |_| { page.resume(); }>"Continue editing"</button>
            </div>
            <div hidden=move || corrupt.with(Option::is_some)>
            <div class="attack-layout">
                <section aria-label="Worksheet">
                    <ResultLine />
                    <setup::Setup />
                    <setup::BaseValues />
                    <CombatOptions />
                    <div class="attack-grid attack-numbers">
                        {number!(sheet, "Attack adjustment", combat.attack)}
                        {number!(sheet, "Damage adjustment", combat.damage)}
                    </div>
                    <setup::Exceptions />
                    <div class="attack-actions">
                        <button type="button" class="btn" id=CLEAR_TURN aria-describedby="attack-clear-help"
                            aria-disabled=move || (!sheet.with(Worksheet::has_turn)).then_some("true")
                            on:click=move |ev: web_sys::MouseEvent| {
                            if !sheet.with_untracked(Worksheet::has_turn) {
                                return;
                            }
                            keep_in_place(event_target(&ev), move || {
                                session.act("Turn cleared.", |all| all.current.clear_turn());
                                session.expanded.update(|list| list.retain(|(_, source)| !matches!(source, Source::Manual(_))));
                                page.status.set("Turn cleared.".into());
                            });
                        }>"Clear turn"</button>
                        <button type="button" class="btn" hidden=move || session.undo_message().is_none()
                            aria-label=move || session.undo_message().map(|message| format!("Undo: {message}"))
                            on:click=move |ev: web_sys::MouseEvent| {
                                // The button goes away. Its neighbor stays, and stays in its place.
                                focus_by_id(CLEAR_TURN);
                                let neighbor = event_target::<web_sys::Element>(&ev).previous_element_sibling();
                                let undo = move || {
                                    session.undo();
                                    page.status.set("Change undone.".into());
                                };
                                match neighbor {
                                    Some(neighbor) => keep_in_place(neighbor, undo),
                                    None => undo(),
                                }
                            }>"Undo"</button>
                        <setup::Reset id="attack-reset" label="Reset worksheet"
                            question="Clear the worksheet and delete all saved weapons and base values? You cannot undo this."
                            confirm="Clear worksheet and weapons" focus="attack-reset-open" />
                    </div>
                    <small id="attack-clear-help">"Clear turn removes combat options, turn modifiers, and named attacks. Base values, profiles, and standard roll assignments stay."</small>
                </section>
                <section aria-labelledby="attack-sequence">
                    <div class="attack-actions attack-heading">
                        <h2 class="sub-head" id="attack-sequence">"Attack sequence"</h2>
                        <button type="button" class="btn"
                            // Its own press uses it up, so it keeps the focus (#983).
                            aria-disabled=move || (!sheet.with(|s| s.roles().has_overrides())).then_some("true")
                            on:click=move |_| {
                                if !sheet.with_untracked(|s| s.roles().has_overrides()) {
                                    return;
                                }
                                session.act("Roll assignments restored.", |all| all.current.roles_mut().restore_all());
                                page.status.set("Roll assignments restored.".into());
                            }>"Restore assignments"</button>
                    </div>
                    <p class="empty attack-empty" hidden=move || !sheet.with(|s| s.weapons.is_empty())>
                        "Add a weapon, then set your base values and combat options."
                    </p>
                    <ol class="attack-rolls" hidden=move || sheet.with(|s| s.weapons.is_empty())>
                        <For each=move || {
                                let routine = page.routine.get();
                                page.sequence.with(|sequence| sequence.rows.iter().map(|roll| (routine, roll.source)).collect::<Vec<_>>())
                            }
                            key=|key| *key
                            children=move |(routine, source)| view! { <RollRow routine=routine source=source /> }.into_fresh() />
                    </ol>
                </section>
            </div>
            <FollowUp />
            <CopySummary />
            </div>
        </div>
    }
}

/// How long the result must stand still before it is announced: a number is typed digit by digit.
const ANNOUNCE_DELAY: Duration = Duration::from_millis(900);

/// The routine in short, which stays in view above the options that change it. It leaves with
/// the setup column, where the rolls begin. From 64rem the rolls stand beside the options and the
/// line is not drawn, but a change is announced at every width.
#[component]
fn ResultLine() -> impl IntoView {
    let page = expect_context::<Page>();
    let headline = Memo::new(move |_| page.sequence.with(Sequence::headline));
    let spoken = RwSignal::new(String::new());
    let known = StoredValue::new(None::<Option<(String, String)>>);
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
                spoken.try_set(next.as_ref().map_or_else(String::new, |(attack, damage)| {
                    let attack = attack.replace(NO_WEAPON, "no weapon");
                    format!("Attack {attack}, damage {damage}")
                }));
                known.try_set_value(Some(next));
            },
            ANNOUNCE_DELAY,
        );
        timer.set_value(handle.ok());
    });
    view! {
        <p class="attack-result" hidden=move || headline.with(Option::is_none)>
            <strong>{move || headline.get().map(|(attack, _)| attack)}</strong>
            " "
            <span>{move || headline.get().map(|(_, damage)| damage)}</span>
        </p>
        <p class="sr-only" role="status" id="attack-announcement">{move || spoken.get()}</p>
    }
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

#[component]
fn CombatOptions() -> impl IntoView {
    let page = expect_context::<Page>();
    let sheet = page.session.sheet;
    let sequence = page.sequence;
    let rapid = Signal::derive(move || {
        sequence.with(|s| {
            if s.rapid_available {
                ""
            } else if page.routine.get() == Routine::SpellCombat {
                "Unavailable during Spell Combat."
            } else {
                "Requires a full attack with a ranged roll."
            }
        })
    });
    let many = Signal::derive(move || {
        sequence.with(|s| {
            if s.many_available {
                ""
            } else {
                "Requires a bow or composite bow projectile on the first roll."
            }
        })
    });
    let expertise = Signal::derive(move || {
        if !sequence.with(|s| s.melee) {
            "Requires a melee roll."
        } else {
            ""
        }
    });
    let low_bab = move || sheet.with(Worksheet::sequence_bab) < 1;
    let power = Signal::derive(move || {
        if low_bab() {
            "Requires BAB +1."
        } else if !sequence.with(|s| s.power_available) {
            "Requires a melee roll."
        } else {
            ""
        }
    });
    let aim = Signal::derive(move || {
        if low_bab() {
            "Requires BAB +1."
        } else if !sequence.with(|s| s.aim_available) {
            "Requires a ranged roll."
        } else {
            ""
        }
    });
    view! {
        <section class="attack-options" aria-labelledby="attack-options">
            <div class="attack-actions attack-heading">
                <h2 class="sub-head" id="attack-options">"Combat options"</h2>
                <output aria-label="Dodge AC bonus" hidden=move || sequence.with(|s| s.dodge == 0)>{move || sequence.with(|s| format!("{:+} dodge AC", s.dodge))}</output>
            </div>
            <div class="attack-grid">
                {check!(sheet, "Power Attack", combat.power, "attack-power-help", power)}
                {check!(sheet, "Combat Expertise", combat.expertise, "attack-expertise-help", expertise)}
                {check!(sheet, "Fight defensively", combat.defensive)}
                {check!(sheet, "Deadly Aim", combat.aim, "attack-aim-help", aim)}
                {check!(sheet, "Rapid Shot", combat.rapid, "attack-rapid-help", rapid)}
                {check!(sheet, "Manyshot", combat.many, "attack-many-help", many)}
            </div>
            <div hidden=move || !sheet.with(|s| s.combat.defensive)>
                {check!(sheet, "3+ ranks in Acrobatics", who.acrobatics)}
            </div>
        </section>
    }
}

#[component]
fn WeaponPicker(
    value: Signal<Option<WeaponId>>,
    set: Callback<Option<WeaponId>>,
    label: Signal<String>,
    #[prop(default = "Choose a weapon")] empty: &'static str,
) -> impl IntoView {
    let sheet = expect_context::<Page>().session.sheet;
    let selected = move || weapon_value(sheet, value.get());
    view! {
        <select aria-label=move || label.get() prop:value=selected on:change=move |ev| {
            set.run(event_target_value(&ev).parse().ok().map(WeaponId));
        }>
            <option value="">{empty}</option>
            <option value="removed" hidden>"Removed weapon"</option>
            <WeaponOptions hands_only=true />
        </select>
    }
}

#[component]
fn WeaponOptions(
    /// Leaves out the natural attacks.
    #[prop(default = false)]
    hands_only: bool,
) -> impl IntoView {
    let sheet = expect_context::<Page>().session.sheet;
    view! {
        <KeyedRows ids=read(sheet, move |s| s.weapons.iter()
                .filter(|(_, weapon)| !hands_only || weapon.natural.is_none())
                .map(|(id, _)| id.0).collect())
            row=Callback::new(move |id| view! {
                <option value=id>
                    {move || sheet.with(|s| s.weapon(WeaponId(id)).map(Weapon::choice).unwrap_or_default())}
                </option>
            }.into_fresh()) />
    }
}

fn weapon_value(sheet: RwSignal<Worksheet>, weapon: Option<WeaponId>) -> String {
    match weapon {
        Some(id) if sheet.with(|s| s.weapon(id).is_some()) => id.0.to_string(),
        Some(_) => "removed".into(),
        None => String::new(),
    }
}

#[component]
fn RollRow(routine: Routine, source: Source) -> impl IntoView {
    let page = expect_context::<Page>();
    let sheet = page.session.sheet;
    let expanded = page.session.expanded;
    let row = Memo::new(move |_| {
        if page.routine.get() != routine {
            return None;
        }
        page.sequence.with(|s| {
            s.rows
                .iter()
                .enumerate()
                .find(|(_, row)| row.source == source)
                .map(|(index, roll)| (index + 1, roll.clone()))
        })
    });
    let weapon = move || row.with(|row| row.as_ref().and_then(|(_, roll)| roll.weapon));
    let uses = Memo::new(move |_| {
        let Some(id) = weapon() else {
            return Vec::new();
        };
        sheet.with(|s| {
            s.weapon(id).map_or_else(Vec::new, |weapon| {
                let uses = source.allowed_uses(weapon).iter();
                uses.map(|&use_| (use_, weapon.improvised(use_))).collect()
            })
        })
    });
    let open = Memo::new(move |_| expanded.with(|list| list.contains(&(routine, source))));
    view! {
        <li class="attack-roll">
            <span class="attack-role">{move || page.sequence.with(|s| {
                row.with(|row| row.as_ref().map_or(source.label(), |(_, roll)| roll.role(s.haste)))
            })}</span>
            <details class="attack-calculation"
                open=move || open.get()
                on:toggle=move |ev| {
                    let is_open = disclosure_open(&ev);
                    if is_open != expanded.with_untracked(|list| list.contains(&(routine, source))) {
                        expanded.update(|list| {
                            if is_open { list.push((routine, source)); }
                            else { list.retain(|item| *item != (routine, source)); }
                        });
                    }
                }>
                <summary>
                    {icons::chevron_right("disclosure-chevron")}
                    <span>{move || row.with(|row| row.as_ref().map(|(i, roll)| format!("{i}. {}", roll.name)).unwrap_or_default())}</span>
                    <strong>{move || row.with(|row| row.as_ref().and_then(|(_, roll)| roll.math.as_ref()).map(math_summary).unwrap_or_default())}</strong>
                </summary>
                {move || open.get().then(|| row.with(|row| row.as_ref().and_then(|(_, roll)| roll.math.clone())))
                    .flatten().map(|math| view! { <Terms math=math /> })}
                <RuleLinks source=source />
                <div class="attack-actions">
                    <button type="button" class="btn" disabled=move || weapon().is_none_or(|id| sheet.with(|s| s.weapon(id).is_none()))
                        on:click=move |ev| page.open(ev, weapon(), row.with_untracked(|row| row.as_ref().is_some_and(|(_, roll)| roll.hand == Hand::Off)))>"Edit weapon"</button>
                    <button type="button" class="btn"
                        aria-disabled=move || (!sheet.with(|s| s.is_changed(source))).then_some("true")
                        on:click=move |_| {
                            if sheet.with_untracked(|s| s.is_changed(source)) {
                                page.session.act("Roll restored.", |all| all.current.undo_roll(source));
                                page.status.set("Roll restored.".into());
                            }
                        }>"Restore this roll"</button>
                    <button type="button" class="btn" id=add_modifier_id(Some(source))
                        on:click=move |_| setup::add_modifier(page, Scope::Roll(routine, source))>
                        "Add roll modifier"
                    </button>
                </div>
                <setup::Modifiers source=Some(source) />
            </details>
            <div class="attack-grid attack-roll-controls">
                    <WeaponPicker
                        label=Signal::derive(move || row.with(|row| row.as_ref().map(|(i, _)| format!("Roll {i} weapon")).unwrap_or_default()))
                        value=read(sheet, move |s| s.roles().explicit_weapon(source))
                        empty="Follow role"
                        set=write(sheet, move |s, id| s.roles_mut().pick(source, id))
                    />
                    <UsePicker
                        label=Signal::derive(move || row.with(|row| row.as_ref().map(|(i, _)| format!("Roll {i} use")).unwrap_or_default()))
                        name=add_modifier_id(Some(source)).replace("add-mod", "use")
                        choices=uses
                        value=Signal::derive(move || row.with(|row| row.as_ref().map(|(_, roll)| roll.use_).unwrap_or_default()))
                        set=write(sheet, move |s, use_| {
                            if let Some(id) = weapon() {
                                s.set_use(source, id, use_);
                            }
                        })
                    />
            </div>
        </li>
    }
}

fn math_summary(math: &Breakdown) -> String {
    format!("{} · {}", math.attack_text(), math.damage_text())
}

#[component]
fn Terms(math: Breakdown) -> impl IntoView {
    let damage = math.damage_text();
    // The conditional terms say so in their label and are not in the total.
    let terms = |items: Vec<(String, i32)>, conditional: Vec<(String, i32)>| {
        items
            .into_iter()
            .chain(conditional)
            .map(|(label, value)| {
                view! {
                    <div><dt>{label}</dt><dd>{format!("{value:+}")}</dd></div>
                }
            })
            .collect_view()
    };
    view! {
        <div class="attack-grid attack-terms">
            <div><h3>"Attack"</h3><dl>{terms(math.attack, math.conditional_attack)}</dl></div>
            <div><h3>"Damage"</h3><dl>
                <div><dt>"Base"</dt><dd>{math.base}</dd></div>
                {terms(math.damage, math.conditional_damage)}
            </dl></div>
        </div>
        <p class="attack-damage">{damage}</p>
        {math.notes.into_iter().map(|note| view! { <p class="subtle">{note}</p> }).collect_view()}
    }
}

type Rule = (&'static str, &'static str);

const RULES: &[Rule] = &[
    ("Full attack", "ref/rule/full-attack"),
    ("Weapons", "ref/rule/weapons"),
    ("Weapon Finesse", "ref/feat/weapon-finesse"),
    ("Power Attack", "ref/feat/power-attack"),
    ("Combat Expertise", "ref/feat/combat-expertise"),
    ("Fighting defensively", "ref/misc/fighting-defensively"),
    ("Acrobatics", "ref/skill/acrobatics"),
    ("Deadly Aim", "ref/feat/deadly-aim"),
    ("Rapid Shot", "ref/feat/rapid-shot"),
    ("Manyshot", "ref/feat/manyshot"),
];

const NATURAL_ATTACKS: Rule = ("Natural attacks", "ref/umr/natural-attacks");

fn rule_groups(routine: Routine, source: Source, opportunity: bool) -> [&'static [Rule]; 3] {
    let routine_rules: &[Rule] = match routine {
        Routine::Natural => &[NATURAL_ATTACKS],
        Routine::Original => &[("Original monk", "ref/class/monk")],
        Routine::Unchained => &[("Unchained monk", "ref/class/unchained-monk")],
        Routine::SpellCombat => &[("Magus", "ref/class/magus")],
        _ => &[("Two-Weapon Fighting", "ref/rule/two-weapon-fighting")],
    };
    let extra: &[Rule] = match source {
        Source::Off(_) => &[
            ("Improved TWF", "ref/feat/improved-two-weapon-fighting"),
            ("Greater TWF", "ref/feat/greater-two-weapon-fighting"),
            ("Double Slice", "ref/feat/double-slice"),
            ("Shield Master", "ref/feat/shield-master"),
        ],
        Source::Natural(..) if routine != Routine::Natural => {
            &[NATURAL_ATTACKS, ("Multiattack", "ref/feat/multiattack")]
        }
        Source::Natural(..) => &[("Multiattack", "ref/feat/multiattack")],
        Source::Extra => &[("Haste", "ref/spell/haste")],
        _ if opportunity => &[("Attacks of opportunity", "ref/rule/attacks-of-opportunity")],
        _ => &[],
    };
    [RULES, routine_rules, extra]
}

#[component]
fn RuleLinks(source: Source, #[prop(optional)] opportunity: Option<Signal<bool>>) -> impl IntoView {
    let routine = expect_context::<Page>().routine;
    let library = crate::library::use_library();
    let open = RwSignal::new(false);
    view! {
        <details class="attack-rules" on:toggle=move |ev| open.set(disclosure_open(&ev))>
            <summary>{icons::chevron_right("disclosure-chevron")}<span>"Rules"</span></summary>
            {move || open.get().then(|| {
                let rules = rule_groups(routine.get(), source, opportunity.is_some_and(|value| value.get()));
                let links = rules.into_iter().flatten().filter_map(|&(label, id)| {
                    let id = EntryId::parse(id).ok()?;
                    library.stub(&id)?;
                    let href = Route::entry(id).href();
                    Some(view! { <li><a class="jump" href=href>{label}</a></li> })
                }).collect_view();
                view! { <ul class="jump-list">{links}</ul> }
            })}
        </details>
    }
}

#[component]
fn FollowUp() -> impl IntoView {
    let page = expect_context::<Page>();
    let follow_up = Memo::new(move |_| page.sequence.with(|s| s.follow_up.clone()));
    let open = page.session.follow_up_open;
    let opportunity = Signal::derive(move || follow_up.with(|roll| roll.use_ != Use::Projectile));
    view! {
        <section class="attack-follow-up" aria-labelledby="attack-follow-up">
            <h2 class="sub-head" id="attack-follow-up">
                {move || if opportunity.get() { "Attack of opportunity" } else { "Single attack" }}
            </h2>
            <details class="attack-calculation" open=move || open.get()
                on:toggle=move |ev| open.set(disclosure_open(&ev))>
                <summary>
                    {icons::chevron_right("disclosure-chevron")}
                    <span>{move || follow_up.with(|roll| roll.name.clone())}</span>
                    <strong>{move || follow_up.with(|roll| roll.math.as_ref().map(math_summary).unwrap_or_default())}</strong>
                </summary>
                {move || open.get().then(|| follow_up.with(|roll| roll.math.clone()))
                    .flatten().map(|math| view! { <Terms math=math /> })}
                <RuleLinks source=Source::Primary(0) opportunity=opportunity />
            </details>
        </section>
    }
}

#[cfg(test)]
#[test]
fn attack_rule_links_use_published_entry_ids() {
    let published: std::collections::HashSet<_> =
        include_str!("../../../../sources/published-ids.txt")
            .lines()
            .collect();
    for &routine in Routine::ALL {
        for (source, opportunity) in [
            (Source::Primary(0), true),
            (Source::Off(0), false),
            (Source::Natural(WeaponId(0), 0), false),
            (Source::Extra, false),
        ] {
            let mut seen = Vec::new();
            for &(_, id) in rule_groups(routine, source, opportunity)
                .into_iter()
                .flatten()
            {
                assert!(EntryId::parse(id).is_ok());
                assert!(published.contains(id), "{id}");
                assert!(!seen.contains(&id), "duplicate rule {id}");
                seen.push(id);
            }
        }
    }
}

#[component]
fn CopySummary() -> impl IntoView {
    let sequence = expect_context::<Page>().sequence;
    let status = RwSignal::new("");
    let summary = Memo::new(move |_| sequence.with(Sequence::copy_text));
    // The message is about the text that was copied.
    crate::views::util::effect(move || {
        summary.track();
        status.set("");
    });
    view! {
        <section class="attack-copy" aria-labelledby="attack-summary">
            <div class="attack-actions attack-heading">
                <h2 class="sub-head" id="attack-summary">"Routine summary"</h2>
                <button type="button" class="btn" on:click=move |_| {
                    let text = summary.get_untracked();
                    leptos::task::spawn_local(async move {
                        let message = if crate::js::copy_text(&text).await.is_ok() { "Routine copied." }
                            else { "Copy the text from the routine summary below." };
                        if summary.try_get_untracked() == Some(text) {
                            let _ = status.try_set(message);
                        }
                    });
                }>"Copy routine"</button>
            </div>
            <p role="status">{move || status.get()}</p>
            <pre aria-label="Summary to copy" tabindex="0">{move || summary.get()}</pre>
        </section>
    }
}
