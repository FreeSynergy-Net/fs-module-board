//! A card is what its source gives the asker: a hidden card keeps its place and is not named, counted or movable; an id the
//! source does not know is refused.
//!
//! Pattern: Test Fixture over the real service with a fake card source.
#![cfg(unix)]

mod common;

use fs_interfaces::board_capnp::boards;
use tokio::task::LocalSet;

async fn placed(contract: &boards::Client) -> Vec<String> {
    let list = contract.list_request().send().promise.await.unwrap();
    let board = list.get().unwrap().get_boards().unwrap().get(0);
    let mut out = Vec::new();
    for place in board.get_order().unwrap() {
        for card in place.get_cards().unwrap() {
            out.push(card.get_id().unwrap().to_string().unwrap());
        }
    }
    out
}

/// `editColumns` with one column `todo` (limit 2) and the order the caller can see.
async fn write_back(contract: &boards::Client, id: [u8; 16], order: &[&str]) -> capnp::Result<()> {
    let list = contract.list_request().send().promise.await?;
    let board = list.get()?.get_boards()?.get(0);
    let mut edit = contract.edit_columns_request();
    {
        let mut p = edit.get();
        fs_rpc::write_uuid(p.reborrow().init_id(), Some(uuid::Uuid::from_bytes(id)));
        p.set_revision(board.get_revision());
        let columns = board.get_columns()?;
        p.set_columns(columns)?;
        p.reborrow().get_columns()?.get(0).set_limit(2);
        let mut place = p.init_order(1).get(0);
        place.set_column("todo");
        let mut cards = place.init_cards(u32::try_from(order.len()).unwrap());
        for (i, uid) in (0u32..).zip(order) {
            let mut c = cards.reborrow().get(i);
            c.set_kind("Task");
            c.set_id(uid);
        }
    }
    edit.send().promise.await?;
    Ok(())
}

#[tokio::test(flavor = "current_thread")]
async fn a_hidden_card_keeps_its_place_and_an_unknown_id_is_refused() {
    let dir = tempfile::Builder::new().prefix("fs").tempdir().unwrap();
    LocalSet::new()
        .run_until(async {
            let source = common::visible(&["a", "b", "c"]);
            let (socket, _stop) = common::serve(dir.path(), source.clone()).await;
            let contract = fs_rpc::connect::<boards::Client>(&socket).await.unwrap();
            let contract = &contract.client;
            let id = common::board_with(contract, &["a", "b", "c"]).await;

            source.borrow_mut().remove("b");
            assert_eq!(placed(contract).await, ["a", "c"], "b is not named");
            // a move by somebody who does not see b: index counts the seen cards
            let mut request = contract.move_card_request();
            {
                let mut p = request.get();
                fs_rpc::write_uuid(p.reborrow().init_id(), Some(uuid::Uuid::from_bytes(id)));
                let mut card = p.reborrow().init_card();
                card.set_kind("Task");
                card.set_id("c");
                p.set_column("todo");
                p.set_index(0);
            }
            request.send().promise.await.unwrap();
            write_back(contract, id, &["a", "c"]).await.unwrap();
            let (shown, over) = common::first_column(contract, id).await;
            assert_eq!(shown, ["a", "c"]);
            assert!(!over, "the limit 2 counts the seen cards only");

            for (kind, card) in [("Task", "b"), ("Task", "any text"), ("Event", "a")] {
                let why = common::move_card(contract, id, (kind, card), "todo")
                    .await
                    .unwrap_err();
                assert!(why.to_string().contains("rejected:"), "{why}");
            }
            let why = write_back(contract, id, &["a", "b"]).await.unwrap_err();
            assert!(why.to_string().contains("rejected:"), "{why}");

            source.borrow_mut().insert("b".into());
            let (shown, over) = common::first_column(contract, id).await;
            assert_eq!(shown.len(), 3, "{shown:?}");
            assert!(shown.contains(&"b".to_owned()) && over);
            assert!(
                placed(contract).await.contains(&"b".to_owned()),
                "b kept its place"
            );
        })
        .await;
}
