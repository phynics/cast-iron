//! One roll: its sum, its weapon and its changes. On a wide screen it stands under the rolls.

use super::forms::Form;
use super::*;
use crate::attack_routine::{rule, signed};
use crate::views::tool::{ui, words};

/// A change while its form is open.
#[derive(Clone)]
pub(super) struct ChangeDraft {
    id: Option<u32>,
    /// The roll that the form was opened from.
    roll: Option<Scope>,
    change: Modifier,
    /// The change as the form opened.
    start: Modifier,
    open: bool,
}

impl Default for ChangeDraft {
    fn default() -> Self {
        Self::new(None)
    }
}

impl ChangeDraft {
    fn new(roll: Option<Scope>) -> Self {
        let change = Modifier {
            scope: roll.unwrap_or(Scope::All),
            name: String::new(),
            attack: 0,
            damage: 0,
            extra: ExtraDamage::default(),
        };
        Self::of(None, roll, change)
    }

    fn of(id: Option<u32>, roll: Option<Scope>, change: Modifier) -> Self {
        Self {
            id,
            roll,
            start: change.clone(),
            change,
            open: false,
        }
    }
}

impl Form for ChangeDraft {
    fn state(page: Page) -> RwSignal<Self> {
        page.change
    }

    fn view(page: Page) -> AnyView {
        change_sheet(page)
    }

    fn is_open(&self) -> bool {
        self.open
    }

    fn set_open(&mut self, open: bool) {
        self.open = open;
    }

    fn is_changed(&self) -> bool {
        self.change != self.start
    }

    fn name(&self) -> String {
        change_name(&self.change)
    }

    fn stands(&self, sheet: &Worksheet) -> bool {
        let here = match self.roll {
            Some(Scope::Roll(routine, _)) => routine == sheet.routine,
            _ => true,
        };
        here && (self.id).is_none_or(|id| sheet.modifiers.iter().any(|(key, _)| *key == id))
    }

    fn is_like(&self, other: &Self) -> bool {
        (self.id, self.roll) == (other.id, other.roll)
    }
}

fn change_name(change: &Modifier) -> String {
    match change.name.trim() {
        "" => "Change".into(),
        name => name.into(),
    }
}

/// A named attack while its form is open. The id 0 is a new one.
#[derive(Clone, Default)]
pub(super) struct NamedDraft {
    attack: Additional,
    /// The attack as the form opened.
    start: Additional,
    open: bool,
}

impl Form for NamedDraft {
    fn state(page: Page) -> RwSignal<Self> {
        page.named
    }

    fn view(page: Page) -> AnyView {
        named_sheet(page)
    }

    fn is_open(&self) -> bool {
        self.open
    }

    fn set_open(&mut self, open: bool) {
        self.open = open;
    }

    fn is_changed(&self) -> bool {
        self.attack != self.start
    }

    fn name(&self) -> String {
        match self.attack.name.trim() {
            "" => "Named attack".into(),
            name => name.into(),
        }
    }

    fn stands(&self, sheet: &Worksheet) -> bool {
        let id = self.attack.id;
        id == 0 || sheet.roles().manual.iter().any(|item| item.id == id)
    }

    fn is_like(&self, other: &Self) -> bool {
        self.attack.id == other.attack.id
    }
}

impl Page {
    pub(super) fn add_change(self, roll: Option<Scope>, opener: Opener) {
        self.open_form(ChangeDraft::new(roll), opener);
    }

    pub(super) fn edit_change(self, id: u32, opener: Opener) {
        let change = self.session.sheet.with_untracked(|s| {
            (s.modifiers.iter())
                .find(|(key, _)| *key == id)
                .map(|(_, change)| change.clone())
        });
        let Some(change) = change else { return };
        let roll = matches!(change.scope, Scope::Roll(..)).then_some(change.scope);
        self.open_form(ChangeDraft::of(Some(id), roll, change), opener);
    }

