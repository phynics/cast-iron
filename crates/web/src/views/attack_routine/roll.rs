//! One roll: its sum, its weapon and its changes. On a wide screen it stands under the rolls.

use super::rows::*;
use super::sheet::*;
use super::*;
use crate::attack_routine::{rule, signed};

/// A change while its form is open.
#[derive(Clone)]
pub(super) struct ChangeDraft {
    id: Option<u32>,
    /// The roll that the form was opened from.
    roll: Option<Scope>,
    change: Modifier,
}

impl Default for ChangeDraft {
    fn default() -> Self {
        Self::new(None)
    }
}

impl ChangeDraft {
    fn new(roll: Option<Scope>) -> Self {
        Self {
            id: None,
            roll,
            change: Modifier {
                scope: roll.unwrap_or(Scope::All),
                name: String::new(),
                attack: 0,
                damage: 0,
                extra: ExtraDamage::default(),
            },
        }
    }
}

type Opener = Option<web_sys::HtmlElement>;

impl Page {
    pub(super) fn add_change(self, roll: Option<Scope>, opener: Opener) {
        self.change.set(ChangeDraft::new(roll));
        self.sheets.open(Sheet::Change, opener);
    }

    pub(super) fn edit_change(self, id: u32, opener: Opener) {
        let change = self.session.sheet.with_untracked(|s| {
            (s.modifiers.iter())
                .find(|(key, _)| *key == id)
                .map(|(_, change)| change.clone())
        });
        let Some(change) = change else { return };
        self.change.set(ChangeDraft {
            id: Some(id),
            roll: matches!(change.scope, Scope::Roll(..)).then_some(change.scope),
            change,
        });
        self.sheets.open(Sheet::Change, opener);
    }

    pub(super) fn open_named(self, id: Option<u32>, opener: Opener) {
        let named = self.session.sheet.with_untracked(|s| {
            let manual = &s.roles().manual;
            let known = id.and_then(|id| manual.iter().find(|item| item.id == id));
            known.cloned().unwrap_or(Additional {
                weapon: s.who.primary,
                ..Additional::default()
            })
        });
        self.named.set(named);
        self.sheets.open(Sheet::Named, opener);
    }
}

/// The changes whose scope passes `shown`, as rows that open their form.
pub(super) fn change_rows(
    page: Page,
    shown: impl Fn(&Worksheet, Scope) -> bool + Send + Sync + 'static,
) -> AnyView {
    let sheet = page.session.sheet;
    let ids = Signal::derive(move || {
        sheet.with(|s| {
            let list = s
                .modifiers
                .iter()
                .filter(|(_, change)| shown(s, change.scope));
            list.map(|(id, _)| *id).collect::<Vec<_>>()
        })
    });
    let row = move |id: u32| {
        let read = move |get: fn(&Worksheet, &Modifier) -> String| {
            Signal::derive(move || {
                sheet.with(|s| {
                    let change = s.modifiers.iter().find(|(key, _)| *key == id);
                    change.map(|(_, change)| get(s, change)).unwrap_or_default()
                })
            })
        };
        view! {
            <Row name=read(|_, change| match change.name.trim() {
                    "" => "Change".into(),
                    name => name.into(),
                })
                value=read(|_, change| change.sum())
                note=read(|s, change| {
                    let scope = match change.scope {
                        Scope::All | Scope::Roll(..) => String::new(),
                        scope => scope_name(s, scope),
                    };
                    let when = match change.extra.timing {
                        Timing::Hit => "",
                        timing => timing.label(),
                    };
                    [scope.as_str(), when].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" · ")
                })
                press=Callback::new(move |opener| page.edit_change(id, opener)) />
        }
        .into_any()
    };
    view! { <KeyedRows ids=ids row=Callback::new(row) /> }.into_any()
}

fn scope_name(sheet: &Worksheet, scope: Scope) -> String {
    match scope {
        Scope::All => "All rolls".into(),
        Scope::Primary => "Primary hand".into(),
        Scope::Off => "Off hand".into(),
        Scope::Weapon(id) => (sheet.weapon(id)).map_or("Removed weapon".into(), |w| w.name.clone()),
        Scope::Roll(..) => "This roll".into(),
    }
}

