//! The texts of a race's racial traits on the race page (#985, #1084).
//!
//! A core race prints its standard racial traits as a list of links, one entry per trait. The page
//! reads those entries with its own, so that the card and the text are whole when they appear
//! (`race_sections`), and the corpus keeps one copy. An alternate trait in the panel below the text
//! shows what it replaces, from its printed sentence. Those lines come after the first paint;
//! without them the panel is the bare list.

use crate::graph::Relations;
use crate::library::{Library, catalog_stub};
use crate::race_sections::{Listed, ListedTrait};
use crate::route;
use crate::views::related::attached_body;
use crate::views::rich::plain_text;
use cast_iron_schema::{Block, Catalog, EntryId, EntryKind, Inline, RelationKind, RuleEntry};
use leptos::prelude::*;
use leptos::task::spawn_local;
use std::time::Duration;

/// The body of each racial trait that the page shows, by id.
pub type Bodies = Vec<(EntryId, Vec<Block>)>;

/// The bodies once the library has read them; `None` before that, or when it cannot.
pub type TraitTexts = ReadSignal<Option<Bodies>, LocalStorage>;

/// The first top-level list of `body` whose every item is only a link to a racial trait: its
/// index, and the traits with the printed names. `None` for a race that prints the texts itself.
pub fn listed_traits(
    body: &[Block],
    is_trait: impl Fn(&EntryId) -> bool,
) -> Option<(usize, Vec<(EntryId, String)>)> {
    body.iter().enumerate().find_map(|(at, block)| {
        let Block::List { items, .. } = block else {
            return None;
        };
        let mut traits = Vec::with_capacity(items.len());
        for item in items {
            let [Block::Paragraph { content, .. }] = item.as_slice() else {
                return None;
            };
            let [Inline::Link { target, c, .. }] = content.as_slice() else {
                return None;
            };
            if !is_trait(target) {
                return None;
            }
            traits.push((target.clone(), plain_text(c)));
        }
        (!traits.is_empty()).then_some((at, traits))
    })
}

/// Heading keys need only the printed names and catalog. Home and visitors
/// can resolve them without fetching a shard for each linked trait.
pub(super) fn listed_in(catalog: &Catalog, body: &[Block]) -> Option<Listed> {
    let (at, links) = listed_traits(body, |id| {
        catalog_stub(catalog, id).is_some_and(|stub| stub.kind == EntryKind::RacialTrait)
    })?;
    let traits = links
        .into_iter()
        .map(|(id, name)| ListedTrait {
            id,
            name,
            body: Vec::new(),
        })
        .collect();
    Some(Listed { at, traits })
}

/// The installed page also shows the full text beneath each heading.
pub async fn read_listed(library: &Library, race: &RuleEntry) -> Option<Listed> {
    let mut listed = listed_in(library.catalog(), &race.body)?;
    let ids: Vec<EntryId> = listed.traits.iter().map(|item| item.id.clone()).collect();
    let mut texts = library
        .read_entries(&ids, |entry| attached_body(&entry.body))
        .await
        .unwrap_or_else(|error| {
            leptos::logging::warn!("racial trait texts are off: {error}");
            Vec::new()
        });
    for item in &mut listed.traits {
        if let Some(at) = texts.iter().position(|(id, _)| *id == item.id) {
            item.body = texts.swap_remove(at).1;
        }
    }
    Some(listed)
}

/// The traits of the panel below the text: the ones that name the race as their parent and that
/// its text does not list.
pub fn panel_traits(
    race: &EntryId,
    relations: Option<&Relations>,
    listed: Option<&Listed>,
) -> Vec<EntryId> {
    let mut ids: Vec<EntryId> = relations
        .map(|relations| {
            relations
                .sources_of(race, RelationKind::Part)
                .into_iter()
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    if let Some(listed) = listed {
        ids.retain(|id| listed.traits.iter().all(|item| item.id != *id));
    }
    ids
}

/// The texts of these traits, for a page that shows some of them when it opens (#1104).
pub async fn read_bodies(library: &Library, ids: &[EntryId]) -> Option<Bodies> {
    let read = library.read_entries(ids, |entry| entry.body.clone()).await;
    read.map_err(|error| leptos::logging::warn!("racial trait texts are off: {error}"))
        .ok()
}

/// Reads the shards of the panel's traits, so that [`load`] finds them in memory. A page that opens
/// at an anchor or at an offset waits for this: the lines can stand above the target.
pub async fn warm(library: &Library, ids: &[EntryId]) {
    if let Err(error) = library.read_entries(ids, |_| ()).await {
        leptos::logging::warn!("racial trait texts are off: {error}");
    }
}

/// Starts to read the texts. `at_once` is for a page whose shards are in memory (see [`warm`]);
/// any other page is painted first. Texts that are `known` are not read again.
pub fn load(
    library: &Library,
    ids: Vec<EntryId>,
    known: Option<Bodies>,
    at_once: bool,
) -> TraitTexts {
    let is_known = known.is_some();
    let (read, write) = signal_local(known);
    if ids.is_empty() || is_known {
        return read;
    }
    let library = library.clone();
    let part = route::late_part();
    let start = move || {
        spawn_local(async move {
            match library.read_entries(&ids, |entry| entry.body.clone()).await {
                Ok(found) => {
                    write.try_set(Some(found));
                }
                Err(error) => leptos::logging::warn!("racial trait texts are off: {error}"),
            }
            drop(part);
        });
    };
    if at_once {
        start();
    } else {
        // A timer that starts in a frame fires after that frame is on screen.
        request_animation_frame(move || set_timeout(start, Duration::ZERO));
    }
    read
}

fn body_of<'a>(texts: &'a Option<Bodies>, id: &EntryId) -> Option<&'a [Block]> {
    texts
        .as_ref()?
        .iter()
        .find(|(found, _)| found == id)
        .map(|(_, body)| body.as_slice())
}

