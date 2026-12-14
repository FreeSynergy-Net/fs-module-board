//! `lane.add`, `lane.rename`, `lane.move`, `lane.remove` through the form door of the real service, with the refusals.
//!
//! Pattern: Table-driven test over the real service; the store is seeded with a board before the service starts, and read again
//! (a second connection to the same file) after a command, so "nothing is lost" is checked against what is stored.
#![cfg(unix)]

mod common;
#[allow(dead_code)] // only the seat and the page are needed here
mod rights_support;

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use fs_interfaces::module::Actor;
use fs_module_board::model::{Board, Column, LaneName, LaneRef};
use fs_module_board::{BoardRepo, Boards as _};
use fs_objects::{Store, TursoStore};
use rights_support::{Seat, page};
use tokio::task::LocalSet;

const INSTANCE: &str = "https://local.invalid/users/owner";

async fn repo(dir: &Path) -> BoardRepo {
    let options = fs_objects::OpenOptions::default().with_owner(common::owner());
    let store = TursoStore::open_with(dir.join("objects.db"), options).await;
    let store: Arc<dyn Store> = Arc::new(store.unwrap());
    BoardRepo::new(store, INSTANCE, common::owner())
}

fn lane(text: &str) -> LaneRef {
    LaneRef::parse(text).unwrap()
}

/// A board `work` with the manual lanes a (holding card1 and card2), b and c, and an old projection lane.
fn seeded() -> Board {
    let mut board = Board::new("work", vec![Column::new("todo", "To do", &[])]);
    board
        .lanes
        .insert("state".into(), vec!["needs-action".into()]);
    for id in ["a", "b", "c"] {
        board
            .add_lane(lane(id), LaneName::parse(id).unwrap(), None)
            .unwrap();
    }
    board.assign_to_lane(&lane("a"), "card1").unwrap();
    board.assign_to_lane(&lane("a"), "card2").unwrap();
    board
}

/// The store seeded with the board, then served; the seat of the owner.
async fn serve(dir: &Path) -> (Seat, tokio::sync::oneshot::Sender<()>) {
    let seed = repo(dir).await;
    let board = seeded();
    let made = seed
        .board_create("work", Vec::new(), board.columns.clone())
        .await
        .unwrap();
    seed.board_edit(made.id, made.revision(), board)
        .await
        .unwrap();
    drop(seed);
    let identity = Rc::new(RefCell::new((Actor::Person, common::owner())));
    let (socket, stop) = common::serve_as(dir, common::visible(&[]), identity).await;
    let seat = Seat::connect(&socket).await;
    let _ = seat.contract.list_request().send().promise.await;
    seat.form.hello_request().send().promise.await.unwrap();
    (seat, stop)
}

/// The refusal of a command as (problem type, words), or `Ok` with the record.
async fn run(
    seat: &Seat,
    command: &str,
    args: &[(&str, &str)],
) -> Result<String, (String, String)> {
    common::invoke_why(&seat.form, command, "work", args).await
}

/// The ids of the manual lanes in the order shown, as the service lists them.
async fn manual(seat: &Seat) -> Vec<String> {
    let rows = page(seat, "rows@1.0.0", "lanes:manual:work").await.unwrap();
    rows.into_iter().map(|(id, _)| id).collect()
}

/// What the store holds now: the stored lanes with their cards, in order.
async fn stored(dir: &Path) -> Vec<(String, String, Vec<String>)> {
    let repo = repo(dir).await;
    let boards = repo.boards().await.unwrap();
    let lanes = &boards[0].board.lane_objects;
    let lanes = lanes.iter();
    lanes
        .map(|l| (l.id.to_string(), l.name.as_str().to_owned(), l.data.clone()))
        .collect()
}

fn refused(answer: Result<String, (String, String)>) -> String {
    let (kind, words) = answer.expect_err("refused");
    assert_eq!(kind, "form-source-rejected", "{words}");
    words
}

fn go<F: std::future::Future<Output = ()>>(f: impl FnOnce(std::path::PathBuf) -> F) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let dir = tempfile::Builder::new().prefix("lc").tempdir().unwrap();
    let path = dir.path().to_path_buf();
    runtime.block_on(LocalSet::new().run_until(f(path)));
}

