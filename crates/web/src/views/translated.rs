//! Display-only rules overlays. Routes and mechanics use the English entry.
use super::rules_labels::{german, mechanic, text};
use crate::library::Library;
#[cfg(not(feature = "single-file"))]
use crate::rules_language::{PackView, RulesLanguage, TranslationStatus, use_rules_language};
use cast_iron_schema::language_pack::{BodyBlock, Content, Inline as Text};
use cast_iron_schema::{
    Block, EntryId, Inline, ParagraphStyle, Table, TableCell, TableRow, TypedFields,
};
use leptos::prelude::*;
#[cfg(not(feature = "single-file"))]
use send_wrapper::SendWrapper;
#[cfg(not(feature = "single-file"))]
pub(super) struct Snapshot {
    pack: SendWrapper<PackView>,
    id: EntryId,
}

#[cfg(not(feature = "single-file"))]
impl PartialEq for Snapshot {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && *self.pack == *other.pack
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
            Some((pack.overlay(&self.id)?, pack.locale()))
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

    fn pack(&self) -> Option<PackView> {
        if self.english.get() {
            return None;
        }
        self.language.active()
    }

    pub(super) fn content<T>(&self, read: impl FnOnce(&Content, &str) -> Option<T>) -> Option<T> {
        let pack = self.pack()?;
        read(pack.overlay(&self.id)?, pack.locale())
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
                pack.locale(),
            ),
            None => read(pack.overlay(&self.id)?, pack.locale()),
        }
    }

    pub(super) fn german(&self) -> bool {
        self.pack().is_some_and(|pack| pack.locale() == "de")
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

    pub(super) fn status_label(&self) -> Option<AnyView> {
        let status = self.pack()?.translation_status(&self.id)?;
        Some(translation_status_label(status).into_any())
    }

    pub(super) fn control(&self) -> AnyView {
        let reading = self.clone();
        let english = self.english;
        view! {
            {move || {
                if let Some(pack) = reading.language.active() {
                    let Some(content) = pack.overlay(&reading.id) else {
                        return Some(fallback("English fallback · No translation available"));
                    };
                    let german = pack.locale() == "de";
                    let missing_title = content.title.is_none();
                    let status = pack.translation_status(&reading.id);
                    let action = move || if english.get() {
                        text(german, "Show translation", "Übersetzung")
                    } else {
                        text(german, "Show English original", "Englisches Original")
                    };
                    Some(view! {
                        {move || (!english.get()).then_some(status).flatten().map(translation_status_label)}
                        {move || (missing_title && !english.get()).then(|| fallback("English fallback · Name"))}
                        <button class="text-btn original-toggle" type="button"
                            lang=text(german, "en", "de")
                            title=action
                            aria-label=action
                            class:showing-original=move || english.get()
                            on:click=move |_| english.update(|value| *value = !*value)>
                            {super::icons::original_text()}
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

    pub(super) fn german(&self) -> bool {
        false
    }

    pub(super) fn snapshot(&self) -> Option<Snapshot> {
        None
    }

    pub(super) fn uses_pack(&self) -> bool {
        false
    }

    pub(super) fn status_label(&self) -> Option<AnyView> {
        None
    }

    pub(super) fn control(&self) -> AnyView {
        ().into_any()
    }
}

#[cfg(not(feature = "single-file"))]
pub(super) fn translation_status_label(status: TranslationStatus) -> impl IntoView {
    let german = german();
    let (english, deutsch) = match status {
        TranslationStatus::Machine => ("Machine translation", "Maschinell übersetzt"),
        TranslationStatus::Provisional => ("Provisional translation", "Vorläufige Übersetzung"),
    };
    view! {
        <small class="rule-language-provisional" lang=text(german, "en", "de")>
            {text(german, english, deutsch)}
        </small>
    }
}

pub(super) fn saved_name(id: EntryId, english: String) -> AnyView {
    bilingual(
        Reading::new(id),
        english,
        None,
        use_context::<Library>(),
        true,
    )
}

pub(super) fn saved_heading(id: EntryId, anchor: String, english: String) -> AnyView {
    bilingual(
        Reading::new(id),
        english,
        Some(anchor),
        use_context::<Library>(),
        true,
    )
}

pub(super) fn name(reading: Option<Reading>, english: String) -> AnyView {
    bilingual(reading, english, None, None, false)
}

fn bilingual(
    reading: Option<Reading>,
    english: String,
    anchor: Option<String>,
    library: Option<Library>,
    show_both: bool,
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
                Some((title, locale)) if title != english => view! {
                    <span lang=locale>{title}</span>
                    {show_both.then(|| view! { <span class="original-title" lang="en">{english.clone()}</span> })}
                }.into_any(),
                _ => view! { <span lang="en">{english.clone()}</span> }.into_any(),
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
    fallback_label(label, false)
}

pub(super) fn field_fallback() -> AnyView {
    fallback_label("English fallback", true)
}

fn fallback_label(label: &'static str, field: bool) -> AnyView {
    let german = german();
    let deutsch = match label {
        "English fallback · No translation available" => {
            "Englischer Text · Keine Übersetzung verfügbar"
        }
        "English fallback · Name" => "Englischer Name",
        "English fallback · Section name" => "Englischer Abschnittstitel",
        "English fallback · Display fields" => "Englische Regelwerte",
        "English fallback · Text" => "Englischer Regeltext",
        "English fallback · Notes" => "Englische Anmerkungen",
        _ if field => "Englischer Regelwert",
        _ => "Englischer Originaltext",
    };
    view! {
        <span class="rule-language-fallback" title=text(german, label, deutsch) data-reading-place-ignore>
            <span aria-hidden="true">"EN"</span><span class="sr-only" lang=text(german, "en", "de")>{text(german, label, deutsch)}</span>
        </span>
    }
    .into_any()
}

pub(super) const SPELL_FIELDS: &[(&str, &str)] = &[
    ("casting_time", "Casting time"),
    ("components", "Components"),
    ("range", "Range"),
    ("duration", "Duration"),
    ("saving_throw", "Saving throw"),
    ("spell_resistance", "Spell resistance"),
];

pub(super) fn display(reading: Reading, fields: &TypedFields, inline_spell: bool) -> AnyView {
    let values: &[(&str, &str)] = match fields {
        TypedFields::Spell(_) => SPELL_FIELDS,
        TypedFields::Feat(_) => &[
            ("prerequisites", "Prerequisites"),
            ("benefit", "Benefit"),
            ("normal", "Normal"),
            ("special", "Special"),
        ],
        _ => return ().into_any(),
    };
    view! {
        {move || reading.content(|content, locale| {
            if content.display.is_empty() {
                return inline_spell.then(|| fallback("English fallback · Display fields"));
            }
            if inline_spell { return None; }
            let rows = values.iter().filter_map(|(key, label)| {
                let value = content.display.get(*key)?;
                Some(view! {
                    <dt>{mechanic(label, locale == "de")}</dt>
                    <dd lang=locale.to_owned()>{value.clone()}</dd>
                })
            }).collect_view();
            let list = view! { <dl class="translated-fields" aria-label=text(locale == "de", "Rules display fields", "Regelwerte")>{rows}</dl> };
            Some(if content.body.is_some() {
                view! { <details><summary>{text(locale == "de", "Translated fields", "Übersetzte Regelwerte")}</summary>{list}</details> }.into_any()
            } else { list.into_any() })
        })}
    }.into_any()
}
