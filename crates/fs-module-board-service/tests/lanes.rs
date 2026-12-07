//! The lane lists of the axes, and what each asker gets of them.
//!
//! Pattern: Table-driven test over the real service with the fake card source.
#![cfg(unix)]

mod common;
#[allow(dead_code)] // only the seats and the pages are needed here
mod rights_support;

use fs_interfaces::module::Actor;
use rights_support::{Seat, World, page};
use tokio::task::LocalSet;

async fn ids(seat: &Seat, scope: &str) -> Option<Vec<String>> {
    let rows = page(seat, "rows@1.0.0", scope).await.ok()?;
    Some(rows.into_iter().map(|(id, _)| id).collect())
}

#[test]
fn each_axis_lists_its_lanes_per_asker() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let dir = tempfile::Builder::new().prefix("la").tempdir().unwrap();
    runtime.block_on(LocalSet::new().run_until(async {
        let world = World::new(dir.path()).await;
        let owner = world.owner().await;
        let states = [
            "needs-action",
            "in-process",
            "completed",
            "failed",
            "cancelled",
        ];
        assert_eq!(ids(&owner, "lanes:state:work").await.unwrap(), states);
        assert_eq!(ids(&owner, "lanes:lane").await.unwrap(), ["work"]);
        assert_eq!(ids(&owner, "lanes:assignee:work").await.unwrap().len(), 0);
        assert_eq!(ids(&owner, "lanes:column:work").await.unwrap().len(), 4);
        assert!(ids(&owner, "lanes:column").await.is_none());
        assert!(ids(&owner, "lanes:colour").await.is_none());

        let stranger = world.seat(Actor::Person, common::other()).await;
        for scope in ["lanes:state", "lanes:assignee", "lanes:lane"] {
            assert_eq!(ids(&stranger, scope).await.unwrap().len(), 0, "{scope}");
        }
        assert!(ids(&stranger, "lanes:state:work").await.is_none());
    }));
}
