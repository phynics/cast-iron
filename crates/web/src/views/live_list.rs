//! The A to Z list of one kind (#919, #1182): the strip of one field, the name field with the
//! filters, and the rows, over one set of entries.
//!
//! The route is the only state (`?facet=…&facet=…&name=…&sort=…&l=…`). A choice is one history entry
//! and typing replaces the entry, and neither rebuilds the page: an open panel stays open and focus
//! stays where it is. The router therefore keys the page by `route::page_key`, and the page reads the
//! rest from the route itself. The controls are those of `list_controls`, which the spell lists use too.

use crate::animal_companion;
use crate::class_options;
use crate::encounter::Cr;
use crate::facets::{facet_label, register_facet_titles, template_cr_text};
use crate::fmt;
use crate::habitat;
use crate::library::{Library, LibraryError, use_library};
use crate::list_filter::{FacetValue, Names, RowFacets, needle};
use crate::membership::members;
use crate::rating;
use crate::revisions::EffectiveRevisions;
use crate::route::{GroupKey, ListSort, Route, navigate, replace, use_route};
use crate::row_parents;
use crate::ui_language::{UiLanguage, use_ui_language};
use crate::views::browse::{
    AzList, CHAIN_MARK_MIN, ChainMarks, FeatRowInfo, FeatRows, GROUP_THRESHOLD, LetterNav, RowTag,
    arranged, book_count_line, book_empty_line, browse_all_label, focus_first_filter,
    focus_heading_later, group_by_letter, group_by_value, kind_count_line, narrowed_count_line,
    price_key, rating_key, request_filter_focus, row_parents_of, sections_by_group,
    take_filter_focus, unknown_source_notice,
};
use crate::views::categories::{self, Lens, applied_facets};
use crate::views::crumbs::{Crumb, Crumbs, book_route};
use crate::views::discovery_language::label as ui_label;
use crate::views::discovery_language::translate as ui_text;
use crate::views::encounter::{Adding, Adds};
use crate::views::icons;
use crate::views::list_controls::{
    Controls, Filters, GroupJump, LIST_ID, TITLE_ID, controls_row, field_strip, several,
};
use crate::views::name_filter::{FILTER_BY_NAME, NameEdit};
use crate::views::scope::{FilterPill, Scope};
use crate::views::tool::{Sheets, on};
use crate::views::util::{Shared, local_resource, set_title};
use cast_iron_schema::item_slots::{ITEM_SLOTS, OTHER_SLOT};
use cast_iron_schema::{EntryId, EntryKind, EntryStub, FeatPrerequisites};
use cast_iron_search::{HABITAT_FACET, PRINTED_CR_FACET, RATED_SETS_FACET};
use leptos::prelude::*;
use std::cell::OnceCell;
use std::collections::HashMap;

/// The title of the creature list that adds to the encounter.
const ADD_CREATURES: &str = "Add creatures";

pub(super) type Facets = Vec<(String, String)>;

/// The address of a list with other choices, another name or another order.
pub(super) type RouteWith = Shared<Box<dyn Fn(Facets, String, ListSort) -> Route>>;

/// The values that a list filters by: `None` while they load.
pub(super) type LoadedFacets =
    ReadSignal<Option<Result<Shared<RowFacets>, LibraryError>>, LocalStorage>;

/// The route after a change of the choices of `field`: the other fields and the name stay, and the
/// letter goes, because the new rows may not have it.
pub(super) fn with_choices(applied: &Facets, field: &str, values: &[String]) -> Facets {
    let mut next: Facets = applied
        .iter()
        .filter(|(name, _)| name != field)
        .cloned()
        .collect();
    next.extend(values.iter().map(|v| (field.to_string(), v.clone())));
    next
}

/// What the list says when no row is left: `No Combat feats match "xyz".` with a name, else `No
/// Combat feats in your active books.` or `… in Core Rulebook.`
pub fn empty_line(
    language: UiLanguage,
    kind: EntryKind,
    applied: &Facets,
    name: &str,
    book: Option<&str>,
) -> String {
    let scope = Scope {
        kind,
        facets: applied
            .iter()
            .filter(|(field, _)| *field != categories::BOOK_MENU.field)
            .cloned()
            .collect(),
        source: None,
        source_title: None,
    };
    let name = name.trim();
    let of_books = applied.len() > scope.facets.len();
    if language == UiLanguage::German {
        let label = scope.localized_label(language);
        if !name.is_empty() {
            return format!("{label}: Keine Treffer für „{name}“.");
        }
        let books = book.unwrap_or(if of_books {
            "den ausgewählten Büchern"
        } else {
            "deinen aktiven Büchern"
        });
        return format!("{label}: Keine Einträge in {books}.");
    }
    let label = scope.phrase();
    if !name.is_empty() {
        return format!("No {label} match \"{name}\".");
    }
    let books = book.unwrap_or(match of_books {
        true => "the chosen books",
        false => "your active books",
    });
    format!("No {label} in {books}.")
}

/// What the list says about the rows that a choice leaves out only because the library has no value
/// for them: `489 NPCs and 13 monsters are not listed: the library has no type or size for them.`
/// `npcs` of the `n` rows are NPCs. Empty when there are none.
pub fn left_out_line(kind: EntryKind, n: usize, npcs: usize, fields: &[String]) -> String {
    if n == 0 {
        return String::new();
    }
    let who = if npcs == 0 {
        let (one, many) = categories::count_noun(kind);
        fmt::pluralize(n, one, many)
    } else {
        let npcs_text = fmt::pluralize(npcs, "NPC", "NPCs");
        if npcs == n {
            npcs_text
        } else {
            let rest = fmt::pluralize(n - npcs, "monster", "monsters");
            format!("{npcs_text} and {rest}")
        }
    };
    let (are, them) = if n == 1 {
        ("is", "it")
    } else {
        ("are", "them")
    };
    let fields = fields.join(" or ");
    format!("{who} {are} not listed: the library has no {fields} for {them}.")
}

/// The facet index has already restricted these rows to the active books,
/// query and other filters. An unrated creature has no place in a numeric range.
fn unrated_creatures(all: &[EntryStub], rows: &[usize]) -> AnyView {
    let link = |index: usize| {
        let stub = &all[index];
        view! { <a href=Route::entry(stub.id.clone()).href()>{stub.title.clone()}</a> }
    };
    if let [only] = rows {
        return view! { {link(*only)}" has no CR in the library." }.into_any();
    }
    let summary = format!(
        "{} creatures have no CR in the library.",
        fmt::count(rows.len())
    );
    let links = rows
        .iter()
        .map(|&i| view! { <li>{link(i)}</li> })
        .collect_view();
    view! {
        <details data-keep="unrated-creatures">
            <summary>{summary}</summary>
            <ul>{links}</ul>
        </details>
    }
    .into_any()
}

