//! Choosing an animal form and using it at the table (#1231).

use crate::facets::facet_label;
use crate::forms::Spell;
use crate::library::{Library, use_library};
use crate::list_filter::{FacetValue, Names, RowFacets, needle};
use crate::route::{ListSort, Route, use_route};
use crate::views::browse::focus_heading_later;
use crate::views::categories::CREATURE_SIZE_MENU;
use crate::views::crumbs::{Crumb, Crumbs};
use crate::views::filter_menu::{MenuSpec, MenuState, one_open};
use crate::views::list_controls::{Controls, menu};
use crate::views::live_list::{Facets, RouteWith};
use crate::views::name_filter::{FILTER_BY_NAME, name_field};
use crate::views::util::{Shared, local_resource, set_title, sort_key};
use cast_iron_schema::EntryId;
use cast_iron_schema::forms::AnimalForm;
use leptos::prelude::*;

pub fn choose(id: &EntryId) -> Option<AnyView> {
    let spell = Spell::parse(id.as_str().strip_prefix("ref/spell/")?)?;
    Some(
        view! {
            <p class="opt-link entry-use"><a class="page-link" href=spell.list().href()>
                <span>"Choose a form"</span>{super::icons::chevron_right_large()}
            </a></p>
        }
        .into_any(),
    )
}

fn original(spell: Spell) -> Route {
    Route::entry(EntryId::parse(format!("ref/spell/{}", spell.slug())).expect("spell slug"))
}

pub fn page(spell: Spell, id: Option<EntryId>) -> impl IntoView {
    let library = use_library();
    let title = match id.as_ref().and_then(|id| library.stub(id)) {
        Some(stub) => format!("{} · {}", stub.title, spell.title()),
        None => format!("{} · Animal forms", spell.title()),
    };
    set_title(&title);
    let forms = {
        let library = library.clone();
        local_resource(async move { library.forms().await })
    };
    let mut trail = vec![Crumb::new(spell.title(), original(spell))];
    if id.is_some() {
        trail.push(Crumb::new("Animal forms", spell.list()));
    }
    view! {
        <div class="list-page animal-forms">
            <Crumbs items=trail />
            <h1 tabindex="-1">{title}</h1>
            {move || forms.with(|loaded| match loaded {
                None => view! { <p role="status">"Loading forms…"</p> }.into_any(),
                Some(Err(error)) => view! { <p role="alert" class="error">{error.to_string()}</p> }.into_any(),
                Some(Ok(None)) => view! {
                    <p class="notice">"This library has no animal form list. "
                        <a href=Route::About.href()>"Check for a library update"</a>
                    </p>
                }.into_any(),
                Some(Ok(Some(forms))) => match &id {
                    None => list(&library, forms, spell),
                    Some(id) => forms.iter().find(|f| &f.id == id)
                        .and_then(|f| detail(&library, f, spell))
                        .unwrap_or_else(|| view! {
                            <p class="notice">"This form isn’t available for this spell. "
                                <a href=spell.list().href()>"Choose a form"</a>
                            </p>
                        }.into_any()),
                }
            })}
        </div>
    }
}

fn scope(spell: Spell) -> AnyView {
    let limits = if spell == Spell::First {
        "Small or Medium animals. Climb, fly (average) and swim up to 30 ft."
    } else {
        "Tiny, Small, Medium or Large animals. Climb, fly (good) and swim up to 60 ft. Also grab, pounce and trip."
    };
    view! {
        <p class="form-scope">
            {(spell == Spell::Polymorph).then(|| view! {
                "For a willing subject, animal forms follow "
                <a href=original(Spell::Second).href()>"Beast Shape II"</a>". "
            })}
            {limits}" Darkvision up to 60 ft., low-light vision and scent. "
            "Use the lesser of the spell’s limit and the animal’s ability. No individuals, templates, advanced forms or swarms. "
            <a href="#/entry/ref/spelldef/polymorph">"Polymorph rules"</a>
        </p>
    }
    .into_any()
}

