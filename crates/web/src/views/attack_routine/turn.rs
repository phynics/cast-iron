//! The options of the turn, what lasts longer, and the sheets of both.

use super::*;
use crate::attack_routine::signed;
use crate::ui_language::use_ui_language;
use crate::views::tool::{move_ui, ui, words};

const TURN: &str = "attack-turn";

pub(super) fn turn(page: Page) -> AnyView {
    let sheet = page.session.sheet;
    let sequence = page.sequence;
    let feat_row = move |feat: Feat| {
        let shown = derive(move || {
            sheet.with(|s| {
                s.who.has.feat(feat) && sequence.with(|all| s.blocked(feat, all).is_none())
            })
        });
        let row = Row::switch(
            feat.label(),
            read_for(sheet, feat, |s, feat| s.combat.feat(feat)),
            write_for(sheet, feat, |s, on, feat| s.combat.set_feat(feat, on)),
        );
        let effect = read_for(sheet, feat, |s, feat| s.effect(feat));
        when(shown, vec![row.note(effect).view()])
    };
    let ki = Row::switch(
        ui("Ki attack", "Ki-Angriff"),
        read(sheet, |s| s.combat.ki),
        write(sheet, |s, on| s.combat.ki = on),
    );
    let spellstrike = Row::open(
        ui("Spellstrike", "Zauberschlag"),
        page.opens(spellstrike_sheet),
    )
    .value(derive({
        let language = use_ui_language();
        move || {
            sheet.with(|s| {
                language
                    .get()
                    .text(
                        s.combat.spellstrike.label(),
                        german_spellstrike(s.combat.spellstrike),
                    )
                    .to_owned()
            })
        }
    }))
    .note(read(sheet, |s| {
        let free = s.grip() == Grip::One;
        if free { "" } else { "Needs a free hand" }.to_string()
    }));
    let casting = step(
        ui("Defensive casting penalty", "Malus für defensives Zaubern"),
        read(sheet, |s| s.combat.casting_penalty),
        write(sheet, |s, n| s.combat.casting_penalty = n),
    );
    let naturals = Row::switch(
        ui("Natural attacks too", "Auch natürliche Angriffe"),
        read(sheet, |s| s.combat.natural),
        write(sheet, |s, on| s.combat.natural = on),
    );
    let haste = Row::switch(
        ui("Haste", "Hast"),
        read(sheet, |s| s.combat.haste),
        write(sheet, |s, on| s.combat.haste = on),
    );
    let extra = Row::switch(
        ui("Extra attack", "Zusätzlicher Angriff"),
        read(sheet, |s| s.combat.extra),
        write(sheet, |s, on| s.combat.extra = on),
    );
    let defensive = Row::switch(
        ui("Fight defensively", "Defensiv kämpfen"),
        read(sheet, |s| s.combat.defensive),
        write(sheet, |s, on| s.combat.defensive = on),
    );
    let list = rows(vec![
        Row::open(ui("Routine", "Angriffsfolge"), page.opens(routine_sheet))
            .value(derive({
                let language = use_ui_language();
                move || {
                    sheet.with(|s| {
                        language
                            .get()
                            .text(s.routine.label(), german_routine(s.routine))
                            .to_owned()
                    })
                }
            }))
            .view(),
        when(
            read(sheet, Worksheet::has_ki),
            vec![ki.note(read(sheet, Worksheet::ki_effect)).view()],
        ),
        when(
            read(sheet, |s| s.routine == Routine::SpellCombat),
            vec![spellstrike.view(), casting.count(0, 99).view()],
        ),
        when(
            read(sheet, |s| {
                s.has_naturals() && s.routine != Routine::Natural && s.allows_naturals()
            }),
            vec![
                naturals
                    .note(read(sheet, |s| {
                        let to_hit = if s.who.multiattack { "−2" } else { "−5" };
                        format!("{to_hit} to hit, half Strength")
                    }))
                    .view(),
            ],
        ),
        feat_row(Feat::Power),
        feat_row(Feat::Aim),
        feat_row(Feat::Rapid),
        feat_row(Feat::Many),
        when(
            read(sheet, |s| !s.who.has.seen),
            vec![
                Row::open(
                    ui("Feats and ways to attack", "Talente und Angriffsarten"),
                    page.opens(character::character_sheet),
                )
                .calls(true)
                .view(),
            ],
        ),
        haste
            .note(read(sheet, |s| {
                let more = if s.routine.full() {
                    ", one more roll"
                } else {
                    ""
                };
                format!("+1 to hit{more}")
            }))
            .view(),
        when(
            read(sheet, |s| s.routine.full() && !s.combat.haste),
            vec![extra.view()],
        ),
        step(
            ui("Other to hit", "Sonstige Angriffsboni"),
            read(sheet, |s| s.combat.attack),
            write(sheet, |s, n| s.combat.attack = n),
        )
        .view(),
        step(
            ui("Other damage", "Sonstiger Schaden"),
            read(sheet, |s| s.combat.damage),
            write(sheet, |s, n| s.combat.damage = n),
        )
        .view(),
        roll::change_rows(page, None),
        feat_row(Feat::Expertise),
        defensive
            .note(read(sheet, |s| {
                format!(
                    "−4 to hit, {} AC",
                    if s.who.acrobatics { "+3" } else { "+2" }
                )
            }))
            .view(),
        Row::open(
            ui("Add a change", "Änderung hinzufügen"),
            on(move |opener| page.add_change(None, opener)),
        )
        .view(),
        live({
            let blocked = memo(move || blocked(page));
            move || {
                let list = blocked.get().into_iter();
                list.map(|(names, reason)| unusable(names, reason))
                    .collect::<Vec<_>>()
                    .into_any()
            }
        }),
    ]);
    let dodge = derive(move || match sequence.with(|s| s.dodge) {
        0 => String::new(),
        dodge => format!("{} dodge AC", signed(dodge)),
    });
    let clear = button(
        "text-btn",
        ui("Clear turn", "Zug zurücksetzen"),
        on(move |_| {
            // The button goes away with its own press.
            focus_id(TURN);
            page.session
                .act("Turn cleared.", |all| all.current.clear_turn());
        }),
    );
    view! {
        <section aria-labelledby=TURN hidden=move || sheet.with(|s| s.weapons.is_empty())>
            <div class="tool-rows-head">
                <h2 id=TURN tabindex="-1">{words(ui("This turn", "Dieser Zug"))}</h2>
                <output aria-label=move_ui("Dodge AC bonus", "Ausweichbonus auf RK")>{words(dodge)}</output>
                {when(read(sheet, Worksheet::has_turn), vec![clear])}
            </div>
            {list}
        </section>
    }
    .into_fresh()
}

