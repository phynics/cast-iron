//! The levels: a row for each prepared slot, known spell and replacement, with the one thing that a
//! press does.

use super::numbers::level_id;
use super::spell::Act;
use super::*;
use crate::ui_language::{UiLanguage, use_ui_language};
use crate::views::tool::{ui, words};

pub(super) fn levels(page: Page) -> AnyView {
    let numbers = page.of(|sheet| {
        let numbers = sheet.numbers().into_iter().filter(|number| *number > 0);
        numbers.map(u32::from).collect::<Vec<_>>()
    });
    view! {
        {keyed(numbers, move |number| level(page, number as u8))}
        {cantrips(page)}
    }
    .into_any()
}

/// The classes that have something at a level.
fn classes_at(page: Page, number: u8) -> Signal<Vec<u32>> {
    page.of(move |sheet| {
        let here = sheet.classes.iter();
        let here = here.filter(|class| sheet.is_at(class, number));
        here.map(|class| class.id).collect()
    })
}

fn level(page: Page, number: u8) -> AnyView {
    let several = page.of(Worksheet::is_multiclass);
    let language = use_ui_language();
    view! {
        <section class="cast-level" aria-labelledby=level_id(number) data-several=move || several.get().then_some("")>
            <h2 id=level_id(number) tabindex="-1">{move || level_name_in(number, language.get())}</h2>
            {keyed(classes_at(page, number), move |class_id| group(page, class_id, number))}
        </section>
    }
    .into_fresh()
}

/// The slots or spells of one class at a level.
fn group(page: Page, class_id: u32, number: u8) -> AnyView {
    let session = page.session;
    let name = page.class_label(class_id);
    let language = use_ui_language();
    let one_name = move || {
        let class = name.get();
        let class = if class.is_empty() {
            class
        } else {
            format!("{class}, ")
        };
        format!("{class}{}", level_name_in(number, language.get()))
    };
    // Share the slot summary type with the numbers at the top of the worksheet.
    let pool = page.of(move |sheet| {
        if sheet.class_is_individual(class_id, number) {
            return None;
        }
        sheet.slots(class_id, number)
    });
    let is_whole = derive(move || pool.get().is_none_or(|slots| slots.left == slots.total));
    let is_full = derive(move || pool.get().is_none_or(|slots| slots.left == 0));
    let restore = move |()| {
        let restore = Change::Restore {
            class_id: Some(class_id),
            number,
            key: 0,
        };
        if !is_whole.get_untracked() && session.change(restore) {
            let language = language.get_untracked();
            let done = match language {
                UiLanguage::English => format!("{} slot restored", ordinal(number)),
                UiLanguage::German => format!("Zauberplatz des {number}. Grades wiederhergestellt"),
            };
            session.say(page.left(done, class_id, number, language));
        }
    };
    // For a spell that has no row, and for a class whose spells the reader did not enter.
    let use_one = move |()| {
        if !is_full.get_untracked() && session.change(Change::ExpendPool { class_id, number }) {
            let language = language.get_untracked();
            let done = match language {
                UiLanguage::English => format!("{} slot used", ordinal(number)),
                UiLanguage::German => format!("Zauberplatz des {number}. Grades verbraucht"),
            };
            session.say(page.left(done, class_id, number, language));
        }
    };
    let open = move |event: web_sys::MouseEvent| {
        prepare::open_level(page, class_id, number, pressed(&event));
    };
    let keys = page.row_keys(class_id, number);
    let known = page.of(move |sheet| page.known(sheet, class_id, number, language.get()));
    let swaps = page.of(move |sheet| {
        let swaps = sheet.replacements(class_id, number);
        swaps.iter().map(|swap| swap.key).collect::<Vec<_>>()
    });
    let empty = derive(move || keys.with(Vec::is_empty));
    let target = move |key, replaces| Target {
        class_id,
        number,
        key,
        replaces,
    };
    // A signed button where the words have no room. It stays while it can do nothing, so that a press
    // moves nothing and keeps the focus.
    let count = |name: (&'static str, &'static str),
                 sign: &'static str,
                 idle: Signal<bool>,
                 press: Callback<()>| {
        let language = use_ui_language();
        let label = move || language.get().text(name.0, name.1);
        view! {
            <button type="button" class="text-btn cast-count" hidden=move || pool.get().is_none()
                aria-disabled=move || idle.get().then_some("true")
                aria-label=move || format!("{}, {}", label(), one_name()) on:click=move |_| press.run(())>
                <span>{label}</span><span aria-hidden="true">{sign}</span>
            </button>
        }
        .into_fresh()
    };
    let change = move || {
        let name = one_name();
        match language.get() {
            UiLanguage::English => format!("Change {name}"),
            UiLanguage::German => format!("{name} ändern"),
        }
    };
    view! {
        <div class="cast-group">
            <div class="cast-group-head">
                <h3 hidden=move || name.with(String::is_empty)>{words(name)}</h3>
                {count(("Use one", "Einen verbrauchen"), "−", is_full, on(use_one))}
                {count(("Restore one", "Einen wiederherstellen"), "+", is_whole, on(restore))}
                <button type="button" class="text-btn"
                    aria-label=change on:click=open>{words(ui("Change", "Ändern"))}</button>
            </div>
            <p class="tool-note">{words(known)}</p>
            <div class="tool-rows">
                {keyed(keys, move |key| row(page, target(key, false)))}
                {keyed(swaps, move |key| row(page, target(key, true)))}
                {when(empty, vec![prepare::choose(page, class_id, number)])}
            </div>
        </div>
    }
    .into_fresh()
}

