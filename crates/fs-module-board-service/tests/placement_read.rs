//! The read scopes `board-connectors:<board>` and `board-places:<board>` and two writers of free places, through the real door.
//!
//! Pattern: Table-driven test over the real service; the store is seeded before the service starts. The askers are the owner in
//! person, the owner's bot and another person; a card id that an asker never saw must not reach them in any row.
#![cfg(unix)]

mod common;
#[allow(dead_code)] // only the seats are needed here
mod rights_support;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use fs_interfaces::module::Actor;
use fs_module_board::model::{Board, Column, Connector, ConnectorId, Source, StyleName};
use fs_module_board::{BoardRepo, Boards as _};
use fs_objects::{Store, TursoStore};
use rights_support::{Seat, World};
use tokio::task::LocalSet;

const INSTANCE: &str = "https://local.invalid/users/owner";

type Rows = Vec<(String, BTreeMap<String, String>)>;

async fn repo(dir: &Path) -> BoardRepo {
    let options = fs_objects::OpenOptions::default().with_owner(common::owner());
    let store = TursoStore::open_with(dir.join("objects.db"), options).await;
    let store: Arc<dyn Store> = Arc::new(store.unwrap());
    BoardRepo::new(store, INSTANCE, common::owner())
}

fn conn(from: &str, to: &str) -> Connector {
    Connector::new(from, to, "", StyleName::standard()).unwrap()
}

/// The board `wb` (free) with the tasks a, b, c, and two connectors: `c1` a to b, `c2` a to `ghost` (a card that is nowhere).
async fn serve(dir: &Path) -> (World, Seat) {
    let seed = repo(dir).await;
    let source = vec![Source {
        kind: "Task".into(),
        filter: None,
        by: "progress".into(),
    }];
    let mut free = Board::free("wb");
    free.sources.clone_from(&source);
    free.add_connector(ConnectorId::parse("c1").unwrap(), conn("a", "b"))
        .unwrap();
    free.add_connector(ConnectorId::parse("c2").unwrap(), conn("a", "ghost"))
        .unwrap();
    seed.board_add(free).await.unwrap();
    let mut cols = Board::new(
        "cols",
        vec![Column::new("todo", "To do", &["needs-action"])],
    );
    cols.sources = source;
    seed.board_add(cols).await.unwrap();
    drop(seed);
    let world = World::new(dir).await;
    let owner = world.owner().await;
    (world, owner)
}

async fn rows(seat: &Seat, scope: &str) -> capnp::Result<Rows> {
    let mut request = seat.form.page_request();
    request.get().set_form("rows@1.0.0");
    request.get().set_scope(scope);
    let answer = request.send().promise.await?;
    let mut out = Vec::new();
    for record in answer.get()?.get_page()?.get_records()? {
        let mut values = BTreeMap::new();
        for v in record.get_values()? {
            let (path, text) = (v.get_path()?, v.get_text()?);
            values.insert(path.to_string()?, text.to_string()?);
        }
        out.push((record.get_id()?.to_string()?, values));
    }
    Ok(out)
}

async fn place(seat: &Seat, card: &str, x: &str) -> Result<String, (String, String)> {
    let args = [
        ("board", "wb"),
        ("x", x),
        ("y", "0"),
        ("width", "10"),
        ("height", "10"),
    ];
    common::invoke_why(&seat.form, "board.place.set", card, &args).await
}

fn go<F: std::future::Future<Output = ()>>(f: impl FnOnce(std::path::PathBuf) -> F) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let dir = tempfile::Builder::new().prefix("pr").tempdir().unwrap();
    let path = dir.path().to_path_buf();
    runtime.block_on(LocalSet::new().run_until(f(path)));
}

fn of<'a>(rows: &'a Rows, id: &str) -> &'a BTreeMap<String, String> {
    &rows.iter().find(|(r, _)| r == id).unwrap().1
}