/// What the character has and the turn cannot use, with the reason.
fn blocked(page: Page) -> Vec<(String, &'static str)> {
    let mut list: Vec<(String, &'static str)> = Vec::new();
    let mut add = |name: String, reason| match list.iter_mut().find(|(_, other)| *other == reason) {
        Some((names, _)) => {
            names.push_str(", ");
            names.push_str(&name);
        }
        None => list.push((name, reason)),
    };
    page.session.sheet.with(|s| {
        if s.combat.haste {
            add("Extra attack".into(), "Does not add to haste");
        } else if !s.routine.full() {
            add("Extra attack".into(), "Needs a full attack");
        }
        for &feat in Feat::ALL {
            if s.who.has.feat(feat)
                && let Some(reason) = page.sequence.with(|all| s.blocked(feat, all))
            {
                let on = if s.combat.feat(feat) { " (on)" } else { "" };
                add(format!("{}{on}", feat.label()), reason);
            }
        }
    });
    list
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

fn held(sheet: &Worksheet, hand: Hand) -> Option<WeaponId> {
    match hand {
        Hand::Off => sheet.who.off,
        Hand::Primary => sheet.who.primary,
    }
}

fn hand_name(sheet: &Worksheet, hand: Hand) -> String {
    match hand {
        Hand::Off => "Off hand",
        Hand::Primary if sheet.grip() == Grip::Pair => "Primary weapon",
        Hand::Primary => "Weapon",
    }
    .into()
}

pub(super) fn setup(page: Page) -> AnyView {
    let sheet = page.session.sheet;
    let hand_row = move |hand: Hand, open: fn(Page) -> AnyView| {
        Row::open(read_for(sheet, hand, hand_name), page.opens(open))
            .value(derive(move || {
                page.weapon_name(sheet.with(|s| held(s, hand)))
            }))
            .calls(read_for(sheet, hand, |s, hand| {
                held(s, hand).and_then(|id| s.weapon(id)).is_none()
            }))
            .view()
    };
    let grip = Row::open(ui("Grip", "Griff"), page.opens(grip_sheet))
        .value(derive({
            let language = use_ui_language();
            move || {
                sheet.with(|s| {
                    language
                        .get()
                        .text(s.grip().label(), german_grip(s.grip()))
                        .to_owned()
                })
            }
        }))
        .note(read(sheet, |s| {
            s.grip_note().unwrap_or_default().to_string()
        }));
    let swap = Row::act(
        ui("Swap hands", "Hände wechseln"),
        on(move |_| sheet.update(|s| std::mem::swap(&mut s.who.primary, &mut s.who.off))),
    );
    let naturals = read(sheet, |s| {
        if s.has_naturals() {
            s.naturals().map(|(id, _)| id.0).collect()
        } else {
            Vec::new()
        }
    });
    let natural_row = move |id: u32| {
        let id = WeaponId(id);
        Row::open(
            derive(move || page.weapon_name(Some(id))),
            on(move |opener| page.edit_weapon(id, opener)),
        )
        .value(read_for(sheet, id, |s, id| {
            let natural = s.weapon(id).and_then(|weapon| weapon.natural);
            natural.map(natural_line).unwrap_or_default()
        }))
        .view()
    };
    let list = rows(vec![
        when(
            read(sheet, |s| s.routine != Routine::Natural),
            vec![
                hand_row(Hand::Primary, |page| weapons_sheet(page, Hand::Primary)),
                when(
                    // A bow has one grip. A crossbow can have a second one beside it.
                    read(sheet, |s| {
                        let weapon = s.who.primary.and_then(|id| s.weapon(id));
                        let bow = |w: &Weapon| matches!(w.family, Family::Bow | Family::Composite);
                        s.grip() == Grip::Pair || !weapon.is_some_and(bow)
                    }),
                    vec![grip.view()],
                ),
                when(
                    read(sheet, |s| s.grip() == Grip::Pair),
                    vec![
                        hand_row(Hand::Off, |page| weapons_sheet(page, Hand::Off)),
                        swap.view(),
                    ],
                ),
            ],
        ),
        keyed(naturals, natural_row),
        when(
            read(sheet, Worksheet::has_naturals),
            vec![
                Row::act(
                    ui("Add natural attack", "Natürlichen Angriff hinzufügen"),
                    on(move |opener| page.add_weapon(None, opener)),
                )
                .view(),
            ],
        ),
        Row::open(
            ui("Character", "Charakter"),
            page.opens(character::character_sheet),
        )
        .note(read(sheet, character::values_line))
        .view(),
        Row::open(
            ui(
                "Named attack, copy, reset",
                "Benannter Angriff, kopieren, zurücksetzen",
            ),
            page.opens(more_sheet),
        )
        .view(),
    ]);
    let empty = read(sheet, |s| s.weapons.is_empty());
    let add = button(
        "btn btn-primary attack-add",
        ui("Add weapon", "Waffe hinzufügen"),
        on(move |opener| page.add_weapon(Some(Hand::Primary), opener)),
    );
    let checklist = Row::open(
        ui("Feats and ways to attack", "Talente und Angriffsarten"),
        page.opens(character::character_sheet),
    )
    .note(read(sheet, |s| {
        if s.who.has.seen {
            character::values_line(s)
        } else {
            String::new()
        }
    }));
    view! {
        <section aria-labelledby="attack-setup">
            <div class="tool-rows-head"><h2 id="attack-setup">{words(ui("Setup", "Einrichtung"))}</h2></div>
            {vec![
                when(empty, vec![add]),
                when(derive(move || !empty.get()), vec![list]),
                when(derive(move || page.shows_values()), vec![character::values(page)]),
                when(empty, vec![rows(vec![checklist.view()])]),
            ]}
        </section>
    }
    .into_fresh()
}

/// The choices of one value of the worksheet, as a sheet.
fn picks<T: Copy + PartialEq + Send + Sync + 'static>(
    page: Page,
    title: Signal<String>,
    all: Vec<(T, Signal<String>)>,
    get: fn(&Worksheet) -> T,
    set: fn(&mut Worksheet, T),
) -> AnyView {
    let sheet = page.session.sheet;
    let group = own_id();
    let picks = all.into_iter().map(|(item, name)| {
        Row::pick(
            group.clone(),
            name,
            derive(move || sheet.with(get) == item),
            on(move |()| sheet.update(|s| set(s, item))),
        )
        .view()
    });
    let body = vec![rows(picks.collect())];
    (page.sheets).frame(words(title), page.short_result(), body, page.sheets.done())
}

fn german_routine(routine: Routine) -> &'static str {
    match routine {
        Routine::Full => "Voller Angriff",
        Routine::Natural => "Natürliche Angriffe",
        Routine::Single => "Einzelangriff",
        Routine::Original | Routine::Unchained => "Schlaghagel",
        Routine::SpellCombat => "Zauberkampf",
    }
}

