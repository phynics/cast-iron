//! A kind's A to Z list that filters in place (#919): menus of several values, a name field, the
//! letter bar and the rows, over one set of entries.
//!
//! The route is the only state (`?facet=…&facet=…&name=…&sort=…&l=…`). A tick is one history entry and
//! typing replaces the entry, and neither rebuilds the page: the panel stays open and focus stays
//! where it is. The router therefore keys the page by [`page_key`], and the page reads the rest from
//! the route itself. `categories::filters_in_place` lists the kinds; the other kinds use
//! `browse::BrowseKind`, whose single-choice menus open a new page.

use crate::encounter::Cr;
use crate::fmt;
use crate::library::{Library, LibraryError, use_library};
use crate::list_filter::{Names, RowFacets, needle};
use crate::rating::{self, End, Shown};
use crate::revisions::EffectiveRevisions;
use crate::route::{GroupKey, ListSort, Route, navigate, push, replace, use_route};
use crate::row_parents;
use crate::views::browse::{
    AzList, CHAIN_MARK_MIN, ChainMarks, FeatRowInfo, FeatRows, GROUP_THRESHOLD, LetterNav,
    arranged, book_count_line, book_empty_line, browse_all_label, focus_first_filter,
    focus_heading_later, group_by_letter, group_by_value, kind_count_line, narrowed_count_line,
    price_key, rating_key, request_filter_focus, sorted_of_kind, sorted_of_kind_in_source,
    take_filter_focus, unknown_source_notice,
};
use crate::views::categories::{self, Lens, applied_facets};
use crate::views::crumbs::{Crumb, Crumbs, book_route};
use crate::views::encounter::{Adding, Adds};
use crate::views::filter_menu::{
    MenuSpec, MenuState, MultiFilterMenuPanel, MultiOption, menu_button, multi_trigger_text,
    one_open,
};
use crate::views::icons;
use crate::views::name_filter::{FILTER_BY_NAME, name_field};
use crate::views::scope::{FilterPill, Scope};
use crate::views::search::{facet_label, sort_facet_pairs, template_cr_text};
use crate::views::util::{Shared, local_resource, set_title};
use cast_iron_schema::item_slots::{ITEM_SLOTS, OTHER_SLOT};
use cast_iron_schema::{EntryId, EntryKind, EntryStub, FeatPrerequisites};
use cast_iron_search::PRINTED_CR_FACET;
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

/// The part of a list's route that names the page. The letter, the choices and the name are the
/// page's own state, so a change of them must not rebuild it.
pub fn page_key(kind: EntryKind, source: Option<String>, adds: bool) -> Route {
    Route::browse_kind(kind).with_source(source).with_adds(adds)
}

/// True when `next` is the list that `previous` shows, with other choices, another name or another
/// order. The frame then leaves scroll and focus alone. Another letter is a jump, which the frame handles.
pub fn same_list(previous: &Route, next: &Route) -> bool {
    match (previous, next) {
        (
            Route::BrowseKind {
                kind,
                facets,
                source,
                name,
                sort,
                adds,
                ..
            },
            Route::BrowseKind {
                kind: next_kind,
                facets: next_facets,
                source: next_source,
                name: next_name,
                sort: next_sort,
                adds: next_adds,
                ..
            },
        ) => {
            categories::filters_in_place(*kind)
                && kind == next_kind
                && source == next_source
                && adds == next_adds
                && (facets != next_facets || name != next_name || sort != next_sort)
        }
        _ => false,
    }
}

