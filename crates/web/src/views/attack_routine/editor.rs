//! The form of one weapon. A new one comes from the library or is the reader's own.

use super::forms::Form;
use super::*;
use crate::views::tool::{move_ui, ui, words};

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
    /// The reader fills in a weapon of their own, and does not pick from the library.
    own: bool,
    /// What the reader picked, with the values that a choice in the form brings back.
    picked: Option<Found>,
    is_small: bool,
    /// Whether the other end of a double weapon is saved too.
    second: bool,
    /// Nobody has said yet what kind of weapon it is.
    asks_kind: bool,
    /// The name is still that of the library, so the enhancement goes into it.
    names: bool,
    /// The entry of the library whose page asked for this form.
    from: Option<EntryId>,
    /// Its values are still to come.
    waits: bool,
    next_extra_id: u32,
    /// The form as it opened, to tell whether there is input to lose.
    start: (Weapon, bool),
}

impl Draft {
    fn new(id: Option<WeaponId>, mut weapon: Weapon, hand: Option<Hand>) -> Self {
        for (index, item) in weapon.extra.iter_mut().enumerate() {
            item.id = index as u32 + 1;
        }
        let asks_kind = id.is_none() && weapon.natural.is_none();
        Self {
            open: true,
            id,
            next_extra_id: weapon.extra.len() as u32 + 1,
            start: (weapon.clone(), asks_kind),
            asks_kind,
            weapon,
            hand,
            uses: true,
            ..Self::default()
        }
    }

    /// A new weapon without values. A weapon that prints no critical has this one.
    fn blank(hand: Option<Hand>) -> Self {
        let weapon = Weapon {
            crit: CRITS[0].into(),
            natural: hand.is_none().then(Natural::default),
            ..Weapon::default()
        };
        Self::new(None, weapon, hand)
    }

    /// The form of a weapon whose page asks for it, before the weapon is read.
    fn arriving(from: EntryId) -> Self {
        Self {
            from: Some(from),
            waits: true,
            ..Self::blank(Some(Hand::Primary))
        }
    }

    /// The form as a pick fills it in.
    fn picked(found: Found, is_small: bool, hand: Option<Hand>) -> Self {
        Self {
            weapon: found.weapon(is_small),
            asks_kind: !found.states_kind,
            names: true,
            second: true,
            is_small,
            picked: Some(found),
            ..Self::blank(hand)
        }
    }

    /// Takes what the library states. Without values the form starts as every other new one.
    fn fill(&mut self, found: Option<Found>, is_small: bool) {
        let mut filled = match found {
            Some(found) => Self::picked(found, is_small, self.hand),
            None => Self::blank(self.hand),
        };
        // The reader has put in nothing yet.
        filled.start = (filled.weapon.clone(), filled.asks_kind);
        filled.from = self.from.take();
        *self = filled;
    }

    fn is_natural(&self) -> bool {
        self.weapon.natural.is_some()
    }

    /// Whether the reader can still choose where the weapon comes from.
    fn has_sources(&self) -> bool {
        self.id.is_none() && self.hand.is_some() && self.picked.is_none() && !self.is_natural()
    }

    fn shows_library(&self) -> bool {
        self.has_sources() && !self.own && !self.waits
    }

    /// Whether something else stands in place of the rows of the values.
    fn has_no_rows(&self) -> bool {
        self.waits || self.shows_library()
    }

    /// Whether a roll of the weapon can be shown: it has dice, and is of a known kind.
    fn is_ready(&self) -> bool {
        !self.weapon.base.trim().is_empty() && !self.asks_kind && !self.has_no_rows()
    }

    /// The other end of the weapon that the reader picked.
    fn second_end(&self) -> Option<Weapon> {
        let name = self.weapon.plain_name();
        self.picked.as_ref()?.second_end(self.is_small, name)
    }

    fn set_kind(&mut self, kind: Kind) {
        self.weapon.set_kind(kind);
        self.asks_kind = false;
    }

    fn set_small(&mut self, is_small: bool) {
        self.is_small = is_small;
        if let Some(picked) = &self.picked {
            self.weapon.base = picked.weapon(is_small).base;
        }
    }

    fn add_extra(&mut self) {
        let id = self.next_extra_id;
        self.next_extra_id += 1;
        self.weapon.extra.push(ExtraDamage {
            id,
            ..ExtraDamage::default()
        });
    }
}

