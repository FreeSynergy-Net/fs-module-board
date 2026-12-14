//! The board and what it is made of.
//!
//! Pattern: Facade (declarations) — value objects, one concept per file.

mod board;
mod lane;
mod lane_membership;
mod lane_ops;
mod lane_ref;
mod place;
mod source;

pub use board::{Board, Card, Column, ColumnLayout, Layout};
pub use lane::{Lane, LaneRefusal, StoredLane};
pub use lane_membership::{BY_FIELD, MANUAL, Membership, MembershipKind, kind_named};
pub use lane_ops::Neighbour;
pub use lane_ref::{LaneName, LaneRef};
pub use place::Place;
pub use source::{Filter, Source};
