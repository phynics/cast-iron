use super::*;

#[component]
pub(super) fn Setup() -> impl IntoView {
    let page = expect_context::<Page>();
    let sheet = page.session.sheet;
    let pair = move || sheet.with(Worksheet::twf);
    let flurry = move || sheet.with(|s| s.routine.flurry());
    let casting = move || sheet.with(|s| s.routine == Routine::SpellCombat);
    let extra = Signal::derive(move || {
        if sheet.with(|s| s.routine.full()) {
            ""
        } else {
            "Requires a full attack."
        }
    });
    let ki = Signal::derive(move || {
        sheet.with(|s| {
            if s.routine == Routine::Original && s.monk_level < 4 {
                "Requires monk level 4."
            } else if s.routine == Routine::Unchained && s.monk_level < 3 {
                "Requires monk level 3."
            } else {
                ""
            }
        })
    });
    view! {
        <div class="attack-grid">
            {select!(sheet, "Routine", Routine, |s: &Worksheet| s.routine, move |s: &mut Worksheet, routine: Routine| {
                if s.routine != routine && routine.flurry() {
                    page.open_base_values();
                }
                s.choose_routine(routine);
            })}
            <div hidden=move || sheet.with(|s| s.routine == Routine::Natural)>
                {select!(sheet, "Grip", Grip, |s: &Worksheet| s.roles().grip, |s: &mut Worksheet, value| s.roles_mut().grip = value)}
                <small>{move || sheet.with(Worksheet::grip_note)}</small>
            </div>
        </div>
        <div class="attack-hands" class:attack-pair=pair>
            <HandPicker hand=Hand::Primary />
            <div hidden=move || !pair()><HandPicker hand=Hand::Off /></div>
        </div>
        <div class="attack-actions">
            <button type="button" class="btn" class:btn-primary=move || sheet.with(|s| s.weapons.is_empty()) id="attack-add-weapon"
                disabled=move || !page.session.can_edit() on:click=move |ev| page.open(ev, None, false)>
                "Add weapon"
            </button>
            <button type="button" class="btn" hidden=move || !pair()
                on:click=move |_| sheet.update(|s| {
                    let roles = s.roles_mut();
                    std::mem::swap(&mut roles.primary, &mut roles.off);
                })>"Swap hands"</button>
            {check!(sheet, "Extra attack", combat.extra, "attack-extra-help", extra)}
        </div>
        <div hidden=move || !sheet.with(Worksheet::twf)>
            {select!(sheet, "Two-weapon feats", Fighting, |s: &Worksheet| s.fighting, |s: &mut Worksheet, value| s.fighting = value)}
            <div class="attack-grid">
                {check!(sheet, "Double Slice", double_slice)}
                {check!(sheet, "Shield Master", shield_master)}
            </div>
        </div>
        <div hidden=move || sheet.with(|s| s.routine != Routine::Natural)>
            <p class="subtle">"Natural attacks roll without BAB iteratives. Add extra primary attacks as named attacks, and secondary attacks under Exceptions."</p>
        </div>
        <div hidden=move || !flurry()>
            <p class="subtle">"Flurry uses monk level plus other BAB. The off-hand chain and automatic secondary attacks are suspended."</p>
            {check!(sheet, "Ki extra attack", combat.ki, "attack-ki-help", ki)}
        </div>
        <div hidden=move || !casting()>
            <p class="subtle">{move || if page.sequence.with(|s| s.spell_combat) {
                "Spell Combat requires a free hand and a light or one-handed melee weapon."
            } else { "Choose a one-handed grip to apply Spell Combat and Spellstrike." }}</p>
            <div class="attack-grid" hidden=move || !page.sequence.with(|s| s.spell_combat)>
                {number!(sheet, "Extra defensive casting penalty", combat.casting_penalty, 0, 30)}
                {select!(sheet, "Spellstrike", Spellstrike, |s: &Worksheet| s.combat.spellstrike,
                    |s: &mut Worksheet, value| s.combat.spellstrike = value)}
            </div>
        </div>
    }
}

