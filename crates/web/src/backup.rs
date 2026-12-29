//! One backup file for what a reader made: stars, book choices, settings and the saved work of the
//! tools. `docs/backup-format.md` describes the file, and
//! docs/decisions/2026-12-25-one-backup-file-for-a-readers-data.md says what goes in and why.
//!
//! This module knows no browser. It writes the text of a file, checks one, and works out what a
//! restore changes from the records as they are ([`Device`]), so each step is a native test.
//! `store::restore` runs [`plan`] inside the transaction that writes.

use crate::book_source::merged_book_source;
use crate::density::Density;
use crate::fmt::pluralize;
use crate::picks::Picks;
use crate::store::{self, BookmarkKey, TOOL_PREFIX};
use crate::theme::Theme;
use crate::{attack_routine, encounter, fractional_bonuses, spellcasting};
use cast_iron_schema::{EntryId, EntryKind};
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use std::collections::{BTreeMap, BTreeSet};

/// A change that an older app would read wrongly needs a new number. A new tool, a new setting and a
/// new part of the file need none: an app that does not know them keeps the first and names the others.
pub const FORMAT: u32 = 1;
/// The first name in the file. Its value is [`FORMAT`].
const MARK: &str = "cast_iron_backup";

/// Far above a file with every entry starred and two full worksheets. The page asks for the size
/// before it reads a file.
pub const MAX_BYTES: usize = 32 * 1024 * 1024;

/// The records of this device that a backup can hold.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Device {
    /// Each star, as JSON.
    pub stars: Vec<String>,
    /// The `meta` records that [`is_in`] accepts, as JSON.
    pub meta: BTreeMap<String, String>,
}

/// What the installed library says about books and entries.
pub struct Here<'a> {
    pub books: Vec<&'a str>,
    /// The id that an old one has now. An id that the library does not know stays as it is.
    pub canonical: &'a dyn Fn(&EntryId) -> EntryId,
    pub kind: &'a dyn Fn(&EntryId) -> Option<EntryKind>,
}

// ---- what goes in ---------------------------------------------------------------------------