/// The weapon as it is saved: without space around its text, and without empty rows.
fn tidy(mut weapon: Weapon) -> Weapon {
    for text in [&mut weapon.name, &mut weapon.base, &mut weapon.crit] {
        *text = text.trim().into();
    }
    (weapon.extra).retain(|entry| !entry.expression.trim().is_empty());
    weapon
}

impl Form for Draft {
    fn state(page: Page) -> RwSignal<Self> {
        page.draft
    }

    fn view(page: Page) -> AnyView {
        weapon_form(page)
    }

    fn is_open(&self) -> bool {
        self.open
    }

    fn set_open(&mut self, open: bool) {
        self.open = open;
    }

    fn is_changed(&self) -> bool {
        // An older record can hold an empty row or a space, which is no input of this form.
        let (weapon, asks_kind) = &self.start;
        self.asks_kind != *asks_kind || tidy(self.weapon.clone()) != tidy(weapon.clone())
    }

    fn name(&self) -> String {
        match self.weapon.name.trim() {
            "" if self.is_natural() => "Natural attack".into(),
            "" => "Weapon".into(),
            name => name.into(),
        }
    }

    fn stands(&self, sheet: &Worksheet) -> bool {
        self.id.is_none_or(|id| sheet.weapon(id).is_some())
    }

    fn is_like(&self, other: &Self) -> bool {
        (self.id, self.hand) == (other.id, other.hand)
            && (other.from.is_none() || self.from == other.from)
    }
}

impl Page {
    pub(super) fn add_weapon(self, hand: Option<Hand>, opener: Opener) {
        self.open_weapon(Draft::blank(hand), opener);
    }

    pub(super) fn edit_weapon(self, id: WeaponId, opener: Opener) {
        let weapon = (self.session.sheet).with_untracked(|s| s.weapon(id).cloned());
        if let Some(weapon) = weapon {
            self.open_weapon(Draft::new(Some(id), weapon, None), opener);
        }
    }

    fn open_weapon(self, draft: Draft, opener: Opener) {
        if untrack(|| self.session.keeper.is_ready()) {
            self.open_form(draft, opener);
        }
    }

    /// Fills the open form in from the library. Nothing is saved before Save.
    pub(super) fn pick(self, found: Found, is_small: bool) {
        // What the reader has typed for a weapon of their own makes room, and can come back.
        let typed = Draft {
            own: true,
            ..self.draft.get_untracked()
        };
        self.drop_input(typed);
        self.draft.update(|d| {
            *d = Draft::picked(found, is_small, d.hand);
        });
        self.sheets.to_top();
    }

    /// Opens the form for the weapon of the page that the reader comes from, or the one with input
    /// that was put away. It opens before the weapon is read, so that it has its history entry from
    /// the start.
    pub(super) fn arrive(self, weapon: EntryId) {
        let (session, draft) = (self.session, self.draft);
        self.sheets.take_page();
        self.open_form(Draft::arriving(weapon.clone()), None);
        let waits = move || draft.with_untracked(|d| d.open && d.waits);
        if !waits() {
            return;
        }
        let found = RwSignal::new(None);
        let library = crate::library::use_library();
        leptos::task::spawn_local(async move {
            let entry = library.weapon(&weapon).await.ok().flatten();
            found.try_set(Some(entry.and_then(Found::new)));
        });
        // The size of the character decides the dice, so the form waits for both reads.
        crate::views::util::effect(move || {
            if !session.keeper.is_ready() {
                // The page says what is wrong with the characters.
                if session.keeper.has_failed() && waits() {
                    self.sheets.close(Close::Done);
                }
                return;
            }
            let Some(found) = found.get() else { return };
            if waits() {
                let is_small = session.sheet.with_untracked(|s| takes_small(s.who.size));
                draft.update(|d| d.fill(found, is_small));
                self.sheets.to_top();
            }
        });
    }

    /// Goes on with a weapon that the library does not have. The text of the search is its name.
    pub(super) fn name_own(self, name: String, natural: bool) {
        self.draft.update(|d| {
            d.own = true;
            d.weapon.name = name;
            if natural {
                d.weapon.natural = Some(Natural::default());
                d.asks_kind = false;
            }
        });
        request_animation_frame(|| {
            focus_field(".tool-sheet:not([hidden]) input[aria-label=Damage]");
        });
    }

    /// The first roll with the weapon of the form.
    fn preview(self) -> Memo<Breakdown> {
        memo(move || {
            self.draft.with(|d| {
                if d.open && d.is_ready() {
                    (self.session.sheet).with(|s| s.preview(&d.weapon, d.id))
                } else {
                    Breakdown::default()
                }
            })
        })
    }