/// The revisions in force and the prerequisite lines, for a feat list.
type FeatFacts = (
    Option<Shared<EffectiveRevisions>>,
    Option<Shared<FeatPrerequisites>>,
);

/// The page. A feat list waits for the revisions, so that a revision never becomes a second row and
/// a removed or merged feat leaves the list and the count, and for the prerequisite lines, so that
/// no row grows after it is drawn.
#[component]
pub fn LiveList(
    kind: EntryKind,
    source: Option<String>,
    /// The list adds its creatures to the encounter.
    adds: bool,
) -> impl IntoView {
    let adding = adds.then(Adding::start);
    let title = if adds { ADD_CREATURES } else { kind.label() };
    let library = use_library();
    let facts = {
        let library = library.clone();
        local_resource(async move {
            if kind != EntryKind::Feat {
                return (None, None);
            }
            let revisions = library.revisions().await.ok().flatten();
            let lines = library.feat_prerequisites().await.ok().flatten();
            let facts: FeatFacts = (revisions.map(Shared::from_rc), lines.map(Shared::from_rc));
            facts
        })
    };
    move || {
        facts.with(|loaded| match loaded {
            None => view! {
                <div class="wide list-page">
                    <h1 tabindex="-1">{ui_label(title)}</h1>
                    <p class="muted list-count" role="status" aria-live="polite">{ui_label("Loading…")}</p>
                </div>
            }
            .into_any(),
            Some((revisions, lines)) => page(
                &library,
                kind,
                source.clone(),
                revisions.clone(),
                lines.clone(),
                adding,
            ),
        })
    }
}

