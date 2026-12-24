//! The form of one weapon.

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
    pub(super) fn add_weapon(self, hand: Option<Hand>, opener: Opener) {
        let weapon = Weapon {
            natural: hand.is_none().then(Natural::default),
            ..Weapon::default()
        };
        self.open_form(Draft::new(None, weapon, hand), opener);
    }

    pub(super) fn edit_weapon(self, id: WeaponId, opener: Opener) {
        let weapon = (self.session.sheet).with_untracked(|s| s.weapon(id).cloned());
        if let Some(weapon) = weapon {
            self.open_form(Draft::new(Some(id), weapon, None), opener);
        }
    }

    fn open_form(self, draft: Draft, opener: Opener) {
        if untrack(|| self.session.can_edit()) && !self.resume(opener.clone()) {
            self.draft.set(draft);
            self.show_form(opener);
        }
    }

    fn show_form(self, opener: Opener) {
        let draft = self.draft;
        let closed = on(move |how| {
            draft.update(|draft| match how {
                Close::Done => *draft = Draft::default(),
                Close::Back => draft.put_away(),
            });
        });
        let sheet = Sheet::new(move || weapon_form(self)).asks().closed(closed);
        self.sheets.open(sheet, opener);
    }

    /// The name of the weapon in the form that Back put away with input.
    pub(super) fn kept_form(self) -> Option<String> {
        self.draft.with(|draft| {
            let exists = |id| self.session.sheet.with(|s| s.weapon(id).is_some());
            draft.is_kept(exists).then(|| draft.name())
        })
    }

    /// Shows the form that Back put away. Returns false when there is none.
    pub(super) fn resume(self, opener: Opener) -> bool {
        let kept = untrack(|| self.kept_form().is_some());
        if kept {
            self.draft.update(|draft| draft.open = true);
            self.show_form(opener);
        }
        kept
    }
}