    /// What a row of the form does that opens a sheet over it. A press beside that sheet must not
    /// close the form below.
    fn opens_choice(self, view: fn(Page) -> AnyView) -> Callback<Opener> {
        on(move |opener| {
            self.sheets
                .open(Sheet::new(move || view(self)).asks(), opener)
        })
    }
}

/// The id of the row that asks for the kind.
const KIND: &str = "attack-kind";

/// The criticals that most weapons print. Another one is typed.
const CRITS: [&str; 5] = ["×2", "19–20/×2", "18–20/×2", "×3", "×4"];

fn weapon_form(page: Page) -> AnyView {
    let draft = page.draft;
    let submitted = RwSignal::new(false);
    let natural = move_ui("Natural attack", "Natürlicher Angriff");
    let edit = move_ui("Edit weapon", "Waffe bearbeiten");
    let add = move_ui("Add weapon", "Waffe hinzufügen");
    let title = derive(move || {
        draft
            .with(|d| match (d.id.is_some(), d.is_natural()) {
                (_, true) => natural(),
                (true, false) => edit(),
                (false, false) => add(),
            })
            .into()
    });
    let preview = page.preview();
    let result = derive(move || {
        if draft.with(Draft::is_ready) {
            preview.with(|math| format!("{} · {}", signed(math.bonus()), math.damage(false)))
        } else {
            String::new()
        }
    });
    let source = segments(
        ui("Where the weapon comes from", "Herkunft der Waffe"),
        &[
            ui("From the library", "Aus der Bibliothek"),
            ui("My own", "Eigene Waffe"),
        ],
        read(draft, |d| d.own as usize),
        write(draft, |d, index| d.own = index == 1),
    );
    let source = view! { <div class="tool-source">{source}</div> }.into_fresh();
    let stage = memo(move || draft.with(|d| (d.waits, d.shows_library())));
    let who = page.session;
    let character = fact(
        ui("Character", "Charakter"),
        derive(move || who.shown_name().unwrap_or_default()),
    );
    let body = vec![
        page.form_note(),
        when(
            derive(move || who.shown_name().is_some()),
            vec![rows(vec![character])],
        ),
        when(read(draft, |d| d.has_sources() && !d.waits), vec![source]),
        live(move || {
            match stage.get() {
            (true, _) => {
                view! { <p class="tool-note quick-wait" role="status">{words(ui("Loading weapon…", "Waffe wird geladen …"))}</p> }
                    .into_any()
            }
            (_, true) => picker::picker(page),
            _ => fields(page, preview, submitted),
        }
        }),
    ];
    let result = view! { <output aria-label=move_ui("Weapon preview", "Waffenvorschau")>{words(result)}</output> };
    let save = move |()| {
        // The Enter key of a phone hides its keyboard, and the list stays.
        if draft.with_untracked(Draft::has_no_rows) {
            page.sheets.focus_title();
        } else if page.save_weapon() {
            page.close_saved::<Draft>();
        } else {
            submitted.set(true);
            request_animation_frame(|| {
                if !focus_field(".tool-sheet:not([hidden]) [aria-invalid]") {
                    focus_id(KIND);
                }
            });
        }
    };
    (page.sheets).form(words(title), result.into_fresh(), body, on(save))
}

