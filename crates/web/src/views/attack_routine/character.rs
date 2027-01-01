//! The character: its values, its feats and its ways to attack.

use super::*;
use crate::attack_routine::signed;
use crate::ui_language::use_ui_language;
use crate::views::tool::ui;

/// `BAB +6 · STR +4 · DEX +2`, with the monk level before it.
pub(super) fn values_line(sheet: &Worksheet) -> String {
    let level = match sheet.who.flurry {
        Flurry::None => String::new(),
        _ => format!("Monk {} · ", sheet.who.flurry_level()),
    };
    format!(
        "{level}BAB {} · STR {} · DEX {}",
        signed(sheet.base_attack()),
        signed(sheet.who.strength),
        signed(sheet.who.dexterity)
    )
}

/// The rows of the values. They also stand on the page until the reader has entered them.
pub(super) fn values(page: Page) -> AnyView {
    let language = use_ui_language();
    let sheet = page.session.sheet;
    let monk = read(sheet, |s| s.who.flurry != Flurry::None);
    let other = read(sheet, |s| s.who.flurry == Flurry::None);
    rows(vec![
        when(
            monk,
            vec![
                step(
                    ui("Monk level", "Mönchsstufe"),
                    read(sheet, |s| s.who.flurry_level()),
                    write(sheet, |s, n| s.who.monk_level = n),
                )
                .count(1, 20)
                .view(),
                step(
                    ui(
                        "Base attack, other classes",
                        "Grundangriffsbonus anderer Klassen",
                    ),
                    read(sheet, |s| s.who.other_bab),
                    write(sheet, |s, n| s.who.other_bab = n),
                )
                .from(0)
                .view(),
                fact(
                    ui("Base attack", "Grundangriffsbonus"),
                    read(sheet, |s| signed(s.base_attack())),
                ),
            ],
        ),
        when(
            other,
            vec![
                step(
                    ui("Base attack", "Grundangriffsbonus"),
                    read(sheet, |s| s.who.bab),
                    write(sheet, |s, n| s.who.bab = n),
                )
                .from(0)
                .view(),
            ],
        ),
        step(
            ui("Strength modifier", "Stärkemodifikator"),
            read(sheet, |s| s.who.strength),
            write(sheet, |s, n| s.who.strength = n),
        )
        .view(),
        step(
            ui("Dexterity modifier", "Geschicklichkeitsmodifikator"),
            read(sheet, |s| s.who.dexterity),
            write(sheet, |s, n| s.who.dexterity = n),
        )
        .view(),
        Row::open(ui("Size", "Größe"), page.opens(size_sheet))
            .value(derive(move || {
                sheet.with(|s| {
                    language
                        .get()
                        .text(s.who.size.label(), german_size(s.who.size))
                        .to_owned()
                })
            }))
            .view(),
    ])
}

pub(super) fn character_sheet(page: Page) -> AnyView {
    let language = use_ui_language();
    let sheet = page.session.sheet;
    // The list is seen now, also when nothing gets a tick.
    if !sheet.with_untracked(|s| s.who.has.seen) {
        sheet.update(|s| s.who.has.seen = true);
    }
    let mut feats: Vec<_> = [
        Feat::Power,
        Feat::Expertise,
        Feat::Aim,
        Feat::Rapid,
        Feat::Many,
    ]
    .into_iter()
    .map(|feat| {
        Row::switch(
            ui(
                feat.label(),
                match feat {
                    Feat::Power => "Heftiger Angriff",
                    Feat::Expertise => "Defensiver Kampf",
                    Feat::Aim => "Tödliche Zielgenauigkeit",
                    Feat::Rapid => "Schnelles Schießen",
                    Feat::Many => "Mehrfachschuss",
                },
            ),
            read_for(sheet, feat, |s, feat| s.who.has.feat(feat)),
            write_for(sheet, feat, |s, on, feat| {
                s.who.has.set_feat(feat, on);
                s.settle();
            }),
        )
        .view()
    })
    .collect();
    let naturals = read(sheet, Worksheet::has_naturals);
    let multiattack = Row::switch(
        ui("Multiattack", "Mehrfachangriff"),
        read(sheet, |s| s.who.multiattack),
        write(sheet, |s, on| s.who.multiattack = on),
    );
    feats.extend([
        when(naturals, vec![multiattack.view()]),
        Row::open(
            ui("Two-weapon feats", "Talente für den Kampf mit zwei Waffen"),
            page.opens(fighting_sheet),
        )
        .value(derive(move || {
            sheet.with(|s| {
                language
                    .get()
                    .text(s.who.fighting.label(), german_fighting(s.who.fighting))
                    .to_owned()
            })
        }))
        .view(),
        Row::switch(
            ui("3+ ranks in Acrobatics", "Mindestens 3 Ränge in Akrobatik"),
            read(sheet, |s| s.who.acrobatics),
            write(sheet, |s, on| s.who.acrobatics = on),
        )
        .view(),
    ]);
    let ways = vec![
        Row::switch(
            ui("Natural attacks", "Natürliche Angriffe"),
            naturals,
            write(sheet, |s, on| {
                s.who.has.natural = on;
                s.settle();
            }),
        )
        .view(),
        Row::open(
            ui("Flurry of blows", "Schlaghagel"),
            page.opens(flurry_sheet),
        )
        .value(derive(move || {
            sheet.with(|s| {
                language
                    .get()
                    .text(s.who.flurry.label(), german_flurry(s.who.flurry))
                    .to_owned()
            })
        }))
        .view(),
        Row::switch(
            ui("Spell Combat", "Zauberkampf"),
            read(sheet, |s| s.who.has.spell_combat),
            write(sheet, |s, on| {
                s.who.has.spell_combat = on;
                s.settle();
            }),
        )
        .view(),
    ];
    let body = vec![
        values(page),
        rows_title(ui("Feats and skills", "Talente und Fertigkeiten")),
        rows(feats),
        rows_title(ui("Ways to attack", "Angriffsarten")),
        rows(ways),
    ];
    (page.sheets).frame(
        words(ui("Character", "Charakter")),
        page.short_result(),
        body,
        page.sheets.done(),
    )
}