fn weapon_form(page: Page) -> AnyView {
    let sheet = page.session.sheet;
    let draft = page.draft;
    let submitted = RwSignal::new(false);
    let message = move |get: fn(&Weapon) -> &str,
                        missing: &'static str,
                        unusual: fn(&Weapon) -> bool,
                        hint: &'static str| {
        derive(move || {
            let submitted = submitted.get();
            draft.with(|d| {
                if submitted && !missing.is_empty() && get(&d.weapon).trim().is_empty() {
                    (missing, true)
                } else if unusual(&d.weapon) {
                    (hint, false)
                } else {
                    ("", false)
                }
            })
        })
    };
    let preview = memo(move || {
        draft.with(|d| {
            if d.open {
                sheet.with(|s| s.preview(&d.weapon, d.id))
            } else {
                Breakdown::default()
            }
        })
    });
    let result = derive(move || {
        let ready = draft.with(|d| !d.weapon.base.trim().is_empty());
        if ready {
            preview.with(|math| format!("{} {}", signed(math.bonus()), math.damage_total()))
        } else {
            String::new()
        }
    });
    let used = derive(move || {
        let id = draft.with(|d| d.id);
        let count = page.sequence.with(|s| {
            s.rows
                .iter()
                .filter(|row| id.is_some() && row.weapon == id)
                .count()
        });
        match count {
            0 => String::new(),
            1 => "Used in 1 roll".into(),
            _ => format!("Used in {count} rolls"),
        }
    });
    let name = entry(
        "Weapon name",
        "Longsword",
        read(draft, |d| d.weapon.name.clone()),
        write(draft, |d, text| d.weapon.name = text),
    )
    .message(message(|w| &w.name, "Enter a weapon name.", |_| false, ""));
    let base = entry(
        "Base damage",
        "1d6",
        read(draft, |d| d.weapon.base.clone()),
        write(draft, |d, text| d.weapon.base = text),
    )
    .message(message(
        |w| &w.base,
        "Enter base damage.",
        Weapon::unusual_base,
        "Usually dice or a number, such as 1d6.",
    ));
    let crit = entry(
        "Critical",
        "19–20/×2",
        read(draft, |d| d.weapon.crit.clone()),
        write(draft, |d, text| d.weapon.crit = text),
    )
    .message(message(
        |w| &w.crit,
        "",
        Weapon::unusual_crit,
        "Usually a range and a multiplier, such as 19–20/×2.",
    ));
    let main = rows(vec![
        name.first().view(),
        choice(
            "Weapon type",
            labels(Family::ALL, Family::label),
            read(draft, |d| d.weapon.family as usize),
            write(draft, |d, index| d.weapon.set_family(Family::ALL[index])),
        ),
        base.view(),
        crit.view(),
        step(
            "Enhancement",
            read(draft, |d| d.weapon.enhancement),
            write(draft, |d, n| d.weapon.enhancement = n),
        )
        .from(0)
        .view(),
        choice(
            "Default use",
            read(draft, |d| {
                let uses = d.weapon.uses().iter().map(|&use_| {
                    let improvised = d.weapon.improvised(use_);
                    let penalty = if improvised { ", improvised −4" } else { "" };
                    (use_ as usize, format!("{}{penalty}", use_.label()))
                });
                uses.collect::<Vec<_>>()
            }),
            read(draft, |d| d.weapon.default_use as usize),
            write(draft, |d, index| d.weapon.default_use = Use::ALL[index]),
        ),
        when(
            read(draft, |d| d.weapon.family == Family::Composite),
            vec![
                step(
                    "Strength rating",
                    read(draft, |d| d.weapon.rating),
                    write(draft, |d, n| d.weapon.rating = n),
                )
                .from(0)
                .view(),
            ],
        ),
        when(
            read(draft, |d| {
                d.id.is_none() && d.hand.is_some() && d.weapon.natural.is_none()
            }),
            vec![
                Row::switch(
                    "Use it now",
                    read(draft, |d| d.uses),
                    write(draft, |d, on| d.uses = on),
                )
                .view(),
            ],
        ),
    ]);
    let notes = live(move || {
        let notes = preview.with(|math| math.notes.clone()).into_iter();
        let notes: Vec<_> = notes
            .map(|note| view! { <p class="tool-note">{note}</p> })
            .collect();
        notes.into_any()
    });
    let copy = move |_| {
        draft.update(|d| {
            d.id = None;
            d.weapon.name.push_str(" (copy)");
        });
        focus_field(NAME_FIELD);
    };
    let remove = move |_| {
        let known = draft.with_untracked(|d| d.id.map(|id| (id, d.start.name.clone())));
        let Some((id, name)) = known else { return };
        page.sheets.close(Close::Done);
        page.session.act(&format!("{name} removed."), |all| {
            all.current.weapons.retain(|(key, _)| *key != id);
        });
    };
    let existing = when(
        read(draft, |d| d.id.is_some()),
        vec![
            rows_title("This weapon"),
            rows(vec![
                Row::act("Duplicate", on(copy)).note(used).view(),
                Row::act("Remove weapon", on(remove)).view(),
            ]),
        ],
    );
    let body = vec![
        main,
        notes,
        traits(draft),
        abilities(draft, preview),
        others(draft),
        existing,
    ];
    let title = read(draft, |d| {
        match (d.id.is_some(), d.weapon.natural.is_some()) {
            (true, _) => "Edit weapon",
            (false, true) => "Add natural attack",
            (false, false) => "Add weapon",
        }
        .to_string()
    });
    let result = view! { <output aria-label="Weapon preview">{words(result)}</output> };
    let save = move |()| {
        if page.save_form() {
            page.sheets.close(Close::Done);
        } else {
            submitted.set(true);
            focus_field(
                if draft.with_untracked(|d| d.weapon.name.trim().is_empty()) {
                    NAME_FIELD
                } else {
                    ".tool-sheet:not([hidden]) [aria-invalid]"
                },
            );
        }
    };
    (page.sheets).form(words(title), result.into_fresh(), body, on(save))
}

const NAME_FIELD: &str = ".tool-sheet:not([hidden]) [autofocus]";

