//! Find a feat in the effective chains, then follow one branch at a time.

use crate::fmt;
use crate::focus_guard::{FocusTicket, Verdict, focus_after_render, focus_by_id};
use crate::graph::{ChainHead, ChainNode, Relations};
use crate::library::{Library, use_library};
use crate::revisions::EffectiveRevisions;
use crate::route::{self, Route, use_route};
use crate::views::crumbs::{Crumb, Crumbs};
use crate::views::fresh::IntoFresh;
use crate::views::icons;
use crate::views::related::title_of;
use crate::views::util::{Shared, at_least_64rem, local_resource, set_title, sort_key};
use cast_iron_schema::{EntryId, EntryKind, FeatPrerequisites};
use cast_iron_search::normalize;
use leptos::prelude::*;
use std::cell::OnceCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use wasm_bindgen::JsCast;

fn cut(node: &ChainNode) -> Option<impl IntoView + use<>> {
    node.cut
        .then(|| view! { <p class="chain-cut muted">"The chain goes on beyond this point."</p> })
}

fn cycle(node: &ChainNode) -> Option<impl IntoView + use<>> {
    node.cycle
        .then(|| view! { <span class="tag">"repeats"</span> })
}

/// The prerequisite disclosure on a feat page shows every route.
pub fn chain_tree(library: &Library, node: &ChainNode) -> AnyView {
    let list = (!node.next.is_empty()).then(|| {
        let items = node.next.iter().map(|child| {
            view! {
                <li>
                    <a href=Route::entry(child.id.clone()).href()>{title_of(library, &child.id)}</a>
                    {cycle(child)}
                    {chain_tree(library, child)}
                </li>
            }
        }).collect_view();
        view! { <ul>{items}</ul> }
    });
    view! { {list}{cut(node)} }.into_any()
}

fn needs_line(names: &[String]) -> Option<String> {
    let (last, first) = names.split_last()?;
    Some(if first.is_empty() {
        format!("Also needs {last}")
    } else {
        format!("Also needs {} and {last}", first.join(", "))
    })
}

struct Chains {
    library: Library,
    graph: Shared<Relations>,
    revisions: Shared<EffectiveRevisions>,
    lines: Option<Shared<FeatPrerequisites>>,
    heads: Vec<ChainHead>,
    // Build the title index only when someone searches, and once per book selection.
    index: OnceCell<Vec<Hit>>,
}

struct Hit {
    key: String,
    path: Vec<EntryId>,
    total: usize,
}

/// The displayed steps and the total number of distinct followers.
pub(super) fn outline(library: &Library, graph: &Relations, head: &EntryId) -> (ChainNode, usize) {
    let keys: HashMap<_, _> = graph
        .descendants(head)
        .into_iter()
        .map(|id| (id.clone(), sort_key(&title_of(library, &id))))
        .collect();
    let tree = graph.chain_outline(head, &|a, b| {
        keys.get(a).cmp(&keys.get(b)).then_with(|| a.cmp(b))
    });
    (tree, keys.len())
}

impl Chains {
    fn title(&self, id: &EntryId) -> String {
        title_of(&self.library, id)
    }

    /// Take one actual, expandable path per feat, preferring the most intermediate steps.
    /// The index and the pane walk the same bounded outline, even for cycles and diamonds.
    fn hits(&self, query: &str) -> Vec<&Hit> {
        fn visit(
            node: &ChainNode,
            path: &mut Vec<EntryId>,
            paths: &mut HashMap<EntryId, Vec<EntryId>>,
        ) {
            if node.cycle {
                return;
            }
            path.push(node.id.clone());
            let best = paths.entry(node.id.clone()).or_default();
            if best.len() < path.len() {
                best.clone_from(path);
            }
            for child in &node.next {
                visit(child, path, paths);
            }
            path.pop();
        }
        let index = self.index.get_or_init(|| {
            let mut paths = HashMap::new();
            for head in &self.heads {
                visit(
                    &outline(&self.library, &self.graph, &head.id).0,
                    &mut Vec::new(),
                    &mut paths,
                );
            }
            paths
                .into_iter()
                .map(|(id, path)| Hit {
                    key: normalize(&self.title(&id)),
                    path,
                    total: self.graph.descendants(&id).len(),
                })
                .collect()
        });
        let mut hits: Vec<_> = index.iter().filter(|hit| hit.key.contains(query)).collect();
        cast_iron_sort::sort_by(&mut hits, |a, b| {
            b.key
                .starts_with(query)
                .cmp(&a.key.starts_with(query))
                .then_with(|| b.total.cmp(&a.total))
                .then_with(|| a.key.cmp(&b.key))
                .then_with(|| a.path.cmp(&b.path))
        });
        hits
    }
}