/// A choice in Settings.
struct Setting {
    key: &'static str,
    label: &'static str,
    /// The words for a value and its JSON, or `None` for one that this version does not know.
    read: fn(&str) -> Option<(&'static str, String)>,
    /// What a device without a choice does.
    default: &'static str,
}

const SETTINGS: [Setting; 3] = [
    Setting {
        key: store::KEY_THEME,
        label: "Theme",
        read: |json| {
            let theme = Theme::from_slug(&parse::<String>(json)?)?;
            Some((theme.label(), to_json(&theme.slug())))
        },
        default: "\"system\"",
    },
    Setting {
        key: store::KEY_SPELL_DENSITY,
        label: "Spell rows",
        read: |json| {
            let density = Density::from_slug(&parse::<String>(json)?)?;
            Some((density.label(), to_json(&density.slug())))
        },
        default: "\"wide\"",
    },
    Setting {
        key: store::KEY_AUTO_UPDATE_CHECK,
        label: "Automatic update check",
        read: |json| {
            let on = parse::<bool>(json)?;
            Some((if on { "On" } else { "Off" }, to_json(&on)))
        },
        default: "true",
    },
];

/// A tool with saved work. Each keeps one text, which goes into the file as it is.
struct Tool {
    /// The name in the file, for good.
    name: &'static str,
    key: &'static str,
    label: &'static str,
    /// Reads a record as the tool itself does. A record that it refuses is `None`.
    read: fn(&str) -> Option<Held>,
}

/// What a record holds.
struct Held {
    /// `3 weapons`. Nothing for a record without work.
    summary: Option<String>,
    /// Two records with the same work have the same text here.
    work: String,
}

/// The names of the first three differ from their keys. A later tool has [`TOOL_PREFIX`] and its name
/// as its key, so that an app from before it keeps the record where the tool finds it.
const TOOLS: [Tool; 5] = [
    Tool {
        name: "attack_routine",
        key: store::KEY_ATTACK_ROUTINE,
        label: "Attack routine",
        read: |raw| {
            let saved = attack_routine::saved::SavedCharacters::parse(raw).ok()?;
            Some(Held {
                summary: saved.summary(),
                work: saved.work(),
            })
        },
    },
    Tool {
        name: "spellcasting",
        key: store::KEY_SPELLCASTING,
        label: "Spellcasting",
        read: |raw| {
            let saved = spellcasting::Saved::parse(Some(raw)).ok()?;
            Some(Held {
                summary: saved.summary(),
                work: to_json(&saved),
            })
        },
    },
    Tool {
        name: "fractional_bonuses",
        key: store::KEY_FRACTIONAL_BONUSES,
        label: "Fractional bonuses",
        read: |raw| {
            let saved = fractional_bonuses::saved::Classes::parse(raw).ok()?;
            Some(Held {
                summary: saved.summary(),
                work: saved.text(),
            })
        },
    },
    Tool {
        name: "encounter_builder",
        key: store::KEY_ENCOUNTER_BUILDER,
        label: "Encounter",
        read: |raw| {
            let saved = encounter::saved::Encounters::parse(raw).ok()?;
            Some(Held {
                summary: saved.summary(),
                work: saved.text(),
            })
        },
    },
    Tool {
        name: "racial_traits",
        key: store::KEY_RACIAL_TRAITS,
        label: "Alternate racial traits",
        read: |raw| {
            let saved = Picks::parse(raw).ok()?;
            Some(Held {
                summary: (!saved.is_empty()).then(|| pluralize(saved.len(), "race", "races")),
                work: saved.text(),
            })
        },
    },
];

/// A tool without work, for a tool that had no record before the restore that is taken back. A tool
/// that is open in a tab takes it over, while a record that has gone would leave the tool as it is.
fn empty_record(key: &str) -> Option<String> {
    let record = match key {
        store::KEY_ATTACK_ROUTINE => attack_routine::Roster::default().record(),
        store::KEY_SPELLCASTING => to_json(&spellcasting::Saved::default()),
        store::KEY_FRACTIONAL_BONUSES => fractional_bonuses::saved::Classes::default().text(),
        store::KEY_ENCOUNTER_BUILDER => encounter::saved::Encounters::default().text(),
        store::KEY_RACIAL_TRAITS => Picks::default().text(),
        _ => return None,
    };
    Some(to_json(&record))
}

/// Whether a backup holds this `meta` record.
pub fn is_in(key: &str) -> bool {
    key == store::KEY_DISABLED_BOOKS
        || key == store::KEY_KNOWN_THIRD_PARTY
        || key.starts_with(TOOL_PREFIX)
        || SETTINGS.iter().any(|setting| setting.key == key)
        || TOOLS.iter().any(|tool| tool.key == key)
}

// ---- the file -------------------------------------------------------------------------------

/// A star in the file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Star {
    id: BookmarkKey,
    title: String,
    /// Not an `EntryKind`: an older app keeps the star of a kind that came after it.
    kind: String,
    /// Milliseconds since the Unix epoch.
    added: f64,
}

/// A star as the store holds it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Row {
    entry_id: BookmarkKey,
    title_snapshot: String,
    kind: String,
    added_at: f64,
}

/// The books by their state. A book in neither list is one that the library of the file did not have.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Books {
    on: Vec<String>,
    off: Vec<String>,
}

fn parse<'a, T: Deserialize<'a>>(json: &'a str) -> Option<T> {
    serde_json::from_slice(json.as_bytes()).ok()
}

fn to_json<T: Serialize + ?Sized>(value: &T) -> String {
    serde_json::to_string(value).unwrap_or_default()
}

