//! Which command made a unit of change: noted in the log of the store when the unit is written, read back before it is taken back.
//!
//! Pattern: Repository (lookup by key) over the append-only log. Deviation: the store has no field for the command, so the note is a
//! log-only entry (`Add`, no state change, no unit of change of its own) written right after the unit. A note that is missing (written
//! before this version, or the program ended between the two) leaves the command unknown, and an unknown command is never taken back.

use fs_objects::{Activity, ActivityFilter, ActivityKind};
use serde_json::json;

use super::handle::BoardRepo;
use crate::error::Result;

const COMMAND: &str = "fs:command";
const CHANGE: &str = "fs:change";

impl BoardRepo {
    /// The same boards, written by the command `command` (the key of the contract): every unit this handle writes is noted with it.
    #[must_use]
    pub fn for_command(&self, command: &str) -> Self {
        Self {
            command: Some(command.into()),
            ..self.clone()
        }
    }

    /// The command noted for the unit with the head `head`; `None` = none is noted.
    ///
    /// # Errors
    /// The log cannot be read.
    pub async fn command_noted(&self, head: &Activity) -> Result<Option<String>> {
        let Some(store) = self.store.as_ref() else {
            return Ok(None);
        };
        let filter = ActivityFilter {
            after: Some(head.id),
            object: Some(head.object),
            ..ActivityFilter::default()
        };
        let id = head.id.as_uuid().to_string();
        Ok(store
            .activities(&filter)
            .await?
            .into_iter()
            .filter(|a| a.kind == ActivityKind::Add)
            .find(|a| a.payload.get(CHANGE).and_then(|v| v.as_str()) == Some(id.as_str()))
            .and_then(|a| a.payload.get(COMMAND)?.as_str().map(str::to_owned)))
    }

    /// Note the command of this handle for the unit `head`, once. The unit is already written, so a failure here is not an error of
    /// the command: the unit just stays without a name and cannot be taken back.
    pub(super) async fn note_command(&self, head: &Activity) {
        let (Some(command), Some(store)) = (self.command.as_deref(), self.store.as_ref()) else {
            return;
        };
        if matches!(self.command_noted(head).await, Ok(None)) {
            let note = json!({ COMMAND: command, CHANGE: head.id.as_uuid().to_string() });
            let _ = store
                .log(ActivityKind::Add, head.object, &self.by.actor, note)
                .await;
        }
    }
}