/// A sum with its parts. The name of a part leads to its rule.
fn sum(
    page: Page,
    title: &'static str,
    total: String,
    lines: Vec<String>,
    parts: Vec<(String, String)>,
    roll: &Roll,
) -> AnyView {
    let library = crate::library::use_library();
    let routine = page.routine.get_untracked();
    let parts = parts
        .into_iter()
        .map(|(name, value)| {
            let href = rule(&name, roll, routine)
                .and_then(|id| EntryId::parse(id).ok())
                .filter(|id| library.stub(id).is_some())
                .map(|id| Route::entry(id).href());
            let name = match href {
                Some(href) => view! { <dt><a href=href>{name}</a></dt> }.into_any(),
                None => view! { <dt>{name}</dt> }.into_any(),
            };
            view! { <div>{name}<dd>{value}</dd></div> }
        })
        .collect_view();
    view! {
        <div>
            <h3>{title}</h3>
            <strong>{total}</strong>
            {lines.into_iter().map(|line| view! { <small>{line}</small> }).collect_view()}
            <dl>{parts}</dl>
        </div>
    }
    .into_any()
}

fn sums(page: Page, roll: &Roll) -> AnyView {
    let Some(math) = &roll.math else {
        return ().into_any();
    };
    let named = |terms: &[(String, i32)]| {
        (terms.iter().enumerate())
            .filter(|(index, (label, value))| {
                *value != 0 || (*index == 0 && label.contains("ase attack"))
            })
            .map(|(_, (label, value))| (label.clone(), signed(*value)))
            .collect::<Vec<_>>()
    };
    let hits = math
        .conditional_attack
        .iter()
        .map(|(label, value)| format!("{} {label}", signed(*value)))
        .collect();
    let mut lines = Vec::new();
    let crit = math.crit_text();
    if !crit.is_empty() {
        lines.push(format!("Critical {crit}"));
    }
    lines.extend(
        math.extras(Timing::Roll)
            .map(|extra| format!("+ {extra}, once per roll")),
    );
    lines.extend(
        (math.conditional_damage.iter())
            .map(|(label, value)| format!("{} {label}", signed(*value))),
    );
    lines.extend(
        math.extras(Timing::Conditional)
            .map(|extra| format!("+ {extra} (conditional)")),
    );
    let mut damage = vec![(
        if roll.name.is_empty() {
            "Weapon".into()
        } else {
            base_name(&roll.name)
        },
        math.base.clone(),
    )];
    damage.extend(named(&math.damage));
    let notes = math
        .notes
        .iter()
        .map(|note| view! { <p>{*note}</p> })
        .collect_view();
    view! {
        <div class="attack-sums">
            {sum(page, "To hit", signed(math.bonus()), hits, named(&math.attack), roll)}
            {sum(page, "Damage", math.damage_per_hit(), lines, damage, roll)}
        </div>
        <div class="attack-notes">{notes}</div>
    }
    .into_any()
}

/// The enhancement is a part of its own, so the weapon stands without it.
fn base_name(name: &str) -> String {
    name.rsplit(" · ")
        .next()
        .unwrap_or(name)
        .split(" +")
        .next()
        .unwrap_or(name)
        .to_string()
}

