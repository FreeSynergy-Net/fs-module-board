//! The store-backed board repository.
//!
//! Pattern: Facade (declarations) — `BoardRepo` is the one entry point.

mod backend;
mod boards;
mod command_note;
mod handle;
mod history;
mod unit;

pub use handle::BoardRepo;