fn german_spellstrike(strike: Spellstrike) -> &'static str {
    match strike {
        Spellstrike::None => "Kein Zauberschlag",
        Spellstrike::Before => "Vor den Waffenangriffen",
        Spellstrike::After => "Nach den Waffenangriffen",
    }
}

fn german_grip(grip: Grip) -> &'static str {
    match grip {
        Grip::One => "Einhändig",
        Grip::Two => "Zweihändig",
        Grip::Pair => "Zwei Waffen",
    }
}

fn routine_sheet(page: Page) -> AnyView {
    let routines = page.session.sheet.with_untracked(Worksheet::routines);
    let all = routines
        .into_iter()
        .map(|item| (item, ui(item.label(), german_routine(item))));
    picks(
        page,
        ui("Routine", "Angriffsfolge"),
        all.collect(),
        |s| s.routine,
        Worksheet::choose_routine,
    )
}

fn spellstrike_sheet(page: Page) -> AnyView {
    let all = Spellstrike::ALL
        .iter()
        .map(|&item| (item, ui(item.label(), german_spellstrike(item))));
    picks(
        page,
        ui("Spellstrike", "Zauberschlag"),
        all.collect(),
        |s| s.combat.spellstrike,
        |s, choice| s.combat.spellstrike = choice,
    )
}