/// The sum of the chosen roll and the rows that change it.
#[component]
pub(super) fn RollPanel() -> impl IntoView {
    let page = expect_context::<Page>();
    let sheet = page.session.sheet;
    let source = Memo::new(move |_| {
        page.chosen_roll
            .with(|(index, roll)| index.map(|_| roll.source))
    });
    let weapon = Memo::new(move |_| page.chosen_roll.with(|(_, roll)| roll.weapon));
    let use_ = Signal::derive(move || page.chosen_roll.with(|(_, roll)| roll.use_));
    let uses = Memo::new(move |_| {
        let (Some(source), Some(id)) = (source.get(), weapon.get()) else {
            return Vec::new();
        };
        sheet.with(|s| {
            s.weapon(id)
                .map_or_else(Vec::new, |weapon| source.allowed_uses(weapon).to_vec())
        })
    });
    let improvised = Signal::derive(move || {
        weapon
            .get()
            .and_then(|id| sheet.with(|s| s.weapon(id).map(|weapon| !weapon.can_throw())))
            .unwrap_or_default()
    });
    let set_use = move |use_: Use| {
        if let (Some(source), Some(id)) = (source.get_untracked(), weapon.get_untracked()) {
            sheet.update(|s| s.set_use(source, id, use_));
        }
    };
    let throw_note = Signal::derive(move || {
        if improvised.get() {
            "−4 to hit".to_string()
        } else {
            String::new()
        }
    });
    view! {
        {move || page.chosen_roll.with(|(_, roll)| sums(page, roll))}
        <div class="tool-rows">
            {move || {
                let Some(source) = source.get() else {
                    let opportunity = use_.get() != Use::Projectile;
                    let href = EntryId::parse("ref/rule/attacks-of-opportunity").ok().map(|id| Route::entry(id).href());
                    return opportunity.then(|| view! { <a class="tool-row" href=href>"Attacks of opportunity"</a> }).into_any();
                };
                let scope = Scope::Roll(page.routine.get(), source);
                view! {
                    {matches!(source, Source::Manual(_)).then(|| view! {
                        <Row name="Named attack" press=Callback::new(move |opener| {
                            if let Source::Manual(id) = source { page.open_named(Some(id), opener); }
                        }) />
                    })}
                    <Row name="Weapon" value=Signal::derive(move || page.weapon_name(weapon.get()))
                        calls=Signal::derive(move || weapon.get().is_none_or(|id| sheet.with(|s| s.weapon(id).is_none())))
                        press=page.sheets.opens(Sheet::RollWeapon) />
                    {move || match uses.get()[..] {
                        [Use::Melee, Use::Thrown] => view! {
                            <Switch name="Throw it" note=throw_note value=Signal::derive(move || use_.get() == Use::Thrown)
                                set=Callback::new(move |on| set_use(if on { Use::Thrown } else { Use::Melee })) />
                        }.into_any(),
                        [Use::Melee, Use::Thrown, Use::Projectile] => view! {
                            <Segments name="Use" choices=vec!["Shoot", "Hit with it", "Throw"]
                                value=Signal::derive(move || match use_.get() { Use::Projectile => 0, Use::Melee => 1, Use::Thrown => 2 })
                                set=Callback::new(move |index| set_use([Use::Projectile, Use::Melee, Use::Thrown][index])) />
                        }.into_any(),
                        _ => ().into_any(),
                    }}
                    {change_rows(page, move |_, change| change == scope)}
                    <Row name="Add a change" press=Callback::new(move |opener| page.add_change(Some(scope), opener)) />
                    {move || sheet.with(|s| s.is_changed(source)).then(|| view! {
                        <Row name="Undo changes to this roll" acts=true press=Callback::new(move |_| {
                            page.session.act("Changes to the roll undone.", |all| all.current.undo_roll(source));
                        }) />
                    })}
                }.into_any()
            }}
        </div>
    }
}

/// The weapon of the roll, and whether the reader changed the roll.
pub(super) fn roll_title(page: Page) -> AnyView {
    let changed = move || {
        page.chosen_roll.with(|(index, roll)| {
            index.is_some() && page.session.sheet.with(|s| s.is_changed(roll.source))
        })
    };
    view! {
        {move || page.chosen_roll.with(|(_, roll)| roll.name.clone())}
        {move || changed().then(|| view! { " " <span class="tool-tag">"changed"</span> })}
    }
    .into_any()
}