#[component]
pub fn FeatChains() -> impl IntoView {
    set_title("Feat chains");
    let library = use_library();
    let loaded = local_resource(async move {
        let Some(revisions) = library.revisions().await? else {
            return Ok::<_, crate::library::LibraryError>(None);
        };
        let graph = Shared::from_rc(revisions.graph());
        let lines = library
            .feat_prerequisites()
            .await
            .ok()
            .flatten()
            .map(Shared::from_rc);
        let mut heads = graph.chain_heads();
        cast_iron_sort::sort_by(&mut heads, |a, b| {
            b.total.cmp(&a.total).then_with(|| {
                sort_key(&title_of(&library, &a.id)).cmp(&sort_key(&title_of(&library, &b.id)))
            })
        });
        Ok(Some(Shared::new(Chains {
            library,
            graph,
            revisions: Shared::from_rc(revisions),
            lines,
            heads,
            index: OnceCell::new(),
        })))
    });
    let body = move || {
        let status = match loaded.get() {
            None => view! {
                <p class="muted list-count" role="status" aria-live="polite">"Loading feat chains…"</p>
            }.into_any(),
            Some(Err(error)) => super::util::unreadable(error.to_string()),
            Some(Ok(None)) => super::util::old_library(("This library has no feat chains.", "Diese Bibliothek enthält keine Talentketten.")),
            Some(Ok(Some(chains))) => return browser(chains),
        };
        view! { {crumbs()}<h1 tabindex="-1">"Feat chains"</h1>{status} }.into_any()
    };
    view! { <div class="wide list-page">{body}</div> }
}

fn crumbs() -> impl IntoView {
    view! { <Crumbs items=vec![Crumb::new("Feats", Route::browse_kind(EntryKind::Feat))] /> }
}

#[derive(Clone, Copy)]
struct Selection {
    path: RwSignal<Vec<EntryId>>,
    query: RwSignal<String>,
    current: Memo<Option<EntryId>>,
}

impl Selection {
    fn choose(self, path: &[EntryId]) {
        let close = self.query.get_untracked().is_empty()
            && self.path.with_untracked(|old| old.first() == path.first());
        let next = if close { &[][..] } else { path };
        route::replace(&Route::FeatChains {
            open: next.first().cloned(),
        });
        self.path.set(next.to_vec());
        // Clearing the URL still replaces the pane on a wide screen. The
        // first chain is then shown even though the explicit path is empty.
        if let Some(head) = self.current.get_untracked() {
            route::forget_disclosures_under(head.as_str());
        }
        if !self.query.get_untracked().is_empty() {
            self.query.set(String::new());
        }
        match next.len() {
            0 => focus_after_render("chain-find".into()),
            1 => focus_after_render("chain-title".into()),
            _ => {
                // A search marker is transient. Leave the link's href as its
                // identity for Back, which rebuilds the pane without a query.
                let ticket = FocusTicket::take();
                request_animation_frame(move || {
                    if ticket.verdict() == Verdict::Proceed
                        && let Ok(Some(hit)) = document().query_selector(".chain-hit")
                        && let Some(row) = hit.dyn_ref::<web_sys::HtmlElement>()
                    {
                        let _ = row.focus();
                    }
                });
            }
        }
    }
}

