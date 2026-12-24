use super::*;

#[derive(Clone, Copy, Default, PartialEq)]
enum Assignment {
    #[default]
    Keep,
    Primary,
    Off,
}

impl Assignment {
    fn fill(hand: Option<Hand>) -> Self {
        match hand {
            Some(Hand::Primary) => Self::Primary,
            Some(Hand::Off) => Self::Off,
            None => Self::Keep,
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct Draft {
    open: bool,
    id: Option<WeaponId>,
    weapon: Weapon,
    assignment: Assignment,
    from_off_hand: bool,
    next_extra_id: u32,
    /// The weapon and its assignment as the form opened, to tell whether there is input to lose.
    start: (Weapon, Assignment),
    /// Whether the form is shown again after Back put it away.
    resumed: bool,
}

impl Draft {
    pub(super) fn open(
        profile: Option<(WeaponId, Weapon)>,
        from_off_hand: bool,
        empty_hand: Option<Hand>,
    ) -> Self {
        let (id, mut weapon) = profile.map_or_else(
            || (None, Weapon::default()),
            |(id, weapon)| (Some(id), weapon),
        );
        for (index, item) in weapon.extra.iter_mut().enumerate() {
            item.id = index as u32 + 1;
        }
        let next_extra_id = weapon.extra.len() as u32 + 1;
        let assignment = Assignment::fill(empty_hand);
        Self {
            open: true,
            id,
            start: (weapon.clone(), assignment),
            weapon,
            from_off_hand,
            assignment,
            next_extra_id,
            resumed: false,
        }
    }

    fn is_changed(&self) -> bool {
        self.weapon != self.start.0 || self.assignment != self.start.1
    }

    /// Closes the form without a save. Input stays for [`Self::resume`]; returns whether there is
    /// any.
    fn put_away(&mut self) -> bool {
        self.open = false;
        let kept = self.is_changed();
        if !kept {
            *self = Self::default();
        }
        kept
    }

    /// Whether the form is put away with input. `exists` tells whether the worksheet still has the
    /// weapon that it edits.
    pub(super) fn is_kept(&self, exists: impl Fn(WeaponId) -> bool) -> bool {
        !self.open && self.is_changed() && self.id.is_none_or(exists)
    }

    pub(super) fn resume(&mut self) {
        self.open = true;
        self.resumed = true;
    }
}

/// Takes the focus from the field that has it. A number field reports its value when it loses the
/// focus, and a closing dialog takes the focus: the value has to arrive before the draft is reset,
/// or it starts a new draft that the next button shows as unsaved input.
fn leave_field() {
    if let Some(field) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.active_element())
        .and_then(|field| field.dyn_into::<web_sys::HtmlElement>().ok())
    {
        let _ = field.blur();
    }
}

#[component]
pub(super) fn WeaponEditor() -> impl IntoView {
    let page = expect_context::<Page>();
    let sheet = page.session.sheet;
    let draft = page.draft;
    let dialog = NodeRef::<leptos::html::Dialog>::new();
    let focus_field = move |selector| {
        if let Some(element) = dialog
            .get_untracked()
            .and_then(|element| element.query_selector(selector).ok().flatten())
            .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
        {
            let _ = element.focus();
        }
    };
    let confirming = RwSignal::new(false);
    let submitted = RwSignal::new(false);
    let name_error = Signal::derive(move || {
        (submitted.get() && draft.with(|d| d.weapon.name.trim().is_empty()))
            .then_some("attack-weapon-name-error")
    });
    let damage_error = Signal::derive(move || {
        (submitted.get() && draft.with(|d| d.weapon.base.trim().is_empty()))
            .then_some("attack-weapon-damage-error")
    });

    let damage_hint = Signal::derive(move || {
        draft
            .with(|d| d.weapon.unusual_base())
            .then_some("attack-weapon-damage-hint")
    });
    let crit_hint = Signal::derive(move || {
        draft
            .with(|d| d.weapon.unusual_crit())
            .then_some("attack-weapon-crit-hint")
    });
    let close = move |message: String| {
        leave_field();
        page.status.set(message);
        draft.set(Draft::default());
    };
    let cancel = move || close("Weapon edit discarded.".into());
    // Back, and the close request of a phone.
    let put_away = move || {
        if !draft.with_untracked(|draft| draft.open) {
            return;
        }
        leave_field();
        if draft.try_update(Draft::put_away) == Some(true) {
            page.status
                .set("Weapon not saved. Choose Continue editing to go on.".into());
        } else {
            cancel();
        }
    };
    let entries = DialogEntries::of_tool(&[]);
    entries.watch(move |_| put_away(), move || page.resume());

    crate::views::util::effect(move || {
        let open = draft.with(|draft| draft.open);
        if let Some(dialog) = dialog.get() {
            if open && !dialog.open() {
                confirming.set(false);
                submitted.set(false);
                if dialog.show_modal().is_ok() {
                    entries.set(1);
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
                    focus_field("input[autofocus]");
                }
            } else if !open && dialog.open() {
                dialog.close();
                entries.set(0);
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

    let save = move |event: leptos::ev::SubmitEvent| {
        event.prevent_default();
        let mut transaction = draft.get_untracked();
        transaction.weapon.name = transaction.weapon.name.trim().into();
        transaction.weapon.base = transaction.weapon.base.trim().into();
        transaction.weapon.crit = transaction.weapon.crit.trim().into();
        if transaction.weapon.name.is_empty() || transaction.weapon.base.is_empty() {
            submitted.set(true);
            focus_field(if transaction.weapon.name.is_empty() {
                "input[autofocus]"
            } else {
                "input[required]:not([autofocus])"
            });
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
                    // A natural attack needs no hand.
                    _ if s.weapon(id).is_some_and(|weapon| weapon.natural.is_some()) => {}
                    Assignment::Primary => s.who.primary = Some(id),
                    Assignment::Off if s.twf() => s.who.off = Some(id),
                    Assignment::Off => {}
                }
            }
        });
        close(message);
    };
    let existing = move || draft.with(|d| d.id.is_some());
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
    let traits_summary = move || {
        draft.with(|d| {
            let weapon = &d.weapon;
            let handling = if weapon.unarmed {
                Handling::Light
            } else {
                weapon.handling
            };
            let mut traits = vec![handling.label()];
            for (on, label) in [
                (
                    weapon.throwable && weapon.family != Family::Thrown,
                    "Designed to throw",
                ),
                (weapon.monk && weapon.family != Family::Monk, "Monk weapon"),
                (weapon.unarmed, "Unarmed strike"),
                (weapon.shield, "Shield bash"),
                (weapon.natural_power, "1½ STR natural attack"),
                (weapon.natural.is_some(), "Natural attack"),
            ] {
                if on {
                    traits.push(label);
                }
            }
            traits.join(" · ")
        })
    };
    let ability_summary = move || {
        draft.with(|d| {
            preview.with(|math| {
                let [attack, damage] = math.ability_terms();
                let choice = |ability, term: Option<&(String, i32)>| {
                    let term = term.map_or_else(
                        || "None".into(),
                        |(label, value)| format!("{label} {value:+}"),
                    );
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
                put_away();
            }
            on:keydown=move |event: web_sys::KeyboardEvent| {
                if event.key() == "Escape" {
                    event.prevent_default();
                    cancel();
                }
            }
            on:close=move |_| {
                // A browser can close the dialog on a second close request without asking.
                if dialog.get_untracked().is_some_and(|dialog| !dialog.open()) {
                    put_away();
                    entries.set(0);
                }
            }>
            <form novalidate on:submit=save>
                <div class="attack-dialog-head attack-actions attack-heading">
                    <h2 class="sub-head" id="weapon-editor-title">{move || if existing() { "Edit weapon" } else { "Add weapon" }}</h2>
                    <button type="button" class="btn" hidden=move || !existing()
                        on:click=move |_| {
                            let empty_hand = sheet.with_untracked(Worksheet::empty_hand);
                            draft.update(|d| {
                                d.id = None;
                                d.assignment = Assignment::fill(empty_hand);
                                d.weapon.name.push_str(" (copy)");
                            });
                            confirming.set(false);
                            focus_field("input[autofocus]");
                        }>"Duplicate"</button>
                </div>
                <div class="attack-dialog-body">
                    <p class="subtle" hidden=move || !existing()>{affected}</p>
                    <p class="subtle" hidden=move || !draft.with(|d| d.resumed)>"This weapon is not saved yet. Save it or cancel before you open another."</p>
                    {text_field!(draft, "Weapon name", weapon.name, required=true, autofocus=true, error=name_error)}
                    <small id="attack-weapon-name-error" role="alert">{move || name_error.get().map(|_| "Enter a weapon name.")}</small>
                    <div class="attack-grid">
                        {select!(draft, "Weapon type", Family, |d: &Draft| d.weapon.family, |d: &mut Draft, family| d.weapon.set_family(family))}
                        <div>
                            {text_field!(draft, "Base damage", weapon.base, required=true, placeholder="1d6", error=damage_error, hint=damage_hint)}
                            <small id="attack-weapon-damage-error" role="alert">{move || damage_error.get().map(|_| "Enter base damage.")}</small>
                            <small id="attack-weapon-damage-hint">{move || damage_hint.get().map(|_| "Usually dice or a number, such as 1d6.")}</small>
                        </div>
                        <div>
                            {text_field!(draft, "Critical range and multiplier (optional)", weapon.crit, placeholder="19–20/×2", hint=crit_hint)}
                            <small id="attack-weapon-crit-hint">{move || crit_hint.get().map(|_| "Usually a range and a multiplier, such as 19–20/×2.")}</small>
                        </div>
                        {number!(draft, "Enhancement", weapon.enhancement, 0, 99)}
                        <div class="attack-field attack-default-use">
                            <span aria-hidden="true">"Default use"</span>
                            <UsePicker label=Signal::derive(|| "Default use".into()) name="attack-default-use".into()
                                choices=Memo::new(move |_| draft.with(|d| {
                                    d.weapon.uses().iter().map(|&use_| (use_, d.weapon.improvised(use_))).collect()
                                }))
                                value=read(draft, |d| d.weapon.default_use)
                                set=write(draft, |d, use_| d.weapon.default_use = use_) />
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
                        <select prop:value=move || draft.with(|d| match d.assignment {
                            Assignment::Keep => "",
                            Assignment::Primary => "primary",
                            Assignment::Off => "off",
                        }) on:change=move |ev| draft.update(|d| {
                            d.assignment = match event_target_value(&ev).as_str() {
                                "primary" => Assignment::Primary, "off" => Assignment::Off, _ => Assignment::Keep,
                            };
                        })>
                            <option value="">"Keep current assignments"</option>
                            <option value="primary">"Primary weapon"</option>
                            <option value="off" hidden=move || !sheet.with(Worksheet::twf)
                                disabled=move || !sheet.with(Worksheet::twf)>"Off hand"</option>
                        </select>
                    </label>
                    <div class="attack-preview">
                        <span>"Primary roll preview"</span>
                        <small hidden=move || !draft.with(|d| d.from_off_hand)>
                            "This edit opened from the off hand."
                        </small>
                        <output aria-label="Weapon preview">{move || preview.with(math_summary)}</output>
                        {move || preview.with(|math| math.notes.iter().map(|note| view! { <small>{*note}</small> }).collect_view())}
                    </div>
                    <details class="attack-editor-section">
                        <summary>{icons::chevron_right("disclosure-chevron")}<span>"Weapon traits"</span><small>{traits_summary}</small></summary>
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
                            <Check label="Natural attack" value=read(draft, |d| d.weapon.natural.is_some())
                                set=write(draft, |d, on: bool| d.weapon.natural = on.then(Natural::default)) />
                        </div>
                        <div class="attack-grid" hidden=move || draft.with(|d| d.weapon.natural.is_none())>
                            <Check label="Secondary" value=read(draft, |d| natural(d).secondary)
                                set=write(draft, |d, on| set_natural(d, |n| n.secondary = on)) />
                            <Number label="Attacks" min=1 max=9 value=read(draft, |d| natural(d).attacks.into())
                                set=write(draft, |d, count: i32| set_natural(d, |n| n.attacks = count as u8)) />
                            <Number label="Attacks with a weapon in hand" min=0 max=9
                                value=read(draft, |d| natural(d).with_weapon.into())
                                set=write(draft, |d, count: i32| set_natural(d, |n| n.with_weapon = count as u8)) />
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
                    <button type="submit" class="btn btn-primary">
                        {move || if existing() { "Save changes" } else { "Save weapon" }}
                    </button>
                </div>
            </form>
        </dialog>
    }
}

fn natural(draft: &Draft) -> Natural {
    draft.weapon.natural.unwrap_or_default()
}

fn set_natural(draft: &mut Draft, set: impl FnOnce(&mut Natural)) {
    if let Some(natural) = &mut draft.weapon.natural {
        set(natural);
    }
}

#[component]
fn ExtraFields() -> impl IntoView {
    let draft = expect_context::<Page>().draft;
    view! {
        <KeyedRows ids=read(draft, |d| d.weapon.extra.iter().map(|e| e.id).collect())
            row=Callback::new(move |id| {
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
                }.into_fresh()
            }) />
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn back_keeps_a_changed_weapon_form_and_drops_an_unchanged_one() {
        let mut draft = Draft::open(None, false, Some(Hand::Primary));
        assert!(!draft.put_away());
        assert!(!draft.is_kept(|_| true));

        let mut draft = Draft::open(None, false, Some(Hand::Primary));
        draft.weapon.name = "Longsword".into();
        assert!(draft.put_away());
        assert!(draft.is_kept(|_| false));
        draft.resume();
        assert!(draft.open && draft.weapon.name == "Longsword");
        assert!(!draft.is_kept(|_| true));

        // The edit of a weapon that is gone has nowhere to go.
        let mut draft = Draft::open(Some((WeaponId(3), Weapon::default())), false, None);
        draft.weapon.enhancement = 1;
        assert!(draft.put_away());
        assert!(draft.is_kept(|id| id == WeaponId(3)));
        assert!(!draft.is_kept(|_| false));
    }
}
