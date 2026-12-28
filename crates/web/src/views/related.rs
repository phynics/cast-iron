//! The relationship panels of an entry screen: racial traits of a race, archetypes of a class,
//! the prerequisites, chain, and followers of a feat, spell lists of a spell, and so on.
//!
//! Every panel reads the small index files (`relations.json`, `lists.json`) and the catalog. The
//! add-on bodies and the `Replaces` lines of a race's alternate traits come from the shards, after
//! the panel is on screen. A library of schema 1 or 2 has neither file; its entries then get no
//! panel, and nothing around them breaks.

use crate::fmt;
use crate::graph::{Relations, demote_headings, is_alternate_racial_trait};
use crate::library::Library;
use crate::race_sections::Listed;
use crate::route::Route;
use crate::views::backlinks::{GROUP_PREVIEW, show_all};
use crate::views::chains;
use crate::views::fresh::IntoFresh as _;
use crate::views::icons;
use crate::views::race_traits::{Bodies, TraitTexts, panel_traits, replaces_view};
use crate::views::rich::{blocks, plain_text};
use crate::views::sources::source_line;
use crate::views::util::{local_resource, sort_key};
use cast_iron_schema::race::RaceRecord;
use cast_iron_schema::{
    Block, EntryId, EntryKind, FavoredClassOptions, Inline, OptionGroupIndex, Relation,
    RelationKind, RelationLabel, RuleEntry, SpellLists, TradeIndex, TypedFields,
};
use leptos::prelude::*;
use std::rc::Rc;

/// The index files that the panels of a kind need, so that the entry screen loads only those.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Needs {
    pub relations: bool,
    pub spell_lists: bool,
    pub option_groups: bool,
    pub trades: bool,
}

pub fn needs(kind: EntryKind) -> Needs {
    match kind {
        EntryKind::Race | EntryKind::Feat => Needs {
            relations: true,
            spell_lists: false,
            option_groups: false,
            trades: false,
        },
        EntryKind::Class => Needs {
            relations: true,
            spell_lists: true,
            option_groups: true,
            trades: true,
        },
        EntryKind::Spell => Needs {
            relations: true,
            spell_lists: true,
            option_groups: false,
            trades: false,
        },
        // The metadata line of an option names its group and, when the group has one class,
        // links that class. The relation index carries any third-party `changes` add-on.
        EntryKind::ClassOption => Needs {
            relations: true,
            spell_lists: false,
            option_groups: true,
            trades: false,
        },
        // A third-party `changes` add-on can attach to a rule or an item too, so those pages
        // load the relation index as a feat, class or spell page does.
        EntryKind::Rule | EntryKind::Item => Needs {
            relations: true,
            spell_lists: false,
            option_groups: false,
            trades: false,
        },
        EntryKind::Creature
        | EntryKind::PrestigeClass
        | EntryKind::Skill
        | EntryKind::Affliction
        | EntryKind::Trap
        | EntryKind::Haunt
        | EntryKind::Deity
        | EntryKind::Template
        | EntryKind::Trait
        | EntryKind::RacialTrait => Needs::default(),
        // The card of an archetype shows its trades, and the line above it counts the other
        // archetypes of the class in the active books (#1185).
        EntryKind::Archetype => Needs {
            relations: true,
            spell_lists: false,
            option_groups: false,
            trades: true,
        },
    }
}

/// The index data that was loaded for an entry. A field is `None` when the library lacks the file.
#[derive(Clone, Default)]
pub struct Indexes {
    /// The relation graph projected for discovery: both ends of every edge are active.
    pub relations: Option<Rc<Relations>>,
    /// The unfiltered graph. An add-on row keeps its label while its base's book is inactive,
    /// and a base page shows an add-on by the add-on's own book alone.
    pub all_relations: Option<Rc<Relations>>,
    pub spell_lists: Option<Rc<SpellLists>>,
    /// The class-option group vocabulary, for the class page's jump list and an option's
    /// metadata line.
    pub option_groups: Option<Rc<OptionGroupIndex>>,
    /// The trades of archetypes and class options; printed names only for an older library.
    pub trades: Option<Rc<TradeIndex>>,
    /// The races with a favored class option, loaded for a class page (#942).
    pub favored: Option<Rc<FavoredClassOptions>>,
    /// The printed names of the shared Alternate Capstones entry, loaded for a class page that
    /// has an `Also available:` line, so the names in that line can link to it.
    pub capstone_names: Vec<String>,
    /// True when the class page lists its archetypes in its Archetypes section (#170, part D), so
    /// the panel below the text does not list them again.
    pub archetypes_in_page: bool,
    /// The feature texts of archetypes on a class page (#1105).
    pub archetype_texts: Vec<(EntryId, Vec<crate::class_build::Addition>)>,
    /// The standard racial traits that a core race lists in its text (#985), so the panel below the
    /// text does not list them again.
    pub listed: Option<Listed>,
    /// The texts of a race's racial traits, for the `Replaces` lines of the panel.
    pub trait_texts: Option<TraitTexts>,
    /// What the library states about the race and its alternate traits (#1104).
    pub race: Option<RaceRecord>,
    /// The texts of the alternate traits, when the page opens with some of them.
    pub race_texts: Option<Bodies>,
    /// The list of alternate traits that a page with a cart draws in place of the panel.
    pub race_list: Option<Callback<(), AnyView>>,
    /// The other printings of the entry, newest first, for the `Other printings:` line (#650).
    /// Empty for a creature, for an entry no other book prints and for a library without the
    /// relation index.
    pub printings: Vec<crate::printings::Printing>,
}

/// Items grouped under a heading, headings in name order and items in name order. Used to group
/// archetypes and alternate racial traits by the book they come from.
pub fn group_sorted(
    items: Vec<(EntryId, String, String)>,
) -> Vec<(String, Vec<(EntryId, String)>)> {
    let mut groups: Vec<(String, Vec<(EntryId, String)>)> = Vec::new();
    for (id, title, group) in items {
        match groups.iter_mut().find(|(g, _)| *g == group) {
            Some((_, list)) => list.push((id, title)),
            None => groups.push((group, vec![(id, title)])),
        }
    }
    cast_iron_sort::sort_by_key(&mut groups, |(g, _)| sort_key(g));
    for (_, list) in &mut groups {
        cast_iron_sort::sort_by_key(list, |(id, title)| (sort_key(title), id.clone()));
    }
    groups
}

/// Resolved prerequisite feats of a feat entry with their either-or marks. The entry's own
/// relations come first; the flat field fills in when a library has only that.
pub fn prerequisite_links(entry: &RuleEntry) -> Vec<(EntryId, bool)> {
    let from_relations: Vec<(EntryId, bool)> = entry
        .relations
        .iter()
        .filter(|r| r.kind == RelationKind::Prerequisite)
        .map(|r: &Relation| (r.target.clone(), r.label == Some(RelationLabel::Or)))
        .collect();
    if !from_relations.is_empty() {
        return from_relations;
    }
    match &entry.fields {
        TypedFields::Feat(f) => f
            .prerequisite_feats
            .iter()
            .map(|id| (id.clone(), false))
            .collect(),
        _ => Vec::new(),
    }
}