/// A name that a tool can have.
fn is_tool_name(name: &str) -> bool {
    (1..=40).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// The name of the file for a day such as `2026-12-25`.
pub fn file_name(date: &str) -> String {
    format!("cast-iron-backup-{date}.json")
}

fn set_of(device: &Device, key: &str) -> BTreeSet<String> {
    (device.meta.get(key).and_then(|json| parse(json))).unwrap_or_default()
}

/// The text of a backup file. One line holds one star, one tool or one setting, so a person can read
/// the file and take a part out of it.
pub fn write(device: &Device, here: &Here<'_>, app: &str, date: &str) -> String {
    let settings = SETTINGS.iter().filter_map(|setting| {
        let value = device.meta.get(setting.key)?;
        Some(format!("{}: {value}", to_json(setting.key)))
    });
    let off = set_of(device, store::KEY_DISABLED_BOOKS);
    let books = Books {
        on: (here.books.iter())
            .filter(|id| !off.contains(**id))
            .map(|id| id.to_string())
            .collect(),
        off: off.into_iter().collect(),
    };
    let tools = device.meta.iter().filter_map(|(key, value)| {
        let known = TOOLS.iter().find(|tool| tool.key == key);
        let name = match known {
            Some(tool) => tool.name,
            None => key
                .strip_prefix(TOOL_PREFIX)
                .filter(|name| is_tool_name(name))?,
        };
        let record: String = parse(value)?;
        // A damaged record is no JSON. It goes in as a text, so that nothing is lost.
        let is_json = record.starts_with('{') && parse::<Box<RawValue>>(&record).is_some();
        let record = if is_json { record } else { to_json(&record) };
        Some(format!("{}: {record}", to_json(name)))
    });
    // A separate part lets older readers still restore every whole-entry star.
    let mut stars = Vec::new();
    let mut headings = Vec::new();
    for row in device.stars.iter().filter_map(|row| parse::<Row>(row)) {
        let list = if row.entry_id.anchor.is_some() {
            &mut headings
        } else {
            &mut stars
        };
        list.push(to_json(&Star {
            id: row.entry_id,
            title: row.title_snapshot,
            kind: row.kind,
            added: row.added_at,
        }));
    }
    let headings = if headings.is_empty() {
        String::new()
    } else {
        format!(",\n  \"heading_stars\": {}", block('[', headings, ']'))
    };
    format!(
        "{{\n  \"{MARK}\": {FORMAT},\n  \"app\": {},\n  \"date\": {},\n  \"settings\": {},\n  \"books\": {},\n  \"tools\": {},\n  \"stars\": {}{headings}\n}}\n",
        to_json(app),
        to_json(date),
        block('{', settings.collect(), '}'),
        to_json(&books),
        block('{', tools.collect(), '}'),
        block('[', stars, ']'),
    )
}

fn block(open: char, lines: Vec<String>, close: char) -> String {
    if lines.is_empty() {
        return format!("{open}{close}");
    }
    format!("{open}\n    {}\n  {close}", lines.join(",\n    "))
}

/// Why a file is not restored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Empty,
    TooLarge,
    /// Another file, such as a picture or the settings of another app.
    NotABackup,
    /// A backup that was cut or changed.
    Damaged,
    /// A backup of a later format.
    Newer,
}

impl Refusal {
    pub fn message(self) -> &'static str {
        match self {
            Refusal::Empty => "This file is empty. Nothing was changed.",
            Refusal::TooLarge => "This file is too large for a backup. Nothing was changed.",
            Refusal::NotABackup => "This file is not a Cast Iron backup. Nothing was changed.",
            Refusal::Damaged => "This backup is damaged. Nothing was changed.",
            Refusal::Newer => {
                "This backup is from a newer version of Cast Iron. Update the app, then restore it. Nothing was changed."
            }
        }
    }
}

type Parts = BTreeMap<String, Box<RawValue>>;

/// A file that was read and checked as a whole.
#[derive(Debug, Clone, Default)]
pub struct Backup {
    /// The day it was saved, as the file says it.
    pub date: String,
    stars: Vec<Star>,
    books: Books,
    settings: BTreeMap<String, String>,
    /// The records of the tools, by the name in the file.
    tools: BTreeMap<String, String>,
    /// Parts of the file that a newer app added.
    unknown: Vec<String>,
}