/// The rows of the values.
fn fields(page: Page, preview: Memo<Breakdown>, submitted: RwSignal<bool>) -> AnyView {
    let draft = page.draft;
    let message = move |get: fn(&Weapon) -> &str,
                        missing: (&'static str, &'static str),
                        unusual: fn(&Weapon) -> bool,
                        hint: (&'static str, &'static str)| {
        let missing = move_ui(missing.0, missing.1);
        let hint = move_ui(hint.0, hint.1);
        derive(move || {
            let submitted = submitted.get();
            draft.with(|d| {
                if submitted && get(&d.weapon).trim().is_empty() {
                    (missing(), true)
                } else if unusual(&d.weapon) {
                    (hint(), false)
                } else {
                    ("", false)
                }
            })
        })
    };
    let is_new_natural = draft.with_untracked(|d| d.id.is_none() && d.is_natural());
    let mut name = entry(
        "Name",
        if is_new_natural {
            ui("Claw", "Klaue")
        } else {
            ui("Longsword", "Langschwert")
        },
        read(draft, |d| d.weapon.name.clone()),
        write(draft, |d, text| {
            d.weapon.name = text;
            d.names = false;
        }),
    )
    .message(message(
        |w| &w.name,
        ("Enter a name.", "Gib einen Namen ein."),
        |_| false,
        ("", ""),
    ));
    if is_new_natural {
        name = name.first();
    }
    let base = entry(
        ui("Damage", "Schaden"),
        "1d6",
        read(draft, |d| d.weapon.base.clone()),
        write(draft, |d, text| d.weapon.base = text),
    )
    .message(message(
        |w| &w.base,
        (
            "Enter dice or a number.",
            "Gib einen Würfelausdruck oder eine Zahl ein.",
        ),
        Weapon::unusual_base,
        (
            "Usually dice or a number, such as 1d6.",
            "Üblich ist ein Würfelausdruck wie 1d6 oder eine Zahl.",
        ),
    ));
    let size = page.session.sheet;
    let has_size = move |choice: bool| {
        derive(move || {
            let own = size.with(|s| s.who.size);
            let picked = draft.with(|d| d.picked.as_ref().map(Found::has_sizes));
            own != Size::Medium && picked == Some(choice)
        })
    };
    let natural = read(draft, Draft::is_natural);
    let choose_kind = move_ui("Choose a kind.", "Wähle eine Art aus.");
    let list = rows(vec![
        step(
            ui("Enhancement", "Verbesserung"),
            read(draft, |d| d.weapon.enhancement),
            write(draft, |d, n| d.weapon.enhance(n, d.names)),
        )
        .from(0)
        .view(),
        when(
            read(draft, |d| d.weapon.family == Family::Composite),
            vec![
                step(
                    ui("Strength rating", "Stärkewert"),
                    read(draft, |d| d.weapon.rating),
                    write(draft, |d, n| d.weapon.rating = n),
                )
                .from(0)
                .view(),
            ],
        ),
        when(
            read(draft, |d| d.second_end().is_some()),
            vec![
                Row::switch(
                    ui("Second end too", "Auch das zweite Ende"),
                    read(draft, |d| d.second),
                    write(draft, |d, on| d.second = on),
                )
                .note(read(draft, |d| {
                    d.second_end().as_ref().map(weapon_line).unwrap_or_default()
                }))
                .view(),
            ],
        ),
        name.view(),
        when(
            has_size(true),
            vec![segments_noted(
                ui("Size", "Größe"),
                "",
                true,
                &["Small", "Medium"],
                read(draft, |d| !d.is_small as usize),
                write(draft, |d, index| d.set_small(index == 0)),
            )],
        ),
        when(has_size(false), vec![fact(ui("Size", "Größe"), "Medium")]),
        base.view(),
        Row::open(
            ui("Critical", "Kritischer Treffer"),
            page.opens_choice(crit_sheet),
        )
        .value(read(draft, |d| Breakdown::crit_of(&d.weapon.crit)))
        .view(),
        when(natural, natural_rows(draft)),
        when(
            derive(move || !natural.get()),
            vec![
                Row::open(ui("Kind", "Art"), page.opens_choice(kind_sheet))
                    .id(KIND.into())
                    .note(derive(move || {
                        let is_missing = submitted.get() && draft.with(|d| d.asks_kind);
                        if is_missing { choose_kind() } else { "" }.to_string()
                    }))
                    .value(read(draft, |d| {
                        if d.asks_kind {
                            "Choose".into()
                        } else {
                            d.weapon.kind().label().to_string()
                        }
                    }))
                    .calls(read(draft, |d| d.asks_kind))
                    .view(),
            ],
        ),
        Row::open(
            ui("Extra damage", "Zusätzlicher Schaden"),
            on(move |opener| {
                draft.update(|d| {
                    if d.weapon.extra.is_empty() {
                        d.add_extra();
                    }
                });
                page.opens_choice(extra_sheet).run(opener);
            }),
        )
        .value(read(draft, |d| {
            let extra = tidy(d.weapon.clone()).extra;
            let extra: Vec<_> = extra.iter().map(|e| e.expression.trim()).collect();
            match extra.len() {
                0 => "None".into(),
                _ => extra.join(" + "),
            }
        }))
        .view(),
        Row::open(ui("More", "Mehr"), page.opens_choice(more_sheet))
            .note(read(draft, |d| more_line(&d.weapon)))
            .view(),
    ]);
    let notes = live(move || {
        let notes = preview.with(|math| math.notes.clone()).into_iter();
        let notes: Vec<_> = notes
            .map(|note| view! { <p class="tool-note">{note}</p> })
            .collect();
        notes.into_any()
    });
    let uses = Row::switch(
        ui("Use it now", "Jetzt verwenden"),
        read(draft, |d| d.uses),
        write(draft, |d, on| d.uses = on),
    );
    let is_for_hand = read(draft, |d| {
        d.id.is_none() && d.hand.is_some() && !d.is_natural()
    });
    vec![
        list,
        notes,
        when(is_for_hand, vec![rows(vec![uses.view()])]),
    ]
    .into_any()
}