#[component]
fn HandPicker(hand: Hand) -> impl IntoView {
    let page = expect_context::<Page>();
    let sheet = page.session.sheet;
    let off = hand == Hand::Off;
    let label = if off { "Off hand" } else { "Primary weapon" };
    let edit = if off {
        "Edit off-hand weapon"
    } else {
        "Edit primary weapon"
    };
    let get = move |s: &Worksheet| {
        if off {
            s.roles().off
        } else {
            s.roles().primary
        }
    };
    view! {
        <div class="attack-hand">
            <div class="attack-actions attack-heading">
                <span>{label}</span>
                <button type="button" class="btn" aria-label=edit
                    disabled=move || sheet.with(|s| get(s).is_none_or(|id| s.weapon(id).is_none()))
                    on:click=move |ev| page.open(ev, sheet.with_untracked(get), off)>"Edit"</button>
            </div>
            <WeaponPicker label=Signal::derive(move || label.into()) value=read(sheet, get)
                set=write(sheet, move |s, value| if off { s.roles_mut().off = value } else { s.roles_mut().primary = value }) />
        </div>
    }
}

#[component]
pub(super) fn BaseValues() -> impl IntoView {
    let page = expect_context::<Page>();
    let sheet = page.session.sheet;
    let open = sheet.with_untracked(|s| {
        s.sequence_bab() == 0 && s.strength == 0 && s.dexterity == 0 && s.size == 0
    });
    view! {
        <details class="attack-editor-section" node_ref=page.base_values open=open>
            <summary>{icons::chevron_right("disclosure-chevron")}<span>"Base values"</span><small>{move || sheet.with(|s| {
                format!("BAB {:+} · STR {:+} · DEX {:+} · Size {:+}", s.normal_bab(), s.strength, s.dexterity, s.size)
            })}</small></summary>
            <div class="attack-grid attack-numbers">
                <div hidden=move || sheet.with(|s| s.routine.flurry())>
                    {number!(sheet, "Base attack bonus (BAB)", bab, 0, 99)}
                </div>
                <div hidden=move || !sheet.with(|s| s.routine.flurry())>
                    {number!(sheet, "Monk level", monk_level, 1, 20)}
                </div>
                <div hidden=move || !sheet.with(|s| s.routine.flurry())>
                    {number!(sheet, "Other class BAB", other_bab, 0, 99)}
                </div>
                {number!(sheet, "STR modifier", strength)}
                {number!(sheet, "DEX modifier", dexterity)}
                {number!(sheet, "Size attack adjustment", size)}
            </div>
        </details>
    }
}

