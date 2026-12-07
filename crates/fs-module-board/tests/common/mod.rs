//! Shared helpers of the integration tests.
#![allow(dead_code)]

use std::sync::Arc;

use fs_module_board::BoardRepo;
use fs_module_board::model::{Board, Column};
use fs_objects::{Store, TursoStore};

/// A board with four columns of task progress values, as the tests use it.
pub fn standard(name: &str) -> Board {
    Board::new(name, columns())
}

pub fn columns() -> Vec<Column> {
    vec![
        Column::new("todo", "To do", &["needs-action"]),
        Column::new("doing", "In progress", &["in-process"]),
        Column::new("done", "Done", &["completed"]),
        Column::new("closed", "Closed", &["failed", "cancelled"]),
    ]
}

const ME: &str = "https://local.invalid/users/owner";

/// A repository over a fresh in-memory store.
pub async fn repo() -> BoardRepo {
    let store: Arc<dyn Store> = Arc::new(
        TursoStore::open_with(":memory:", fs_objects::testing::options())
            .await
            .unwrap(),
    );
    BoardRepo::new(store, ME, fs_objects::testing::owner())
}
