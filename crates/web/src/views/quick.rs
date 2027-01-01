//! The Tools page (`#/quick`): one row for each tool, with the saved work of the tool on the right,
//! and one for each group of Quick reference.

use crate::library::use_library;
use crate::quick_reference::{GROUPS, Place};
use crate::route::Route;
use crate::views::fresh::IntoFresh;
use crate::views::tool::{Row, derive, on, rows};
use crate::views::tool::{ui, words};
use crate::views::{
    attack_routine, encounter, fractional_bonuses,
    quick_reference::{group_heading, is_here},
    spellcasting,
};
use leptos::prelude::*;

#[component]
pub fn Quick() -> impl IntoView {
    crate::views::tool::title("Tools", "Werkzeuge");
    let library = use_library();
    let attack = expect_context::<attack_routine::Session>();
    let casting = expect_context::<spellcasting::Session>();
    let fractional = expect_context::<fractional_bonuses::Session>();
    let encounter = expect_context::<encounter::Session>();
    attack.refresh_on_mount();
    casting.refresh_on_mount();
    fractional.refresh_on_mount();
    encounter.refresh_on_mount();
    let link = |name, route: Route| Row::link(name, route.href());
    // Dice keeps nothing.
    let tools = [
        link(ui("Attack routine", "Angriffsfolge"), Route::AttackRoutine)
            .value(derive(move || attack.main_weapon())),
        link(ui("Dice", "Würfel"), Route::Dice),
        link(ui("Spellcasting", "Zauberbogen"), Route::Spellcasting)
            .value(derive(move || casting.short().unwrap_or_default()))
            .click(on(|event| {
                spellcasting::handle_table_link(&event, &Route::Spellcasting)
            })),
        link(
            ui("Fractional bonuses", "Anteilige Boni"),
            Route::FractionalBonuses,
        )
        .value(derive(move || fractional.short())),
        link(ui("Encounter", "Begegnung"), Route::Encounter)
            .value(derive(move || encounter.short())),
    ];
    // A group whose rules the library does not hold has no row.
    let groups: Vec<_> = GROUPS
        .iter()
        .enumerate()
        .filter(|(_, group)| group.rules.iter().any(|rule| is_here(&library, rule)))
        .map(|(index, group)| {
            let place = Place::of_group(index);
            link(group_heading(group.heading), Route::QuickReference(place)).view()
        })
        .collect();
    let reference = (!groups.is_empty()).then(|| {
        view! {
            <section aria-labelledby="tools-reference">
                <h2 id="tools-reference">{words(ui("Quick reference", "Kurzübersicht"))}</h2>
                {rows(groups)}
            </section>
        }
    });
    view! {
        <div class="wide tool-page tools-page">
            <h1>{words(ui("Tools", "Werkzeuge"))}</h1>
            <div class="tools-view">
                {rows(tools.map(Row::view).into())}
                {reference}
            </div>
        </div>
    }
    .into_fresh()
}
