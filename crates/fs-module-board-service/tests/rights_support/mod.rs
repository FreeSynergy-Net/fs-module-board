//! A service with one board and connections of different askers.
//!
//! Pattern: Test Fixture.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use fs_interfaces::board_capnp::boards;
use fs_interfaces::formsource_capnp::{change_sink, form_source};
use fs_interfaces::module::Actor;
use fs_types::PersonRef;
use tokio::sync::oneshot;

use crate::common::{self, Identity, Visible};

/// The two capabilities of one asker.
pub struct Seat {
    pub contract: boards::Client,
    pub form: form_source::Client,
    /// The connections live as long as the seat.
    _hold: Box<dyn std::any::Any>,
}

impl Seat {
    /// The contract and the form on `socket`.
    pub async fn connect(socket: &Path) -> Self {
        let contract = fs_rpc::connect::<boards::Client>(socket).await.unwrap();
        let form = fs_rpc::connect::<form_source::Client>(socket)
            .await
            .unwrap();
        Seat {
            contract: contract.client.clone(),
            form: form.client.clone(),
            _hold: Box::new((contract, form)),
        }
    }
}

pub struct World {
    socket: PathBuf,
    identity: Identity,
    pub source: Visible,
    /// The board `work` with the cards a, b, c in `todo`.
    pub id: [u8; 16],
    _stop: oneshot::Sender<()>,
}

impl World {
    pub async fn new(dir: &Path) -> Self {
        let source = common::visible(&["a", "b", "c"]);
        let identity = Rc::new(RefCell::new((Actor::Person, common::owner())));
        let (socket, stop) = common::serve_as(dir, source.clone(), identity.clone()).await;
        let contract = fs_rpc::connect::<boards::Client>(&socket).await.unwrap();
        let id = common::board_with(&contract.client, &["a", "b", "c"]).await;
        drop(contract);
        Self {
            socket,
            identity,
            source,
            id,
            _stop: stop,
        }
    }

    pub async fn owner(&self) -> Seat {
        self.seat(Actor::Person, common::owner()).await
    }

    /// A new connection of this asker (answered once, so the service has seen who it is).
    pub async fn seat(&self, actor: Actor, person: PersonRef) -> Seat {
        *self.identity.borrow_mut() = (actor, person);
        let seat = Seat::connect(&self.socket).await;
        let _ = seat.contract.list_request().send().promise.await;
        seat.form.hello_request().send().promise.await.unwrap();
        seat
    }
}

/// The records of a page: id and the paths of the values.
pub async fn page(
    seat: &Seat,
    form: &str,
    scope: &str,
) -> capnp::Result<Vec<(String, Vec<String>)>> {
    let mut request = seat.form.page_request();
    request.get().set_form(form);
    request.get().set_scope(scope);
    let answer = request.send().promise.await?;
    let mut out = Vec::new();
    for record in answer.get()?.get_page()?.get_records()? {
        let mut paths = Vec::new();
        for value in record.get_values()? {
            paths.push(value.get_path()?.to_string()?);
        }
        out.push((record.get_id()?.to_string()?, paths));
    }
    Ok(out)
}

/// The refusal of a bot without a run is the first lock, never just some error.
pub fn first_lock<T>(answer: capnp::Result<T>, what: &str) {
    let why = answer.err().map(|e| e.to_string());
    let why = why.unwrap_or_else(|| panic!("{what}: answered"));
    assert!(why.contains(common::NO_PROFILE), "{what}: {why}");
}

/// Every board the owner has: name, revision, number of columns.
pub async fn state(owner: &Seat) -> Vec<(String, u64, u32)> {
    let list = owner.contract.list_request().send().promise.await.unwrap();
    let boards = list.get().unwrap().get_boards().unwrap();
    boards
        .iter()
        .map(|b| {
            let name = b.get_name().unwrap().to_string().unwrap();
            (name, b.get_revision(), b.get_columns().unwrap().len())
        })
        .collect()
}

/// The number of columns of the layout.
pub async fn columns_of(seat: &Seat, id: [u8; 16]) -> capnp::Result<u32> {
    let mut request = seat.contract.layout_request();
    fs_rpc::write_uuid(request.get().init_id(), Some(uuid::Uuid::from_bytes(id)));
    let answer = request.send().promise.await?;
    Ok(answer.get()?.get_layout()?.get_columns()?.len())
}