/// Reads a file. An error in any part refuses all of it. What is only unknown to this version is no
/// error.
pub fn read(text: &str) -> Result<Backup, Refusal> {
    if text.len() > MAX_BYTES {
        return Err(Refusal::TooLarge);
    }
    let text = text.trim_start_matches('\u{feff}').trim();
    if text.is_empty() {
        return Err(Refusal::Empty);
    }
    let Some(mut parts) = parse::<Parts>(text) else {
        // A cut file still starts with the name of the format.
        let cut = text.contains(&format!("\"{MARK}\""));
        return Err(match cut {
            true => Refusal::Damaged,
            false => Refusal::NotABackup,
        });
    };
    let format = parts.remove(MARK).ok_or(Refusal::NotABackup)?;
    match parse::<u32>(format.get()) {
        Some(FORMAT) => {}
        Some(newer) if newer > FORMAT => return Err(Refusal::Newer),
        _ => return Err(Refusal::Damaged),
    }
    parts.remove("app");
    let mut backup = Backup {
        date: part(&mut parts, "date")?,
        stars: part(&mut parts, "stars")?,
        books: part(&mut parts, "books")?,
        ..Backup::default()
    };
    // Check the raw ids first. Two distinct historical books can legitimately
    // have different choices even when the current library merges their sources.
    let enabled: BTreeSet<_> = cast_iron_sort::set_of(backup.books.on.iter());
    if backup.books.off.iter().any(|id| enabled.contains(id)) {
        return Err(Refusal::Damaged);
    }
    let headings: Vec<Star> = part(&mut parts, "heading_stars")?;
    if backup.stars.iter().any(|star| star.id.anchor.is_some())
        || headings.iter().any(|star| star.id.anchor.is_none())
    {
        return Err(Refusal::Damaged);
    }
    backup.stars.extend(headings);
    for (name, value) in part::<Parts>(&mut parts, "settings")? {
        backup.settings.insert(name, value.get().into());
    }
    for (name, record) in part::<Parts>(&mut parts, "tools")? {
        if !is_tool_name(&name) {
            return Err(Refusal::Damaged);
        }
        // A record that was no JSON when it was saved.
        let record = parse::<String>(record.get()).unwrap_or_else(|| record.get().into());
        backup.tools.insert(name, record);
    }
    backup.unknown.extend(parts.into_keys());
    Ok(backup)
}

/// Takes one part of the file. A file without it holds nothing of the kind.
fn part<T: Default + for<'a> Deserialize<'a>>(parts: &mut Parts, name: &str) -> Result<T, Refusal> {
    match parts.remove(name) {
        None => Ok(T::default()),
        Some(value) => parse(value.get()).ok_or(Refusal::Damaged),
    }
}

// ---- what a restore changes -----------------------------------------------------------------

/// One row of the list that the reader confirms.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub label: String,
    pub text: String,
}

/// Records that are written, and taken back, together.
#[derive(Debug, Clone, PartialEq)]
pub struct Write {
    /// What the reader calls them.
    pub label: String,
    pub values: Vec<RecordChange>,
}

/// Remember exactly what the reader agreed to replace, even if its count stays the same.
#[derive(Debug, Clone, PartialEq)]
pub struct RecordChange {
    pub key: String,
    pub before: Option<String>,
    pub after: String,
}

/// What a restore does.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Plan {
    /// What changes. Nothing is written without a line that says so.
    pub lines: Vec<Line>,
    /// What this version of the app cannot read, and leaves out.
    pub left_out: Vec<String>,
    /// The new stars, by id, as JSON.
    pub stars: Vec<(String, String)>,
    pub writes: Vec<Write>,
}

impl Plan {
    fn write(
        &mut self,
        device: &Device,
        label: String,
        text: String,
        values: Vec<(String, String)>,
    ) {
        self.lines.push(Line {
            label: label.clone(),
            text,
        });
        let values = values
            .into_iter()
            .map(|(key, after)| RecordChange {
                before: device.meta.get(&key).cloned(),
                key,
                after,
            })
            .collect();
        self.writes.push(Write { label, values });
    }

    pub fn into_undo(mut self) -> Undo {
        // A missing setting or tool must be restored to its default so other
        // open pages pick up the undo. Compare the actual record until commit.
        for change in self.writes.iter_mut().flat_map(|write| &mut write.values) {
            if change.before.is_none() {
                change.before = default_of(&change.key);
            }
        }
        Undo {
            stars: self.stars,
            writes: self.writes,
        }
    }
}

