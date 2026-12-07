//! The columns a new board starts with when none are named.
//!
//! Pattern: Strategy in a table — one object per pair (kind, field `by`); a pair without one has no standard columns. A new pair
//! is a new object and one line of [`STANDARD`].

use fs_module_board::model::{Column, Source};

/// Pattern: Strategy — the standard columns of one kind arranged by one field.
trait StandardColumns: Sync {
    /// The kind and the field `by` these columns are for.
    fn serves(&self) -> (&'static str, &'static str);
    /// The columns, left to right.
    fn columns(&self) -> Vec<Column>;
}

/// Tasks by `progress` (the JSCalendar values): to do, in progress, done, closed.
struct TaskProgress;

impl StandardColumns for TaskProgress {
    fn serves(&self) -> (&'static str, &'static str) {
        ("Task", "progress")
    }

    fn columns(&self) -> Vec<Column> {
        vec![
            Column::new("todo", "To do", &["needs-action"]),
            Column::new("doing", "In progress", &["in-process"]),
            Column::new("done", "Done", &["completed"]),
            Column::new("closed", "Closed", &["failed", "cancelled"]),
        ]
    }
}

/// The ONE table.
const STANDARD: [&dyn StandardColumns; 1] = [&TaskProgress];

/// The standard columns for `source`, or why the caller has to name them.
pub(crate) fn standard_columns(source: &Source) -> Result<Vec<Column>, String> {
    let wanted = (source.kind.as_str(), source.by.as_str());
    let found = STANDARD.into_iter().find(|s| s.serves() == wanted);
    found.map(StandardColumns::columns).ok_or_else(|| {
        format!(
            "there are no standard columns for the kind {:?} by {:?}: name the columns",
            source.kind, source.by
        )
    })
}
