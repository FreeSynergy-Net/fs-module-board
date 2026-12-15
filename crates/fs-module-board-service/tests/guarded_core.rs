//! The rule of the board on `BoardCore` itself (the wrapper hands out no core), with a hand-made context: no seat, no profile step in front of it. Over
//! the socket a bot without a run never gets this far (`rights.rs`), so the rule is proven here.
//!
//! The refusal of the board is `not-owner`, for another person and for the owner's bot alike; it has no reason of its own for
//! "not a person". `no-connection` (`core.rs`) cannot be made by hand: the contract knows no caller but a connection.
//!
//! Pattern: Table-driven test.
#![cfg(unix)]
#![allow(dead_code)] // the shared fixtures hold more than this file uses

mod common;

use std::rc::Rc;
use std::sync::Arc;

use fs_interfaces::module::{
    Actor, Ask, Caller, Context, ModuleCore as _, ModuleRead as _, PageQuery, StepRef, Value,
    admit_revert,
};
use fs_interfaces::object::Command;
use fs_kernel_decision::{Ruling, Why as _};
use fs_module_board::model::Column;
use fs_module_board::{BoardRepo, Boards as _};
use fs_module_board_service::BoardCore;
use fs_objects::{ChangeFilter, Store, TursoStore};
use fs_rpc::Underway;
use fs_types::contract_name::{CheckedName as _, CommandKey, KindName};
use fs_types::{PersonRef, Utc};
use tokio::task::LocalSet;

fn context(actor: Actor, person: PersonRef) -> Context {
    let caller = Caller::Connection {
        system_id: "1".into(),
        system_name: None,
    };
    Context::from_connection(caller, actor, person)
}

#[tokio::test(flavor = "current_thread")]
async fn only_the_owner_as_a_person_writes_and_strangers_see_nothing() {
    let dir = tempfile::Builder::new().prefix("gc").tempdir().unwrap();
    LocalSet::new()
        .run_until(async {
            let owner = common::owner();
            let options = fs_objects::OpenOptions::default().with_owner(owner.clone());
            let store = TursoStore::open_with(dir.path().join("objects.db"), options)
                .await
                .unwrap();
            let store: Arc<dyn Store> = Arc::new(store);
            let repo = BoardRepo::new(store, "https://local.invalid/users/owner", owner.clone());
            let cards = common::fake_cards(common::visible(&[]));
            let core = BoardCore::new(repo, Rc::new(cards), Underway::new());
            let writes = [
                "board.create",
                "board.rename",
                "board.delete",
                "column.create",
                "column.limit",
                "column.remove",
                "card.move",
                "change.revert",
            ];
            for (name, actor, person, is_owner, sees) in [
                ("owner", Actor::Person, owner.clone(), true, true),
                ("owner's bot", Actor::Bot, owner.clone(), false, true),
                ("other person", Actor::Person, common::other(), false, false),
                ("other bot", Actor::Bot, common::other(), false, false),
            ] {
                let who = context(actor, person);
                for command in writes {
                    let ask = Ask::new(&who, command, None, Utc::from_millis(0));
                    let verdict = core.rules().decide(&ask);
                    if is_owner {
                        assert!(matches!(verdict, Ruling::Yes(_)), "{name}: {command}");
                    } else {
                        assert!(
                            matches!(&verdict, Ruling::No(d) if d.code().to_string() == "not-owner"),
                            "{name}: {command}"
                        );
                    }
                }
                let followed = core.follows(&who, "", "");
                match followed {
                    Ok(_) => assert!(sees, "{name} follows"),
                    Err(why) => {
                        assert!(!sees, "{name} follows: {why:?}");
                        assert_eq!(why.detail(), "not-owner", "{name}");
                    }
                }
                let mut query = PageQuery::default();
                query.form = "rows@1.0.0".into();
                query.scope = "boards".into();
                let page = core.page(&who, query).await.unwrap();
                if !sees {
                    assert!(page.records.is_empty(), "{name}");
                }
            }
        })
        .await;
}