/// Works out what the file changes on this device. Stars are added to those that are here. A book, a
/// setting and a tool take the state of the file, and a tool with nothing in the file stays. After a
/// restore the same file changes nothing.
pub fn plan(backup: &Backup, device: &Device, here: &Here<'_>) -> Plan {
    let mut plan = Plan::default();
    plan_stars(&mut plan, backup, device, here);
    plan_books(&mut plan, &backup.books, device, here);
    plan_tools(&mut plan, backup, device);
    for (name, value) in &backup.settings {
        let Some(setting) = SETTINGS.iter().find(|setting| setting.key == name) else {
            plan.left_out.push(words(name));
            continue;
        };
        let Some((shown, value)) = (setting.read)(value) else {
            plan.left_out.push(setting.label.into());
            continue;
        };
        let now = device.meta.get(setting.key).map(String::as_str);
        let now = (setting.read)(now.unwrap_or(setting.default));
        if now.is_none_or(|(now, _)| now != shown) {
            let values = vec![(name.clone(), value)];
            plan.write(device, setting.label.into(), shown.into(), values);
        }
    }
    let unknown = backup.unknown.iter().map(|name| words(name));
    plan.left_out.extend(unknown);
    plan
}

fn plan_stars(plan: &mut Plan, backup: &Backup, device: &Device, here: &Here<'_>) {
    let rows = device.stars.iter().filter_map(|row| parse::<Row>(row));
    let canonical = |key: &BookmarkKey| key.with_id((here.canonical)(&key.id));
    let mut starred: BTreeSet<BookmarkKey> =
        cast_iron_sort::set_of(rows.map(|row| canonical(&row.entry_id)));
    for star in &backup.stars {
        let id = canonical(&star.id);
        if !starred.insert(id.clone()) {
            continue;
        }
        let kind = (here.kind)(&id.id).map(|kind| kind.slug().to_string());
        let row = Row {
            entry_id: id,
            title_snapshot: star.title.clone(),
            kind: kind.unwrap_or_else(|| star.kind.clone()),
            added_at: star.added,
        };
        (plan.stars).push((row.entry_id.clone().into(), to_json(&row)));
    }
    if !plan.stars.is_empty() {
        plan.lines.push(Line {
            label: "Stars".into(),
            text: format!("{} new", crate::fmt::count(plan.stars.len())),
        });
    }
}

fn plan_books(plan: &mut Plan, books: &Books, device: &Device, here: &Here<'_>) {
    let mut wanted = BTreeMap::new();
    let all = (books.on.iter().map(|id| (id, true))).chain(books.off.iter().map(|id| (id, false)));
    // The state of a merged tree is that of the book that holds it now, whatever the file says of the
    // second tree.
    let merged = |id: &str| match here.books.contains(&id) {
        true => id.to_string(),
        false => merged_book_source(id).to_string(),
    };
    for (id, on) in all.clone() {
        wanted.insert(id.clone(), on);
    }
    for (id, on) in all {
        let now = merged(id);
        if now != *id {
            wanted.remove(id);
            wanted.insert(now, on);
        }
    }

    let mut off = set_of(device, store::KEY_DISABLED_BOOKS);
    // A third-party book that comes with a later library starts off, unless the profile knows it. So
    // the profile gets to know a book that is on in the file and that this library lacks.
    let known_now = set_of(device, store::KEY_KNOWN_THIRD_PARTY);
    let mut known = known_now.clone();
    let (mut turned_on, mut turned_off, mut later) = (0, 0, 0);
    for (id, on) in wanted {
        let is_here = here.books.contains(&id.as_str());
        let changed = match on {
            true => off.remove(&id),
            false => off.insert(id.clone()),
        };
        let learned = !is_here && on && known.insert(id);
        match (is_here, on) {
            (true, true) => turned_on += usize::from(changed),
            (true, false) => turned_off += usize::from(changed),
            (false, _) => later += usize::from(changed || learned),
        }
    }
    let count = |books: usize| crate::fmt::count(books);
    let text = [
        (turned_on > 0).then(|| format!("turns on {}", count(turned_on))),
        (turned_off > 0).then(|| format!("turns off {}", count(turned_off))),
        (later > 0).then(|| format!("{} not in this library", count(later))),
    ];
    let text: Vec<String> = text.into_iter().flatten().collect();
    if text.is_empty() {
        return;
    }
    let mut values = vec![(store::KEY_DISABLED_BOOKS.into(), to_json(&off))];
    if known != known_now {
        values.push((store::KEY_KNOWN_THIRD_PARTY.into(), to_json(&known)));
    }
    plan.write(
        device,
        "Books".into(),
        upper_first(&text.join(", ")),
        values,
    );
}