pub(super) fn title_of(library: &Library, id: &EntryId) -> String {
    library
        .stub(id)
        .map_or_else(|| id.to_string(), |s| s.title.clone())
}

pub(crate) fn source_title(library: &Library, id: &EntryId) -> String {
    library
        .stub(id)
        .and_then(|s| library.source(&s.source))
        .map_or_else(|| "Other".to_string(), |s| s.title.clone())
}

fn link(library: &Library, id: &EntryId) -> impl IntoView + use<> {
    view! { <a href=Route::entry(id.clone()).href()>{title_of(library, id)}</a> }
}

/// The most rows a group shows open at first.
const GROUP_OPEN: usize = 16;

/// A group of links that opens by default when it is short. A group longer than `cap` shows its
/// first rows and offers `Show all {N}`, as a Referenced-by group does.
fn group_view(class: &'static str, heading: String, items: Vec<RelRow>, cap: usize) -> AnyView {
    let n = items.len();
    let keep = heading.clone();
    view! {
        <details class="rel-group" data-keep=keep open=n <= GROUP_OPEN>
            <summary>
                {icons::chevron_right("disclosure-chevron")}
                <span class="rel-group-name">{heading}</span>
                <span class="rel-count">{fmt::count(n)}</span>
            </summary>
            {capped_list(class, items, cap)}
        </details>
    }
    .into_fresh()
}

/// The muted line under a link: a text that is known, such as an archetype's `Replaces …`, or
/// what an alternate racial trait replaces, which is known when its text has been read.
#[derive(Clone)]
enum Detail {
    Text(String),
    Replaces(TraitTexts),
    Followers(usize),
}

/// A link row with an optional muted line.
type RelRow = (EntryId, String, Option<Detail>);

/// A list that shows its first `cap` rows, then `Show all {N}` for the rest. The rest is built
/// only when the row opens.
fn capped_list(class: &'static str, mut items: Vec<RelRow>, cap: usize) -> AnyView {
    let n = items.len();
    let rest = items.split_off(cap.min(n));
    let rows = |items: Vec<RelRow>| {
        items
            .into_iter()
            .map(|(id, title, detail)| {
                let href = Route::entry(id.clone()).href();
                let detail = detail.map(|detail| match detail {
                    Detail::Text(text) => {
                        view! { <span class="muted rel-meta">{text}</span> }.into_any()
                    }
                    Detail::Replaces(texts) => replaces_view(id, texts),
                    Detail::Followers(n) => chains::count(n).into_any(),
                });
                view! {
                    <li>
                        <a href=href>{title}</a>
                        {detail}
                    </li>
                }
            })
            .collect_view()
    };
    let first = rows(items);
    view! {
        <ul class=class>{first}</ul>
        {(!rest.is_empty()).then(|| show_all(n, Rc::new(move || view! {
            <ul class=class>{rows(rest.clone())}</ul>
        }.into_fresh())))}
    }
    .into_fresh()
}

/// The id of the panel's heading. The page's index leads to it.
pub const RACE_PANEL: &str = "rel-traits";

/// The racial traits of a race that its text does not list: the alternate ones by book, each with
/// the printed `Replaces …` line, and before them any standard trait that the text leaves out.
fn race_panel(
    library: &Library,
    id: &EntryId,
    relations: &Relations,
    listed: Option<&Listed>,
    texts: Option<TraitTexts>,
) -> Option<AnyView> {
    let parts = panel_traits(id, Some(relations), listed);
    if parts.is_empty() {
        return None;
    }
    let total = parts.len();
    let (alternate, standard): (Vec<&EntryId>, Vec<&EntryId>) =
        parts.iter().partition(|p| is_alternate_racial_trait(p));
    // With alternate traits only, the heading says so once and each group names its book.
    let mixed = !standard.is_empty();
    let title = match mixed {
        true => "Racial traits ",
        false => "Alternate racial traits ",
    };
    let standard = group_sorted(
        standard
            .into_iter()
            .map(|p| {
                (
                    p.clone(),
                    title_of(library, p),
                    "Standard racial traits".to_string(),
                )
            })
            .collect(),
    );
    let alternate = group_sorted(
        alternate
            .into_iter()
            .map(|p| {
                let book = source_title(library, p);
                let group = match mixed {
                    true => format!("Alternate racial traits, {book}"),
                    false => book,
                };
                (p.clone(), title_of(library, p), group)
            })
            .collect(),
    );
    let groups = standard
        .into_iter()
        .chain(alternate)
        .map(|(heading, items)| {
            let rows: Vec<RelRow> = items
                .into_iter()
                .map(|(id, title)| (id, title, texts.map(Detail::Replaces)))
                .collect();
            group_view("rel-list", heading, rows, GROUP_PREVIEW)
        })
        .collect_view();
    Some(
        view! {
            <section class="rel" aria-labelledby=RACE_PANEL>
                <h2 id=RACE_PANEL>{title}<span class="rel-count">{fmt::count(total)}</span></h2>
                {groups}
            </section>
        }
        .into_fresh(),
    )
}

fn class_panels(
    library: &Library,
    id: &EntryId,
    relations: Option<&Relations>,
    option_groups: Option<&OptionGroupIndex>,
    trades: Option<&TradeIndex>,
    archetypes_listed: bool,
) -> Vec<AnyView> {
    let mut out = Vec::new();
    // Class options: one navigation rectangle per group this class takes, with the number of
    // options the active books keep. A shared group carries the class scope in the URL, so the
    // list page can name the class it came from.
    if let Some(index) = option_groups {
        let discovery = library.discovery();
        let groups = crate::class_options::groups_for_class(index, id, |option| {
            discovery.is_eligible(option.as_str())
        });
        if !groups.is_empty() {
            let rows = groups
                .into_iter()
                .map(|(group, count)| {
                    let mut facets = vec![("group".to_string(), group.slug.clone())];
                    if crate::class_options::serves_several_classes(group) {
                        facets.push(("class_scope".to_string(), id.to_string()));
                    }
                    let href = Route::browse_kind_facets(EntryKind::ClassOption, facets).href();
                    view! {
                        <li>
                            <a class="jump" href=href>
                                {group.label.clone()}
                                <span class="jump-count">{fmt::count(count)}</span>
                            </a>
                        </li>
                    }
                })
                .collect_view();
            out.push(
                view! {
                    <section class="rel" aria-labelledby="rel-class-options">
                        <h2 id="rel-class-options">"Class options"</h2>
                        <ul class="jump-list">{rows}</ul>
                    </section>
                }
                .into_fresh(),
            );
        }
    }
    if let Some(relations) = relations.filter(|_| !archetypes_listed) {
        let archetypes = relations.sources_of(id, RelationKind::Archetype);
        if !archetypes.is_empty() {
            let total = archetypes.len();
            let mut replaces_by_id: std::collections::BTreeMap<EntryId, String> = trades
                .map(|index| {
                    cast_iron_sort::map_of(index.entries.iter().filter_map(|row| {
                        crate::class_options::replaces_line_of(row)
                            .map(|line| (row.id.clone(), line))
                    }))
                })
                .unwrap_or_default();
            let groups = group_sorted(
                archetypes
                    .into_iter()
                    .map(|a| (a.clone(), title_of(library, a), source_title(library, a)))
                    .collect(),
            )
            .into_iter()
            .map(|(heading, items)| {
                let rows: Vec<RelRow> = items
                    .into_iter()
                    .map(|(id, title)| {
                        let detail = replaces_by_id.remove(&id).map(Detail::Text);
                        (id, title, detail)
                    })
                    .collect();
                let cap = rows.len();
                group_view("rel-chips", heading, rows, cap)
            })
            .collect_view();
            out.push(
                view! {
                    <section class="rel" aria-labelledby="rel-archetypes">
                        <h2 id="rel-archetypes">"Archetypes "<span class="rel-count">{fmt::count(total)}</span></h2>
                        <details class="rel-disclosure" data-keep="archetypes">
                            <summary>{icons::chevron_right("disclosure-chevron")}{format!("Show {}", fmt::pluralize(total, "archetype", "archetypes"))}</summary>
                            {groups}
                        </details>
                    </section>
                }
                .into_fresh(),
            );
        }
    }
    out
}