#[test]
fn add_puts_a_manual_lane_where_told_and_refuses_what_cannot_be() {
    go(async |dir| {
        let (seat, _stop) = serve(&dir).await;
        assert_eq!(manual(&seat).await, ["a", "b", "c"]);
        run(&seat, "lane.add", &[("id", "d"), ("name", "Review")])
            .await
            .unwrap();
        run(
            &seat,
            "lane.add",
            &[("id", "e"), ("name", "E"), ("before", "a")],
        )
        .await
        .unwrap();
        run(
            &seat,
            "lane.add",
            &[("id", "f"), ("name", "F"), ("after", "a")],
        )
        .await
        .unwrap();
        assert_eq!(manual(&seat).await, ["e", "a", "f", "b", "c", "d"]);
        let before = manual(&seat).await;
        let taken = refused(run(&seat, "lane.add", &[("id", "a"), ("name", "x")]).await);
        assert!(taken.contains("exists already"), "{taken}");
        // the id of a lane the old axes stand for is taken too
        let old = run(
            &seat,
            "lane.add",
            &[("id", "state:needs-action"), ("name", "x")],
        )
        .await;
        assert!(refused(old).contains("exists already"));
        let bad = run(&seat, "lane.add", &[("id", "a b"), ("name", "x")]).await;
        assert!(refused(bad).contains("no lane id"));
        let empty = run(&seat, "lane.add", &[("id", "g"), ("name", "  ")]).await;
        assert!(refused(empty).contains("no lane name"));
        let two = run(
            &seat,
            "lane.add",
            &[("id", "g"), ("name", "G"), ("after", "a"), ("before", "b")],
        )
        .await;
        assert!(refused(two).contains("exactly one neighbour"));
        let missing = run(&seat, "lane.add", &[("id", "g")]).await.unwrap_err();
        assert_eq!(missing.0, "form-source-bad-arguments");
        let nowhere = run(
            &seat,
            "lane.add",
            &[("id", "g"), ("name", "G"), ("after", "nope")],
        )
        .await;
        assert!(refused(nowhere).contains("no lane \"nope\""));
        assert_eq!(manual(&seat).await, before, "refused: nothing changed");
        let number = run(
            &seat,
            "lane.add",
            &[("id", "g"), ("name", "G"), ("index", "1")],
        )
        .await;
        assert_eq!(number.unwrap_err().0, "form-source-bad-arguments");
    });
}

#[test]
fn rename_and_move_keep_the_identity_and_the_cards() {
    go(async |dir| {
        let (seat, _stop) = serve(&dir).await;
        run(
            &seat,
            "lane.rename",
            &[("lane", "a"), ("name", "  First  ")],
        )
        .await
        .unwrap();
        run(&seat, "lane.move", &[("lane", "a"), ("after", "c")])
            .await
            .unwrap();
        run(&seat, "lane.move", &[("lane", "c"), ("before", "b")])
            .await
            .unwrap();
        assert_eq!(manual(&seat).await, ["c", "b", "a"]);
        let held = vec!["card1".to_owned(), "card2".to_owned()];
        let lanes = stored(&dir).await;
        assert_eq!(lanes[2], ("a".to_owned(), "First".to_owned(), held));
        let unknown = run(&seat, "lane.rename", &[("lane", "zz"), ("name", "x")]).await;
        assert!(refused(unknown).contains("no lane \"zz\""));
        let empty = run(&seat, "lane.rename", &[("lane", "a"), ("name", "")]).await;
        assert!(refused(empty).contains("no lane name"));
        let alone = run(&seat, "lane.move", &[("lane", "a")]).await;
        assert!(refused(alone).contains("exactly one neighbour"));
        let itself = run(&seat, "lane.move", &[("lane", "a"), ("after", "a")]).await;
        assert!(refused(itself).contains("its own neighbour"));
        let projection = run(
            &seat,
            "lane.rename",
            &[("lane", "state:needs-action"), ("name", "x")],
        )
        .await;
        assert!(refused(projection).contains("projection of a field value"));
        assert_eq!(manual(&seat).await, ["c", "b", "a"]);
        assert_eq!(stored(&dir).await.len(), 3);
    });
}

#[test]
fn remove_of_a_lane_with_cards_needs_a_target_and_loses_nothing() {
    go(async |dir| {
        let (seat, _stop) = serve(&dir).await;
        let before = stored(&dir).await;
        let none = run(&seat, "lane.remove", &[("lane", "a")]).await;
        let words = refused(none);
        assert!(
            words.contains("holds 2 card(s)") && words.contains("`target`"),
            "{words}"
        );
        let itself = run(&seat, "lane.remove", &[("lane", "a"), ("target", "a")]).await;
        assert!(refused(itself).contains("its own"));
        let nowhere = run(&seat, "lane.remove", &[("lane", "a"), ("target", "zz")]).await;
        assert!(refused(nowhere).contains("no lane \"zz\""));
        let projection = run(&seat, "lane.remove", &[("lane", "state:needs-action")]).await;
        assert!(refused(projection).contains("projection"));
        assert_eq!(stored(&dir).await, before, "refused: nothing lost");
        run(&seat, "lane.remove", &[("lane", "a"), ("target", "c")])
            .await
            .unwrap();
        assert_eq!(manual(&seat).await, ["b", "c"]);
        let lanes = stored(&dir).await;
        assert_eq!(
            lanes[1].2,
            ["card1", "card2"],
            "the cards moved to the target"
        );
        // a lane without cards goes without a target
        run(&seat, "lane.remove", &[("lane", "b")]).await.unwrap();
        assert_eq!(manual(&seat).await, ["c"]);
    });
}
