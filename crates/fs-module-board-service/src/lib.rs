//! `fs-module-board-service`: the board module as a service — one process per person, the contract `board.capnp` (`Boards`) and
//! the form `cards-in-columns` on a Unix socket through fs-rpc, over the store of `fs-module-board`.
//!
//! The actor of a request is the user of the connection, never a field of a message. A card is a reference; its fields are read from
//! the owner module of its kind with the context of the asker (`cards`).
//!
//! Pattern: Facade — this file only declares modules and re-exports.

#![deny(missing_docs)]
#![warn(clippy::pedantic)]
// The generated `Server` traits are async for every method, also those that never wait.
#![allow(clippy::missing_errors_doc, clippy::unused_async_trait_impl)]

mod args;
mod boards;
mod cards;
mod catalog_file;
mod changes;
mod clock;
mod commands;
mod commands_board;
mod commands_card;
mod commands_column;
mod commands_connector;
mod commands_lane;
mod commands_place;
mod core;
mod core_conv;
mod declared;
mod describe;
mod errors;
mod feed;
mod forms;
mod lanes;
mod pages;
mod placement_rows;
mod read;
mod root;
mod rules;
mod sample;
mod serve;
mod source;
mod wire;

pub use cards::{Cards, TaskCards};
pub use catalog_file::{read_type_catalog, type_catalog_bytes};
pub use commands::command_ids;
pub use core::BoardCore;
pub use describe::BoardType;
pub use forms::{FORM_CARDS, FORM_ROWS, LEVEL, PROVIDER};
pub use root::{Board, BoardRunDoor, actor_of};
pub use rules::BoardRules;
pub use serve::{PROGRAM, serve_command, serve_with};