/// The route after a change of the choices of `field`: the other fields and the name stay, and the
/// letter goes, because the new rows may not have it.
fn with_choices(applied: &Facets, field: &str, values: &[String]) -> Facets {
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
pub fn empty_line(kind: EntryKind, applied: &Facets, name: &str, book: Option<&str>) -> String {
    let scope = Scope {
        kind,
        facets: applied.clone(),
        source: None,
        source_title: None,
    };
    let label = scope.phrase();
    let name = name.trim();
    if !name.is_empty() {
        return format!("No {label} match \"{name}\".");
    }
    format!("No {label} in {}.", book.unwrap_or("your active books"))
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
    set_title(title);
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
                    <h1 tabindex="-1">{title}</h1>
                    <p class="muted list-count" role="status" aria-live="polite">"Loading…"</p>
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
        request_animation_frame(|| focus_first_filter(120));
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
    let mut all = match &source {
        Some(source) => sorted_of_kind_in_source(library, kind, source),
        None => sorted_of_kind(library, kind),
    };
    if let Some(revisions) = &revisions {
        all.retain(|stub| !revisions.rows().hides(&stub.id));
    }
    let all: Shared<Vec<EntryStub>> = Shared::new(all);
    let total = all.len();

    // The state, from the route. The route can already name the next page while this one is still
    // drawn; the page then keeps what it shows.
    let route = use_route();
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
                } if routed == kind && routed_adds == adds && (unknown || source == raw_source) => {
                    let facets = applied_facets(kind, &facets);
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

    let specs: Vec<MenuSpec> = categories::lenses(kind)
        .into_iter()
        .filter_map(|lens| match lens {
            Lens::Menu(spec) => Some(spec),
            Lens::Link { .. } => None,
        })
        .collect();
    let mut fields: Vec<&'static str> = specs.iter().map(|spec| spec.field).collect();
    // The field of the other order has a menu only for ratings.
    let order = categories::list_order_of(kind);
    if let Some((field, _)) = order
        && !fields.contains(&field)
    {
        fields.push(field);
    }
    if kind == EntryKind::Template {
        fields.push(PRINTED_CR_FACET);
    }
    let facets: LoadedFacets =
        {
            let (library, all) = (library.clone(), all.clone());
            local_resource(async move {
                let index = library.search_index().await?;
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
                Ok(Shared::new(facets))
            })
        };

    // Which rows the name leaves, then which the choices leave. The titles are made ready to
    // compare once, when the reader first types.
    let named = {
        let (all, names) = (all.clone(), Shared::new(OnceCell::<Names>::new()));
        Memo::new(move |_| {
            wanted.with(|needle| {
                if needle.is_empty() {
                    return vec![true; all.len()];
                }
                let names =
                    names.get_or_init(|| Names::new(all.iter().map(|stub| stub.title.as_str())));
                // `air elemental` adds `Elemental, Air, Large` too.
                if adds {
                    names.matching_words(needle)
                } else {
                    names.matching(needle)
                }
            })
        })
    };
    // `None` while the index loads, or when it failed and a choice needs it.
    let shown = Memo::new(move |_| {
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
        RouteWith::new(Box::new(move |facets, name, sort| {
            Route::browse_kind_facets(kind, facets)
                .with_source(source.clone())
                .with_name(name)
                .with_sort(sort)
                .with_adds(adds)
        }))
    };

    // ---- the filter row ----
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
    let leading = categories::leading_menus(kind).min(specs.len());
    let extra_fields: Vec<&'static str> = specs[leading..].iter().map(|spec| spec.field).collect();
    let (mut buttons, mut panels, mut states) = (Vec::new(), Vec::new(), Vec::new());
    for spec in specs {
        let state = MenuState::new();
        let (button, panel) = menu(
            categories::count_noun(kind),
            spec,
            state,
            facets,
            applied,
            name,
            sort,
            named,
            route_with.clone(),
        );
        buttons.push(button);
        panels.push(panel);
        states.push(state);
    }
    one_open(&states);
    let extra = more_filters(
        buttons.split_off(leading),
        states.split_off(leading),
        extra_fields,
        applied,
    );
    let sort_control = order.map(|(field, orders)| {
        let route_with = route_with.clone();
        // A library without the field for this kind has no order to offer.
        let held = Memo::new(move |_| {
            facets.with(
                |loaded| !matches!(loaded, Some(Ok(facets)) if facets.values(field).is_empty()),
            )
        });
        move || {
            let route_with = route_with.clone();
            held.get().then(|| {
                sort_select(sort, &orders, move |order| {
                    push(&(*route_with)(
                        applied.get_untracked(),
                        name.get_untracked(),
                        order,
                    ));
                })
            })
        }
    });
    let links = categories::lenses(kind)
        .into_iter()
        .filter_map(|lens| match lens {
            Lens::Link { label, route }
                if !matches!(route, Route::FeatChains { .. }) || library.has_relations() =>
            {
                Some(view! {
                    <a class="page-link" href=route.href()>
                        <span>{label}</span>
                        {icons::chevron_right_large()}
                    </a>
                })
            }
            _ => None,
        })
        .collect_view();
    let failed = move || {
        facets.with(|loaded| matches!(loaded, Some(Err(_)))).then(
            || view! { <p class="hint">"The filters could not be loaded. Search still works."</p> },
        )
    };
    let field = name_field(
        FILTER_BY_NAME.to_string(),
        name.into(),
        |route, name| match &route {
            Route::BrowseKind { kind, .. } if categories::filters_in_place(*kind) => {
                Some(route.with_group(None).with_name(name))
            }
            _ => None,
        },
    );

    // ---- the count line ----
    let all_label = format!("Show all {}", kind.label().to_lowercase());
    // The order is no filter, so it stays.
    let all_href = Signal::derive({
        let route_with = route_with.clone();
        move || route_with(Vec::new(), String::new(), sort.get()).href()
    });
    let count_line = {
        let all_label = all_label.clone();
        let in_book = book.is_some();
        move || {
            let narrowed = narrowed();
            let Some(count) = shown.with(|rows| rows.as_ref().map(Vec::len)) else {
                return "Loading…".into_any();
            };
            let line = if in_book {
                book_count_line(kind, count, total, narrowed)
            } else if narrowed {
                narrowed_count_line(kind, count, total)
            } else {
                kind_count_line(kind, total)
            };
            // An empty result says `Show all` once, in the block below the line. The link leaves
            // with the filters it clears, so focus goes to the title.
            let show_all = (narrowed && count > 0).then(|| {
                view! {
                    " · "
                    <a class="count-action" href=all_href.get() aria-label=all_label.clone()
                        on:click=|_| focus_heading_later()>"Show all"</a>
                }
            });
            view! { {line}{show_all} }.into_any()
        }
    };

    let left_out = move || {
        applied.with(|applied| {
            named.with(|named| {
                facets.with(|loaded| match loaded {
                    Some(Ok(facets)) => {
                        let (rows, fields) =
                            facets.unknown(applied, named, categories::proof_field);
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
                        left_out_line(kind, rows.len(), npcs, &words)
                    }
                    _ => String::new(),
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
    // An affliction names its creature, from the catalog (#575).
    let parents = (kind == EntryKind::Affliction).then(|| {
        let title_of = |id: &EntryId| library.stub(id).map(|stub| stub.title.clone());
        Shared::new(row_parents::from_stub_parents(&all, &title_of))
    });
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
            if (adds || applied.with(|a| !a.is_empty()))
                && let Some(text) = facets.with(|loaded| match loaded {
                    Some(Err(error)) => Some(error.to_string()),
                    _ => None,
                })
            {
                return view! { <p class="error" role="alert">{text}</p> }.into_any();
            }
            let (applied, name, group, sort) = state.get();
            let Some(rows) = shown.get() else {
                return ().into_any();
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
                return empty_view(
                    kind,
                    total,
                    book.as_deref(),
                    &empty_line(kind, &applied, &name, book.as_deref()),
                    &all_label,
                    &all_href.get(),
                );
            }
            // The order and the letter sections follow the titles that are left: a modifier title
            // sits after its base only while the base is in the list.
            let (stubs, letters) = arranged(stubs);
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
            let show_source = books.iter().any(|book| *book != books[0]);
            let source_titles: Vec<Option<String>> = books
                .iter()
                .map(|id| library.source(id).map(|source| source.title.clone()))
                .collect();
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
            let jump = (stubs.len() > GROUP_THRESHOLD).then(|| {
                let keys = groups.iter().map(|(key, _)| *key).collect();
                view! { <LetterNav base=base.clone() keys selected /> }
            });
            view! {
                {jump}
                <h2 class="sr-only">{heading}</h2>
                <AzList kind base
                    feats=feats.clone() groups stubs source_titles show_source
                    parents=parents.clone() notes selected focus adds />
            }
            .into_any()
        }
    };

    // ---- the page ----
    let pill = book.clone().map(|title| {
        view! {
            <div class="book-filter">
                <FilterPill label=title.clone() name=format!("Remove filter: {title}")
                    on_remove=Callback::new(move |()| {
                        request_filter_focus();
                        navigate(&route.get_untracked().with_source(None));
                    }) />
            </div>
        }
    });
    let notice = unknown
        .then(|| view! { <p class="notice" role="status">{unknown_source_notice(kind)}</p> });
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
    let no_legend = move || {
        kind != EntryKind::Feat
            || shown.with(|rows| rows.as_ref().is_none_or(|rows| rows.is_empty()))
    };
    view! {
        <div class="wide list-page" class:encounter-list=adds>
            <Crumbs items=crumbs />
            <h1 tabindex="-1">{if adds { ADD_CREATURES } else { kind.label() }}</h1>
            {notice}
            {pill}
            <p class="muted list-count" role="status" aria-live="polite">{count_line}</p>
            <div class="lenses">
                <div class="filter-row">{buttons}{extra}{sort_control}{links}</div>
                {panels}
                {failed}
            </div>
            {field}
            <p class="muted list-note" role="status">{left_out}</p>
            <p class="muted chain-legend" hidden=no_legend>
                {icons::chain_mark("Feat chain")}
                <span>" Marks feats that lead to more than 5 other feats."</span>
            </p>
            {body}
            {revision_note}
            {adding.map(Adding::foot)}
        </div>
    }
    .into_any()
}

/// The menus after the leading ones, and the button that shows them on a phone. From 48rem they are
/// always in the row and the button is gone (`web/styles.css`). A hidden menu that narrows the list
/// is counted in the button, so no filter works unseen.
fn more_filters(
    buttons: Vec<AnyView>,
    states: Vec<MenuState>,
    fields: Vec<&'static str>,
    applied: Memo<Facets>,
) -> Option<AnyView> {
    if buttons.is_empty() {
        return None;
    }
    let open = RwSignal::new(false);
    let on = Memo::new(move |_| {
        applied.with(|applied| {
            fields
                .iter()
                .filter(|field| applied.iter().any(|(name, _)| name == *field))
                .count()
        })
    });
    let toggle = move |_| {
        // A panel stands under its button, so it closes with it.
        if open.get_untracked() {
            for state in &states {
                state.close();
            }
        }
        open.update(|open| *open = !*open);
    };
    let text = move || match on.get() {
        0 => "More filters".to_string(),
        n => format!("More: {n} on"),
    };
    Some(
        view! {
            <div class="filter-menu filter-more">
                <button type="button" class="filter-btn" class:filter-btn-on=move || on.get() != 0
                    aria-expanded=move || open.get().to_string() on:click=toggle>
                    <span class="filter-btn-text"><span>{text}</span></span>
                    {icons::chevron_down("filter-btn-chevron")}
                </button>
            </div>
            <div class="filter-extra" class:filter-extra-open=move || open.get()>{buttons}</div>
        }
        .into_any(),
    )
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
            let label = match order {
                ListSort::Name if orders.contains(&ListSort::Page) => "A to Z",
                ListSort::Name => "Name",
                ListSort::Page => "Page order",
                ListSort::RatingUp => "Lowest CR",
                ListSort::RatingDown => "Highest CR",
                ListSort::PriceUp => "Lowest price",
                ListSort::PriceDown => "Highest price",
            };
            view! {
                <option value=order.slug().unwrap_or("") selected=move || sort.get() == order>
                    {label}
                </option>
            }
        })
        .collect_view();
    view! {
        <label class="select-field list-sort">
            <span>"Sort"</span>
            <select prop:value=move || sort.get().slug().unwrap_or("")
                on:change=move |ev| on_change(ListSort::parse(&event_target_value(&ev)))>
                {options}
            </select>
        </label>
    }
    .into_any()
}

/// The ends of the challenge rating range, above the rows of the menu. An end ticks every rating
/// between the two, so the rows show what the range means, and ticks without a gap move the ends.
/// `Any` is always a choice: it opens the end again, and two open ends are no filter (#976).
fn rating_range(chosen: Signal<Vec<String>>, on_change: Callback<Vec<String>>) -> AnyView {
    let select = move |end: End, label: &'static str| {
        let field = NodeRef::<leptos::html::Select>::new();
        let mixed =
            Memo::new(move |_| chosen.with(|chosen| rating::shown(chosen, end)) == Shown::Mixed);
        // Each change of the choices sets the field: a reader's pick can leave it on another rating
        // than the range has, as when the ends change places. The frame lets `Mixed` arrive first.
        crate::views::util::effect(move || {
            let (shown, empty) =
                chosen.with(|chosen| (rating::shown(chosen, end), chosen.is_empty()));
            request_animation_frame(move || {
                let Some(field) = field.try_get_untracked().flatten() else {
                    return;
                };
                let value = match shown {
                    Shown::Any => String::new(),
                    Shown::Mixed => "mixed".to_string(),
                    Shown::At(at) => at.to_string(),
                };
                // The last rating of the scale, picked by hand, says the same as `Any` and stays.
                let same = shown == Shown::Any
                    && !empty
                    && field.value() == rating::limit(end).to_string();
                if !same {
                    field.set_value(&value);
                }
            });
        });
        let options = rating::SCALE
            .iter()
            .enumerate()
            .map(|(i, text)| view! { <option value=i.to_string()>{*text}</option> })
            .collect_view();
        view! {
            <label class="select-field">
                <span>{label}</span>
                <select node_ref=field
                    on:change=move |ev| {
                        let picked = event_target_value(&ev).parse::<usize>().ok();
                        let now = chosen.get_untracked();
                        let next = rating::with_end(&now, end, picked);
                        if next != now {
                            on_change.run(next);
                        }
                    }>
                    <option value="">"Any"</option>
                    // Ticks with a gap are no range, and say so.
                    {move || mixed.get().then(|| view! {
                        <option value="mixed" disabled=true>"Mixed"</option>
                    })}
                    {options}
                </select>
            </label>
        }
    };
    view! {
        <div class="filter-range" role="group" aria-label="CR range">
            {select(End::Low, "From")}
            {select(End::High, "To")}
        </div>
    }
    .into_any()
}

/// One menu of the filter row: its button, and the panel that goes under the row. The counts
/// follow the name and the other menus, so each one is what a tick adds.
#[allow(clippy::too_many_arguments)]
pub(super) fn menu(
    noun: (&'static str, &'static str),
    spec: MenuSpec,
    state: MenuState,
    facets: LoadedFacets,
    applied: Memo<Facets>,
    name: Memo<String>,
    sort: Memo<ListSort>,
    named: Memo<Vec<bool>>,
    route_with: RouteWith,
) -> (AnyView, AnyView) {
    let chosen = Signal::derive(move || {
        applied.with(|applied| {
            applied
                .iter()
                .filter(|(field, _)| field == spec.field)
                .map(|(_, value)| value.clone())
                .collect::<Vec<_>>()
        })
    });
    // The values as the index spells them, so a link with another case still reads as its label.
    let values = move || -> Vec<(String, u32)> {
        facets.with(|loaded| match loaded {
            Some(Ok(facets)) => facets
                .values(spec.field)
                .iter()
                .map(|value| (value.value.clone(), 0))
                .collect(),
            _ => Vec::new(),
        })
    };
    let text = Signal::derive(move || {
        if facets.with(Option::is_none) {
            return None;
        }
        let known = values();
        let labels: Vec<String> = chosen
            .get()
            .iter()
            .map(|value| {
                let value = known
                    .iter()
                    .find(|(known, _)| known.eq_ignore_ascii_case(value))
                    .map_or(value, |(known, _)| known);
                facet_label(spec.field, value)
            })
            .collect();
        Some(multi_trigger_text(&spec, &labels))
    });
    let narrowed = Signal::derive(move || chosen.with(|chosen| !chosen.is_empty()));
    let counts = Memo::new(move |_| {
        applied.with(|applied| {
            named.with(|named| {
                facets.with(|loaded| match loaded {
                    Some(Ok(facets)) => facets.counts(spec.field, applied, named),
                    _ => Vec::new(),
                })
            })
        })
    });
    let count_of = Callback::new(move |value: String| {
        counts.with(|counts| {
            let held = counts.iter().find(|(known, _)| *known == value);
            Some(held.map_or(0, |(_, count)| *count))
        })
    });
    let on_change = {
        let route_with = route_with.clone();
        Callback::new(move |next: Vec<String>| {
            let facets = applied.with_untracked(|a| with_choices(a, spec.field, &next));
            push(&(*route_with)(
                facets,
                name.get_untracked(),
                sort.get_untracked(),
            ));
        })
    };
    let all_href = Signal::derive(move || {
        (*route_with)(
            applied.with(|a| with_choices(a, spec.field, &[])),
            name.get(),
            sort.get(),
        )
        .href()
    });
    // Built once, when the index has answered: a tick or a key changes only what the rows show.
    let panel = move || {
        let mut values = values();
        let is_rating = spec.field == "cr";
        // Every rating of the scale is listed, so that a range reads without gaps.
        if is_rating && !values.is_empty() {
            for rating in rating::SCALE {
                if !values.iter().any(|(known, _)| known == rating) {
                    values.push((rating.to_string(), 0));
                }
            }
        }
        // A choice that no row carries stays listed, so it can be cleared.
        for value in chosen.get_untracked() {
            if !values
                .iter()
                .any(|(known, _)| known.eq_ignore_ascii_case(&value))
            {
                values.push((value, 0));
            }
        }
        if values.is_empty() {
            return None;
        }
        sort_facet_pairs(spec.field, &mut values);
        let options: Vec<MultiOption> = values
            .into_iter()
            .map(|(value, _)| MultiOption {
                label: facet_label(spec.field, &value),
                value,
                count: 0,
            })
            .collect();
        Some(view! {
            <MultiFilterMenuPanel spec state options chosen all_href
                count_noun=noun on_change count_of
                hint=categories::OR_HINT
                lead=is_rating.then(|| rating_range(chosen, on_change)) />
        })
    };
    // A library without the field has no menu, and neither has one whose index failed to load.
    let button = move || {
        let empty = facets.with(|loaded| match loaded {
            None => false,
            Some(Err(_)) => true,
            Some(Ok(facets)) => facets.values(spec.field).is_empty(),
        });
        (!empty).then(|| menu_button(spec, state, text, narrowed))
    };
    (button.into_any(), panel.into_any())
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
        return view! {
            <p>{book_empty_line(kind, book)}</p>
            <p class="empty-actions">
                <a class="count-action" href=Route::browse_kind(kind).href()>
                    {browse_all_label(kind)}
                </a>
            </p>
        }
        .into_any();
    }
    view! {
        <p>{line.to_string()}</p>
        <p class="empty-actions">
            <a class="count-action" href=all_href.to_string() on:click=|_| focus_heading_later()>
                {all_label.to_string()}
            </a>
            " · "
            <a class="count-action" href=Route::books_manage().href()>"Manage books"</a>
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
    fn a_filter_change_stays_on_the_page_and_a_letter_or_another_list_does_not() {
        let feats = Route::browse_kind(EntryKind::Feat);
        let combat = Route::browse_kind_facets(EntryKind::Feat, vec![facet("feat_type", "Combat")]);
        let named = feats.clone().with_name("power".into());
        assert!(same_list(&feats, &combat));
        assert!(same_list(&combat, &feats));
        assert!(same_list(&feats, &named));
        // A tick under an open letter drops the letter and is still the same page.
        assert!(same_list(&feats.with_letter('C'), &combat));
        assert!(!same_list(&feats, &feats.with_letter('C')));
        assert!(!same_list(
            &feats,
            &combat.with_source(Some("core-rulebook".into()))
        ));
        assert!(!same_list(&feats, &Route::Home));
        // The list that adds to the encounter is another page than the list to browse.
        let creatures = Route::browse_kind(EntryKind::Creature);
        let adds = Route::encounter_creatures(Vec::new());
        assert!(same_list(&adds, &adds.clone().with_name("bat".into())));
        assert!(!same_list(&creatures.with_name("bat".into()), &adds));
        // A single-choice list opens a new page for each choice.
        let spells = Route::browse_kind(EntryKind::Spell);
        let school =
            Route::browse_kind_facets(EntryKind::Spell, vec![facet("school", "evocation")]);
        assert!(!same_list(&spells, &school));
    }

    #[test]
    fn another_order_stays_on_the_page_and_another_rating_does_not() {
        let creatures = Route::browse_kind(EntryKind::Creature);
        let by_cr = creatures.clone().with_sort(ListSort::RatingUp);
        assert!(same_list(&creatures, &by_cr));
        assert!(same_list(
            &by_cr,
            &by_cr.clone().with_sort(ListSort::RatingDown)
        ));
        assert!(!same_list(
            &by_cr,
            &by_cr.with_group(Some(GroupKey::Rating(None)))
        ));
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
            empty_line(kind, &combat, "", None),
            "No Combat feats in your active books."
        );
        assert_eq!(
            empty_line(kind, &two, " xyz ", None),
            "No Combat or Teamwork feats match \"xyz\"."
        );
        assert_eq!(
            empty_line(kind, &vec![], "xyz", None),
            "No feats match \"xyz\"."
        );
        assert_eq!(
            empty_line(kind, &combat, "", Some("Core Rulebook")),
            "No Combat feats in Core Rulebook."
        );
        let cheap = vec![facet("price_band", "0-1")];
        assert_eq!(
            empty_line(EntryKind::Item, &cheap, "xyz", None),
            "No items priced up to 1 gp match \"xyz\"."
        );
    }
}