#[test]
fn connectors_are_read_per_asker_and_a_card_the_asker_never_saw_tells_no_id() {
    go(async |dir| {
        let (world, owner) = serve(&dir).await;
        place(&owner, "a", "1").await.unwrap();
        place(&owner, "b", "2").await.unwrap();
        let all = rows(&owner, "board-connectors:wb").await.unwrap();
        assert_eq!(all.len(), 2);
        let c1 = of(&all, "c1");
        assert_eq!((c1["from"].as_str(), c1["to"].as_str()), ("a", "b"));
        assert_eq!(c1["dangling"], "false");
        // the card `ghost` is nowhere: the connector dangles, and the row carries no id for it
        let c2 = of(&all, "c2");
        assert_eq!((c2["to-end"].as_str(), c2["to"].as_str()), ("gone", ""));
        assert_eq!(c2["dangling"], "true");
        // b is on the board but the owner cannot see it now: hidden, no id
        world.source.borrow_mut().remove("b");
        let owner = world.owner().await;
        let now = rows(&owner, "board-connectors:wb").await.unwrap();
        let c1 = of(&now, "c1");
        assert_eq!((c1["to-end"].as_str(), c1["to"].as_str()), ("hidden", ""));
        assert_eq!(c1["dangling"], "false");
        world.source.borrow_mut().insert("b".into());
        // the bot sees the cards that stand at a place (references), not the ghost
        let bot = world.seat(Actor::Bot, common::owner()).await;
        match rows(&bot, "board-connectors:wb").await {
            Ok(rows) => {
                let text = format!("{rows:?}");
                assert!(!text.contains("ghost"), "{text}");
            }
            Err(e) => assert!(e.to_string().contains(common::NO_PROFILE), "{e}"),
        }
        // another person gets nothing, not even the name of the board
        let other = world.seat(Actor::Person, common::other()).await;
        assert!(rows(&other, "board-connectors:wb").await.is_err());
        assert!(rows(&owner, "board-connectors:").await.is_err());
        assert!(rows(&owner, "board-connectors:nowhere").await.is_err());
    });
}

#[test]
fn free_places_are_read_like_the_column_places_and_only_of_a_free_board() {
    go(async |dir| {
        let (world, owner) = serve(&dir).await;
        place(&owner, "a", "1.5").await.unwrap();
        place(&owner, "b", "2").await.unwrap();
        let listed = rows(&owner, "board-places:wb").await.unwrap();
        let ids: Vec<&str> = listed.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(ids, ["a", "b"], "bottom of the stack first");
        let a = of(&listed, "a");
        assert_eq!(a["x"], "1.5");
        assert_eq!((a["width"].as_str(), a["height"].as_str()), ("10", "10"));
        assert!(of(&listed, "b")["z"] > a["z"]);
        // a card the asker does not see has no row
        world.source.borrow_mut().remove("b");
        let owner = world.owner().await;
        let ids: Vec<String> = rows(&owner, "board-places:wb")
            .await
            .unwrap()
            .into_iter()
            .map(|r| r.0)
            .collect();
        assert_eq!(ids, ["a"]);
        world.source.borrow_mut().insert("b".into());
        // a column board has no free places; another person gets nothing
        assert!(rows(&owner, "board-places:cols").await.is_err());
        let other = world.seat(Actor::Person, common::other()).await;
        assert!(rows(&other, "board-places:wb").await.is_err());
    });
}

#[test]
fn two_writers_move_different_cards_of_a_free_board_and_both_writes_survive() {
    go(async |dir| {
        let (world, one) = serve(&dir).await;
        let two = world.owner().await;
        for card in ["a", "b", "c"] {
            place(&one, card, "0").await.unwrap();
        }
        let (first, second) = tokio::join!(place(&one, "a", "11"), place(&two, "b", "22"));
        // the board is written whole against the revision that was read: when two writes meet, the later one is refused with the
        // typed conflict and nothing of it is written; it asks again and both survive (no write is lost silently)
        for (answer, seat, card, x) in [(first, &one, "a", "11"), (second, &two, "b", "22")] {
            if let Err((kind, why)) = answer {
                assert_eq!(kind, "form-source-conflict", "{why}");
                place(seat, card, x).await.unwrap();
            }
        }
        let listed = rows(&one, "board-places:wb").await.unwrap();
        assert_eq!(of(&listed, "a")["x"], "11");
        assert_eq!(of(&listed, "b")["x"], "22");
        assert_eq!(of(&listed, "c")["x"], "0");
        let stored = repo(&dir).await.boards().await.unwrap();
        let wb = stored.iter().find(|b| b.board.name == "wb").unwrap();
        assert_eq!(wb.board.free.len(), 3);
        assert_eq!(
            wb.board.connectors.len(),
            2,
            "the connectors survive the moves"
        );
    });
}
