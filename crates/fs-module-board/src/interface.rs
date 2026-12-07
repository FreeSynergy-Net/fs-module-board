//! The `Boards` repository: stored boards.
//!
//! Pattern: Repository (interface) — a board is its own object; a screen only shows it and hands changes in.

use async_trait::async_trait;
use fs_objects::{Envelope, ObjectId};

use crate::error::Result;
use crate::model::{Board, Card, Column, Layout, Source};
use crate::revision::Revision;

/// A stored board.
#[derive(Clone, Debug, PartialEq)]
pub struct BoardEntry {
    /// The object id.
    pub id: ObjectId,
    /// Its envelope.
    pub envelope: Envelope,
    /// The board.
    pub board: Board,
}

impl BoardEntry {
    /// What the board was when it was read, for compare-and-set (equality only).
    pub fn revision(&self) -> Revision {
        Revision::of_parts(
            &self.envelope.updated,
            &serde_json::to_string(&self.board).unwrap_or_default(),
        )
    }
}

/// Pattern: Repository — stored boards.
#[async_trait]
pub trait Boards: Send + Sync {
    /// `board.create`: a board with these columns over `sources`.
    async fn board_create(
        &self,
        name: &str,
        sources: Vec<Source>,
        columns: Vec<Column>,
    ) -> Result<BoardEntry>;
    /// `board.open`: the board, if it exists.
    async fn board_get(&self, id: ObjectId) -> Result<Option<BoardEntry>>;
    /// `board.open`: all boards, by name.
    async fn boards(&self) -> Result<Vec<BoardEntry>>;
    /// `column.create`, `column.limit`: replace the board (columns, limits, places) if it still has `revision`
    /// ([`Error::Changed`](crate::Error::Changed) otherwise); a board that is not valid is [`Error::Rejected`](crate::Error::Rejected).
    async fn board_edit(
        &self,
        id: ObjectId,
        revision: Revision,
        board: Board,
    ) -> Result<BoardEntry>;
    /// `card.move`: place a card in a column at an index (end if `None`). A full column does not refuse it; the
    /// layout reports the excess.
    async fn board_move_card(
        &self,
        id: ObjectId,
        card: &str,
        column: &str,
        index: Option<usize>,
    ) -> Result<BoardEntry>;
    /// Delete the board (the objects of its cards stay).
    async fn board_delete(&self, id: ObjectId) -> Result<()>;
    /// `board.open`: the columns with their cards now and which columns are over their limit. `cards` are the cards of the
    /// sources and of the places, as the caller read them; this repository reads no card.
    async fn board_layout(&self, id: ObjectId, cards: &[Card]) -> Result<Layout>;
}
