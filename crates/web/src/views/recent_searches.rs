//! Recent searches: the queries that the reader submitted, with the scope each one ran in, kept
//! in the `meta` store under `recent_searches`, next to the recently viewed entries. They stay
//! on the device.
//!
//! A search is its text plus an optional [`Scope`]: `grapple` in `Feats` is not `grapple`
//! everywhere. Tapping a recent search restores both. Lists written before scopes existed hold
//! plain strings; they are read as searches with no scope.

use crate::route::Route;
use crate::store;
use crate::views::scope::Scope;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const KEY: &str = store::KEY_RECENT_SEARCHES;
pub const MAX_RECENT_SEARCHES: usize = 10;

/// One remembered search.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentSearch {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<Scope>,
}

/// A stored row: the current object, or the plain string of an older version. A row from a newer
/// version may be neither. It is not shown, and it is written back as it is.
type Row = Value;

fn read(row: &Row) -> Option<RecentSearch> {
    let (text, scope) = match row {
        Value::String(text) => (text.clone(), None),
        row => {
            let search = RecentSearch::deserialize(row).ok()?;
            (search.text, search.scope)
        }
    };
    Some(RecentSearch::new(&text, scope))
}

impl RecentSearch {
    pub fn new(text: &str, scope: Option<Scope>) -> Self {
        Self {
            text: normalize(text),
            scope,
        }
    }

    /// The muted label next to the text: `Feats`, `Combat feats`. None for a search over
    /// everything.
    pub fn scope_label(&self) -> Option<String> {
        self.scope.as_ref().map(Scope::label)
    }

    /// The results page for this search, in the scope it ran in.
    pub fn route(&self) -> Route {
        match &self.scope {
            Some(scope) => scope.route(self.text.clone()),
            None => Route::search(self.text.clone()),
        }
    }

    /// What names the search to a screen reader: `grapple in Feats`.
    pub fn name(&self) -> String {
        match self.scope_label() {
            Some(label) => format!("{} in {label}", self.text),
            None => self.text.clone(),
        }
    }
}

/// The text that is stored and compared: trimmed, with each run of whitespace made one space.
pub fn normalize(query: &str) -> String {
    query.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The same scope: the same kind and the same facet values, without regard to case.
fn same_scope(a: &Option<Scope>, b: &Option<Scope>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            a.kind == b.kind
                && a.source == b.source
                && a.facets.len() == b.facets.len()
                && a.facets.iter().all(|(field, value)| {
                    b.facets.iter().any(|(other_field, other_value)| {
                        field.eq_ignore_ascii_case(other_field)
                            && value.eq_ignore_ascii_case(other_value)
                    })
                })
        }
        _ => false,
    }
}

/// Two searches are the same when their text matches without regard to case and they ran in the
/// same scope. `grapple` in Feats and `grapple` everywhere are two entries.
fn same(a: &RecentSearch, b: &RecentSearch) -> bool {
    a.text.to_lowercase() == b.text.to_lowercase() && same_scope(&a.scope, &b.scope)
}

/// Puts the search first, drops an older copy of it (case does not matter; the newest spelling
/// stays), and keeps at most [`MAX_RECENT_SEARCHES`]. An empty query changes nothing.
pub fn push_search(list: &mut Vec<RecentSearch>, query: &str, scope: Option<Scope>) {
    let search = RecentSearch::new(query, scope);
    if search.text.is_empty() {
        return;
    }
    list.retain(|item| !same(item, &search));
    list.insert(0, search);
    list.truncate(MAX_RECENT_SEARCHES);
}

/// Removes one search, however it was capitalized. The same text in another scope stays.
pub fn remove_search(list: &mut Vec<RecentSearch>, search: &RecentSearch) {
    list.retain(|item| !same(item, search));
}

/// The searches that this version can show. A list written by an older version has plain strings;
/// a list from a future version could be longer, hold empty rows, or hold rows of a new shape.
fn from_stored(rows: &[Row]) -> Vec<RecentSearch> {
    let mut list: Vec<RecentSearch> = Vec::new();
    for search in rows.iter().filter_map(read) {
        if !search.text.is_empty() && !list.iter().any(|earlier| same(earlier, &search)) {
            list.push(search);
        }
    }
    list.truncate(MAX_RECENT_SEARCHES);
    list
}

/// The stored value after a change to the searches in it. The rows that cannot be read stay, after
/// the others. A value that is no list is left alone.
fn edited(
    stored: Option<Value>,
    edit: impl FnOnce(&mut Vec<RecentSearch>),
) -> (Value, Vec<RecentSearch>) {
    let rows = match stored {
        None => Vec::new(),
        Some(Value::Array(rows)) => rows,
        Some(other) => return (other, Vec::new()),
    };
    let mut list = from_stored(&rows);
    edit(&mut list);
    let next = list
        .iter()
        .filter_map(|search| serde_json::to_value(search).ok())
        .chain(rows.into_iter().filter(|row| read(row).is_none()))
        .collect();
    (Value::Array(next), list)
}

