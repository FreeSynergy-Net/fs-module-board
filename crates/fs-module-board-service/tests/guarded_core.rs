//! The rule of the board on `Guarded<BoardCore>` itself, with a hand-made context: no seat, no profile step in front of it. Over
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

use fs_interfaces::module::{Actor, Ask, Caller, Context, ModuleCore as _, PageQuery, Verdict};
use fs_module_board::BoardRepo;
use fs_module_board_service::BoardCore;
use fs_objects::{Store, TursoStore};
use fs_rpc::{Guarded, Ports};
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
            let ports = Ports::new(
                |_: &fs_rpc::Caller| Actor::Person,
                |_: &fs_rpc::Caller| None,
            );
            let guarded = Guarded::new(BoardCore::new(repo, Rc::new(cards)), ports);
            let core = guarded.core();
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
            let not_owner = Verdict::deny("not-owner");
            for (name, actor, person, is_owner, sees) in [
                ("owner", Actor::Person, owner.clone(), true, true),
                ("owner's bot", Actor::Bot, owner.clone(), false, true),
                ("other person", Actor::Person, common::other(), false, false),
                ("other bot", Actor::Bot, common::other(), false, false),
            ] {
                let who = context(actor, person);
                for command in writes {
                    let ask = Ask::new(&who, command, None, Utc::from_millis(0));
                    let verdict = core.rules().may(&ask);
                    if is_owner {
                        assert_eq!(verdict, Verdict::Allow, "{name}: {command}");
                    } else {
                        assert_eq!(verdict, not_owner, "{name}: {command}");
                    }
                }
                let followed = core.follows(&who, "", "");
                match followed {
                    Ok(_) => assert!(sees, "{name} follows"),
                    Err(why) => {
                        assert!(!sees, "{name} follows: {why:?}");
                        assert_eq!(why.detail, "not-owner", "{name}");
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
