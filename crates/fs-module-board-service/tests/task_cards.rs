//! The card source `Task` against the real planning service: the owner gets the tasks, a bot and another person get nothing.
//!
//! Pattern: Test Fixture over the real planning service.
#![cfg(unix)]

use std::sync::Arc;

use fs_interfaces::board::{CardAsk, CardSource as _, Source};
use fs_interfaces::module::{Actor, Caller, Context};
use fs_interfaces::object::{Disclosure, Object as _};
use fs_interfaces::tasks_capnp::tasks;
use fs_module_board_service::TaskCards;
use fs_modules_planning::Planning;
use fs_objects::{Store, TursoStore};
use fs_tasks_core::{Task, TaskRepo};
use fs_types::{BasicValue as _, PersonRef, Reference};
use tokio::task::LocalSet;

fn context(actor: Actor, person: PersonRef) -> Context {
    let caller = Caller::Connection {
        system_id: "1".into(),
        system_name: None,
    };
    Context::from_connection(caller, actor, person)
}

#[tokio::test(flavor = "current_thread")]
async fn the_tasks_are_for_the_owner_only() {
    let dir = tempfile::Builder::new().prefix("pl").tempdir().unwrap();
    LocalSet::new()
        .run_until(async {
            let owner = fs_objects::testing::owner();
            let options = fs_objects::testing::options();
            let store = TursoStore::open_with(dir.path().join("objects.db"), options)
                .await
                .unwrap();
            let store: Arc<dyn Store> = Arc::new(store);
            let repo = TaskRepo::new(store, "https://local.invalid/users/owner", owner.clone());
            let socket = dir.path().join("planning.sock");
            let bound = fs_rpc::bind_socket(&socket).await.unwrap();
            let person = owner.clone();
            tokio::task::spawn_local(async move {
                let service = Planning::new(Arc::new(repo), fs_rpc::FixedPerson(person), |_| {});
                let _ = fs_rpc::serve_callers(bound, service, std::future::pending()).await;
            });
            let client = fs_rpc::connect::<tasks::Client>(&socket).await.unwrap();
            let items = client.client.items_request().send().pipeline.get_items();
            let task = Task::new("write the report");
            let mut create = items.create_request();
            create
                .get()
                .set_jscalendar(task.to_value().to_string().as_str());
            create.send().promise.await.unwrap();

            let source = TaskCards::new(socket, owner.clone());
            // a filter or another field is refused, also to somebody who would get nothing
            let wrong = Source::new("Task", "title");
            let who = context(Actor::Bot, owner.clone());
            assert!(source.cards(CardAsk::new(&who, &wrong)).await.is_err());
            let ask_for = Source::new("Task", "progress");
            let mut other = owner.clone();
            other.id = Reference::parse("urn:uuid:01900000-0000-7000-8000-00000000000b").unwrap();
            for (actor, person, count) in [
                (Actor::Person, owner.clone(), 1),
                (Actor::Bot, owner, 0),
                (Actor::Person, other, 0),
            ] {
                let who = context(actor, person);
                let ask = CardAsk::new(&who, &ask_for).asking(Disclosure::everything());
                let page = source.cards(ask).await.unwrap();
                assert_eq!(page.cards.len(), count);
                for card in page.cards {
                    assert_eq!(card.object.id(), task.uid);
                    assert_eq!(card.value, "needs-action");
                    assert!(card.values.iter().any(|v| v.text == "write the report"));
                }
            }
        })
        .await;
}