/// The add-ons that attach to `base` with `label` and pass `eligible`, in index order. The
/// edge's label picks the kind; the add-on's own entry decides eligibility, so the base's book
/// never hides an add-on.
pub fn addons_of_label(
    relations: &Relations,
    base: &EntryId,
    label: RelationLabel,
    eligible: impl Fn(&EntryId) -> bool,
) -> Vec<EntryId> {
    relations
        .addons_of(base, label)
        .into_iter()
        .filter(|id| eligible(id))
        .cloned()
        .collect()
}

/// The direct variants of `base` whose own book is active, in index order. A variant of a
/// variant names its direct base only, so a chain is walked one page at a time rather than
/// flattened here.
pub fn variants_of(
    relations: &Relations,
    base: &EntryId,
    eligible: impl Fn(&EntryId) -> bool,
) -> Vec<EntryId> {
    relations
        .sources_of(base, RelationKind::Variant)
        .into_iter()
        .filter(|id| eligible(id))
        .cloned()
        .collect()
}

/// One spell's class and level rows from the spell-list index, sorted as the page shows them:
/// class name, then level. Empty when the index does not list the spell. The index is already
/// in memory, so a variants row never opens the spell's shard.
fn spell_level_rows(lists: &SpellLists, id: &EntryId) -> Vec<(String, u8)> {
    let Some(position) = crate::spell_row::position(lists, id.as_str()) else {
        return Vec::new();
    };
    let position = position as u32;
    let mut rows = Vec::new();
    for class in &lists.classes {
        for level in &class.levels {
            if level.spells.contains(&position) {
                rows.push((class.name.clone(), level.level));
            }
        }
    }
    cast_iron_sort::sort_by(&mut rows, |a, b| {
        a.0.to_lowercase()
            .cmp(&b.0.to_lowercase())
            .then(a.1.cmp(&b.1))
    });
    rows
}

/// Keep the page's printed links (including related spells) and give just the
/// numbered versions their class levels and individual effects.
pub(super) fn series_rows(
    id: &EntryId,
    body: &mut [Block],
    lists: &SpellLists,
    corpus: Option<&str>,
) {
    let Some(series) = crate::graph::SERIES.iter().find(|s| s.page == id.as_str()) else {
        return;
    };
    for block in body {
        let Block::List { items, .. } = block else {
            continue;
        };
        for item in items {
            if let [Block::Paragraph { content, .. }] = item.as_mut_slice()
                && let [Inline::Link { target, .. }] = content.as_slice()
                && series.members.contains(&target.as_str())
                && let Some(levels) = levels_line(&spell_level_rows(lists, target))
            {
                // The 26 reviewed ids have summaries from corpus v1. Earlier
                // lists put ordinary opening prose in the same field.
                let effect = corpus
                    .filter(|tag| tag.starts_with("v1."))
                    .and_then(|_| crate::spell_row::effect(lists, target.as_str()));
                content.push(Inline::text(format!(" · {levels}")));
                if let Some(effect) = effect {
                    content.push(Inline::Break);
                    content.push(Inline::text(effect));
                }
            }
        }
    }
}

/// The muted levels line of a variants row: `Bard 6, Cleric 5, Druid 6`, with level 0 reading
/// as `Cantrips` through the shared formatter. `None` when the index lists no class for the
/// spell, so the row falls back to its book alone.
fn levels_line(rows: &[(String, u8)]) -> Option<String> {
    if rows.is_empty() {
        return None;
    }
    Some(
        rows.iter()
            .map(|(class, level)| {
                if *level == 0 {
                    format!("{class} {}", fmt::spell_level(0))
                } else {
                    format!("{class} {level}")
                }
            })
            .collect::<Vec<_>>()
            .join(", "),
    )
}

/// The add-on's body as the base page shows it: no stat block, because the entry's own stat
/// block is the page's only one, and every heading as a bold paragraph, so the
/// section's `h2` and the add-on's `h3` title stay its only headings.
pub fn attached_body(body: &[Block]) -> Vec<Block> {
    body.iter()
        .filter(|block| !matches!(block, Block::StatBlock { .. }))
        .map(demote_headings)
        .collect()
}

/// The shard-backed rules text of one attached add-on: a status line while it loads, the
/// error if the shard fails, then the body that [`attached_body`] prepared. The add-on's own
/// citations follow the body. `sources_fallback` names the book for an add-on that never had a
/// printed citation (a mythic version), so the section still says where the text comes from.
#[component]
fn AddonBody(
    library: Library,
    id: EntryId,
    loading: &'static str,
    #[prop(optional)] sources_fallback: Option<String>,
) -> impl IntoView {
    let load = library.clone();
    let body = local_resource(async move { load.entry(&id).await });
    view! {
        {move || {
            body.with(|state| match state {
                None => view! { <p class="status" role="status">{loading}</p> }.into_fresh(),
                Some(Err(error)) => super::util::unreadable(error.to_string()),
                Some(Ok(entry)) => {
                    let sources = source_line(
                        &entry.sources,
                        &library,
                        sources_fallback.as_deref(),
                    );
                    view! {
                        <div class="rich">{blocks(&attached_body(&entry.body))}</div>
                        {sources}
                    }.into_fresh()
                },
            })
        }}
    }
}

/// One mythic version inside a base page's `Mythic` section. The title arrives with the page;
/// the add-on's typed citations follow its text, and an unconverted version falls back to its
/// book name because its body has no printed line.
#[component]
fn MythicAddon(library: Library, id: EntryId) -> impl IntoView {
    let href = Route::entry(id.clone()).href();
    let title = title_of(&library, &id);
    let book = source_title(&library, &id);
    view! {
        <div class="attached-addon">
            <h3><a href=href>{title}</a></h3>
            <AddonBody library=library id=id loading="Loading the mythic rules…" sources_fallback=book />
        </div>
    }
}