#[component]
pub(super) fn Exceptions() -> impl IntoView {
    let page = expect_context::<Page>();
    let sheet = page.session.sheet;
    view! {
        <details class="attack-editor-section">
            <summary>{icons::chevron_right("disclosure-chevron")}<span>"Exceptions and weapon profiles"</span></summary>
            <details class="attack-editor-section">
                <summary>{icons::chevron_right("disclosure-chevron")}<span>"Weapon profiles"</span></summary>
                <ul class="attack-profiles">
                    <KeyedRows ids=read(sheet, |s| s.weapons.iter().map(|(id, _)| id.0).collect())
                        row=Callback::new(move |id| {
                            let id = WeaponId(id);
                            view! {
                            <li class="attack-actions attack-heading">
                                <span>{move || sheet.with(|s| s.weapon(id).map(Weapon::choice).unwrap_or_default())}</span>
                                <button type="button" class="btn"
                                    aria-label=move || sheet.with(|s| s.weapon(id).map(|w| format!("Edit {}", w.name)).unwrap_or_default())
                                    on:click=move |ev| page.open(ev, Some(id), false)>"Edit"</button>
                            </li>
                            }.into_fresh()
                        }) />
                </ul>
            </details>
            <div hidden=move || !sheet.with(Worksheet::allows_secondary)>
                {check!(sheet, "Multiattack", multiattack)}
                <KeyedRows ids=read(sheet, |s| s.roles().secondary.iter().map(|(id, _)| *id).collect())
                    row=Callback::new(move |id| {
                        let index = move || {
                            sheet.with(|s| {
                                s.roles()
                                    .secondary
                                    .iter()
                                    .position(|(key, _)| *key == id)
                                    .map(|i| i + 1)
                            })
                        };
                        view! {
                            <div class="attack-actions">
                                <WeaponPicker label=Signal::derive(move || {
                                        index().map_or_else(
                                            || "Secondary natural weapon".into(),
                                            |i| format!("Secondary natural weapon {i}"),
                                        )
                                    })
                                    value=read(sheet, move |s| s.roles().secondary.iter()
                                        .find(|(key, _)| *key == id).and_then(|(_, weapon)| *weapon))
                                    set=write(sheet, move |s, weapon| {
                                        if let Some((_, current)) = s.roles_mut().secondary.iter_mut().find(|(key, _)| *key == id) {
                                            *current = weapon;
                                        }
                                    }) />
                                <button type="button" class="btn"
                                    id=format!("attack-secondary-remove-{id}")
                                    aria-label=move || {
                                        index().map_or_else(
                                            || "Remove secondary attack".into(),
                                            |i| format!("Remove secondary attack {i}"),
                                        )
                                    }
                                    on:click=move |_| {
                                        let target = sheet.with_untracked(|s| {
                                            let list = &s.roles().secondary;
                                            let pos = list.iter().position(|(key, _)| *key == id);
                                            pos.and_then(|pos| {
                                                list.get(pos + 1)
                                                    .or_else(|| pos.checked_sub(1).and_then(|p| list.get(p)))
                                                    .map(|(key, _)| format!("attack-secondary-remove-{key}"))
                                            })
                                            .unwrap_or_else(|| "attack-add-secondary".into())
                                        });
                                        focus_after_render(target);
                                        page.session.forget_roll(Source::Secondary(id));
                                        sheet.update(|s| {
                                            s.roles_mut().secondary.retain(|(key, _)| *key != id);
                                            s.roles_mut().restore(Source::Secondary(id));
                                            let routine = s.routine;
                                            s.modifiers.retain(|(_, m)| m.scope != Scope::Roll(routine, Source::Secondary(id)));
                                        });
                                    }>"Remove secondary attack"</button>
                            </div>
                        }.into_fresh()
                    }) />
                <div class="attack-actions">
                    <button type="button" class="btn" id="attack-add-secondary" on:click=move |_| sheet.update(|s| {
                        let id = s.id();
                        s.roles_mut().secondary.push((id, None));
                    })>"Add secondary natural attack"</button>
                </div>
            </div>
            <div>
                <KeyedRows ids=read(sheet, |s| s.roles().manual.iter().map(|extra| extra.id).collect())
                    row=Callback::new(move |id| view! { <ManualAttack id=id /> }.into_fresh()) />
                <div class="attack-actions">
                    <button type="button" class="btn" id="attack-add-named" on:click=move |_| sheet.update(|s| {
                        let id = s.id();
                        s.roles_mut().manual.push(Additional { id, ..Additional::default() });
                    })>"Add named attack"</button>
                </div>
            </div>
            <div class="attack-actions">
                <button type="button" class="btn" id=add_modifier_id(None) on:click=move |_| add_modifier(page, Scope::Primary)>
                    "Add hand or weapon modifier"
                </button>
            </div>
            <Modifiers source=None />
        </details>
    }
}

