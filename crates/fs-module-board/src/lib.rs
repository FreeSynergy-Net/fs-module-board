//! Module `board`: a stored arrangement of references to objects in columns and lanes, with the hand order and the limits.
//!
//! A board is never a container: a card stays in the module that owns it and can be on any number of boards. This crate does not
//! read cards; the caller hands them in ([`model::Card`]).
//!
//! Pattern: Facade — this file only declares modules and re-exports the public API.

#![deny(missing_docs)]
#![warn(clippy::pedantic)]
#![allow(clippy::missing_errors_doc, clippy::must_use_candidate)]

mod error;
mod interface;
pub mod model;
mod repo;
mod revision;

pub use error::{Error, Result};
pub use interface::{BoardEntry, Boards};
pub use repo::BoardRepo;
pub use revision::Revision;
