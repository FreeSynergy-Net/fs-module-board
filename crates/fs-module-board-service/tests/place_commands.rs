//! `board.place.set` and the connector commands through the form door of the real service, with the refusals.
//!
//! Pattern: Table-driven test over the real service; the store is seeded with a free board and a column board before the service
//! starts, and read again (a second connection to the same file) after a command, so "only that card is written" is checked
//! against what is stored.
#![cfg(unix)]

mod common;
#[allow(dead_code)] // only the seat is needed here
mod rights_support;

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use fs_interfaces::module::Actor;
use fs_module_board::model::{Board, Column, Source};
use fs_module_board::{BoardRepo, Boards as _};
use fs_objects::{Store, TursoStore};
use rights_support::Seat;
use tokio::task::LocalSet;

const INSTANCE: &str = "https://local.invalid/users/owner";

async fn repo(dir: &Path) -> BoardRepo {
    let options = fs_objects::OpenOptions::default().with_owner(common::owner());
    let store = TursoStore::open_with(dir.join("objects.db"), options).await;
    let store: Arc<dyn Store> = Arc::new(store.unwrap());
    BoardRepo::new(store, INSTANCE, common::owner())
}

fn tasks() -> Vec<Source> {
    let task = Source {
        kind: "Task".into(),
        filter: None,
        by: "progress".into(),
    };
    vec![task]
}

/// The board `wb` of the kind `free` and the board `cols` with columns, both over the tasks a, b, c.
async fn serve(dir: &Path) -> (Seat, tokio::sync::oneshot::Sender<()>) {
    let seed = repo(dir).await;
    let mut free = Board::free("wb");
    free.sources = tasks();
    seed.board_add(free).await.unwrap();
    let mut cols = Board::new(
        "cols",
        vec![Column::new("todo", "To do", &["needs-action"])],
    );
    cols.sources = tasks();
    seed.board_add(cols).await.unwrap();
    drop(seed);
    let identity = Rc::new(RefCell::new((Actor::Person, common::owner())));
    let source = common::visible(&["a", "b", "c"]);
    let (socket, stop) = common::serve_as(dir, source, identity).await;
    let seat = Seat::connect(&socket).await;
    let _ = seat.contract.list_request().send().promise.await;
    seat.form.hello_request().send().promise.await.unwrap();
    (seat, stop)
}

async fn run(
    seat: &Seat,
    command: &str,
    record: &str,
    args: &[(&str, &str)],
) -> Result<String, (String, String)> {
    common::invoke_why(&seat.form, command, record, args).await
}

async fn stored(dir: &Path, name: &str) -> Board {
    let boards = repo(dir).await.boards().await.unwrap();
    boards
        .into_iter()
        .find(|b| b.board.name == name)
        .unwrap()
        .board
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
    let dir = tempfile::Builder::new().prefix("pc").tempdir().unwrap();
    let path = dir.path().to_path_buf();
    runtime.block_on(LocalSet::new().run_until(f(path)));
}

const PLACE: [(&str, &str); 5] = [
    ("board", "wb"),
    ("x", "12.5"),
    ("y", "-4"),
    ("width", "30"),
    ("height", "20"),
];

#[test]
fn place_set_writes_the_place_of_one_card_and_refuses_what_cannot_be() {
    go(async |dir| {
        let (seat, _stop) = serve(&dir).await;
        run(&seat, "board.place.set", "a", &PLACE).await.unwrap();
        run(&seat, "board.place.set", "b", &PLACE).await.unwrap();
        let before = stored(&dir, "wb").await;
        assert_eq!(before.free.len(), 2);
        // moving a leaves b alone; front brings a over b
        let mut moved = PLACE.to_vec();
        moved.extend([("front", "true")]);
        moved[1] = ("x", "99");
        run(&seat, "board.place.set", "a", &moved).await.unwrap();
        let after = stored(&dir, "wb").await;
        assert_eq!(after.free["b"], before.free["b"]);
        assert_ne!(after.free["a"], before.free["a"]);
        assert!(after.free["a"].z() > after.free["b"].z());
        // refused, typed, and nothing changed
        let mut flat = PLACE.to_vec();
        flat[3] = ("width", "0");
        let why = refused(run(&seat, "board.place.set", "a", &flat).await);
        assert!(why.starts_with("size-not-positive:"), "{why}");
        let mut word = PLACE.to_vec();
        word[1] = ("x", "left");
        assert!(
            refused(run(&seat, "board.place.set", "a", &word).await).starts_with("not-a-number:")
        );
        let few = [("board", "wb"), ("x", "1")];
        let missing = run(&seat, "board.place.set", "a", &few).await.unwrap_err();
        assert_eq!(missing.0, "form-source-bad-arguments");
        assert!(missing.1.starts_with("argument-missing:"), "{}", missing.1);
        let gone = run(&seat, "board.place.set", "zz", &PLACE)
            .await
            .unwrap_err();
        assert_eq!(gone.0, "form-source-unknown-record");
        assert_eq!(stored(&dir, "wb").await, after, "refused: nothing changed");
    });
}