    pub(super) fn open_named(self, id: Option<u32>, opener: Opener) {
        let attack: Additional = self.session.sheet.with_untracked(|s| {
            let manual = &s.roles().manual;
            let known = id.and_then(|id| manual.iter().find(|item| item.id == id));
            known.cloned().unwrap_or(Additional {
                weapon: s.who.primary,
                ..Additional::default()
            })
        });
        let form = NamedDraft {
            start: attack.clone(),
            attack,
            open: false,
        };
        self.open_form(form, opener);
    }
}

/// The changes as rows that open their form: those of one roll, or all that belong to no roll.
pub(super) fn change_rows(page: Page, roll: Option<Scope>) -> AnyView {
    let sheet = page.session.sheet;
    let ids = read_for(sheet, roll, |s, roll| {
        let list = s.modifiers.iter().filter(|(_, change)| match roll {
            Some(roll) => change.scope == roll,
            None => !matches!(change.scope, Scope::Roll(..)),
        });
        list.map(|(id, _)| *id).collect::<Vec<_>>()
    });
    keyed(ids, move |id| {
        let read = move |get: fn(&Worksheet, &Modifier) -> String| {
            read_for(sheet, (id, get), |s, (id, get)| {
                let change = s.modifiers.iter().find(|(key, _)| *key == id);
                change.map(|(_, change)| get(s, change)).unwrap_or_default()
            })
        };
        let name = read(|_, change| change_name(change));
        Row::open(name, on(move |opener| page.edit_change(id, opener)))
            .value(read(|_, change| change.sum()))
            .note(read(|s, change| {
                let scope = match change.scope {
                    Scope::All | Scope::Roll(..) => String::new(),
                    scope => scope_name(s, scope),
                };
                let when = match change.extra.timing {
                    Timing::Hit => "",
                    timing => timing.label(),
                };
                joined(&[&scope, when])
            }))
            .view()
    })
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
    let routine = page.routine.get();
    let parts: Vec<_> = parts
        .into_iter()
        .map(|(name, value)| {
            let href = rule(&name, roll, routine)
                .and_then(|id| EntryId::parse(id).ok())
                .filter(|id| library.stub(id).is_some())
                .map(|id| Route::entry(id).href());
            let name = match href {
                Some(href) => view! { <a href=href>{name}</a> }.into_fresh(),
                None => name.into_any(),
            };
            view! { <div><dt>{name}</dt><dd>{value}</dd></div> }
        })
        .collect();
    let lines: Vec<_> = lines
        .into_iter()
        .map(|line| view! { <small>{line}</small> })
        .collect();
    view! {
        <div>
            <h3>{title}</h3>
            <strong>{total}</strong>
            <div>{lines}</div>
            <dl>{parts}</dl>
        </div>
    }
    .into_fresh()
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
    lines.extend(math.extras(Timing::Roll).map(|extra| {
        let prefix = if extra.starts_with(['+', '-', '−']) {
            ""
        } else {
            "+ "
        };
        format!("{prefix}{extra}, once per roll")
    }));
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
    let notes: Vec<_> = (math.notes.iter())
        .map(|note| view! { <p>{*note}</p> })
        .collect();
    view! {
        <div class="attack-sums">
            {sum(page, "To hit", signed(math.bonus()), hits, named(&math.attack), roll)}
            {sum(page, "Damage", math.damage_per_hit(), lines, damage, roll)}
        </div>
        <div class="attack-notes">{notes}</div>
    }
    .into_fresh()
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
pub(super) fn roll_panel(page: Page) -> Vec<AnyView> {
    let sums = live(move || page.chosen_roll.with(|(_, roll)| sums(page, roll)));
    // The rows stand while the numbers change, so that a press keeps the focus.
    let source = memo(move || {
        page.chosen_roll
            .with(|(index, roll)| index.map(|_| roll.source))
    });
    let rows = live(move || {
        let routine = page.routine.get();
        match source.get() {
            Some(source) => rows(roll_rows(page, routine, source)),
            None => {
                let shoots = page
                    .chosen_roll
                    .with_untracked(|(_, roll)| roll.use_ == Use::Projectile);
                let id = EntryId::parse("ref/rule/attacks-of-opportunity").ok();
                let href = id.filter(|_| !shoots).map(|id| Route::entry(id).href());
                let link = href.map(|href| {
                    view! { <a class="tool-row" href=href>{words(ui("Attacks of opportunity", "Gelegenheitsangriffe"))}</a> }
                });
                link.map(|link| rows(vec![link.into_any()])).into_any()
            }
        }
    });
    vec![sums, rows]
}

fn roll_rows(page: Page, routine: Routine, source: Source) -> Vec<AnyView> {
    let sheet = page.session.sheet;
    let scope = Scope::Roll(routine, source);
    let weapon = memo(move || page.chosen_roll.with(|(_, roll)| roll.weapon));
    let use_ = derive(move || page.chosen_roll.with(|(_, roll)| roll.use_));
    let uses = memo(move || {
        let weapon = weapon.get();
        sheet.with(|s| {
            let weapon = weapon.and_then(|id| s.weapon(id));
            weapon.map_or(&[][..], |weapon| source.allowed_uses(weapon))
        })
    });
    let set_use = move |use_: Use| {
        if let Some(id) = weapon.get_untracked() {
            sheet.update(|s| s.set_use(source, id, use_));
        }
    };
    let throw = Row::switch(
        ui("Throw it", "Werfen"),
        derive(move || use_.get() == Use::Thrown),
        on(move |on| {
            let usual = uses.with_untracked(|uses| uses.first().copied());
            set_use(if on {
                Use::Thrown
            } else {
                usual.unwrap_or_default()
            });
        }),
    )
    .note(derive(move || {
        let improvised = weapon.get().is_some_and(|id| {
            sheet.with(|s| s.weapon(id).is_some_and(|weapon| !weapon.can_throw()))
        });
        if improvised { "−4 to hit" } else { "" }.to_string()
    }));
    const BOW: [Use; 3] = [Use::Projectile, Use::Melee, Use::Thrown];
    let bow = segments(
        ui("Use", "Verwenden"),
        &["Shoot", "Hit with it", "Throw"],
        derive(move || BOW.iter().position(|u| *u == use_.get()).unwrap_or(0)),
        on(move |index: usize| set_use(BOW[index])),
    );
    let mut list = Vec::new();
    if let Source::Manual(id) = source {
        let open = on(move |opener| page.open_named(Some(id), opener));
        list.push(Row::open(ui("Named attack", "Benannter Angriff"), open).view());
    }
    list.extend([
        Row::open(ui("Weapon", "Waffe"), page.opens(weapon_sheet))
            .value(derive(move || page.weapon_name(weapon.get())))
            .calls(derive(move || {
                let id = weapon.get();
                sheet.with(|s| id.and_then(|id| s.weapon(id)).is_none())
            }))
            .view(),
        when(derive(move || uses.get().len() == 2), vec![throw.view()]),
        when(derive(move || uses.get().len() == 3), vec![bow]),
        change_rows(page, Some(scope)),
        Row::open(
            ui("Add a change", "Änderung hinzufügen"),
            on(move |opener| page.add_change(Some(scope), opener)),
        )
        .view(),
        when(
            read_for(sheet, source, Worksheet::is_changed),
            vec![
                Row::act(
                    ui(
                        "Undo changes to this roll",
                        "Änderungen an diesem Wurf rückgängig machen",
                    ),
                    on(move |opener| {
                        // The row goes away with its own press.
                        let place = Place::of(opener);
                        page.session.act("Changes to the roll undone.", |all| {
                            all.current.undo_roll(source);
                        });
                        request_animation_frame(move || {
                            place.focus();
                        });
                    }),
                )
                .view(),
            ],
        ),
    ]);
    list
}

/// The weapon of the roll, and whether the reader changed the roll.
pub(super) fn roll_title(page: Page) -> AnyView {
    let name = derive(move || page.chosen_roll.with(|(_, roll)| roll.name.clone()));
    let changed = derive(move || {
        page.chosen_roll.with(|(index, roll)| {
            index.is_some() && page.session.sheet.with(|s| s.is_changed(roll.source))
        })
    });
    vec![words(name), changed_tag(changed)].into_any()
}

pub(super) fn changed_tag(changed: Signal<bool>) -> AnyView {
    live(move || {
        let tag = changed.get().then(
            || view! { " " <span class="tool-tag">{words(ui("changed", "geändert"))}</span> },
        );
        tag.into_any()
    })
}

/// `Roll 1 of 3`
pub(super) fn roll_place(page: Page) -> Signal<String> {
    derive(move || match page.chosen_roll.with(|(index, _)| *index) {
        Some(index) => {
            let count = page.sequence.with(|s| s.rows.len());
            format!("Roll {} of {count}", index + 1)
        }
        None => "Single".into(),
    })
}

pub(super) fn roll_sheet(page: Page) -> AnyView {
    // Every roll, then the single attack.
    let place = memo(move || {
        let count = page.sequence.with(|s| s.rows.len());
        let index = page.chosen_roll.with(|(index, _)| *index);
        (index.unwrap_or(count), count)
    });
    let go = move |name: &'static str, forward: bool| {
        let at_end = move || {
            let (at, count) = place.get();
            at == if forward { count } else { 0 }
        };
        view! {
            <button type="button" class="tool-step-to" aria-label=name
                aria-disabled=move || at_end().then_some("true")
                on:click=move |_| {
                    let (at, count) = place.get_untracked();
                    let next = if forward { Some(at + 1) } else { at.checked_sub(1) };
                    if let Some(next) = next.filter(|next| *next <= count) {
                        page.session.chosen.set(page.sequence.with_untracked(|s| s.rows.get(next).map(|roll| roll.source)));
                    }
                }>
                {icons::chevron_right("tool-row-chevron")}
            </button>
        }
        .into_fresh()
    };
    let mut foot = vec![
        go("Previous roll", false),
        view! { <span role="status">{words(roll_place(page))}</span> }.into_fresh(),
        go("Next roll", true),
    ];
    foot.extend(page.sheets.done());
    (page.sheets).frame(roll_title(page), ().into_any(), roll_panel(page), foot)
}