fn browser(chains: Shared<Chains>) -> AnyView {
    let wanted = match use_route().get_untracked() {
        Route::FeatChains { open } => {
            // A feat page can open a subtree, even when the feat itself has prerequisites.
            open.filter(|id| !chains.graph.leads_to(id).is_empty())
        }
        _ => None,
    };
    let path = RwSignal::new(wanted.into_iter().collect::<Vec<_>>());
    let query = RwSignal::new(String::new());
    let wide = at_least_64rem();
    let first = chains.heads.first().map(|head| head.id.clone());
    let current = Memo::new(move |_| {
        path.with(|path| path.first().cloned())
            .or_else(|| first.clone().filter(|_| wide.get()))
    });
    let selection = Selection {
        path,
        query,
        current,
    };
    let phone_detail = move || !wide.get() && current.with(Option::is_some);
    // Keep the selected row in sight on deep links and after finding a follower.
    // Only scroll the side column. Back owns the document offset.
    let side = NodeRef::<leptos::html::Div>::new();
    crate::views::util::effect(move || {
        current.track();
        if wide.get() && query.with(String::is_empty) {
            request_animation_frame(move || {
                if let Some(side) = side.try_get_untracked().flatten()
                    && let Ok(Some(row)) = side.query_selector("[aria-current]")
                {
                    let rect = row.get_bounding_client_rect();
                    let bounds = side.get_bounding_client_rect();
                    if rect.top() < bounds.top() || rect.bottom() > bounds.bottom() {
                        side.set_scroll_top(
                            side.scroll_top() + (rect.top() - bounds.top()) as i32
                                - side.client_height() / 2,
                        );
                    }
                }
            });
        }
    });
    let total = chains.heads.len();
    let list = {
        let chains = chains.clone();
        move || {
            let text = query.get();
            let needle = normalize(&text);
            if needle.is_empty() {
                groups(&chains, selection, current)
            } else {
                matches_list(&chains, selection, &needle, &text)
            }
        }
    };
    let detail = move || {
        let head = current.get()?;
        let (tree, total) = outline(&chains.library, &chains.graph, &head);
        let path = path.get();
        Some(pane(&chains, tree, total, &path, wide))
    };
    view! {
        <div class="chain-page" class:chain-detail=phone_detail>
            <div class="chain-index-head">
                {crumbs()}
                <div class="list-head">
                    <h1 tabindex="-1">"Feat chains"</h1>
                    <span class="list-total">{fmt::count(total)}</span>
                </div>
            </div>
            {move || phone_detail().then(|| view! {
                <nav class="crumbs" aria-label="Breadcrumb">
                    <ol>
                        <li><a href=Route::browse_kind(EntryKind::Feat).href()>"Feats"</a></li>
                        <li><a href=Route::feat_chains().href() on:click=move |ev| {
                            ev.prevent_default();
                            selection.choose(&[]);
                        }>"Feat chains"</a></li>
                    </ol>
                </nav>
            })}
            <div class="chain-grid">
                <div class="chain-side" node_ref=side>
                    <div class="list-controls">
                        <form class="search-form list-filter" role="search" on:submit=|ev| ev.prevent_default()>
                            <label class="sr-only" for="chain-find">"Find a feat"</label>
                            {icons::search_field()}
                            <input id="chain-find" type="search" placeholder="Find a feat"
                                autocomplete="off" autocapitalize="off" spellcheck="false"
                                prop:value=move || query.get()
                                on:input=move |ev| query.set(event_target_value(&ev)) />
                        </form>
                    </div>
                    {list}
                </div>
                <div>
                    {detail}
                    <p class="muted measure chain-note">
                        "Each number counts the feats that build on that feat, each counted once. "
                        "A chain starts at a feat with no feat prerequisite. The links come from each feat’s "
                        "prerequisite text. An either-or list links to every choice."
                    </p>
                </div>
            </div>
        </div>
    }.into_fresh()
}

fn group_title(title: &'static str, count: usize) -> impl IntoView {
    view! { <h2 class="chain-group">{title}<small class="muted">{fmt::count(count)}</small></h2> }
}

