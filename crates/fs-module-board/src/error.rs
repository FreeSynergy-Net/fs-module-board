//! Error type of the board module.
//!
//! Pattern: none (plain error enum via `thiserror`) — one `Error` for every public operation,
//! with `From` conversions for the store and JSON layers.

use fs_objects::ObjectId;

/// Result of every fallible operation of this crate.
pub type Result<T> = std::result::Result<T, Error>;

/// Everything that can go wrong with a stored board.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// The object store failed.
    #[error("object store: {0}")]
    Store(#[from] fs_objects::Error),
    /// No board with this id.
    #[error("record {0} not found")]
    NotFound(ObjectId),
    /// JSON could not be read or written.
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
    /// The board was written by someone else since the revision was read. Nothing was written.
    #[error("conflict: board {0} was changed since it was read; nothing was written")]
    Changed(ObjectId),
    /// The operation conflicts with the current state.
    #[error("{0}")]
    Conflict(String),
    /// A board is not acceptable (no name, no column, no such column ...).
    #[error("rejected: {0}")]
    Rejected(String),
    /// A stored board lacks something this module wrote itself: not the caller's fault.
    #[error("stored board cannot be used: {0}")]
    Stored(String),
    /// The step key `run`/`step` was already used for another request (or by another sender): nothing was written.
    #[error("step {run}/{step} was already used for another request; nothing was written")]
    StepReused {
        /// The run of the step key.
        run: String,
        /// The step inside the run.
        step: String,
    },
}