pub(super) const ABILITY: MenuSpec = MenuSpec {
    field: "ability",
    group: "Ability",
    all_label: "All abilities",
    find_label: "Find an ability",
    list_label: "Granted ability",
    singular: "ability",
    plural: "abilities",
};

struct Row {
    title: String,
    id: EntryId,
    line: String,
}

fn rows(library: &Library, forms: &[AnimalForm], spell: Spell) -> (Vec<Row>, RowFacets) {
    let active = library.discovery();
    let mut held: Vec<_> = forms
        .iter()
        .filter_map(|f| {
            spell.bonuses(&f.size)?;
            if !active.is_eligible(f.id.as_str()) {
                return None;
            }
            Some((f, &library.stub(&f.id)?.title))
        })
        .collect();
    cast_iron_sort::sort_by_cached_key(&mut held, |(_, title)| sort_key(title));
    let mut sizes = vec![];
    // A zero-count ability remains discoverable. For example, trip under I can lead to II.
    let mut abilities: Vec<_> = [
        "climb",
        "fly",
        "swim",
        "darkvision",
        "low-light vision",
        "scent",
        "grab",
        "pounce",
        "trip",
    ]
    .into_iter()
    .map(|value| FacetValue {
        value: value.into(),
        rows: vec![],
    })
    .collect();
    let mut rows = Vec::new();
    for (i, (form, title)) in held.into_iter().enumerate() {
        FacetValue::put(&mut sizes, &form.size, i);
        let mut line = vec![facet_label("size", &form.size)];
        for grant in &form.grants {
            if let Some(text) = spell.grant(grant) {
                FacetValue::put(&mut abilities, &grant.ability, i);
                line.push(text.into());
            }
        }
        if line.len() == 1 {
            line.push("No listed abilities granted".into());
        }
        if !form.check.is_empty() {
            line.push("Check details".into());
        }
        rows.push(Row {
            title: title.clone(),
            id: form.id.clone(),
            line: line.join(" · "),
        });
    }
    (
        rows,
        RowFacets::new(vec![("size", sizes), ("ability", abilities)]),
    )
}

