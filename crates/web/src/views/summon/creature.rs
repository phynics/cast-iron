//! The reader chooses one template and, independently for Summon Monster,
//! a feat. Re-evaluate both against the opened row, never a previous creature.
use super::*;
use crate::summon::{
    Projection, Template,
    template::{AUGMENT, MONSTER, NATURE, NEUTRAL},
};

fn blocked(cast: Casting, row: &Row, stats: &Stats, t: Template) -> Option<&'static str> {
    let source = t.source(cast.spell.nature);
    if !cast.active(&t.id()) || (!source.is_empty() && !cast.active(source)) {
        return Some("The rule is missing or its book is off.");
    }
    t.blocked(cast.spell, row.marked(), &row.subtype, stats)
}

pub(super) fn view(
    cast: Casting,
    member: Member,
    row: &Row,
    printed: &Stats,
    id: &EntryId,
) -> AnyView {
    let printed = StoredValue::new(printed.clone());
    let marked = row.marked();
    let spell = cast.spell;
    let applied = RwSignal::new(true);
    let slot = member.slot;
    let existing = derive(move || cast.plan.with(|p| p.existing((member.key, slot.get()))));
    let selected = derive(move || cast.plan.with(|p| p.choice(slot.get())));
    let count = spell.slots(row);
    let which = (count>1).then(|| {
        let options = (0..count).map(|i| view! {
            <option value=i.to_string()>{move || cast.plan.with(|p| format!("{} · {}",i+1,p.choice(i).template.map_or("No template",Template::name)))}</option>
        }).collect_view();
        view! {<div class="summon-fields">
            <label>"Creature · use the number rolled"
                <select prop:value=move ||slot.get().to_string() on:change=move |ev| {
                    if let Ok(i) = event_target_value(&ev).parse::<usize>() && i<count {
                        slot.set(i);
                        applied.set(true);
                    }
                }>{options}</select>
            </label>
        </div>}
    });
    let context = StoredValue::new(row.clone());
    let active = derive(move || {
        let mut chosen = selected.get();
        chosen.template = chosen.template.filter(|t| {
            printed.with_value(|p| context.with_value(|r| blocked(cast, r, p, *t).is_none()))
        });
        chosen
    });
    let hint = derive(move || {
        if let Some(t) = selected.get().template {
            if let Some(why) =
                printed.with_value(|p| context.with_value(|r| blocked(cast, r, p, t)))
            {
                return format!("{} skipped. {why}", t.name());
            }
            return if spell.nature {
                "Replaces Augment Summoning."
            } else {
                "Change or remove this template."
            }
            .into();
        }
        if spell.nature {
            "Optional with a feat."
        } else if marked {
            "* Choose the template your spell or feat grants."
        } else {
            "Unmarked. Check Skeleton Summoner by hand."
        }
        .into()
    });
    let pick = tool::Row::open(
        "Template",
        on(move |opener| {
            cast.sheets.open(
                Sheet::new(move || {
                    printed.with_value(|p| {
                        context.with_value(|r| picker(cast, r, p, slot.get_untracked(), applied))
                    })
                }),
                opener,
            );
        }),
    )
    .note(hint)
    .value(derive(move || {
        active
            .get()
            .template
            .map_or("None", Template::name)
            .to_string()
    }))
    .view();
    let augment = if cast.active(AUGMENT) {
        let note = if spell.nature {
            "Feat. Replaces a Versatile template."
        } else {
            "Feat. +4 enhancement to Str and Con."
        };
        tool::Row::switch(
            "Augment Summoning",
            derive(move || selected.get().augment),
            on(move |yes| {
                let i = slot.get_untracked();
                cast.change(|plan| plan.set(i, plan.choice(i).switch(yes, spell)));
                applied.set(true);
            }),
        )
        .note(note)
        .view()
    } else {
        tool::unusable("Augment Summoning", "Rule unavailable or book off.")
    };
    let switch = tool::segments_noted(
        "Stat block",
        "",
        true,
        &["Printed", "Applied"],
        derive(move || usize::from(applied.get())),
        on(move |index| applied.set(index == 1)),
    );
    let entry = tool::Row::link(
        "Printed entry",
        Route::entry_at(id.clone(), printed.with_value(|p| p.anchor.clone())).href(),
    )
    .view();
    let controls = tool::rows(vec![
        pick,
        augment,
        tool::when(
            derive(move || active.get() != Choice::default()),
            vec![switch],
        ),
        entry,
    ]);
    let shown = move || {
        let selected = active.get();
        let choice = if applied.get() {
            selected
        } else {
            Choice::default()
        };
        printed.with_value(|p| stats_view(cast, p, choice, selected, existing.get()))
    };
    let note = format!(
        "{} · List {} · {} · {}",
        row.label,
        row.level,
        spell.quantity(row.level),
        row.note()
    );
    let note = note.trim_end_matches(" · ").to_owned();
    let variant = row
        .label
        .contains("(drone)")
        .then(|| cast.link("ref/template/advanced"));
    let prior=["Str","Con"].into_iter().enumerate().map(|(i,label)|view!{
        <label>{label}
            <select prop:value=move ||existing.get()[i].to_string() on:change=move |ev|{
                let value = event_target_value(&ev).parse().unwrap_or(0);
                cast.change(|plan|plan.record((member.key,slot.get_untracked()),i,value));
                applied.set(true);
            }>
                <option value="0">"None"</option><option value="1">"+1"</option><option value="2">"+2"</option>
                <option value="3">"+3"</option><option value="4">"+4 or more"</option>
            </select>
        </label>
    }).collect_view();
    let choices = move || {
        let chosen = cast.plan.get();
        let last = cast.undo.get()?;
        let action = if chosen == Plan::default() {
            "Cleared.".into()
        } else if spell.nature && last.augment && chosen.choice(0).template.is_some() {
            "Template replaces Augment Summoning.".into()
        } else if spell.nature && last.choice(0).template.is_some() && chosen.augment {
            "Augment Summoning replaces the template.".into()
        } else {
            format!("Kept for this casting: {}.", chosen.summary())
        };
        Some(action)
    };
    let body=view!{ <div class="summon-creature">
        <p class="tool-note">{note}" "{variant}</p>
        <div class="summon-columns">
            <div>{which}{controls}
                <details hidden=move || !active.get().augment class="summon-limits">
                    <summary>"Existing enhancement bonuses"</summary>
                    <p>"Enter bonuses already included in the printed scores. Only the higher bonus applies."</p>
                    <div class="summon-fields">{prior}</div>
                </details>
                <div class="summon-kept"><span role="status">{choices}</span>{cast.actions()}</div>
            </div>
            <div>{shown}</div>
        </div>
    </div> }.into_fresh();
    cast.sheets.frame(
        printed.with_value(|p| p.title.clone()).into_any(),
        ().into_any(),
        vec![body],
        cast.sheets.back(),
    )
}

