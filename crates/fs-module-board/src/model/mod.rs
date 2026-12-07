//! The board and what it is made of.
//!
//! Pattern: Facade (declarations) — value objects, one concept per file.

mod board;
mod place;
mod source;

pub use board::{Board, Card, Column, ColumnLayout, Layout};
pub use place::Place;
pub use source::{Filter, Source};