fn list(library: &Library, forms: &[AnimalForm], spell: Spell) -> AnyView {
    let (items, facets) = rows(library, forms, spell);
    let second = (spell == Spell::First).then(|| {
        let (more, fields) = rows(library, forms, Spell::Second);
        (Names::new(more.iter().map(|r| r.title.as_str())), fields)
    });
    let total = items.len();
    let names = Names::new(items.iter().map(|row| row.title.as_str()));
    let facets = Shared::new(facets);
    let route = use_route();
    let state = Memo::new(
        move |previous: Option<&(Facets, String)>| match route.get() {
            Route::Forms {
                spell: current,
                facets,
                name,
            } if current == spell => (facets, name),
            _ => previous.cloned().unwrap_or_default(),
        },
    );
    let applied = Memo::new(move |_| state.with(|s| s.0.clone()));
    let name = Memo::new(move |_| state.with(|s| s.1.clone()));
    let named = Memo::new(move |_| names.matching(&name.with(|n| needle(n))));
    let shown = {
        let fields = facets.clone();
        Memo::new(move |_| applied.with(|chosen| named.with(|mask| fields.rows(chosen, mask))))
    };
    let controls = Controls {
        noun: ("form", "forms"),
        facets: signal_local(Some(Ok(facets))).0,
        name,
        named,
        applied,
        sort: Memo::new(|_| ListSort::Name),
        route_with: RouteWith::new(Box::new(move |facets, name, _| Route::Forms {
            spell,
            facets,
            name,
        })),
    };
    let field = name_field(
        FILTER_BY_NAME.into(),
        name.into(),
        |route, name| match route {
            Route::Forms { spell, facets, .. } => Some(Route::Forms {
                spell,
                facets,
                name,
            }),
            _ => None,
        },
    );
    let (size_menu, ability_menu) = (MenuState::new(), MenuState::new());
    let (size, sizes) = menu(&controls, CREATURE_SIZE_MENU, size_menu);
    let (ability, abilities) = menu(&controls, ABILITY, ability_menu);
    one_open(&[size_menu, ability_menu]);
    let count = move || {
        let n = shown.with(Vec::len);
        if applied.with(Vec::is_empty) && name.with(String::is_empty) {
            return crate::fmt::pluralize(total, "form", "forms").into_any();
        }
        view! {
            {format!("{n} of {total} forms · ")}
            <a class="count-action" href=spell.list().href() on:click=focus_heading_later>"Reset filters"</a>
        }.into_any()
    };
    let body = move || {
        let shown = shown.get();
        if shown.is_empty() {
            let recovery = second.as_ref().and_then(|(names, fields)| {
                let (facets, name) = state.get();
                let matches = fields.rows(&facets, &names.matching(&needle(&name)));
                (!matches.is_empty()).then(|| {
                    let href = Route::Forms {
                        spell: Spell::Second,
                        facets,
                        name,
                    }
                    .href();
                    view! { " "<a href=href>"See matches under Beast Shape II"</a> }
                })
            });
            return view! {
                <p>"No matching forms in your active books."{recovery}</p>
                <a href=Route::books_manage().href()>"Manage books"</a>
            }
            .into_any();
        }
        let entries = shown.into_iter().map(|i| {
            let row = &items[i];
            let href = Route::Form { spell, id: row.id.clone() }.href();
            view! {
                <li><a href=href>{row.title.clone()}</a>" "<span class="row-line">{row.line.clone()}</span></li>
            }
        }).collect_view();
        view! { <ul class="entry-list">{entries}</ul> }.into_any()
    };
    view! {
        {scope(spell)}
        {field}
        <div class="lenses">
            <div class="filter-row">{size}{ability}</div>
            {sizes}{abilities}
        </div>
        <p class="muted list-count" role="status" aria-live="polite">{count}</p>
        {body}
    }
    .into_any()
}

fn line(label: &'static str, value: impl Into<String>) -> AnyView {
    view! { <div class="stat-row"><dt>{label}</dt>" "<dd>{value.into()}</dd></div> }.into_any()
}

