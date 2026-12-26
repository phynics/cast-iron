//! Entry files: `+++` TOML front matter followed by the block body.

use crate::access::{read_access, write_access};
use crate::block::{parse_blocks_with_lines, write_blocks};
use crate::config::Config;
use crate::error::{Error, Result};
use crate::tomlutil;
use crate::trades::{read_trades, write_trades};
use cast_iron_schema::access::Access;
use cast_iron_schema::{
    Block, ChallengeRating, Citation, CreatureFields, EntryId, EntryKind, EntryReference,
    Expansion, FeatFields, Inline, ItemFields, Provenance, RaceGroup, Relation, RelationKind,
    RuleEntry, SpellFields, SpellLevel, TypedFields, WeaponKind,
};
use serde::Deserialize;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The corpus path of an entry, derived from the permanent `ref/` id.
pub fn entry_path(id: &EntryId) -> PathBuf {
    let rest = id.as_str().strip_prefix("ref/").unwrap_or(id.as_str());
    Path::new("entries").join(rest).with_extension("md")
}

/// The links the body holds. `RuleEntry::links` is not stored; the reader calls
/// this and the compiler must keep it in sync with the body.
pub fn derived_links(body: &[Block]) -> Vec<EntryReference> {
    let mut links = BTreeSet::new();
    collect_block_links(body, &mut links);
    links.into_iter().collect()
}

fn collect_block_links(blocks: &[Block], links: &mut BTreeSet<EntryReference>) {
    for block in blocks {
        match block {
            Block::Heading { content, .. } | Block::Paragraph { content, .. } => {
                collect_inline_links(content, links);
            }
            Block::List { items, .. } => {
                for item in items {
                    collect_block_links(item, links);
                }
            }
            Block::Table(table) => {
                collect_inline_links(&table.caption, links);
                for row in table.head.iter().chain(&table.body).chain(&table.foot) {
                    for cell in &row.cells {
                        collect_inline_links(&cell.content, links);
                    }
                }
            }
            Block::Quote { content } => collect_block_links(content, links),
            Block::StatBlock { rows, .. } => {
                for row in rows {
                    collect_inline_links(&row.value, links);
                }
            }
            Block::EntryLink { target, .. } => {
                links.insert(EntryReference {
                    target: target.clone(),
                    anchor: None,
                });
            }
        }
    }
}

fn collect_inline_links(inlines: &[Inline], links: &mut BTreeSet<EntryReference>) {
    for inline in inlines {
        match inline {
            Inline::Link { target, anchor, c } => {
                links.insert(EntryReference {
                    target: target.clone(),
                    anchor: anchor.clone(),
                });
                collect_inline_links(c, links);
            }
            Inline::Em { c } | Inline::Strong { c } | Inline::Sup { c } | Inline::Sub { c } => {
                collect_inline_links(c, links);
            }
            Inline::Text { .. } | Inline::Break => {}
        }
    }
}

/// It leaves out `access`: a command that rewrites a file of the corpus calls
/// [`write_entry_with_access`].
pub fn write_entry(entry: &RuleEntry, config: &Config) -> String {
    write_entry_with_access(entry, &[], config)
}

/// [`write_entry`] of an entry file that has `access`, which is not part of [`RuleEntry`].
pub fn write_entry_with_access(entry: &RuleEntry, access: &[Access], config: &Config) -> String {
    let mut out = String::new();
    out.push_str("+++\n");
    out.push_str("id = ");
    out.push_str(&tomlutil::id(&entry.id));
    out.push('\n');
    out.push_str("kind = ");
    out.push_str(&tomlutil::string(entry.kind.slug()));
    out.push('\n');
    out.push_str("title = ");
    out.push_str(&tomlutil::string(&entry.title));
    out.push('\n');
    if let Some(aon) = &entry.aon {
        out.push_str("aon = ");
        out.push_str(&tomlutil::string(aon));
        out.push('\n');
    }
    write_string_array(&mut out, "source_ids", &entry.source_ids);
    write_string_array(&mut out, "section", &entry.section);
    if let Some(parent) = &entry.parent {
        out.push_str("parent = ");
        out.push_str(&tomlutil::id(parent));
        out.push('\n');
    }
    write_string_array(&mut out, "tags", &entry.tags);
    if let Some(group) = entry.race_group {
        out.push_str("race_group = ");
        out.push_str(&tomlutil::string(group.slug()));
        out.push('\n');
    }
    if !entry.provenance.is_empty() {
        out.push_str("provenance = [\n");
        for provenance in &entry.provenance {
            out.push_str("  { dataset = ");
            out.push_str(&tomlutil::string(&provenance.dataset));
            out.push_str(", record = ");
            out.push_str(&tomlutil::string(&provenance.record));
            out.push_str(", path = ");
            out.push_str(&tomlutil::string(&provenance.path));
            out.push_str(" },\n");
        }
        out.push_str("]\n");
    }
    // The default is declared once in `corpus.toml`; only a difference is written,
    // and an empty list is a difference.
    if entry.license_refs != config.license_refs {
        out.push_str("license_refs = ");
        out.push_str(&tomlutil::string_array(&entry.license_refs));
        out.push('\n');
    }
    let stored = stored_relations(entry);
    if !stored.is_empty() {
        out.push_str("relations = [\n");
        for relation in stored {
            out.push_str("  ");
            out.push_str(&tomlutil::relation(relation));
            out.push_str(",\n");
        }
        out.push_str("]\n");
    }
    write_access(&mut out, access);
    write_sources(&mut out, &entry.sources);
    write_expanded_in(&mut out, &entry.expanded_in);
    out.push_str("\n[fields]\n");
    write_fields(&mut out, &entry.fields, config.format);
    out.push_str("+++\n");

    let body = write_blocks(&entry.body);
    if !body.is_empty() {
        out.push('\n');
        out.push_str(&body);
        out.push('\n');
    }
    out
}

/// The ids a feat names as prerequisites; empty for every other kind.
fn prerequisite_feats(fields: &TypedFields) -> &[EntryId] {
    match fields {
        TypedFields::Feat(fields) => &fields.prerequisite_feats,
        _ => &[],
    }
}

/// The relations the file stores. A prerequisite relation is derived from
/// `prerequisite_feats`, so only what that list cannot say is stored: a label
/// (`or`) and a prerequisite whose target the list does not hold.
fn stored_relations(entry: &RuleEntry) -> Vec<&Relation> {
    let feats = prerequisite_feats(&entry.fields);
    entry
        .relations
        .iter()
        .filter(|relation| {
            !(relation.kind == RelationKind::Prerequisite
                && relation.label.is_none()
                && feats.contains(&relation.target))
        })
        .collect()
}

/// The full relation list: one prerequisite per `prerequisite_feats` id in list
/// order (with the stored label, if any), then the stored rows.
fn merge_relations(fields: &TypedFields, stored: Vec<Relation>) -> Vec<Relation> {
    let feats = prerequisite_feats(fields);
    let mut relations: Vec<Relation> = feats
        .iter()
        .map(|feat| Relation {
            kind: RelationKind::Prerequisite,
            target: feat.clone(),
            label: stored
                .iter()
                .find(|row| row.kind == RelationKind::Prerequisite && &row.target == feat)
                .and_then(|row| row.label),
        })
        .collect();
    relations.extend(stored.into_iter().filter(|row| {
        !(row.kind == RelationKind::Prerequisite
            && row.label.is_some()
            && feats.contains(&row.target))
    }));
    relations
}

/// Writes the `[[sources]]` rows in list order. The rows are last in the header because a
/// TOML array of tables ends the top-level keys; `[fields]` follows.
fn write_sources(out: &mut String, sources: &[Citation]) {
    for source in sources {
        out.push_str("[[sources]]\npublication = ");
        out.push_str(&tomlutil::string(&source.publication));
        out.push('\n');
        if let Some(page) = &source.page {
            out.push_str("page = ");
            out.push_str(&tomlutil::string(page));
            out.push('\n');
        }
    }
}

/// Writes the `[[expanded_in]]` rows in list order, after `[[sources]]` and before `[fields]`.
/// Keys are `publication`, `page`, `via`; an absent `page` or `via` is left out.
fn write_expanded_in(out: &mut String, expansions: &[Expansion]) {
    for expansion in expansions {
        out.push_str("[[expanded_in]]\npublication = ");
        out.push_str(&tomlutil::string(&expansion.publication));
        out.push('\n');
        if let Some(page) = &expansion.page {
            out.push_str("page = ");
            out.push_str(&tomlutil::string(page));
            out.push('\n');
        }
        if let Some(via) = &expansion.via {
            out.push_str("via = ");
            out.push_str(&tomlutil::string(via.as_str()));
            out.push('\n');
        }
    }
}

fn write_string_array(out: &mut String, key: &str, values: &[String]) {
    if values.is_empty() {
        return;
    }
    out.push_str(key);
    out.push_str(" = ");
    out.push_str(&tomlutil::string_array(values));
    out.push('\n');
}