#[test]
fn place_set_on_a_column_board_and_card_move_on_a_free_board_are_refused_typed() {
    go(async |dir| {
        let (seat, _stop) = serve(&dir).await;
        let mut args = PLACE.to_vec();
        args[0] = ("board", "cols");
        let why = refused(run(&seat, "board.place.set", "a", &args).await);
        assert!(why.starts_with("wrong-kind-for-this-board:"), "{why}");
        let cols = stored(&dir, "cols").await;
        assert!(cols.free.is_empty() && cols.place.is_empty());
        let move_card = [("board", "wb"), ("column", "todo")];
        let why = refused(run(&seat, "card.move", "a", &move_card).await);
        assert!(why.contains("no columns"), "{why}");
        let lane = [("id", "l"), ("name", "L")];
        let why = refused(run(&seat, "lane.add", "wb", &lane).await);
        assert!(why.starts_with("no-lanes:"), "{why}");
        let lanes = stored(&dir, "wb").await.lane_objects;
        assert_eq!(lanes.len(), 0);
    });
}

#[test]
fn connectors_are_added_edited_and_removed_and_a_missing_card_is_refused() {
    go(async |dir| {
        let (seat, _stop) = serve(&dir).await;
        let add = [("id", "c1"), ("from", "a"), ("to", "b"), ("label", "needs")];
        run(&seat, "board.connector.add", "wb", &add).await.unwrap();
        // the same on a column board: connectors do not depend on the placement kind
        run(&seat, "board.connector.add", "cols", &add)
            .await
            .unwrap();
        let board = stored(&dir, "wb").await;
        assert_eq!(board.connectors.len(), 1);
        let c1 = &board.connectors.values().next().unwrap();
        assert_eq!((c1.from.as_str(), c1.to.as_str()), ("a", "b"));
        assert_eq!(c1.style.as_str(), "connector.default");
        let taken = refused(run(&seat, "board.connector.add", "wb", &add).await);
        assert!(taken.contains("exists already"), "{taken}");
        let colour = [
            ("id", "c2"),
            ("from", "a"),
            ("to", "b"),
            ("style", "#ff0000"),
        ];
        let why = refused(run(&seat, "board.connector.add", "wb", &colour).await);
        assert!(why.contains("no style name"), "{why}");
        let nowhere = [("id", "c2"), ("from", "a"), ("to", "zz")];
        let why = run(&seat, "board.connector.add", "wb", &nowhere)
            .await
            .unwrap_err();
        assert_eq!(why.0, "form-source-unknown-record");
        let edit = [
            ("connector", "c1"),
            ("label", "blocks"),
            ("style", "connector.dashed"),
        ];
        run(&seat, "board.connector.edit", "wb", &edit)
            .await
            .unwrap();
        let board = stored(&dir, "wb").await;
        let c1 = board.connectors.values().next().unwrap();
        assert_eq!(
            (c1.label.as_str(), c1.style.as_str()),
            ("blocks", "connector.dashed")
        );
        let unknown =
            refused(run(&seat, "board.connector.edit", "wb", &[("connector", "zz")]).await);
        assert!(unknown.contains("no connector"), "{unknown}");
        run(
            &seat,
            "board.connector.remove",
            "wb",
            &[("connector", "c1")],
        )
        .await
        .unwrap();
        let left = stored(&dir, "wb").await.connectors;
        assert_eq!(left.len(), 0);
        assert_eq!(stored(&dir, "cols").await.connectors.len(), 1);
    });
}