fn picker(
    cast: Casting,
    row: &Row,
    stats: &Stats,
    slot: usize,
    applied: RwSignal<bool>,
) -> AnyView {
    let spell = cast.spell;
    let current = cast.plan.with_untracked(|p| p.choice(slot));
    let select = |t: Option<Template>, why: Option<&'static str>| {
        let label = t.map_or("No template", Template::name);
        let hint = t.map_or("", Template::hint);
        let action = move |_| {
            cast.change(|p| p.set(slot, current.pick(t, spell)));
            applied.set(true);
            cast.sheets.close(Close::Done);
        };
        view!{
            <button type="button" class="tool-row" aria-pressed=(current.template==t).to_string() disabled=why.is_some() on:click=action>
                <span class="tool-row-name">{label}<small>{why.unwrap_or(hint)}</small></span>
                {(current.template==t).then_some("✓")}
            </button>
        }.into_any()
    };
    let mut parts=vec![
        view!{<p class="tool-note">"Apply one option your spell or feat grants. Check your own feats and alignment."</p>}.into_any(),
        tool::rows(vec![select(None,None)]),
    ];
    for (source, page, explain) in [
        (
            "ref/spell/summon-monster-1",
            "Core Rulebook p. 350",
            "Celestial if good, fiendish if evil. Neutral casters choose.",
        ),
        (
            MONSTER,
            "Feat · Monster Summoner’s Handbook p. 18",
            "Choose two per feat. Use one of your choices per creature in place of the usual template.",
        ),
        (
            NATURE,
            "Feat · Monster Summoner’s Handbook p. 18",
            "Animals, humanoids and vermin only. Requires and replaces the benefit of Augment Summoning. Use the same template for this casting.",
        ),
        (
            NEUTRAL,
            "Feat · Champions of Balance p. 33",
            "For CN, LN or neutral casters, in place of celestial or fiendish. See the feat for additional creatures.",
        ),
        (
            "",
            "Bestiary 2 pp. 292–293",
            "The note allows these summons without saying who may choose them. Confirm access with your GM.",
        ),
    ] {
        let options = Template::ALL
            .into_iter()
            .filter(|t| t.offered(spell, row.marked()) && t.source(spell.nature) == source)
            .map(|t| select(Some(t), blocked(cast, row, stats, t)))
            .collect::<Vec<_>>();
        if options.is_empty() {
            continue;
        }
        let title = if source.is_empty() {
            "Bestiary 2 note".into_any()
        } else {
            cast.link(source)
        };
        parts.push(
            view! {<section class="summon-source">
                <h3>{title}</h3><small>{page}</small><p class="tool-note">{explain}</p>
                {tool::rows(options)}
            </section>}
            .into_any(),
        );
    }
    if !spell.nature {
        parts.push(view!{<section class="summon-source">
            <h3>{cast.link("ref/feat/skeleton-summoner")}</h3><small>"Feat · Ultimate Magic p. 155"</small>
            <p class="tool-note">"Once per day. Apply "{cast.link("ref/template/skeleton")}" by hand. Check the creature’s anatomy and whether other templates apply."</p>
        </section>}.into_any());
    }
    let foot = vec![tool::button(
        "btn tool-sheet-end",
        "Cancel",
        on(move |_| cast.sheets.close(Close::Done)),
    )];
    cast.sheets.frame(
        format!("Template for {}", stats.title).into_any(),
        ().into_any(),
        parts,
        foot,
    )
}