/// What only a natural attack has.
fn natural_rows(draft: RwSignal<Draft>) -> Vec<AnyView> {
    vec![
        segments_noted(
            ui("Type", "Typ"),
            "",
            true,
            &["Primary", "Secondary"],
            read(draft, |d| natural(d).secondary as usize),
            write(draft, |d, index| {
                set_natural(d, |n| n.secondary = index == 1);
            }),
        ),
        step(
            ui("Attacks", "Angriffe"),
            read(draft, |d| natural(d).attacks.into()),
            write(draft, |d, count| {
                set_natural(d, |n| n.attacks = count as u8);
            }),
        )
        .count(1, 9)
        .view(),
        step(
            ui("With a weapon", "Mit einer Waffe"),
            read(draft, |d| natural(d).with_weapon.into()),
            write(draft, |d, count| {
                set_natural(d, |n| n.with_weapon = count as u8);
            }),
        )
        .count(0, 9)
        .view(),
        Row::switch(
            ui("1½ × Strength", "1½ × Stärke"),
            read(draft, |d| d.weapon.natural_power),
            write(draft, |d, on| d.weapon.natural_power = on),
        )
        .view(),
    ]
}

/// What the sheet `More` holds that is not as usual.
fn more_line(weapon: &Weapon) -> String {
    let ability = |name, ability: Ability| match ability {
        Ability::Auto => String::new(),
        ability => format!("{name}: {}", ability.label()),
    };
    let bonus = |name, value| match value {
        0 => String::new(),
        value => format!("{name} {}", signed(value)),
    };
    let is_ranged = weapon.kind().is_ranged();
    let is = |on: bool, name: &'static str| if on { name } else { "" };
    let usual = weapon.family.projectile() || weapon.family == Family::Thrown;
    joined(&[
        &ability("To hit", weapon.attack),
        &ability("Damage", weapon.damage),
        &match weapon.scaling[weapon.default_use as usize] {
            Scaling::Auto => String::new(),
            share => format!("{} × Strength", share.label()),
        },
        is(
            usual != (weapon.default_use != Use::Melee),
            weapon.default_use.label(),
        ),
        is(
            is_ranged && weapon.handling != Handling::One,
            weapon.handling.label(),
        ),
        &bonus("To hit", weapon.other_attack),
        &bonus("Damage", weapon.other_damage),
        is(weapon.throwable && !is_ranged, "Made to be thrown"),
        is(weapon.is_monk(), "Monk weapon"),
        is(weapon.shield, "Shield bash"),
        is(weapon.power_damage_excluded, "No Power Attack damage"),
        is(weapon.deadly_aim_excluded, "No Deadly Aim damage"),
    ])
}

/// A sheet over the form.
fn choice_sheet(page: Page, title: &'static str, result: AnyView, body: Vec<AnyView>) -> AnyView {
    (page.sheets).frame(words(title), result, body, page.sheets.back())
}

fn kind_sheet(page: Page) -> AnyView {
    let draft = page.draft;
    let group = own_id();
    let pick = |&kind: &Kind| {
        Row::pick(
            group.clone(),
            kind.label(),
            read_for(draft, kind, |d, kind| {
                !d.asks_kind && d.weapon.kind() == kind
            }),
            write_for(draft, kind, |d, (), kind| d.set_kind(kind)),
        )
        .view()
    };
    let (melee, ranged) = Kind::ALL.split_at(Kind::Thrown as usize);
    let body = vec![
        rows(melee.iter().map(pick).collect()),
        rows(ranged.iter().map(pick).collect()),
    ];
    choice_sheet(page, "Kind", ().into_any(), body)
}

