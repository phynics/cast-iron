//! The character: its values, its feats and its ways to attack.

use super::*;
use crate::attack_routine::signed;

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
    let sheet = page.session.sheet;
    let monk = read(sheet, |s| s.who.flurry != Flurry::None);
    let other = read(sheet, |s| s.who.flurry == Flurry::None);
    rows(vec![
        when(
            monk,
            vec![
                step(
                    "Monk level",
                    read(sheet, |s| s.who.flurry_level()),
                    write(sheet, |s, n| s.who.monk_level = n),
                )
                .count(1, 20)
                .view(),
                step(
                    "Base attack, other classes",
                    read(sheet, |s| s.who.other_bab),
                    write(sheet, |s, n| s.who.other_bab = n),
                )
                .from(0)
                .view(),
                fact("Base attack", read(sheet, |s| signed(s.base_attack()))),
            ],
        ),
        when(
            other,
            vec![
                step(
                    "Base attack",
                    read(sheet, |s| s.who.bab),
                    write(sheet, |s, n| s.who.bab = n),
                )
                .from(0)
                .view(),
            ],
        ),
        step(
            "Strength modifier",
            read(sheet, |s| s.who.strength),
            write(sheet, |s, n| s.who.strength = n),
        )
        .view(),
        step(
            "Dexterity modifier",
            read(sheet, |s| s.who.dexterity),
            write(sheet, |s, n| s.who.dexterity = n),
        )
        .view(),
        Row::open("Size", page.opens(size_sheet))
            .value(read(sheet, |s| s.who.size.label().to_string()))
            .view(),
    ])
}

pub(super) fn character_sheet(page: Page) -> AnyView {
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
            feat.label(),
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
        "Multiattack",
        read(sheet, |s| s.who.multiattack),
        write(sheet, |s, on| s.who.multiattack = on),
    );
    feats.extend([
        when(naturals, vec![multiattack.view()]),
        Row::open("Two-weapon feats", page.opens(fighting_sheet))
            .value(read(sheet, |s| s.who.fighting.label().to_string()))
            .view(),
        Row::switch(
            "3+ ranks in Acrobatics",
            read(sheet, |s| s.who.acrobatics),
            write(sheet, |s, on| s.who.acrobatics = on),
        )
        .view(),
    ]);
    let ways = vec![
        Row::switch(
            "Natural attacks",
            naturals,
            write(sheet, |s, on| {
                s.who.has.natural = on;
                s.settle();
            }),
        )
        .view(),
        Row::open("Flurry of blows", page.opens(flurry_sheet))
            .value(read(sheet, |s| s.who.flurry.label().to_string()))
            .view(),
        Row::switch(
            "Spell Combat",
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
        rows_title("Feats and skills"),
        rows(feats),
        rows_title("Ways to attack"),
        rows(ways),
    ];
    (page.sheets).frame(
        words("Character"),
        page.short_result(),
        body,
        page.sheets.done(),
    )
}

/// One of the values of the character, from a list with all of them.
struct Choices<T: 'static> {
    group: &'static str,
    all: &'static [T],
    name: fn(T) -> &'static str,
    note: fn(T) -> String,
    get: fn(&Worksheet) -> T,
    set: fn(&mut Worksheet, T),
}

impl<T: Copy + PartialEq + Send + Sync + 'static> Choices<T> {
    fn view(self, page: Page) -> AnyView {
        let sheet = page.session.sheet;
        let Self {
            group,
            all,
            name,
            note,
            get,
            set,
        } = self;
        let picks = all.iter().map(|&item| {
            Row::pick(
                group,
                name(item),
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
        group: "size",
        all: Size::ALL,
        name: Size::label,
        note: |size| match size {
            Size::Fine => "+8 to hit".into(),
            size => signed(size.attack()),
        },
        get: |s| s.who.size,
        set: |s, size| s.who.size = size,
    };
    let body = vec![sizes.view(page)];
    (page.sheets).frame(words("Size"), page.short_result(), body, page.sheets.back())
}

pub(super) fn fighting_sheet(page: Page) -> AnyView {
    let sheet = page.session.sheet;
    let feats = Choices {
        group: "fighting",
        all: Fighting::ALL,
        name: Fighting::label,
        note: |_| String::new(),
        get: |s| s.who.fighting,
        set: |s, feat| s.who.fighting = feat,
    };
    let more = vec![
        Row::switch(
            "Double Slice",
            read(sheet, |s| s.who.double_slice),
            write(sheet, |s, on| s.who.double_slice = on),
        )
        .view(),
        Row::switch(
            "Shield Master",
            read(sheet, |s| s.who.shield_master),
            write(sheet, |s, on| s.who.shield_master = on),
        )
        .view(),
    ];
    let body = vec![feats.view(page), rows(more)];
    let title = words("Two-weapon feats");
    (page.sheets).frame(title, page.short_result(), body, page.sheets.back())
}

pub(super) fn flurry_sheet(page: Page) -> AnyView {
    let classes = Choices {
        group: "flurry",
        all: Flurry::ALL,
        name: Flurry::label,
        note: |_| String::new(),
        get: |s| s.who.flurry,
        set: |s, flurry| {
            s.who.flurry = flurry;
            s.settle();
        },
    };
    let body = vec![classes.view(page)];
    let title = words("Flurry of blows");
    (page.sheets).frame(title, page.short_result(), body, page.sheets.back())
}
