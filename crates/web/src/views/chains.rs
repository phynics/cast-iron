//! Feat chains: the feats that start a chain, and the feats that follow from each. Also the
//! tree renderer that the feat entry screen uses for its own chain.

use crate::fmt;
use crate::graph::{ChainHead, ChainNode, Relations};
use crate::library::{Library, use_library};
use crate::route::{self, Route, use_route};
use crate::views::crumbs::{Crumb, Crumbs};
use crate::views::icons;
use crate::views::util::{Shared, local_resource, set_title, sort_key};
use cast_iron_schema::{EntryId, EntryKind};
use leptos::prelude::*;
use std::collections::HashMap;

/// The title of a feat for display, from the catalog; the id when the catalog lacks it.
fn title_of(library: &Library, id: &EntryId) -> String {
    library
        .stub(id)
        .map_or_else(|| id.to_string(), |s| s.title.clone())
}

/// `Also needs Mobility`, for a feat that stands directly under `parent` and also needs a feat that
/// builds on `parent`: the row then shows where it comes in the chain (#976). `None` when it needs
/// no such feat.
fn needs_text(
    library: &Library,
    relations: &Relations,
    parent: &EntryId,
    feat: &EntryId,
) -> Option<String> {
    let names: Vec<String> = relations
        .steps_between(parent, feat)
        .iter()
        .map(|id| title_of(library, id))
        .collect();
    needs_line(&names)
}

fn needs_line(names: &[String]) -> Option<String> {
    let (last, first) = names.split_last()?;
    Some(if first.is_empty() {
        format!("Also needs {last}")
    } else {
        format!("Also needs {} and {last}", first.join(", "))
    })
}

fn needs_view(text: Option<String>) -> Option<AnyView> {
    text.map(|text| view! { <span class="muted chain-needs">{text}</span> }.into_any())
}

/// A chain as nested lists, without its root: the feat that the walk started from.
pub fn chain_tree(library: &Library, node: &ChainNode) -> AnyView {
    chain_list(library, node, None, "")
}

/// The feats under `node`, each with its own list. `below` is the graph of a chain that lists the
/// feats that build on the root: its rows then say which other feat of the chain they need.
fn chain_list(
    library: &Library,
    node: &ChainNode,
    below: Option<&Relations>,
    class: &'static str,
) -> AnyView {
    let list = (!node.next.is_empty()).then(|| {
        let items = node
            .next
            .iter()
            .map(|child| {
                let needs =
                    below.and_then(|relations| needs_text(library, relations, &node.id, &child.id));
                chain_item(library, child, below, needs)
            })
            .collect_view();
        view! { <ul class=class>{items}</ul> }
    });
    let cut = node.cut.then(|| {
        view! { <p class="chain-cut muted">"The chain goes on beyond this point."</p> }
    });
    view! { {list}{cut} }.into_any()
}

fn chain_item(
    library: &Library,
    node: &ChainNode,
    below: Option<&Relations>,
    needs: Option<String>,
) -> AnyView {
    let href = Route::entry(node.id.clone()).href();
    let title = title_of(library, &node.id);
    let cycle = node
        .cycle
        .then(|| view! { <span class="tag">"repeats"</span> });
    view! {
        <li>
            <a href=href>{title}</a>
            {cycle}
            {needs_view(needs)}
            {chain_list(library, node, below, "")}
        </li>
    }
    .into_any()
}

/// `#/feats/chains`.
#[component]
pub fn FeatChains() -> impl IntoView {
    set_title("Feat chains");
    let library = use_library();
    let revisions = {
        let library = library.clone();
        let revision = library.selection_revision();
        local_resource(async move {
            let _ = revision.get();
            library.revisions().await.ok().flatten()
        })
    };
    let body = move || {
        let library = library.clone();
        revisions.with(|state| match state {
            None => view! {
                <p class="muted list-count" role="status" aria-live="polite">"Loading feat chains…"</p>
            }
            .into_any(),
            Some(None) => view! {
                <p class="notice">
                    "This library has no feat chains. It was installed before they existed. "
                    "Open Settings and check for a library update."
                </p>
            }
            .into_any(),
            Some(Some(revisions)) => {
                // The effective graph already hides revision rows and removed or merged
                // feats, and walks a revised feat's own prerequisites.
                view! {
                    <HeadList library relations=Shared::from_rc(revisions.graph()) />
                }
                .into_any()
            }
        })
    };
    view! {
        <div class="wide list-page">
            <Crumbs items=vec![Crumb::new("Feats", Route::browse_kind(EntryKind::Feat))] />
            <h1 tabindex="-1">"Feat chains"</h1>
            {body}
        </div>
    }
}