fn crit_sheet(page: Page) -> AnyView {
    let draft = page.draft;
    let group = own_id();
    let is_usual = |d: &Draft| CRITS.contains(&Breakdown::crit_of(&d.weapon.crit).as_str());
    let mut list: Vec<_> = CRITS
        .iter()
        .map(|&crit| {
            Row::pick(
                group.clone(),
                crit,
                read_for(draft, crit, |d, crit| {
                    Breakdown::crit_of(&d.weapon.crit) == crit
                }),
                write_for(draft, crit, |d, (), crit| d.weapon.crit = crit.into()),
            )
            .view()
        })
        .collect();
    let crit_hint = move_ui(
        "Usually a range and a multiplier, such as 19–20/×2.",
        "Üblich sind ein Bereich und ein Multiplikator, etwa 19–20/×2.",
    );
    let other = entry(
        ui("Other", "Sonstiges"),
        "15–20/×2",
        derive(move || {
            draft.with(|d| {
                if is_usual(d) {
                    String::new()
                } else {
                    d.weapon.crit.clone()
                }
            })
        }),
        write(draft, |d, text| d.weapon.crit = text),
    )
    .message(derive(move || {
        draft.with(|d| {
            if d.weapon.unusual_crit() {
                (crit_hint(), false)
            } else {
                ("", false)
            }
        })
    }));
    list.push(other.view());
    choice_sheet(page, "Critical", ().into_any(), vec![rows(list)])
}

fn extra_sheet(page: Page) -> AnyView {
    let draft = page.draft;
    let preview = page.preview();
    let result = derive(move || {
        if draft.with(Draft::is_ready) {
            preview.with(|math| math.damage(true))
        } else {
            String::new()
        }
    });
    let ids = read(draft, |d| {
        d.weapon.extra.iter().map(|extra| extra.id).collect()
    });
    let add = Row::act(
        ui("Add another", "Weiteren Eintrag hinzufügen"),
        on(move |_| draft.update(Draft::add_extra)),
    );
    let body = vec![
        keyed(ids, move |id| extra_rows(draft, id)),
        rows(vec![add.view()]),
    ];
    choice_sheet(page, "Extra damage", words(result), body)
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
    rows(vec![
        entry(
            "Damage",
            "1d6 fire",
            read_for(draft, id, |d, id| {
                find(d, id).map_or(String::new(), |extra| extra.expression.clone())
            }),
            write_for(draft, id, |d, text, id| {
                change(d, id, |extra| extra.expression = text);
            }),
        )
        .view(),
        segments(
            ui("When", "Wann"),
            &["Every hit", "Once per roll", "Conditional"],
            read_for(draft, id, |d, id| {
                find(d, id).map_or(0, |extra| extra.timing as usize)
            }),
            write_for(draft, id, |d, index: usize, id| {
                change(d, id, |extra| extra.timing = Timing::ALL[index]);
            }),
        ),
    ])
}

