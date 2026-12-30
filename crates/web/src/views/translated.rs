//! Display-only rules overlays. Routes and mechanics use the English entry.
use crate::library::Library;
#[cfg(not(feature = "single-file"))]
use crate::rules_language::{Pack, RulesLanguage, use_rules_language};
use cast_iron_schema::language_pack::{BodyBlock, Content, Inline as Text};
use cast_iron_schema::{
    Block, EntryId, Inline, ParagraphStyle, Table, TableCell, TableRow, TypedFields,
};
use leptos::prelude::*;
#[cfg(not(feature = "single-file"))]
use send_wrapper::SendWrapper;
#[cfg(not(feature = "single-file"))]
use std::rc::Rc;

#[cfg(not(feature = "single-file"))]
pub(super) struct Snapshot {
    pack: SendWrapper<Rc<Pack>>,
    id: EntryId,
}

#[cfg(not(feature = "single-file"))]
impl PartialEq for Snapshot {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && Rc::ptr_eq(&self.pack, &other.pack)
    }
}

#[cfg(feature = "single-file")]
#[derive(PartialEq)]
pub(super) struct Snapshot;

impl Snapshot {
    pub(super) fn content(&self) -> Option<(&Content, &str)> {
        #[cfg(not(feature = "single-file"))]
        {
            let pack = &self.pack;
            Some((pack.overlay(&self.id)?, &pack.manifest.locale))
        }
        #[cfg(feature = "single-file")]
        None
    }
}

#[cfg(not(feature = "single-file"))]
#[derive(Clone)]
pub(crate) struct Reading {
    language: RulesLanguage,
    id: EntryId,
    english: RwSignal<bool>,
}

#[cfg(not(feature = "single-file"))]
impl Reading {
    pub(super) fn new(id: EntryId) -> Option<Self> {
        use_context::<RulesLanguage>()?;
        Some(Self {
            language: use_rules_language(),
            id,
            english: RwSignal::new(false),
        })
    }

    fn pack(&self) -> Option<Rc<Pack>> {
        if self.english.get() {
            return None;
        }
        self.language.active()
    }

    pub(super) fn content<T>(&self, read: impl FnOnce(&Content, &str) -> Option<T>) -> Option<T> {
        let pack = self.pack()?;
        read(pack.overlay(&self.id)?, &pack.manifest.locale)
    }

    fn saved_content<T>(
        &self,
        library: Option<&Library>,
        read: impl FnOnce(&Content, &str) -> Option<T>,
    ) -> Option<T> {
        let pack = self.pack()?;
        match library {
            Some(library) => read(
                pack.overlay(&library.saved_printing(&self.id)?)?,
                &pack.manifest.locale,
            ),
            None => read(pack.overlay(&self.id)?, &pack.manifest.locale),
        }
    }

    pub(super) fn snapshot(&self) -> Option<Snapshot> {
        let pack = self.pack()?;
        pack.overlay(&self.id)?;
        Some(Snapshot {
            pack: SendWrapper::new(pack),
            id: self.id.clone(),
        })
    }

    pub(super) fn uses_pack(&self) -> bool {
        self.pack().is_some()
    }

    pub(super) fn control(&self) -> AnyView {
        let reading = self.clone();
        let english = self.english;
        view! {
            {move || {
                if let Some(pack) = reading.language.active() {
                    let Some(content) = pack.overlay(&reading.id) else {
                        return Some(view! { <p class="muted">"English fallback · No translation available"</p> }.into_any());
                    };
                    let missing_title = content.title.is_none();
                    Some(view! {
                        {move || (missing_title && !english.get()).then(|| view! { <small class="muted">"English fallback · Name"</small> })}
                        <button class="text-btn" type="button" on:click=move |_| english.update(|value| *value = !*value)>
                            {move || if english.get() { "Show translation" } else { "Show English" }}
                        </button>
                    }.into_any())
                } else {
                    reading.language.stored_pack_unavailable().then(|| {
                        view! { <p class="muted">"English fallback · The saved language pack is unavailable"</p> }.into_any()
                    })
                }
            }}
        }.into_any()
    }
}

// Prepared always reads the English library and has no pack state.
#[cfg(feature = "single-file")]
#[derive(Clone)]
pub(crate) struct Reading;

#[cfg(feature = "single-file")]
impl Reading {
    pub(super) fn new(_: EntryId) -> Option<Self> {
        None
    }

    pub(super) fn content<T>(&self, _: impl FnOnce(&Content, &str) -> Option<T>) -> Option<T> {
        None
    }

    fn saved_content<T>(
        &self,
        _: Option<&Library>,
        _: impl FnOnce(&Content, &str) -> Option<T>,
    ) -> Option<T> {
        None
    }

    pub(super) fn snapshot(&self) -> Option<Snapshot> {
        None
    }

    pub(super) fn uses_pack(&self) -> bool {
        false
    }

    pub(super) fn control(&self) -> AnyView {
        ().into_any()
    }
}

pub(super) fn saved_name(id: EntryId, english: String) -> AnyView {
    bilingual(Reading::new(id), english, None, use_context::<Library>())
}