fn stats_view(
    cast: Casting,
    printed: &Stats,
    choice: Choice,
    selected: Choice,
    existing: [i32; 2],
) -> AnyView {
    let projection = Projection::new(printed, choice, existing);
    let mut from = Vec::new();
    if let Some(t) = choice.template {
        let source = t.source(cast.spell.nature);
        let rule = if source.is_empty() {
            "Bestiary 2 note · confirm access".into_any()
        } else {
            cast.link(source)
        };
        from.push(view! {<li>{cast.link(&t.id())}" template · "{rule}</li>}.into_any());
    }
    if choice.augment {
        from.push(view! {<li>{cast.link(AUGMENT)}" · Core Rulebook p. 118"</li>}.into_any());
    }
    let source = if from.is_empty() {
        let label = if selected == Choice::default() {
            "Printed numbers. Nothing applied."
        } else {
            "Printed numbers. Your choices are kept."
        };
        view! {<p class="tool-note">{label}</p>}.into_any()
    } else {
        view! {<ul class="summon-from" aria-label="Applied">{from}</ul>}.into_any()
    };
    let checks = (!projection.checks.is_empty()).then(|| {
        let notes = projection
            .checks
            .into_iter()
            .map(|note| view! {<li>{note}</li>})
            .collect_view();
        view! {<section class="summon-check"><h3>"Check by hand"</h3><ul>{notes}</ul></section>}
    });
    let mut changes = vec![];
    let values=projection.stats.lines.into_iter().map(|(key,value)|{
        let old=printed.get(&key);
        let changed=old!=value;
        if changed {
            changes.push(view!{<tr><th scope="row">{key.clone()}</th><td>{if old.is_empty() {"—"}else{old}.to_string()}</td><td>{value.clone()}</td></tr>});
        }
        view!{<div class:summon-changed=changed><dt>{key}</dt><dd>{value}</dd></div>}
    }).collect_view();
    let diff=(!changes.is_empty()).then(||view!{
        <details class="tool-fold"><summary>{format!("What changed ({})",changes.len())}</summary>
            <table><thead><tr><th>"Value"</th><th>"Printed"</th><th>"Applied"</th></tr></thead><tbody>{changes}</tbody></table>
        </details>
    });
    view! {<div class="summon-stats">
        {source}
        <dl>{values}</dl>
        {checks}
        {diff}
    </div>}
    .into_any()
}