fn write_fields(out: &mut String, fields: &TypedFields, format: u32) {
    match fields {
        TypedFields::Spell(fields) => {
            out.push_str("kind = \"spell\"\n");
            out.push_str("school = ");
            out.push_str(&tomlutil::string(&fields.school));
            out.push('\n');
            write_string_array(out, "subschools", &fields.subschools);
            write_string_array(out, "descriptors", &fields.descriptors);
            if !fields.levels.is_empty() {
                out.push_str("levels = [\n");
                for level in &fields.levels {
                    out.push_str("  { class = ");
                    out.push_str(&tomlutil::string(&level.class));
                    out.push_str(", level = ");
                    out.push_str(&level.level.to_string());
                    out.push_str(" },\n");
                }
                out.push_str("]\n");
            }
            write_optional_string(out, "casting_time", &fields.casting_time);
            write_optional_string(out, "components", &fields.components);
            write_optional_string(out, "range", &fields.range);
            write_pairs(out, "effects", &fields.effects);
            write_optional_string(out, "duration", &fields.duration);
            write_optional_string(out, "saving_throw", &fields.saving_throw);
            write_optional_string(out, "spell_resistance", &fields.spell_resistance);
            if let Some(summary) = &fields.summary {
                crate::race_fields::write_summary(out, summary);
            }
        }
        TypedFields::Feat(fields) => {
            out.push_str("kind = \"feat\"\n");
            write_string_array(out, "feat_types", &fields.feat_types);
            write_optional_string(out, "prerequisites", &fields.prerequisites);
            if !fields.prerequisite_feats.is_empty() {
                let values: Vec<String> = fields
                    .prerequisite_feats
                    .iter()
                    .map(|id| id.as_str().to_string())
                    .collect();
                write_string_array(out, "prerequisite_feats", &values);
            }
            write_optional_string(out, "benefit", &fields.benefit);
            write_optional_string(out, "normal", &fields.normal);
            write_optional_string(out, "special", &fields.special);
        }
        TypedFields::Creature(fields) => {
            out.push_str("kind = \"creature\"\n");
            if let Some(cr) = fields.cr {
                out.push_str("cr = ");
                out.push_str(&tomlutil::string(&cr.display()));
                out.push('\n');
            }
            write_optional_string(out, "creature_type", &fields.creature_type);
            write_string_array(out, "subtypes", &fields.subtypes);
            write_optional_string(out, "size", &fields.size);
            write_optional_string(out, "alignment", &fields.alignment);
            write_optional_string(out, "ac", &fields.ac);
            write_optional_string(out, "hp", &fields.hp);
            write_optional_string(out, "fortitude", &fields.fortitude);
            write_optional_string(out, "reflex", &fields.reflex);
            write_optional_string(out, "will", &fields.will);
            write_optional_string(out, "melee", &fields.melee);
            write_optional_string(out, "ranged", &fields.ranged);
            write_optional_string(out, "special_attacks", &fields.special_attacks);
            write_optional_string(out, "special_qualities", &fields.special_qualities);
            if let Some(abilities) = &fields.abilities {
                let values: Vec<String> = abilities.to_vec();
                write_string_array(out, "abilities", &values);
            }
            if fields.family_page {
                out.push_str("family_page = true\n");
            }
        }
        TypedFields::Item(fields) => {
            out.push_str("kind = \"item\"\n");
            write_optional_string(out, "category", &fields.category);
            write_optional_string(out, "price", &fields.price);
            write_optional_string(out, "weight", &fields.weight);
            write_optional_string(out, "slot", &fields.slot);
            write_optional_string(out, "aura", &fields.aura);
            write_optional_string(out, "caster_level", &fields.caster_level);
            if let Some(kind) = fields.weapon_kind {
                out.push_str("weapon_kind = ");
                out.push_str(&tomlutil::string(kind.slug()));
                out.push('\n');
            }
            write_pairs(out, "attributes", &fields.attributes);
        }
        TypedFields::Class(fields) => {
            out.push_str("kind = \"class\"\n");
            write_optional_string(out, "class_type", &fields.class_type);
            write_optional_string(out, "hit_die", &fields.hit_die);
            write_optional_string(out, "skill_ranks", &fields.skill_ranks);
            write_optional_string(out, "class_skills", &fields.class_skills);
            crate::features::write_features(out, &fields.features);
        }
        TypedFields::Trait(fields) => {
            out.push_str("kind = \"trait\"\n");
            out.push_str("category = ");
            out.push_str(&tomlutil::string(&fields.category));
            out.push('\n');
            write_optional_string(out, "detail", &fields.detail);
        }
        TypedFields::RacialTrait(fields) => {
            out.push_str("kind = \"racial_trait\"\n");
            out.push_str("alternate = ");
            out.push_str(if fields.alternate { "true" } else { "false" });
            out.push('\n');
            crate::race_fields::write_alternate(out, fields);
        }
        TypedFields::Archetype(fields) => {
            out.push_str("kind = \"archetype\"\n");
            crate::features::write_features(out, &fields.features);
            write_trades(out, &fields.trades, &fields.legacy_features, format);
        }
        TypedFields::ClassOption(fields) => {
            out.push_str("kind = \"class_option\"\n");
            out.push_str("group = ");
            out.push_str(&tomlutil::string(&fields.group));
            out.push('\n');
            write_optional_string(out, "ability_type", &fields.ability_type);
            crate::features::write_features(out, &fields.features);
            write_trades(out, &fields.trades, &fields.legacy_features, format);
        }
        TypedFields::Race(fields) => {
            out.push_str("kind = \"race\"\n");
            crate::race_fields::write_race(out, fields);
        }
        TypedFields::ListRow(fields) => {
            out.push_str("kind = \"list_row\"\n");
            crate::rule_lists::write_list_row(out, fields);
        }
        TypedFields::None => out.push_str("kind = \"none\"\n"),
    }
}

fn write_optional_string(out: &mut String, key: &str, value: &Option<String>) {
    if let Some(value) = value {
        out.push_str(key);
        out.push_str(" = ");
        out.push_str(&tomlutil::string(value));
        out.push('\n');
    }
}

