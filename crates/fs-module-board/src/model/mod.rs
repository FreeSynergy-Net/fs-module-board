//! The board and what it is made of.
//!
//! Pattern: Facade (declarations) — value objects, one concept per file.

mod board;
mod column_rank;
mod column_rank_ops;
mod connector;
mod connector_ops;
mod free;
mod geometry;
mod lane;
mod lane_membership;
mod lane_ops;
mod lane_ref;
mod place;
mod placement;
mod source;

pub use board::{Board, Card, Column, ColumnLayout, Layout};
pub use column_rank::ColumnRank;
pub use connector::{
    Connector, ConnectorId, ConnectorRefusal, ConnectorView, DEFAULT_STYLE, End, StyleName,
};
pub use connector_ops::ConnectorChange;
pub use free::{FREE, Free, FreePlace, FreeValue};
pub use geometry::{Extent, GeometryProblem, Point};
pub use lane::{Lane, LaneRefusal, StoredLane};
pub use lane_membership::{BY_FIELD, MANUAL, Membership, MembershipKind, kind_named};
pub use lane_ops::Neighbour;
pub use lane_ref::{LaneName, LaneRef};
pub use place::Place;
pub use placement::{
    COLUMN_RANK, Given, PlaceRefusal, PlaceValue, Placement, placement_kinds, placement_named,
};
pub use source::{Filter, Source};