fn plan_tools(plan: &mut Plan, backup: &Backup, device: &Device) {
    let now = |key: &str| {
        let value = device.meta.get(key)?;
        // A record that is no text is not one that a tool wrote. It counts as unreadable.
        Some(parse::<String>(value).unwrap_or_default())
    };
    // In the order of the Tools page, which is not that of the file.
    for tool in &TOOLS {
        let Some(raw) = backup.tools.get(tool.name) else {
            continue;
        };
        let Some(held) = (tool.read)(raw) else {
            // The rule of the tools: an app does not take a record that it would write back without
            // a field.
            plan.left_out.push(tool.label.into());
            continue;
        };
        let Some(mut text) = held.summary else {
            continue;
        };
        if let Some(now) = now(tool.key) {
            match (tool.read)(&now) {
                Some(now) if now.work == held.work => continue,
                Some(Held {
                    summary: Some(now), ..
                }) => text.push_str(&format!(", replaces {now}")),
                Some(_) => {}
                None => text.push_str(", replaces data that can’t be read"),
            }
        }
        let values = vec![(tool.key.to_string(), to_json(raw))];
        plan.write(device, tool.label.into(), text, values);
    }
    for (name, raw) in &backup.tools {
        if TOOLS.iter().any(|tool| tool.name == name) {
            continue;
        }
        let key = format!("{TOOL_PREFIX}{name}");
        let text = match now(&key) {
            Some(now) if now == *raw => continue,
            Some(_) => "kept for a newer app version, replaces the one here",
            None => "kept for a newer app version",
        };
        plan.write(
            device,
            words(name),
            upper_first(text),
            vec![(key, to_json(raw))],
        );
    }
}

/// `encounter_builder` as `Encounter builder`.
fn words(name: &str) -> String {
    upper_first(&name.replace('_', " "))
}

fn upper_first(text: &str) -> String {
    let mut chars = text.chars();
    let first = chars.next().map(|first| first.to_ascii_uppercase());
    first.into_iter().chain(chars).collect()
}

// ---- the way back ---------------------------------------------------------------------------

/// What a restore wrote, so that it can be taken back until the page closes.
#[derive(Debug, Clone, PartialEq)]
pub struct Undo {
    /// The stars that it added, by id, as JSON.
    pub stars: Vec<(String, String)>,
    pub writes: Vec<Write>,
}

impl Undo {
    /// The ids of the added stars that are still there. An entry that the reader has starred again
    /// since has another time, and stays.
    pub fn stars_to_remove(&self, device: &Device) -> Vec<&str> {
        let time = |row: &str| parse::<Row>(row).map(|row| (row.entry_id, row.added_at));
        let now: Vec<_> = device.stars.iter().filter_map(|row| time(row)).collect();
        let stands = |row: &str| time(row).is_some_and(|star| now.contains(&star));
        let added = self.stars.iter().filter(|(_, row)| stands(row));
        added.map(|(id, _)| id.as_str()).collect()
    }

    /// What can go back, and the names of what cannot: a record that has changed since holds newer
    /// work, which stays.
    pub fn split(&self, device: &Device) -> (Vec<&RecordChange>, Vec<String>) {
        let (mut back, mut stay) = (Vec::new(), Vec::new());
        for write in &self.writes {
            let stands = (write.values.iter())
                .all(|value| device.meta.get(&value.key) == Some(&value.after));
            match stands {
                true => back.extend(&write.values),
                false => stay.push(write.label.clone()),
            }
        }
        (back, stay)
    }
}

/// What stands for a missing record. An open page takes it over, as it does each other record.
fn default_of(key: &str) -> Option<String> {
    let setting = SETTINGS.iter().find(|setting| setting.key == key);
    (setting.map(|setting| setting.default.to_string())).or_else(|| empty_record(key))
}

#[cfg(test)]
mod tests;