fn groups(chains: &Chains, selection: Selection, current: Memo<Option<EntryId>>) -> AnyView {
    let large = chains.heads.partition_point(|head| head.total > 20);
    let medium = chains.heads.partition_point(|head| head.total > 5);
    let groups = [
        ("Over 20 feats", &chains.heads[..large]),
        ("6 to 20 feats", &chains.heads[large..medium]),
        ("Up to 5 feats", &chains.heads[medium..]),
    ];
    groups
        .into_iter()
        .filter(|(_, heads)| !heads.is_empty())
        .map(|(title, heads)| {
            let rows = heads
                .iter()
                .map(|head| {
                    let id = head.id.clone();
                    let selected = move || {
                        current.with(|active| (active.as_ref() == Some(&id)).then_some("true"))
                    };
                    let path = vec![head.id.clone()];
                    view! {
                        <li class="chain-head">
                            <button type="button" class="chain-row" aria-current=selected
                                on:click=move |_| selection.choose(&path)>
                                <span class="chain-name">{chains.title(&head.id)}</span>
                                {count(head.total)}
                                {icons::chevron_right("chain-next")}
                            </button>
                        </li>
                    }
                })
                .collect_view();
            let list = view! { <ul class="chain-heads">{rows}</ul> };
            let body = if heads[0].total <= 5 {
                let show = current
                    .with_untracked(|id| heads.iter().any(|head| Some(&head.id) == id.as_ref()));
                view! {
                    <details class="chain-short" open=show data-keep="short-chains">
                        <summary class="chain-row">
                            {format!("{} short chains", fmt::count(heads.len()))}
                            {icons::chevron_right("disclosure-chevron")}
                        </summary>
                        {list}
                    </details>
                }
                .into_any()
            } else {
                list.into_any()
            };
            view! { {group_title(title, heads.len())}{body} }
        })
        .collect_view()
        .into_any()
}

fn matches_list(chains: &Chains, selection: Selection, needle: &str, text: &str) -> AnyView {
    const LIMIT: usize = 40;
    let hits = chains.hits(needle);
    let status = match hits.len() {
        0 => format!("No feat in a chain matches “{text}”."),
        1 => "1 feat in a chain matches.".into(),
        n => format!(
            "{} feats in a chain match.{}",
            fmt::count(n),
            if n > LIMIT {
                " Showing the first 40."
            } else {
                ""
            }
        ),
    };
    let rows = hits.into_iter().take(LIMIT).filter_map(|hit| {
        let path = hit.path.clone();
        let (id, trail) = path.split_last()?;
        let title = chains.title(id);
        let range = title.to_ascii_lowercase().find(needle).map(|start| (start, start + needle.len()));
        let marked = crate::views::search::marked(&title, range.as_slice());
        let trail = if trail.is_empty() { "Starts a chain".into() } else {
            trail.iter().map(|id| chains.title(id)).collect::<Vec<_>>().join(" › ")
        };
        Some(view! {
            <li>
                <button type="button" class="chain-row" on:click=move |_| selection.choose(&path)>
                    <span class="chain-name">{marked}<span class="muted chain-needs">{trail}</span></span>
                    {(hit.total > 0).then(|| count(hit.total))}
                    {icons::chevron_right("chain-next")}
                </button>
            </li>
        })
    }).collect_view();
    view! {
        <p class="muted list-count" role="status">{status}" "
            <button type="button" class="text-btn" on:click=move |_| {
                focus_by_id("chain-find");
                selection.query.set(String::new());
            }>"Show all chains"</button>
        </p>
        <ul class="chain-results">{rows}</ul>
    }
    .into_any()
}

fn builds_on_it(n: usize) -> String {
    if n == 1 {
        "1 feat builds on it".into()
    } else {
        format!("{} feats build on it", fmt::count(n))
    }
}

pub(super) fn count(n: usize) -> impl IntoView {
    view! {
        <span class="muted chain-count" aria-hidden="true">{fmt::count(n)}</span>
        <span class="sr-only">{format!(", {}", builds_on_it(n))}</span>
    }
}

fn open_feat(id: &EntryId, title: &str, head: &EntryId) -> impl IntoView + use<> {
    let label = format!("Open {title}");
    view! {
        <a class="chain-open" href=Route::entry_from_chain(id.clone(), head.clone()).href() aria-label=label.clone() title=label>
            {icons::arrow_right("chain-arrow")}
        </a>
    }
}