fn german_size(size: Size) -> &'static str {
    match size {
        Size::Fine => "Mini",
        Size::Diminutive => "Winzig",
        Size::Tiny => "Sehr klein",
        Size::Small => "Klein",
        Size::Medium => "Mittelgroß",
        Size::Large => "Groß",
        Size::Huge => "Riesig",
        Size::Gargantuan => "Gigantisch",
        Size::Colossal => "Kolossal",
    }
}

fn german_fighting(fighting: Fighting) -> &'static str {
    match fighting {
        Fighting::None => "Kein Talent",
        Fighting::Basic => "Kampf mit zwei Waffen",
        Fighting::Improved => "Verbesserter Kampf mit zwei Waffen",
        Fighting::Greater => "Mächtiger Kampf mit zwei Waffen",
    }
}

fn german_flurry(flurry: Flurry) -> &'static str {
    match flurry {
        Flurry::None => "Kein Schlaghagel",
        Flurry::Original => "Mönch",
        Flurry::Unchained => "Entfesselter Mönch",
    }
}

/// One of the values of the character, from a list with all of them.
struct Choices<T: 'static> {
    all: &'static [T],
    name: fn(T) -> &'static str,
    german: fn(T) -> &'static str,
    note: fn(T) -> String,
    get: fn(&Worksheet) -> T,
    set: fn(&mut Worksheet, T),
}

impl<T: Copy + PartialEq + Send + Sync + 'static> Choices<T> {
    fn view(self, page: Page) -> AnyView {
        let sheet = page.session.sheet;
        let Self {
            all,
            name,
            german,
            note,
            get,
            set,
        } = self;
        let group = own_id();
        let picks = all.iter().map(|&item| {
            Row::pick(
                group.clone(),
                ui(name(item), german(item)),
                derive(move || sheet.with(get) == item),
                on(move |()| sheet.update(|s| set(s, item))),
            )
            .value(note(item))
            .view()
        });
        rows(picks.collect())
    }
}

pub(super) fn size_sheet(page: Page) -> AnyView {
    let sizes = Choices {
        all: Size::ALL,
        name: Size::label,
        german: german_size,
        note: |size| match size {
            Size::Fine => "+8 to hit".into(),
            size => signed(size.attack()),
        },
        get: |s| s.who.size,
        set: |s, size| s.who.size = size,
    };
    let body = vec![sizes.view(page)];
    (page.sheets).frame(
        words(ui("Size", "Größe")),
        page.short_result(),
        body,
        page.sheets.back(),
    )
}

pub(super) fn fighting_sheet(page: Page) -> AnyView {
    let sheet = page.session.sheet;
    let feats = Choices {
        all: Fighting::ALL,
        name: Fighting::label,
        german: german_fighting,
        note: |_| String::new(),
        get: |s| s.who.fighting,
        set: |s, feat| s.who.fighting = feat,
    };
    let more = vec![
        Row::switch(
            ui("Double Slice", "Doppelschlag"),
            read(sheet, |s| s.who.double_slice),
            write(sheet, |s, on| s.who.double_slice = on),
        )
        .view(),
        Row::switch(
            ui("Shield Master", "Schildmeister"),
            read(sheet, |s| s.who.shield_master),
            write(sheet, |s, on| s.who.shield_master = on),
        )
        .view(),
    ];
    let body = vec![feats.view(page), rows(more)];
    let title = words(ui(
        "Two-weapon feats",
        "Talente für den Kampf mit zwei Waffen",
    ));
    (page.sheets).frame(title, page.short_result(), body, page.sheets.back())
}

pub(super) fn flurry_sheet(page: Page) -> AnyView {
    let classes = Choices {
        all: Flurry::ALL,
        name: Flurry::label,
        german: german_flurry,
        note: |_| String::new(),
        get: |s| s.who.flurry,
        set: |s, flurry| {
            s.who.flurry = flurry;
            s.settle();
        },
    };
    let body = vec![classes.view(page)];
    let title = words(ui("Flurry of blows", "Schlaghagel"));
    (page.sheets).frame(title, page.short_result(), body, page.sheets.back())
}