/// A chain folds when its head has more than this many feats below it. A shorter chain stays
/// fully open, as before.
const FOLD_MORE_THAN: usize = 20;

/// What a folding chain needs to draw a branch: the library for titles, the graph, and the number of
/// distinct feats below each feat that has dependents (the number of the head summary and the marker).
#[derive(Clone)]
struct Fold {
    library: Library,
    relations: Shared<Relations>,
    below: Shared<HashMap<EntryId, usize>>,
}

/// The feats below each feat of `node` that has dependents, once each.
fn count_below(relations: &Relations, node: &ChainNode, out: &mut HashMap<EntryId, usize>) {
    if node.next.is_empty() {
        return;
    }
    if !out.contains_key(&node.id) {
        out.insert(node.id.clone(), relations.descendants(&node.id).len());
    }
    for child in &node.next {
        count_below(relations, child, out);
    }
}

/// The rows of `nodes`, the feats under `parent`, for a folding chain: a feat with dependents is a
/// closed disclosure and a feat without is a link.
fn fold_rows(fold: &Fold, parent: &EntryId, nodes: &[ChainNode]) -> AnyView {
    nodes
        .iter()
        .map(|node| {
            let needs = needs_text(&fold.library, &fold.relations, parent, &node.id);
            fold_row(fold, node, needs)
        })
        .collect_view()
        .into_any()
}

fn fold_row(fold: &Fold, node: &ChainNode, needs: Option<String>) -> AnyView {
    let library = &fold.library;
    let href = Route::entry(node.id.clone()).href();
    let title = title_of(library, &node.id);
    let cycle = node
        .cycle
        .then(|| view! { <span class="tag">"repeats"</span> });
    let cut = node.cut.then(|| {
        view! { <p class="chain-cut muted">"The chain goes on beyond this point."</p> }
    });
    let Some(count) = fold
        .below
        .get(&node.id)
        .copied()
        .filter(|_| !node.next.is_empty())
    else {
        return view! {
            <li>
                <a href=href>{title}</a>
                {cycle}
                {needs_view(needs)}
                {cut}
            </li>
        }
        .into_any();
    };
    // The children are built when the branch first opens, so a closed chain costs one row for
    // each branch that is shown.
    let opened = RwSignal::new(false);
    let next = Shared::new(node.next.clone());
    let children = {
        let (fold, parent) = (fold.clone(), node.id.clone());
        move || {
            opened.get().then(|| {
                let rows = fold_rows(&fold, &parent, &next);
                view! { <ul>{rows}</ul> }
            })
        }
    };
    view! {
        <li class="chain-branch">
            <details
                data-keep=node.id.to_string()
                on:toggle=move |ev| {
                    if event_target::<web_sys::HtmlDetailsElement>(&ev).open() {
                        opened.set(true);
                    }
                }
            >
                <summary>
                    {icons::chevron_right("disclosure-chevron")}
                    <span class="chain-name">{title}</span>
                    <span class="muted chain-count">{builds_on_it(count)}</span>
                    {needs_view(needs)}
                </summary>
                <p class="chain-go"><a href=href>"Open the feat"</a></p>
                {children}
                {cut}
            </details>
        </li>
    }
    .into_any()
}

/// `12 feats build on it`.
fn builds_on_it(count: usize) -> String {
    if count == 1 {
        "1 feat builds on it".to_string()
    } else {
        format!("{count} feats build on it")
    }
}

