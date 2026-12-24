//! Typed statistics of afflictions and traps (#670).
//!
//! The corpus does not store them: the compiler reads them from the printed rows of the body
//! (`docs/decisions/2026-12-22-body-owns-printed-values.md`).
//!
//! Both kinds keep `fields = {"kind":"none"}`; the statistics are optional keys on the
//! entry, so a reader that does not know them ignores them and `SCHEMA_VERSION` stays
//! (`docs/decisions/2026-12-22-affliction-and-trap-statistics.md`).
//!
//! The client does not read these keys: its lists filter by the search facets that the compiler
//! makes from them (`docs/decisions/2026-12-23-affliction-and-trap-filters-read-search-facets.md`).
//! Without the `printed-fields` feature the two fields of [`crate::RuleEntry`] are zero-sized and
//! skipped, so the WASM holds no reader for them.

#[cfg(feature = "printed-fields")]
use crate::ChallengeRating;
#[cfg(feature = "printed-fields")]
use serde::{Deserialize, Serialize};

/// What [`crate::RuleEntry::affliction`] holds.
#[cfg(feature = "printed-fields")]
pub type Affliction = Box<AfflictionFields>;
/// What [`crate::RuleEntry::trap`] holds.
#[cfg(feature = "printed-fields")]
pub type Trap = Box<TrapFields>;

/// A type without values: a build without the feature can only hold `None`.
#[cfg(not(feature = "printed-fields"))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Absent {}
#[cfg(not(feature = "printed-fields"))]
pub type Affliction = Absent;
#[cfg(not(feature = "printed-fields"))]
pub type Trap = Absent;

/// The printed rows of an affliction. Text holds the printed wording.
#[cfg(feature = "printed-fields")]
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AfflictionFields {
    /// `poison`, `disease`, `curse`, `insanity`, `infestation` or `addiction`: one lower-case
    /// word, the same as the entry's type tag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub affliction_type: Option<String>,
    /// How it is contracted or taken, such as `injury` or `Bite-injury`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivery: Option<String>,
    /// Save and DC, such as `Fortitude DC 17`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub save: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub onset: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frequency: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cure: Option<String>,
    /// Drugs: `minor`, `moderate`, `severe` or the printed note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub addiction: Option<String>,
    /// Drugs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price: Option<String>,
    /// Drugs: the ability damage of a dose.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub damage: Option<String>,
}

/// The printed rows of a trap.
#[cfg(feature = "printed-fields")]
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TrapFields {
    /// `magic`, `mechanical` or the printed pair.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trap_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cr: Option<ChallengeRating>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub perception_dc: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disable_device_dc: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trigger: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reset: Option<String>,
}

#[cfg(all(test, feature = "printed-fields"))]
mod tests {
    use super::*;
    use crate::{EntryKind, RuleEntry};

    fn json(kind: &str, extra: &str) -> String {
        format!(
            r#"{{"id":"ref/{kind}/a","kind":"{kind}","title":"A","source_ids":[],"body":[],"fields":{{"kind":"none"}}{extra},"provenance":[],"license_refs":[]}}"#
        )
    }

    #[test]
    fn an_entry_without_the_keys_is_written_as_before() {
        for kind in ["affliction", "trap"] {
            let text = json(kind, "");
            let entry: RuleEntry = serde_json::from_str(&text).unwrap();
            assert_eq!(
                (entry.affliction.as_ref(), entry.trap.as_ref()),
                (None, None)
            );
            assert_eq!(serde_json::to_string(&entry).unwrap(), text);
        }
    }

    #[test]
    fn the_keys_round_trip() {
        let affliction = json(
            "affliction",
            r#","affliction":{"affliction_type":"poison","delivery":"injury","save":"Fortitude DC 14","onset":"1 day","frequency":"1/day","cure":"1 save","addiction":"minor","price":"5 gp","damage":"Wisdom 1"}"#,
        );
        let entry: RuleEntry = serde_json::from_str(&affliction).unwrap();
        assert_eq!(entry.kind, EntryKind::Affliction);
        assert_eq!(serde_json::to_string(&entry).unwrap(), affliction);

        let trap = json(
            "trap",
            r#","trap":{"trap_type":"magic","cr":{"twenty_fourths":72},"perception_dc":28,"disable_device_dc":28,"trigger":"location","reset":"none"}"#,
        );
        let entry: RuleEntry = serde_json::from_str(&trap).unwrap();
        assert_eq!(serde_json::to_string(&entry).unwrap(), trap);
    }

    /// Why `SCHEMA_VERSION` stays: an older reader ignores a key it does not know, on the
    /// entry as on any struct here, and would refuse a new `fields` variant.
    #[test]
    fn a_reader_without_the_keys_accepts_the_entry_but_not_a_new_fields_kind() {
        #[derive(Deserialize)]
        struct Older {
            kind: String,
        }
        let text = json("trap", r#","trap":{"reset":"none"}"#);
        assert_eq!(serde_json::from_str::<Older>(&text).unwrap().kind, "trap");
        let variant = json("trap", "").replace(r#"{"kind":"none"}"#, r#"{"kind":"trap"}"#);
        let error = serde_json::from_str::<RuleEntry>(&variant).unwrap_err();
        assert!(
            error.to_string().contains("unknown variant `trap`"),
            "{error}"
        );
    }
}