/// `editColumns` by `seat` with the first `keep` columns and the order, from what the owner reads.
pub async fn edit_columns(owner: &Seat, seat: &Seat, id: [u8; 16], keep: u32) -> capnp::Result<()> {
    let list = owner.contract.list_request().send().promise.await?;
    let board = list.get()?.get_boards()?.get(0);
    let mut edit = seat.contract.edit_columns_request();
    {
        let mut p = edit.get();
        fs_rpc::write_uuid(p.reborrow().init_id(), Some(uuid::Uuid::from_bytes(id)));
        p.set_revision(board.get_revision());
        let from = board.get_columns()?;
        let mut columns = p.reborrow().init_columns(keep);
        for i in 0..keep {
            columns.set_with_caveats(i, from.get(i))?;
        }
        p.set_order(board.get_order()?)?;
    }
    edit.send().promise.await?;
    Ok(())
}

struct Deaf;

#[allow(clippy::unused_async_trait_impl)] // the generated trait is async
impl change_sink::Server for Deaf {
    async fn changed(self: Rc<Self>, _: change_sink::ChangedParams) -> Result<(), capnp::Error> {
        Ok(())
    }

    async fn ended(
        self: Rc<Self>,
        _: change_sink::EndedParams,
        _: change_sink::EndedResults,
    ) -> Result<(), capnp::Error> {
        Ok(())
    }
}

/// A `watch` of `scope`: taken, or why not.
pub async fn watch(seat: &Seat, scope: &str) -> capnp::Result<()> {
    let mut request = seat.form.watch_request();
    request.get().set_form("cards-in-columns@1.4.0");
    request.get().set_scope(scope);
    request.get().set_sink(capnp_rpc::new_client(Deaf));
    request.send().promise.await.map(drop)
}

pub async fn newest_change(seat: &Seat) -> [u8; 16] {
    let mut request = seat.form.changes_request();
    request.get().set_limit(1);
    let answer = request.send().promise.await.unwrap();
    let change = answer.get().unwrap().get_items().unwrap().get(0);
    *fs_rpc::read_uuid(change.get_activity().unwrap())
        .unwrap()
        .as_bytes()
}

pub async fn revert(seat: &Seat, change: &[u8; 16]) -> Result<(), String> {
    let mut request = seat.form.revert_request();
    fs_rpc::write_uuid(
        request.get().init_change(),
        Some(uuid::Uuid::from_bytes(*change)),
    );
    let answer = request.send().promise.await.unwrap();
    let a = answer.get().unwrap();
    if a.get_failed() {
        let problem = a.get_problem().unwrap();
        return Err(problem.get_type().unwrap().to_string().unwrap());
    }
    Ok(())
}

/// `card.move` with the expectation of the first revision: the paths of the conflict.
pub async fn stale_move(seat: &Seat, card: &str) -> Vec<String> {
    stale_move_fields(seat, card)
        .await
        .into_iter()
        .map(|(path, _, _)| path)
        .collect()
}

/// The same conflict, each field as (path, current value, mine): the answer of a refused write names WHERE, never what.
pub async fn stale_move_fields(seat: &Seat, card: &str) -> Vec<(String, String, String)> {
    let mut request = seat.form.invoke_if_request();
    {
        let mut p = request.get();
        p.set_command("card.move");
        p.set_record(card);
        p.set_expect("1");
        let mut args = p.init_args(2);
        let mut board = args.reborrow().get(0);
        board.set_path("board");
        board.set_text("work");
        let mut column = args.get(1);
        column.set_path("column");
        column.set_text("doing");
    }
    let answer = request.send().promise.await.unwrap();
    let a = answer.get().unwrap();
    assert!(a.get_failed());
    let fields = a.get_conflict().unwrap().get_fields().unwrap();
    fields
        .iter()
        .map(|f| {
            let text = |t: capnp::text::Reader<'_>| t.to_string().unwrap();
            (
                text(f.get_path().unwrap()),
                text(f.get_current().unwrap()),
                text(f.get_mine().unwrap()),
            )
        })
        .collect()
}