fn names<T: Copy>(all: &[T], label: fn(T) -> &'static str) -> Vec<&'static str> {
    all.iter().map(|&item| label(item)).collect()
}

/// What few weapons need. Its choices stand on the rows, so no other sheet opens over it.
fn more_sheet(page: Page) -> AnyView {
    let draft = page.draft;
    let switch = move |name: &'static str, get: fn(&Draft) -> bool, set: fn(&mut Draft, bool)| {
        Row::switch(name, read(draft, get), write(draft, set)).view()
    };
    let abilities = names(Ability::ALL, Ability::label);
    let uses = |count: usize| {
        let choices = &names(Use::ALL, Use::label)[..count];
        segments_noted(
            ui("Usual use", "Übliche Verwendung"),
            read(draft, |d| {
                if d.weapon.improvised(d.weapon.default_use) {
                    "−4 to hit".to_string()
                } else {
                    String::new()
                }
            }),
            count == 2,
            choices,
            read(draft, |d| d.weapon.default_use as usize),
            write(draft, |d, index: usize| {
                d.weapon.default_use = Use::ALL[index];
            }),
        )
    };
    let is_use = |is_projectile: bool| {
        read_for(draft, is_projectile, |d, is_projectile| {
            !d.is_natural() && d.weapon.family.projectile() == is_projectile
        })
    };
    let used = derive(move || {
        let id = draft.with(|d| d.id);
        let count = page.sequence.with(|s| {
            let rolls = s.rows.iter();
            rolls.filter(|row| id.is_some() && row.weapon == id).count()
        });
        match count {
            0 => String::new(),
            1 => "Used in 1 roll".into(),
            _ => format!("Used in {count} rolls"),
        }
    });
    let list = rows(vec![
        segments(
            ui("Ability to hit", "Attribut für Angriff"),
            &abilities,
            read(draft, |d| d.weapon.attack as usize),
            write(draft, |d, index: usize| {
                d.weapon.attack = Ability::ALL[index]
            }),
        ),
        segments(
            ui("Ability to damage", "Attribut für Schaden"),
            &abilities,
            read(draft, |d| d.weapon.damage as usize),
            write(draft, |d, index: usize| {
                d.weapon.damage = Ability::ALL[index]
            }),
        ),
        segments(
            ui("Share of Strength", "Anteil des Stärkemodifikators"),
            &names(Scaling::ALL, Scaling::label),
            read(draft, |d| {
                d.weapon.scaling[d.weapon.default_use as usize] as usize
            }),
            write(draft, |d, index: usize| {
                d.weapon.scaling[d.weapon.default_use as usize] = Scaling::ALL[index];
            }),
        ),
        when(is_use(false), vec![uses(2)]),
        when(is_use(true), vec![uses(3)]),
        when(
            read(draft, |d| !d.is_natural() && d.weapon.kind().is_ranged()),
            vec![segments(
                ui("Handedness", "Waffenführung"),
                &names(Handling::ALL, Handling::label),
                read(draft, |d| d.weapon.handling as usize),
                write(draft, |d, index: usize| {
                    d.weapon.handling = Handling::ALL[index];
                }),
            )],
        ),
        step(
            ui("Other to hit", "Sonstige Angriffsboni"),
            read(draft, |d| d.weapon.other_attack),
            write(draft, |d, n| d.weapon.other_attack = n),
        )
        .view(),
        step(
            ui("Other damage", "Sonstiger Schaden"),
            read(draft, |d| d.weapon.other_damage),
            write(draft, |d, n| d.weapon.other_damage = n),
        )
        .view(),
        when(
            read(draft, |d| !d.is_natural()),
            vec![
                when(
                    read(draft, |d| !d.weapon.kind().is_ranged()),
                    vec![switch(
                        "Made to be thrown",
                        |d| d.weapon.throwable,
                        |d, on| d.weapon.throwable = on,
                    )],
                ),
                switch(
                    "Monk weapon",
                    |d| d.weapon.is_monk(),
                    |d, on| d.weapon.set_monk(on),
                ),
                switch(
                    "Shield bash",
                    |d| d.weapon.shield,
                    |d, on| d.weapon.shield = on,
                ),
            ],
        ),
        switch(
            "No Power Attack damage",
            |d| d.weapon.power_damage_excluded,
            |d, on| d.weapon.power_damage_excluded = on,
        ),
        when(
            read(draft, |d| {
                d.weapon.deadly_aim_excluded || d.weapon.kind().is_ranged() || d.weapon.throwable
            }),
            vec![switch(
                "No Deadly Aim damage",
                |d| d.weapon.deadly_aim_excluded,
                |d, on| d.weapon.deadly_aim_excluded = on,
            )],
        ),
    ]);
    let copy = move |_| {
        draft.update(|d| {
            d.id = None;
            d.weapon.name.push_str(" (copy)");
        });
        page.sheets.close(Close::Done);
    };
    let remove = move |_| {
        let known = draft.with_untracked(|d| d.id.map(|id| (id, d.start.0.name.clone())));
        let Some((id, name)) = known else { return };
        draft.set(Draft::default());
        page.sheets.close_two(Close::Done);
        page.session.act(&format!("{name} removed."), |all| {
            all.current.weapons.retain(|(key, _)| *key != id);
        });
    };
    let known = when(
        read(draft, |d| d.id.is_some()),
        vec![rows(vec![
            Row::act(ui("Duplicate", "Duplizieren"), on(copy)).view(),
            Row::act(ui("Remove weapon", "Waffe entfernen"), on(remove))
                .note(used)
                .view(),
        ])],
    );
    choice_sheet(page, "More", ().into_any(), vec![list, known])
}

