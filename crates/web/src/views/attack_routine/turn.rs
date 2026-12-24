//! The options of the turn, what lasts longer, and the sheets of both.

use super::rows::*;
use super::sheet::*;
use super::*;
use crate::attack_routine::signed;

const TURN: &str = "attack-turn";

#[component]
pub(super) fn Turn() -> impl IntoView {
    let page = expect_context::<Page>();
    let sheet = page.session.sheet;
    let sequence = page.sequence;
    let is = move |test: fn(&Worksheet) -> bool| Memo::new(move |_| sheet.with(test));
    let full = is(|s| s.routine.full());
    let has_haste = is(|s| s.combat.haste);
    let feat_row = move |feat: Feat| {
        let shown = Memo::new(move |_| {
            sheet.with(|s| {
                s.who.has.feat(feat) && sequence.with(|all| s.blocked(feat, all).is_none())
            })
        });
        view! {
            <div hidden=move || !shown.get()>
                <Switch name=feat.label() note=read(sheet, move |s| s.effect(feat))
                    value=read(sheet, move |s| s.combat.feat(feat)) set=write(sheet, move |s, on| s.combat.set_feat(feat, on)) />
            </div>
        }
        .into_any()
    };
    // What the character has and the turn cannot use, with the reason.
    let blocked = Memo::new(move |_| {
        sheet.with(|s| {
            let mut list: Vec<(String, &'static str)> = Vec::new();
            let mut add =
                |name: String, reason| match list.iter_mut().find(|(_, other)| *other == reason) {
                    Some((names, _)) => {
                        names.push_str(", ");
                        names.push_str(&name);
                    }
                    None => list.push((name, reason)),
                };
            if s.combat.haste {
                add("Extra attack".into(), "Does not add to haste");
            } else if !s.routine.full() {
                add("Extra attack".into(), "Needs a full attack");
            }
            for &feat in Feat::ALL {
                if s.who.has.feat(feat)
                    && let Some(reason) = sequence.with(|all| s.blocked(feat, all))
                {
                    let on = if s.combat.feat(feat) { " (on)" } else { "" };
                    add(format!("{}{on}", feat.label()), reason);
                }
            }
            list
        })
    });
    view! {
        <section aria-labelledby=TURN hidden=move || sheet.with(|s| s.weapons.is_empty())>
            <div class="tool-rows-head">
                <h2 id=TURN tabindex="-1">"This turn"</h2>
                <output aria-label="Dodge AC bonus">{move || sequence.with(|s| (s.dodge != 0).then(|| format!("{} dodge AC", signed(s.dodge))))}</output>
                <button type="button" class="text-btn" hidden=move || !sheet.with(Worksheet::has_turn)
                    on:click=move |_| {
                        // The button goes away with its own press.
                        page.focus_in_place(TURN);
                        page.session.act("Turn cleared.", |all| all.current.clear_turn());
                    }>"Clear turn"</button>
            </div>
            <div class="tool-rows">
                <Row name="Routine" value=read(sheet, |s| s.routine.label().to_string())
                    press=Callback::new(move |opener| page.sheets.open(Sheet::Routine, opener)) />
                <div hidden=move || !sheet.with(Worksheet::has_ki)>
                    <Switch name="Ki attack" note=read(sheet, Worksheet::ki_effect)
                        value=read(sheet, |s| s.combat.ki) set=write(sheet, |s, on| s.combat.ki = on) />
                </div>
                <div hidden=move || sheet.with(|s| s.routine != Routine::SpellCombat)>
                    <Row name="Spellstrike" value=read(sheet, |s| s.combat.spellstrike.label().to_string())
                        note=read(sheet, |s| if s.grip() == Grip::One { String::new() } else { "Needs a free hand".into() })
                        press=Callback::new(move |opener| page.sheets.open(Sheet::Spellstrike, opener)) />
                    <Step name="Defensive casting penalty" min=0 has_sign=false value=read(sheet, |s| s.combat.casting_penalty)
                        set=write(sheet, |s, n| s.combat.casting_penalty = n) />
                </div>
                <div hidden=move || !sheet.with(|s| s.has_naturals() && s.routine != Routine::Natural && s.allows_naturals())>
                    <Switch name="Natural attacks too"
                        note=read(sheet, |s| if s.who.multiattack { "−2 to hit, half Strength" } else { "−5 to hit, half Strength" }.to_string())
                        value=read(sheet, |s| s.combat.natural) set=write(sheet, |s, on| s.combat.natural = on) />
                </div>
                {[Feat::Power, Feat::Aim, Feat::Rapid, Feat::Many].map(feat_row).collect_view()}
                <div hidden=move || sheet.with(|s| s.who.has.seen)>
                    <Row name="Feats and ways to attack" calls=true
                        press=Callback::new(move |opener| page.sheets.open(Sheet::Character, opener)) />
                </div>
                <Switch name="Haste" note=Signal::derive(move || if full.get() { "+1 to hit, one more roll" } else { "+1 to hit" }.to_string())
                    value=has_haste set=write(sheet, |s, on| s.combat.haste = on) />
                <div hidden=move || has_haste.get() || !full.get()>
                    <Switch name="Extra attack" value=read(sheet, |s| s.combat.extra) set=write(sheet, |s, on| s.combat.extra = on) />
                </div>
                <Step name="Other to hit" value=read(sheet, |s| s.combat.attack) set=write(sheet, |s, n| s.combat.attack = n) />
                <Step name="Other damage" value=read(sheet, |s| s.combat.damage) set=write(sheet, |s, n| s.combat.damage = n) />
                {roll::change_rows(page, |_, scope| !matches!(scope, Scope::Roll(..)))}
                {feat_row(Feat::Expertise)}
                <Switch name="Fight defensively"
                    note=read(sheet, |s| format!("−4 to hit, {} AC", if s.who.acrobatics { "+3" } else { "+2" }))
                    value=read(sheet, |s| s.combat.defensive) set=write(sheet, |s, on| s.combat.defensive = on) />
                <Row name="Add a change" press=Callback::new(move |opener| page.add_change(None, opener)) />
                {move || blocked.get().into_iter().map(|(names, reason)| view! {
                    <div class="tool-row tool-row-off"><span class="tool-row-name">{names}<small>{reason}</small></span></div>
                }).collect_view()}
            </div>
        </section>
    }
}

/// The word of a natural attack: `Primary, 2 attacks`.
fn natural_line(natural: Natural) -> String {
    let kind = if natural.secondary {
        "Secondary"
    } else {
        "Primary"
    };
    match natural.attacks {
        1 => kind.into(),
        count => format!("{kind}, {count} attacks"),
    }
}

#[component]
pub(super) fn Setup() -> impl IntoView {
    let page = expect_context::<Page>();
    let sheet = page.session.sheet;
    let empty = Memo::new(move |_| sheet.with(|s| s.weapons.is_empty()));
    let held = move |hand: Hand| {
        Signal::derive(move || {
            page.weapon_name(sheet.with(|s| {
                if hand == Hand::Off {
                    s.who.off
                } else {
                    s.who.primary
                }
            }))
        })
    };
    let missing = move |hand: Hand| {
        Signal::derive(move || {
            sheet.with(|s| {
                let id = if hand == Hand::Off {
                    s.who.off
                } else {
                    s.who.primary
                };
                id.and_then(|id| s.weapon(id)).is_none()
            })
        })
    };
    let pair = Memo::new(move |_| sheet.with(|s| s.grip() == Grip::Pair));
    let hands = Memo::new(move |_| sheet.with(|s| s.routine != Routine::Natural));
    let grips = Memo::new(move |_| {
        // A bow has one grip.
        sheet.with(|s| {
            !(s.who.primary.and_then(|id| s.weapon(id)))
                .is_some_and(|w| w.default_use == Use::Projectile)
                || s.grip() == Grip::Pair
        })
    });
    let naturals = Signal::derive(move || {
        sheet.with(|s| {
            if s.has_naturals() {
                s.naturals().map(|(id, _)| id.0).collect()
            } else {
                Vec::new()
            }
        })
    });
    let natural_row = move |id: u32| {
        let id = WeaponId(id);
        view! {
            <Row name=Signal::derive(move || page.weapon_name(Some(id)))
                value=read(sheet, move |s| s.weapon(id).and_then(|w| w.natural).map(natural_line).unwrap_or_default())
                press=Callback::new(move |opener| page.edit_weapon(id, opener)) />
        }
        .into_any()
    };
    view! {
        <section aria-labelledby="attack-setup">
            <div class="tool-rows-head"><h2 id="attack-setup">"Setup"</h2></div>
            {move || empty.get().then(|| view! {
                <button type="button" class="btn btn-primary attack-add" id="attack-add-weapon"
                    on:click=move |_| page.add_weapon(Some(Hand::Primary), None)>"Add weapon"</button>
            })}
            <div class="tool-rows" hidden=empty>
                <div hidden=move || !hands.get()>
                    <Row name=Signal::derive(move || if pair.get() { "Primary weapon" } else { "Weapon" }.to_string())
                        value=held(Hand::Primary) calls=missing(Hand::Primary)
                        press=Callback::new(move |opener| page.sheets.open(Sheet::Weapons(Hand::Primary), opener)) />
                    <div hidden=move || !grips.get()>
                        <Row name="Grip" value=read(sheet, |s| s.grip().label().to_string())
                            note=read(sheet, |s| s.grip_note().unwrap_or_default().to_string())
                            press=Callback::new(move |opener| page.sheets.open(Sheet::Grip, opener)) />
                    </div>
                    <div hidden=move || !pair.get()>
                        <Row name="Off hand" value=held(Hand::Off) calls=missing(Hand::Off)
                            press=Callback::new(move |opener| page.sheets.open(Sheet::Weapons(Hand::Off), opener)) />
                        <Row name="Swap hands" acts=true
                            press=Callback::new(move |_| sheet.update(|s| std::mem::swap(&mut s.who.primary, &mut s.who.off))) />
                    </div>
                </div>
                <KeyedRows ids=naturals row=Callback::new(natural_row) />
                <div hidden=move || !sheet.with(Worksheet::has_naturals)>
                    <Row name="Add natural attack" acts=true press=Callback::new(move |opener| page.add_weapon(None, opener)) />
                </div>
                <Row name="Character" note=read(sheet, values_line)
                    press=Callback::new(move |opener| page.sheets.open(Sheet::Character, opener)) />
                <Row name="Named attack, copy, reset"
                    press=Callback::new(move |opener| page.sheets.open(Sheet::More, opener)) />
            </div>
            {move || page.shows_values().then(|| character::values(page))}
            {move || empty.get().then(|| view! {
                <div class="tool-rows">
                    <Row name="Feats and ways to attack" note=read(sheet, |s| if s.who.has.seen { values_line(s) } else { String::new() })
                        press=Callback::new(move |opener| page.sheets.open(Sheet::Character, opener)) />
                </div>
                <p class="tool-note">"Weapons and characters are saved on this device. A reload clears the turn."</p>
            })}
        </section>
    }
}

pub(super) fn routine_sheet(page: Page) -> AnyView {
    let sheet = page.session.sheet;
    let rows = sheet.with_untracked(Worksheet::routines).into_iter().map(|routine| view! {
        <Pick group="routine" name=routine.label() checked=read(sheet, move |s| s.routine == routine)
            pick=write(sheet, move |s, ()| s.choose_routine(routine)) />
    });
    let body = view! { <div class="tool-rows">{rows.collect_view()}</div> };
    frame("Routine", page.short_result(), body, done(page))
}

pub(super) fn spellstrike_sheet(page: Page) -> AnyView {
    let sheet = page.session.sheet;
    let rows = Spellstrike::ALL.iter().map(|&choice| view! {
        <Pick group="spellstrike" name=choice.label() checked=read(sheet, move |s| s.combat.spellstrike == choice)
            pick=write(sheet, move |s, ()| s.combat.spellstrike = choice) />
    });
    let body = view! { <div class="tool-rows">{rows.collect_view()}</div> };
    frame("Spellstrike", page.short_result(), body, done(page))
}

pub(super) fn grip_sheet(page: Page) -> AnyView {
    let sheet = page.session.sheet;
    let rows = Grip::ALL.iter().map(|&grip| {
        view! {
            <Pick group="grip" name=grip.label() checked=read(sheet, move |s| s.grip() == grip)
                pick=write(sheet, move |s, ()| s.set_grip(grip)) />
        }
    });
    let body = view! { <div class="tool-rows">{rows.collect_view()}</div> };
    frame("Grip", page.short_result(), body, done(page))
}

/// The weapons for one hand. A tap uses one, and Edit opens its form.
pub(super) fn weapons_sheet(page: Page, hand: Hand) -> AnyView {
    let sheet = page.session.sheet;
    let held = move |s: &Worksheet| {
        if hand == Hand::Off {
            s.who.off
        } else {
            s.who.primary
        }
    };
    let ids = Signal::derive(move || {
        sheet.with(|s| {
            let list = s
                .weapons
                .iter()
                .filter(|(_, weapon)| weapon.natural.is_none());
            list.map(|(id, _)| id.0).collect::<Vec<_>>()
        })
    });
    let row = move |id: u32| {
        let id = WeaponId(id);
        view! {
            <Pick group="held-weapon" name=Signal::derive(move || page.weapon_name(Some(id)))
                note=read(sheet, move |s| s.weapon(id).map(weapon_line).unwrap_or_default())
                checked=read(sheet, move |s| held(s) == Some(id))
                pick=write(sheet, move |s, ()| {
                    if hand == Hand::Off { s.who.off = Some(id) } else { s.who.primary = Some(id) }
                })
                edit=Callback::new(move |opener| page.edit_weapon(id, opener)) />
        }
        .into_any()
    };
    let title = move || match hand {
        Hand::Off => "Off hand",
        Hand::Primary if sheet.with(|s| s.grip() == Grip::Pair) => "Primary weapon",
        Hand::Primary => "Weapon",
    };
    let body = view! {
        <div class="tool-rows">
            <KeyedRows ids=ids row=Callback::new(row) />
            <Row name="Add weapon" acts=true press=Callback::new(move |opener| page.add_weapon(Some(hand), opener)) />
        </div>
    };
    frame(title, page.short_result(), body, done(page))
}

pub(super) fn more_sheet(page: Page) -> AnyView {
    let sheet = page.session.sheet;
    // The text that could not be copied, to copy by hand.
    let text = RwSignal::new(None::<String>);
    let copied = RwSignal::new("");
    let copy = move |_| {
        let summary = page.sequence.with_untracked(Sequence::copy_text);
        leptos::task::spawn_local(async move {
            if crate::js::copy_text(&summary).await.is_ok() {
                copied.try_set("Copied");
            } else {
                text.try_set(Some(summary));
            }
        });
    };
    let body = view! {
        <div class="tool-rows">
            <Row name="Add a named attack" press=Callback::new(move |opener| page.open_named(None, opener)) />
            <Row name="Copy routine" acts=true value=Signal::derive(move || copied.get().to_string()) press=Callback::new(copy) />
            <Row name="Undo all roll changes" acts=true press=Callback::new(move |_| {
                if sheet.with_untracked(|s| s.roles().has_overrides()) {
                    page.session.act("Roll changes undone.", |all| all.current.roles_mut().restore_all());
                    page.close_sheets(0, Close::Done);
                }
            }) />
            <Row name="Reset everything" acts=true press=Callback::new(move |opener| page.sheets.open(Sheet::Reset, opener)) />
        </div>
        <span class="sr-only" role="status">{move || copied.get()}</span>
        {move || text.get().map(|text| view! {
            <pre class="attack-copy" aria-label="Routine to copy" tabindex="0">{text}</pre>
        })}
    };
    frame("Named attack, copy, reset", (), body, done(page))
}

pub(super) fn reset_sheet(page: Page) -> AnyView {
    let foot = view! {
        <button type="button" class="btn" on:click=move |_| page.close(Close::Done)>"Cancel"</button>
        <button type="button" class="btn btn-primary tool-sheet-end" on:click=move |_| {
            page.close_sheets(0, Close::Done);
            page.session.reset();
            page.settle_values();
            focus_after_render(TITLE.into());
        }>"Delete"</button>
    };
    frame(
        "Reset everything",
        (),
        view! {
            <p>"Delete every character and weapon on this device? You cannot undo this."</p>
        },
        foot,
    )
}
