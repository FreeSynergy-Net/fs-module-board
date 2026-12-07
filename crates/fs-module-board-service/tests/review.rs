//! The two defects the review of B-5 found: standard columns of the wrong field, and a move told as a change of the board.
//!
//! Pattern: Test Fixture over the real service with a fake card source.
#![cfg(unix)]

mod common;

use fs_interfaces::board_capnp::boards;
use fs_interfaces::formsource_capnp::form_source;
use tokio::task::LocalSet;

#[tokio::test(flavor = "current_thread")]
async fn tasks_by_priority_have_no_standard_columns() {
    let dir = tempfile::Builder::new().prefix("fs").tempdir().unwrap();
    LocalSet::new()
        .run_until(async {
            let (socket, _stop) = common::serve(dir.path(), common::visible(&[])).await;
            let contract = fs_rpc::connect::<boards::Client>(&socket).await.unwrap();
            let mut request = contract.client.create_request();
            {
                let mut p = request.get();
                p.set_name("by priority");
                let mut source = p.init_sources(1).get(0);
                source.set_kind("Task");
                source.set_by("priority");
            }
            let why = request.send().promise.await.map(|_| ()).unwrap_err();
            assert!(why.to_string().contains("name the columns"), "{why}");

            let form = fs_rpc::connect::<form_source::Client>(&socket)
                .await
                .unwrap();
            let args = [("name", "p"), ("kind", "Task"), ("by", "priority")];
            let why = common::invoke(&form.client, "board.create", "", &args)
                .await
                .unwrap_err();
            assert_eq!(why, "form-source-rejected");
        })
        .await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_move_is_a_change_of_the_moved_card() {
    let dir = tempfile::Builder::new().prefix("fs").tempdir().unwrap();
    LocalSet::new()
        .run_until(async {
            let source = common::visible(&["a", "b", "c"]);
            let (socket, _stop) = common::serve(dir.path(), source).await;
            let contract = fs_rpc::connect::<boards::Client>(&socket).await.unwrap();
            common::create(&contract.client, "work", &["Task"])
                .await
                .unwrap();
            let form = fs_rpc::connect::<form_source::Client>(&socket)
                .await
                .unwrap();
            // below two cards without a place: they are given one, the change is still about `c`
            let args = [("board", "work"), ("column", "todo"), ("after", "b")];
            let moved = common::invoke(&form.client, "card.move", "c", &args).await;
            assert_eq!(moved.as_deref(), Ok("c"));
            // the same again changes no position, it is still a change of `c`
            let again = common::invoke(&form.client, "card.move", "c", &args).await;
            assert_eq!(again.as_deref(), Ok("c"));
        })
        .await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_board_created_with_a_keyword_stores_the_filter() {
    let dir = tempfile::Builder::new().prefix("fs").tempdir().unwrap();
    LocalSet::new()
        .run_until(async {
            let (socket, _stop) = common::serve(dir.path(), common::visible(&[])).await;
            let form = fs_rpc::connect::<form_source::Client>(&socket)
                .await
                .unwrap();
            let args = [
                ("name", "g"),
                ("kind", "Task"),
                ("by", "progress"),
                ("keyword", "garden"),
            ];
            let made = common::invoke(&form.client, "board.create", "", &args).await;
            assert!(made.is_ok(), "{made:?}");
            let contract = fs_rpc::connect::<boards::Client>(&socket).await.unwrap();
            let answer = contract.client.list_request().send().promise.await.unwrap();
            let board = answer.get().unwrap().get_boards().unwrap().get(0);
            let filter = board.get_sources().unwrap().get(0).get_filter().unwrap();
            assert_eq!(filter.get_kind().unwrap(), "task.keyword");
            let args = filter.get_args().unwrap();
            assert_eq!(args.len(), 1);
            assert_eq!(args.get(0).get_path().unwrap(), "keyword");
            assert_eq!(args.get(0).get_text().unwrap(), "garden");
        })
        .await;
}