pub(super) fn saved_heading(id: EntryId, anchor: String, english: String) -> AnyView {
    bilingual(
        Reading::new(id),
        english,
        Some(anchor),
        use_context::<Library>(),
    )
}

pub(super) fn name(reading: Option<Reading>, english: String) -> AnyView {
    bilingual(reading, english, None, None)
}

fn bilingual(
    reading: Option<Reading>,
    english: String,
    anchor: Option<String>,
    library: Option<Library>,
) -> AnyView {
    view! {
        {move || {
            match reading.as_ref().and_then(|reading| reading.saved_content(library.as_ref(), |content, locale| {
                let title = match &anchor {
                    Some(anchor) => content.sections.get(anchor)?.title.as_ref()?,
                    None => content.title.as_ref()?,
                };
                Some((title.clone(), locale.to_owned()))
            })) {
                Some((title, locale)) => view! {
                    <span lang=locale>{title}</span>" · "<span lang="en">{english.clone()}</span>
                }.into_any(),
                None => english.clone().into_any(),
            }
        }}
    }
    .into_any()
}

pub(super) fn body<'a>(content: &'a Content, section: Option<&str>) -> Option<&'a [BodyBlock]> {
    match section {
        Some(key) => content.sections.get(key)?.body.as_deref(),
        None => content.body.as_deref(),
    }
}

pub(super) fn prose_block(block: &Block) -> bool {
    match block {
        Block::Paragraph { .. } | Block::Table(_) => true,
        Block::List { items, .. } => items.iter().flatten().all(prose_block),
        _ => false,
    }
}

pub(super) fn blocks(body: &[BodyBlock]) -> Vec<Block> {
    body.iter()
        .map(|block| match block {
            BodyBlock::Paragraph { content } => Block::Paragraph {
                style: ParagraphStyle::Normal,
                content: inlines(content),
            },
            BodyBlock::List { ordered, items } => Block::List {
                ordered: *ordered,
                items: items.iter().map(|item| blocks(item)).collect(),
            },
            BodyBlock::Table { headings, rows } => Block::Table(Table {
                head: (!headings.is_empty())
                    .then(|| row(headings, true))
                    .into_iter()
                    .collect(),
                body: rows.iter().map(|cells| row(cells, false)).collect(),
                ..Default::default()
            }),
        })
        .collect()
}

fn row(cells: &[Vec<Text>], header: bool) -> TableRow {
    TableRow {
        cells: cells
            .iter()
            .map(|cell| TableCell {
                header,
                content: inlines(cell),
                ..Default::default()
            })
            .collect(),
    }
}

pub(super) fn inlines(content: &[Text]) -> Vec<Inline> {
    content
        .iter()
        .map(|text| match text {
            Text::Break => Inline::Break,
            Text::Text { text } => Inline::Text { v: text.clone() },
            Text::Emphasis { content } => Inline::Em {
                c: inlines(content),
            },
            Text::Strong { content } => Inline::Strong {
                c: inlines(content),
            },
            Text::Link {
                target,
                anchor,
                label,
            } => Inline::Link {
                target: target.clone(),
                anchor: anchor.clone(),
                c: vec![Inline::Text { v: label.clone() }],
            },
        })
        .collect()
}

pub(super) fn fallback(label: &'static str) -> AnyView {
    view! { <small class="muted rule-language-fallback" data-reading-place-ignore>{label}</small> }
        .into_any()
}

pub(super) fn display(reading: Reading, fields: &TypedFields) -> AnyView {
    let values: Vec<(&str, &str, &Option<String>)> = match fields {
        TypedFields::Spell(spell) => vec![
            ("casting_time", "Casting time", &spell.casting_time),
            ("components", "Components", &spell.components),
            ("range", "Range", &spell.range),
            ("duration", "Duration", &spell.duration),
            ("saving_throw", "Saving throw", &spell.saving_throw),
            (
                "spell_resistance",
                "Spell resistance",
                &spell.spell_resistance,
            ),
        ],
        TypedFields::Feat(feat) => vec![
            ("prerequisites", "Prerequisites", &feat.prerequisites),
            ("benefit", "Benefit", &feat.benefit),
            ("normal", "Normal", &feat.normal),
            ("special", "Special", &feat.special),
        ],
        _ => vec![],
    };
    let values = values
        .iter()
        .filter_map(|&(key, label, english)| Some((key, label, english.clone()?)))
        .collect::<Vec<_>>();
    view! {
        {move || reading.content(|content, locale| {
            if values.is_empty() { return None; }
            if content.display.is_empty() {
                return Some(fallback("English fallback · Display fields"));
            }
            let rows = values.iter().map(|(key, label, english)| {
                let value = content.display.get(*key);
                let lang = if value.is_some() { locale } else { "en" }.to_owned();
                view! {
                    <dt>{*label}</dt>
                    <dd><span lang=lang>{value.unwrap_or(english).clone()}</span>
                        {value.is_none().then(|| view! { " " <small>"English fallback"</small> })}
                    </dd>
                }
            }).collect_view();
            Some(view! { <dl class="translated-fields" aria-label="Rules display fields">{rows}</dl> }.into_any())
        })}
    }.into_any()
}