/// The id of the button that casts, which takes the focus when what stands below it goes away.
fn cast_id(target: Target) -> String {
    let kind = if target.replaces { "swap" } else { "slot" };
    let Target {
        class_id,
        number,
        key,
        ..
    } = target;
    format!("cast-{kind}-{class_id}-{number}-{key}")
}

/// A slot, a known spell or a replacement: its name, which opens the rules, and what a press does.
/// Every state is in the same elements, so a press moves nothing and keeps the focus.
fn row(page: Page, target: Target) -> AnyView {
    let session = page.session;
    let title = page.title_of(target);
    let note = page.note_of(target);
    let description = own_id();
    let effect = page.of(move |sheet| {
        if target.replaces || !sheet.class_is_individual(target.class_id, target.number) {
            return String::new();
        }
        page.spell_in(sheet, target)
            .map(|id| page.spell_effect(&id))
            .unwrap_or_default()
    });
    let act = page.act_of(target);
    let open = move |event: web_sys::MouseEvent| {
        let opener = pressed(&event);
        if session.with(|sheet| page.spell_in(sheet, target).is_none()) == Some(true) {
            page.press(target, opener, true);
        } else {
            page.open_spell(target, opener);
        }
    };
    let button = (target.number > 0).then(|| {
        let press = move |event: web_sys::MouseEvent| {
            page.press(target, pressed(&event), true);
        };
        let language = use_ui_language();
        let action = move || {
            let action = act.get();
            language.get().text(action.label(), match action {
                Act::Free => "",
                Act::Cast(_) | Act::Full => "Wirken",
                Act::Restore => "Wiederherstellen",
                Act::Prepare => "Vorbereiten",
            })
        };
        let more = move || match act.get() {
            Act::Cast(level) if level != target.number => match language.get() {
                UiLanguage::English => format!("{} slot", ordinal(level)),
                UiLanguage::German => format!("Zauberplatz des {level}. Grades"),
            },
            Act::Full => language.get().text("No slot left", "Kein Zauberplatz frei").into(),
            _ => String::new(),
        };
        let giving = move || page.giving.get() == Some(target);
        view! {
            <button type="button" class="cast-act" id=cast_id(target)
                data-act=move || act.get().label()
                aria-disabled=move || (act.get() == Act::Full).then_some("true")
                aria-expanded=move || (target.replaces && page.wide.get()).then(|| giving().to_string())
                aria-label=move || {
                    let more = more();
                    let name = format!("{} {}", action(), title.get());
                    if more.is_empty() { name } else { format!("{name}, {more}") }
                }
                on:click=press>
                <span>{action}</span>
                <small>{more}</small>
            </button>
        }
        .into_fresh()
    });
    let gives = target.replaces.then(|| {
        live(move || {
            if page.giving.get() != Some(target) {
                return ().into_any();
            }
            let done = move || {
                page.giving.set(None);
                focus_id(&cast_id(target));
            };
            let head = view! { <p class="cast-give-head">{words(ui("Give up", "Aufgeben"))}</p> };
            view! { <div class="cast-give">{head}{spell::to_give(page, target, on(move |()| done()))}</div> }
                .into_fresh()
        })
    });
    view! {
        <div class="tool-row cast-row" data-act=move || act.get().label()>
            <button type="button" class="tool-row-name" aria-describedby=description on:click=open>
                {words(title)}<small>{words(note)}</small>
                <small id=description.clone() aria-hidden="true">{words(effect)}</small>
            </button>
            {button}
        </div>
        {gives}
    }
    .into_fresh()
}

/// The cantrips, which cost nothing, behind one line.
fn cantrips(page: Page) -> AnyView {
    let names = page.of(|sheet| {
        let rows = sheet.level(0).into_iter().flat_map(|level| &level.rows);
        rows.filter_map(|row| row.spell.clone()).collect::<Vec<_>>()
    });
    let line = derive(move || {
        names.with(|names| {
            let titles = names.iter().take(2).map(|id| page.title(id));
            let mut titles: Vec<_> = titles.collect();
            let more = names.len().saturating_sub(2);
            if more > 0 {
                titles.push(format!("{more} more"));
            }
            join(&titles)
        })
    });
    let groups = move |class_id| group(page, class_id, 0);
    let any = page.of(|sheet| sheet.level(0).is_some());
    let several = page.of(Worksheet::is_multiclass);
    let content = view! {
        <div class="cast-level cast-cantrips" data-several=move || several.get().then_some("")>
            {keyed(classes_at(page, 0), groups)}
        </div>
    };
    when(
        any,
        vec![fold(
            ui("Cantrips", "Zaubertricks"),
            line,
            false,
            vec![content.into_fresh()],
        )],
    )
}

/// `Light, Virtue and 2 more`
fn join(names: &[String]) -> String {
    match names {
        [] => "None".into(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_of_cantrips_names_two() {
        let names = |names: &[&str]| join(&names.iter().map(|n| n.to_string()).collect::<Vec<_>>());
        assert_eq!(names(&[]), "None");
        assert_eq!(names(&["Light"]), "Light");
        assert_eq!(
            names(&["Light", "Virtue", "2 more"]),
            "Light, Virtue and 2 more"
        );
    }
}
