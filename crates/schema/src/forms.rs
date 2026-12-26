//! Animal forms for Beast Shape (#1231). Optional, like rule-lists.json. The client never
//! needs to read all the creature shards to find the forms that grant an ability.

use crate::EntryId;
use serde::{Deserialize, Serialize};

pub const FORMS_FILE: &str = "animal-forms.json";

#[derive(Debug, Serialize, Deserialize)]
pub struct AnimalForm {
    pub id: EntryId,
    pub size: String,
    pub land: Option<u16>,
    /// Natural weapons and their base dice, without the creature's modifiers.
    pub attacks: String,
    pub grants: Vec<Grant>,
    pub withheld: Vec<String>,
    pub check: Vec<String>,
}

/// Both the list and the stat block use these descriptions. Polymorph uses the second.
#[derive(Debug, Serialize, Deserialize)]
pub struct Grant {
    pub ability: String,
    pub first: Option<String>,
    pub second: String,
}