/// The muted line of an alternate trait in the panel, once its text is there.
pub fn replaces_view(id: EntryId, texts: TraitTexts) -> AnyView {
    view! {
        {move || {
            texts
                .with(|texts| body_of(texts, &id).and_then(replaces_line))
                .map(|line| view! { <span class="muted rel-meta">{line}</span> })
        }}
    }
    .into_any()
}

/// What an alternate racial trait takes the place of, in the words of its printed sentence:
/// `This racial trait replaces the adaptability racial trait.` reads
/// `Replaces the adaptability racial trait`. `None` when the text has no such sentence.
fn replaces_line(body: &[Block]) -> Option<String> {
    const LEADS: [&str; 3] = [
        "This racial trait replaces ",
        "This trait replaces ",
        "This replaces ",
    ];
    for block in body {
        let Block::Paragraph { content, .. } = block else {
            continue;
        };
        let printed = plain_text(content);
        let text = printed.split_whitespace().collect::<Vec<_>>().join(" ");
        for lead in LEADS {
            if let Some((_, rest)) = text.split_once(lead) {
                let sentence = rest.split_once(". ").map_or(rest, |(first, _)| first);
                return Some(format!("Replaces {}", sentence.trim_end_matches('.')));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(text: &str) -> EntryId {
        EntryId::parse(text).unwrap()
    }

    fn para(content: Vec<Inline>) -> Block {
        Block::Paragraph {
            style: Default::default(),
            content,
        }
    }

    fn link(target: &str, title: &str) -> Inline {
        Inline::Link {
            target: id(target),
            anchor: None,
            c: vec![Inline::text(title)],
        }
    }

    fn list(items: Vec<Vec<Block>>) -> Block {
        Block::List {
            ordered: false,
            items,
        }
    }

    #[test]
    fn a_list_of_bare_trait_links_is_found_and_any_other_list_is_left_alone() {
        let is_trait = |id: &EntryId| id.as_str().starts_with("ref/racial-trait/");
        let mixed = list(vec![
            vec![para(vec![link("ref/racial-trait/elf/keen", "Keen Senses")])],
            vec![para(vec![link("ref/feat/dodge", "Dodge")])],
        ]);
        let with_text = list(vec![vec![para(vec![
            link("ref/racial-trait/elf/keen", "Keen Senses"),
            Inline::text(": already printed."),
        ])]]);
        let traits = list(vec![
            vec![para(vec![link("ref/racial-trait/elf/keen", "Keen Senses")])],
            vec![para(vec![link(
                "ref/racial-trait/elf/magic",
                "Elven Magic",
            )])],
        ]);
        let intro = para(vec![Inline::text("Intro.")]);
        let body = [intro, mixed, with_text, traits];
        let (at, found) = listed_traits(&body, is_trait).expect("the third list");
        assert_eq!(at, 3);
        assert_eq!(
            found,
            [
                (id("ref/racial-trait/elf/keen"), "Keen Senses".to_string()),
                (id("ref/racial-trait/elf/magic"), "Elven Magic".to_string()),
            ]
        );
        assert!(listed_traits(&body[..3], is_trait).is_none());
        assert!(listed_traits(&[list(vec![])], is_trait).is_none());
    }

    #[test]
    fn an_alternate_trait_says_what_it_replaces_in_the_printed_words() {
        let line = |text: &str| replaces_line(&[para(vec![Inline::text(text)])]);
        assert_eq!(
            line(
                "They gain a +4 bonus. This racial trait replaces the adaptability and multitalented racial traits."
            )
            .as_deref(),
            Some("Replaces the adaptability and multitalented racial traits")
        );
        assert_eq!(
            line("This trait replaces skilled. It has more to say.").as_deref(),
            Some("Replaces skilled")
        );
        assert_eq!(
            line("This replaces the bonus feat\nracial trait.").as_deref(),
            Some("Replaces the bonus feat racial trait")
        );
        assert_eq!(line("You gain 2 hero points instead of 1."), None);
        // A linked name keeps its words.
        let linked = para(vec![
            Inline::text("This racial trait replaces "),
            link("ref/rule/darkvision", "darkvision"),
            Inline::text("."),
        ]);
        assert_eq!(
            replaces_line(&[linked]).as_deref(),
            Some("Replaces darkvision")
        );
        assert_eq!(replaces_line(&[]), None);
    }
}