fn mythic_panel(library: &Library, id: &EntryId, all: Option<&Relations>) -> Option<AnyView> {
    let relations = all?;
    let discovery = library.discovery();
    let addons = addons_of_label(relations, id, RelationLabel::Mythic, |addon| {
        discovery.is_eligible(addon.as_str())
    });
    if addons.is_empty() {
        return None;
    }
    let versions = addons
        .into_iter()
        .map(|addon| view! { <MythicAddon library=library.clone() id=addon /> }.into_fresh())
        .collect_view();
    Some(
        view! {
            <section class="rel-addon" aria-labelledby="rel-mythic">
                <h2 id="rel-mythic">"Mythic"</h2>
                {versions}
            </section>
        }
        .into_fresh(),
    )
}

/// A feat's add-ons read their shards only after the reader opens the row.
#[component]
fn FeatAddon(library: Library, id: EntryId, mythic: bool) -> impl IntoView {
    let book = source_title(&library, &id);
    let (class, keep, title) = if mythic {
        (
            "rel-disclosure rel-mythic",
            format!("mythic {id}"),
            title_of(&library, &id),
        )
    } else {
        (
            "rel-disclosure rel-stamina",
            format!("stamina {id}"),
            "Stamina".to_string(),
        )
    };
    let opened = RwSignal::new(false);
    let on_toggle = move |event: leptos::ev::Event| {
        if !opened.get_untracked() && event_target::<web_sys::HtmlDetailsElement>(&event).open() {
            opened.set(true);
        }
    };
    view! {
        <details class=class data-keep=keep on:toggle=on_toggle>
            <summary>{icons::chevron_right("disclosure-chevron")}{format!("{title} · {book}")}</summary>
            {move || opened.get().then(|| if mythic {
                view! { <MythicAddon library=library.clone() id=id.clone() /> }.into_fresh()
            } else {
                view! { <AddonBody library=library.clone() id=id.clone() loading="Loading the Stamina rules…" /> }.into_fresh()
            })}
        </details>
    }
}

fn feat_addons(
    library: &Library,
    id: &EntryId,
    all: Option<&Relations>,
    label: RelationLabel,
) -> Vec<AnyView> {
    let Some(relations) = all else {
        return Vec::new();
    };
    let discovery = library.discovery();
    addons_of_label(relations, id, label, |addon| {
        discovery.is_eligible(addon.as_str())
    })
    .into_iter()
    .map(|addon| view! { <FeatAddon library=library.clone() id=addon mythic=label == RelationLabel::Mythic /> }.into_fresh())
    .collect()
}

/// One third-party change inside a base page's book-titled section: the add-on's title as an
/// `h3` link and its printed text, expanded like a mythic version. The add-on's typed citations
/// follow the body. An unconverted body keeps its printed `Sources:` paragraph, so the section
/// never adds a second line for it.
#[component]
fn ChangesAddon(library: Library, id: EntryId) -> impl IntoView {
    let href = Route::entry(id.clone()).href();
    let title = title_of(&library, &id);
    view! {
        <h3><a href=href>{title}</a></h3>
        <AddonBody library=library id=id loading="Loading the third-party changes…" />
    }
}

/// The expanded third-party changes a base page shows, one section per eligible add-on, its
/// heading naming the add-on's book. The add-on's own book alone gates the section; the base's
/// book never does. An inactive base still shows it, as it does for a mythic version.
fn changes_panel(library: &Library, id: &EntryId, all: Option<&Relations>) -> Vec<AnyView> {
    let Some(relations) = all else {
        return Vec::new();
    };
    let discovery = library.discovery();
    addons_of_label(relations, id, RelationLabel::Changes, |addon| {
        discovery.is_eligible(addon.as_str())
    })
    .into_iter()
    .map(|addon| {
        let book = source_title(library, &addon);
        let heading = format!("Changes in {book}");
        let label = heading.clone();
        view! {
            <section class="rel-addon rel-changes" aria-label=label>
                <h2>{heading}</h2>
                <ChangesAddon library=library.clone() id=addon />
            </section>
        }
        .into_fresh()
    })
    .collect()
}

/// True when the body prints the prerequisites: a bold `Prerequisites` label in a paragraph (it
/// often follows a flavour sentence after a line break), or a heading that starts with the word
/// (a mythic feat prints its line under `Prerequisites`).
fn body_prints_prerequisites(body: &[Block]) -> bool {
    let starts = |inlines: &[Inline]| plain_text(inlines).trim_start().starts_with("Prerequisite");
    body.iter().any(|block| match block {
        Block::Paragraph { content, .. } => content
            .iter()
            .any(|inline| matches!(inline, Inline::Strong { c } if starts(c))),
        Block::Heading { content, .. } => starts(content),
        _ => false,
    })
}

/// Use the same outline and branch-first order as the chain browser. A
/// printed prerequisite edge can skip a mandatory step, so counting raw
/// edges here would give a different answer from the page we link to.
fn next_feats(library: &Library, id: &EntryId, graph: &Relations) -> Option<AnyView> {
    let (tree, total) = chains::outline(library, graph, id);
    if total == 0 || tree.next.is_empty() {
        return None;
    }
    let mut next = tree.next;
    cast_iron_sort::sort_by_key(&mut next, |child| child.next.is_empty());
    let n = next.len();
    let rows = next
        .into_iter()
        .map(|child| {
            let count = (!child.next.is_empty())
                .then(|| Detail::Followers(graph.descendants(&child.id).len()));
            let title = title_of(library, &child.id);
            (child.id, title, count)
        })
        .collect();
    let href = Route::FeatChains {
        open: Some(id.clone()),
    }
    .href();
    Some(view! {
        <section class="rel" aria-labelledby="rel-leads">
            <div class="feat-next-head">
                <h2 id="rel-leads">"Next in the chain "<span class="rel-count">{fmt::count(n)}</span></h2>
                <a class="page-link" href=href>
                    <span>{format!("Whole chain, {}", fmt::count(total))}</span>
                    {icons::chevron_right_large()}
                </a>
            </div>
            {capped_list("rel-list feat-next", rows, 3)}
        </section>
    }.into_fresh())
}

