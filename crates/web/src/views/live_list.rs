//! A kind's A to Z list that filters in place (#919): menus of several values, a name field, the
//! letter bar and the rows, over one set of entries.
//!
//! The route is the only state (`?facet=…&facet=…&name=…&l=…`). A tick is one history entry and
//! typing replaces the entry, and neither rebuilds the page: the panel stays open and focus stays
//! where it is. The router therefore keys the page by [`page_key`], and the page reads the rest from
//! the route itself. `categories::filters_in_place` lists the kinds; the other kinds use
//! `browse::BrowseKind`, whose single-choice menus open a new page.

use crate::fmt;
use crate::library::{Library, LibraryError, use_library};
use crate::list_filter::{Names, RowFacets, needle};
use crate::revisions::EffectiveRevisions;
use crate::route::{Route, navigate, push, replace, use_route};
use crate::views::browse::{
    AzList, CHAIN_MARK_MIN, ChainMarks, FeatRowInfo, FeatRows, GROUP_THRESHOLD, LetterNav,
    arranged, book_count_line, book_empty_line, browse_all_label, focus_first_filter,
    focus_heading_later, group_by_letter, kind_count_line, narrowed_count_line,
    request_filter_focus, sorted_of_kind, sorted_of_kind_in_source, take_filter_focus,
    unknown_source_notice,
};
use crate::views::categories::{self, Lens, applied_facets};
use crate::views::crumbs::{Crumb, Crumbs, book_route};
use crate::views::filter_menu::{
    MenuSpec, MenuState, MultiFilterMenuPanel, MultiOption, menu_button, multi_trigger_text,
};
use crate::views::icons;
use crate::views::name_filter::name_field;
use crate::views::scope::{FilterPill, Scope};
use crate::views::search::{facet_label, sort_facet_pairs};
use crate::views::util::{Shared, local_resource, set_title};
use cast_iron_schema::{EntryKind, EntryStub, FeatPrerequisites};
use leptos::prelude::*;
use std::cell::OnceCell;

type Facets = Vec<(String, String)>;

/// The part of a list's route that names the page. The letter, the choices and the name are the
/// page's own state, so a change of them must not rebuild it.
pub fn page_key(kind: EntryKind, source: Option<String>) -> Route {
    Route::browse_kind(kind).with_source(source)
}

