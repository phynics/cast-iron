//! Who an option is meant for (phynics/cast-iron#1168): `access` in the front matter of an entry.
//! The library entry does not hold it: the compiler writes [`ACCESS_FILE`], which is optional and
//! additive, so it needs no schema change. A mark never hides an entry.

use crate::EntryId;
use serde::{Deserialize, Serialize};

pub const ACCESS_FILE: &str = "access.json";

/// What the group of an [`Access`] mark is to the entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccessStrength {
    /// Only this group may use it.
    Required,
    /// Meant for the group; others need the GM's permission or are exceptions.
    Typical,
    /// Widespread in the group but open to all.
    Common,
}

impl AccessStrength {
    pub const ALL: [AccessStrength; 3] = [Self::Required, Self::Typical, Self::Common];

    /// The word of the corpus.
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Required => "required",
            Self::Typical => "typical",
            Self::Common => "common",
        }
    }
}

/// One group of an entry: exactly one of `who` and `name`. Several marks mean "any of them".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Access {
    /// The entry of the group.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub who: Option<EntryId>,
    /// A group without an entry, as plain text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub strength: AccessStrength,
}

/// `access.json`: each marked entry with its marks in corpus order, sorted by id.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AccessIndex {
    pub entries: Vec<(EntryId, Vec<Access>)>,
}
