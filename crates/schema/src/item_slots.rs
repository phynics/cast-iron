//! The slots of the item list (#1170). The compiler indexes them and the client names them; a
//! library from before the list indexes the printed text, which the client does not offer.

/// A to Z, as the menu lists them.
pub const ITEM_SLOTS: [&str; 14] = [
    "armor",
    "belt",
    "body",
    "chest",
    "eyes",
    "feet",
    "hands",
    "head",
    "headband",
    "neck",
    "ring",
    "shield",
    "shoulders",
    "wrists",
];

/// Every slot that a few items alone print, such as `face`.
pub const OTHER_SLOT: &str = "other";
