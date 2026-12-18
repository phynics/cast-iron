use super::*;

#[derive(Clone, Copy, Default)]
enum Assignment {
    #[default]
    Keep,
    Primary,
    Off,
}

#[derive(Clone, Default)]
pub(super) struct Draft {
    open: bool,
    id: Option<WeaponId>,
    weapon: Weapon,
    assignment: Assignment,
    from_off_hand: bool,
    next_extra_id: u32,
}

impl Draft {
    pub(super) fn open(profile: Option<(WeaponId, Weapon)>, from_off_hand: bool) -> Self {
        let (id, mut weapon) = profile.map_or_else(
            || (None, Weapon::default()),
            |(id, weapon)| (Some(id), weapon),
        );
        for (index, item) in weapon.extra.iter_mut().enumerate() {
            item.id = index as u32 + 1;
        }
        let next_extra_id = weapon.extra.len() as u32 + 1;
        Self {
            open: true,
            id,
            weapon,
            from_off_hand,
            assignment: Assignment::Keep,
            next_extra_id,
        }
    }
}

#[component]
pub(super) fn WeaponEditor() -> impl IntoView {
    let page = expect_context::<Page>();
    let sheet = page.session.sheet;
    let draft = page.draft;
    let dialog = NodeRef::<leptos::html::Dialog>::new();
    let focus_name = move || {
        if let Some(element) = dialog
            .get_untracked()
            .and_then(|element| element.query_selector("input[autofocus]").ok().flatten())
            .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
        {
            let _ = element.focus();
        }
    };
    let confirming = RwSignal::new(false);

    crate::views::util::effect(move || {
        let open = draft.with(|draft| draft.open);
        if let Some(dialog) = dialog.get() {
            if open && !dialog.open() {
                confirming.set(false);
                if dialog.show_modal().is_ok() {
                    let details = dialog.query_selector_all("details").ok();
                    if let Some(details) = details {
                        for i in 0..details.length() {
                            if let Some(node) = details.item(i).and_then(|node| {
                                node.dyn_into::<web_sys::HtmlDetailsElement>().ok()
                            }) {
                                node.set_open(false);
                            }
                        }
                    }
                    focus_name();
                }
            } else if !open && dialog.open() {
                dialog.close();
                let opener = page.opener.get_value();
                if !opener.is_some_and(|control| {
                    control.is_connected()
                        && !control.has_attribute("disabled")
                        && control.focus().is_ok()
                }) && let Some(add) = web_sys::window()
                    .and_then(|w| w.document())
                    .and_then(|d| d.get_element_by_id("attack-add-weapon"))
                    .and_then(|node| node.dyn_into::<web_sys::HtmlElement>().ok())
                {
                    let _ = add.focus();
                }
                page.opener.set_value(None);
            }
        }
    });

    let close = move |message: String| {
        page.status.set(message);
        draft.set(Draft::default());
    };
    let save = move |event: leptos::ev::SubmitEvent| {
        event.prevent_default();
        let mut transaction = draft.get_untracked();
        transaction.weapon.name = transaction.weapon.name.trim().into();
        transaction.weapon.base = transaction.weapon.base.trim().into();
        if transaction.weapon.name.is_empty() || transaction.weapon.base.is_empty() {
            return;
        }
        transaction
            .weapon
            .extra
            .retain(|entry| !entry.expression.trim().is_empty());
        let message = format!("Saved {}.", transaction.weapon.name);
        sheet.update(|s| {
            if let Some(id) = transaction.id {
                if let Some((_, stored)) = s.weapons.iter_mut().find(|(key, _)| *key == id) {
                    *stored = transaction.weapon;
                }
            } else {
                let id = s.add_weapon(transaction.weapon);
                match transaction.assignment {
                    Assignment::Keep => {}
                    Assignment::Primary => s.roles_mut().primary = Some(id),
                    Assignment::Off if s.twf() => s.roles_mut().off = Some(id),
                    Assignment::Off => {}
                }
            }
        });
        close(message);
    };
    let cancel = move || close("Weapon edit discarded.".into());
    let existing = move || draft.with(|d| d.id.is_some());
    let default_use = move || draft.with(|d| d.weapon.default_use.label());
    let preview = Memo::new(move |_| {
        draft.with(|d| {
            if d.open {
                sheet.with(|s| s.preview(&d.weapon, d.id))
            } else {
                Breakdown::default()
            }
        })
    });
    let affected = move || {
        let Some(id) = draft.with(|d| d.id) else {
            return String::new();
        };
        let count = page
            .sequence
            .with(|s| s.rows.iter().filter(|row| row.weapon == Some(id)).count());
        match count {
            0 => "Saving updates all uses.".into(),
            1 => "Used in 1 roll. Saving updates all uses.".into(),
            _ => format!("Used in {count} rolls. Saving updates all uses."),
        }
    };
    let ability_summary = move || {
        draft.with(|d| {
            let math = preview.get();
            let attack = math
                .attack
                .iter()
                .find(|(label, _)| label == "STR" || label == "DEX")
                .map(|(label, value)| format!("{label} {value:+}"))
                .unwrap_or_else(|| "None".into());
            let damage = math
                .damage
                .iter()
                .find(|(label, _)| label.contains("STR") || label.contains("DEX"))
                .map(|(label, value)| format!("{label} {value:+}"))
                .unwrap_or_else(|| "None".into());
            let choice = |ability: Ability, term| {
                if ability == Ability::Auto {
                    format!("Auto · {term}")
                } else {
                    term
                }
            };
            format!(
                "Attack {} / Damage {}",
                choice(d.weapon.attack, attack),
                choice(d.weapon.damage, damage)
            )
        })
    };
    let other_summary = move || {
        draft.with(|d| {
            let count = d
                .weapon
                .extra
                .iter()
                .filter(|term| !term.expression.trim().is_empty())
                .count();
            let mut terms = Vec::new();
            if d.weapon.other_attack != 0 {
                terms.push(format!("Attack {:+}", d.weapon.other_attack));
            }
            if d.weapon.other_damage != 0 {
                terms.push(format!("Damage {:+}", d.weapon.other_damage));
            }
            if count != 0 {
                terms.push(format!("{count} extra damage"));
            }
            terms.join(" · ")
        })
    };

    view! {
        <dialog node_ref=dialog class="attack-dialog" aria-labelledby="weapon-editor-title"
            on:cancel=move |event: web_sys::Event| {
                event.prevent_default();
                cancel();
            }>
            <form on:submit=save>
                <div class="attack-dialog-head attack-actions attack-heading">
                    <h2 class="sub-head" id="weapon-editor-title">{move || if existing() { "Edit weapon" } else { "Add weapon" }}</h2>
                    <button type="button" class="btn" hidden=move || !existing()
                        on:click=move |_| {
                            draft.update(|d| {
                                d.id = None;
                                d.assignment = Assignment::Keep;
                                d.weapon.name.push_str(" (copy)");
                            });
                            confirming.set(false);
                            focus_name();
                        }>"Duplicate"</button>
                </div>
                <div class="attack-dialog-body">
                    <p class="subtle" hidden=move || !existing()>{affected}</p>
                    {text_field!(draft, "Weapon name", weapon.name, required=true, autofocus=true)}
                    <div class="attack-grid">
                        {select!(draft, "Weapon type", Family, |d: &Draft| d.weapon.family, |d: &mut Draft, family| d.weapon.set_family(family))}
                        {text_field!(draft, "Base damage", weapon.base, required=true, placeholder="1d6")}
                        {number!(draft, "Enhancement", weapon.enhancement, 0, 99)}
                        <div class="attack-field">
                            <span>"Default use"</span>
                            <button type="button" class="btn" aria-label=move || format!("Default use, {}", default_use())
                                on:click=move |_| draft.update(|d| {
                                    let uses = d.weapon.uses();
                                    let index = uses.iter().position(|use_| *use_ == d.weapon.default_use).unwrap_or(0);
                                    d.weapon.default_use = uses[(index + 1) % uses.len()];
                                })>{default_use}</button>
                        </div>
                        <div class="attack-bow-rating" hidden=move || draft.with(|d| d.weapon.family != Family::Composite)>
                            <Number label="STR dmg cap" min=0 max=30
                                value=read(draft, |d| d.weapon.rating)
                                set=write(draft, |d, rating| d.weapon.rating = rating)
                                described_by="attack-bow-rating-help" />
                            <small id="attack-bow-rating-help">"Enter the bow’s printed rating, such as +2."</small>
                        </div>
                    </div>
                    <label class="attack-field" hidden=existing>
                        "Assign on save"
                        <select on:change=move |ev| draft.update(|d| {
                            d.assignment = match event_target_value(&ev).as_str() {
                                "primary" => Assignment::Primary, "off" => Assignment::Off, _ => Assignment::Keep,
                            };
                        })>
                            <option value="" prop:selected=move || draft.with(|d| matches!(d.assignment, Assignment::Keep))>"Keep current assignments"</option>
                            <option value="primary" prop:selected=move || draft.with(|d| matches!(d.assignment, Assignment::Primary))>"Primary weapon"</option>
                            <option value="off" hidden=move || !sheet.with(Worksheet::twf)
                                disabled=move || !sheet.with(Worksheet::twf)
                                prop:selected=move || draft.with(|d| matches!(d.assignment, Assignment::Off))>"Off hand"</option>
                        </select>
                    </label>
                    <div class="attack-preview">
                        <span>"Primary roll preview"</span>
                        <small hidden=move || !draft.with(|d| d.from_off_hand)>
                            "This edit opened from the off hand."
                        </small>
                        <output aria-label="Weapon preview">{move || math_summary(preview.get())}</output>
                        {move || preview.get().notes.into_iter().map(|note| view! { <small>{note}</small> }).collect_view()}
                    </div>
                    <details class="attack-editor-section">
                        <summary>{icons::chevron_right("disclosure-chevron")}<span>"Weapon traits"</span></summary>
                        <div class="attack-grid">
                            {select!(draft, "Profile handedness", Handling, |d: &Draft| d.weapon.handling, |d: &mut Draft, value| d.weapon.handling = value)}
                            <div hidden=move || draft.with(|d| d.weapon.family == Family::Thrown)>
                                {check!(draft, "Designed to throw", weapon.throwable)}
                            </div>
                            <div hidden=move || draft.with(|d| d.weapon.family == Family::Monk)>
                                {check!(draft, "Monk weapon", weapon.monk)}
                            </div>
                            {check!(draft, "Unarmed strike", weapon.unarmed)}
                            {check!(draft, "Shield bash", weapon.shield)}
                            {check!(draft, "Primary natural attack with 1½ STR", weapon.natural_power)}
                        </div>
                    </details>
                    <details class="attack-editor-section">
                        <summary>{icons::chevron_right("disclosure-chevron")}<span>"Ability modifiers"</span><small>{ability_summary}</small></summary>
                        <div class="attack-grid">
                            {select!(draft, "Attack uses", Ability, |d: &Draft| d.weapon.attack, |d: &mut Draft, value| d.weapon.attack = value)}
                            {select!(draft, "Damage uses", Ability, |d: &Draft| d.weapon.damage, |d: &mut Draft, value| d.weapon.damage = value)}
                            {select!(draft, "Damage scaling", Scaling, |d: &Draft| d.weapon.scaling[d.weapon.default_use as usize], |d: &mut Draft, value| d.weapon.scaling[d.weapon.default_use as usize] = value)}
                        </div>
                        <p class="subtle">"Scaling applies to the selected default use."</p>
                    </details>
                    <details class="attack-editor-section">
                        <summary>{icons::chevron_right("disclosure-chevron")}<span>"Other bonuses"</span><small>{other_summary}</small></summary>
                        <div class="attack-grid">
                            {number!(draft, "Other attack", weapon.other_attack)}
                            {number!(draft, "Other damage", weapon.other_damage)}
                            {check!(draft, "Exclude Deadly Aim damage", weapon.deadly_aim_excluded)}
                            {check!(draft, "Exclude Power Attack damage", weapon.power_damage_excluded)}
                        </div>
                        <ExtraFields />
                        <p class="subtle">"For Manyshot, mark precision damage once per roll."</p>
                    </details>
                    <div hidden=move || !existing()>
                        <button type="button" class="btn" hidden=move || confirming.get() on:click=move |_| {
                            focus_after_render("attack-confirm-remove-weapon".into());
                            confirming.set(true);
                        }>
                            "Remove weapon"
                        </button>
                        <div hidden=move || !confirming.get()>
                            <p>"Assigned rolls will show a gap until you choose a replacement."</p>
                            <button type="button" class="btn" id="attack-confirm-remove-weapon" on:click=move |_| {
                                if let Some(id) = draft.with_untracked(|d| d.id) {
                                    sheet.update(|s| s.weapons.retain(|(key, _)| *key != id));
                                    page.opener.set_value(None);
                                    close("Weapon removed. Choose replacements for any gaps.".into());
                                }
                            }>"Remove and leave gaps"</button>
                        </div>
                    </div>
                </div>
                <div class="attack-dialog-foot attack-actions">
                    <button type="button" class="btn" on:click=move |_| cancel()>"Cancel"</button>
                    <button type="submit" class="btn btn-primary"
                        disabled=move || draft.with(|d| d.weapon.name.trim().is_empty() || d.weapon.base.trim().is_empty())>
                        {move || if existing() { "Save changes" } else { "Save weapon" }}
                    </button>
                </div>
            </form>
        </dialog>
    }
}

