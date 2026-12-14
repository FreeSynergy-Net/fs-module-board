//! The place of a card in the kind `column-rank`, and what a board does with it.
//!
//! Pattern: Value object + Facade — a place is a field of the board (a card = one field). The logic stands in [`ColumnRank`]
//! (the kind of [`Placement`] that today's hand order is); the methods of `Board` here only ask the board's placement whether it
//! moves cards between columns and then tell [`ColumnRank`].

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::{Board, ColumnRank, Layout};

/// Where one card stands: its column and its rank key (text form of `fs_lib_rank::Key`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    /// The column id.
    pub column: String,
    /// The rank key as text; sorts like the key.
    pub key: String,
    /// How often this card was moved by hand (0: it was only given the place it already had). A move always raises it, also one
    /// that changes no position, so the change of a move says which card it is about (`Board::moved_since`).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub moves: u64,
}

#[allow(clippy::trivially_copy_pass_by_ref)] // the signature serde asks for
fn is_zero(n: &u64) -> bool {
    *n == 0
}

impl Board {
    /// The placed cards per column, top to bottom (sorted by `(key, id)`); derived from `place`.
    pub fn order(&self) -> BTreeMap<String, Vec<String>> {
        ColumnRank.order(self)
    }

    /// [`Board::set_order_seen`] for somebody who sees every card.
    ///
    /// # Errors
    /// A card is placed more than once, or in a column that does not exist.
    pub fn set_order(&mut self, order: &BTreeMap<String, Vec<String>>) -> Result<(), String> {
        self.placement().columns().map_err(|e| e.to_string())?;
        ColumnRank.set_order(self, order)
    }

    /// Replace the places of the cards in `seen` by this order (a card per column, top to bottom). The place of every other card
    /// stays; only a column that is gone takes its places with it (the caller decides who may remove a column). Unchanged if it
    /// is the order already stored, so a client that writes back what it read does not rewrite any key.
    ///
    /// # Errors
    /// A card is placed more than once, is not in `seen`, or stands in a column that does not exist.
    pub fn set_order_seen(
        &mut self,
        order: &BTreeMap<String, Vec<String>>,
        seen: &BTreeSet<String>,
    ) -> Result<(), String> {
        self.placement().columns().map_err(|e| e.to_string())?;
        ColumnRank.set_order_seen(self, order, seen)
    }

    /// [`Board::order`] with the cards in `seen` only; a column without one of them is left out.
    pub fn order_of(&self, seen: &BTreeSet<String>) -> BTreeMap<String, Vec<String>> {
        ColumnRank.order_of(self, seen)
    }

    /// Put the card `id` into `column` at `index` among the cards PLACED in that column (end if `None` or too large), taking it out of
    /// any other place. The object of the card is not changed, and a full column does not refuse the card.
    ///
    /// # Errors
    /// The column does not exist, or a stored key is not a key.
    pub fn move_card(
        &mut self,
        id: &str,
        column: &str,
        index: Option<usize>,
    ) -> Result<(), String> {
        self.placement().columns().map_err(|e| e.to_string())?;
        ColumnRank.move_card(self, id, column, index)
    }

    /// Put the card `id` into `column` between the neighbours it was dropped between, as the `layout` shows the column (the cards that
    /// were never placed count too). `after` is the card it comes right behind, `before` the card it comes right before; `None` = no
    /// card on that side. If something moved in between, `after` is the anchor (right behind it), else `before`, else the end: nothing is
    /// refused and nothing is lost. Cards that stand before the place without a place of their own are given one (where they stand now),
    /// so nothing moves on the screen; the cards behind it keep following their `value`.
    ///
    /// # Errors
    /// The column does not exist, or a stored key is not a key.
    pub fn place_card(
        &mut self,
        layout: &Layout,
        id: &str,
        column: &str,
        after: Option<&str>,
        before: Option<&str>,
    ) -> Result<(), String> {
        self.placement().columns().map_err(|e| e.to_string())?;
        ColumnRank.place_card(self, layout, id, column, after, before)
    }

    /// The one card that was moved by hand between `before` and `self`; `None` if no card (or more than one) was.
    pub fn moved_since(&self, before: &Board) -> Option<String> {
        self.placement().moved_since(self, before)
    }
}
