//! The form of one weapon. Its fields are to change with the next part of #1016.

use super::rows::{Row, Switch};
use super::sheet::*;
use super::*;

/// The weapon form while it is open, and its input after Back.
#[derive(Clone, Default)]
pub(super) struct Draft {
    open: bool,
    id: Option<WeaponId>,
    weapon: Weapon,
    /// The hand that a new weapon is for.
    hand: Option<Hand>,
    /// Whether the new weapon goes into that hand.
    uses: bool,
    next_extra_id: u32,
    /// The weapon as the form opened, to tell whether there is input to lose.
    start: Weapon,
}

impl Draft {
    fn new(id: Option<WeaponId>, mut weapon: Weapon, hand: Option<Hand>) -> Self {
        for (index, item) in weapon.extra.iter_mut().enumerate() {
            item.id = index as u32 + 1;
        }
        Self {
            open: true,
            id,
            next_extra_id: weapon.extra.len() as u32 + 1,
            start: weapon.clone(),
            weapon,
            hand,
            uses: true,
        }
    }

    /// Closes the form without a save. Input stays for [`Self::resume`].
    pub(super) fn put_away(&mut self) {
        self.open = false;
        if self.weapon == self.start {
            *self = Self::default();
        }
    }

    /// Whether the form is put away with input. `exists` tells whether the worksheet still has the
    /// weapon that it edits.
    pub(super) fn is_kept(&self, exists: impl Fn(WeaponId) -> bool) -> bool {
        !self.open && self.weapon != self.start && self.id.is_none_or(exists)
    }

    fn name(&self) -> String {
        match self.weapon.name.trim() {
            "" => "Weapon".into(),
            name => name.into(),
        }
    }
}

impl Page {
    pub(super) fn add_weapon(self, hand: Option<Hand>, opener: Option<web_sys::HtmlElement>) {
        let weapon = Weapon {
            natural: hand.is_none().then(Natural::default),
            ..Weapon::default()
        };
        self.open_form(Draft::new(None, weapon, hand), opener);
    }

    pub(super) fn edit_weapon(self, id: WeaponId, opener: Option<web_sys::HtmlElement>) {
        let weapon = (self.session.sheet).with_untracked(|s| s.weapon(id).cloned());
        if let Some(weapon) = weapon {
            self.open_form(Draft::new(Some(id), weapon, None), opener);
        }
    }

    fn open_form(self, draft: Draft, opener: Option<web_sys::HtmlElement>) {
        if untrack(|| self.session.can_edit()) && !self.resume(opener.clone()) {
            self.draft.set(draft);
            self.sheets.open(Sheet::WeaponForm, opener);
        }
    }

    /// The name of the weapon in the form that Back put away with input.
    pub(super) fn kept_form(self) -> Option<String> {
        self.draft.with(|draft| {
            let exists = |id| self.session.sheet.with(|s| s.weapon(id).is_some());
            draft.is_kept(exists).then(|| draft.name())
        })
    }

    /// Shows the form that Back put away. Returns false when there is none.
    pub(super) fn resume(self, opener: Option<web_sys::HtmlElement>) -> bool {
        let kept = untrack(|| self.kept_form().is_some());
        if kept {
            self.draft.update(|draft| draft.open = true);
            self.sheets.open(Sheet::WeaponForm, opener);
        }
        kept
    }
}