#[component]
fn ManualAttack(id: u32) -> impl IntoView {
    let session = expect_context::<Page>().session;
    let sheet = session.sheet;
    let index = move || {
        sheet.with(|s| {
            s.roles()
                .manual
                .iter()
                .position(|item| item.id == id)
                .map(|i| i + 1)
        })
    };
    let item = move || {
        sheet.with(|s| {
            s.roles()
                .manual
                .iter()
                .find(|item| item.id == id)
                .cloned()
                .unwrap_or_default()
        })
    };
    let edit = move |s: &mut Worksheet, edit: &dyn Fn(&mut Additional)| {
        if let Some(item) = s.roles_mut().manual.iter_mut().find(|item| item.id == id) {
            edit(item);
        }
    };
    // A single manual attack is a role; its roll can still have a temporary override.
    view! {
        <fieldset class="attack-extra">
            <legend>{move || index().map_or_else(|| "Named attack".into(), |i| format!("Named attack {i}"))}</legend>
            <Text label="Attack name" value=Signal::derive(move || item().name)
                set=write(sheet, move |s, value: String| edit(s, &|entry| entry.name = value.clone())) />
            <div class="attack-grid">
                <Number label="BAB step adjustment" value=Signal::derive(move || item().step)
                    set=write(sheet, move |s, value| edit(s, &|entry| entry.step = value)) />
                <Select label="Hand" choices=&["Primary", "Off hand"]
                    value=Signal::derive(move || item().hand as usize)
                    set=write(sheet, move |s, value| edit(s, &|entry| entry.hand = if value == 0 { Hand::Primary } else { Hand::Off })) />
            </div>
            <WeaponPicker label=Signal::derive(move || {
                    index().map_or_else(
                        || "Named attack weapon".into(),
                        |i| format!("Named attack {i} weapon"),
                    )
                })
                value=Signal::derive(move || item().weapon) set=write(sheet, move |s, value| edit(s, &|entry| entry.weapon = value)) />
            <button type="button" class="btn"
                id=format!("attack-named-remove-{id}")
                aria-label=move || {
                    index().map_or_else(
                        || "Remove named attack".into(),
                        |i| format!("Remove named attack {i}"),
                    )
                }
                on:click=move |_| {
                    let target = sheet.with_untracked(|s| {
                        let list = &s.roles().manual;
                        let pos = list.iter().position(|entry| entry.id == id);
                        pos.and_then(|pos| {
                            list.get(pos + 1)
                                .or_else(|| pos.checked_sub(1).and_then(|p| list.get(p)))
                                .map(|entry| format!("attack-named-remove-{}", entry.id))
                        })
                        .unwrap_or_else(|| "attack-add-named".into())
                    });
                    focus_after_render(target);
                    session.forget_roll(Source::Manual(id));
                    sheet.update(|s| {
                        s.roles_mut().manual.retain(|entry| entry.id != id);
                        s.roles_mut().restore(Source::Manual(id));
                        let routine = s.routine;
                        s.modifiers.retain(|(_, m)| m.scope != Scope::Roll(routine, Source::Manual(id)));
                    });
                }>"Remove named attack"</button>
        </fieldset>
    }
}

pub(super) fn add_modifier(page: Page, scope: Scope) {
    page.session.sheet.update(|s| {
        let id = s.id();
        s.modifiers.push((
            id,
            Modifier {
                scope,
                name: String::new(),
                attack: 0,
                damage: 0,
                extra: ExtraDamage::default(),
            },
        ));
    });
    page.status.set("Modifier added.".into());
}

#[component]
pub(super) fn Modifiers(source: Option<Source>) -> impl IntoView {
    let sheet = expect_context::<Page>().session.sheet;
    view! {
        <KeyedRows ids=read(sheet, move |s| s.modifiers.iter().filter_map(|(id, modifier)| {
            let visible = if let Some(source) = source { modifier.scope == Scope::Roll(s.routine, source) } else {
                !matches!(modifier.scope, Scope::Roll(..))
            };
            visible.then_some(*id)
        }).collect())
            row=Callback::new(move |id| view! { <ModifierFields id=id source=source /> }.into_fresh()) />
    }
}