/// True when `next` is the list that `previous` shows, with other choices or another name. The
/// frame then leaves scroll and focus alone. Another letter is a jump, which the frame handles.
pub fn same_list(previous: &Route, next: &Route) -> bool {
    match (previous, next) {
        (
            Route::BrowseKind {
                kind,
                facets,
                source,
                name,
                ..
            },
            Route::BrowseKind {
                kind: next_kind,
                facets: next_facets,
                source: next_source,
                name: next_name,
                ..
            },
        ) => {
            categories::filters_in_place(*kind)
                && kind == next_kind
                && source == next_source
                && (facets != next_facets || name != next_name)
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
    let label = if applied.is_empty() {
        kind.label().to_lowercase()
    } else {
        scope.label()
    };
    let name = name.trim();
    if !name.is_empty() {
        return format!("No {label} match \"{name}\".");
    }
    format!("No {label} in {}.", book.unwrap_or("your active books"))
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
pub fn LiveList(kind: EntryKind, source: Option<String>) -> impl IntoView {
    set_title(kind.label());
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
                    <h1 tabindex="-1">{kind.label()}</h1>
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
) -> AnyView {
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
            move |previous: Option<&(Facets, String, Option<char>)>| match route.get() {
                Route::BrowseKind {
                    kind: routed,
                    letter,
                    facets,
                    source,
                    name,
                } if routed == kind && (unknown || source == raw_source) => {
                    (applied_facets(kind, &facets), name, letter)
                }
                _ => previous.cloned().unwrap_or_default(),
            },
        )
    };
    let applied = Memo::new(move |_| state.with(|s| s.0.clone()));
    let name = Memo::new(move |_| state.with(|s| s.1.clone()));
    let wanted = Memo::new(move |_| name.with(|name| needle(name)));
    let narrowed = move || applied.with(|a| !a.is_empty()) || wanted.with(|n| !n.is_empty());

    let specs: Vec<MenuSpec> = categories::lenses(kind)
        .into_iter()
        .filter_map(|lens| match lens {
            Lens::Menu(spec) => Some(spec),
            Lens::Link { .. } => None,
        })
        .collect();
    let fields: Vec<&'static str> = specs.iter().map(|spec| spec.field).collect();
    let facets: ReadSignal<Option<Result<Shared<RowFacets>, LibraryError>>, LocalStorage> = {
        let (library, all) = (library.clone(), all.clone());
        local_resource(async move {
            let index = library.search_index().await?;
            let ids: Vec<&str> = all.iter().map(|stub| stub.id.as_str()).collect();
            Ok(Shared::new(RowFacets::read(&index, &fields, &ids)))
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
                names
                    .get_or_init(|| Names::new(all.iter().map(|stub| stub.title.as_str())))
                    .matching(needle)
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
        move |facets: Facets, name: String| {
            Route::browse_kind_facets(kind, facets)
                .with_source(source.clone())
                .with_name(name)
        }
    };

    // ---- the filter row ----
    let menus: Vec<(AnyView, AnyView)> = specs
        .into_iter()
        .map(|spec| {
            let route_with = route_with.clone();
            menu(kind, spec, facets, applied, name, named, route_with)
        })
        .collect();
    let (buttons, panels): (Vec<AnyView>, Vec<AnyView>) = menus.into_iter().unzip();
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
    let field = name_field(name.into(), |route, name| match route {
        Route::BrowseKind {
            kind,
            facets,
            source,
            ..
        } if categories::filters_in_place(kind) => Some(
            Route::browse_kind_facets(kind, facets)
                .with_source(source)
                .with_name(name),
        ),
        _ => None,
    });

    // ---- the count line ----
    let all_label = format!("Show all {}", kind.label().to_lowercase());
    let all_href = route_with(Vec::new(), String::new()).href();
    let count_line = {
        let (all_label, all_href) = (all_label.clone(), all_href.clone());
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
                    <a class="count-action" href=all_href.clone() aria-label=all_label.clone()
                        on:click=|_| focus_heading_later()>"Show all"</a>
                }
            });
            view! { {line}{show_all} }.into_any()
        }
    };

    // ---- the rows ----
    let feats = (kind == EntryKind::Feat && library.has_relations()).then(|| FeatRows {
        marks: chain_marks(library),
        prerequisites: lines,
        revisions: revisions.clone(),
    });
    let chosen_book: Vec<String> = source.iter().cloned().collect();
    let body = {
        let (library, source, book) = (library.clone(), source.clone(), book.clone());
        let revisions = revisions.clone();
        // The book pill asked for focus on the first filter, so the letter does not take it.
        let skip_focus = StoredValue::new(focus_first);
        move || {
            if applied.with(|a| !a.is_empty())
                && let Some(text) = facets.with(|loaded| match loaded {
                    Some(Err(error)) => Some(error.to_string()),
                    _ => None,
                })
            {
                return view! { <p class="error" role="alert">{text}</p> }.into_any();
            }
            let (applied, name, letter) = state.get();
            let Some(stubs) = shown.with(|rows| {
                rows.as_ref()
                    .map(|rows| rows.iter().map(|&i| all[i].clone()).collect::<Vec<_>>())
            }) else {
                return ().into_any();
            };
            if stubs.is_empty() {
                return empty_view(
                    kind,
                    total,
                    book.as_deref(),
                    &empty_line(kind, &applied, &name, book.as_deref()),
                    &all_label,
                    &all_href,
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
                .to_owned()
            };
            let books: Vec<String> = stubs.iter().map(row_source).collect();
            let show_source = books.iter().any(|book| *book != books[0]);
            let source_titles: Vec<Option<String>> = books
                .iter()
                .map(|id| library.source(id).map(|source| source.title.clone()))
                .collect();
            let groups = group_by_letter(&letters);
            let requested = letter.filter(|l| groups.iter().any(|(group, _)| group == l));
            let selected = requested.or_else(|| groups.first().map(|(letter, _)| *letter));
            // A letter the list does not have still opens the first group; the address follows.
            if letter.is_some() && requested.is_none() {
                let route = route_with(applied.clone(), name.clone());
                crate::views::util::effect(move || replace(&route));
            }
            let focus = requested.is_some()
                && !skip_focus.try_update_value(std::mem::take).unwrap_or(false);
            let jump = (stubs.len() > GROUP_THRESHOLD).then(|| {
                let letters = groups.iter().map(|(letter, _)| *letter).collect::<Vec<_>>();
                view! {
                    <LetterNav kind facets=applied.clone() source=source.clone() name=name.clone()
                        letters selected />
                }
            });
            view! {
                {jump}
                <h2 class="sr-only">"All, A to Z"</h2>
                <AzList kind facets=applied source=source.clone() name=name
                    feats=feats.clone() groups stubs source_titles show_source parents=None
                    selected focus />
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
    let crumbs = source
        .as_deref()
        .zip(book.as_deref())
        .map(|(id, title)| vec![Crumb::new(title, book_route(library, id))])
        .unwrap_or_default();
    let no_legend = move || {
        kind != EntryKind::Feat
            || shown.with(|rows| rows.as_ref().is_none_or(|rows| rows.is_empty()))
    };
    view! {
        <div class="wide list-page">
            <Crumbs items=crumbs />
            <h1 tabindex="-1">{kind.label()}</h1>
            {notice}
            {pill}
            <p class="muted list-count" role="status" aria-live="polite">{count_line}</p>
            <div class="lenses">
                <div class="filter-row">{buttons}{links}</div>
                {panels}
                {failed}
            </div>
            {field}
            <p class="muted chain-legend" hidden=no_legend>
                {icons::chain_mark("Feat chain")}
                <span>" Marks feats that lead to more than 5 other feats."</span>
            </p>
            {body}
            {revision_note}
        </div>
    }
    .into_any()
}

/// One menu of the filter row: its button, and the panel that goes under the row. The counts
/// follow the name and the other menus, so each one is what a tick adds.
fn menu(
    kind: EntryKind,
    spec: MenuSpec,
    facets: ReadSignal<Option<Result<Shared<RowFacets>, LibraryError>>, LocalStorage>,
    applied: Memo<Facets>,
    name: Memo<String>,
    named: Memo<Vec<bool>>,
    route_with: impl Fn(Facets, String) -> Route + Clone + Send + Sync + 'static,
) -> (AnyView, AnyView) {
    let state = MenuState::new();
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
            push(&route_with(facets, name.get_untracked()));
        })
    };
    let all_href = Signal::derive(move || {
        route_with(
            applied.with(|a| with_choices(a, spec.field, &[])),
            name.get(),
        )
        .href()
    });
    // Built once, when the index has answered: a tick or a key changes only what the rows show.
    let panel = move || {
        let mut values = values();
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
                count_noun=categories::count_noun(kind) on_change count_of
                hint=categories::OR_HINT />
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
        // A single-choice list opens a new page for each choice.
        let spells = Route::browse_kind(EntryKind::Spell);
        let school =
            Route::browse_kind_facets(EntryKind::Spell, vec![facet("school", "evocation")]);
        assert!(!same_list(&spells, &school));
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
    }
}
