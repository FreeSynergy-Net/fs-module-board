//! Shared by the tests: a real service in a temporary folder, a board with cards, a layout.
//!
//! Pattern: Test Fixture.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use fs_interfaces::board_capnp::boards;
use fs_interfaces::owner::LocalOwner as _;
use fs_interfaces::owner::fake::FixedOwner;
use fs_module_board::BoardRepo;
use fs_module_board_service::Board;
use fs_objects::{Store, TursoStore};
use tokio::sync::oneshot;

pub async fn serve(dir: &Path) -> (PathBuf, oneshot::Sender<()>) {
    let owner = FixedOwner(fs_objects::testing::owner()).owner().unwrap();
    let person = owner.clone();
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
        let person_of = move |_: &fs_rpc::Caller| Some(person.clone());
        let service = Board::new(repo, person_of, |_| {});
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