/// `command_of` names the command of a change, of its undo and of the redo; a stranger and an unknown id get `None`.
#[tokio::test(flavor = "current_thread")]
async fn a_change_names_its_command_to_who_may_see_it() {
    let dir = tempfile::Builder::new().prefix("gc").tempdir().unwrap();
    LocalSet::new()
        .run_until(Box::pin(async {
            let owner = common::owner();
            let options = fs_objects::OpenOptions::default().with_owner(owner.clone());
            let store = TursoStore::open_with(dir.path().join("objects.db"), options)
                .await
                .unwrap();
            let store: Arc<dyn Store> = Arc::new(store);
            let repo = BoardRepo::new(store, "https://local.invalid/users/owner", owner.clone());
            let cards = common::fake_cards(common::visible(&[]));
            let core = BoardCore::new(repo, Rc::new(cards), Underway::new());
            let who = context(Actor::Person, owner);
            let mut command = Command::new(
                KindName::parse("Board").unwrap(),
                "Create",
                &CommandKey::parse("board.create").unwrap(),
            );
            command.what.command = "board.create".into();
            command.what.args = vec![
                Value::new("name", "named"),
                Value::new("kind", "Task"),
                Value::new("by", "progress"),
            ];
            let sent = command.stamped_by_connection(who.clone(), Utc::from_millis(0));
            let done = core.apply(&sent).await.unwrap();
            let mut change = done.change.unwrap().activity;
            let stranger = context(Actor::Person, common::other());
            for _ in 0..3 {
                let named = core.command_of(&who, &change).await.unwrap();
                assert_eq!(named.as_deref(), Some("board.create"));
                assert_eq!(core.command_of(&stranger, &change).await.unwrap(), None);
                let cleared = admit_revert(&core, &who, &change).await.ok().unwrap();
                let undone = core
                    .revert(cleared, StepRef::new("", ""), Utc::from_millis(0))
                    .await
                    .unwrap();
                change = undone.change.unwrap().activity;
            }
            for never in ["", "any", "00000000-0000-7000-8000-000000000000"] {
                assert_eq!(core.command_of(&who, never).await.unwrap(), None, "{never}");
            }
        }))
        .await;
}

/// A change without its own note never borrows the note of a later change of the same board.
#[tokio::test(flavor = "current_thread")]
async fn a_change_without_its_note_stays_unnamed_beside_a_later_named_one() {
    let dir = tempfile::Builder::new().prefix("gc").tempdir().unwrap();
    LocalSet::new()
        .run_until(Box::pin(async {
            let owner = common::owner();
            let options = fs_objects::OpenOptions::default().with_owner(owner.clone());
            let store = TursoStore::open_with(dir.path().join("objects.db"), options)
                .await
                .unwrap();
            let store: Arc<dyn Store> = Arc::new(store);
            let repo = BoardRepo::new(store, "https://local.invalid/users/owner", owner.clone());
            // made by the store itself, so the creation has no note
            let columns = vec![Column::new("todo", "Todo", &[])];
            let board = repo
                .board_create("work", Vec::new(), columns)
                .await
                .unwrap();
            let heads = repo.changes_of(&ChangeFilter::default()).await.unwrap();
            let made = heads.last().unwrap().id.as_uuid().to_string();
            let cards = common::fake_cards(common::visible(&[]));
            let core = BoardCore::new(repo, Rc::new(cards), Underway::new());
            let who = context(Actor::Person, owner);
            let mut command = Command::new(
                KindName::parse("Board").unwrap(),
                "Update",
                &CommandKey::parse("column.limit").unwrap(),
            );
            command.what.command = "column.limit".into();
            command.what.record = Some(board.id.to_string());
            command.what.args = vec![Value::new("column", "todo"), Value::new("limit", "2")];
            let sent = command.stamped_by_connection(who.clone(), Utc::from_millis(0));
            let done = core.apply(&sent).await.unwrap();
            let later = done.change.unwrap().activity;
            let named = core.command_of(&who, &later).await.unwrap();
            assert_eq!(named.as_deref(), Some("column.limit"));
            assert_eq!(core.command_of(&who, &made).await.unwrap(), None);
            assert!(admit_revert(&core, &who, &made).await.is_err());
        }))
        .await;
}