pub(super) fn roll_sheet(page: Page) -> AnyView {
    // Every roll, then the single attack.
    let place = Memo::new(move |_| {
        let count = page.sequence.with(|s| s.rows.len());
        (
            page.chosen_roll.with(|(index, _)| *index).unwrap_or(count),
            count,
        )
    });
    let go = move |by: isize| {
        let (at, count) = place.get_untracked();
        let Some(next) = at.checked_add_signed(by).filter(|next| *next <= count) else {
            return;
        };
        let source = page
            .sequence
            .with_untracked(|s| s.rows.get(next).map(|roll| roll.source));
        page.chosen.set(source);
    };
    let foot = view! {
        <button type="button" class="tool-step-to" aria-label="Previous roll"
            aria-disabled=move || (place.get().0 == 0).then_some("true") on:click=move |_| go(-1)>
            {icons::chevron_right("tool-row-chevron")}
        </button>
        <span role="status">{move || match place.get() {
            (at, count) if at == count => "Single".into(),
            (at, count) => format!("Roll {} of {count}", at + 1),
        }}</span>
        <button type="button" class="tool-step-to" aria-label="Next roll"
            aria-disabled=move || (place.get().0 == place.get().1).then_some("true") on:click=move |_| go(1)>
            {icons::chevron_right("tool-row-chevron")}
        </button>
        {done(page)}
    };
    frame(roll_title(page), (), view! { <RollPanel /> }, foot)
}

pub(super) fn weapon_sheet(page: Page) -> AnyView {
    let sheet = page.session.sheet;
    let Some((index, source)) = page
        .chosen_roll
        .with_untracked(|(index, roll)| index.map(|index| (index, roll.source)))
    else {
        return frame("Weapon", (), (), back(page));
    };
    let usual = sheet.with_untracked(|s| {
        let mut usual = s.clone();
        usual.roles_mut().pick(source, None);
        let row = usual
            .sequence()
            .rows
            .into_iter()
            .find(|roll| roll.source == source);
        row.map(|roll| roll.name).unwrap_or_default()
    });
    let pick = move |id| Callback::new(move |()| sheet.update(|s| s.roles_mut().pick(source, id)));
    let is =
        move |id| Signal::derive(move || sheet.with(|s| s.roles().explicit_weapon(source) == id));
    let body = view! {
        <div class="tool-rows">
            <Pick group="roll-weapon" name="Same as the other rolls" note=usual checked=is(None) pick=pick(None) />
            {page.hand_weapons().into_iter().map(|(id, name, note)| view! {
                <Pick group="roll-weapon" name=name note=note checked=is(Some(id)) pick=pick(Some(id)) />
            }).collect_view()}
        </div>
    };
    frame(
        format!("Weapon for roll {}", index + 1),
        (),
        body,
        back(page),
    )
}

