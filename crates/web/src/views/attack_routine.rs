//! The attack worksheet keeps one in-memory session above the router.

use cast_iron_schema::EntryId;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

use crate::attack_routine::*;
use crate::focus_guard::{FocusTicket, Verdict};
use crate::route::Route;
use crate::views::crumbs::{Crumb, Crumbs};
use crate::views::fresh::IntoFresh;
use crate::views::icons;
use crate::views::util::set_title;

mod editor;
mod fields;
mod setup;

use editor::{Draft, WeaponEditor};
use fields::*;

fn focus_after_render(id: String) {
    let ticket = FocusTicket::take();
    request_animation_frame(move || {
        if ticket.verdict() != Verdict::Proceed {
            return;
        }
        if let Some(element) = web_sys::window()
            .and_then(|window| window.document())
            .and_then(|doc| doc.get_element_by_id(&id))
            .and_then(|node| node.dyn_into::<web_sys::HtmlElement>().ok())
        {
            let _ = element.focus();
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
        Some(Source::Secondary(id)) => format!("attack-add-mod-secondary-{id}"),
        Some(Source::Extra) => "attack-add-mod-extra".into(),
        Some(Source::Rapid) => "attack-add-mod-rapid".into(),
        Some(Source::Ki) => "attack-add-mod-ki".into(),
        Some(Source::Spellstrike) => "attack-add-mod-spellstrike".into(),
        Some(Source::Manual(id)) => format!("attack-add-mod-manual-{id}"),
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Session {
    sheet: RwSignal<Worksheet>,
    expanded: RwSignal<Vec<(Routine, Source)>>,
    follow_up_open: RwSignal<bool>,
}

impl Session {
    pub(crate) fn provide() {
        provide_context(Self {
            sheet: RwSignal::new(Worksheet::default()),
            expanded: RwSignal::new(Vec::new()),
            follow_up_open: RwSignal::new(false),
        });
    }

    fn forget_roll(self, source: Source) {
        let key = (self.sheet.with_untracked(|s| s.routine), source);
        self.expanded
            .update(|list| list.retain(|item| *item != key));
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
        let (profile, first_weapon) = self.session.sheet.with_untracked(|sheet| {
            let profile = id.and_then(|id| sheet.weapon(id).cloned().map(|weapon| (id, weapon)));
            (profile, sheet.weapons.is_empty())
        });
        let opener = event
            .target()
            .and_then(|node| node.dyn_into::<web_sys::Element>().ok())
            .and_then(|node| node.closest("button").ok().flatten())
            .and_then(|node| node.dyn_into::<web_sys::HtmlElement>().ok());
        self.opener.set_value(opener);
        self.status.set(String::new());
        self.draft.set(Draft::open(profile, off_hand, first_weapon));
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
    view! {
        <div class="attack-worksheet">
            <Crumbs items=vec![Crumb::new("Tools", Route::Quick)] />
            <h1>"Attack routine"</h1>
            <p class="subtle">"This worksheet clears on reload."</p>
            <WeaponEditor />
            <p class="sr-only" role="status">{move || page.status.get()}</p>
            <div class="attack-layout">
                <section aria-label="Worksheet">
                    <setup::Setup />
                    <setup::BaseValues />
                    <CombatOptions />
                    <div class="attack-grid">
                        {number!(sheet, "Attack adjustment", combat.attack)}
                        {number!(sheet, "Damage adjustment", combat.damage)}
                    </div>
                    <setup::Exceptions />
                    <div class="attack-actions">
                        <button type="button" class="btn btn-quiet" aria-describedby="attack-clear-help" on:click=move |_| {
                            sheet.update(Worksheet::clear_turn);
                            session.expanded.update(|list| list.retain(|(_, source)| !matches!(source, Source::Manual(_))));
                            page.status.set("Turn cleared.".into());
                        }>"Clear turn"</button>
                        <setup::Reset />
                    </div>
                    <small id="attack-clear-help">"Clear turn removes combat options, turn modifiers, and named attacks. Base values, profiles, and standard roll assignments stay."</small>
                </section>
                <section aria-labelledby="attack-sequence">
                    <div class="attack-actions attack-heading">
                        <h2 class="sub-head" id="attack-sequence">"Attack sequence"</h2>
                        <button type="button" class="btn"
                            disabled=move || !sheet.with(|s| s.roles().has_overrides())
                            on:click=move |_| {
                                sheet.update(|sheet| sheet.roles_mut().restore_all());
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
    let requires_bab = Signal::derive(move || {
        if sheet.with(Worksheet::sequence_bab) < 1 {
            "Requires BAB +1."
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
                {check!(sheet, "Power Attack", combat.power, "attack-power-help", requires_bab)}
                {check!(sheet, "Combat Expertise", combat.expertise, "attack-expertise-help", expertise)}
                {check!(sheet, "Fight defensively", combat.defensive)}
                {check!(sheet, "Deadly Aim", combat.aim, "attack-aim-help", requires_bab)}
                {check!(sheet, "Rapid Shot", combat.rapid, "attack-rapid-help", rapid)}
                {check!(sheet, "Manyshot", combat.many, "attack-many-help", many)}
            </div>
            <div hidden=move || !sheet.with(|s| s.combat.defensive)>
                {check!(sheet, "3+ ranks in Acrobatics", combat.acrobatics)}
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
            <WeaponOptions />
        </select>
    }
}

#[component]
fn WeaponOptions() -> impl IntoView {
    let sheet = expect_context::<Page>().session.sheet;
    view! {
        <KeyedRows ids=read(sheet, |s| s.weapons.iter().map(|(id, _)| id.0).collect())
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
    let possible = move || {
        weapon()
            .and_then(|id| sheet.with(|s| s.weapon(id).map(|weapon| source.allowed_uses(weapon))))
            .unwrap_or_default()
    };
    let use_label = move || {
        row.with(|row| {
            row.as_ref()
                .map(|(_, r)| {
                    if r.improvised {
                        "Thrown · Improvised −4"
                    } else {
                        r.use_.label()
                    }
                })
                .unwrap_or("—")
        })
    };
    let open = Memo::new(move |_| expanded.with(|list| list.contains(&(routine, source))));
    view! {
        <li class="attack-roll">
            <span class="attack-role">{source.label()}</span>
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
                        on:click=move |_| {
                            sheet.update(|s| s.roles_mut().restore(source));
                            page.status.set("Roll assignment restored.".into());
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
                    <button type="button" class="btn attack-use"
                        aria-label=move || row.with(|row| row.as_ref().map(|(i, _)| format!("Roll {i} use, {}", use_label())).unwrap_or_default())
                        disabled=move || possible().len() < 2
                        on:click=move |_| {
                            let choices = possible();
                            if choices.len() > 1 && let Some(id) = weapon() {
                                let index = row.with_untracked(|row| row.as_ref().and_then(|(_, roll)| {
                                    choices.iter().position(|item| *item == roll.use_)
                                })).unwrap_or(0);
                                sheet.update(|s| s.roles_mut().set_use(source, id, choices[(index + 1) % choices.len()]));
                            }
                        }
                    >{use_label}</button>
            </div>
        </li>
    }
}

fn math_summary(math: &Breakdown) -> String {
    format!("{:+} · {}", math.bonus(), math.damage_text())
}

#[component]
fn Terms(math: Breakdown) -> impl IntoView {
    let damage = math.damage_text();
    let terms = |items: Vec<(String, i32)>| {
        items
            .into_iter()
            .map(|(label, value)| {
                view! {
                    <div><dt>{label}</dt><dd>{format!("{value:+}")}</dd></div>
                }
            })
            .collect_view()
    };
    view! {
        <div class="attack-grid attack-terms">
            <div><h3>"Attack"</h3><dl>{terms(math.attack)}</dl></div>
            <div><h3>"Damage"</h3><dl>
                <div><dt>"Base"</dt><dd>{math.base}</dd></div>
                {terms(math.damage)}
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
        Source::Secondary(_) if routine != Routine::Natural => {
            &[NATURAL_ATTACKS, ("Multiattack", "ref/feat/multiattack")]
        }
        Source::Secondary(_) => &[("Multiattack", "ref/feat/multiattack")],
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
            (Source::Secondary(0), false),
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
    let summary = move || sequence.with(Sequence::copy_text);
    view! {
        <section class="attack-copy" aria-labelledby="attack-summary">
            <div class="attack-actions attack-heading">
                <h2 class="sub-head" id="attack-summary">"Routine summary"</h2>
                <button type="button" class="btn" on:click=move |_| {
                    let text = summary();
                    leptos::task::spawn_local(async move {
                        let message = if crate::js::copy_text(&text).await.is_ok() { "Routine copied." }
                            else { "Copy the text from the routine summary below." };
                        let _ = status.try_set(message);
                    });
                }>"Copy routine"</button>
            </div>
            <p role="status">{move || status.get()}</p>
            <pre aria-label="Summary to copy" tabindex="0">{summary}</pre>
        </section>
    }
}
