//! One command, one unit: every write of this module is ONE `write_by` (one transaction, one undo unit).
//!
//! Pattern: Unit of Work (the writes of one command go into the store together or not at all).

use fs_objects::{Outcome, Recorded, StoredObject, Write};

use super::handle::BoardRepo;
use crate::error::{Error, Result};

impl BoardRepo {
    /// The writes as ONE unit; a refusal of the store that is not a clash is an error.
    pub(super) async fn write_unit(&self, writes: Vec<Write>) -> Result<Outcome> {
        self.check_writable()?;
        let outcome = self.objects.write_by(&self.by, writes).await?;
        if let Outcome::Done(done) = &outcome {
            self.note_command(&done.head).await;
        }
        Ok(outcome)
    }

    /// One object as its own unit; anything but `Done` is an error (no `expect` is given here, so a clash cannot be).
    pub(super) async fn put_one(&self, object: StoredObject) -> Result<Recorded> {
        match self
            .write_unit(vec![Write::Put {
                object,
                expect: None,
            }])
            .await?
        {
            Outcome::Done(done) => Ok(done),
            other => Err(refused(&other)),
        }
    }
}

/// The id of the record a command made: on a repetition (`replayed`) the one of the OLD unit, never the freshly built one, which was
/// never written.
pub(super) fn written_id(done: &Recorded, fresh: fs_objects::ObjectId) -> fs_objects::ObjectId {
    if done.replayed {
        done.head.object
    } else {
        fresh
    }
}

/// A unit that did not go through, as an error (no `expect` was given, so a clash is strange but still told).
pub(super) fn refused(outcome: &Outcome) -> Error {
    match outcome {
        // the head of the old unit carries the key that was asked for again
        Outcome::StepReused { by } => Error::StepReused {
            run: by.context.clone().unwrap_or_default(),
            step: by.step.clone().unwrap_or_default(),
        },
        Outcome::Done(_) => Error::Conflict("written".into()),
        Outcome::Conflict { by, .. } => Error::Conflict(format!(
            "changed since it was read (by {}); nothing was written",
            by.actor
        )),
        Outcome::NotRevertible(why) => Error::Conflict(format!("cannot be taken back: {why}")),
        _ => Error::Conflict("the object is gone".into()),
    }
}
