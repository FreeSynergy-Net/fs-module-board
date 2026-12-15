//! The rights of the board module: who may see, edit and move.
//!
//! Pattern: Strategy (`RightsRules`) over a table of profiles — a profile is a name and the list of what it may do; the code
//! only reads that list. The owner of the store edits and moves. A bot of the owner sees the board and the references, never a
//! field of a card. Everybody else may nothing: no way to share a board exists yet, and without a grant there is none.
//! The same object answers the form (`fs_rpc::Guarded`) and the contract `board.capnp` (`boards.rs`). Moving the profiles into
//! the profile store of the settings module is open.

use fs_interfaces::module::{Allowed, Ask, Context, Denied, HiddenReason, RightsRules};
use fs_kernel_decision::{Decide, Ruling};
use fs_types::PersonRef;

/// The fields of a record that are the board's own data. Every other field belongs to a card and its owner module.
pub(crate) const BOARD_FIELDS: [&str; 19] = [
    "board",
    "column",
    "column-label",
    "column-limit",
    "card",
    "index",
    "label",
    "order",
    "from",
    "from-end",
    "to",
    "to-end",
    "style",
    "dangling",
    "x",
    "y",
    "width",
    "height",
    "z",
];

/// What can be done with a board.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Act {
    /// The board, its columns, the references of its cards and its changes.
    See,
    /// The fields of the cards.
    Fields,
    /// The board and its columns, taking a change back.
    Edit,
    /// The places of the cards.
    Move,
    /// Taking a column away, which takes the places in it along, also those of cards the asker does not see; taking a lane away,
    /// which moves the cards it holds, also those the asker does not see.
    Remove,
}

/// What one sort of asker may do.
struct Profile {
    may: &'static [Act],
}

/// The owner of the store, as a person.
const OWNER: Profile = Profile {
    may: &[Act::See, Act::Fields, Act::Edit, Act::Move, Act::Remove],
};
/// A bot or a run that acts for the owner.
const OWNER_BOT: Profile = Profile { may: &[Act::See] };
/// Anybody else.
const STRANGER: Profile = Profile { may: &[] };

/// The key of the command that places a card (contract `board`, command `place.set`).
pub(crate) const PLACE_SET: &str = "board.place.set";
/// The key of the command that adds a connector.
pub(crate) const CONNECTOR_ADD: &str = "board.connector.add";
/// The key of the command that changes a connector.
pub(crate) const CONNECTOR_EDIT: &str = "board.connector.edit";
/// The key of the command that removes a connector.
pub(crate) const CONNECTOR_REMOVE: &str = "board.connector.remove";

/// What a command needs. The ONE place: a key that is not listed here changes a board.
#[allow(clippy::match_same_arms)] // the connector keys are listed on purpose: the default is not their right
fn act_of(command: &str) -> Act {
    match command {
        fs_rpc::READ_COMMAND | fs_rpc::WATCH_COMMAND => Act::See,
        "card.move" | PLACE_SET => Act::Move,
        "column.remove" | "lane.remove" => Act::Remove,
        CONNECTOR_ADD | CONNECTOR_EDIT | CONNECTOR_REMOVE => Act::Edit,
        _ => Act::Edit,
    }
}

/// The rules for the boards of one store.
pub struct BoardRules {
    owner: PersonRef,
}

impl BoardRules {
    /// The rules for a store of `owner`.
    #[must_use]
    pub fn new(owner: PersonRef) -> Self {
        Self { owner }
    }

    fn profile(&self, who: &Context) -> &'static Profile {
        if who.person() != &self.owner {
            return &STRANGER;
        }
        // only a person acting themselves: a run on the person's seat, and an actor this code does not know, are not that
        if who.in_person() { &OWNER } else { &OWNER_BOT }
    }

    pub(crate) fn allows(&self, who: &Context, act: Act) -> bool {
        self.profile(who).may.contains(&act)
    }
}

impl Decide<Ask<'_>> for BoardRules {
    type Yes = Allowed;
    type No = Denied;

    fn decide(&self, ask: &Ask<'_>) -> Ruling<Allowed, Denied> {
        if self.allows(ask.who, act_of(ask.command)) {
            Ruling::Yes(Allowed::new())
        } else {
            Ruling::No(Denied::fixed("not-owner"))
        }
    }
}

impl RightsRules for BoardRules {
    fn hidden(&self, who: &Context, _record: &str, field: &str) -> Option<HiddenReason> {
        let own = BOARD_FIELDS.contains(&field) && self.allows(who, Act::See);
        (!own && !self.allows(who, Act::Fields)).then_some(HiddenReason::NoRight)
    }
}

#[cfg(test)]
#[path = "rules_tests.rs"]
mod tests;
