//! The board of a set of cards: columns, the order of the cards in them, and a layout.
//!
//! Pattern: Value object + pure functions — a board is its own object (never a member of a card's object, so an object can be on
//! several boards). A card is a reference (kind + id). The column of a card without a place of its own comes from its `value`
//! (a column lists the values it stands for); a place in `place` wins over it. A limit on the cards of a column
//! (WIP) is only reported by the layout, never enforced: nothing is refused because a column is full.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::free::FREE;
use super::placement::{COLUMN_RANK, placement_named};
use super::{ColumnRank, Connector, ConnectorId, FreePlace, Place, Placement, Source, StoredLane};

/// One column of a board.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Column {
    /// Stable id inside the board.
    pub id: String,
    /// The name shown.
    pub name: String,
    /// The most cards the column should hold; more is reported, not refused.
    #[serde(default, rename = "wipLimit", skip_serializing_if = "Option::is_none")]
    pub wip_limit: Option<u32>,
    /// The values of [`Source::by`] whose cards stand in this column unless they were placed elsewhere.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<String>,
}

impl Column {
    /// A column for some values.
    pub fn new(id: &str, name: &str, values: &[&str]) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            wip_limit: None,
            values: values.iter().map(ToString::to_string).collect(),
        }
    }
}

/// A board.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Board {
    /// The name shown.
    pub name: String,
    /// Which objects are on it. Cards that have a place in `place` are on it too.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<Source>,
    /// The placement kind: where the cards stand (`column-rank`, see [`Placement`]). Appended field: a board without it is read as
    /// `column-rank`. Never changed after the board was made (a conversion is a command of its own, later).
    #[serde(default = "column_rank", skip_serializing_if = "is_column_rank")]
    pub placement: String,
    /// The columns, left to right.
    pub columns: Vec<Column>,
    /// The cards that were placed by hand: the card id to its column and rank key. The order in a column is the sort by key
    /// (`Board::order`), never a stored list. An old board with a list `order` is read without it (no migration).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub place: BTreeMap<String, Place>,
    /// The places of the cards of the kind `free`: the card id to its [`FreePlace`] (x, y, width, height, z; one card = one field).
    /// Appended field: a board without it is read with none.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub free: BTreeMap<String, FreePlace>,
    /// The connectors (arrows between cards): the id to the connector, one field each, whatever the placement kind is. Appended field:
    /// a board without it is read with none.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub connectors: BTreeMap<ConnectorId, Connector>,
    /// The swim lanes: the axis (`state`, `assignee` ...) to the ids of its lanes, in the order shown. Appended field: a
    /// board without it is read with no lanes (no migration).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub lanes: BTreeMap<String, Vec<String>>,
    /// The lanes as objects (`Board::lanes_of`), in the order shown. Appended field: a board without it is read with none, and the
    /// lanes stored the old way (`lanes`) stay lanes of the kind `by-field`.
    #[serde(default, rename = "laneObjects", skip_serializing_if = "Vec::is_empty")]
    pub lane_objects: Vec<StoredLane>,
}

fn column_rank() -> String {
    COLUMN_RANK.to_owned()
}

fn is_column_rank(kind: &String) -> bool {
    kind == COLUMN_RANK
}

/// A card as the layout needs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    /// The kind of the object.
    pub kind: String,
    /// Its identity in the module that owns the kind.
    pub id: String,
    /// The value of the field [`Source::by`] now.
    pub value: String,
}

/// A column with the cards in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColumnLayout {
    /// The column.
    pub column: Column,
    /// The card ids, top to bottom: the placed ones first, then the others in the order the cards were given.
    pub cards: Vec<String>,
    /// More cards than the limit says (`false` without a limit). A report, never a refusal.
    pub over_limit: bool,
}

/// The layout of a board.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    /// The columns with their cards.
    pub columns: Vec<ColumnLayout>,
}

impl Board {
    /// A board without sources, places and lanes.
    pub fn new(name: &str, columns: Vec<Column>) -> Self {
        Self {
            name: name.into(),
            sources: Vec::new(),
            placement: column_rank(),
            columns,
            place: BTreeMap::new(),
            free: BTreeMap::new(),
            connectors: BTreeMap::new(),
            lanes: BTreeMap::new(),
            lane_objects: Vec::new(),
        }
    }

    /// A board of the placement kind `free`: its cards stand at places on a canvas, it has no columns.
    pub fn free(name: &str) -> Self {
        let mut board = Self::new(name, Vec::new());
        FREE.clone_into(&mut board.placement);
        board
    }

    /// What is wrong with the board, if anything: an unknown placement kind, what its kind finds wrong (for `column-rank`: no
    /// column, a column id twice or empty, a limit of 0, a place in a column that does not exist), a lane twice or of an unknown kind.
    pub fn problem(&self) -> Option<String> {
        if self.name.trim().is_empty() {
            return Some("a board needs a name".into());
        }
        let Some(placement) = placement_named(&self.placement) else {
            return Some(format!(
                "the placement kind {:?} is not known",
                self.placement
            ));
        };
        if let Some(problem) = placement.problem(self) {
            return Some(problem);
        }
        if let Some(problem) = self.lane_problem() {
            return Some(problem);
        }
        None
    }

    /// The column a card with this value stands in without a place of its own: the first column that lists it, else
    /// the first column.
    pub fn default_column(&self, value: &str) -> Option<&Column> {
        self.columns
            .iter()
            .find(|c| c.values.iter().any(|v| v == value))
            .or_else(|| self.columns.first())
    }

    /// Take a column away; its placed cards stand where their value says again.
    pub fn remove_column(&mut self, column: &str) {
        self.columns.retain(|c| c.id != column);
        self.placement().remove_column(self, column);
    }

    /// The placement kind of the board. A kind this version does not know reads as `column-rank` (the board is refused at its next
    /// write, `Board::problem`).
    pub fn placement(&self) -> &'static dyn Placement {
        placement_named(&self.placement).unwrap_or(&ColumnRank)
    }

    /// The layout for these cards (those that are on the board; the caller picked them by source or place).
    pub fn layout(&self, cards_now: &[Card]) -> Layout {
        self.layout_by(cards_now, &|value| {
            self.default_column(value).map(|c| c.id.clone())
        })
    }

    /// [`Board::layout`] where `column_of` says in which column a card without a place stands (the column source). The counts
    /// and the over-limit mark are made from `cards_now` only, so they are what the one who was given these cards sees.
    pub fn layout_by(
        &self,
        cards_now: &[Card],
        column_of: &dyn Fn(&str) -> Option<String>,
    ) -> Layout {
        let known: BTreeMap<&str, &Card> = cards_now.iter().map(|c| (c.id.as_str(), c)).collect();
        let order = self.order();
        let placed: BTreeSet<&str> = self
            .place
            .keys()
            .map(String::as_str)
            .filter(|u| known.contains_key(u))
            .collect();
        let columns = self
            .columns
            .iter()
            .map(|column| {
                let mut cards: Vec<String> = order
                    .get(&column.id)
                    .into_iter()
                    .flatten()
                    .filter(|u| known.contains_key(u.as_str()))
                    .cloned()
                    .collect();
                cards.extend(
                    cards_now
                        .iter()
                        .filter(|card| !placed.contains(card.id.as_str()))
                        .filter(|card| column_of(&card.value).as_ref() == Some(&column.id))
                        .map(|card| card.id.clone()),
                );
                let over_limit = column.wip_limit.is_some_and(|l| cards.len() > l as usize);
                ColumnLayout {
                    column: column.clone(),
                    cards,
                    over_limit,
                }
            })
            .collect();
        Layout { columns }
    }
}