impl Page {
    /// Puts the weapon of the form into the worksheet. Returns false when a value is missing.
    fn save_weapon(self) -> bool {
        let draft = self.draft.get_untracked();
        let second = draft.second_end().filter(|_| draft.second);
        let Draft {
            id,
            weapon,
            hand,
            uses,
            asks_kind,
            ..
        } = draft;
        let weapon = tidy(weapon);
        if weapon.name.is_empty() || weapon.base.is_empty() || asks_kind {
            return false;
        }
        let hand = hand.filter(|_| id.is_none() && uses && weapon.natural.is_none());
        self.session.sheet.update(|s| {
            let first = s.save_weapon(id, weapon);
            let second = second.map(|weapon| s.save_weapon(None, weapon));
            match hand {
                Some(Hand::Primary) => {
                    s.who.primary = Some(first);
                    s.who.off = second.or(s.who.off);
                }
                // The end in the off hand is the light one.
                Some(Hand::Off) => s.who.off = Some(second.unwrap_or(first)),
                None => {}
            }
            s.settle();
        });
        true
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_form_opens_a_saved_weapon_without_a_change() {
        let raw = include_str!("../../attack_routine/version-1.2.0.json");
        let saved = crate::attack_routine::saved::SavedCharacters::parse(raw).unwrap();
        let sheet = Roster::default().restore(saved).current;
        for (id, weapon) in &sheet.weapons {
            let draft = Draft::new(Some(*id), weapon.clone(), None);
            assert!(!draft.is_changed() && !draft.asks_kind && !draft.has_sources());
        }
    }

    #[test]
    fn a_form_from_the_page_of_a_weapon_has_input_after_a_change() {
        let id = |id: &str| EntryId::parse(id).unwrap();
        let json = r#"{"id":"ref/eq-weapon/club","title":"Club","weapon":{"class":"one-handed","damage":[{"size":"medium","ends":["1d6"]}],"critical":[{"from":20,"multiplier":2}]}}"#;
        let club = Found::new(serde_json::from_str(json).unwrap());
        let mut draft = Draft::arriving(id("ref/eq-weapon/club"));
        assert!(!draft.shows_library() && !draft.is_ready() && !draft.is_changed());
        draft.fill(club, false);
        assert!(draft.is_ready() && !draft.is_changed() && draft.weapon.name == "Club");
        draft.weapon.enhance(1, true);
        assert!(draft.is_changed());
        // The page of another weapon asks for another form. A new weapon in the tool does not.
        assert!(draft.is_like(&Draft::arriving(id("ref/eq-weapon/club"))));
        assert!(!draft.is_like(&Draft::arriving(id("ref/eq-weapon/dagger"))));
        assert!(draft.is_like(&Draft::blank(Some(Hand::Primary))));
        // An entry that states no weapon leaves the choice to the reader.
        let mut draft = Draft::arriving(id("ref/feat/dodge"));
        draft.fill(None, false);
        assert!(draft.shows_library() && !draft.is_changed());
    }

    #[test]
    fn a_new_weapon_has_to_have_a_kind() {
        let mut draft = Draft::blank(Some(Hand::Primary));
        assert!(draft.shows_library() && draft.asks_kind && !draft.is_changed());
        draft.own = true;
        draft.weapon.base = "1d6".into();
        assert!(!draft.is_ready());
        // Every weapon starts as a one-handed one, and that is no answer yet.
        draft.weapon.base.clear();
        draft.set_kind(Kind::One);
        assert!(draft.is_changed());
        // An open row for extra damage is no input.
        let mut natural = Draft::blank(None);
        natural.add_extra();
        assert!(!natural.asks_kind && !natural.has_sources() && !natural.is_changed());
    }

    #[test]
    fn back_keeps_a_changed_form_and_cancel_drops_it() {
        let sheet = Worksheet::default();
        let new = || {
            let mut draft = Draft::new(None, Weapon::default(), Some(Hand::Primary));
            draft.set_open(true);
            draft
        };
        let mut draft = new();
        draft.put_away(Close::Back);
        assert!(!draft.is_kept(&sheet));

        for (how, kept) in [(Close::Back, true), (Close::Done, false)] {
            let mut draft = new();
            draft.weapon.name = "Longsword".into();
            assert!(!draft.is_kept(&sheet));
            draft.put_away(how);
            assert_eq!(draft.is_kept(&sheet), kept);
            assert_eq!(draft.name() == "Longsword", kept);
        }

        // The edit of a weapon that is gone has nowhere to go, and it is not the form of another.
        let mut sheet = sheet;
        let id = sheet.add_weapon(Weapon::default());
        let mut draft = Draft::new(Some(id), Weapon::default(), None);
        draft.weapon.enhancement = 1;
        draft.put_away(Close::Back);
        assert!(draft.is_kept(&sheet));
        assert!(!draft.is_like(&new()));
        sheet.weapons.clear();
        assert!(!draft.is_kept(&sheet));
    }
}
