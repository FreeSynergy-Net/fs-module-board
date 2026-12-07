//! The rights over the socket: the form and the contract, for the owner, another person and a bot.
//!
//! Pattern: Table-driven test over the real service with a card source that answers EVERYBODY (as a module would answer the
//! process of the board): what the board does not give out, it holds back itself.
#![cfg(unix)]

mod common;
mod rights_support;

use fs_interfaces::module::Actor;
use rights_support::{Seat, World, columns_of, edit_columns, page, watch};
use tokio::task::LocalSet;

const CARDS: &str = "cards-in-columns@1.4.0";
const ROWS: &str = "rows@1.0.0";

/// Command, record, arguments.
type Command = (
    &'static str,
    &'static str,
    &'static [(&'static str, &'static str)],
);

fn run(test: impl AsyncFnOnce(World)) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let dir = tempfile::Builder::new().prefix("fs").tempdir().unwrap();
    runtime.block_on(LocalSet::new().run_until(async {
        test(World::new(dir.path()).await).await;
    }));
}

fn others() -> [(&'static str, Actor, fs_types::PersonRef); 3] {
    [
        ("other person", Actor::Person, common::other()),
        ("owner's bot", Actor::Bot, common::owner()),
        ("other bot", Actor::Bot, common::other()),
    ]
}

#[test]
fn see_lists_and_pages_per_asker() {
    run(async |world| {
        let owner = world.owner().await;
        let id = world.id;
        let work = uuid::Uuid::from_bytes(id).to_string();
        let own = page(&owner, CARDS, "work").await.unwrap();
        assert_eq!(own.len(), 3);
        // only what the form asks, also from a source that gives more
        assert!(own[0].1.contains(&"title".to_owned()), "{own:?}");
        assert!(!own[0].1.contains(&"secret".to_owned()), "{own:?}");
        for (name, actor, person) in others() {
            let sees = actor == Actor::Bot && person == common::owner();
            let seat: Seat = world.seat(actor, person).await;
            assert_eq!(columns_of(&seat, id).await.is_ok(), sees, "{name} layout");
            let list = seat.contract.list_request().send().promise.await.unwrap();
            let boards = list.get().unwrap().get_boards().unwrap().len();
            assert_eq!(
                boards,
                u32::from(sees),
                "{name} list, and with it the revision"
            );
            let cards = page(&seat, CARDS, "").await.unwrap();
            assert_eq!(cards.len(), if sees { 3 } else { 0 }, "{name}");
            for (_, paths) in cards {
                assert!(!paths.contains(&"title".to_owned()), "{name}: {paths:?}");
                assert!(!paths.contains(&"secret".to_owned()), "{name}: {paths:?}");
            }
            let rows = page(&seat, ROWS, "boards").await.unwrap();
            assert_eq!(rows.len(), usize::from(sees), "{name} board list");
            for scope in ["work", work.as_str()] {
                assert_eq!(page(&seat, CARDS, scope).await.is_ok(), sees, "{name}");
                let columns = format!("lanes:column:{scope}");
                assert_eq!(page(&seat, ROWS, &columns).await.is_ok(), sees, "{name}");
                assert_eq!(watch(&seat, scope).await, sees, "{name} watch {scope}");
            }
            assert_eq!(watch(&seat, "").await, sees, "{name} watch all");
            let mut changes = seat.form.changes_request();
            changes.get().set_limit(100);
            let changes = changes.send().promise.await;
            assert_eq!(changes.is_ok(), sees, "{name} change feed");
        }
    });
}

#[test]
fn edit_and_move_are_the_owners_only() {
    run(async |world| {
        let owner = world.owner().await;
        let id = world.id;
        let made = common::invoke(&owner.form, "board.rename", "work", &[("name", "work")]).await;
        assert!(made.is_ok());
        let change = rights_support::newest_change(&owner).await;
        let commands: [Command; 6] = [
            (
                "board.create",
                "",
                &[("name", "x"), ("kind", "Task"), ("by", "progress")],
            ),
            ("board.rename", "work", &[("name", "x")]),
            ("board.delete", "work", &[]),
            ("column.create", "work", &[("id", "x"), ("name", "X")]),
            (
                "column.limit",
                "work",
                &[("column", "todo"), ("limit", "1")],
            ),
            ("card.move", "a", &[("board", "work"), ("column", "doing")]),
        ];
        for (name, actor, person) in others() {
            let seat = world.seat(actor, person).await;
            for (command, record, args) in commands {
                let why = common::invoke(&seat.form, command, record, args).await;
                assert_eq!(
                    why,
                    Err("form-source-forbidden".into()),
                    "{name}: {command}"
                );
            }
            assert_eq!(
                rights_support::revert(&seat, &change).await,
                Err("form-source-forbidden".into()),
                "{name}: undo"
            );
            let create = common::create(&seat.contract, "x", &["Task"]).await;
            assert!(create.is_err(), "{name}: create");
            let moved = common::move_card(&seat.contract, id, ("Task", "a"), "doing").await;
            assert!(moved.is_err(), "{name}: moveCard");
            // keeping every column, and removing all but the first
            for keep in [4, 1] {
                let edit = edit_columns(&owner, &seat, id, keep).await;
                assert!(edit.is_err(), "{name}: editColumns {keep}");
            }
        }
        let (cards, _) = common::first_column(&owner.contract, id).await;
        assert_eq!(cards, ["a", "b", "c"], "nothing was moved");
        // the owner removes a column
        edit_columns(&owner, &owner, id, 1).await.unwrap();
        assert_eq!(columns_of(&owner, id).await.unwrap(), 1);
    });
}

#[test]
fn a_move_an_undo_and_a_clash_leave_a_hidden_card_alone_and_unnamed() {
    run(async |world| {
        let owner = world.owner().await;
        let id = world.id;
        world.source.borrow_mut().remove("b");
        let args = [("board", "work"), ("column", "doing")];
        let moved = common::invoke(&owner.form, "card.move", "c", &args).await;
        assert_eq!(moved.as_deref(), Ok("c"));
        let change = rights_support::newest_change(&owner).await;
        rights_support::revert(&owner, &change).await.unwrap();
        let paths = rights_support::stale_move(&owner, "a").await;
        // the store names the member `place`, never the id of a card
        assert_eq!(paths, ["content.place"]);
        world.source.borrow_mut().insert("b".into());
        let (cards, _) = common::first_column(&owner.contract, id).await;
        assert!(cards.contains(&"b".to_owned()), "{cards:?}");
    });
}
