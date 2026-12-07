//! Shared helpers of the integration tests.

use std::sync::Arc;

use fs_module_board::BoardRepo;
use fs_objects::{Store, TursoStore};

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
