use super::Worksheet;

/// Every character. The one on screen stands apart, so each exists in one place.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Roster {
    pub(crate) current: Worksheet,
    pub(crate) others: Vec<Worksheet>,
}

/// One step back from an action that clears or removes.
#[derive(Clone, Debug)]
pub(crate) struct Undo {
    pub(crate) message: String,
    pub(crate) before: Roster,
    after: Roster,
}

impl Undo {
    pub(crate) fn new(message: String, before: Roster, after: Roster) -> Self {
        Self {
            message,
            before,
            after,
        }
    }

    /// Whether nothing has changed since the action. A later change would be lost with it.
    pub(crate) fn stands(&self, current: &Worksheet, others: &[Worksheet]) -> bool {
        self.after.current == *current && self.after.others == others
    }
}