fn feat_panels(
    library: &Library,
    entry: &RuleEntry,
    relations: Option<&Relations>,
    replaced: bool,
) -> Vec<AnyView> {
    let mut out = Vec::new();
    if let Some(graph) = relations.filter(|_| !replaced) {
        out.extend(next_feats(library, &entry.id, graph));
    }
    // A feat that a revision removed or merged has no requirements in force. The printed ones are
    // in the original text above.
    let text = match &entry.fields {
        TypedFields::Feat(f) if !replaced => {
            f.prerequisites.clone().filter(|t| !t.trim().is_empty())
        }
        _ => None,
    };
    let mut named: Vec<_> = prerequisite_links(entry)
        .into_iter()
        .filter(|(id, _)| !replaced && library.is_entry_active(id))
        .collect();
    // Preserve the complete group when an alternative needs its "or" mark,
    // or the printing lacks a link. Otherwise the printed line already does the job.
    if named
        .iter()
        .all(|(id, alt)| !alt && entry.links.iter().any(|link| &link.target == id))
    {
        named.clear();
    }
    let printed = text.filter(|_| !body_prints_prerequisites(&entry.body));
    if printed.is_some() || !named.is_empty() {
        let printed = printed.map(|t| {
            view! {
                <p class="prereq-text"><span class="rel-label">"As printed: "</span>{t}</p>
            }
        });
        let named_view = (!named.is_empty()).then(|| {
            let items = named
                .iter()
                .map(|(id, alt)| {
                    let l = link(library, id);
                    let mark = alt.then(|| view! { <span class="tag">"or"</span> });
                    view! { <li>{l}{mark}</li> }
                })
                .collect_view();
            view! {
                <p class="rel-label">"Feats it names"</p>
                <ul class="rel-chips">{items}</ul>
            }
        });
        out.push(
            view! {
                <section class="rel rel-prereq" aria-labelledby="rel-prereq">
                    <h2 id="rel-prereq">"Requirements"</h2>
                    {printed}
                    {named_view}
                </section>
            }
            .into_fresh(),
        );
    }
    if let Some(relations) = relations {
        let n = relations.ancestors(&entry.id).len();
        if n > 1 {
            let chain = relations.prerequisite_chain(&entry.id);
            let tree = chains::chain_tree(library, &chain);
            out.push(view! {
                <details class="rel-disclosure feat-ancestors" data-keep="prerequisites">
                    <summary id="rel-chain">{icons::chevron_right("disclosure-chevron")}"Prerequisite chain "<span class="rel-count">{fmt::count(n)}</span></summary>
                    <p class="hint">"Each indented feat is a prerequisite of the feat it sits under."</p>
                    <ul class="chain chain-root">
                        <li><span class="chain-self" aria-current="true">{entry.title.clone()}</span>{tree}</li>
                    </ul>
                </details>
            }.into_fresh());
        }
    }
    out
}

