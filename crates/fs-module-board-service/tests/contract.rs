//! The contract `board.capnp` on the socket: one source only, the limit (0 = none), a card of the right kind.
//!
//! Pattern: Test Fixture over the real service.
#![cfg(unix)]

mod common;

use fs_interfaces::board_capnp::boards;
use tokio::task::LocalSet;

#[tokio::test(flavor = "current_thread")]
async fn sources_limits_and_kinds() {
    let dir = tempfile::Builder::new().prefix("fs").tempdir().unwrap();
    LocalSet::new()
        .run_until(async {
            let source = common::visible(&["a", "b"]);
            let (socket, _stop) = common::serve(dir.path(), source).await;
            let contract = fs_rpc::connect::<boards::Client>(&socket).await.unwrap();
            let contract = &contract.client;
            for kinds in [&[][..], &["Task", "Event"][..]] {
                let why = common::create(contract, "x", kinds).await.unwrap_err();
                assert!(why.to_string().contains("exactly one source"), "{why}");
            }
            let why = common::create(contract, "x", &["Event"]).await.unwrap_err();
            assert!(why.to_string().contains("no standard columns"), "{why}");

            let id = common::board_with(contract, &["a", "b"]).await;
            let why = common::move_card(contract, id, ("Event", "e"), "todo")
                .await
                .unwrap_err();
            assert!(why.to_string().contains("rejected:"), "{why}");

            // limit 1 is stored and reported over; limit 0 comes back as no limit
            for (limit, over) in [(1, true), (0, false)] {
                let list = contract.list_request().send().promise.await.unwrap();
                let board = list.get().unwrap().get_boards().unwrap().get(0);
                let mut edit = contract.edit_columns_request();
                {
                    let mut p = edit.get();
                    fs_rpc::write_uuid(p.reborrow().init_id(), Some(uuid::Uuid::from_bytes(id)));
                    p.set_revision(board.get_revision());
                    let mut column = p.reborrow().init_columns(1).get(0);
                    column.set_id("todo");
                    column.set_name("To do");
                    column.set_limit(limit);
                    p.set_order(board.get_order().unwrap()).unwrap();
                }
                edit.send().promise.await.unwrap();
                let mut layout = contract.layout_request();
                fs_rpc::write_uuid(layout.get().init_id(), Some(uuid::Uuid::from_bytes(id)));
                let layout = layout.send().promise.await.unwrap();
                let column = layout.get().unwrap().get_layout().unwrap();
                let column = column.get_columns().unwrap().get(0);
                assert_eq!(column.get_column().unwrap().get_limit(), limit);
                assert_eq!(column.get_over_limit(), over);
                assert_eq!(column.get_cards().unwrap().len(), 2);
            }
        })
        .await;
}
