//! Shared by the tests: a real service in a temporary folder, a board with cards, a layout.
//!
//! Pattern: Test Fixture.
#![allow(dead_code)]

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use fs_interfaces::board::{Card, CardAsk, CardPage, CardSource, Source};
use fs_interfaces::board_capnp::boards;
use fs_interfaces::formsource_capnp::form_source;
use fs_interfaces::module::{Actor, Refusal, Value};
use fs_interfaces::object::{Keyed, ObjectRef, Reply};
use fs_interfaces::owner::LocalOwner as _;
use fs_interfaces::owner::fake::FixedOwner;
use fs_module_board::BoardRepo;
use fs_module_board_service::{Board, Cards};
use fs_objects::{Store, TursoStore};
use fs_rpc::Underway;
use fs_types::{BasicValue as _, PersonRef, Reference};
use tokio::sync::oneshot;

/// The cards the fake source gives; a test hides one by taking it out.
pub type Visible = Rc<RefCell<BTreeSet<String>>>;

pub fn visible(ids: &[&str]) -> Visible {
    Rc::new(RefCell::new(ids.iter().map(ToString::to_string).collect()))
}

struct Fake(Visible);

impl Keyed for Fake {
    fn key(&self) -> &'static str {
        "Task"
    }
}

impl CardSource for Fake {
    fn serves(&self, _source: &Source) -> Result<(), Refusal> {
        Ok(())
    }

    fn cards<'a>(&'a self, _ask: CardAsk<'a>) -> Reply<'a, CardPage> {
        let ids = self.0.borrow().clone();
        let cards = ids.iter().map(|id| {
            let mut card = Card::new(
                ObjectRef::new(
                    {
                        use fs_types::contract_name::CheckedName as _;
                        fs_types::contract_name::KindName::parse("Task").unwrap()
                    },
                    id,
                ),
                "needs-action",
            );
            // `secret` is a field no form asks for: a source that over-delivers
            card.values = vec![Value::new("title", id), Value::new("secret", id)];
            card
        });
        let page = CardPage::new(cards.collect(), "");
        Box::pin(async move { Ok(page) })
    }
}

/// The card sources of a test: the fake tasks.
pub fn fake_cards(source: Visible) -> Cards {
    Cards::new(vec![Box::new(Fake(source))])
}

/// Who the NEXT connection is; a test changes it between two connections.
pub type Identity = Rc<RefCell<(Actor, PersonRef)>>;

pub fn owner() -> PersonRef {
    FixedOwner(fs_objects::testing::owner()).owner().unwrap()
}

pub fn other() -> PersonRef {
    let mut other = owner();
    other.id = Reference::parse("urn:uuid:01900000-0000-7000-8000-00000000000b").unwrap();
    other
}

pub async fn serve(dir: &Path, source: Visible) -> (PathBuf, oneshot::Sender<()>) {
    let identity = Rc::new(RefCell::new((Actor::Person, owner())));
    serve_as(dir, source, identity).await
}

pub async fn serve_as(
    dir: &Path,
    source: Visible,
    identity: Identity,
) -> (PathBuf, oneshot::Sender<()>) {
    let owner = owner();
    let options = fs_objects::OpenOptions::default().with_owner(owner.clone());
    let store = TursoStore::open_with(dir.join("objects.db"), options)
        .await
        .unwrap();
    let store: Arc<dyn Store> = Arc::new(store);
    let repo = BoardRepo::new(store, "https://local.invalid/users/owner", owner);
    let socket = dir.join("board.sock");
    let bound = fs_rpc::bind_socket(&socket).await.unwrap();
    let (stop, stopped) = oneshot::channel::<()>();
    tokio::task::spawn_local(async move {
        let who = identity.clone();
        let actor = move |_: &fs_rpc::Caller| who.borrow().0;
        let person_of = move |_: &fs_rpc::Caller| Some(identity.borrow().1.clone());
        let cards = fake_cards(source);
        let service = Board::with_actor(repo, cards, actor, person_of, Underway::new(), |_| {});
        let _ = fs_rpc::serve_callers(bound, service, async {
            let _ = stopped.await;
        })
        .await;
    });
    (socket, stop)
}