impl Page {
    /// Puts the weapon of the form into the worksheet. Returns false without a name or damage.
    fn save_form(self) -> bool {
        let Draft {
            id,
            mut weapon,
            hand,
            uses,
            ..
        } = self.draft.get_untracked();
        for text in [&mut weapon.name, &mut weapon.base, &mut weapon.crit] {
            *text = text.trim().into();
        }
        if weapon.name.is_empty() || weapon.base.is_empty() {
            return false;
        }
        weapon
            .extra
            .retain(|entry| !entry.expression.trim().is_empty());
        let natural = weapon.natural.is_some();
        self.session.sheet.update(|s| {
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
        true
    }
}

/// The choices of a type for `choice`.
fn labels<T: Copy>(all: &[T], label: fn(T) -> &'static str) -> Signal<Vec<(usize, String)>> {
    let all = all.iter().enumerate();
    Signal::stored(
        all.map(|(index, item)| (index, label(*item).into()))
            .collect(),
    )
}

fn traits(draft: RwSignal<Draft>) -> AnyView {
    let summary = read(draft, |d| {
        let weapon = &d.weapon;
        let handling = if weapon.unarmed {
            Handling::Light
        } else {
            weapon.handling
        };
        let thrown = weapon.throwable && weapon.family != Family::Thrown;
        let monk = weapon.monk && weapon.family != Family::Monk;
        joined(&[
            handling.label(),
            if thrown { "Designed to throw" } else { "" },
            if monk { "Monk weapon" } else { "" },
            if weapon.unarmed { "Unarmed strike" } else { "" },
            if weapon.shield { "Shield bash" } else { "" },
            if weapon.natural.is_some() {
                "Natural attack"
            } else {
                ""
            },
        ])
    });
    let switch = move |name, get: fn(&Draft) -> bool, set: fn(&mut Draft, bool)| {
        Row::switch(name, read(draft, get), write(draft, set)).view()
    };
    let list = rows(vec![
        choice(
            "Size in the hand",
            labels(Handling::ALL, Handling::label),
            read(draft, |d| d.weapon.handling as usize),
            write(draft, |d, index| d.weapon.handling = Handling::ALL[index]),
        ),
        when(
            read(draft, |d| d.weapon.family != Family::Thrown),
            vec![switch(
                "Designed to throw",
                |d| d.weapon.throwable,
                |d, on| d.weapon.throwable = on,
            )],
        ),
        when(
            read(draft, |d| d.weapon.family != Family::Monk),
            vec![switch(
                "Monk weapon",
                |d| d.weapon.monk,
                |d, on| d.weapon.monk = on,
            )],
        ),
        switch(
            "Unarmed strike",
            |d| d.weapon.unarmed,
            |d, on| d.weapon.unarmed = on,
        ),
        switch(
            "Shield bash",
            |d| d.weapon.shield,
            |d, on| d.weapon.shield = on,
        ),
        switch(
            "Natural attack",
            |d| d.weapon.natural.is_some(),
            |d, on| d.weapon.natural = on.then(Natural::default),
        ),
        when(
            read(draft, |d| d.weapon.natural.is_some()),
            vec![
                switch(
                    "1½ × Strength",
                    |d| d.weapon.natural_power,
                    |d, on| d.weapon.natural_power = on,
                ),
                switch(
                    "Secondary",
                    |d| natural(d).secondary,
                    |d, on| set_natural(d, |n| n.secondary = on),
                ),
                step(
                    "Attacks",
                    read(draft, |d| natural(d).attacks.into()),
                    write(draft, |d, count| {
                        set_natural(d, |n| n.attacks = count as u8);
                    }),
                )
                .count(1, 9)
                .view(),
                step(
                    "Attacks with a weapon in hand",
                    read(draft, |d| natural(d).with_weapon.into()),
                    write(draft, |d, count| {
                        set_natural(d, |n| n.with_weapon = count as u8);
                    }),
                )
                .count(0, 9)
                .view(),
            ],
        ),
    ]);
    let open = draft.with_untracked(|d| d.id.is_none() && d.weapon.natural.is_some());
    fold("Weapon traits", summary, open, vec![list])
}

fn abilities(draft: RwSignal<Draft>, preview: Memo<Breakdown>) -> AnyView {
    let summary = derive(move || {
        preview.with(|math| {
            let terms = math.ability_terms().map(|term| {
                term.map_or("None".into(), |(label, value)| {
                    format!("{label} {}", signed(*value))
                })
            });
            format!("To hit {} · Damage {}", terms[0], terms[1])
        })
    });
    let list = rows(vec![
        choice(
            "To hit",
            labels(Ability::ALL, Ability::label),
            read(draft, |d| d.weapon.attack as usize),
            write(draft, |d, index| d.weapon.attack = Ability::ALL[index]),
        ),
        choice(
            "Damage",
            labels(Ability::ALL, Ability::label),
            read(draft, |d| d.weapon.damage as usize),
            write(draft, |d, index| d.weapon.damage = Ability::ALL[index]),
        ),
        choice(
            "Share of the damage",
            labels(Scaling::ALL, Scaling::label),
            read(draft, |d| {
                d.weapon.scaling[d.weapon.default_use as usize] as usize
            }),
            write(draft, |d, index| {
                d.weapon.scaling[d.weapon.default_use as usize] = Scaling::ALL[index];
            }),
        ),
    ]);
    fold("Ability modifiers", summary, false, vec![list])
}

fn others(draft: RwSignal<Draft>) -> AnyView {
    let summary = read(draft, |d| {
        let bonus = |name, value| match value {
            0 => String::new(),
            value => format!("{name} {}", signed(value)),
        };
        let extra = d.weapon.extra.iter();
        let extra = extra
            .filter(|term| !term.expression.trim().is_empty())
            .count();
        joined(&[
            &bonus("To hit", d.weapon.other_attack),
            &bonus("Damage", d.weapon.other_damage),
            &match extra {
                0 => String::new(),
                count => format!("{count} extra damage"),
            },
        ])
    });
    let list = rows(vec![
        step(
            "Other to hit",
            read(draft, |d| d.weapon.other_attack),
            write(draft, |d, n| d.weapon.other_attack = n),
        )
        .view(),
        step(
            "Other damage",
            read(draft, |d| d.weapon.other_damage),
            write(draft, |d, n| d.weapon.other_damage = n),
        )
        .view(),
        Row::switch(
            "No Deadly Aim damage",
            read(draft, |d| d.weapon.deadly_aim_excluded),
            write(draft, |d, on| d.weapon.deadly_aim_excluded = on),
        )
        .view(),
        Row::switch(
            "No Power Attack damage",
            read(draft, |d| d.weapon.power_damage_excluded),
            write(draft, |d, on| d.weapon.power_damage_excluded = on),
        )
        .view(),
    ]);
    let ids = read(draft, |d| {
        d.weapon.extra.iter().map(|extra| extra.id).collect()
    });
    let add = Row::act(
        "Add extra damage",
        on(move |_| {
            draft.update(|d| {
                let id = d.next_extra_id;
                d.next_extra_id += 1;
                d.weapon.extra.push(ExtraDamage {
                    id,
                    ..ExtraDamage::default()
                });
            });
        }),
    )
    .id(ADD_EXTRA.into());
    let content = vec![
        list,
        keyed(ids, move |id| extra_rows(draft, id)),
        rows(vec![add.view()]),
    ];
    fold("Other bonuses", summary, false, content)
}

const ADD_EXTRA: &str = "attack-add-extra-damage";

fn remove_extra_id(id: u32) -> String {
    format!("attack-extra-remove-{id}")
}

fn extra_rows(draft: RwSignal<Draft>, id: u32) -> AnyView {
    fn find(draft: &Draft, id: u32) -> Option<&ExtraDamage> {
        draft.weapon.extra.iter().find(|extra| extra.id == id)
    }
    fn change(draft: &mut Draft, id: u32, change: impl FnOnce(&mut ExtraDamage)) {
        if let Some(extra) = draft.weapon.extra.iter_mut().find(|extra| extra.id == id) {
            change(extra);
        }
    }
    let remove = move |_| {
        let next = draft.with_untracked(|d| {
            let list = &d.weapon.extra;
            let place = list.iter().position(|extra| extra.id == id)?;
            let next = list
                .get(place + 1)
                .or_else(|| list.get(place.checked_sub(1)?));
            next.map(|extra| remove_extra_id(extra.id))
        });
        focus_after_render(next.unwrap_or_else(|| ADD_EXTRA.into()));
        draft.update(|d| d.weapon.extra.retain(|extra| extra.id != id));
    };
    let title = read_for(draft, id, |d, id| {
        let place = d.weapon.extra.iter().position(|extra| extra.id == id);
        place.map_or(String::new(), |place| format!("Extra damage {}", place + 1))
    });
    vec![
        rows_title(title),
        rows(vec![
            entry(
                "Extra damage",
                "1d6 fire",
                read_for(draft, id, |d, id| {
                    find(d, id).map_or(String::new(), |extra| extra.expression.clone())
                }),
                write_for(draft, id, |d, text, id| {
                    change(d, id, |extra| extra.expression = text);
                }),
            )
            .view(),
            choice(
                "When it applies",
                labels(Timing::ALL, Timing::label),
                read_for(draft, id, |d, id| {
                    find(d, id).map_or(0, |extra| extra.timing as usize)
                }),
                write_for(draft, id, |d, index: usize, id| {
                    change(d, id, |extra| extra.timing = Timing::ALL[index]);
                }),
            ),
            Row::act("Remove extra damage", on(remove))
                .id(remove_extra_id(id))
                .view(),
        ]),
    ]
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