pub async fn load() -> Vec<RecentSearch> {
    let rows = store::get_meta::<Vec<Row>>(KEY).await.ok().flatten();
    from_stored(&rows.unwrap_or_default())
}

/// Changes the stored list in one transaction, and returns the new one. A read or a write that
/// fails changes nothing, and gives `None`.
async fn change(edit: impl FnOnce(&mut Vec<RecentSearch>)) -> Option<Vec<RecentSearch>> {
    store::update_meta(KEY, |stored| edited(stored, edit))
        .await
        .ok()
}

/// Adds a submitted query with the scope it ran in.
pub async fn record(query: &str, scope: Option<Scope>) {
    change(|list| push_search(list, query, scope)).await;
}

/// Removes one search and returns the new list, or `None` when it could not be saved.
pub async fn remove(search: &RecentSearch) -> Option<Vec<RecentSearch>> {
    change(|list| remove_search(list, search)).await
}

pub async fn clear() {
    let _ = store::set_meta(KEY, &Vec::<Row>::new()).await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use cast_iron_schema::EntryKind;

    fn feats() -> Option<Scope> {
        Some(Scope {
            kind: EntryKind::Feat,
            facets: Vec::new(),
            source: None,
            source_title: None,
        })
    }

    fn combat_feats() -> Option<Scope> {
        Some(Scope {
            kind: EntryKind::Feat,
            facets: vec![("feat_type".into(), "Combat".into())],
            source: None,
            source_title: None,
        })
    }

    fn texts(list: &[RecentSearch]) -> Vec<&str> {
        list.iter().map(|item| item.text.as_str()).collect()
    }

    fn push_all(list: &mut Vec<RecentSearch>, queries: &[&str]) {
        for query in queries {
            push_search(list, query, None);
        }
    }

    #[test]
    fn newest_first() {
        let mut list = Vec::new();
        push_all(&mut list, &["fireball", "grapple", "dragon"]);
        assert_eq!(texts(&list), ["dragon", "grapple", "fireball"]);
    }

    #[test]
    fn a_repeated_query_moves_to_the_front_once() {
        let mut list = Vec::new();
        push_all(&mut list, &["fireball", "grapple", "dragon", "fireball"]);
        assert_eq!(texts(&list), ["fireball", "dragon", "grapple"]);
    }

    #[test]
    fn case_and_spacing_do_not_make_a_second_entry() {
        let mut list = Vec::new();
        push_all(&mut list, &["Cure Light", "  cure   light "]);
        assert_eq!(texts(&list), ["cure light"]);
    }

    #[test]
    fn the_same_text_in_another_scope_is_another_entry() {
        let mut list = Vec::new();
        push_search(&mut list, "grapple", None);
        push_search(&mut list, "grapple", feats());
        push_search(&mut list, "grapple", combat_feats());
        assert_eq!(list.len(), 3);
        assert_eq!(
            list.iter()
                .map(RecentSearch::scope_label)
                .collect::<Vec<_>>(),
            [Some("Combat feats".into()), Some("Feats".into()), None]
        );
        // A repeat in the same scope moves that entry to the front and leaves the others.
        push_search(&mut list, "GRAPPLE", feats());
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].scope_label().as_deref(), Some("Feats"));
        assert_eq!(list[0].text, "GRAPPLE");
        // The facet value compares without regard to case.
        let mut lower = combat_feats().unwrap();
        lower.facets[0].1 = "combat".into();
        push_search(&mut list, "grapple", Some(lower));
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].scope_label().as_deref(), Some("Combat feats"));
    }

    #[test]
    fn a_book_scope_is_another_scope_and_keeps_its_book_name() {
        let mut book = feats().unwrap();
        book.source = Some("core-rulebook".into());
        book.source_title = Some("Core Rulebook".into());
        let mut list = Vec::new();
        push_search(&mut list, "grapple", feats());
        push_search(&mut list, "grapple", Some(book.clone()));
        assert_eq!(list.len(), 2);
        assert_eq!(
            list[0].scope_label().as_deref(),
            Some("Feats in Core Rulebook")
        );
        assert_eq!(list[0].name(), "grapple in Feats in Core Rulebook");
        assert_eq!(
            list[0].route().href(),
            "#/search?q=grapple&kind=feat&source=core-rulebook"
        );
        // The display title does not make a second search: the book id does.
        let mut same = book.clone();
        same.source_title = Some("Core Rulebook (2009)".into());
        push_search(&mut list, "grapple", Some(same));
        assert_eq!(list.len(), 2);
        // A book without a recorded title still names the book in the scope label (by kind).
        let mut bare = book;
        bare.source_title = None;
        assert_eq!(bare.label(), "Feats");
    }

    #[test]
    fn the_list_is_capped_and_drops_the_oldest() {
        let mut list = Vec::new();
        for n in 0..25 {
            push_search(&mut list, &format!("query {n}"), feats());
        }
        assert_eq!(list.len(), MAX_RECENT_SEARCHES);
        assert_eq!(list[0].text, "query 24");
        assert_eq!(list[MAX_RECENT_SEARCHES - 1].text, "query 15");
        // A repeat at the cap does not push anything else out.
        push_search(&mut list, "query 20", feats());
        assert_eq!(list.len(), MAX_RECENT_SEARCHES);
        assert_eq!(list[0].text, "query 20");
        assert_eq!(list[MAX_RECENT_SEARCHES - 1].text, "query 15");
        // The same text in another scope is new, and does push the oldest out.
        push_search(&mut list, "query 20", None);
        assert_eq!(list.len(), MAX_RECENT_SEARCHES);
        assert_eq!(list[MAX_RECENT_SEARCHES - 1].text, "query 16");
    }

    #[test]
    fn an_empty_query_is_ignored() {
        let mut list = vec![RecentSearch::new("fireball", None)];
        push_search(&mut list, "", None);
        push_search(&mut list, "   ", feats());
        assert_eq!(texts(&list), ["fireball"]);
    }

    #[test]
    fn remove_takes_out_one_search_and_keeps_the_order() {
        let mut list = Vec::new();
        push_search(&mut list, "a", None);
        push_search(&mut list, "b", feats());
        push_search(&mut list, "b", None);
        push_search(&mut list, "c", None);
        // Same text, other scope: stays.
        remove_search(&mut list, &RecentSearch::new("B", feats()));
        assert_eq!(texts(&list), ["c", "b", "a"]);
        assert_eq!(list[1].scope, None);
        remove_search(&mut list, &RecentSearch::new("missing", None));
        assert_eq!(texts(&list), ["c", "b", "a"]);
    }

    #[test]
    fn a_list_from_before_scopes_reads_as_unscoped_searches() {
        let stored: Vec<Row> =
            serde_json::from_str(r#"["fireball", "  Cure   Light ", "", "fireball"]"#).unwrap();
        let list = from_stored(&stored);
        assert_eq!(texts(&list), ["fireball", "Cure Light"]);
        assert!(list.iter().all(|item| item.scope.is_none()));
        assert_eq!(list[0].route(), Route::search("fireball"));
    }

    #[test]
    fn a_mixed_list_keeps_each_scope_and_a_search_round_trips_through_the_store_format() {
        let stored: Vec<Row> = serde_json::from_str(
            r#"["fireball",
                {"text": "grapple", "scope": {"kind": "feat", "facets": [["feat_type", "Combat"]]}},
                {"text": "dragon"},
                {"text": "  ", "scope": {"kind": "feat", "facets": []}}]"#,
        )
        .unwrap();
        let list = from_stored(&stored);
        assert_eq!(texts(&list), ["fireball", "grapple", "dragon"]);
        assert_eq!(list[1].scope, combat_feats());
        assert_eq!(list[2].scope, None);
        // What is saved reads back the same, and an unscoped search writes no scope key.
        let (saved, _) = edited(Some(Value::Array(stored)), |_| {});
        let json = serde_json::to_string(&saved).unwrap();
        assert!(!json.contains("null"), "{json}");
        let back = from_stored(&serde_json::from_str::<Vec<Row>>(&json).unwrap());
        assert_eq!(back, list);
    }

    #[test]
    fn tapping_a_recent_search_opens_it_in_its_scope() {
        let search = RecentSearch::new("grapple", combat_feats());
        assert_eq!(
            search.route().href(),
            "#/search?q=grapple&kind=feat&facet=feat_type:Combat"
        );
        assert_eq!(search.name(), "grapple in Combat feats");
        let everywhere = RecentSearch::new("grapple", None);
        assert_eq!(everywhere.route().href(), "#/search?q=grapple");
        assert_eq!(everywhere.name(), "grapple");
    }

    #[test]
    fn a_list_longer_than_the_cap_is_cut() {
        let stored: Vec<Row> = (0..30).map(|n| Value::from(format!("q{n}"))).collect();
        let list = from_stored(&stored);
        assert_eq!(list.len(), MAX_RECENT_SEARCHES);
        assert_eq!(list[0].text, "q0");
    }

    #[test]
    fn a_row_that_cannot_be_read_hides_no_other_and_is_written_back() {
        let unknown = serde_json::json!({"text": "dragon", "scope": {"kind": "from_the_future"}});
        let stored = Value::from(vec![unknown.clone(), Value::from("fireball")]);
        let rows = stored.as_array().unwrap();
        assert_eq!(texts(&from_stored(rows)), ["fireball"]);
        let (next, list) = edited(Some(stored), |list| push_search(list, "grapple", None));
        assert_eq!(texts(&list), ["grapple", "fireball"]);
        assert_eq!(
            next,
            serde_json::json!([{"text": "grapple"}, {"text": "fireball"}, unknown])
        );
    }

    #[test]
    fn a_stored_value_that_is_no_list_stays() {
        let other = serde_json::json!({"version": 9});
        let (next, list) = edited(Some(other.clone()), |list| {
            push_search(list, "grapple", None)
        });
        assert_eq!(next, other);
        assert!(list.is_empty());
    }
}
