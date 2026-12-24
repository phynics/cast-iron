//! The character: its values, its feats and its ways to attack.

use super::rows::*;
use super::sheet::*;
use super::*;
use crate::attack_routine::signed;

/// The rows of the values. They also stand on the page until the reader has entered them.
pub(super) fn values(page: Page) -> AnyView {
    let sheet = page.session.sheet;
    let monk = Memo::new(move |_| sheet.with(|s| s.who.flurry != Flurry::None));
    view! {
        <div class="tool-rows">
            {move || if monk.get() {
                view! {
                    <Step name="Monk level" min=1 max=20 has_sign=false value=read(sheet, |s| s.who.flurry_level())
                        set=write(sheet, |s, n| s.who.monk_level = n) />
                    <Step name="Base attack, other classes" min=0 value=read(sheet, |s| s.who.other_bab)
                        set=write(sheet, |s, n| s.who.other_bab = n) />
                    <div class="tool-row">
                        <span class="tool-row-name">"Base attack"</span>
                        <span class="tool-row-value">{move || sheet.with(|s| signed(s.base_attack()))}</span>
                    </div>
                }.into_any()
            } else {
                view! {
                    <Step name="Base attack" min=0 value=read(sheet, |s| s.who.bab) set=write(sheet, |s, n| s.who.bab = n) />
                }.into_any()
            }}
            <Step name="Strength modifier" value=read(sheet, |s| s.who.strength) set=write(sheet, |s, n| s.who.strength = n) />
            <Step name="Dexterity modifier" value=read(sheet, |s| s.who.dexterity) set=write(sheet, |s, n| s.who.dexterity = n) />
            <Row name="Size" value=read(sheet, |s| s.who.size.label().to_string())
                press=Callback::new(move |opener| page.sheets.open(Sheet::Size, opener)) />
        </div>
    }
    .into_any()
}

pub(super) fn character_sheet(page: Page) -> AnyView {
    let sheet = page.session.sheet;
    // The list is seen now, also when nothing gets a tick.
    if !sheet.with_untracked(|s| s.who.has.seen) {
        sheet.update(|s| s.who.has.seen = true);
    }
    let feats = [
        Feat::Power,
        Feat::Expertise,
        Feat::Aim,
        Feat::Rapid,
        Feat::Many,
    ]
    .map(|feat| {
        view! {
            <Switch name=feat.label() value=read(sheet, move |s| s.who.has.feat(feat))
                set=write(sheet, move |s, on| { s.who.has.set_feat(feat, on); s.settle(); }) />
        }
    })
    .collect_view();
    let naturals = Memo::new(move |_| sheet.with(Worksheet::has_naturals));
    let body = view! {
        {values(page)}
        <h3 class="tool-rows-title">"Feats"</h3>
        <div class="tool-rows">
            {feats}
            {move || naturals.get().then(|| view! {
                <Switch name="Multiattack" value=read(sheet, |s| s.who.multiattack) set=write(sheet, |s, on| s.who.multiattack = on) />
            })}
            <Switch name="3+ ranks in Acrobatics" value=read(sheet, |s| s.who.acrobatics) set=write(sheet, |s, on| s.who.acrobatics = on) />
            <Row name="Two-weapon feats" value=read(sheet, |s| s.who.fighting.label().to_string())
                press=Callback::new(move |opener| page.sheets.open(Sheet::Fighting, opener)) />
        </div>
        <h3 class="tool-rows-title">"Ways to attack"</h3>
        <div class="tool-rows">
            <Switch name="Natural attacks" value=naturals
                set=write(sheet, |s, on| { s.who.has.natural = on; s.settle(); }) />
            <Row name="Flurry of blows" value=read(sheet, |s| s.who.flurry.label().to_string())
                press=Callback::new(move |opener| page.sheets.open(Sheet::Flurry, opener)) />
            <Switch name="Spell Combat" value=read(sheet, |s| s.who.has.spell_combat)
                set=write(sheet, |s, on| { s.who.has.spell_combat = on; s.settle(); }) />
        </div>
    };
    frame("Character", page.short_result(), body, done(page))
}

/// A list of all values of a choice.
fn choices<T: Copy + PartialEq + Send + Sync + 'static>(
    page: Page,
    group: &'static str,
    all: &'static [T],
    name: fn(T) -> &'static str,
    note: fn(T) -> String,
    get: fn(&Worksheet) -> T,
    set: fn(&mut Worksheet, T),
) -> AnyView {
    let sheet = page.session.sheet;
    let rows = all
        .iter()
        .map(|&item| {
            view! {
                <Pick group=group name=name(item) value=note(item) checked=read(sheet, move |s| get(s) == item)
                    pick=write(sheet, move |s, ()| set(s, item)) />
            }
        })
        .collect_view();
    view! { <div class="tool-rows">{rows}</div> }.into_any()
}

pub(super) fn size_sheet(page: Page) -> AnyView {
    let note = |size: Size| match size {
        Size::Fine => "+8 to hit".into(),
        size => signed(size.attack()),
    };
    let rows = choices(
        page,
        "size",
        Size::ALL,
        Size::label,
        note,
        |s| s.who.size,
        |s, size| s.who.size = size,
    );
    frame("Size", page.short_result(), rows, back(page))
}

pub(super) fn fighting_sheet(page: Page) -> AnyView {
    let sheet = page.session.sheet;
    let body = view! {
        {choices(page, "fighting", Fighting::ALL, Fighting::label, |_| String::new(), |s| s.who.fighting, |s, feat| s.who.fighting = feat)}
        <div class="tool-rows">
            <Switch name="Double Slice" value=read(sheet, |s| s.who.double_slice) set=write(sheet, |s, on| s.who.double_slice = on) />
            <Switch name="Shield Master" value=read(sheet, |s| s.who.shield_master) set=write(sheet, |s, on| s.who.shield_master = on) />
        </div>
    };
    frame("Two-weapon feats", page.short_result(), body, back(page))
}

pub(super) fn flurry_sheet(page: Page) -> AnyView {
    let rows = choices(
        page,
        "flurry",
        Flurry::ALL,
        Flurry::label,
        |_| String::new(),
        |s| s.who.flurry,
        |s, flurry| {
            s.who.flurry = flurry;
            s.settle();
        },
    );
    frame("Flurry of blows", page.short_result(), rows, back(page))
}
