//! `editColumns` over the socket: a change of columns can be taken back, unless it removed one.
//!
//! Pattern: Scenario test (given two edits of a board, when each is taken back, then only the one that removed nothing is).
#![cfg(unix)]
#![allow(dead_code)] // the shared fixtures hold more than this file uses

mod common;
mod rights_support;

use rights_support::{World, columns_of, edit_columns, newest_change, revert};
use tokio::task::LocalSet;

#[tokio::test(flavor = "current_thread")]
async fn removing_a_column_is_not_taken_back() {
    let dir = tempfile::Builder::new().prefix("rv").tempdir().unwrap();
    LocalSet::new()
        .run_until(Box::pin(async {
            let world = World::new(dir.path()).await;
            let owner = world.owner().await;
            let all = columns_of(&owner, world.id).await.unwrap();

            // nothing removed: taken back
            edit_columns(&owner, &owner, world.id, all).await.unwrap();
            let kept = newest_change(&owner).await;
            assert_eq!(revert(&owner, &kept).await, Ok(()));

            edit_columns(&owner, &owner, world.id, 1).await.unwrap();
            let removed = newest_change(&owner).await;
            assert_ne!(removed, kept);
            assert!(revert(&owner, &removed).await.is_err());
            assert_eq!(columns_of(&owner, world.id).await.unwrap(), 1);
        }))
        .await;
}