fn weapon_sheet(page: Page) -> AnyView {
    let sheet = page.session.sheet;
    let sheets = page.sheets;
    let nothing = || ().into_any();
    let Some((index, source)) = page
        .chosen_roll
        .with_untracked(|(index, roll)| index.map(|index| (index, roll.source)))
    else {
        return sheets.frame(
            words(ui("Weapon", "Waffe")),
            nothing(),
            Vec::new(),
            sheets.back(),
        );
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
    let group = own_id();
    let pick = move |id: Option<WeaponId>, name: String, note: String| {
        Row::pick(
            group.clone(),
            name,
            read_for(sheet, (source, id), |s, (source, id)| {
                s.roles().explicit_weapon(source) == id
            }),
            write_for(sheet, (source, id), |s, (), (source, id)| {
                s.roles_mut().pick(source, id);
            }),
        )
        .note(note)
        .view()
    };
    let mut list = vec![pick(None, "Same as the other rolls".into(), usual)];
    let weapons = page.hand_weapons().into_iter();
    list.extend(weapons.map(|(id, name, note)| pick(Some(id), name, note)));
    let title = words(format!("Weapon for roll {}", index + 1));
    sheets.frame(title, nothing(), vec![rows(list)], sheets.back())
}

fn change_sheet(page: Page) -> AnyView {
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
    let save = move |()| {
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
        page.close_saved::<ChangeDraft>();
    };
    let group = own_id();
    let picks = scopes.into_iter().map(|(scope, name)| {
        Row::pick(
            group.clone(),
            name,
            read_for(draft, scope, |d, scope| d.change.scope == scope),
            write_for(draft, scope, |d, (), scope| d.change.scope = scope),
        )
        .view()
    });
    let mut body = vec![
        page.form_note(),
        rows(vec![
            step(
                ui("To hit", "Angriff"),
                read(draft, |d| d.change.attack),
                write(draft, |d, n| d.change.attack = n),
            )
            .view(),
            step(
                ui("Damage", "Schaden"),
                read(draft, |d| d.change.damage),
                write(draft, |d, n| d.change.damage = n),
            )
            .view(),
            entry(
                "Name",
                "Flanking",
                read(draft, |d| d.change.name.clone()),
                write(draft, |d, text| d.change.name = text),
            )
            .view(),
            entry(
                "Extra damage",
                "1d6 fire",
                read(draft, |d| d.change.extra.expression.clone()),
                write(draft, |d, text| d.change.extra.expression = text),
            )
            .view(),
            segments(
                ui("When", "Wann"),
                &["Always", "Once per roll", "Conditional"],
                read(draft, |d| d.change.extra.timing as usize),
                write(draft, |d, index: usize| {
                    d.change.extra.timing = Timing::ALL[index];
                }),
            ),
        ]),
        rows_title(ui("Applies to", "Gilt für")),
        rows(picks.collect()),
    ];
    if let Some(id) = start.id {
        let remove = move |_| {
            page.close_saved::<ChangeDraft>();
            page.session.act("Change removed.", |all| {
                all.current.modifiers.retain(|(key, _)| *key != id);
            });
        };
        body.push(rows(vec![
            Row::act(
                ui("Remove this change", "Diese Änderung entfernen"),
                on(remove),
            )
            .view(),
        ]));
    }
    let title = if start.id.is_some() {
        "Edit change"
    } else {
        "Add a change"
    };
    (page.sheets).form(words(title), ().into_any(), body, on(save))
}

fn named_sheet(page: Page) -> AnyView {
    let draft = page.named;
    let sheet = page.session.sheet;
    let id = draft.with_untracked(|d| d.attack.id);
    let known = id != 0;
    let save = move |()| {
        let mut attack = draft.get_untracked().attack;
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
        page.close_saved::<NamedDraft>();
    };
    let group = own_id();
    let weapons = page.hand_weapons().into_iter().map(|(id, name, note)| {
        Row::pick(
            group.clone(),
            name,
            read_for(draft, id, |d, id| d.attack.weapon == Some(id)),
            write_for(draft, id, |d, (), id| d.attack.weapon = Some(id)),
        )
        .note(note)
        .view()
    });
    let mut body = vec![
        page.form_note(),
        rows(vec![
            entry(
                "Name",
                "Trip",
                read(draft, |d| d.attack.name.clone()),
                write(draft, |d, text| d.attack.name = text),
            )
            .view(),
            step(
                ui("To hit", "Angriff"),
                read(draft, |d| d.attack.step),
                write(draft, |d, n| d.attack.step = n),
            )
            .view(),
            segments(
                "Hand",
                &["Primary hand", "Off hand"],
                read(draft, |d| d.attack.hand as usize),
                write(draft, |d, index| {
                    d.attack.hand = if index == 0 { Hand::Primary } else { Hand::Off };
                }),
            ),
        ]),
        rows_title(ui("Weapon", "Waffe")),
        rows(weapons.collect()),
    ];
    if known {
        let remove = move |_| {
            page.close_saved::<NamedDraft>();
            page.session.act("Named attack removed.", |all| {
                all.current.undo_roll(Source::Manual(id));
                all.current.roles_mut().manual.retain(|item| item.id != id);
            });
        };
        body.push(rows(vec![
            Row::act(
                ui("Remove this attack", "Diesen Angriff entfernen"),
                on(remove),
            )
            .view(),
        ]));
    }
    let title = if known {
        "Named attack"
    } else {
        "Add a named attack"
    };
    (page.sheets).form(words(title), ().into_any(), body, on(save))
}