fn page(
    library: &Library,
    kind: EntryKind,
    source: Option<String>,
    revisions: Option<Shared<EffectiveRevisions>>,
    lines: Option<Shared<FeatPrerequisites>>,
    adding: Option<Adding>,
) -> AnyView {
    let adds = adding.is_some();
    let focus_first = take_filter_focus();
    if focus_first {
        focus_first_filter();
    }
    let known = source
        .as_deref()
        .and_then(|id| library.source(id))
        .map(|source| (source.id.clone(), source.title.clone()));
    let unknown = source.is_some() && known.is_none();
    let (source, book) = known.unzip();

    // A revision changes the whole active list: its own row hides behind the original, and a
    // removed or merged feat leaves the list. A book's own list stays complete and shows the printed
    // originals, because it lists what the book holds, active or not.
    let revisions = revisions.filter(|_| source.is_none());
    let mut entries: Vec<EntryStub> = match &source {
        Some(book) => library
            .entries_of_kind(kind)
            .filter(|stub| library.stub_is_in_source(stub, book))
            .cloned()
            .collect(),
        None => library.discovery().entries_of_kind(kind).cloned().collect(),
    };
    if let Some(revisions) = &revisions {
        entries.retain(|stub| !revisions.rows().hides(&stub.id));
    }
    let (all, all_letters) = arranged(entries);
    let all: Shared<Vec<EntryStub>> = Shared::new(all);
    let total = all.len();

    // The state, from the route. The route can already name the next page while this one is still
    // drawn; the page then keeps what it shows.
    let route = use_route();
    // A class page names itself when it opens a group that serves several classes. The options of
    // the group are the same for each of them, so the class narrows nothing.
    let class_scope = Memo::new(move |previous: Option<&Option<String>>| match route.get() {
        Route::BrowseKind {
            kind: routed,
            facets,
            ..
        } if routed == kind => facets
            .iter()
            .find(|(field, _)| kind == EntryKind::ClassOption && field == CLASS_SCOPE)
            .map(|(_, value)| value.clone()),
        _ => previous.cloned().flatten(),
    });
    let state = {
        let raw_source = source.clone();
        Memo::new(
            move |previous: Option<&(Facets, String, Option<GroupKey>, ListSort)>| match route.get()
            {
                Route::BrowseKind {
                    kind: routed,
                    group,
                    facets,
                    source,
                    name,
                    sort,
                    adds: routed_adds,
                    ..
                } if routed == kind && routed_adds == adds && (unknown || source == raw_source) => {
                    let mut choices = applied_facets(kind, &facets);
                    if kind == EntryKind::Creature {
                        choices.extend(facets.into_iter().filter(|(k, _)| {
                            habitat::FIELDS.contains(&k.as_str()) || adds && k == habitat::PARTY
                        }));
                    }
                    let mut facets = choices;
                    if raw_source.is_some() {
                        facets.retain(|(field, _)| *field != categories::BOOK_MENU.field);
                    }
                    let offered = categories::list_order_of(kind)
                        .is_some_and(|(_, orders)| orders.contains(&sort));
                    if offered {
                        (facets, name, group, sort)
                    } else {
                        let letter = group.filter(|key| matches!(key, GroupKey::Letter(_)));
                        (facets, name, letter, ListSort::Name)
                    }
                }
                _ => previous.cloned().unwrap_or_default(),
            },
        )
    };
    let applied = Memo::new(move |_| state.with(|s| s.0.clone()));
    let name = Memo::new(move |_| state.with(|s| s.1.clone()));
    let sort = Memo::new(move |_| state.with(|s| s.3));
    let wanted = Memo::new(move |_| name.with(|name| needle(name)));
    let narrowed = move || applied.with(|a| !a.is_empty()) || wanted.with(|n| !n.is_empty());
    let companions = Memo::new(move |_| applied.with(|a| animal_companion::is_list(kind, a)));
    let interface_language = use_ui_language();
    let title = move || {
        let title = if adds {
            ADD_CREATURES
        } else if companions.get() {
            animal_companion::LABEL
        } else {
            kind.label()
        };
        ui_text(interface_language.get(), title)
    };
    crate::views::util::effect(move || set_title(title()));

    let specs = categories::menus(kind);
    let mut fields: Vec<&'static str> = specs.iter().map(|spec| spec.field).collect();
    // The field of the other order has a menu only for ratings.
    let order = categories::list_order_of(kind);
    if let Some((field, _)) = order
        && !fields.contains(&field)
    {
        fields.push(field);
    }
    if kind == EntryKind::Creature {
        fields.extend([HABITAT_FACET, RATED_SETS_FACET]);
    }
    if kind == EntryKind::Template {
        fields.push(PRINTED_CR_FACET);
    }
    // A list of one book has no books to choose from. A revised feat is in the book of its revision
    // too, which its row names.
    let books = match source {
        Some(_) => Vec::new(),
        None => book_values(library, &all, |stub| {
            let revisions = revisions.as_ref()?;
            revisions.rows().source_of(&stub.id).map(str::to_string)
        }),
    };
    let facets: LoadedFacets =
        {
            let (library, all) = (library.clone(), all.clone());
            local_resource(async move {
                let index = library.search_index().await?;
                if kind == EntryKind::ClassOption {
                    // The strip draws the names of the groups once, so they have to be known. A
                    // library without them shows the words of the index.
                    let _ = library.option_groups().await;
                }
                let ids: Vec<&str> = all.iter().map(|stub| stub.id.as_str()).collect();
                let mut facets = RowFacets::read(&index, &fields, &ids);
                // An older library indexes `cr` for creatures, and at most for traps.
                if matches!(kind, EntryKind::Trap | EntryKind::Haunt)
                    && !index.kind_has_facet(kind.slug(), "cr")
                {
                    facets.ignore("cr");
                }
                // An older library indexes the printed slots, which are too many and overlap.
                if facets.values("slot").iter().any(|slot| {
                    slot.value != OTHER_SLOT && !ITEM_SLOTS.contains(&slot.value.as_str())
                }) {
                    facets.ignore("slot");
                }
                // An older index has no group of a class option, and the list of the groups has.
                if kind == EntryKind::ClassOption && facets.values("group").is_empty() {
                    let groups = library.option_groups().await?.unwrap_or_default();
                    let values = groups.groups.iter().map(|group| {
                        let held = class_options::group_ids(&groups, &group.slug, |_| true);
                        FacetValue {
                            value: group.slug.clone(),
                            rows: (0..ids.len()).filter(|&i| held.contains(ids[i])).collect(),
                        }
                    });
                    facets.add("group", values.filter(|v| !v.rows.is_empty()).collect());
                }
                facets.add(categories::BOOK_MENU.field, books);
                Ok(Shared::new(facets))
            })
        };

    let edit = NameEdit::new(move |route, name| {
        let Route::BrowseKind {
            kind: now,
            name: previous,
            stat_blocks,
            ..
        } = &route
        else {
            return None;
        };
        if *now != kind {
            return None;
        }
        if *stat_blocks && *previous != name {
            crate::route::forget_disclosures_under("stat-fields");
        }
        Some(route.with_group(None).with_name(name))
    });
    let stats = (kind == EntryKind::Creature)
        .then(|| super::stat_search::Scope::new(library, wanted, edit));
    // Which rows the name leaves, then which the choices leave. The titles are made ready to
    // compare once, when the reader first types.
    #[cfg(not(feature = "single-file"))]
    let language = crate::rules_language::use_rules_language();
    let named = {
        let (all, names) = (all.clone(), Shared::new(OnceCell::<Names>::new()));
        #[cfg(not(feature = "single-file"))]
        let revisions = revisions.clone();
        Memo::new(move |_| {
            wanted.with(|needle| {
                if needle.is_empty() {
                    return vec![true; all.len()];
                }
                if let Some(stats) = stats.filter(|s| s.active.get()) {
                    return stats
                        .matches()
                        .map_or_else(|| vec![false; all.len()], |m| m.mask(&all));
                }
                let names =
                    names.get_or_init(|| Names::new(all.iter().map(|stub| stub.title.as_str())));
                // `air elemental` adds `Elemental, Air, Large` too.
                let named = if kind == EntryKind::Creature {
                    names.matching_words(needle)
                } else {
                    names.matching(needle)
                };
                #[cfg(not(feature = "single-file"))]
                let named = {
                    let mut named = named;
                    crate::list_filter::include_localized_names(
                        language,
                        needle,
                        kind == EntryKind::Creature,
                        &mut named,
                        all.iter().map(|stub| {
                            let revision = revisions
                                .as_ref()
                                .and_then(|state| state.view().in_force(&stub.id))
                                .filter(|active| active.is_revised())
                                .map(|active| &active.revision);
                            (&stub.id, revision)
                        }),
                    );
                    named
                };
                named
            })
        })
    };
    // `None` while the index loads, or when it failed and a choice needs it.
    let shown = Memo::new(move |_| {
        if stats.is_some_and(|s| s.pending() || s.error().is_some()) {
            return None;
        }
        applied.with(|applied| {
            named.with(|named| {
                if applied.is_empty() {
                    return Some(RowFacets::default().rows(applied, named));
                }
                facets.with(|loaded| match loaded {
                    Some(Ok(facets)) => Some(facets.rows(applied, named)),
                    _ => None,
                })
            })
        })
    });

    let route_with = {
        let source = source.clone();
        RouteWith::new(Box::new(move |mut facets: Facets, name, sort| {
            facets.extend(
                class_scope
                    .get()
                    .map(|class| (CLASS_SCOPE.to_string(), class)),
            );
            Route::browse_kind_facets(kind, facets)
                .with_source(source.clone())
                .with_name(name)
                .with_sort(sort)
                .with_adds(adds)
                .with_stat_blocks(stats.is_some_and(|s| s.active.get()))
        }))
    };

    // ---- the controls ----
    // The words of the fields, for the line on the rows that the library knows too little about.
    let field_words: Vec<(&'static str, String)> = specs
        .iter()
        .map(|spec| {
            let word = match spec.group {
                "CR" => "CR".to_string(),
                // An item without one price may print several.
                "Price" => "single price".to_string(),
                group => group.to_lowercase(),
            };
            (spec.field, word)
        })
        .collect();
    let controls = Controls {
        noun: categories::count_noun(kind),
        facets,
        applied,
        name,
        sort,
        named,
        route_with: route_with.clone(),
    };
    let strip = categories::strip_field(kind);
    let sheets = Sheets::new(TITLE_ID, on(|()| {}));
    let filters = Filters {
        edit,
        menus: specs
            .iter()
            .filter(|spec| Some(spec.field) != strip.map(|strip| strip.field))
            .copied()
            .chain(source.is_none().then_some(categories::BOOK_MENU))
            .collect(),
        strip,
        order,
        spell_rows: None,
        sheets,
    };
    let field = if let Some(stats) = stats {
        stats.field(name)
    } else {
        edit.field(FILTER_BY_NAME.to_string(), name.into())
    };
    let creatures = kind == EntryKind::Creature;
    let row = if creatures {
        crate::views::list_controls::creatures::bar(&controls, filters, field, adding)
    } else {
        controls_row(&controls, filters, field)
    };
    let wide = super::util::at_least_64rem();
    let rail = strip.is_some();
    let strip = strip.map(|spec| {
        // The groups of classes and races have an order of their own.
        let ordered: Option<crate::views::list_controls::Ordered> = match kind {
            EntryKind::Class => Some(|values| categories::order_groups(EntryKind::Class, values)),
            EntryKind::Race => Some(|values| categories::order_groups(EntryKind::Race, values)),
            _ => None,
        };
        let controls = controls.clone();
        move || {
            wide.get().then(|| {
                let strip = field_strip(&controls, spec, ordered);
                view! { <div class="list-side">{strip}{several(&controls, spec)}</div> }
            })
        }
    });
    let mut links: Vec<(&'static str, Route)> = Vec::new();
    for lens in categories::lenses(kind) {
        if let Lens::Link { label, route } = lens
            && !adds
            && match route {
                // These pages need files that an old library may lack.
                Route::Spells => library.has_spell_lists(),
                Route::FeatChains { .. } => library.has_relations(),
                Route::RuleList { .. } => library.has_rule_lists(),
                _ => true,
            }
        {
            links.push((label, route));
        }
    }
    let related_library = library.clone();
    let page_link = move |(label, route): (&'static str, Route)| {
        let count = match route {
            Route::RuleList { list, .. } => {
                let library = related_library.clone();
                Some(local_resource(async move {
                    let lists = library.discovery().rule_lists().await.ok()??;
                    Some(list.count(&lists))
                }))
            }
            _ => None,
        };
        view! {
            <a class="page-link" href=route.href()>
                <span>
                    {ui_label(label)}
                    {move || count.and_then(|loaded| loaded.get().flatten()).map(|n| view! {
                        <span class="list-related-count">
                            " "{fmt::count(n)}<span class="sr-only">" in active books"</span>
                        </span>
                    })}
                </span>
                {icons::chevron_right_large()}
            </a>
        }
    };
    let links = (!links.is_empty()).then(|| {
        let links = links.into_iter().map(&page_link).collect_view();
        view! { <nav class="list-related" aria-label=ui_label("Related lists")>{links}</nav> }
    });
    let companion_rules = {
        let overview = animal_companion::overview_id();
        let held = library.stub(&overview).is_some();
        move || {
            (held && companions.get())
                .then(|| page_link(("Companion rules", Route::entry(overview.clone()))))
        }
    };

    // ---- the count line ----
    let all_label = move || match (interface_language.get(), creatures) {
        (language, true) => ui_text(language, "Reset filters").to_string(),
        (UiLanguage::English, false) => format!("Show all {}", kind.label().to_lowercase()),
        (UiLanguage::German, false) => format!(
            "Alle {} anzeigen",
            ui_text(UiLanguage::German, kind.label())
        ),
    };
    // The order is no filter, so it stays.
    let all_href = Signal::derive({
        let route_with = route_with.clone();
        move || {
            route_with(
                Vec::new(),
                if creatures { name.get() } else { String::new() },
                sort.get(),
            )
            .href()
        }
    });
    let count_line = {
        let in_book = book.is_some();
        move || {
            let narrowed = narrowed();
            let Some(count) = shown.with(|rows| rows.as_ref().map(Vec::len)) else {
                if stats.is_some_and(|s| s.error().is_some()) {
                    return ().into_any();
                }
                return ui_label("Loading…").into_any();
            };
            let line = if interface_language.get() == UiLanguage::German {
                let (one, many) = categories::count_noun(kind);
                let total = fmt::pluralize(
                    total,
                    ui_text(UiLanguage::German, one),
                    ui_text(UiLanguage::German, many),
                );
                if narrowed {
                    format!("{} von {total}", fmt::count(count))
                } else {
                    total
                }
            } else if companions.get() {
                fmt::pluralize(count, "animal companion", "animal companions")
            } else if in_book {
                book_count_line(kind, count, total, narrowed)
            } else if narrowed {
                narrowed_count_line(kind, count, total)
            } else {
                kind_count_line(kind, total)
            };
            // Creature filters can keep the same result set through several name edits.
            // Bind the link to the query even when the count line does not change.
            let show_all = (if creatures { applied.with(|a| !a.is_empty()) } else {narrowed && count > 0}).then(|| {
                view! {
                    " · "
                    <a class="count-action" href=move || all_href.get() aria-label=all_label
                        on:click=focus_heading_later>
                        {ui_label(if creatures { "Reset filters" } else if companions.get() { "All class options" } else { "Show all" })}
                    </a>
                }
            });
            view! { {line}{show_all} }.into_any()
        }
    };

    let note_entries = all.clone();
    let left_out = move || {
        applied.with(|applied| {
            named.with(|named| {
                facets.with(|loaded| match loaded {
                    Some(Ok(facets)) => {
                        let (rows, fields) =
                            facets.unknown(applied, named, categories::proof_field);
                        if kind == EntryKind::Creature && fields == ["cr"] && !rows.is_empty() {
                            return unrated_creatures(&note_entries, &rows);
                        }
                        let npcs = facets
                            .values("creature_group")
                            .iter()
                            .filter(|group| group.value == "npc")
                            .flat_map(|group| &group.rows)
                            .filter(|row| rows.binary_search(row).is_ok())
                            .count();
                        let words: Vec<String> = field_words
                            .iter()
                            .filter(|(field, _)| fields.iter().any(|f| f == field))
                            .map(|(_, word)| word.clone())
                            .collect();
                        left_out_line(kind, rows.len(), npcs, &words).into_any()
                    }
                    _ => ().into_any(),
                })
            })
        })
    };

    // ---- the rows ----
    let feats = (kind == EntryKind::Feat && library.has_relations()).then(|| FeatRows {
        marks: chain_marks(library),
        prerequisites: lines,
        revisions: revisions.clone(),
    });
    // A racial trait, an archetype, a class option and an affliction name their parent on the muted
    // line, and printings of one rule fold only under the same parent. The list builds its rows once
    // the lookup has resolved, so no row is built twice. A list that the parent's own field narrows
    // to one parent names it on the strip, so its rows leave it out.
    let parents = row_parents::names_parent(kind).then(|| row_parents_of(library, kind, &all));
    let grouped = categories::grouped_by(kind);
    let chosen_book: Vec<String> = source.iter().cloned().collect();
    let body = {
        let (library, book) = (library.clone(), book.clone());
        let revisions = revisions.clone();
        // The book pill asked for focus on the first filter, so the letter does not take it.
        let skip_focus = StoredValue::new(focus_first);
        move || {
            if adding.is_some_and(|adding| !adding.ready.get()) {
                return ().into_any();
            }
            // The columns of a row come from the index, and rows that got them later would move.
            if (tagged(kind) || grouped.is_some()) && facets.with(Option::is_none) {
                return ().into_any();
            }
            if (adds || applied.with(|a| !a.is_empty()))
                && let Some(text) = facets.with(|loaded| match loaded {
                    Some(Err(error)) => Some(error.to_string()),
                    _ => None,
                })
            {
                return super::util::unreadable(text);
            }
            if let Some(text) = stats.and_then(|s| s.error()) {
                return super::util::library_error(
                    (
                        "The stat blocks can't be read. Switch to Name and back to Stat block to retry.",
                        "Die Spielwerte können nicht gelesen werden. Wechsle zu „Name“ und wieder zurück zu „Spielwerte“, um es erneut zu versuchen.",
                    ),
                    text,
                );
            }
            let (applied, name, group, sort) = state.get();
            let Some(rows) = shown.get() else {
                return ().into_any();
            };
            let one_parent = row_parents::parent_facet(kind)
                .is_some_and(|field| applied.iter().filter(|(name, _)| name == field).count() == 1);
            let parents = match parents.filter(|_| !one_parent).map(|parents| parents.get()) {
                Some(None) => return ().into_any(),
                Some(held) => held,
                None => None,
            };
            // What the other order goes by, for each row: a rating or a price. When the index has
            // failed the list stays in name order, and the line under the menus says that the
            // filters failed.
            let ordered_by = match (sort, order) {
                (ListSort::Name, _) | (_, None) => None,
                (_, Some((field, _))) => match facets.with(|loaded| {
                    loaded.as_ref().map(|loaded| {
                        let facets = loaded.as_ref().ok()?;
                        let rank: fn(&str) -> Option<u64> = if field == "cr" {
                            |value| rating::rank(value).map(u64::from)
                        } else {
                            |value| value.parse().ok()
                        };
                        (!facets.values(field).is_empty())
                            .then(|| facets.lowest(field, all.len(), &applied, rank))
                    })
                }) {
                    None => return ().into_any(),
                    Some(values) => values,
                },
            };
            // The letters link to the order that the list has, not to the one it cannot give.
            let sort = match ordered_by {
                Some(_) => sort,
                None => ListSort::Name,
            };
            let stubs: Vec<EntryStub> = rows.iter().map(|&i| all[i].clone()).collect();
            if stubs.is_empty() {
                if let Some(scope) = stats
                    && total > 0
                {
                    return crate::views::list_controls::creatures::empty(
                        &controls,
                        &applied,
                        &name,
                        book.as_deref(),
                        scope,
                    );
                }
                return empty_view(
                    kind,
                    total,
                    book.as_deref(),
                    &empty_line(
                        interface_language.get(),
                        kind,
                        &applied,
                        &name,
                        book.as_deref(),
                    ),
                    &all_label(),
                    &all_href.get(),
                );
            }
            // The order and the letter sections follow the titles that are left: a modifier title
            // sits after its base only while the base is in the list.
            let (stubs, letters) = if rows.len() == total {
                // RowFacets returns a subsequence in the original order.
                (stubs, all_letters.clone())
            } else {
                arranged(stubs)
            };
            // A revised row names the book that revised it, not the book that printed the original.
            // Any other row names the book the list is filtered by, else the member book the active
            // books select, so it never names a disabled primary book.
            let row_source = |stub: &EntryStub| -> String {
                crate::membership::listed_book(
                    revisions
                        .as_ref()
                        .and_then(|state| state.rows().source_of(&stub.id)),
                    stub,
                    &chosen_book,
                    || library.row_book(stub),
                )
                .unwrap_or_default()
                .to_owned()
            };
            // The rows that add say their ratings, so they wait for the index.
            let ratings = match adding {
                None => None,
                Some(_) => {
                    let read = facets.with(|loaded| match loaded {
                        Some(Ok(facets)) => Some(ratings(facets, all.len())),
                        _ => None,
                    });
                    if read.is_none() {
                        return ().into_any();
                    }
                    read
                }
            };
            let books: Vec<String> = stubs.iter().map(row_source).collect();
            let show_source = books.iter().any(|book| *book != books[0])
                || (book.is_none() && companions.get_untracked());
            let title_of = |id: &String| library.source(id).map(|source| source.title.clone());
            let source_titles: Vec<Option<String>> = books.iter().map(title_of).collect();
            if let Some(field) = grouped {
                return grouped_view(kind, field, &all, &rows, facets, &|stub| {
                    show_source.then(|| title_of(&row_source(stub))).flatten()
                });
            }
            let tags = facets
                .with(|loaded| {
                    Some(tags(
                        kind,
                        loaded.as_ref()?.as_ref().ok()?,
                        &all,
                        &stubs,
                        &applied,
                    ))
                })
                .flatten()
                .map(Shared::new);
            let adds = adding.zip(ratings).map(|(adding, mut ratings)| {
                let mut position: HashMap<EntryId, usize> = HashMap::with_capacity(rows.len());
                position.extend(rows.iter().map(|&i| (all[i].id.clone(), i)));
                let ratings = stubs
                    .iter()
                    .map(|stub| std::mem::take(&mut ratings[position[&stub.id]]))
                    .collect();
                let by_rating = ordered_by.is_some();
                Adds::new(adding, &stubs, ratings, &source_titles, by_rating)
            });
            let by_price = matches!(sort, ListSort::PriceUp | ListSort::PriceDown);
            let values: Option<Vec<Option<u64>>> = ordered_by.map(|values| {
                let mut position: HashMap<EntryId, usize> = HashMap::with_capacity(rows.len());
                position.extend(rows.iter().map(|&i| (all[i].id.clone(), i)));
                stubs
                    .iter()
                    .map(|stub| values[position[&stub.id]])
                    .collect()
            });
            // In price order each row says its price, and a template always says its CR.
            let notes = match &values {
                Some(values) if by_price => Some(
                    values
                        .iter()
                        .map(|copper| copper.map(fmt::coins))
                        .collect::<Vec<_>>(),
                ),
                _ if kind == EntryKind::Template => facets
                    .with(|loaded| Some(cr_notes(loaded.as_ref()?.as_ref().ok()?, &all, &stubs))),
                _ => None,
            }
            .map(Shared::new);
            let heading = match values {
                None => "All, A to Z",
                Some(_) if by_price => "All, by price",
                Some(_) => "All, by CR",
            };
            let groups = match values {
                None => group_by_letter(&letters),
                Some(values) => group_by_value(
                    &values,
                    matches!(sort, ListSort::RatingDown | ListSort::PriceDown),
                    if by_price { price_key } else { rating_key },
                ),
            };
            let requested = group.filter(|key| groups.iter().any(|(held, _)| held == key));
            let selected = requested.or_else(|| groups.first().map(|(key, _)| *key));
            let base = (*route_with)(applied, name, sort);
            // A group the list does not have still opens the first one; the address follows.
            if group.is_some() && requested.is_none() {
                let route = base.clone();
                crate::views::util::effect(move || replace(&route));
            }
            let focus = requested.is_some()
                && !skip_focus.try_update_value(std::mem::take).unwrap_or(false);
            let keys: Vec<GroupKey> = groups.iter().map(|(key, _)| *key).collect();
            let long = stubs.len() > GROUP_THRESHOLD;
            let nav =
                long.then(|| view! { <LetterNav base=base.clone() keys=keys.clone() selected /> });
            let jump = long.then(|| GroupJump {
                base: base.clone(),
                keys: Shared::new(keys),
                selected,
                sheets,
            });
            // One chosen type stands on the strip, so the rows of a phone say the next thing.
            let one = strip_choices(&state.with_untracked(|s| s.0.clone()), kind) == 1;
            view! {
                {nav}
                <h2 class="sr-only">{heading}</h2>
                <div class="kind-list" data-kind=kind.slug() data-one=one.then_some("")>
                    <AzList kind base
                        feats=feats.clone() groups stubs source_titles show_source
                        parents notes selected focus adds tags jump matches=stats.and_then(|s| s.matches()) />
                </div>
            }
            .into_any()
        }
    };

    // ---- the page ----
    let remove_filter = move |title: &str| {
        let label = interface_language
            .get()
            .text("Remove filter", "Filter entfernen");
        format!("{label}: {title}")
    };
    let pill = book.clone().map(|title| {
        view! {
            <div class="book-filter">
                <FilterPill label=title.clone() name=remove_filter(&title)
                    on_remove=Callback::new(move |()| {
                        request_filter_focus();
                        navigate(&route.get_untracked().with_source(None));
                    }) />
            </div>
        }
    });
    let class_pill = {
        let library = library.clone();
        move || {
            let class = EntryId::parse(&class_scope.get()?).ok()?;
            let title = library
                .stub(&class)
                .map_or_else(|| class.to_string(), |stub| stub.title.clone());
            Some(view! {
                <div class="book-filter">
                    <FilterPill label=title.clone() name=remove_filter(&title)
                        on_remove=Callback::new(move |()| {
                            let mut next = route.get_untracked();
                            if let Route::BrowseKind { facets, .. } = &mut next {
                                facets.retain(|(field, _)| field != CLASS_SCOPE);
                            }
                            navigate(&next);
                            focus_first_filter();
                        }) />
                </div>
            })
        }
    };
    let notice = unknown.then(|| view! {
        <p class="notice" role="status">{move || match interface_language.get() {
            UiLanguage::English => unknown_source_notice(kind),
            UiLanguage::German => {
                let kinds = ui_text(UiLanguage::German, kind.label());
                format!("Dieses Buch fehlt in deiner Bibliothek. Die Liste zeigt daher alle {kinds}.")
            }
        }}</p>
    });
    let revision_note = revisions
        .as_ref()
        .and_then(|state| state.rows().removed_note())
        .map(|(n, source)| {
            let book = library
                .source(source)
                .map_or_else(|| source.to_string(), |source| source.title.clone());
            let feats = fmt::pluralize(n, "feat", "feats");
            view! {
                <p class="muted revision-note">
                    {format!("{feats} removed or merged by {book}")}
                </p>
            }
        });
    // A list filtered by a book the library holds sits under that book (#571).
    let crumbs = if adds {
        vec![
            Crumb::new("Tools", Route::Quick),
            Crumb::new("Encounter", Route::Encounter),
        ]
    } else {
        source
            .as_deref()
            .zip(book.as_deref())
            .map(|(id, title)| vec![Crumb::new(title, book_route(library, id))])
            .unwrap_or_default()
    };
    let has_strip = move || rail && wide.get();
    let is_narrowed = Memo::new(move |_| narrowed());
    view! {
        <div class="wide list-page" class:encounter-list=adds class:creature-list=creatures>
            <Crumbs items=crumbs />
            <div class="list-head">
                <h1 id=TITLE_ID tabindex="-1">{title}</h1>
                <span class="list-total" aria-hidden="true">{fmt::count(total)}</span>
                {links}{companion_rules}
            </div>
            {notice}
            {pill}
            {class_pill}
            <div class="list-parts" id=LIST_ID class:has-strip=has_strip>
                {strip}
                <div class="list-main">
                    {row}
                    {(matches!(kind, EntryKind::Creature | EntryKind::Spell) && !adds)
                        .then(|| super::saved_searches::list(edit, facets))}
                    <p class="muted list-count" class:sr-only=move || !creatures && wide.get() && !is_narrowed.get()
                        role="status" aria-live="polite">{count_line}</p>
                    <div class="muted list-note" role="status" aria-atomic="false">{left_out}</div>
                    {body}
                    {revision_note}
                </div>
            </div>
            {adding.map(Adding::foot)}
            {sheets.dialog(|| false)}
        </div>
    }
    .into_any()
}

/// The facet of an address that names the class whose page opened a shared group of options.
const CLASS_SCOPE: &str = "class_scope";

/// How many values of the strip are chosen.
fn strip_choices(applied: &Facets, kind: EntryKind) -> usize {
    let field = categories::strip_field(kind).map(|spec| spec.field);
    applied
        .iter()
        .filter(|(name, _)| Some(name.as_str()) == field)
        .count()
}

/// The active books that hold the rows. Even a sole book can be named by a saved or shared
/// filter. `also` names one more book of an entry.
fn book_values(
    library: &Library,
    all: &[EntryStub],
    also: impl Fn(&EntryStub) -> Option<String>,
) -> Vec<FacetValue> {
    let mut values: Vec<FacetValue> = Vec::new();
    for (row, stub) in all.iter().enumerate() {
        for book in members(stub).iter().cloned().chain(also(stub)) {
            if library.book_active(&book) {
                FacetValue::put(&mut values, &book, row);
            }
        }
    }
    named_books(library, values)
}

/// The values of a filter by book with the titles that the reader sees.
pub(super) fn named_books(library: &Library, values: Vec<FacetValue>) -> Vec<FacetValue> {
    register_facet_titles(
        categories::BOOK_MENU.field,
        values.iter().map(|value| {
            let title = library.source(&value.value).map(|book| book.title.clone());
            (
                value.value.clone(),
                title.unwrap_or_else(|| value.value.clone()),
            )
        }),
    );
    values
}

/// Whether the rows of a kind say what they are beside the name.
fn tagged(kind: EntryKind) -> bool {
    matches!(
        kind,
        EntryKind::Feat | EntryKind::Creature | EntryKind::Trait
    )
}

/// What each row of `stubs` says beside its name. `all` is what the facets count.
fn tags(
    kind: EntryKind,
    facets: &RowFacets,
    all: &[EntryStub],
    stubs: &[EntryStub],
    applied: &Facets,
) -> Option<Vec<RowTag>> {
    if !tagged(kind) {
        return None;
    }
    let mut position: HashMap<&EntryId, usize> = HashMap::with_capacity(all.len());
    position.extend(all.iter().enumerate().map(|(i, stub)| (&stub.id, i)));
    let mut rows: Vec<RowTag> = vec![RowTag::default(); all.len()];
    let field = categories::strip_field(kind)?.field;
    for value in facets.values(field) {
        // Most feats are general, so only the other types are worth a word.
        if field == "feat_type" && value.value.eq_ignore_ascii_case("general") {
            continue;
        }
        let label = facet_label(field, &value.value);
        for &row in &value.rows {
            let tag = &mut rows[row].tag;
            if !tag.is_empty() {
                tag.push_str(", ");
            }
            tag.push_str(&label);
        }
    }
    if kind == EntryKind::Creature {
        if habitat::active(applied) {
            for value in facets.values(HABITAT_FACET) {
                let text = habitat::evidence(&value.value, applied);
                for &row in &value.rows {
                    rows[row].environment.clone_from(&text);
                }
            }
        }
        for value in facets.values(RATED_SETS_FACET) {
            for &row in &value.rows {
                rows[row].rated_sets = value.value.parse().unwrap_or_default();
            }
        }
        for value in facets.values("size") {
            for &row in &value.rows {
                rows[row].size = facet_label("size", &value.value);
            }
        }
        for (row, ratings) in ratings(facets, all.len()).into_iter().enumerate() {
            rows[row].cr = crate::encounter::saved::range_text(&ratings);
        }
    }
    Some(
        stubs
            .iter()
            .map(|stub| std::mem::take(&mut rows[position[&stub.id]]))
            .collect(),
    )
}

/// The rows of a short kind under headings by its field. A book that all rows of a group share
/// stands once, in the heading.
fn facet_heading(field: &str, label: &str) -> String {
    crate::views::discovery_language::facet(use_ui_language().get(), field, label).to_owned()
}

fn grouped_view(
    kind: EntryKind,
    field: &'static str,
    all: &[EntryStub],
    rows: &[usize],
    facets: LoadedFacets,
    book_of: &dyn Fn(&EntryStub) -> Option<String>,
) -> AnyView {
    let left: Vec<EntryStub> = rows.iter().map(|&row| all[row].clone()).collect();
    let groups = facets.with(|loaded| {
        let Some(Ok(facets)) = loaded else {
            return Vec::new();
        };
        let held = facets.values(field);
        let values: Vec<String> = held.iter().map(|value| value.value.clone()).collect();
        categories::order_groups(kind, &values)
            .into_iter()
            .map(|group| {
                let rows = held.iter().filter(|value| value.value == group);
                let mut ids = std::collections::HashSet::new();
                ids.extend(
                    rows.flat_map(|value| &value.rows)
                        .map(|&row| all[row].id.to_string()),
                );
                (group, ids)
            })
            .collect()
    });
    let sections = sections_by_group(field, &left, &groups)
        .into_iter()
        .enumerate()
        .map(|(i, (label, stubs))| {
            let books: Vec<Option<String>> = stubs.iter().map(book_of).collect();
            let shared = books.iter().all(|book| *book == books[0]);
            let book = books[0].clone().filter(|_| shared);
            let heading = format!("group-{i}");
            let labelled = heading.clone();
            view! {
                <section class="letter-group" aria-labelledby=labelled>
                    <h2 class="letter-head" id=heading>
                        {facet_heading(field, &label)}{book.map(|book| view! { " "<span class="letter-count">{book}</span> })}
                    </h2>
                    <AzList kind base=Route::browse_kind(kind) groups=Vec::new() stubs
                        source_titles=books show_source=!shared parents=None selected=None focus=false />
                </section>
            }
        })
        .collect_view();
    view! { <div class="kind-list" data-kind=kind.slug()>{sections}</div> }.into_any()
}

/// What an order is called.
pub(super) fn sort_label(order: ListSort, orders: &[ListSort]) -> &'static str {
    match order {
        ListSort::Name if orders.contains(&ListSort::Page) => "A to Z",
        ListSort::Name => "Name",
        ListSort::Page => "Page order",
        ListSort::RatingUp => "Lowest CR",
        ListSort::RatingDown => "Highest CR",
        ListSort::PriceUp => "Lowest price",
        ListSort::PriceDown => "Highest price",
    }
}

/// The order of the list: a native select, so a phone shows its own picker.
pub(super) fn sort_select(
    sort: Memo<ListSort>,
    orders: &[ListSort],
    on_change: impl Fn(ListSort) + 'static,
) -> AnyView {
    let options = std::iter::once(&ListSort::Name)
        .chain(orders)
        .map(|&order| {
            let label = ui_label(sort_label(order, orders));
            view! {
                <option value=order.slug().unwrap_or("") selected=move || sort.get() == order>
                    {label}
                </option>
            }
        })
        .collect_view();
    view! {
        <label class="select-field list-sort">
            <span>{ui_label("Sort")}</span>
            <select prop:value=move || sort.get().slug().unwrap_or("")
                on:change=move |ev| on_change(ListSort::parse(&event_target_value(&ev)))>
                {options}
            </select>
        </label>
    }
    .into_any()
}

/// The CR of each template of `stubs` as printed: `CR +1 or +2`. `all` is what the facets count.
fn cr_notes(facets: &RowFacets, all: &[EntryStub], stubs: &[EntryStub]) -> Vec<Option<String>> {
    let mut printed: HashMap<&EntryId, &str> = HashMap::new();
    for value in facets.values(PRINTED_CR_FACET) {
        printed.extend(
            value
                .rows
                .iter()
                .map(|&i| (&all[i].id, value.value.as_str())),
        );
    }
    let note = |stub: &EntryStub| printed.get(&stub.id).map(|text| template_cr_text(text));
    stubs.iter().map(note).collect()
}

/// The challenge ratings of each of `n` rows.
fn ratings(facets: &RowFacets, n: usize) -> Vec<Vec<Cr>> {
    let mut ratings = vec![Vec::new(); n];
    for value in facets.values("cr") {
        if let Some(cr) = Cr::parse(&value.value) {
            for &row in &value.rows {
                ratings[row].push(cr);
            }
        }
    }
    ratings
}

/// The state of a list with no row, with the ways out. A book that holds none of the kind says so.
fn empty_view(
    kind: EntryKind,
    total: usize,
    book: Option<&str>,
    line: &str,
    all_label: &str,
    all_href: &str,
) -> AnyView {
    if let Some(book) = book.filter(|_| total == 0) {
        let (line, browse) = match use_ui_language().get() {
            UiLanguage::English => (book_empty_line(kind, book), browse_all_label(kind)),
            UiLanguage::German => {
                let kinds = ui_text(UiLanguage::German, kind.label());
                (
                    format!("{kinds}: Keine Einträge in {book}."),
                    format!("Alle {kinds} anzeigen"),
                )
            }
        };
        return view! {
            <p>{line}</p>
            <p class="empty-actions">
                <a class="count-action" href=Route::browse_kind(kind).href()>
                    {browse}
                </a>
            </p>
        }
        .into_any();
    }
    view! {
        <p>{line.to_string()}</p>
        <p class="empty-actions">
            <a class="count-action" href=all_href.to_string() on:click=focus_heading_later>
                {all_label.to_string()}
            </a>
            " · "
            <a class="count-action" href=Route::books_manage().href()>{ui_label("Manage books")}</a>
        </p>
    }
    .into_any()
}

/// Feats that open a long chain carry a marker. The numbers come from the relations graph, read
/// once for the page; the rows do not wait for them.
fn chain_marks(library: &Library) -> ChainMarks {
    let library = library.clone();
    local_resource(async move {
        // The labels read the whole graph: an add-on's row names its own label even while its
        // base's book is inactive. The marks read the effective graph, so a chain follows a revised
        // feat's prerequisites and neither a revision nor a removed or merged feat inflates a
        // visible row's count.
        let all = library.relations().await.ok().flatten()?;
        let revisions = library.revisions().await.ok().flatten()?;
        Some(Shared::new(FeatRowInfo {
            marks: revisions.graph().long_chains(CHAIN_MARK_MIN),
            addons: all.addon_labels(),
        }))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facet(field: &str, value: &str) -> (String, String) {
        (field.to_string(), value.to_string())
    }

    #[test]
    fn the_line_on_left_out_rows_counts_them_and_names_the_missing_data() {
        let words = |words: &[&str]| words.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        let kind = EntryKind::Creature;
        assert_eq!(left_out_line(kind, 0, 0, &[]), "");
        assert_eq!(
            left_out_line(kind, 1502, 1489, &words(&["type", "size"])),
            "1,489 NPCs and 13 monsters are not listed: the library has no type or size for them."
        );
        assert_eq!(
            left_out_line(kind, 1, 1, &words(&["type"])),
            "1 NPC is not listed: the library has no type for it."
        );
        assert_eq!(
            left_out_line(kind, 2, 0, &words(&["CR"])),
            "2 creatures are not listed: the library has no CR for them."
        );
    }

    #[test]
    fn the_line_on_left_out_items_says_they_have_no_single_price() {
        assert_eq!(
            left_out_line(EntryKind::Item, 2820, 0, &["single price".to_string()]),
            "2,820 items are not listed: the library has no single price for them."
        );
    }

    #[test]
    fn new_choices_replace_their_own_field_only() {
        let applied = vec![facet("size", "large"), facet("feat_type", "Combat")];
        assert_eq!(
            with_choices(&applied, "feat_type", &["Combat".into(), "Teamwork".into()]),
            [
                facet("size", "large"),
                facet("feat_type", "Combat"),
                facet("feat_type", "Teamwork")
            ]
        );
        assert_eq!(
            with_choices(&applied, "feat_type", &[]),
            [facet("size", "large")]
        );
    }

    #[test]
    fn an_empty_list_names_what_narrowed_it() {
        let kind = EntryKind::Feat;
        let combat = vec![facet("feat_type", "Combat")];
        let two = vec![facet("feat_type", "Combat"), facet("feat_type", "Teamwork")];
        assert_eq!(
            empty_line(UiLanguage::English, kind, &combat, "", None),
            "No Combat feats in your active books."
        );
        assert_eq!(
            empty_line(UiLanguage::English, kind, &two, " xyz ", None),
            "No Combat or Teamwork feats match \"xyz\"."
        );
        assert_eq!(
            empty_line(UiLanguage::English, kind, &vec![], "xyz", None),
            "No feats match \"xyz\"."
        );
        assert_eq!(
            empty_line(
                UiLanguage::English,
                kind,
                &combat,
                "",
                Some("Core Rulebook")
            ),
            "No Combat feats in Core Rulebook."
        );
        let book = vec![facet("feat_type", "Combat"), facet("book", "core-rulebook")];
        assert_eq!(
            empty_line(UiLanguage::English, kind, &book, "", None),
            "No Combat feats in the chosen books."
        );
        let cheap = vec![facet("price_band", "0-1")];
        assert_eq!(
            empty_line(UiLanguage::English, EntryKind::Item, &cheap, "xyz", None),
            "No items priced up to 1 gp match \"xyz\"."
        );
    }
}