pub(super) fn weapon_form(page: Page) -> AnyView {
    let sheet = page.session.sheet;
    let draft = page.draft;
    let form = NodeRef::<leptos::html::Form>::new();
    let focus_field = move |selector| {
        if let Some(element) = form
            .get_untracked()
            .and_then(|element| element.query_selector(selector).ok().flatten())
            .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
        {
            let _ = element.focus();
        }
    };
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
    let save = move |event: leptos::ev::SubmitEvent| {
        event.prevent_default();
        let Draft {
            id,
            mut weapon,
            hand,
            uses,
            ..
        } = draft.get_untracked();
        for text in [&mut weapon.name, &mut weapon.base, &mut weapon.crit] {
            *text = text.trim().into();
        }
        if weapon.name.is_empty() || weapon.base.is_empty() {
            submitted.set(true);
            focus_field(if weapon.name.is_empty() {
                "input[autofocus]"
            } else {
                "input[required]:not([autofocus])"
            });
            return;
        }
        weapon
            .extra
            .retain(|entry| !entry.expression.trim().is_empty());
        let natural = weapon.natural.is_some();
        sheet.update(|s| {
            let saved = s.save_weapon(id, weapon);
            if id.is_none() && !natural && uses {
                match hand {
                    Some(Hand::Primary) => s.who.primary = Some(saved),
                    Some(Hand::Off) => s.who.off = Some(saved),
                    None => {}
                }
            }
            s.settle();
        });
        page.settle_values();
        page.close(Close::Done);
    };
    let existing = move || draft.with(|d| d.id.is_some());
    let opens_natural = draft.with_untracked(|d| d.id.is_none() && d.weapon.natural.is_some());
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
        let count = draft.with(|d| d.id).map_or(0, |id| {
            page.sequence
                .with(|s| s.rows.iter().filter(|row| row.weapon == Some(id)).count())
        });
        match count {
            0 => String::new(),
            1 => "Used in 1 roll.".into(),
            _ => format!("Used in {count} rolls."),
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

    let title = move || match draft.with(|d| (d.id.is_some(), d.weapon.natural.is_some())) {
        (true, _) => "Edit weapon",
        (false, true) => "Add natural attack",
        (false, false) => "Add weapon",
    };
    let result = view! {
        <output aria-label="Weapon preview">{move || preview.with(|math| {
            draft.with(|d| !d.weapon.base.trim().is_empty()).then(|| math_summary(math))
        })}</output>
    };
    let body = view! {
                    <p class="subtle" hidden=move || !existing()>{affected}</p>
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
                    <div class="tool-rows" hidden=move || draft.with(|d| d.id.is_some() || d.hand.is_none() || d.weapon.natural.is_some())>
                        <Switch name="Use it now" value=read(draft, |d| d.uses) set=write(draft, |d, on| d.uses = on) />
                    </div>
                    {move || preview.with(|math| math.notes.iter().map(|note| view! { <p class="subtle">{*note}</p> }).collect_view())}
                    <details class="attack-editor-section" open=opens_natural>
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
                    <div class="tool-rows" hidden=move || !existing()>
                        <Row name="Duplicate" acts=true press=Callback::new(move |_| {
                            draft.update(|d| {
                                d.id = None;
                                d.weapon.name.push_str(" (copy)");
                            });
                            focus_field("input[autofocus]");
                        }) />
                        <Row name="Remove weapon" acts=true press=Callback::new(move |_| {
                            let Some((id, name)) = draft.with_untracked(|d| d.id.map(|id| (id, d.start.name.clone()))) else {
                                return;
                            };
                            page.close(Close::Done);
                            page.session.act(&format!("{name} removed."), |all| {
                                all.current.weapons.retain(|(key, _)| *key != id);
                            });
                        }) />
                    </div>
    };
    view! {
        <form novalidate class="tool-sheet-form" node_ref=form on:submit=save>
            {frame(title, result, body, cancel_or(page, "Save"))}
        </form>
    }
    .into_any()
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
                                set=write_for(draft, id, |d, value, id| if let Some(extra) = d.weapon.extra.iter_mut().find(|e| e.id == id) {
                                    extra.expression = value;
                                }) />
                            <TimingField value=Signal::derive(move || extra().timing)
                                set=write_for(draft, id, |d, value, id| if let Some(extra) = d.weapon.extra.iter_mut().find(|e| e.id == id) {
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
        let new = || Draft::new(None, Weapon::default(), Some(Hand::Primary));
        let mut draft = new();
        draft.put_away();
        assert!(!draft.is_kept(|_| true));

        let mut draft = new();
        draft.weapon.name = "Longsword".into();
        assert!(!draft.is_kept(|_| true));
        draft.put_away();
        assert!(draft.is_kept(|_| false));
        assert_eq!(draft.name(), "Longsword");

        // The edit of a weapon that is gone has nowhere to go.
        let mut draft = Draft::new(Some(WeaponId(3)), Weapon::default(), None);
        draft.weapon.enhancement = 1;
        draft.put_away();
        assert!(draft.is_kept(|id| id == WeaponId(3)));
        assert!(!draft.is_kept(|_| false));
    }
}