#[component]
fn ModifierFields(id: u32, source: Option<Source>) -> impl IntoView {
    let sheet = expect_context::<Page>().session.sheet;
    let roll = source.is_some();
    let index = move || {
        sheet.with(|s| {
            s.modifiers
                .iter()
                .filter(|(_, modifier)| {
                    if let Some(src) = source {
                        modifier.scope == Scope::Roll(s.routine, src)
                    } else {
                        !matches!(modifier.scope, Scope::Roll(..))
                    }
                })
                .position(|(key, _)| *key == id)
                .map(|i| i + 1)
        })
    };
    let scope = Signal::derive(move || {
        sheet.with(|s| {
            s.modifiers
                .iter()
                .find(|(key, _)| *key == id)
                .map_or(Scope::Primary, |(_, m)| m.scope)
        })
    });
    let read = move || {
        sheet.with(|s| {
            s.modifiers
                .iter()
                .find(|(key, _)| *key == id)
                .map(|(_, m)| m.clone())
        })
    };
    let edit = move |s: &mut Worksheet, edit: &dyn Fn(&mut Modifier)| {
        if let Some((_, m)) = s.modifiers.iter_mut().find(|(key, _)| *key == id) {
            edit(m);
        }
    };
    view! {
        <fieldset class="attack-extra">
            <legend>{move || {
                let base = if roll { "Roll modifier" } else { "Scoped modifier" };
                index().map_or_else(|| base.into(), |i| format!("{base} {i}"))
            }}</legend>
            <Text label="Modifier name" placeholder="Bless, charging, cover…"
                value=Signal::derive(move || read().map_or(String::new(), |m| m.name))
                set=write(sheet, move |s, value: String| edit(s, &|m| m.name = value.clone())) />
            <label class="attack-field" hidden=roll>
                "Applies to"
                <select prop:value=move || match scope.get() {
                    Scope::Off => "off".into(),
                    Scope::Weapon(id) => weapon_value(sheet, Some(id)),
                    _ => "primary".into(),
                } on:change=move |ev| {
                    let value = event_target_value(&ev);
                    let scope = match value.as_str() {
                        "off" => Scope::Off,
                        value => value.parse().map(|id| Scope::Weapon(WeaponId(id))).unwrap_or(Scope::Primary),
                    };
                    sheet.update(|s| edit(s, &|m| m.scope = scope));
                }>
                    <option value="primary">"Primary hand"</option>
                    <option value="off">"Off hand"</option>
                    <option value="removed" hidden>"Removed weapon"</option>
                    <WeaponOptions />
                </select>
            </label>
            <div class="attack-grid">
                <Number label="Modifier attack" value=Signal::derive(move || read().map_or(0, |m| m.attack))
                    set=write(sheet, move |s, value| edit(s, &|m| m.attack = value)) />
                <Number label="Modifier damage" value=Signal::derive(move || read().map_or(0, |m| m.damage))
                    set=write(sheet, move |s, value| edit(s, &|m| m.damage = value)) />
                <Text label="Extra damage" placeholder="2d6"
                    value=Signal::derive(move || read().map_or(String::new(), |m| m.extra.expression))
                    set=write(sheet, move |s, value: String| edit(s, &|m| m.extra.expression = value.clone())) />
                <editor::TimingField value=Signal::derive(move || read().map_or(Timing::Hit, |m| m.extra.timing))
                    set=write(sheet, move |s, timing| edit(s, &|m| m.extra.timing = timing)) />
            </div>
            <button type="button" class="btn"
                id=format!("attack-modifier-remove-{id}")
                aria-label=move || {
                    let base = if roll { "Remove roll modifier" } else { "Remove scoped modifier" };
                    index().map_or_else(|| base.into(), |i| format!("{base} {i}"))
                }
                on:click=move |_| {
                    let target = sheet.with_untracked(|s| {
                        let visible: Vec<u32> = s
                            .modifiers
                            .iter()
                            .filter_map(|(key, modifier)| {
                                let matches = if let Some(src) = source {
                                    modifier.scope == Scope::Roll(s.routine, src)
                                } else {
                                    !matches!(modifier.scope, Scope::Roll(..))
                                };
                                matches.then_some(*key)
                            })
                            .collect();
                        let pos = visible.iter().position(|key| *key == id);
                        pos.and_then(|pos| {
                            visible
                                .get(pos + 1)
                                .or_else(|| pos.checked_sub(1).and_then(|p| visible.get(p)))
                                .map(|key| format!("attack-modifier-remove-{key}"))
                        })
                        .unwrap_or_else(|| add_modifier_id(source))
                    });
                    focus_after_render(target);
                    sheet.update(|s| s.modifiers.retain(|(key, _)| *key != id));
                }>
                "Remove modifier"
            </button>
        </fieldset>
    }
}

/// A button that asks before it clears the worksheet and the saved weapons.
#[component]
pub(super) fn Reset(
    id: &'static str,
    label: &'static str,
    question: &'static str,
    confirm: &'static str,
    /// The control that has the focus afterwards.
    focus: &'static str,
) -> impl IntoView {
    let page = expect_context::<Page>();
    let asking = RwSignal::new(false);
    view! {
        <button type="button" class="btn" id=format!("{id}-open")
            aria-controls=format!("{id}-confirm")
            aria-expanded=move || asking.get().to_string()
            disabled=move || !page.session.can_edit() && page.session.corrupt().is_none()
            on:click=move |_| asking.update(|open| *open = !*open)>{label}</button>
        <div class="notice" id=format!("{id}-confirm") hidden=move || !asking.get()>
            <p>{question}</p>
            <div class="attack-actions">
                <button type="button" class="btn" on:click=move |_| {
                    focus_after_render(focus.into());
                    page.session.reset();
                    page.open_base_values();
                    asking.set(false);
                    page.status.set("Worksheet reset.".into());
                }>{confirm}</button>
                <button type="button" class="btn" on:click=move |_| {
                    focus_after_render(format!("{id}-open"));
                    asking.set(false);
                }>"Cancel"</button>
            </div>
        </div>
    }
}
