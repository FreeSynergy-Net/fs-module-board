//! The hand order of the cards of a board: one place per card (column and rank key), never a list per column.
//!
//! Pattern: Strategy (the kind `column-rank` of [`Placement`]) over value objects. A place is a field of the board (a card = one
//! field), so two people who move different cards merge field by field. The key is text made by `fs-lib-rank` (fractional index):
//! a card put between two neighbours gets a key between theirs and no other card is written. Reading sorts by `(key, id)`; two
//! equal keys are decided by the id, there is no renumbering. The cards that were never placed stand after the placed ones, by their
//! `value` (see `Board::layout`). The methods of `Board` that move cards (`move_card`, `place_card` ...) ask this object.

use std::any::Any;
use std::collections::BTreeSet;

use super::placement::{COLUMN_RANK, Given, PlaceRefusal, PlaceValue, Placement};
use super::{Board, Place};

/// Today's placement: a column and a rank key per card.
#[derive(Clone, Copy, Debug, Default)]
pub struct ColumnRank;

impl PlaceValue for Place {
    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl Placement for ColumnRank {
    fn kind(&self) -> &'static str {
        COLUMN_RANK
    }

    fn problem(&self, board: &Board) -> Option<String> {
        if board.columns.is_empty() {
            return Some("a board needs at least one column".into());
        }
        let mut ids = BTreeSet::new();
        for c in &board.columns {
            if c.id.trim().is_empty() || !ids.insert(c.id.as_str()) {
                return Some(format!("column id {:?} is empty or used twice", c.id));
            }
            if c.wip_limit == Some(0) {
                return Some(format!(
                    "column {:?}: a limit of 0 means no card at all; leave it out for no limit",
                    c.id
                ));
            }
        }
        board.place.values().find_map(|place| {
            let column = &place.column;
            (!ids.contains(column.as_str()))
                .then(|| format!("cards are placed in the column {column:?}, which does not exist"))
        })
    }

    fn lanes(&self) -> Result<(), PlaceRefusal> {
        Ok(())
    }

    fn columns(&self) -> Result<(), PlaceRefusal> {
        Ok(())
    }

    fn value_from(&self, _given: &Given) -> Result<Box<dyn PlaceValue>, PlaceRefusal> {
        Err(PlaceRefusal::WrongKind {
            board: COLUMN_RANK.to_owned(),
            why: "a card of a column board is moved with card.move",
        })
    }

    fn set(
        &self,
        board: &mut Board,
        card: &str,
        value: &dyn PlaceValue,
    ) -> Result<(), PlaceRefusal> {
        let Some(place) = value.as_any().downcast_ref::<Place>() else {
            return Err(PlaceRefusal::WrongKind {
                board: COLUMN_RANK.to_owned(),
                why: "it places a card by column and rank key",
            });
        };
        if !board.columns.iter().any(|c| c.id == place.column) {
            return Err(PlaceRefusal::ColumnUnknown(place.column.clone()));
        }
        board.place.insert(card.to_owned(), place.clone());
        Ok(())
    }

    fn is_placed(&self, board: &Board, card: &str) -> bool {
        board.place.contains_key(card)
    }

    fn placed(&self, board: &Board) -> Vec<String> {
        board.place.keys().cloned().collect()
    }

    fn moved_since(&self, board: &Board, before: &Board) -> Option<String> {
        self.moved_card(board, before).cloned()
    }

    fn remove_column(&self, board: &mut Board, column: &str) {
        board.place.retain(|_, p| p.column != column);
    }
}
