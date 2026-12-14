//! What ONE asker sees of the cards of a board.
//!
//! Pattern: Strategy in a Registry ([`CardSource`](fs_interfaces::board::CardSource) by kind, the column source `list`) behind a
//! Facade. A card is kind + id as its source gives it to THIS asker; anything else does not exist for them. The source is asked
//! with the context of the asker.

mod facts;
#[allow(dead_code)]
// LN-1: the source exists and is tested; nothing serves the board form through it yet
mod lane;
mod list;
mod registry;
mod standard;
mod task;
mod task_filter;

pub(crate) use facts::STATE_WORDS;
pub use registry::Cards;
pub(crate) use registry::{Seen, no_fields};
pub(crate) use standard::standard_columns;
pub use task::TaskCards;
pub(crate) use task_filter::keyword_filter;
