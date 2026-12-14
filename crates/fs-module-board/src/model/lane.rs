//! The lane of a board as an object.
//!
//! Pattern: Value object over a Strategy — a lane is its identity ([`LaneRef`], stable), the board it belongs to, its name, its
//! place in the board and the [`Membership`] that says which cards stand in it. It is a kind of the board's place standard: the
//! old projection over a field value is the kind `by-field`, so an old board reads the same lanes. The colour and the working
//! factor of a lane are settings of its own profile (not here).

use fs_objects::ObjectId;
use serde::{Deserialize, Serialize};

use super::lane_membership::{Membership, kind_named};
use super::{LaneName, LaneRef};

/// A lane with its membership opened.
#[derive(Debug)]
pub struct Lane {
    /// The identity; never changes by a rename or a move.
    pub reference: LaneRef,
    /// The board the lane belongs to.
    pub board: ObjectId,
    /// The name shown.
    pub name: LaneName,
    /// The place in the board, 0 first.
    pub order: usize,
    /// Which cards stand in it.
    pub membership: Box<dyn Membership>,
}

/// A lane as the board stores it (the kind by name, what the kind keeps as text). The place is the place in the stored list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredLane {
    /// The identity.
    pub id: LaneRef,
    /// The name shown.
    pub name: LaneName,
    /// The membership kind (`manual`, `by-field`).
    pub membership: String,
    /// What the kind keeps (for `manual`: the card ids).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub data: Vec<String>,
}

impl StoredLane {
    /// A lane of the kind `manual` without cards.
    pub fn manual(id: LaneRef, name: LaneName) -> Self {
        Self {
            id,
            name,
            membership: super::lane_membership::MANUAL.to_owned(),
            data: Vec::new(),
        }
    }

    /// The membership of the lane, opened.
    ///
    /// # Errors
    /// The kind is not known to this version.
    pub fn membership_of(&self) -> Result<Box<dyn Membership>, LaneRefusal> {
        kind_named(&self.membership)
            .map(|kind| kind.open(&self.data))
            .ok_or_else(|| LaneRefusal::UnknownKind(self.membership.clone()))
    }

    /// The lane with its membership opened, or `None` for a kind this version does not know.
    pub fn open(&self, board: ObjectId, order: usize) -> Option<Lane> {
        Some(Lane {
            reference: self.id.clone(),
            board,
            name: self.name.clone(),
            order,
            membership: self.membership_of().ok()?,
        })
    }
}

/// Why a command on lanes says no. Each text names what is wrong or missing; nothing was changed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum LaneRefusal {
    /// The text is no lane identity.
    #[error("{0:?} is no lane id (1 to 128 characters, no space or control character)")]
    BadRef(String),
    /// The text is no lane name.
    #[error("{0:?} is no lane name (1 to 200 characters, no control character)")]
    BadName(String),
    /// A lane with this identity exists.
    #[error("the lane \"{0}\" exists already")]
    Taken(LaneRef),
    /// No lane with this identity.
    #[error("no lane \"{0}\"")]
    Unknown(LaneRef),
    /// The lane is a projection of a field: its values make it, no command changes it.
    #[error("the lane \"{0}\" is the projection of a field value: it is not changed by a command")]
    Projection(LaneRef),
    /// The lane holds cards and no target was named.
    #[error(
        "the lane \"{lane}\" holds {items} card(s): name the lane they move to (`target`); nothing was changed"
    )]
    NeedsTarget {
        /// The lane that was to go.
        lane: LaneRef,
        /// How many cards it holds.
        items: usize,
    },
    /// The target is the lane itself.
    #[error("the lane \"{0}\" cannot be its own neighbour or target")]
    SameLane(LaneRef),
    /// The target cannot hold cards by itself.
    #[error("the lane \"{0}\" cannot take cards: it is no manual lane")]
    TargetCannotTake(LaneRef),
    /// A move needs exactly one neighbour.
    #[error("name exactly one neighbour lane: `after` or `before`")]
    NeedsNeighbour,
    /// A lane of a kind this version does not know.
    #[error("the lane kind {0:?} is not known")]
    UnknownKind(String),
    /// The placement kind of the board has no lanes.
    #[error("{}: {}", .0.code(), .0)]
    Placement(#[from] super::PlaceRefusal),
}
