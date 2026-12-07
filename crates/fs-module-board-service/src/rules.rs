//! The rights of the board module, for `fs_rpc::Guarded`.
//!
//! Pattern: Strategy (`RightsRules`). Only what the planning module had is here: `board.delete` is for the owner of the store.
//! Everything else is allowed; only the owner reaches the socket. The real rules (owner edits, others see what they may)
//! replace this object (B-6), not the wrapper.

use fs_interfaces::module::{Ask, Context, HiddenReason, RightsRules, Verdict};
use fs_types::PersonRef;

/// Delete for the owner only; allow the rest; hide nothing.
pub struct BoardRules {
    owner: PersonRef,
}

impl BoardRules {
    /// The rules for a store of `owner`.
    #[must_use]
    pub fn new(owner: PersonRef) -> Self {
        Self { owner }
    }
}

impl RightsRules for BoardRules {
    fn may(&self, ask: &Ask<'_>) -> Verdict {
        if ask.command == "board.delete" && ask.who.person != self.owner {
            return Verdict::deny("not-owner");
        }
        Verdict::Allow
    }

    fn hidden(&self, _who: &Context, _record: &str, _field: &str) -> Option<HiddenReason> {
        None
    }
}