fn pane(
    chains: &Shared<Chains>,
    tree: ChainNode,
    n: usize,
    path: &[EntryId],
    wide: ReadSignal<bool>,
) -> AnyView {
    let title = chains.title(&tree.id);
    let heading = {
        let title = title.clone();
        move || {
            if wide.get() {
                view! { <h2 id="chain-title" tabindex="-1">{title.clone()}</h2> }.into_any()
            } else {
                view! { <h1 id="chain-title" tabindex="-1">{title.clone()}</h1> }.into_any()
            }
        }
    };
    let line = chains
        .lines
        .as_ref()
        .and_then(|lines| lines.line(chains.revisions.prerequisite_source(&tree.id)))
        .map(|line| format!(" Needs {line}"));
    let branches = rows(chains, &tree, path.get(1..).unwrap_or_default(), &tree.id);
    view! {
        <section class="chain-pane" aria-labelledby="chain-title" data-keep=tree.id.to_string()>
            <div class="chain-heading">{heading}{open_feat(&tree.id, &title, &tree.id)}</div>
            <p class="muted chain-meta">{format!("{}, {} next.", builds_on_it(n), tree.next.len())}{line}</p>
            {branches}
            {cut(&tree)}
        </section>
    }.into_fresh()
}

fn rows(chains: &Shared<Chains>, node: &ChainNode, path: &[EntryId], head: &EntryId) -> AnyView {
    // The browser enforces exclusivity on insertion, when the previous pane may
    // still be mounted. Give each set of siblings its own name, even when a search
    // reopens the same chain. Only data-keep needs to be stable across visits.
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let group = format!("chain-{}", NEXT.fetch_add(1, Ordering::Relaxed));
    [true, false]
        .into_iter()
        .filter_map(|leads| {
            let items: Vec<_> = node
                .next
                .iter()
                .filter(|child| child.next.is_empty() != leads)
                .map(|child| row(chains, &node.id, child, path, &group, head))
                .collect();
            if items.is_empty() {
                return None;
            }
            let heading = (&node.id == head)
                .then(|| group_title(if leads { "Lead further" } else { "End here" }, items.len()));
            Some(view! {
                {heading}
                <ul class="chain-rows" class:chain-leaves=(&node.id == head) && !leads>{items}</ul>
            })
        })
        .collect_view()
        .into_any()
}

fn row(
    chains: &Shared<Chains>,
    parent: &EntryId,
    node: &ChainNode,
    path: &[EntryId],
    group: &str,
    head: &EntryId,
) -> AnyView {
    let title = chains.title(&node.id);
    let needs: Vec<_> = chains
        .graph
        .last_required(&node.id)
        .iter()
        .filter(|id| *id != parent)
        .map(|id| chains.title(id))
        .collect();
    let needs =
        needs_line(&needs).map(|text| view! { <span class="muted chain-needs">{text}</span> });
    let name = view! { <span class="chain-name">{title.clone()}{needs}</span> };
    let selected = path.first() == Some(&node.id);
    let hit = selected && path.len() == 1;
    if node.next.is_empty() {
        return view! {
            <li>
                <a class="chain-row" class:chain-hit=hit href=Route::entry_from_chain(node.id.clone(), head.clone()).href()>{name}</a>
                {cycle(node)}
                {cut(node)}
            </li>
        }
        .into_any();
    }
    let total = chains.graph.descendants(&node.id).len();
    let built = RwSignal::new(selected);
    let children = {
        let chains = chains.clone();
        let branch = Shared::new(node.clone());
        let head = head.clone();
        let next = if selected { path[1..].to_vec() } else { vec![] };
        move || built.get().then(|| rows(&chains, &branch, &next, &head))
    };
    view! {
        <li class="chain-branch">
            {open_feat(&node.id, &title, head)}
            <details name=group.to_owned() data-keep=node.id.to_string() open=selected
                on:toggle=move |ev| {
                    if event_target::<web_sys::HtmlDetailsElement>(&ev).open() && !built.get_untracked() {
                        built.set(true);
                    }
                }>
                <summary class="chain-row" class:chain-hit=hit>
                    {icons::chevron_right("disclosure-chevron")}
                    {name}
                    {count(total)}
                </summary>
                <div class="chain-sub">{children}{cut(node)}</div>
            </details>
        </li>
    }.into_any()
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