fn write_pairs(out: &mut String, key: &str, values: &[(String, String)]) {
    if values.is_empty() {
        return;
    }
    out.push_str(key);
    out.push_str(" = [\n");
    for (label, value) in values {
        out.push_str("  { label = ");
        out.push_str(&tomlutil::string(label));
        out.push_str(", value = ");
        out.push_str(&tomlutil::string(value));
        out.push_str(" },\n");
    }
    out.push_str("]\n");
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFront {
    id: String,
    kind: String,
    title: String,
    #[serde(default)]
    aon: Option<String>,
    #[serde(default)]
    source_ids: Vec<String>,
    #[serde(default)]
    section: Vec<String>,
    #[serde(default)]
    parent: Option<String>,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    race_group: Option<RaceGroup>,
    #[serde(default)]
    provenance: Vec<Provenance>,
    #[serde(default)]
    license_refs: Option<Vec<String>>,
    #[serde(default)]
    relations: Vec<Relation>,
    #[serde(default)]
    access: Option<Vec<toml::Table>>,
    #[serde(default)]
    sources: Vec<RawSource>,
    #[serde(default)]
    expanded_in: Vec<RawExpansion>,
    fields: toml::Table,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSource {
    publication: String,
    #[serde(default)]
    page: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawExpansion {
    publication: String,
    #[serde(default)]
    page: Option<String>,
    #[serde(default)]
    via: Option<String>,
}

pub fn read_entry(path: &Path, source: &str, config: &Config) -> Result<RuleEntry> {
    read_entry_with_lines(path, source, config).map(|(entry, ..)| entry)
}

/// [`read_entry`], the 1-based line of `source` that each top-level body block starts on, and the
/// `access` of the front matter.
pub fn read_entry_with_lines(
    path: &Path,
    source: &str,
    config: &Config,
) -> Result<(RuleEntry, Vec<usize>, Vec<Access>)> {
    if let Some(index) = source.find('\r') {
        let line = 1 + source[..index]
            .bytes()
            .filter(|byte| *byte == b'\n')
            .count();
        return Err(Error::new(
            path,
            line,
            "the file holds a carriage return (a Windows line end); save it with LF line ends. A literal carriage return in text is written `\\R`",
        ));
    }
    let lines: Vec<&str> = source.lines().collect();
    if lines.first().map(|line| line.trim_end()) != Some("+++") {
        return Err(Error::new(path, 1, "an entry file must start with `+++`"));
    }
    let close = lines
        .iter()
        .enumerate()
        .skip(1)
        .find(|(_, line)| line.trim_end() == "+++")
        .map(|(index, _)| index)
        .ok_or_else(|| Error::new(path, 1, "front matter is not closed with `+++`"))?;
    let front = lines[1..close].join("\n");
    let raw: RawFront = toml::from_str(&front).map_err(|error| {
        Error::new(
            path,
            2 + toml_error_line(&error, &front),
            format!("front matter: {error}"),
        )
    })?;

    let id = EntryId::parse(raw.id.clone())
        .map_err(|e| Error::new(path, key_line(&front, "id"), e.to_string()))?;
    let expected = entry_path(&id);
    if !normalized(path).ends_with(&expected) {
        return Err(Error::new(
            path,
            key_line(&front, "id"),
            format!(
                "entry id `{id}` belongs at `{}`, not `{}`",
                expected.display(),
                normalized(path).display()
            ),
        ));
    }
    let kind = EntryKind::from_slug(&raw.kind).ok_or_else(|| {
        Error::new(
            path,
            key_line(&front, "kind"),
            format!("unknown entry kind {:?}", raw.kind),
        )
    })?;
    let parent = raw
        .parent
        .as_deref()
        .map(EntryId::parse)
        .transpose()
        .map_err(|e| Error::new(path, key_line(&front, "parent"), e.to_string()))?;
    let fields = parse_fields(path, &front, &raw.fields, config.format)?;
    let relations = merge_relations(&fields, raw.relations);
    let access = read_access(path, raw.access, key_line(&front, "access"))?;
    let sources: Vec<Citation> = raw
        .sources
        .into_iter()
        .map(|source| Citation {
            publication: source.publication,
            page: source.page,
        })
        .collect();

    let expanded_in: Vec<Expansion> = raw
        .expanded_in
        .into_iter()
        .map(|expansion| {
            let via = expansion
                .via
                .map(EntryId::parse)
                .transpose()
                .map_err(|e| Error::new(path, key_line(&front, "via"), e.to_string()))?;
            Ok(Expansion {
                publication: expansion.publication,
                page: expansion.page,
                via,
            })
        })
        .collect::<Result<_>>()?;

    let body_lines = &lines[close + 1..];
    let body_start = close + 2;
    let numbered: Vec<(usize, &str)> = body_lines
        .iter()
        .enumerate()
        .map(|(index, text)| (body_start + index, *text))
        .collect();
    let (body, block_lines) = parse_blocks_with_lines(path, &numbered)?;
    let links = derived_links(&body);

    let entry = RuleEntry {
        id,
        kind,
        title: raw.title,
        aon: raw.aon,
        source_ids: raw.source_ids,
        sources,
        expanded_in,
        // Derived from the body by the compiler; the corpus never stores it.
        stat_sets: vec![],
        stat_terms: vec![],
        section: raw.section,
        parent,
        body,
        fields,
        tags: raw.tags,
        race_group: raw.race_group,
        affliction: None,
        trap: None,
        weapon: None,
        armor: None,
        price_cp: None,
        links,
        provenance: raw.provenance,
        license_refs: raw
            .license_refs
            .unwrap_or_else(|| config.license_refs.clone()),
        relations,
    };
    Ok((entry, block_lines, access))
}

fn normalized(path: &Path) -> PathBuf {
    PathBuf::from(path.to_string_lossy().replace('\\', "/"))
}

fn parse_fields(path: &Path, front: &str, table: &toml::Table, format: u32) -> Result<TypedFields> {
    let fields_line = front
        .lines()
        .position(|line| line.trim() == "[fields]")
        .map(|index| index + 2)
        .unwrap_or(2);
    let kind = table
        .get("kind")
        .and_then(toml::Value::as_str)
        .ok_or_else(|| Error::new(path, fields_line, "[fields] has no `kind`"))?;
    let allowed: &[&str] = match kind {
        "spell" => &[
            "kind",
            "school",
            "subschools",
            "descriptors",
            "levels",
            "casting_time",
            "components",
            "range",
            "effects",
            "duration",
            "saving_throw",
            "spell_resistance",
            "summary",
        ],
        "feat" => &[
            "kind",
            "feat_types",
            "prerequisites",
            "prerequisite_feats",
            "benefit",
            "normal",
            "special",
        ],
        "creature" => &[
            "kind",
            "cr",
            "creature_type",
            "subtypes",
            "size",
            "alignment",
            "ac",
            "hp",
            "fortitude",
            "reflex",
            "will",
            "melee",
            "ranged",
            "special_attacks",
            "special_qualities",
            "abilities",
            "family_page",
        ],
        "item" => &[
            "kind",
            "category",
            "price",
            "weight",
            "slot",
            "aura",
            "caster_level",
            "weapon_kind",
            "attributes",
        ],
        "class" => &[
            "kind",
            "class_type",
            "hit_die",
            "skill_ranks",
            "class_skills",
        ],
        "trait" => &["kind", "category", "detail"],
        "racial_trait" => &["kind", "alternate", "alternate_for", "requires", "gives"],
        "race" => crate::race_fields::RACE_KEYS,
        "archetype" => &["kind"],
        "class_option" => &["kind", "group", "ability_type"],
        "list_row" => &["kind", "list", "summary"],
        "none" => &["kind"],
        other => {
            return Err(Error::new(
                path,
                key_line(front, "kind"),
                format!("unknown typed-fields kind {other:?}"),
            ));
        }
    };
    let trade_keys: &[&str] = if matches!(kind, "archetype" | "class_option") {
        crate::trades::field_keys(format)
    } else {
        &[]
    };
    let feature_keys: &[&str] =
        if crate::features::kind_has_features(kind) && format >= crate::features::FEATURES_FORMAT {
            &["features"]
        } else {
            &[]
        };
    for key in table.keys() {
        if !allowed.contains(&key.as_str())
            && !trade_keys.contains(&key.as_str())
            && !feature_keys.contains(&key.as_str())
        {
            let hint = if key == "features" && crate::features::kind_has_features(kind) {
                format!(
                    "; `features` needs corpus format {}, and the corpus is format {format}",
                    crate::features::FEATURES_FORMAT
                )
            } else if key == "ability_type" {
                "; `ability_type` is a key of `class_option` only".to_string()
            } else if matches!(kind, "archetype" | "class_option")
                && crate::trades::field_keys(if format == 1 { 2 } else { 1 })
                    .contains(&key.as_str())
            {
                format!("; the corpus is format {format}, which does not write `{key}`")
            } else {
                String::new()
            };
            return Err(Error::new(
                path,
                key_line(front, key),
                format!("unexpected field `{key}` for `{kind}`{hint}"),
            ));
        }
    }
    let line = |key: &str| key_line(front, key);
    let string = |key: &str| required_string(path, table, key, line(key));
    let list = |key: &str| string_list(path, table, key, line(key));
    let optional = |key: &str| optional_string(path, table, key, line(key));
    Ok(match kind {
        "spell" => TypedFields::Spell(SpellFields {
            school: string("school")?,
            subschools: list("subschools")?,
            descriptors: list("descriptors")?,
            levels: parse_levels(path, table, line("levels"))?,
            casting_time: optional("casting_time")?,
            components: optional("components")?,
            range: optional("range")?,
            effects: parse_pairs(path, table, "effects", line("effects"))?,
            duration: optional("duration")?,
            saving_throw: optional("saving_throw")?,
            spell_resistance: optional("spell_resistance")?,
            summary: crate::race_fields::read_summary(path, table, line("summary"))?,
        }),
        "feat" => TypedFields::Feat(FeatFields {
            feat_types: list("feat_types")?,
            prerequisites: optional("prerequisites")?,
            prerequisite_feats: string_list(
                path,
                table,
                "prerequisite_feats",
                line("prerequisite_feats"),
            )?
            .into_iter()
            .map(|value| {
                EntryId::parse(value)
                    .map_err(|e| Error::new(path, line("prerequisite_feats"), e.to_string()))
            })
            .collect::<Result<Vec<_>>>()?,
            benefit: optional("benefit")?,
            normal: optional("normal")?,
            special: optional("special")?,
        }),
        "creature" => TypedFields::Creature(Box::new(CreatureFields {
            cr: optional("cr")?
                .map(|value| {
                    ChallengeRating::parse(&value).ok_or_else(|| {
                        Error::new(
                            path,
                            line("cr"),
                            format!("unreadable challenge rating {value:?}"),
                        )
                    })
                })
                .transpose()?,
            creature_type: optional("creature_type")?,
            subtypes: list("subtypes")?,
            size: optional("size")?,
            alignment: optional("alignment")?,
            ac: optional("ac")?,
            hp: optional("hp")?,
            fortitude: optional("fortitude")?,
            reflex: optional("reflex")?,
            will: optional("will")?,
            melee: optional("melee")?,
            ranged: optional("ranged")?,
            special_attacks: optional("special_attacks")?,
            special_qualities: optional("special_qualities")?,
            abilities: parse_abilities(path, table, line("abilities"))?,
            family_page: family_page(path, table, line("family_page"))?,
        })),
        "item" => TypedFields::Item(ItemFields {
            category: optional("category")?,
            price: optional("price")?,
            weight: optional("weight")?,
            slot: optional("slot")?,
            aura: optional("aura")?,
            caster_level: optional("caster_level")?,
            weapon_kind: weapon_kind(path, table, line("weapon_kind"))?,
            attributes: parse_pairs(path, table, "attributes", line("attributes"))?,
        }),
        "class" => TypedFields::Class(cast_iron_schema::ClassFields {
            features: crate::features::read_features(path, table, line("features"))?,
            class_type: optional("class_type")?,
            hit_die: optional("hit_die")?,
            skill_ranks: optional("skill_ranks")?,
            class_skills: optional("class_skills")?,
        }),
        "trait" => TypedFields::Trait(cast_iron_schema::TraitFields {
            category: string("category")?,
            detail: optional("detail")?,
        }),
        "racial_trait" => {
            let alternate = table
                .get("alternate")
                .and_then(toml::Value::as_bool)
                .ok_or_else(|| {
                    Error::new(
                        path,
                        line("alternate"),
                        "racial traits need `alternate = true|false`",
                    )
                })?;
            TypedFields::RacialTrait(crate::race_fields::read_alternate(
                path, table, &line, alternate,
            )?)
        }
        "race" => TypedFields::Race(Box::new(crate::race_fields::read_race(path, table, &line)?)),
        "archetype" => {
            let (trades, legacy_features) = read_trades(path, table, format, &line)?;
            TypedFields::Archetype(cast_iron_schema::ArchetypeFields {
                features: crate::features::read_features(path, table, line("features"))?,
                trades,
                legacy_features,
            })
        }
        "class_option" => {
            let (trades, legacy_features) = read_trades(path, table, format, &line)?;
            TypedFields::ClassOption(cast_iron_schema::ClassOptionFields {
                features: crate::features::read_features(path, table, line("features"))?,
                group: string("group")?,
                ability_type: ability_type(path, table, line("ability_type"))?,
                trades,
                legacy_features,
            })
        }
        "list_row" => TypedFields::ListRow(crate::rule_lists::read_list_row(path, table, &line)?),
        "none" => TypedFields::None,
        _ => unreachable!("kind was checked above"),
    })
}

/// Reads `family_page` of a creature (phynics/cast-iron-data#683).
fn family_page(path: &Path, table: &toml::Table, line: usize) -> Result<bool> {
    match table.get("family_page") {
        None => Ok(false),
        Some(value) => value
            .as_bool()
            .ok_or_else(|| Error::new(path, line, "`family_page` must be true or false")),
    }
}

/// Reads `weapon_kind` of an item (#1042), one of a closed list.
fn weapon_kind(path: &Path, table: &toml::Table, line: usize) -> Result<Option<WeaponKind>> {
    let Some(value) = optional_string(path, table, "weapon_kind", line)? else {
        return Ok(None);
    };
    WeaponKind::from_slug(&value).map(Some).ok_or_else(|| {
        let known: Vec<&str> = WeaponKind::ALL.iter().map(|kind| kind.slug()).collect();
        Error::new(
            path,
            line,
            format!("`weapon_kind` {value:?} is not one of {}", known.join(", ")),
        )
    })
}

/// Reads `ability_type` of a class option (owner ruling 63, #540): the printed text inside the
/// parentheses of an ability tag, `Su` or `Ex or Sp`. A value that the tag reader of the schema
/// would not read as a tag (parentheses, another word, a space around it) is an error.
fn ability_type(path: &Path, table: &toml::Table, line: usize) -> Result<Option<String>> {
    let Some(value) = optional_string(path, table, "ability_type", line)? else {
        return Ok(None);
    };
    if cast_iron_schema::power::is_ability_tag_text(&value) {
        Ok(Some(value))
    } else {
        Err(Error::new(
            path,
            line,
            format!(
                "`ability_type` {value:?} is not a printed ability tag; write the text inside the parentheses: `Ex`, `Su`, `Sp` or a combination such as `Ex or Sp` or `Su, Sp`"
            ),
        ))
    }
}

fn required_string(path: &Path, table: &toml::Table, key: &str, line: usize) -> Result<String> {
    match table.get(key) {
        Some(toml::Value::String(value)) => Ok(value.clone()),
        Some(_) => Err(Error::new(path, line, format!("`{key}` must be a string"))),
        None => Err(Error::new(
            path,
            line,
            format!("missing required field `{key}`"),
        )),
    }
}

fn optional_string(
    path: &Path,
    table: &toml::Table,
    key: &str,
    line: usize,
) -> Result<Option<String>> {
    match table.get(key) {
        Some(toml::Value::String(value)) => Ok(Some(value.clone())),
        Some(_) => Err(Error::new(path, line, format!("`{key}` must be a string"))),
        None => Ok(None),
    }
}

fn string_list(path: &Path, table: &toml::Table, key: &str, line: usize) -> Result<Vec<String>> {
    let Some(value) = table.get(key) else {
        return Ok(Vec::new());
    };
    let toml::Value::Array(values) = value else {
        return Err(Error::new(
            path,
            line,
            format!("`{key}` must be an array of strings"),
        ));
    };
    values
        .iter()
        .map(|value| {
            value
                .as_str()
                .map(str::to_string)
                .ok_or_else(|| Error::new(path, line, format!("`{key}` must hold strings only")))
        })
        .collect()
}

fn parse_levels(path: &Path, table: &toml::Table, line: usize) -> Result<Vec<SpellLevel>> {
    let Some(value) = table.get("levels") else {
        return Ok(Vec::new());
    };
    let toml::Value::Array(values) = value else {
        return Err(Error::new(
            path,
            line,
            "`levels` must be an array of tables",
        ));
    };
    values
        .iter()
        .map(|value| {
            let table = value
                .as_table()
                .ok_or_else(|| Error::new(path, line, "`levels` must hold tables"))?;
            let class = table
                .get("class")
                .and_then(toml::Value::as_str)
                .ok_or_else(|| Error::new(path, line, "a spell level needs `class`"))?
                .to_string();
            let level = table
                .get("level")
                .and_then(toml::Value::as_integer)
                .and_then(|value| u8::try_from(value).ok())
                .ok_or_else(|| Error::new(path, line, "a spell level needs an integer `level`"))?;
            for key in table.keys() {
                if key != "class" && key != "level" {
                    return Err(Error::new(
                        path,
                        line,
                        format!("unexpected key `{key}` in a spell level"),
                    ));
                }
            }
            Ok(SpellLevel { class, level })
        })
        .collect()
}

fn parse_pairs(
    path: &Path,
    table: &toml::Table,
    key: &str,
    line: usize,
) -> Result<Vec<(String, String)>> {
    let Some(value) = table.get(key) else {
        return Ok(Vec::new());
    };
    let toml::Value::Array(values) = value else {
        return Err(Error::new(
            path,
            line,
            format!("`{key}` must be an array of `{{ label, value }}` tables"),
        ));
    };
    values
        .iter()
        .map(|value| {
            let table = value
                .as_table()
                .ok_or_else(|| Error::new(path, line, format!("`{key}` must hold tables")))?;
            let label = table
                .get("label")
                .and_then(toml::Value::as_str)
                .ok_or_else(|| Error::new(path, line, format!("a `{key}` row needs `label`")))?
                .to_string();
            let value = table
                .get("value")
                .and_then(toml::Value::as_str)
                .ok_or_else(|| Error::new(path, line, format!("a `{key}` row needs `value`")))?
                .to_string();
            for extra in table.keys() {
                if extra != "label" && extra != "value" {
                    return Err(Error::new(
                        path,
                        line,
                        format!("unexpected key `{extra}` in a `{key}` row"),
                    ));
                }
            }
            Ok((label, value))
        })
        .collect()
}

fn parse_abilities(path: &Path, table: &toml::Table, line: usize) -> Result<Option<[String; 6]>> {
    let Some(value) = table.get("abilities") else {
        return Ok(None);
    };
    let toml::Value::Array(values) = value else {
        return Err(Error::new(
            path,
            line,
            "`abilities` must be an array of six strings",
        ));
    };
    if values.len() != 6 {
        return Err(Error::new(
            path,
            line,
            format!("`abilities` has {} values; expected 6", values.len()),
        ));
    }
    let mut out: [String; 6] = Default::default();
    for (slot, value) in out.iter_mut().zip(values) {
        *slot = value
            .as_str()
            .ok_or_else(|| Error::new(path, line, "`abilities` must hold strings only"))?
            .to_string();
    }
    Ok(Some(out))
}

/// The 1-based file line of a top-level front-matter key.
fn key_line(front: &str, key: &str) -> usize {
    front
        .lines()
        .position(|line| {
            let line = line.trim_start();
            line == "[fields]" || line.starts_with(&format!("{key} ="))
        })
        .map(|index| index + 2)
        .unwrap_or(2)
}

fn toml_error_line(error: &toml::de::Error, text: &str) -> usize {
    let Some(span) = error.span() else {
        return 0;
    };
    let end = span.start.min(text.len());
    text[..end].bytes().filter(|byte| *byte == b'\n').count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::write_blocks;
    use cast_iron_schema::RelationLabel;
    use cast_iron_schema::{
        FeatureRef, ParagraphStyle, StatRow, Table, TableCell, TableRow, Trade, TradeOp,
    };

    fn entry() -> RuleEntry {
        RuleEntry {
            id: EntryId::parse("ref/spell/fog-cloud").unwrap(),
            kind: EntryKind::Spell,
            title: "Fog Cloud".into(),
            aon: None,
            source_ids: vec!["core-rulebook".into()],
            sources: vec![Citation {
                publication: "core-rulebook".into(),
                page: Some("221".into()),
            }],
            expanded_in: vec![],
            stat_sets: vec![],
            stat_terms: vec![],
            section: vec!["Spells".into()],
            parent: Some(EntryId::parse("ref/spell").unwrap()),
            body: vec![
                Block::Heading {
                    level: 2,
                    anchor: Some("effects".into()),
                    content: vec![Inline::text("Effects")],
                },
                Block::Paragraph {
                    style: Default::default(),
                    content: vec![
                        Inline::text("A "),
                        Inline::Em {
                            c: vec![Inline::text("dense")],
                        },
                        Inline::text(" cloud. "),
                        Inline::Strong {
                            c: vec![Inline::text("Strong")],
                        },
                        Inline::Break,
                        Inline::text("A pipe | and a star *."),
                    ],
                },
                Block::List {
                    ordered: false,
                    items: vec![
                        vec![Block::Paragraph {
                            style: Default::default(),
                            content: vec![Inline::text("one")],
                        }],
                        vec![
                            Block::Paragraph {
                                style: Default::default(),
                                content: vec![Inline::text("two")],
                            },
                            Block::List {
                                ordered: true,
                                items: vec![vec![Block::Paragraph {
                                    style: Default::default(),
                                    content: vec![Inline::text("nested")],
                                }]],
                            },
                        ],
                    ],
                },
                Block::Quote {
                    content: vec![Block::Paragraph {
                        style: Default::default(),
                        content: vec![Inline::text("quoted")],
                    }],
                },
                Block::StatBlock {
                    title: Some("Goblin".into()),
                    rows: vec![StatRow {
                        label: "AC".into(),
                        value: vec![Inline::text("15")],
                    }],
                },
                Block::EntryLink {
                    target: EntryId::parse("ref/spell/light").unwrap(),
                    title: "Light".into(),
                },
                Block::Table(Table {
                    caption: vec![Inline::text("A table")],
                    head: vec![TableRow {
                        cells: vec![TableCell {
                            header: true,
                            colspan: 1,
                            rowspan: 1,
                            content: vec![Inline::text("Name")],
                        }],
                    }],
                    body: vec![TableRow {
                        cells: vec![TableCell {
                            content: vec![Inline::text("Sword")],
                            colspan: 1,
                            rowspan: 1,
                            header: false,
                        }],
                    }],
                    foot: vec![],
                }),
            ],
            fields: TypedFields::Spell(SpellFields {
                school: "conjuration".into(),
                subschools: vec!["creation".into()],
                descriptors: vec![],
                levels: vec![SpellLevel {
                    class: "Sorcerer".into(),
                    level: 2,
                }],
                casting_time: Some("1 standard action".into()),
                components: Some("V, S".into()),
                range: Some("medium".into()),
                effects: vec![("Effect".into(), "fog".into())],
                duration: Some("1 min./level".into()),
                saving_throw: None,
                spell_resistance: None,
                summary: None,
            }),
            tags: vec!["fog".into()],
            race_group: None,
            affliction: None,
            trap: None,
            weapon: None,
            armor: None,
            price_cp: None,
            links: vec![],
            provenance: vec![Provenance {
                dataset: "pathfinder-data-1-e".into(),
                record: "fog_cloud".into(),
                path: "json/spells.json".into(),
            }],
            license_refs: vec!["ogl-1.0a".into()],
            relations: vec![Relation {
                kind: RelationKind::Part,
                target: EntryId::parse("ref/rule/fog").unwrap(),
                label: Some(RelationLabel::Or),
            }],
        }
    }

    #[test]
    fn an_entry_round_trips_and_recomputes_links() {
        let mut entry = entry();
        let path = entry_path(&entry.id);
        let text = write_entry(&entry, &Config::default());
        entry.links = derived_links(&entry.body);
        assert_eq!(read_entry(&path, &text, &Config::default()).unwrap(), entry);
    }

    #[test]
    fn race_group_round_trips_and_stays_optional() {
        let mut entry = entry();
        entry.id = EntryId::parse("ref/race/hillfolk").unwrap();
        entry.kind = EntryKind::Race;
        entry.fields = TypedFields::None;
        entry.tags.clear();
        entry.race_group = Some(RaceGroup::OtherRace);
        let path = entry_path(&entry.id);
        let text = write_entry(&entry, &Config::default());
        assert!(text.contains("race_group = \"other_race\""), "{text}");
        entry.links = derived_links(&entry.body);
        assert_eq!(read_entry(&path, &text, &Config::default()).unwrap(), entry);

        entry.race_group = None;
        let text = write_entry(&entry, &Config::default());
        assert!(!text.contains("race_group"), "{text}");
        entry.links = derived_links(&entry.body);
        assert_eq!(read_entry(&path, &text, &Config::default()).unwrap(), entry);

        let bad = text.replacen("id =", "race_group = \"unheard_of\"\nid =", 1);
        assert!(read_entry(&path, &bad, &Config::default()).is_err());
    }

    #[test]
    fn a_mismatched_path_is_rejected_with_a_line() {
        let entry = entry();
        let text = write_entry(&entry, &Config::default());
        let error = read_entry(
            Path::new("entries/spell/not-fog-cloud.md"),
            &text,
            &Config::default(),
        )
        .unwrap_err();
        assert!(error.message.contains("belongs at"), "{error}");
        assert!(error.line >= 1);
    }

    #[test]
    fn unknown_front_matter_keys_are_rejected() {
        let entry = entry();
        let text =
            write_entry(&entry, &Config::default()).replace("title = ", "bogus = true\ntitle = ");
        let error = read_entry(&entry_path(&entry.id), &text, &Config::default()).unwrap_err();
        assert!(error.message.contains("front matter"), "{error}");
    }

    #[test]
    fn unknown_typed_fields_are_rejected() {
        let entry = entry();
        let text =
            write_entry(&entry, &Config::default()).replace("school = ", "nonsense = 1\nschool = ");
        let error = read_entry(&entry_path(&entry.id), &text, &Config::default()).unwrap_err();
        assert!(error.message.contains("unexpected field"), "{error}");
    }

    #[test]
    fn empty_body_is_valid() {
        let mut entry = entry();
        entry.body.clear();
        entry.links.clear();
        let text = write_entry(&entry, &Config::default());
        assert_eq!(
            read_entry(&entry_path(&entry.id), &text, &Config::default()).unwrap(),
            entry
        );
    }

    #[test]
    fn body_text_with_leading_block_markers_survives() {
        let mut entry = entry();
        entry.body = vec![Block::Paragraph {
            style: Default::default(),
            content: vec![Inline::text("# heading\n- item\n::: fence")],
        }];
        entry.links.clear();
        let path = entry_path(&entry.id);
        assert_eq!(
            read_entry(
                &path,
                &write_entry(&entry, &Config::default()),
                &Config::default()
            )
            .unwrap(),
            entry
        );
    }

    #[test]
    fn body_writer_never_emits_a_trailing_blank_line() {
        let entry = entry();
        assert!(!write_blocks(&entry.body).ends_with('\n'));
    }

    fn round_trip_entry(entry: RuleEntry) {
        let path = entry_path(&entry.id);
        let text = write_entry(&entry, &Config::default());
        let mut expected = entry;
        expected.links = derived_links(&expected.body);
        assert_eq!(
            read_entry(&path, &text, &Config::default()).unwrap(),
            expected,
            "source:\n{text}"
        );
    }

    #[test]
    fn every_typed_fields_variant_round_trips() {
        let variants = vec![
            TypedFields::Feat(FeatFields {
                feat_types: vec!["Combat".into()],
                prerequisites: Some("Dodge".into()),
                prerequisite_feats: vec![EntryId::parse("ref/feat/dodge").unwrap()],
                benefit: Some("benefit".into()),
                normal: Some("normal".into()),
                special: Some("special".into()),
            }),
            TypedFields::Creature(Box::new(CreatureFields {
                cr: Some(ChallengeRating::parse("1/2").unwrap()),
                creature_type: Some("humanoid".into()),
                subtypes: vec!["human".into()],
                size: Some("medium".into()),
                alignment: Some("neutral".into()),
                ac: Some("12".into()),
                hp: Some("5".into()),
                fortitude: Some("+1".into()),
                reflex: Some("+2".into()),
                will: Some("+3".into()),
                melee: Some("sword".into()),
                ranged: Some("bow".into()),
                special_attacks: Some("none".into()),
                special_qualities: Some("darkvision".into()),
                abilities: Some([
                    "10".into(),
                    "11".into(),
                    "12".into(),
                    "13".into(),
                    "14".into(),
                    "15".into(),
                ]),
                family_page: true,
            })),
            TypedFields::Item(ItemFields {
                category: Some("weapon".into()),
                price: Some("2 gp".into()),
                weight: Some("1 lb.".into()),
                slot: Some("none".into()),
                aura: Some("faint".into()),
                caster_level: Some("3rd".into()),
                weapon_kind: Some(WeaponKind::CompositeBow),
                attributes: vec![("Special".into(), "value".into())],
            }),
            TypedFields::Class(cast_iron_schema::ClassFields {
                features: Default::default(),
                class_type: Some("core".into()),
                hit_die: Some("d10".into()),
                skill_ranks: Some("4".into()),
                class_skills: Some("Climb".into()),
            }),
            TypedFields::Trait(cast_iron_schema::TraitFields {
                category: "Combat".into(),
                detail: Some("Race".into()),
            }),
            TypedFields::RacialTrait(cast_iron_schema::RacialTraitFields {
                alternate: true,
                ..Default::default()
            }),
            TypedFields::Archetype(cast_iron_schema::ArchetypeFields {
                trades: vec![
                    trade(TradeOp::Replaces, "Trap sense", Some("trap-sense")),
                    trade(TradeOp::Alters, "Uncanny dodge", Some("uncanny-dodge")),
                ],
                ..Default::default()
            }),
            TypedFields::ClassOption(cast_iron_schema::ClassOptionFields {
                group: "arcane-discovery".into(),
                trades: vec![
                    trade(TradeOp::Replaces, "Arcane bond", Some("arcane-bond")),
                    trade(TradeOp::Alters, "Arcane school", None),
                ],
                ..Default::default()
            }),
            TypedFields::None,
        ];
        for fields in variants {
            let mut entry = entry();
            if let TypedFields::Feat(feat) = &fields {
                // A feat's prerequisite relations mirror its prerequisite_feats list.
                entry.relations = feat
                    .prerequisite_feats
                    .iter()
                    .map(|target| prerequisite(target.as_str(), None))
                    .chain(entry.relations)
                    .collect();
            }
            entry.fields = fields;
            round_trip_entry(entry);
        }
    }

    fn trade(op: TradeOp, printed: &str, anchor: Option<&str>) -> Trade {
        Trade {
            by: Vec::new(),
            op,
            printed: printed.into(),
            feature: anchor.map(|anchor| FeatureRef {
                anchor: anchor.into(),
                ..Default::default()
            }),
        }
    }

    fn archetype_entry(fields: cast_iron_schema::ArchetypeFields) -> RuleEntry {
        let mut entry = entry();
        entry.id = EntryId::parse("ref/archetype/scout").unwrap();
        entry.kind = EntryKind::Archetype;
        entry.fields = TypedFields::Archetype(fields);
        entry
    }

    fn format(format: u32) -> Config {
        Config {
            format,
            ..Config::default()
        }
    }

    fn class_option_entry(ability_type: Option<&str>) -> RuleEntry {
        let mut entry = entry();
        entry.id = EntryId::parse("ref/class-option/agony").unwrap();
        entry.kind = EntryKind::ClassOption;
        entry.fields = TypedFields::ClassOption(cast_iron_schema::ClassOptionFields {
            group: "rage-power".into(),
            ability_type: ability_type.map(str::to_string),
            ..Default::default()
        });
        entry
    }

    /// `text` with one `[fields]` line added after the `group` line.
    fn with_field(text: &str, line: &str) -> String {
        text.replacen(
            "group = \"rage-power\"\n",
            &format!("group = \"rage-power\"\n{line}\n"),
            1,
        )
    }

    #[test]
    fn ability_type_round_trips_after_group_and_stays_optional() {
        for value in ["Ex", "Su", "Sp", "Ex or Sp", "Su, Sp", "Ex and Su"] {
            let text = round_trip_with(&class_option_entry(Some(value)), &Config::default());
            assert!(
                text.contains(&format!(
                    "group = \"rage-power\"\nability_type = \"{value}\"\n"
                )),
                "{text}"
            );
        }
        let text = round_trip_with(&class_option_entry(None), &Config::default());
        assert!(!text.contains("ability_type"), "{text}");
    }

    #[test]
    fn ability_type_is_refused_when_it_is_not_a_printed_ability_tag() {
        let base = write_entry(&class_option_entry(None), &Config::default());
        let path = entry_path(&class_option_entry(None).id);
        for bad in [
            "(Su)",
            "Su ",
            "su",
            "Ex or",
            "Ex/Su",
            "Supernatural",
            "",
            "Ex or Sp (Su)",
        ] {
            let text = with_field(&base, &format!("ability_type = {bad:?}"));
            let error = read_entry(&path, &text, &Config::default()).unwrap_err();
            assert!(
                error.to_string().contains("not a printed ability tag"),
                "{bad:?}: {error}"
            );
        }
        let text = with_field(&base, "ability_type = 3");
        let error = read_entry(&path, &text, &Config::default()).unwrap_err();
        assert!(error.to_string().contains("must be a string"), "{error}");
    }

    #[test]
    fn ability_type_is_refused_on_any_other_kind() {
        let mut entry = archetype_entry(Default::default());
        let text = write_entry(&entry, &Config::default());
        let text = text.replacen(
            "[fields]\nkind = \"archetype\"\n",
            "[fields]\nkind = \"archetype\"\nability_type = \"Su\"\n",
            1,
        );
        let error = read_entry(&entry_path(&entry.id), &text, &Config::default()).unwrap_err();
        let message = error.to_string();
        assert!(
            message.contains("unexpected field `ability_type`"),
            "{message}"
        );
        assert!(message.contains("`class_option` only"), "{message}");
        entry.fields = TypedFields::None;
        let text = write_entry(&entry, &Config::default()).replacen(
            "[fields]\nkind = \"none\"\n",
            "[fields]\nkind = \"none\"\nability_type = \"Su\"\n",
            1,
        );
        assert!(read_entry(&entry_path(&entry.id), &text, &Config::default()).is_err());
    }

    #[test]
    fn format_2_trades_round_trip_with_every_narrowing_key() {
        let entry = archetype_entry(cast_iron_schema::ArchetypeFields {
            trades: vec![
                trade(TradeOp::Replaces, "Trap sense (Ex)", Some("trap-sense")),
                Trade {
                    by: Vec::new(),
                    op: TradeOp::Alters,
                    printed: "Bonus feats".into(),
                    feature: Some(FeatureRef {
                        anchor: "bonus-feats".into(),
                        class: Some(EntryId::parse("ref/class/fighter").unwrap()),
                        levels: vec![4, 8],
                        power: None,
                    }),
                },
                Trade {
                    by: Vec::new(),
                    op: TradeOp::Replaces,
                    printed: "Acidic ray".into(),
                    feature: Some(FeatureRef {
                        anchor: "bloodline-powers".into(),
                        class: None,
                        levels: vec![],
                        power: Some("Warp Touch".into()),
                    }),
                },
                trade(TradeOp::Replaces, "Unmatched", None),
            ],
            ..Default::default()
        });
        let text = round_trip_with(&entry, &format(2));
        assert!(
            text.contains(
                "trades = [\n  { replaces = \"Trap sense (Ex)\", feature = \"trap-sense\" },\n  { alters = \"Bonus feats\", feature = \"bonus-feats\", class = \"ref/class/fighter\", levels = [4, 8] },\n  { replaces = \"Acidic ray\", feature = \"bloodline-powers\", power = \"Warp Touch\" },\n  { replaces = \"Unmatched\" },\n]\n"
            ),
            "{text}"
        );
    }

    #[test]
    fn a_format_1_list_that_lines_up_lowers_to_resolved_trades() {
        let text = write_entry(
            &archetype_entry(cast_iron_schema::ArchetypeFields {
                trades: vec![
                    trade(TradeOp::Replaces, "Trap sense", Some("trap-sense")),
                    trade(TradeOp::Replaces, "Bravery", Some("bravery")),
                    trade(TradeOp::Alters, "Uncanny dodge", Some("uncanny-dodge")),
                ],
                ..Default::default()
            }),
            &format(1),
        );
        assert!(
            text.contains(
                "replaces = [\"Trap sense\", \"Bravery\"]\nalters = [\"Uncanny dodge\"]\nreplaces_features = [\"trap-sense\", \"bravery\"]\nalters_features = [\"uncanny-dodge\"]\n"
            ),
            "{text}"
        );
        let read = read_entry(Path::new("entries/archetype/scout.md"), &text, &format(1)).unwrap();
        let TypedFields::Archetype(fields) = &read.fields else {
            panic!("an archetype");
        };
        assert_eq!(fields.trades.len(), 3);
        assert_eq!(
            fields.trades[1].feature.as_ref().map(|f| f.anchor.as_str()),
            Some("bravery")
        );
        assert!(fields.legacy_features.is_empty());
        assert_eq!(write_entry(&read, &format(1)), text);
    }

    /// Reads `fields` as a format 1 archetype, checks that `fmt` writes it back unchanged, and
    /// returns the fields.
    fn format_1_archetype(fields: &str) -> cast_iron_schema::ArchetypeFields {
        let text = format!(
            "+++\nid = \"ref/archetype/scout\"\nkind = \"archetype\"\ntitle = \"Scout\"\nsource_ids = [\"core-rulebook\"]\n\n[fields]\nkind = \"archetype\"\n{fields}+++\n"
        );
        let config = format(1);
        let path = Path::new("entries/archetype/scout.md");
        let read = read_entry(path, &text, &config).unwrap();
        assert_eq!(
            write_entry(&read, &config),
            text,
            "not written back as read"
        );
        let TypedFields::Archetype(fields) = read.fields else {
            panic!("an archetype");
        };
        fields
    }

    fn anchors_of(trades: &[Trade]) -> Vec<Option<&str>> {
        trades
            .iter()
            .map(|trade| {
                trade
                    .feature
                    .as_ref()
                    .map(|feature| feature.anchor.as_str())
            })
            .collect()
    }

    #[test]
    fn a_format_1_name_resolves_when_it_is_the_slug_of_an_anchor_and_the_rest_stay_unresolved() {
        let fields = format_1_archetype(
            "replaces = [\"Trap sense\", \"Bravery\", \"2nd-level feat\"]\nalters = [\"Uncanny dodge\"]\nreplaces_features = [\"trap-sense\", \"bravery\"]\nalters_features = [\"uncanny-dodge\"]\n",
        );
        assert_eq!(
            anchors_of(&fields.trades),
            [
                Some("trap-sense"),
                Some("bravery"),
                None,
                Some("uncanny-dodge")
            ]
        );
        // The resolved anchors are the lists as read, so nothing is kept on the side.
        assert!(fields.legacy_features.is_empty());
    }

    #[test]
    fn swapped_equal_length_lists_resolve_by_name_never_by_position() {
        let fields = format_1_archetype(
            "replaces = [\"Bravery\", \"Trap sense\"]\nreplaces_features = [\"trap-sense\", \"bravery\"]\n",
        );
        assert_eq!(
            anchors_of(&fields.trades),
            [Some("bravery"), Some("trap-sense")]
        );
        // The list's order is not the trades' order, so it is kept for the write-back.
        assert_eq!(fields.legacy_features.replaces, ["trap-sense", "bravery"]);
    }

    #[test]
    fn an_equal_length_list_whose_names_do_not_match_resolves_nothing() {
        let fields = format_1_archetype(
            "replaces = [\"Bravery\", \"Trap sense\"]\nreplaces_features = [\"weapon-training\", \"armor-training\"]\n",
        );
        assert_eq!(anchors_of(&fields.trades), [None, None]);
        assert_eq!(
            fields.legacy_features.replaces,
            ["weapon-training", "armor-training"]
        );
    }

    #[test]
    fn a_composite_printed_name_is_not_resolved_to_its_first_anchor() {
        // Drake Warden: two anchors for two names, but the first name is partly another
        // feature (`2nd favored enemy`), which a single reference cannot state.
        let fields = format_1_archetype(
            "replaces = [\"Hunter's bond, 2nd favored enemy\", \"swift tracker\"]\nreplaces_features = [\"hunter-s-bond\", \"swift-tracker\"]\n",
        );
        assert_eq!(anchors_of(&fields.trades), [None, Some("swift-tracker")]);
        assert_eq!(
            fields.legacy_features.replaces,
            ["hunter-s-bond", "swift-tracker"]
        );
    }

    #[test]
    fn an_anchor_list_without_printed_names_is_kept_for_the_write_back() {
        let fields = format_1_archetype("alters_features = [\"missing-anchor\"]\n");
        assert!(fields.trades.is_empty());
        assert_eq!(fields.legacy_features.alters, ["missing-anchor"]);
    }

    #[test]
    fn format_4_features_and_by_round_trip_in_their_canonical_order() {
        let mut shattering = trade(TradeOp::Replaces, "Bravery", None);
        shattering.by = vec!["shattering-strike".into()];
        let mut chop = trade(TradeOp::Alters, "Armor training", Some("armor-training"));
        chop.by = vec!["overhand-chop".into(), "second".into()];
        let entry = archetype_entry(cast_iron_schema::ArchetypeFields {
            features: vec![
                cast_iron_schema::FeatureFact {
                    anchor: "shattering-strike".into(),
                    level: Some(2),
                },
                cast_iron_schema::FeatureFact {
                    anchor: "overhand-chop".into(),
                    level: Some(3),
                },
                cast_iron_schema::FeatureFact {
                    anchor: "second".into(),
                    level: None,
                },
            ],
            trades: vec![shattering, chop],
            ..Default::default()
        });
        let text = round_trip_with(&entry, &format(4));
        assert!(
            text.contains(
                "kind = \"archetype\"\nfeatures = [\n  { anchor = \"shattering-strike\", level = 2 },\n  { anchor = \"overhand-chop\", level = 3 },\n  { anchor = \"second\" },\n]\ntrades = [\n  { replaces = \"Bravery\", by = [\"shattering-strike\"] },\n  { alters = \"Armor training\", feature = \"armor-training\", by = [\"overhand-chop\", \"second\"] },\n]\n"
            ),
            "{text}"
        );
    }

    #[test]
    fn features_belong_to_archetypes_class_options_and_base_classes() {
        let features = vec![cast_iron_schema::FeatureFact {
            anchor: "a".into(),
            level: None,
        }];
        let mut option = archetype_entry(Default::default());
        option.kind = EntryKind::ClassOption;
        option.fields = TypedFields::ClassOption(cast_iron_schema::ClassOptionFields {
            group: "g".into(),
            features: features.clone(),
            ..Default::default()
        });
        round_trip_with(&option, &format(4));
        let mut class = archetype_entry(Default::default());
        class.kind = EntryKind::Class;
        class.fields = TypedFields::Class(cast_iron_schema::ClassFields {
            features,
            ..Default::default()
        });
        let text = round_trip_with(&class, &format(4));
        assert!(
            text.contains("features = [\n  { anchor = \"a\" },\n]\n"),
            "{text}"
        );
    }

    #[test]
    fn an_older_format_refuses_features_and_by() {
        let body = |fields: &str| {
            format!(
                "+++\nid = \"ref/archetype/scout\"\nkind = \"archetype\"\ntitle = \"Scout\"\nsource_ids = [\"core-rulebook\"]\n\n[fields]\nkind = \"archetype\"\n{fields}+++\n"
            )
        };
        let path = Path::new("entries/archetype/scout.md");
        let features = "features = [{ anchor = \"a\", level = 1 }]\n";
        let error = read_entry(path, &body(features), &format(3)).unwrap_err();
        assert!(
            error.message.contains("unexpected field `features`")
                && error.message.contains("needs corpus format 4"),
            "{error}"
        );
        assert!(read_entry(path, &body(features), &format(4)).is_ok());
        let by = "trades = [{ replaces = \"A\", by = [\"a\"] }]\n";
        let error = read_entry(path, &body(by), &format(3)).unwrap_err();
        assert!(
            error
                .message
                .contains("`by` in a trade needs corpus format 4"),
            "{error}"
        );
        assert!(read_entry(path, &body(by), &format(4)).is_ok());
        let error = read_entry(
            path,
            &body("trades = [{ replaces = \"A\", by = [\" \"] }]\n"),
            &format(4),
        )
        .unwrap_err();
        assert!(error.message.contains("non-blank strings"), "{error}");
        let error = read_entry(
            path,
            &body("features = [{ anchor = \"a\", level = 1, extra = 1 }]\n"),
            &format(4),
        )
        .unwrap_err();
        assert!(error.message.contains("unexpected key `extra`"), "{error}");
        // `by` is a list, even for one feature, and names each feature once.
        for (by, fragment) in [
            ("\"a\"", "must be an array"),
            ("[]", "is empty"),
            ("[\"a\", \"a\"]", "names `a` twice"),
        ] {
            let error = read_entry(
                path,
                &body(&format!("trades = [{{ replaces = \"A\", by = {by} }}]\n")),
                &format(4),
            )
            .unwrap_err();
            assert!(error.message.contains(fragment), "{by}: {error}");
        }
    }

    #[test]
    fn each_format_refuses_the_keys_of_the_other() {
        let body = |fields: &str| {
            format!(
                "+++\nid = \"ref/archetype/scout\"\nkind = \"archetype\"\ntitle = \"Scout\"\nsource_ids = [\"core-rulebook\"]\n\n[fields]\nkind = \"archetype\"\n{fields}+++\n"
            )
        };
        let path = Path::new("entries/archetype/scout.md");
        let error = read_entry(path, &body("trades = []\n"), &format(1)).unwrap_err();
        assert!(
            error.message.contains("unexpected field `trades`")
                && error.message.contains("format 1"),
            "{error}"
        );
        let error = read_entry(path, &body("replaces = [\"Bravery\"]\n"), &format(2)).unwrap_err();
        assert!(
            error.message.contains("unexpected field `replaces`")
                && error.message.contains("format 2"),
            "{error}"
        );
    }

    #[test]
    fn a_malformed_format_2_trade_names_the_problem() {
        let body = |trades: &str| {
            format!(
                "+++\nid = \"ref/archetype/scout\"\nkind = \"archetype\"\ntitle = \"Scout\"\nsource_ids = [\"core-rulebook\"]\n\n[fields]\nkind = \"archetype\"\ntrades = [\n  {trades},\n]\n+++\n"
            )
        };
        let path = Path::new("entries/archetype/scout.md");
        for (row, fragment) in [
            (
                "{ feature = \"a\" }",
                "exactly one of `replaces` and `alters`",
            ),
            (
                "{ replaces = \"A\", alters = \"B\" }",
                "exactly one of `replaces` and `alters`",
            ),
            ("{ replaces = \"A\", levels = [3] }", "no `feature`"),
            ("{ replaces = \"A\", power = \"P\" }", "no `feature`"),
            (
                "{ replaces = \"A\", feature = \"a\", levels = [0] }",
                "whole numbers from 1 to 255",
            ),
            (
                "{ replaces = \"A\", feature = \"a\", class = \"Not An Id\" }",
                "invalid entry id",
            ),
            (
                "{ replaces = \"A\", note = \"x\" }",
                "unexpected key `note`",
            ),
        ] {
            let error = read_entry(path, &body(row), &format(2)).unwrap_err();
            assert!(error.message.contains(fragment), "{row}: {error}");
        }
    }

    #[test]
    fn every_block_and_inline_form_round_trips_through_a_full_entry() {
        for body in [
            vec![Block::Paragraph {
                style: Default::default(),
                content: vec![
                    Inline::text("a * b _ c ^ d ~ e [f] (g) | h {i} <j> > k \\ l"),
                    Inline::Em {
                        c: vec![
                            Inline::text("outer"),
                            Inline::Em {
                                c: vec![Inline::text("inner")],
                            },
                        ],
                    },
                    Inline::Strong {
                        c: vec![Inline::text("strong")],
                    },
                    Inline::Sup {
                        c: vec![Inline::text("1")],
                    },
                    Inline::Sub {
                        c: vec![Inline::text("2")],
                    },
                    Inline::Break,
                    Inline::Link {
                        target: EntryId::parse("ref/spell/light").unwrap(),
                        anchor: Some("effects".into()),
                        c: vec![Inline::text("light")],
                    },
                ],
            }],
            vec![Block::Heading {
                level: 2,
                anchor: Some("anchor".into()),
                content: vec![Inline::text("heading")],
            }],
            vec![Block::List {
                ordered: true,
                items: vec![vec![Block::Paragraph {
                    style: ParagraphStyle::Indented,
                    content: vec![Inline::text("item")],
                }]],
            }],
            vec![Block::Quote {
                content: vec![Block::Paragraph {
                    style: ParagraphStyle::StatLine,
                    content: vec![Inline::text("quote")],
                }],
            }],
            vec![Block::StatBlock {
                title: None,
                rows: vec![StatRow {
                    label: "a:b".into(),
                    value: vec![Inline::text("c")],
                }],
            }],
            vec![Block::EntryLink {
                target: EntryId::parse("ref/spell/light").unwrap(),
                title: "Light".into(),
            }],
        ] {
            let mut entry = entry();
            entry.body = body;
            round_trip_entry(entry);
        }
    }

    #[test]
    fn a_front_matter_parse_error_names_a_line() {
        let entry = entry();
        let text = write_entry(&entry, &Config::default()).replace("school = ", "school = [\n");
        let error = read_entry(&entry_path(&entry.id), &text, &Config::default()).unwrap_err();
        assert!(error.line >= 2, "{error}");
    }

    #[test]
    fn unknown_kind_and_bad_id_are_rejected() {
        let entry = entry();
        let text =
            write_entry(&entry, &Config::default()).replace("kind = \"spell\"", "kind = \"nope\"");
        assert!(read_entry(&entry_path(&entry.id), &text, &Config::default()).is_err());
        let text = write_entry(&entry, &Config::default())
            .replace("id = \"ref/spell/fog-cloud\"", "id = \"Bad Id\"");
        assert!(read_entry(&entry_path(&entry.id), &text, &Config::default()).is_err());
    }

    #[test]
    fn a_body_error_names_a_line() {
        let entry = entry();
        let text =
            write_entry(&entry, &Config::default()).replace("## Effects {#effects}", "## Effects");
        assert!(read_entry(&entry_path(&entry.id), &text, &Config::default()).is_ok());
        let text = write_entry(&entry, &Config::default())
            .replace("## Effects {#effects}", "## Effects {#bad anchor}");
        let error = read_entry(&entry_path(&entry.id), &text, &Config::default()).unwrap_err();
        assert!(error.message.contains("invalid heading anchor"), "{error}");
        let text =
            write_entry(&entry, &Config::default()).replace("A pipe \\| and a star \\*.", "*open");
        let error = read_entry(&entry_path(&entry.id), &text, &Config::default()).unwrap_err();
        assert!(error.line >= 1, "{error}");
    }

    fn round_trip_with(entry: &RuleEntry, config: &Config) -> String {
        let text = write_entry(entry, config);
        let mut expected = entry.clone();
        expected.links = derived_links(&expected.body);
        assert_eq!(
            read_entry(&entry_path(&entry.id), &text, config).unwrap(),
            expected,
            "{text}"
        );
        text
    }

    #[test]
    fn default_licence_refs_are_not_written_and_a_difference_is() {
        let config = Config::default();
        let mut entry = entry();
        entry.license_refs = config.license_refs.clone();
        let text = round_trip_with(&entry, &config);
        assert!(!text.contains("license_refs"), "{text}");

        entry.license_refs = vec!["ogl-1.0a".into()];
        let text = round_trip_with(&entry, &config);
        assert!(text.contains("license_refs = [\"ogl-1.0a\"]"), "{text}");

        entry.license_refs = vec![];
        let text = round_trip_with(&entry, &config);
        assert!(text.contains("license_refs = []"), "{text}");
    }

    #[test]
    fn the_default_comes_from_the_corpus_config() {
        let config = Config {
            format: 2,
            license_refs: vec!["other".into()],
        };
        let mut entry = entry();
        entry.license_refs = vec!["other".into()];
        let text = round_trip_with(&entry, &config);
        assert!(!text.contains("license_refs"), "{text}");
        // Read with the standard defaults, the same file means something else.
        let read = read_entry(&entry_path(&entry.id), &text, &Config::default()).unwrap();
        assert_eq!(read.license_refs, Config::default().license_refs);
    }

    fn feat_with_prerequisites(relations: Vec<Relation>) -> RuleEntry {
        let mut entry = entry();
        entry.id = EntryId::parse("ref/feat/power-attack").unwrap();
        entry.kind = EntryKind::Feat;
        entry.fields = TypedFields::Feat(FeatFields {
            prerequisite_feats: vec![
                EntryId::parse("ref/feat/a").unwrap(),
                EntryId::parse("ref/feat/b").unwrap(),
            ],
            ..Default::default()
        });
        entry.relations = relations;
        entry
    }

    fn prerequisite(target: &str, label: Option<&str>) -> Relation {
        Relation {
            kind: RelationKind::Prerequisite,
            target: EntryId::parse(target).unwrap(),
            label: label.map(|slug| RelationLabel::from_slug(slug).expect("a known label")),
        }
    }

    #[test]
    fn prerequisite_relations_are_derived_from_prerequisite_feats() {
        let entry = feat_with_prerequisites(vec![
            prerequisite("ref/feat/a", None),
            prerequisite("ref/feat/b", None),
        ]);
        let text = round_trip_with(&entry, &Config::default());
        assert!(!text.contains("relations"), "{text}");
        assert!(!text.contains("prerequisite\""), "{text}");
    }

    #[test]
    fn a_relation_with_an_unknown_label_does_not_read() {
        let config = Config::default();
        let text = write_entry(&entry(), &config);
        assert!(text.contains("label = \"or\""), "{text}");
        let path = entry_path(&entry().id);
        assert!(read_entry(&path, &text, &config).is_ok());
        for bad in ["bogus", "Or", ""] {
            let changed = text.replace("label = \"or\"", &format!("label = \"{bad}\""));
            assert!(
                read_entry(&path, &changed, &config).is_err(),
                "label `{bad}` must not read"
            );
        }
    }

    #[test]
    fn a_labelled_prerequisite_is_the_only_one_stored() {
        let entry = feat_with_prerequisites(vec![
            prerequisite("ref/feat/a", None),
            prerequisite("ref/feat/b", Some("or")),
        ]);
        let text = round_trip_with(&entry, &Config::default());
        assert!(text.contains("kind = \"prerequisite\", target = \"ref/feat/b\", label = \"or\""));
        assert!(!text.contains("target = \"ref/feat/a\""), "{text}");
    }

    #[test]
    fn other_relation_kinds_and_stray_prerequisites_stay_stored() {
        let mut feat = feat_with_prerequisites(vec![
            prerequisite("ref/feat/a", None),
            prerequisite("ref/feat/b", None),
            prerequisite("ref/feat/not-listed", None),
        ]);
        feat.relations.push(Relation {
            kind: RelationKind::Archetype,
            target: EntryId::parse("ref/class/fighter").unwrap(),
            label: None,
        });
        feat.relations.push(Relation {
            kind: RelationKind::Addon,
            target: EntryId::parse("ref/feat/power-attack").unwrap(),
            label: Some(RelationLabel::Mythic),
        });
        let text = round_trip_with(&feat, &Config::default());
        assert!(text.contains("ref/feat/not-listed"), "{text}");
        assert!(text.contains("ref/class/fighter"), "{text}");
        assert!(
            text.contains(
                "kind = \"addon\", target = \"ref/feat/power-attack\", label = \"mythic\""
            ),
            "{text}"
        );
        // A non-feat has no list to derive from.
        let mut other = self::entry();
        other.relations = vec![prerequisite("ref/feat/a", None)];
        let text = round_trip_with(&other, &Config::default());
        assert!(text.contains("ref/feat/a"), "{text}");
    }

    #[test]
    fn sources_are_written_as_repeated_tables_before_fields() {
        let mut entry = entry();
        entry.sources = vec![
            Citation {
                publication: "core-rulebook".into(),
                page: Some("221".into()),
            },
            Citation {
                publication: "ultimate-combat".into(),
                page: None,
            },
        ];
        let text = round_trip_with(&entry, &Config::default());
        assert!(
            text.contains(
                "[[sources]]\npublication = \"core-rulebook\"\npage = \"221\"\n\
                 [[sources]]\npublication = \"ultimate-combat\"\n\n[fields]"
            ),
            "{text}"
        );
    }

    #[test]
    fn an_entry_without_sources_writes_no_sources_table() {
        let mut entry = entry();
        entry.sources.clear();
        let text = round_trip_with(&entry, &Config::default());
        assert!(!text.contains("[[sources]]"), "{text}");
    }

    #[test]
    fn expanded_in_rows_round_trip_in_key_order_after_sources() {
        let mut entry = entry();
        entry.expanded_in = vec![
            Expansion {
                publication: "monster-summoners-handbook".into(),
                page: Some("18".into()),
                via: Some(EntryId::parse("ref/spell/summon-monster-i").unwrap()),
            },
            Expansion {
                publication: "ultimate-magic".into(),
                page: None,
                via: None,
            },
        ];
        let text = round_trip_with(&entry, &Config::default());
        assert!(
            text.contains(
                "[[expanded_in]]\npublication = \"monster-summoners-handbook\"\npage = \"18\"\n\
                 via = \"ref/spell/summon-monster-i\"\n\
                 [[expanded_in]]\npublication = \"ultimate-magic\"\n\n[fields]"
            ),
            "{text}"
        );
        assert!(
            text.find("[[sources]]").unwrap() < text.find("[[expanded_in]]").unwrap(),
            "{text}"
        );
    }

    #[test]
    fn an_entry_without_expansions_writes_no_expanded_in_table() {
        let text = round_trip_with(&entry(), &Config::default());
        assert!(!text.contains("expanded_in"), "{text}");
    }

    #[test]
    fn an_expanded_in_row_with_an_unknown_key_or_a_bad_via_is_refused() {
        let entry = entry();
        let text = write_entry(&entry, &Config::default());
        let path = entry_path(&entry.id);
        let unknown = text.replace(
            "\n[fields]",
            "[[expanded_in]]\npublication = \"x\"\nrole = \"y\"\n\n[fields]",
        );
        assert!(read_entry(&path, &unknown, &Config::default()).is_err());
        let bad = text.replace(
            "\n[fields]",
            "[[expanded_in]]\npublication = \"x\"\nvia = \"not an id\"\n\n[fields]",
        );
        assert!(read_entry(&path, &bad, &Config::default()).is_err());
    }

    #[test]
    fn provenance_is_optional() {
        let mut entry = entry();
        entry.provenance.clear();
        let text = round_trip_with(&entry, &Config::default());
        assert!(!text.contains("provenance"), "{text}");
    }

    #[test]
    fn aon_is_optional_and_round_trips() {
        let mut entry = entry();
        let text = round_trip_with(&entry, &Config::default());
        assert!(!text.contains("aon"), "{text}");

        entry.aon = Some("SpellDisplay.aspx?ItemName=Fog%20Cloud".into());
        let text = round_trip_with(&entry, &Config::default());
        assert!(
            text.contains("aon = \"SpellDisplay.aspx?ItemName=Fog%20Cloud\""),
            "{text}"
        );
        // The key sits with the identity fields, before the source list.
        let aon = text.find("aon = ").unwrap();
        let sources = text.find("[[sources]]").unwrap();
        assert!(aon < sources, "{text}");
    }
    #[test]
    fn a_weapon_kind_is_one_of_a_closed_list() {
        let read = |value: &str| {
            let text = format!(
                "+++\nid = \"ref/eq-weapon/a\"\nkind = \"item\"\ntitle = \"A\"\n\n[fields]\nkind = \"item\"\nweapon_kind = {value}\n+++\n"
            );
            read_entry(
                Path::new("entries/eq-weapon/a.md"),
                &text,
                &Config::default(),
            )
        };
        for kind in WeaponKind::ALL {
            let entry = read(&format!("\"{}\"", kind.slug())).unwrap();
            let TypedFields::Item(fields) = &entry.fields else {
                panic!("item fields");
            };
            assert_eq!(fields.weapon_kind, Some(kind));
            // The slug is the spelling of the library too.
            assert_eq!(
                toml::Value::try_from(kind).unwrap().as_str(),
                Some(kind.slug())
            );
        }
        let error = read("\"javelin\"").unwrap_err().to_string();
        assert!(error.contains("thrown, sling, composite-bow"), "{error}");
        assert!(read("3").is_err());
    }
}