fn grip_sheet(page: Page) -> AnyView {
    let all = Grip::ALL
        .iter()
        .map(|&item| (item, ui(item.label(), german_grip(item))));
    picks(
        page,
        ui("Grip", "Griff"),
        all.collect(),
        Worksheet::grip,
        Worksheet::set_grip,
    )
}

/// The weapons for one hand. A tap uses one, and Edit opens its form.
fn weapons_sheet(page: Page, hand: Hand) -> AnyView {
    let sheet = page.session.sheet;
    let ids = read(sheet, |s| {
        let list = s.weapons.iter();
        list.filter(|(_, weapon)| weapon.natural.is_none())
            .map(|(id, _)| id.0)
            .collect()
    });
    let group = own_id();
    let row = move |id: u32| {
        let id = WeaponId(id);
        Row::pick(
            group.clone(),
            derive(move || page.weapon_name(Some(id))),
            read_for(sheet, (hand, id), |s, (hand, id)| held(s, hand) == Some(id)),
            write_for(sheet, (hand, id), |s, (), (hand, id)| match hand {
                Hand::Off => s.who.off = Some(id),
                Hand::Primary => s.who.primary = Some(id),
            }),
        )
        .note(read_for(sheet, id, |s, id| {
            s.weapon(id).map(weapon_line).unwrap_or_default()
        }))
        .edit(on(move |opener| page.edit_weapon(id, opener)))
        .view()
    };
    let add = Row::act(
        ui("Add weapon", "Waffe hinzufügen"),
        on(move |opener| page.add_weapon(Some(hand), opener)),
    );
    let body = vec![rows(vec![keyed(ids, row), add.view()])];
    (page.sheets).frame(
        words(read_for(sheet, hand, hand_name)),
        page.short_result(),
        body,
        page.sheets.done(),
    )
}

fn more_sheet(page: Page) -> AnyView {
    let sheet = page.session.sheet;
    let text = derive(move || page.sequence.with(Sequence::copy_text));
    let [copy, by_hand] = copy_row("Copy routine", "Routine to copy", text);
    let undo = move |_| {
        (page.session).act("Roll changes undone.", |all| all.current.undo_rolls());
        page.sheets.close_all(Close::Done);
    };
    let list = rows(vec![
        Row::open(
            ui("Add a named attack", "Benannten Angriff hinzufügen"),
            on(move |opener| page.open_named(None, opener)),
        )
        .view(),
        copy,
        when(
            read(sheet, Worksheet::has_changed_rolls),
            vec![
                Row::act(
                    ui(
                        "Undo all roll changes",
                        "Alle Wurfänderungen rückgängig machen",
                    ),
                    on(undo),
                )
                .view(),
            ],
        ),
        Row::act(
            ui("Reset everything", "Alles zurücksetzen"),
            on(move |opener| page.ask_reset(opener)),
        )
        .view(),
    ]);
    let body = vec![list, by_hand];
    let title = words(ui(
        "Named attack, copy, reset",
        "Benannter Angriff, kopieren, zurücksetzen",
    ));
    (page.sheets).frame(title, ().into_any(), body, page.sheets.done())
}

impl Page {
    pub(super) fn ask_reset(self, opener: Opener) {
        self.sheets.ask(
            ui("Reset everything", "Alles zurücksetzen"),
            ui(
                "Delete every character and weapon on this device? You cannot undo this.",
                "Alle Charaktere und Waffen auf diesem Gerät endgültig löschen?",
            ),
            ui("Delete", "Löschen"),
            move || self.session.reset(),
            opener,
        );
    }
}