/// `create` over the given source kinds with the standard columns; the id of the new board.
pub async fn create(
    contract: &boards::Client,
    name: &str,
    kinds: &[&str],
) -> capnp::Result<[u8; 16]> {
    let mut request = contract.create_request();
    {
        let mut p = request.get();
        p.set_name(name);
        let mut sources = p.init_sources(u32::try_from(kinds.len()).unwrap());
        for (i, kind) in (0u32..).zip(kinds) {
            let mut s = sources.reborrow().get(i);
            s.set_kind(kind);
            s.set_by("progress");
        }
    }
    let answer = request.send().promise.await?;
    let id = answer.get()?.get_board()?.get_envelope()?.get_id()?;
    let uuid = fs_rpc::read_uuid(id).unwrap();
    Ok(*uuid.as_bytes())
}

pub async fn move_card(
    contract: &boards::Client,
    board: [u8; 16],
    (kind, card): (&str, &str),
    column: &str,
) -> capnp::Result<()> {
    let mut request = contract.move_card_request();
    {
        let mut p = request.get();
        fs_rpc::write_uuid(p.reborrow().init_id(), Some(uuid::Uuid::from_bytes(board)));
        let mut c = p.reborrow().init_card();
        c.set_kind(kind);
        c.set_id(card);
        p.set_column(column);
        p.set_index(-1);
    }
    request.send().promise.await?;
    Ok(())
}

/// A board `work` of tasks with these cards in `todo`.
pub async fn board_with(contract: &boards::Client, cards: &[&str]) -> [u8; 16] {
    let id = create(contract, "work", &["Task"]).await.unwrap();
    for card in cards {
        move_card(contract, id, ("Task", card), "todo")
            .await
            .unwrap();
    }
    id
}

/// The card ids of the first column of the layout, and its over-limit mark.
pub async fn first_column(contract: &boards::Client, board: [u8; 16]) -> (Vec<String>, bool) {
    let mut layout = contract.layout_request();
    fs_rpc::write_uuid(layout.get().init_id(), Some(uuid::Uuid::from_bytes(board)));
    let layout = layout.send().promise.await.unwrap();
    let columns = layout.get().unwrap().get_layout().unwrap();
    let column = columns.get_columns().unwrap().get(0);
    let cards = column.get_cards().unwrap();
    let ids = cards
        .iter()
        .map(|c| c.get_id().unwrap().to_string().unwrap())
        .collect();
    (ids, column.get_over_limit())
}

/// The words of the FIRST lock: a bot without a run has no profile, so no rule of the board is asked (fs-rpc 0.5).
pub const NO_PROFILE: &str = "outside profile: no profile";

/// `invokeIf` without expectation and step: the record of the change that was recorded, or the problem type.
pub async fn invoke(
    form: &form_source::Client,
    command: &str,
    record: &str,
    args: &[(&str, &str)],
) -> Result<String, String> {
    let done = invoke_why(form, command, record, args).await;
    done.map_err(|(kind, _)| kind)
}

/// [`invoke`] with the whole refusal: the problem type and the words of the lock that refused.
pub async fn invoke_why(
    form: &form_source::Client,
    command: &str,
    record: &str,
    args: &[(&str, &str)],
) -> Result<String, (String, String)> {
    let mut request = form.invoke_if_request();
    {
        let mut p = request.get();
        p.set_command(command);
        p.set_record(record);
        let mut list = p.init_args(u32::try_from(args.len()).unwrap());
        for (i, (path, text)) in (0u32..).zip(args) {
            let mut v = list.reborrow().get(i);
            v.set_path(path);
            v.set_text(text);
        }
    }
    let answer = request.send().promise.await.unwrap();
    let a = answer.get().unwrap();
    if a.get_failed() {
        let problem = a.get_problem().unwrap();
        let kind = problem.get_type().unwrap().to_string().unwrap();
        let detail = problem.get_detail().unwrap().to_string().unwrap();
        return Err((kind, detail));
    }
    let change = a.get_result().unwrap().get_change().unwrap();
    Ok(change.get_object().unwrap().to_string().unwrap())
}
