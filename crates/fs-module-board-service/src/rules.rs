//! The rights of the board module, for `fs_rpc::Guarded`.
//!
//! Pattern: Strategy (`RightsRules`). It is the Null Object of that Strategy for now: only the owner reaches the socket, and
//! everything is allowed, as the moved code did. The real rules (owner edits, others see what they may, a bot gets
//! references only) replace this object (B-6), not the wrapper.

use fs_interfaces::module::{Ask, Context, HiddenReason, RightsRules, Verdict};

/// Allow everything; hide nothing.
pub struct BoardRules;

impl RightsRules for BoardRules {
    fn may(&self, _ask: &Ask<'_>) -> Verdict {
        Verdict::Allow
    }

    fn hidden(&self, _who: &Context, _record: &str, _field: &str) -> Option<HiddenReason> {
        None
    }
}