#[component]
fn HeadList(library: Library, relations: Shared<Relations>) -> impl IntoView {
    let mut heads: Vec<(String, ChainHead)> = relations
        .chain_heads()
        .into_iter()
        .map(|h| (title_of(&library, &h.id), h))
        .collect();
    // Most built-upon first; equal counts in name order.
    cast_iron_sort::sort_by(&mut heads, |a, b| {
        b.1.total
            .cmp(&a.1.total)
            .then_with(|| sort_key(&a.0).cmp(&sort_key(&b.0)))
    });
    let count = heads.len();
    // The chain that the address asks for (`?open=`), shown open and scrolled to.
    let address = use_route();
    let wanted = match address.get_untracked() {
        Route::FeatChains { open } => open,
        _ => None,
    };
    let rows = heads
        .into_iter()
        .map(|(title, head)| {
            let is_wanted = wanted.as_ref() == Some(&head.id);
            let opened = RwSignal::new(is_wanted);
            let row = NodeRef::<leptos::html::Li>::new();
            if is_wanted {
                // After the frame that scrolls a new page to its top, so two frames. Back and
                // Forward restore the offset the reader left at, which is inside the chain.
                request_animation_frame(move || {
                    request_animation_frame(move || {
                        if !route::restores_offset()
                            && let Some(row) = row.try_get_untracked().flatten()
                        {
                            row.scroll_into_view();
                        }
                    });
                });
            }
            let href = Route::entry(head.id.clone()).href();
            let folds = head.total > FOLD_MORE_THAN;
            let tree = {
                let (library, relations, id) =
                    (library.clone(), relations.clone(), head.id.clone());
                move || {
                    opened.get().then(|| {
                        // Every feat below the head, children by title as `Leads to` lists them.
                        let keys: HashMap<EntryId, String> = relations
                            .descendants(&id)
                            .into_iter()
                            .map(|d| {
                                let key = sort_key(&title_of(&library, &d));
                                (d, key)
                            })
                            .collect();
                        let tree = relations.dependents_tree(&id, &|a, b| {
                            keys.get(a).cmp(&keys.get(b)).then_with(|| a.cmp(b))
                        });
                        if folds {
                            let mut below = HashMap::new();
                            count_below(&relations, &tree, &mut below);
                            let fold = Fold {
                                library: library.clone(),
                                relations: relations.clone(),
                                below: Shared::new(below),
                            };
                            let rows = fold_rows(&fold, &id, &tree.next);
                            let cut = tree.cut.then(|| {
                                view! { <p class="chain-cut muted">"The chain goes on beyond this point."</p> }
                            });
                            view! { <ul class="chain chain-fold">{rows}</ul>{cut} }.into_any()
                        } else {
                            chain_list(&library, &tree, Some(&*relations), "chain")
                        }
                    })
                }
            };
            let summary = builds_on_it(head.total);
            let head_id = head.id.clone();
            view! {
                <li class="chain-head" node_ref=row>
                    <details
                        data-keep=head.id.to_string()
                        open=is_wanted
                        on:toggle=move |ev| {
                            let open = event_target::<web_sys::HtmlDetailsElement>(&ev).open();
                            if open {
                                opened.set(true);
                            }
                            remember_open(address, &head_id, open);
                        }
                    >
                        <summary>
                            {icons::chevron_right("disclosure-chevron")}
                            <span class="chain-name">{title}</span>
                            <span class="muted chain-count">{summary}</span>
                        </summary>
                        <p class="chain-open"><a href=href>"Open the feat"</a></p>
                        {tree}
                    </details>
                </li>
            }
        })
        .collect_view();
    view! {
        <p class="muted list-count" role="status" aria-live="polite">{format!(
            "{} {} a chain",
            fmt::pluralize(count, "feat", "feats"),
            if count == 1 { "starts" } else { "start" }
        )}</p>
        <ul class="chain-heads">{rows}</ul>
        <p class="muted measure chain-note">
            "A chain starts at a feat with no feat prerequisite. The links come from each feat's "
            "prerequisite text; a feat with an either-or list links to every feat in it."
        </p>
    }
}

/// Writes the chain the reader opened into the address, in place of the current history entry,
/// so Back from one of its feats returns to the chain. Closing the chain that the address names
/// clears it; any other chain leaves the address alone. So does a chain that the app opens again
/// after Back.
fn remember_open(address: ReadSignal<Route>, head: &EntryId, open: bool) {
    let current = match address.get_untracked() {
        Route::FeatChains { open } if !route::is_reopening() => open,
        _ => return,
    };
    let target = if open {
        Some(head.clone())
    } else if current.as_ref() == Some(head) {
        None
    } else {
        return;
    };
    if target != current {
        route::replace(&Route::FeatChains { open: target });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_names_the_other_feats_of_the_chain_that_it_needs() {
        let of = |names: &[&str]| {
            let names: Vec<String> = names.iter().map(|name| name.to_string()).collect();
            needs_line(&names).unwrap_or_default()
        };
        assert_eq!(of(&[]), "");
        assert_eq!(of(&["Mobility"]), "Also needs Mobility");
        assert_eq!(of(&["A", "B"]), "Also needs A and B");
        assert_eq!(of(&["A", "B", "C"]), "Also needs A, B and C");
    }
}