/// Resolve only names explicitly present in the Feats or Skills requirements section.
/// Duplicate catalog names remain text; no source is chosen on the reader's behalf.
fn requirement_links(
    body: &[Block],
    candidates: &[(EntryId, String, EntryKind)],
) -> Vec<(EntryId, String)> {
    fn normalized(text: &str) -> String {
        text.split(|c: char| !c.is_alphanumeric())
            .filter(|s| !s.is_empty())
            .map(str::to_lowercase)
            .collect::<Vec<_>>()
            .join(" ")
    }
    fn text(block: &Block) -> String {
        match block {
            Block::Paragraph { content, .. } => plain_text(content),
            Block::List { items, .. } => items
                .iter()
                .flatten()
                .map(text)
                .collect::<Vec<_>>()
                .join(" "),
            Block::Quote { content } => content.iter().map(text).collect::<Vec<_>>().join(" "),
            _ => String::new(),
        }
    }
    let mut requirement_level = None;
    let mut section = None;
    let mut feat_text = String::new();
    let mut skill_text = String::new();
    for block in body {
        if let Block::Heading { level, content, .. } = block {
            let heading = normalized(&plain_text(content));
            if heading.starts_with("requirements") {
                requirement_level = Some(*level);
                section = None;
                continue;
            }
            if let Some(root) = requirement_level {
                if *level <= root {
                    break;
                }
                section = match heading.as_str() {
                    "feats" => Some(EntryKind::Feat),
                    "skills" => Some(EntryKind::Skill),
                    _ => None,
                };
            }
        } else if requirement_level.is_some() {
            match section {
                Some(EntryKind::Feat) => {
                    feat_text.push(' ');
                    feat_text.push_str(&text(block));
                }
                Some(EntryKind::Skill) => {
                    skill_text.push(' ');
                    skill_text.push_str(&text(block));
                }
                _ => {}
            }
        }
    }
    let feat_text = format!(" {} ", normalized(&feat_text));
    let skill_text = format!(" {} ", normalized(&skill_text));
    let mut names = std::collections::BTreeMap::<String, Vec<&(EntryId, String, EntryKind)>>::new();
    for candidate in candidates {
        names
            .entry(normalized(&candidate.1))
            .or_default()
            .push(candidate);
    }
    let mut found = Vec::new();
    for (name, matches) in names {
        if name.is_empty() {
            continue;
        }
        for (id, title, kind) in matches {
            let haystack = match kind {
                EntryKind::Feat => &feat_text,
                EntryKind::Skill => &skill_text,
                _ => continue,
            };
            if let Some(position) = haystack.find(&format!(" {name} ")) {
                found.push((position, id.clone(), title.clone()));
            }
        }
    }
    cast_iron_sort::sort_by(&mut found, |a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
    found
        .into_iter()
        .map(|(_, id, title)| (id, title))
        .collect()
}

/// Links to the feats and skills that a prestige class names in its Requirements section. The
/// section itself is in the text, so the panel does not print it again (#985).
fn prestige_panel(library: &Library, entry: &RuleEntry) -> Option<AnyView> {
    let candidates = library
        .discovery()
        .entries()
        .filter(|s| matches!(s.kind, EntryKind::Feat | EntryKind::Skill))
        .map(|s| (s.id.clone(), s.title.clone(), s.kind))
        .collect::<Vec<_>>();
    let links = requirement_links(&entry.body, &candidates);
    if links.is_empty() {
        return None;
    }
    let variants = links
        .into_iter()
        .filter_map(|(id, title)| {
            let stub = library.stub(&id)?;
            Some(crate::views::source_variants::SourceVariant {
                id,
                title,
                kind: stub.kind,
                source: library
                    .source(&stub.source)
                    .map_or_else(|| stub.source.clone(), |s| s.title.clone()),
                parent: None,
                order: library.printing_order(stub),
            })
        })
        .collect();
    let links = crate::views::source_variants::group_variants(variants).into_iter().map(|group| {
        if group.variants.len() == 1 {
            let variant = &group.variants[0];
            view! { <li><a href=Route::entry(variant.id.clone()).href()>{variant.title.clone()}</a></li> }.into_fresh()
        } else {
            view! { <li><crate::views::source_variants::SourceVariants group with_kind=true /></li> }.into_fresh()
        }
    }).collect_view();
    Some(
        view! {
            <section class="rel rel-requirements" aria-labelledby="rel-requirements">
                <h2 id="rel-requirements">"Feats and skills in the requirements"</h2>
                <ul class="rel-chips">{links}</ul>
            </section>
        }
        .into_fresh(),
    )
}

/// The direct variants of a base spell, after the body. Each row links the variant and names
/// its levels and book from the indexes already in memory, so the panel opens no shard. The
/// variant's own book alone gates the row; the base's book never does.
fn variants_panel(
    library: &Library,
    id: &EntryId,
    all: Option<&Relations>,
    lists: Option<&SpellLists>,
) -> Option<AnyView> {
    let relations = all?;
    let discovery = library.discovery();
    let mut variants = variants_of(relations, id, |variant| {
        discovery.is_eligible(variant.as_str())
    })
    .into_iter()
    .map(|variant| (variant.clone(), title_of(library, &variant)))
    .collect::<Vec<_>>();
    if variants.is_empty() {
        return None;
    }
    cast_iron_sort::sort_by(&mut variants, |(a_id, a_title), (b_id, b_title)| {
        (sort_key(a_title), a_id.clone()).cmp(&(sort_key(b_title), b_id.clone()))
    });
    let rows = variants
        .into_iter()
        .map(|(variant, title)| {
            let href = Route::entry(variant.clone()).href();
            let book = source_title(library, &variant);
            let levels = lists
                .map(|lists| spell_level_rows(lists, &variant))
                .unwrap_or_default();
            let meta = match levels_line(&levels) {
                Some(levels) => format!("{levels} · {book}"),
                None => book,
            };
            view! {
                <li>
                    <a href=href>{title}</a>
                    <span class="muted rel-meta">{meta}</span>
                </li>
            }
        })
        .collect_view();
    Some(
        view! {
            <section class="rel-variants" aria-labelledby="rel-variants">
                <h2 id="rel-variants">"Variants"</h2>
                <ul class="rel-list">{rows}</ul>
            </section>
        }
        .into_fresh(),
    )
}

fn spell_panel(entry: &RuleEntry, lists: Option<&SpellLists>) -> Option<AnyView> {
    let TypedFields::Spell(fields) = &entry.fields else {
        return None;
    };
    if fields.levels.is_empty() {
        return None;
    }
    let mut levels = fields.levels.clone();
    if let Some(lists) = lists {
        levels.retain(|level| {
            crate::graph::find_list(lists, &level.class)
                .is_some_and(|list| list.levels.iter().any(|group| group.level == level.level))
        });
    }
    if levels.is_empty() {
        return None;
    }
    cast_iron_sort::sort_by(&mut levels, |a, b| {
        a.class
            .to_lowercase()
            .cmp(&b.class.to_lowercase())
            .then(a.level.cmp(&b.level))
    });
    let items = levels
        .into_iter()
        .map(|l| {
            let text = if l.level == 0 {
                format!("{} {}", l.class, fmt::spell_level(0))
            } else {
                format!("{} {}", l.class, l.level)
            };
            if lists.is_some() {
                let href = Route::spell_list(l.class.clone(), Some(l.level)).href();
                view! { <li><a class="jump" href=href>{text}</a></li> }.into_fresh()
            } else {
                view! { <li><span class="tag">{text}</span></li> }.into_fresh()
            }
        })
        .collect_view();
    Some(
        view! {
            <section class="rel" aria-labelledby="rel-lists">
                <h2 id="rel-lists">"On spell lists"</h2>
                <ul class="jump-list">{items}</ul>
            </section>
        }
        .into_fresh(),
    )
}

/// The panels for one entry, in the order a reader needs them, or nothing.
#[component]
pub fn Related(
    library: Library,
    entry: RuleEntry,
    indexes: Indexes,
    /// Whether a revision in force removed the entry or merged it into another.
    replaced: bool,
) -> impl IntoView {
    let relations = indexes.relations.as_deref();
    let all_relations = indexes.all_relations.as_deref();
    let lists = indexes.spell_lists.as_deref();
    let mut panels: Vec<AnyView> = Vec::new();
    match entry.kind {
        EntryKind::Race if indexes.race_list.is_some() => {
            panels.extend(indexes.race_list.map(|list| list.run(())));
        }
        EntryKind::Race => {
            panels.extend(relations.and_then(|r| {
                race_panel(
                    &library,
                    &entry.id,
                    r,
                    indexes.listed.as_ref(),
                    indexes.trait_texts,
                )
            }));
        }
        EntryKind::Class => {
            panels.extend(changes_panel(&library, &entry.id, all_relations));
            panels.extend(class_panels(
                &library,
                &entry.id,
                relations,
                indexes.option_groups.as_deref(),
                indexes.trades.as_deref(),
                indexes.archetypes_in_page,
            ));
        }
        EntryKind::PrestigeClass => panels.extend(prestige_panel(&library, &entry)),
        EntryKind::Feat => {
            panels.extend(feat_panels(&library, &entry, relations, replaced));
            panels.extend(feat_addons(
                &library,
                &entry.id,
                all_relations,
                RelationLabel::Mythic,
            ));
            panels.extend(changes_panel(&library, &entry.id, all_relations));
            panels.extend(feat_addons(
                &library,
                &entry.id,
                all_relations,
                RelationLabel::Stamina,
            ));
            if replaced && !panels.is_empty() {
                panels.insert(
                    0,
                    view! {
                        <p class="hint rel-original-only">"The rules below apply only to the original feat."</p>
                    }
                    .into_fresh(),
                );
            }
        }
        EntryKind::Spell => {
            panels.extend(mythic_panel(&library, &entry.id, all_relations));
            panels.extend(changes_panel(&library, &entry.id, all_relations));
            panels.extend(spell_panel(&entry, lists));
            panels.extend(variants_panel(&library, &entry.id, all_relations, lists));
        }
        // A third-party change can attach to a rule, an item or a class option. The panel
        // reads the raw graph, and the add-on's own book alone decides whether it appears.
        EntryKind::Rule | EntryKind::Item | EntryKind::ClassOption => {
            panels.extend(changes_panel(&library, &entry.id, all_relations));
        }
        EntryKind::Creature
        | EntryKind::Skill
        | EntryKind::Affliction
        | EntryKind::Trap
        | EntryKind::Haunt
        | EntryKind::Deity
        | EntryKind::Template
        | EntryKind::Trait
        | EntryKind::RacialTrait
        | EntryKind::Archetype => {}
    }
    (!panels.is_empty()).then(|| view! { <div class="entry-rel">{panels}</div> })
}

#[cfg(test)]
mod tests {
    use super::*;
    use cast_iron_schema::{FeatFields, Provenance, SpellListClass};
    fn id(s: &str) -> EntryId {
        EntryId::parse(s).unwrap()
    }

    #[test]
    fn requirements_resolve_punctuation_keep_variants_and_skip_other_sections() {
        let heading = |title: &str, level| Block::Heading {
            level,
            anchor: None,
            content: vec![cast_iron_schema::Inline::text(title)],
        };
        let para = |title: &str| Block::Paragraph {
            style: cast_iron_schema::ParagraphStyle::Normal,
            content: vec![cast_iron_schema::Inline::text(title)],
        };
        let body = vec![
            heading("Requirements", 2),
            heading("Feats", 3),
            para("Point Blank Shot, Precise Shot, Weapon Focus (longbow)."),
            heading("Spells", 3),
            para("Fly"),
            heading("Class Features", 2),
            para("Other"),
        ];
        let candidate = |id_text: &str, title: &str, kind| (id(id_text), title.to_string(), kind);
        let result = requirement_links(
            &body,
            &[
                candidate("c/point", "Point-Blank Shot", EntryKind::Feat),
                candidate("c/precise", "Precise Shot", EntryKind::Feat),
                candidate("u/precise", "Precise Shot", EntryKind::Feat),
                candidate("c/focus", "Weapon Focus", EntryKind::Feat),
                candidate("c/fly", "Fly", EntryKind::Skill),
                candidate("c/other", "Other", EntryKind::Feat),
            ],
        );
        assert_eq!(
            result
                .iter()
                .map(|(_, name)| name.as_str())
                .collect::<Vec<_>>(),
            [
                "Point-Blank Shot",
                "Precise Shot",
                "Precise Shot",
                "Weapon Focus"
            ]
        );
    }

    #[test]
    fn groups_come_in_name_order_and_keep_every_item() {
        let items = vec![
            (
                id("u/zealot"),
                "Zealot".to_string(),
                "Ultimate Combat".to_string(),
            ),
            (
                id("a/ace"),
                "Ace".to_string(),
                "Advanced Player's Guide".to_string(),
            ),
            (
                id("u/brawler"),
                "Brawler".to_string(),
                "Ultimate Combat".to_string(),
            ),
        ];
        let groups = group_sorted(items);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].0, "Advanced Player's Guide");
        let titles: Vec<&str> = groups[1].1.iter().map(|(_, t)| t.as_str()).collect();
        assert_eq!(titles, ["Brawler", "Zealot"]);
    }

    fn feat(prereq_feats: &[&str], relations: Vec<Relation>) -> RuleEntry {
        RuleEntry {
            id: id("c/feats/x"),
            kind: EntryKind::Feat,
            title: "X".into(),
            aon: None,
            source_ids: vec!["c".into()],
            sources: vec![],
            expanded_in: vec![],
            stat_sets: vec![],
            stat_terms: vec![],
            section: vec![],
            parent: None,
            body: vec![],
            fields: TypedFields::Feat(FeatFields {
                prerequisite_feats: prereq_feats.iter().map(|s| id(s)).collect(),
                ..Default::default()
            }),
            tags: vec![],
            race_group: None,
            affliction: None,
            trap: None,
            weapon: None,
            armor: None,
            price_cp: None,
            links: vec![],
            provenance: vec![Provenance {
                dataset: "d".into(),
                record: "r".into(),
                path: "p".into(),
            }],
            license_refs: vec![],
            relations,
        }
    }

    #[test]
    fn prerequisite_links_mark_either_or_and_fall_back_to_the_field() {
        let rel = |target: &str, label: Option<&str>| Relation {
            kind: RelationKind::Prerequisite,
            target: id(target),
            label: label.map(|slug| RelationLabel::from_slug(slug).expect("a known label")),
        };
        let entry = feat(&[], vec![rel("c/a", Some("or")), rel("c/b", None)]);
        assert_eq!(
            prerequisite_links(&entry),
            [(id("c/a"), true), (id("c/b"), false)]
        );
        // A schema-3 field without relations still shows its feats.
        let flat = feat(&["c/z"], vec![]);
        assert_eq!(prerequisite_links(&flat), [(id("c/z"), false)]);
        assert!(prerequisite_links(&feat(&[], vec![])).is_empty());
    }

    #[test]
    fn a_printed_prerequisites_line_is_found_after_a_flavour_sentence() {
        let paragraph = |content: Vec<Inline>| Block::Paragraph {
            style: Default::default(),
            content,
        };
        let strong = |label: &str| Inline::Strong {
            c: vec![Inline::text(label)],
        };
        let printed = paragraph(vec![
            Inline::text("Flavour."),
            Inline::Break,
            strong("Prerequisites:"),
            Inline::text(" Str 13."),
        ]);
        assert!(body_prints_prerequisites(&[printed]));
        let other = paragraph(vec![strong("Benefit:"), Inline::text(" Prerequisites.")]);
        assert!(!body_prints_prerequisites(&[other]));
        let heading = Block::Heading {
            level: 2,
            anchor: Some("prerequisites".into()),
            content: vec![Inline::text("Prerequisites")],
        };
        assert!(body_prints_prerequisites(&[heading]));
        assert!(!body_prints_prerequisites(&[]));
    }

    #[test]
    fn only_kinds_with_panels_load_index_files() {
        assert!(needs(EntryKind::Feat).relations);
        assert!(needs(EntryKind::Class).spell_lists);
        // A third-party `changes` add-on can attach to a rule, an item or a class option.
        assert!(needs(EntryKind::Rule).relations);
        assert!(needs(EntryKind::Item).relations);
        assert!(needs(EntryKind::ClassOption).relations);
        assert_eq!(needs(EntryKind::Creature), Needs::default());
        // Racial traits and traits read their own entry: no extra file.
        assert_eq!(needs(EntryKind::Trait), Needs::default());
        assert_eq!(needs(EntryKind::RacialTrait), Needs::default());
        // An archetype's card reads the trades, and its line the archetypes of the class.
        assert!(needs(EntryKind::Archetype).trades && needs(EntryKind::Archetype).relations);
    }

    fn labelled_edges(edges: &[(&str, &str, &str, Option<&str>)]) -> Relations {
        Relations::new(cast_iron_schema::RelationIndex {
            counts: std::collections::BTreeMap::new(),
            edges: edges
                .iter()
                .map(|(source, kind, target, label)| {
                    let kind = match *kind {
                        "addon" => RelationKind::Addon,
                        "variant" => RelationKind::Variant,
                        _ => RelationKind::Prerequisite,
                    };
                    cast_iron_schema::RelationEdge(
                        id(source),
                        kind,
                        id(target),
                        label.map(|slug| RelationLabel::from_slug(slug).expect("a known label")),
                    )
                })
                .collect(),
        })
    }

    #[test]
    fn a_base_page_offers_a_mythic_add_on_only_while_its_own_book_is_active() {
        let relations = labelled_edges(&[
            ("c/base/mythic", "addon", "c/base", Some("mythic")),
            ("c/other/stamina", "addon", "c/other", Some("stamina")),
        ]);
        assert_eq!(
            addons_of_label(&relations, &id("c/base"), RelationLabel::Mythic, |_| true),
            [id("c/base/mythic")]
        );
        // The add-on's book is what gates the section; the base's book never does.
        assert_eq!(
            addons_of_label(
                &relations,
                &id("c/base"),
                RelationLabel::Mythic,
                |addon| addon.as_str() != "c/base/mythic"
            ),
            Vec::<EntryId>::new()
        );
        // A Stamina add-on is not a mythic version.
        assert!(
            addons_of_label(&relations, &id("c/other"), RelationLabel::Mythic, |_| true).is_empty()
        );
    }

    #[test]
    fn a_base_page_folds_a_stamina_add_on_only_while_its_own_book_is_active() {
        let relations = labelled_edges(&[
            ("c/base/mythic", "addon", "c/base", Some("mythic")),
            ("c/base/stamina", "addon", "c/base", Some("stamina")),
        ]);
        assert_eq!(
            addons_of_label(&relations, &id("c/base"), RelationLabel::Stamina, |_| true),
            [id("c/base/stamina")]
        );
        // The add-on's own book gates the row; the base's book never does.
        assert_eq!(
            addons_of_label(
                &relations,
                &id("c/base"),
                RelationLabel::Stamina,
                |addon| addon.as_str() != "c/base/stamina"
            ),
            Vec::<EntryId>::new()
        );
        // A mythic version is not a Stamina row.
        assert!(
            addons_of_label(
                &relations,
                &id("c/base"),
                RelationLabel::Stamina,
                |addon| addon.as_str() == "c/base/mythic"
            )
            .is_empty()
        );
        // A base with no add-on gets no row.
        assert!(
            addons_of_label(&relations, &id("c/none"), RelationLabel::Stamina, |_| true).is_empty()
        );
    }

    #[test]
    fn a_base_page_shows_a_changes_add_on_only_while_its_own_book_is_active() {
        let relations = labelled_edges(&[
            ("c/base/teitr", "addon", "c/base", Some("changes")),
            ("c/base/stamina", "addon", "c/base", Some("stamina")),
        ]);
        assert_eq!(
            addons_of_label(&relations, &id("c/base"), RelationLabel::Changes, |_| true),
            [id("c/base/teitr")]
        );
        // The add-on's own book gates the section; the base's book never does.
        assert_eq!(
            addons_of_label(
                &relations,
                &id("c/base"),
                RelationLabel::Changes,
                |addon| addon.as_str() != "c/base/teitr"
            ),
            Vec::<EntryId>::new()
        );
        // A Stamina add-on is not a third-party change.
        assert!(
            addons_of_label(
                &relations,
                &id("c/base"),
                RelationLabel::Changes,
                |addon| addon.as_str() == "c/base/stamina"
            )
            .is_empty()
        );
        // A base with no add-on gets no section.
        assert!(
            addons_of_label(&relations, &id("c/none"), RelationLabel::Changes, |_| true).is_empty()
        );
    }

    #[test]
    fn a_spell_base_lists_only_its_direct_variants_and_only_while_their_books_are_active() {
        let relations = labelled_edges(&[
            ("c/spell/base/mass", "variant", "c/spell/base", None),
            (
                "c/spell/base/mass/modified",
                "variant",
                "c/spell/base/mass",
                None,
            ),
            ("c/spell/other", "variant", "c/spell/other-base", None),
        ]);
        assert_eq!(
            variants_of(&relations, &id("c/spell/base"), |_| true),
            [id("c/spell/base/mass")]
        );
        // A chain is not flattened: the mass spell names its own direct variant only.
        assert_eq!(
            variants_of(&relations, &id("c/spell/base/mass"), |_| true),
            [id("c/spell/base/mass/modified")]
        );
        // The variant's own book gates the row; a missing base has no row either.
        assert!(variants_of(&relations, &id("c/spell/base"), |_| false).is_empty());
        assert!(variants_of(&relations, &id("c/spell/none"), |_| true).is_empty());
        assert!(
            variants_of(&relations, &id("c/spell/base"), |variant| variant.as_str()
                != "c/spell/base/mass")
            .is_empty()
        );
    }

    #[test]
    fn a_variants_row_reads_its_levels_from_the_spell_list_index() {
        let lists = SpellLists {
            spells: vec![
                cast_iron_schema::SpellListSpell(id("c/spell/base"), "Base".into()),
                cast_iron_schema::SpellListSpell(id("c/spell/variant"), "Variant".into()),
            ],
            classes: vec![
                SpellListClass {
                    name: "Druid".into(),
                    class: None,
                    levels: vec![cast_iron_schema::SpellListLevel {
                        level: 6,
                        spells: vec![1],
                    }],
                },
                SpellListClass {
                    name: "Bard".into(),
                    class: None,
                    levels: vec![cast_iron_schema::SpellListLevel {
                        level: 5,
                        spells: vec![1],
                    }],
                },
                SpellListClass {
                    name: "Cleric".into(),
                    class: None,
                    levels: vec![cast_iron_schema::SpellListLevel {
                        level: 5,
                        spells: vec![1],
                    }],
                },
                SpellListClass {
                    name: "Wizard".into(),
                    class: None,
                    levels: vec![cast_iron_schema::SpellListLevel {
                        level: 0,
                        spells: vec![1],
                    }],
                },
            ],
            details: vec![],
            mythic: vec![],
        };
        let rows = spell_level_rows(&lists, &id("c/spell/variant"));
        assert_eq!(
            rows,
            vec![
                ("Bard".into(), 5),
                ("Cleric".into(), 5),
                ("Druid".into(), 6),
                ("Wizard".into(), 0),
            ]
        );
        assert_eq!(
            levels_line(&rows).as_deref(),
            Some("Bard 5, Cleric 5, Druid 6, Wizard Cantrips")
        );
        assert!(spell_level_rows(&lists, &id("c/spell/missing")).is_empty());
        assert_eq!(levels_line(&[]), None);
    }

    #[test]
    fn a_variant_edge_never_joins_a_feat_chain() {
        let relations = labelled_edges(&[
            ("c/spell/variant", "variant", "c/spell/base", None),
            ("c/feat/follower", "prerequisite", "c/feat/base", None),
        ]);
        assert!(relations.leads_to(&id("c/spell/base")).is_empty());
        assert!(
            relations
                .prerequisite_chain(&id("c/spell/base"))
                .next
                .is_empty()
        );
        assert_eq!(
            relations.leads_to(&id("c/feat/base")),
            vec![&id("c/feat/follower")]
        );
    }

    #[test]
    fn a_spell_base_uses_the_same_mythic_eligibility_as_a_feat() {
        let relations = labelled_edges(&[
            (
                "c/spell/base/mythic",
                "addon",
                "c/spell/base",
                Some("mythic"),
            ),
            (
                "c/spell/base/stamina",
                "addon",
                "c/spell/base",
                Some("stamina"),
            ),
        ]);
        assert_eq!(
            addons_of_label(
                &relations,
                &id("c/spell/base"),
                RelationLabel::Mythic,
                |_| true
            ),
            [id("c/spell/base/mythic")]
        );
        // The panel reads the raw graph and tests only the add-on's id, as the feat page does.
        assert!(
            addons_of_label(
                &relations,
                &id("c/spell/base"),
                RelationLabel::Mythic,
                |_| false
            )
            .is_empty()
        );
        // A spell page now loads the relation index that the mythic panel and Variants row need.
        assert!(needs(EntryKind::Spell).relations);
        assert!(needs(EntryKind::Spell).spell_lists);
    }

    #[test]
    fn a_stacked_add_on_body_loses_its_stat_block_and_demotes_its_headings() {
        let stat = Block::StatBlock {
            title: None,
            rows: vec![cast_iron_schema::StatRow {
                label: "Type".into(),
                value: vec![cast_iron_schema::Inline::text("Mythic")],
            }],
        };
        let heading = Block::Heading {
            level: 2,
            anchor: Some("benefits".into()),
            content: vec![cast_iron_schema::Inline::text("Benefits")],
        };
        let paragraph = Block::Paragraph {
            style: cast_iron_schema::ParagraphStyle::Normal,
            content: vec![cast_iron_schema::Inline::text("Text.")],
        };
        let out = attached_body(&[stat, heading, paragraph]);
        assert_eq!(out.len(), 2);
        assert!(matches!(&out[0], Block::Paragraph { content, .. }
            if matches!(content.as_slice(), [cast_iron_schema::Inline::Strong { .. }])));
        assert!(matches!(&out[1], Block::Paragraph { .. }));
        assert!(
            !out.iter()
                .any(|block| matches!(block, Block::StatBlock { .. } | Block::Heading { .. }))
        );
    }
}