fn detail(library: &Library, form: &AnimalForm, spell: Spell) -> Option<AnyView> {
    let title = library.stub(&form.id)?.title.clone();
    let (scores, armor, source) = spell.bonuses(&form.size)?;
    let governing = if spell == Spell::Polymorph {
        Spell::Second
    } else {
        spell
    };
    let switch = |target: Spell| {
        let href = Route::Form {
            spell: target,
            id: form.id.clone(),
        }
        .href();
        view! { <a class="page-link" href=href>{format!("View under {}", target.title())}</a> }
    };
    let mut movement = vec![];
    if let Some(speed) = form.land {
        movement.push(format!("land {speed} ft."));
    }
    let mut senses = vec![];
    let mut special = vec![];
    let mut withheld = form.withheld.clone();
    // A tongue appears both as a natural weapon and as a separate extraordinary ability.
    for name in &mut withheld {
        if name == "tongue" {
            *name = "special tongue ability".into();
        }
    }
    let mut swim = false;
    for grant in &form.grants {
        let Some(text) = spell.grant(grant) else {
            withheld.push(grant.second.clone());
            continue;
        };
        match grant.ability.as_str() {
            "climb" | "fly" | "swim" => {
                swim |= grant.ability == "swim";
                movement.push(text.to_string());
            }
            "grab" | "trip" | "pounce" => {
                let href = format!("#/entry/ref/umr/{}", grant.ability);
                special.push(view! { <a href=href>{text.to_string()}</a> }.into_any());
            }
            _ => senses.push(text.to_string()),
        }
    }
    let summary = |parts: Vec<String>| {
        if parts.is_empty() {
            "None granted".into()
        } else {
            parts.join(", ")
        }
    };
    let natural = if form.attacks.is_empty() {
        "Check the creature entry".into()
    } else {
        form.attacks.clone()
    };
    let extra = (!special.is_empty()).then(|| {
        let links = special
            .into_iter()
            .enumerate()
            .map(|(i, link)| view! { {(i>0).then_some(", ")}{link} })
            .collect_view();
        view! { <div class="stat-row"><dt>"Granted attacks"</dt>" "<dd>{links}</dd></div> }
    });
    let check = (!form.check.is_empty()).then(|| {
        view! {
            <p class="notice">{format!("Check with the GM about {}.", form.check.join(", "))}</p>
        }
    });
    let inherited = (source != governing).then(|| {
        view! {
            " Size adjustments come from "<a href=original(source).href()>{source.title()}</a>"."
        }
    });
    Some(view! {
        <p class="form-scope">
            <a href=Route::entry(form.id.clone()).href()>{format!("Printed {title}")}</a>
            " · "<a href="#/entry/ref/spelldef/polymorph">"Polymorph rules"</a>
            {(spell == Spell::Polymorph).then(|| view! {
                <br/>"Animal forms follow "<a href=original(Spell::Second).href()>"Beast Shape II"</a>"."
            })}
            {inherited}
            <span class="form-switch">
                {(governing == Spell::First).then(|| switch(Spell::Second))}
                {(governing == Spell::Second && source == Spell::First).then(|| switch(Spell::First))}
            </span>
        </p>
        <div class="stat-block">
            <div class="stat-frame">
                <dl class="stat-lines">
                    {line("Form", format!("{} animal", facet_label("size",&form.size)))}
                    {line("Ability scores", format!("{scores} ({})", source.title()))}
                    {line("Natural armor", format!("+{armor} ({})", source.title()))}
                    {line("Speed", if movement.is_empty() { "Check the creature entry".into() } else { movement.join(", ") })}
                    {line("Senses",summary(senses))}
                    {line("Natural attacks",natural)}
                    {extra}
                    {line("Disguise","+10 (polymorph subschool)")}
                </dl>
            </div>
        </div>
        {check}
        <p>"Use the form’s base speed and natural weapons. "
            {format!("{} limits other speeds, senses and special attacks.",governing.title())}
            {swim.then_some(" The subject can breathe while swimming.")}
        </p>
        <h2>"Not granted"</h2>
        {(!withheld.is_empty()).then(|| view! { <p>{withheld.join(", ")}</p> })}
        <p>"The creature’s scores, hit points, feats, skills and other unlisted powers stay with the creature."</p>
        <h2>"Using the subject’s statistics"</h2>
        <p>"For a subject smaller than Small or larger than Medium, first apply the "
            <a href="#/entry/ref/spelldef/polymorph">"original size adjustments"</a>
            ". Apply the listed size bonuses and penalties, then update AC, attacks, maneuvers and Stealth for the new size."
        </p>
        <p>"The subject is proficient. Use their base attack bonus and adjusted Strength or Dexterity as appropriate. "
            "Add the Strength bonus to damage (1½ times for a sole attack). Secondary attacks take −5 and add half the bonus. "
            <a href="#/entry/ref/umr/natural-attacks">"Natural attack rules"</a>
        </p>
        <dl class="stat-lines">
            {line("Retained","The subject’s own hit points, base attack bonus, base saves and features independent of the old form. Recalculate for any Constitution change. Use the spell’s DC.")}
            {line("Lost","Original natural attacks and movement types, form-dependent class features and extraordinary or supernatural abilities. The GM decides what depends on the form.")}
            {line("Gear","Equipment melds. Constant bonuses continue except armor and shield bonuses. Check spell components and the form’s ability to speak or gesture.")}
        </dl>

    }.into_any())
}
