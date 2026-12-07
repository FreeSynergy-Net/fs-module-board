//! The column source `list`: the columns the board stores, each with its values.
//!
//! Pattern: Strategy (`ColumnSource`).

use fs_interfaces::board::{Column, ColumnAsk, ColumnSource};
use fs_interfaces::object::{Keyed, Reply};

/// The board's own columns.
pub(crate) struct ListColumns;

impl Keyed for ListColumns {
    fn key(&self) -> &'static str {
        "list"
    }
}

impl ColumnSource for ListColumns {
    fn columns<'a>(&'a self, ask: ColumnAsk<'a>) -> Reply<'a, Vec<Column>> {
        Box::pin(async move { Ok(ask.stored.to_vec()) })
    }

    /// The first column that lists the value, else the first column.
    fn column_of<'a>(&self, columns: &'a [Column], value: &str) -> Option<&'a Column> {
        columns
            .iter()
            .find(|c| c.values.iter().any(|v| v == value))
            .or_else(|| columns.first())
    }
}