pub(super) fn change_sheet(page: Page) -> AnyView {
    let draft = page.change;
    let sheet = page.session.sheet;
    let start = draft.get_untracked();
    let scopes = sheet.with_untracked(|s| {
        let mut scopes: Vec<Scope> = start.roll.into_iter().collect();
        scopes.extend([Scope::All, Scope::Primary]);
        if s.who.off.is_some() || s.roles().manual.iter().any(|item| item.hand == Hand::Off) {
            scopes.push(Scope::Off);
        }
        scopes.extend(s.weapons.iter().map(|(id, _)| Scope::Weapon(*id)));
        if !scopes.contains(&start.change.scope) {
            scopes.push(start.change.scope);
        }
        scopes
            .into_iter()
            .map(|scope| (scope, scope_name(s, scope)))
            .collect::<Vec<_>>()
    });
    let save = move |event: leptos::ev::SubmitEvent| {
        event.prevent_default();
        let ChangeDraft { id, change, .. } = draft.get_untracked();
        sheet.update(|s| match id {
            Some(id) => {
                if let Some((_, stored)) = s.modifiers.iter_mut().find(|(key, _)| *key == id) {
                    *stored = change;
                }
            }
            None if change.is_empty() => {}
            None => {
                let id = s.id();
                s.modifiers.push((id, change));
            }
        });
        page.close(Close::Done);
    };
    let body = view! {
        <div class="tool-rows">
            <Step name="To hit" value=read(draft, |d| d.change.attack) set=write(draft, |d, n| d.change.attack = n) />
            <Step name="Damage" value=read(draft, |d| d.change.damage) set=write(draft, |d, n| d.change.damage = n) />
            <Entry name="Name" placeholder="Flanking" value=read(draft, |d| d.change.name.clone())
                set=write(draft, |d, text| d.change.name = text) />
            <Entry name="Extra damage" placeholder="1d6 fire" value=read(draft, |d| d.change.extra.expression.clone())
                set=write(draft, |d, text| d.change.extra.expression = text) />
            <Segments name="When" choices=vec!["Always", "Once per roll", "Conditional"]
                value=read(draft, |d| d.change.extra.timing as usize)
                set=write(draft, |d, index: usize| d.change.extra.timing = Timing::ALL[index]) />
        </div>
        <h3 class="tool-rows-title">"Applies to"</h3>
        <div class="tool-rows">
            {scopes.into_iter().map(|(scope, name)| view! {
                <Pick group="change-scope" name=name checked=read_for(draft, scope, |d, scope| d.change.scope == scope)
                    pick=write_for(draft, scope, |d, (), scope| d.change.scope = scope) />
            }).collect_view()}
        </div>
        {start.id.map(|id| view! {
            <div class="tool-rows">
                <Row name="Remove this change" acts=true press=Callback::new(move |_| {
                    page.close(Close::Done);
                    page.session.act("Change removed.", |all| all.current.modifiers.retain(|(key, _)| *key != id));
                }) />
            </div>
        })}
    };
    let title = if start.id.is_some() {
        "Edit change"
    } else {
        "Add a change"
    };
    view! { <form novalidate class="tool-sheet-form" on:submit=save>{frame(title, (), body, cancel_or(page, "Save"))}</form> }
        .into_any()
}

pub(super) fn named_sheet(page: Page) -> AnyView {
    let draft = page.named;
    let sheet = page.session.sheet;
    let id = draft.with_untracked(|d| d.id);
    let known = id != 0;
    let save = move |event: leptos::ev::SubmitEvent| {
        event.prevent_default();
        let mut attack = draft.get_untracked();
        sheet.update(|s| {
            if known {
                if let Some(stored) = s.roles_mut().manual.iter_mut().find(|item| item.id == id) {
                    *stored = attack;
                }
            } else {
                attack.id = s.id();
                s.roles_mut().manual.push(attack);
            }
        });
        page.close(Close::Done);
    };
    let body = view! {
        <div class="tool-rows">
            <Entry name="Name" placeholder="Trip" value=read(draft, |d| d.name.clone()) set=write(draft, |d, text| d.name = text) />
            <Step name="To hit" value=read(draft, |d| d.step) set=write(draft, |d, n| d.step = n) />
            <Segments name="Hand" choices=vec!["Primary hand", "Off hand"] value=read(draft, |d| d.hand as usize)
                set=write(draft, |d, index| d.hand = if index == 0 { Hand::Primary } else { Hand::Off }) />
        </div>
        <h3 class="tool-rows-title">"Weapon"</h3>
        <div class="tool-rows">
            {page.hand_weapons().into_iter().map(|(id, name, note)| view! {
                <Pick group="named-weapon" name=name note=note checked=read_for(draft, id, |d, id| d.weapon == Some(id))
                    pick=write_for(draft, id, |d, (), id| d.weapon = Some(id)) />
            }).collect_view()}
        </div>
        {known.then(|| view! {
            <div class="tool-rows">
                <Row name="Remove this attack" acts=true press=Callback::new(move |_| {
                    page.close(Close::Done);
                    page.session.act("Named attack removed.", |all| {
                        let source = Source::Manual(id);
                        all.current.undo_roll(source);
                        all.current.roles_mut().manual.retain(|item| item.id != id);
                    });
                }) />
            </div>
        })}
    };
    let title = if known {
        "Named attack"
    } else {
        "Add a named attack"
    };
    view! { <form novalidate class="tool-sheet-form" on:submit=save>{frame(title, (), body, cancel_or(page, "Save"))}</form> }
        .into_any()
}
