//! The texts of a race's racial traits on the race page (#985).
//!
//! A core race prints its standard racial traits as a list of links, one entry per trait. The page
//! adds the text of each entry after its link, read from the library, so the corpus keeps one copy.
//! An alternate trait in the panel below the text shows what it replaces, from its printed
//! sentence. The texts come after the first paint; without them the page is the bare lists.

use crate::graph::Relations;
use crate::library::Library;
use crate::route::{self, Route};
use crate::views::related::attached_body;
use crate::views::rich::{blocks, inlines, plain_text};
use cast_iron_schema::{Block, EntryId, EntryKind, Inline, RelationKind, RuleEntry};
use leptos::prelude::*;
use leptos::task::spawn_local;
use std::time::Duration;

/// The body of each racial trait that the page shows, by id.
type Bodies = Vec<(EntryId, Vec<Block>)>;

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

/// [`listed_traits`] with the kinds of the catalog.
pub fn listed_in(library: &Library, body: &[Block]) -> Option<(usize, Vec<(EntryId, String)>)> {
    listed_traits(body, |id| {
        library
            .stub(id)
            .is_some_and(|stub| stub.kind == EntryKind::RacialTrait)
    })
}

/// Every racial trait that the race page shows: the ones its body lists and the ones that name the
/// race as their parent.
fn shown_traits(
    library: &Library,
    race: &RuleEntry,
    relations: Option<&Relations>,
) -> Vec<EntryId> {
    let mut ids: Vec<EntryId> = listed_in(library, &race.body)
        .map(|(_, traits)| traits.into_iter().map(|(id, _)| id).collect())
        .unwrap_or_default();
    if let Some(relations) = relations {
        for id in relations.sources_of(&race.id, RelationKind::Part) {
            if !ids.contains(id) {
                ids.push(id.clone());
            }
        }
    }
    ids
}

/// Reads the shards of the traits, so that [`load`] finds them in memory. A page that opens at an
/// anchor or at an offset waits for this: the texts stand above the target and would push it down.
pub async fn warm(library: &Library, race: &RuleEntry, relations: Option<&Relations>) {
    let ids = shown_traits(library, race, relations);
    if let Err(error) = library.read_entries(&ids, |_| ()).await {
        leptos::logging::warn!("racial trait texts are off: {error}");
    }
}

/// Starts to read the texts. `at_once` is for a page whose shards are in memory (see [`warm`]);
/// any other page is painted first.
pub fn load(
    library: &Library,
    race: &RuleEntry,
    relations: Option<&Relations>,
    at_once: bool,
) -> TraitTexts {
    let (read, write) = signal_local(None::<Bodies>);
    let ids = shown_traits(library, race, relations);
    if ids.is_empty() {
        return read;
    }
    let library = library.clone();
    let start = move || {
        spawn_local(async move {
            match library.read_entries(&ids, |entry| entry.body.clone()).await {
                Ok(found) => {
                    // The value comes back when the reader has left the page.
                    if write.try_set(Some(found)).is_none() {
                        route::finish_restore();
                    }
                }
                Err(error) => leptos::logging::warn!("racial trait texts are off: {error}"),
            }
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

/// The standard racial traits as the race page lists them: `Keen Senses: Half-Elves receive …`,
/// in the form of the races that print the text. The name stays the link to the trait.
#[component]
pub fn StandardTraits(traits: Vec<(EntryId, String)>, texts: TraitTexts) -> impl IntoView {
    let rows = traits
        .into_iter()
        .map(|(id, title)| {
            let href = Route::entry(id.clone()).href();
            view! {
                <li>
                    <strong><a class="xref" href=href>{title}</a></strong>
                    {move || texts.with(|texts| body_of(texts, &id).map(trait_text))}
                </li>
            }
        })
        .collect_view();
    view! { <ul class="race-traits">{rows}</ul> }
}

/// The text after a trait's name. The first paragraph runs on from the name.
fn trait_text(body: &[Block]) -> AnyView {
    match body {
        [Block::Paragraph { content, .. }, rest @ ..] => {
            let first = inlines(content);
            let rest = blocks(&attached_body(rest));
            view! { ": "{first}{rest} }.into_any()
        }
        _ => blocks(&attached_body(body)).into_any(),
    }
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