#[component]
fn ExtraFields() -> impl IntoView {
    let draft = expect_context::<Page>().draft;
    view! {
        <For each=move || draft.with(|d| d.weapon.extra.iter().map(|e| e.id).collect::<Vec<_>>())
            key=|id| *id children=move |id| {
                let extra = move || {
                    draft.with(|d| {
                        d.weapon
                            .extra
                            .iter()
                            .find(|e| e.id == id)
                            .cloned()
                            .unwrap_or_default()
                    })
                };
                let index = move || {
                    draft.with(|d| {
                        d.weapon
                            .extra
                            .iter()
                            .position(|e| e.id == id)
                            .map(|i| i + 1)
                    })
                };
                view! {
                    <fieldset class="attack-extra">
                        <legend>{move || index().map_or_else(|| "Extra damage".into(), |i| format!("Extra damage {i}"))}</legend>
                        <div class="attack-grid">
                            <Text label="Extra damage" placeholder="1d6 fire or 2 on first hit"
                                value=Signal::derive(move || extra().expression)
                                set=write(draft, move |d, value| if let Some(extra) = d.weapon.extra.iter_mut().find(|e| e.id == id) {
                                    extra.expression = value;
                                }) />
                            <TimingField value=Signal::derive(move || extra().timing)
                                set=write(draft, move |d, value| if let Some(extra) = d.weapon.extra.iter_mut().find(|e| e.id == id) {
                                    extra.timing = value;
                                }) />
                        </div>
                        <button type="button" class="btn"
                            id=format!("attack-extra-remove-{id}")
                            aria-label=move || {
                                index().map_or_else(
                                    || "Remove extra damage".into(),
                                    |i| format!("Remove extra damage {i}"),
                                )
                            }
                            on:click=move |_| {
                                let target = draft.with_untracked(|d| {
                                    let list = &d.weapon.extra;
                                    let pos = list.iter().position(|e| e.id == id);
                                    pos.and_then(|pos| {
                                        list.get(pos + 1)
                                            .or_else(|| pos.checked_sub(1).and_then(|p| list.get(p)))
                                            .map(|e| format!("attack-extra-remove-{}", e.id))
                                    })
                                    .unwrap_or_else(|| "attack-add-extra-damage".into())
                                });
                                focus_after_render(target);
                                draft.update(|d| d.weapon.extra.retain(|e| e.id != id));
                            }>"Remove extra damage"</button>
                    </fieldset>
                }
            } />
        <button type="button" class="btn" id="attack-add-extra-damage"
            on:click=move |_| draft.update(|d| {
                let id = d.next_extra_id;
                d.next_extra_id += 1;
                d.weapon.extra.push(ExtraDamage { id, ..ExtraDamage::default() });
            })>
            "Add extra damage"
        </button>
    }
}

#[component]
pub(super) fn TimingField(value: Signal<Timing>, set: Callback<Timing>) -> impl IntoView {
    const LABELS: &[&str] = &[
        Timing::Hit.label(),
        Timing::Roll.label(),
        Timing::Conditional.label(),
    ];
    view! {
        <Select label="When it applies" choices=LABELS
            value=Signal::derive(move || value.get() as usize)
            set=Callback::new(move |index| {
                if let Some(timing) = Timing::ALL.get(index) { set.run(*timing); }
            }) />
    }
}
